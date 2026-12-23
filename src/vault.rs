use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::fs::File;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::os::fd::AsRawFd;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::sync::Mutex;

#[cfg(any(target_os = "macos", target_os = "linux"))]
static CWD_LOCK: Mutex<()> = Mutex::new(());
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x0100;
#[cfg(target_os = "macos")]
const O_DIRECTORY: i32 = 0x100000;
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    )
))]
const O_NOFOLLOW: i32 = 0o100000;
#[cfg(all(
    target_os = "linux",
    any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    )
))]
const O_DIRECTORY: i32 = 0o040000;
#[cfg(all(
    target_os = "linux",
    not(any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    ))
))]
const O_NOFOLLOW: i32 = 0o400000;
#[cfg(all(
    target_os = "linux",
    not(any(
        target_arch = "aarch64",
        target_arch = "arm",
        target_arch = "powerpc",
        target_arch = "powerpc64"
    ))
))]
const O_DIRECTORY: i32 = 0o200000;

#[cfg(any(target_os = "macos", target_os = "linux"))]
extern "C" {
    fn fchdir(fd: std::os::raw::c_int) -> std::os::raw::c_int;
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
struct CwdGuard(File);

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl Drop for CwdGuard {
    fn drop(&mut self) {
        // The descriptor remains open for the entire guard lifetime.
        if unsafe { fchdir(self.0.as_raw_fd()) } != 0 {
            // Continuing with an unexpected process cwd could redirect later writes.
            std::process::abort();
        }
    }
}

const SYNC_MARKERS: &[&str] = &[
    ".dropbox",
    ".dropbox.attr",
    ".owncloudsync.log",
    ".nextcloudsync.log",
    ".synologydrive",
    ".gdrive",
];

use crate::templates::load_embedded_vault_files;

const PROJECTS: &str = "20 - 🚀 Projects";
const PROJECT_TEMPLATE: &str = "20 - 🚀 Projects/_template/";
const PRIVATE_AGENTS: &str = concat!(
    include_str!("../vault-template/AGENTS.md.tmpl"),
    "\n## 本机隐私库（LOCAL_ONLY）\n\n\
本库位于 `<workspace_home>/Vault`（默认 `~/Documents/CoCo/Vault`），或显式配置的 `local_private_vault_path`。\n\
本库拥有独立的 `00 - 📪 Inbox/proposals/`、`10 - 🧠 Global/` 和 `20 - 🚀 Projects/<slug>/`，仅保存本机私有项目及跨项目私人记忆。\n\
严禁向 Cloud Vault 或任何云同步目录写入、复制、投影或同步本库内容。\n"
);

#[derive(Debug, Default)]
pub struct InitConfig {
    pub workspace_home: Option<PathBuf>,
    pub vault: Option<PathBuf>,
    pub private_vault: Option<PathBuf>,
    pub new_project: Option<String>,
    pub new_private_project: Option<String>,
    pub code_path: Option<PathBuf>,
    pub force: bool,
}

#[derive(Debug, Default)]
pub struct CheckConfig {
    pub root: PathBuf,
    pub excludes: Vec<String>,
    pub strict: bool,
    pub check_orphans: bool,
    pub repo: Option<PathBuf>,
    pub allow_local_only: bool,
    pub verify_approvals: bool,
    pub pubkey: Option<PathBuf>,
}

#[path = "vault_check.rs"]
mod validation;

pub fn check(config: &CheckConfig) -> Result<i32, String> {
    validation::check(config)
}

fn home() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is required for default vault/code paths".to_string())
}

#[derive(Debug)]
pub(crate) struct WorkspacePaths {
    #[expect(
        dead_code,
        reason = "Shared workspace model; currently only derived paths are consumed"
    )]
    pub workspace_home: PathBuf,
    pub vault_path: PathBuf,
    pub local_private_vault_path: PathBuf,
    pub codesktop_dir: PathBuf,
    #[expect(
        dead_code,
        reason = "Reserved workspace path; ManaKit must never create Cleanroom"
    )]
    pub cleanroom_dir: PathBuf,
}

