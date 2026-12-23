//! Bounded, repository-local snapshots of the attached knowledge vault.
use std::collections::{BTreeSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{adapter, vault};

type Result<T> = std::result::Result<T, String>;
const GLOBAL: &str = "10 - 🧠 Global";
const MIRROR: &str = ".coco-context";
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) struct ActiveVault {
    pub root: PathBuf,
    pub slug: String,
    pub private: bool,
}

pub(crate) fn active_vault(repo: &Path, workspace_home: Option<&Path>) -> Result<ActiveVault> {
    let bytes = adapter::existing(&repo.join("manakit.toml"))?.ok_or("Missing manakit.toml")?;
    let fields = adapter::contract_fields(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
    adapter::validate_contract(&fields)?;
    let cloud = adapter::repo_bound_path(repo, &fields["vault_path"])?;
    let private = fields["privacy_tier"] == "LOCAL_ONLY";
    let root = if private {
        let ws = vault::resolve_workspace_paths(workspace_home)?;
        let local = adapter::repo_bound_path(repo, &fields["local_private_vault_path"])?;
        vault::validate_private_vault(&cloud, &local, Some(&ws.vault_path))?;
        let resolved_repo = vault::resolved_path(repo)?;
        if vault::cloud_path(repo)
            || vault::cloud_path(&resolved_repo)
            || vault::path_inside_or_equal(repo, &cloud)?
            || vault::path_inside_or_equal(repo, &ws.vault_path)?
        {
            return Err(
                "LOCAL_ONLY repository must not be inside a cloud-sync path or cloud vault".into(),
            );
        }
        vault::validate_local_path(&resolved_repo)
            .map_err(|e| format!("LOCAL_ONLY repository failed local-path check: {e}"))?;
        local
    } else {
        cloud
    };
    adapter::safe_path(&root)?;
    match fs::symlink_metadata(&root) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("Not a directory: {}", root.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(if private {
                "Private vault directory does not exist".into()
            } else {
                "Vault directory does not exist".into()
            });
        }
        Err(e) => return Err(format!("Cannot inspect {}: {e}", root.display())),
    }
    Ok(ActiveVault {
        root,
        slug: fields["project_slug"].clone(),
        private,
    })
}

pub fn run(args: &[String], out: &mut impl Write) -> Result<i32> {
    if args.is_empty() || args.iter().any(|s| matches!(s.as_str(), "--help" | "-h")) {
        writeln!(out, "manakit context sync --repo <path> [--workspace-home <path>] [--max-hops <N>]\nDefault max_hops: 3. Refreshes .coco-context/ from the active vault only.")
            .map_err(|e| e.to_string())?;
        return Ok(0);
    }
    if args[0] != "sync" {
        return Err(format!("Unknown context command: {}", args[0]));
    }
    let opts = adapter::options(
        &args[1..],
        &["--repo", "--workspace-home", "--max-hops"],
        &[],
    )?;
    let root = adapter::repo(adapter::required(&opts, "--repo")?)?;
    let home = opts
        .get("--workspace-home")
        .map(|s| adapter::path(s))
        .transpose()?;
    let hops = opts
        .get("--max-hops")
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| "Invalid --max-hops".to_string())
        })
        .transpose()?
        .unwrap_or(3);
    sync_repo_context(&root, home.as_deref(), hops)?;
    writeln!(out, "Synced .coco-context/").map_err(|e| e.to_string())?;
    Ok(0)
}

