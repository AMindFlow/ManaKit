//! Integration tests for ManaKit M1 CLI core migration (`MK-REQ-001` / `MK-CLI-001..003`).
//!
//! Pure Rust `std` only (zero external test crates).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempSandbox {
    root: PathBuf,
    home: PathBuf,
    coco_home: PathBuf,
}

impl TempSandbox {
    fn new(label: &str) -> Self {
        let seq = SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "manakit-cli-test-{label}-{}-{seq}",
            std::process::id()
        ));
        let home = root.join("home");
        let coco_home = root.join("coco-home");
        let gh_config = root.join("gh-config");
        fs::create_dir_all(&home).expect("create isolated HOME dir");
        fs::create_dir_all(&gh_config).expect("create isolated GH_CONFIG_DIR");
        Self {
            root,
            home,
            coco_home,
        }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn manakit_cmd(&self) -> Command {
        self.cmd_for_bin(Path::new(env!("CARGO_BIN_EXE_manakit")))
    }

    fn cmd_for_bin(&self, bin: &Path) -> Command {
        let mut cmd = Command::new(bin);
        cmd.env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env("GH_CONFIG_DIR", self.root.join("gh-config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "ManaKit Test")
            .env("GIT_AUTHOR_EMAIL", "manakit-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "ManaKit Test")
            .env("GIT_COMMITTER_EMAIL", "manakit-test@example.invalid");
        cmd
    }

    fn git_cmd(&self, repo_dir: &Path) -> Command {
        let mut cmd = Command::new("git");
        cmd.arg("-C")
            .arg(repo_dir)
            .env("HOME", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "ManaKit Test")
            .env("GIT_AUTHOR_EMAIL", "manakit-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "ManaKit Test")
            .env("GIT_COMMITTER_EMAIL", "manakit-test@example.invalid");
        cmd
    }

    fn assert_no_lazy_private_vault(&self) {
        let default_vault = self.home.join("Documents").join("CoCo").join("Vault");
        let forbidden_legacy = self.home.join("Vault-Local-Private");
        assert!(
            !default_vault.exists(),
            "lazy local_private_vault_path must NOT be pre-created at {}",
            default_vault.display()
        );
        assert!(
            !forbidden_legacy.exists(),
            "deprecated ~/Vault-Local-Private must NEVER be created at {}",
            forbidden_legacy.display()
        );
    }
}

impl Drop for TempSandbox {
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

fn collect_tmpl_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().and_then(|n| n.to_str()) == Some(".git") {
            continue;
        }
        if path.is_dir() {
            collect_tmpl_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("tmpl") {
            out.push(path);
        }
    }
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_double && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '#' && !in_single && !in_double {
            return &line[..idx];
        }
    }
    line
}

#[test]
fn cargo_toml_declares_mitnc_license_file_and_zero_external_dependencies() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml_path = manifest_dir.join("Cargo.toml");
    let license_path = manifest_dir.join("LICENSE");

    assert!(
        license_path.is_file(),
        "LICENSE file must exist at {}",
        license_path.display()
    );

    let content = fs::read_to_string(&cargo_toml_path).expect("read Cargo.toml");

    let mut current_section = String::new();
    let mut package_name: Option<String> = None;
    let mut license_file_val: Option<String> = None;
    let mut has_forbidden_spdx_license = false;
    let mut external_deps: Vec<String> = Vec::new();

    for raw_line in content.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim().to_string();
            // Reject subtable dependencies such as `[dependencies.serde]`
            if current_section.starts_with("dependencies.")
                || current_section.starts_with("build-dependencies.")
                || current_section.starts_with("dev-dependencies.")
                || current_section.contains(".dependencies.")
            {
                external_deps.push(current_section.clone());
            }
            continue;
        }

        if let Some((raw_key, raw_val)) = line.split_once('=') {
            let key = raw_key.trim();
            let val = raw_val.trim();

            if current_section == "package" {
                match key {
                    "name" => package_name = Some(val.trim_matches('"').to_string()),
                    "license-file" => license_file_val = Some(val.trim_matches('"').to_string()),
                    "license" => has_forbidden_spdx_license = true,
                    _ => {}
                }
            } else if current_section == "dependencies"
                || current_section == "build-dependencies"
                || current_section == "dev-dependencies"
                || current_section.ends_with(".dependencies")
            {
                external_deps.push(format!("[{current_section}] {key} = {val}"));
            }
        }
    }

    assert_eq!(
        package_name.as_deref(),
        Some("manakit"),
        "Cargo.toml [package] name must be \"manakit\""
    );
    assert_eq!(
        license_file_val.as_deref(),
        Some("LICENSE"),
        "Cargo.toml must declare license-file = \"LICENSE\" for MITNC-1.0"
    );
    assert!(
        !has_forbidden_spdx_license,
        "Cargo.toml must NOT declare `license = ...` alongside `license-file = \"LICENSE\"`"
    );
    assert!(
        external_deps.is_empty(),
        "Cargo.toml must have zero external dependencies, found: {external_deps:?}"
    );
}

