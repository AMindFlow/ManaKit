//! Fail-closed host hook protocol and bound-session policy.
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

type Result<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "INVALID_INPUT: invalid hook input";
const STATE: &str = "INVALID_STATE: missing or invalid binding state";
const SCOPE: &str = "OUT_OF_TRACK_SCOPE: path outside track scope";
const SENSITIVE: &str = "SENSITIVE_PATH: protected path";
const LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}
impl Json {
    pub(crate) fn object(&self) -> Result<&BTreeMap<String, Json>> {
        match self {
            Self::Object(v) => Ok(v),
            _ => Err(INVALID),
        }
    }
    pub(crate) fn string(&self) -> Result<&str> {
        match self {
            Self::String(v) => Ok(v),
            _ => Err(INVALID),
        }
    }
    pub(crate) fn array(&self) -> Result<&[Json]> {
        match self {
            Self::Array(v) => Ok(v),
            _ => Err(INVALID),
        }
    }
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        self.object().ok()?.get(key)
    }
    pub(crate) fn text(&self, key: &str) -> Result<&str> {
        let s = self.get(key).ok_or(INVALID)?.string()?;
        if s.trim().is_empty() || s.contains('\0') {
            Err(INVALID)
        } else {
            Ok(s)
        }
    }
    fn encode(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(v) => v.to_string(),
            Self::Number(v) => v.clone(),
            Self::String(v) => quote(v),
            Self::Array(v) => format!(
                "[{}]",
                v.iter().map(Self::encode).collect::<Vec<_>>().join(",")
            ),
            Self::Object(v) => format!(
                "{{{}}}",
                v.iter()
                    .map(|(k, v)| format!("{}:{}", quote(k), v.encode()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}
pub(crate) fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}
struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl Parser<'_> {
    fn ws(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        {
            self.pos += 1;
        }
    }
    fn take(&mut self, byte: u8) -> bool {
        self.ws();
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn hex(&mut self) -> Result<u32> {
        let bytes = self.bytes.get(self.pos..self.pos + 4).ok_or(INVALID)?;
        if !bytes.iter().all(u8::is_ascii_hexdigit) {
            return Err(INVALID);
        }
        self.pos += 4;
        u32::from_str_radix(std::str::from_utf8(bytes).map_err(|_| INVALID)?, 16)
            .map_err(|_| INVALID)
    }
    fn string(&mut self) -> Result<String> {
        if !self.take(b'"') {
            return Err(INVALID);
        }
        let mut out = Vec::new();
        loop {
            let b = *self.bytes.get(self.pos).ok_or(INVALID)?;
            self.pos += 1;
            match b {
                b'"' => return String::from_utf8(out).map_err(|_| INVALID),
                b'\\' => {
                    let b = *self.bytes.get(self.pos).ok_or(INVALID)?;
                    self.pos += 1;
                    match b {
                        b'"' | b'\\' | b'/' => out.push(b),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'u' => {
                            let mut n = self.hex()?;
                            if (0xd800..=0xdbff).contains(&n) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(INVALID);
                                }
                                self.pos += 2;
                                let low = self.hex()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(INVALID);
                                }
                                n = 0x10000 + ((n - 0xd800) << 10) + low - 0xdc00;
                            }
                            let c = char::from_u32(n).ok_or(INVALID)?;
                            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                        }
                        _ => return Err(INVALID),
                    }
                }
                0..=31 => return Err(INVALID),
                _ => out.push(b),
            }
        }
    }
    fn digits(&mut self) -> Result<()> {
        let start = self.pos;
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
            self.pos += 1;
        }
        if start == self.pos {
            Err(INVALID)
        } else {
            Ok(())
        }
    }
    fn value(&mut self, depth: usize) -> Result<Json> {
        if depth > 64 {
            return Err(INVALID);
        }
        self.ws();
        match self.bytes.get(self.pos) {
            Some(b'"') => self.string().map(Json::String),
            Some(b'{') => {
                self.pos += 1;
                let mut map = BTreeMap::new();
                if self.take(b'}') {
                    return Ok(Json::Object(map));
                }
                loop {
                    let key = self.string()?;
                    if !self.take(b':') {
                        return Err(INVALID);
                    }
                    if map.insert(key, self.value(depth + 1)?).is_some() {
                        return Err(INVALID);
                    }
                    if self.take(b'}') {
                        return Ok(Json::Object(map));
                    }
                    if !self.take(b',') {
                        return Err(INVALID);
                    }
                }
            }
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                if self.take(b']') {
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if self.take(b']') {
                        return Ok(Json::Array(items));
                    }
                    if !self.take(b',') {
                        return Err(INVALID);
                    }
                }
            }
            Some(b'n' | b't' | b'f') => {
                for (s, v) in [
                    ("null", Json::Null),
                    ("true", Json::Bool(true)),
                    ("false", Json::Bool(false)),
                ] {
                    if self.bytes[self.pos..].starts_with(s.as_bytes()) {
                        self.pos += s.len();
                        return Ok(v);
                    }
                }
                Err(INVALID)
            }
            Some(b'-' | b'0'..=b'9') => {
                let start = self.pos;
                if self.bytes[self.pos] == b'-' {
                    self.pos += 1;
                }
                match self.bytes.get(self.pos) {
                    Some(b'0') => self.pos += 1,
                    Some(b'1'..=b'9') => self.digits()?,
                    _ => return Err(INVALID),
                }
                if self.bytes.get(self.pos) == Some(&b'.') {
                    self.pos += 1;
                    self.digits()?;
                }
                if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
                    self.pos += 1;
                    if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                        self.pos += 1;
                    }
                    self.digits()?;
                }
                Ok(Json::Number(
                    std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| INVALID)?
                        .into(),
                ))
            }
            _ => Err(INVALID),
        }
    }
}
pub(crate) fn parse(bytes: &[u8]) -> Result<Json> {
    let mut p = Parser { bytes, pos: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.pos == bytes.len() {
        Ok(v)
    } else {
        Err(INVALID)
    }
}
fn read_json(reader: impl Read) -> Result<Json> {
    let mut bytes = Vec::new();
    reader
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    parse(&bytes)
}

#[derive(Clone, Copy, PartialEq)]
enum Host {
    Agy,
    Codex,
}
fn output(host: Host, pre_tool: bool, result: Result<Option<Json>>) -> String {
    if !pre_tool && host == Host::Codex {
        return match result {
            Ok(_) => "{\"continue\":true}".into(),
            Err(reason) => format!("{{\"decision\":\"block\",\"reason\":{}}}", quote(reason)),
        };
    }
    match (host, result) {
        (Host::Agy, Err(reason)) => {
            format!("{{\"decision\":\"deny\",\"reason\":{}}}", quote(reason))
        }
        (Host::Agy, Ok(None)) => "{\"decision\":\"allow\"}".into(),
        (Host::Agy, Ok(Some(v))) => {
            format!("{{\"decision\":\"allow\",\"overwrite\":{}}}", v.encode())
        }
        (Host::Codex, result) => {
            let fields = match result {
                Err(reason) => format!(
                    "\"permissionDecision\":\"deny\",\"permissionDecisionReason\":{}",
                    quote(reason)
                ),
                Ok(None) => "\"permissionDecision\":\"allow\"".into(),
                Ok(Some(v)) => format!(
                    "\"permissionDecision\":\"allow\",\"updatedInput\":{}",
                    v.encode()
                ),
            };
            format!("{{\"hookSpecificOutput\":{{\"hookEventName\":\"PreToolUse\",{fields}}}}}")
        }
    }
}
/// Hook failures are data, never a nonzero process exit status.
pub fn run(args: &[String], out: &mut impl Write) -> i32 {
    let host = if args.windows(2).any(|v| v[0] == "--host" && v[1] == "codex") {
        Host::Codex
    } else {
        Host::Agy
    };
    let mut pre_tool = true;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let event = read_json(io::stdin().lock())?;
        pre_tool = event
            .get("hook_event_name")
            .or_else(|| event.get("hookEventName"))
            .and_then(|v| v.string().ok())
            .is_none_or(|name| name == "PreToolUse");
        let mut state_path = None;
        let mut has_host = false;
        let mut i = 0;
        while i < args.len() {
            let val = args.get(i + 1).ok_or(INVALID)?;
            match args[i].as_str() {
                "--host" if !has_host && matches!(val.as_str(), "agy" | "codex") => has_host = true,
                "--state-file" if state_path.is_none() && !val.trim().is_empty() => {
                    state_path = Some(PathBuf::from(val))
                }
                _ => return Err(INVALID),
            }
            i += 2;
        }
        if !has_host {
            return Err(INVALID);
        }
        let path = state_path
            .or_else(|| env::var_os("WORKERNEL_HOOK_STATE_FILE").map(PathBuf::from))
            .ok_or(STATE)?;
        let state = read_json(fs::File::open(path).map_err(|_| STATE)?).map_err(|_| STATE)?;
        evaluate(host, &event, &state)
    }))
    .unwrap_or(Err("INTERNAL_ERROR: hook evaluation failed"));
    let _ = writeln!(out, "{}", output(host, pre_tool, result));
    0
}
fn fork(value: &Json) -> bool {
    match value {
        Json::Object(v) => v.iter().any(|(k, v)| {
            let inheritance = matches!(
                k.as_str(),
                "fork"
                    | "fork_session"
                    | "forkSession"
                    | "inherit_context"
                    | "inheritContext"
                    | "fork_from"
                    | "forkFrom"
            );
            let disabled = matches!(v, Json::Bool(false) | Json::Null)
                || matches!(v, Json::String(s) if s.is_empty() || s == "false");
            (inheritance && !disabled) || fork(v)
        }),
        Json::Array(v) => v.iter().any(fork),
        _ => false,
    }
}
fn flag(state: &Json, name: &str) -> Result<bool> {
    match state.get(name) {
        Some(Json::Bool(v)) => Ok(*v),
        None => Ok(false),
        _ => Err(STATE),
    }
}
fn evaluate(host: Host, event: &Json, state: &Json) -> Result<Option<Json>> {
    event.object()?;
    if let (Some(a), Some(b)) = (event.get("hook_event_name"), event.get("hookEventName")) {
        if a.string()? != b.string()? {
            return Err(INVALID);
        }
    }
    let native = host == Host::Agy
        && (event.get("conversationId").is_some() || event.get("toolCall").is_some());
    // Reject mixed encodings instead of interpreting ambiguous identities or inputs.
    if native
        && ["session_id", "tool_name", "tool_input"]
            .iter()
            .any(|k| event.get(k).is_some())
    {
        return Err(INVALID);
    }
    let session_id = event.text(if native {
        "conversationId"
    } else {
        "session_id"
    })?;
    let sessions = state
        .get("sessions")
        .ok_or(STATE)?
        .object()
        .map_err(|_| STATE)?;
    let session = sessions
        .get(session_id)
        .ok_or("UNBOUND_SESSION: session has no binding")?;
    session.object().map_err(|_| STATE)?;
    let track = session.text("track").map_err(|_| STATE)?;
    let attempt = session.text("attempt_id").map_err(|_| STATE)?;
    let box_dir = session.text("box_dir").map_err(|_| STATE)?;
    let roots = session
        .get("allowed_roots")
        .ok_or(STATE)?
        .array()
        .map_err(|_| STATE)?;
    if roots.is_empty() {
        return Err(STATE);
    }
    for root in roots {
        let root = root.string().map_err(|_| STATE)?;
        if root.contains('\0') || !Path::new(root).is_absolute() {
            return Err(STATE);
        }
    }
    let active_room = flag(session, "active_room")?;
    let active_file_io = flag(session, "active_file_io")?;
    if fork(event) {
        return Err("FORK_NOT_ALLOWED: context inheritance is forbidden");
    }
    let mode = session.text("isolation_mode").map_err(|_| STATE)?;
    if track == "test" && mode != "workernel_managed" {
        return Err("TRACK_A_REQUIRES_WORKERNEL_MANAGED: use workernel_managed");
    }
    if !matches!(
        mode,
        "workernel_managed" | "native_tamed" | "native_trusted"
    ) {
        return Err(STATE);
    }
    let event_name = event
        .get("hook_event_name")
        .or_else(|| event.get("hookEventName"))
        .ok_or(INVALID)?
        .string()?;
    match (host, event_name) {
        (Host::Codex, "SubagentStart" | "SubagentStop")
        | (Host::Agy, "SessionStart" | "PostToolUse" | "Stop") => return Ok(None),
        (_, "PreToolUse") => {}
        _ => return Err(INVALID),
    }
    let (name, input) = if native {
        let call = event.get("toolCall").ok_or(INVALID)?;
        (call.text("name")?, call.get("args").ok_or(INVALID)?)
    } else {
        (
            event.text("tool_name")?,
            event.get("tool_input").ok_or(INVALID)?,
        )
    };
    input.object()?;
    match name {
        "run_command" | "bash" | "shell" | "exec_command" => {
            if active_file_io {
                return Err("ACTIVE_FILE_IO_SHELL_BLOCKED: file I/O is active");
            }
            rewrite(input, box_dir, attempt).map(Some)
        }
        "read_file" | "write_file" | "edit_file" | "list_dir" | "list_directory" | "glob"
        | "grep" => {
            check_paths(event, input, roots, track, name)?;
            if active_room {
                return Err("ACTIVE_ROOM_FILE_IO_BLOCKED: execution room is active");
            }
            Ok(None)
        }
        _ => Err("UNKNOWN_TOOL: tool is not admitted"),
    }
}