// A worktree has a per-worktree gitdir, but Git reads excludes from commondir.
fn ensure_excluded(repo: &Path, doc_count: usize) -> Result<()> {
    let entry = repo.join(".git");
    adapter::safe_path(&entry)?;
    let meta = match fs::symlink_metadata(&entry) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let git_dir = if meta.is_dir() {
        entry
    } else {
        let bytes = adapter::existing(&entry)?.ok_or("Missing .git file")?;
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        let target = text
            .trim()
            .strip_prefix("gitdir: ")
            .filter(|s| !s.is_empty() && !s.contains(['\n', '\r']))
            .ok_or("Invalid .git file")?;
        adapter::safe_path(&repo.join(target))?
    };
    if !git_dir.is_dir() {
        return Err("Git directory does not exist".into());
    }
    let exclude_dir = if let Some(bytes) = adapter::existing(&git_dir.join("commondir"))? {
        let text = std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())?
            .trim();
        if text.is_empty() || text.contains(['\n', '\r']) {
            return Err("Invalid Git commondir".into());
        }
        let common = adapter::safe_path(&git_dir.join(text))?;
        if !common.is_dir() {
            return Err("Git common directory does not exist".into());
        }
        common
    } else {
        git_dir
    };

    let old = adapter::existing(&exclude_dir.join("info/exclude"))?;
    let mut bytes = old.clone().unwrap_or_default();
    let already_listed = bytes
        .split(|c| *c == b'\n')
        .any(|line| line.strip_suffix(b"\r").unwrap_or(line) == b".coco-context/");
    if !already_listed {
        if !bytes.is_empty() && !bytes.ends_with(b"\n") {
            bytes.push(b'\n');
        }
        bytes.extend_from_slice(b".coco-context/\n");
        adapter::write(&exclude_dir, "info/exclude", &bytes, old.as_deref())?;
    }

    // Fail closed if .coco-context is tracked in Git or un-ignored by a higher-priority .gitignore rule.
    let tracked = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["ls-files", "--", ".coco-context"])
        .output()
        .map_err(|e| format!("Cannot verify Git tracking for .coco-context/: {e}"))?;
    if !tracked.status.success() {
        return Err("Failed to inspect Git index for .coco-context/".into());
    }
    if !tracked.stdout.is_empty() {
        return Err(".coco-context/ has tracked Git files; untrack them before syncing".into());
    }
    let mut planned = vec![format!("{MIRROR}/INDEX.md")];
    for idx in 0..doc_count {
        planned.push(format!("{MIRROR}/context-{idx}.md"));
    }
    for rel in &planned {
        let ignored = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["check-ignore", "-q", "--no-index", "--", rel])
            .output()
            .map_err(|e| format!("Cannot verify Git ignore rules for {rel}: {e}"))?;
        if !ignored.status.success() {
            return Err(format!(
                "{rel} is not ignored by Git (check .gitignore or info/exclude negation rules)"
            ));
        }
    }
    Ok(())
}

fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split("[[")
        .skip(1)
        .filter_map(|s| s.split_once("]]").map(|(target, _)| target))
}
fn pointers(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some((before, tail)) = rest.split_once("[[") {
        let Some((target, after)) = tail.split_once("]]") else {
            break;
        };
        result.push_str(before);
        result.push_str("`pointer: ");
        // Do not allow a target to terminate its inline code span.
        result.push_str(&target.replace('`', "'"));
        result.push('`');
        rest = after;
    }
    result.push_str(rest);
    result
}
fn forbidden(path: &Path) -> bool {
    let mut previous = String::new();
    for (idx, component) in path.components().enumerate() {
        let folded = component.as_os_str().to_string_lossy().to_lowercase();
        let is_project_slug = idx == 1 && previous == "20 - 🚀 projects";
        if matches!(
            folded.as_str(),
            "_workernel"
                | "00 - 📪 inbox"
                | "quick-captures"
                | "99 - 📎 attachments"
                | "90 - 📦 archive"
                | ".git"
        ) || (folded == "inbox" && !is_project_slug)
            || (previous == "handoffs" && folded == "archive")
        {
            return true;
        }
        previous = folded;
    }
    false
}

fn link_target(from: &Path, raw: &str, project: &Path) -> Option<PathBuf> {
    let raw = raw.split(['|', '#']).next()?.trim();
    if raw.is_empty() || raw.contains(['\\', ':']) || raw.chars().any(char::is_control) {
        return None;
    }
    let target = Path::new(raw);
    if target.is_absolute() || forbidden(target) {
        return None;
    }
    let mut relative = if target.starts_with(GLOBAL) || target.starts_with("20 - 🚀 Projects") {
        PathBuf::new()
    } else {
        from.parent()?.to_path_buf()
    };
    for part in target.components() {
        match part {
            Component::ParentDir => {
                if !relative.pop() {
                    return None;
                }
            }
            Component::CurDir => {}
            Component::Normal(part) => relative.push(part),
            _ => return None,
        }
    }
    let pitfalls = project.join("pitfalls");
    let adr = project.join("adr");
    // Reject bare directory roots before adding .md.
    if relative.as_os_str().is_empty()
        || relative == Path::new(GLOBAL)
        || relative == project
        || relative == pitfalls
        || relative == adr
    {
        return None;
    }
    match relative.extension() {
        None => {
            relative.set_extension("md");
        }
        Some(ext) if ext == "md" => {}
        _ => return None,
    }
    if forbidden(&relative)
        || !(relative.starts_with(GLOBAL)
            || relative.starts_with(&pitfalls)
            || relative.starts_with(&adr)
            || relative == project.join("README.md")
            || relative == project.join("handoffs/CURRENT.md"))
    {
        return None;
    }
    Some(relative)
}

