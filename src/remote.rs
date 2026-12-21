use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::git;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteProvider {
    GitHub,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoVisibility {
    Private,
    Public,
}

impl RepoVisibility {
    pub fn flag(self) -> &'static str {
        match self {
            RepoVisibility::Private => "--private",
            RepoVisibility::Public => "--public",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RepoVisibility::Private => "private",
            RepoVisibility::Public => "public",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RemoteSetupConfig {
    pub target: PathBuf,
    pub provider: RemoteProvider,
    pub repo_slug: Option<String>,
    pub visibility: RepoVisibility,
    pub remote_url: Option<String>,
    pub push: bool,
    pub configure_protection: bool,
    pub enable_merge_queue: bool,
    pub write_ci_workflow: bool,
    pub dry_run: bool,
}

impl Default for RemoteSetupConfig {
    fn default() -> Self {
        Self {
            target: PathBuf::from("."),
            provider: RemoteProvider::GitHub,
            repo_slug: None,
            visibility: RepoVisibility::Private,
            remote_url: None,
            push: false,
            configure_protection: true,
            enable_merge_queue: false,
            write_ci_workflow: false,
            dry_run: false,
        }
    }
}

fn gh_bin() -> String {
    env::var("MANAKIT_GH_BIN")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| env::var("MANAGIT_GH_BIN").ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "gh".to_string())
}

fn run_gh(args: &[&str], cwd: &Path) -> Result<git::CmdResult, String> {
    let bin = gh_bin();
    git::run_program(&bin, args, Some(cwd))
}

fn is_valid_slug_segment(seg: &str) -> bool {
    !seg.is_empty()
        && !seg.starts_with('-')
        && seg != "."
        && seg != ".."
        && !seg.contains("..")
        && seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

pub fn validate_github_slug(slug: &str) -> Result<(), String> {
    let parts: Vec<&str> = slug.split('/').collect();
    if !(1..=2).contains(&parts.len()) || !parts.iter().all(|s| is_valid_slug_segment(s)) {
        return Err(format!(
            "Invalid GitHub repository slug '{slug}'. Expected '<name>' or '<owner>/<name>' using [A-Za-z0-9_.-] without leading '-' or '..'."
        ));
    }
    Ok(())
}

pub fn parse_github_slug(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim().trim_end_matches('/');
    let rest = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("git@github.com:"))
        .or_else(|| trimmed.strip_prefix("ssh://git@github.com/"))?;
    let clean = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = clean.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if parts.next().is_some() || !is_valid_slug_segment(owner) || !is_valid_slug_segment(repo) {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn detect_platform(url: &str) -> &'static str {
    let lower = url.to_ascii_lowercase();
    if lower.contains("github.com") {
        "github"
    } else if lower.contains("gitlab.") {
        "gitlab"
    } else if lower.contains("bitbucket.") {
        "bitbucket"
    } else {
        "custom"
    }
}

pub fn probe_remote(target: &Path, out: &mut impl Write) -> Result<(), String> {
    if !target.is_dir() {
        return Err(format!(
            "Target directory does not exist: {}",
            target.display()
        ));
    }
    let origin = git::get_remote_url(target, "origin");
    let Some(url) = origin else {
        let _ = writeln!(out, "remote_origin: none");
        let _ = writeln!(out, "platform: none");
        let _ = writeln!(out, "merge_queue_enabled: false");
        let _ = writeln!(out, "recommended_merge_tier: L3");
        let _ = writeln!(out, "recommended_merge_policy: local-verify-and-merge");
        return Ok(());
    };

    let platform = detect_platform(&url);
    let _ = writeln!(out, "remote_origin: {url}");
    let _ = writeln!(out, "platform: {platform}");

    if platform != "github" {
        let _ = writeln!(out, "merge_queue_enabled: unknown");
        let _ = writeln!(out, "recommended_merge_tier: L2");
        let _ = writeln!(out, "recommended_merge_policy: pr-update-and-merge");
        return Ok(());
    }

    let Some((owner, repo)) = parse_github_slug(&url) else {
        let _ = writeln!(out, "gh_slug: unparsed");
        let _ = writeln!(out, "recommended_merge_tier: L2");
        let _ = writeln!(out, "recommended_merge_policy: pr-update-and-merge");
        return Ok(());
    };
    let _ = writeln!(out, "github_repo: {owner}/{repo}");

    let _ = writeln!(out, "network_probe: skipped");
    let _ = writeln!(out, "merge_queue_enabled: unknown");
    let _ = writeln!(out, "recommended_merge_tier: L2");
    let _ = writeln!(out, "recommended_merge_policy: pr-update-and-merge");
    Ok(())
}

fn replace_backtick_value_after_prefix(line: &str, prefix: &str, new_val: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?;
    let end = rest.find('`')?;
    Some(format!("{prefix}{new_val}`{}", &rest[end + 1..]))
}

pub fn update_merge_policy_in_repo(target: &Path, new_policy: &str) -> Result<Vec<String>, String> {
    let mut updated = Vec::new();
    let mut previous_policy: Option<String> = None;

    let agents_path = target.join("AGENTS.md");
    if agents_path.is_file() {
        let text = fs::read_to_string(&agents_path)
            .map_err(|e| format!("Failed to read AGENTS.md: {e}"))?;
        let mut changed = false;
        let new_lines: Vec<String> = text
            .lines()
            .map(|line| {
                if let Some(rest) = line.strip_prefix("- **Merge Policy**: `") {
                    if let Some(end) = rest.find('`') {
                        previous_policy = Some(rest[..end].to_string());
                        if &rest[..end] != new_policy {
                            changed = true;
                        }
                        return format!("- **Merge Policy**: `{new_policy}`{}", &rest[end + 1..]);
                    }
                }
                line.to_string()
            })
            .collect();
        if changed {
            let mut joined = new_lines.join("\n");
            if text.ends_with('\n') {
                joined.push('\n');
            }
            fs::write(&agents_path, joined)
                .map_err(|e| format!("Failed to update AGENTS.md: {e}"))?;
            updated.push("AGENTS.md".to_string());
        }
    }

    let git_doc_path = target.join("docs/workflow/git.md");
    if git_doc_path.is_file() {
        let text = fs::read_to_string(&git_doc_path)
            .map_err(|e| format!("Failed to read docs/workflow/git.md: {e}"))?;
        let mut changed = false;
        let new_lines: Vec<String> = text
            .lines()
            .map(|line| {
                for prefix in [
                    "- **当前项目合入策略**：`",
                    "- **Configured Merge Policy**: `",
                ] {
                    if let Some(replaced) =
                        replace_backtick_value_after_prefix(line, prefix, new_policy)
                    {
                        if replaced != line {
                            changed = true;
                        }
                        return replaced;
                    }
                }
                if let Some(prev) = previous_policy.as_deref() {
                    let needle = format!("`{prev}`");
                    if line.contains(&needle) && line.starts_with("- **") {
                        let replaced = line.replacen(&needle, &format!("`{new_policy}`"), 1);
                        if replaced != line {
                            changed = true;
                        }
                        return replaced;
                    }
                }
                line.to_string()
            })
            .collect();
        if changed {
            let mut joined = new_lines.join("\n");
            if text.ends_with('\n') {
                joined.push('\n');
            }
            fs::write(&git_doc_path, joined)
                .map_err(|e| format!("Failed to update docs/workflow/git.md: {e}"))?;
            updated.push("docs/workflow/git.md".to_string());
        }
    }

    let handoff_path = target.join("docs/.agent/handoff.md");
    if handoff_path.is_file() {
        if let Some(prev) = previous_policy.as_deref() {
            let text = fs::read_to_string(&handoff_path)
                .map_err(|e| format!("Failed to read docs/.agent/handoff.md: {e}"))?;
            let needle = format!("`{prev}`");
            let replacement = format!("`{new_policy}`");
            if prev != new_policy && text.contains(&needle) {
                let replaced = text.replace(&needle, &replacement);
                fs::write(&handoff_path, replaced)
                    .map_err(|e| format!("Failed to update docs/.agent/handoff.md: {e}"))?;
                updated.push("docs/.agent/handoff.md".to_string());
            }
        }
    }

    Ok(updated)
}

fn write_docs_check_workflow(target: &Path, include_merge_group: bool) -> Result<bool, String> {
    let wf_dir = target.join(".github/workflows");
    let wf_path = wf_dir.join("docs-check.yml");
    if wf_path.exists() {
        return Ok(false);
    }
    fs::create_dir_all(&wf_dir)
        .map_err(|e| format!("Failed to create {}: {e}", wf_dir.display()))?;
    let trigger = if include_merge_group {
        "on:\n  pull_request:\n  merge_group:\n"
    } else {
        "on:\n  pull_request:\n"
    };
    let content = format!(
        "name: Docs Check\n\n{trigger}\npermissions:\n  contents: read\n\njobs:\n  docs-check:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - uses: AMindFlow/managit@v0\n"
    );
    fs::write(&wf_path, content)
        .map_err(|e| format!("Failed to write {}: {e}", wf_path.display()))?;
    Ok(true)
}

fn is_plan_or_feature_rejection(detail: &str) -> bool {
    let lower = detail.to_ascii_lowercase();
    lower.contains("403")
        || lower.contains("422")
        || lower.contains("upgrade")
        || lower.contains("plan")
        || lower.contains("merge_queue")
        || lower.contains("merge queue")
        || lower.contains("not enabled")
        || lower.contains("not available")
}

pub fn setup_remote(config: &RemoteSetupConfig, out: &mut impl Write) -> Result<(), String> {
    if !config.target.is_dir() {
        return Err(format!(
            "Target directory does not exist: {}",
            config.target.display()
        ));
    }
    if !git::is_git_repo_root(&config.target) {
        return Err(format!(
            "Target directory is not a standalone Git repository: {}",
            config.target.display()
        ));
    }
    if config.push && !config.dry_run && !git::git_has_history(&config.target) {
        return Err(
            "Cannot push main before an initial commit exists. Create the initial commit first (or omit --push)."
                .to_string(),
        );
    }

    let _ = writeln!(out, "target: {}", config.target.display());
    let _ = writeln!(
        out,
        "provider: {}",
        match config.provider {
            RemoteProvider::GitHub => "github",
            RemoteProvider::Custom => "custom",
        }
    );

    match config.provider {
        RemoteProvider::Custom => setup_custom_remote(config, out),
        RemoteProvider::GitHub => setup_github_remote(config, out),
    }
}

fn setup_custom_remote(config: &RemoteSetupConfig, out: &mut impl Write) -> Result<(), String> {
    let url = config
        .remote_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Custom remote setup requires --remote-url <url>.".to_string())?;

    let _ = writeln!(out, "remote_url: {url}");
    if config.dry_run {
        let _ = writeln!(out, "dry_run: true");
        let _ = writeln!(out, "plan: configure git remote origin -> {url}");
        if config.push {
            let _ = writeln!(out, "plan: git push -u origin main");
        }
        let _ = writeln!(out, "effective_merge_policy: pr-update-and-merge");
        let _ = writeln!(out, "remote_setup: preview");
        return Ok(());
    }

    let action = git::configure_remote_origin(&config.target, url)?;
    let _ = writeln!(out, "remote_origin: {action}");

    let updated = update_merge_policy_in_repo(&config.target, "pr-update-and-merge")?;
    let _ = writeln!(out, "effective_merge_policy: pr-update-and-merge");
    if !updated.is_empty() {
        let _ = writeln!(out, "updated_docs: {}", updated.join(", "));
        if git::git_has_history(&config.target) && git::git_author_available(&config.target) {
            if let Some(sha) = git::commit_paths_if_changed(
                &config.target,
                &updated,
                "chore: configure remote merge policy",
            )? {
                let _ = writeln!(out, "governance_commit: {sha}");
            }
        }
    }

    if config.push {
        git::push_main(&config.target)?;
        let _ = writeln!(out, "push: completed");
    } else {
        let _ = writeln!(out, "push: skipped");
    }

    let _ = writeln!(out, "remote_setup: complete");
    Ok(())
}

fn setup_github_remote(config: &RemoteSetupConfig, out: &mut impl Write) -> Result<(), String> {
    let slug = config
        .repo_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "GitHub remote setup requires --repo <owner/name> or <name>.".to_string())?;
    validate_github_slug(slug)?;

    let _ = writeln!(out, "github_repo: {slug}");
    let _ = writeln!(out, "visibility: {}", config.visibility.label());

    if config.dry_run {
        let _ = writeln!(out, "dry_run: true");
        let _ = writeln!(
            out,
            "plan: gh repo create {slug} {} --source . --remote origin",
            config.visibility.flag()
        );
        if config.write_ci_workflow || config.enable_merge_queue {
            let _ = writeln!(
                out,
                "plan: write .github/workflows/docs-check.yml and sync Merge Policy"
            );
        }
        if config.push {
            let _ = writeln!(out, "plan: git push -u origin main");
        }
        if config.configure_protection {
            let _ = writeln!(
                out,
                "plan: configure dual-track merge settings and main branch ruleset (merge_queue={})",
                config.enable_merge_queue
            );
        }
        let _ = writeln!(out, "remote_setup: preview");
        return Ok(());
    }

    let auth = run_gh(&["auth", "status"], &config.target)?;
    if !auth.success {
        return Err(
            "GitHub CLI is not authenticated. Run `gh auth login` first (manakit never stores tokens)."
                .to_string(),
        );
    }

    let create_res = run_gh(
        &[
            "repo",
            "create",
            slug,
            config.visibility.flag(),
            "--source",
            ".",
            "--remote",
            "origin",
        ],
        &config.target,
    )?;
    if !create_res.success {
        return Err(format!(
            "gh repo create failed:\n{}",
            create_res.combined().trim()
        ));
    }
    let _ = writeln!(out, "github_repo_created: true");

    let resolved_slug = git::get_remote_url(&config.target, "origin")
        .and_then(|u| parse_github_slug(&u))
        .map(|(o, r)| format!("{o}/{r}"))
        .unwrap_or_else(|| slug.to_string());
    validate_github_slug(&resolved_slug)?;
    let _ = writeln!(out, "resolved_repo: {resolved_slug}");

    // Stage 1: Write CI workflow and intended Merge Policy BEFORE pushing and BEFORE locking main.
    let intended_policy = if config.configure_protection && config.enable_merge_queue {
        "merge-queue"
    } else {
        "pr-update-and-merge"
    };
    let mut local_changes: Vec<String> = Vec::new();
    if config.write_ci_workflow || (config.configure_protection && config.enable_merge_queue) {
        let wrote = write_docs_check_workflow(
            &config.target,
            config.configure_protection && config.enable_merge_queue,
        )?;
        let _ = writeln!(
            out,
            "ci_workflow: {}",
            if wrote {
                local_changes.push(".github/workflows/docs-check.yml".to_string());
                "created (.github/workflows/docs-check.yml)"
            } else {
                "already_exists"
            }
        );
    }
    let updated_initial = update_merge_policy_in_repo(&config.target, intended_policy)?;
    local_changes.extend(updated_initial.iter().cloned());

    if !local_changes.is_empty()
        && git::git_has_history(&config.target)
        && git::git_author_available(&config.target)
    {
        if let Some(sha) = git::commit_paths_if_changed(
            &config.target,
            &local_changes,
            "chore: configure remote governance",
        )? {
            let _ = writeln!(out, "governance_commit: {sha}");
        }
    }

    // Stage 2: Push main while main is still unlocked.
    if config.push {
        git::push_main(&config.target)?;
        let _ = writeln!(out, "push: completed");
    } else {
        let _ = writeln!(out, "push: skipped");
    }

    // Stage 3: Configure repository merge settings and main branch protection ruleset.
    let mut effective_policy = intended_policy;
    let mut ruleset_active = false;
    if config.configure_protection {
        let repo_endpoint = format!("repos/{resolved_slug}");
        let merge_cfg = run_gh(
            &[
                "api",
                "-X",
                "PATCH",
                &repo_endpoint,
                "-F",
                "allow_merge_commit=true",
                "-F",
                "allow_squash_merge=true",
            ],
            &config.target,
        )?;
        if merge_cfg.success {
            let _ = writeln!(out, "dual_track_merge_settings: configured");
        } else {
            let detail = merge_cfg.combined().trim().replace('\n', " ");
            return Err(format!(
                "Failed to configure dual-track merge settings via gh api PATCH {repo_endpoint}: {detail}"
            ));
        }

        let ruleset_endpoint = format!("repos/{resolved_slug}/rulesets");
        let ruleset_payload = build_ruleset_payload(config.enable_merge_queue);
        let ruleset_apply = run_gh_with_stdin(
            &["api", "-X", "POST", &ruleset_endpoint, "--input", "-"],
            &config.target,
            &ruleset_payload,
        )?;

        if ruleset_apply.success {
            ruleset_active = true;
            let _ = writeln!(out, "branch_ruleset: configured");
            if config.enable_merge_queue {
                effective_policy = "merge-queue";
                let _ = writeln!(out, "merge_queue: enabled");
            } else {
                effective_policy = "pr-update-and-merge";
                let _ = writeln!(out, "merge_queue: disabled");
            }
        } else {
            let detail = ruleset_apply.combined().trim().replace('\n', " ");
            if !is_plan_or_feature_rejection(&detail) {
                return Err(format!(
                    "Failed to apply main branch ruleset via gh api POST {ruleset_endpoint}: {detail}"
                ));
            }
            effective_policy = "pr-update-and-merge";
            if config.enable_merge_queue {
                let fallback_payload = build_ruleset_payload(false);
                let fallback_res = run_gh_with_stdin(
                    &["api", "-X", "POST", &ruleset_endpoint, "--input", "-"],
                    &config.target,
                    &fallback_payload,
                )?;
                let _ = writeln!(
                    out,
                    "merge_queue: unavailable_fallback ({detail}; falling back to pr-update-and-merge)"
                );
                if fallback_res.success {
                    ruleset_active = true;
                    let _ = writeln!(out, "branch_ruleset: configured_without_merge_queue");
                } else {
                    let fb_detail = fallback_res.combined().trim().replace('\n', " ");
                    if !is_plan_or_feature_rejection(&fb_detail) {
                        return Err(format!(
                            "Fallback ruleset request failed unexpectedly: {fb_detail}"
                        ));
                    }
                    let _ = writeln!(out, "branch_ruleset: unavailable_for_plan ({fb_detail})");
                }
            } else {
                let _ = writeln!(out, "branch_ruleset: unavailable_for_plan ({detail})");
            }
        }
    } else {
        let _ = writeln!(out, "branch_ruleset: skipped");
    }

    // If Merge Queue fell back to pr-update-and-merge, sync docs to the effective policy.
    let mut final_updated = updated_initial;
    if effective_policy != intended_policy {
        let synced = update_merge_policy_in_repo(&config.target, effective_policy)?;
        if !synced.is_empty() {
            if git::git_has_history(&config.target) && git::git_author_available(&config.target) {
                if let Some(sha) = git::commit_paths_if_changed(
                    &config.target,
                    &synced,
                    "docs: record fallback merge policy",
                )? {
                    let _ = writeln!(out, "fallback_policy_commit: {sha}");
                    if config.push && !ruleset_active {
                        git::push_main(&config.target)?;
                    } else if config.push && ruleset_active {
                        let _ = writeln!(
                            out,
                            "next_step: main ruleset is now active; push the fallback policy commit via a PR branch"
                        );
                    }
                }
            }
            final_updated = synced;
        }
    }

    let _ = writeln!(out, "effective_merge_policy: {effective_policy}");
    if !final_updated.is_empty() {
        let _ = writeln!(out, "updated_docs: {}", final_updated.join(", "));
    }
    let _ = writeln!(out, "remote_setup: complete");
    Ok(())
}

fn build_ruleset_payload(enable_merge_queue: bool) -> String {
    let mq_rule = if enable_merge_queue {
        r#",{"type":"merge_queue","parameters":{"check_response_timeout_minutes":30,"grouping_strategy":"ALLGREEN","max_entries_to_build":5,"max_entries_to_merge":5,"merge_method":"MERGE","min_entries_to_merge":1,"min_entries_to_merge_wait_minutes":5}}"#
    } else {
        ""
    };
    format!(
        r#"{{"name":"manakit-main-protection","target":"branch","enforcement":"active","conditions":{{"ref_name":{{"include":["refs/heads/main"],"exclude":[]}}}},"rules":[{{"type":"deletion"}},{{"type":"non_fast_forward"}},{{"type":"pull_request","parameters":{{"dismiss_stale_reviews_on_push":false,"require_code_owner_review":false,"require_last_push_approval":false,"required_approving_review_count":0,"required_review_thread_resolution":false}}}}{mq_rule}]}}"#
    )
}

fn run_gh_with_stdin(
    args: &[&str],
    cwd: &Path,
    stdin_body: &str,
) -> Result<git::CmdResult, String> {
    use std::process::{Command, Stdio};
    let bin = gh_bin();
    let mut child = Command::new(&bin)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to execute '{bin}': {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(stdin_body.as_bytes())
            .map_err(|e| format!("Failed to write stdin to '{bin}': {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed waiting for '{bin}': {e}"))?;
    Ok(git::CmdResult {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}
