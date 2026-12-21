//! Integration tests for `manakit conventions` versioned bundle installation,
//! permission hardening, SHA-256 manifest verification, symlink defense, and
//! MITNC-1.0 / depersonalization content audit (`MK-REQ-002` / `MK-CONV-001..002`).
//!
//! Pure Rust `std` only (zero external test crates).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(0);

const EXPECTED_CONVENTION_FILES: &[&str] = &[
    "sdd.md",
    "git-flow.md",
    "testing-and-oracles.md",
    "security-fence.md",
    "feedback-templates.json",
];

struct ConvSandbox {
    root: PathBuf,
    home: PathBuf,
    coco_home: PathBuf,
}

impl ConvSandbox {
    fn new(label: &str) -> Self {
        let seq = SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "manakit-conv-test-{label}-{}-{seq}",
            std::process::id()
        ));
        let home = root.join("home");
        // Intentionally do NOT pre-create `coco_home` so `install` creates it with 0700.
        let coco_home = root.join("coco-home");
        fs::create_dir_all(&home).expect("create isolated HOME");
        Self {
            root,
            home,
            coco_home,
        }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn coco_home(&self) -> &Path {
        &self.coco_home
    }

    fn manakit_cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_manakit"));
        cmd.env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    }

    fn assert_no_lazy_private_vault(&self) {
        assert!(
            !self
                .home
                .join("Documents")
                .join("CoCo")
                .join("Vault")
                .exists(),
            "conventions commands must NOT create ~/Documents/CoCo/Vault"
        );
        assert!(
            !self.home.join("Vault-Local-Private").exists(),
            "conventions commands must NOT create ~/Vault-Local-Private"
        );
    }
}

impl Drop for ConvSandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn combined_output(output: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

// ---------------------------------------------------------------------------
// Independent pure-std SHA-256 (FIPS 180-4) for verifying manifest.json digests
// ---------------------------------------------------------------------------

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}

