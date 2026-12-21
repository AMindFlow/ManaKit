use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// SHA-256 compression and padding as specified in FIPS 180-4.
pub fn sha256_hex(data: &[u8]) -> String {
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
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&(data.len() as u64).wrapping_mul(8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut schedule = [0u32; 64];
        for (word, bytes) in schedule.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for i in 16..64 {
            let x = schedule[i - 15];
            let y = schedule[i - 2];
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            schedule[i] = schedule[i - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (word, constant) in schedule.into_iter().zip(K) {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(constant)
                .wrapping_add(word);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (word, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(value);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

fn validate_name(value: &str) -> Result<(), String> {
    if value.is_empty()
        || matches!(value, "." | "..")
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
    {
        return Err(format!("Invalid convention version or filename: {value:?}"));
    }
    Ok(())
}

fn inspect(path: &Path) -> Result<Option<fs::Metadata>, String> {
    let absolute = std::path::absolute(path)
        .map_err(|err| format!("Cannot resolve {}: {err}", path.display()))?;
    let mut prefix = PathBuf::new();
    for component in absolute.components() {
        prefix.push(component);
        match fs::symlink_metadata(&prefix) {
            Ok(meta) if meta.file_type().is_symlink() => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    if prefix != absolute
                        && meta.uid() == 0
                        && matches!(
                            prefix.to_str(),
                            Some("/var" | "/tmp" | "/etc" | "/private/var" | "/private/tmp")
                        )
                    {
                        continue;
                    }
                }
                return Err(format!("Refusing symlink: {}", prefix.display()));
            }
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("Cannot inspect {}: {err}", prefix.display())),
        }
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(format!("Refusing symlink: {}", path.display()))
        }
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("Cannot inspect {}: {err}", path.display())),
    }
}

fn control_dirs(home: &Path) -> Result<[PathBuf; 3], String> {
    // Strip trailing separators and `.` before lstat: `symlink/` follows its target.
    // Reject `..` rather than normalizing away a potentially symlinked component.
    if home.as_os_str().is_empty()
        || home
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("COCO_HOME must be non-empty and must not contain '..'".into());
    }
    let home: PathBuf = home.components().collect();
    Ok([
        home.to_path_buf(),
        home.join("manakit"),
        home.join("manakit/conventions"),
    ])
}

fn check_dir(path: &Path) -> Result<bool, String> {
    match inspect(path)? {
        Some(meta) if !meta.is_dir() => Err(format!("Not a directory: {}", path.display())),
        Some(_) => Ok(true),
        None => Ok(false),
    }
}

fn private_dir(path: &Path) -> Result<(), String> {
    if !check_dir(path)? {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(path)
            .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    }
    check_dir(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Cannot set permissions on {}: {e}", path.display()))?;
    }
    Ok(())
}

fn check_file(path: &Path) -> Result<(), String> {
    if inspect(path)?.is_some_and(|meta| !meta.is_file()) {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    Ok(())
}

// create_new prevents following a symlink planted at the file name between checks.
// Existing regular files are unlinked before replacement, so hard links aren't modified.
fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    check_file(path)?;
    if inspect(path)?.is_some() {
        fs::remove_file(path).map_err(|e| format!("Cannot replace {}: {e}", path.display()))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("Cannot write {}: {e}", path.display()))
}

pub fn install_conventions(coco_home: &Path, version: &str) -> Result<(), String> {
    validate_name(version)?;
    let dirs = control_dirs(coco_home)?;
    let destination = dirs[2].join(version);
    for dir in dirs.iter().chain(std::iter::once(&destination)) {
        check_dir(dir)?;
    }
    let mut files = crate::templates::load_embedded_conventions();
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    for file in &files {
        validate_name(&file.rel_path)?;
        check_file(&destination.join(&file.rel_path))?;
    }
    check_file(&destination.join("manifest.json"))?;
    for dir in dirs.iter().chain(std::iter::once(&destination)) {
        private_dir(dir)?;
    }
    let mut entries = Vec::new();
    for file in files {
        write_file(&destination.join(&file.rel_path), &file.bytes)?;
        entries.push(format!(
            "    \"{}\": \"{}\"",
            file.rel_path,
            sha256_hex(&file.bytes)
        ));
    }
    let manifest = format!("{{\n  \"schema_version\": 1,\n  \"version\": \"{version}\",\n  \"files\": {{\n{}\n  }}\n}}\n", entries.join(",\n"));
    write_file(&destination.join("manifest.json"), manifest.as_bytes())
}

pub fn list_conventions(coco_home: &Path) -> Result<Vec<String>, String> {
    let dirs = control_dirs(coco_home)?;
    for dir in &dirs {
        if !check_dir(dir)? {
            return Ok(Vec::new());
        }
    }
    let mut versions = Vec::new();
    for entry in fs::read_dir(&dirs[2]).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_name() == ".DS_Store" {
            continue;
        }
        if check_dir(&entry.path())? {
            let version = entry
                .file_name()
                .into_string()
                .map_err(|_| "Non-UTF-8 convention version")?;
            validate_name(&version)?;
            versions.push(version);
        }
    }
    versions.sort();
    Ok(versions)
}

