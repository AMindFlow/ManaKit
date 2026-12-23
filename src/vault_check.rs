use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use super::{CheckConfig, PROJECTS};
use crate::check::{
    extract_markdown_link_targets, is_block_scalar, parse_fence_open, parse_link_path,
    parse_list_item, strip_inline_code, unquote_yaml_scalar, CheckResult,
};
mod approval {
    use std::collections::BTreeMap;
    use std::fs::{self, OpenOptions};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Debug)]
    enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(BTreeMap<String, Json>),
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
        fn take(&mut self, b: u8) -> bool {
            self.ws();
            if self.bytes.get(self.pos) == Some(&b) {
                self.pos += 1;
                true
            } else {
                false
            }
        }
        fn hex4(&mut self) -> Result<u16, String> {
            let raw = self
                .bytes
                .get(self.pos..self.pos + 4)
                .ok_or("truncated JSON escape")?;
            if !raw.iter().all(u8::is_ascii_hexdigit) {
                return Err("invalid JSON Unicode escape".into());
            }
            let s = std::str::from_utf8(raw).map_err(|e| e.to_string())?;
            let n = u16::from_str_radix(s, 16).map_err(|_| "invalid JSON Unicode escape")?;
            self.pos += 4;
            Ok(n)
        }
        fn string(&mut self) -> Result<String, String> {
            if !self.take(b'"') {
                return Err("expected JSON string".into());
            }
            let mut out = Vec::new();
            loop {
                let b = *self.bytes.get(self.pos).ok_or("unclosed JSON string")?;
                self.pos += 1;
                match b {
                    b'"' => return String::from_utf8(out).map_err(|e| e.to_string()),
                    b'\\' => {
                        let e = *self.bytes.get(self.pos).ok_or("truncated JSON escape")?;
                        self.pos += 1;
                        match e {
                            b'"' | b'\\' | b'/' => out.push(e),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            b'n' => out.push(10),
                            b'r' => out.push(13),
                            b't' => out.push(9),
                            b'u' => {
                                let a = self.hex4()?;
                                let n = if (0xd800..=0xdbff).contains(&a) {
                                    if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                        return Err("unpaired JSON surrogate".into());
                                    }
                                    self.pos += 2;
                                    let b = self.hex4()?;
                                    if !(0xdc00..=0xdfff).contains(&b) {
                                        return Err("unpaired JSON surrogate".into());
                                    }
                                    0x10000 + ((a as u32 - 0xd800) << 10) + (b as u32 - 0xdc00)
                                } else {
                                    a as u32
                                };
                                let c = char::from_u32(n).ok_or("invalid JSON Unicode scalar")?;
                                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                            }
                            _ => return Err("invalid JSON escape".into()),
                        }
                    }
                    0..=31 => return Err("unescaped JSON control character".into()),
                    _ => out.push(b),
                }
            }
        }
        fn value(&mut self, depth: usize) -> Result<Json, String> {
            if depth > 128 {
                return Err("JSON nesting exceeds 128".into());
            }
            self.ws();
            match self.bytes.get(self.pos).copied() {
                Some(b'"') => self.string().map(Json::String),
                Some(b'{') => {
                    self.pos += 1;
                    let mut obj = BTreeMap::new();
                    if self.take(b'}') {
                        return Ok(Json::Object(obj));
                    }
                    loop {
                        let key = self.string()?;
                        if !self.take(b':') {
                            return Err("expected JSON colon".into());
                        }
                        if obj.insert(key, self.value(depth + 1)?).is_some() {
                            return Err("duplicate JSON object key".into());
                        }
                        if self.take(b'}') {
                            break;
                        }
                        if !self.take(b',') {
                            return Err("expected JSON comma".into());
                        }
                    }
                    Ok(Json::Object(obj))
                }
                Some(b'[') => {
                    self.pos += 1;
                    let mut values = Vec::new();
                    if self.take(b']') {
                        return Ok(Json::Array(values));
                    }
                    loop {
                        values.push(self.value(depth + 1)?);
                        if self.take(b']') {
                            break;
                        }
                        if !self.take(b',') {
                            return Err("expected JSON comma".into());
                        }
                    }
                    Ok(Json::Array(values))
                }
                Some(b'n' | b't' | b'f') => {
                    for (token, val) in [
                        ("null", Json::Null),
                        ("true", Json::Bool(true)),
                        ("false", Json::Bool(false)),
                    ] {
                        if self.bytes[self.pos..].starts_with(token.as_bytes()) {
                            self.pos += token.len();
                            return Ok(val);
                        }
                    }
                    Err("invalid JSON literal".into())
                }
                Some(b'-' | b'0'..=b'9') => {
                    let start = self.pos;
                    if self.bytes[self.pos] == b'-' {
                        self.pos += 1;
                    }
                    match self.bytes.get(self.pos) {
                        Some(b'0') => self.pos += 1,
                        Some(b'1'..=b'9') => {
                            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                                self.pos += 1;
                            }
                        }
                        _ => return Err("invalid JSON number".into()),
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
                    let s = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|e| e.to_string())?;
                    let n: f64 = s.parse().map_err(|_| "invalid JSON number")?;
                    if !n.is_finite() {
                        return Err("non-finite JCS number".into());
                    }
                    Ok(Json::Number(n))
                }
                _ => Err("invalid JSON value".into()),
            }
        }
        fn digits(&mut self) -> Result<(), String> {
            let start = self.pos;
            while self.bytes.get(self.pos).is_some_and(u8::is_ascii_digit) {
                self.pos += 1;
            }
            if self.pos == start {
                Err("expected JSON digits".into())
            } else {
                Ok(())
            }
        }
    }

    fn parse(bytes: &[u8]) -> Result<Json, String> {
        let mut parser = Parser { bytes, pos: 0 };
        let val = parser.value(0)?;
        parser.ws();
        if parser.pos != bytes.len() {
            return Err("trailing JSON content".into());
        }
        Ok(val)
    }

    pub(super) fn workspace_config(bytes: &[u8]) -> Result<super::WorkspaceConfigJson, String> {
        let Json::Object(mut object) = parse(bytes)? else {
            return Err("config must be a JSON object".into());
        };
        let mut field = |key: &str| match object.remove(key) {
            Some(Json::String(path))
                if !path.trim().is_empty() && !path.chars().any(char::is_control) =>
            {
                Ok(Some(path))
            }
            None => Ok(None),
            Some(_) => Err(format!(
                "{key} must be a non-empty string without control characters"
            )),
        };
        Ok(super::WorkspaceConfigJson {
            workspace_home: field("workspace_home")?,
            vault_path: field("vault_path")?,
            local_private_vault_path: field("local_private_vault_path")?,
            codesktop_dir: field("codesktop_dir")?,
            cleanroom_dir: field("cleanroom_dir")?,
        })
    }

    fn quote(s: &str) -> String {
        let mut out = String::from("\"");
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\u{8}' => out.push_str("\\b"),
                '\u{c}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\0'..='\u{1f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }

    fn number(n: f64) -> String {
        if n == 0.0 {
            return "0".into();
        }
        let sign = if n < 0.0 { "-" } else { "" };
        let abs_val = n.abs();
        let (digits, exponent) = (0..=16)
            .find_map(|precision| {
                let rounded = format!("{:.*e}", precision, abs_val);
                let (mantissa, exponent) = rounded.split_once('e').unwrap();
                let exponent: i32 = exponent.parse().unwrap();
                let coefficient: u64 = mantissa.replace('.', "").parse().unwrap();
                // Fixed-precision formatting selects the closest decimal, ties to even.
                // Its neighbors cover asymmetric binary rounding intervals. If the
                // closest candidate fails, at most one neighbor can round-trip: the
                // interval is contiguous. Preserve this order for equal digit counts.
                [coefficient, coefficient - 1, coefficient + 1]
                    .into_iter()
                    .filter(|&c| c != 0)
                    .filter_map(|c| {
                        let scale = exponent - precision as i32;
                        if format!("{c}e{scale}").parse::<f64>() != Ok(abs_val) {
                            return None;
                        }
                        let digits = c.to_string();
                        let exponent = scale + digits.len() as i32 - 1;
                        Some((digits.trim_end_matches('0').to_string(), exponent))
                    })
                    .min_by_key(|(digits, _)| digits.len())
            })
            .expect("17 significant decimal digits round-trip every finite f64");
        let mantissa = if digits.len() == 1 {
            digits.clone()
        } else {
            format!("{}.{}", &digits[..1], &digits[1..])
        };
        if !(-6..21).contains(&exponent) {
            return format!(
                "{sign}{mantissa}e{}{exponent}",
                if exponent >= 0 { "+" } else { "" }
            );
        }
        let point = exponent + 1;
        if point <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat((-point) as usize))
        } else if point as usize >= digits.len() {
            format!(
                "{sign}{digits}{}",
                "0".repeat(point as usize - digits.len())
            )
        } else {
            format!(
                "{sign}{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        }
    }

    fn canonical(value: &Json) -> String {
        match value {
            Json::Null => "null".into(),
            Json::Bool(v) => v.to_string(),
            Json::Number(v) => number(*v),
            Json::String(v) => quote(v),
            Json::Array(v) => format!(
                "[{}]",
                v.iter().map(canonical).collect::<Vec<_>>().join(",")
            ),
            Json::Object(v) => {
                let mut pairs: Vec<_> = v.iter().collect();
                pairs.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
                format!(
                    "{{{}}}",
                    pairs
                        .into_iter()
                        .map(|(k, v)| format!("{}:{}", quote(k), canonical(v)))
                        .collect::<Vec<_>>()
                        .join(",")
                )
            }
        }
    }

    fn string_field<'a>(object: &'a BTreeMap<String, Json>, key: &str) -> Result<&'a str, String> {
        match object.get(key) {
            Some(Json::String(s)) if !s.is_empty() => Ok(s),
            _ => Err(format!("missing or invalid approval field '{key}'")),
        }
    }

    fn base64(s: &str) -> Result<Vec<u8>, String> {
        let decode = |b: u8| -> Result<u32, String> {
            match b {
                b'A'..=b'Z' => Ok((b - b'A') as u32),
                b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
                b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
                b'+' => Ok(62),
                b'/' => Ok(63),
                _ => Err("invalid signature base64".into()),
            }
        };
        if s.is_empty() || !s.len().is_multiple_of(4) {
            return Err("invalid signature base64 length".into());
        }
        let mut out = Vec::new();
        for (i, q) in s.as_bytes().as_chunks::<4>().0.iter().enumerate() {
            let padding = if q[2] == b'=' && q[3] == b'=' {
                2
            } else if q[3] == b'=' {
                1
            } else {
                0
            };
            if padding > 0 && i != s.len() / 4 - 1 {
                return Err("invalid signature base64 padding".into());
            }
            let (a, b) = (decode(q[0])?, decode(q[1])?);
            let c = if padding == 2 { 0 } else { decode(q[2])? };
            let d = if padding > 0 { 0 } else { decode(q[3])? };
            if (padding == 2 && b & 15 != 0) || (padding == 1 && c & 3 != 0) {
                return Err("noncanonical base64 padding bits".into());
            }
            let n = a << 18 | b << 12 | c << 6 | d;
            out.push((n >> 16) as u8);
            if padding < 2 {
                out.push((n >> 8) as u8);
            }
            if padding == 0 {
                out.push(n as u8);
            }
        }
        Ok(out)
    }

    fn validate_signature_der(signature: &[u8]) -> Result<(), String> {
        const ORDER: [u8; 32] = [
            0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2,
            0xfc, 0x63, 0x25, 0x51,
        ];
        let invalid = || "invalid canonical P-256 DER signature".to_string();
        // Two positive P-256 scalars occupy at most 70 sequence-content bytes.
        // Consequently long-form (or indefinite) lengths can never be minimal.
        if signature.len() < 2
            || signature[0] != 0x30
            || signature[1] > 70
            || usize::from(signature[1]) != signature.len() - 2
        {
            return Err(invalid());
        }
        let mut rest = &signature[2..];
        for _ in 0..2 {
            if rest.len() < 2 || rest[0] != 0x02 {
                return Err(invalid());
            }
            let len = usize::from(rest[1]);
            if !(1..=33).contains(&len) || rest.len() < len + 2 {
                return Err(invalid());
            }
            let integer = &rest[2..2 + len];
            if integer[0] & 0x80 != 0 {
                return Err(invalid());
            }
            let magnitude = if integer[0] == 0 {
                if integer.len() == 1 || integer[1] & 0x80 == 0 {
                    return Err(invalid());
                }
                &integer[1..]
            } else {
                integer
            };
            if magnitude.len() > 32 || (magnitude.len() == 32 && magnitude >= ORDER.as_slice()) {
                return Err(invalid());
            }
            rest = &rest[2 + len..];
        }
        if !rest.is_empty() {
            return Err(invalid());
        }
        Ok(())
    }

    struct TempSignature(PathBuf);
    impl TempSignature {
        fn new(bytes: &[u8]) -> Result<Self, String> {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "manakit-signature-{}-{now}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&path).map_err(|e| e.to_string())?;
            let temp = Self(path);
            file.write_all(bytes).map_err(|e| e.to_string())?;
            Ok(temp)
        }
    }
    impl Drop for TempSignature {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    pub(super) fn verify(path: &Path, evidence: &[PathBuf], pubkey: &Path) -> Result<(), String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let Json::Object(mut obj) = parse(&bytes)? else {
            return Err("approval must be a JSON object".into());
        };
        if string_field(&obj, "signature_alg")? != "ECDSA_P256_SHA256" {
            return Err("unsupported approval signature_alg".into());
        }
        let signature = base64(string_field(&obj, "signature_der_base64")?)?;
        validate_signature_der(&signature)?;
        let hash = string_field(&obj, "public_evidence_sha256")?;
        if hash.len() != 64
            || !hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid public_evidence_sha256".into());
        }
        let mut matched = false;
        for ev in evidence {
            let bytes = fs::read(ev).map_err(|e| e.to_string())?;
            if crate::conventions::sha256_hex(&bytes) == hash {
                matched = true;
                break;
            }
        }
        if !matched {
            return Err("missing evidence or public_evidence_sha256 mismatch".into());
        }
        obj.remove("signature_der_base64");
        let payload = canonical(&Json::Object(obj));
        // Enforce the declared curve, rather than accepting another OpenSSL key type.
        let openssl = if Path::new("/usr/bin/openssl").is_file() {
            "/usr/bin/openssl"
        } else {
            "openssl"
        };
        let key = Command::new(openssl)
            .args(["pkey", "-pubin", "-in"])
            .arg(pubkey)
            .args(["-text", "-noout"])
            .output()
            .map_err(|e| format!("Cannot inspect public key: {e}"))?;
        let key_text = String::from_utf8_lossy(&key.stdout);
        if !key.status.success()
            || !(key_text.contains("ASN1 OID: prime256v1")
                || key_text.contains("NIST CURVE: P-256"))
        {
            return Err("approval public key must be ECDSA P-256".into());
        }
        let temp = TempSignature::new(&signature)?;
        let mut child = Command::new(openssl)
            .args(["dgst", "-sha256", "-verify"])
            .arg(pubkey)
            .arg("-signature")
            .arg(&temp.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot run OpenSSL: {e}"))?;
        let write = child
            .stdin
            .take()
            .ok_or("missing OpenSSL stdin")?
            .write_all(payload.as_bytes());
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        write.map_err(|e| format!("Cannot send approval payload: {e}"))?;
        if !output.status.success() {
            return Err("approval signature verification failed".into());
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn signature_der_requires_two_canonical_p256_scalars() {
            fn sequence(r: &[u8], s: &[u8]) -> Vec<u8> {
                let mut der = vec![0x30, (4 + r.len() + s.len()) as u8, 2, r.len() as u8];
                der.extend_from_slice(r);
                der.extend_from_slice(&[2, s.len() as u8]);
                der.extend_from_slice(s);
                der
            }
            let order = [
                0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff,
                0xff, 0xff, 0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca,
                0xc2, 0xfc, 0x63, 0x25, 0x51,
            ];
            let mut maximum = order;
            maximum[32] -= 1;
            for scalar in [&[1][..], &[0x7f], &[0, 0x80], &maximum] {
                assert!(validate_signature_der(&sequence(scalar, scalar)).is_ok());
            }
            for scalar in [
                &[][..],
                &[0],
                &[0x80],
                &[0, 1],
                &[0, 0, 0x80],
                &order,
                &[1; 33],
            ] {
                for der in [sequence(scalar, &[1]), sequence(&[1], scalar)] {
                    assert!(validate_signature_der(&der).is_err(), "{der:02x?}");
                }
            }
            for der in [
                vec![],
                vec![0x30],
                vec![0x31, 6, 2, 1, 1, 2, 1, 1],
                vec![0x30, 0x81, 6, 2, 1, 1, 2, 1, 1],
                vec![0x30, 0x80, 2, 1, 1, 2, 1, 1, 0, 0],
                vec![0x30, 7, 2, 0x81, 1, 1, 2, 1, 1],
                vec![0x30, 6, 2, 1, 1, 2, 1],
                vec![0x30, 6, 2, 1, 1, 2, 1, 1, 0],
                vec![0x30, 3, 2, 1, 1],
                vec![0x30, 9, 2, 1, 1, 2, 1, 1, 2, 1, 1],
                vec![0x30, 6, 2, 1, 1, 3, 1, 1],
            ] {
                assert!(validate_signature_der(&der).is_err(), "{der:02x?}");
            }
        }

        #[test]
        fn jcs_vectors_and_invalid_json() {
            let input = br#"{"numbers":[333333333.33333329,1E30,4.50,2e-3,0.000000000000000000000000001],"string":"\u20ac$\u000f\nA'B\"\\\"/"}"#;
            assert_eq!(canonical(&parse(input).unwrap()), "{\"numbers\":[333333333.3333333,1e+30,4.5,0.002,1e-27],\"string\":\"€$\\u000f\\nA'B\\\"\\\\\\\"/\"}");
            for (n, expected) in [
                (0.0, "0"),
                (-0.0, "0"),
                (1e-6, "0.000001"),
                (1e-7, "1e-7"),
                (1e20, "100000000000000000000"),
                (1e21, "1e+21"),
                (f64::from_bits(0x43143ff3c1cb0959), "1424953923781206.2"),
                (2.0_f64.powi(-97), "6.310887241768095e-30"),
                (f64::from_bits(1), "5e-324"),
                (f64::MAX, "1.7976931348623157e+308"),
            ] {
                assert_eq!(number(n), expected);
            }
            for invalid in [
                r#"{"a":1,"a":2}"#,
                r#""\ud800""#,
                r#""\u+123""#,
                "[01]",
                "[1,]",
                "1e999",
                "{} false",
                "[.1]",
            ] {
                assert!(parse(invalid.as_bytes()).is_err(), "{invalid}");
            }
            let unicode = parse(br#"{"\ue000":1,"\ud83d\ude00":2}"#).unwrap();
            assert_eq!(canonical(&unicode), "{\"😀\":2,\"\u{e000}\":1}");
        }
    }
}
#[derive(Default)]
pub(super) struct WorkspaceConfigJson {
    pub workspace_home: Option<String>,
    pub vault_path: Option<String>,
    pub local_private_vault_path: Option<String>,
    pub codesktop_dir: Option<String>,
    pub cleanroom_dir: Option<String>,
}

pub(super) fn workspace_config(bytes: &[u8]) -> Result<WorkspaceConfigJson, String> {
    approval::workspace_config(bytes)
}
#[path = "vault_unicode.rs"]
mod unicode;
use unicode::nfc;

const INBOX: &str = "00 - 📪 Inbox";
const GLOBAL: &str = "10 - 🧠 Global";
const ATTACHMENTS: &str = "99 - 📎 Attachments";

struct Spec {
    kind: &'static str,
    required: &'static str,
    optional: &'static str,
    budget: usize,
}

fn spec(kind: &'static str) -> Spec {
    let (required, optional, budget) = match kind {
        "moc" => ("summary", "read_when updated tags aliases", 150),
        "project_hub" => ("summary privacy_tier code_path status", "milestone read_when updated tags aliases", 150),
        "knowledge" => ("summary read_when", "updated status tags aliases", 150),
        "adr" => ("summary read_when status", "superseded_by updated tags aliases", 150),
        "proposal" => ("action source_harness source_device project suggested_target created summary read_when", "updated tags aliases", 100),
        "handoff" => ("project privacy_tier last_device last_harness updated git_branch git_commit status", "mode checkpoint_id tags aliases", 200),
        _ => ("", "", 0),
    };
    Spec {
        kind,
        required,
        optional,
        budget,
    }
}

fn classify(rel: &str) -> Spec {
    let p: Vec<_> = rel.split('/').collect();
    let kind = match p.as_slice() {
        ["AGENTS.md"] | ["Dashboard.md"] => "exempt",
        [INBOX, "proposals", _] | [PROJECTS, _, "inbox", _] => "proposal",
        [GLOBAL, "README.md"] | [PROJECTS, _, "pitfalls", "README.md"] => "moc",
        [PROJECTS, _, "README.md"] => "project_hub",
        [GLOBAL, "playbooks", _, ..] => {
            let mut s = spec("knowledge");
            s.budget = 250;
            return s;
        }
        [GLOBAL, "preferences" | "standards" | "stack", _, ..] | [PROJECTS, _, "pitfalls", _] => {
            "knowledge"
        }
        [PROJECTS, _, "adr", _] => "adr",
        [PROJECTS, _, "handoffs", "CURRENT.md"] => "handoff",
        _ => "unclassified",
    };
    spec(kind)
}

fn deprecated_path(rel: &str) -> Option<&'static str> {
    let lower_parts: Vec<String> = rel.split('/').map(str::to_lowercase).collect();
    let parts: Vec<&str> = lower_parts.iter().map(String::as_str).collect();
    let global_lower = GLOBAL.to_lowercase();
    let projects_lower = PROJECTS.to_lowercase();
    match parts.as_slice() {
        [g, "00-index.md"] if *g == global_lower => {
            Some("use 10 - 🧠 Global/README.md in Vault v2")
        }
        [p, _, "wiki", ..] | [p, _, "specs", ..] | [p, _, "roadmap.md"] if *p == projects_lower => {
            Some(
                "Vault v2: specs live in Git repo docs/specs/ and roadmap lives in Git repo docs/project/roadmap.md; project knowledge uses README.md, pitfalls/<domain>.md and adr/",
            )
        }
        [p, _, "pitfalls.md"] if *p == projects_lower => {
            Some("Vault v2: pitfalls live in pitfalls/<domain>.md")
        }
        [_, .., "agents.md"] if parts.len() > 1 => Some("Vault v2 uses only root AGENTS.md"),
        _ => None,
    }
}

