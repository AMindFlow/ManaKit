//! Independent M3.5.2 integration test suite for Local Directory Governance & Zero Hardcoding:
//! - Unified `workspace_home` derivation & precedence (`3.1 / 3.2 / 3.3`, `MK-VAULT-004`, `MK-CLI-004`)
//! - `{{CODE_PATH}}` clean template rendering & `<codesktop_dir>/<slug>` default (`3.3`)
//! - Strict lazy on-demand non-creation invariant across all standard commands
//! - Private vault physical isolation, overlap hard gates, cloud-path & sync-marker rejection (`3.2`)
//! - `manakit attach` & `manakit adapter doctor` workspace/vault precedence (`3.1`, `MK-ADAPT-003`)
//! - Static zero-hardcoding hygiene scan across repository sources, templates, and tests
//!
//! Pure Rust `std` only (zero external test crates). Every test runs strictly inside an isolated
//! `/tmp/manakit-dir-gov-*` sandbox with overridden `HOME` and `COCO_HOME`.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MANAKIT_BIN: &str = env!("CARGO_BIN_EXE_manakit");
const DIR_PROJECTS: &str = "20 - 🚀 Projects";

static NEXT_SANDBOX_ID: AtomicU64 = AtomicU64::new(0);

// ============================================================================
// Isolated Sandbox & Helper Utilities
// ============================================================================

struct TestSandbox {
    root: PathBuf,
    home: PathBuf,
    coco_home: PathBuf,
}

impl TestSandbox {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = NEXT_SANDBOX_ID.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let base = PathBuf::from("/tmp")
            .canonicalize()
            .unwrap_or_else(|_| std::env::temp_dir());
        let root = base.join(format!("manakit-dir-gov-{label}-{pid}-{nanos}-{seq}"));
        let home = root.join("home");
        let coco_home = root.join("coco-home");
        fs::create_dir_all(&home).unwrap_or_else(|e| {
            panic!("failed to create sandbox home {}: {e}", home.display());
        });
        fs::create_dir_all(&coco_home).unwrap_or_else(|e| {
            panic!(
                "failed to create sandbox coco_home {}: {e}",
                coco_home.display()
            );
        });
        Self {
            root,
            home,
            coco_home,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn default_workspace(&self) -> PathBuf {
        self.home.join("Documents").join("CoCo")
    }

    fn legacy_codesktop(&self) -> PathBuf {
        self.home.join("Codesktop")
    }

    fn manakit_cmd(&self) -> Command {
        let mut cmd = Command::new(MANAKIT_BIN);
        cmd.current_dir(&self.root)
            .env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env_remove("COCO_WORKSPACE_HOME")
            .env_remove("COCO_VAULT_DIR")
            .env_remove("COCO_LOCAL_PRIVATE_VAULT_DIR")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("no-git-config"))
            .env("GIT_AUTHOR_NAME", "Directory Governance Test")
            .env("GIT_AUTHOR_EMAIL", "dir-gov-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Directory Governance Test")
            .env("GIT_COMMITTER_EMAIL", "dir-gov-test@example.invalid");
        cmd
    }

    fn run_manakit<I, S>(&self, args: I) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        cmd.args(args);
        run_cmd(cmd)
    }

    fn write_config_raw(&self, json: &str) {
        fs::create_dir_all(&self.coco_home).expect("create coco_home");
        fs::write(self.coco_home.join("config.json"), json).expect("write config.json");
    }

    fn write_config_paths(&self, entries: &[(&str, &Path)]) {
        let fields: Vec<String> = entries
            .iter()
            .map(|(k, v)| format!("\"{k}\":{}", json_quote(p(v))))
            .collect();
        self.write_config_raw(&format!("{{{}}}", fields.join(",")));
    }

    fn init_governed_repo(&self, rel: &str, name: &str) -> PathBuf {
        let repo = self.path(rel);
        self.run_manakit([
            "init",
            "--target",
            p(&repo),
            "--project-name",
            name,
            "--project-type",
            "cli",
            "--project-description",
            "Isolated directory governance fixture",
            "--documentation-language",
            "en",
            "--tech-stack",
            "Rust (std)",
            "--no-initial-commit",
        ])
        .assert_success("manakit init governed repo");
        repo
    }

    fn init_cloud_vault(&self, cloud: &Path) {
        self.run_manakit(["vault", "init", "--vault", p(cloud)])
            .assert_success("manakit vault init --vault");
    }

    fn assert_absent_workspace_leaves(&self, workspace: &Path, leaves: &[&str]) {
        for leaf in leaves {
            let candidate = workspace.join(leaf);
            assert!(
                !candidate.exists(),
                "lazy invariant violated: unexpected directory/file {}",
                candidate.display()
            );
        }
        assert!(
            !self.legacy_codesktop().exists(),
            "legacy ~/Codesktop must NEVER be created at {}",
            self.legacy_codesktop().display()
        );
    }
}

impl Drop for TestSandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct CmdResult {
    success: bool,
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CmdResult {
    fn combined(&self) -> String {
        format!(
            "exit={:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.code, self.stdout, self.stderr
        )
    }

    fn assert_success(&self, context: &str) {
        assert!(
            self.success,
            "{context} expected exit 0\n{}",
            self.combined()
        );
    }

    fn assert_failure(&self, context: &str) {
        assert!(
            !self.success,
            "{context} expected non-zero exit\n{}",
            self.combined()
        );
    }
}

fn run_cmd(mut cmd: Command) -> CmdResult {
    let output: Output = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn command {cmd:?}: {e}"));
    CmdResult {
        success: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn p(path: &Path) -> &str {
    path.to_str().expect("UTF-8 fixture path")
}

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn forbidden_personal_prefix() -> &'static str {
    concat!("/Users/", "master", "bee")
}

fn collect_relative_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, here: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        if !here.exists() {
            return;
        }
        let entries = fs::read_dir(here)
            .unwrap_or_else(|e| panic!("failed to read dir {}: {e}", here.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|e| panic!("failed to read entry: {e}"));
            let path = entry.path();
            if matches!(
                path.file_name().and_then(OsStr::to_str),
                Some(".git" | "target")
            ) {
                continue;
            }
            let meta = fs::symlink_metadata(&path)
                .unwrap_or_else(|e| panic!("lstat failed for {}: {e}", path.display()));
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                walk(root, &path, out);
            } else if meta.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .expect("strip_prefix failed")
                    .to_path_buf();
                let bytes = fs::read(&path)
                    .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
                out.insert(rel, bytes);
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}

fn read_toml_binding(repo: &Path, key: &str) -> String {
    let text = fs::read_to_string(repo.join("manakit.toml"))
        .unwrap_or_else(|e| panic!("failed to read {}/manakit.toml: {e}", repo.display()));
    text.lines()
        .find_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
        })
        .unwrap_or_else(|| panic!("missing key '{key}' in manakit.toml:\n{text}"))
}

fn assert_rendered_project(
    sb: &TestSandbox,
    vault_root: &Path,
    slug: &str,
    expected_code_path: &Path,
    is_private: bool,
) {
    let project_dir = vault_root.join(DIR_PROJECTS).join(slug);
    assert!(
        project_dir.is_dir(),
        "expected rendered project directory {}",
        project_dir.display()
    );

    let rendered = collect_relative_files(&project_dir);
    assert!(
        !rendered.is_empty(),
        "expected scaffolded files inside {}",
        project_dir.display()
    );

    let legacy_codesktop_slug = sb.legacy_codesktop().join(slug);
    let legacy_codesktop_str = p(&legacy_codesktop_slug);
    let personal = forbidden_personal_prefix();

    for (rel, bytes) in &rendered {
        assert_ne!(
            rel.extension().and_then(OsStr::to_str),
            Some("tmpl"),
            "leftover .tmpl file in rendered project: {}",
            rel.display()
        );
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains("{{PROJECT_NAME}}"),
            "unrendered {{{{PROJECT_NAME}}}} in {}",
            rel.display()
        );
        assert!(
            !text.contains("{{CODE_PATH}}"),
            "unrendered {{{{CODE_PATH}}}} in {}",
            rel.display()
        );
        assert!(
            !text.contains(personal),
            "hardcoded personal path prefix found in {}",
            rel.display()
        );
        assert!(
            !text.contains(legacy_codesktop_str),
            "legacy home Codesktop/{slug} leaked into {}:\n{text}",
            rel.display()
        );
    }

    let expected_code_str = p(expected_code_path);
    let readme =
        fs::read_to_string(project_dir.join("README.md")).expect("read rendered README.md");
    assert!(
        readme.contains(&format!("`{expected_code_str}`")),
        "expected README.md to contain `{expected_code_str}`:\n{readme}"
    );

    let quoted_code_str = format!("'{}'", expected_code_str.replace('\'', "'\\''"));
    let current = fs::read_to_string(project_dir.join("handoffs/CURRENT.md"))
        .expect("read rendered handoffs/CURRENT.md");
    assert!(
        current.contains(&format!("cd {quoted_code_str}")),
        "expected handoffs/CURRENT.md to contain `cd {quoted_code_str}`:\n{current}"
    );

    if is_private {
        assert!(
            readme.contains("privacy_tier: LOCAL_ONLY") && !readme.contains("cloud-ok"),
            "private README.md must declare LOCAL_ONLY without cloud-ok:\n{readme}"
        );
        assert!(
            current.contains("privacy_tier: LOCAL_ONLY") && !current.contains("cloud-ok"),
            "private handoffs/CURRENT.md must declare LOCAL_ONLY without cloud-ok:\n{current}"
        );
    } else {
        assert!(
            readme.contains("privacy_tier: cloud-ok"),
            "cloud README.md must declare cloud-ok:\n{readme}"
        );
        assert!(
            current.contains("privacy_tier: cloud-ok"),
            "cloud handoffs/CURRENT.md must declare cloud-ok:\n{current}"
        );
    }

    let mut check_args = vec!["vault", "check", "--root", p(vault_root), "--strict"];
    if is_private {
        check_args.push("--allow-local-only");
    }
    sb.run_manakit(check_args)
        .assert_success("manakit vault check --strict on rendered project");
}

