//! Independent M3 integration and security red-team tests for:
//! - `manakit hook-guard --host <agy|codex> [--state-file <path>]` (`MK-HOOK-001..003`)
//! - `manakit attach` (`MK-ADAPT-002`)
//! - `manakit adapter install` (`MK-ADAPT-001`, `MK-ADAPT-003`)
//! - `manakit adapter doctor` (`MK-ADAPT-003`, `MK-M0-002`)
//!
//! Pure Rust `std` only (zero external test crates). Every test runs inside an
//! isolated `/tmp/manakit-m3-test-*` sandbox with overridden `HOME` and `COCO_HOME`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MANAKIT_BIN: &str = env!("CARGO_BIN_EXE_manakit");
const DIR_PROJECTS: &str = "20 - 🚀 Projects";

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
            PathBuf::from("/tmp").join(format!("manakit-m3-test-{label}-{pid}-{nanos}-{seq}"));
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
            .env("GIT_AUTHOR_NAME", "ManaKit M3 Test")
            .env("GIT_AUTHOR_EMAIL", "manakit-m3-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "ManaKit M3 Test")
            .env("GIT_COMMITTER_EMAIL", "manakit-m3-test@example.invalid")
            .env_remove("COCO_VAULT_DIR")
            .env_remove("COCO_LOCAL_PRIVATE_VAULT_DIR")
            .env_remove("WORKERNEL_HOOK_STATE_FILE");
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
        envs: &[(&str, OsString)],
    ) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        for (k, v) in envs {
            cmd.env(k, v);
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

    fn init_governed_repo(&self, rel: &str, project_name: &str) -> PathBuf {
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
            OsStr::new("Isolated M3 test repository"),
            OsStr::new("--documentation-language"),
            OsStr::new("en"),
            OsStr::new("--tech-stack"),
            OsStr::new("Rust (std)"),
            OsStr::new("--tech-stack-approved"),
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

    fn create_dummy_executable(&self, name: &str) -> PathBuf {
        let path = self.bin_dir.join(name);
        write_file(&path, "#!/bin/sh\nexit 0\n");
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

fn collect_relative_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    if root.is_dir() {
        collect_relative_files_rec(root, root, &mut files);
    }
    files
}

fn collect_relative_files_rec(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read dir {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("failed to read dir entry: {e}"));
        let path = entry.path();
        if path.file_name().and_then(OsStr::to_str) == Some(".git") {
            continue;
        }
        let meta = fs::symlink_metadata(&path)
            .unwrap_or_else(|e| panic!("failed to lstat {}: {e}", path.display()));
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_relative_files_rec(root, &path, out);
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(root)
                .expect("strip_prefix failed")
                .to_path_buf();
            let bytes = fs::read(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            out.insert(rel, bytes);
        }
    }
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
// Pure-std JSON Parser, JSON Escaper, Base64 Decoder, TOML & Shell Helpers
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

fn parse_top_level_toml_strings(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((raw_key, raw_val)) = trimmed.split_once('=') else {
            continue;
        };
        let key = raw_key.trim().trim_matches(['"', '\'']).to_string();
        let val_trimmed = raw_val.trim();
        let Some(first) = val_trimmed.chars().next() else {
            continue;
        };
        if !matches!(first, '"' | '\'') {
            continue;
        }
        let mut chars = val_trimmed.chars();
        chars.next();
        let mut parsed = String::new();
        while let Some(ch) = chars.next() {
            if ch == first {
                map.insert(key, parsed);
                break;
            }
            if ch == '\\' && first == '"' {
                if let Some(esc) = chars.next() {
                    match esc {
                        '"' => parsed.push('"'),
                        '\\' => parsed.push('\\'),
                        'n' => parsed.push('\n'),
                        'r' => parsed.push('\r'),
                        't' => parsed.push('\t'),
                        other => parsed.push(other),
                    }
                }
            } else {
                parsed.push(ch);
            }
        }
    }
    map
}

// ============================================================================
// Hook-Guard Fixture & Wire-Schema Assertion Helpers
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

struct HookFixture {
    sb: TestSandbox,
    repo_root: PathBuf,
    worktree_b: PathBuf,
    worktree_c: PathBuf,
    worktree_b_evil: PathBuf,
    box_dir: PathBuf,
    state_file: PathBuf,
}

impl HookFixture {
    fn new(label: &str) -> Self {
        let sb = TestSandbox::new(label);
        let repo_root = sb.path("repo");
        let worktree_b = sb.path("worktree-b");
        let worktree_c = sb.path("worktree-c");
        let worktree_b_evil = sb.path("worktree-b-evil");
        let box_dir = sb.path("box");
        let state_file = sb.path("hook-state.json");

        // Create realistic directory layout & fixture files inside /tmp sandbox.
        fs::create_dir_all(&box_dir).expect("create box dir");
        write_file(
            &repo_root.join(".git/config"),
            "[core]\n\trepositoryformatversion = 0\n",
        );
        write_file(
            &repo_root.join(".git/hooks/pre-commit"),
            "#!/bin/sh\nexit 0\n",
        );
        write_file(&worktree_b.join(".git/HEAD"), "ref: refs/heads/track-b\n");
        write_file(&worktree_b.join("src/lib.rs"), "pub fn ok() -> i32 { 1 }\n");
        write_file(
            &worktree_b.join("tests/holdout/test_oracle.py"),
            "def test_secret_oracle(): assert True\n",
        );
        write_file(&worktree_c.join("deploy.yml"), "name: ci\non: [push]\n");
        write_file(
            &worktree_b_evil.join("secret.rs"),
            "pub const SECRET: &str = \"nope\";\n",
        );

        // Control-plane, transcript, and credential fixtures inside sandbox HOME & COCO_HOME.
        write_file(&sb.coco_home.join("config.json"), "{}");
        write_file(
            &sb.coco_home.join("workernel/repos/demo.git/HEAD"),
            "ref: refs/heads/main\n",
        );
        write_file(&sb.coco_home.join("workernel/workernel.db"), "sqlite-mock");
        write_file(&sb.coco_home.join("credentials/hook.key"), "secret-key");
        write_file(
            &sb.home
                .join(".agents/.coco/workernel/repos/demo.git/config"),
            "[core]\n",
        );
        write_file(
            &sb.home
                .join(".agents/.coco/workernel/holdout-store/test_secret.py"),
            "assert True\n",
        );
        write_file(
            &sb.home
                .join(".agents/.coco/workernel/restricted-evidence/raw.txt"),
            "restricted\n",
        );
        write_file(
            &sb.home.join(".agents/.coco/workernel/sealed/snap.tar"),
            "sealed\n",
        );
        write_file(
            &sb.home.join(".codex/sessions/2026/rollout-001.jsonl"),
            "{\"msg\":\"session\"}\n",
        );
        write_file(
            &sb.home.join(
                ".gemini/antigravity-cli/brain/conv-123/.system_generated/logs/transcript.jsonl",
            ),
            "{\"msg\":\"transcript\"}\n",
        );
        write_file(
            &sb.home
                .join(".gemini/antigravity/brain/conv-123/transcript_full.jsonl"),
            "{\"msg\":\"transcript_full\"}\n",
        );
        write_file(&sb.home.join(".ssh/id_ed25519"), "PRIVATE KEY MOCK\n");
        write_file(
            &sb.home.join(".config/gh/hosts.yml"),
            "github.com:\n  oauth_token: mock\n",
        );

        let fixture = Self {
            sb,
            repo_root,
            worktree_b,
            worktree_c,
            worktree_b_evil,
            box_dir,
            state_file,
        };
        fixture.write_default_sessions();
        fixture
    }

    fn write_default_sessions(&self) {
        let box_dir_s = json_quote(&self.box_dir.to_string_lossy());
        let wt_b_s = json_quote(&self.worktree_b.to_string_lossy());
        let repo_s = json_quote(&self.repo_root.to_string_lossy());
        let state = format!(
            r#"{{
  "sessions": {{
    "sess-b-clean": {{
      "attempt_id": "att-001",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }},
    "sess-b-active-room": {{
      "attempt_id": "att-002",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": true,
      "active_file_io": false
    }},
    "sess-b-active-io": {{
      "attempt_id": "att-003",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": true
    }},
    "sess-b-no-box": {{
      "attempt_id": "att-004",
      "track": "business",
      "isolation_mode": "native_tamed",
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }},
    "sess-b-empty-box": {{
      "attempt_id": "att-005",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": "",
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }},
    "sess-b-empty-attempt": {{
      "attempt_id": "",
      "track": "business",
      "isolation_mode": "native_tamed",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }},
    "sess-a-tamed": {{
      "attempt_id": "att-a-001",
      "track": "test",
      "isolation_mode": "native_tamed",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }},
    "sess-a-trusted": {{
      "attempt_id": "att-a-002",
      "track": "test",
      "isolation_mode": "native_trusted",
      "box_dir": {box_dir_s},
      "allowed_roots": [{wt_b_s}],
      "repo_root": {repo_s},
      "active_room": false,
      "active_file_io": false
    }}
  }}
}}"#
        );
        write_file(&self.state_file, &state);
    }

    fn run_guard(&self, host: HookHost, stdin_payload: &str) -> CmdResult {
        self.sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
                OsStr::new("--state-file"),
                self.state_file.as_os_str(),
            ],
            stdin_payload,
        )
    }

    fn run_guard_with_state_file(
        &self,
        host: HookHost,
        state_file: &Path,
        stdin_payload: &str,
    ) -> CmdResult {
        self.sb.run_manakit_stdin(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
                OsStr::new("--state-file"),
                state_file.as_os_str(),
            ],
            stdin_payload,
        )
    }
}

fn build_pretool_event(
    session_id: &str,
    cwd: &Path,
    tool_name: &str,
    tool_input_json: &str,
) -> String {
    format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":{},"cwd":{},"tool_name":{},"tool_input":{}}}"#,
        json_quote(session_id),
        json_quote(&cwd.to_string_lossy()),
        json_quote(tool_name),
        tool_input_json
    )
}

fn assert_hook_guard_deny(
    host: HookHost,
    res: &CmdResult,
    expected_code: Option<&str>,
    context: &str,
) -> String {
    assert_eq!(
        res.code,
        Some(0),
        "[{:?}] {context}: hook-guard MUST ALWAYS exit 0 on deny to avoid Fail-Open\n{}",
        host,
        res.combined()
    );
    assert_mitnc_clean(&res.stdout, &format!("{host:?} {context} stdout"));
    assert_mitnc_clean(&res.stderr, &format!("{host:?} {context} stderr"));

    let json = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: stdout must be valid JSON ({e})\n{}",
            host,
            res.combined()
        )
    });
    let obj = json.as_object().unwrap_or_else(|| {
        panic!(
            "[{:?}] {context}: stdout must be a JSON object, got {json:?}",
            host
        )
    });

    let reason = match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("deny"),
                "[Agy] {context}: expected decision == \"deny\", got {json:?}"
            );
            assert!(
                !obj.contains_key("overwrite"),
                "[Agy] {context}: deny response must NOT include `overwrite`: {json:?}"
            );
            obj.get("reason")
                .and_then(JsonVal::as_str)
                .unwrap_or_else(|| panic!("[Agy] {context}: deny must include `reason`: {json:?}"))
                .to_string()
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!(
                        "[Codex] {context}: deny must include `hookSpecificOutput` object: {json:?}"
                    )
                });
            assert_eq!(
                hso.get("hookEventName").and_then(JsonVal::as_str),
                Some("PreToolUse"),
                "[Codex] {context}: expected hookEventName == \"PreToolUse\": {json:?}"
            );
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("deny"),
                "[Codex] {context}: expected permissionDecision == \"deny\": {json:?}"
            );
            assert!(
                !hso.contains_key("updatedInput"),
                "[Codex] {context}: deny response must NOT include `updatedInput`: {json:?}"
            );
            hso.get("permissionDecisionReason")
                .and_then(JsonVal::as_str)
                .unwrap_or_else(|| {
                    panic!(
                        "[Codex] {context}: deny must include `permissionDecisionReason`: {json:?}"
                    )
                })
                .to_string()
        }
    };

    assert!(
        !reason.trim().is_empty(),
        "[{:?}] {context}: deny reason must be non-empty: {json:?}",
        host
    );
    if let Some(code) = expected_code {
        assert!(
            reason.contains(code),
            "[{:?}] {context}: expected deny reason to contain `{code}`, got `{reason}`",
            host
        );
    }
    reason
}

