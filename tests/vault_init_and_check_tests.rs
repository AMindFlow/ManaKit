use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MANAKIT_BIN: &str = env!("CARGO_BIN_EXE_manakit");

const DIR_INBOX: &str = "00 - 📪 Inbox";
const DIR_GLOBAL: &str = "10 - 🧠 Global";
const DIR_PROJECTS: &str = "20 - 🚀 Projects";
const DIR_ARCHIVE: &str = "90 - 📦 Archive";
const DIR_ATTACHMENTS: &str = "99 - 📎 Attachments";

const CANONICAL_TEMPLATE_FILES: &[&str] =
    &["README.md", "pitfalls/README.md", "handoffs/CURRENT.md"];
const CANONICAL_PROJECT_DIRS: &[&str] = &["pitfalls", "adr", "handoffs/archive", "inbox"];

const CANONICAL_ROOT_FILES: &[&str] = &["AGENTS.md", "Dashboard.md", "10 - 🧠 Global/README.md"];
const CANONICAL_ROOT_DIRS: &[&str] = &[
    "00 - 📪 Inbox/proposals",
    "00 - 📪 Inbox/quick-captures",
    "10 - 🧠 Global/preferences",
    "10 - 🧠 Global/standards",
    "10 - 🧠 Global/stack",
    "10 - 🧠 Global/playbooks",
    "90 - 📦 Archive",
    "99 - 📎 Attachments",
];

static NEXT_SANDBOX_ID: AtomicU64 = AtomicU64::new(0);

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
        let root =
            PathBuf::from("/tmp").join(format!("manakit-vault-test-{label}-{pid}-{nanos}-{seq}"));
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

    fn default_private_vault(&self) -> PathBuf {
        self.home.join("Documents").join("CoCo").join("Vault")
    }

    fn manakit_cmd(&self) -> Command {
        let mut cmd = Command::new(MANAKIT_BIN);
        cmd.env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env_remove("COCO_VAULT_DIR")
            .env_remove("COCO_LOCAL_PRIVATE_VAULT_DIR");
        cmd
    }

    fn run_manakit<I, S>(&self, args: I) -> CmdResult
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut cmd = self.manakit_cmd();
        cmd.args(args);
        run_command(cmd)
    }

    fn init_vault_with_demo(&self, vault_name: &str) -> PathBuf {
        let vault = self.path(vault_name);
        let priv_vault = self.path(&format!("{vault_name}-unused-private"));
        let init_res = self.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            vault.as_os_str(),
            OsStr::new("--private-vault"),
            priv_vault.as_os_str(),
            OsStr::new("--new-project"),
            OsStr::new("demo"),
        ]);
        init_res.assert_success("vault init --new-project demo");
        assert!(
            !priv_vault.exists(),
            "regular vault init + --new-project must not create private vault"
        );
        vault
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
        format!("{}\n{}", self.stdout, self.stderr)
    }

    fn assert_success(&self, context: &str) {
        assert!(
            self.success,
            "{context} expected exit 0, got {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.code, self.stdout, self.stderr
        );
    }

    fn assert_failure(&self, context: &str) {
        assert!(
            !self.success,
            "{context} expected non-zero exit, got 0\n--- stdout ---\n{}\n--- stderr ---\n{}",
            self.stdout, self.stderr
        );
    }
}

fn run_command(mut cmd: Command) -> CmdResult {
    let output = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn command {cmd:?}: {e}"));
    CmdResult {
        success: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap_or_else(|e| {
            panic!("failed to create parent dir {}: {e}", parent.display());
        });
    }
    fs::write(path, content).unwrap_or_else(|e| panic!("failed to write {}: {e}", path.display()));
}

fn append_line(path: &Path, line: &str) {
    let mut existing = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    if !existing.ends_with('\n') {
        existing.push('\n');
    }
    existing.push_str(line);
    existing.push('\n');
    fs::write(path, existing)
        .unwrap_or_else(|e| panic!("failed to update {}: {e}", path.display()));
}

fn collect_relative_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    collect_relative_files_rec(root, root, &mut files);
    files
}

fn collect_relative_files_rec(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read dir {}: {e}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("failed to read dir entry: {e}"));
        let path = entry.path();
        if path.is_dir() {
            collect_relative_files_rec(root, &path, out);
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or_else(|e| panic!("strip_prefix failed: {e}"))
                .to_path_buf();
            let bytes = fs::read(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            out.insert(rel, bytes);
        }
    }
}

fn assert_exact_v2_scaffold(root: &Path, project: Option<&str>) {
    let actual: BTreeSet<_> = collect_relative_files(root).into_keys().collect();
    let mut expected: BTreeSet<_> = CANONICAL_ROOT_FILES.iter().map(PathBuf::from).collect();
    for slug in ["_template"].into_iter().chain(project) {
        expected.extend(
            CANONICAL_TEMPLATE_FILES
                .iter()
                .map(|rel| Path::new(DIR_PROJECTS).join(slug).join(rel)),
        );
    }
    assert_eq!(actual, expected, "clean v2 scaffold");
    for dir in CANONICAL_ROOT_DIRS {
        assert!(root.join(dir).is_dir(), "missing {dir}");
    }
    for slug in ["_template"].into_iter().chain(project) {
        for dir in CANONICAL_PROJECT_DIRS {
            assert!(
                root.join(DIR_PROJECTS).join(slug).join(dir).is_dir(),
                "missing {slug}/{dir}"
            );
        }
    }
    for slug in ["_template"].into_iter().chain(project) {
        for deprecated in ["wiki", "specs"] {
            assert!(!root.join(DIR_PROJECTS).join(slug).join(deprecated).exists());
        }
    }
    for deprecated in ["profile", "decisions", "tech-stack"] {
        assert!(!root.join(DIR_GLOBAL).join(deprecated).exists());
    }
}

fn assert_no_tmpl_files(root: &Path) {
    let files = collect_relative_files(root);
    let tmpl_files: Vec<PathBuf> = files
        .keys()
        .filter(|rel| rel.extension().and_then(OsStr::to_str) == Some("tmpl"))
        .cloned()
        .collect();
    assert!(
        tmpl_files.is_empty(),
        "found leftover .tmpl files under {}: {:?}",
        root.display(),
        tmpl_files
    );
}

fn locate_vault_reference_dir() -> Option<PathBuf> {
    let mut cur = Some(Path::new(env!("CARGO_MANIFEST_DIR")));
    while let Some(dir) = cur {
        let candidate = dir.join("kickoff").join("vault-reference");
        if candidate.is_dir() {
            return Some(candidate);
        }
        cur = dir.parent();
    }
    None
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        out.push(TABLE[(n & 0x3f) as usize] as char);
        i += 3;
    }
    match bytes.len() - i {
        1 => {
            let n = (bytes[i] as u32) << 16;
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
            out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn openssl_program() -> &'static str {
    if Path::new("/usr/bin/openssl").is_file() {
        "/usr/bin/openssl"
    } else {
        "openssl"
    }
}

fn openssl_sha256_hex(path: &Path) -> String {
    let mut cmd = Command::new(openssl_program());
    cmd.args([OsStr::new("dgst"), OsStr::new("-sha256"), path.as_os_str()]);
    let res = run_command(cmd);
    res.assert_success("openssl dgst -sha256");
    let digest = res
        .stdout
        .split_whitespace()
        .last()
        .unwrap_or("")
        .to_ascii_lowercase();
    assert_eq!(
        digest.len(),
        64,
        "unexpected SHA-256 digest from openssl: {}",
        res.stdout
    );
    assert!(
        digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "non-hex SHA-256 digest: {digest}"
    );
    digest
}

// ============================================================================
// 1. `manakit vault init` tests (MK-VAULT-001)
// ============================================================================

#[test]
fn vault_v2_source_template_uses_exact_file_layout() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("vault-template");
    let actual: BTreeSet<_> = collect_relative_files(&source).into_keys().collect();
    let mut expected: BTreeSet<_> = CANONICAL_ROOT_FILES
        .iter()
        .map(|rel| PathBuf::from(format!("{rel}.tmpl")))
        .collect();
    expected.extend(
        CANONICAL_ROOT_DIRS
            .iter()
            .map(|dir| Path::new(dir).join(".gitkeep")),
    );
    let template = Path::new(DIR_PROJECTS).join("_template");
    expected.extend(
        CANONICAL_TEMPLATE_FILES
            .iter()
            .map(|rel| template.join(format!("{rel}.tmpl"))),
    );
    expected.extend(
        ["adr", "handoffs/archive", "inbox"]
            .into_iter()
            .map(|dir| template.join(dir).join(".gitkeep")),
    );
    assert_eq!(
        actual, expected,
        "exact Vault v2 embedded template source assets"
    );
}

