//! 独立黑盒合同：context sync / attach 镜像、源隔离、链接边界、权限与 hook。
//! 预期来源：用户确认需求、公开 CLI/INDEX 契约、既有 adapter/hook 测试。
//! 未读取 context 实现；夹具及 HOME/COCO_HOME 全部限定 /tmp。
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_manakit");
const GLOBAL: &str = "10 - 🧠 Global";
const PROJECT: &str = "20 - 🚀 Projects/demo";
static SEQ: AtomicU64 = AtomicU64::new(0);

struct Fx {
    root: PathBuf,
    repo: PathBuf,
    workspace: PathBuf,
    cloud: PathBuf,
    private: PathBuf,
}
fn put(path: impl AsRef<Path>, body: &str) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}
fn successful(out: Output) -> Output {
    assert!(
        out.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
impl Drop for Fx {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("保留失败夹具：{}", self.root.display());
        } else {
            fs::remove_dir_all(&self.root).expect("清理通过测试的临时夹具");
        }
    }
}
impl Fx {
    fn new() -> Self {
        let root = PathBuf::from("/tmp").join(format!(
            "manakit-context-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        assert!(!root.exists(), "fixture collision: {}", root.display());
        let workspace = root.join("workspace");
        let f = Self {
            repo: root.join("repo"),
            cloud: workspace.join("Cloud"),
            private: workspace.join("Vault"),
            workspace,
            root,
        };
        fs::create_dir_all(f.root.join("home")).unwrap();
        fs::create_dir_all(&f.workspace).unwrap();
        successful(f.run(&[
            "init",
            "--target",
            f.repo.to_str().unwrap(),
            "--project-name",
            "Demo",
            "--project-type",
            "cli",
            "--project-description",
            "Context contract fixture",
            "--documentation-language",
            "en",
            "--tech-stack",
            "Rust",
            "--tech-stack-approved",
        ]));
        successful(f.run(&[
            "vault",
            "init",
            "--vault",
            f.cloud.to_str().unwrap(),
            "--new-project",
            "demo",
        ]));
        f
    }
    fn cmd(&self) -> Command {
        let mut cmd = Command::new(BIN);
        cmd.current_dir(&self.root)
            .env("HOME", self.root.join("home"))
            .env("COCO_HOME", self.root.join("coco-home"))
            .env("COCO_WORKSPACE_HOME", &self.workspace)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Context Test")
            .env("GIT_AUTHOR_EMAIL", "context-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Context Test")
            .env("GIT_COMMITTER_EMAIL", "context-test@example.invalid")
            .env_remove("COCO_VAULT_DIR")
            .env_remove("COCO_LOCAL_PRIVATE_VAULT_DIR")
            .env_remove("WORKERNEL_HOOK_STATE_FILE")
            .env_remove("WORKERNEL_SUBAGENT")
            .env_remove("WORKERNEL_ATTEMPT_ID");
        cmd
    }
    fn git(&self, args: &[&str]) -> Output {
        Command::new("git")
            .arg("-C")
            .arg(&self.repo)
            .args(args)
            .env("HOME", self.root.join("home"))
            .env("GIT_AUTHOR_NAME", "Context Test")
            .env("GIT_AUTHOR_EMAIL", "context-test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Context Test")
            .env("GIT_COMMITTER_EMAIL", "context-test@example.invalid")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap()
    }
    fn run(&self, args: &[&str]) -> Output {
        self.cmd().args(args).output().unwrap()
    }
    fn attach(&self, tier: &str, skip: bool) -> Output {
        let mut args = vec![
            "attach",
            "--repo",
            self.repo.to_str().unwrap(),
            "--project-slug",
            "demo",
            "--vault",
            self.cloud.to_str().unwrap(),
            "--private-vault",
            self.private.to_str().unwrap(),
            "--privacy-tier",
            tier,
            "--workspace-home",
            self.workspace.to_str().unwrap(),
        ];
        if skip {
            args.push("--no-context-sync");
        }
        self.run(&args)
    }
    fn sync(&self, hops: Option<&str>) -> Output {
        let mut args = vec![
            "context",
            "sync",
            "--repo",
            self.repo.to_str().unwrap(),
            "--workspace-home",
            self.workspace.to_str().unwrap(),
        ];
        if let Some(hops) = hops {
            args.extend(["--max-hops", hops]);
        }
        self.run(&args)
    }
    fn mirror(&self) -> PathBuf {
        self.repo.join(".coco-context")
    }
    fn seed(&self, root: &Path, label: &str) {
        for (path, tag) in [
            ("AGENTS.md".into(), "ROOT"),
            (format!("{GLOBAL}/README.md"), "GLOBAL"),
            (format!("{PROJECT}/README.md"), "PROJECT"),
            (format!("{PROJECT}/pitfalls/README.md"), "PITFALLS"),
            (format!("{PROJECT}/handoffs/CURRENT.md"), "CURRENT"),
        ] {
            let target = root.join(path);
            let mut body = if target.exists() {
                fs::read_to_string(&target).unwrap()
            } else {
                String::new()
            };
            body.push_str(&format!("\n# {label}-{tag}\n"));
            put(target, &body);
        }
    }
    fn mirror_files(&self) -> BTreeMap<String, String> {
        fs::read_dir(self.mirror())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                assert!(
                    entry.file_type().unwrap().is_file(),
                    "mirror must contain plain files"
                );
                (
                    entry.file_name().into_string().unwrap(),
                    fs::read_to_string(entry.path()).unwrap(),
                )
            })
            .collect()
    }
    fn text(&self) -> String {
        self.mirror_files()
            .values()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[test]
fn attach_syncs_seeds_and_opt_out_preserves_existing_mirror() {
    let f = Fx::new();
    f.seed(&f.cloud, "CLOUD");
    successful(f.attach("cloud-ok", true));
    assert!(!f.mirror().exists());
    successful(f.attach("cloud-ok", false));
    let files = f.mirror_files();
    let index = &files["INDEX.md"];
    for value in ["demo", "cloud-ok", "cloud", "max_hops"] {
        assert!(index.contains(value), "{index}");
    }
    for tag in ["ROOT", "GLOBAL", "PROJECT", "PITFALLS", "CURRENT"] {
        assert!(f.text().contains(&format!("CLOUD-{tag}")));
    }
    for name in files.keys().filter(|n| n.as_str() != "INDEX.md") {
        assert!(
            name.starts_with("context-") && name.ends_with(".md"),
            "{name}"
        );
        assert!(
            index.contains(&format!("]({name})")),
            "index missing link to {name}"
        );
    }
    let agents = f.cloud.join("AGENTS.md");
    let body = fs::read_to_string(&agents).unwrap();
    put(&agents, &format!("{body}\n# Changed source\n"));
    successful(f.attach("cloud-ok", true));
    assert_eq!(
        files,
        f.mirror_files(),
        "opt-out must not refresh a pre-existing mirror"
    );
}

#[test]
fn context_sync_rejects_legacy_vault_spec_authority_without_refreshing() {
    let f = Fx::new();
    successful(f.attach("cloud-ok", false));
    let before = f.mirror_files();
    let manifest = f.repo.join("manakit.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    let legacy = text.replace("specs_authority = \"repo\"", "specs_authority = \"vault\"");
    assert_ne!(legacy, text);
    put(manifest, &legacy);
    let result = f.sync(None);
    let diagnostics = format!(
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        !result.status.success()
            && diagnostics.contains("specs_authority")
            && diagnostics.contains("repo"),
        "{diagnostics}"
    );
    assert_eq!(before, f.mirror_files());
    assert!(!f.private.exists());
}

#[test]
fn wikilinks_follow_only_allowed_roots_and_configured_hops() {
    let f = Fx::new();
    successful(f.attach("cloud-ok", true));
    f.seed(&f.cloud, "SEED");
    put(
        f.cloud.join(format!("{GLOBAL}/README.md")),
        "# Global\n[[stack/one]]\n",
    );
    for (name, body) in [
        ("one", "HOP_ONE\n[[two]]\n"),
        ("two", "HOP_TWO\n[[three]]\n"),
        ("three", "HOP_THREE\n[[four]]\n"),
        ("four", "HOP_FOUR\n"),
    ] {
        put(f.cloud.join(format!("{GLOBAL}/stack/{name}.md")), body);
    }
    put(
        f.cloud.join(format!("{PROJECT}/README.md")),
        "# Hub\n[[pitfalls/README]]\n[[handoffs/CURRENT]]\n[[inbox/proposal]]\n[[_workernel/secret]]\n[[../other/README]]\n[[../../00 - 📪 Inbox/proposals/secret]]\n",
    );
    put(
        f.cloud.join(format!("{PROJECT}/pitfalls/README.md")),
        "# Pitfalls\n[[rust]]\n[[../handoffs/unseeded]]\n[[../handoffs/archive/secret]]\n[[../../other/pitfalls/leak]]\n[[_workernel/leak]]\n[[inbox/leak]]\n[[quick-captures/leak]]\n[[../../../99 - 📎 Attachments/leak]]\n[[../../../90 - 📦 Archive/leak]]\n",
    );
    put(
        f.cloud.join(format!("{PROJECT}/pitfalls/rust.md")),
        "ALLOWED_PITFALL\n[[../adr/decision]]\n[[README]]\n",
    );
    put(
        f.cloud.join(format!("{PROJECT}/adr/decision.md")),
        "ALLOWED_ADR\n[[../README]]\n[[../handoffs/CURRENT]]\n",
    );
    for rel in [
        format!("{PROJECT}/inbox/proposal.md"),
        format!("{PROJECT}/_workernel/secret.md"),
        format!("{PROJECT}/handoffs/unseeded.md"),
        format!("{PROJECT}/handoffs/archive/secret.md"),
        "20 - 🚀 Projects/other/README.md".into(),
        "20 - 🚀 Projects/other/pitfalls/leak.md".into(),
        format!("{PROJECT}/pitfalls/_workernel/leak.md"),
        format!("{PROJECT}/pitfalls/inbox/leak.md"),
        format!("{PROJECT}/pitfalls/quick-captures/leak.md"),
        "00 - 📪 Inbox/proposals/secret.md".into(),
        "99 - 📎 Attachments/leak.md".into(),
        "90 - 📦 Archive/leak.md".into(),
    ] {
        put(f.cloud.join(rel), "FORBIDDEN_PAYLOAD\n");
    }

    for hops in ["0", "1", "3", "4"] {
        successful(f.sync(Some(hops)));
        let text = f.text();
        assert_eq!(text.contains("HOP_ONE"), hops != "0");
        assert_eq!(text.contains("ALLOWED_PITFALL"), hops != "0");
        assert_eq!(text.contains("ALLOWED_ADR"), hops == "3" || hops == "4");
        assert_eq!(text.contains("HOP_TWO"), (hops == "3" || hops == "4"));
        assert_eq!(text.contains("HOP_THREE"), (hops == "3" || hops == "4"));
        assert_eq!(text.contains("HOP_FOUR"), hops == "4");
        assert!(!text.contains("FORBIDDEN_PAYLOAD"));
        assert!(
            !text.contains("[["),
            "wikilinks must become inert pointers: {text}"
        );
        assert!(text.contains("pointer: stack/one"), "{text}");
    }
    successful(f.sync(None));
    assert!(f.text().contains("HOP_THREE"));
    assert!(f.text().contains("ALLOWED_ADR"));
    assert!(
        !f.text().contains("HOP_FOUR"),
        "default traversal is three hops"
    );
}

#[test]
fn privacy_tier_selects_exactly_one_source_and_local_repo_cannot_be_cloud_synced() {
    for tier in ["cloud-ok", "LOCAL_ONLY"] {
        let f = Fx::new();
        successful(f.attach(tier, true));
        f.seed(&f.cloud, "CLOUD_SOURCE");
        f.seed(&f.private, "PRIVATE_SOURCE");
        successful(f.sync(None));
        let text = f.text();
        for tag in ["ROOT", "GLOBAL", "PROJECT", "PITFALLS", "CURRENT"] {
            assert_eq!(
                text.contains(&format!("CLOUD_SOURCE-{tag}")),
                tier == "cloud-ok"
            );
            assert_eq!(
                text.contains(&format!("PRIVATE_SOURCE-{tag}")),
                tier == "LOCAL_ONLY"
            );
        }
        let index = fs::read_to_string(f.mirror().join("INDEX.md")).unwrap();
        assert!(index.contains(if tier == "cloud-ok" {
            "cloud"
        } else {
            "local_private"
        }));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(f.mirror()).unwrap().permissions().mode() & 0o777,
                if tier == "cloud-ok" { 0o755 } else { 0o700 }
            );
        }
        if tier == "LOCAL_ONLY" {
            for moved in [
                f.cloud.join("Codesktop/demo"),
                f.root.join("home/Dropbox/demo"),
            ] {
                fs::create_dir_all(moved.parent().unwrap()).unwrap();
                fs::rename(&f.repo, &moved).unwrap();
                let out = f.run(&[
                    "context",
                    "sync",
                    "--repo",
                    moved.to_str().unwrap(),
                    "--workspace-home",
                    f.workspace.to_str().unwrap(),
                ]);
                assert!(
                    !out.status.success(),
                    "LOCAL_ONLY repository inside cloud-sync path must be refused: {}",
                    moved.display()
                );
                fs::rename(&moved, &f.repo).unwrap();
            }
        }
    }
}