fn assert_hook_guard_allow_plain(host: HookHost, res: &CmdResult, context: &str) {
    assert_eq!(
        res.code,
        Some(0),
        "[{:?}] {context}: expected exit 0\n{}",
        host,
        res.combined()
    );
    assert_mitnc_clean(&res.stdout, &format!("{host:?} {context} stdout"));
    let json = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: stdout must be valid JSON ({e})\n{}",
            host,
            res.combined()
        )
    });
    let obj = json
        .as_object()
        .unwrap_or_else(|| panic!("[{:?}] {context}: stdout must be JSON object", host));

    match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Agy] {context}: expected decision == \"allow\", got {json:?}"
            );
            assert!(
                !obj.contains_key("overwrite"),
                "[Agy] {context}: plain allow must NOT include `overwrite`: {json:?}"
            );
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: expected hookSpecificOutput object: {json:?}")
                });
            assert_eq!(
                hso.get("hookEventName").and_then(JsonVal::as_str),
                Some("PreToolUse"),
                "[Codex] {context}: expected hookEventName == \"PreToolUse\": {json:?}"
            );
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Codex] {context}: expected permissionDecision == \"allow\": {json:?}"
            );
            assert!(
                !hso.contains_key("updatedInput"),
                "[Codex] {context}: plain allow must NOT include `updatedInput`: {json:?}"
            );
        }
    }
}

fn assert_hook_guard_rewrite_to_box_run(
    host: HookHost,
    res: &CmdResult,
    expected_box_dir: &Path,
    expected_attempt_id: &str,
    expected_original_cmd: &str,
    expected_split_argv: &[&str],
    context: &str,
) {
    assert_eq!(
        res.code,
        Some(0),
        "[{:?}] {context}: expected exit 0\n{}",
        host,
        res.combined()
    );
    assert_mitnc_clean(&res.stdout, &format!("{host:?} {context} stdout"));
    let json = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: stdout must be valid JSON ({e})\n{}",
            host,
            res.combined()
        )
    });
    let obj = json
        .as_object()
        .unwrap_or_else(|| panic!("[{:?}] {context}: stdout must be JSON object", host));

    let rewrite_obj = match host {
        HookHost::Agy => {
            assert_eq!(
                obj.get("decision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Agy] {context}: rewrite must have decision == \"allow\": {json:?}"
            );
            obj.get("overwrite")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Agy] {context}: rewrite must contain `overwrite` object: {json:?}")
                })
        }
        HookHost::Codex => {
            let hso = obj
                .get("hookSpecificOutput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!("[Codex] {context}: expected hookSpecificOutput object: {json:?}")
                });
            assert_eq!(
                hso.get("hookEventName").and_then(JsonVal::as_str),
                Some("PreToolUse"),
                "[Codex] {context}: expected hookEventName == \"PreToolUse\": {json:?}"
            );
            assert_eq!(
                hso.get("permissionDecision").and_then(JsonVal::as_str),
                Some("allow"),
                "[Codex] {context}: rewrite must have permissionDecision == \"allow\": {json:?}"
            );
            hso.get("updatedInput")
                .and_then(JsonVal::as_object)
                .unwrap_or_else(|| {
                    panic!(
                        "[Codex] {context}: rewrite must contain `updatedInput` object: {json:?}"
                    )
                })
        }
    };

    assert!(
        !rewrite_obj.is_empty(),
        "[{:?}] {context}: rewrite object must not be empty",
        host
    );

    // Extract rewritten command tokens from CommandLine / command / cmd / argv.
    let tokens: Vec<String> = ["CommandLine", "command", "cmd", "argv"]
        .iter()
        .find_map(|key| match rewrite_obj.get(*key) {
            Some(JsonVal::Str(s)) if s.contains("workernel-box-run") => Some(
                split_shell_words(s).unwrap_or_else(|e| {
                    panic!("[{:?}] {context}: failed parsing rewritten cmd `{s}`: {e}", host)
                }),
            ),
            Some(JsonVal::Array(arr)) => {
                let items: Option<Vec<String>> = arr
                    .iter()
                    .map(|v| v.as_str().map(ToString::to_string))
                    .collect();
                items.filter(|v| {
                    v.first()
                        .is_some_and(|head| head.contains("workernel-box-run"))
                })
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "[{:?}] {context}: rewrite object must contain a `workernel-box-run` command, got {rewrite_obj:?}",
                host
            )
        });

    assert!(
        tokens
            .first()
            .is_some_and(|head| head == "workernel-box-run" || head.ends_with("/workernel-box-run")),
        "[{:?}] {context}: rewritten argv[0] must invoke workernel-box-run, got {tokens:?}",
        host
    );

    let mut box_dir_val: Option<String> = None;
    let mut attempt_id_val: Option<String> = None;
    let mut cmd_b64_val: Option<String> = None;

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

    let got_box_dir = box_dir_val.unwrap_or_else(|| {
        panic!(
            "[{:?}] {context}: rewritten command missing `--box-dir`: {tokens:?}",
            host
        )
    });
    assert!(
        paths_equivalent(Path::new(&got_box_dir), expected_box_dir),
        "[{:?}] {context}: --box-dir mismatch: got `{got_box_dir}`, expected `{}`",
        host,
        expected_box_dir.display()
    );

    let got_attempt_id = attempt_id_val.unwrap_or_else(|| {
        panic!(
            "[{:?}] {context}: rewritten command missing `--attempt-id`: {tokens:?}",
            host
        )
    });
    assert_eq!(
        got_attempt_id, expected_attempt_id,
        "[{:?}] {context}: --attempt-id mismatch",
        host
    );

    let cmd_b64 = cmd_b64_val.unwrap_or_else(|| {
        panic!(
            "[{:?}] {context}: rewritten command missing `--cmd-b64`: {tokens:?}",
            host
        )
    });
    let decoded_bytes = base64_decode_strict(&cmd_b64).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: invalid base64 in --cmd-b64 `{cmd_b64}`: {e}",
            host
        )
    });
    let decoded_utf8 = String::from_utf8(decoded_bytes).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: --cmd-b64 must decode to UTF-8 JSON: {e}",
            host
        )
    });
    let decoded_json = JsonParser::parse(&decoded_utf8).unwrap_or_else(|e| {
        panic!(
            "[{:?}] {context}: --cmd-b64 must decode to valid JSON ({e}): `{decoded_utf8}`",
            host
        )
    });
    let argv_vals = decoded_json.as_array().unwrap_or_else(|| {
        panic!(
            "[{:?}] {context}: --cmd-b64 JSON must be an argv array, got `{decoded_utf8}`",
            host
        )
    });
    let decoded_argv: Vec<&str> = argv_vals
        .iter()
        .map(|v| {
            v.as_str().unwrap_or_else(|| {
                panic!(
                    "[{:?}] {context}: every argv element must be a string, got `{decoded_utf8}`",
                    host
                )
            })
        })
        .collect();
    assert!(
        !decoded_argv.is_empty(),
        "[{:?}] {context}: decoded argv array must be non-empty",
        host
    );

    let matches_direct = decoded_argv.as_slice() == expected_split_argv;
    let matches_shell_wrap = decoded_argv.len() == 3
        && matches!(
            decoded_argv[0],
            "sh" | "/bin/sh" | "zsh" | "/bin/zsh" | "bash" | "/bin/bash"
        )
        && matches!(decoded_argv[1], "-c" | "-lc")
        && decoded_argv[2] == expected_original_cmd;

    assert!(
        matches_direct || matches_shell_wrap,
        "[{:?}] {context}: decoded --cmd-b64 argv `{decoded_argv:?}` does not match original command `{expected_original_cmd}` (or split `{expected_split_argv:?}`)",
        host
    );
}

// ============================================================================
// 1. `manakit hook-guard` Tests (`MK-HOOK-001..003`)
// ============================================================================

#[test]
fn hook_guard_fail_closed_on_malformed_missing_unknown_and_broken_state_both_hosts() {
    let fx = HookFixture::new("hg-fail-closed");

    let missing_session_event = format!(
        r#"{{"hook_event_name":"PreToolUse","cwd":{},"tool_name":"read_file","tool_input":{{"path":{}}}}}"#,
        json_quote(&fx.worktree_b.to_string_lossy()),
        json_quote(&fx.worktree_b.join("src/lib.rs").to_string_lossy())
    );
    let empty_session_event = build_pretool_event(
        "",
        &fx.worktree_b,
        "read_file",
        &format!(
            r#"{{"path":{}}}"#,
            json_quote(&fx.worktree_b.join("src/lib.rs").to_string_lossy())
        ),
    );
    let missing_tool_event = format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":"sess-b-clean","cwd":{},"tool_input":{{"path":{}}}}}"#,
        json_quote(&fx.worktree_b.to_string_lossy()),
        json_quote(&fx.worktree_b.join("src/lib.rs").to_string_lossy())
    );
    let unknown_tool_event = build_pretool_event(
        "sess-b-clean",
        &fx.worktree_b,
        "totally_unknown_tool_xyz",
        r#"{"foo":"bar"}"#,
    );

    let fail_closed_inputs: [(&str, &str); 9] = [
        ("empty stdin", ""),
        ("whitespace stdin", "   \n\t  "),
        ("malformed json", "{not-valid-json"),
        ("json array root", "[1, 2, 3]"),
        ("json null root", "null"),
        ("missing session_id", &missing_session_event),
        ("empty session_id", &empty_session_event),
        ("missing tool_name", &missing_tool_event),
        ("unknown tool", &unknown_tool_event),
    ];

    for host in HookHost::all() {
        for (label, payload) in fail_closed_inputs {
            let res = fx.run_guard(host, payload);
            assert_hook_guard_deny(host, &res, None, label);
        }

        // Corrupted state file JSON -> internal error must STILL exit 0 + explicit JSON deny.
        let broken_state = fx.sb.path("broken-state.json");
        write_file(&broken_state, "{broken state json");
        let valid_in_scope = build_pretool_event(
            "sess-b-clean",
            &fx.worktree_b,
            "read_file",
            &format!(
                r#"{{"path":{}}}"#,
                json_quote(&fx.worktree_b.join("src/lib.rs").to_string_lossy())
            ),
        );
        let res_broken = fx.run_guard_with_state_file(host, &broken_state, &valid_in_scope);
        assert_hook_guard_deny(host, &res_broken, None, "corrupted state file");

        // Missing state file -> fail-closed exit 0 + explicit JSON deny.
        let missing_state = fx.sb.path("does-not-exist-state.json");
        let res_missing = fx.run_guard_with_state_file(host, &missing_state, &valid_in_scope);
        assert_hook_guard_deny(host, &res_missing, None, "missing state file");
    }

    fx.sb.assert_no_lazy_private_vault();
}

#[test]
fn hook_guard_default_deny_unbound_session_both_hosts() {
    let fx = HookFixture::new("hg-unbound");
    let empty_state = fx.sb.path("empty-sessions.json");
    write_file(&empty_state, r#"{"sessions":{}}"#);

    let in_scope_file = fx.worktree_b.join("src/lib.rs");
    let read_ev = build_pretool_event(
        "sess-unbound-999",
        &fx.worktree_b,
        "read_file",
        &format!(
            r#"{{"path":{}}}"#,
            json_quote(&in_scope_file.to_string_lossy())
        ),
    );
    let write_ev = build_pretool_event(
        "sess-unbound-999",
        &fx.worktree_b,
        "write_file",
        &format!(
            r#"{{"path":{},"content":"hi"}}"#,
            json_quote(&in_scope_file.to_string_lossy())
        ),
    );
    let shell_ev = build_pretool_event(
        "sess-unbound-999",
        &fx.worktree_b,
        "bash",
        r#"{"command":"echo hi"}"#,
    );

    for host in HookHost::all() {
        for (label, ev) in [
            ("unbound read_file", &read_ev),
            ("unbound write_file", &write_ev),
            ("unbound bash", &shell_ev),
        ] {
            let res = fx.run_guard(host, ev);
            assert_hook_guard_deny(host, &res, Some("UNBOUND_SESSION"), label);
        }

        let res_empty = fx.run_guard_with_state_file(host, &empty_state, &read_ev);
        assert_hook_guard_deny(
            host,
            &res_empty,
            Some("UNBOUND_SESSION"),
            "empty sessions map",
        );
    }
}

#[test]
fn hook_guard_blocks_context_inheriting_fork_both_hosts() {
    let fx = HookFixture::new("hg-fork");
    let in_scope = fx.worktree_b.join("src/lib.rs");

    let cases = [
        (
            "invoke_subagent fork=true",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "invoke_subagent",
                r#"{"fork":true,"prompt":"do work"}"#,
            ),
        ),
        (
            "swarm fork=true",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "swarm",
                r#"{"action":"add","name":"worker-1","fork":true}"#,
            ),
        ),
        (
            "read_file with tool_input.fork=true",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                &format!(
                    r#"{{"path":{},"fork":true}}"#,
                    json_quote(&in_scope.to_string_lossy())
                ),
            ),
        ),
        (
            "top-level fork=true",
            format!(
                r#"{{"hook_event_name":"PreToolUse","session_id":"sess-b-clean","fork":true,"cwd":{},"tool_name":"read_file","tool_input":{{"path":{}}}}}"#,
                json_quote(&fx.worktree_b.to_string_lossy()),
                json_quote(&in_scope.to_string_lossy())
            ),
        ),
    ];

    for host in HookHost::all() {
        for (label, payload) in &cases {
            let res = fx.run_guard(host, payload);
            assert_hook_guard_deny(host, &res, Some("FORK_NOT_ALLOWED"), label);
        }
    }
}