pub(crate) fn expand_tilde(path: &Path) -> Result<PathBuf, String> {
    if let Ok(rest) = path.strip_prefix("~") {
        Ok(home()?.join(rest))
    } else {
        Ok(path.to_path_buf())
    }
}

fn expand_abs(path: &Path) -> Result<PathBuf, String> {
    let expanded = expand_tilde(path)?;
    std::path::absolute(expanded).map_err(|e| e.to_string())
}

// Configuration resolution is read-only; consumers create only their requested target.
pub(crate) fn resolve_workspace_paths(
    workspace_home_override: Option<&Path>,
) -> Result<WorkspacePaths, String> {
    let config_dir = match env::var_os("COCO_HOME").filter(|value| !value.is_empty()) {
        Some(value) => {
            if value.to_string_lossy().trim().is_empty() {
                return Err("COCO_HOME must not be whitespace-only".into());
            }
            expand_abs(Path::new(&value))?
        }
        None => home()?.join(".agents/.coco"),
    };
    let config_path = config_dir.join("config.json");
    let cfg = match fs::read(&config_path) {
        Ok(bytes) => validation::workspace_config(&bytes)
            .map_err(|e| format!("Invalid {}: {e}", config_path.display()))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(format!("Cannot read {}: {e}", config_path.display())),
    };
    let stored_ws = match cfg.workspace_home {
        Some(path) => expand_abs(Path::new(&path))?,
        None => std::path::absolute(home()?.join("Documents/CoCo")).map_err(|e| e.to_string())?,
    };
    let env_ws = match env::var_os("COCO_WORKSPACE_HOME").filter(|value| !value.is_empty()) {
        Some(value) => {
            if value.to_string_lossy().trim().is_empty() {
                return Err("COCO_WORKSPACE_HOME must not be whitespace-only".into());
            }
            Some(PathBuf::from(value))
        }
        None => None,
    };
    let effective_ws = match workspace_home_override.or(env_ws.as_deref()) {
        Some(path) => expand_abs(path)?,
        None => stored_ws.clone(),
    };
    let ws_overridden = effective_ws != stored_ws;
    let derived = |value: Option<String>, leaf: &str| -> Result<PathBuf, String> {
        if let Some(value) = value {
            let path = expand_abs(Path::new(&value))?;
            if !ws_overridden || path != stored_ws.join(leaf) {
                return Ok(path);
            }
        }
        Ok(effective_ws.join(leaf))
    };
    Ok(WorkspacePaths {
        vault_path: derived(cfg.vault_path, "Cloud")?,
        local_private_vault_path: derived(cfg.local_private_vault_path, "Vault")?,
        codesktop_dir: derived(cfg.codesktop_dir, "Codesktop")?,
        cleanroom_dir: derived(cfg.cleanroom_dir, "Cleanroom")?,
        workspace_home: effective_ws,
    })
}

pub(crate) fn normalize_no_parent_creation(requested: &Path) -> Result<PathBuf, String> {
    let absolute = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        env::current_dir()
            .map_err(|e| e.to_string())?
            .join(requested)
    };
    let mut current = PathBuf::new();
    let count = absolute.components().count();
    for (idx, part) in absolute.components().enumerate() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                match fs::symlink_metadata(&current) {
                    Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
                    _ => {
                        return Err(format!(
                            "Cannot traverse '..' through non-directory or missing path: {}",
                            current.display()
                        ))
                    }
                }
                current.pop();
            }
            other => {
                current.push(other.as_os_str());
                match fs::symlink_metadata(&current) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        #[cfg(target_os = "macos")]
                        {
                            if ["/tmp", "/var", "/etc"]
                                .iter()
                                .any(|p| current == Path::new(p))
                                && meta.uid() == 0
                            {
                                let resolved =
                                    fs::canonicalize(&current).map_err(|e| e.to_string())?;
                                if resolved
                                    == Path::new("/private")
                                        .join(current.strip_prefix("/").unwrap())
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
        }
    }
    Ok(current)
}