// ============================================================================
// 1. Unified `workspace_home` Derivation & Precedence (3.1 / 3.2 / 3.3)
// ============================================================================

#[test]
fn workspace_home_default_derives_cloud_vault_and_codesktop_lazily() {
    let sb = TestSandbox::new("ws-default");
    let ws = sb.default_workspace();
    let cloud = ws.join("Cloud");
    let private = ws.join("Vault");

    sb.run_manakit(["vault", "init", "--new-project", "demo"])
        .assert_success("default workspace cloud init");

    assert_rendered_project(&sb, &cloud, "demo", &ws.join("Codesktop/demo"), false);
    sb.assert_absent_workspace_leaves(&ws, &["Vault", "Codesktop", "Cleanroom"]);

    let cloud_before = collect_relative_files(&cloud);

    sb.run_manakit(["vault", "init", "--new-private-project", "sec"])
        .assert_success("default workspace private init");

    assert_rendered_project(&sb, &private, "sec", &ws.join("Codesktop/sec"), true);
    assert_eq!(
        collect_relative_files(&cloud),
        cloud_before,
        "private project init must write zero bytes to default Cloud vault"
    );
    sb.assert_absent_workspace_leaves(&ws, &["Codesktop", "Cleanroom"]);
}

#[test]
fn workspace_home_full_precedence_cli_beats_env_beats_config_beats_default() {
    for mode in [
        "default",
        "config",
        "env",
        "cli",
        "empty-env-falls-to-config",
    ] {
        let sb = TestSandbox::new(&format!("ws-prec-{mode}"));
        let default_ws = sb.default_workspace();
        let config_ws = sb.path("config-ws");
        let env_ws = sb.path("env-ws");
        let cli_ws = sb.path("cli-ws");

        if mode != "default" {
            sb.write_config_paths(&[("workspace_home", &config_ws)]);
        }

        let expected_ws = match mode {
            "default" => &default_ws,
            "config" | "empty-env-falls-to-config" => &config_ws,
            "env" => &env_ws,
            "cli" => &cli_ws,
            _ => unreachable!(),
        };

        for (flag, slug, is_private) in [
            ("--new-project", "demo", false),
            ("--new-private-project", "sec", true),
        ] {
            let mut cmd = sb.manakit_cmd();
            cmd.args(["vault", "init", flag, slug]);
            match mode {
                "env" => {
                    cmd.env("COCO_WORKSPACE_HOME", &env_ws);
                }
                "cli" => {
                    cmd.env("COCO_WORKSPACE_HOME", &env_ws);
                    cmd.args(["--workspace-home", p(&cli_ws)]);
                }
                "empty-env-falls-to-config" => {
                    cmd.env("COCO_WORKSPACE_HOME", "");
                }
                _ => {}
            }
            run_cmd(cmd).assert_success(&format!("vault init {flag} under mode {mode}"));
            let target_vault = if is_private {
                expected_ws.join("Vault")
            } else {
                expected_ws.join("Cloud")
            };
            assert_rendered_project(
                &sb,
                &target_vault,
                slug,
                &expected_ws.join("Codesktop").join(slug),
                is_private,
            );
        }

        sb.assert_absent_workspace_leaves(expected_ws, &["Codesktop", "Cleanroom"]);
        if mode != "default" {
            assert!(
                !default_ws.exists(),
                "default workspace must not be created under {mode}"
            );
        }
        if matches!(mode, "env" | "cli") {
            assert!(
                !config_ws.exists(),
                "config workspace must not be created under {mode}"
            );
        }
        if mode == "cli" {
            assert!(
                !env_ws.exists(),
                "env workspace must not be created when CLI wins"
            );
        }
    }
}

#[test]
fn workspace_home_override_rederives_stored_default_leaves_and_preserves_custom_overrides() {
    for override_mode in ["env", "cli"] {
        for scenario in [
            "explicit-old-defaults",
            "implicit-home-defaults",
            "mixed",
            "all-custom",
        ] {
            let sb = TestSandbox::new(&format!("rederive-{override_mode}-{scenario}"));
            let old_ws = if scenario == "implicit-home-defaults" {
                sb.default_workspace()
            } else {
                sb.path("old-workspace")
            };
            let new_ws = sb.path("new-workspace");
            let custom_cloud = sb.path("custom-cloud");
            let custom_private = sb.path("custom-private");
            let custom_code = sb.path("custom-code");
            let custom_clean = sb.path("custom-clean");

            match scenario {
                "explicit-old-defaults" => {
                    sb.write_config_paths(&[
                        ("workspace_home", &old_ws),
                        ("vault_path", &old_ws.join("Cloud")),
                        ("local_private_vault_path", &old_ws.join("Vault")),
                        ("codesktop_dir", &old_ws.join("Codesktop")),
                        ("cleanroom_dir", &old_ws.join("Cleanroom")),
                    ]);
                }
                "implicit-home-defaults" => {
                    // workspace_home omitted in config.json (defaults to ~/Documents/CoCo),
                    // while leaf paths store tilde defaults from that earlier workspace_home.
                    sb.write_config_paths(&[
                        ("vault_path", Path::new("~/Documents/CoCo/Cloud")),
                        (
                            "local_private_vault_path",
                            Path::new("~/Documents/CoCo/Vault"),
                        ),
                        ("codesktop_dir", Path::new("~/Documents/CoCo/Codesktop")),
                        ("cleanroom_dir", Path::new("~/Documents/CoCo/Cleanroom")),
                    ]);
                }
                "mixed" => {
                    sb.write_config_paths(&[
                        ("workspace_home", &old_ws),
                        ("vault_path", &custom_cloud),
                        ("local_private_vault_path", &old_ws.join("Vault")),
                        ("codesktop_dir", &custom_code),
                        ("cleanroom_dir", &old_ws.join("Cleanroom")),
                    ]);
                }
                "all-custom" => {
                    sb.write_config_paths(&[
                        ("workspace_home", &old_ws),
                        ("vault_path", &custom_cloud),
                        ("local_private_vault_path", &custom_private),
                        ("codesktop_dir", &custom_code),
                        ("cleanroom_dir", &custom_clean),
                    ]);
                }
                _ => unreachable!(),
            }

            let expected_cloud = match scenario {
                "mixed" | "all-custom" => custom_cloud.clone(),
                _ => new_ws.join("Cloud"),
            };
            let expected_private = match scenario {
                "all-custom" => custom_private.clone(),
                _ => new_ws.join("Vault"),
            };
            let expected_code = match scenario {
                "mixed" | "all-custom" => custom_code.clone(),
                _ => new_ws.join("Codesktop"),
            };

            for (flag, slug) in [("--new-project", "demo"), ("--new-private-project", "sec")] {
                let mut cmd = sb.manakit_cmd();
                cmd.args(["vault", "init", flag, slug]);
                if override_mode == "env" {
                    cmd.env("COCO_WORKSPACE_HOME", &new_ws);
                } else {
                    cmd.args(["--workspace-home", p(&new_ws)]);
                }
                run_cmd(cmd).assert_success(&format!(
                    "vault init {flag} under {override_mode}/{scenario}"
                ));
            }

            assert_rendered_project(
                &sb,
                &expected_cloud,
                "demo",
                &expected_code.join("demo"),
                false,
            );
            assert_rendered_project(
                &sb,
                &expected_private,
                "sec",
                &expected_code.join("sec"),
                true,
            );
            assert!(
                !old_ws.exists(),
                "old workspace must remain uncreated under {override_mode}/{scenario}"
            );
            assert!(
                !expected_code.exists()
                    && !custom_clean.exists()
                    && !new_ws.join("Cleanroom").exists(),
                "codesktop/cleanroom must never be materialized under {override_mode}/{scenario}"
            );
        }
    }
}