fn uncomment(raw: &str) -> &str {
    let mut quote = None;
    let mut escaped = false;
    let mut prev_space = true;
    for (i, c) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && quote == Some('"') {
            escaped = true;
            continue;
        }
        if matches!(c, '\'' | '"') {
            if quote == Some(c) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(c);
            }
        }
        if c == '#' && quote.is_none() && prev_space {
            return raw[..i].trim();
        }
        prev_space = c.is_whitespace();
    }
    raw.trim()
}

fn inline_list(raw: &str) -> Result<Vec<String>, &'static str> {
    let inner = raw
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or("expected inline YAML list [...]")?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut quote = None;
    let mut escaped = false;
    let mut start = 0;
    let mut items = Vec::new();
    for (i, c) in inner.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && quote == Some('"') {
            escaped = true;
            continue;
        }
        if matches!(c, '\'' | '"') {
            if quote == Some(c) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(c);
            }
        }
        if c == ',' && quote.is_none() {
            items.push(unquote_yaml_scalar(&inner[start..i])?);
            start = i + 1;
        }
    }
    if quote.is_some() {
        return Err("unclosed quote in inline list");
    }
    items.push(unquote_yaml_scalar(&inner[start..])?);
    Ok(items)
}

fn frontmatter(
    rel: &str,
    lines: &[&str],
    s: &Spec,
    result: &mut CheckResult,
) -> (usize, BTreeMap<String, String>) {
    let mut scalars = BTreeMap::new();
    if lines.first() != Some(&"---") {
        result
            .errors
            .push(format!("{rel}:1: missing YAML frontmatter"));
        return (0, scalars);
    }
    let Some(end) = (1..lines.len()).find(|&i| lines[i] == "---") else {
        result
            .errors
            .push(format!("{rel}:1: unclosed YAML frontmatter"));
        return (0, scalars);
    };
    if end + 1 > 20 {
        result.errors.push(format!(
            "{rel}: frontmatter exceeds 20-line safe preview limit"
        ));
    }
    let mut seen = BTreeSet::new();
    let mut lists: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut current = "";
    for (i, line) in lines.iter().enumerate().take(end).skip(1) {
        let mut error = |msg: String| result.errors.push(format!("{rel}:{}: {msg}", i + 1));
        if line.trim().is_empty() {
            continue;
        }
        if line.contains('\t') {
            error("tabs are not allowed in YAML frontmatter".into());
            continue;
        }
        let list_key = matches!(current, "read_when" | "tags" | "aliases");
        if !line.starts_with(' ') && !(list_key && parse_list_item(line).is_some()) {
            let Some((key, raw)) = line.split_once(':').filter(|(k, _)| {
                !k.is_empty()
                    && k.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            }) else {
                error("malformed YAML frontmatter line".into());
                current = "";
                continue;
            };
            if !seen.insert(key) {
                error(format!("duplicate frontmatter field '{key}'"));
            }
            current = key;
            let raw = uncomment(raw.trim_start());
            if key == "read_when" {
                lists.insert(key, Vec::new());
                if !raw.is_empty() {
                    error("'read_when' must be a multi-line YAML list".into());
                }
            } else if matches!(key, "tags" | "aliases") {
                let values = if is_block_scalar(raw) {
                    Err("block scalars forbidden")
                } else if raw.starts_with('[') {
                    inline_list(raw)
                } else {
                    unquote_yaml_scalar(raw).map(|v| if v.is_empty() { vec![] } else { vec![v] })
                };
                match values {
                    Ok(v) => {
                        lists.insert(key, v);
                    }
                    Err(e) => error(format!("invalid '{key}' list ({e})")),
                }
            } else {
                let val = if is_block_scalar(raw) {
                    Err("block scalars forbidden")
                } else {
                    unquote_yaml_scalar(raw)
                };
                match val {
                    Ok(v) => {
                        scalars.insert(key.to_string(), v);
                    }
                    Err(e) => {
                        error(format!("invalid '{key}' value ({e})"));
                        scalars.insert(key.into(), String::new());
                    }
                }
            }
        } else if list_key {
            let Some(raw) = parse_list_item(line) else {
                error(format!(
                    "'{current}' items must be single-line YAML list entries"
                ));
                continue;
            };
            let raw = uncomment(raw);
            if raw.is_empty() || is_block_scalar(raw) {
                error(format!(
                    "'{current}' item must be a non-empty single-line string"
                ));
                continue;
            }
            match unquote_yaml_scalar(raw) {
                Ok(v) if !v.is_empty() => {
                    if current == "read_when" && v.chars().count() > 120 {
                        error("'read_when' item exceeds 120 chars".into());
                    }
                    lists.entry(current).or_default().push(v);
                }
                _ => error(format!("invalid '{current}' item")),
            }
        } else {
            error("unexpected continuation in frontmatter".into());
        }
    }
    for key in s.required.split_whitespace() {
        if !seen.contains(key) {
            result.errors.push(format!(
                "{rel}: missing required frontmatter field '{key}' for {}",
                s.kind
            ));
        } else if !matches!(key, "read_when" | "git_commit")
            && scalars.get(key).is_none_or(String::is_empty)
        {
            result
                .errors
                .push(format!("{rel}: '{key}' must not be empty"));
        }
    }
    for key in &seen {
        if !s
            .required
            .split_whitespace()
            .chain(s.optional.split_whitespace())
            .any(|v| v == *key)
        {
            result.errors.push(format!(
                "{rel}: disallowed frontmatter field '{key}' for {}",
                s.kind
            ));
        }
    }
    if let Some(v) = scalars.get("summary") {
        if v.is_empty() || v.chars().count() > 160 {
            result
                .errors
                .push(format!("{rel}: 'summary' must contain 1-160 chars"));
        }
    }
    if seen.contains("read_when") && !(1..=5).contains(&lists.get("read_when").map_or(0, Vec::len))
    {
        result
            .errors
            .push(format!("{rel}: 'read_when' must have 1-5 items"));
    }
    let enums: &[(&str, &str)] = match s.kind {
        "proposal" => &[("action", "create update supersede")],
        "adr" => &[("status", "accepted superseded deprecated")],
        "handoff" => &[("privacy_tier", "cloud-ok LOCAL_ONLY")],
        "project_hub" => &[
            ("privacy_tier", "cloud-ok LOCAL_ONLY"),
            ("status", "active paused archived"),
        ],
        _ => &[],
    };
    for &(key, allowed) in enums {
        if let Some(v) = scalars.get(key).filter(|v| !v.is_empty()) {
            if !allowed.split_whitespace().any(|a| a == v) {
                result.errors.push(format!("{rel}: invalid {key} '{v}'"));
            }
        }
    }
    if s.kind == "adr"
        && scalars.get("status").is_some_and(|v| v == "superseded")
        && scalars.get("superseded_by").is_none_or(String::is_empty)
    {
        result.errors.push(format!(
            "{rel}: 'superseded_by' is required when status is 'superseded'"
        ));
    }
    (end + 1, scalars)
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))
}