#[test]
fn refresh_removes_stale_content_keeps_sources_and_uses_read_only_files() {
    let f = Fx::new();
    successful(f.attach("cloud-ok", true));
    f.seed(&f.cloud, "ORIGINAL");
    put(
        f.cloud.join(format!("{GLOBAL}/README.md")),
        "# Global\n[[stack/stale]]\n",
    );
    put(
        f.cloud.join(format!("{GLOBAL}/stack/stale.md")),
        "STALE_LINKED_PAYLOAD\n",
    );
    successful(f.sync(None));
    let first = f.mirror_files();
    assert!(f.text().contains("STALE_LINKED_PAYLOAD"));
    successful(f.sync(None));
    assert_eq!(
        first,
        f.mirror_files(),
        "unchanged source must yield stable mirror"
    );
    put(f.cloud.join("AGENTS.md"), "# REPLACEMENT_SOURCE\n");
    put(
        f.cloud.join(format!("{GLOBAL}/README.md")),
        "# Global without stale link\n",
    );
    successful(f.sync(None));
    assert!(f.text().contains("REPLACEMENT_SOURCE"));
    assert!(!f.text().contains("ORIGINAL-ROOT"));
    assert!(!f.text().contains("STALE_LINKED_PAYLOAD"));
    assert!(
        f.mirror_files().len() < first.len(),
        "unreferenced mirror files must be removed"
    );
    assert!(
        f.cloud.join(format!("{GLOBAL}/stack/stale.md")).is_file(),
        "refresh must retain vault source"
    );
    assert_eq!(
        fs::read_to_string(f.cloud.join("AGENTS.md")).unwrap(),
        "# REPLACEMENT_SOURCE\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in f.mirror_files().keys() {
            assert_eq!(
                fs::metadata(f.mirror().join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o444
            );
        }
    }
    let check = successful(f.run(&["check", "--root", f.repo.to_str().unwrap()]));
    assert!(String::from_utf8_lossy(&check.stdout).contains("0 error(s), 0 warning(s)"));
}