#[test]
fn cli_explicit_vault_private_vault_and_code_path_beat_config_and_workspace_overrides() {
    let sb = TestSandbox::new("cli-highest-prec");
    let cfg_ws = sb.path("cfg-ws");
    let cfg_cloud = sb.path("cfg-cloud");
    let cfg_priv = sb.path("cfg-priv");
    let cfg_code = sb.path("cfg-code");
    let cfg_clean = sb.path("cfg-clean");
    let env_ws = sb.path("env-ws");
    let cli_ws = sb.path("cli-ws");
    let cli_cloud = sb.path("cli-cloud");
    let cli_priv = sb.path("cli-priv");
    let cli_demo_code = sb.path("cli-code/demo-repo");
    let cli_sec_code = sb.path("cli-code/sec-repo");

    sb.write_config_paths(&[
        ("workspace_home", &cfg_ws),
        ("vault_path", &cfg_cloud),
        ("local_private_vault_path", &cfg_priv),
        ("codesktop_dir", &cfg_code),
        ("cleanroom_dir", &cfg_clean),
    ]);

    let mut cmd_cloud = sb.manakit_cmd();
    cmd_cloud.env("COCO_WORKSPACE_HOME", &env_ws).args([
        "vault",
        "init",
        "--workspace-home",
        p(&cli_ws),
        "--vault",
        p(&cli_cloud),
        "--private-vault",
        p(&cli_priv),
        "--new-project",
        "demo",
        "--code-path",
        p(&cli_demo_code),
    ]);
    run_cmd(cmd_cloud).assert_success("CLI --vault/--code-path precedence");

    assert_rendered_project(&sb, &cli_cloud, "demo", &cli_demo_code, false);
    for untouched in [
        &cfg_ws,
        &cfg_cloud,
        &cfg_priv,
        &cfg_code,
        &cfg_clean,
        &env_ws,
        &cli_ws,
        &cli_priv,
        &cli_demo_code,
    ] {
        assert!(
            !untouched.exists(),
            "overridden/lazy path must not be created: {}",
            untouched.display()
        );
    }

    let cloud_before = collect_relative_files(&cli_cloud);
    let mut cmd_priv = sb.manakit_cmd();
    cmd_priv.env("COCO_WORKSPACE_HOME", &env_ws).args([
        "vault",
        "init",
        "--workspace-home",
        p(&cli_ws),
        "--vault",
        p(&cli_cloud),
        "--private-vault",
        p(&cli_priv),
        "--new-private-project",
        "sec",
        "--code-path",
        p(&cli_sec_code),
    ]);
    run_cmd(cmd_priv).assert_success("CLI --private-vault/--code-path precedence");

    assert_rendered_project(&sb, &cli_priv, "sec", &cli_sec_code, true);
    assert_eq!(collect_relative_files(&cli_cloud), cloud_before);
    for untouched in [
        &cfg_ws,
        &cfg_cloud,
        &cfg_priv,
        &cfg_code,
        &cfg_clean,
        &env_ws,
        &cli_ws,
        &cli_sec_code,
    ] {
        assert!(
            !untouched.exists(),
            "overridden/lazy path must not be created: {}",
            untouched.display()
        );
    }
}

#[test]
fn absent_or_empty_coco_home_reads_default_control_dir_and_expands_tildes() {
    for empty_coco_home in [false, true] {
        let sb = TestSandbox::new(if empty_coco_home {
            "coco-empty"
        } else {
            "coco-unset"
        });
        let default_ctrl = sb.home.join(".agents/.coco");
        fs::create_dir_all(&default_ctrl).unwrap();
        let ws = sb.home.join("custom ws with spaces");
        fs::write(
            default_ctrl.join("config.json"),
            r#"{"schema_version":1,"extra":{"ok":true},"workspace_home":"~/custom ws with spaces"}"#,
        )
        .unwrap();

        let mut cmd = sb.manakit_cmd();
        if empty_coco_home {
            cmd.env("COCO_HOME", "");
        } else {
            cmd.env_remove("COCO_HOME");
        }
        cmd.args(["vault", "init", "--new-project", "demo"]);
        run_cmd(cmd)
            .assert_success("default ~/.agents/.coco/config.json lookup with tilde & extra keys");

        assert_rendered_project(
            &sb,
            &ws.join("Cloud"),
            "demo",
            &ws.join("Codesktop/demo"),
            false,
        );
        sb.assert_absent_workspace_leaves(&ws, &["Vault", "Codesktop", "Cleanroom"]);
        assert!(!sb.default_workspace().exists());
    }

    // Verify tilde expansion for env/CLI workspace_home and config leaf paths + same-workspace preservation.
    for same_override in [false, true] {
        let sb = TestSandbox::new(if same_override {
            "tilde-same"
        } else {
            "tilde-plain"
        });
        sb.write_config_paths(&[
            ("workspace_home", Path::new("~/ws-tilde")),
            ("vault_path", Path::new("~/cloud-tilde")),
            ("local_private_vault_path", Path::new("~/priv-tilde")),
            ("codesktop_dir", Path::new("~/code-tilde")),
            ("cleanroom_dir", Path::new("~/clean-tilde")),
        ]);
        for (flag, slug, leaf_dir, is_private) in [
            ("--new-project", "demo", "cloud-tilde", false),
            ("--new-private-project", "sec", "priv-tilde", true),
        ] {
            let mut cmd = sb.manakit_cmd();
            cmd.args(["vault", "init", flag, slug]);
            if same_override {
                cmd.args(["--workspace-home", p(&sb.home.join("ws-tilde"))]);
            }
            run_cmd(cmd).assert_success("tilde leaf config expansion");
            assert_rendered_project(
                &sb,
                &sb.home.join(leaf_dir),
                slug,
                &sb.home.join("code-tilde").join(slug),
                is_private,
            );
        }
        assert!(!sb.home.join("ws-tilde").exists());
        assert!(!sb.home.join("code-tilde").exists());
        assert!(!sb.home.join("clean-tilde").exists());
    }
}

#[test]
fn invalid_config_json_fields_and_malformed_json_fail_closed_before_writes() {
    // Empty object {} is valid and uses defaults.
    let sb_ok = TestSandbox::new("cfg-empty-obj");
    sb_ok.write_config_raw("{}");
    sb_ok
        .run_manakit(["vault", "init", "--new-project", "demo"])
        .assert_success("empty JSON object config.json");
    assert_rendered_project(
        &sb_ok,
        &sb_ok.default_workspace().join("Cloud"),
        "demo",
        &sb_ok.default_workspace().join("Codesktop/demo"),
        false,
    );

    // Every known key rejects null, numbers, booleans, arrays, objects, empty, and whitespace-only strings.
    let known_keys = [
        "workspace_home",
        "vault_path",
        "local_private_vault_path",
        "codesktop_dir",
        "cleanroom_dir",
    ];
    let bad_values = [
        "null", "0", "42", "true", "false", "[]", "{}", "\"\"", "\"   \"",
    ];

    let sb = TestSandbox::new("cfg-bad-fields");
    let repo = sb.init_governed_repo("repo", "demo");
    let explicit_cloud = sb.path("explicit-cloud");
    sb.init_cloud_vault(&explicit_cloud);
    let baseline = collect_relative_files(&sb.root);

    for key in known_keys {
        for value in bad_values {
            sb.write_config_raw(&format!("{{\"{key}\":{value}}}"));

            sb.run_manakit(["vault", "init", "--new-project", "demo"])
                .assert_failure(&format!("vault init must fail closed on {key}={value}"));
            sb.run_manakit([
                "attach",
                "--repo",
                p(&repo),
                "--project-slug",
                "demo",
                "--vault",
                p(&explicit_cloud),
            ])
            .assert_failure(&format!("attach must fail closed on {key}={value}"));

            assert!(!sb.default_workspace().exists());
            let mut after = collect_relative_files(&sb.root);
            after.remove(Path::new("coco-home/config.json"));
            assert_eq!(
                after, baseline,
                "invalid {key}={value} caused unexpected writes"
            );
        }
    }

    // Malformed JSON, non-object JSON roots, and duplicate keys fail closed with zero writes.
    let bad_docs = [
        "{not-json",
        "[]",
        "\"string\"",
        "123",
        "null",
        r#"{"vault_path":"/a","vault_path":"/b"}"#,
    ];
    for doc in bad_docs {
        let sb = TestSandbox::new("cfg-malformed");
        sb.write_config_raw(doc);
        sb.run_manakit(["vault", "init", "--new-project", "demo"])
            .assert_failure(&format!("vault init must reject malformed config: {doc}"));
        assert!(
            !sb.default_workspace().exists(),
            "malformed config {doc} must not create workspace directories"
        );
    }
}

// ============================================================================
// 2. `{{CODE_PATH}}` Clean Template Rendering & `<codesktop_dir>/<slug>` (3.3)
// ============================================================================