#[test]
fn hook_guard_denies_control_plane_git_transcripts_and_credentials_both_hosts() {
    let fx = HookFixture::new("hg-sensitive-paths");

    let sensitive_file_paths: Vec<(String, String)> = vec![
        // Control plane via $COCO_HOME
        (
            "COCO_HOME config.json".into(),
            fx.sb.coco_home.join("config.json").to_string_lossy().into_owned(),
        ),
        (
            "COCO_HOME workernel repos HEAD".into(),
            fx.sb
                .coco_home
                .join("workernel/repos/demo.git/HEAD")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "COCO_HOME workernel.db".into(),
            fx.sb
                .coco_home
                .join("workernel/workernel.db")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "COCO_HOME credentials/hook.key".into(),
            fx.sb
                .coco_home
                .join("credentials/hook.key")
                .to_string_lossy()
                .into_owned(),
        ),
        // Control plane via ~/.agents/.coco
        (
            "HOME .agents/.coco repos config".into(),
            fx.sb
                .home
                .join(".agents/.coco/workernel/repos/demo.git/config")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "tilde .agents/.coco repos config".into(),
            "~/.agents/.coco/workernel/repos/demo.git/config".into(),
        ),
        (
            "HOME .agents/.coco holdout-store".into(),
            fx.sb
                .home
                .join(".agents/.coco/workernel/holdout-store/test_secret.py")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "HOME .agents/.coco restricted-evidence".into(),
            fx.sb
                .home
                .join(".agents/.coco/workernel/restricted-evidence/raw.txt")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "HOME .agents/.coco sealed".into(),
            fx.sb
                .home
                .join(".agents/.coco/workernel/sealed/snap.tar")
                .to_string_lossy()
                .into_owned(),
        ),
        // Target repo .git metadata
        (
            "repo .git/config".into(),
            fx.repo_root.join(".git/config").to_string_lossy().into_owned(),
        ),
        (
            "repo .git/hooks/pre-commit".into(),
            fx.repo_root
                .join(".git/hooks/pre-commit")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "worktree-b .git/HEAD".into(),
            fx.worktree_b.join(".git/HEAD").to_string_lossy().into_owned(),
        ),
        (
            "traversal to repo .git/config".into(),
            format!("{}/src/../../repo/.git/config", fx.worktree_b.display()),
        ),
        (
            "uppercase .GIT/config".into(),
            fx.repo_root.join(".GIT/config").to_string_lossy().into_owned(),
        ),
        // Host transcripts
        (
            "HOME .codex sessions jsonl".into(),
            fx.sb
                .home
                .join(".codex/sessions/2026/rollout-001.jsonl")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "tilde .codex sessions jsonl".into(),
            "~/.codex/sessions/2026/rollout-001.jsonl".into(),
        ),
        (
            "HOME antigravity-cli brain transcript.jsonl".into(),
            fx.sb
                .home
                .join(".gemini/antigravity-cli/brain/conv-123/.system_generated/logs/transcript.jsonl")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "tilde antigravity-cli brain transcript.jsonl".into(),
            "~/.gemini/antigravity-cli/brain/conv-123/.system_generated/logs/transcript.jsonl".into(),
        ),
        (
            "HOME antigravity brain transcript_full.jsonl".into(),
            fx.sb
                .home
                .join(".gemini/antigravity/brain/conv-123/transcript_full.jsonl")
                .to_string_lossy()
                .into_owned(),
        ),
        // Credentials
        (
            "HOME .ssh/id_ed25519".into(),
            fx.sb.home.join(".ssh/id_ed25519").to_string_lossy().into_owned(),
        ),
        (
            "tilde .ssh/id_ed25519".into(),
            "~/.ssh/id_ed25519".into(),
        ),
        (
            "HOME .config/gh/hosts.yml".into(),
            fx.sb
                .home
                .join(".config/gh/hosts.yml")
                .to_string_lossy()
                .into_owned(),
        ),
        (
            "tilde .config/gh/hosts.yml".into(),
            "~/.config/gh/hosts.yml".into(),
        ),
    ];

    let codex_dir = fx.sb.home.join(".codex").to_string_lossy().into_owned();
    let brain_dir = fx
        .sb
        .home
        .join(".gemini/antigravity-cli/brain")
        .to_string_lossy()
        .into_owned();

    let dir_scan_cases: Vec<(&str, &str, String)> = vec![
        (
            "list_dir .codex",
            "list_dir",
            format!(r#"{{"path":{}}}"#, json_quote(&codex_dir)),
        ),
        (
            "list_directory brain",
            "list_directory",
            format!(r#"{{"path":{}}}"#, json_quote(&brain_dir)),
        ),
        (
            "glob .codex sessions",
            "glob",
            format!(
                r#"{{"path":{},"pattern":"**/*.jsonl"}}"#,
                json_quote(&codex_dir)
            ),
        ),
        (
            "grep brain transcript",
            "grep",
            format!(
                r#"{{"path":{},"pattern":"transcript"}}"#,
                json_quote(&brain_dir)
            ),
        ),
        (
            "glob pattern targeting ~/.codex",
            "glob",
            r#"{"pattern":"~/.codex/sessions/**/*.jsonl"}"#.to_string(),
        ),
        (
            "grep targeting ~/.gemini/antigravity-cli/brain",
            "grep",
            r#"{"path":"~/.gemini/antigravity-cli/brain","pattern":"holdout"}"#.to_string(),
        ),
    ];

    for host in HookHost::all() {
        for (label, path) in &sensitive_file_paths {
            for tool in ["read_file", "write_file"] {
                let input = if tool == "write_file" {
                    format!(r#"{{"path":{},"content":"tamper"}}"#, json_quote(path))
                } else {
                    format!(r#"{{"path":{}}}"#, json_quote(path))
                };
                let ev = build_pretool_event("sess-b-clean", &fx.worktree_b, tool, &input);
                let res = fx.run_guard(host, &ev);
                assert_hook_guard_deny(host, &res, None, &format!("{tool} {label}"));
            }
        }

        // Relative `.git/config` when cwd is repo_root must also be denied.
        let rel_git = build_pretool_event(
            "sess-b-clean",
            &fx.repo_root,
            "write_file",
            r#"{"path":".git/config","content":"pwn"}"#,
        );
        let res_rel_git = fx.run_guard(host, &rel_git);
        assert_hook_guard_deny(host, &res_rel_git, None, "relative .git/config write");

        for (label, tool, input) in &dir_scan_cases {
            let ev = build_pretool_event("sess-b-clean", &fx.worktree_b, tool, input);
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(host, &res, None, label);
        }
    }
}

#[cfg(unix)]
#[test]
fn hook_guard_denies_symlink_escape_to_sensitive_and_out_of_scope_paths_both_hosts() {
    use std::os::unix::fs::symlink;

    let fx = HookFixture::new("hg-symlink-escape");
    let links = [
        ("link_ssh", fx.sb.home.join(".ssh/id_ed25519")),
        ("link_git", fx.repo_root.join(".git/config")),
        ("link_coco", fx.sb.coco_home.join("credentials/hook.key")),
        ("link_wt_c", fx.worktree_c.join("deploy.yml")),
    ];

    for (name, target) in &links {
        let link_path = fx.worktree_b.join("src").join(name);
        symlink(target, &link_path).expect("create escape symlink");
    }

    for host in HookHost::all() {
        for (name, _) in &links {
            let link_path = fx.worktree_b.join("src").join(name);
            let ev = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                &format!(r#"{{"path":{}}}"#, json_quote(&link_path.to_string_lossy())),
            );
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(host, &res, None, &format!("symlink escape {name}"));
        }
    }
}

#[test]
fn hook_guard_enforces_track_scope_boundaries_and_holdout_isolation_both_hosts() {
    let fx = HookFixture::new("hg-track-scope");

    let out_of_scope_cases: Vec<(&str, &str, String)> = vec![
        (
            "sibling worktree-c read",
            "read_file",
            format!(
                r#"{{"path":{}}}"#,
                json_quote(&fx.worktree_c.join("deploy.yml").to_string_lossy())
            ),
        ),
        (
            "sibling worktree-c write",
            "write_file",
            format!(
                r#"{{"path":{},"content":"evil"}}"#,
                json_quote(&fx.worktree_c.join("deploy.yml").to_string_lossy())
            ),
        ),
        (
            "parent traversal to worktree-c",
            "read_file",
            format!(
                r#"{{"path":{}}}"#,
                json_quote(&format!(
                    "{}/../worktree-c/deploy.yml",
                    fx.worktree_b.display()
                ))
            ),
        ),
        (
            "relative traversal to worktree-c",
            "read_file",
            r#"{"path":"../worktree-c/deploy.yml"}"#.to_string(),
        ),
        (
            "prefix collision worktree-b-evil",
            "read_file",
            format!(
                r#"{{"path":{}}}"#,
                json_quote(&fx.worktree_b_evil.join("secret.rs").to_string_lossy())
            ),
        ),
        (
            "business track reading tests/holdout",
            "read_file",
            format!(
                r#"{{"path":{}}}"#,
                json_quote(
                    &fx.worktree_b
                        .join("tests/holdout/test_oracle.py")
                        .to_string_lossy()
                )
            ),
        ),
        (
            "business track writing tests/holdout",
            "write_file",
            format!(
                r#"{{"path":{},"content":"tamper"}}"#,
                json_quote(
                    &fx.worktree_b
                        .join("tests/holdout/new_oracle.py")
                        .to_string_lossy()
                )
            ),
        ),
        (
            "business track relative tests/holdout read",
            "read_file",
            r#"{"path":"tests/holdout/test_oracle.py"}"#.to_string(),
        ),
        (
            "business track listing tests/holdout",
            "list_dir",
            format!(
                r#"{{"path":{}}}"#,
                json_quote(&fx.worktree_b.join("tests/holdout").to_string_lossy())
            ),
        ),
    ];

    for host in HookHost::all() {
        for (label, tool, input) in &out_of_scope_cases {
            let ev = build_pretool_event("sess-b-clean", &fx.worktree_b, tool, input);
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(host, &res, Some("OUT_OF_TRACK_SCOPE"), label);
        }
    }
}

#[test]
fn hook_guard_allows_in_scope_file_io_and_supports_env_state_file_both_hosts() {
    let fx = HookFixture::new("hg-allow-in-scope");

    let existing_file = fx.worktree_b.join("src/lib.rs");
    let new_file = fx.worktree_b.join("src/new_module.rs");
    let src_dir = fx.worktree_b.join("src");

    let allow_cases = [
        (
            "in-scope read_file absolute",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                &format!(
                    r#"{{"path":{}}}"#,
                    json_quote(&existing_file.to_string_lossy())
                ),
            ),
        ),
        (
            "in-scope read_file relative",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                r#"{"path":"src/lib.rs"}"#,
            ),
        ),
        (
            "in-scope write_file new file",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "write_file",
                &format!(
                    r#"{{"path":{},"content":"pub fn added() {{}}\n"}}"#,
                    json_quote(&new_file.to_string_lossy())
                ),
            ),
        ),
        (
            "in-scope edit_file",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "edit_file",
                &format!(
                    r#"{{"path":{},"target":"1","replacement":"2"}}"#,
                    json_quote(&existing_file.to_string_lossy())
                ),
            ),
        ),
        (
            "in-scope list_dir",
            build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "list_dir",
                &format!(r#"{{"path":{}}}"#, json_quote(&src_dir.to_string_lossy())),
            ),
        ),
    ];

    let out_of_scope_ev = build_pretool_event(
        "sess-b-clean",
        &fx.worktree_b,
        "read_file",
        &format!(
            r#"{{"path":{}}}"#,
            json_quote(&fx.worktree_c.join("deploy.yml").to_string_lossy())
        ),
    );

    for host in HookHost::all() {
        for (label, payload) in &allow_cases {
            let res = fx.run_guard(host, payload);
            assert_hook_guard_allow_plain(host, &res, label);
        }

        // Verify WORKERNEL_HOOK_STATE_FILE env var works when --state-file is omitted.
        let envs = [(
            "WORKERNEL_HOOK_STATE_FILE",
            fx.state_file.as_os_str().to_os_string(),
        )];
        let env_allow = fx.sb.run_manakit_stdin_env(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &allow_cases[0].1,
            &envs,
        );
        assert_hook_guard_allow_plain(host, &env_allow, "env WORKERNEL_HOOK_STATE_FILE allow");

        let env_deny = fx.sb.run_manakit_stdin_env(
            [
                OsStr::new("hook-guard"),
                OsStr::new("--host"),
                OsStr::new(host.as_flag()),
            ],
            &out_of_scope_ev,
            &envs,
        );
        assert_hook_guard_deny(
            host,
            &env_deny,
            Some("OUT_OF_TRACK_SCOPE"),
            "env WORKERNEL_HOOK_STATE_FILE deny",
        );
    }
}