#[cfg(unix)]
#[test]
fn symlink_targets_never_enter_mirror() {
    use std::os::unix::fs::symlink;
    let f = Fx::new();
    successful(f.attach("cloud-ok", true));
    f.seed(&f.cloud, "SEED");
    put(f.root.join("outside.md"), "SYMLINK_SECRET\n");
    symlink(
        f.root.join("outside.md"),
        f.cloud.join(format!("{GLOBAL}/stack/linked.md")),
    )
    .unwrap();
    symlink(
        &f.private,
        f.cloud.join(format!("{GLOBAL}/stack/linked-dir")),
    )
    .unwrap();
    put(f.private.join("secret.md"), "SYMLINK_SECRET\n");
    put(
        f.cloud.join(format!("{GLOBAL}/README.md")),
        "# Global\n[[stack/linked]]\n[[stack/linked-dir/secret]]\n",
    );
    successful(f.sync(None));
    assert!(!f.text().contains("SYMLINK_SECRET"));
}

#[test]
fn sync_ignores_mirror_for_normal_git_and_worktree_gitdir() {
    for tier in ["cloud-ok", "LOCAL_ONLY"] {
        for layout in ["normal", "gitdir", "worktree"] {
            let mut f = Fx::new();
            let git_common_dir = match layout {
                "gitdir" => {
                    let git_dir = f.root.join("external.git");
                    fs::rename(f.repo.join(".git"), &git_dir).unwrap();
                    put(
                        f.repo.join(".git"),
                        &format!("gitdir: {}\n", git_dir.display()),
                    );
                    git_dir
                }
                "worktree" => {
                    let git_dir = f.repo.join(".git");
                    let worktree = f.root.join("linked-worktree");
                    successful(f.git(&["worktree", "add", "--detach", worktree.to_str().unwrap()]));
                    f.repo = worktree;
                    assert!(f.repo.join(".git").is_file());
                    git_dir
                }
                _ => f.repo.join(".git"),
            };
            put(
                git_common_dir.join("info/exclude"),
                "# keep existing exclusions\nuser-cache/\n",
            );
            successful(f.attach(tier, false));
            assert!(f.mirror().join("INDEX.md").is_file());
            successful(f.git(&["add", "manakit.toml"]));
            // 只检查未暂存和未跟踪状态；不创建额外 commit。
            for args in [
                &["diff", "--name-only"][..],
                &["ls-files", "--others", "--exclude-standard"][..],
            ] {
                let out = successful(f.git(args));
                assert!(
                    out.stdout.is_empty(),
                    "{tier} {layout}: {}",
                    String::from_utf8_lossy(&out.stdout)
                );
            }
            successful(f.sync(None));
            let exclude = fs::read_to_string(git_common_dir.join("info/exclude")).unwrap();
            assert!(exclude.contains("user-cache/"));
            assert_eq!(
                exclude
                    .lines()
                    .filter(|line| line.contains(".coco-context"))
                    .count(),
                1,
                "{exclude}"
            );
            let ignored = successful(f.git(&["check-ignore", ".coco-context/INDEX.md"]));
            assert!(String::from_utf8_lossy(&ignored.stdout).contains(".coco-context/INDEX.md"));
        }
    }
}

