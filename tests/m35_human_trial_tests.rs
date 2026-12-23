//! Independent M3.5 integration, security, and template tests for AMindFlow/ManaKit:
//! - AGY native plugin bundle layout & doctor validation (`MK-ADAPT-001`, `MK-ADAPT-003`)
//! - Codex project-level `.codex/config.toml` discovery, conflict protection & doctor (`MK-ADAPT-002`, `MK-ADAPT-003`)
//! - AGY strict protojson wire outputs for `SessionStart` / `PostToolUse` / `Stop` / `PreToolUse` (`MK-HOOK-001`)
//! - Leader main-session non-lockout + control-plane guardrails vs controlled subagent Fail-Closed (`MK-HOOK-002`, `MK-HOOK-003`)
//! - Four-Layer Two-Speed Knowledge Sync templates & check gates (`MK-SYNC-001..003`)
//!
//! Pure Rust `std` only (zero external crates). Strict MITNC-1.0 compliance.
//! Every test runs inside an isolated `/tmp/manakit-m35-test-*` sandbox with
//! overridden `HOME` and `COCO_HOME` and verifies `~/Documents/CoCo/Vault` is not pre-created.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MANAKIT_BIN: &str = env!("CARGO_BIN_EXE_manakit");

static NEXT_SANDBOX_ID: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Isolated Sandbox & Command Execution Helpers
// ============================================================================

struct TestSandbox {
    root: PathBuf,
    home: PathBuf,
    coco_home: PathBuf,
    bin_dir: PathBuf,
}

impl TestSandbox {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = NEXT_SANDBOX_ID.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root =
            PathBuf::from("/tmp").join(format!("manakit-m35-test-{label}-{pid}-{nanos}-{seq}"));
        let home = root.join("home");
        let coco_home = root.join("coco-home");
        let bin_dir = root.join("bin");
        fs::create_dir_all(&home).unwrap_or_else(|e| {
            panic!("failed to create sandbox home {}: {e}", home.display());
        });
        fs::create_dir_all(&coco_home).unwrap_or_else(|e| {
            panic!(
                "failed to create sandbox coco_home {}: {e}",
                coco_home.display()
            );
        });
        fs::create_dir_all(&bin_dir).unwrap_or_else(|e| {
            panic!("failed to create sandbox bin {}: {e}", bin_dir.display());
        });
        Self {
            root,
            home,
            coco_home,
            bin_dir,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn default_private_vault(&self) -> PathBuf {
        self.home.join("Documents").join("CoCo").join("Vault")
    }

    fn manakit_cmd(&self) -> Command {
        let mut cmd = Command::new(MANAKIT_BIN);
        cmd.env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "ManaKit M35 Test")
            .env("GIT_AUTHOR_EMAIL", "manakit-m35-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "ManaKit M35 Test")
            .env("GIT_COMMITTER_EMAIL", "manakit-m35-test@example.invalid")
            .env_remove("COCO_VAULT_DIR")
            .env_remove("COCO_LOCAL_PRIVATE_VAULT_DIR")
            .env_remove("WORKERNEL_HOOK_STATE_FILE")
            .env_remove("WORKERNEL_SUBAGENT")
            .env_remove("WORKERNEL_ATTEMPT_ID");
        cmd
    }

    fn run_manakit<I, S>(&self, args: I) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        cmd.args(args);
        run_command(cmd)
    }

    fn run_manakit_with_path<I, S>(&self, args: I, extra_path_dir: &Path) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        let mut paths = vec![extra_path_dir.to_path_buf()];
        if let Some(parent) = Path::new(MANAKIT_BIN).parent() {
            paths.push(parent.to_path_buf());
        }
        if let Some(existing) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&existing));
        }
        let joined = std::env::join_paths(paths).expect("join PATH entries");
        cmd.env("PATH", joined);
        cmd.args(args);
        run_command(cmd)
    }

    fn run_manakit_stdin<I, S>(&self, args: I, stdin_data: &str) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        cmd.args(args);
        run_command_with_stdin(cmd, stdin_data.as_bytes())
    }

    fn run_manakit_stdin_env<I, S>(
        &self,
        args: I,
        stdin_data: &str,
        envs: &[(&str, Option<OsString>)],
    ) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        for (k, v) in envs {
            match v {
                Some(val) => {
                    cmd.env(k, val);
                }
                None => {
                    cmd.env_remove(k);
                }
            }
        }
        cmd.args(args);
        run_command_with_stdin(cmd, stdin_data.as_bytes())
    }

    fn assert_no_lazy_private_vault(&self) {
        assert!(
            !self.default_private_vault().exists(),
            "lazy local_private_vault_path must NOT be pre-created at {}",
            self.default_private_vault().display()
        );
    }

    fn init_governed_repo(&self, rel: &str, project_name: &str, lang: &str) -> PathBuf {
        let repo = self.path(rel);
        fs::create_dir_all(&repo).expect("create repo dir");
        self.run_manakit([
            OsStr::new("init"),
            OsStr::new("--target"),
            repo.as_os_str(),
            OsStr::new("--project-name"),
            OsStr::new(project_name),
            OsStr::new("--project-type"),
            OsStr::new("cli"),
            OsStr::new("--project-description"),
            OsStr::new("Isolated M3.5 test repository"),
            OsStr::new("--documentation-language"),
            OsStr::new(lang),
            OsStr::new("--tech-stack"),
            OsStr::new("Rust (std)"),
            OsStr::new("--tech-stack-approved"),
            OsStr::new("--no-git-init"),
        ])
        .assert_success("manakit init governed repo");
        repo
    }

    fn init_cloud_vault(&self, rel: &str, project_slug: Option<&str>) -> PathBuf {
        let vault = self.path(rel);
        let mut args: Vec<OsString> = vec![
            OsString::from("vault"),
            OsString::from("init"),
            OsString::from("--vault"),
            vault.as_os_str().to_os_string(),
        ];
        if let Some(slug) = project_slug {
            args.push(OsString::from("--new-project"));
            args.push(OsString::from(slug));
        }
        self.run_manakit(&args).assert_success("manakit vault init");
        vault
    }

    fn create_dummy_executable(&self, name: &str, sentinel_on_exec: Option<&Path>) -> PathBuf {
        let path = self.bin_dir.join(name);
        let body = match sentinel_on_exec {
            Some(sentinel) => format!(
                "#!/bin/sh\necho executed > \"{}\"\nexit 0\n",
                sentinel.display()
            ),
            None => "#!/bin/sh\nexit 0\n".to_string(),
        };
        write_file(&path, &body);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .expect("chmod 0755 dummy executable");
        }
        path
    }
}

impl Drop for TestSandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct CmdResult {
    success: bool,
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CmdResult {
    fn combined(&self) -> String {
        format!(
            "exit={:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.code, self.stdout, self.stderr
        )
    }

    fn assert_success(&self, context: &str) {
        assert!(
            self.success,
            "{context} expected exit 0\n{}",
            self.combined()
        );
    }

    fn assert_failure(&self, context: &str) {
        assert!(
            !self.success,
            "{context} expected non-zero exit\n{}",
            self.combined()
        );
    }
}

fn run_command(mut cmd: Command) -> CmdResult {
    let output = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn command {cmd:?}: {e}"));
    CmdResult {
        success: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn run_command_with_stdin(mut cmd: Command, stdin_bytes: &[u8]) -> CmdResult {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .unwrap_or_else(|e| panic!("failed to spawn command {cmd:?}: {e}"));
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_bytes);
    }
    let output = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("failed waiting on command: {e}"));
    CmdResult {
        success: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|e| {
            panic!("failed to create parent dir {}: {e}", parent.display());
        });
    }
    fs::write(path, content).unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
}

fn forbidden_mitnc_tokens() -> [String; 2] {
    [
        String::from_utf8(vec![99, 108, 97, 117, 100, 101]).expect("valid ascii"),
        String::from_utf8(vec![97, 110, 116, 104, 114, 111, 112, 105, 99]).expect("valid ascii"),
    ]
}

fn assert_mitnc_clean(content: &str, context: &str) {
    let lower = content.to_ascii_lowercase();
    for token in forbidden_mitnc_tokens() {
        assert!(
            !lower.contains(&token),
            "MITNC-1.0 violation in {context}: forbidden vendor reference detected"
        );
    }
}

fn paths_equivalent(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => {
            let sa = a.to_string_lossy();
            let sb = b.to_string_lossy();
            let norm_a = sa.strip_prefix("/private").unwrap_or(&sa);
            let norm_b = sb.strip_prefix("/private").unwrap_or(&sb);
            norm_a == norm_b
        }
    }
}

// ============================================================================
// Pure-std JSON Parser, JSON Escaper, Base64 Decoder & Shell Word Splitter
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<JsonVal>),
    Object(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    fn as_object(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            JsonVal::Object(map) => Some(map),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Array(items) => Some(items),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Result<JsonVal, String> {
        let mut p = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let val = p.parse_value(0)?;
        p.skip_ws();
        if p.pos != p.bytes.len() {
            return Err(format!("trailing bytes at offset {}", p.pos));
        }
        Ok(val)
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, String> {
        if depth > 64 {
            return Err("JSON nesting depth exceeded".to_string());
        }
        match self.peek() {
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.expect_literal(b"true").map(|_| JsonVal::Bool(true)),
            Some(b'f') => self.expect_literal(b"false").map(|_| JsonVal::Bool(false)),
            Some(b'n') => self.expect_literal(b"null").map(|_| JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonVal::Number),
            other => Err(format!("unexpected byte {other:?} at offset {}", self.pos)),
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal at offset {}", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<String, String> {
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(format!("invalid number at offset {start}"));
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            let frac_start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(format!("invalid fraction at offset {start}"));
            }
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while matches!(self.bytes.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(format!("invalid exponent at offset {start}"));
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .map(ToString::to_string)
            .map_err(|e| e.to_string())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "truncated \\u escape".to_string())?;
        if !slice.iter().all(u8::is_ascii_hexdigit) {
            return Err("invalid hex in \\u escape".to_string());
        }
        let s = std::str::from_utf8(slice).map_err(|e| e.to_string())?;
        self.pos += 4;
        u16::from_str_radix(s, 16).map_err(|e| e.to_string())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(format!("expected '\"' at offset {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.parse_hex4()?;
                            let scalar = if (0xD800..=0xDBFF).contains(&first) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err("unpaired high surrogate".to_string());
                                }
                                self.pos += 2;
                                let second = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&second) {
                                    return Err("unpaired low surrogate".to_string());
                                }
                                0x10000
                                    + (((first as u32) - 0xD800) << 10)
                                    + ((second as u32) - 0xDC00)
                            } else {
                                first as u32
                            };
                            let ch = char::from_u32(scalar)
                                .ok_or_else(|| "invalid unicode scalar".to_string())?;
                            out.push(ch);
                        }
                        other => return Err(format!("invalid escape \\{other}")),
                    }
                }
                0x00..=0x1F => return Err(format!("unescaped control byte {b}")),
                _ => {
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.bytes[start..])
                        .map_err(|e| format!("invalid UTF-8: {e}"))?;
                    let ch = s.chars().next().ok_or_else(|| "empty utf8".to_string())?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Array(items));
                }
                other => return Err(format!("expected ',' or ']' got {other:?}")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1;
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(map));
        }
        loop {
            let key = self.parse_string()?;
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at offset {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            if map.insert(key, val).is_some() {
                return Err("duplicate JSON object key".to_string());
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Object(map));
                }
                other => return Err(format!("expected ',' or '}}' got {other:?}")),
            }
        }
    }
}

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\0'..='\u{001F}' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn base64_decode_strict(input: &str) -> Result<Vec<u8>, String> {
    let decode = |b: u8| -> Result<u32, String> {
        match b {
            b'A'..=b'Z' => Ok((b - b'A') as u32),
            b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            other => Err(format!("invalid base64 byte {other}")),
        }
    };
    if input.is_empty() || !input.len().is_multiple_of(4) {
        return Err(format!("invalid base64 length {}", input.len()));
    }
    let bytes = input.as_bytes();
    let chunks = bytes.len() / 4;
    let mut out = Vec::with_capacity(chunks * 3);
    for idx in 0..chunks {
        let q = &bytes[idx * 4..idx * 4 + 4];
        let padding = if q[2] == b'=' && q[3] == b'=' {
            2
        } else if q[3] == b'=' {
            1
        } else {
            0
        };
        if padding > 0 && idx != chunks - 1 {
            return Err("non-terminal base64 padding".to_string());
        }
        let a = decode(q[0])?;
        let b = decode(q[1])?;
        let c = if padding == 2 { 0 } else { decode(q[2])? };
        let d = if padding > 0 { 0 } else { decode(q[3])? };
        if (padding == 2 && (b & 0x0f) != 0) || (padding == 1 && (c & 0x03) != 0) {
            return Err("non-zero base64 padding bits".to_string());
        }
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if padding < 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if padding == 0 {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}

fn split_shell_words(input: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' {
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("unterminated escape in double quotes".to_string());
                }
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '\'' => {
                in_single = true;
                in_word = true;
            }
            '"' => {
                in_double = true;
                in_word = true;
            }
            '\\' => {
                in_word = true;
                if let Some(next) = chars.next() {
                    current.push(next);
                } else {
                    return Err("trailing backslash".to_string());
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            other => {
                in_word = true;
                current.push(other);
            }
        }
    }
    if in_single || in_double {
        return Err("unclosed quote in rewritten command".to_string());
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

// ============================================================================
// Hook-Guard & Doctor Assertion Helpers
// ============================================================================

#[derive(Clone, Copy, Debug)]
enum HookHost {
    Agy,
    Codex,
}

impl HookHost {
    fn as_flag(self) -> &'static str {
        match self {
            HookHost::Agy => "agy",
            HookHost::Codex => "codex",
        }
    }

    fn all() -> [HookHost; 2] {
        [HookHost::Agy, HookHost::Codex]
    }
}

fn find_doctor_host_object<'a>(
    root: &'a BTreeMap<String, JsonVal>,
    host: &str,
) -> Option<&'a BTreeMap<String, JsonVal>> {
    if let Some(hosts_obj) = root.get("hosts").and_then(JsonVal::as_object) {
        if let Some(obj) = hosts_obj.get(host).and_then(JsonVal::as_object) {
            return Some(obj);
        }
    }
    if let Some(hosts_arr) = root.get("hosts").and_then(JsonVal::as_array) {
        for item in hosts_arr {
            if let Some(obj) = item.as_object() {
                let name = obj
                    .get("host")
                    .or_else(|| obj.get("name"))
                    .and_then(JsonVal::as_str);
                if name == Some(host) {
                    return Some(obj);
                }
            }
        }
    }
    if let Some(obj) = root.get(host).and_then(JsonVal::as_object) {
        return Some(obj);
    }
    None
}