pub(crate) fn path_inside_or_equal(candidate: &Path, root: &Path) -> Result<bool, String> {
    let candidate = resolved_path(candidate)?;
    let root = resolved_path(root)?;
    #[cfg(target_os = "macos")]
    let (candidate, root) = (
        PathBuf::from(candidate.to_string_lossy().to_lowercase()),
        PathBuf::from(root.to_string_lossy().to_lowercase()),
    );
    Ok(candidate.starts_with(&root))
}

// Resolve existing ancestors (including symlinks) before appending missing components.
pub(crate) fn resolved_path(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir().map_err(|e| e.to_string())?.join(path)
    };
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        // A file (or a symlink to one) cannot be traversed, even by `..`.
        match fs::metadata(&resolved) {
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("Not a directory: {}", resolved.display()));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot inspect {}: {e}", resolved.display())),
        }
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => {
                resolved.push(other.as_os_str());
                match fs::symlink_metadata(&resolved) {
                    Ok(_) => {
                        resolved = fs::canonicalize(&resolved)
                            .map_err(|e| format!("Cannot resolve {}: {e}", resolved.display()))?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(format!("Cannot inspect {}: {e}", resolved.display())),
                }
            }
        }
    }
    Ok(resolved)
}

pub(crate) fn cloud_path(path: &Path) -> bool {
    path.components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        matches!(
            part.as_str(),
            "google drive"
                | "cloudstorage"
                | "mobile documents"
                | "icloud drive"
                | "onedrive"
                | "dropbox"
                | "box"
                | "nextcloud"
                | "owncloud"
                | "synologydrive"
                | "nutstore"
        ) || [
            "google drive",
            "googledrive-",
            "onedrive-",
            "dropbox-",
            "box-",
        ]
        .iter()
        .any(|prefix| part.starts_with(prefix))
            || part.contains("com~apple~clouddocs")
    })
}