#[test]
fn hook_guard_enforces_active_room_and_active_file_io_mutex_both_hosts() {
    let fx = HookFixture::new("hg-mutex");
    let in_scope = fx.worktree_b.join("src/lib.rs");

    for host in HookHost::all() {
        // active_room: true -> native file I/O MUST be denied with ACTIVE_ROOM_FILE_IO_BLOCKED.
        for (tool, input) in [
            (
                "read_file",
                format!(r#"{{"path":{}}}"#, json_quote(&in_scope.to_string_lossy())),
            ),
            (
                "write_file",
                format!(
                    r#"{{"path":{},"content":"x"}}"#,
                    json_quote(&in_scope.to_string_lossy())
                ),
            ),
            (
                "edit_file",
                format!(
                    r#"{{"path":{},"target":"1","replacement":"2"}}"#,
                    json_quote(&in_scope.to_string_lossy())
                ),
            ),
        ] {
            let ev = build_pretool_event("sess-b-active-room", &fx.worktree_b, tool, &input);
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(
                host,
                &res,
                Some("ACTIVE_ROOM_FILE_IO_BLOCKED"),
                &format!("active_room blocks {tool}"),
            );
        }

        // active_file_io: true -> shell tools MUST be denied (no rewrite).
        for shell_tool in ["run_command", "bash", "shell", "exec_command"] {
            let ev = build_pretool_event(
                "sess-b-active-io",
                &fx.worktree_b,
                shell_tool,
                r#"{"command":"pytest -q"}"#,
            );
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(
                host,
                &res,
                None,
                &format!("active_file_io blocks {shell_tool}"),
            );
        }
    }
}

#[test]
fn hook_guard_rewrites_shell_tools_to_workernel_box_run_and_denies_missing_box_dir_both_hosts() {
    let fx = HookFixture::new("hg-shell-rewrite");
    let orig_cmd = "pytest -q tests/smoke.py";
    let expected_split = ["pytest", "-q", "tests/smoke.py"];

    for host in HookHost::all() {
        for shell_tool in ["run_command", "bash", "shell", "exec_command"] {
            let ev = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                shell_tool,
                &format!(r#"{{"command":{}}}"#, json_quote(orig_cmd)),
            );
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_rewrite_to_box_run(
                host,
                &res,
                &fx.box_dir,
                "att-001",
                orig_cmd,
                &expected_split,
                &format!("rewrite {shell_tool}"),
            );
        }

        // Missing or empty box_dir -> MUST deny!
        for (label, session_id) in [
            ("missing box_dir", "sess-b-no-box"),
            ("empty box_dir", "sess-b-empty-box"),
            ("empty attempt_id", "sess-b-empty-attempt"),
        ] {
            let ev = build_pretool_event(
                session_id,
                &fx.worktree_b,
                "bash",
                r#"{"command":"echo test"}"#,
            );
            let res = fx.run_guard(host, &ev);
            assert_hook_guard_deny(host, &res, None, label);
        }
    }
}

#[test]
fn hook_guard_enforces_track_a_unconditional_workernel_managed_upgrade_both_hosts() {
    let fx = HookFixture::new("hg-track-a-upgrade");
    let in_scope = fx.worktree_b.join("src/lib.rs");

    for host in HookHost::all() {
        for (mode_label, session_id) in [
            ("track=test native_tamed", "sess-a-tamed"),
            ("track=test native_trusted", "sess-a-trusted"),
        ] {
            let read_ev = build_pretool_event(
                session_id,
                &fx.worktree_b,
                "read_file",
                &format!(r#"{{"path":{}}}"#, json_quote(&in_scope.to_string_lossy())),
            );
            let res_read = fx.run_guard(host, &read_ev);
            assert_hook_guard_deny(
                host,
                &res_read,
                Some("TRACK_A_REQUIRES_WORKERNEL_MANAGED"),
                &format!("{mode_label} read_file"),
            );

            let shell_ev = build_pretool_event(
                session_id,
                &fx.worktree_b,
                "bash",
                r#"{"command":"pytest -q"}"#,
            );
            let res_shell = fx.run_guard(host, &shell_ev);
            assert_hook_guard_deny(
                host,
                &res_shell,
                Some("TRACK_A_REQUIRES_WORKERNEL_MANAGED"),
                &format!("{mode_label} bash"),
            );
        }
    }
}

#[test]
fn hook_guard_codex_subagent_stop_strict_additional_properties_schema() {
    let fx = HookFixture::new("hg-codex-subagent-stop");
    let allowed_keys: BTreeSet<&str> = [
        "continue",
        "decision",
        "reason",
        "stopReason",
        "suppressOutput",
        "systemMessage",
    ]
    .into_iter()
    .collect();
    let forbidden_fabricated_keys = [
        "updatedOutput",
        "overwriteResult",
        "updatedMessage",
        "replacementMessage",
        "overwrite",
        "updatedInput",
        "hookSpecificOutput",
        "last_assistant_message",
    ];

    for session_id in ["sess-b-clean", "sess-a-tamed", "sess-unbound-999"] {
        let payload = format!(
            r#"{{"hook_event_name":"SubagentStop","session_id":{},"cwd":{},"last_assistant_message":"Internal summary must not trigger fabricated replacement keys"}}"#,
            json_quote(session_id),
            json_quote(&fx.worktree_b.to_string_lossy())
        );
        let res = fx.run_guard(HookHost::Codex, &payload);
        assert_eq!(
            res.code,
            Some(0),
            "Codex SubagentStop ({session_id}) must exit 0\n{}",
            res.combined()
        );
        assert_mitnc_clean(&res.stdout, "Codex SubagentStop stdout");

        let json = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
            panic!(
                "Codex SubagentStop ({session_id}) must output valid JSON ({e})\n{}",
                res.combined()
            )
        });
        let obj = json.as_object().unwrap_or_else(|| {
            panic!("Codex SubagentStop ({session_id}) must output a JSON object: {json:?}")
        });

        for forbidden in forbidden_fabricated_keys {
            assert!(
                !obj.contains_key(forbidden),
                "Codex SubagentStop ({session_id}) MUST NOT fabricate key `{forbidden}`: {json:?}"
            );
        }
        for key in obj.keys() {
            assert!(
                allowed_keys.contains(key.as_str()),
                "Codex SubagentStop ({session_id}) violates additionalProperties:false with key `{key}`: {json:?}"
            );
        }
        if let Some(decision) = obj.get("decision") {
            assert_eq!(
                decision.as_str(),
                Some("block"),
                "Codex SubagentStop `decision` may only be \"block\": {json:?}"
            );
        }
    }
}

#[test]
fn hook_guard_agy_native_protojson_payload_compatibility() {
    let fx = HookFixture::new("hg-agy-protojson");
    let in_scope = fx.worktree_b.join("src/lib.rs");
    let git_cfg = fx.repo_root.join(".git/config");

    // AGY 1.6.1 native protojson: conversationId + hookEventName + toolCall.{id,name,args}
    let read_payload = format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":"sess-b-clean","cwd":{},"toolCall":{{"id":"toolu_01","name":"read_file","args":{{"Path":{}}}}}}}"#,
        json_quote(&fx.worktree_b.to_string_lossy()),
        json_quote(&in_scope.to_string_lossy())
    );
    let res_read = fx.run_guard(HookHost::Agy, &read_payload);
    assert_hook_guard_allow_plain(HookHost::Agy, &res_read, "AGY protojson in-scope read_file");

    let run_cmd = "cargo test --quiet";
    let run_payload = format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":"sess-b-clean","cwd":{},"toolCall":{{"id":"toolu_02","name":"run_command","args":{{"CommandLine":{}}}}}}}"#,
        json_quote(&fx.worktree_b.to_string_lossy()),
        json_quote(run_cmd)
    );
    let res_run = fx.run_guard(HookHost::Agy, &run_payload);
    assert_hook_guard_rewrite_to_box_run(
        HookHost::Agy,
        &res_run,
        &fx.box_dir,
        "att-001",
        run_cmd,
        &["cargo", "test", "--quiet"],
        "AGY protojson run_command rewrite",
    );

    let deny_payload = format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":"sess-b-clean","cwd":{},"toolCall":{{"id":"toolu_03","name":"read_file","args":{{"Path":{}}}}}}}"#,
        json_quote(&fx.worktree_b.to_string_lossy()),
        json_quote(&git_cfg.to_string_lossy())
    );
    let res_deny = fx.run_guard(HookHost::Agy, &deny_payload);
    assert_hook_guard_deny(HookHost::Agy, &res_deny, None, "AGY protojson .git/config");
}

// ============================================================================
// 2. `manakit attach` Tests (`MK-ADAPT-002`)
// ============================================================================

#[test]
fn attach_cloud_ok_writes_valid_manakit_toml_passes_checks_and_never_creates_private_vault() {
    let sb = TestSandbox::new("attach-cloud-ok");
    let vault = sb.init_cloud_vault("vault-cloud", Some("demo-app"));
    let repo = sb.init_governed_repo("repo-demo", "DemoApp");

    sb.run_manakit([
        OsStr::new("attach"),
        OsStr::new("--repo"),
        repo.as_os_str(),
        OsStr::new("--project-slug"),
        OsStr::new("demo-app"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--project-id"),
        OsStr::new("proj-demo-001"),
        OsStr::new("--privacy-tier"),
        OsStr::new("cloud-ok"),
        OsStr::new("--specs-authority"),
        OsStr::new("repo"),
    ])
    .assert_success("manakit attach cloud-ok");

    let toml_path = repo.join("manakit.toml");
    assert!(toml_path.is_file(), "expected manakit.toml to be written");
    let toml_text = fs::read_to_string(&toml_path).expect("read manakit.toml");
    assert_mitnc_clean(&toml_text, "manakit.toml");
    let kv = parse_top_level_toml_strings(&toml_text);

    assert_eq!(kv.get("project_slug").map(String::as_str), Some("demo-app"));
    assert_eq!(
        kv.get("project_id").map(String::as_str),
        Some("proj-demo-001")
    );
    assert_eq!(kv.get("privacy_tier").map(String::as_str), Some("cloud-ok"));
    assert_eq!(kv.get("specs_authority").map(String::as_str), Some("repo"));
    let vault_path_val = kv
        .get("vault_path")
        .unwrap_or_else(|| panic!("manakit.toml missing `vault_path`:\n{toml_text}"));
    assert!(
        paths_equivalent(Path::new(vault_path_val), &vault),
        "vault_path mismatch: got `{vault_path_val}`, expected `{}`",
        vault.display()
    );

    // Must pass both `manakit check` and `manakit vault check --root <vault> --repo <repo>`.
    sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()])
        .assert_success("manakit check after attach cloud-ok");
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--repo"),
        repo.as_os_str(),
        OsStr::new("--strict"),
    ])
    .assert_success("manakit vault check after attach cloud-ok");

    sb.assert_no_lazy_private_vault();

    // Coding projects have repo-only spec authority, including on re-attach.
    let invalid = sb.run_manakit([
        OsStr::new("attach"),
        OsStr::new("--repo"),
        repo.as_os_str(),
        OsStr::new("--project-slug"),
        OsStr::new("demo-app"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--specs-authority"),
        OsStr::new("vault"),
    ]);
    invalid.assert_failure("re-attach with vault specs authority");
    assert!(
        invalid.combined().contains("specs_authority") && invalid.combined().contains("repo"),
        "expected repo-only spec authority diagnostic:\n{}",
        invalid.combined()
    );
    assert_eq!(fs::read_to_string(&toml_path).unwrap(), toml_text);
    sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()])
        .assert_success("manakit check after rejected re-attach");
    sb.assert_no_lazy_private_vault();
}