#[test]
fn version_and_help_flags_match_contract() {
    let sandbox = TempSandbox::new("version-help");

    let version_out = sandbox
        .manakit_cmd()
        .arg("--version")
        .output()
        .expect("run manakit --version");
    assert!(
        version_out.status.success(),
        "manakit --version failed:\n{}",
        combined_output(&version_out)
    );
    let version_stdout = String::from_utf8_lossy(&version_out.stdout);
    let version_trimmed = version_stdout.trim();
    assert!(
        version_trimmed.starts_with("manakit "),
        "expected `manakit <ver>`, got: {version_trimmed:?}"
    );
    let ver_part = version_trimmed.trim_start_matches("manakit ").trim();
    assert!(
        !ver_part.is_empty() && ver_part.chars().next().is_some_and(|c| c.is_ascii_digit()),
        "expected semantic version after `manakit `, got: {version_trimmed:?}"
    );

    let help_out = sandbox
        .manakit_cmd()
        .arg("--help")
        .output()
        .expect("run manakit --help");
    assert!(
        help_out.status.success(),
        "manakit --help failed:\n{}",
        combined_output(&help_out)
    );
    let help_text = String::from_utf8_lossy(&help_out.stdout);
    for subcommand in ["init", "finalize", "check", "remote", "conventions"] {
        assert!(
            help_text.contains(subcommand),
            "manakit --help must mention subcommand `{subcommand}`:\n{help_text}"
        );
    }

    sandbox.assert_no_lazy_private_vault();
}

#[cfg(unix)]
#[test]
fn argv0_managit_symlink_alias_works_identically() {
    use std::os::unix::fs::symlink;

    let sandbox = TempSandbox::new("managit-alias");
    let alias_path = sandbox.path().join("managit");
    symlink(env!("CARGO_BIN_EXE_manakit"), &alias_path).expect("create managit symlink");

    let ver_out = sandbox
        .cmd_for_bin(&alias_path)
        .arg("--version")
        .output()
        .expect("run managit --version");
    assert!(
        ver_out.status.success(),
        "managit --version failed:\n{}",
        combined_output(&ver_out)
    );
    let ver_text = String::from_utf8_lossy(&ver_out.stdout);
    let ver_trimmed = ver_text.trim();
    assert!(
        ver_trimmed.starts_with("manakit ") || ver_trimmed.starts_with("managit "),
        "unexpected managit --version output: {ver_trimmed:?}"
    );

    let check_out = sandbox
        .cmd_for_bin(&alias_path)
        .args(["check", "--root", env!("CARGO_MANIFEST_DIR")])
        .output()
        .expect("run managit check on repo root");
    assert!(
        check_out.status.success(),
        "managit check --root <repo> failed:\n{}",
        combined_output(&check_out)
    );

    sandbox.assert_no_lazy_private_vault();
}

