//! Repository-local host adapters and vault attachment.
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::check::contract_string;
use crate::hook_guard::{parse, quote, Json};
use crate::{templates, vault};

#[path = "adapter_toml.rs"]
mod toml;

type Result<T> = std::result::Result<T, String>;
const ATTACH_HELP: &str = "manakit attach --repo <path> --project-slug <slug> [--vault <path>] [--workspace-home <path>]\n  [--project-id <id>] [--privacy-tier <cloud-ok|LOCAL_ONLY|local-only>]\n  [--private-vault <path>] [--specs-authority <repo>] [--no-context-sync]\nDefaults: cloud-ok, repo; existing fields are retained when omitted.\nVault: --vault > existing binding > config.json > <workspace_home>/Cloud.\nNew project_id defaults to project-slug; manakit_version records this CLI version.\n";
const ADAPTER_HELP: &str = "manakit adapter install --host <codex|agy|all> --target <repo>\n  [--manakit-bin <path>] [--workernel-mcp-bin <path>] [--force]\nmanakit adapter doctor --target <repo> [--host <codex|agy|all>] [--workspace-home <path>] [--json]\nInstall writes only repository-local files. Doctor checks configured commands without executing them.\n";
const CONTRACT_KEYS: &[&str] = &[
    "project_slug",
    "project_id",
    "vault_path",
    "privacy_tier",
    "specs_authority",
    "local_private_vault_path",
    "manakit_version",
];
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) fn options<'a>(
    args: &'a [String],
    values: &[&str],
    flags: &[&str],
) -> Result<BTreeMap<&'a str, &'a str>> {
    let mut result = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let key = args[i].as_str();
        let value = if values.contains(&key) {
            i += 1;
            args.get(i)
                .filter(|v| !v.is_empty() && !v.starts_with("--"))
                .ok_or_else(|| format!("{key} requires a value"))?
                .as_str()
        } else if flags.contains(&key) {
            "true"
        } else {
            return Err(format!("Unknown option: {key}"));
        };
        if result.insert(key, value).is_some() {
            return Err(format!("Duplicate option: {key}"));
        }
        i += 1;
    }
    Ok(result)
}
pub(crate) fn required<'a>(opts: &BTreeMap<&str, &'a str>, key: &str) -> Result<&'a str> {
    opts.get(key)
        .copied()
        .ok_or_else(|| format!("Missing {key}"))
}
pub(crate) fn path(value: &str) -> Result<PathBuf> {
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err("Path value must be non-empty without control characters".into());
    }
    let expanded = vault::expand_tilde(Path::new(value))?;
    vault::normalize_no_parent_creation(&expanded)
}

pub(crate) fn repo_bound_path(root: &Path, value: &str) -> Result<PathBuf> {
    let expanded = vault::expand_tilde(Path::new(value))?;
    vault::normalize_no_parent_creation(&root.join(expanded))
}

pub(crate) fn bound_vault_path(repo_root: &Path) -> Result<Option<PathBuf>> {
    let Some(bytes) = existing(&repo_root.join("manakit.toml"))? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let fields = contract_fields(text)?;
    match fields.get("vault_path") {
        Some(value) => Ok(Some(repo_bound_path(repo_root, value)?)),
        None => Ok(None),
    }
}