#[test]
fn vault_init_fresh_creates_canonical_structure_without_private_vault_or_tmpl() {
    let sb = TestSandbox::new("init-fresh");
    let vault = sb.path("vault-default");

    let res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ]);
    res.assert_success("fresh vault init");

    for rel in CANONICAL_ROOT_FILES {
        assert!(
            vault.join(rel).is_file(),
            "expected file {} to exist after fresh vault init",
            vault.join(rel).display()
        );
    }

    let expected_dirs = [
        "00 - 📪 Inbox/proposals",
        "00 - 📪 Inbox/quick-captures",
        "10 - 🧠 Global/preferences",
        "10 - 🧠 Global/standards",
        "10 - 🧠 Global/stack",
        "10 - 🧠 Global/playbooks",
        "20 - 🚀 Projects/_template",
        DIR_ARCHIVE,
        DIR_ATTACHMENTS,
    ];
    for rel in expected_dirs {
        assert!(
            vault.join(rel).is_dir(),
            "expected directory {} to exist after fresh vault init",
            vault.join(rel).display()
        );
    }

    let template_dir = vault.join(DIR_PROJECTS).join("_template");
    for rel in CANONICAL_TEMPLATE_FILES {
        assert!(
            template_dir.join(rel).is_file(),
            "expected template file {} to exist",
            template_dir.join(rel).display()
        );
    }

    assert_exact_v2_scaffold(&vault, None);
    assert_no_tmpl_files(&vault);

    assert!(
        !sb.default_private_vault().exists(),
        "fresh vault init must NOT pre-create default private vault {}",
        sb.default_private_vault().display()
    );

    // Explicit --private-vault without --new-private-project must also remain uncreated.
    let vault2 = sb.path("vault-explicit-priv");
    let explicit_priv = sb.path("never-created-private-vault");
    let res2 = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault2.as_os_str(),
        OsStr::new("--private-vault"),
        explicit_priv.as_os_str(),
    ]);
    res2.assert_success("fresh vault init with explicit --private-vault");
    assert_no_tmpl_files(&vault2);
    assert!(
        !explicit_priv.exists(),
        "explicit --private-vault must NOT be created unless --new-private-project is passed"
    );
    assert!(!sb.default_private_vault().exists());
}

#[test]
fn vault_init_non_destructive_upgrade_preserves_existing_files_until_force() {
    let sb = TestSandbox::new("init-nondestructive");
    let vault = sb.path("vault-existing");

    let global_index = vault.join(DIR_GLOBAL).join("README.md");
    let global_user_note = vault.join(DIR_GLOBAL).join("stack/custom-rust.md");
    let existing_proj_pitfalls = vault.join(DIR_PROJECTS).join("existing/pitfalls/README.md");
    let existing_proj_readme = vault.join(DIR_PROJECTS).join("existing/README.md");
    let existing_proj_current = vault
        .join(DIR_PROJECTS)
        .join("existing/handoffs/CURRENT.md");

    let sentinel_index = b"---\nsummary: Custom existing global index sentinel.\n---\n\n# My Preserved Global Index\n";
    let sentinel_user_note = b"---\nsummary: User authored Rust note.\nread_when:\n  - Writing Rust code.\n---\n\n# Custom Note\n";
    let sentinel_proj_pitfalls = b"---\nsummary: Existing pitfalls MOC sentinel.\nread_when:\n  - Entering existing project.\n---\n\n# Existing Project\n";
    let sentinel_proj_readme =
        b"---\nsummary: Existing project README sentinel.\n---\n\n# Existing README\n";
    let sentinel_proj_current = b"---\nproject: existing\nprivacy_tier: cloud-ok\nlast_device: mac\nlast_harness: codex\nupdated: 2026-12-21T00:00:00\ngit_branch: main\ngit_commit: abcdef1\nstatus: active\n---\n\n# Existing Handoff\n";

    write_file(&global_index, std::str::from_utf8(sentinel_index).unwrap());
    write_file(
        &global_user_note,
        std::str::from_utf8(sentinel_user_note).unwrap(),
    );
    write_file(
        &existing_proj_pitfalls,
        std::str::from_utf8(sentinel_proj_pitfalls).unwrap(),
    );
    write_file(
        &existing_proj_readme,
        std::str::from_utf8(sentinel_proj_readme).unwrap(),
    );
    write_file(
        &existing_proj_current,
        std::str::from_utf8(sentinel_proj_current).unwrap(),
    );

    // Upgrade without --force must preserve all pre-existing files byte-for-byte.
    let res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ]);
    res.assert_success("non-destructive vault init");

    assert_eq!(fs::read(&global_index).unwrap(), sentinel_index);
    assert_eq!(fs::read(&global_user_note).unwrap(), sentinel_user_note);
    assert_eq!(
        fs::read(&existing_proj_pitfalls).unwrap(),
        sentinel_proj_pitfalls
    );
    assert_eq!(
        fs::read(&existing_proj_readme).unwrap(),
        sentinel_proj_readme
    );
    assert_eq!(
        fs::read(&existing_proj_current).unwrap(),
        sentinel_proj_current
    );

    // Missing scaffold files must still be created.
    assert!(vault.join("AGENTS.md").is_file());
    assert!(vault.join("Dashboard.md").is_file());
    assert!(vault.join(DIR_INBOX).join("proposals").is_dir());
    assert!(vault
        .join(DIR_PROJECTS)
        .join("_template/README.md")
        .is_file());

    // Re-running --new-project existing without --force must also preserve pre-existing files.
    let res_proj = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--new-project"),
        OsStr::new("existing"),
    ]);
    res_proj.assert_success("non-destructive --new-project existing");
    assert_eq!(
        fs::read(&existing_proj_pitfalls).unwrap(),
        sentinel_proj_pitfalls
    );
    assert_eq!(
        fs::read(&existing_proj_readme).unwrap(),
        sentinel_proj_readme
    );
    assert_eq!(
        fs::read(&existing_proj_current).unwrap(),
        sentinel_proj_current
    );

    // Passing --force overwrites template-managed files while keeping user-only files intact.
    let res_force = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--force"),
    ]);
    res_force.assert_success("vault init --force");
    assert_ne!(
        fs::read(&global_index).unwrap(),
        sentinel_index,
        "--force should overwrite template-managed 10 - Global/README.md"
    );
    assert_eq!(
        fs::read(&global_user_note).unwrap(),
        sentinel_user_note,
        "--force must not delete or alter custom user notes"
    );
    assert_eq!(
        fs::read(&existing_proj_readme).unwrap(),
        sentinel_proj_readme,
        "base vault init --force must not overwrite unrelated existing project notes"
    );
}

#[test]
fn vault_init_new_project_creates_cloud_ok_and_never_creates_private_vault() {
    let sb = TestSandbox::new("init-new-project");
    let vault = sb.path("vault-cloud");
    let priv_vault = sb.path("priv-vault-should-not-exist");
    let custom_code_path = sb.path("workspace/demo");

    let res_base = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--private-vault"),
        priv_vault.as_os_str(),
    ]);
    res_base.assert_success("base vault init");
    assert!(!priv_vault.exists());

    let res_proj = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--private-vault"),
        priv_vault.as_os_str(),
        OsStr::new("--new-project"),
        OsStr::new("demo"),
        OsStr::new("--code-path"),
        custom_code_path.as_os_str(),
    ]);
    res_proj.assert_success("vault init --new-project demo");

    let demo_dir = vault.join(DIR_PROJECTS).join("demo");
    assert!(demo_dir.is_dir(), "expected demo project directory");
    assert!(demo_dir.join("handoffs/archive").is_dir());
    for rel in CANONICAL_TEMPLATE_FILES {
        let path = demo_dir.join(rel);
        assert!(
            path.is_file(),
            "expected scaffolded project file {}",
            path.display()
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("{{PROJECT_NAME}}"),
            "unresolved {{{{PROJECT_NAME}}}} placeholder in {}",
            path.display()
        );
    }

    let current_md = fs::read_to_string(demo_dir.join("handoffs/CURRENT.md")).unwrap();
    assert!(
        current_md.contains("privacy_tier: cloud-ok"),
        "expected cloud-ok in demo handoffs/CURRENT.md:\n{current_md}"
    );
    assert!(
        current_md.contains("project: demo"),
        "expected project: demo in handoffs/CURRENT.md:\n{current_md}"
    );

    let hub_md = fs::read_to_string(demo_dir.join("README.md")).unwrap();
    assert!(
        hub_md.contains("privacy_tier: cloud-ok") && !hub_md.contains("LOCAL_ONLY"),
        "expected cloud-ok marker in demo README.md:\n{hub_md}"
    );

    let custom_code_str = custom_code_path.to_string_lossy();
    let project_files = collect_relative_files(&demo_dir);
    let has_code_path = project_files
        .values()
        .any(|bytes| String::from_utf8_lossy(bytes).contains(custom_code_str.as_ref()));
    assert!(
        has_code_path,
        "expected --code-path ({custom_code_str}) to be rendered in demo project files"
    );

    assert_exact_v2_scaffold(&vault, Some("demo"));
    assert_no_tmpl_files(&vault);
    assert!(
        !priv_vault.exists(),
        "--new-project must STILL NOT create --private-vault"
    );
    assert!(!sb.default_private_vault().exists());

    let check_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ]);
    check_res.assert_success("vault check --strict after --new-project demo");

    // Direct --new-project on a brand-new vault directory must also never create --private-vault.
    let direct_vault = sb.path("vault-direct-proj");
    let direct_priv = sb.path("priv-direct-should-not-exist");
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        direct_vault.as_os_str(),
        OsStr::new("--private-vault"),
        direct_priv.as_os_str(),
        OsStr::new("--new-project"),
        OsStr::new("demo"),
    ])
    .assert_success("direct vault init --new-project demo");
    assert!(direct_vault
        .join(DIR_PROJECTS)
        .join("demo/handoffs/CURRENT.md")
        .is_file());
    assert!(
        !direct_priv.exists(),
        "direct --new-project must not create --private-vault"
    );
}