#[test]
fn init_zh_scaffolds_checks_commits_on_main_without_creating_private_vault() {
    let sandbox = TempSandbox::new("init-zh");
    let target = sandbox.path().join("demo-zh");
    fs::create_dir_all(&target).expect("create empty target dir");

    let init_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            target.to_str().unwrap(),
            "--project-name",
            "DemoZh",
            "--project-type",
            "cli",
            "--project-description",
            "Chinese built-in template project",
            "--documentation-language",
            "zh",
            "--tech-stack",
            "Rust (std)",
            "--tech-stack-approved",
        ])
        .output()
        .expect("run manakit init zh");
    assert!(
        init_out.status.success(),
        "manakit init (zh) failed:\n{}",
        combined_output(&init_out)
    );

    for rel in [
        "AGENTS.md",
        "docs/project/overview.md",
        "docs/project/roadmap.md",
        "docs/project/current-state.md",
        "docs/workflow/sdd.md",
        "docs/workflow/git.md",
        "docs/.agent/handoff.md",
    ] {
        assert!(
            target.join(rel).is_file(),
            "expected scaffolded file `{rel}` in {}",
            target.display()
        );
    }

    let mut stray_tmpls = Vec::new();
    collect_tmpl_files(&target, &mut stray_tmpls);
    assert!(
        stray_tmpls.is_empty(),
        "rendered project must not contain unstripped .tmpl files: {stray_tmpls:?}"
    );

    let branch_out = sandbox
        .git_cmd(&target)
        .args(["branch", "--show-current"])
        .output()
        .expect("git branch --show-current");
    assert!(branch_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&branch_out.stdout).trim(),
        "main",
        "initialized repo must be on branch `main`"
    );

    let commit_out = sandbox
        .git_cmd(&target)
        .args(["log", "-1", "--pretty=%s"])
        .output()
        .expect("git log -1");
    assert!(
        commit_out.status.success(),
        "initial commit must exist:\n{}",
        combined_output(&commit_out)
    );
    assert_eq!(
        String::from_utf8_lossy(&commit_out.stdout).trim(),
        "chore: initialize repository"
    );

    let status_out = sandbox
        .git_cmd(&target)
        .args(["status", "--porcelain"])
        .output()
        .expect("git status --porcelain");
    assert!(status_out.status.success());
    assert!(
        String::from_utf8_lossy(&status_out.stdout)
            .trim()
            .is_empty(),
        "working tree must be clean after init commit, got:\n{}",
        String::from_utf8_lossy(&status_out.stdout)
    );

    let check_out = sandbox
        .manakit_cmd()
        .args(["check", "--root", target.to_str().unwrap()])
        .output()
        .expect("run manakit check on zh project");
    assert!(
        check_out.status.success(),
        "manakit check failed on freshly initialized zh project:\n{}",
        combined_output(&check_out)
    );

    sandbox.assert_no_lazy_private_vault();
}

#[test]
fn init_en_scaffolds_checks_commits_on_main_without_creating_private_vault() {
    let sandbox = TempSandbox::new("init-en");
    let target = sandbox.path().join("demo-en");
    fs::create_dir_all(&target).expect("create empty target dir");

    let init_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            target.to_str().unwrap(),
            "--project-name",
            "DemoEn",
            "--project-type",
            "library",
            "--project-description",
            "English built-in template project",
            "--documentation-language",
            "en",
            "--tech-stack",
            "Rust (std)",
            "--tech-stack-approved",
        ])
        .output()
        .expect("run manakit init en");
    assert!(
        init_out.status.success(),
        "manakit init (en) failed:\n{}",
        combined_output(&init_out)
    );

    assert!(target.join("AGENTS.md").is_file());
    assert!(target.join("docs/project/overview.md").is_file());

    let mut stray_tmpls = Vec::new();
    collect_tmpl_files(&target, &mut stray_tmpls);
    assert!(
        stray_tmpls.is_empty(),
        "rendered project must not contain .tmpl files: {stray_tmpls:?}"
    );

    let branch_out = sandbox
        .git_cmd(&target)
        .args(["branch", "--show-current"])
        .output()
        .expect("git branch --show-current");
    assert_eq!(String::from_utf8_lossy(&branch_out.stdout).trim(), "main");

    let commit_out = sandbox
        .git_cmd(&target)
        .args(["log", "-1", "--pretty=%s"])
        .output()
        .expect("git log -1");
    assert!(commit_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&commit_out.stdout).trim(),
        "chore: initialize repository"
    );

    let check_out = sandbox
        .manakit_cmd()
        .args(["check", "--root", target.to_str().unwrap()])
        .output()
        .expect("run manakit check on en project");
    assert!(
        check_out.status.success(),
        "manakit check failed on freshly initialized en project:\n{}",
        combined_output(&check_out)
    );

    sandbox.assert_no_lazy_private_vault();
}

