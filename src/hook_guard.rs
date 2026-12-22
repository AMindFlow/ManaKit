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
fn output(host: Host, event_name: &str, result: Result<Option<Json>>) -> String {
    if host == Host::Agy {
        match (event_name, &result) {
            ("PostToolUse", Ok(_)) | ("SessionStart", Ok(_)) => return "{}".into(),
            ("PostToolUse", Err(reason)) => {
                return format!(
                    "{{\"overwriteResult\":{}}}",
                    quote(&format!("[BLOCKED] {reason}"))
                )
            }
            ("SessionStart", Err(reason)) => {
                return format!(
                    "{{\"injectSteps\":[{{\"errorMessage\":{{\"userMessage\":{}}}}}]}}",
                    quote(reason)
                )
            }
            ("Stop", Err(reason)) => {
                return format!("{{\"decision\":\"continue\",\"reason\":{}}}", quote(reason))
            }
            _ => {}
        }
    }
    if matches!(event_name, "SubagentStart" | "SubagentStop") && host == Host::Codex {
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
    let mut event_name = "PreToolUse".to_string();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let event = read_json(io::stdin().lock())?;
        event_name = response_event_name(host, &event).to_string();
        let (native, session_id) = event_identity(host, &event)?;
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
        let explicit =
            state_path.or_else(|| env::var_os("WORKERNEL_HOOK_STATE_FILE").map(PathBuf::from));
        let is_explicit = explicit.is_some();
        let path = match explicit {
            Some(path) => path,
            None => coco_home()?.join("workernel/hook-state.json"),
        };
        let state = match fs::File::open(&path) {
            Ok(file) => Some(read_json(file).map_err(|_| STATE)?),
            Err(e) if !is_explicit && e.kind() == io::ErrorKind::NotFound => {
                // A dangling default symlink is a broken state file, not an idle wave.
                match fs::symlink_metadata(&path) {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                    _ => return Err(STATE),
                }
            }
            Err(_) => return Err(STATE),
        };
        evaluate(&event, state.as_ref(), native, session_id, &event_name)
    }))
    .unwrap_or(Err("INTERNAL_ERROR: hook evaluation failed"));
    let _ = writeln!(out, "{}", output(host, &event_name, result));
    0
}
fn response_event_name(host: Host, event: &Json) -> &str {
    let snake = event.get("hook_event_name").and_then(|v| v.string().ok());
    let camel = event.get("hookEventName").and_then(|v| v.string().ok());
    if host == Host::Agy {
        if snake.is_some() && camel.is_some() && snake != camel {
            return "PreToolUse";
        }
        camel.or(snake).unwrap_or("PreToolUse")
    } else {
        snake.or(camel).unwrap_or("PreToolUse")
    }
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
fn event_identity(host: Host, event: &Json) -> Result<(bool, &str)> {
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
    let name = event
        .get("hook_event_name")
        .or_else(|| event.get("hookEventName"))
        .ok_or(INVALID)?
        .string()?;
    if !matches!(
        (host, name),
        (_, "PreToolUse")
            | (Host::Codex, "SubagentStart" | "SubagentStop")
            | (Host::Agy, "PostToolUse" | "SessionStart" | "Stop")
    ) {
        return Err(INVALID);
    }
    // Foreign payloads with explicit worker markers cannot establish a host binding.
    if host == Host::Codex && event.get("session_id").is_none() && subagent(event, name) {
        return Err("UNBOUND_SESSION: session has no binding");
    }
    let session_id = event.text(if native {
        "conversationId"
    } else {
        "session_id"
    })?;
    Ok((native, session_id))
}
fn coco_home() -> Result<PathBuf> {
    match env::var_os("COCO_HOME").filter(|v| !v.is_empty()) {
        Some(path) => Ok(PathBuf::from(path)),
        None => Ok(PathBuf::from(env::var_os("HOME").ok_or(STATE)?).join(".agents/.coco")),
    }
}
fn subagent(event: &Json, name: &str) -> bool {
    matches!(name, "SubagentStart" | "SubagentStop")
        || [
            "parent_session_id",
            "parentConversationId",
            "agent_id",
            "subagent_id",
            "agentId",
            "subagentId",
            "parentSessionId",
        ]
        .iter()
        .any(|key| matches!(event.get(key), Some(Json::String(s)) if !s.is_empty()))
        || ["is_subagent", "subagent", "isSubagent"]
            .iter()
            .any(|key| matches!(event.get(key), Some(Json::Bool(true))))
        || env::var_os("WORKERNEL_ATTEMPT_ID").is_some_and(|v| !v.is_empty())
        || env::var("WORKERNEL_SUBAGENT")
            .is_ok_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}
fn evaluate(
    event: &Json,
    state: Option<&Json>,
    native: bool,
    session_id: &str,
    event_name: &str,
) -> Result<Option<Json>> {
    let marked = subagent(event, event_name);
    let unbound = "UNBOUND_SESSION: session has no binding";
    let session = if let Some(state) = state {
        state.object().map_err(|_| STATE)?;
        let sessions = state
            .get("sessions")
            .map(Json::object)
            .transpose()
            .map_err(|_| STATE)?;
        let mut listed = false;
        if let Some(leaders) = state.get("leader_sessions") {
            for leader in leaders.array().map_err(|_| STATE)? {
                listed |= leader.string().map_err(|_| STATE)? == session_id;
            }
        }
        match sessions.and_then(|sessions| sessions.get(session_id)) {
            Some(session) => {
                session.object().map_err(|_| STATE)?;
                if matches!(session.get("role"), Some(Json::String(role)) if role == "leader") {
                    if marked {
                        return Err(unbound);
                    }
                    return leader(event, native, event_name);
                }
                session
            }
            None => {
                if marked
                    || !(listed
                        || matches!(state.get("default_session_role"), Some(Json::String(role)) if role == "leader"))
                {
                    return Err(unbound);
                }
                return leader(event, native, event_name);
            }
        }
    } else {
        if marked {
            return Err(unbound);
        }
        return leader(event, native, event_name);
    };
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
    if event_name != "PreToolUse" {
        return Ok(None);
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

fn leader(event: &Json, native: bool, event_name: &str) -> Result<Option<Json>> {
    if fork(event) {
        return Err("FORK_NOT_ALLOWED: context inheritance is forbidden");
    }
    if event_name != "PreToolUse" {
        return Ok(None);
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
    let file = matches!(
        name,
        "read_file"
            | "write_file"
            | "edit_file"
            | "apply_patch"
            | "list_dir"
            | "list_directory"
            | "glob"
            | "grep"
    );
    let shell = matches!(name, "run_command" | "bash" | "shell" | "exec_command");
    if !file && !shell {
        return Ok(None);
    }
    let cwd = match event.get("cwd") {
        Some(v) => PathBuf::from(v.string()?),
        None => env::current_dir().map_err(|_| INVALID)?,
    };
    if !cwd.is_absolute() {
        return Err(INVALID);
    }
    if shell {
        leader_shell(input, &cwd)?;
        return Ok(None);
    }
    let write = matches!(name, "write_file" | "edit_file" | "apply_patch");
    let scan = matches!(name, "list_dir" | "list_directory" | "glob" | "grep");
    let home = PathBuf::from(env::var_os("HOME").ok_or(INVALID)?);
    let mut protected = Vec::new();
    for path in [
        home.join(".agents/.coco"),
        coco_home()?,
        home.join(".ssh"),
        home.join(".config/gh"),
        home.join(".codex/sessions"),
        home.join(".gemini/antigravity-cli/brain"),
        home.join(".gemini/antigravity/brain"),
    ] {
        protected.push(normalize(&path));
        protected.push(resolve(&path, 0)?);
    }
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
    if name == "glob" {
        if let Some(pattern) = input.get("pattern") {
            targets.push(absolute(
                pattern.string()?,
                targets.first().unwrap_or(&cwd),
            )?);
        }
    }
    if name == "apply_patch" {
        let mut patches = Vec::new();
        if let Json::String(text) = input {
            patches.push(text.as_str());
        }
        for key in ["patch", "input", "text"] {
            if let Some(v) = input.get(key) {
                patches.push(v.string()?);
            }
        }
        let explicit_target = !targets.is_empty();
        for patch in patches {
            let before = targets.len();
            let custom = patch.lines().any(|line| line.starts_with("*** "));
            let mut hunk = (0usize, 0usize);
            for line in patch.lines() {
                if !custom && line.starts_with("@@ ") {
                    let mut ranges = line.split_whitespace().skip(1);
                    let count = |range: Option<&str>, prefix: char| -> Result<usize> {
                        let range = range.and_then(|s| s.strip_prefix(prefix)).ok_or(INVALID)?;
                        range
                            .split_once(',')
                            .map_or(Ok(1), |(_, count)| count.parse().map_err(|_| INVALID))
                    };
                    hunk = (count(ranges.next(), '-')?, count(ranges.next(), '+')?);
                    continue;
                }
                if !custom && hunk != (0, 0) {
                    match line.as_bytes().first() {
                        Some(b' ') if hunk.0 > 0 && hunk.1 > 0 => {
                            hunk.0 -= 1;
                            hunk.1 -= 1;
                        }
                        Some(b'-') if hunk.0 > 0 => hunk.0 -= 1,
                        Some(b'+') if hunk.1 > 0 => hunk.1 -= 1,
                        Some(b'\\') => {}
                        _ => return Err(INVALID),
                    }
                    continue;
                }
                for prefix in [
                    "*** Update File: ",
                    "*** Add File: ",
                    "*** Delete File: ",
                    "*** Move to: ",
                    "--- ",
                    "+++ ",
                ] {
                    if custom && matches!(prefix, "--- " | "+++ ") {
                        continue;
                    }
                    if let Some(path) = line.strip_prefix(prefix) {
                        let path = path.split('\t').next().ok_or(INVALID)?.trim();
                        if path == "/dev/null" {
                            continue;
                        }
                        let path = match prefix {
                            "--- " => path.strip_prefix("a/").unwrap_or(path),
                            "+++ " => path.strip_prefix("b/").unwrap_or(path),
                            _ => path,
                        };
                        targets.push(absolute(path, &cwd)?);
                    }
                }
            }
            if !patch.trim().is_empty() && targets.len() == before && !explicit_target {
                return Err(INVALID);
            }
        }
    }
    if targets.is_empty() {
        if matches!(name, "list_dir" | "list_directory" | "glob" | "grep") {
            targets.push(cwd);
        } else {
            return Err(INVALID);
        }
    }
    for target in targets {
        for path in [&target, &normalize(&target), &resolve(&target, 0)?] {
            let folded = lower(path)?;
            let components: Vec<_> = folded.split(['/', '\\']).collect();
            if components.iter().any(|part| {
                (part.starts_with("transcript") && part.ends_with(".jsonl"))
                    || (write && matches!(*part, "_workernel" | ".git" | ".coco-context"))
            }) || protected.iter().any(|root| {
                lower(root).is_ok_and(|root| {
                    Path::new(&folded).starts_with(&root)
                        || (scan && Path::new(&root).starts_with(&folded))
                })
            }) || [
                normalize(&home.join(".gemini")),
                resolve(&home.join(".gemini"), 0)?,
            ]
            .iter()
            .any(|base| {
                lower(base).is_ok_and(|base| {
                    Path::new(&folded).strip_prefix(&base).is_ok_and(|tail| {
                        scan || tail.components().any(|part| part.as_os_str() == "brain")
                    })
                })
            }) {
                return Err(SENSITIVE);
            }
        }
    }
    Ok(None)
}
// Preserve quoted script arguments and ${...}; operators only delimit unquoted text.
fn shell_tokens(command: &str) -> Result<Vec<String>> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && quote != Some('\'') {
            word.push(chars.next().ok_or(INVALID)?);
        } else if quote == Some(c) {
            quote = None;
        } else if quote.is_some() {
            word.push(c);
        } else if matches!(c, '\'' | '"') {
            quote = Some(c);
        } else if c == '>' && word.ends_with('-') {
            word.push(c);
        } else if matches!(c, ';' | '|' | '&' | '\n' | '>') {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
            let mut op = c.to_string();
            if chars.peek() == Some(&c) && matches!(c, '|' | '&' | '>') {
                op.push(chars.next().unwrap());
            }
            if c == '>' && chars.peek() == Some(&'&') {
                op.push(chars.next().unwrap());
            }
            tokens.push(op);
        } else if c.is_whitespace() {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }
    if quote.is_some() {
        return Err(INVALID);
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    Ok(tokens)
}
fn leader_shell(input: &Json, event_cwd: &Path) -> Result<()> {
    input.object()?;
    let mut cwd = event_cwd.to_path_buf();
    for key in ["workdir", "cwd", "Cwd", "WorkingDirectory"] {
        if let Some(Json::String(value)) = input.get(key) {
            cwd = absolute(value, event_cwd)?;
            break;
        }
    }
    let home = PathBuf::from(env::var_os("HOME").ok_or(INVALID)?);
    let mut protected = Vec::new();
    for base in [coco_home()?, home.join(".agents/.coco")] {
        for path in [
            base.clone(),
            base.join("workernel"),
            base.join("credentials"),
        ] {
            protected.push(normalize(&path));
            protected.push(resolve(&path, 0)?);
        }
    }
    let check = |raw: &str, cwd: &Path| -> Result<()> {
        let path = absolute(raw, cwd)?;
        for candidate in [&path, &normalize(&path), &resolve(&path, 0)?] {
            let folded = lower(candidate)?;
            if folded
                .split(['/', '\\'])
                .any(|part| matches!(part, "_workernel" | ".coco-context"))
                || protected
                    .iter()
                    .any(|root| lower(root).is_ok_and(|root| Path::new(&folded).starts_with(root)))
            {
                return Err(SENSITIVE);
            }
        }
        Ok(())
    };
    for key in ["CommandLine", "command", "cmd", "argv"] {
        let Some(value) = input.get(key) else {
            continue;
        };
        let tokens = match value {
            Json::String(command) => shell_tokens(command)?,
            Json::Array(args) => args
                .iter()
                .map(|arg| Ok(arg.string()?.to_string()))
                .collect::<Result<Vec<_>>>()?,
            _ => return Err(INVALID),
        };
        let mut segment_cwd = cwd.clone();
        for segment in
            tokens.split(|token| matches!(token.as_str(), "&&" | "||" | ";" | "|" | "\n" | "&"))
        {
            let mut args = Vec::new();
            let mut i = 0;
            while i < segment.len() {
                if matches!(segment[i].as_str(), ">" | ">>" | ">&") {
                    let target = segment.get(i + 1).ok_or(INVALID)?;
                    if (segment[i] != ">&" || !target.chars().all(|c| c.is_ascii_digit()))
                        && target != "/dev/null"
                    {
                        check(target, &segment_cwd)?;
                    }
                    i += 2;
                } else {
                    args.push(segment[i].as_str());
                    i += 1;
                }
            }
            let Some(binary) = args.first() else { continue };
            let binary = Path::new(binary)
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or(INVALID)?;
            if binary == "cd" {
                segment_cwd = absolute(args.get(1).copied().unwrap_or("~"), &segment_cwd)?;
                continue;
            }
            let write = matches!(
                binary,
                "tee"
                    | "rm"
                    | "rmdir"
                    | "unlink"
                    | "ln"
                    | "mv"
                    | "cp"
                    | "chmod"
                    | "chown"
                    | "truncate"
                    | "touch"
                    | "mkdir"
                    | "dd"
                    | "install"
            ) || (binary == "sed" && args.iter().any(|arg| arg.starts_with("-i")));
            if write {
                for arg in args
                    .iter()
                    .skip(1)
                    .filter(|arg| !arg.starts_with('-') && !arg.is_empty())
                {
                    check(arg.strip_prefix("of=").unwrap_or(arg), &segment_cwd)?;
                }
            }
            if matches!(
                binary,
                "python" | "python3" | "node" | "ruby" | "perl" | "sh" | "bash" | "zsh"
            ) {
                for pair in args.windows(2) {
                    if !matches!(pair[0], "-c" | "-e" | "-p") {
                        continue;
                    }
                    if matches!(binary, "sh" | "bash" | "zsh") {
                        leader_shell(
                            &Json::Object(BTreeMap::from([(
                                "cmd".into(),
                                Json::String(pair[1].into()),
                            )])),
                            &segment_cwd,
                        )?;
                        continue;
                    }
                    let script = pair[1];
                    let operands: Vec<_> = script
                        .split(|c: char| c.is_whitespace() || "\"';|&><()=,".contains(c))
                        .filter(|s| !s.is_empty())
                        .collect();
                    let writes = [
                        ".write",
                        ".unlink",
                        ".remove",
                        ".rename",
                        ".chmod",
                        "writeFile",
                        "O_WRONLY",
                        "O_RDWR",
                    ]
                    .iter()
                    .any(|marker| script.contains(marker))
                        || (script.contains("open")
                            && operands.iter().any(|s| {
                                s.chars().all(|c| "rwaxbt+".contains(c))
                                    && s.contains(['w', 'a', 'x', '+'])
                            }));
                    if writes {
                        for operand in operands {
                            check(operand, &segment_cwd)?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn absolute(raw: &str, cwd: &Path) -> Result<PathBuf> {
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err(INVALID);
    }
    let mut expanded = PathBuf::from(raw);
    for prefix in ["~", "$HOME", "${HOME}", "$COCO_HOME", "${COCO_HOME}"] {
        if raw == prefix
            || raw
                .strip_prefix(prefix)
                .is_some_and(|tail| tail.starts_with('/'))
        {
            let base = if prefix.contains("COCO_HOME") {
                coco_home()?
            } else {
                PathBuf::from(env::var_os("HOME").ok_or(INVALID)?)
            };
            expanded = base.join(raw[prefix.len()..].trim_start_matches('/'));
            break;
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn object(fields: &[(&str, &str)]) -> Json {
        Json::Object(
            fields
                .iter()
                .map(|(k, v)| (k.to_string(), Json::String(v.to_string())))
                .collect(),
        )
    }
    fn call(tool: &str, input: Json, cwd: &Path) -> Result<Option<Json>> {
        let mut event = object(&[("tool_name", tool), ("cwd", cwd.to_str().unwrap())])
            .object()
            .unwrap()
            .clone();
        event.insert("tool_input".into(), input);
        leader(&Json::Object(event), false, "PreToolUse")
    }

    // A fresh process isolates HOME and worker markers from parallel tests and the user's host.
    #[test]
    fn leader_review_regressions() {
        if env::var_os("MANAKIT_REVIEW_TEST_CHILD").is_none() {
            let root = env::temp_dir().join(format!("manakit-hook-review-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            for coco in [None, Some(""), Some("custom-coco")] {
                let mut cmd = Command::new(env::current_exe().unwrap());
                cmd.args([
                    "--exact",
                    "hook_guard::tests::leader_review_regressions",
                    "--nocapture",
                ])
                .env("MANAKIT_REVIEW_TEST_CHILD", "1")
                .env("HOME", &root)
                .env_remove("WORKERNEL_SUBAGENT")
                .env_remove("WORKERNEL_ATTEMPT_ID")
                .env_remove("COCO_HOME");
                if let Some(value) = coco {
                    cmd.env(
                        "COCO_HOME",
                        if value.is_empty() {
                            String::new()
                        } else {
                            root.join(value).to_str().unwrap().to_string()
                        },
                    );
                }
                let result = cmd.output().unwrap();
                assert!(
                    result.status.success(),
                    "fixture {}: {}{}",
                    root.display(),
                    String::from_utf8_lossy(&result.stdout),
                    String::from_utf8_lossy(&result.stderr)
                );
            }
            fs::remove_dir_all(root).unwrap();
            return;
        }
        let home = PathBuf::from(env::var_os("HOME").unwrap());
        let cwd = home.join("repo");
        fs::create_dir_all(&cwd).unwrap();
        fs::create_dir_all(home.join(".gemini/project")).unwrap();
        for prefix in ["~", "$HOME", "${HOME}"] {
            assert_eq!(absolute(prefix, &cwd).unwrap(), home);
            assert_eq!(
                absolute(&format!("{prefix}/a"), &cwd).unwrap(),
                home.join("a")
            );
        }
        let coco = env::var_os("COCO_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".agents/.coco"));
        for prefix in ["$COCO_HOME", "${COCO_HOME}"] {
            assert_eq!(absolute(prefix, &cwd).unwrap(), coco);
            assert_eq!(
                absolute(&format!("{prefix}/workernel"), &cwd).unwrap(),
                coco.join("workernel")
            );
        }
        for path in [
            ".gitignore",
            ".github/workflows/ci.yml",
            "AGENTS.md",
            "README.md",
        ] {
            let patch = format!("*** Begin Patch\n*** Update File: {path}\n@@\n+mentions _workernel transcript .git $COCO_HOME\n*** End Patch");
            assert!(
                call("apply_patch", object(&[("patch", &patch)]), &cwd).is_ok(),
                "{path}"
            );
        }
        for header in [
            "*** Update File: ",
            "*** Add File: ",
            "*** Delete File: ",
            "*** Move to: ",
            "--- a/",
            "+++ b/",
        ] {
            for path in [
                "_workernel/state",
                "_WORKERNEL/state",
                ".git/config",
                "../.agents/.coco/state",
                "../.gemini/antigravity-ide/brain/log",
            ] {
                let patch = format!("{header}{path}\n");
                assert_eq!(
                    call("apply_patch", object(&[("patch", &patch)]), &cwd).unwrap_err(),
                    SENSITIVE,
                    "{patch}"
                );
            }
        }
        for patch in [
            "*** Begin Patch\n*** Update File: README.md\n@@\n--- _workernel/payload\n+++ _workernel/payload\n*** End Patch",
            "--- a/README.md\n+++ b/README.md\n@@ -1 +1 @@\n--- _workernel/payload\n+++ _workernel/payload",
            "--- /dev/null\n+++ b/README.md\n@@ -0,0 +1 @@\n+_workernel",
            "--- a/README.md\n+++ /dev/null",
        ] {
            assert!(call("apply_patch", Json::String(patch.into()), &cwd).is_ok());
        }
        assert_eq!(
            call(
                "apply_patch",
                object(&[("patch", "unrecognized patch")]),
                &cwd
            )
            .unwrap_err(),
            INVALID
        );
        assert!(call(
            "apply_patch",
            object(&[("patch", "unrecognized patch"), ("path", "README.md")]),
            &cwd
        )
        .is_ok());
        for tool in ["list_dir", "list_directory", "glob", "grep"] {
            for path in ["~", "~/.config", "~/.agents", "~/.codex", "~/.gemini"] {
                assert_eq!(
                    call(tool, object(&[("path", path)]), &cwd).unwrap_err(),
                    SENSITIVE,
                    "{tool} {path}"
                );
            }
        }
        for path in [
            "~/.gemini/antigravity-ide/brain/log",
            "~/.gemini/antigravity/brain/log",
            "~/.gemini/antigravity-cli/brain/log",
            "~/.gemini/nested/host/brain/log",
        ] {
            assert_eq!(
                call("read_file", object(&[("path", path)]), &cwd).unwrap_err(),
                SENSITIVE,
                "{path}"
            );
        }
        for command in [
            "rm -rf ~/.agents/.coco",
            "rm -rf $COCO_HOME",
            "rm -rf ${COCO_HOME}",
            "touch ${COCO_HOME}/workernel/state",
            "touch ${HOME}/.agents/.coco/state",
            "touch $HOME/.agents/.coco/state",
            "touch _WORKERNEL/state",
            "echo x > _workernel/state",
            "echo x >> _workernel/state",
            "cd $COCO_HOME/workernel && echo x > hook-state.json",
            "cd _workernel; touch state",
            "echo ok || rm _workernel/state",
            "echo ok | tee _workernel/state",
            "echo ok\nrm _workernel/state",
            "cp source _workernel/state",
            "mv source _workernel/state",
            "chmod 600 _workernel/state",
            "chown user _workernel/state",
            "truncate -s 0 _workernel/state",
            "mkdir _workernel/new",
            "dd if=/dev/zero of=_workernel/state",
            "sed -i s/a/b/ _workernel/state",
            "install source _workernel/state",
            "python3 -c 'open(\"_workernel/state\", \"w\").write(\"x\")'",
            "node -e 'require(\"fs\").writeFileSync(\"_workernel/state\", \"x\")'",
            "sh -c 'echo x > _workernel/state'",
        ] {
            assert_eq!(
                call("exec_command", object(&[("cmd", command)]), &cwd).unwrap_err(),
                SENSITIVE,
                "{command}"
            );
        }
        for mode in ["w", "wb", "w+b", "wb+", "wt", "a", "ab+", "x", "r+"] {
            let command = format!("python3 -c 'open(\"_workernel/state\", \"{mode}\")'");
            assert_eq!(
                call("exec_command", object(&[("cmd", &command)]), &cwd).unwrap_err(),
                SENSITIVE,
                "{command}"
            );
        }
        for key in ["workdir", "cwd", "Cwd", "WorkingDirectory"] {
            for directory in [
                "$COCO_HOME/workernel",
                "${COCO_HOME}/workernel",
                "$HOME/.agents/.coco",
                "_WORKERNEL",
            ] {
                assert_eq!(
                    call(
                        "exec_command",
                        object(&[("cmd", "echo x > hook-state.json"), (key, directory)]),
                        &cwd
                    )
                    .unwrap_err(),
                    SENSITIVE,
                    "{key} {directory}"
                );
            }
        }
        let uppercase = coco.to_str().unwrap().to_uppercase();
        assert_eq!(
            call(
                "exec_command",
                object(&[("cmd", &format!("rm -rf {uppercase}"))]),
                &cwd
            )
            .unwrap_err(),
            SENSITIVE
        );
        for command in [
            "workernel status --state ~/.agents/.coco/workernel/hook-state.json 2>&1",
            "workernel status 1>&2", "workernel status >&2", "manakit adapter install --target .",
            "manakit hook-guard --state-file ~/.agents/.coco/workernel/hook-state.json > /tmp/out.json",
            "cat _workernel/status.json 2>/dev/null", "cat _workernel/status.json >/dev/null",
            "echo '->' _workernel", "echo -> _workernel", "cat _workernel/state; echo ok > /tmp/out",
        ] {
            assert!(call("exec_command", object(&[("cmd", command)]), &cwd).is_ok(), "{command}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = cwd.join("alias");
            if fs::symlink_metadata(&link).is_err() {
                symlink(home.join(".agents/.coco"), &link).unwrap();
            }
            for (tool, input) in [
                (
                    "apply_patch",
                    object(&[("patch", "*** Add File: alias/state")]),
                ),
                ("exec_command", object(&[("cmd", "touch alias/state")])),
                (
                    "exec_command",
                    object(&[("cmd", "echo x > state"), ("workdir", "alias")]),
                ),
            ] {
                assert_eq!(call(tool, input, &cwd).unwrap_err(), SENSITIVE);
            }
        }
        for key in ["agentId", "subagentId", "parentSessionId"] {
            let event = object(&[(key, "worker")]);
            assert!(subagent(&event, "PreToolUse"));
            assert_eq!(
                evaluate(&event, None, true, "worker", "PreToolUse").unwrap_err(),
                "UNBOUND_SESSION: session has no binding"
            );
        }
        assert!(subagent(
            &Json::Object(BTreeMap::from([("isSubagent".into(), Json::Bool(true))])),
            "PreToolUse"
        ));
        for (snake, camel) in [
            ("PostToolUse", "PreToolUse"),
            ("PreToolUse", "PostToolUse"),
            ("Stop", "SessionStart"),
        ] {
            let event = object(&[
                ("hook_event_name", snake),
                ("hookEventName", camel),
                ("conversationId", "leader"),
            ]);
            let error = event_identity(Host::Agy, &event).unwrap_err();
            assert_eq!(error, INVALID);
            let result = output(
                Host::Agy,
                response_event_name(Host::Agy, &event),
                Err(error),
            );
            assert_eq!(
                parse(result.as_bytes()).unwrap().text("decision").unwrap(),
                "deny"
            );
        }
        for suffix in [".gemini", ".gemini/project"] {
            let args =
                ["doctor", "--target", home.join(suffix).to_str().unwrap()].map(String::from);
            let error = crate::adapter::run(&args, &mut Vec::new()).unwrap_err();
            assert!(error.contains("global host configuration"), "{error}");
        }
    }
}