#[test]
fn code_path_template_rendering_default_configured_and_explicit_cloud_and_private() {
    let sb = TestSandbox::new("code-path-render");
    let ws = sb.default_workspace();
    let cloud = ws.join("Cloud");

    // 1. Default workspace_home -> <workspace_home>/Codesktop/demo (not legacy home Codesktop).
    sb.run_manakit(["vault", "init", "--new-project", "demo"])
        .assert_success("vault init --new-project demo (default codesktop_dir)");

    // Inspect _template files themselves for clean {{CODE_PATH}} and zero hardcoding.
    let tpl_readme =
        fs::read_to_string(cloud.join(DIR_PROJECTS).join("_template/README.md")).unwrap();
    let tpl_current = fs::read_to_string(
        cloud
            .join(DIR_PROJECTS)
            .join("_template/handoffs/CURRENT.md"),
    )
    .unwrap();
    for (name, content) in [
        ("_template/README.md", &tpl_readme),
        ("_template/handoffs/CURRENT.md", &tpl_current),
    ] {
        assert!(
            content.contains("{{CODE_PATH}}"),
            "{name} must use {{{{CODE_PATH}}}} placeholder:\n{content}"
        );
        assert!(
            !content.contains(forbidden_personal_prefix()),
            "{name} must not contain hardcoded personal prefix:\n{content}"
        );
        assert!(
            !content.contains(concat!("$HOME", "/Codesktop")),
            "{name} must not contain legacy home Codesktop path:\n{content}"
        );
    }

    assert_rendered_project(&sb, &cloud, "demo", &ws.join("Codesktop/demo"), false);
    assert!(!ws.join("Codesktop").exists());
    assert!(!sb.legacy_codesktop().exists());

    // 2. Explicit --code-path /tmp/.../custom-repo on cloud project.
    let custom_repo = sb.path("custom-repo");
    sb.run_manakit([
        "vault",
        "init",
        "--new-project",
        "demo-explicit",
        "--code-path",
        p(&custom_repo),
    ])
    .assert_success("vault init --new-project demo-explicit --code-path");
    assert_rendered_project(&sb, &cloud, "demo-explicit", &custom_repo, false);
    assert!(
        !custom_repo.exists(),
        "--code-path must not create the code repo directory"
    );

    // 3. Configured codesktop_dir in config.json for both cloud and private projects.
    let cfg_code = sb.path("my-codesktop");
    sb.write_config_paths(&[("codesktop_dir", &cfg_code)]);

    sb.run_manakit(["vault", "init", "--new-project", "demo-cfg"])
        .assert_success("vault init --new-project demo-cfg with configured codesktop_dir");
    assert_rendered_project(&sb, &cloud, "demo-cfg", &cfg_code.join("demo-cfg"), false);

    sb.run_manakit(["vault", "init", "--new-private-project", "sec"])
        .assert_success("vault init --new-private-project sec with configured codesktop_dir");
    assert_rendered_project(&sb, &ws.join("Vault"), "sec", &cfg_code.join("sec"), true);

    // 4. Explicit --code-path on --new-private-project.
    let custom_sec_repo = sb.path("custom-sec-repo");
    sb.run_manakit([
        "vault",
        "init",
        "--new-private-project",
        "sec-explicit",
        "--code-path",
        p(&custom_sec_repo),
    ])
    .assert_success("vault init --new-private-project sec-explicit --code-path");
    assert_rendered_project(
        &sb,
        &ws.join("Vault"),
        "sec-explicit",
        &custom_sec_repo,
        true,
    );
    assert!(!cfg_code.exists() && !custom_sec_repo.exists());
}

// ============================================================================
// 3. Strict Lazy On-Demand Non-Creation Invariant
// ============================================================================

#[test]
fn lazy_non_creation_invariant_across_all_standard_commands_and_explicit_vault() {
    for with_config in [false, true] {
        let sb = TestSandbox::new(if with_config {
            "lazy-cfg"
        } else {
            "lazy-default"
        });
        let default_ws = sb.default_workspace();
        let cfg_ws = sb.path("cfg-ws");
        let cfg_cloud = sb.path("cfg-cloud");
        let cfg_priv = sb.path("cfg-priv");
        let cfg_code = sb.path("cfg-code");
        let cfg_clean = sb.path("cfg-clean");

        if with_config {
            sb.write_config_paths(&[
                ("workspace_home", &cfg_ws),
                ("vault_path", &cfg_cloud),
                ("local_private_vault_path", &cfg_priv),
                ("codesktop_dir", &cfg_code),
                ("cleanroom_dir", &cfg_clean),
            ]);
        }

        let assert_all_untouched = |step: &str| {
            sb.assert_absent_workspace_leaves(
                &default_ws,
                &["Cloud", "Vault", "Codesktop", "Cleanroom"],
            );
            for path in [&cfg_ws, &cfg_cloud, &cfg_priv, &cfg_code, &cfg_clean] {
                assert!(
                    !path.exists(),
                    "after {step}: must not pre-create {}",
                    path.display()
                );
            }
        };

        // 1. manakit init
        let repo = sb.init_governed_repo("repo", "demo");
        assert_all_untouched("manakit init");

        // 2. manakit check
        sb.run_manakit(["check", "--root", p(&repo)])
            .assert_success("manakit check");
        assert_all_untouched("manakit check");

        // 3. manakit conventions install / list / verify
        sb.run_manakit(["conventions", "install"])
            .assert_success("manakit conventions install");
        sb.run_manakit(["conventions", "list"])
            .assert_success("manakit conventions list");
        sb.run_manakit(["conventions", "verify"])
            .assert_success("manakit conventions verify");
        assert_all_untouched("manakit conventions");

        // 4. manakit vault init (base against explicit --vault)
        let explicit_vault = sb.path("explicit-cloud");
        sb.run_manakit(["vault", "init", "--vault", p(&explicit_vault)])
            .assert_success("manakit vault init --vault <explicit>");
        assert_all_untouched("manakit vault init (base explicit)");

        // 5. manakit vault init --new-project against explicit --vault
        sb.run_manakit([
            "vault",
            "init",
            "--vault",
            p(&explicit_vault),
            "--new-project",
            "demo",
        ])
        .assert_success("manakit vault init --vault <explicit> --new-project demo");
        assert_all_untouched("manakit vault init --new-project (explicit)");

        // 6. manakit vault check --strict
        sb.run_manakit(["vault", "check", "--root", p(&explicit_vault), "--strict"])
            .assert_success("manakit vault check --strict");
        assert_all_untouched("manakit vault check");

        // 7. manakit attach (cloud-ok against explicit --vault)
        sb.run_manakit([
            "attach",
            "--repo",
            p(&repo),
            "--project-slug",
            "demo",
            "--vault",
            p(&explicit_vault),
            "--privacy-tier",
            "cloud-ok",
        ])
        .assert_success("manakit attach cloud-ok");
        assert_all_untouched("manakit attach cloud-ok");
    }

    // Base `manakit vault init` without --vault creates ONLY Cloud, never Vault/Codesktop/Cleanroom.
    let sb = TestSandbox::new("lazy-base-default");
    sb.run_manakit(["vault", "init"])
        .assert_success("base vault init without --vault");
    assert!(sb.default_workspace().join("Cloud/AGENTS.md").is_file());
    sb.assert_absent_workspace_leaves(
        &sb.default_workspace(),
        &["Vault", "Codesktop", "Cleanroom"],
    );
}

// ============================================================================
// 4. Private Vault Isolation & Overlap Hard Gates (3.2)
// ============================================================================

#[test]
fn private_project_lazily_creates_default_or_configured_vault_with_zero_cloud_writes() {
    for configured in [false, true] {
        let sb = TestSandbox::new(if configured {
            "priv-lazy-cfg"
        } else {
            "priv-lazy-def"
        });
        let ws = sb.default_workspace();
        let cloud = ws.join("Cloud");
        let expected_private = if configured {
            let p = sb.path("custom-private-vault");
            sb.write_config_paths(&[("local_private_vault_path", &p)]);
            p
        } else {
            ws.join("Vault")
        };

        sb.run_manakit(["vault", "init"])
            .assert_success("init default cloud vault");
        assert!(!expected_private.exists());
        let cloud_before = collect_relative_files(&cloud);

        sb.run_manakit(["vault", "init", "--new-private-project", "sec"])
            .assert_success("lazy private project init");

        assert!(expected_private.join("AGENTS.md").is_file());
        assert_rendered_project(
            &sb,
            &expected_private,
            "sec",
            &ws.join("Codesktop/sec"),
            true,
        );
        assert_eq!(
            collect_relative_files(&cloud),
            cloud_before,
            "private project init must not modify Cloud vault"
        );
        sb.assert_absent_workspace_leaves(&ws, &["Codesktop", "Cleanroom"]);
    }
}

#[test]
fn cloud_init_rejects_overlap_with_declared_private_vaults_before_creating_anything() {
    for source in ["default", "configured", "explicit"] {
        let sb = TestSandbox::new("cloud-private-overlap");
        let private = match source {
            "default" => sb.default_workspace().join("Vault"),
            "configured" => {
                let path = sb.path("custom/private");
                sb.write_config_paths(&[("local_private_vault_path", &path)]);
                path
            }
            _ => sb.path("explicit/private"),
        };
        for root in [
            private.clone(),
            private.join("child"),
            private.parent().unwrap().to_path_buf(),
        ] {
            let before = collect_relative_files(&sb.root);
            let mut cmd = sb.manakit_cmd();
            cmd.args([
                "vault",
                "init",
                "--vault",
                p(&root),
                "--new-project",
                "demo",
            ]);
            if source == "explicit" {
                cmd.args(["--private-vault", p(&private)]);
            }
            run_cmd(cmd).assert_failure("cloud init must not overlap private vault");
            assert_eq!(collect_relative_files(&sb.root), before);
            assert!(
                !root.exists(),
                "must not create an overlapping cloud directory"
            );
            assert!(!private.exists(), "must not create the private vault");
        }
    }
}