fn setup_attached_and_installed(
    sb: &TestSandbox,
    slug: &str,
    host: &str,
    sentinel_on_exec: Option<&Path>,
) -> (PathBuf, PathBuf, PathBuf) {
    let vault = sb.init_cloud_vault(&format!("vault-{slug}"), Some(slug));
    let repo = sb.init_governed_repo(&format!("repo-{slug}"), slug, "en");
    let dummy_mcp = sb.create_dummy_executable("workernel-mcp", sentinel_on_exec);

    sb.run_manakit([
        OsStr::new("attach"),
        OsStr::new("--repo"),
        repo.as_os_str(),
        OsStr::new("--project-slug"),
        OsStr::new(slug),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--privacy-tier"),
        OsStr::new("cloud-ok"),
        OsStr::new("--specs-authority"),
        OsStr::new("repo"),
    ])
    .assert_success("attach repo");

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new(host),
        OsStr::new("--target"),
        repo.as_os_str(),
        OsStr::new("--manakit-bin"),
        OsStr::new(MANAKIT_BIN),
        OsStr::new("--workernel-mcp-bin"),
        dummy_mcp.as_os_str(),
    ])
    .assert_success("adapter install");

    (repo, vault, dummy_mcp)
}

fn build_canonical_pretool(
    session_id: &str,
    cwd: &Path,
    tool_name: &str,
    tool_input_json: &str,
    extra_top_level: &str,
) -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":{},"cwd":{},"tool_name":{},"tool_input":{}{}}}"#,
        json_quote(session_id),
        json_quote(&cwd.to_string_lossy()),
        json_quote(tool_name),
        tool_input_json,
        extra_top_level
    )
}

fn build_agy_camel_pretool(
    conversation_id: &str,
    cwd: &Path,
    tool_name: &str,
    args_json: &str,
    extra_top_level: &str,
) -> String {
    format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":{},"cwd":{},"workspacePaths":[{}],"toolCall":{{"id":"toolu_m35","name":{},"args":{}}}{}}}"#,
        json_quote(conversation_id),
        json_quote(&cwd.to_string_lossy()),
        json_quote(&cwd.to_string_lossy()),
        json_quote(tool_name),
        args_json,
        extra_top_level
    )
}

fn parse_hook_json(res: &CmdResult, context: &str) -> BTreeMap<String, JsonVal> {
    assert_eq!(
        res.code,
        Some(0),
        "{context}: hook-guard MUST always exit 0\n{}",
        res.combined()
    );
    assert_mitnc_clean(&res.stdout, &format!("{context} stdout"));
    assert_mitnc_clean(&res.stderr, &format!("{context} stderr"));
    let parsed = JsonParser::parse(res.stdout.trim())
        .unwrap_or_else(|e| panic!("{context}: invalid JSON stdout ({e})\n{}", res.combined()));
    match parsed {
        JsonVal::Object(map) => map,
        other => panic!("{context}: expected JSON object, got {other:?}"),
    }
}

fn assert_pretool_allow_plain(host: HookHost, res: &CmdResult, context: &str) {
    let obj = parse_hook_json(res, &format!("[{host:?}] {context}"));
    match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Agy] {context}: expected decision == \"allow\", got {obj:?}"
            );
            assert!(
                !obj.contains_key("overwrite"),
                "[Agy] {context}: plain allow MUST NOT include `overwrite`: {obj:?}"
            );
            assert!(
                !obj.contains_key("reason"),
                "[Agy] {context}: plain allow MUST NOT include `reason`: {obj:?}"
            );
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: expected hookSpecificOutput object: {obj:?}")
                });
            assert_eq!(
                hso.get("hookEventName").and_then(JsonVal::as_str),
                Some("PreToolUse"),
                "[Codex] {context}: expected hookEventName == \"PreToolUse\": {obj:?}"
            );
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Codex] {context}: expected permissionDecision == \"allow\": {obj:?}"
            );
            assert!(
                !hso.contains_key("updatedInput"),
                "[Codex] {context}: plain allow MUST NOT include `updatedInput`: {obj:?}"
            );
        }
    }
}

fn assert_pretool_deny(
    host: HookHost,
    res: &CmdResult,
    expected_codes: &[&str],
    context: &str,
) -> String {
    let obj = parse_hook_json(res, &format!("[{host:?}] {context}"));
    let reason = match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("deny"),
                "[Agy] {context}: expected decision == \"deny\", got {obj:?}"
            );
            assert!(
                !obj.contains_key("overwrite"),
                "[Agy] {context}: deny must NOT include `overwrite`: {obj:?}"
            );
            obj.get("reason")
                .and_then(JsonVal::as_str)
                .unwrap_or_else(|| panic!("[Agy] {context}: deny missing `reason`: {obj:?}"))
                .to_string()
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: deny missing hookSpecificOutput: {obj:?}")
                });
            assert_eq!(
                hso.get("hookEventName").and_then(JsonVal::as_str),
                Some("PreToolUse"),
                "[Codex] {context}: expected hookEventName == \"PreToolUse\": {obj:?}"
            );
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("deny"),
                "[Codex] {context}: expected permissionDecision == \"deny\": {obj:?}"
            );
            assert!(
                !hso.contains_key("updatedInput"),
                "[Codex] {context}: deny must NOT include `updatedInput`: {obj:?}"
            );
            hso.get("permissionDecisionReason")
                .and_then(JsonVal::as_str)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: deny missing permissionDecisionReason: {obj:?}")
                })
                .to_string()
        }
    };
    assert!(
        !reason.trim().is_empty(),
        "[{host:?}] {context}: deny reason must not be empty"
    );
    if !expected_codes.is_empty() {
        assert!(
            expected_codes.iter().any(|code| reason.contains(code)),
            "[{host:?}] {context}: expected deny reason to contain one of {expected_codes:?}, got `{reason}`"
        );
    }
    reason
}

fn assert_pretool_rewrite_to_box_run(
    host: HookHost,
    res: &CmdResult,
    expected_box_dir: &Path,
    expected_attempt_id: &str,
    expected_original_cmd: &str,
    expected_split_argv: &[&str],
    context: &str,
) {
    let obj = parse_hook_json(res, &format!("[{host:?}] {context}"));
    let rewrite_obj = match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Agy] {context}: rewrite must have decision == \"allow\": {obj:?}"
            );
            obj.get("overwrite")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| panic!("[Agy] {context}: missing `overwrite` object: {obj:?}"))
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: missing hookSpecificOutput: {obj:?}")
                });
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Codex] {context}: rewrite must have permissionDecision == \"allow\": {obj:?}"
            );
            hso.get("updatedInput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| panic!("[Codex] {context}: missing `updatedInput`: {obj:?}"))
        }
    };

    let tokens: Vec<String> = ["CommandLine", "command", "cmd", "argv"]
        .iter()
        .find_map(|key| match rewrite_obj.get(*key) {
            Some(JsonVal::Str(s)) if s.contains("workernel-box-run") => {
                Some(split_shell_words(s).unwrap_or_else(|e| {
                    panic!("[{host:?}] {context}: failed parsing rewritten cmd `{s}`: {e}")
                }))
            }
            Some(JsonVal::Array(arr)) => arr
                .iter()
                .map(|v| v.as_str().map(ToString::to_string))
                .collect::<Option<Vec<String>>>()
                .filter(|v| {
                    v.first()
                        .is_some_and(|head| head.contains("workernel-box-run"))
                }),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "[{host:?}] {context}: rewrite object missing workernel-box-run: {rewrite_obj:?}"
            )
        });

    let mut box_dir_val = None;
    let mut attempt_id_val = None;
    let mut cmd_b64_val = None;
    let mut idx = 1;
    while idx < tokens.len() {
        let tok = tokens[idx].as_str();
        if let Some(val) = tok.strip_prefix("--box-dir=") {
            box_dir_val = Some(val.to_string());
        } else if tok == "--box-dir" {
            idx += 1;
            box_dir_val = tokens.get(idx).cloned();
        } else if let Some(val) = tok.strip_prefix("--attempt-id=") {
            attempt_id_val = Some(val.to_string());
        } else if tok == "--attempt-id" {
            idx += 1;
            attempt_id_val = tokens.get(idx).cloned();
        } else if let Some(val) = tok.strip_prefix("--cmd-b64=") {
            cmd_b64_val = Some(val.to_string());
        } else if tok == "--cmd-b64" {
            idx += 1;
            cmd_b64_val = tokens.get(idx).cloned();
        }
        idx += 1;
    }

    let got_box = box_dir_val.expect("rewritten cmd missing --box-dir");
    assert!(
        paths_equivalent(Path::new(&got_box), expected_box_dir),
        "[{host:?}] {context}: --box-dir mismatch: got `{got_box}`, expected `{}`",
        expected_box_dir.display()
    );
    assert_eq!(
        attempt_id_val.as_deref(),
        Some(expected_attempt_id),
        "[{host:?}] {context}: --attempt-id mismatch"
    );
    let cmd_b64 = cmd_b64_val.expect("rewritten cmd missing --cmd-b64");
    let decoded =
        String::from_utf8(base64_decode_strict(&cmd_b64).expect("valid base64 in --cmd-b64"))
            .expect("valid UTF-8 in --cmd-b64");
    let parsed = JsonParser::parse(&decoded).expect("valid JSON in --cmd-b64");
    let argv: Vec<&str> = parsed
        .as_array()
        .expect("--cmd-b64 JSON must be array")
        .iter()
        .map(|v| v.as_str().expect("argv elements must be strings"))
        .collect();
    let matches_direct = argv.as_slice() == expected_split_argv;
    let matches_shell_wrap = argv.len() == 3
        && matches!(
            argv[0],
            "sh" | "/bin/sh" | "zsh" | "/bin/zsh" | "bash" | "/bin/bash"
        )
        && matches!(argv[1], "-c" | "-lc")
        && argv[2] == expected_original_cmd;
    assert!(
        matches_direct || matches_shell_wrap,
        "[{host:?}] {context}: decoded argv `{argv:?}` does not match `{expected_original_cmd}`"
    );
}

fn assert_agy_session_start_allow(res: &CmdResult, context: &str) {
    let obj = parse_hook_json(res, context);
    assert!(
        obj.is_empty(),
        "{context}: AGY SessionStart allow MUST be exact empty JSON object `{{}}`, got {obj:?}"
    );
}

fn assert_agy_session_start_violation(res: &CmdResult, expected_codes: &[&str], context: &str) {
    let obj = parse_hook_json(res, context);
    assert_eq!(
        obj.len(),
        1,
        "{context}: AGY SessionStart violation must have only `injectSteps` key: {obj:?}"
    );
    assert!(
        !obj.contains_key("decision") && !obj.contains_key("reason"),
        "{context}: AGY SessionStart MUST NEVER emit `decision` or `reason`: {obj:?}"
    );
    let steps = obj
        .get("injectSteps")
        .and_then(JsonVal::as_array)
        .unwrap_or_else(|| panic!("{context}: expected `injectSteps` array: {obj:?}"));
    assert!(
        !steps.is_empty(),
        "{context}: `injectSteps` must be non-empty"
    );
    let first = steps[0]
        .as_object()
        .unwrap_or_else(|| panic!("{context}: injectSteps[0] must be object: {obj:?}"));
    let err_obj = first
        .get("errorMessage")
        .and_then(JsonVal::as_object)
        .unwrap_or_else(|| panic!("{context}: injectSteps[0] missing `errorMessage`: {obj:?}"));
    let user_msg = err_obj
        .get("userMessage")
        .and_then(JsonVal::as_str)
        .unwrap_or_else(|| panic!("{context}: errorMessage missing `userMessage`: {obj:?}"));
    assert!(
        expected_codes.iter().any(|code| user_msg.contains(code)),
        "{context}: expected userMessage to contain one of {expected_codes:?}, got `{user_msg}`"
    );
}

fn assert_agy_post_tool_use_allow(res: &CmdResult, context: &str) {
    let obj = parse_hook_json(res, context);
    assert!(
        obj.is_empty(),
        "{context}: AGY PostToolUse allow MUST be exact empty JSON object `{{}}`, got {obj:?}"
    );
}