// ---------------------------------------------------------------------------
// Minimal pure-std JSON parser for validating manifest.json & feedback-templates.json
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool,
    Number,
    Str(String),
    Array(Vec<JsonVal>),
    Object(BTreeMap<String, JsonVal>),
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
        let val = p.parse_value()?;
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

    fn parse_value(&mut self) -> Result<JsonVal, String> {
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.expect_literal(b"true").map(|_| JsonVal::Bool),
            Some(b'f') => self.expect_literal(b"false").map(|_| JsonVal::Bool),
            Some(b'n') => self.expect_literal(b"null").map(|_| JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(|_| JsonVal::Number),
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

    fn parse_number(&mut self) -> Result<(), String> {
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
                return Err(format!("invalid fractional number at offset {start}"));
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
        Ok(())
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
                            if self.pos + 4 > self.bytes.len() {
                                return Err("truncated \\u escape".to_string());
                            }
                            let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .map_err(|e| e.to_string())?;
                            let code = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
                            self.pos += 4;
                            if let Some(ch) = char::from_u32(code) {
                                out.push(ch);
                            } else {
                                out.push('\u{FFFD}');
                            }
                        }
                        other => return Err(format!("invalid escape \\{other}")),
                    }
                }
                0x00..=0x1f => return Err(format!("unescaped control byte {b}")),
                _ => {
                    // Preserve UTF-8 multi-byte sequences cleanly
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.bytes[start..])
                        .map_err(|e| format!("invalid UTF-8: {e}"))?;
                    let ch = s.chars().next().ok_or_else(|| "empty utf8".to_string())?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        Err("unterminated string".to_string())
    }

    fn parse_array(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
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

    fn parse_object(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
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
            let val = self.parse_value()?;
            map.insert(key, val);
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

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn collect_manifest_hashes(val: &JsonVal, out: &mut BTreeMap<String, String>) {
    match val {
        JsonVal::Object(map) => {
            // Pattern 1: {"path": "sdd.md", "sha256": "<hex>"} (or file/name + hash/digest)
            let path_key =
                ["path", "file", "name", "rel_path"]
                    .iter()
                    .find_map(|k| match map.get(*k) {
                        Some(JsonVal::Str(s)) => Some(s.as_str()),
                        _ => None,
                    });
            let hash_val = ["sha256", "hash", "digest"]
                .iter()
                .find_map(|k| match map.get(*k) {
                    Some(JsonVal::Str(s)) if is_sha256_hex(s) => Some(s.as_str()),
                    _ => None,
                });
            if let (Some(p), Some(h)) = (path_key, hash_val) {
                out.insert(p.to_string(), h.to_string());
            }

            // Pattern 2: {"sdd.md": "<hex>"} or {"sdd.md": {"sha256": "<hex>"}}
            for (k, v) in map {
                match v {
                    JsonVal::Str(s)
                        if is_sha256_hex(s) && EXPECTED_CONVENTION_FILES.contains(&k.as_str()) =>
                    {
                        out.insert(k.clone(), s.clone());
                    }
                    JsonVal::Object(inner) if EXPECTED_CONVENTION_FILES.contains(&k.as_str()) => {
                        if let Some(h) = ["sha256", "hash", "digest"].iter().find_map(|hk| {
                            match inner.get(*hk) {
                                Some(JsonVal::Str(s)) if is_sha256_hex(s) => Some(s.as_str()),
                                _ => None,
                            }
                        }) {
                            out.insert(k.clone(), h.to_string());
                        }
                    }
                    _ => {}
                }
                collect_manifest_hashes(v, out);
            }
        }
        JsonVal::Array(items) => {
            for item in items {
                collect_manifest_hashes(item, out);
            }
        }
        _ => {}
    }
}

fn collect_template_entries<'a>(val: &'a JsonVal, out: &mut Vec<&'a BTreeMap<String, JsonVal>>) {
    match val {
        JsonVal::Object(map) => {
            if map.contains_key("template_id") {
                out.push(map);
            }
            for v in map.values() {
                collect_template_entries(v, out);
            }
        }
        JsonVal::Array(items) => {
            for item in items {
                collect_template_entries(item, out);
            }
        }
        _ => {}
    }
}

fn flip_one_ascii_byte_same_len(path: &Path) {
    let mut bytes = fs::read(path).expect("read file for 1-byte tamper");
    assert!(!bytes.is_empty(), "file must be non-empty before tamper");
    // Flip a single printable ASCII byte in-place to preserve exact byte length and valid UTF-8.
    let idx = bytes
        .iter()
        .position(|&b| b.is_ascii_alphanumeric())
        .unwrap_or(0);
    bytes[idx] = if bytes[idx] == b'X' { b'Y' } else { b'X' };
    fs::write(path, bytes).expect("write 1-byte tampered file");
}

#[test]
fn conventions_install_list_verify_explicit_coco_home_and_manifest_sha256() {
    // Sanity-check independent SHA-256 against NIST test vectors.
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let sb = ConvSandbox::new("install-explicit");
    let ver = "0.1.0";

    let install_out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "install",
            "--coco-home",
            sb.coco_home().to_str().unwrap(),
            "--version",
            ver,
        ])
        .output()
        .expect("run conventions install");
    assert!(
        install_out.status.success(),
        "conventions install failed:\n{}",
        combined_output(&install_out)
    );

    let ver_dir = sb.coco_home().join("manakit").join("conventions").join(ver);
    assert!(
        ver_dir.is_dir(),
        "expected version directory at {}",
        ver_dir.display()
    );

    for rel in EXPECTED_CONVENTION_FILES {
        let p = ver_dir.join(rel);
        assert!(
            p.is_file(),
            "missing installed convention file {}",
            p.display()
        );
    }
    let manifest_path = ver_dir.join("manifest.json");
    assert!(manifest_path.is_file(), "missing manifest.json");

    // Verify manifest.json is valid JSON with exact SHA-256 digests for all 5 files.
    let manifest_text = fs::read_to_string(&manifest_path).expect("read manifest.json");
    let manifest_json =
        JsonParser::parse(&manifest_text).expect("manifest.json must be valid JSON");
    let mut recorded_hashes = BTreeMap::new();
    collect_manifest_hashes(&manifest_json, &mut recorded_hashes);

    for rel in EXPECTED_CONVENTION_FILES {
        let actual_hash = sha256_hex(&fs::read(ver_dir.join(rel)).expect("read installed file"));
        let recorded = recorded_hashes.get(*rel).unwrap_or_else(|| {
            panic!("manifest.json missing SHA-256 entry for `{rel}`:\n{manifest_text}")
        });
        assert_eq!(
            recorded, &actual_hash,
            "SHA-256 mismatch in manifest.json for `{rel}`"
        );
    }

    // `list` succeeds and reports the installed version.
    let list_out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "list",
            "--coco-home",
            sb.coco_home().to_str().unwrap(),
        ])
        .output()
        .expect("run conventions list");
    assert!(
        list_out.status.success(),
        "conventions list failed:\n{}",
        combined_output(&list_out)
    );
    let list_stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(
        list_stdout.contains(ver),
        "conventions list must include installed version `{ver}`, got:\n{list_stdout}"
    );

    // `verify` exits 0 on untampered install.
    let verify_out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "verify",
            "--coco-home",
            sb.coco_home().to_str().unwrap(),
        ])
        .output()
        .expect("run conventions verify");
    assert!(
        verify_out.status.success(),
        "conventions verify must exit 0 on untampered bundle:\n{}",
        combined_output(&verify_out)
    );

    sb.assert_no_lazy_private_vault();
}