fn check_dir_sync_markers(dir: &Path) -> Result<(), String> {
    for marker in SYNC_MARKERS {
        match fs::symlink_metadata(dir.join(marker)) {
            Ok(_) => {
                return Err(format!(
                    "--private-vault is inside a sync-client directory: {}",
                    dir.display()
                ))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot inspect {}: {e}", dir.display())),
        }
    }
    Ok(())
}

pub(crate) fn validate_local_path(resolved: &Path) -> Result<(), String> {
    let home = resolved_path(&home()?)?;
    let mut existing = None;
    for ancestor in resolved.ancestors() {
        match fs::metadata(ancestor) {
            Ok(_) => {
                existing.get_or_insert(ancestor);
                check_dir_sync_markers(ancestor)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot inspect {}: {e}", ancestor.display())),
        }
        if ancestor == home {
            break;
        }
    }
    validate_local_mount(existing.ok_or("No existing private vault ancestor")?)
}

#[cfg(target_os = "macos")]
fn validate_local_mount(path: &Path) -> Result<(), String> {
    let output = std::process::Command::new("/sbin/mount")
        .output()
        .map_err(|e| format!("Cannot inspect mounts: {e}"))?;
    if !output.status.success() {
        return Err("Cannot inspect mounts".into());
    }
    let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let mount = text
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(" on ")?;
            let (point, options) = rest.rsplit_once(" (")?;
            let options = options.strip_suffix(')')?;
            path.starts_with(Path::new(point))
                .then_some((point, options))
        })
        .max_by_key(|(point, _)| point.len());
    let (_, options) = mount.ok_or("Cannot identify private vault mount")?;
    let fstype = options.split(',').next().unwrap_or("").trim();
    if !options.split(',').any(|option| option.trim() == "local")
        || [
            "nfs", "smbfs", "afpfs", "webdav", "ftp", "fskit", "macfuse", "osxfuse", "rclone",
            "drivefs",
        ]
        .contains(&fstype)
    {
        return Err("--private-vault must be on a local filesystem".into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn validate_local_mount(path: &Path) -> Result<(), String> {
    let text =
        fs::read_to_string("/proc/mounts").map_err(|e| format!("Cannot inspect mounts: {e}"))?;
    let mount = text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            fields.next()?;
            let point = fields.next()?.replace("\\040", " ");
            let fstype = fields.next()?;
            path.starts_with(Path::new(&point))
                .then_some((point, fstype))
        })
        .max_by_key(|(point, _)| point.len());
    let (_, fstype) = mount.ok_or("Cannot identify private vault mount")?;
    if [
        "nfs", "nfs4", "cifs", "smb", "smbfs", "smb3", "webdav", "davfs", "afpfs", "sshfs",
        "rclone",
    ]
    .contains(&fstype)
        || fstype.starts_with("fuse")
    {
        return Err("--private-vault must be on a local filesystem".into());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn validate_local_mount(_path: &Path) -> Result<(), String> {
    Err("Private vault mount validation is unsupported on this platform".into())
}

pub(crate) fn validate_slug(slug: &str) -> Result<(), String> {
    if slug.is_empty()
        || slug.starts_with('.')
        || matches!(
            slug,
            "." | ".." | "_template" | "_workernel" | "node_modules" | "target" | "__pycache__"
        )
        || slug.starts_with('-')
        || slug.contains([
            '/', '\\', '#', ':', '\'', '"', '[', ']', '{', '}', '|', '>', '*', '?', '&', '!', '%',
            '@', '`',
        ])
        || slug.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(format!("Invalid project slug: {slug:?}"));
    }
    Ok(())
}

pub(crate) fn validate_private_vault(
    main_vault: &Path,
    requested: &Path,
    configured_cloud_vault: Option<&Path>,
) -> Result<PathBuf, String> {
    let resolved = resolved_path(requested)?;
    let normalized = normalize_no_parent_creation(requested)?;
    for cloud in std::iter::once(main_vault).chain(configured_cloud_vault) {
        if path_inside_or_equal(&resolved, cloud)? || path_inside_or_equal(cloud, &resolved)? {
            return Err(
                "--private-vault must be separate from --vault and configured cloud vault".into(),
            );
        }
    }
    if cloud_path(&normalized) || cloud_path(&resolved) {
        return Err("--private-vault must not be in a cloud-sync path".to_string());
    }
    validate_local_path(&resolved)?;
    Ok(normalized)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn repo_bound_vault_from_cwd() -> Result<Option<PathBuf>, String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let home_dir = home().ok().and_then(|h| fs::canonicalize(h).ok());
    let mut cur = Some(cwd.as_path());
    while let Some(dir) = cur {
        if let Some(ref home_root) = home_dir {
            if fs::canonicalize(dir).ok().as_ref() == Some(home_root) {
                break;
            }
        }
        let manifest = dir.join("manakit.toml");
        if let Ok(meta) = fs::symlink_metadata(&manifest) {
            if meta.is_file() && !meta.file_type().is_symlink() {
                return crate::adapter::bound_vault_path(dir);
            }
            break;
        }
        if dir.join(".git").exists() {
            break;
        }
        cur = dir.parent();
    }
    Ok(None)
}

pub fn init(config: &InitConfig) -> Result<(), String> {
    // Serialize all init path resolution as well as temporary cwd changes.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let _lock = CWD_LOCK.lock().map_err(|e| e.to_string())?;
    if config.new_project.is_some() && config.new_private_project.is_some() {
        return Err("--new-project and --new-private-project are mutually exclusive".to_string());
    }
    let slug = config
        .new_private_project
        .as_ref()
        .or(config.new_project.as_ref());
    if let Some(slug) = slug {
        validate_slug(slug)?;
    }
    let ws = resolve_workspace_paths(config.workspace_home.as_deref())?;
    let repo_bound = if config.vault.is_none() {
        repo_bound_vault_from_cwd()?
    } else {
        None
    };
    let main_vault = config
        .vault
        .as_deref()
        .or(repo_bound.as_deref())
        .unwrap_or(&ws.vault_path);
    let private = config.new_private_project.is_some();
    let root = if private {
        let requested = match &config.private_vault {
            Some(path) => path.clone(),
            None => ws.local_private_vault_path.clone(),
        };
        validate_private_vault(main_vault, &requested, Some(&ws.vault_path))?
    } else {
        let root = normalize_no_parent_creation(main_vault)?;
        for private in std::iter::once(ws.local_private_vault_path.as_path())
            .chain(config.private_vault.as_deref())
        {
            if path_inside_or_equal(&root, private)? || path_inside_or_equal(private, &root)? {
                return Err("Cloud vault must be separate from the local private vault".into());
            }
        }
        root
    };
    let code_path = match slug {
        Some(slug) => {
            let candidate = match &config.code_path {
                Some(path) => path.clone(),
                None => ws.codesktop_dir.join(slug),
            };
            if candidate.to_string_lossy().chars().any(char::is_control) {
                return Err("Code path must not contain control characters".into());
            }
            Some(candidate)
        }
        None => None,
    };
    let timestamp = current_timestamp()?;
    let files = load_embedded_vault_files();
    for file in &files {
        let private_template;
        let bytes = if private && file.rel_path == "AGENTS.md" {
            PRIVATE_AGENTS.as_bytes()
        } else if private && file.rel_path.starts_with(PROJECT_TEMPLATE) {
            private_template = std::str::from_utf8(&file.bytes)
                .map_err(|e| format!("Invalid template {}: {e}", file.rel_path))?
                .replace("cloud-ok", "LOCAL_ONLY");
            private_template.as_bytes()
        } else {
            &file.bytes
        };
        write_file(&root, &file.rel_path, bytes, config.force, private)?;
    }
    if let (Some(slug), Some(code_path)) = (slug, code_path) {
        let project = root.join(PROJECTS).join(slug);
        for dir in ["pitfalls", "adr", "handoffs/archive", "inbox"] {
            create_dir(&root, &project.join(dir), private)?;
        }
        for file in &files {
            let Some(rel) = file.rel_path.strip_prefix(PROJECT_TEMPLATE) else {
                continue;
            };
            let text = std::str::from_utf8(&file.bytes)
                .map_err(|e| format!("Invalid template {}: {e}", file.rel_path))?;
            let template = if private {
                text.replace("cloud-ok", "LOCAL_ONLY")
            } else {
                text.to_string()
            };
            let code_path_str = code_path.to_string_lossy();
            let yaml_path = code_path_str.replace('\\', "\\\\").replace('"', "\\\"");
            let rendered = template
                .replace("project: \"{{PROJECT_NAME}}\"", "project: {{PROJECT_NAME}}")
                .replace("2026-12-21T23:45:00", &timestamp)
                .replace("{{PROJECT_NAME}}", slug)
                .split_inclusive('\n')
                .map(|line| {
                    if line.starts_with("code_path: ") {
                        line.replace("{{CODE_PATH}}", &yaml_path)
                    } else if line.starts_with("cd {{CODE_PATH}}") {
                        line.replace("{{CODE_PATH}}", &shell_quote(&code_path_str))
                    } else {
                        line.replace("{{CODE_PATH}}", &code_path_str)
                    }
                })
                .collect::<String>();
            let target = format!("{PROJECTS}/{slug}/{rel}");
            write_file(&root, &target, rendered.as_bytes(), config.force, private)?;
        }
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn enter_dir(file: &File) -> Result<(), String> {
    // fchdir borrows a live directory descriptor and does not retain it.
    if unsafe { fchdir(file.as_raw_fd()) } == 0 {
        Ok(())
    } else {
        Err(format!(
            "Cannot enter directory: {}",
            io::Error::last_os_error()
        ))
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn open_dir(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_DIRECTORY)
        .open(path)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn enter_component(component: &Path) -> Result<(), String> {
    let directory = match open_dir(component) {
        Ok(directory) => directory,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            match fs::create_dir(component) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("Cannot create {}: {e}", component.display())),
            }
            open_dir(component)
                .map_err(|e| format!("Cannot open directory {}: {e}", component.display()))?
        }
        Err(e) => {
            return Err(format!(
                "Cannot open directory {}: {e}",
                component.display()
            ))
        }
    };
    enter_dir(&directory)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn enter_root(root: &Path, allow_system_aliases: bool) -> Result<(), String> {
    if !root.is_absolute() {
        return Err("Vault root must be absolute".into());
    }
    enter_dir(&open_dir(Path::new("/")).map_err(|e| e.to_string())?)?;
    let mut current = PathBuf::from("/");
    for component in root.components() {
        if component == Component::RootDir {
            continue;
        }
        if matches!(component, Component::ParentDir | Component::CurDir) {
            return Err("Vault root must be normalized without '.' or '..'".into());
        }
        let seg = Path::new(component.as_os_str());
        current.push(seg);
        if allow_system_aliases
            && ["/var", "/tmp", "/etc", "/private/var", "/private/tmp"]
                .iter()
                .any(|alias| current == Path::new(alias))
        {
            match fs::symlink_metadata(seg) {
                Ok(meta) if meta.file_type().is_symlink() && meta.uid() == 0 => {
                    let target = fs::canonicalize(seg).map_err(|e| e.to_string())?;
                    // Rewalk the canonical system target with the same no-follow rule.
                    enter_root(&target, false)?;
                    continue;
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot inspect {}: {e}", current.display())),
            }
        }
        enter_component(seg)?;
    }
    Ok(())
}

// Caller holds CWD_LOCK. The guard restores cwd before that lock is released.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn with_parent<T>(
    root: &Path,
    parent: &Path,
    require_local_boundary: bool,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let relative = parent.strip_prefix(root).map_err(|e| e.to_string())?;
    if relative
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("Vault target must stay inside its root".into());
    }
    let _cwd = CwdGuard(File::open(".").map_err(|e| e.to_string())?);
    enter_root(root, true)?;
    let root_dev = if require_local_boundary {
        check_dir_sync_markers(Path::new("."))?;
        Some(fs::metadata(".").map_err(|e| e.to_string())?.dev())
    } else {
        None
    };
    for component in relative.components() {
        enter_component(Path::new(component.as_os_str()))?;
        if let Some(expected_dev) = root_dev {
            let current_dev = fs::metadata(".").map_err(|e| e.to_string())?.dev();
            if current_dev != expected_dev {
                return Err(
                    "--private-vault descendant crosses a filesystem mount boundary".into(),
                );
            }
            check_dir_sync_markers(Path::new("."))?;
        }
    }
    action()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn create_dir(root: &Path, path: &Path, require_local_boundary: bool) -> Result<(), String> {
    with_parent(root, path, require_local_boundary, || Ok(()))
}

// Non-macOS/Linux fallback; macOS & Linux writes use pinned directories below.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn create_dir(root: &Path, path: &Path, require_local_boundary: bool) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| format!("Cannot create {}: {e}", root.display()))?;
    let mut current = root.to_path_buf();
    for component in path
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .components()
    {
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => return Err(format!("Not a regular directory: {}", current.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&current)
                    .map_err(|e| format!("Cannot create {}: {e}", current.display()))?;
            }
            Err(e) => return Err(format!("Cannot inspect {}: {e}", current.display())),
        }
        if require_local_boundary {
            check_dir_sync_markers(&current)?;
        }
    }
    Ok(())
}

fn write_file(
    root: &Path,
    rel: &str,
    bytes: &[u8],
    force: bool,
    require_local_boundary: bool,
) -> Result<(), String> {
    let path = root.join(rel);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let leaf = path
            .file_name()
            .ok_or("Template file must have a filename")?;
        with_parent(
            root,
            path.parent().ok_or("Template file must have a parent")?,
            require_local_boundary,
            || {
                if leaf == ".gitkeep" {
                    return Ok(());
                }
                if force {
                    match fs::symlink_metadata(leaf) {
                        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
                            return Err(format!("Not a regular file: {}", path.display()));
                        }
                        Ok(_) => {
                            // Unlink the entry, never truncate a possibly shared inode.
                            fs::remove_file(leaf)
                                .map_err(|e| format!("Cannot replace {}: {e}", path.display()))?;
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                        Err(e) => return Err(format!("Cannot inspect {}: {e}", path.display())),
                    }
                }
                let result = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .custom_flags(O_NOFOLLOW)
                    .open(leaf);
                let mut file = match result {
                    Ok(file) => file,
                    Err(e) if !force && e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
                    Err(e) => return Err(format!("Cannot write {}: {e}", path.display())),
                };
                file.write_all(bytes)
                    .map_err(|e| format!("Cannot write {}: {e}", path.display()))
            },
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        create_dir(
            root,
            path.parent().expect("template file has parent"),
            require_local_boundary,
        )?;
        if path.file_name().is_some_and(|name| name == ".gitkeep") {
            return Ok(());
        }
        if force {
            match fs::symlink_metadata(&path) {
                Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
                    return Err(format!("Not a regular file: {}", path.display()));
                }
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("Cannot inspect {}: {e}", path.display())),
            }
        }
        let result = OpenOptions::new()
            .write(true)
            .create(force)
            .truncate(force)
            .create_new(!force)
            .open(&path);
        let mut file = match result {
            Ok(file) => file,
            Err(e) if !force && e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
            Err(e) => return Err(format!("Cannot write {}: {e}", path.display())),
        };
        file.write_all(bytes)
            .map_err(|e| format!("Cannot write {}: {e}", path.display()))
    }
}