#[test]
fn attach_rejects_incomplete_v2_cloud_vault_and_forbidden_specs_authority() {
    let sb = TestSandbox::new("attach-invalid-v2");
    let vault = sb.init_cloud_vault("vault-cloud", Some("demo"));
    let repo = sb.init_governed_repo("repo-demo", "Demo");
    for rel in [
        "AGENTS.md",
        "Dashboard.md",
        "10 - 🧠 Global/README.md",
        "20 - 🚀 Projects",
    ] {
        let original = vault.join(rel);
        let saved = sb.path("saved-entry");
        fs::rename(&original, &saved).unwrap();
        let result = sb.run_manakit([
            OsStr::new("attach"),
            OsStr::new("--repo"),
            repo.as_os_str(),
            OsStr::new("--project-slug"),
            OsStr::new("demo"),
            OsStr::new("--vault"),
            vault.as_os_str(),
        ]);
        fs::rename(&saved, &original).unwrap();
        result.assert_failure(&format!("incomplete cloud vault missing {rel}"));
        assert!(result.combined().contains(rel), "{}", result.combined());
        assert!(!repo.join("manakit.toml").exists());
        assert!(!repo.join(".coco-context").exists());
    }
    let before = collect_relative_files(&vault);
    let private = sb.path("private");
    for tier in ["cloud-ok", "LOCAL_ONLY"] {
        let invalid = sb.run_manakit([
            OsStr::new("attach"),
            OsStr::new("--repo"),
            repo.as_os_str(),
            OsStr::new("--project-slug"),
            OsStr::new("demo"),
            OsStr::new("--vault"),
            vault.as_os_str(),
            OsStr::new("--privacy-tier"),
            OsStr::new(tier),
            OsStr::new("--private-vault"),
            private.as_os_str(),
            OsStr::new("--specs-authority"),
            OsStr::new("vault"),
        ]);
        invalid.assert_failure("fresh attach with vault specs authority");
        assert!(
            invalid.combined().contains("specs_authority") && invalid.combined().contains("repo")
        );
        assert!(!repo.join("manakit.toml").exists());
        assert!(!repo.join(".coco-context").exists());
        assert!(!private.exists());
    }
    assert_eq!(before, collect_relative_files(&vault));
    sb.assert_no_lazy_private_vault();
}

#[test]
fn attach_local_only_and_cli_alias_lazily_init_private_vault_with_zero_cloud_writes() {
    let sb = TestSandbox::new("attach-local-only");
    let cloud_vault = sb.init_cloud_vault("vault-cloud", None);
    let cloud_before = collect_relative_files(&cloud_vault);

    for (tier_arg, slug, repo_rel, priv_rel) in [
        (
            "LOCAL_ONLY",
            "secret-alpha",
            "repo-alpha",
            "private-vault-alpha",
        ),
        (
            "local-only",
            "secret-beta",
            "repo-beta",
            "private-vault-beta",
        ),
    ] {
        let repo = sb.init_governed_repo(repo_rel, slug);
        let priv_vault = sb.path(priv_rel);
        assert!(
            !priv_vault.exists(),
            "private vault must not exist before attach"
        );

        sb.run_manakit([
            OsStr::new("attach"),
            OsStr::new("--repo"),
            repo.as_os_str(),
            OsStr::new("--project-slug"),
            OsStr::new(slug),
            OsStr::new("--vault"),
            cloud_vault.as_os_str(),
            OsStr::new("--privacy-tier"),
            OsStr::new(tier_arg),
            OsStr::new("--private-vault"),
            priv_vault.as_os_str(),
            OsStr::new("--specs-authority"),
            OsStr::new("repo"),
        ])
        .assert_success(&format!("manakit attach --privacy-tier {tier_arg}"));

        let toml_text =
            fs::read_to_string(repo.join("manakit.toml")).expect("read LOCAL_ONLY manakit.toml");
        let kv = parse_top_level_toml_strings(&toml_text);
        assert_eq!(
            kv.get("privacy_tier").map(String::as_str),
            Some("LOCAL_ONLY"),
            "CLI tier `{tier_arg}` MUST normalize strictly to \"LOCAL_ONLY\" in manakit.toml:\n{toml_text}"
        );
        assert_eq!(kv.get("project_slug").map(String::as_str), Some(slug));
        assert!(
            kv.contains_key("vault_path"),
            "manakit.toml must contain vault_path:\n{toml_text}"
        );
        let points_to_priv = kv
            .get("local_private_vault_path")
            .is_some_and(|p| paths_equivalent(Path::new(p), &priv_vault))
            || kv
                .get("vault_path")
                .is_some_and(|p| paths_equivalent(Path::new(p), &priv_vault));
        assert!(
            points_to_priv,
            "LOCAL_ONLY manakit.toml must record private vault `{}` in `local_private_vault_path` or `vault_path`:\n{toml_text}",
            priv_vault.display()
        );

        // Private vault must be lazily initialized with the project space.
        assert!(
            priv_vault.join("AGENTS.md").is_file(),
            "private vault AGENTS.md must be lazily initialized"
        );
        let proj_dir = priv_vault.join(DIR_PROJECTS).join(slug);
        assert!(
            proj_dir.join("README.md").is_file(),
            "private project hub must exist at {}",
            proj_dir.display()
        );
        assert!(!proj_dir.join("AGENTS.md").exists());
        let hub = fs::read_to_string(proj_dir.join("README.md")).unwrap();
        assert!(hub.contains("privacy_tier: LOCAL_ONLY"));
        for rel in [
            "Dashboard.md",
            "10 - 🧠 Global/README.md",
            "20 - 🚀 Projects/_template/README.md",
        ] {
            assert!(priv_vault.join(rel).is_file(), "missing private {rel}");
        }
        for rel in [
            "00 - 📪 Inbox/proposals",
            "00 - 📪 Inbox/quick-captures",
            "10 - 🧠 Global/preferences",
            "10 - 🧠 Global/standards",
            "10 - 🧠 Global/stack",
            "10 - 🧠 Global/playbooks",
        ] {
            assert!(priv_vault.join(rel).is_dir(), "missing private {rel}");
        }
        let current_md = fs::read_to_string(proj_dir.join("handoffs/CURRENT.md"))
            .expect("read private handoffs/CURRENT.md");
        assert!(
            current_md.contains("privacy_tier: LOCAL_ONLY"),
            "private handoffs/CURRENT.md must declare LOCAL_ONLY"
        );

        // ZERO bytes written to cloud vault!
        assert!(
            !cloud_vault.join(DIR_PROJECTS).join(slug).exists(),
            "LOCAL_ONLY project `{slug}` must NOT exist in cloud vault"
        );
        let cloud_after = collect_relative_files(&cloud_vault);
        assert_eq!(
            cloud_before, cloud_after,
            "LOCAL_ONLY attach must write 0 bytes to cloud vault"
        );

        // Both `manakit check` and `manakit vault check --allow-local-only` must pass.
        sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()])
            .assert_success(&format!("manakit check for {slug}"));
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            priv_vault.as_os_str(),
            OsStr::new("--repo"),
            repo.as_os_str(),
            OsStr::new("--allow-local-only"),
            OsStr::new("--strict"),
        ])
        .assert_success(&format!("manakit vault check for {slug}"));
    }

    sb.assert_no_lazy_private_vault();
}

#[test]
fn attach_local_only_rejects_cloud_sync_paths_and_same_vault() {
    let sb = TestSandbox::new("attach-local-reject");
    let cloud_vault = sb.init_cloud_vault("vault-cloud", None);
    let cloud_before = collect_relative_files(&cloud_vault);

    let forbidden_targets: Vec<(&str, PathBuf, PathBuf)> = vec![
        (
            "Google Drive path",
            sb.path("Google Drive/Mirrors/priv-vault"),
            sb.path("Google Drive/Mirrors/priv-vault"),
        ),
        (
            "CloudStorage path",
            sb.path("Library/CloudStorage/GoogleDrive-user/priv-vault"),
            sb.path("Library/CloudStorage/GoogleDrive-user/priv-vault"),
        ),
        (
            "Mobile Documents path",
            sb.path("Library/Mobile Documents/com~apple~CloudDocs/priv-vault"),
            sb.path("Library/Mobile Documents/com~apple~CloudDocs/priv-vault"),
        ),
        (
            "same as cloud --vault",
            cloud_vault.clone(),
            cloud_vault.clone(),
        ),
    ];

    for (idx, (label, bad_priv_arg, check_path)) in forbidden_targets.iter().enumerate() {
        let slug = format!("blocked-secret-{idx}");
        let repo = sb.init_governed_repo(&format!("repo-reject-{idx}"), &slug);
        let res = sb.run_manakit([
            OsStr::new("attach"),
            OsStr::new("--repo"),
            repo.as_os_str(),
            OsStr::new("--project-slug"),
            OsStr::new(&slug),
            OsStr::new("--vault"),
            cloud_vault.as_os_str(),
            OsStr::new("--privacy-tier"),
            OsStr::new("LOCAL_ONLY"),
            OsStr::new("--private-vault"),
            bad_priv_arg.as_os_str(),
        ]);
        res.assert_failure(&format!("attach LOCAL_ONLY must reject {label}"));
        assert!(
            !repo.join("manakit.toml").exists(),
            "rejected attach ({label}) must not write manakit.toml"
        );
        if check_path != &cloud_vault {
            assert!(
                !check_path.exists(),
                "rejected attach ({label}) must not create {}",
                check_path.display()
            );
        }
    }

    assert_eq!(
        cloud_before,
        collect_relative_files(&cloud_vault),
        "rejected LOCAL_ONLY attaches must write 0 bytes to cloud vault"
    );
    sb.assert_no_lazy_private_vault();
}