#[test]
fn conventions_respects_coco_home_env_var_without_flag() {
    let sb = ConvSandbox::new("env-coco-home");

    let install_out = sb
        .manakit_cmd()
        .args(["conventions", "install"])
        .output()
        .expect("run conventions install via COCO_HOME");
    assert!(
        install_out.status.success(),
        "conventions install via COCO_HOME failed:\n{}",
        combined_output(&install_out)
    );

    let conv_root = sb.coco_home().join("manakit").join("conventions");
    let installed_versions: Vec<String> = fs::read_dir(&conv_root)
        .expect("read conventions dir under COCO_HOME")
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert!(
        !installed_versions.is_empty(),
        "expected at least one installed version dir under {}",
        conv_root.display()
    );

    let list_out = sb
        .manakit_cmd()
        .args(["conventions", "list"])
        .output()
        .expect("run conventions list via COCO_HOME");
    assert!(
        list_out.status.success(),
        "conventions list via COCO_HOME failed:\n{}",
        combined_output(&list_out)
    );
    let list_stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(
        list_stdout.contains(&installed_versions[0]),
        "list output should contain installed version {}, got:\n{list_stdout}",
        installed_versions[0]
    );

    let verify_out = sb
        .manakit_cmd()
        .args(["conventions", "verify"])
        .output()
        .expect("run conventions verify via COCO_HOME");
    assert!(
        verify_out.status.success(),
        "conventions verify via COCO_HOME failed:\n{}",
        combined_output(&verify_out)
    );

    sb.assert_no_lazy_private_vault();
}

#[cfg(unix)]
#[test]
fn conventions_install_sets_0700_permissions_on_control_plane_dirs() {
    use std::os::unix::fs::PermissionsExt;

    let sb = ConvSandbox::new("unix-0700");
    let ver = "0.1.0";

    let out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "install",
            "--coco-home",
            sb.coco_home().to_str().unwrap(),
            "--version",
            ver,
        ])
        .output()
        .expect("run conventions install");
    assert!(
        out.status.success(),
        "conventions install failed:\n{}",
        combined_output(&out)
    );

    let expected_dirs = [
        sb.coco_home().to_path_buf(),
        sb.coco_home().join("manakit"),
        sb.coco_home().join("manakit").join("conventions").join(ver),
    ];

    for dir in &expected_dirs {
        let mode = fs::metadata(dir)
            .unwrap_or_else(|e| panic!("stat {}: {e}", dir.display()))
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(
            mode,
            0o700,
            "directory {} must have mode 0700, got {:04o}",
            dir.display(),
            mode
        );
    }

    sb.assert_no_lazy_private_vault();
}