// A schema-specific JSON reader: manifests contain strings, one integer, and objects.
struct ManifestReader<'a> {
    rest: &'a str,
}
impl<'a> ManifestReader<'a> {
    fn ws(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\r', '\n']);
    }
    fn take(&mut self, token: char) -> bool {
        self.ws();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, token: char) -> Result<(), String> {
        if self.take(token) {
            Ok(())
        } else {
            Err(format!("manifest.json: expected '{token}'"))
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self
            .rest
            .get(..4)
            .ok_or("manifest.json: incomplete Unicode escape")?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("manifest.json: invalid Unicode escape".into());
        }
        let value =
            u32::from_str_radix(digits, 16).map_err(|_| "manifest.json: invalid Unicode escape")?;
        self.rest = &self.rest[4..];
        Ok(value)
    }
    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        while let Some(ch) = self.rest.chars().next() {
            self.rest = &self.rest[ch.len_utf8()..];
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let escape = self
                        .rest
                        .chars()
                        .next()
                        .ok_or("manifest.json: incomplete escape")?;
                    self.rest = &self.rest[escape.len_utf8()..];
                    out.push(match escape {
                        '"' | '\\' | '/' => escape,
                        'b' => '\u{0008}',
                        'f' => '\u{000c}',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        'u' => {
                            let mut code = self.hex4()?;
                            if (0xd800..=0xdbff).contains(&code) {
                                self.rest = self
                                    .rest
                                    .strip_prefix("\\u")
                                    .ok_or("manifest.json: missing low surrogate")?;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err("manifest.json: invalid low surrogate".into());
                                }
                                code = 0x10000 + ((code - 0xd800) << 10) + low - 0xdc00;
                            }
                            char::from_u32(code).ok_or("manifest.json: invalid Unicode scalar")?
                        }
                        _ => return Err("manifest.json: invalid escape".into()),
                    });
                }
                c if c < ' ' => return Err("manifest.json: control character in string".into()),
                _ => out.push(ch),
            }
        }
        Err("manifest.json: unterminated string".into())
    }
    fn files(&mut self) -> Result<BTreeMap<String, String>, String> {
        self.expect('{')?;
        let mut files = BTreeMap::new();
        if self.take('}') {
            return Ok(files);
        }
        loop {
            let name = self.string()?;
            validate_name(&name)?;
            if name == "manifest.json" {
                return Err("manifest.json cannot register itself".into());
            }
            self.expect(':')?;
            let hash = self.string()?;
            if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("manifest.json: invalid SHA-256 for {name}"));
            }
            if files
                .insert(name.clone(), hash.to_ascii_lowercase())
                .is_some()
            {
                return Err(format!("manifest.json: duplicate file {name}"));
            }
            if self.take('}') {
                return Ok(files);
            }
            self.expect(',')?;
        }
    }
}

fn read_manifest(text: &str, expected_version: &str) -> Result<BTreeMap<String, String>, String> {
    let mut reader = ManifestReader { rest: text };
    reader.expect('{')?;
    let mut schema = false;
    let mut version = false;
    let mut files = None;
    loop {
        let key = reader.string()?;
        reader.expect(':')?;
        match key.as_str() {
            "schema_version" if !schema => {
                reader.expect('1')?;
                schema = true;
            }
            "version" if !version => {
                if reader.string()? != expected_version {
                    return Err("manifest.json: version mismatch".into());
                }
                version = true;
            }
            "files" if files.is_none() => files = Some(reader.files()?),
            _ => return Err(format!("manifest.json: unknown or duplicate field '{key}'")),
        }
        if reader.take('}') {
            break;
        }
        reader.expect(',')?;
    }
    reader.ws();
    if !schema || !version || !reader.rest.is_empty() {
        return Err("manifest.json: invalid schema or trailing content".into());
    }
    let files = files.ok_or("manifest.json: missing files")?;
    // Every bundle version has the five public convention slices.
    for required in crate::templates::load_embedded_conventions() {
        if !files.contains_key(&required.rel_path) {
            return Err(format!(
                "manifest.json: missing entry {}",
                required.rel_path
            ));
        }
    }
    Ok(files)
}

pub fn verify_conventions(coco_home: &Path, version: Option<&str>) -> Result<(), String> {
    let versions = match version {
        Some(version) => {
            validate_name(version)?;
            vec![version.to_string()]
        }
        None => list_conventions(coco_home)?,
    };
    if versions.is_empty() {
        return Err("No installed conventions to verify".into());
    }
    let dirs = control_dirs(coco_home)?;
    for dir in &dirs {
        check_dir(dir)?;
    }
    for version in versions {
        let dir = dirs[2].join(&version);
        check_dir(&dir)?;
        let manifest_path = dir.join("manifest.json");
        check_file(&manifest_path)?;
        let text = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let files = read_manifest(&text, &version)?;
        for (name, expected) in &files {
            let path = dir.join(name);
            check_file(&path)?;
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if sha256_hex(&bytes) != *expected {
                return Err(format!("{}: SHA-256 mismatch", path.display()));
            }
        }
        for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            if name != "manifest.json"
                && !name.to_str().is_some_and(|name| files.contains_key(name))
            {
                return Err(format!(
                    "Unregistered extra entry: {}",
                    entry.path().display()
                ));
            }
        }
    }
    Ok(())
}