#[test]
fn init_custom_language_defers_commit_until_finalize() {
    let sandbox = TempSandbox::new("init-ja-finalize");
    let target = sandbox.path().join("demo-ja");
    fs::create_dir_all(&target).expect("create empty target dir");

    let init_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            target.to_str().unwrap(),
            "--project-name",
            "DemoJa",
            "--project-type",
            "cli",
            "--project-description",
            "Japanese custom language project",
            "--documentation-language",
            "日本語",
            "--tech-stack",
            "Rust (std)",
            "--tech-stack-approved",
        ])
        .output()
        .expect("run manakit init with custom language");
    assert!(
        init_out.status.success(),
        "manakit init (日本語) failed:\n{}",
        combined_output(&init_out)
    );

    let init_combined = combined_output(&init_out);
    let compact: String = init_combined
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'' && *c != '`')
        .collect();
    assert!(
        compact.contains("localization_required:true")
            || compact.contains("localization_required=true"),
        "expected init output for non-built-in language to set localization_required: true, got:\n{init_combined}"
    );

    assert!(
        target.join("AGENTS.md").is_file(),
        "AGENTS.md must be scaffolded before finalize"
    );
    assert!(
        target.join(".git").exists(),
        "git repository should be initialized even when initial commit is deferred"
    );

    // Initial commit must be deferred until `manakit finalize`.
    let head_before = sandbox
        .git_cmd(&target)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .expect("git rev-parse HEAD before finalize");
    assert!(
        !head_before.status.success(),
        "initial commit must be deferred for custom language before finalize:\n{}",
        combined_output(&head_before)
    );

    sandbox.assert_no_lazy_private_vault();

    let finalize_out = sandbox
        .manakit_cmd()
        .args(["finalize", "--target", target.to_str().unwrap()])
        .output()
        .expect("run manakit finalize");
    assert!(
        finalize_out.status.success(),
        "manakit finalize failed:\n{}",
        combined_output(&finalize_out)
    );

    let branch_out = sandbox
        .git_cmd(&target)
        .args(["branch", "--show-current"])
        .output()
        .expect("git branch after finalize");
    assert_eq!(String::from_utf8_lossy(&branch_out.stdout).trim(), "main");

    let commit_out = sandbox
        .git_cmd(&target)
        .args(["log", "-1", "--pretty=%s"])
        .output()
        .expect("git log after finalize");
    assert!(
        commit_out.status.success(),
        "commit must exist after finalize:\n{}",
        combined_output(&commit_out)
    );
    assert_eq!(
        String::from_utf8_lossy(&commit_out.stdout).trim(),
        "chore: initialize repository"
    );

    let status_out = sandbox
        .git_cmd(&target)
        .args(["status", "--porcelain"])
        .output()
        .expect("git status after finalize");
    assert!(
        String::from_utf8_lossy(&status_out.stdout)
            .trim()
            .is_empty(),
        "working tree must be clean after finalize"
    );

    let check_out = sandbox
        .manakit_cmd()
        .args(["check", "--root", target.to_str().unwrap()])
        .output()
        .expect("run manakit check after finalize");
    assert!(
        check_out.status.success(),
        "manakit check failed after finalize:\n{}",
        combined_output(&check_out)
    );

    sandbox.assert_no_lazy_private_vault();
}