#[test]
fn conventions_verify_detects_one_byte_tamper_missing_file_and_rogue_file() {
    let ver = "0.1.0";

    // 1. 1-byte tamper in sdd.md (same length)
    {
        let sb = ConvSandbox::new("tamper-sdd");
        let install_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "install",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
                "--version",
                ver,
            ])
            .output()
            .expect("install for tamper-sdd");
        assert!(install_out.status.success());

        let sdd_path = sb
            .coco_home()
            .join("manakit")
            .join("conventions")
            .join(ver)
            .join("sdd.md");
        flip_one_ascii_byte_same_len(&sdd_path);

        let verify_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "verify",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
            ])
            .output()
            .expect("verify tampered sdd.md");
        let diag = combined_output(&verify_out);
        assert!(
            !verify_out.status.success(),
            "verify MUST exit non-zero after 1-byte tamper of sdd.md:\n{diag}"
        );
        assert!(
            diag.contains("sdd.md"),
            "verify failure should report tampered file `sdd.md`, got:\n{diag}"
        );
    }

    // 2. 1-byte tamper in feedback-templates.json
    {
        let sb = ConvSandbox::new("tamper-templates");
        let install_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "install",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
                "--version",
                ver,
            ])
            .output()
            .expect("install for tamper-templates");
        assert!(install_out.status.success());

        let tpl_path = sb
            .coco_home()
            .join("manakit")
            .join("conventions")
            .join(ver)
            .join("feedback-templates.json");
        flip_one_ascii_byte_same_len(&tpl_path);

        let verify_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "verify",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
            ])
            .output()
            .expect("verify tampered feedback-templates.json");
        assert!(
            !verify_out.status.success(),
            "verify MUST exit non-zero after 1-byte tamper of feedback-templates.json:\n{}",
            combined_output(&verify_out)
        );
    }

    // 3. Missing file detection
    {
        let sb = ConvSandbox::new("missing-file");
        let install_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "install",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
                "--version",
                ver,
            ])
            .output()
            .expect("install for missing-file");
        assert!(install_out.status.success());

        let fence_path = sb
            .coco_home()
            .join("manakit")
            .join("conventions")
            .join(ver)
            .join("security-fence.md");
        fs::remove_file(&fence_path).expect("delete security-fence.md");

        let verify_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "verify",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
            ])
            .output()
            .expect("verify missing security-fence.md");
        let diag = combined_output(&verify_out);
        assert!(
            !verify_out.status.success(),
            "verify MUST exit non-zero when a manifest file is missing:\n{diag}"
        );
        assert!(
            diag.contains("security-fence.md"),
            "verify failure should report missing `security-fence.md`, got:\n{diag}"
        );
    }

    // 4. Unregistered extra rogue file detection
    {
        let sb = ConvSandbox::new("rogue-file");
        let install_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "install",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
                "--version",
                ver,
            ])
            .output()
            .expect("install for rogue-file");
        assert!(install_out.status.success());

        let rogue_path = sb
            .coco_home()
            .join("manakit")
            .join("conventions")
            .join(ver)
            .join("rogue-extra.md");
        fs::write(&rogue_path, "# Unregistered file\n").expect("drop rogue file");

        let verify_out = sb
            .manakit_cmd()
            .args([
                "conventions",
                "verify",
                "--coco-home",
                sb.coco_home().to_str().unwrap(),
            ])
            .output()
            .expect("verify with extra rogue file");
        let diag = combined_output(&verify_out);
        assert!(
            !verify_out.status.success(),
            "verify MUST exit non-zero when an unregistered extra file exists:\n{diag}"
        );
        assert!(
            diag.contains("rogue-extra.md"),
            "verify failure should report extra file `rogue-extra.md`, got:\n{diag}"
        );
    }
}