fn dir_mode(path: &Path, bits: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(bits)).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    {
        let _ = (path, bits);
        Err("Read-only context permissions require Unix".into())
    }
}
fn atomic_readonly(name: &str, text: &str) -> Result<()> {
    let temp = format!(
        ".context-{}-{}.tmp",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    );
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o444))
                .map_err(|e| e.to_string())?;
        }
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&temp, name).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn parse_context_index(name: &str) -> Option<usize> {
    name.strip_prefix("context-")
        .and_then(|s| s.strip_suffix(".md"))
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
        .and_then(|s| s.parse::<usize>().ok())
}

fn is_stale_temp(name: &str) -> bool {
    name.starts_with(".context-") && name.ends_with(".tmp")
}

pub fn sync_repo_context(
    repo: &Path,
    workspace_home: Option<&Path>,
    max_hops: usize,
) -> Result<()> {
    let repo = adapter::repo(repo.to_str().ok_or("Non-UTF-8 repository path")?)?;
    let binding = active_vault(&repo, workspace_home)?;
    let project = PathBuf::from("20 - 🚀 Projects").join(&binding.slug);
    let seeds = [
        PathBuf::from("AGENTS.md"),
        PathBuf::from(GLOBAL).join("README.md"),
        project.join("README.md"),
        project.join("pitfalls/README.md"),
        project.join("handoffs/CURRENT.md"),
    ];
    let mut queue: VecDeque<_> = seeds.into_iter().map(|path| (path, 0usize)).collect();
    let mut visited = BTreeSet::new();
    let mut documents: Vec<(String, String)> = Vec::new();
    while let Some((relative, depth)) = queue.pop_front() {
        if !visited.insert(relative.clone()) {
            continue;
        }
        let Some(text) = vault::read_file_nofollow(&binding.root, &relative)? else {
            continue;
        };
        if depth < max_hops {
            for raw in links(&text) {
                if let Some(target) = link_target(&relative, raw, &project) {
                    queue.push_back((target, depth + 1));
                }
            }
        }
        let label = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        documents.push((label, pointers(&text)));
    }
    let tier = if binding.private {
        "LOCAL_ONLY"
    } else {
        "cloud-ok"
    };
    let source_kind = if binding.private {
        "local_private"
    } else {
        "cloud"
    };
    let mut index = format!(
        "# Knowledge context\n\nproject_slug: {}\nprivacy_tier: {tier}\nvault_source: {source_kind}\nmax_hops: {max_hops}\n\n",
        binding.slug
    );
    for (n, (label, _)) in documents.iter().enumerate() {
        index.push_str(&format!("- [{label}](context-{n}.md)\n"));
    }
    ensure_excluded(&repo, documents.len())?;
    let mirror = repo.join(MIRROR);
    adapter::safe_path(&mirror)?;
    vault::with_repo_parent(&repo, &mirror, || {
        // Keep the mirror strictly 0700 until all validation, replacement, and surplus cleanup finish.
        dir_mode(Path::new("."), 0o700)?;
        let mut surplus = Vec::new();
        let mut stale_temps = Vec::new();
        for entry in fs::read_dir(".").map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            let name = name.to_str().ok_or("Unknown context entry")?;
            let meta = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            let single_link = {
                use std::os::unix::fs::MetadataExt;
                meta.nlink() == 1
            };
            #[cfg(not(unix))]
            let single_link = true;
            if !meta.is_file() || !single_link {
                return Err(format!("Unexpected context entry: {name}"));
            }
            if is_stale_temp(name) {
                stale_temps.push(entry.path());
                continue;
            }
            if name == "INDEX.md" {
                continue;
            }
            match parse_context_index(name) {
                Some(idx) if idx >= documents.len() => surplus.push(entry.path()),
                Some(_) => {}
                None => return Err(format!("Unexpected context entry: {name}")),
            }
        }
        // Reap any stale temporary files left by an interrupted prior sync.
        for path in stale_temps {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        // Atomically replace context-0..N-1.md and INDEX.md BEFORE unlinking surplus entries.
        for (n, (_, text)) in documents.iter().enumerate() {
            atomic_readonly(&format!("context-{n}.md"), text)?;
        }
        atomic_readonly("INDEX.md", &index)?;
        // POSIX unlink removes 0444 entries inside a 0700 dir without modifying file inodes.
        for path in surplus {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        if !binding.private {
            dir_mode(Path::new("."), 0o755)?;
        }
        Ok(())
    })
}