#[test]
fn private_vault_rejects_overlaps_with_explicit_configured_and_default_cloud_vaults() {
    // Part A: Explicit --vault AND configured config.json["vault_path"] overlaps (equal/child/parent).
    for case in [
        "main-equal",
        "main-child",
        "main-parent",
        "configured-equal",
        "configured-child",
        "configured-parent",
    ] {
        let sb = TestSandbox::new(&format!("overlap-{case}"));
        let main_cloud = sb.path("main-parent/Cloud");
        let configured_cloud = sb.path("cfg-parent/Cloud");
        sb.init_cloud_vault(&main_cloud);
        sb.init_cloud_vault(&configured_cloud);
        sb.write_config_paths(&[("vault_path", &configured_cloud)]);

        let bad_private = match case {
            "main-equal" => main_cloud.clone(),
            "main-child" => main_cloud.join("nested-private"),
            "main-parent" => main_cloud.parent().unwrap().to_path_buf(),
            "configured-equal" => configured_cloud.clone(),
            "configured-child" => configured_cloud.join("nested-private"),
            "configured-parent" => configured_cloud.parent().unwrap().to_path_buf(),
            _ => unreachable!(),
        };

        let repo = sb.init_governed_repo("repo", "sec");
        let before = collect_relative_files(&sb.root);

        sb.run_manakit([
            "vault",
            "init",
            "--vault",
            p(&main_cloud),
            "--private-vault",
            p(&bad_private),
            "--new-private-project",
            "sec",
        ])
        .assert_failure(&format!("vault init must reject private overlap ({case})"));
        assert_eq!(
            collect_relative_files(&sb.root),
            before,
            "rejected vault init modified disk for {case}"
        );

        sb.run_manakit([
            "attach",
            "--repo",
            p(&repo),
            "--project-slug",
            "sec",
            "--vault",
            p(&main_cloud),
            "--private-vault",
            p(&bad_private),
            "--privacy-tier",
            "LOCAL_ONLY",
        ])
        .assert_failure(&format!("attach must reject private overlap ({case})"));
        assert_eq!(
            collect_relative_files(&sb.root),
            before,
            "rejected attach modified disk for {case}"
        );
    }

    // Part B: Overlap with DEFAULT <workspace_home>/Cloud (even when config.json is absent AND
    // --vault points somewhere else, AND even when <workspace_home>/Cloud does not exist yet!).
    for ws_mode in ["default-ws", "cli-ws", "env-ws"] {
        for rel in ["equal", "child", "parent"] {
            let sb = TestSandbox::new(&format!("overlap-def-{ws_mode}-{rel}"));
            let unrelated_cloud = sb.path("unrelated-cloud");
            sb.init_cloud_vault(&unrelated_cloud);
            let ws = if ws_mode == "default-ws" {
                sb.default_workspace()
            } else {
                sb.path("override-ws")
            };
            let bad_private = match rel {
                "equal" => ws.join("Cloud"),
                "child" => ws.join("Cloud/sub"),
                "parent" => ws.clone(),
                _ => unreachable!(),
            };
            let repo = sb.init_governed_repo("repo", "sec");
            let before = collect_relative_files(&sb.root);

            let mut cmd_init = sb.manakit_cmd();
            cmd_init.args([
                "vault",
                "init",
                "--vault",
                p(&unrelated_cloud),
                "--private-vault",
                p(&bad_private),
                "--new-private-project",
                "sec",
            ]);
            if ws_mode == "cli-ws" {
                cmd_init.args(["--workspace-home", p(&ws)]);
            } else if ws_mode == "env-ws" {
                cmd_init.env("COCO_WORKSPACE_HOME", &ws);
            }
            run_cmd(cmd_init).assert_failure(&format!(
                "vault init must reject default Cloud overlap ({ws_mode}/{rel})"
            ));
            assert_eq!(collect_relative_files(&sb.root), before);

            let mut cmd_attach = sb.manakit_cmd();
            cmd_attach.args([
                "attach",
                "--repo",
                p(&repo),
                "--project-slug",
                "sec",
                "--vault",
                p(&unrelated_cloud),
                "--private-vault",
                p(&bad_private),
                "--privacy-tier",
                "LOCAL_ONLY",
            ]);
            if ws_mode == "cli-ws" {
                cmd_attach.args(["--workspace-home", p(&ws)]);
            } else if ws_mode == "env-ws" {
                cmd_attach.env("COCO_WORKSPACE_HOME", &ws);
            }
            run_cmd(cmd_attach).assert_failure(&format!(
                "attach must reject default Cloud overlap ({ws_mode}/{rel})"
            ));
            assert_eq!(collect_relative_files(&sb.root), before);
        }
    }

    // Part C: Symlink resolving to configured cloud vault (Unix).
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let sb = TestSandbox::new("overlap-symlink");
        let main_cloud = sb.path("main-cloud");
        let configured_cloud = sb.path("configured-cloud");
        sb.init_cloud_vault(&main_cloud);
        sb.init_cloud_vault(&configured_cloud);
        sb.write_config_paths(&[("vault_path", &configured_cloud)]);
        let link = sb.path("innocent-looking-link");
        symlink(&configured_cloud, &link).expect("create symlink to configured cloud");

        let before = collect_relative_files(&sb.root);
        sb.run_manakit([
            "vault",
            "init",
            "--vault",
            p(&main_cloud),
            "--private-vault",
            p(&link),
            "--new-private-project",
            "sec",
        ])
        .assert_failure("vault init must reject symlink aliasing configured cloud vault");
        assert_eq!(collect_relative_files(&sb.root), before);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_case_variant_of_configured_cloud_is_rejected_as_private() {
    let sb = TestSandbox::new("macos-case-overlap");
    let main_cloud = sb.path("main-cloud");
    let configured = sb.path("Configured-Cloud");
    sb.init_cloud_vault(&main_cloud);
    sb.init_cloud_vault(&configured);
    sb.write_config_paths(&[("vault_path", &configured)]);
    let repo = sb.init_governed_repo("repo", "sec");
    let before = collect_relative_files(&sb.root);
    let case_variant = sb.path("configured-cloud");

    sb.run_manakit([
        "vault",
        "init",
        "--vault",
        p(&main_cloud),
        "--private-vault",
        p(&case_variant),
        "--new-private-project",
        "sec",
    ])
    .assert_failure("vault init must reject macOS case-variant of configured cloud");
    assert_eq!(collect_relative_files(&sb.root), before);

    sb.run_manakit([
        "attach",
        "--repo",
        p(&repo),
        "--project-slug",
        "sec",
        "--vault",
        p(&main_cloud),
        "--private-vault",
        p(&case_variant),
        "--privacy-tier",
        "LOCAL_ONLY",
    ])
    .assert_failure("attach must reject macOS case-variant of configured cloud");
    assert_eq!(collect_relative_files(&sb.root), before);
}

#[test]
fn private_vault_rejects_cloud_sync_paths_and_sync_markers() {
    let sb = TestSandbox::new("priv-reject-sync");
    let cloud = sb.path("cloud-vault");
    sb.init_cloud_vault(&cloud);
    let repo = sb.init_governed_repo("repo", "sec");

    // 1. Cloud-sync directory names.
    let bad_paths: Vec<(&str, PathBuf)> = vec![
        ("google-drive", sb.path("Google Drive/Mirrors/private")),
        (
            "cloudstorage",
            sb.home
                .join("Library/CloudStorage/GoogleDrive-user/private"),
        ),
        (
            "icloud-mobile-docs",
            sb.home
                .join("Library/Mobile Documents/com~apple~CloudDocs/private"),
        ),
        ("onedrive", sb.path("OneDrive/private")),
        ("dropbox", sb.path("Dropbox/private")),
        ("icloud-drive", sb.path("iCloud Drive/private")),
        ("nextcloud", sb.path("Nextcloud/private")),
        ("synology", sb.path("SynologyDrive/private")),
    ];

    let before = collect_relative_files(&sb.root);
    for (label, bad_priv) in &bad_paths {
        sb.run_manakit([
            "vault",
            "init",
            "--vault",
            p(&cloud),
            "--private-vault",
            p(bad_priv),
            "--new-private-project",
            "sec",
        ])
        .assert_failure(&format!("vault init must reject {label}"));
        sb.run_manakit([
            "attach",
            "--repo",
            p(&repo),
            "--project-slug",
            "sec",
            "--vault",
            p(&cloud),
            "--private-vault",
            p(bad_priv),
            "--privacy-tier",
            "LOCAL_ONLY",
        ])
        .assert_failure(&format!("attach must reject {label}"));
    }
    assert_eq!(
        collect_relative_files(&sb.root),
        before,
        "rejected cloud-sync attempts must not modify disk"
    );

    // 2. Cloud-sync marker files in an ancestor dir AND directly inside target dir.
    let markers = [
        ".dropbox",
        ".dropbox.attr",
        ".owncloudsync.log",
        ".nextcloudsync.log",
        ".synologydrive",
        ".gdrive",
    ];
    for marker in markers {
        let ancestor_dir = sb.path(&format!("marked-ancestor-{marker}"));
        fs::create_dir_all(&ancestor_dir).unwrap();
        fs::write(ancestor_dir.join(marker), b"").unwrap();
        let nested_priv = ancestor_dir.join("nested/private");

        let direct_dir = sb.path(&format!("marked-direct-{marker}"));
        fs::create_dir_all(&direct_dir).unwrap();
        fs::write(direct_dir.join(marker), b"").unwrap();

        let snap = collect_relative_files(&sb.root);
        for target in [&nested_priv, &direct_dir] {
            sb.run_manakit([
                "vault",
                "init",
                "--vault",
                p(&cloud),
                "--private-vault",
                p(target),
                "--new-private-project",
                "sec",
            ])
            .assert_failure(&format!(
                "vault init must reject sync marker {marker} at {}",
                target.display()
            ));
            sb.run_manakit([
                "attach",
                "--repo",
                p(&repo),
                "--project-slug",
                "sec",
                "--vault",
                p(&cloud),
                "--private-vault",
                p(target),
                "--privacy-tier",
                "LOCAL_ONLY",
            ])
            .assert_failure(&format!(
                "attach must reject sync marker {marker} at {}",
                target.display()
            ));
        }
        assert_eq!(
            collect_relative_files(&sb.root),
            snap,
            "rejected sync-marker {marker} modified disk"
        );
    }
}

#[cfg(unix)]
#[test]
fn adapter_doctor_enforces_configured_and_workspace_cloud_overlap_read_only() {
    use std::os::unix::fs::PermissionsExt;

    for source in ["config", "workspace-cli", "workspace-env"] {
        let sb = TestSandbox::new(&format!("doctor-overlap-{source}"));
        let repo = sb.init_governed_repo("repo", "sec");
        let cloud = sb.path("main-cloud");
        sb.init_cloud_vault(&cloud);
        let ws = sb.path("doctor-ws");
        let private = ws.join("Cloud");

        sb.run_manakit([
            "attach",
            "--repo",
            p(&repo),
            "--project-slug",
            "sec",
            "--vault",
            p(&cloud),
            "--private-vault",
            p(&private),
            "--privacy-tier",
            "LOCAL_ONLY",
        ])
        .assert_success("initial LOCAL_ONLY attach before conflict introduced");

        let bin = sb.path("bin");
        fs::create_dir_all(&bin).unwrap();
        for name in ["codex", "agy", "workernel-mcp"] {
            let path = bin.join(name);
            fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        sb.run_manakit([
            "adapter",
            "install",
            "--host",
            "all",
            "--target",
            p(&repo),
            "--manakit-bin",
            MANAKIT_BIN,
            "--workernel-mcp-bin",
            p(&bin.join("workernel-mcp")),
        ])
        .assert_success("adapter install");

        let mut paths = vec![bin];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let path_env = std::env::join_paths(paths).unwrap();

        let mut ok_cmd = sb.manakit_cmd();
        ok_cmd
            .env("PATH", &path_env)
            .args(["adapter", "doctor", "--target", p(&repo), "--json"]);
        run_cmd(ok_cmd).assert_success("doctor baseline passes");

        if source == "config" {
            sb.write_config_paths(&[("vault_path", &private)]);
        }

        let before = collect_relative_files(&sb.root);
        let mut bad_cmd = sb.manakit_cmd();
        bad_cmd
            .env("PATH", &path_env)
            .args(["adapter", "doctor", "--target", p(&repo), "--json"]);
        if source == "workspace-cli" {
            bad_cmd.args(["--workspace-home", p(&ws)]);
        } else if source == "workspace-env" {
            bad_cmd.env("COCO_WORKSPACE_HOME", &ws);
        }
        let res = run_cmd(bad_cmd);
        res.assert_failure(&format!("doctor must reject overlap under {source}"));
        assert!(
            !res.combined().contains("Unknown option"),
            "doctor must support --workspace-home: {}",
            res.combined()
        );
        assert_eq!(
            collect_relative_files(&sb.root),
            before,
            "doctor must stay strictly read-only"
        );
    }
}

// ============================================================================
// 5. `manakit attach` Precedence (3.1)
// ============================================================================

#[test]
fn attach_cloud_vault_precedence_cli_binding_config_env_workspace_and_default() {
    for source in [
        "default",
        "env-ws",
        "cli-ws",
        "config",
        "binding",
        "cli-vault",
    ] {
        let sb = TestSandbox::new(&format!("attach-cloud-{source}"));
        let repo = sb.init_governed_repo("repo", "demo");

        let default_cloud = sb.default_workspace().join("Cloud");
        let env_ws = sb.path("env-ws");
        let cli_ws = sb.path("cli-ws");
        let config_cloud = sb.path("config-cloud");
        let bound_cloud = sb.path("bound-cloud");
        let cli_cloud = sb.path("cli-cloud");

        let expected = match source {
            "default" => default_cloud.clone(),
            "env-ws" => env_ws.join("Cloud"),
            "cli-ws" => cli_ws.join("Cloud"),
            "config" => config_cloud.clone(),
            "binding" => bound_cloud.clone(),
            "cli-vault" => cli_cloud.clone(),
            _ => unreachable!(),
        };

        sb.init_cloud_vault(&expected);

        if matches!(source, "binding" | "cli-vault") {
            sb.init_cloud_vault(&bound_cloud);
            sb.run_manakit([
                "attach",
                "--repo",
                p(&repo),
                "--project-slug",
                "demo",
                "--vault",
                p(&bound_cloud),
            ])
            .assert_success("seed existing manakit.toml binding");
        }
        if matches!(source, "config" | "binding" | "cli-vault") {
            sb.write_config_paths(&[("vault_path", &config_cloud)]);
        }

        let mut cmd = sb.manakit_cmd();
        cmd.args(["attach", "--repo", p(&repo), "--project-slug", "demo"]);
        if matches!(
            source,
            "env-ws" | "cli-ws" | "config" | "binding" | "cli-vault"
        ) {
            cmd.env("COCO_WORKSPACE_HOME", &env_ws);
        }
        if matches!(source, "cli-ws" | "config" | "binding" | "cli-vault") {
            cmd.args(["--workspace-home", p(&cli_ws)]);
        }
        if source == "cli-vault" {
            cmd.args(["--vault", p(&cli_cloud)]);
        }

        run_cmd(cmd).assert_success(&format!("manakit attach cloud-ok ({source})"));
        assert_eq!(
            read_toml_binding(&repo, "vault_path"),
            p(&expected),
            "wrong resolved vault_path for attach source={source}"
        );
        sb.assert_absent_workspace_leaves(
            &sb.default_workspace(),
            &["Vault", "Codesktop", "Cleanroom"],
        );
        sb.assert_absent_workspace_leaves(&env_ws, &["Vault", "Codesktop", "Cleanroom"]);
        sb.assert_absent_workspace_leaves(&cli_ws, &["Vault", "Codesktop", "Cleanroom"]);
    }

    // Omitting --vault when default <workspace_home>/Cloud is uninitialized fails cleanly without creating dirs.
    let sb = TestSandbox::new("attach-uninit-cloud");
    let repo = sb.init_governed_repo("repo", "demo");
    let res = sb.run_manakit(["attach", "--repo", p(&repo), "--project-slug", "demo"]);
    res.assert_failure("attach against uninitialized default Cloud must fail");
    assert!(
        res.combined().contains("Invalid vault: missing AGENTS.md"),
        "expected missing AGENTS.md diagnostic:\n{}",
        res.combined()
    );
    assert!(!repo.join("manakit.toml").exists());
    sb.assert_absent_workspace_leaves(
        &sb.default_workspace(),
        &["Cloud", "Vault", "Codesktop", "Cleanroom"],
    );
}

#[test]
fn attach_local_only_precedence_and_lazy_private_vault_init() {
    for source in [
        "default-no-vault",
        "default",
        "env-ws",
        "cli-ws",
        "config",
        "binding",
        "cli-private",
    ] {
        let sb = TestSandbox::new(&format!("attach-priv-{source}"));
        let repo = sb.init_governed_repo("repo", "sec");
        let main_cloud = sb.path("main-cloud");
        if source != "default-no-vault" {
            sb.init_cloud_vault(&main_cloud);
        }
        let cloud_before = collect_relative_files(&main_cloud);

        let env_ws = sb.path("env-ws");
        let cli_ws = sb.path("cli-ws");
        let config_priv = sb.path("config-priv");
        let bound_priv = sb.path("bound-priv");
        let cli_priv = sb.path("cli-priv");

        let expected_private = match source {
            "default-no-vault" | "default" => sb.default_workspace().join("Vault"),
            "env-ws" => env_ws.join("Vault"),
            "cli-ws" => cli_ws.join("Vault"),
            "config" => config_priv.clone(),
            "binding" => bound_priv.clone(),
            "cli-private" => cli_priv.clone(),
            _ => unreachable!(),
        };

        if matches!(source, "binding" | "cli-private") {
            sb.run_manakit([
                "attach",
                "--repo",
                p(&repo),
                "--project-slug",
                "sec",
                "--vault",
                p(&main_cloud),
                "--private-vault",
                p(&bound_priv),
                "--privacy-tier",
                "LOCAL_ONLY",
            ])
            .assert_success("seed existing LOCAL_ONLY binding");
        }
        if matches!(source, "config" | "binding" | "cli-private") {
            sb.write_config_paths(&[("local_private_vault_path", &config_priv)]);
        }

        let mut cmd = sb.manakit_cmd();
        cmd.args([
            "attach",
            "--repo",
            p(&repo),
            "--project-slug",
            "sec",
            "--privacy-tier",
            "LOCAL_ONLY",
        ]);
        if source != "default-no-vault" {
            cmd.args(["--vault", p(&main_cloud)]);
        }
        if matches!(
            source,
            "env-ws" | "cli-ws" | "config" | "binding" | "cli-private"
        ) {
            cmd.env("COCO_WORKSPACE_HOME", &env_ws);
        }
        if matches!(source, "cli-ws" | "config" | "binding" | "cli-private") {
            cmd.args(["--workspace-home", p(&cli_ws)]);
        }
        if source == "cli-private" {
            cmd.args(["--private-vault", p(&cli_priv)]);
        }

        run_cmd(cmd).assert_success(&format!("attach LOCAL_ONLY ({source})"));

        assert_eq!(
            read_toml_binding(&repo, "local_private_vault_path"),
            p(&expected_private),
            "wrong local_private_vault_path for source={source}"
        );
        assert_eq!(read_toml_binding(&repo, "privacy_tier"), "LOCAL_ONLY");
        assert_rendered_project(&sb, &expected_private, "sec", &repo, true);

        if source == "default-no-vault" {
            assert_eq!(
                read_toml_binding(&repo, "vault_path"),
                p(&sb.default_workspace().join("Cloud"))
            );
            assert!(
                !sb.default_workspace().join("Cloud").exists(),
                "LOCAL_ONLY attach without --vault must not create default Cloud vault"
            );
        } else {
            assert_eq!(
                collect_relative_files(&main_cloud),
                cloud_before,
                "LOCAL_ONLY attach must not write to cloud vault"
            );
        }
        if source != "config" {
            assert!(!config_priv.exists());
        }
        sb.assert_absent_workspace_leaves(&sb.default_workspace(), &["Codesktop", "Cleanroom"]);
        sb.assert_absent_workspace_leaves(&env_ws, &["Codesktop", "Cleanroom"]);
        sb.assert_absent_workspace_leaves(&cli_ws, &["Codesktop", "Cleanroom"]);
    }

    // Upgrading an already-attached cloud-ok repo to LOCAL_ONLY without --vault preserves existing vault_path.
    let sb = TestSandbox::new("attach-upgrade-local-only");
    let repo = sb.init_governed_repo("repo", "demo");
    let ext_cloud = sb.path("external-cloud");
    sb.init_cloud_vault(&ext_cloud);
    sb.run_manakit([
        "attach",
        "--repo",
        p(&repo),
        "--project-slug",
        "demo",
        "--vault",
        p(&ext_cloud),
    ])
    .assert_success("initial cloud-ok attach");

    let cloud_before = collect_relative_files(&ext_cloud);
    sb.run_manakit([
        "attach",
        "--repo",
        p(&repo),
        "--project-slug",
        "demo",
        "--privacy-tier",
        "LOCAL_ONLY",
    ])
    .assert_success("upgrade to LOCAL_ONLY preserving external vault_path");

    assert_eq!(read_toml_binding(&repo, "vault_path"), p(&ext_cloud));
    assert_eq!(
        read_toml_binding(&repo, "local_private_vault_path"),
        p(&sb.default_workspace().join("Vault"))
    );
    assert_rendered_project(
        &sb,
        &sb.default_workspace().join("Vault"),
        "demo",
        &repo,
        true,
    );
    assert_eq!(collect_relative_files(&ext_cloud), cloud_before);
}

#[test]
fn attach_reuses_existing_relative_bindings_from_repo_root_not_cwd() {
    // Spec (docs/specs/official/adapter-installer.md):
    // "既有相对绑定按项目根解析。" (Existing relative bindings are resolved relative to the repo root.)
    let sb = TestSandbox::new("attach-rel-binding");
    let nested_dir = sb.path("nested");
    let other_cwd = sb.path("other-cwd");
    fs::create_dir_all(&nested_dir).unwrap();
    fs::create_dir_all(&other_cwd).unwrap();

    let repo = sb.init_governed_repo("nested/repo", "demo");
    let cloud = nested_dir.join("cloud-vault");
    let private = nested_dir.join("private-vault");
    sb.init_cloud_vault(&cloud);

    // Relative cloud vault binding in manakit.toml, invoked from a different working directory.
    fs::write(
        repo.join("manakit.toml"),
        "project_slug = \"demo\"\nproject_id = \"demo\"\nvault_path = \"../cloud-vault\"\nprivacy_tier = \"cloud-ok\"\nspecs_authority = \"repo\"\nmanakit_version = \"0.1.0\"\n",
    )
    .unwrap();

    let mut cmd_cloud = sb.manakit_cmd();
    cmd_cloud.current_dir(&other_cwd).args([
        "attach",
        "--repo",
        p(&repo),
        "--project-slug",
        "demo",
    ]);
    run_cmd(cmd_cloud).assert_success(
        "attach must resolve relative vault_path in manakit.toml against repo root",
    );

    let raw_bound_cloud = read_toml_binding(&repo, "vault_path");
    assert!(
        !Path::new(&raw_bound_cloud)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "stored vault_path must be normalized without '..': {raw_bound_cloud}"
    );
    let bound_cloud = fs::canonicalize(&raw_bound_cloud).expect("canonicalize resolved vault_path");
    assert_eq!(bound_cloud, fs::canonicalize(&cloud).unwrap());

    // Relative local_private_vault_path binding in manakit.toml, invoked from a different cwd.
    fs::write(
        repo.join("manakit.toml"),
        "project_slug = \"sec\"\nproject_id = \"sec\"\nvault_path = \"../cloud-vault\"\nlocal_private_vault_path = \"../private-vault\"\nprivacy_tier = \"LOCAL_ONLY\"\nspecs_authority = \"repo\"\nmanakit_version = \"0.1.0\"\n",
    )
    .unwrap();

    let mut cmd_priv = sb.manakit_cmd();
    cmd_priv
        .current_dir(&other_cwd)
        .args(["attach", "--repo", p(&repo), "--project-slug", "sec"]);
    run_cmd(cmd_priv).assert_success(
        "attach must resolve relative local_private_vault_path in manakit.toml against repo root",
    );

    let raw_bound_private = read_toml_binding(&repo, "local_private_vault_path");
    assert!(
        !Path::new(&raw_bound_private)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)),
        "stored local_private_vault_path must be normalized without '..': {raw_bound_private}"
    );
    let bound_private = fs::canonicalize(&raw_bound_private)
        .expect("canonicalize resolved local_private_vault_path");
    assert_eq!(bound_private, fs::canonicalize(&private).unwrap());
    assert!(private
        .join(DIR_PROJECTS)
        .join("sec/handoffs/CURRENT.md")
        .is_file());
}

