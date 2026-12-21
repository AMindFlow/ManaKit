//! Conservative TOML reader for adapter contracts: strings, numeric/boolean
//! scalars, arrays, inline tables and named tables. Unsupported syntax is an
//! error, never silently accepted or rewritten. Original byte spans are kept.
use std::collections::BTreeSet;
use std::ops::Range;

use crate::check::contract_string;
use crate::hook_guard::{parse, Json};

type Result<T> = std::result::Result<T, String>;
pub(super) struct Entry {
    pub span: Range<usize>,
    pub key: String,
    pub raw: String,
    pub root: bool,
    pub table: Vec<String>,
}

// Split only outside strings and balanced containers; comments are discarded
// for validation, while Entry spans retain the original text for re-attach.
fn parts(text: &str, separator: char) -> Result<Vec<(Range<usize>, String)>> {
    let mut result = Vec::new();
    let mut value = String::new();
    let mut start = 0;
    let mut stack = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    let mut comment = false;
    for (index, ch) in text.char_indices() {
        if comment && ch != '\n' {
            continue;
        }
        comment = false;
        if let Some(q) = quote {
            if ch == '\n' || ch == '\r' {
                return Err("Multiline TOML strings are unsupported".into());
            }
            value.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' && q == '"' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '#' => {
                comment = true;
                continue;
            }
            '"' | '\'' => quote = Some(ch),
            '[' | '{' => stack.push(ch),
            ']' | '}' if stack.pop() != Some(if ch == ']' { '[' } else { '{' }) => {
                return Err("Unbalanced TOML container".into());
            }
            _ => {}
        }
        if ch == separator && stack.is_empty() {
            result.push((start..index + ch.len_utf8(), value));
            value = String::new();
            start = index + ch.len_utf8();
        } else {
            value.push(ch);
        }
    }
    if quote.is_some() || !stack.is_empty() {
        return Err("Unterminated TOML value".into());
    }
    result.push((start..text.len(), value));
    Ok(result)
}
fn key(text: &str) -> Result<Vec<String>> {
    parts(text, '.')?
        .into_iter()
        .map(|(_, part)| {
            let part = part.trim();
            if let Some(value) = contract_string(part) {
                return Ok(value);
            }
            if !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                Ok(part.into())
            } else {
                Err("Invalid TOML key".into())
            }
        })
        .collect()
}
fn value(raw: &str, depth: usize) -> Result<()> {
    if depth > 64 {
        return Err("TOML nesting limit exceeded".into());
    }
    let raw = raw.trim();
    if let Some(string) = contract_string(raw) {
        // Literal control characters (including DEL) are forbidden by TOML.
        if raw
            .chars()
            .any(|c| c == '\u{7f}' || (c.is_control() && c != '\t'))
            || string.contains('\0')
        {
            return Err("Invalid TOML control character".into());
        }
        return Ok(());
    }
    if matches!(
        raw,
        "true" | "false" | "inf" | "+inf" | "-inf" | "nan" | "+nan" | "-nan"
    ) {
        return Ok(());
    }
    if matches!(
        parse(
            raw.strip_prefix('+')
                .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
                .unwrap_or(raw)
                .as_bytes()
        ),
        Ok(Json::Number(_))
    ) {
        return Ok(());
    }
    if let Some(inner) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let items = parts(inner, ',')?;
        for (index, (_, item)) in items.iter().enumerate() {
            if item.trim().is_empty() && index + 1 == items.len() {
                continue;
            }
            value(item, depth + 1)?;
        }
        return Ok(());
    }
    if let Some(inner) = raw.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        if inner.contains('\n') {
            return Err("Multiline inline TOML tables are unsupported".into());
        }
        let mut seen: BTreeSet<Vec<String>> = BTreeSet::new();
        if inner.trim().is_empty() {
            return Ok(());
        }
        for (_, item) in parts(inner, ',')? {
            let (name, raw) = item.split_once('=').ok_or("Invalid inline TOML table")?;
            let name = key(name)?;
            if seen
                .iter()
                .any(|n| name.starts_with(n) || n.starts_with(&name))
            {
                return Err("Duplicate or conflicting inline TOML key".into());
            }
            seen.insert(name);
            value(raw, depth + 1)?;
        }
        return Ok(());
    }
    Err("Invalid or unsupported TOML value".into())
}

pub(super) fn read(text: &str) -> Result<Vec<Entry>> {
    let mut table = Vec::new();
    let mut tables = BTreeSet::new();
    let mut names: BTreeSet<Vec<String>> = BTreeSet::new();
    let mut dotted_tables = BTreeSet::new();
    let mut entries = Vec::new();
    for (span, statement) in parts(text, '\n')? {
        let statement = statement.trim();
        if statement.is_empty() {
            continue;
        }
        if let Some(name) = statement
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
        {
            table = key(name)?;
            if !tables.insert(table.clone())
                || dotted_tables.contains(&table)
                || names.iter().any(|n| table.starts_with(n))
            {
                return Err("Duplicate or conflicting TOML table".into());
            }
            continue;
        }
        let (name, raw) = statement.split_once('=').ok_or("Invalid TOML assignment")?;
        let name = key(name)?;
        let mut full = table.clone();
        full.extend(name.iter().cloned());
        if names
            .iter()
            .any(|n| full.starts_with(n) || n.starts_with(&full))
            || tables.iter().any(|t| t.starts_with(&full))
        {
            return Err("Duplicate or conflicting TOML key".into());
        }
        for end in table.len() + 1..full.len() {
            dotted_tables.insert(full[..end].to_vec());
        }
        names.insert(full);
        value(raw, 0)?;
        entries.push(Entry {
            span,
            root: table.is_empty() && name.len() == 1,
            table: table.clone(),
            key: name.join("."),
            raw: raw.trim().into(),
        });
    }
    Ok(entries)
}

pub(super) fn string_array(raw: &str) -> Result<Vec<String>> {
    let inner = raw
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or("Expected TOML string array")?;
    let items = parts(inner, ',')?;
    let mut result = Vec::new();
    for (index, (_, item)) in items.iter().enumerate() {
        if item.trim().is_empty() && index + 1 == items.len() {
            continue;
        }
        result.push(contract_string(item).ok_or("Expected TOML string array")?);
    }
    Ok(result)
}