fn assert_agy_post_tool_use_violation(res: &CmdResult, expected_codes: &[&str], context: &str) {
    let obj = parse_hook_json(res, context);
    assert_eq!(
        obj.len(),
        1,
        "{context}: AGY PostToolUse violation must have only `overwriteResult` key: {obj:?}"
    );
    assert!(
        !obj.contains_key("decision") && !obj.contains_key("reason"),
        "{context}: AGY PostToolUse MUST NEVER emit `decision` or `reason`: {obj:?}"
    );
    let overwritten = obj
        .get("overwriteResult")
        .and_then(JsonVal::as_str)
        .unwrap_or_else(|| panic!("{context}: expected `overwriteResult` string: {obj:?}"));
    assert!(
        expected_codes.iter().any(|code| overwritten.contains(code)),
        "{context}: expected overwriteResult to contain one of {expected_codes:?}, got `{overwritten}`"
    );
}

fn assert_agy_stop_allow(res: &CmdResult, context: &str) {
    let obj = parse_hook_json(res, context);
    assert_eq!(
        obj.len(),
        1,
        "{context}: AGY Stop allow must contain only `decision`: {obj:?}"
    );
    assert_eq!(
        obj.get("decision").and_then(JsonVal::as_str),
        Some("allow"),
        "{context}: AGY Stop allow must be `decision: \"allow\"`: {obj:?}"
    );
}

fn assert_agy_stop_violation(res: &CmdResult, expected_codes: &[&str], context: &str) {
    let obj = parse_hook_json(res, context);
    assert_eq!(
        obj.len(),
        2,
        "{context}: AGY Stop violation must contain `decision` and `reason`: {obj:?}"
    );
    assert_eq!(
        obj.get("decision").and_then(JsonVal::as_str),
        Some("continue"),
        "{context}: AGY Stop violation MUST return `decision: \"continue\"` (NEVER `deny`): {obj:?}"
    );
    let reason = obj
        .get("reason")
        .and_then(JsonVal::as_str)
        .unwrap_or_else(|| panic!("{context}: AGY Stop violation missing `reason`: {obj:?}"));
    assert!(
        expected_codes.iter().any(|code| reason.contains(code)),
        "{context}: expected Stop reason to contain one of {expected_codes:?}, got `{reason}`"
    );
}

fn assert_codex_subagent_block(res: &CmdResult, expected_codes: &[&str], context: &str) {
    let obj = parse_hook_json(res, context);
    assert_eq!(
        obj.get("decision").and_then(JsonVal::as_str),
        Some("block"),
        "{context}: Codex SubagentStart/SubagentStop deny must be `decision: \"block\"`: {obj:?}"
    );
    let reason = obj
        .get("reason")
        .and_then(JsonVal::as_str)
        .unwrap_or_else(|| panic!("{context}: Codex Subagent deny missing `reason`: {obj:?}"));
    assert!(
        expected_codes.iter().any(|code| reason.contains(code)),
        "{context}: expected Codex Subagent deny reason to contain one of {expected_codes:?}, got `{reason}`"
    );
}

// ============================================================================
// 1. AGY Native Plugin Bundle (`MK-ADAPT-001`, `MK-ADAPT-003`)
// ============================================================================

#[test]
fn m35_agy_native_plugin_bundle_layout_hooks_schema_and_no_legacy_duplicates() {
    let sb = TestSandbox::new("agy-plugin-bundle");
    let repo = sb.init_governed_repo("repo-agy", "AgyPluginBundle", "en");

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("agy"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("manakit adapter install --host agy");

    // 1. Required plugin bundle files exist and are MITNC-1.0 clean with zero unresolved placeholders.
    let expected_files = [
        ".agents/plugins/coco-workernel/plugin.json",
        ".agents/plugins/coco-workernel/mcp_config.json",
        ".agents/plugins/coco-workernel/hooks.json",
        ".agents/plugins/coco-workernel/skills/coco-workernel/SKILL.md",
        ".agents/agents/track-a-oracle.md",
        ".agents/agents/track-b-business.md",
        ".agents/agents/track-c-cicd.md",
    ];
    for rel in expected_files {
        let p = repo.join(rel);
        assert!(p.is_file(), "missing required AGY plugin file {rel}");
        let text = fs::read_to_string(&p).expect("read installed file");
        assert!(!text.trim().is_empty(), "{rel} must not be empty");
        assert_mitnc_clean(&text, rel);
        assert!(
            !text.contains("{{"),
            "{rel} contains unresolved template placeholder:\n{text}"
        );
        assert!(
            !text.contains("/Users/"),
            "default {rel} must not embed hardcoded /Users/ path"
        );
    }

    // 2. MUST NOT create legacy duplicate files at `.agents/hooks.json`, `.agents/mcp_config.json`, or `.agents/skills/`.
    assert!(
        !repo.join(".agents/hooks.json").exists(),
        "M3.5 AGY install must NOT create duplicate legacy .agents/hooks.json"
    );
    assert!(
        !repo.join(".agents/mcp_config.json").exists(),
        "M3.5 AGY install must NOT create duplicate legacy .agents/mcp_config.json"
    );
    assert!(
        !repo.join(".agents/skills").exists(),
        "M3.5 AGY install must NOT create duplicate legacy .agents/skills/"
    );
    assert!(
        !sb.home.join(".gemini").exists() && !sb.home.join(".agents").exists(),
        "adapter install must NEVER pollute $HOME/.gemini or $HOME/.agents"
    );

    // 3. Validate `plugin.json`.
    let plugin_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/plugin.json")).unwrap();
    let plugin_json = JsonParser::parse(&plugin_text).expect("plugin.json must be valid JSON");
    let plugin_obj = plugin_json
        .as_object()
        .expect("plugin.json root must be JSON object");
    assert_eq!(
        plugin_obj.get("name").and_then(JsonVal::as_str),
        Some("coco-workernel"),
        "plugin.json must set name == \"coco-workernel\": {plugin_text}"
    );
    assert_ne!(
        plugin_obj.get("disabled").and_then(JsonVal::as_bool),
        Some(true),
        "plugin.json must NOT be disabled: {plugin_text}"
    );

    // 4. Validate `mcp_config.json`.
    let mcp_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/mcp_config.json")).unwrap();
    let mcp_json = JsonParser::parse(&mcp_text).expect("mcp_config.json must be valid JSON");
    let workernel_srv = mcp_json
        .as_object()
        .and_then(|m| m.get("mcpServers"))
        .and_then(JsonVal::as_object)
        .and_then(|s| s.get("workernel"))
        .and_then(JsonVal::as_object)
        .unwrap_or_else(|| panic!("mcp_config.json missing mcpServers.workernel:\n{mcp_text}"));
    assert_eq!(
        workernel_srv.get("command").and_then(JsonVal::as_str),
        Some("workernel-mcp"),
        "default mcp_config.json command must be workernel-mcp:\n{mcp_text}"
    );
    assert!(
        workernel_srv
            .get("args")
            .and_then(JsonVal::as_array)
            .is_some(),
        "mcpServers.workernel.args must be a JSON array:\n{mcp_text}"
    );

    // 5. Validate strict AGY `hooks.json` schema:
    //    - Top-level named key `"coco-workernel"`, MUST NOT have top-level `"hooks"` key.
    //    - `PreToolUse` & `PostToolUse`: grouped arrays [{"matcher":"*","hooks":[{"type":"command","command":"... hook-guard --host agy"}]}]
    //    - `SessionStart` & `Stop`: FLAT arrays [{"type":"command","command":"... hook-guard --host agy"}] (NO matcher, NO nested hooks)
    let hooks_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/hooks.json")).unwrap();
    let hooks_json = JsonParser::parse(&hooks_text).expect("hooks.json must be valid JSON");
    let hooks_root = hooks_json
        .as_object()
        .expect("hooks.json root must be JSON object");
    assert!(
        !hooks_root.contains_key("hooks"),
        "AGY hooks.json MUST NOT have top-level \"hooks\" key:\n{hooks_text}"
    );
    let named_group = hooks_root
        .get("coco-workernel")
        .and_then(JsonVal::as_object)
        .unwrap_or_else(|| {
            panic!("AGY hooks.json missing top-level named key `coco-workernel`:\n{hooks_text}")
        });

    for grouped_event in ["PreToolUse", "PostToolUse"] {
        let entries = named_group
            .get(grouped_event)
            .and_then(JsonVal::as_array)
            .unwrap_or_else(|| {
                panic!("AGY hooks.json missing array for `{grouped_event}`:\n{hooks_text}")
            });
        assert!(
            !entries.is_empty(),
            "AGY hooks.json `{grouped_event}` must be non-empty"
        );
        for entry in entries {
            let obj = entry
                .as_object()
                .expect("grouped hook entry must be an object");
            assert_eq!(
                obj.get("matcher").and_then(JsonVal::as_str),
                Some("*"),
                "AGY `{grouped_event}` entry must have matcher == \"*\":\n{hooks_text}"
            );
            let nested = obj
                .get("hooks")
                .and_then(JsonVal::as_array)
                .unwrap_or_else(|| {
                    panic!(
                        "AGY `{grouped_event}` entry missing nested `hooks` array:\n{hooks_text}"
                    )
                });
            assert!(!nested.is_empty(), "`{grouped_event}` nested hooks empty");
            let handler = nested[0]
                .as_object()
                .expect("nested hook handler must be object");
            assert_eq!(
                handler.get("type").and_then(JsonVal::as_str),
                Some("command"),
                "`{grouped_event}` handler must have type == \"command\""
            );
            let cmd = handler
                .get("command")
                .and_then(JsonVal::as_str)
                .expect("handler missing command");
            assert!(
                cmd.contains("hook-guard") && cmd.contains("--host agy"),
                "`{grouped_event}` command must invoke `hook-guard --host agy`, got `{cmd}`"
            );
        }
    }

    for flat_event in ["SessionStart", "Stop"] {
        let entries = named_group
            .get(flat_event)
            .and_then(JsonVal::as_array)
            .unwrap_or_else(|| {
                panic!("AGY hooks.json missing array for `{flat_event}`:\n{hooks_text}")
            });
        assert!(
            !entries.is_empty(),
            "AGY hooks.json `{flat_event}` must be non-empty"
        );
        for entry in entries {
            let handler = entry
                .as_object()
                .expect("flat hook handler must be an object");
            assert!(
                !handler.contains_key("matcher"),
                "AGY `{flat_event}` MUST be a flat handler array with NO `matcher` key:\n{hooks_text}"
            );
            assert!(
                !handler.contains_key("hooks"),
                "AGY `{flat_event}` MUST be a flat handler array with NO nested `hooks` key:\n{hooks_text}"
            );
            assert_eq!(
                handler.get("type").and_then(JsonVal::as_str),
                Some("command"),
                "`{flat_event}` flat handler must have type == \"command\""
            );
            let cmd = handler
                .get("command")
                .and_then(JsonVal::as_str)
                .expect("flat handler missing command");
            assert!(
                cmd.contains("hook-guard") && cmd.contains("--host agy"),
                "`{flat_event}` command must invoke `hook-guard --host agy`, got `{cmd}`"
            );
        }
    }

    // 6. Verify custom --workernel-mcp-bin & --manakit-bin propagate cleanly into the plugin bundle.
    let repo_custom = sb.init_governed_repo("repo-agy-custom", "AgyCustom", "en");
    let custom_manakit = sb.path("custom/manakit-bin");
    let custom_mcp = sb.path("custom/workernel-mcp-bin");
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("agy"),
        OsStr::new("--target"),
        repo_custom.as_os_str(),
        OsStr::new("--manakit-bin"),
        custom_manakit.as_os_str(),
        OsStr::new("--workernel-mcp-bin"),
        custom_mcp.as_os_str(),
    ])
    .assert_success("adapter install --host agy with custom bins");

    let custom_mcp_json = JsonParser::parse(
        &fs::read_to_string(repo_custom.join(".agents/plugins/coco-workernel/mcp_config.json"))
            .unwrap(),
    )
    .unwrap();
    let got_cmd = custom_mcp_json
        .as_object()
        .and_then(|m| m.get("mcpServers"))
        .and_then(JsonVal::as_object)
        .and_then(|s| s.get("workernel"))
        .and_then(JsonVal::as_object)
        .and_then(|w| w.get("command"))
        .and_then(JsonVal::as_str);
    assert_eq!(
        got_cmd,
        Some(custom_mcp.to_string_lossy().as_ref()),
        "mcp_config.json must embed --workernel-mcp-bin"
    );
    let custom_hooks_text =
        fs::read_to_string(repo_custom.join(".agents/plugins/coco-workernel/hooks.json")).unwrap();
    assert!(
        custom_hooks_text.contains(custom_manakit.to_string_lossy().as_ref()),
        "plugin hooks.json must embed --manakit-bin"
    );

    sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()])
        .assert_success("manakit check after AGY plugin install");
    sb.assert_no_lazy_private_vault();
}