#[test]
fn cross_review_regressions_parent_dir_cloud_containment_cli_validation_and_shell_quoting() {
    let sb = TestSandbox::new("cross-review-regressions");
    let ws = sb.default_workspace();

    // 1. '..' traversal through nonexistent directories must fail without creating them.
    let cloud_traversal = ws.join("Cloud/../Vault");
    let missing_dir_traversal = sb.home.join("Documents/../nonexistent-dir/../safe-vault");
    for bad in [&cloud_traversal, &missing_dir_traversal] {
        sb.run_manakit([
            "vault",
            "init",
            "--private-vault",
            p(bad),
            "--new-private-project",
            "sec",
        ])
        .assert_failure("unnormalized '..' traversal through missing dir must fail");
    }
    assert!(!ws.join("Cloud").exists(), "Cloud must NOT be materialized");
    assert!(
        !sb.home.join("nonexistent-dir").exists(),
        "missing traversal directory must NOT be materialized"
    );
    assert!(!sb.home.join("safe-vault").exists());

    // 2. Empty/whitespace/--flag CLI values, whitespace env, and control chars in config/code-path fail closed.
    for args in [
        vec!["vault", "init", "--vault", ""],
        vec!["vault", "init", "--workspace-home", ""],
        vec!["vault", "init", "--workspace-home", "--force"],
        vec![
            "vault",
            "init",
            "--new-project",
            "p",
            "--code-path",
            "bad\npath",
        ],
    ] {
        sb.run_manakit(args)
            .assert_failure("invalid CLI path argument must fail closed");
    }
    let mut ws_env_cmd = sb.manakit_cmd();
    ws_env_cmd
        .env("COCO_WORKSPACE_HOME", "   ")
        .args(["vault", "init"]);
    run_cmd(ws_env_cmd).assert_failure("whitespace-only COCO_WORKSPACE_HOME must fail closed");

    sb.write_config_raw(r#"{"codesktop_dir":"bad\u0000path"}"#);
    sb.run_manakit(["vault", "init", "--new-project", "p"])
        .assert_failure("control char in config.json must fail closed");
    fs::remove_file(sb.coco_home.join("config.json")).unwrap();

    // 3. '~//sub/vault' must expand inside HOME, never jump to filesystem root '/sub/vault'.
    sb.run_manakit(["vault", "init", "--vault", "~//double-slash-vault"])
        .assert_success("~// should stay inside HOME");
    assert!(sb.home.join("double-slash-vault/AGENTS.md").is_file());

    // 4. Shell quoting for spaces and apostrophes in --code-path.
    let quoted_cloud = sb.path("quoted-cloud");
    let tricky_code = sb.path("O'Brien Apps/my app");
    sb.run_manakit([
        "vault",
        "init",
        "--vault",
        p(&quoted_cloud),
        "--new-project",
        "tricky",
        "--code-path",
        p(&tricky_code),
    ])
    .assert_success("vault init with spaces and apostrophe in code-path");
    assert_rendered_project(&sb, &quoted_cloud, "tricky", &tricky_code, false);

    // 5. vault init without --vault honors enclosing repo manakit.toml binding from root and nested subdir.
    let bound_vault = sb.path("repo-bound-vault");
    sb.init_cloud_vault(&bound_vault);
    let bound_repo = sb.path("attached-repo");
    fs::create_dir_all(&bound_repo).unwrap();
    let nested = bound_repo.join("src/nested");
    fs::create_dir_all(&nested).unwrap();
    sb.run_manakit([
        "attach",
        "--repo",
        p(&bound_repo),
        "--project-slug",
        "bound-proj",
        "--vault",
        p(&bound_vault),
    ])
    .assert_success("attach repo to bound vault");

    let mut init_from_nested = sb.manakit_cmd();
    init_from_nested
        .current_dir(&nested)
        .args(["vault", "init", "--new-project", "nested-proj"]);
    run_cmd(init_from_nested)
        .assert_success("vault init from nested subdir must honor repo manakit.toml binding");
    assert!(bound_vault
        .join(DIR_PROJECTS)
        .join("nested-proj/README.md")
        .is_file());
    assert!(
        !ws.join("Cloud").exists(),
        "default Cloud must remain uncreated"
    );

    // 6. LOCAL_ONLY attach & doctor reject repo inside configured ws.vault_path even when --vault points elsewhere.
    let other_cloud = sb.path("other-cloud");
    sb.init_cloud_vault(&other_cloud);
    let configured_cloud = sb.path("ConfiguredCloud");
    sb.init_cloud_vault(&configured_cloud);
    sb.write_config_raw(&format!(
        r#"{{"vault_path":{}}}"#,
        json_quote(p(&configured_cloud))
    ));
    let repo_in_configured_cloud = configured_cloud.join("sneaky-local-repo");
    fs::create_dir_all(&repo_in_configured_cloud).unwrap();
    let sep_private = sb.path("sep-private-vault");
    sb.run_manakit([
        "attach",
        "--repo",
        p(&repo_in_configured_cloud),
        "--project-slug",
        "sneaky",
        "--vault",
        p(&other_cloud),
        "--privacy-tier",
        "LOCAL_ONLY",
        "--private-vault",
        p(&sep_private),
    ])
    .assert_failure("LOCAL_ONLY attach must reject repo inside configured cloud vault");
    assert!(!repo_in_configured_cloud.join("manakit.toml").exists());
    assert!(!sep_private.exists());
}

// ============================================================================
// 6. Static Zero-Hardcoding Hygiene Scan
// ============================================================================

#[test]
fn static_zero_hardcoding_hygiene_scan_across_repo() {
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let forbidden_personal = forbidden_personal_prefix();
    let forbidden_personal_lower = concat!("/users/", "master", "bee");
    let forbidden_legacy_codesktop = concat!("$HOME", "/Codesktop");
    let forbidden_tilde_codesktop = concat!("~/", "Codesktop");

    let all_scan_dirs = [
        "src",
        "vault-template",
        "project-template",
        "adapters",
        "conventions",
        "tests",
    ];

    let mut personal_hits = Vec::new();
    let mut legacy_codesktop_hits = Vec::new();

    for dir in all_scan_dirs {
        let dir_path = manifest_root.join(dir);
        assert!(dir_path.is_dir(), "expected scan directory {dir} to exist");
        let entries = collect_relative_files(&dir_path);
        assert!(
            !entries.is_empty(),
            "expected non-empty scan directory {dir}"
        );

        let check_legacy_codesktop = dir != "tests";

        for (rel, bytes) in entries {
            // Only scan UTF-8 text files (all repo sources/templates/tests are UTF-8).
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            let rel_display = format!("{dir}/{}", rel.display());
            if text.contains(forbidden_personal)
                || text.to_ascii_lowercase().contains(forbidden_personal_lower)
            {
                personal_hits.push(rel_display.clone());
            }
            if check_legacy_codesktop
                && (text.contains(forbidden_legacy_codesktop)
                    || text.contains(forbidden_tilde_codesktop))
            {
                legacy_codesktop_hits.push(rel_display);
            }
        }
    }

    assert!(
        personal_hits.is_empty(),
        "hardcoded personal home prefix found in: {}",
        personal_hits.join(", ")
    );
    assert!(
        legacy_codesktop_hits.is_empty(),
        "legacy Codesktop home path found in repo assets/sources: {}",
        legacy_codesktop_hits.join(", ")
    );
}

#[test]
fn m4_cold_start_release_and_installed_skills_preserve_onboarding_contract() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workflow = fs::read_to_string(root.join(".github/workflows/release.yml"))
        .expect("macOS release workflow must exist");
    for required in [
        "macos-15",
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "SHA256SUMS.txt",
        "shasum -a 256",
        "workflow_dispatch:",
        "startsWith(github.ref, 'refs/tags/v')",
        "contents: read",
        "contents: write",
        "gh release create",
        "gh release upload",
        "--clobber",
    ] {
        assert!(workflow.contains(required), "workflow missing {required}");
    }
    let readme = fs::read_to_string(root.join("README.md")).unwrap();
    for required in [
        "https://raw.githubusercontent.com/AMindFlow/WorKernel/main/COLD_START.md",
        "workernel-setup",
        "manakit-macos-arm64.tar.gz",
        "manakit-macos-x86_64.tar.gz",
    ] {
        assert!(readme.contains(required), "README missing {required}");
    }

    let sb = TestSandbox::new("m4-cold-start");
    let repo = sb.init_governed_repo("repo", "ColdStart");
    sb.run_manakit(["adapter", "install", "--host", "all", "--target", p(&repo)])
        .assert_success("install cold-start skills");
    let mut clean_assets = vec![("release workflow".to_owned(), workflow)];
    for (host, installed) in [
        ("codex", ".codex/skills/coco-workernel/SKILL.md"),
        (
            "agy",
            ".agents/plugins/coco-workernel/skills/coco-workernel/SKILL.md",
        ),
    ] {
        for path in [
            root.join(format!("adapters/{host}/SKILL.md.tmpl")),
            repo.join(installed),
        ] {
            let skill = fs::read_to_string(&path).unwrap();
            for required in [
                "workernel-setup",
                "workernel setup gui",
                "CoCo Setup.app",
                "Touch ID",
                "仅供 CLI 使用，绝不经 MCP 暴露",
                "workernel cleanroom status",
                "workernel cleanroom prune",
                "workspace_home",
                "~/Documents/CoCo",
                "Cloud",
                "Vault",
                "Codesktop",
                "Cleanroom",
                "惰性",
            ] {
                assert!(skill.contains(required), "{host} skill missing {required}");
            }
            clean_assets.push((path.display().to_string(), skill));
        }
    }
    for (label, text) in clean_assets {
        let lower = text.to_ascii_lowercase();
        for forbidden in [
            forbidden_personal_prefix().to_ascii_lowercase(),
            concat!("$HOME", "/Codesktop").to_ascii_lowercase(),
            concat!("anth", "ropic").to_owned(),
            concat!("clau", "de").to_owned(),
        ] {
            assert!(!lower.contains(&forbidden), "unclean asset: {label}");
        }
    }
    sb.assert_absent_workspace_leaves(
        &sb.default_workspace(),
        &["Cloud", "Vault", "Codesktop", "Cleanroom"],
    );
}