#[test]
fn vault_init_new_private_project_lazily_creates_private_vault_with_zero_cloud_writes() {
    let sb = TestSandbox::new("init-new-private-project");
    let cloud_vault = sb.path("vault-cloud");
    let priv_vault = sb.path("vault-private-local");
    let custom_code_path = sb.path("workspace/secret-proj");

    let res_base = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud_vault.as_os_str(),
        OsStr::new("--private-vault"),
        priv_vault.as_os_str(),
    ]);
    res_base.assert_success("base cloud vault init");
    assert!(
        !priv_vault.exists(),
        "private vault must not exist before --new-private-project"
    );

    let cloud_snapshot_before = collect_relative_files(&cloud_vault);

    let res_priv = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud_vault.as_os_str(),
        OsStr::new("--private-vault"),
        priv_vault.as_os_str(),
        OsStr::new("--new-private-project"),
        OsStr::new("secret-proj"),
        OsStr::new("--code-path"),
        custom_code_path.as_os_str(),
    ]);
    res_priv.assert_success("vault init --new-private-project secret-proj");

    // Private vault is lazily initialized with isomorphic project layout.
    assert!(priv_vault.is_dir());
    assert!(priv_vault.join("AGENTS.md").is_file());
    assert!(priv_vault.join(DIR_ARCHIVE).is_dir());
    assert!(priv_vault.join(DIR_ATTACHMENTS).is_dir());

    let secret_dir = priv_vault.join(DIR_PROJECTS).join("secret-proj");
    assert!(secret_dir.is_dir());
    for rel in CANONICAL_TEMPLATE_FILES {
        let path = secret_dir.join(rel);
        assert!(
            path.is_file(),
            "expected private project file {}",
            path.display()
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("{{PROJECT_NAME}}"),
            "unresolved {{{{PROJECT_NAME}}}} placeholder in {}",
            path.display()
        );
    }

    let current_md = fs::read_to_string(secret_dir.join("handoffs/CURRENT.md")).unwrap();
    assert!(
        current_md.contains("privacy_tier: LOCAL_ONLY"),
        "expected privacy_tier: LOCAL_ONLY in private project handoffs/CURRENT.md:\n{current_md}"
    );
    assert!(
        !current_md.contains("privacy_tier: cloud-ok"),
        "private project handoffs/CURRENT.md must not contain cloud-ok:\n{current_md}"
    );

    let hub_md = fs::read_to_string(secret_dir.join("README.md")).unwrap();
    assert!(
        hub_md.contains("privacy_tier: LOCAL_ONLY") && !hub_md.contains("cloud-ok"),
        "expected LOCAL_ONLY marker in private project README.md:\n{hub_md}"
    );
    assert_exact_v2_scaffold(&priv_vault, Some("secret-proj"));
    let private_template =
        fs::read_to_string(priv_vault.join(DIR_PROJECTS).join("_template/README.md")).unwrap();
    assert!(
        private_template.contains("privacy_tier: LOCAL_ONLY")
            && !private_template.contains("cloud-ok")
    );
    let private_policy = fs::read_to_string(priv_vault.join("AGENTS.md")).unwrap();
    for required in [
        "LOCAL_ONLY",
        "00 - 📪 Inbox/proposals",
        "10 - 🧠 Global",
        "20 - 🚀 Projects",
    ] {
        assert!(
            private_policy.contains(required),
            "private policy missing {required}"
        );
    }
    assert_no_tmpl_files(&priv_vault);

    // The symmetric private global zones accept knowledge and pending proposals independently.
    let private_global = priv_vault.join(DIR_GLOBAL);
    write_file(
        &private_global.join("preferences/local.md"),
        "---\nsummary: Private cross-project preference.\nread_when:\n  - Configuring internal projects.\n---\n# Private preference\n",
    );
    append_line(&private_global.join("README.md"), "[[preferences/local]]");
    write_file(
        &priv_vault.join(DIR_INBOX).join("proposals/local.md"),
        "---\naction: create\nsource_harness: codex\nsource_device: mac-test\nproject: secret-proj\nsuggested_target: 10 - 🧠 Global/preferences/local.md\ncreated: 2026-12-21\nsummary: Private proposal.\nread_when:\n  - Triaging internal memory.\n---\n# Private proposal\n",
    );

    // Zero files for secret-proj may be written into the cloud vault.
    assert!(
        !cloud_vault.join(DIR_PROJECTS).join("secret-proj").exists(),
        "secret-proj must NOT be written into cloud vault"
    );
    let cloud_snapshot_after = collect_relative_files(&cloud_vault);
    assert_eq!(
        cloud_snapshot_before, cloud_snapshot_after,
        "--new-private-project must write zero files into cloud vault"
    );

    // Private vault must pass check under --allow-local-only --strict.
    let check_priv = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        priv_vault.as_os_str(),
        OsStr::new("--allow-local-only"),
        OsStr::new("--strict"),
    ]);
    check_priv.assert_success("vault check --allow-local-only --strict on private vault");
    assert!(check_priv.combined().contains("0 error(s), 0 warning(s)"));
}

#[test]
fn vault_init_rejects_private_project_for_same_vault_or_cloud_sync_paths() {
    let sb = TestSandbox::new("init-reject-cloud-private");
    let cloud_vault = sb.path("cloud-vault");

    let res_base = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud_vault.as_os_str(),
    ]);
    res_base.assert_success("base vault init");

    // 1. --private-vault equals --vault
    let same_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud_vault.as_os_str(),
        OsStr::new("--private-vault"),
        cloud_vault.as_os_str(),
        OsStr::new("--new-private-project"),
        OsStr::new("blocked-same"),
    ]);
    same_res.assert_failure("--new-private-project with --private-vault == --vault");
    assert!(
        !cloud_vault.join(DIR_PROJECTS).join("blocked-same").exists(),
        "blocked-same must not be created inside cloud vault"
    );

    // 2. Cloud-sync paths: Google Drive, CloudStorage, Mobile Documents (all under /tmp sandbox)
    let forbidden_cloud_sync_paths = [
        sb.path("Google Drive/Mirrors/private-vault"),
        sb.path("Library/CloudStorage/GoogleDrive-user/private-vault"),
        sb.path("Library/Mobile Documents/com~apple~CloudDocs/private-vault"),
    ];

    for (idx, bad_priv) in forbidden_cloud_sync_paths.iter().enumerate() {
        let slug = format!("blocked-sync-{idx}");
        let res = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            cloud_vault.as_os_str(),
            OsStr::new("--private-vault"),
            bad_priv.as_os_str(),
            OsStr::new("--new-private-project"),
            OsStr::new(&slug),
        ]);
        res.assert_failure(&format!(
            "--new-private-project into cloud-sync path {}",
            bad_priv.display()
        ));
        assert!(
            !bad_priv.join(DIR_PROJECTS).join(&slug).exists(),
            "private project must not be created inside cloud-sync path {}",
            bad_priv.display()
        );
    }
}

// ============================================================================
// 2. `manakit vault check` parity, exclude, frontmatter, links, orphans, .git
// ============================================================================

#[test]
fn vault_check_fresh_init_passes_manakit_strict() {
    let sb = TestSandbox::new("check-parity-fresh");
    let vault = sb.path("fresh-vault");

    let init_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ]);
    init_res.assert_success("fresh vault init");

    let manakit_check = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ]);
    manakit_check.assert_success("manakit vault check --strict on fresh init");
    assert!(
        manakit_check
            .combined()
            .contains("0 error(s), 0 warning(s)"),
        "expected '0 error(s), 0 warning(s)' in manakit vault check output:\n{}",
        manakit_check.combined()
    );
}

#[test]
fn vault_check_readonly_rejects_kickoff_vault_v1_reference() {
    let sb = TestSandbox::new("check-readonly-ref");
    let vault_ref = locate_vault_reference_dir().unwrap_or_else(|| {
        // The historical reference is not present in standalone CI checkouts.
        let fixture = sb.init_vault_with_demo("v1-reference-fallback");
        write_file(
            &fixture.join(DIR_GLOBAL).join("00-Index.md"),
            "# Legacy index\n",
        );
        fixture
    });
    let before = collect_relative_files(&vault_ref);
    let res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault_ref.as_os_str(),
        OsStr::new("--strict"),
    ]);
    res.assert_failure("Vault v2 rejects the deprecated v1 reference");
    assert!(res.combined().contains("00-Index.md"), "{}", res.combined());
    assert_eq!(
        before,
        collect_relative_files(&vault_ref),
        "check must not modify the reference"
    );
}

#[test]
fn vault_check_exclude_flag_skips_repeatable_relative_prefixes() {
    let sb = TestSandbox::new("check-exclude");
    let vault = sb.path("vault-excl");

    let init_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ]);
    init_res.assert_success("vault init");

    let bad1 = vault.join(DIR_GLOBAL).join("stack/wip-dir/missing-fm.md");
    let bad2 = vault
        .join(DIR_GLOBAL)
        .join("standards/draft-dir/missing-fm.md");
    write_file(&bad1, "# Missing Frontmatter 1\n");
    write_file(&bad2, "# Missing Frontmatter 2\n");

    let fail_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
    ]);
    fail_res.assert_failure("vault check without --exclude should fail on invalid files");

    let pass_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--exclude"),
        OsStr::new("10 - 🧠 Global/stack/wip-dir"),
        OsStr::new("--exclude"),
        OsStr::new("10 - 🧠 Global/standards/draft-dir"),
        OsStr::new("--strict"),
    ]);
    pass_res.assert_success("vault check with repeatable --exclude flags should pass");
}