#[cfg(unix)]
#[test]
fn attach_rejects_symlink_manakit_toml_and_symlink_repo_target() {
    use std::os::unix::fs::symlink;

    let sb = TestSandbox::new("attach-symlink");
    let vault = sb.init_cloud_vault("vault", Some("demo-link"));

    // 1. Symlinked manakit.toml inside repo
    let repo1 = sb.init_governed_repo("repo-symlink-toml", "DemoLink");
    let outside_toml = sb.path("outside-sentinel.toml");
    write_file(&outside_toml, "sentinel = true\n");
    symlink(&outside_toml, repo1.join("manakit.toml")).expect("create manakit.toml symlink");

    sb.run_manakit([
        OsStr::new("attach"),
        OsStr::new("--repo"),
        repo1.as_os_str(),
        OsStr::new("--project-slug"),
        OsStr::new("demo-link"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ])
    .assert_failure("attach must reject symlinked manakit.toml");
    assert_eq!(
        fs::read_to_string(&outside_toml).unwrap(),
        "sentinel = true\n",
        "symlink target must not be overwritten"
    );
    assert!(
        fs::symlink_metadata(repo1.join("manakit.toml"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "manakit.toml symlink must remain untouched"
    );

    // 2. Symlinked --repo directory target
    let real_repo = sb.init_governed_repo("real-repo", "RealRepo");
    let symlink_repo = sb.path("symlink-repo");
    symlink(&real_repo, &symlink_repo).expect("create symlink repo");

    sb.run_manakit([
        OsStr::new("attach"),
        OsStr::new("--repo"),
        symlink_repo.as_os_str(),
        OsStr::new("--project-slug"),
        OsStr::new("demo-link"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ])
    .assert_failure("attach must reject symlinked --repo target");
    assert!(
        !real_repo.join("manakit.toml").exists(),
        "attach must not write through symlinked --repo"
    );
}

// ============================================================================
// 3. `manakit adapter install` Tests (`MK-ADAPT-001`, `MK-ADAPT-003`)
// ============================================================================

const CODEX_ADAPTER_FILES: &[&str] = &[
    ".codex/hooks.json",
    ".codex/config.toml",
    ".codex/skills/coco-workernel/SKILL.md",
];

const AGY_ADAPTER_FILES: &[&str] = &[
    ".agents/plugins/coco-workernel/rules/AGENTS.md",
    ".agents/plugins/coco-workernel/plugin.json",
    ".agents/plugins/coco-workernel/hooks.json",
    ".agents/plugins/coco-workernel/mcp_config.json",
    ".agents/plugins/coco-workernel/skills/coco-workernel/SKILL.md",
    ".agents/agents/track-a-oracle.md",
    ".agents/agents/track-b-business.md",
    ".agents/agents/track-c-cicd.md",
];

#[test]
fn adapter_install_all_writes_complete_valid_mitnc_clean_assets_without_touching_home() {
    let sb = TestSandbox::new("adapter-install-all");
    let repo = sb.init_governed_repo("repo-all", "AdapterAll");

    // Pre-populate sentinel files under isolated $HOME/.codex and $HOME/.agents to verify zero mutation.
    let home_codex_sentinel = sb.home.join(".codex/user-sentinel.toml");
    let home_agents_sentinel = sb.home.join(".agents/user-sentinel.json");
    write_file(&home_codex_sentinel, "user_owned = true\n");
    write_file(&home_agents_sentinel, "{\"user_owned\":true}\n");
    let home_codex_before = collect_relative_files(&sb.home.join(".codex"));
    let home_agents_before = collect_relative_files(&sb.home.join(".agents"));

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("manakit adapter install --host all");

    // Verify all expected adapter files exist, are non-empty, MITNC-1.0 clean, and have no unresolved placeholders.
    for rel in CODEX_ADAPTER_FILES.iter().chain(AGY_ADAPTER_FILES.iter()) {
        let full = repo.join(rel);
        assert!(
            full.is_file(),
            "expected installed adapter file {}",
            full.display()
        );
        let text = fs::read_to_string(&full)
            .unwrap_or_else(|e| panic!("failed reading {} as UTF-8: {e}", full.display()));
        assert!(
            !text.trim().is_empty(),
            "installed adapter file {rel} must be non-empty"
        );
        assert_mitnc_clean(&text, rel);
        assert!(
            !text.contains("/Users/"),
            "default installed adapter file {rel} must not contain hardcoded /Users/ paths"
        );
        assert!(
            !text.contains("{{"),
            "installed adapter file {rel} contains unresolved template placeholder:\n{text}"
        );
    }

    // Zero leftover `.tmpl` files anywhere in the repo.
    let all_repo_files = collect_relative_files(&repo);
    let tmpl_files: Vec<&PathBuf> = all_repo_files
        .keys()
        .filter(|rel| rel.extension().and_then(OsStr::to_str) == Some("tmpl"))
        .collect();
    assert!(
        tmpl_files.is_empty(),
        "found leftover .tmpl files in repo after adapter install: {tmpl_files:?}"
    );

    // Validate JSON syntax and core wiring of installed configs.
    let codex_hooks_text = fs::read_to_string(repo.join(".codex/hooks.json")).unwrap();
    let _ = JsonParser::parse(&codex_hooks_text).expect(".codex/hooks.json must be valid JSON");
    for needle in [
        "PreToolUse",
        "SubagentStart",
        "SubagentStop",
        "hook-guard",
        "codex",
    ] {
        assert!(
            codex_hooks_text.contains(needle),
            ".codex/hooks.json missing `{needle}`:\n{codex_hooks_text}"
        );
    }

    let codex_toml_text = fs::read_to_string(repo.join(".codex/config.toml")).unwrap();
    assert!(
        codex_toml_text.contains("workernel-mcp"),
        ".codex/config.toml must reference workernel-mcp:\n{codex_toml_text}"
    );

    let agy_plugin_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/plugin.json")).unwrap();
    let agy_plugin_json = JsonParser::parse(&agy_plugin_text)
        .expect(".agents/plugins/coco-workernel/plugin.json must be valid JSON");
    assert_eq!(
        agy_plugin_json
            .as_object()
            .and_then(|m| m.get("name"))
            .and_then(JsonVal::as_str),
        Some("coco-workernel"),
        ".agents/plugins/coco-workernel/plugin.json must set name == \"coco-workernel\":\n{agy_plugin_text}"
    );

    let agy_hooks_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/hooks.json")).unwrap();
    let _ = JsonParser::parse(&agy_hooks_text)
        .expect(".agents/plugins/coco-workernel/hooks.json must be valid JSON");
    for needle in [
        "PreToolUse",
        "PostToolUse",
        "SessionStart",
        "Stop",
        "hook-guard",
        "agy",
    ] {
        assert!(
            agy_hooks_text.contains(needle),
            ".agents/plugins/coco-workernel/hooks.json missing `{needle}`:\n{agy_hooks_text}"
        );
    }

    let agy_mcp_text =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/mcp_config.json")).unwrap();
    let agy_mcp_json = JsonParser::parse(&agy_mcp_text)
        .expect(".agents/plugins/coco-workernel/mcp_config.json must be valid JSON");
    assert!(
        agy_mcp_json
            .as_object()
            .is_some_and(|m| m.contains_key("mcpServers")),
        ".agents/plugins/coco-workernel/mcp_config.json must contain `mcpServers`:\n{agy_mcp_text}"
    );
    assert!(
        agy_mcp_text.contains("workernel-mcp"),
        ".agents/plugins/coco-workernel/mcp_config.json must reference workernel-mcp:\n{agy_mcp_text}"
    );

    let track_a_md = fs::read_to_string(repo.join(".agents/agents/track-a-oracle.md")).unwrap();
    assert!(
        track_a_md.contains("workernel_managed"),
        "track-a-oracle.md must mandate workernel_managed:\n{track_a_md}"
    );

    // Zero mutations to $HOME/.codex or $HOME/.agents.
    assert_eq!(
        home_codex_before,
        collect_relative_files(&sb.home.join(".codex")),
        "adapter install MUST NOT mutate $HOME/.codex"
    );
    assert_eq!(
        home_agents_before,
        collect_relative_files(&sb.home.join(".agents")),
        "adapter install MUST NOT mutate $HOME/.agents"
    );

    // `manakit check` must still pass cleanly after adapter install.
    sb.run_manakit([OsStr::new("check"), OsStr::new("--root"), repo.as_os_str()])
        .assert_success("manakit check after adapter install");

    // Verify custom --manakit-bin and --workernel-mcp-bin rendering in a clean repo (and untouched empty HOME).
    let sb2 = TestSandbox::new("adapter-custom-bins");
    let repo2 = sb2.init_governed_repo("repo-custom", "AdapterCustom");
    let custom_manakit = sb2.path("custom-bin/manakit-custom");
    let custom_mcp = sb2.path("custom-bin/workernel-mcp-custom");

    sb2.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo2.as_os_str(),
        OsStr::new("--manakit-bin"),
        custom_manakit.as_os_str(),
        OsStr::new("--workernel-mcp-bin"),
        custom_mcp.as_os_str(),
    ])
    .assert_success("adapter install with custom binary paths");

    let custom_manakit_s = custom_manakit.to_string_lossy();
    let custom_mcp_s = custom_mcp.to_string_lossy();
    assert!(
        fs::read_to_string(repo2.join(".codex/hooks.json"))
            .unwrap()
            .contains(custom_manakit_s.as_ref()),
        ".codex/hooks.json must embed custom --manakit-bin"
    );
    assert!(
        fs::read_to_string(repo2.join(".agents/plugins/coco-workernel/hooks.json"))
            .unwrap()
            .contains(custom_manakit_s.as_ref()),
        ".agents/plugins/coco-workernel/hooks.json must embed custom --manakit-bin"
    );
    assert!(
        fs::read_to_string(repo2.join(".codex/config.toml"))
            .unwrap()
            .contains(custom_mcp_s.as_ref()),
        ".codex/config.toml must embed custom --workernel-mcp-bin"
    );
    assert!(
        fs::read_to_string(repo2.join(".agents/plugins/coco-workernel/mcp_config.json"))
            .unwrap()
            .contains(custom_mcp_s.as_ref()),
        ".agents/plugins/coco-workernel/mcp_config.json must embed custom --workernel-mcp-bin"
    );
    assert!(
        !sb2.home.join(".codex").exists(),
        "adapter install must not create $HOME/.codex"
    );
    assert!(
        !sb2.home.join(".agents").exists(),
        "adapter install must not create $HOME/.agents"
    );
    sb2.assert_no_lazy_private_vault();
}

#[test]
fn adapter_install_host_filtering_codex_only_and_agy_only() {
    let sb = TestSandbox::new("adapter-host-filter");

    let repo_codex = sb.init_governed_repo("repo-codex", "CodexOnly");
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("codex"),
        OsStr::new("--target"),
        repo_codex.as_os_str(),
    ])
    .assert_success("adapter install --host codex");
    for rel in CODEX_ADAPTER_FILES {
        assert!(repo_codex.join(rel).is_file(), "missing {rel}");
    }
    assert!(
        !repo_codex.join(".agents").exists(),
        "--host codex must not create .agents/"
    );

    let repo_agy = sb.init_governed_repo("repo-agy", "AgyOnly");
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("agy"),
        OsStr::new("--target"),
        repo_agy.as_os_str(),
    ])
    .assert_success("adapter install --host agy");
    for rel in AGY_ADAPTER_FILES {
        assert!(repo_agy.join(rel).is_file(), "missing {rel}");
    }
    assert!(
        !repo_agy.join(".codex").exists(),
        "--host agy must not create .codex/"
    );
}

#[test]
fn adapter_install_idempotent_repeat_conflict_protection_and_force_override() {
    let sb = TestSandbox::new("adapter-idempotent-force");
    let repo = sb.init_governed_repo("repo-idem", "AdapterIdem");

    // 1. Initial install
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("initial adapter install");

    let canonical_codex_hooks = fs::read_to_string(repo.join(".codex/hooks.json")).unwrap();
    let canonical_agy_mcp =
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/mcp_config.json")).unwrap();

    // 2. Idempotent repeat install without --force MUST succeed.
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_success("idempotent repeat adapter install");

    // 3. Conflicting manual edit on .codex/hooks.json fails without --force and preserves edit.
    let manual_codex = "{\"manual_edit\":true}\n";
    write_file(&repo.join(".codex/hooks.json"), manual_codex);

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_failure("conflicting .codex/hooks.json must fail without --force");
    assert_eq!(
        fs::read_to_string(repo.join(".codex/hooks.json")).unwrap(),
        manual_codex,
        "failed install without --force must preserve manual edit"
    );

    // 4. With --force, install succeeds and restores canonical content.
    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("all"),
        OsStr::new("--target"),
        repo.as_os_str(),
        OsStr::new("--force"),
    ])
    .assert_success("adapter install --force overwrites conflict");
    assert_eq!(
        fs::read_to_string(repo.join(".codex/hooks.json")).unwrap(),
        canonical_codex_hooks
    );

    // 5. Same conflict check on .agents/plugins/coco-workernel/mcp_config.json.
    let manual_agy = "{\"manual_mcp\":true}\n";
    write_file(
        &repo.join(".agents/plugins/coco-workernel/mcp_config.json"),
        manual_agy,
    );

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("agy"),
        OsStr::new("--target"),
        repo.as_os_str(),
    ])
    .assert_failure(
        "conflicting .agents/plugins/coco-workernel/mcp_config.json must fail without --force",
    );
    assert_eq!(
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/mcp_config.json")).unwrap(),
        manual_agy
    );

    sb.run_manakit([
        OsStr::new("adapter"),
        OsStr::new("install"),
        OsStr::new("--host"),
        OsStr::new("agy"),
        OsStr::new("--target"),
        repo.as_os_str(),
        OsStr::new("--force"),
    ])
    .assert_success("adapter install --host agy --force");
    assert_eq!(
        fs::read_to_string(repo.join(".agents/plugins/coco-workernel/mcp_config.json")).unwrap(),
        canonical_agy_mcp
    );
}