#[test]
fn leader_can_read_mirror_but_cannot_write_it_on_both_hosts() {
    let f = Fx::new();
    successful(f.attach("cloud-ok", false));
    for host in ["codex", "agy"] {
        for (tool, input, decision) in [
            ("read_file", r#"{"path":".coco-context/INDEX.md"}"#, "allow"),
            (
                "write_file",
                r#"{"path":".coco-context/INDEX.md","content":"tamper"}"#,
                "deny",
            ),
            (
                "edit_file",
                r#"{"path":".coco-context/INDEX.md","old_string":"x","new_string":"y"}"#,
                "deny",
            ),
            (
                "bash",
                r#"{"command":"printf tamper > .coco-context/INDEX.md"}"#,
                "deny",
            ),
        ] {
            let event = format!(
                r#"{{"hook_event_name":"PreToolUse","session_id":"leader-context","cwd":"{}","tool_name":"{tool}","tool_input":{input}}}"#,
                f.repo.display()
            );
            let mut child = f
                .cmd()
                .args(["hook-guard", "--host", host])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(event.as_bytes())
                .unwrap();
            let out = successful(child.wait_with_output().unwrap());
            let compact: String = String::from_utf8(out.stdout)
                .unwrap()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            let key = if host == "codex" {
                "permissionDecision"
            } else {
                "decision"
            };
            assert!(
                compact.contains(&format!("\"{key}\":\"{decision}\"")),
                "{host} {tool}: {compact}"
            );
        }
    }
}

#[test]
fn doctor_checks_active_vault_rules_and_private_project() {
    for tier in ["cloud-ok", "LOCAL_ONLY"] {
        let f = Fx::new();
        successful(f.attach(tier, false));
        successful(f.run(&[
            "adapter",
            "install",
            "--target",
            f.repo.to_str().unwrap(),
            "--host",
            "all",
            "--manakit-bin",
            BIN,
            "--workernel-mcp-bin",
            BIN,
        ]));
        let doctor = || {
            f.run(&[
                "adapter",
                "doctor",
                "--target",
                f.repo.to_str().unwrap(),
                "--workspace-home",
                f.workspace.to_str().unwrap(),
                "--json",
            ])
        };
        successful(doctor());
        let active = if tier == "cloud-ok" {
            &f.cloud
        } else {
            &f.private
        };
        let agents = active.join("AGENTS.md");
        let bytes = fs::read(&agents).unwrap();
        fs::remove_file(&agents).unwrap();
        assert!(
            !doctor().status.success(),
            "doctor must reject missing active vault rules"
        );
        fs::write(agents, bytes).unwrap();
        if tier == "LOCAL_ONLY" {
            fs::rename(active.join(PROJECT), active.join("saved-project")).unwrap();
            assert!(
                !doctor().status.success(),
                "doctor must reject missing private project"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn sync_rejects_symlink_contract_mirror_and_git_exclude() {
    use std::os::unix::fs::symlink;
    for target in ["manakit.toml", ".coco-context", ".git/info/exclude"] {
        let f = Fx::new();
        successful(f.attach("cloud-ok", true));
        let victim = f.root.join("untouched");
        if target == ".coco-context" {
            fs::create_dir(&victim).unwrap();
            put(victim.join("sentinel"), "UNCHANGED");
        } else {
            let original = f.repo.join(target);
            if original.exists() {
                fs::rename(&original, &victim).unwrap();
            } else {
                put(&victim, "UNCHANGED");
            }
        }
        let before = if victim.is_file() {
            Some(fs::read(&victim).unwrap())
        } else {
            None
        };
        symlink(&victim, f.repo.join(target)).unwrap();
        assert!(
            !f.sync(None).status.success(),
            "symlink must be refused: {target}"
        );
        if let Some(before) = before {
            assert_eq!(fs::read(victim).unwrap(), before);
        } else {
            assert_eq!(
                fs::read_to_string(victim.join("sentinel")).unwrap(),
                "UNCHANGED"
            );
        }
    }
}

#[test]
fn forbidden_directories_are_case_insensitive() {
    let f = Fx::new();
    successful(f.attach("cloud-ok", true));
    let mut index = String::from("# Global\n");
    for directory in [
        "_WORKERNEL",
        "InBoX",
        "HaNdOfFs/ArChIvE",
        ".GIT",
        "Quick-Captures",
        "99 - 📎 ATTACHMENTS",
        "90 - 📦 ARCHIVE",
        "00 - 📪 INBOX",
    ] {
        put(
            f.cloud.join(GLOBAL).join(directory).join("secret.md"),
            "CASE_FOLDED_SECRET",
        );
        index.push_str(&format!("[[{directory}/secret]]\n"));
    }
    put(f.cloud.join(GLOBAL).join("README.md"), &index);
    successful(f.sync(None));
    assert!(!f.text().contains("CASE_FOLDED_SECRET"));
}

#[test]
fn cross_review_context_sync_security_regressions() {
    // 1. Directory links cannot escape their directory roots by acquiring a .md suffix.
    let f = Fx::new();
    successful(f.attach("cloud-ok", true));
    for rel in [
        format!("{PROJECT}/pitfalls.md"),
        format!("{PROJECT}/adr.md"),
        format!("{PROJECT}.md"),
        format!("{GLOBAL}.md"),
    ] {
        put(f.cloud.join(rel), "ESCAPED_DIRECTORY_SECRET");
    }
    put(
        f.cloud.join(PROJECT).join("README.md"),
        "# Hub\n[[.]]\n[[pitfalls]]\n[[adr]]\n",
    );
    put(
        f.cloud.join(PROJECT).join("pitfalls/README.md"),
        "# Pitfalls\n[[.]]\n[[..]]\n[[../pitfalls]]\n[[../adr]]\n",
    );
    put(f.cloud.join(GLOBAL).join("README.md"), "# Global\n[[.]]\n");
    successful(f.sync(None));
    assert!(!f.text().contains("ESCAPED_DIRECTORY_SECRET"));

    // 2. Stale .context-*.tmp file left from an interrupted sync is cleanly reaped.
    put(f.repo.join(".coco-context/.context-99999-0.tmp"), "stale");
    successful(f.sync(None));
    assert!(!f.repo.join(".coco-context/.context-99999-0.tmp").exists());

    // 3. Hardlinked context-0.md inside .coco-context/ is rejected without chmodding external inode.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let outside = f.root.join("outside-hardlink-target.txt");
        put(&outside, "EXTERNAL_TARGET");
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o444)).unwrap();
        let target = f.repo.join(".coco-context/context-0.md");
        fs::remove_file(&target).unwrap();
        fs::hard_link(&outside, &target).unwrap();
        assert!(
            !f.sync(None).status.success(),
            "hardlinked mirror file must be rejected"
        );
        assert_eq!(
            fs::metadata(&outside).unwrap().permissions().mode() & 0o777,
            0o444,
            "external hardlink inode permissions must remain untouched"
        );
        fs::remove_file(&target).unwrap();
        successful(f.sync(None));
    }

    // 4. Negating !.coco-context/ in .gitignore (even if INDEX.md is re-ignored) fails closed.
    put(
        f.repo.join(".gitignore"),
        "!.coco-context/\n!.coco-context/*\n.coco-context/INDEX.md\n",
    );
    assert!(
        !f.sync(None).status.success(),
        "sync must fail closed when .gitignore leaves context-*.md un-ignored"
    );
    fs::remove_file(f.repo.join(".gitignore")).unwrap();
    successful(f.sync(None));

    // 5. LOCAL_ONLY repo inside a sync-marker directory (.dropbox) is rejected.
    let f_priv = Fx::new();
    put(f_priv.repo.join(".dropbox"), "");
    assert!(
        !f_priv.attach("LOCAL_ONLY", false).status.success(),
        "LOCAL_ONLY attach must reject repository with .dropbox sync marker"
    );

    // 6. Leader hook-guard denies unlink, ln, and rmdir targeting .coco-context.
    for cmd_str in [
        "unlink .coco-context/INDEX.md",
        "ln -sf /tmp/evil .coco-context/INDEX.md",
        "rmdir .coco-context",
    ] {
        let event = format!(
            "{{\"hook_event_name\":\"PreToolUse\",\"session_id\":\"leader-1\",\"tool_name\":\"run_command\",\"tool_input\":{{\"command\":\"{cmd_str}\"}},\"cwd\":\"{}\"}}",
            f.repo.display()
        );
        let mut child = f
            .cmd()
            .args(["hook-guard", "--host", "codex"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(event.as_bytes())
            .unwrap();
        let out = successful(child.wait_with_output().unwrap());
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("\"deny\""),
            "hook-guard must deny `{cmd_str}`: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    // 7. A valid project literally named `inbox` still syncs its linked pitfalls while excluding its own inbox/.
    let f_inbox = Fx::new();
    successful(f_inbox.run(&[
        "vault",
        "init",
        "--vault",
        f_inbox.cloud.to_str().unwrap(),
        "--new-project",
        "inbox",
        "--code-path",
        f_inbox.repo.to_str().unwrap(),
    ]));
    put(
        f_inbox
            .cloud
            .join("20 - 🚀 Projects/inbox/pitfalls/README.md"),
        "---\nsummary: Inbox project pitfalls.\n---\n- [[runtime]]\n- [[../inbox/pending]]\n",
    );
    put(
        f_inbox
            .cloud
            .join("20 - 🚀 Projects/inbox/pitfalls/runtime.md"),
        "---\nsummary: Runtime.\nread_when:\n  - Runtime\n---\nINBOX_SLUG_PITFALL_VISIBLE\n",
    );
    put(
        f_inbox
            .cloud
            .join("20 - 🚀 Projects/inbox/inbox/pending.md"),
        "---\naction: create\nsource_harness: agy\nsource_device: dev\nproject: inbox\nsuggested_target: pitfalls/runtime.md\ncreated: 2026-12-23\nsummary: Pending proposal.\nread_when:\n  - Reviewing inbox proposals.\n---\nINBOX_PROPOSAL_HIDDEN\n",
    );
    successful(f_inbox.run(&[
        "attach",
        "--repo",
        f_inbox.repo.to_str().unwrap(),
        "--project-slug",
        "inbox",
        "--vault",
        f_inbox.cloud.to_str().unwrap(),
        "--privacy-tier",
        "cloud-ok",
        "--specs-authority",
        "repo",
    ]));
    let synced = f_inbox.text();
    assert!(synced.contains("INBOX_SLUG_PITFALL_VISIBLE"), "{synced}");
    assert!(!synced.contains("INBOX_PROPOSAL_HIDDEN"), "{synced}");
}