#[test]
fn vault_check_rejects_frontmatter_structural_violations() {
    let cases: &[(&str, &str)] = &[
        (
            "over-20-lines",
            "---\n\
summary: Valid summary but frontmatter exceeds twenty lines.\n\
read_when:\n\
  - Checking twenty line frontmatter cap.\n\
tags:\n\
  - t01\n\
  - t02\n\
  - t03\n\
  - t04\n\
  - t05\n\
  - t06\n\
  - t07\n\
  - t08\n\
  - t09\n\
  - t10\n\
  - t11\n\
  - t12\n\
  - t13\n\
  - t14\n\
  - t15\n\
  - t16\n\
  - t17\n\
  - t18\n\
---\n\n# Over 20 Lines\n",
        ),
        (
            "tabs",
            "---\n\
summary: Frontmatter containing tab indentation.\n\
read_when:\n\
\t- Tab indented item must be rejected.\n\
---\n\n# Tabs\n",
        ),
        (
            "block-scalar-pipe",
            "---\n\
summary: |\n\
  Block scalar summary must be rejected.\n\
read_when:\n\
  - Checking literal block scalar rejection.\n\
---\n\n# Block Scalar Pipe\n",
        ),
        (
            "block-scalar-folded",
            "---\n\
summary: >\n\
  Folded block scalar summary must be rejected.\n\
read_when:\n\
  - Checking folded block scalar rejection.\n\
---\n\n# Block Scalar Folded\n",
        ),
        (
            "duplicate-keys",
            "---\n\
summary: First summary value.\n\
summary: Duplicate summary value.\n\
read_when:\n\
  - Checking duplicate key detection.\n\
---\n\n# Duplicate Keys\n",
        ),
        (
            "summary-over-160",
            "---\n\
summary: This summary intentionally exceeds the strict one hundred and sixty character hard ceiling enforced by check_vault so that frontmatter summary length enforcement is reliably triggered.\n\
read_when:\n\
  - Checking summary max length enforcement.\n\
---\n\n# Summary Over 160\n",
        ),
        (
            "read-when-over-5",
            "---\n\
summary: Frontmatter with six read_when items exceeds the 1-5 cap.\n\
read_when:\n\
  - Trigger condition one.\n\
  - Trigger condition two.\n\
  - Trigger condition three.\n\
  - Trigger condition four.\n\
  - Trigger condition five.\n\
  - Trigger condition six.\n\
---\n\n# Too Many read_when Items\n",
        ),
    ];

    for (name, content) in cases {
        let sb = TestSandbox::new(&format!("fm-{name}"));
        let vault = sb.path("vault");
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            vault.as_os_str(),
        ])
        .assert_success("vault init");

        let note = vault.join(DIR_GLOBAL).join(format!("stack/{name}.md"));
        write_file(&note, content);
        append_line(
            &vault.join(DIR_GLOBAL).join("README.md"),
            &format!("- [{name}](stack/{name}.md)"),
        );

        let res = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ]);
        res.assert_failure(&format!("frontmatter violation '{name}' must fail"));
    }
}

#[test]
fn vault_check_rejects_frontmatter_enum_and_superseded_violations() {
    // 1. Invalid proposal `action` enum
    {
        let sb = TestSandbox::new("enum-action");
        let vault = sb.init_vault_with_demo("vault");
        let proposal = vault
            .join(DIR_INBOX)
            .join("proposals/2026-12-21-bad-action.md");
        write_file(
            &proposal,
            "---\n\
action: delete\n\
source_harness: codex\n\
source_device: mac-test\n\
project: demo\n\
suggested_target: 10 - 🧠 Global/stack/demo.md\n\
created: 2026-12-21\n\
summary: Proposal with disallowed action enum.\n\
read_when:\n\
  - Reviewing proposal enum validation.\n\
---\n\n# Bad Action Proposal\n",
        );
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure("invalid proposal action enum must fail");
    }

    // 2. A project hub requires a code path and recognized status/privacy enums.
    {
        let sb = TestSandbox::new("enum-hub");
        let vault = sb.init_vault_with_demo("vault");
        let hub = vault.join(DIR_PROJECTS).join("demo/README.md");
        let original = fs::read_to_string(&hub).unwrap();
        for malformed in [
            original.replace("status: active", "status: draft"),
            original.replace("privacy_tier: cloud-ok", "privacy_tier: internal-only"),
            original
                .lines()
                .filter(|line| !line.starts_with("code_path:"))
                .collect::<Vec<_>>()
                .join("\n"),
        ] {
            assert_ne!(original, malformed);
            write_file(&hub, &malformed);
            check_vault(&sb, &vault).assert_failure("invalid project hub frontmatter must fail");
        }
        for status in ["active", "paused", "archived"] {
            write_file(
                &hub,
                &original.replace("status: active", &format!("status: {status}")),
            );
            check_vault(&sb, &vault).assert_success(status);
        }
    }

    // 3. Invalid ADR `status` enum
    {
        let sb = TestSandbox::new("enum-adr-status");
        let vault = sb.init_vault_with_demo("vault");
        let adr_file = vault.join(DIR_PROJECTS).join("demo/adr/ADR-bad.md");
        write_file(
            &adr_file,
            "---\n\
summary: ADR with invalid status enum.\n\
read_when:\n\
  - Reviewing ADR status validation.\n\
status: pending\n\
---\n\n# Bad ADR\n",
        );
        append_line(
            &vault.join(DIR_PROJECTS).join("demo/README.md"),
            "- [Bad ADR](adr/ADR-bad.md)",
        );
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure("invalid ADR status enum must fail");
    }

    // 4. Invalid handoff `privacy_tier` enum
    {
        let sb = TestSandbox::new("enum-privacy-tier");
        let vault = sb.init_vault_with_demo("vault");
        let current = vault.join(DIR_PROJECTS).join("demo/handoffs/CURRENT.md");
        let content = fs::read_to_string(&current).unwrap();
        let mutated = content.replace("privacy_tier: cloud-ok", "privacy_tier: internal-only");
        assert_ne!(
            content, mutated,
            "expected privacy_tier: cloud-ok in CURRENT.md"
        );
        write_file(&current, &mutated);
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure("invalid handoff privacy_tier enum must fail");
    }

    // 5. ADR `status: superseded` without `superseded_by` fails; adding valid `superseded_by` passes.
    {
        let sb = TestSandbox::new("superseded-adr");
        let vault = sb.init_vault_with_demo("vault");
        let adr_old = vault.join(DIR_PROJECTS).join("demo/adr/ADR-001-old.md");
        let adr_new = vault.join(DIR_PROJECTS).join("demo/adr/ADR-002-new.md");
        write_file(
            &adr_new,
            "---\n\
summary: Replacement accepted ADR.\n\
read_when:\n\
  - Reading active architecture decisions.\n\
status: accepted\n\
---\n\n# ADR-002 New\n",
        );
        write_file(
            &adr_old,
            "---\n\
summary: Superseded ADR missing superseded_by.\n\
read_when:\n\
  - Reading superseded ADR history.\n\
status: superseded\n\
---\n\n# ADR-001 Old\n",
        );
        let readme = vault.join(DIR_PROJECTS).join("demo/README.md");
        append_line(&readme, "- [ADR-001](adr/ADR-001-old.md)");
        append_line(&readme, "- [ADR-002](adr/ADR-002-new.md)");

        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure("ADR with status: superseded and no superseded_by must fail");

        write_file(
            &adr_old,
            "---\n\
summary: Superseded ADR with valid superseded_by.\n\
read_when:\n\
  - Reading superseded ADR history.\n\
status: superseded\n\
superseded_by: \"[[ADR-002-new]]\"\n\
---\n\n# ADR-001 Old\n",
        );
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
            OsStr::new("--strict"),
        ])
        .assert_success("ADR with status: superseded and valid superseded_by should pass");
    }

    // 6. A global knowledge note requires read_when and can have optional status.
    {
        let sb = TestSandbox::new("global-knowledge");
        let vault = sb.init_vault_with_demo("vault");
        let note = vault.join(DIR_GLOBAL).join("standards/version-policy.md");
        write_file(
            &note,
            "---\nsummary: Version policy.\nstatus: active\n---\n# Versions\n",
        );
        append_line(
            &vault.join(DIR_GLOBAL).join("README.md"),
            "- [Versions](standards/version-policy.md)",
        );
        check_vault(&sb, &vault).assert_failure("global knowledge requires read_when");
        write_file(&note, "---\nsummary: Version policy.\nread_when:\n  - Releasing\nstatus: active\n---\n# Versions\n");
        check_vault(&sb, &vault).assert_success("global knowledge permits status");
    }
}

