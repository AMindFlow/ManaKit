use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::templates::INITIAL_COMMIT_MESSAGE;

pub struct CmdResult {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

impl CmdResult {
    pub fn combined(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

pub fn run_program(program: &str, args: &[&str], cwd: Option<&Path>) -> Result<CmdResult, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let Output {
        status,
        stdout,
        stderr,
    } = cmd
        .output()
        .map_err(|e| format!("Failed to execute '{program}': {e}"))?;
    Ok(CmdResult {
        success: status.success(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
    })
}

pub fn run_git(args: &[&str], cwd: &Path) -> Result<CmdResult, String> {
    run_program("git", args, Some(cwd))
}

pub fn git_top_level(path: &Path) -> Option<PathBuf> {
    let res = run_git(&["rev-parse", "--show-toplevel"], path).ok()?;
    if !res.success {
        return None;
    }
    let raw = res.stdout.trim();
    if raw.is_empty() {
        return None;
    }
    fs::canonicalize(PathBuf::from(raw))
        .ok()
        .or_else(|| Some(PathBuf::from(raw)))
}

pub fn is_git_repo_root(target: &Path) -> bool {
    if !target.join(".git").exists() {
        return false;
    }
    let canonical_target = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    git_top_level(target).as_ref() == Some(&canonical_target)
}

pub fn git_has_history(path: &Path) -> bool {
    run_git(&["rev-parse", "--verify", "HEAD"], path)
        .map(|r| r.success)
        .unwrap_or(false)
}

pub fn git_author_available(path: &Path) -> bool {
    run_git(&["var", "GIT_AUTHOR_IDENT"], path)
        .map(|r| r.success)
        .unwrap_or(false)
}

pub fn staged_paths(path: &Path) -> Result<BTreeSet<String>, String> {
    let res = run_git(&["diff", "--cached", "--name-only", "-z", "--"], path)?;
    if !res.success {
        return Err(format!(
            "git staged-path inspection failed:\n{}",
            res.combined()
        ));
    }
    Ok(res
        .stdout
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|s| s.replace('\\', "/"))
        .collect())
}

pub fn current_branch(path: &Path) -> String {
    match run_git(&["branch", "--show-current"], path) {
        Ok(res) if res.success => {
            let trimmed = res.stdout.trim();
            if trimmed.is_empty() {
                "unborn".to_string()
            } else {
                trimmed.to_string()
            }
        }
        _ => "unknown".to_string(),
    }
}

pub fn init_git_main(
    target: &Path,
    git_init: bool,
    dry_run: bool,
) -> Result<(&'static str, &'static str), String> {
    if dry_run {
        if git_init {
            return Ok(("DRY git init (branch: main)", "would_initialize"));
        }
        return Ok(("git: skipped", "skipped"));
    }
    if !git_init {
        return Ok(("git: skipped", "skipped"));
    }
    let git_marker = target.join(".git");
    if git_marker.exists() {
        let canonical_target = fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        if git_top_level(target).as_ref() != Some(&canonical_target) {
            return Err(
                "Existing .git metadata does not define a standalone repository at the target."
                    .to_string(),
            );
        }
        return Ok(("git: already initialized", "already_initialized"));
    }
    let init_res = run_git(&["init"], target)?;
    if !init_res.success {
        return Err(format!("git init failed:\n{}", init_res.combined()));
    }
    let branch_res = run_git(&["symbolic-ref", "HEAD", "refs/heads/main"], target)?;
    if !branch_res.success {
        return Err(format!(
            "git initial branch setup failed:\n{}",
            branch_res.combined()
        ));
    }
    Ok(("git: initialized", "initialized"))
}

pub fn create_initial_commit(
    target: &Path,
    expected_rel_paths: &[String],
) -> Result<String, String> {
    let expected: BTreeSet<String> = expected_rel_paths.iter().cloned().collect();

    let branch_res = run_git(&["symbolic-ref", "HEAD", "refs/heads/main"], target)?;
    if !branch_res.success {
        return Err(format!(
            "git main branch setup failed:\n{}",
            branch_res.combined()
        ));
    }

    let mut add_args: Vec<&str> = vec!["add", "--"];
    for p in &expected {
        add_args.push(p.as_str());
    }
    let add_res = run_git(&add_args, target)?;
    if !add_res.success {
        return Err(format!("git add failed:\n{}", add_res.combined()));
    }

    let actual = staged_paths(target)?;
    if actual != expected {
        let missing: Vec<&str> = expected.difference(&actual).map(String::as_str).collect();
        let extra: Vec<&str> = actual.difference(&expected).map(String::as_str).collect();
        return Err(format!(
            "Staged paths do not match generated template paths. Missing: {}; extra: {}",
            if missing.is_empty() {
                "none".to_string()
            } else {
                missing.join(", ")
            },
            if extra.is_empty() {
                "none".to_string()
            } else {
                extra.join(", ")
            }
        ));
    }

    let check_res = run_git(&["diff", "--cached", "--check"], target)?;
    if !check_res.success {
        return Err(format!(
            "git diff --cached --check failed:\n{}",
            check_res.combined()
        ));
    }

    let commit_res = run_git(&["commit", "-m", INITIAL_COMMIT_MESSAGE], target)?;
    if !commit_res.success {
        return Err(format!("git commit failed:\n{}", commit_res.combined()));
    }

    let hash_res = run_git(&["rev-parse", "HEAD"], target)?;
    if !hash_res.success {
        return Err(format!(
            "git commit hash lookup failed:\n{}",
            hash_res.combined()
        ));
    }
    Ok(hash_res.stdout.trim().to_string())
}

pub fn get_remote_url(target: &Path, remote_name: &str) -> Option<String> {
    let res = run_git(&["remote", "get-url", remote_name], target).ok()?;
    if !res.success {
        return None;
    }
    let trimmed = res.stdout.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn configure_remote_origin(target: &Path, url: &str) -> Result<&'static str, String> {
    if get_remote_url(target, "origin").is_some() {
        let res = run_git(&["remote", "set-url", "--", "origin", url], target)?;
        if !res.success {
            return Err(format!("git remote set-url failed:\n{}", res.combined()));
        }
        Ok("updated")
    } else {
        let res = run_git(&["remote", "add", "--", "origin", url], target)?;
        if !res.success {
            return Err(format!("git remote add failed:\n{}", res.combined()));
        }
        Ok("added")
    }
}

pub fn commit_paths_if_changed(
    target: &Path,
    rel_paths: &[String],
    message: &str,
) -> Result<Option<String>, String> {
    if rel_paths.is_empty() {
        return Ok(None);
    }
    if !staged_paths(target)?.is_empty() {
        return Ok(None);
    }
    let mut add_args: Vec<&str> = vec!["add", "--"];
    for p in rel_paths {
        add_args.push(p.as_str());
    }
    let add_res = run_git(&add_args, target)?;
    if !add_res.success {
        return Err(format!("git add failed:\n{}", add_res.combined()));
    }
    if staged_paths(target)?.is_empty() {
        return Ok(None);
    }
    let commit_res = run_git(&["commit", "-m", message], target)?;
    if !commit_res.success {
        return Err(format!("git commit failed:\n{}", commit_res.combined()));
    }
    let hash_res = run_git(&["rev-parse", "HEAD"], target)?;
    if !hash_res.success {
        return Err(format!(
            "git commit hash lookup failed:\n{}",
            hash_res.combined()
        ));
    }
    Ok(Some(hash_res.stdout.trim().to_string()))
}

pub fn push_main(target: &Path) -> Result<(), String> {
    let res = run_git(&["push", "-u", "origin", "main"], target)?;
    if !res.success {
        return Err(format!(
            "git push -u origin main failed:\n{}",
            res.combined()
        ));
    }
    Ok(())
}