// Inspect before canonicalization, including components preceding `..`.
// Only OS-owned macOS aliases (/tmp, /var, /etc) are permitted.
pub(crate) fn safe_path(requested: &Path) -> Result<PathBuf> {
    let mut current = PathBuf::new();
    let count = requested.components().count();
    for (idx, part) in requested.components().enumerate() {
        if part == Component::ParentDir {
            if !current.is_dir() {
                return Err(format!("Not a directory: {}", current.display()));
            }
            current.pop();
            continue;
        }
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                #[cfg(target_os = "macos")]
                {
                    use std::os::unix::fs::MetadataExt;
                    if ["/tmp", "/var", "/etc"]
                        .iter()
                        .any(|p| current == Path::new(p))
                        && meta.uid() == 0
                    {
                        let resolved = fs::canonicalize(&current).map_err(|e| e.to_string())?;
                        if resolved
                            == Path::new("/private").join(current.strip_prefix("/").unwrap())
                        {
                            current = resolved;
                            continue;
                        }
                    }
                }
                return Err(format!("Symlink is not allowed: {}", current.display()));
            }
            Ok(meta) if idx + 1 < count && !meta.is_dir() => {
                return Err(format!("Not a directory: {}", current.display()));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot inspect {}: {e}", current.display())),
        }
    }
    Ok(current)
}
pub(crate) fn repo(value: &str) -> Result<PathBuf> {
    let root = safe_path(&path(value)?)?;
    if !root.is_dir() {
        return Err(format!("Repository does not exist: {}", root.display()));
    }
    if let Some(home) = env::var_os("HOME") {
        let home = fs::canonicalize(home).map_err(|e| e.to_string())?;
        if root == home
            || root.starts_with(home.join(".codex"))
            || root.starts_with(home.join(".agents"))
            || root.starts_with(home.join(".gemini"))
        {
            return Err("Target must not be HOME or a global host configuration directory".into());
        }
    }
    Ok(root)
}
pub(crate) fn existing(file: &Path) -> Result<Option<Vec<u8>>> {
    safe_path(file)?;
    match fs::symlink_metadata(file) {
        Ok(meta) if !meta.is_file() => Err(format!("Not a regular file: {}", file.display())),
        Ok(_) => fs::read(file).map(Some).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
pub(crate) fn write(root: &Path, rel: &str, bytes: &[u8], previous: Option<&[u8]>) -> Result<()> {
    let target = root.join(rel);
    vault::with_repo_parent(root, target.parent().ok_or("Missing parent")?, || {
        let leaf = Path::new(target.file_name().ok_or("Missing filename")?);
        let actual = existing(leaf)?;
        if actual.as_deref() != previous {
            return Err(format!("File changed during install: {rel}"));
        }
        if actual.as_deref() == Some(bytes) {
            return Ok(());
        }
        let temp = format!(
            ".manakit-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        );
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let result = (|| {
            if let Ok(meta) = fs::symlink_metadata(leaf) {
                file.set_permissions(meta.permissions())
                    .map_err(|e| e.to_string())?;
            }
            file.write_all(bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            if existing(leaf)?.as_deref() != previous {
                return Err(format!("File changed during install: {rel}"));
            }
            // Rename replaces the entry, never truncates a hard-linked inode.
            fs::rename(&temp, leaf).map_err(|e| e.to_string())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    })
}

// The project contract uses single-line root strings. Preserve unrelated
// assignments and tables verbatim when refreshing these owned fields.
pub(crate) fn contract_fields(text: &str) -> Result<BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();
    for entry in toml::read(text)? {
        if entry.root && CONTRACT_KEYS.contains(&entry.key.as_str()) {
            let value = contract_string(&entry.raw)
                .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
                .ok_or_else(|| format!("Invalid manakit.toml string: {}", entry.key))?;
            fields.insert(entry.key, value);
        }
    }
    Ok(fields)
}
pub(crate) fn validate_contract(fields: &BTreeMap<String, String>) -> Result<()> {
    for key in [
        "project_slug",
        "vault_path",
        "privacy_tier",
        "specs_authority",
    ] {
        if !fields.contains_key(key) {
            return Err(format!("manakit.toml missing {key}"));
        }
    }
    vault::validate_slug(&fields["project_slug"])?;
    if !["cloud-ok", "LOCAL_ONLY"].contains(&fields["privacy_tier"].as_str()) {
        return Err("Invalid privacy_tier".into());
    }
    if fields["specs_authority"] != "repo" {
        return Err("Invalid specs_authority: coding projects require repo".into());
    }
    if fields["privacy_tier"] == "LOCAL_ONLY" && !fields.contains_key("local_private_vault_path") {
        return Err("LOCAL_ONLY requires local_private_vault_path".into());
    }
    Ok(())
}
fn render_contract(old: &str, fields: &BTreeMap<String, String>) -> Result<String> {
    let mut text = fields
        .iter()
        .map(|(key, value)| format!("{key} = {}\n", quote(value).replace('\u{7f}', "\\u007f")))
        .collect::<String>();
    let mut cursor = 0;
    for entry in toml::read(old)? {
        if entry.root && CONTRACT_KEYS.contains(&entry.key.as_str()) {
            text.push_str(&old[cursor..entry.span.start]);
            cursor = entry.span.end;
        }
    }
    text.push_str(&old[cursor..]);
    Ok(text)
}

pub fn attach(args: &[String], out: &mut impl Write) -> Result<i32> {
    if args.iter().any(|s| matches!(s.as_str(), "--help" | "-h")) {
        write!(out, "{ATTACH_HELP}").map_err(|e| e.to_string())?;
        return Ok(0);
    }
    let opts = options(
        args,
        &[
            "--repo",
            "--project-slug",
            "--vault",
            "--workspace-home",
            "--project-id",
            "--privacy-tier",
            "--private-vault",
            "--specs-authority",
        ],
        &["--no-context-sync"],
    )?;
    let root = repo(required(&opts, "--repo")?)?;
    let slug = required(&opts, "--project-slug")?;
    vault::validate_slug(slug)?;
    let workspace_home = opts
        .get("--workspace-home")
        .map(|value| path(value))
        .transpose()?;
    let ws = vault::resolve_workspace_paths(workspace_home.as_deref())?;
    let old = existing(&root.join("manakit.toml"))?;
    let old_text =
        std::str::from_utf8(old.as_deref().unwrap_or_default()).map_err(|e| e.to_string())?;
    let mut fields = contract_fields(old_text)?;
    let cloud = match opts.get("--vault") {
        Some(value) => path(value)?,
        None => match fields.get("vault_path") {
            Some(value) => repo_bound_path(&root, value)?,
            None => std::path::absolute(&ws.vault_path).map_err(|e| e.to_string())?,
        },
    };
    fields.insert("project_slug".into(), slug.into());
    fields.insert(
        "vault_path".into(),
        cloud.to_str().ok_or("Non-UTF-8 vault path")?.into(),
    );
    for (flag, key, default) in [
        ("--project-id", "project_id", slug),
        ("--privacy-tier", "privacy_tier", "cloud-ok"),
        ("--specs-authority", "specs_authority", "repo"),
    ] {
        if let Some(value) = opts.get(flag) {
            let value = if flag == "--privacy-tier" && *value == "local-only" {
                "LOCAL_ONLY"
            } else {
                value
            };
            fields.insert(key.into(), value.into());
        } else {
            fields.entry(key.into()).or_insert_with(|| default.into());
        }
    }
    fields.insert("manakit_version".into(), env!("CARGO_PKG_VERSION").into());
    if let Some(private) = opts.get("--private-vault") {
        fields.insert(
            "local_private_vault_path".into(),
            path(private)?
                .to_str()
                .ok_or("Non-UTF-8 private path")?
                .into(),
        );
    }
    let private = if fields["privacy_tier"] == "LOCAL_ONLY" {
        let private = match fields.get("local_private_vault_path") {
            Some(value) => repo_bound_path(&root, value)?,
            None => std::path::absolute(&ws.local_private_vault_path).map_err(|e| e.to_string())?,
        };
        fields.insert(
            "local_private_vault_path".into(),
            private.to_str().ok_or("Non-UTF-8 private path")?.into(),
        );
        Some(private)
    } else {
        None
    };
    validate_contract(&fields)?;
    if let Some(private) = private {
        if vault::cloud_path(&root)
            || vault::path_inside_or_equal(&root, &cloud)?
            || vault::path_inside_or_equal(&root, &ws.vault_path)?
        {
            return Err(
                "LOCAL_ONLY repository must not be inside the cloud or configured cloud vault"
                    .into(),
            );
        }
        vault::validate_local_path(&vault::resolved_path(&root)?)
            .map_err(|e| format!("LOCAL_ONLY repository failed local-path check: {e}"))?;
        vault::init(&vault::InitConfig {
            workspace_home: workspace_home.clone(),
            vault: Some(cloud),
            private_vault: Some(private),
            new_private_project: Some(slug.into()),
            code_path: Some(root.clone()),
            ..Default::default()
        })?;
    } else {
        // An empty directory is not a Vault even though the generic checker
        // has no Markdown files to reject there.
        for required in [
            "AGENTS.md",
            "Dashboard.md",
            "10 - 🧠 Global/README.md",
            "20 - 🚀 Projects",
        ] {
            if !cloud.join(required).exists() {
                return Err(format!("Invalid vault: missing {required}"));
            }
        }
        if vault::check(&vault::CheckConfig {
            root: cloud,
            strict: true,
            ..Default::default()
        })? != 0
        {
            return Err("Vault validation failed".into());
        }
    }
    write(
        &root,
        "manakit.toml",
        render_contract(old_text, &fields)?.as_bytes(),
        old.as_deref(),
    )?;
    if !opts.contains_key("--no-context-sync") {
        crate::context::sync_repo_context(&root, workspace_home.as_deref(), 3)?;
    }
    writeln!(out, "Attached {slug}").map_err(|e| e.to_string())?;
    Ok(0)
}

fn hosts(host: &str) -> Result<&'static [&'static str]> {
    match host {
        "codex" => Ok(&["codex"]),
        "agy" => Ok(&["agy"]),
        "all" => Ok(&["codex", "agy"]),
        _ => Err(format!("Invalid host: {host}")),
    }
}
fn destination(rel: &str) -> String {
    let (host, file) = rel.split_once('/').expect("embedded adapter host");
    if host == "agy" {
        if let Some(name) = file.strip_prefix("subagents/") {
            return format!(".agents/agents/{name}");
        }
    }
    let base = if host == "codex" {
        ".codex"
    } else {
        ".agents/plugins/coco-workernel"
    };
    let file = if file == "SKILL.md" {
        "skills/coco-workernel/SKILL.md".into()
    } else if let Some(name) = file.strip_prefix("subagents/") {
        format!("agents/{name}")
    } else {
        file.to_string()
    };
    format!("{base}/{file}")
}
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
fn string_content(value: &str) -> String {
    let encoded = quote(value);
    encoded[1..encoded.len() - 1].to_string()
}
fn install(opts: &BTreeMap<&str, &str>, out: &mut impl Write) -> Result<i32> {
    let root = repo(required(opts, "--target")?)?;
    let selected = hosts(required(opts, "--host")?)?;
    let manakit = opts.get("--manakit-bin").copied().unwrap_or("manakit");
    let mcp = opts
        .get("--workernel-mcp-bin")
        .copied()
        .unwrap_or("workernel-mcp");
    if [manakit, mcp]
        .iter()
        .any(|v| v.trim().is_empty() || v.chars().any(char::is_control))
    {
        return Err("Invalid executable path".into());
    }
    let mut planned = Vec::new();
    for file in templates::load_embedded_adapters() {
        if !selected.contains(&file.rel_path.split('/').next().unwrap()) {
            continue;
        }
        let rel = destination(&file.rel_path);
        let template = String::from_utf8(file.bytes).map_err(|e| e.to_string())?;
        let text = if file.rel_path.ends_with("hooks.json") {
            template.replace("{{MANAKIT_BIN}}", &string_content(&shell_quote(manakit)))
        } else {
            template.replace("{{WORKERNEL_MCP_BIN}}", &string_content(mcp))
        };
        let old = existing(&root.join(&rel))?;
        if old.as_ref().is_some_and(|bytes| bytes != text.as_bytes())
            && !opts.contains_key("--force")
        {
            return Err(format!("Conflicting file: {rel}; use --force to replace"));
        }
        planned.push((rel, text, old));
    }
    for (rel, text, old) in planned {
        write(&root, &rel, text.as_bytes(), old.as_deref())?;
    }
    writeln!(out, "Installed adapters: {}", selected.join(", ")).map_err(|e| e.to_string())?;
    Ok(0)
}

pub fn run(args: &[String], out: &mut impl Write) -> Result<i32> {
    let json = args.first().is_some_and(|s| s == "doctor") && args.iter().any(|s| s == "--json");
    let result = run_inner(args, out);
    match result {
        Err(error) if json => {
            writeln!(out, "{{\"ok\":false,\"error\":{}}}", quote(&error))
                .map_err(|e| e.to_string())?;
            Ok(1)
        }
        result => result,
    }
}
fn run_inner(args: &[String], out: &mut impl Write) -> Result<i32> {
    if args.is_empty() || args.iter().any(|s| matches!(s.as_str(), "--help" | "-h")) {
        if args.first().is_some_and(|s| s == "doctor") && args.iter().any(|s| s == "--json") {
            writeln!(out, "{{\"help\":{}}}", quote(ADAPTER_HELP)).map_err(|e| e.to_string())?;
        } else {
            write!(out, "{ADAPTER_HELP}").map_err(|e| e.to_string())?;
        }
        return Ok(0);
    }
    match args[0].as_str() {
        "install" => install(
            &options(
                &args[1..],
                &["--target", "--host", "--manakit-bin", "--workernel-mcp-bin"],
                &["--force"],
            )?,
            out,
        ),
        "doctor" => doctor(
            &options(
                &args[1..],
                &["--target", "--host", "--workspace-home"],
                &["--json"],
            )?,
            out,
        ),
        other => Err(format!("Unknown adapter command: {other}")),
    }
}

fn executable(command: &str, root: &Path) -> Result<()> {
    let candidates = if Path::new(command).components().count() > 1 {
        vec![root.join(command)]
    } else {
        env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .map(|p| root.join(p).join(command))
            .collect()
    };
    if candidates.iter().any(|p| {
        fs::metadata(p).is_ok_and(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                m.is_file() && m.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                m.is_file()
            }
        })
    }) {
        Ok(())
    } else {
        Err(format!("Executable unavailable: {command}"))
    }
}
// Parse the single shell word emitted by shell_quote, then require exact argv.
// Do not execute commands from configuration during a read-only diagnosis.
fn guard_command(command: &str, host: &str, root: &Path) -> Result<()> {
    let suffix = format!(" hook-guard --host {host}");
    let prefix = command
        .strip_suffix(&suffix)
        .ok_or("Incorrect hook-guard command/host")?;
    let binary = if let Some(inner) = prefix.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        let decoded = inner.replace("'\\''", "'");
        if shell_quote(&decoded) != prefix {
            return Err("Invalid quoted hook executable".into());
        }
        decoded
    } else if !prefix.is_empty()
        && prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c))
    {
        prefix.into()
    } else {
        return Err("Invalid hook executable".into());
    };
    executable(&binary, root)
}
fn json_file(text: &str) -> Result<Json> {
    parse(text.as_bytes()).map_err(|_| "Malformed JSON".into())
}
fn check_plugin_json(text: &str) -> Result<()> {
    let value = json_file(text)?;
    value
        .object()
        .map_err(|_| "Plugin manifest must be an object")?;
    value
        .text("name")
        .map_err(|_| "Missing non-empty plugin name")?;
    match value.get("disabled") {
        None | Some(Json::Bool(false)) => Ok(()),
        Some(Json::Bool(true)) => Err("Plugin is disabled".into()),
        Some(_) => Err("Plugin disabled must be a boolean".into()),
    }
}
fn check_hooks(text: &str, host: &str, root: &Path) -> Result<()> {
    let value = json_file(text)?;
    if host == "codex" {
        return check_hook_events(
            value.get("hooks").ok_or("Missing hooks object")?,
            host,
            root,
        );
    }
    let named = value
        .object()
        .map_err(|_| "AGY hooks must be a named object")?;
    if named.contains_key("hooks") {
        return Err("AGY hooks must not contain a bare top-level hooks key".into());
    }
    if named.is_empty() {
        return Err("Missing named AGY hook entry".into());
    }
    for (name, hooks) in named {
        if name.trim().is_empty() {
            return Err("Empty AGY hook name".into());
        }
        check_hook_events(hooks, host, root).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}
fn check_hook_events(hooks: &Json, host: &str, root: &Path) -> Result<()> {
    hooks.object().map_err(|_| "Hook entry must be an object")?;
    if host == "agy" && !matches!(hooks.get("enabled"), None | Some(Json::Bool(true))) {
        return Err("AGY hook enabled must be true when present".into());
    }
    let events: &[&str] = if host == "codex" {
        &["PreToolUse", "SubagentStart", "SubagentStop"]
    } else {
        &["PreToolUse", "PostToolUse", "SessionStart", "Stop"]
    };
    for event in events {
        let entries = hooks
            .get(event)
            .ok_or_else(|| format!("Missing {event}"))?
            .array()
            .map_err(|_| format!("{event} must be an array"))?;
        let mut wired = false;
        for entry in entries {
            let handlers = if host == "agy" && matches!(*event, "SessionStart" | "Stop") {
                if entry.get("matcher").is_some() || entry.get("hooks").is_some() {
                    return Err(format!(
                        "{event} requires flat command handlers without matcher/hooks"
                    ));
                }
                if entry.text("type").ok() != Some("command") {
                    return Err(format!("{event} requires command handlers"));
                }
                std::slice::from_ref(entry)
            } else {
                if entry.text("matcher").ok() != Some("*") {
                    if host == "agy" {
                        return Err(format!("{event} requires grouped matcher: *"));
                    }
                    continue;
                }
                entry
                    .get("hooks")
                    .ok_or_else(|| format!("{event}: missing command hooks"))?
                    .array()
                    .map_err(|_| format!("{event}: hooks must be an array"))?
            };
            let mut entry_wired = false;
            for hook in handlers {
                if hook.text("type").ok() == Some("command") {
                    guard_command(hook.text("command").map_err(str::to_string)?, host, root)
                        .map_err(|e| format!("{event}: {e}"))?;
                    entry_wired = true;
                }
            }
            if host == "agy" && !entry_wired {
                return Err(format!("{event} entry is not wired to hook-guard"));
            }
            wired |= entry_wired;
        }
        if !wired {
            return Err(format!("{event} is not wired to hook-guard"));
        }
    }
    Ok(())
}
fn check_mcp_json(text: &str, root: &Path) -> Result<()> {
    let value = json_file(text)?;
    let server = value
        .get("mcpServers")
        .and_then(|v| v.get("workernel"))
        .ok_or("Missing workernel MCP server")?;
    executable(server.text("command").map_err(str::to_string)?, root)?;
    if let Some(args) = server.get("args") {
        for arg in args.array().map_err(str::to_string)? {
            arg.string().map_err(str::to_string)?;
        }
    }
    Ok(())
}
fn check_mcp_toml(text: &str, root: &Path) -> Result<()> {
    let mut command = None;
    for entry in toml::read(text)? {
        if entry.table != ["mcp_servers", "workernel"] {
            continue;
        }
        match entry.key.as_str() {
            "command" => {
                command = Some(
                    contract_string(&entry.raw)
                        .filter(|s| !s.is_empty())
                        .ok_or("Invalid MCP command")?,
                )
            }
            "args" => {
                toml::string_array(&entry.raw)?;
            }
            _ => {}
        }
    }
    executable(&command.ok_or("Missing MCP command")?, root)
}

fn doctor(opts: &BTreeMap<&str, &str>, out: &mut impl Write) -> Result<i32> {
    let root = repo(required(opts, "--target")?)?;
    let selected = hosts(opts.get("--host").copied().unwrap_or("all"))?;
    let mut checks = Vec::new();
    let workspace_home = opts
        .get("--workspace-home")
        .map(|value| path(value))
        .transpose()?;
    let binding_result = crate::context::active_vault(&root, workspace_home.as_deref());
    let knowledge_context = match &binding_result {
        Ok(binding) => {
            let vault_agents = existing(&binding.root.join("AGENTS.md"))
                .ok()
                .flatten()
                .is_some();
            let project_dir = binding.root.join("20 - 🚀 Projects").join(&binding.slug);
            let project_present = safe_path(&project_dir).is_ok() && project_dir.is_dir();
            let mirror_synced = existing(&root.join(".coco-context/INDEX.md"))
                .ok()
                .flatten()
                .is_some();
            Some((
                binding.root.display().to_string(),
                if binding.private {
                    "LOCAL_ONLY"
                } else {
                    "cloud-ok"
                },
                vault_agents,
                project_present,
                mirror_synced,
            ))
        }
        Err(_) => None,
    };
    let contract = binding_result.and_then(|binding| {
        existing(&binding.root.join("AGENTS.md"))?.ok_or("Active vault missing AGENTS.md")?;
        if binding.private {
            let project = binding.root.join("20 - 🚀 Projects").join(&binding.slug);
            safe_path(&project)?;
            if !project.is_dir() {
                return Err("Private vault project directory does not exist".into());
            }
        }
        Ok(())
    });
    checks.push(("manakit.toml".to_string(), contract));
    for file in templates::load_embedded_adapters() {
        let host = file.rel_path.split('/').next().unwrap();
        if !selected.contains(&host) {
            continue;
        }
        let rel = destination(&file.rel_path);
        let result = (|| {
            let bytes = existing(&root.join(&rel))?.ok_or("Missing file")?;
            let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
            if text.trim().is_empty() {
                return Err("Empty file".into());
            }
            if rel.ends_with("plugin.json") {
                check_plugin_json(text)
            } else if rel.ends_with("hooks.json") {
                check_hooks(text, host, &root)
            } else if rel.ends_with("mcp_config.json") {
                check_mcp_json(text, &root)
            } else if rel.ends_with(".toml") {
                check_mcp_toml(text, &root)
            } else if !text.contains("workernel_managed") {
                Err("Missing workernel_managed isolation policy".into())
            } else {
                Ok(())
            }
        })();
        checks.push((rel, result));
    }
    let ok = checks.iter().all(|(_, result)| result.is_ok());
    if opts.contains_key("--json") {
        let hosts = selected
            .iter()
            .map(|host| {
                format!(
                    "{}:{{\"native_tamed_admitted\":false,\"track_a_mode\":\"workernel_managed\"}}",
                    quote(host)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let items = checks
            .iter()
            .map(|(file, result)| {
                format!(
                    "{{\"path\":{},\"ok\":{},\"status\":{},\"message\":{}}}",
                    quote(file),
                    result.is_ok(),
                    quote(if result.is_ok() { "ok" } else { "error" }),
                    quote(result.as_ref().err().map(String::as_str).unwrap_or("ok"))
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let kc = match &knowledge_context {
            Some((vault_root, tier, vault_agents, project_present, mirror_synced)) => format!(
                ",{{\"vault_root\":{},\"privacy_tier\":{},\"vault_agents_present\":{vault_agents},\"project_dir_present\":{project_present},\"coco_context_synced\":{mirror_synced}}}",
                quote(vault_root),
                quote(tier)
            ),
            None => ",null".to_string(),
        };
        writeln!(
            out,
            "{{\"ok\":{ok},\"hosts\":{{{hosts}}},\"knowledge_context\":{},\"checks\":[{items}]}}",
            &kc[1..]
        )
        .map_err(|e| e.to_string())?;
    } else {
        for (file, result) in checks {
            writeln!(
                out,
                "{} {file}: {}",
                if result.is_ok() { "PASS" } else { "FAIL" },
                result.err().unwrap_or_else(|| "ok".into())
            )
            .map_err(|e| e.to_string())?;
        }
        for host in selected {
            writeln!(
                out,
                "{host}: native_tamed_admitted=false, track_a_mode=workernel_managed"
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(if ok { 0 } else { 1 })
}