#[test]
fn vault_check_rejects_broken_and_escaping_links_while_ignoring_code_blocks() {
    // Positive sanity check: fake broken links inside inline code and fenced blocks are ignored.
    {
        let sb = TestSandbox::new("links-code-exempt");
        let vault = sb.path("vault");
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            vault.as_os_str(),
        ])
        .assert_success("vault init");

        let note = vault.join(DIR_GLOBAL).join("stack/code-samples.md");
        write_file(
            &note,
            "---\n\
summary: Note with links only inside code spans and fences.\n\
read_when:\n\
  - Verifying code span and fence link exclusions.\n\
---\n\n\
# Code Examples\n\n\
Inline code: `[not-real](./missing.md)` and `[[MissingInlineTarget]]`.\n\n\
```markdown\n\
[fenced-missing](./does-not-exist.md)\n\
[[MissingFencedTarget]]\n\
[escape](../../../../../../../etc/passwd)\n\
```\n",
        );
        append_line(
            &vault.join(DIR_GLOBAL).join("README.md"),
            "- [Code Samples](stack/code-samples.md)",
        );
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
            OsStr::new("--strict"),
        ])
        .assert_success("links inside code spans and fenced code blocks must not fail");
    }

    let bad_link_cases: &[(&str, &str)] = &[
        (
            "broken-relative-md-link",
            "See [missing target](./does-not-exist.md) for details.",
        ),
        (
            "broken-wikilink",
            "Reference to [[CompletelyMissingWikilinkTarget]].",
        ),
        (
            "escape-vault-root-md",
            "Attempt to escape: [passwd](../../../../../../../etc/passwd).",
        ),
        (
            "escape-vault-root-wikilink",
            "Attempt to escape via wiki: [[../../../../../../../etc/passwd]].",
        ),
    ];

    for (name, body_line) in bad_link_cases {
        let sb = TestSandbox::new(&format!("link-{name}"));
        let vault = sb.path("vault");
        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            vault.as_os_str(),
        ])
        .assert_success("vault init");

        let note = vault.join(DIR_GLOBAL).join(format!("stack/{name}.md"));
        write_file(
            &note,
            &format!(
                "---\n\
summary: Link validation negative test case ({name}).\n\
read_when:\n\
  - Testing link validation failure modes.\n\
---\n\n# {name}\n\n{body_line}\n"
            ),
        );
        append_line(
            &vault.join(DIR_GLOBAL).join("README.md"),
            &format!("- [{name}](stack/{name}.md)"),
        );

        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure(&format!("link violation '{name}' must fail"));
    }
}

#[test]
fn vault_check_orphans_detects_unreferenced_managed_note_and_exempts_governance_files() {
    let sb = TestSandbox::new("check-orphans");
    let vault = sb.init_vault_with_demo("vault");

    // Unlinked exempt files: root AGENTS.md, Dashboard.md, project hubs and MOCs,
    // 00 - Inbox/proposals/*, project inbox/*, and handoffs/CURRENT.md.
    write_file(
        &vault
            .join(DIR_INBOX)
            .join("proposals/2026-12-21-global-idea.md"),
        "---\n\
action: create\n\
source_harness: codex\n\
source_device: mac-test\n\
project: demo\n\
suggested_target: 10 - 🧠 Global/stack/idea.md\n\
created: 2026-12-21\n\
summary: Exempt unlinked inbox proposal.\n\
read_when:\n\
  - Triaging pending global inbox proposals.\n\
---\n\n# Global Proposal\n",
    );
    write_file(
        &vault
            .join(DIR_PROJECTS)
            .join("demo/inbox/2026-12-21-project-idea.md"),
        "---\n\
action: update\n\
source_harness: agy\n\
source_device: mac-test\n\
project: demo\n\
suggested_target: 20 - 🚀 Projects/demo/pitfalls/runtime.md\n\
created: 2026-12-21\n\
summary: Exempt unlinked project inbox proposal.\n\
read_when:\n\
  - Triaging pending demo inbox proposals.\n\
---\n\n# Project Proposal\n",
    );

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--check-orphans"),
        OsStr::new("--strict"),
    ])
    .assert_success("exempt files (AGENTS.md, Dashboard.md, proposals/, inbox/, CURRENT.md) must pass --check-orphans");

    // Inject unreferenced managed note in 10 - Global/stack/orphan.md.
    let orphan_note = vault.join(DIR_GLOBAL).join("stack/orphan.md");
    write_file(
        &orphan_note,
        "---\n\
summary: Valid managed note with zero inbound links.\n\
read_when:\n\
  - Testing orphan detection under --check-orphans.\n\
---\n\n# Unreferenced Orphan Note\n",
    );

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--check-orphans"),
    ])
    .assert_failure(
        "unreferenced managed note 10 - Global/stack/orphan.md must fail under --check-orphans",
    );

    // Once linked from 10 - Global/README.md, --check-orphans --strict must pass again.
    append_line(
        &vault.join(DIR_GLOBAL).join("README.md"),
        "- [Orphan Note](stack/orphan.md)",
    );
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--check-orphans"),
        OsStr::new("--strict"),
    ])
    .assert_success("linking orphan note from README.md must resolve orphan error");
}

#[test]
fn vault_check_rejects_git_directory_at_vault_root() {
    let sb = TestSandbox::new("check-root-git");
    let vault = sb.path("vault-with-git");

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
    ])
    .assert_success("vault init");

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ])
    .assert_success("baseline vault check before .git creation");

    write_file(&vault.join(".git/HEAD"), "ref: refs/heads/main\n");

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
    ])
    .assert_failure(".git directory at vault root must be rejected");
}

// ============================================================================
// 3. `_workernel/` boundary, `PRIVACY_TIER`, and `--verify-approvals` (MK-VAULT-003)
// ============================================================================

#[test]
fn vault_check_workernel_boundary_allows_valid_objects_and_rejects_stray_files() {
    let sb = TestSandbox::new("check-workernel-boundary");
    let vault = sb.init_vault_with_demo("vault");
    let wk = vault.join(DIR_PROJECTS).join("demo/_workernel");

    // All whitelisted machine objects under _workernel/ must pass --strict.
    write_file(
        &wk.join("project.json"),
        r#"{"schema_version":1,"project_slug":"demo"}"#,
    );
    write_file(
        &wk.join("checkpoints/CP-001.json"),
        r#"{"schema_version":1,"checkpoint_id":"CP-001"}"#,
    );
    write_file(
        &wk.join("evidence/EV-pub-abc.json"),
        r#"{"schema_version":1,"evidence_id":"EV-pub-abc"}"#,
    );
    write_file(
        &wk.join("approvals/AP-abc.json"),
        r#"{"schema_version":1,"approval_id":"AP-abc"}"#,
    );
    write_file(&wk.join("restricted/r1.enc"), "opaque-ciphertext-payload");

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ])
    .assert_success("valid _workernel/ machine objects must pass --strict");

    let forbidden_strays = [
        ("manual.md", "# Stray manual markdown inside _workernel\n"),
        ("LATEST.json", r#"{"checkpoint_id":"CP-001"}"#),
        ("runtime.db", "SQLite format 3\0fake-db-bytes"),
    ];

    for (rel, content) in forbidden_strays {
        let stray_path = wk.join(rel);
        write_file(&stray_path, content);

        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ])
        .assert_failure(&format!("stray _workernel/{rel} must be rejected"));

        fs::remove_file(&stray_path).unwrap();
    }

    // After removing all strays, vault passes cleanly again.
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ])
    .assert_success("vault check --strict after removing _workernel strays");
}

#[test]
fn vault_check_local_only_cloud_leak_and_allow_local_only_mode() {
    // 1. LOCAL_ONLY in handoffs/CURRENT.md inside cloud Vault triggers LOCAL_ONLY_CLOUD_LEAK.
    {
        let sb = TestSandbox::new("leak-current");
        let vault = sb.init_vault_with_demo("cloud-vault");
        let current = vault.join(DIR_PROJECTS).join("demo/handoffs/CURRENT.md");
        let original = fs::read_to_string(&current).unwrap();
        let leaked = original.replace("privacy_tier: cloud-ok", "privacy_tier: LOCAL_ONLY");
        assert_ne!(original, leaked);
        write_file(&current, &leaked);

        let res = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ]);
        res.assert_failure("LOCAL_ONLY in cloud vault CURRENT.md must fail");
        assert!(
            res.combined().contains("LOCAL_ONLY_CLOUD_LEAK"),
            "expected LOCAL_ONLY_CLOUD_LEAK in output:\n{}",
            res.combined()
        );
    }

    // 2. LOCAL_ONLY in project README.md inside cloud Vault triggers LOCAL_ONLY_CLOUD_LEAK.
    {
        let sb = TestSandbox::new("leak-hub");
        let vault = sb.init_vault_with_demo("cloud-vault");
        let hub = vault.join(DIR_PROJECTS).join("demo/README.md");
        let original = fs::read_to_string(&hub).unwrap();
        let leaked = if original.contains("cloud-ok") {
            original.replace("cloud-ok", "LOCAL_ONLY")
        } else {
            format!("{original}\n- privacy_tier: LOCAL_ONLY\n")
        };
        write_file(&hub, &leaked);

        let res = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ]);
        res.assert_failure("LOCAL_ONLY in cloud vault project README.md must fail");
        assert!(
            res.combined().contains("LOCAL_ONLY_CLOUD_LEAK"),
            "expected LOCAL_ONLY_CLOUD_LEAK in output:\n{}",
            res.combined()
        );
    }

    // 3. Private Vault fails without --allow-local-only and passes with --allow-local-only.
    {
        let sb = TestSandbox::new("private-allow-local");
        let cloud_vault = sb.path("cloud-vault");
        let priv_vault = sb.path("private-vault");

        sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("init"),
            OsStr::new("--vault"),
            cloud_vault.as_os_str(),
            OsStr::new("--private-vault"),
            priv_vault.as_os_str(),
            OsStr::new("--new-private-project"),
            OsStr::new("secret-proj"),
        ])
        .assert_success("vault init --new-private-project secret-proj");

        let res_without_flag = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            priv_vault.as_os_str(),
        ]);
        res_without_flag.assert_failure("private vault without --allow-local-only must fail");
        assert!(
            res_without_flag
                .combined()
                .contains("LOCAL_ONLY_CLOUD_LEAK"),
            "expected LOCAL_ONLY_CLOUD_LEAK without --allow-local-only:\n{}",
            res_without_flag.combined()
        );

        let res_with_flag = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            priv_vault.as_os_str(),
            OsStr::new("--allow-local-only"),
            OsStr::new("--strict"),
        ]);
        res_with_flag.assert_success("private vault with --allow-local-only --strict must pass");
    }
}