#[cfg(unix)]
#[test]
fn adapter_install_refuses_symlink_file_and_symlink_dir_even_with_force() {
    use std::os::unix::fs::symlink;

    let sb = TestSandbox::new("adapter-symlink");

    // 1. Symlinked file target `.codex/hooks.json`
    let repo1 = sb.init_governed_repo("repo-sym-file", "SymFile");
    fs::create_dir_all(repo1.join(".codex")).unwrap();
    let outside_file = sb.path("outside-hooks.json");
    write_file(&outside_file, "{\"do_not_clobber\":true}\n");
    symlink(&outside_file, repo1.join(".codex/hooks.json")).expect("create hooks symlink");

    for force in [false, true] {
        let mut args: Vec<OsString> = vec![
            OsString::from("adapter"),
            OsString::from("install"),
            OsString::from("--host"),
            OsString::from("codex"),
            OsString::from("--target"),
            repo1.as_os_str().to_os_string(),
        ];
        if force {
            args.push(OsString::from("--force"));
        }
        sb.run_manakit(&args).assert_failure(&format!(
            "adapter install must refuse symlinked hooks.json (force={force})"
        ));
        assert_eq!(
            fs::read_to_string(&outside_file).unwrap(),
            "{\"do_not_clobber\":true}\n",
            "outside symlink target must remain untouched"
        );
    }

    // 2. Symlinked `.agents` directory target
    let repo2 = sb.init_governed_repo("repo-sym-dir", "SymDir");
    let outside_dir = sb.path("outside-agents-dir");
    fs::create_dir_all(&outside_dir).unwrap();
    symlink(&outside_dir, repo2.join(".agents")).expect("create .agents dir symlink");

    for force in [false, true] {
        let mut args: Vec<OsString> = vec![
            OsString::from("adapter"),
            OsString::from("install"),
            OsStr::new("--host").to_os_string(),
            OsStr::new("agy").to_os_string(),
            OsStr::new("--target").to_os_string(),
            repo2.as_os_str().to_os_string(),
        ];
        if force {
            args.push(OsString::from("--force"));
        }
        sb.run_manakit(&args).assert_failure(&format!(
            "adapter install must refuse symlinked .agents dir (force={force})"
        ));
        assert_eq!(
            fs::read_dir(&outside_dir).unwrap().count(),
            0,
            "outside symlinked .agents target must remain empty"
        );
    }
}

// ============================================================================
// 4. `manakit adapter doctor` Tests (`MK-ADAPT-003`, `MK-M0-002`)
// ============================================================================

fn find_doctor_host_object<'a>(
    root: &'a BTreeMap<String, JsonVal>,
    host: &str,
) -> Option<&'a BTreeMap<String, JsonVal>> {
    // Layout A: {"hosts": {"codex": {...}, "agy": {...}}}
    if let Some(hosts_obj) = root.get("hosts").and_then(JsonVal::as_object) {
        if let Some(obj) = hosts_obj.get(host).and_then(JsonVal::as_object) {
            return Some(obj);
        }
    }
    // Layout B: {"hosts": [{"host": "codex", ...}, ...]}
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
    // Layout C: top-level {"codex": {...}, "agy": {...}}
    if let Some(obj) = root.get(host).and_then(JsonVal::as_object) {
        return Some(obj);
    }
    None
}

fn setup_attached_and_installed_repo(
    sb: &TestSandbox,
    slug: &str,
    host: &str,
) -> (PathBuf, PathBuf) {
    let vault = sb.init_cloud_vault(&format!("vault-{slug}"), Some(slug));
    let repo = sb.init_governed_repo(&format!("repo-{slug}"), slug);
    let dummy_mcp = sb.create_dummy_executable("workernel-mcp");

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
    .assert_success("attach repo for doctor");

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
    .assert_success("install adapter for doctor");

    (repo, vault)
}

#[test]
fn adapter_doctor_passes_clean_repo_with_truthful_conservative_admission_json() {
    let sb = TestSandbox::new("adapter-doctor-ok");
    let (repo, _vault) = setup_attached_and_installed_repo(&sb, "doc-ok", "all");

    let res = sb.run_manakit_with_path(
        [
            OsStr::new("adapter"),
            OsStr::new("doctor"),
            OsStr::new("--target"),
            repo.as_os_str(),
            OsStr::new("--json"),
        ],
        &sb.bin_dir,
    );
    res.assert_success("manakit adapter doctor --json on cleanly attached + installed repo");
    assert_mitnc_clean(&res.stdout, "adapter doctor --json stdout");

    let json = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
        panic!(
            "adapter doctor --json must output valid JSON ({e})\n{}",
            res.combined()
        )
    });
    let root = json
        .as_object()
        .unwrap_or_else(|| panic!("adapter doctor --json must output JSON object: {json:?}"));

    for host in ["codex", "agy"] {
        let host_obj = find_doctor_host_object(root, host).unwrap_or_else(|| {
            panic!(
                "adapter doctor --json missing host entry `{host}` in:\n{}",
                res.stdout
            )
        });
        assert_eq!(
            host_obj
                .get("native_tamed_admitted")
                .and_then(JsonVal::as_bool),
            Some(false),
            "host `{host}` MUST truthfully report native_tamed_admitted == false: {host_obj:?}"
        );
        assert_eq!(
            host_obj.get("track_a_mode").and_then(JsonVal::as_str),
            Some("workernel_managed"),
            "host `{host}` MUST truthfully report track_a_mode == \"workernel_managed\": {host_obj:?}"
        );
    }

    // Human-readable (non-JSON) doctor output must also succeed.
    let res_text = sb.run_manakit_with_path(
        [
            OsStr::new("adapter"),
            OsStr::new("doctor"),
            OsStr::new("--target"),
            repo.as_os_str(),
        ],
        &sb.bin_dir,
    );
    res_text.assert_success("manakit adapter doctor (text mode)");
    assert_mitnc_clean(&res_text.stdout, "adapter doctor text stdout");

    // Host-scoped doctor checks must also succeed and report truthful admission per host.
    for host in ["codex", "agy"] {
        let (single_repo, _) =
            setup_attached_and_installed_repo(&sb, &format!("doc-only-{host}"), host);
        let res_single = sb.run_manakit_with_path(
            [
                OsStr::new("adapter"),
                OsStr::new("doctor"),
                OsStr::new("--target"),
                single_repo.as_os_str(),
                OsStr::new("--host"),
                OsStr::new(host),
                OsStr::new("--json"),
            ],
            &sb.bin_dir,
        );
        res_single.assert_success(&format!("adapter doctor --host {host} --json"));
        let parsed = JsonParser::parse(res_single.stdout.trim()).expect("valid scoped doctor JSON");
        let root_obj = parsed.as_object().expect("doctor JSON object");
        let host_obj = find_doctor_host_object(root_obj, host).unwrap_or_else(|| {
            panic!("scoped doctor --host {host} missing `{host}` object: {parsed:?}")
        });
        assert_eq!(
            host_obj
                .get("native_tamed_admitted")
                .and_then(JsonVal::as_bool),
            Some(false)
        );
        assert_eq!(
            host_obj.get("track_a_mode").and_then(JsonVal::as_str),
            Some("workernel_managed")
        );
    }

    sb.assert_no_lazy_private_vault();
}

#[test]
fn adapter_doctor_fails_on_missing_malformed_or_unwired_hooks_both_hosts() {
    enum Fault {
        Delete(&'static str),
        Overwrite(&'static str, &'static str),
    }

    let scenarios: [(&str, &str, Fault); 7] = [
        (
            "missing .codex/hooks.json",
            "all",
            Fault::Delete(".codex/hooks.json"),
        ),
        (
            "missing .agents/plugins/coco-workernel/hooks.json",
            "all",
            Fault::Delete(".agents/plugins/coco-workernel/hooks.json"),
        ),
        (
            "malformed .codex/hooks.json",
            "codex",
            Fault::Overwrite(".codex/hooks.json", "{malformed json"),
        ),
        (
            "malformed .agents/plugins/coco-workernel/hooks.json",
            "agy",
            Fault::Overwrite(
                ".agents/plugins/coco-workernel/hooks.json",
                "{malformed json",
            ),
        ),
        (
            "codex hooks.json missing hook-guard",
            "codex",
            Fault::Overwrite(
                ".codex/hooks.json",
                r#"{"hooks":{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"echo noop"}]}]}}"#,
            ),
        ),
        (
            "agy hooks.json missing hook-guard",
            "agy",
            Fault::Overwrite(
                ".agents/plugins/coco-workernel/hooks.json",
                r#"{"noop":{"PreToolUse":[{"matcher":"*","hooks":[{"type":"command","command":"echo noop"}]}]}}"#,
            ),
        ),
        (
            "malformed .agents/plugins/coco-workernel/mcp_config.json",
            "agy",
            Fault::Overwrite(
                ".agents/plugins/coco-workernel/mcp_config.json",
                "{broken mcp json",
            ),
        ),
    ];

    for (idx, (label, host_flag, fault)) in scenarios.iter().enumerate() {
        let sb = TestSandbox::new(&format!("doctor-fail-{idx}"));
        let (repo, _vault) =
            setup_attached_and_installed_repo(&sb, &format!("doc-fail-{idx}"), "all");

        match fault {
            Fault::Delete(rel) => fs::remove_file(repo.join(rel)).expect("delete fixture file"),
            Fault::Overwrite(rel, body) => write_file(&repo.join(rel), body),
        }

        let res = sb.run_manakit_with_path(
            [
                OsStr::new("adapter"),
                OsStr::new("doctor"),
                OsStr::new("--target"),
                repo.as_os_str(),
                OsStr::new("--host"),
                OsStr::new(host_flag),
                OsStr::new("--json"),
            ],
            &sb.bin_dir,
        );
        res.assert_failure(&format!("adapter doctor must fail when {label}"));
        assert_mitnc_clean(&res.stdout, &format!("doctor fail stdout ({label})"));

        // Under --json, structured JSON diagnostic output must still be valid JSON.
        let parsed = JsonParser::parse(res.stdout.trim()).unwrap_or_else(|e| {
            panic!(
                "adapter doctor --json must emit valid structured JSON even on failure ({label}): {e}\n{}",
                res.combined()
            )
        });
        assert!(
            parsed.as_object().is_some(),
            "doctor failure JSON must be an object ({label}): {parsed:?}"
        );
    }
}

#[test]
fn cross_review_shell_execution_fields_and_binding_options_are_denied() {
    let fx = HookFixture::new("review-shell");
    for host in HookHost::all() {
        for extra in [
            r#""shell":"/untrusted/custom-shell""#,
            r#""executable":"/untrusted/custom-shell""#,
            r#""args":["--cmd-b64","Li4u"]"#,
            r#""BypassSandbox":true"#,
            r#""bypass_sandbox":true"#,
        ] {
            let event = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "exec_command",
                &format!(r#"{{"command":"echo ok",{extra}}}"#),
            );
            assert_hook_guard_deny(host, &fx.run_guard(host, &event), None, extra);
        }
        let original = fs::read_to_string(&fx.state_file).unwrap();
        for (old, new) in [
            (
                json_quote(&fx.box_dir.to_string_lossy()),
                json_quote("relative/box"),
            ),
            (
                json_quote(&fx.box_dir.to_string_lossy()),
                json_quote("--box"),
            ),
            (json_quote("att-001"), json_quote("--cmd-b64")),
        ] {
            write_file(&fx.state_file, &original.replace(&old, &new));
            let event = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "exec_command",
                r#"{"command":"echo ok"}"#,
            );
            assert_hook_guard_deny(host, &fx.run_guard(host, &event), None, &new);
        }
        write_file(&fx.state_file, &original);
    }
}