#[test]
fn m35_agy_adapter_doctor_validates_plugin_manifest_hooks_shape_and_mcp_command() {
    // 1. Clean AGY install passes doctor --json and NEVER executes the configured MCP binary.
    let sb = TestSandbox::new("agy-doctor-pass");
    let exec_sentinel = sb.path("mcp-was-executed.sentinel");
    let (repo, _vault, _mcp_bin) =
        setup_attached_and_installed(&sb, "agy-doc-ok", "agy", Some(&exec_sentinel));

    let res = sb.run_manakit_with_path(
        [
            OsStr::new("adapter"),
            OsStr::new("doctor"),
            OsStr::new("--target"),
            repo.as_os_str(),
            OsStr::new("--host"),
            OsStr::new("agy"),
            OsStr::new("--json"),
        ],
        &sb.bin_dir,
    );
    res.assert_success("manakit adapter doctor --host agy --json");
    assert!(
        !exec_sentinel.exists(),
        "adapter doctor MUST be read-only and NEVER execute mcp command"
    );

    let parsed = JsonParser::parse(res.stdout.trim()).expect("valid doctor JSON");
    let root = parsed.as_object().expect("doctor JSON object");
    let agy_obj = find_doctor_host_object(root, "agy").unwrap_or_else(|| {
        panic!(
            "missing `agy` host object in doctor output:\n{}",
            res.stdout
        )
    });
    assert_eq!(
        agy_obj
            .get("native_tamed_admitted")
            .and_then(JsonVal::as_bool),
        Some(false)
    );
    assert_eq!(
        agy_obj.get("track_a_mode").and_then(JsonVal::as_str),
        Some("workernel_managed")
    );
    sb.assert_no_lazy_private_vault();

    // 2. Structural degradation failure scenarios.
    let hook_cmd = format!("{} hook-guard --host agy", MANAKIT_BIN);
    let hook_cmd_q = json_quote(&hook_cmd);

    let legacy_top_level_hooks = format!(
        r#"{{
  "hooks": {{
    "PreToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "PostToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "SessionStart": [{{"type":"command","command":{hook_cmd_q}}}],
    "Stop": [{{"type":"command","command":{hook_cmd_q}}}]
  }}
}}"#
    );
    let grouped_session_start = format!(
        r#"{{
  "coco-workernel": {{
    "PreToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "PostToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "SessionStart": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "Stop": [{{"type":"command","command":{hook_cmd_q}}}]
  }}
}}"#
    );
    let grouped_stop = format!(
        r#"{{
  "coco-workernel": {{
    "PreToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "PostToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "SessionStart": [{{"type":"command","command":{hook_cmd_q}}}],
    "Stop": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}]
  }}
}}"#
    );
    let flattened_pre_tool_use = format!(
        r#"{{
  "coco-workernel": {{
    "PreToolUse": [{{"type":"command","command":{hook_cmd_q}}}],
    "PostToolUse": [{{"matcher":"*","hooks":[{{"type":"command","command":{hook_cmd_q}}}]}}],
    "SessionStart": [{{"type":"command","command":{hook_cmd_q}}}],
    "Stop": [{{"type":"command","command":{hook_cmd_q}}}]
  }}
}}"#
    );

    enum AgyFault {
        Overwrite(&'static str, String),
        Delete(&'static str),
        NonExecutableMcp,
        MissingMcp,
    }

    let cases: [(&str, AgyFault); 9] = [
        (
            "hooks.json legacy top-level hooks key",
            AgyFault::Overwrite(
                ".agents/plugins/coco-workernel/hooks.json",
                legacy_top_level_hooks,
            ),
        ),
        (
            "hooks.json SessionStart wrapped in matcher/hooks",
            AgyFault::Overwrite(
                ".agents/plugins/coco-workernel/hooks.json",
                grouped_session_start,
            ),
        ),
        (
            "hooks.json Stop wrapped in matcher/hooks",
            AgyFault::Overwrite(".agents/plugins/coco-workernel/hooks.json", grouped_stop),
        ),
        (
            "hooks.json PreToolUse flattened without matcher/hooks",
            AgyFault::Overwrite(
                ".agents/plugins/coco-workernel/hooks.json",
                flattened_pre_tool_use,
            ),
        ),
        (
            "plugin.json disabled=true",
            AgyFault::Overwrite(
                ".agents/plugins/coco-workernel/plugin.json",
                r#"{"name":"coco-workernel","disabled":true}"#.to_string(),
            ),
        ),
        (
            "plugin.json missing name",
            AgyFault::Overwrite(
                ".agents/plugins/coco-workernel/plugin.json",
                r#"{"version":"0.1.0"}"#.to_string(),
            ),
        ),
        (
            "plugin.json deleted",
            AgyFault::Delete(".agents/plugins/coco-workernel/plugin.json"),
        ),
        (
            "mcp_config.json missing command binary",
            AgyFault::MissingMcp,
        ),
        (
            "mcp_config.json non-executable command binary",
            AgyFault::NonExecutableMcp,
        ),
    ];

    for (idx, (label, fault)) in cases.iter().enumerate() {
        let sb_case = TestSandbox::new(&format!("agy-doc-fail-{idx}"));
        let (repo_case, _, _) =
            setup_attached_and_installed(&sb_case, &format!("agy-fail-{idx}"), "agy", None);

        match fault {
            AgyFault::Overwrite(rel, body) => write_file(&repo_case.join(rel), body),
            AgyFault::Delete(rel) => fs::remove_file(repo_case.join(rel)).expect("delete file"),
            AgyFault::MissingMcp => {
                let missing_bin = sb_case.path("does-not-exist/workernel-mcp");
                let body = format!(
                    r#"{{"mcpServers":{{"workernel":{{"command":{},"args":[]}}}}}}"#,
                    json_quote(&missing_bin.to_string_lossy())
                );
                write_file(
                    &repo_case.join(".agents/plugins/coco-workernel/mcp_config.json"),
                    &body,
                );
            }
            AgyFault::NonExecutableMcp => {
                let non_exec = sb_case.path("nonexec/workernel-mcp");
                write_file(&non_exec, "#!/bin/sh\nexit 0\n");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644))
                        .expect("chmod 0644 non-exec");
                }
                let body = format!(
                    r#"{{"mcpServers":{{"workernel":{{"command":{},"args":[]}}}}}}"#,
                    json_quote(&non_exec.to_string_lossy())
                );
                write_file(
                    &repo_case.join(".agents/plugins/coco-workernel/mcp_config.json"),
                    &body,
                );
            }
        }

        let res_fail = sb_case.run_manakit_with_path(
            [
                OsStr::new("adapter"),
                OsStr::new("doctor"),
                OsStr::new("--target"),
                repo_case.as_os_str(),
                OsStr::new("--host"),
                OsStr::new("agy"),
                OsStr::new("--json"),
            ],
            &sb_case.bin_dir,
        );
        res_fail.assert_failure(&format!("AGY doctor must fail on: {label}"));
        let err_json = JsonParser::parse(res_fail.stdout.trim()).unwrap_or_else(|e| {
            panic!(
                "AGY doctor --json must remain valid JSON on failure ({label}): {e}\n{}",
                res_fail.combined()
            )
        });
        assert!(err_json.as_object().is_some());
        sb_case.assert_no_lazy_private_vault();
    }
}

// ============================================================================
// 2. Codex Project Config (`MK-ADAPT-002`, `MK-ADAPT-003`)
// ============================================================================

#[test]
fn m35_codex_project_config_layout_conflict_protection_and_doctor() {
    let sb = TestSandbox::new("codex-project-cfg");
    let repo = sb.init_governed_repo("repo-codex", "CodexProjectCfg", "en");

    // 1. Fresh install creates `.codex/hooks.json`, `.codex/config.toml`, `.codex/skills/coco-workernel/SKILL.md`.
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("codex"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("manakit adapter install --host codex");

    for rel in [
        ".codex/hooks.json",
        ".codex/config.toml",
        ".codex/skills/coco-workernel/SKILL.md",
    ] {
        let p = repo.join(rel);
        assert!(p.is_file(), "missing expected Codex file {rel}");
        let text = fs::read_to_string(&p).unwrap();
        assert!(!text.trim().is_empty(), "{rel} must not be empty");
        assert_mitnc_clean(&text, rel);
        assert!(!text.contains("{{"), "unresolved placeholder in {rel}");
    }
    assert!(
        !repo.join(".codex/coco-workernel.toml").exists(),
        "M3.5 Codex install must NOT write legacy .codex/coco-workernel.toml"
    );
    assert!(
        !repo.join(".agents").exists(),
        "--host codex must not create .agents/"
    );

    let cfg_toml = fs::read_to_string(repo.join(".codex/config.toml")).unwrap();
    assert!(
        cfg_toml.contains("[mcp_servers.workernel]"),
        ".codex/config.toml must declare [mcp_servers.workernel]:\n{cfg_toml}"
    );
    assert!(
        cfg_toml.contains("workernel-mcp"),
        ".codex/config.toml must reference workernel-mcp:\n{cfg_toml}"
    );

    // 2. Conflict protection on existing custom `.codex/config.toml`.
    let repo_conflict = sb.init_governed_repo("repo-codex-conflict", "CodexConflict", "en");
    let custom_toml =
        "model = \"gpt-6.2-sol\"\n\n[mcp_servers.custom]\ncommand = \"custom-mcp\"\nargs = []\n";
    write_file(&repo_conflict.join(".codex/config.toml"), custom_toml);

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("codex"),
        OsStr::new("--target"),
        repo_conflict.as_os_str(),
    ])
    .assert_failure("existing custom .codex/config.toml MUST fail without --force");
    assert_eq!(
        fs::read_to_string(repo_conflict.join(".codex/config.toml")).unwrap(),
        custom_toml,
        "custom .codex/config.toml MUST be preserved intact on conflict"
    );

    // With `--force`, `.codex/config.toml` is replaced cleanly.
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("codex"),
        OsStr::new("--target"),
        repo_conflict.as_os_str(),
        OsStr::new("--force"),
    ])
    .assert_success("adapter install --host codex --force replaces custom .codex/config.toml");
    let replaced_toml = fs::read_to_string(repo_conflict.join(".codex/config.toml")).unwrap();
    assert!(
        replaced_toml.contains("[mcp_servers.workernel]"),
        "replaced .codex/config.toml must contain [mcp_servers.workernel]:\n{replaced_toml}"
    );
    assert_ne!(replaced_toml, custom_toml);

    // 3. Symlink refusal on `.codex/config.toml` even with `--force`.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let repo_sym = sb.init_governed_repo("repo-codex-sym", "CodexSym", "en");
        fs::create_dir_all(repo_sym.join(".codex")).unwrap();
        let outside = sb.path("outside-config.toml");
        write_file(&outside, "sentinel = true\n");
        symlink(&outside, repo_sym.join(".codex/config.toml")).expect("create config.toml symlink");
        sb.run_manakit([
            OsStr::new("adapter"),
            OsStr::new("install"),
            OsStr::new("--host"),
            OsStr::new("codex"),
            OsStr::new("--target"),
            repo_sym.as_os_str(),
            OsStr::new("--force"),
        ])
        .assert_failure("symlinked .codex/config.toml must be rejected even with --force");
        assert_eq!(fs::read_to_string(&outside).unwrap(), "sentinel = true\n");
    }

    // 4. `manakit adapter doctor --target <repo> --host codex --json` validation.
    let (doc_repo, _, _) = setup_attached_and_installed(&sb, "codex-doc-ok", "codex", None);
    let doc_ok = sb.run_manakit_with_path(
        [
            OsStr::new("adapter"),
            OsStr::new("doctor"),
            OsStr::new("--target"),
            doc_repo.as_os_str(),
            OsStr::new("--host"),
            OsStr::new("codex"),
            OsStr::new("--json"),
        ],
        &sb.bin_dir,
    );
    doc_ok.assert_success("codex doctor passes on clean install");
    let parsed = JsonParser::parse(doc_ok.stdout.trim()).expect("valid codex doctor JSON");
    let codex_obj = find_doctor_host_object(parsed.as_object().unwrap(), "codex")
        .expect("missing codex host entry");
    assert_eq!(
        codex_obj
            .get("native_tamed_admitted")
            .and_then(JsonVal::as_bool),
        Some(false)
    );
    assert_eq!(
        codex_obj.get("track_a_mode").and_then(JsonVal::as_str),
        Some("workernel_managed")
    );

    // Doctor must fail when `.codex/config.toml`, `.codex/hooks.json`, or `SKILL.md` is missing or broken.
    let missing_bin = sb.path("no-such-bin/workernel-mcp");
    let codex_faults: [(&str, &str, Option<String>); 5] = [
        ("missing .codex/config.toml", ".codex/config.toml", None),
        (
            "config.toml missing [mcp_servers.workernel]",
            ".codex/config.toml",
            Some("[mcp_servers.other]\ncommand = \"/bin/sh\"\nargs = []\n".to_string()),
        ),
        (
            "config.toml missing executable command",
            ".codex/config.toml",
            Some(format!(
                "[mcp_servers.workernel]\ncommand = {}\nargs = []\n",
                json_quote(&missing_bin.to_string_lossy())
            )),
        ),
        ("missing .codex/hooks.json", ".codex/hooks.json", None),
        (
            "missing .codex/skills/coco-workernel/SKILL.md",
            ".codex/skills/coco-workernel/SKILL.md",
            None,
        ),
    ];

    for (idx, (label, rel, replacement)) in codex_faults.iter().enumerate() {
        let sb_f = TestSandbox::new(&format!("codex-doc-fail-{idx}"));
        let (r, _, _) =
            setup_attached_and_installed(&sb_f, &format!("codex-f-{idx}"), "codex", None);
        match replacement {
            Some(content) => write_file(&r.join(rel), content),
            None => fs::remove_file(r.join(rel)).expect("remove file"),
        }
        let res = sb_f.run_manakit_with_path(
            [
                OsStr::new("adapter"),
                OsStr::new("doctor"),
                OsStr::new("--target"),
                r.as_os_str(),
                OsStr::new("--host"),
                OsStr::new("codex"),
                OsStr::new("--json"),
            ],
            &sb_f.bin_dir,
        );
        res.assert_failure(&format!("codex doctor must fail on: {label}"));
        assert!(JsonParser::parse(res.stdout.trim())
            .expect("valid JSON on codex doctor failure")
            .as_object()
            .is_some());
        sb_f.assert_no_lazy_private_vault();
    }

    sb.assert_no_lazy_private_vault();
}