#[test]
fn vault_check_repo_privacy_tier_conflict_detection() {
    let sb = TestSandbox::new("privacy-tier-conflict");
    let cloud_vault = sb.path("cloud-vault");
    let priv_vault = sb.path("private-vault");
    let repo_dir = sb.path("conflict-demo");
    fs::create_dir_all(&repo_dir).unwrap();

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud_vault.as_os_str(),
        OsStr::new("--private-vault"),
        priv_vault.as_os_str(),
        OsStr::new("--new-private-project"),
        OsStr::new("conflict-demo"),
        OsStr::new("--code-path"),
        repo_dir.as_os_str(),
    ])
    .assert_success("init private project conflict-demo");

    // Repo manakit.toml declares cloud-ok, contradicting Vault project README.md (LOCAL_ONLY).
    let manakit_toml = repo_dir.join("manakit.toml");
    write_file(
        &manakit_toml,
        "privacy_tier = \"cloud-ok\"\n\
project_slug = \"conflict-demo\"\n\n\
[project]\n\
name = \"conflict-demo\"\n\
slug = \"conflict-demo\"\n\
privacy_tier = \"cloud-ok\"\n\n\
[vault]\n\
project = \"conflict-demo\"\n\
project_slug = \"conflict-demo\"\n\
privacy_tier = \"cloud-ok\"\n",
    );

    let conflict_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        priv_vault.as_os_str(),
        OsStr::new("--allow-local-only"),
        OsStr::new("--repo"),
        repo_dir.as_os_str(),
    ]);
    conflict_res.assert_failure("privacy tier mismatch between manakit.toml and Vault README.md");
    assert!(
        conflict_res.combined().contains("PRIVACY_TIER_CONFLICT"),
        "expected PRIVACY_TIER_CONFLICT in output:\n{}",
        conflict_res.combined()
    );

    // Aligning manakit.toml to LOCAL_ONLY resolves the conflict.
    write_file(
        &manakit_toml,
        "privacy_tier = \"LOCAL_ONLY\"\n\
project_slug = \"conflict-demo\"\n\n\
[project]\n\
name = \"conflict-demo\"\n\
slug = \"conflict-demo\"\n\
privacy_tier = \"LOCAL_ONLY\"\n\n\
[vault]\n\
project = \"conflict-demo\"\n\
project_slug = \"conflict-demo\"\n\
privacy_tier = \"LOCAL_ONLY\"\n",
    );

    let aligned_res = sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        priv_vault.as_os_str(),
        OsStr::new("--allow-local-only"),
        OsStr::new("--repo"),
        repo_dir.as_os_str(),
        OsStr::new("--strict"),
    ]);
    aligned_res.assert_success("matching LOCAL_ONLY privacy tier should pass");

    // Each policy document must independently agree with manakit.toml.
    for rel in ["README.md", "handoffs/CURRENT.md"] {
        let policy = priv_vault
            .join(DIR_PROJECTS)
            .join("conflict-demo")
            .join(rel);
        let original = fs::read_to_string(&policy).unwrap();
        let mismatch = original.replace("LOCAL_ONLY", "cloud-ok");
        assert_ne!(original, mismatch);
        write_file(&policy, &mismatch);
        let result = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            priv_vault.as_os_str(),
            OsStr::new("--allow-local-only"),
            OsStr::new("--repo"),
            repo_dir.as_os_str(),
        ]);
        result.assert_failure(rel);
        assert!(
            result.combined().contains("PRIVACY_TIER_CONFLICT"),
            "{}",
            result.combined()
        );
        write_file(&policy, &original);
    }
}

#[test]
fn vault_check_verify_approvals_ecdsa_p256_valid_and_tamper_detection() {
    let sb = TestSandbox::new("verify-approvals");
    let vault = sb.init_vault_with_demo("vault");
    let wk = vault.join(DIR_PROJECTS).join("demo/_workernel");
    let keys_dir = sb.path("ephemeral-keys");
    fs::create_dir_all(&keys_dir).unwrap();

    let priv_pem = keys_dir.join("priv.pem");
    let pub_pem = keys_dir.join("pub.pem");
    let jcs_path = keys_dir.join("approval-jcs.bin");
    let sig_der_path = keys_dir.join("approval.sig.der");

    // Generate ephemeral ECDSA P-256 keypair in /tmp via /usr/bin/openssl.
    let mut gen_cmd = Command::new(openssl_program());
    gen_cmd.args([
        OsStr::new("ecparam"),
        OsStr::new("-name"),
        OsStr::new("prime256v1"),
        OsStr::new("-genkey"),
        OsStr::new("-noout"),
        OsStr::new("-out"),
        priv_pem.as_os_str(),
    ]);
    run_command(gen_cmd).assert_success("openssl ecparam genkey");

    let mut pub_cmd = Command::new(openssl_program());
    pub_cmd.args([
        OsStr::new("ec"),
        OsStr::new("-in"),
        priv_pem.as_os_str(),
        OsStr::new("-pubout"),
        OsStr::new("-out"),
        pub_pem.as_os_str(),
    ]);
    run_command(pub_cmd).assert_success("openssl ec -pubout");

    // Write _workernel/project.json and _workernel/evidence/EV-pub-test.json.
    write_file(
        &wk.join("project.json"),
        r#"{"schema_version":1,"project_slug":"demo"}"#,
    );
    let ev_path = wk.join("evidence/EV-pub-test.json");
    let valid_ev_json =
        r#"{"schema_version":1,"evidence_id":"EV-pub-test","project_slug":"demo","note":"alpha"}"#;
    write_file(&ev_path, valid_ev_json);
    let ev_sha256 = openssl_sha256_hex(&ev_path);

    let candidate_oid = "0123456789abcdef0123456789abcdef01234567";

    // Canonical RFC 8785 JCS of payload without signature_der_base64 (strict ASCII key order).
    let canonical_jcs = format!(
        r#"{{"action":"candidate.verify","candidate_oid":"{candidate_oid}","project_slug":"demo","public_evidence_sha256":"{ev_sha256}","schema_version":1,"signature_alg":"ECDSA_P256_SHA256","signer_tier":"ephemeral_test_p256"}}"#
    );
    fs::write(&jcs_path, canonical_jcs.as_bytes()).unwrap();

    let mut sign_cmd = Command::new(openssl_program());
    sign_cmd.args([
        OsStr::new("dgst"),
        OsStr::new("-sha256"),
        OsStr::new("-sign"),
        priv_pem.as_os_str(),
        OsStr::new("-out"),
        sig_der_path.as_os_str(),
        jcs_path.as_os_str(),
    ]);
    run_command(sign_cmd).assert_success("openssl dgst -sha256 -sign");

    // Self-verify fixture before invoking manakit.
    let mut self_verify_cmd = Command::new(openssl_program());
    self_verify_cmd.args([
        OsStr::new("dgst"),
        OsStr::new("-sha256"),
        OsStr::new("-verify"),
        pub_pem.as_os_str(),
        OsStr::new("-signature"),
        sig_der_path.as_os_str(),
        jcs_path.as_os_str(),
    ]);
    run_command(self_verify_cmd).assert_success("openssl self-verify P-256 signature");

    let sig_der = fs::read(&sig_der_path).unwrap();
    assert_eq!(base64_encode(b"Man"), "TWFu");
    assert_eq!(base64_encode(b"Ma"), "TWE=");
    assert_eq!(base64_encode(b"M"), "TQ==");
    let sig_b64 = base64_encode(&sig_der);

    // Exact WK-VAULT-001 JSON fields (intentionally non-sorted key order to confirm JCS canonicalization).
    let ap_path = wk.join("approvals/AP-test.json");
    let valid_ap_json = format!(
        r#"{{"schema_version":1,"action":"candidate.verify","project_slug":"demo","candidate_oid":"{candidate_oid}","public_evidence_sha256":"{ev_sha256}","signer_tier":"ephemeral_test_p256","signature_alg":"ECDSA_P256_SHA256","signature_der_base64":"{sig_b64}"}}"#
    );
    write_file(&ap_path, &valid_ap_json);

    // 1. Valid approval + matching evidence SHA-256 MUST PASS.
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--verify-approvals"),
        OsStr::new("--pubkey"),
        pub_pem.as_os_str(),
        OsStr::new("--strict"),
    ])
    .assert_success("valid ECDSA P-256 approval and matching evidence must pass");

    // 2. Flip 1 byte in AP-test.json signed payload (candidate_oid) -> MUST FAIL.
    let tampered_ap_payload = valid_ap_json.replacen(
        "0123456789abcdef0123456789abcdef01234567",
        "1123456789abcdef0123456789abcdef01234567",
        1,
    );
    assert_ne!(tampered_ap_payload, valid_ap_json);
    write_file(&ap_path, &tampered_ap_payload);

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--verify-approvals"),
        OsStr::new("--pubkey"),
        pub_pem.as_os_str(),
    ])
    .assert_failure("1-byte payload tamper in AP-test.json must fail verification");

    // 3. Flip 1 bit in DER signature inside AP-test.json -> MUST FAIL.
    let mut tampered_sig_der = sig_der.clone();
    let last_idx = tampered_sig_der.len() - 1;
    tampered_sig_der[last_idx] ^= 0x01;
    let tampered_sig_b64 = base64_encode(&tampered_sig_der);
    let tampered_ap_sig = format!(
        r#"{{"schema_version":1,"action":"candidate.verify","project_slug":"demo","candidate_oid":"{candidate_oid}","public_evidence_sha256":"{ev_sha256}","signer_tier":"ephemeral_test_p256","signature_alg":"ECDSA_P256_SHA256","signature_der_base64":"{tampered_sig_b64}"}}"#
    );
    write_file(&ap_path, &tampered_ap_sig);

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--verify-approvals"),
        OsStr::new("--pubkey"),
        pub_pem.as_os_str(),
    ])
    .assert_failure("1-bit DER signature tamper in AP-test.json must fail verification");

    // 4. Restore valid AP-test.json, then flip 1 byte in EV-pub-test.json -> MUST FAIL.
    write_file(&ap_path, &valid_ap_json);
    let tampered_ev_json = valid_ev_json.replacen("alpha", "blpha", 1);
    assert_ne!(tampered_ev_json, valid_ev_json);
    write_file(&ev_path, &tampered_ev_json);

    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--verify-approvals"),
        OsStr::new("--pubkey"),
        pub_pem.as_os_str(),
    ])
    .assert_failure("1-byte tamper in EV-pub-test.json must fail SHA-256 verification");
}