fn entries(dir: &Path) -> Result<Vec<fs::DirEntry>, String> {
    let mut entries = fs::read_dir(dir)
        .and_then(|e| e.collect::<Result<Vec<_>, _>>())
        .map_err(|e| format!("Cannot list {}: {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    Ok(entries)
}

fn relpath(root: &Path, path: &Path) -> String {
    nfc(&path
        .strip_prefix(root)
        .expect("walk stays inside root")
        .to_string_lossy())
}

fn collect(
    root: &Path,
    dir: &Path,
    config: &CheckConfig,
    files: &mut BTreeMap<String, PathBuf>,
    kernels: &mut Vec<PathBuf>,
    result: &mut CheckResult,
) -> Result<(), String> {
    for e in entries(dir)? {
        let path = e.path();
        let name = nfc(&e.file_name().to_string_lossy());
        let ty = e.file_type().map_err(|e| e.to_string())?;
        let rel = relpath(root, &path);
        // Inspect the boundary even when it is a symlink or a non-directory.
        if name == "_workernel" {
            kernels.push(path);
            continue;
        }
        if ty.is_symlink() {
            continue;
        }
        if name.starts_with('.')
            || matches!(name.as_str(), "node_modules" | "target" | "__pycache__")
        {
            continue;
        }
        if ty.is_dir()
            && (matches!(name.as_str(), "90 - 📦 Archive" | ATTACHMENTS)
                || rel == format!("{INBOX}/quick-captures")
                || rel == "handoffs/archive"
                || rel.ends_with("/handoffs/archive"))
        {
            continue;
        }
        if config.excludes.iter().any(|ex| {
            let ex = nfc(ex);
            let ex = ex.trim_matches('/').trim_start_matches("./");
            !ex.is_empty() && (rel == ex || rel.starts_with(&format!("{ex}/")))
        }) {
            continue;
        }
        if let Some(reason) = deprecated_path(&rel) {
            result
                .errors
                .push(format!("{rel}: forbidden path. {reason}"));
        }
        if ty.is_dir() {
            collect(root, &path, config, files, kernels, result)?;
        } else if ty.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            && files.insert(rel.clone(), path).is_some()
        {
            return Err(format!("Unicode-normalized path collision: {rel}"));
        }
    }
    Ok(())
}

fn object_name(name: &str, prefix: &str, suffix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|stem| stem.strip_suffix(suffix))
        .is_some_and(|stem| !stem.is_empty())
}

fn boundary(
    root: &Path,
    dir: &Path,
    approvals: &mut Vec<PathBuf>,
    evidence: &mut Vec<PathBuf>,
    result: &mut CheckResult,
) -> Result<(), String> {
    for e in entries(dir)? {
        let path = e.path();
        let rel = path.strip_prefix(root).unwrap();
        let parts: Vec<_> = rel.iter().map(|s| s.to_string_lossy()).collect();
        let ty = e.file_type().map_err(|e| e.to_string())?;
        let allowed = if ty.is_dir() {
            parts.len() == 1
                && matches!(
                    parts[0].as_ref(),
                    "checkpoints" | "evidence" | "approvals" | "restricted"
                )
        } else if ty.is_file() {
            match parts.as_slice() {
                [name] => name == "project.json",
                [folder, name] => match folder.as_ref() {
                    "checkpoints" => object_name(name, "CP-", ".json"),
                    "evidence" => object_name(name, "EV-pub-", ".json"),
                    "approvals" => object_name(name, "AP-", ".json"),
                    "restricted" => object_name(name, "", ".enc"),
                    _ => false,
                },
                _ => false,
            }
        } else {
            false
        };
        if !allowed {
            result
                .errors
                .push(format!("{}: forbidden _workernel object", path.display()));
            continue;
        }
        if ty.is_dir() {
            boundary(root, &path, approvals, evidence, result)?;
        } else if parts.len() == 2 && parts[0] == "approvals" {
            approvals.push(path);
        } else if parts.len() == 2 && parts[0] == "evidence" {
            evidence.push(path);
        }
    }
    Ok(())
}

// Resolve existing ancestors too, so a missing target beneath an escaping symlink is rejected.
fn probe(
    root: &Path,
    base: &Path,
    target: &str,
    md_variant: bool,
    result: &mut CheckResult,
) -> Result<(bool, Vec<PathBuf>), String> {
    let mut variants = vec![target.to_string()];
    if md_variant && Path::new(target).extension().is_none() {
        variants.push(format!("{target}.md"));
    }
    let mut within = false;
    let mut found = Vec::new();
    for target in variants {
        let requested = base.join(target);
        let resolved = match super::resolved_path(&requested) {
            Ok(path) => path,
            Err(error) => {
                result.errors.push(format!(
                    "{}: broken/escaping link: {error}",
                    requested.display()
                ));
                continue;
            }
        };
        if !resolved.starts_with(root) {
            continue;
        }
        within = true;
        if resolved.exists() {
            found.push(resolved);
        }
    }
    Ok((within, found))
}

fn wikilinks(line: &str) -> Vec<&str> {
    let mut rest = line;
    let mut out = Vec::new();
    while let Some(start) = rest.find("[[") {
        let Some(end) = rest[start + 2..].find("]]").map(|end| start + 2 + end) else {
            break;
        };
        let inner = &rest[start + 2..end];
        if inner.contains('[') {
            // Retain the overlapping opening pair in [[[target]]].
            rest = &rest[start
                + if rest[start + 2..].starts_with('[') {
                    1
                } else {
                    2
                }..];
            continue;
        }
        if !inner.is_empty() && !inner.contains([']', '\n']) {
            out.push(inner);
        }
        rest = &rest[end + 2..];
    }
    out
}

struct Links<'a> {
    root: &'a Path,
    stems: BTreeMap<String, Vec<PathBuf>>,
    inbound: BTreeSet<PathBuf>,
}

