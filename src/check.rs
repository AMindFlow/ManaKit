use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub const SUMMARY_MAX_LEN: usize = 160;
pub const READ_WHEN_MIN: usize = 1;
pub const READ_WHEN_MAX: usize = 5;
pub const READ_WHEN_ITEM_MAX_LEN: usize = 120;
pub const FRONTMATTER_MAX_LINES: usize = 20;
pub const DEFAULT_LINE_BUDGET: usize = 150;
pub const AGENT_LINE_BUDGET: usize = 300;

#[derive(Debug, Default, Clone)]
pub struct CheckResult {
    pub checked_files: usize,
    pub managed_files: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl CheckResult {
    pub fn passed(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn format_report(&self) -> String {
        let mut lines = Vec::new();
        for w in &self.warnings {
            lines.push(format!("WARN: {w}"));
        }
        for e in &self.errors {
            lines.push(format!("ERROR: {e}"));
        }
        lines.push(format!(
            "Checked {} Markdown files ({} managed): {} error(s), {} warning(s).",
            self.checked_files,
            self.managed_files,
            self.errors.len(),
            self.warnings.len()
        ));
        lines.join("\n")
    }
}

fn path_parts(rel: &Path) -> Vec<String> {
    rel.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

fn rel_display(rel: &Path) -> String {
    path_parts(rel).join("/")
}

fn is_raw_source_snapshot(parts: &[String]) -> bool {
    parts.len() >= 3 && parts[0] == "docs" && parts[1] == "requirements" && parts[2] == "sources"
}

fn is_frontmatter_exempt(parts: &[String]) -> bool {
    if parts.len() == 1 && parts[0] == "AGENTS.md" {
        return true;
    }
    if parts.len() == 5
        && parts[0] == ".agents"
        && parts[1] == "plugins"
        && parts[3] == "rules"
        && parts[4] == "AGENTS.md"
    {
        return true;
    }
    if let Some(name) = parts.last() {
        if matches!(name.as_str(), "GEMINI.md" | "SKILL.md") {
            return true;
        }
    }
    if parts.len() == 4
        && parts[0] == "docs"
        && parts[1] == "specs"
        && matches!(parts[2].as_str(), "spike" | "official" | "superseded")
    {
        return true;
    }
    if is_raw_source_snapshot(parts) {
        return true;
    }
    false
}

fn is_managed_doc(parts: &[String]) -> bool {
    if is_frontmatter_exempt(parts) {
        return false;
    }
    if parts.last().map(String::as_str) == Some("AGENTS.md") {
        return true;
    }
    parts.first().map(String::as_str) == Some("docs")
}

fn is_excluded(rel_parts: &[String], excludes: &[Vec<String>]) -> bool {
    excludes.iter().any(|excl| {
        !excl.is_empty() && rel_parts.len() >= excl.len() && rel_parts[..excl.len()] == excl[..]
    })
}

pub(crate) fn is_block_scalar(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first != '|' && first != '>' {
        return false;
    }
    let rest: String = chars.collect();
    if rest.is_empty() {
        return true;
    }
    let rest = rest
        .strip_prefix('+')
        .or_else(|| rest.strip_prefix('-'))
        .unwrap_or(&rest);
    rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit())
}

fn parse_key_line(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':')?;
    let key = &line[..colon];
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    let rest = &line[colon + 1..];
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some((key, rest.trim_start()))
    } else {
        None
    }
}

pub(crate) fn parse_list_item(line: &str) -> Option<&str> {
    let trimmed = line.trim_start_matches(' ');
    let rest = trimmed.strip_prefix('-')?;
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        Some(rest.trim())
    } else {
        None
    }
}

pub(crate) fn unquote_yaml_scalar(raw: &str) -> Result<String, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let chars: Vec<char> = text.chars().collect();
    if chars[0] == '"' {
        let mut out = String::new();
        let mut i = 1;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '\\' {
                if i + 1 >= chars.len() {
                    return Err("unclosed quoted scalar");
                }
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if ch == '"' {
                if i != chars.len() - 1 {
                    return Err("unexpected trailing content after closing quote");
                }
                return Ok(out);
            }
            out.push(ch);
            i += 1;
        }
        return Err("unclosed quoted scalar");
    }
    if chars[0] == '\'' {
        let mut out = String::new();
        let mut i = 1;
        while i < chars.len() {
            let ch = chars[i];
            if ch == '\'' {
                if i + 1 < chars.len() && chars[i + 1] == '\'' {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                if i != chars.len() - 1 {
                    return Err("unexpected trailing content after closing quote");
                }
                return Ok(out);
            }
            out.push(ch);
            i += 1;
        }
        return Err("unclosed quoted scalar");
    }
    Ok(text.to_string())
}