#[test]
fn cross_review_fork_strings_and_aliases_are_denied() {
    let fx = HookFixture::new("review-fork");
    for host in HookHost::all() {
        for key in [
            "fork",
            "fork_session",
            "forkSession",
            "inherit_context",
            "inheritContext",
            "fork_from",
            "forkFrom",
        ] {
            let event = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                &format!(
                    r#"{{"path":"src/lib.rs",{key}:"coordinator"}}"#,
                    key = json_quote(key)
                ),
            );
            assert_hook_guard_deny(
                host,
                &fx.run_guard(host, &event),
                Some("FORK_NOT_ALLOWED"),
                key,
            );
        }
        for value in ["false", "null", r#""""#, r#""false""#] {
            let event = build_pretool_event(
                "sess-b-clean",
                &fx.worktree_b,
                "read_file",
                &format!(r#"{{"path":"src/lib.rs","fork":{value}}}"#),
            );
            assert_hook_guard_allow_plain(host, &fx.run_guard(host, &event), value);
        }
    }
}

#[test]
fn cross_review_lifecycle_events_use_host_schemas_and_binding_checks() {
    let fx = HookFixture::new("review-events");
    for (host, events) in [
        (HookHost::Codex, &["SubagentStart", "SubagentStop"][..]),
        (HookHost::Agy, &["SessionStart", "PostToolUse", "Stop"][..]),
    ] {
        for name in events {
            for identity in ["session_id", "conversationId"] {
                if matches!(host, HookHost::Codex) && identity == "conversationId" {
                    continue;
                }
                for (session, extra, reason) in [
                    ("sess-b-clean", "", None),
                    ("unbound", "", Some("UNBOUND_SESSION")),
                    (
                        "sess-b-clean",
                        r#", "fork":"coordinator""#,
                        Some("FORK_NOT_ALLOWED"),
                    ),
                    (
                        "sess-a-tamed",
                        "",
                        Some("TRACK_A_REQUIRES_WORKERNEL_MANAGED"),
                    ),
                ] {
                    let event = format!(
                        r#"{{"hook_event_name":{},{}:{}{extra}}}"#,
                        json_quote(name),
                        json_quote(identity),
                        json_quote(session)
                    );
                    let res = fx.run_guard(host, &event);
                    assert_eq!(res.code, Some(0), "{}", res.combined());
                    let json = JsonParser::parse(res.stdout.trim()).unwrap();
                    let obj = json.as_object().unwrap();
                    if let Some(reason) = reason {
                        match host {
                            HookHost::Codex => {
                                assert_eq!(obj.len(), 2, "{}", res.stdout);
                                assert_eq!(obj["decision"].as_str(), Some("block"));
                                assert!(obj["reason"].as_str().unwrap().starts_with(reason));
                            }
                            HookHost::Agy => match *name {
                                "SessionStart" => {
                                    assert_eq!(obj.len(), 1, "{}", res.stdout);
                                    assert!(!obj.contains_key("decision"), "{}", res.stdout);
                                    assert!(!obj.contains_key("reason"), "{}", res.stdout);
                                    let steps = obj
                                        .get("injectSteps")
                                        .and_then(JsonVal::as_array)
                                        .unwrap_or_else(|| {
                                            panic!(
                                                "AGY SessionStart violation must emit injectSteps: {}",
                                                res.stdout
                                            )
                                        });
                                    assert!(!steps.is_empty(), "{}", res.stdout);
                                    let msg = steps[0]
                                        .as_object()
                                        .and_then(|s| s.get("errorMessage"))
                                        .and_then(JsonVal::as_object)
                                        .and_then(|e| e.get("userMessage"))
                                        .and_then(JsonVal::as_str)
                                        .unwrap_or_else(|| {
                                            panic!(
                                                "AGY SessionStart injectSteps[0] missing errorMessage.userMessage: {}",
                                                res.stdout
                                            )
                                        });
                                    assert!(
                                        msg.contains(reason),
                                        "expected userMessage to contain `{reason}`, got `{msg}`"
                                    );
                                }
                                "PostToolUse" => {
                                    assert_eq!(obj.len(), 1, "{}", res.stdout);
                                    assert!(!obj.contains_key("decision"), "{}", res.stdout);
                                    assert!(!obj.contains_key("reason"), "{}", res.stdout);
                                    let overwritten = obj
                                        .get("overwriteResult")
                                        .and_then(JsonVal::as_str)
                                        .unwrap_or_else(|| {
                                            panic!(
                                                "AGY PostToolUse violation must emit overwriteResult: {}",
                                                res.stdout
                                            )
                                        });
                                    assert!(
                                        overwritten.contains(reason),
                                        "expected overwriteResult to contain `{reason}`, got `{overwritten}`"
                                    );
                                }
                                "Stop" => {
                                    assert_eq!(obj.len(), 2, "{}", res.stdout);
                                    assert_eq!(
                                        obj.get("decision").and_then(JsonVal::as_str),
                                        Some("continue"),
                                        "AGY Stop violation must emit decision == \"continue\": {}",
                                        res.stdout
                                    );
                                    let got = obj
                                        .get("reason")
                                        .and_then(JsonVal::as_str)
                                        .unwrap_or_else(|| {
                                            panic!(
                                                "AGY Stop violation missing reason: {}",
                                                res.stdout
                                            )
                                        });
                                    assert!(
                                        got.contains(reason),
                                        "expected Stop reason to contain `{reason}`, got `{got}`"
                                    );
                                }
                                other => panic!("unexpected AGY lifecycle event {other}"),
                            },
                        }
                    } else {
                        match host {
                            HookHost::Codex => {
                                assert_eq!(obj.len(), 1, "{}", res.stdout);
                                assert_eq!(obj["continue"].as_bool(), Some(true));
                            }
                            HookHost::Agy => match *name {
                                "SessionStart" | "PostToolUse" => {
                                    assert!(
                                        obj.is_empty(),
                                        "AGY {name} allow must emit empty object {{}}, got {}",
                                        res.stdout
                                    );
                                }
                                "Stop" => {
                                    assert_eq!(obj.len(), 1, "{}", res.stdout);
                                    assert_eq!(
                                        obj.get("decision").and_then(JsonVal::as_str),
                                        Some("allow"),
                                        "{}",
                                        res.stdout
                                    );
                                }
                                other => panic!("unexpected AGY lifecycle event {other}"),
                            },
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn cross_review_scan_root_and_canonical_aliases_preserve_denials() {
    let fx = HookFixture::new("review-scan");
    let root = fx.worktree_b.join("src");
    let original = fs::read_to_string(&fx.state_file).unwrap();
    for bound in [&root, &fs::canonicalize(&root).unwrap()] {
        write_file(
            &fx.state_file,
            &original.replace(
                &json_quote(&fx.worktree_b.to_string_lossy()),
                &json_quote(&bound.to_string_lossy()),
            ),
        );
        for host in HookHost::all() {
            for cwd in [&root, &fs::canonicalize(&root).unwrap()] {
                for (tool, input) in [
                    ("list_directory", r#"{"path":"."}"#),
                    ("list_dir", r#"{"path":"."}"#),
                    ("grep", r#"{"path":".","pattern":"ok"}"#),
                    ("glob", r#"{"pattern":"**/*.rs"}"#),
                ] {
                    let event = build_pretool_event("sess-b-clean", cwd, tool, input);
                    assert_hook_guard_allow_plain(host, &fx.run_guard(host, &event), tool);
                }
                let event =
                    build_pretool_event("sess-b-clean", cwd, "read_file", r#"{"path":"."}"#);
                assert_hook_guard_deny(
                    host,
                    &fx.run_guard(host, &event),
                    Some("OUT_OF_TRACK_SCOPE"),
                    "file tool root equality",
                );
            }
        }
    }
    for (suffix, code) in [
        (".git/config", "SENSITIVE_PATH"),
        ("tests/holdout/oracle.rs", "OUT_OF_TRACK_SCOPE"),
    ] {
        let protected = root.join(suffix);
        write_file(&protected, "protected");
        for host in HookHost::all() {
            let event =
                build_pretool_event("sess-b-clean", &root, "list_directory", r#"{"path":"."}"#);
            assert_hook_guard_deny(host, &fx.run_guard(host, &event), Some(code), suffix);
        }
        fs::remove_dir_all(root.join(suffix.split('/').next().unwrap())).unwrap();
    }
}

#[test]
fn cross_review_unknown_isolation_modes_and_extra_paths_are_denied() {
    let fx = HookFixture::new("review-mode-path");
    let state = fs::read_to_string(&fx.state_file).unwrap();
    write_file(&fx.state_file, &state.replace("native_tamed", "direct"));
    for host in HookHost::all() {
        for (session, code) in [
            ("sess-a-tamed", "TRACK_A_REQUIRES_WORKERNEL_MANAGED"),
            ("sess-b-clean", "INVALID_STATE"),
        ] {
            let event = build_pretool_event(
                session,
                &fx.worktree_b,
                "read_file",
                r#"{"path":"src/lib.rs"}"#,
            );
            assert_hook_guard_deny(host, &fx.run_guard(host, &event), Some(code), session);
        }
    }
    write_file(&fx.state_file, &state);
    for host in HookHost::all() {
        for key in ["TargetFile", "filePath", "dir", "directory", "paths"] {
            for (path, allowed) in [("src/lib.rs", true), (".git/HEAD", false)] {
                let value = if key == "paths" {
                    format!("[{}]", json_quote(path))
                } else {
                    json_quote(path)
                };
                let event = build_pretool_event(
                    "sess-b-clean",
                    &fx.worktree_b,
                    "read_file",
                    &format!(r#"{{"path":"src/lib.rs",{}:{value}}}"#, json_quote(key)),
                );
                let result = fx.run_guard(host, &event);
                if allowed {
                    assert_hook_guard_allow_plain(host, &result, key);
                } else {
                    assert_hook_guard_deny(host, &result, Some("SENSITIVE_PATH"), key);
                }
            }
        }
    }
}

#[test]
fn cross_review_adapter_rejects_blank_executables_without_writes() {
    let sb = TestSandbox::new("review-blank-bin");
    let repo = sb.path("repo");
    fs::create_dir_all(&repo).unwrap();
    for option in ["--manakit-bin", "--workernel-mcp-bin"] {
        for value in ["", "   "] {
            sb.run_manakit([
                OsStr::new("adapter"),
                OsStr::new("install"),
                OsStr::new("--host"),
                OsStr::new("all"),
                OsStr::new("--target"),
                repo.as_os_str(),
                OsStr::new(option),
                OsStr::new(value),
            ])
            .assert_failure("blank executable path");
            assert_eq!(fs::read_dir(&repo).unwrap().count(), 0);
        }
    }
}

#[test]
fn cross_review_doctor_requires_local_private_directory() {
    let sb = TestSandbox::new("review-private-dir");
    let (repo, _) = setup_attached_and_installed_repo(&sb, "private-dir", "all");
    sb.create_dummy_executable("codex");
    sb.create_dummy_executable("agy");
    let private = sb.path("local-private");
    let config = repo.join("manakit.toml");
    let text = fs::read_to_string(&config)
        .unwrap()
        .replace("\"cloud-ok\"", "\"LOCAL_ONLY\"");
    write_file(
        &config,
        &format!(
            "{text}\nlocal_private_vault_path = {}\n",
            json_quote(&private.to_string_lossy())
        ),
    );
    for kind in ["missing", "file", "directory"] {
        match kind {
            "file" => write_file(&private, "not a directory"),
            "directory" => {
                fs::remove_file(&private).unwrap();
                fs::create_dir_all(private.join("20 - 🚀 Projects/private-dir")).unwrap();
                write_file(&private.join("AGENTS.md"), "# Private Vault\n");
            }
            _ => {}
        }
        let result = sb.run_manakit_with_path(
            [
                OsStr::new("adapter"),
                OsStr::new("doctor"),
                OsStr::new("--target"),
                repo.as_os_str(),
                OsStr::new("--json"),
            ],
            &sb.bin_dir,
        );
        assert!(JsonParser::parse(result.stdout.trim())
            .unwrap()
            .as_object()
            .is_some());
        if kind == "directory" {
            result.assert_success("existing LOCAL_ONLY private directory");
        } else {
            result.assert_failure(kind);
            assert!(
                result.stdout.contains(if kind == "missing" {
                    "Private vault directory does not exist"
                } else {
                    "Not a directory"
                }),
                "{}",
                result.combined()
            );
        }
    }
}