impl Links<'_> {
    fn record(&mut self, source: &Path, targets: Vec<PathBuf>) {
        for t in targets {
            if t != source {
                self.inbound.insert(t);
            }
        }
    }

    fn wiki(
        &mut self,
        source: &Path,
        raw: &str,
        label: &str,
        result: &mut CheckResult,
    ) -> Result<(), String> {
        let target = nfc(raw
            .split('|')
            .next()
            .unwrap()
            .trim()
            .split('#')
            .next()
            .unwrap()
            .trim());
        if target.is_empty() {
            return Ok(());
        }
        let parent = source.parent().unwrap();
        let (within, mut found) = if target.starts_with('/') {
            probe(
                self.root,
                self.root,
                target.trim_start_matches('/'),
                true,
                result,
            )?
        } else {
            let (a, mut x) = probe(self.root, parent, &target, true, result)?;
            let (b, y) = probe(self.root, self.root, &target, true, result)?;
            if target.contains('/') || x.is_empty() {
                x.extend(y);
            }
            (a || b, x)
        };
        if !within {
            result
                .errors
                .push(format!("{label}: wikilink escapes vault root: [[{raw}]]"));
            return Ok(());
        }
        if found.is_empty() && !target.contains('/') {
            if Path::new(&target)
                .extension()
                .is_some_and(|e| !e.eq_ignore_ascii_case("md"))
            {
                for ancestor in parent.ancestors().take_while(|p| p.starts_with(self.root)) {
                    let (_, paths) = probe(
                        self.root,
                        &ancestor.join(ATTACHMENTS),
                        &target,
                        false,
                        result,
                    )?;
                    found.extend(paths);
                }
            }
            if found.is_empty() {
                let lookup = if target.to_lowercase().ends_with(".md") {
                    &target[..target.len() - 3]
                } else {
                    &target
                };
                if let Some(paths) = self.stems.get(lookup) {
                    found.extend(paths.iter().cloned());
                    if paths.len() > 1 {
                        result.warnings.push(format!(
                            "{label}: ambiguous wikilink [[{raw}]] matches {} files",
                            paths.len()
                        ));
                    }
                }
            }
        }
        if found.is_empty() {
            result
                .errors
                .push(format!("{label}: broken wikilink: [[{raw}]]"));
        }
        self.record(source, found);
        Ok(())
    }

    fn validate(
        &mut self,
        source: &Path,
        rel: &str,
        lines: &[&str],
        start: usize,
        fm: &BTreeMap<String, String>,
        result: &mut CheckResult,
    ) -> Result<(), String> {
        if let Some(sup) = fm.get("superseded_by") {
            for target in wikilinks(sup) {
                self.wiki(source, target, &format!("{rel}:1"), result)?;
            }
        }
        let mut fence = None;
        for (i, line) in lines.iter().enumerate().skip(start) {
            if let Some((c, len)) = fence {
                let stripped = line.trim_start_matches(' ');
                let run = stripped.chars().take_while(|&ch| ch == c).count();
                if line.len() - stripped.len() <= 3
                    && run >= len
                    && stripped[run..].trim().is_empty()
                {
                    fence = None;
                }
                continue;
            }
            if let Some((c, len, _)) = parse_fence_open(line) {
                fence = Some((c, len));
                continue;
            }
            let cleaned = strip_inline_code(line);
            let label = format!("{rel}:{}", i + 1);
            for target in wikilinks(&cleaned) {
                self.wiki(source, target, &label, result)?;
            }
            for raw in extract_markdown_link_targets(line) {
                let Some(target) = parse_link_path(&raw) else {
                    continue;
                };
                let target = nfc(&target);
                let base = if target.starts_with('/') {
                    self.root
                } else {
                    source.parent().unwrap()
                };
                let (within, found) = probe(
                    self.root,
                    base,
                    target.trim_start_matches('/'),
                    false,
                    result,
                )?;
                if !within {
                    result
                        .errors
                        .push(format!("{label}: relative link escapes vault root: {raw}"));
                } else if found.is_empty() {
                    result
                        .errors
                        .push(format!("{label}: broken relative link: {raw}"));
                }
                self.record(source, found);
            }
        }
        Ok(())
    }
}