fn current_timestamp() -> Result<String, String> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| format!("System clock precedes Unix epoch: {e}"))?
        .as_secs();
    Ok(timestamp_from_seconds(seconds))
}

// Gregorian UTC calendar conversion; std has no local timezone API.
fn timestamp_from_seconds(seconds: u64) -> String {
    let mut days = seconds / 86400;
    let mut year = 1970_u64;
    let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    loop {
        let year_days = if leap(year) { 366 } else { 365 };
        if days < year_days {
            break;
        }
        days -= year_days;
        year += 1;
    }
    let months = [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut month = 1;
    for length in months {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    format!(
        "{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}",
        days + 1,
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

// Reuse the pinned, no-follow directory walk for repository adapter writes.
pub(crate) fn with_repo_parent<T>(
    root: &Path,
    parent: &Path,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let _lock = CWD_LOCK.lock().map_err(|e| e.to_string())?;
        with_parent(root, parent, false, action)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (root, parent, action);
        Err("Safe adapter writes require macOS or Linux".into())
    }
}

// Read an optional regular single-link UTF-8 file by walking every directory
// component and opening the leaf with O_NOFOLLOW (zero path-swap TOCTOU).
pub(crate) fn read_file_nofollow(root: &Path, relative: &Path) -> Result<Option<String>, String> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::io::Read;
        let _lock = CWD_LOCK.lock().map_err(|e| e.to_string())?;
        let parts: Vec<&std::ffi::OsStr> = relative
            .components()
            .map(|c| match c {
                Component::Normal(name) => Ok(name),
                _ => Err("Relative read path must contain only normal components".to_string()),
            })
            .collect::<Result<_, _>>()?;
        let Some((leaf, parents)) = parts.split_last() else {
            return Ok(None);
        };
        let _cwd = CwdGuard(File::open(".").map_err(|e| e.to_string())?);
        enter_root(root, true)?;
        for part in parents {
            let dir = match open_dir(Path::new(part)) {
                Ok(dir) => dir,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                    ) || e.raw_os_error() == Some(libc_eloop()) =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(e.to_string()),
            };
            enter_dir(&dir)?;
        }
        let mut file = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW)
            .open(Path::new(leaf))
        {
            Ok(file) => file,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) || e.raw_os_error() == Some(libc_eloop()) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e.to_string()),
        };
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Ok(None);
        }
        let mut buf = Vec::new();
        file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        String::from_utf8(buf).map(Some).map_err(|e| e.to_string())
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (root, relative);
        Err("Safe no-follow reads require macOS or Linux".into())
    }
}

#[cfg(target_os = "macos")]
const fn libc_eloop() -> i32 {
    62
}
#[cfg(target_os = "linux")]
const fn libc_eloop() -> i32 {
    40
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_calendar_boundaries() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00"),
            (951782400, "2000-02-29T00:00:00"),
            (4107542400, "2100-03-01T00:00:00"),
        ] {
            assert_eq!(timestamp_from_seconds(seconds), expected);
        }
    }
}