#[test]
fn init_flags_dry_run_no_git_init_no_initial_commit_and_allow_nonempty() {
    let sandbox = TempSandbox::new("init-flags");

    // 1. --dry-run writes nothing
    let dry_target = sandbox.path().join("dry-run");
    fs::create_dir_all(&dry_target).expect("create dry-run dir");
    let dry_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            dry_target.to_str().unwrap(),
            "--project-name",
            "DryProj",
            "--project-type",
            "cli",
            "--project-description",
            "Dry run test",
            "--documentation-language",
            "en",
            "--dry-run",
        ])
        .output()
        .expect("run manakit init --dry-run");
    assert!(
        dry_out.status.success(),
        "--dry-run failed:\n{}",
        combined_output(&dry_out)
    );
    assert!(!dry_target.join("AGENTS.md").exists());
    assert!(!dry_target.join(".git").exists());

    // 2. --no-git-init skips git initialization
    let no_git_target = sandbox.path().join("no-git");
    fs::create_dir_all(&no_git_target).expect("create no-git dir");
    let no_git_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            no_git_target.to_str().unwrap(),
            "--project-name",
            "NoGitProj",
            "--project-type",
            "cli",
            "--project-description",
            "No git init test",
            "--documentation-language",
            "en",
            "--no-git-init",
        ])
        .output()
        .expect("run manakit init --no-git-init");
    assert!(
        no_git_out.status.success(),
        "--no-git-init failed:\n{}",
        combined_output(&no_git_out)
    );
    assert!(no_git_target.join("AGENTS.md").is_file());
    assert!(!no_git_target.join(".git").exists());

    // 3. --no-initial-commit initializes git without committing
    let no_commit_target = sandbox.path().join("no-commit");
    fs::create_dir_all(&no_commit_target).expect("create no-commit dir");
    let no_commit_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            no_commit_target.to_str().unwrap(),
            "--project-name",
            "NoCommitProj",
            "--project-type",
            "cli",
            "--project-description",
            "No initial commit test",
            "--documentation-language",
            "en",
            "--no-initial-commit",
        ])
        .output()
        .expect("run manakit init --no-initial-commit");
    assert!(
        no_commit_out.status.success(),
        "--no-initial-commit failed:\n{}",
        combined_output(&no_commit_out)
    );
    assert!(no_commit_target.join(".git").exists());
    let head = sandbox
        .git_cmd(&no_commit_target)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .expect("git rev-parse HEAD");
    assert!(
        !head.status.success(),
        "--no-initial-commit must not create a commit"
    );

    // 4. Non-empty directory rejected without --allow-nonempty, allowed with it
    let nonempty_target = sandbox.path().join("nonempty");
    fs::create_dir_all(&nonempty_target).expect("create nonempty dir");
    fs::write(nonempty_target.join("existing.txt"), "keep me\n").expect("write marker");

    let rejected_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            nonempty_target.to_str().unwrap(),
            "--project-name",
            "NonEmptyProj",
            "--project-type",
            "cli",
            "--project-description",
            "Nonempty test",
            "--documentation-language",
            "en",
            "--no-git-init",
        ])
        .output()
        .expect("run manakit init on nonempty dir without flag");
    assert!(
        !rejected_out.status.success(),
        "init must reject non-empty directory unless --allow-nonempty is passed"
    );

    let allowed_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            nonempty_target.to_str().unwrap(),
            "--project-name",
            "NonEmptyProj",
            "--project-type",
            "cli",
            "--project-description",
            "Nonempty test",
            "--documentation-language",
            "en",
            "--no-git-init",
            "--allow-nonempty",
        ])
        .output()
        .expect("run manakit init --allow-nonempty");
    assert!(
        allowed_out.status.success(),
        "init --allow-nonempty failed:\n{}",
        combined_output(&allowed_out)
    );
    assert_eq!(
        fs::read_to_string(nonempty_target.join("existing.txt")).expect("read preserved file"),
        "keep me\n"
    );

    sandbox.assert_no_lazy_private_vault();
}

#[test]
fn remote_probe_inspects_local_repo_without_network() {
    let sandbox = TempSandbox::new("remote-probe");
    let target = sandbox.path().join("probe-repo");
    fs::create_dir_all(&target).expect("create probe target dir");

    let init_out = sandbox
        .manakit_cmd()
        .args([
            "init",
            "--target",
            target.to_str().unwrap(),
            "--project-name",
            "ProbeProj",
            "--project-type",
            "cli",
            "--project-description",
            "Remote probe offline test",
            "--documentation-language",
            "en",
        ])
        .output()
        .expect("init repo for remote probe");
    assert!(
        init_out.status.success(),
        "init failed:\n{}",
        combined_output(&init_out)
    );

    // Probe with no configured remote must succeed locally.
    let probe_no_remote = sandbox
        .manakit_cmd()
        .args(["remote", "probe", "--target", target.to_str().unwrap()])
        .output()
        .expect("run manakit remote probe without remote");
    assert!(
        probe_no_remote.status.success(),
        "remote probe failed on local repo without remote:\n{}",
        combined_output(&probe_no_remote)
    );
    assert!(
        !String::from_utf8_lossy(&probe_no_remote.stdout)
            .trim()
            .is_empty(),
        "remote probe must output local probe result"
    );

    // Configure an unreachable remote URL; probe must still succeed purely locally.
    let add_remote = sandbox
        .git_cmd(&target)
        .args([
            "remote",
            "add",
            "origin",
            "https://github.com/example-offline-org/example-offline-repo.git",
        ])
        .output()
        .expect("git remote add origin");
    assert!(add_remote.status.success());

    let probe_with_remote = sandbox
        .manakit_cmd()
        .args(["remote", "probe", "--target", target.to_str().unwrap()])
        .output()
        .expect("run manakit remote probe with offline remote");
    assert!(
        probe_with_remote.status.success(),
        "remote probe must not require network access:\n{}",
        combined_output(&probe_with_remote)
    );
    let probe_stdout = String::from_utf8_lossy(&probe_with_remote.stdout);
    assert!(
        probe_stdout.contains("example-offline-repo") || probe_stdout.contains("origin"),
        "expected remote probe output to reflect local git remote info, got:\n{probe_stdout}"
    );

    sandbox.assert_no_lazy_private_vault();
}