// Preserve individually code-formatted declaration tokens, but discard examples
// that put an entire declaration (or other prose) inside a code span.
fn privacy_prose(line: &str) -> String {
    let mut rest = line;
    let mut out = String::new();
    while let Some(start) = rest.find('`') {
        out.push_str(&rest[..start]);
        let length = rest[start..].bytes().take_while(|&b| b == b'`').count();
        let content = &rest[start + length..];
        let mut end = None;
        let mut offset = 0;
        while let Some(next) = content[offset..].find('`') {
            let next = offset + next;
            let run = content[next..].bytes().take_while(|&b| b == b'`').count();
            if run == length {
                end = Some(next);
                break;
            }
            offset = next + run;
        }
        let Some(end) = end else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = content[..end].trim();
        if matches!(
            token,
            "privacy_tier" | "**隐私等级**" | "LOCAL_ONLY" | "cloud-ok"
        ) {
            out.push(' ');
            out.push_str(token);
            out.push(' ');
        } else {
            out.push(' ');
        }
        rest = &content[end + length..];
    }
    out.push_str(rest);
    out
}

fn privacy_declarations(text: &str) -> BTreeSet<String> {
    let mut tiers = BTreeSet::new();
    let mut fence = None;
    let mut in_frontmatter = text.lines().next() == Some("---");
    for (index, line) in text.lines().enumerate() {
        if in_frontmatter {
            if index == 0 {
                continue;
            }
            if line == "---" {
                in_frontmatter = false;
                continue;
            }
            // Quoted code paths and other YAML values may contain declaration-like text.
            if !line.starts_with("privacy_tier:") {
                continue;
            }
        }
        if let Some((c, len)) = fence {
            let stripped = line.trim_start_matches(' ');
            let run = stripped.chars().take_while(|&ch| ch == c).count();
            if line.len() - stripped.len() <= 3 && run >= len && stripped[run..].trim().is_empty() {
                fence = None;
            }
            continue;
        }
        if let Some((c, len, _)) = parse_fence_open(line) {
            fence = Some((c, len));
            continue;
        }
        let line = privacy_prose(line);
        for key in ["privacy_tier", "**隐私等级**"] {
            for (offset, _) in line.match_indices(key) {
                if line[..offset]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let rest = line[offset + key.len()..].trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '*' | ')' | '）')
                });
                let Some(rest) = rest.strip_prefix([':', '：', '=', '|']) else {
                    continue;
                };
                let value = rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '*' | '\'' | '"' | '`')
                });
                let end = value
                    .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
                    .unwrap_or(value.len());
                let value = &value[..end];
                if !value.is_empty() {
                    tiers.insert(value.into());
                }
            }
        }
    }
    tiers
}