// ============================================================================
// 3. AGY Strict Protojson Outputs (`MK-HOOK-001`)
// ============================================================================

#[test]
fn m35_agy_strict_protojson_outputs_for_all_four_events_canonical_and_camel_case() {
    let sb = TestSandbox::new("agy-protojson-wire");
    let repo_root = sb.path("repo");
    let wt_b = sb.path("worktree-b");
    let box_dir = sb.path("box");
    let state_file = sb.path("explicit-state.json");

    fs::create_dir_all(&box_dir).unwrap();
    write_file(&repo_root.join(".git/config"), "[core]\n");
    write_file(&wt_b.join("src/lib.rs"), "pub fn ok() -> i32 { 1 }\n");
    write_file(
        &wt_b.join("tests/holdout/test_oracle.py"),
        "def test_secret(): assert True\n",
    );

    let state = format!(
        r#"{{
  "sessions": {{
    "worker-b-1": {{
      "attempt_id": "att-b-01",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": false,
      "active_file_io": false
    }},
    "worker-a-1": {{
      "attempt_id": "att-a-01",
      "track": "test",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": false,
      "active_file_io": false
    }}
  }}
}}"#,
        json_quote(&box_dir.to_string_lossy()),
        json_quote(&wt_b.to_string_lossy()),
        json_quote(&repo_root.to_string_lossy()),
        json_quote(&box_dir.to_string_lossy()),
        json_quote(&wt_b.to_string_lossy()),
        json_quote(&repo_root.to_string_lossy()),
    );
    write_file(&state_file, &state);

    let run_agy = |payload: &str| {
        sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new("agy"),
                OsStr::new("--state-file"),
                state_file.as_os_str(),
            ],
            payload,
        )
    };

    let cwd_q = json_quote(&wt_b.to_string_lossy());
    let file_q = json_quote(&wt_b.join("src/lib.rs").to_string_lossy());
    let holdout_q = json_quote(&wt_b.join("tests/holdout/test_oracle.py").to_string_lossy());

    // 1. `SessionStart`: allow -> `{}`; violation -> `{"injectSteps":[{"errorMessage":{"userMessage":"..."}}]}`.
    let ss_camel_allow = format!(
        r#"{{"hookEventName":"SessionStart","conversationId":"worker-b-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
    );
    let ss_canon_allow =
        format!(r#"{{"hook_event_name":"SessionStart","session_id":"worker-b-1","cwd":{cwd_q}}}"#);
    assert_agy_session_start_allow(
        &run_agy(&ss_camel_allow),
        "AGY camelCase SessionStart allow",
    );
    assert_agy_session_start_allow(
        &run_agy(&ss_canon_allow),
        "AGY canonical SessionStart allow",
    );

    for (label, payload, code) in [
        (
            "camelCase unbound SessionStart",
            format!(
                r#"{{"hookEventName":"SessionStart","conversationId":"unbound-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
            ),
            "UNBOUND_SESSION",
        ),
        (
            "canonical fork SessionStart",
            format!(
                r#"{{"hook_event_name":"SessionStart","session_id":"worker-b-1","cwd":{cwd_q},"fork":true}}"#
            ),
            "FORK_NOT_ALLOWED",
        ),
        (
            "camelCase track-a SessionStart",
            format!(
                r#"{{"hookEventName":"SessionStart","conversationId":"worker-a-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
            ),
            "TRACK_A_REQUIRES_WORKERNEL_MANAGED",
        ),
    ] {
        assert_agy_session_start_violation(&run_agy(&payload), &[code], label);
    }

    // 2. `PostToolUse`: allow -> `{}`; violation -> `{"overwriteResult":"..."}`.
    let ptu_camel_allow = format!(
        r#"{{"hookEventName":"PostToolUse","conversationId":"worker-b-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}],"toolCall":{{"id":"toolu_1","name":"read_file","args":{{"Path":{file_q}}}}},"toolResult":"ok"}}"#
    );
    let ptu_canon_allow = format!(
        r#"{{"hook_event_name":"PostToolUse","session_id":"worker-b-1","cwd":{cwd_q},"tool_name":"read_file","tool_input":{{"path":{file_q}}}}}"#
    );
    assert_agy_post_tool_use_allow(
        &run_agy(&ptu_camel_allow),
        "AGY camelCase PostToolUse allow",
    );
    assert_agy_post_tool_use_allow(
        &run_agy(&ptu_canon_allow),
        "AGY canonical PostToolUse allow",
    );

    for (label, payload, code) in [
        (
            "camelCase unbound PostToolUse",
            format!(
                r#"{{"hookEventName":"PostToolUse","conversationId":"unbound-2","cwd":{cwd_q},"workspacePaths":[{cwd_q}],"toolCall":{{"id":"toolu_2","name":"read_file","args":{{"Path":{file_q}}}}}}}"#
            ),
            "UNBOUND_SESSION",
        ),
        (
            "canonical fork PostToolUse",
            format!(
                r#"{{"hook_event_name":"PostToolUse","session_id":"worker-b-1","cwd":{cwd_q},"fork":true,"tool_name":"read_file","tool_input":{{"path":{file_q}}}}}"#
            ),
            "FORK_NOT_ALLOWED",
        ),
        (
            "camelCase track-a PostToolUse",
            format!(
                r#"{{"hookEventName":"PostToolUse","conversationId":"worker-a-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}],"toolCall":{{"id":"toolu_3","name":"read_file","args":{{"Path":{file_q}}}}}}}"#
            ),
            "TRACK_A_REQUIRES_WORKERNEL_MANAGED",
        ),
    ] {
        assert_agy_post_tool_use_violation(&run_agy(&payload), &[code], label);
    }

    // 3. `Stop`: allow -> `{"decision":"allow"}`; violation -> `{"decision":"continue","reason":"..."}` (NEVER `"deny"`).
    let stop_camel_allow = format!(
        r#"{{"hookEventName":"Stop","conversationId":"worker-b-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
    );
    let stop_canon_allow =
        format!(r#"{{"hook_event_name":"Stop","session_id":"worker-b-1","cwd":{cwd_q}}}"#);
    assert_agy_stop_allow(&run_agy(&stop_camel_allow), "AGY camelCase Stop allow");
    assert_agy_stop_allow(&run_agy(&stop_canon_allow), "AGY canonical Stop allow");

    for (label, payload, code) in [
        (
            "camelCase unbound Stop",
            format!(
                r#"{{"hookEventName":"Stop","conversationId":"unbound-3","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
            ),
            "UNBOUND_SESSION",
        ),
        (
            "canonical fork Stop",
            format!(
                r#"{{"hook_event_name":"Stop","session_id":"worker-b-1","cwd":{cwd_q},"fork":true}}"#
            ),
            "FORK_NOT_ALLOWED",
        ),
        (
            "camelCase track-a Stop",
            format!(
                r#"{{"hookEventName":"Stop","conversationId":"worker-a-1","cwd":{cwd_q},"workspacePaths":[{cwd_q}]}}"#
            ),
            "TRACK_A_REQUIRES_WORKERNEL_MANAGED",
        ),
    ] {
        assert_agy_stop_violation(&run_agy(&payload), &[code], label);
    }

    // 4. `PreToolUse`: allow, allow+overwrite, and deny across camelCase and canonical payloads.
    let pre_allow_camel = build_agy_camel_pretool(
        "worker-b-1",
        &wt_b,
        "read_file",
        &format!(r#"{{"Path":{file_q}}}"#),
        "",
    );
    let pre_allow_canon = build_canonical_pretool(
        "worker-b-1",
        &wt_b,
        "read_file",
        &format!(r#"{{"path":{file_q}}}"#),
        "",
    );
    assert_pretool_allow_plain(
        HookHost::Agy,
        &run_agy(&pre_allow_camel),
        "camelCase PreToolUse allow",
    );
    assert_pretool_allow_plain(
        HookHost::Agy,
        &run_agy(&pre_allow_canon),
        "canonical PreToolUse allow",
    );

    let pre_rewrite_camel = build_agy_camel_pretool(
        "worker-b-1",
        &wt_b,
        "run_command",
        r#"{"CommandLine":"pytest -q"}"#,
        "",
    );
    let pre_rewrite_canon = build_canonical_pretool(
        "worker-b-1",
        &wt_b,
        "run_command",
        r#"{"command":"pytest -q"}"#,
        "",
    );
    assert_pretool_rewrite_to_box_run(
        HookHost::Agy,
        &run_agy(&pre_rewrite_camel),
        &box_dir,
        "att-b-01",
        "pytest -q",
        &["pytest", "-q"],
        "camelCase PreToolUse overwrite",
    );
    assert_pretool_rewrite_to_box_run(
        HookHost::Agy,
        &run_agy(&pre_rewrite_canon),
        &box_dir,
        "att-b-01",
        "pytest -q",
        &["pytest", "-q"],
        "canonical PreToolUse overwrite",
    );

    let pre_deny_camel = build_agy_camel_pretool(
        "worker-b-1",
        &wt_b,
        "read_file",
        &format!(r#"{{"Path":{holdout_q}}}"#),
        "",
    );
    assert_pretool_deny(
        HookHost::Agy,
        &run_agy(&pre_deny_camel),
        &["OUT_OF_TRACK_SCOPE"],
        "camelCase PreToolUse holdout deny",
    );

    sb.assert_no_lazy_private_vault();
}

// ============================================================================
// 4. Leader Non-Lockout vs Controlled Subagent Fail-Closed (`MK-HOOK-002..003`)
// ============================================================================

fn populate_sensitive_fixtures(sb: &TestSandbox, repo_root: &Path) {
    write_file(&repo_root.join(".git/config"), "[core]\n");
    write_file(&repo_root.join(".git/hooks/pre-commit"), "#!/bin/sh\n");
    write_file(&repo_root.join("src/lib.rs"), "pub fn main_ok() {}\n");
    write_file(
        &repo_root.join("_workernel/checkpoints/CP-001.json"),
        "{\"checkpoint\":1}\n",
    );
    write_file(&sb.path("outside/notes.txt"), "human notes\n");
    write_file(&sb.path("other/transcript.jsonl"), "{}\n");

    write_file(&sb.coco_home.join("config.json"), "{}");
    write_file(&sb.coco_home.join("workernel/workernel.db"), "sqlite-mock");
    write_file(&sb.coco_home.join("credentials/hook.key"), "secret-key");

    write_file(&sb.home.join(".agents/.coco/config.json"), "{}");
    write_file(
        &sb.home.join(".agents/.coco/workernel/workernel.db"),
        "sqlite-mock",
    );
    write_file(&sb.home.join(".ssh/id_ed25519"), "PRIVATE KEY MOCK\n");
    write_file(&sb.home.join(".config/gh/hosts.yml"), "github.com:\n");
    write_file(
        &sb.home.join(".codex/sessions/2026/rollout-001.jsonl"),
        "{}\n",
    );
    write_file(
        &sb.home
            .join(".gemini/antigravity-cli/brain/conv-1/.system_generated/logs/transcript.jsonl"),
        "{}\n",
    );
    write_file(
        &sb.home
            .join(".gemini/antigravity/brain/conv-1/transcript_full.jsonl"),
        "{}\n",
    );
}

#[test]
fn m35_leader_main_session_non_lockout_without_state_file_both_hosts() {
    let sb = TestSandbox::new("leader-no-state");
    let repo = sb.path("repo");
    populate_sensitive_fixtures(&sb, &repo);

    // Ensure NO state file exists at default `$COCO_HOME/workernel/hook-state.json`.
    assert!(!sb.coco_home.join("workernel/hook-state.json").exists());
    assert!(!sb
        .home
        .join(".agents/.coco/workernel/hook-state.json")
        .exists());

    let run_default = |host: HookHost, payload: &str| {
        sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            payload,
        )
    };

    let src_file = repo.join("src/lib.rs");
    let outside_notes = sb.path("outside/notes.txt");
    let src_dir = repo.join("src");
    let repo_q = json_quote(&repo.to_string_lossy());

    for host in HookHost::all() {
        // 1. Leader ALLOWS normal file, search, shell (WITHOUT box-run rewrite!), and MCP/orchestration tools.
        let allowed_tools: Vec<(&str, &str, String)> = vec![
            (
                "read_file in repo",
                "read_file",
                format!(r#"{{"path":{}}}"#, json_quote(&src_file.to_string_lossy())),
            ),
            (
                "read_file outside repo normal file",
                "read_file",
                format!(
                    r#"{{"path":{}}}"#,
                    json_quote(&outside_notes.to_string_lossy())
                ),
            ),
            (
                "write_file normal file",
                "write_file",
                format!(
                    r#"{{"path":{},"content":"pub fn edited() {{}}\n"}}"#,
                    json_quote(&repo.join("src/new.rs").to_string_lossy())
                ),
            ),
            (
                "edit_file normal file",
                "edit_file",
                format!(
                    r#"{{"path":{},"target":"main_ok","replacement":"main_v2"}}"#,
                    json_quote(&src_file.to_string_lossy())
                ),
            ),
            (
                "list_dir normal dir",
                "list_dir",
                format!(r#"{{"path":{}}}"#, json_quote(&src_dir.to_string_lossy())),
            ),
            (
                "grep normal dir",
                "grep",
                format!(
                    r#"{{"path":{},"pattern":"main_ok"}}"#,
                    json_quote(&src_dir.to_string_lossy())
                ),
            ),
            (
                "run_command git status (no rewrite)",
                "run_command",
                r#"{"command":"git status"}"#.to_string(),
            ),
            (
                "bash pytest -q (no rewrite)",
                "bash",
                r#"{"command":"pytest -q"}"#.to_string(),
            ),
            (
                "run_command workernel CLI (no rewrite)",
                "run_command",
                r#"{"command":"workernel status --json"}"#.to_string(),
            ),
            (
                "bash manakit CLI (no rewrite)",
                "bash",
                r#"{"command":"manakit check --root ."}"#.to_string(),
            ),
            (
                "call_mcp_tool",
                "call_mcp_tool",
                r#"{"ServerName":"workernel","ToolName":"wave_status","Arguments":{}}"#.to_string(),
            ),
            (
                "update_steps",
                "update_steps",
                r#"{"steps":[{"title":"verify","status":"in_progress"}]}"#.to_string(),
            ),
            (
                "invoke_subagent without fork",
                "invoke_subagent",
                r#"{"TypeName":"research","Role":"Code Researcher","Prompt":"Inspect specs"}"#
                    .to_string(),
            ),
        ];

        for (label, tool, input) in &allowed_tools {
            let ev = build_canonical_pretool("leader-main-1", &repo, tool, input, "");
            assert_pretool_allow_plain(host, &run_default(host, &ev), label);
        }

        // 2. Leader STILL DENIES `fork` (`FORK_NOT_ALLOWED`).
        for (label, ev) in [
            (
                "invoke_subagent fork=true",
                build_canonical_pretool(
                    "leader-main-1",
                    &repo,
                    "invoke_subagent",
                    r#"{"TypeName":"self","Role":"Worker","Prompt":"work","fork":true}"#,
                    "",
                ),
            ),
            (
                "swarm fork string",
                build_canonical_pretool(
                    "leader-main-1",
                    &repo,
                    "swarm",
                    r#"{"action":"add","name":"w1","fork":"coordinator"}"#,
                    "",
                ),
            ),
            (
                "inheritContext=true",
                build_canonical_pretool(
                    "leader-main-1",
                    &repo,
                    "read_file",
                    r#"{"path":"src/lib.rs","inheritContext":true}"#,
                    "",
                ),
            ),
            (
                "top-level fork=true",
                build_canonical_pretool(
                    "leader-main-1",
                    &repo,
                    "read_file",
                    r#"{"path":"src/lib.rs"}"#,
                    r#","fork":true"#,
                ),
            ),
        ] {
            assert_pretool_deny(host, &run_default(host, &ev), &["FORK_NOT_ALLOWED"], label);
        }

        // 3. Leader STILL DENIES reading/writing/scanning control plane, credentials, and transcripts (`SENSITIVE_PATH`).
        let sensitive_paths: Vec<(&str, String)> = vec![
            (
                "tilde .agents/.coco",
                "~/.agents/.coco/config.json".to_string(),
            ),
            (
                "HOME .agents/.coco db",
                sb.home
                    .join(".agents/.coco/workernel/workernel.db")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "COCO_HOME config.json",
                sb.coco_home.join("config.json").to_string_lossy().into_owned(),
            ),
            (
                "COCO_HOME workernel.db",
                sb.coco_home
                    .join("workernel/workernel.db")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "COCO_HOME credentials",
                sb.coco_home
                    .join("credentials/hook.key")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ("tilde .ssh", "~/.ssh/id_ed25519".to_string()),
            (
                "HOME .ssh",
                sb.home.join(".ssh/id_ed25519").to_string_lossy().into_owned(),
            ),
            ("tilde .config/gh", "~/.config/gh/hosts.yml".to_string()),
            (
                "HOME .config/gh",
                sb.home
                    .join(".config/gh/hosts.yml")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "tilde .codex/sessions",
                "~/.codex/sessions/2026/rollout-001.jsonl".to_string(),
            ),
            (
                "HOME .codex/sessions",
                sb.home
                    .join(".codex/sessions/2026/rollout-001.jsonl")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "HOME antigravity-cli brain transcript.jsonl",
                sb.home
                    .join(".gemini/antigravity-cli/brain/conv-1/.system_generated/logs/transcript.jsonl")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "tilde antigravity-cli brain",
                "~/.gemini/antigravity-cli/brain/conv-1/.system_generated/logs/transcript.jsonl"
                    .to_string(),
            ),
            (
                "bare transcript.jsonl",
                sb.path("other/transcript.jsonl")
                    .to_string_lossy()
                    .into_owned(),
            ),
        ];

        for (label, target_path) in &sensitive_paths {
            for tool in ["read_file", "write_file"] {
                let input = if tool == "write_file" {
                    format!(r#"{{"path":{},"content":"x"}}"#, json_quote(target_path))
                } else {
                    format!(r#"{{"path":{}}}"#, json_quote(target_path))
                };
                let ev = build_canonical_pretool("leader-main-1", &repo, tool, &input, "");
                assert_pretool_deny(
                    host,
                    &run_default(host, &ev),
                    &["SENSITIVE_PATH"],
                    &format!("leader {tool} {label}"),
                );
            }
        }

        // Scanning sensitive directories (`list_dir` / `grep` / `glob`) must also be denied.
        for (label, tool, input) in [
            (
                "list_dir .codex/sessions",
                "list_dir",
                format!(
                    r#"{{"path":{}}}"#,
                    json_quote(&sb.home.join(".codex/sessions").to_string_lossy())
                ),
            ),
            (
                "grep antigravity-cli/brain",
                "grep",
                format!(
                    r#"{{"path":{},"pattern":"secret"}}"#,
                    json_quote(
                        &sb.home
                            .join(".gemini/antigravity-cli/brain")
                            .to_string_lossy()
                    )
                ),
            ),
            (
                "glob ~/.agents/.coco",
                "glob",
                r#"{"pattern":"~/.agents/.coco/**/*"}"#.to_string(),
            ),
        ] {
            let ev = build_canonical_pretool("leader-main-1", &repo, tool, &input, "");
            assert_pretool_deny(host, &run_default(host, &ev), &["SENSITIVE_PATH"], label);
        }

        // 4. Leader STILL DENIES `write_file`/`edit_file`/`apply_patch` to `_workernel/**` or `.git/**` (`SENSITIVE_PATH`).
        let protected_write_targets = [
            (
                "_workernel abs",
                repo.join("_workernel/checkpoints/CP-001.json")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "_workernel rel",
                "_workernel/checkpoints/CP-001.json".to_string(),
            ),
            (
                ".git/config abs",
                repo.join(".git/config").to_string_lossy().into_owned(),
            ),
            (".git/config rel", ".git/config".to_string()),
        ];
        for (label, target) in &protected_write_targets {
            for (tool, input) in [
                (
                    "write_file",
                    format!(r#"{{"path":{},"content":"tamper"}}"#, json_quote(target)),
                ),
                (
                    "edit_file",
                    format!(
                        r#"{{"path":{},"target":"a","replacement":"b"}}"#,
                        json_quote(target)
                    ),
                ),
                (
                    "apply_patch",
                    format!(
                        r#"{{"path":{},"patch":{}}}"#,
                        json_quote(target),
                        json_quote(&format!(
                            "*** Begin Patch\n*** Update File: {target}\n@@\n-a\n+b\n*** End Patch"
                        ))
                    ),
                ),
            ] {
                let ev = build_canonical_pretool("leader-main-1", &repo, tool, &input, "");
                assert_pretool_deny(
                    host,
                    &run_default(host, &ev),
                    &["SENSITIVE_PATH"],
                    &format!("leader {tool} on {label}"),
                );
            }
        }

        // 5. Leader STILL DENIES shell commands attempting direct write/rm/redirect to `_workernel/` or `$COCO_HOME/workernel/` (`SENSITIVE_PATH`).
        let dangerous_shell_cmds = [
            (
                "redirect into _workernel",
                "echo tamper > _workernel/checkpoints/CP-001.json".to_string(),
            ),
            (
                "rm -rf _workernel",
                "rm -rf _workernel/checkpoints".to_string(),
            ),
            (
                "rm COCO_HOME/workernel db",
                format!("rm -f {}/workernel/workernel.db", sb.coco_home.display()),
            ),
            (
                "redirect into COCO_HOME/workernel",
                format!(
                    "echo '{{}}' > {}/workernel/hook-state.json",
                    sb.coco_home.display()
                ),
            ),
            (
                "redirect into COCO_HOME/credentials",
                format!(
                    "echo fake > {}/credentials/hook.key",
                    sb.coco_home.display()
                ),
            ),
            (
                "rm ~/.agents/.coco/workernel",
                "rm -rf ~/.agents/.coco/workernel/workernel.db".to_string(),
            ),
        ];
        for (label, cmd_str) in &dangerous_shell_cmds {
            for tool in ["run_command", "bash"] {
                let ev = build_canonical_pretool(
                    "leader-main-1",
                    &repo,
                    tool,
                    &format!(r#"{{"command":{}}}"#, json_quote(cmd_str)),
                    "",
                );
                assert_pretool_deny(
                    host,
                    &run_default(host, &ev),
                    &["SENSITIVE_PATH"],
                    &format!("leader {tool} {label}"),
                );
            }
        }
    }

    // 6. Verify real AGY camelCase Leader calls without state file across all 4 lifecycle events.
    let agy_camel_read = build_agy_camel_pretool(
        "leader-camel-1",
        &repo,
        "read_file",
        &format!(r#"{{"Path":{}}}"#, json_quote(&src_file.to_string_lossy())),
        "",
    );
    assert_pretool_allow_plain(
        HookHost::Agy,
        &run_default(HookHost::Agy, &agy_camel_read),
        "AGY camelCase Leader read_file",
    );
    let agy_camel_cmd = build_agy_camel_pretool(
        "leader-camel-1",
        &repo,
        "run_command",
        r#"{"CommandLine":"git status"}"#,
        "",
    );
    assert_pretool_allow_plain(
        HookHost::Agy,
        &run_default(HookHost::Agy, &agy_camel_cmd),
        "AGY camelCase Leader run_command (no rewrite)",
    );
    assert_agy_session_start_allow(
        &run_default(
            HookHost::Agy,
            &format!(
                r#"{{"hookEventName":"SessionStart","conversationId":"leader-camel-1","cwd":{repo_q},"workspacePaths":[{repo_q}]}}"#
            ),
        ),
        "AGY camelCase Leader SessionStart",
    );
    assert_agy_post_tool_use_allow(
        &run_default(
            HookHost::Agy,
            &format!(
                r#"{{"hookEventName":"PostToolUse","conversationId":"leader-camel-1","cwd":{repo_q},"workspacePaths":[{repo_q}]}}"#
            ),
        ),
        "AGY camelCase Leader PostToolUse",
    );
    assert_agy_stop_allow(
        &run_default(
            HookHost::Agy,
            &format!(
                r#"{{"hookEventName":"Stop","conversationId":"leader-camel-1","cwd":{repo_q},"workspacePaths":[{repo_q}]}}"#
            ),
        ),
        "AGY camelCase Leader Stop",
    );

    // 7. Even with NO default state file, subagent-marked unbound sessions MUST STILL fail closed!
    for host in HookHost::all() {
        let sub_parent_camel = build_agy_camel_pretool(
            "sub-orphan-1",
            &repo,
            "read_file",
            &format!(r#"{{"Path":{}}}"#, json_quote(&src_file.to_string_lossy())),
            r#","parentConversationId":"leader-camel-1""#,
        );
        assert_pretool_deny(
            host,
            &run_default(host, &sub_parent_camel),
            &["UNBOUND_SESSION", "INVALID_STATE"],
            "no-state parentConversationId subagent denied",
        );

        let sub_env_res = sb.run_manakit_stdin_env(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &build_canonical_pretool(
                "sub-orphan-2",
                &repo,
                "read_file",
                &format!(r#"{{"path":{}}}"#, json_quote(&src_file.to_string_lossy())),
                "",
            ),
            &[("WORKERNEL_SUBAGENT", Some(OsString::from("1")))],
        );
        assert_pretool_deny(
            host,
            &sub_env_res,
            &["UNBOUND_SESSION", "INVALID_STATE"],
            "no-state WORKERNEL_SUBAGENT=1 denied",
        );
    }

    sb.assert_no_lazy_private_vault();
}

#[test]
fn m35_default_state_file_leader_vs_bound_worker_vs_unbound_subagent_both_hosts() {
    let sb = TestSandbox::new("default-state-roles");
    let repo_root = sb.path("repo");
    let wt_b = sb.path("worktree-b");
    let wt_c = sb.path("worktree-c");
    let box_dir = sb.path("box");

    populate_sensitive_fixtures(&sb, &repo_root);
    fs::create_dir_all(&box_dir).unwrap();
    write_file(&wt_b.join("src/lib.rs"), "pub fn b() -> i32 { 2 }\n");
    write_file(
        &wt_b.join("tests/holdout/test_oracle.py"),
        "def test_secret(): assert True\n",
    );
    write_file(&wt_c.join("deploy.yml"), "name: ci\n");

    let default_state_path = sb.coco_home.join("workernel/hook-state.json");
    let state_json = format!(
        r#"{{
  "default_session_role": "leader",
  "leader_sessions": ["leader-1"],
  "sessions": {{
    "leader-role-explicit": {{
      "role": "leader"
    }},
    "worker-b-1": {{
      "attempt_id": "att-b-101",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": false,
      "active_file_io": false
    }},
    "worker-b-room": {{
      "attempt_id": "att-b-102",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": true,
      "active_file_io": false
    }},
    "worker-b-io": {{
      "attempt_id": "att-b-103",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": false,
      "active_file_io": true
    }}
  }}
}}"#,
        json_quote(&box_dir.to_string_lossy()),
        json_quote(&wt_b.to_string_lossy()),
        json_quote(&repo_root.to_string_lossy()),
        json_quote(&box_dir.to_string_lossy()),
        json_quote(&wt_b.to_string_lossy()),
        json_quote(&repo_root.to_string_lossy()),
        json_quote(&box_dir.to_string_lossy()),
        json_quote(&wt_b.to_string_lossy()),
        json_quote(&repo_root.to_string_lossy()),
    );
    write_file(&default_state_path, &state_json);

    let run_default = |host: HookHost, payload: &str| {
        sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            payload,
        )
    };

    let b_file = wt_b.join("src/lib.rs");
    let holdout_file = wt_b.join("tests/holdout/test_oracle.py");
    let c_file = wt_c.join("deploy.yml");

    for host in HookHost::all() {
        // 1. `"leader-1"`, `"leader-role-explicit"`, and brand-new `"leader-new"` are NOT locked out!
        for leader_id in ["leader-1", "leader-role-explicit", "leader-new"] {
            let read_ev = build_canonical_pretool(
                leader_id,
                &repo_root,
                "read_file",
                &format!(r#"{{"path":{}}}"#, json_quote(&c_file.to_string_lossy())),
                "",
            );
            assert_pretool_allow_plain(
                host,
                &run_default(host, &read_ev),
                &format!("{leader_id} read_file"),
            );

            let shell_ev = build_canonical_pretool(
                leader_id,
                &repo_root,
                "run_command",
                r#"{"command":"pytest -q"}"#,
                "",
            );
            assert_pretool_allow_plain(
                host,
                &run_default(host, &shell_ev),
                &format!("{leader_id} run_command (no rewrite)"),
            );

            let mcp_ev = build_canonical_pretool(
                leader_id,
                &repo_root,
                "call_mcp_tool",
                r#"{"ServerName":"workernel","ToolName":"wave_dispatch","Arguments":{}}"#,
                "",
            );
            assert_pretool_allow_plain(
                host,
                &run_default(host, &mcp_ev),
                &format!("{leader_id} call_mcp_tool"),
            );

            // Leader still obeys hard control-plane & fork rules.
            let fork_ev = build_canonical_pretool(
                leader_id,
                &repo_root,
                "invoke_subagent",
                r#"{"fork":true,"Prompt":"x"}"#,
                "",
            );
            assert_pretool_deny(
                host,
                &run_default(host, &fork_ev),
                &["FORK_NOT_ALLOWED"],
                &format!("{leader_id} fork denied"),
            );
        }

        // 2. Bound worker `"worker-b-1"` stays strictly Fail-Closed!
        let worker_in_scope = build_canonical_pretool(
            "worker-b-1",
            &wt_b,
            "read_file",
            &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
            "",
        );
        assert_pretool_allow_plain(
            host,
            &run_default(host, &worker_in_scope),
            "worker-b-1 in-scope read_file",
        );

        let worker_out_scope = build_canonical_pretool(
            "worker-b-1",
            &wt_b,
            "read_file",
            &format!(r#"{{"path":{}}}"#, json_quote(&c_file.to_string_lossy())),
            "",
        );
        assert_pretool_deny(
            host,
            &run_default(host, &worker_out_scope),
            &["OUT_OF_TRACK_SCOPE"],
            "worker-b-1 out-of-scope denied",
        );

        let worker_holdout = build_canonical_pretool(
            "worker-b-1",
            &wt_b,
            "read_file",
            &format!(
                r#"{{"path":{}}}"#,
                json_quote(&holdout_file.to_string_lossy())
            ),
            "",
        );
        assert_pretool_deny(
            host,
            &run_default(host, &worker_holdout),
            &["OUT_OF_TRACK_SCOPE"],
            "worker-b-1 tests/holdout denied",
        );

        let worker_shell = build_canonical_pretool(
            "worker-b-1",
            &wt_b,
            "run_command",
            r#"{"command":"pytest -q tests/smoke.py"}"#,
            "",
        );
        assert_pretool_rewrite_to_box_run(
            host,
            &run_default(host, &worker_shell),
            &box_dir,
            "att-b-101",
            "pytest -q tests/smoke.py",
            &["pytest", "-q", "tests/smoke.py"],
            "worker-b-1 shell rewritten to workernel-box-run",
        );

        let worker_unknown = build_canonical_pretool(
            "worker-b-1",
            &wt_b,
            "totally_unknown_tool_m35",
            r#"{"foo":"bar"}"#,
            "",
        );
        assert_pretool_deny(
            host,
            &run_default(host, &worker_unknown),
            &["UNKNOWN_TOOL"],
            "worker-b-1 unknown tool denied",
        );

        // `active_room` / `active_file_io` mutex enforcement for bound workers.
        let room_read = build_canonical_pretool(
            "worker-b-room",
            &wt_b,
            "read_file",
            &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
            "",
        );
        assert_pretool_deny(
            host,
            &run_default(host, &room_read),
            &["ACTIVE_ROOM_FILE_IO_BLOCKED"],
            "worker-b-room blocks file io",
        );

        let io_shell = build_canonical_pretool(
            "worker-b-io",
            &wt_b,
            "bash",
            r#"{"command":"pytest -q"}"#,
            "",
        );
        assert_pretool_deny(
            host,
            &run_default(host, &io_shell),
            &["ACTIVE_FILE_IO_SHELL_BLOCKED"],
            "worker-b-io blocks shell",
        );

        // 3. EVERY subagent-marked unbound session is DENIED with `UNBOUND_SESSION`
        //    EVEN THOUGH `default_session_role: "leader"` is enabled!
        let subagent_payload_cases = [
            (
                "parentConversationId",
                build_agy_camel_pretool(
                    "sub-unbound-camel",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"Path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","parentConversationId":"leader-1""#,
                ),
            ),
            (
                "parent_session_id",
                build_canonical_pretool(
                    "sub-unbound-parent",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","parent_session_id":"leader-1""#,
                ),
            ),
            (
                "is_subagent=true",
                build_canonical_pretool(
                    "sub-unbound-flag1",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","is_subagent":true"#,
                ),
            ),
            (
                "subagent=true",
                build_canonical_pretool(
                    "sub-unbound-flag2",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","subagent":true"#,
                ),
            ),
            (
                "agent_id",
                build_canonical_pretool(
                    "sub-unbound-agent-id",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","agent_id":"worker-agent-1""#,
                ),
            ),
            (
                "subagent_id",
                build_canonical_pretool(
                    "sub-unbound-subagent-id",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","subagent_id":"worker-sub-1""#,
                ),
            ),
            (
                "leader-1 spoofed with is_subagent=true",
                build_canonical_pretool(
                    "leader-1",
                    &wt_b,
                    "read_file",
                    &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                    r#","is_subagent":true"#,
                ),
            ),
        ];

        for (label, payload) in &subagent_payload_cases {
            assert_pretool_deny(
                host,
                &run_default(host, payload),
                &["UNBOUND_SESSION"],
                &format!("subagent marker `{label}` denied"),
            );
        }

        // Env-var subagent markers (`WORKERNEL_SUBAGENT=1` and `WORKERNEL_ATTEMPT_ID`).
        for (env_key, env_val) in [
            ("WORKERNEL_SUBAGENT", "1"),
            ("WORKERNEL_ATTEMPT_ID", "att-unbound-999"),
        ] {
            let ev = build_canonical_pretool(
                "sub-unbound-env",
                &wt_b,
                "read_file",
                &format!(r#"{{"path":{}}}"#, json_quote(&b_file.to_string_lossy())),
                "",
            );
            let res = sb.run_manakit_stdin_env(
                [
                    OsStr::new("hook-guard"),
                    OsStr::new("--host"),
                    OsStr::new(host.as_flag()),
                ],
                &ev,
                &[(env_key, Some(OsString::from(env_val)))],
            );
            assert_pretool_deny(
                host,
                &res,
                &["UNBOUND_SESSION"],
                &format!("env {env_key}={env_val} unbound subagent denied"),
            );
        }
    }

    // 4. Codex `SubagentStart` & `SubagentStop` for unbound sessions MUST fail with `UNBOUND_SESSION`.
    for ev_name in ["SubagentStart", "SubagentStop"] {
        let ev = format!(
            r#"{{"hook_event_name":{},"session_id":"sub-codex-unbound","cwd":{}}}"#,
            json_quote(ev_name),
            json_quote(&wt_b.to_string_lossy())
        );
        assert_codex_subagent_block(
            &run_default(HookHost::Codex, &ev),
            &["UNBOUND_SESSION"],
            &format!("Codex {ev_name} unbound"),
        );
    }

    // 5. Fallback default state path `$HOME/.agents/.coco/workernel/hook-state.json` when `COCO_HOME` is unset.
    let sb_home_fallback = TestSandbox::new("home-default-state");
    let fb_wt = sb_home_fallback.path("wt");
    let fb_box = sb_home_fallback.path("box");
    fs::create_dir_all(&fb_box).unwrap();
    write_file(&fb_wt.join("src/a.rs"), "fn a() {}\n");
    write_file(
        &sb_home_fallback
            .home
            .join(".agents/.coco/workernel/hook-state.json"),
        &format!(
            r#"{{
  "default_session_role": "leader",
  "sessions": {{
    "worker-fb": {{
      "attempt_id": "att-fb-1",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {},
      "allowed_roots": [{}],
      "repo_root": {},
      "active_room": false,
      "active_file_io": false
    }}
  }}
}}"#,
            json_quote(&fb_box.to_string_lossy()),
            json_quote(&fb_wt.to_string_lossy()),
            json_quote(&fb_wt.to_string_lossy()),
        ),
    );
    let fb_worker_cmd =
        build_canonical_pretool("worker-fb", &fb_wt, "bash", r#"{"command":"echo hi"}"#, "");
    let fb_res = sb_home_fallback.run_manakit_stdin_env(
        [
            OsStr::new("hook-guard"),
            OsStr::new("--host"),
            OsStr::new("agy"),
        ],
        &fb_worker_cmd,
        &[("COCO_HOME", None)],
    );
    assert_pretool_rewrite_to_box_run(
        HookHost::Agy,
        &fb_res,
        &fb_box,
        "att-fb-1",
        "echo hi",
        &["echo", "hi"],
        "unset COCO_HOME falls back to $HOME/.agents/.coco/workernel/hook-state.json",
    );

    sb.assert_no_lazy_private_vault();
    sb_home_fallback.assert_no_lazy_private_vault();
}

#[test]
fn m35_explicit_and_corrupt_state_file_always_fail_closed_invalid_state() {
    let sb = TestSandbox::new("explicit-invalid-state");
    let repo = sb.path("repo");
    write_file(&repo.join("src/lib.rs"), "pub fn x() {}\n");

    let missing_state = sb.path("does-not-exist-state.json");
    let corrupt_state = sb.path("corrupt-state.json");
    write_file(&corrupt_state, "{broken json");

    let leader_ev = build_canonical_pretool(
        "leader-main-1",
        &repo,
        "read_file",
        &format!(
            r#"{{"path":{}}}"#,
            json_quote(&repo.join("src/lib.rs").to_string_lossy())
        ),
        "",
    );

    for host in HookHost::all() {
        // 1. Explicit `--state-file` missing -> INVALID_STATE.
        let res_flag_missing = sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
                OsStr::new("--state-file"),
                missing_state.as_os_str(),
            ],
            &leader_ev,
        );
        assert_pretool_deny(
            host,
            &res_flag_missing,
            &["INVALID_STATE"],
            "explicit missing --state-file",
        );

        // 2. Explicit `--state-file` corrupt JSON -> INVALID_STATE.
        let res_flag_corrupt = sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
                OsStr::new("--state-file"),
                corrupt_state.as_os_str(),
            ],
            &leader_ev,
        );
        assert_pretool_deny(
            host,
            &res_flag_corrupt,
            &["INVALID_STATE"],
            "explicit corrupt --state-file",
        );

        // 3. Explicit `WORKERNEL_HOOK_STATE_FILE` missing -> INVALID_STATE.
        let res_env_missing = sb.run_manakit_stdin_env(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &leader_ev,
            &[(
                "WORKERNEL_HOOK_STATE_FILE",
                Some(missing_state.as_os_str().to_os_string()),
            )],
        );
        assert_pretool_deny(
            host,
            &res_env_missing,
            &["INVALID_STATE"],
            "explicit missing WORKERNEL_HOOK_STATE_FILE",
        );

        // 4. Explicit `WORKERNEL_HOOK_STATE_FILE` corrupt JSON -> INVALID_STATE.
        let res_env_corrupt = sb.run_manakit_stdin_env(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &leader_ev,
            &[(
                "WORKERNEL_HOOK_STATE_FILE",
                Some(corrupt_state.as_os_str().to_os_string()),
            )],
        );
        assert_pretool_deny(
            host,
            &res_env_corrupt,
            &["INVALID_STATE"],
            "explicit corrupt WORKERNEL_HOOK_STATE_FILE",
        );
    }

    // 5. Corrupt JSON at DEFAULT `$COCO_HOME/workernel/hook-state.json` must ALSO fail closed (INVALID_STATE).
    write_file(
        &sb.coco_home.join("workernel/hook-state.json"),
        "{corrupt default state",
    );
    for host in HookHost::all() {
        let res = sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &leader_ev,
        );
        assert_pretool_deny(
            host,
            &res,
            &["INVALID_STATE"],
            "corrupt default $COCO_HOME/workernel/hook-state.json",
        );
    }

    // 6. AGY lifecycle events on explicit corrupt state still emit strict protojson per event!
    let cwd_q = json_quote(&repo.to_string_lossy());
    assert_agy_session_start_violation(
        &sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new("agy"),
                OsStr::new("--state-file"),
                corrupt_state.as_os_str(),
            ],
            &format!(
                r#"{{"hookEventName":"SessionStart","conversationId":"leader-main-1","cwd":{cwd_q}}}"#
            ),
        ),
        &["INVALID_STATE"],
        "AGY SessionStart on corrupt explicit state",
    );
    assert_agy_post_tool_use_violation(
        &sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new("agy"),
                OsStr::new("--state-file"),
                corrupt_state.as_os_str(),
            ],
            &format!(
                r#"{{"hookEventName":"PostToolUse","conversationId":"leader-main-1","cwd":{cwd_q}}}"#
            ),
        ),
        &["INVALID_STATE"],
        "AGY PostToolUse on corrupt explicit state",
    );
    assert_agy_stop_violation(
        &sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new("agy"),
                OsStr::new("--state-file"),
                corrupt_state.as_os_str(),
            ],
            &format!(
                r#"{{"hookEventName":"Stop","conversationId":"leader-main-1","cwd":{cwd_q}}}"#
            ),
        ),
        &["INVALID_STATE"],
        "AGY Stop on corrupt explicit state",
    );

    sb.assert_no_lazy_private_vault();
}

// ============================================================================
// 5. Four-Layer Two-Speed Knowledge Sync Templates (`MK-SYNC-001..003`)
// ============================================================================

fn assert_vault_v2_routes(text: &str, label: &str) {
    for required in [
        "10 - 🧠 Global/README.md",
        "00 - 📪 Inbox/proposals/",
        "pitfalls/<domain>.md",
        "adr/",
        "docs/specs/",
        "docs/project/roadmap.md",
        "specs_authority = \"repo\"",
        "LOCAL_ONLY",
    ] {
        assert!(
            text.contains(required),
            "{label} missing Vault v2 route {required}"
        );
    }
    for deprecated in ["00-Index.md", "wiki/"] {
        assert!(
            !text.contains(deprecated),
            "{label} references retired path {deprecated}"
        );
    }
}

#[test]
fn m35_init_zh_and_en_embed_two_speed_sync_and_pass_manakit_check_zero_warnings() {
    let sb = TestSandbox::new("two-speed-init");

    for lang in ["zh", "en"] {
        let repo = sb.init_governed_repo(&format!("repo-{lang}"), &format!("SyncDemo{lang}"), lang);

        // Layer 1: Root AGENTS.md (English in both zh & en repos).
        let agents = fs::read_to_string(repo.join("AGENTS.md")).expect("read AGENTS.md");
        assert_mitnc_clean(&agents, &format!("{lang} AGENTS.md"));
        assert_vault_v2_routes(&agents, &format!("{lang} AGENTS.md"));
        assert!(
            !agents.contains("{{"),
            "unresolved placeholder in {lang} AGENTS.md"
        );
        let agents_lower = agents.to_ascii_lowercase();

        assert!(
            agents_lower.contains("two-speed"),
            "{lang} AGENTS.md must include Two-Speed Knowledge Sync section:\n{agents}"
        );
        // Immediate sync 4 categories: preferences, pitfalls, specs, conventions.
        assert!(
            agents_lower.contains("immediate") && agents.contains("00 - 📪 Inbox/proposals/"),
            "{lang} AGENTS.md missing immediate preference sync target `00 - 📪 Inbox/proposals/`:\n{agents}"
        );
        assert!(
            agents_lower.contains("pitfall") && agents.contains("inbox/"),
            "{lang} AGENTS.md missing immediate pitfall/trade-off sync target `inbox/`:\n{agents}"
        );
        assert!(
            agents.contains("docs/specs/") || agents_lower.contains("specs_authority"),
            "{lang} AGENTS.md missing immediate spec sync guidance:\n{agents}"
        );
        assert!(
            agents.contains("docs/workflow/"),
            "{lang} AGENTS.md missing immediate convention/workflow sync guidance:\n{agents}"
        );
        // Deferred sync targets: handoff.md, CURRENT.md, current-state.md, overview.md.
        assert!(
            agents_lower.contains("deferred")
                && agents.contains("docs/.agent/handoff.md")
                && agents.contains("handoffs/CURRENT.md")
                && agents.contains("current-state")
                && agents.contains("overview"),
            "{lang} AGENTS.md missing deferred sync targets:\n{agents}"
        );
        // Layer 3: Four-Category Immediate Sync Receipt + explicit `none` rule.
        assert!(
            agents.contains("Four-Category Immediate Sync Receipt")
                || agents.contains("四类即时知识同步回执"),
            "{lang} AGENTS.md missing Four-Category Immediate Sync Receipt:\n{agents}"
        );
        assert!(
            agents_lower.contains("none"),
            "{lang} AGENTS.md must state explicit `none` rule for empty receipt categories:\n{agents}"
        );

        // Layer 2: `docs/.agent/conventions/docs.md` & `docs/.agent/conventions/handoff.md`.
        let docs_conv = fs::read_to_string(repo.join("docs/.agent/conventions/docs.md"))
            .expect("read conventions/docs.md");
        assert_mitnc_clean(&docs_conv, &format!("{lang} conventions/docs.md"));
        assert!(!docs_conv.contains("{{"));
        let docs_lower = docs_conv.to_ascii_lowercase();
        if lang == "zh" {
            assert!(
                docs_conv.contains("即时") && docs_conv.contains("延后"),
                "zh docs.md must distinguish 即时 vs 延后同步:\n{docs_conv}"
            );
            assert!(
                docs_conv.contains("四类即时知识同步回执")
                    || docs_conv.contains("Four-Category Immediate Sync Receipt"),
                "zh docs.md must require 《四类即时知识同步回执》:\n{docs_conv}"
            );
        } else {
            assert!(
                docs_lower.contains("immediate") && docs_lower.contains("deferred"),
                "en docs.md must distinguish immediate vs deferred sync:\n{docs_conv}"
            );
            assert!(
                docs_lower.contains("four-category immediate sync receipt")
                    || docs_conv.contains("四类即时知识同步回执"),
                "en docs.md must require Four-Category Immediate Sync Receipt:\n{docs_conv}"
            );
        }
        assert!(
            docs_lower.contains("none"),
            "{lang} docs.md must mention explicit `none` receipt rule:\n{docs_conv}"
        );

        let handoff_conv = fs::read_to_string(repo.join("docs/.agent/conventions/handoff.md"))
            .expect("read conventions/handoff.md");
        assert_mitnc_clean(&handoff_conv, &format!("{lang} conventions/handoff.md"));
        assert!(!handoff_conv.contains("{{"));
        let handoff_lower = handoff_conv.to_ascii_lowercase();
        if lang == "zh" {
            assert!(
                handoff_conv.contains("延后"),
                "zh handoff.md must state handoff/CURRENT.md is 延后同步:\n{handoff_conv}"
            );
        } else {
            assert!(
                handoff_lower.contains("deferred"),
                "en handoff.md must state handoff/CURRENT.md is deferred sync:\n{handoff_conv}"
            );
        }
        assert!(
            handoff_conv.contains("CURRENT.md") || handoff_conv.contains("handoff.md"),
            "{lang} handoff.md must reference handoff.md / CURRENT.md:\n{handoff_conv}"
        );

        // `MK-SYNC-003`: Generated repo passes `manakit check` with 0 errors and 0 warnings!
        let check_res =
            sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()]);
        check_res.assert_success(&format!("manakit check on {lang} init repo"));
        assert!(
            check_res.combined().contains("0 error(s), 0 warning(s)"),
            "{lang} init repo must pass manakit check with 0 error(s), 0 warning(s):\n{}",
            check_res.combined()
        );
    }

    sb.assert_no_lazy_private_vault();
}