fn validate_frontmatter(rel: &str, lines: &[&str], result: &mut CheckResult) -> usize {
    if lines.first().copied() != Some("---") {
        result
            .errors
            .push(format!("{rel}:1: missing YAML frontmatter"));
        return 0;
    }

    let Some(end_idx) = (1..lines.len()).find(|&idx| lines[idx] == "---") else {
        result
            .errors
            .push(format!("{rel}:1: unclosed YAML frontmatter"));
        return 0;
    };

    if end_idx + 1 > FRONTMATTER_MAX_LINES {
        result.errors.push(format!(
            "{rel}:{}: frontmatter exceeds {FRONTMATTER_MAX_LINES}-line safe preview limit",
            end_idx + 1
        ));
    }

    let mut seen_keys: Vec<String> = Vec::new();
    let mut summary_value: Option<String> = None;
    let mut read_when_items: Vec<(usize, String)> = Vec::new();
    let mut current_key: Option<String> = None;

    for (idx, line) in lines.iter().enumerate().take(end_idx).skip(1) {
        let line_no = idx + 1;
        if line.contains('\t') {
            result.errors.push(format!(
                "{rel}:{line_no}: tab indentation is not allowed in YAML frontmatter"
            ));
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }

        let is_top_level_list_for_read_when =
            current_key.as_deref() == Some("read_when") && parse_list_item(line).is_some();

        if !line.starts_with(' ') && !is_top_level_list_for_read_when {
            let Some((key, raw_rest)) = parse_key_line(line) else {
                result
                    .errors
                    .push(format!("{rel}:{line_no}: malformed YAML frontmatter line"));
                current_key = None;
                continue;
            };
            if seen_keys.iter().any(|k| k == key) {
                result.errors.push(format!(
                    "{rel}:{line_no}: duplicate frontmatter field '{key}'"
                ));
            }
            seen_keys.push(key.to_string());
            current_key = Some(key.to_string());

            if key == "summary" {
                let stripped = raw_rest.trim();
                if stripped.is_empty() || is_block_scalar(stripped) {
                    result.errors.push(format!(
                        "{rel}:{line_no}: 'summary' must be a non-empty single-line string"
                    ));
                    summary_value = Some(String::new());
                } else {
                    match unquote_yaml_scalar(stripped) {
                        Err(err) => {
                            result
                                .errors
                                .push(format!("{rel}:{line_no}: invalid 'summary' value ({err})"));
                            summary_value = Some(String::new());
                        }
                        Ok(val) => {
                            let char_len = val.chars().count();
                            if val.is_empty() {
                                result
                                    .errors
                                    .push(format!("{rel}:{line_no}: 'summary' must not be empty"));
                            } else if char_len > SUMMARY_MAX_LEN {
                                result.errors.push(format!(
                                    "{rel}:{line_no}: 'summary' length {char_len} exceeds {SUMMARY_MAX_LEN} chars"
                                ));
                            }
                            summary_value = Some(val);
                        }
                    }
                }
            } else if key == "read_when" && !raw_rest.trim().is_empty() {
                result.errors.push(format!(
                    "{rel}:{line_no}: 'read_when' must be a multi-line YAML list"
                ));
            }
            continue;
        }

        match current_key.as_deref() {
            Some("read_when") => {
                let Some(raw_item) = parse_list_item(line) else {
                    result.errors.push(format!(
                        "{rel}:{line_no}: 'read_when' items must be single-line YAML list entries"
                    ));
                    continue;
                };
                if raw_item.is_empty() || is_block_scalar(raw_item) {
                    result.errors.push(format!(
                        "{rel}:{line_no}: 'read_when' item must be a non-empty single-line string"
                    ));
                    continue;
                }
                match unquote_yaml_scalar(raw_item) {
                    Err(err) => {
                        result
                            .errors
                            .push(format!("{rel}:{line_no}: invalid 'read_when' item ({err})"));
                    }
                    Ok(val) if val.is_empty() => {
                        result
                            .errors
                            .push(format!("{rel}:{line_no}: invalid 'read_when' item (empty)"));
                    }
                    Ok(val) => {
                        let char_len = val.chars().count();
                        if char_len > READ_WHEN_ITEM_MAX_LEN {
                            result.errors.push(format!(
                                "{rel}:{line_no}: 'read_when' item length {char_len} exceeds {READ_WHEN_ITEM_MAX_LEN} chars"
                            ));
                        }
                        read_when_items.push((line_no, val));
                    }
                }
            }
            Some("summary") => {
                result.errors.push(format!(
                    "{rel}:{line_no}: 'summary' must be single-line (unexpected continuation)"
                ));
            }
            None => {
                result.errors.push(format!(
                    "{rel}:{line_no}: unexpected indented line in frontmatter"
                ));
            }
            Some(_) => {}
        }
    }

    let key_set: BTreeSet<&str> = seen_keys.iter().map(String::as_str).collect();
    let required: BTreeSet<&str> = ["summary", "read_when"].into_iter().collect();

    let missing: Vec<&str> = required.difference(&key_set).copied().collect();
    let extra: Vec<&str> = key_set.difference(&required).copied().collect();

    if !missing.is_empty() {
        result.errors.push(format!(
            "{rel}:1: missing required frontmatter field(s): {}",
            missing.join(", ")
        ));
    }
    if !extra.is_empty() {
        result.errors.push(format!(
            "{rel}:1: disallowed frontmatter field(s): {}",
            extra.join(", ")
        ));
    }
    if key_set.contains("read_when")
        && !(READ_WHEN_MIN..=READ_WHEN_MAX).contains(&read_when_items.len())
    {
        result.errors.push(format!(
            "{rel}:1: 'read_when' must have {READ_WHEN_MIN}-{READ_WHEN_MAX} items (found {})",
            read_when_items.len()
        ));
    }
    if key_set.contains("summary") && summary_value.is_none() {
        result.errors.push(format!(
            "{rel}:1: 'summary' must be a non-empty single-line string"
        ));
    }

    end_idx + 1
}