fn project_policy_path(rel: &str) -> bool {
    let p: Vec<_> = rel.split('/').collect();
    matches!(
        p.as_slice(),
        [PROJECTS, _, "README.md"] | [PROJECTS, _, "handoffs", "CURRENT.md"]
    )
}

fn contract_string(raw: &str) -> Option<String> {
    let mut chars = raw.trim().chars();
    let quote = chars.next()?;
    if !matches!(quote, '\'' | '"') {
        return None;
    }
    let mut value = String::new();
    while let Some(ch) = chars.next() {
        if ch == quote {
            let tail = chars.as_str().trim();
            return (tail.is_empty() || tail.starts_with('#')).then_some(value);
        }
        if ch.is_control() {
            return None;
        }
        if ch == '\\' && quote == '"' {
            value.push(match chars.next()? {
                '"' => '"',
                '\\' => '\\',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'b' => '\u{0008}',
                'f' => '\u{000c}',
                kind @ ('u' | 'U') => {
                    let width = if kind == 'u' { 4 } else { 8 };
                    let hex: String = chars.by_ref().take(width).collect();
                    if hex.len() != width || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return None;
                    }
                    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?
                }
                _ => return None,
            });
        } else {
            value.push(ch);
        }
    }
    None
}

fn check_repo(root: &Path, repo: &Path, result: &mut CheckResult) -> Result<(), String> {
    let text = read(&repo.join("manakit.toml"))?;
    let mut values: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().trim_matches(['\'', '"']);
            if matches!(key, "project_slug" | "privacy_tier") {
                values
                    .entry(key)
                    .or_default()
                    .insert(contract_string(value).ok_or_else(|| {
                        format!("PRIVACY_TIER_CONFLICT: {key} must be a TOML string")
                    })?);
            }
        }
    }
    let get = |key| -> Result<&str, String> {
        let vals = values.get(key).filter(|v| v.len() == 1).ok_or_else(|| {
            format!("PRIVACY_TIER_CONFLICT: missing or conflicting {key} in manakit.toml")
        })?;
        Ok(vals.first().unwrap())
    };
    let slug = get("project_slug")?;
    super::validate_slug(slug)?;
    let tier = get("privacy_tier")?;
    if !matches!(tier, "cloud-ok" | "LOCAL_ONLY") {
        return Err("PRIVACY_TIER_CONFLICT: invalid repository privacy_tier".into());
    }
    for rel in ["README.md", "handoffs/CURRENT.md"] {
        let requested = root.join(PROJECTS).join(slug).join(rel);
        let path = super::resolved_path(&requested)?;
        if !path.starts_with(root) {
            return Err("PRIVACY_TIER_CONFLICT: project policy escapes vault root".into());
        }
        let declarations = privacy_declarations(&read(&path)?);
        if declarations.len() != 1 || !declarations.contains(tier) {
            result.errors.push(format!(
                "{}: PRIVACY_TIER_CONFLICT: repository declares {tier}",
                path.display()
            ));
        }
    }
    Ok(())
}