#[cfg(unix)]
#[test]
fn conventions_install_rejects_symlink_coco_home_without_writing_through() {
    use std::os::unix::fs::symlink;

    let sb = ConvSandbox::new("symlink-reject");
    let real_target = sb.path().join("real-target");
    fs::create_dir_all(&real_target).expect("create real target dir");
    let symlink_home = sb.path().join("symlink-coco-home");
    symlink(&real_target, &symlink_home).expect("create symlink coco_home");

    // 1. Reject via explicit `--coco-home`
    let flag_out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "install",
            "--coco-home",
            symlink_home.to_str().unwrap(),
            "--version",
            "0.1.0",
        ])
        .output()
        .expect("run conventions install with symlink --coco-home");
    assert!(
        !flag_out.status.success(),
        "conventions install MUST reject symlink --coco-home:\n{}",
        combined_output(&flag_out)
    );
    assert!(
        !real_target.join("manakit").exists(),
        "conventions install MUST NOT write through symlink target"
    );

    // 2. Reject via `COCO_HOME` env var
    let env_out = sb
        .manakit_cmd()
        .env("COCO_HOME", &symlink_home)
        .args(["conventions", "install", "--version", "0.1.0"])
        .output()
        .expect("run conventions install with symlink COCO_HOME");
    assert!(
        !env_out.status.success(),
        "conventions install MUST reject symlink COCO_HOME env var:\n{}",
        combined_output(&env_out)
    );
    assert!(
        !real_target.join("manakit").exists(),
        "conventions install via COCO_HOME MUST NOT write through symlink target"
    );

    sb.assert_no_lazy_private_vault();
}

#[test]
fn conventions_content_audit_zero_claude_zero_users_path_and_bounded_templates() {
    let sb = ConvSandbox::new("content-audit");
    let ver = "0.1.0";

    let install_out = sb
        .manakit_cmd()
        .args([
            "conventions",
            "install",
            "--coco-home",
            sb.coco_home().to_str().unwrap(),
            "--version",
            ver,
        ])
        .output()
        .expect("install conventions for content audit");
    assert!(
        install_out.status.success(),
        "conventions install failed:\n{}",
        combined_output(&install_out)
    );

    let ver_dir = sb.coco_home().join("manakit").join("conventions").join(ver);

    // Audit all bundled files + manifest.json for MITNC-1.0 & zero hardcoded home paths.
    for rel in EXPECTED_CONVENTION_FILES
        .iter()
        .copied()
        .chain(std::iter::once("manifest.json"))
    {
        let path = ver_dir.join(rel);
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {} as UTF-8: {e}", path.display()));
        assert!(
            !content.trim().is_empty(),
            "bundled file `{rel}` must be non-empty"
        );

        let lower = content.to_ascii_lowercase();
        assert!(
            !lower.contains("claude"),
            "MITNC-1.0 violation: bundled file `{rel}` must contain zero `claude` references"
        );
        assert!(
            !lower.contains("anthropic"),
            "MITNC-1.0 violation: bundled file `{rel}` must contain zero `anthropic` references"
        );
        assert!(
            !content.contains("/Users/"),
            "depersonalization violation: bundled file `{rel}` must contain zero `/Users/` paths"
        );
    }

    // Validate feedback-templates.json bounded `template_id` contract & absence of free-text passthrough.
    let templates_text =
        fs::read_to_string(ver_dir.join("feedback-templates.json")).expect("read templates");
    let templates_json =
        JsonParser::parse(&templates_text).expect("feedback-templates.json must be valid JSON");

    let mut entries = Vec::new();
    collect_template_entries(&templates_json, &mut entries);
    assert!(
        !entries.is_empty(),
        "feedback-templates.json must define at least one entry with `template_id`"
    );

    let forbidden_free_text_keys = [
        "free_text",
        "freeText",
        "raw_text",
        "raw_prompt",
        "passthrough",
        "arbitrary_text",
    ];
    let mut seen_ids = BTreeSet::new();

    for entry in entries {
        let id = match entry.get("template_id") {
            Some(JsonVal::Str(s)) => s,
            other => panic!("template_id must be a string, found: {other:?}"),
        };
        assert!(
            !id.is_empty()
                && id.len() <= 80
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.'),
            "template_id must be a bounded identifier without whitespace, got: {id:?}"
        );
        assert!(
            seen_ids.insert(id.clone()),
            "duplicate template_id found in feedback-templates.json: {id:?}"
        );

        for forbidden in forbidden_free_text_keys {
            assert!(
                !entry.contains_key(forbidden),
                "feedback-templates.json entry `{id}` must NOT expose free-text passthrough field `{forbidden}`"
            );
        }
    }

    sb.assert_no_lazy_private_vault();
}