pub(crate) fn strip_inline_code(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    let n = chars.len();
    while i < n {
        if chars[i] == '\\' && i + 1 < n {
            out.push(chars[i]);
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            let mut run_end = i;
            while run_end < n && chars[run_end] == '`' {
                run_end += 1;
            }
            let tick_len = run_end - i;
            let mut j = run_end;
            let mut matched_end = None;
            while j < n {
                if chars[j] == '`' {
                    let mut close_end = j;
                    while close_end < n && chars[close_end] == '`' {
                        close_end += 1;
                    }
                    if close_end - j == tick_len {
                        matched_end = Some(close_end);
                        break;
                    }
                    j = close_end;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = matched_end {
                out.push(' ');
                i = end;
                continue;
            }
            for &c in &chars[i..run_end] {
                out.push(c);
            }
            i = run_end;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub(crate) fn extract_markdown_link_targets(line: &str) -> Vec<String> {
    let cleaned = strip_inline_code(line);
    let chars: Vec<char> = cleaned.chars().collect();
    let mut targets = Vec::new();
    let mut bracket_stack: Vec<usize> = Vec::new();
    let mut i = 0;
    let n = chars.len();

    while i < n {
        let ch = chars[i];
        if ch == '\\' && i + 1 < n {
            i += 2;
            continue;
        }
        if ch == '[' {
            bracket_stack.push(i);
            i += 1;
            continue;
        }
        if ch == ']' && !bracket_stack.is_empty() {
            bracket_stack.pop();
            if i + 1 < n && chars[i + 1] == '(' {
                let mut pos = i + 2;
                let mut depth = 1usize;
                while pos < n && depth > 0 {
                    let c = chars[pos];
                    if c == '\\' && pos + 1 < n {
                        pos += 2;
                        continue;
                    }
                    if c == '(' {
                        depth += 1;
                    } else if c == ')' {
                        depth -= 1;
                    }
                    pos += 1;
                }
                if depth == 0 {
                    let raw: String = chars[i + 2..pos - 1].iter().collect();
                    targets.push(raw.trim().to_string());
                    i = pos;
                    continue;
                }
            }
        }
        i += 1;
    }
    targets
}

fn has_uri_scheme(target: &str) -> bool {
    let Some(colon) = target.find(':') else {
        return false;
    };
    let scheme = &target[..colon];
    if scheme.len() < 2 {
        return false;
    }
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn parse_link_path(raw_target: &str) -> Option<String> {
    if raw_target.is_empty() {
        return None;
    }
    let target = if let Some(rest) = raw_target.strip_prefix('<') {
        let end = rest.find('>')?;
        rest[..end].trim()
    } else {
        raw_target.split_whitespace().next().unwrap_or("").trim()
    };

    if target.is_empty() || target.starts_with('#') || has_uri_scheme(target) {
        return None;
    }

    let without_frag = target.split('#').next().unwrap_or("");
    let without_query = without_frag.split('?').next().unwrap_or("");
    let decoded = percent_decode(without_query);
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

pub(crate) fn parse_fence_open(line: &str) -> Option<(char, usize, &str)> {
    let stripped = line.trim_start_matches(' ');
    let leading = line.len() - stripped.len();
    if leading > 3 {
        return None;
    }
    let first = stripped.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let fence_len = stripped.chars().take_while(|&c| c == first).count();
    if fence_len < 3 {
        return None;
    }
    let info = &stripped[fence_len..];
    if first == '`' && info.contains('`') {
        return None;
    }
    Some((first, fence_len, info))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let mut stack: Vec<Component<'_>> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => match stack.last() {
                Some(Component::Normal(_)) => {
                    stack.pop();
                }
                Some(Component::RootDir) | Some(Component::Prefix(_)) => {}
                _ => stack.push(comp),
            },
            _ => stack.push(comp),
        }
    }
    let mut out = PathBuf::new();
    for comp in stack {
        out.push(comp.as_os_str());
    }
    out
}

fn validate_relative_links(
    root_resolved: &Path,
    file_path: &Path,
    rel: &str,
    lines: &[&str],
    start_idx: usize,
    result: &mut CheckResult,
) {
    let mut fence_char: Option<char> = None;
    let mut fence_len: usize = 0;

    for (idx, line) in lines.iter().enumerate().skip(start_idx) {
        let line_no = idx + 1;

        if let Some(fc) = fence_char {
            let stripped = line.trim_start_matches(' ');
            let leading = line.len() - stripped.len();
            if leading <= 3 {
                let run = stripped.chars().take_while(|&c| c == fc).count();
                if run >= fence_len && stripped[run..].trim().is_empty() {
                    fence_char = None;
                    fence_len = 0;
                }
            }
            continue;
        }

        if let Some((fc, flen, _)) = parse_fence_open(line) {
            fence_char = Some(fc);
            fence_len = flen;
            continue;
        }

        for raw_target in extract_markdown_link_targets(line) {
            let Some(link_path) = parse_link_path(&raw_target) else {
                continue;
            };

            let candidate = if let Some(stripped) = link_path.strip_prefix('/') {
                root_resolved.join(stripped)
            } else {
                file_path.parent().unwrap_or(root_resolved).join(&link_path)
            };

            let normalized = lexical_normalize(&candidate);
            let resolved = fs::canonicalize(&normalized).unwrap_or(normalized);

            if !resolved.starts_with(root_resolved) {
                result.errors.push(format!(
                    "{rel}:{line_no}: relative link escapes repository root: {raw_target}"
                ));
                continue;
            }

            if !resolved.exists() {
                result.errors.push(format!(
                    "{rel}:{line_no}: broken relative link: {raw_target}"
                ));
            }
        }
    }
}

fn collect_markdown_files(
    root: &Path,
    dir: &Path,
    excludes: &[Vec<String>],
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read directory {}: {e}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to iterate directory {}: {e}", dir.display()))?
        .into_iter()
        .map(|e| e.path())
        .collect();
    entries.sort();

    for path in entries {
        let rel = path
            .strip_prefix(root)
            .map_err(|e| format!("Failed to compute relative path: {e}"))?;
        let parts = path_parts(rel);
        if parts.iter().any(|p| {
            matches!(
                p.as_str(),
                ".git" | ".coco-context" | "target" | "node_modules" | ".venv"
            )
        }) {
            continue;
        }
        if is_excluded(&parts, excludes) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_markdown_files(root, &path, excludes, out)?;
        } else if meta.is_file() && path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path);
        }
    }
    Ok(())
}

pub fn check_docs(root: &Path, excludes: &[PathBuf]) -> Result<CheckResult, String> {
    let root_resolved = fs::canonicalize(root)
        .map_err(|e| format!("Failed to resolve root directory {}: {e}", root.display()))?;
    let normalized_excludes: Vec<Vec<String>> = excludes.iter().map(|p| path_parts(p)).collect();

    let mut md_files = Vec::new();
    collect_markdown_files(
        &root_resolved,
        &root_resolved,
        &normalized_excludes,
        &mut md_files,
    )?;
    md_files.sort();

    let mut result = CheckResult::default();

    for file_path in md_files {
        let rel_path = file_path
            .strip_prefix(&root_resolved)
            .map_err(|e| format!("Relative path error: {e}"))?;
        let parts = path_parts(rel_path);
        let rel = rel_display(rel_path);
        result.checked_files += 1;

        if is_raw_source_snapshot(&parts) {
            continue;
        }

        let raw_text = fs::read_to_string(&file_path)
            .map_err(|e| format!("Failed to read {}: {e}", file_path.display()))?;
        let normalized_text = raw_text.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = normalized_text.lines().collect();

        let mut body_start = 0;
        if is_managed_doc(&parts) {
            result.managed_files += 1;
            body_start = validate_frontmatter(&rel, &lines, &mut result);

            let budget = if parts.len() >= 2 && parts[0] == "docs" && parts[1] == ".agent" {
                AGENT_LINE_BUDGET
            } else {
                DEFAULT_LINE_BUDGET
            };
            if lines.len() > budget {
                result.warnings.push(format!(
                    "{rel}: {} lines exceeds soft budget ({budget})",
                    lines.len()
                ));
            }
        }

        if !is_raw_source_snapshot(&parts) {
            validate_relative_links(
                &root_resolved,
                &file_path,
                &rel,
                &lines,
                body_start,
                &mut result,
            );
        }
    }

    validate_project_contract(&root_resolved, &mut result)?;
    Ok(result)
}

// The project contract consists of top-level, single-line TOML strings.
pub(crate) fn contract_string(raw: &str) -> Option<String> {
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

fn validate_project_contract(root: &Path, result: &mut CheckResult) -> Result<(), String> {
    let path = root.join("manakit.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("Failed to read {}: {err}", path.display())),
    };
    let keys = [
        "project_id",
        "project_slug",
        "manakit_version",
        "privacy_tier",
        "specs_authority",
    ];
    let mut values = std::collections::BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        // Fields in a TOML table are not root contract fields.
        if line.starts_with('[') {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, raw)) = line.split_once('=') else {
            result
                .errors
                .push(format!("manakit.toml:{}: expected key = value", index + 1));
            continue;
        };
        let key = key.trim().trim_matches(['\'', '"']);
        if raw.trim_start().starts_with("\"\"\"") || raw.trim_start().starts_with("'''") {
            result.errors.push(format!(
                "manakit.toml:{}: multiline strings are not supported",
                index + 1
            ));
            return Ok(());
        }
        if !keys.contains(&key) {
            continue;
        }
        if !seen.insert(key) {
            result
                .errors
                .push(format!("manakit.toml: duplicate field '{key}'"));
        }
        match contract_string(raw).filter(|value| !value.trim().is_empty()) {
            Some(value) => {
                values.insert(key, value);
            }
            None => result
                .errors
                .push(format!("manakit.toml: '{key}' must be a non-empty string")),
        }
    }
    for key in keys {
        if !values.contains_key(key) {
            result
                .errors
                .push(format!("manakit.toml: missing or invalid '{key}'"));
        }
    }
    if let Some(value) = values.get("specs_authority") {
        if value != "repo" {
            result.errors.push(format!(
                "manakit.toml: invalid specs_authority '{value}'; coding projects require repo"
            ));
        }
    }
    if let Some(value) = values.get("privacy_tier") {
        if !matches!(value.as_str(), "cloud-ok" | "LOCAL_ONLY") {
            result
                .errors
                .push(format!("manakit.toml: invalid privacy_tier '{value}'"));
        }
    }
    let Some(tier) = values.get("privacy_tier") else {
        return Ok(());
    };
    if !matches!(tier.as_str(), "cloud-ok" | "LOCAL_ONLY") {
        return Ok(());
    }
    for rel in ["AGENTS.md", "docs/project/overview.md"] {
        let content = match fs::read_to_string(root.join(rel)) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("Failed to read {rel}: {err}")),
        };
        let mut fence = None;
        for (index, line) in content.lines().enumerate() {
            if let Some((fc, length)) = fence {
                let stripped = line.trim_start_matches(' ');
                let run = stripped.chars().take_while(|&c| c == fc).count();
                if line.len() - stripped.len() <= 3
                    && run >= length
                    && stripped[run..].trim().is_empty()
                {
                    fence = None;
                }
                continue;
            }
            if let Some((fc, length, _)) = parse_fence_open(line) {
                fence = Some((fc, length));
                continue;
            }
            for (offset, _) in line.match_indices("privacy_tier") {
                if line[..offset]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
                {
                    continue;
                }
                let rest = &line[offset + "privacy_tier".len()..];
                let rest = rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '`' | '*' | ')')
                });
                let Some(rest) = rest.strip_prefix([':', '：', '=', '|']) else {
                    continue;
                };
                let value = rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, '`' | '*' | '"' | '\'')
                });
                for declared in ["cloud-ok", "LOCAL_ONLY"] {
                    if let Some(tail) = value.strip_prefix(declared) {
                        if !tail
                            .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-'))
                            && declared != tier
                        {
                            result.errors.push(format!("{rel}:{}: PRIVACY_TIER_CONFLICT: {declared} conflicts with manakit.toml privacy_tier {tier}", index + 1));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