fn orphan_exempt(rel: &str, s: &Spec) -> bool {
    s.budget == 0
        || matches!(s.kind, "project_hub" | "moc" | "proposal" | "handoff")
        || rel.split('/').any(|p| p == "_template")
}

pub(super) fn check(config: &CheckConfig) -> Result<i32, String> {
    let root = fs::canonicalize(&config.root)
        .map_err(|e| format!("Cannot open root {}: {e}", config.root.display()))?;
    if !root.is_dir() {
        return Err(format!("root directory does not exist: {}", root.display()));
    }
    let mut result = CheckResult::default();
    if fs::symlink_metadata(root.join(".git")).is_ok() {
        result
            .errors
            .push("Vault root must not contain .git".into());
    }
    if config.verify_approvals && config.pubkey.is_none() {
        return Err("--verify-approvals requires --pubkey".into());
    }
    let mut files = BTreeMap::new();
    let mut kernels = Vec::new();
    collect(&root, &root, config, &mut files, &mut kernels, &mut result)?;
    let mut links = Links {
        root: &root,
        stems: BTreeMap::new(),
        inbound: BTreeSet::new(),
    };
    for (rel, path) in &files {
        let stem = Path::new(rel)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        links
            .stems
            .entry(stem)
            .or_default()
            .push(fs::canonicalize(path).map_err(|e| e.to_string())?);
    }
    let mut project_tiers = BTreeMap::new();
    for (rel, path) in &files {
        result.checked_files += 1;
        let text = read(path)?.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<_> = text.lines().collect();
        let s = classify(rel);
        let (start, fm) = if s.budget > 0 {
            result.managed_files += 1;
            if lines.len() > s.budget {
                result.warnings.push(format!(
                    "{rel}: {} lines exceeds soft budget ({}) for {}",
                    lines.len(),
                    s.budget,
                    s.kind
                ));
            }
            frontmatter(rel, &lines, &s, &mut result)
        } else {
            (0, BTreeMap::new())
        };
        if project_policy_path(rel) {
            let declarations = privacy_declarations(&text);
            if !config.allow_local_only && declarations.contains("LOCAL_ONLY") {
                result.errors.push(format!("{rel}: LOCAL_ONLY_CLOUD_LEAK"));
            }
            if let Some(tier) = fm.get("privacy_tier") {
                if declarations.len() != 1 || !declarations.contains(tier) {
                    result.errors.push(format!("{rel}: PRIVACY_TIER_CONFLICT"));
                }
                let slug = rel.split('/').nth(1).expect("project policy path has slug");
                if let Some(previous) = project_tiers.insert(slug, tier.clone()) {
                    if previous != *tier {
                        result.errors.push(format!(
                            "{rel}: PRIVACY_TIER_CONFLICT: project README and CURRENT disagree"
                        ));
                    }
                }
            }
        }
        let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
        links.validate(&canonical, rel, &lines, start, &fm, &mut result)?;
    }
    if config.check_orphans || config.strict {
        for (rel, path) in &files {
            if !orphan_exempt(rel, &classify(rel))
                && !links
                    .inbound
                    .contains(&fs::canonicalize(path).map_err(|e| e.to_string())?)
            {
                result
                    .errors
                    .push(format!("{rel}: orphan managed note (no inbound links)"));
            }
        }
    }
    for kernel in kernels {
        let rel = relpath(&root, &kernel);
        let parts: Vec<_> = rel.split('/').collect();
        if !fs::symlink_metadata(&kernel)
            .map_err(|e| e.to_string())?
            .is_dir()
            || parts.len() != 3
            || parts[0] != PROJECTS
            || super::validate_slug(parts[1]).is_err()
        {
            result
                .errors
                .push(format!("{rel}: forbidden _workernel boundary"));
            continue;
        }
        let mut approvals = Vec::new();
        let mut evidence = Vec::new();
        boundary(&kernel, &kernel, &mut approvals, &mut evidence, &mut result)?;
        if config.verify_approvals {
            for path in approvals {
                if let Err(e) = approval::verify(&path, &evidence, config.pubkey.as_ref().unwrap())
                {
                    result.errors.push(format!("{}: {e}", path.display()));
                }
            }
        }
    }
    if let Some(repo) = &config.repo {
        check_repo(&root, repo, &mut result)?;
    }
    println!("{}", result.format_report());
    Ok(i32::from(
        !result.errors.is_empty() || (config.strict && !result.warnings.is_empty()),
    ))
}