fn check_vault(sb: &TestSandbox, vault: &Path) -> CmdResult {
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("check"),
        OsStr::new("--root"),
        vault.as_os_str(),
        OsStr::new("--strict"),
    ])
}

#[test]
fn vault_init_resolves_configured_private_path_and_rejects_dropbox_paths() {
    let sb = TestSandbox::new("private-path-resolution");
    let configured = sb.path("configured-private");
    write_file(
        &sb.coco_home.join("config.json"),
        &format!(
            r#"{{"local_private_vault_path":"{}"}}"#,
            configured.display()
        ),
    );
    let cloud = sb.path("cloud");
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud.as_os_str(),
        OsStr::new("--new-private-project"),
        OsStr::new("secret"),
    ])
    .assert_success("config.json selects local_private_vault_path");
    assert!(configured
        .join(DIR_PROJECTS)
        .join("secret/README.md")
        .is_file());
    assert!(!sb.default_private_vault().exists());
    assert!(!cloud.exists());

    let sync_root = sb.path("custom-sync");
    fs::create_dir_all(sync_root.join(".dropbox")).unwrap();
    let private = sync_root.join("private");
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        cloud.as_os_str(),
        OsStr::new("--private-vault"),
        private.as_os_str(),
        OsStr::new("--new-private-project"),
        OsStr::new("secret"),
    ])
    .assert_failure("custom .dropbox directory must be rejected");
    assert!(
        !private.exists(),
        "rejected path was created: {}",
        private.display()
    );
    assert!(!cloud.exists());
}

#[cfg(unix)]
#[test]
fn vault_init_force_rejects_symlink_without_overwriting_target() {
    use std::os::unix::fs::symlink;
    let sb = TestSandbox::new("force-symlink");
    let vault = sb.path("vault");
    fs::create_dir_all(&vault).unwrap();
    let target = sb.path("outside.md");
    write_file(&target, "user-owned sentinel\n");
    symlink(&target, vault.join("AGENTS.md")).unwrap();
    sb.run_manakit([
        OsStr::new("vault"),
        OsStr::new("init"),
        OsStr::new("--vault"),
        vault.as_os_str(),
        OsStr::new("--force"),
    ])
    .assert_failure("--force must reject symlinked output files");
    assert_eq!(fs::read_to_string(target).unwrap(), "user-owned sentinel\n");
    assert!(fs::symlink_metadata(vault.join("AGENTS.md"))
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn vault_check_rejects_workernel_empty_stems_wrong_location_and_non_directory() {
    let cases = [
        "20 - 🚀 Projects/demo/_workernel/checkpoints/CP-.json",
        "20 - 🚀 Projects/demo/_workernel/evidence/EV-pub-.json",
        "20 - 🚀 Projects/demo/_workernel/approvals/AP-.json",
        "20 - 🚀 Projects/demo/_workernel/restricted/.enc",
        "10 - 🧠 Global/_workernel/project.json",
        "20 - 🚀 Projects/demo/pitfalls/_workernel/project.json",
        "20 - 🚀 Projects/demo/_workernel",
    ];
    for rel in cases {
        let sb = TestSandbox::new("workernel-invalid-object");
        let vault = sb.init_vault_with_demo("vault");
        write_file(&vault.join(rel), "{}");
        check_vault(&sb, &vault).assert_failure(rel);
    }
}

#[cfg(unix)]
#[test]
fn vault_check_rejects_workernel_symlink() {
    let sb = TestSandbox::new("workernel-symlink");
    let vault = sb.init_vault_with_demo("vault");
    let target = sb.path("outside-workernel");
    fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&target, vault.join(DIR_PROJECTS).join("demo/_workernel")).unwrap();
    check_vault(&sb, &vault)
        .assert_failure("_workernel symlink must be rejected even when target is empty");
}

#[test]
fn vault_check_detects_wikilinks_after_unmatched_openers() {
    for body in ["Use [[ syntax like [[missing]]", "[[[missing]]]"] {
        let sb = TestSandbox::new("nested-wikilink");
        let vault = sb.init_vault_with_demo("vault");
        append_line(&vault.join("Dashboard.md"), body);
        let result = check_vault(&sb, &vault);
        result.assert_failure(body);
        assert!(
            result.combined().contains("missing"),
            "{}",
            result.combined()
        );
    }
}

#[cfg(unix)]
#[test]
fn vault_check_records_dangling_and_enotdir_links_and_continues() {
    for enotdir in [false, true] {
        let sb = TestSandbox::new("link-io-error");
        let vault = sb.init_vault_with_demo("vault");
        let link = if enotdir {
            write_file(&vault.join("plain-file"), "not a directory");
            "plain-file/child.md"
        } else {
            std::os::unix::fs::symlink(sb.path("absent.md"), vault.join("dangling.md")).unwrap();
            "dangling.md"
        };
        append_line(&vault.join("Dashboard.md"), &format!("[bad]({link})"));
        let other = vault.join(DIR_PROJECTS).join("demo/README.md");
        append_line(&other, "- privacy_tier: LOCAL_ONLY");
        let result = check_vault(&sb, &vault);
        result.assert_failure("filesystem link errors must be reported");
        let output = result.combined();
        assert!(output.contains(link), "missing link diagnostic: {output}");
        assert!(
            output.contains("LOCAL_ONLY_CLOUD_LEAK"),
            "validation stopped before checking other files: {output}"
        );
    }
}

#[test]
fn vault_check_privacy_declarations_ignore_code_and_accept_prose_delimiters() {
    let sb = TestSandbox::new("privacy-markdown");
    let vault = sb.init_vault_with_demo("vault");
    let hub = vault.join(DIR_PROJECTS).join("demo/README.md");
    let original = fs::read_to_string(&hub).unwrap();
    write_file(&hub, &format!("{original}\n```yaml\nprivacy_tier: LOCAL_ONLY\n```\n~~~text\n- **隐私等级**: LOCAL_ONLY\n~~~\n`privacy_tier: LOCAL_ONLY`\n``privacy_tier: LOCAL_ONLY``\n"));
    check_vault(&sb, &vault)
        .assert_success("privacy declarations in fenced or inline code are examples");
    for declaration in [
        "- **隐私等级**: LOCAL_ONLY",
        "privacy_tier: LOCAL_ONLY",
        "privacy_tier：LOCAL_ONLY",
        "privacy_tier = LOCAL_ONLY",
        "| privacy_tier | LOCAL_ONLY |",
        "`privacy_tier`: `LOCAL_ONLY`",
        "- **隐私等级**：`LOCAL_ONLY`",
    ] {
        write_file(&hub, &format!("{original}\n{declaration}\n"));
        let result = check_vault(&sb, &vault);
        result.assert_failure(declaration);
        assert!(
            result.combined().contains("LOCAL_ONLY_CLOUD_LEAK"),
            "{}",
            result.combined()
        );
    }
}

#[test]
fn vault_check_repo_toml_uses_top_level_strict_strings() {
    let sb = TestSandbox::new("repo-toml-boundaries");
    let vault = sb.init_vault_with_demo("vault");
    let repo = sb.path("demo");
    let toml = repo.join("manakit.toml");
    for content in [
        "project_slug = \"demo\"\nprivacy_tier = \"cloud-ok\"\n[other]\nprivacy_tier = \"LOCAL_ONLY\"\n",
        "project_slug = 'demo'\nprivacy_tier = 'cloud-ok' # comment\n[other]\nprivacy_tier = 'LOCAL_ONLY'\n",
    ] {
        write_file(&toml, content);
        sb.run_manakit([OsStr::new("vault"), OsStr::new("check"), OsStr::new("--root"), vault.as_os_str(), OsStr::new("--repo"), repo.as_os_str(), OsStr::new("--strict")])
            .assert_success("nested table privacy tier must not override top-level string");
    }
    for value in [
        "cloud-ok",
        "\"cloud-ok\" trailing",
        "\"cloud-ok",
        "\"\"\"cloud-ok\"\"\"",
    ] {
        write_file(
            &toml,
            &format!("project_slug = \"demo\"\nprivacy_tier = {value}\n"),
        );
        let result = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
            OsStr::new("--repo"),
            repo.as_os_str(),
        ]);
        result.assert_failure("invalid or unsupported TOML string must fail");
        assert!(
            result.combined().contains("must be a TOML string"),
            "{}",
            result.combined()
        );
    }
}