#[cfg(unix)]
#[test]
fn conventions_install_rejects_symlink_ancestors_without_any_writes() {
    use std::os::unix::fs::symlink;

    for default_home in [false, true] {
        let sb = ConvSandbox::new("symlink-ancestor");
        let target = sb.path().join("real-target");
        fs::create_dir(&target).expect("create symlink target");
        let link = if default_home {
            sb.home.join(".agents")
        } else {
            sb.path().join("linked-ancestor")
        };
        symlink(&target, &link).expect("create ancestor symlink");
        let mut cmd = sb.manakit_cmd();
        cmd.args(["conventions", "install", "--version", "0.1.0"]);
        if default_home {
            cmd.env_remove("COCO_HOME");
        } else {
            cmd.arg("--coco-home").arg(link.join("sub"));
        }
        let out = cmd.output().expect("install through ancestor symlink");
        assert!(
            !out.status.success(),
            "default_home={default_home}: {}",
            combined_output(&out)
        );
        assert_eq!(
            fs::read_dir(&target).expect("read target").count(),
            0,
            "rejection must not create even an intermediate directory through the symlink"
        );
        assert!(!sb.coco_home().exists());
        sb.assert_no_lazy_private_vault();
    }
}

#[test]
fn conventions_verify_rejects_signed_unicode_escape_in_manifest() {
    let sb = ConvSandbox::new("manifest-unicode");
    let install = sb
        .manakit_cmd()
        .args(["conventions", "install", "--version", "0.1.0"])
        .output()
        .expect("install fixture");
    assert!(install.status.success(), "{}", combined_output(&install));
    let path = sb
        .coco_home()
        .join("manakit/conventions/0.1.0/manifest.json");
    let manifest = fs::read_to_string(&path).expect("read manifest");
    let index = manifest.find('a').expect("manifest contains ASCII a");
    for (escape, valid) in [(r"\u0061", true), (r"\u+061", false)] {
        let mut altered = manifest.clone();
        altered.replace_range(index..index + 1, escape);
        fs::write(&path, altered).expect("write escaped manifest");
        let out = sb
            .manakit_cmd()
            .args(["conventions", "verify"])
            .output()
            .expect("verify escaped manifest");
        assert_eq!(
            out.status.success(),
            valid,
            "{escape}: {}",
            combined_output(&out)
        );
    }
}

#[test]
fn conventions_ignores_ds_store_only_outside_version_directory() {
    let sb = ConvSandbox::new("ds-store");
    let install = sb
        .manakit_cmd()
        .args(["conventions", "install", "--version", "0.1.0"])
        .output()
        .expect("install fixture");
    assert!(install.status.success(), "{}", combined_output(&install));
    let root = sb.coco_home().join("manakit/conventions");
    fs::write(root.join(".DS_Store"), "finder metadata").expect("write version-list metadata");
    let list = sb
        .manakit_cmd()
        .args(["conventions", "list"])
        .output()
        .expect("list with metadata");
    assert!(list.status.success(), "{}", combined_output(&list));
    let listed = String::from_utf8_lossy(&list.stdout);
    assert!(listed.contains("0.1.0"), "{listed}");
    assert!(!listed.contains(".DS_Store"), "{listed}");
    let verify = sb
        .manakit_cmd()
        .args(["conventions", "verify"])
        .output()
        .expect("verify with root metadata");
    assert!(verify.status.success(), "{}", combined_output(&verify));

    fs::write(root.join("0.1.0/.DS_Store"), "finder metadata")
        .expect("write unregistered version file");
    let verify = sb
        .manakit_cmd()
        .args(["conventions", "verify"])
        .output()
        .expect("verify unregistered version metadata");
    let diag = combined_output(&verify);
    assert!(!verify.status.success(), "{diag}");
    assert!(diag.contains(".DS_Store"), "{diag}");
}