fn absolute(raw: &str, cwd: &Path) -> Result<PathBuf> {
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(INVALID);
    }
    let expanded = if raw == "~" || raw.starts_with("~/") {
        PathBuf::from(env::var_os("HOME").ok_or(INVALID)?)
            .join(raw.strip_prefix("~/").unwrap_or(""))
    } else if raw == "$COCO_HOME" || raw.starts_with("$COCO_HOME/") {
        PathBuf::from(env::var_os("COCO_HOME").ok_or(INVALID)?)
            .join(raw.strip_prefix("$COCO_HOME/").unwrap_or(""))
    } else {
        PathBuf::from(raw)
    };
    let path = if expanded.is_absolute() {
        expanded
    } else {
        cwd.join(expanded)
    };
    if !path.is_absolute() {
        return Err(INVALID);
    }
    Ok(path)
}
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(part.as_os_str()),
        }
    }
    out
}
// Resolve each component BEFORE processing '..'; nonexistent leaf paths are valid write targets.
fn resolve(path: &Path, hops: usize) -> Result<PathBuf> {
    if hops > 40 {
        return Err(SCOPE);
    }
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => {
                out.push(part.as_os_str());
                match fs::symlink_metadata(&out) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        let target = fs::read_link(&out).map_err(|_| SCOPE)?;
                        out.pop();
                        out = resolve(&out.join(target), hops + 1)?;
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(_) => return Err(SCOPE),
                }
            }
        }
    }
    Ok(out)
}
fn lower(path: &Path) -> Result<String> {
    path.to_str().map(str::to_lowercase).ok_or(INVALID)
}
fn sensitive(path: &Path, scan: bool, protected: &[PathBuf]) -> Result<bool> {
    let s = lower(path)?.replace('\\', "/");
    let parts: Vec<_> = s.split('/').collect();
    Ok(parts.iter().any(|p| {
        *p == ".git"
            || (p.starts_with("transcript") && p.ends_with(".jsonl"))
            || (scan && matches!(*p, ".codex" | "brain"))
    }) || protected
        .iter()
        .any(|p| lower(p).is_ok_and(|root| Path::new(&s).starts_with(root))))
}
fn check_paths(event: &Json, input: &Json, roots: &[Json], track: &str, tool: &str) -> Result<()> {
    let cwd = PathBuf::from(event.text("cwd")?);
    if !cwd.is_absolute() {
        return Err(INVALID);
    }
    let home = PathBuf::from(env::var_os("HOME").ok_or(INVALID)?);
    let mut protected = Vec::new();
    for suffix in [
        ".agents/.coco",
        ".codex/sessions",
        ".gemini/antigravity-cli/brain",
        ".gemini/antigravity/brain",
        ".ssh",
        ".config/gh",
    ] {
        let p = home.join(suffix);
        protected.push(normalize(&p));
        protected.push(resolve(&p, 0)?);
    }
    if let Some(p) = env::var_os("COCO_HOME") {
        let p = absolute(p.to_str().ok_or(INVALID)?, &cwd)?;
        protected.push(normalize(&p));
        protected.push(resolve(&p, 0)?);
    }
    let scan = matches!(tool, "list_dir" | "list_directory" | "glob" | "grep");
    let mut targets = Vec::new();
    for key in [
        "path",
        "Path",
        "file_path",
        "AbsolutePath",
        "DirectoryPath",
        "SearchPath",
        "TargetFile",
        "filePath",
        "dir",
        "directory",
    ] {
        if let Some(v) = input.get(key) {
            targets.push(absolute(v.string()?, &cwd)?);
        }
    }
    if let Some(paths) = input.get("paths") {
        for path in paths.array()? {
            targets.push(absolute(path.string()?, &cwd)?);
        }
    }
    if tool == "glob" {
        if let Some(v) = input.get("pattern") {
            let base = targets.first().unwrap_or(&cwd);
            targets.push(absolute(v.string()?, base)?);
        }
    }
    if targets.is_empty() {
        return Err(INVALID);
    }
    let paths: Vec<_> = targets
        .iter()
        .map(|p| Ok((normalize(p), resolve(p, 0)?)))
        .collect::<Result<_>>()?;
    for (lexical, resolved) in &paths {
        if sensitive(lexical, scan, &protected)? || sensitive(resolved, scan, &protected)? {
            return Err(SENSITIVE);
        }
    }
    let mut allowed = Vec::new();
    for root in roots {
        let path = PathBuf::from(root.string().map_err(|_| STATE)?);
        if !path.is_absolute() {
            return Err(STATE);
        }
        allowed.push((normalize(&path), resolve(&path, 0)?));
    }
    for (lexical, resolved) in &paths {
        check_scope(lexical, resolved, &allowed, track, scan)?;
    }
    if scan {
        // A scan also targets descendants. Inspect the literal prefix of glob patterns,
        // conservatively rejecting any subtree containing protected or escaping paths.
        let mut pending = Vec::new();
        for target in &targets {
            let mut prefix = PathBuf::new();
            let mut wildcard = false;
            for component in target.components() {
                if component
                    .as_os_str()
                    .to_string_lossy()
                    .contains(['*', '?', '[', '{'])
                {
                    wildcard = true;
                }
                if wildcard {
                    if component == Component::ParentDir {
                        return Err(SCOPE);
                    }
                } else {
                    prefix.push(component.as_os_str());
                }
            }
            pending.push(prefix);
        }
        let mut visited = BTreeSet::new();
        let mut inspected = 0;
        while let Some(path) = pending.pop() {
            // Bound work on untrusted recursive requests; exhaustion never allows a scan.
            inspected += 1;
            if inspected > 8192 {
                return Err("SCAN_LIMIT: scan cannot be safely bounded");
            }
            let lexical = normalize(&path);
            let resolved = resolve(&path, 0)?;
            if sensitive(&lexical, true, &protected)? || sensitive(&resolved, true, &protected)? {
                return Err(SENSITIVE);
            }
            check_scope(&lexical, &resolved, &allowed, track, true)?;
            if !visited.insert(resolved.clone()) {
                continue;
            }
            match fs::metadata(&resolved) {
                Ok(meta) if meta.is_dir() => {
                    for entry in fs::read_dir(&resolved).map_err(|_| SCOPE)? {
                        let entry = entry.map_err(|_| SCOPE)?;
                        pending.push(path.join(entry.file_name()));
                        if pending.len() > 8192 {
                            return Err("SCAN_LIMIT: scan cannot be safely bounded");
                        }
                    }
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err(SCOPE),
            }
        }
    }
    Ok(())
}
fn check_scope(
    lexical: &Path,
    resolved: &Path,
    allowed: &[(PathBuf, PathBuf)],
    track: &str,
    scan: bool,
) -> Result<()> {
    // Resolve the normalized lexical path separately so alias matching does not
    // erase the distinct lexical and symlink-aware checks for parent traversal.
    let canonical_lexical = resolve(lexical, 0)?;
    if !allowed.iter().any(|(a, b)| {
        (scan || (lexical != a && canonical_lexical != *b && resolved != b))
            && (lexical.starts_with(a) || canonical_lexical.starts_with(b))
            && resolved.starts_with(b)
    }) {
        return Err(SCOPE);
    }
    for p in [lexical, resolved] {
        let s = lower(p)?.replace('\\', "/");
        let parts: Vec<_> = s.split('/').collect();
        if track != "test" && parts.windows(2).any(|v| v == ["tests", "holdout"]) {
            return Err(SCOPE);
        }
    }
    Ok(())
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = ((chunk[0] as u32) << 16)
            | ((chunk.get(1).copied().unwrap_or(0) as u32) << 8)
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}
// Byte-form markers enforce the repository policy without embedding prohibited names.
fn check_provider_policy(text: &str) -> Result<()> {
    let folded = text.to_ascii_lowercase();
    for marker in [
        &[97, 110, 116, 104, 114, 111, 112, 105, 99][..],
        &[99, 108, 97, 117, 100, 101][..],
    ] {
        if folded.as_bytes().windows(marker.len()).any(|v| v == marker) {
            return Err("PROVIDER_NOT_ALLOWED: restricted provider reference");
        }
    }
    Ok(())
}
fn rewrite(input: &Json, box_dir: &str, attempt: &str) -> Result<Json> {
    for value in [input.encode().as_str(), box_dir, attempt] {
        check_provider_policy(value)?;
    }
    if !Path::new(box_dir).is_absolute() || box_dir.starts_with('-') || attempt.starts_with('-') {
        return Err(STATE);
    }
    let mut fields = input.object()?.clone();
    if ["shell", "executable", "args"]
        .iter()
        .any(|key| fields.contains_key(*key))
        || ["BypassSandbox", "bypass_sandbox"]
            .iter()
            .any(|key| matches!(fields.get(*key), Some(Json::Bool(true))))
    {
        return Err(INVALID);
    }
    let keys: Vec<_> = ["CommandLine", "command", "cmd", "argv"]
        .into_iter()
        .filter(|k| fields.contains_key(*k))
        .collect();
    if keys.len() != 1 {
        return Err(INVALID);
    }
    let key = keys[0];
    let value = fields.get(key).ok_or(INVALID)?;
    let argv = match value {
        Json::String(s) if !s.trim().is_empty() && !s.contains('\0') => Json::Array(vec![
            Json::String("/bin/sh".into()),
            Json::String("-c".into()),
            Json::String(s.clone()),
        ]),
        Json::Array(v) if !v.is_empty() => {
            for arg in v {
                if arg.string()?.contains('\0') {
                    return Err(INVALID);
                }
            }
            if v[0].string()?.is_empty() {
                return Err(INVALID);
            }
            value.clone()
        }
        _ => return Err(INVALID),
    };
    let encoded = base64(argv.encode().as_bytes());
    let command = [
        "workernel-box-run",
        "--box-dir",
        box_dir,
        "--attempt-id",
        attempt,
        "--cmd-b64",
        &encoded,
    ];
    let replacement = if matches!(value, Json::Array(_)) {
        Json::Array(command.iter().map(|s| Json::String((*s).into())).collect())
    } else {
        Json::String(
            command
                .iter()
                .map(|s| shell_quote(s))
                .collect::<Vec<_>>()
                .join(" "),
        )
    };
    fields.insert(key.into(), replacement);
    let rewritten = Json::Object(fields);
    check_provider_policy(&rewritten.encode())?;
    Ok(rewritten)
}