#[test]
fn vault_check_archive_exclusion_requires_a_path_separator() {
    let sb = TestSandbox::new("archive-boundary");
    let vault = sb.init_vault_with_demo("vault");
    write_file(
        &vault.join("handoffs/archive/ignored.md"),
        "[[missing-ignored]]",
    );
    check_vault(&sb, &vault).assert_success("actual handoffs/archive remains excluded");
    write_file(
        &vault.join("nothandoffs/archive/checked.md"),
        "[[missing-checked]]",
    );
    let result = check_vault(&sb, &vault);
    result.assert_failure("suffix without path separator is not an archive boundary");
    assert!(
        result.combined().contains("missing-checked"),
        "{}",
        result.combined()
    );
    assert!(
        !result.combined().contains("missing-ignored"),
        "{}",
        result.combined()
    );
}

#[test]
fn vault_v2_rejects_deprecated_paths_even_for_non_markdown_files() {
    let sb = TestSandbox::new("deprecated-paths");
    let vault = sb.init_vault_with_demo("vault");
    for (rel, guidance) in [
        ("20 - 🚀 Projects/demo/wiki/old.md", "repo"),
        ("20 - 🚀 Projects/demo/wiki/nested/raw.json", "repo"),
        ("20 - 🚀 Projects/demo/specs/deep/old.txt", "repo"),
        ("20 - 🚀 Projects/demo/roadmap.md", "roadmap"),
        ("20 - 🚀 Projects/demo/pitfalls.md", "pitfalls/"),
        ("20 - 🚀 Projects/demo/AGENTS.md", "AGENTS.md"),
        ("10 - 🧠 Global/stack/AGENTS.md", "AGENTS.md"),
        ("10 - 🧠 Global/00-Index.md", "README.md"),
    ] {
        let note = vault.join(rel);
        write_file(&note, "# Deprecated scaffold\n");
        // Layout violations are hard errors, independent of strict/orphan mode.
        let res = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ]);
        res.assert_failure(rel);
        let output = res.combined();
        assert!(
            output.contains(rel),
            "missing offending path {rel}: {output}"
        );
        assert!(
            output.contains(guidance),
            "missing migration guidance {guidance}: {output}"
        );
        fs::remove_file(note).unwrap();
    }
    // Remove deprecated directory fixtures too: checks may reject the directories themselves.
    fs::remove_dir_all(vault.join(DIR_PROJECTS).join("demo/wiki")).unwrap();
    fs::remove_dir_all(vault.join(DIR_PROJECTS).join("demo/specs")).unwrap();
    check_vault(&sb, &vault).assert_success("clean scaffold after deprecated paths are removed");
}

#[test]
fn vault_v2_sharded_pitfalls_adrs_and_global_notes_require_inbound_links() {
    let sb = TestSandbox::new("v2-note-orphans");
    let vault = sb.init_vault_with_demo("vault");
    let project = vault.join(DIR_PROJECTS).join("demo");
    let global = vault.join(DIR_GLOBAL);
    let knowledge = "---\nsummary: Topic-specific note.\nread_when:\n  - Investigating a regression.\n---\n# Note\n";
    let adr = "---\nsummary: Accepted decision.\nread_when:\n  - Changing architecture.\nstatus: accepted\n---\n# ADR\n";
    let notes = [
        (
            project.join("pitfalls/runtime.md"),
            project.join("pitfalls/README.md"),
            "[[runtime]]",
            knowledge,
        ),
        (
            project.join("adr/ADR-001.md"),
            project.join("README.md"),
            "[[adr/ADR-001]]",
            adr,
        ),
        (
            global.join("preferences/editor.md"),
            global.join("README.md"),
            "[[preferences/editor]]",
            knowledge,
        ),
        (
            global.join("standards/nested/format.md"),
            global.join("README.md"),
            "[[standards/nested/format]]",
            knowledge,
        ),
        (
            global.join("stack/rust.md"),
            global.join("README.md"),
            "[[stack/rust]]",
            knowledge,
        ),
        (
            global.join("playbooks/release.md"),
            global.join("README.md"),
            "[[playbooks/release]]",
            knowledge,
        ),
    ];
    for (note, _, _, content) in &notes {
        write_file(note, content);
    }
    let result = check_vault(&sb, &vault);
    result.assert_failure("all six uncited managed notes are orphans");
    let output = result.combined();
    for (note, moc, link, _) in notes {
        let rel = note.strip_prefix(&vault).unwrap().to_string_lossy();
        assert!(
            output
                .lines()
                .any(|line| line.contains(rel.as_ref()) && line.contains("orphan")),
            "{output}"
        );
        append_line(&moc, link);
    }
    check_vault(&sb, &vault).assert_success("linked v2 knowledge and ADR notes pass strict");
}

#[test]
fn vault_v2_hub_yaml_and_handoff_shell_paths_preserve_quotes_spaces_and_backslashes() {
    let sb = TestSandbox::new("v2-code-path");
    let vault = sb.path("vault");
    let code_path = sb.path(r#"C:\Coding Projects\O'Brien "privacy_tier: LOCAL_ONLY""#);
    let code_path = code_path.to_str().unwrap();
    sb.run_manakit([
        "vault",
        "init",
        "--vault",
        vault.to_str().unwrap(),
        "--new-project",
        "demo",
        "--code-path",
        code_path,
    ])
    .assert_success("create project with tricky path");
    let project = vault.join(DIR_PROJECTS).join("demo");
    let hub = fs::read_to_string(project.join("README.md")).unwrap();
    let prefix = sb.root.to_str().unwrap();
    let expected_yaml = format!(
        r#"code_path: "{prefix}/C:\\Coding Projects\\O'Brien \"privacy_tier: LOCAL_ONLY\"""#
    );
    let frontmatter = hub
        .strip_prefix("---\n")
        .unwrap()
        .split_once("\n---")
        .unwrap()
        .0;
    assert!(frontmatter.lines().count() + 2 <= 20);
    assert!(
        frontmatter.lines().any(|line| line == expected_yaml),
        "{hub}"
    );
    assert!(
        hub.contains(code_path),
        "Markdown prose must retain raw code path: {hub}"
    );
    let current = fs::read_to_string(project.join("handoffs/CURRENT.md")).unwrap();
    assert!(
        current.contains(&format!(
            r#"cd '{prefix}/C:\Coding Projects\O'\''Brien "privacy_tier: LOCAL_ONLY"'"#
        )),
        "{current}"
    );
    check_vault(&sb, &vault).assert_success("escaped YAML frontmatter remains valid");
}

#[test]
fn vault_v2_knowledge_uses_topic_and_playbook_soft_budgets() {
    let sb = TestSandbox::new("v2-budgets");
    let vault = sb.init_vault_with_demo("vault");
    let global = vault.join(DIR_GLOBAL);
    let project = vault.join(DIR_PROJECTS).join("demo");
    let metadata = "---\nsummary: Topic-specific knowledge.\nread_when:\n  - Investigating a regression.\n---\n";
    for (note, moc, target, budget) in [
        (
            global.join("stack/rust.md"),
            global.join("README.md"),
            "[[stack/rust]]",
            150,
        ),
        (
            global.join("playbooks/release.md"),
            global.join("README.md"),
            "[[playbooks/release]]",
            250,
        ),
        (
            project.join("pitfalls/runtime.md"),
            project.join("pitfalls/README.md"),
            "[[runtime]]",
            150,
        ),
    ] {
        append_line(&moc, target);
        // Metadata is five lines. Exactly the budget is valid.
        let allowed = format!("{metadata}{}", "Body\n".repeat(budget - 5));
        write_file(&note, &allowed);
        check_vault(&sb, &vault).assert_success("exact soft budget is allowed");
        append_line(&note, "Over budget");
        let strict = check_vault(&sb, &vault);
        strict.assert_failure("strict rejects a soft budget warning");
        assert!(
            strict
                .combined()
                .contains(&format!("soft budget ({budget})")),
            "{}",
            strict.combined()
        );
        let permissive = sb.run_manakit([
            OsStr::new("vault"),
            OsStr::new("check"),
            OsStr::new("--root"),
            vault.as_os_str(),
        ]);
        permissive.assert_success("non-strict reports warning without failure");
        assert!(
            permissive.combined().contains("0 error(s), 1 warning(s)"),
            "{}",
            permissive.combined()
        );
        write_file(&note, &allowed);
    }
}