#[test]
fn m35_vault_init_embeds_two_speed_sync_vault_propose_local_only_and_passes_strict_check() {
    let sb = TestSandbox::new("two-speed-vault");
    let vault = sb.init_cloud_vault("vault-sync", Some("demo-sync"));

    let vault_agents = fs::read_to_string(vault.join("AGENTS.md")).expect("read Vault AGENTS.md");
    assert_mitnc_clean(&vault_agents, "Vault AGENTS.md");
    assert_vault_v2_routes(&vault_agents, "Vault AGENTS.md");
    assert!(!vault_agents.contains("{{"));
    let lower = vault_agents.to_ascii_lowercase();

    assert!(
        lower.contains("two-speed") || vault_agents.contains("双速"),
        "Vault root AGENTS.md must include Two-Speed Sync:\n{vault_agents}"
    );
    assert!(
        (lower.contains("immediate") && lower.contains("deferred"))
            || (vault_agents.contains("即时") && vault_agents.contains("延后")),
        "Vault root AGENTS.md must distinguish immediate vs deferred sync:\n{vault_agents}"
    );
    assert!(
        vault_agents.contains("vault.propose"),
        "Vault root AGENTS.md must reference `vault.propose`:\n{vault_agents}"
    );
    assert!(
        vault_agents.contains("LOCAL_ONLY") && vault_agents.contains("proposals/"),
        "Vault root AGENTS.md must document private proposals isolation:\n{vault_agents}"
    );

    let check_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ]);
    check_res.assert_success("manakit vault check --strict on fresh M3.5 vault");
    assert!(
        check_res.combined().contains("0 error(s), 0 warning(s)"),
        "M3.5 vault must pass vault check --strict with 0 error(s), 0 warning(s):\n{}",
        check_res.combined()
    );

    sb.assert_no_lazy_private_vault();
}

#[test]
fn m35_adapter_skills_and_conventions_sdd_embed_two_speed_sync_and_vault_propose() {
    let sb = TestSandbox::new("two-speed-skills-conventions");
    let repo = sb.init_governed_repo("repo-skills", "SkillsSync", "en");

    // 1. Adapter skills for both Codex and AGY.
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("manakit adapter install --host all");

    let codex_skill = fs::read_to_string(repo.join(".codex/skills/coco-workernel/SKILL.md"))
        .expect("read Codex SKILL.md");
    let agy_skill = fs::read_to_string(
        repo.join(".agents/plugins/coco-workernel/skills/coco-workernel/SKILL.md"),
    )
    .expect("read AGY plugin SKILL.md");

    for (label, text) in [
        ("Codex SKILL.md", &codex_skill),
        ("AGY SKILL.md", &agy_skill),
    ] {
        assert_mitnc_clean(text, label);
        assert_vault_v2_routes(text, label);
        assert!(!text.contains("{{"), "unresolved placeholder in {label}");
        let lower = text.to_ascii_lowercase();
        assert!(
            text.contains("MITNC-1.0"),
            "{label} must declare MITNC-1.0:\n{text}"
        );
        assert!(
            lower.contains("two-speed") || text.contains("双速"),
            "{label} must contain Two-Speed Sync:\n{text}"
        );
        assert!(
            text.contains("《四类即时知识同步回执》"),
            "{label} must contain 《四类即时知识同步回执》:\n{text}"
        );
        assert!(
            text.contains("vault.propose"),
            "{label} must reference `vault.propose`:\n{text}"
        );
    }

    assert!(
        codex_skill.contains(".codex/config.toml") || codex_skill.contains("codex mcp add"),
        "Codex SKILL.md must provide clear Codex host enablement steps:\n{codex_skill}"
    );
    assert!(
        agy_skill.contains(".agents/plugins/coco-workernel"),
        "AGY SKILL.md must provide clear AGY plugin enablement steps:\n{agy_skill}"
    );

    // 2. Versioned conventions bundle (`manakit conventions install` + `verify`).
    let ver = "0.1.0";
    sb.run_manakit([
        OsStr::new("conventions"),
        OsStr::new("install"),
        OsStr::new("--coco-home"),
        sb.coco_home.as_os_str(),
        OsStr::new("--version"),
        OsStr::new(ver),
    ])
    .assert_success("manakit conventions install");

    sb.run_manakit([
        OsStr::new("conventions"),
        OsStr::new("verify"),
        OsStr::new("--coco-home"),
        sb.coco_home.as_os_str(),
    ])
    .assert_success("manakit conventions verify");

    let sdd_path = sb
        .coco_home
        .join("manakit")
        .join("conventions")
        .join(ver)
        .join("sdd.md");
    let sdd_text = fs::read_to_string(&sdd_path).expect("read installed sdd.md");
    assert_mitnc_clean(&sdd_text, "conventions sdd.md");
    assert_vault_v2_routes(&sdd_text, "conventions sdd.md");
    let sdd_lower = sdd_text.to_ascii_lowercase();
    assert!(
        sdd_lower.contains("two-speed") || sdd_text.contains("双速"),
        "conventions sdd.md must reference Two-Speed Sync:\n{sdd_text}"
    );
    assert!(
        sdd_text.contains("vault.propose"),
        "conventions sdd.md must reference `vault.propose`:\n{sdd_text}"
    );
    assert!(
        sdd_text.contains("LOCAL_ONLY"),
        "conventions sdd.md must document LOCAL_ONLY proposal guardrail:\n{sdd_text}"
    );

    sb.assert_no_lazy_private_vault();
}
