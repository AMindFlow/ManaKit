//! Integration tests for `manakit check` documentation validation, exemptions,
//! `manakit.toml` contract checking, and `PRIVACY_TIER_CONFLICT` enforcement.
//!
//! Pure Rust `std` only (zero external test crates).

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(0);

struct CheckSandbox {
    root: PathBuf,
    home: PathBuf,
    coco_home: PathBuf,
    project: PathBuf,
}

impl CheckSandbox {
    fn new(label: &str) -> Self {
        let seq = SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "manakit-check-test-{label}-{}-{seq}",
            std::process::id()
        ));
        let home = root.join("home");
        let coco_home = root.join("coco-home");
        let project = root.join("project");
        fs::create_dir_all(&home).expect("create isolated HOME");
        fs::create_dir_all(&project).expect("create fixture project dir");

        let sandbox = Self {
            root,
            home,
            coco_home,
            project,
        };

        let init_out = sandbox
            .manakit_cmd()
            .args([
                "init",
                "--target",
                sandbox.project.to_str().unwrap(),
                "--project-name",
                "CheckFixture",
                "--project-type",
                "cli",
                "--project-description",
                "Fixture repository for manakit check tests",
                "--documentation-language",
                "en",
                "--tech-stack",
                "Rust (std)",
                "--tech-stack-approved",
                "--no-git-init",
            ])
            .output()
            .expect("scaffold fixture via manakit init");
        assert!(
            init_out.status.success(),
            "failed to scaffold fixture:\n{}",
            combined_output(&init_out)
        );

        let baseline = sandbox.run_check(&[]);
        assert!(
            baseline.status.success(),
            "baseline fixture failed manakit check:\n{}",
            combined_output(&baseline)
        );

        sandbox
    }

    fn manakit_cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_manakit"));
        cmd.env("HOME", &self.home)
            .env("COCO_HOME", &self.coco_home)
            .env("GIT_CONFIG_NOSYSTEM", "1");
        cmd
    }

    fn run_check(&self, extra_args: &[&str]) -> Output {
        self.manakit_cmd()
            .args(["check", "--root", self.project.to_str().unwrap()])
            .args(extra_args)
            .output()
            .expect("run manakit check")
    }

    fn write_file(&self, rel: &str, content: &str) {
        let path = self.project.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&path, content).expect("write fixture file");
    }

    fn append_file(&self, rel: &str, suffix: &str) {
        let path = self.project.join(rel);
        let mut existing = fs::read_to_string(&path).expect("read existing file");
        existing.push_str(suffix);
        fs::write(&path, existing).expect("write appended file");
    }

    fn assert_no_lazy_private_vault(&self) {
        assert!(
            !self
                .home
                .join("Documents")
                .join("CoCo")
                .join("Vault")
                .exists(),
            "manakit check must NOT create ~/Documents/CoCo/Vault"
        );
        assert!(
            !self.home.join("Vault-Local-Private").exists(),
            "manakit check must NOT create ~/Vault-Local-Private"
        );
    }
}

impl Drop for CheckSandbox {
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

#[test]
fn check_passes_on_manakit_repo_root_with_zero_excludes() {
    let seq = SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("manakit-self-check-{}-{seq}", std::process::id()));
    let home = root.join("home");
    let coco_home = root.join("coco-home");
    fs::create_dir_all(&home).expect("create isolated HOME");

    let out = Command::new(env!("CARGO_BIN_EXE_manakit"))
        .args(["check", "--root", env!("CARGO_MANIFEST_DIR")])
        .env("HOME", &home)
        .env("COCO_HOME", &coco_home)
        .output()
        .expect("run manakit check on ManaKit repo root");

    let vault_default = home.join("Documents").join("CoCo").join("Vault");
    let vault_legacy = home.join("Vault-Local-Private");
    let vault_default_exists = vault_default.exists();
    let vault_legacy_exists = vault_legacy.exists();
    let _ = fs::remove_dir_all(&root);

    assert!(
        out.status.success(),
        "manakit check --root <ManaKit> with zero --exclude must pass:\n{}",
        combined_output(&out)
    );
    let summary = combined_output(&out);
    assert!(summary.contains("0 error(s), 0 warning(s)"), "{summary}");
    assert!(
        !vault_default_exists,
        "manakit check must NOT pre-create ~/Documents/CoCo/Vault"
    );
    assert!(
        !vault_legacy_exists,
        "manakit check must NOT create ~/Vault-Local-Private"
    );
}

#[test]
fn check_exempts_requirements_sources_with_zero_false_positives() {
    let sb = CheckSandbox::new("exempt-sources");

    // Immutable source snapshots have no frontmatter and may exceed line budgets.
    let mut long_snapshot = String::from("# Upstream Requirement Snapshot\n\n");
    for idx in 0..320 {
        long_snapshot.push_str(&format!("- Source requirement line {idx}\n"));
    }

    sb.write_file("docs/requirements/sources/v1_snapshot.md", &long_snapshot);
    sb.write_file(
        "docs/requirements/sources/nested/appendix.md",
        "# Nested Immutable Snapshot\n\nNo frontmatter here either.\n",
    );

    let out = sb.run_check(&[]);
    assert!(
        out.status.success(),
        "docs/requirements/sources/** must be exempted with 0 false positives:\n{}",
        combined_output(&out)
    );
    sb.assert_no_lazy_private_vault();
}

#[test]
fn check_exempts_depth4_specs_in_spike_official_and_superseded() {
    let sb = CheckSandbox::new("exempt-specs");

    // Depth-4 specs (`docs/specs/{spike,official,superseded}/<dim>.md`) omit frontmatter.
    sb.write_file(
        "docs/specs/spike/sample-spike.md",
        "# Sample Spike Spec\n\n## REQ-SPIKE-001\n\n- Requirement body.\n",
    );
    sb.write_file(
        "docs/specs/official/sample-official.md",
        "# Sample Official Spec\n\n## REQ-OFFICIAL-001\n\n- Requirement body.\n",
    );
    sb.write_file(
        "docs/specs/superseded/sample-old.md",
        "# Sample Superseded Spec\n\n## REQ-OLD-001\n\n- Historical body.\n",
    );

    let out = sb.run_check(&[]);
    assert!(
        out.status.success(),
        "depth-4 docs/specs/{{spike,official,superseded}}/<dim>.md must be exempted:\n{}",
        combined_output(&out)
    );
    sb.assert_no_lazy_private_vault();
}

#[test]
fn check_rejects_invalid_frontmatter_rules() {
    let summary_over_160 = format!(
        "---\nsummary: \"{}\"\nread_when:\n  - \"When testing summary length\"\n---\n\n# Too Long Summary\n",
        "a".repeat(161)
    );
    let read_when_over_120 = format!(
        "---\nsummary: \"Valid summary\"\nread_when:\n  - \"{}\"\n---\n\n# Long Read When Item\n",
        "b".repeat(121)
    );

    let cases: [(&str, &str); 9] = [
        (
            "missing-frontmatter",
            "# Managed Doc Without Frontmatter\n\nBody text.\n",
        ),
        ("summary-over-160", &summary_over_160),
        (
            "read-when-empty",
            "---\nsummary: \"Valid summary\"\nread_when: []\n---\n\n# Empty Read When\n",
        ),
        (
            "read-when-six-items",
            "---\nsummary: \"Valid summary\"\nread_when:\n  - \"One\"\n  - \"Two\"\n  - \"Three\"\n  - \"Four\"\n  - \"Five\"\n  - \"Six\"\n---\n\n# Too Many Items\n",
        ),
        ("read-when-item-over-120", &read_when_over_120),
        (
            "frontmatter-over-20-lines",
            "---\nsummary: \"Valid summary\"\n\nread_when:\n\n  - \"One\"\n\n  - \"Two\"\n\n  - \"Three\"\n\n  - \"Four\"\n\n  - \"Five\"\n\n\n\n\n\n\n\n\n\n---\n\n# Over 20 Lines\n",
        ),
        (
            "frontmatter-contains-tabs",
            "---\nsummary: \"Valid summary\"\nread_when:\n\t- \"Tab indented item\"\n---\n\n# Tabs In Frontmatter\n",
        ),
        (
            "frontmatter-block-scalar",
            "---\nsummary: |\n  Block scalar summary\nread_when:\n  - \"When testing block scalar\"\n---\n\n# Block Scalar\n",
        ),
        (
            "frontmatter-extra-key",
            "---\nsummary: \"Valid summary\"\nread_when:\n  - \"When testing extra key\"\nauthor: \"unexpected\"\n---\n\n# Extra Key\n",
        ),
    ];

    for (case_name, doc_content) in cases {
        let sb = CheckSandbox::new(case_name);
        sb.write_file("docs/project/invalid-case.md", doc_content);

        let out = sb.run_check(&[]);
        assert!(
            !out.status.success(),
            "manakit check MUST reject invalid frontmatter case `{case_name}`, but exited 0:\n{}",
            combined_output(&out)
        );
    }
}

#[test]
fn check_rejects_broken_relative_link_and_respects_exclude_flag() {
    let sb = CheckSandbox::new("broken-link");
    sb.write_file(
        "docs/project/broken-link-doc.md",
        "---\nsummary: \"Document containing a broken relative link\"\nread_when:\n  - \"When testing broken link validation\"\n---\n\n# Broken Link\n\nSee [missing target](./does-not-exist.md).\n",
    );

    let fail_out = sb.run_check(&[]);
    assert!(
        !fail_out.status.success(),
        "manakit check MUST reject broken relative Markdown links:\n{}",
        combined_output(&fail_out)
    );

    let excluded_out = sb.run_check(&["--exclude", "docs/project/broken-link-doc.md"]);
    assert!(
        excluded_out.status.success(),
        "manakit check --exclude should skip excluded relative path:\n{}",
        combined_output(&excluded_out)
    );
    sb.assert_no_lazy_private_vault();
}

#[test]
fn check_validates_manakit_toml_accepting_valid_and_rejecting_invalid_enums() {
    // 1. Valid cloud-ok + repo
    let sb_cloud = CheckSandbox::new("toml-valid-cloud");
    sb_cloud.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-cloud-001\"\n",
            "project_slug = \"check-fixture\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"cloud-ok\"\n",
            "specs_authority = \"repo\"\n",
        ),
    );
    let out_cloud = sb_cloud.run_check(&[]);
    assert!(
        out_cloud.status.success(),
        "valid manakit.toml (cloud-ok / repo) must pass:\n{}",
        combined_output(&out_cloud)
    );
    sb_cloud.assert_no_lazy_private_vault();

    // 2. Valid LOCAL_ONLY + vault (matching AGENTS.md)
    let sb_local = CheckSandbox::new("toml-valid-local");
    sb_local.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-local-002\"\n",
            "project_slug = \"check-fixture-local\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"LOCAL_ONLY\"\n",
            "specs_authority = \"vault\"\n",
        ),
    );
    sb_local.append_file("AGENTS.md", "\n- privacy_tier: LOCAL_ONLY\n");
    let out_local = sb_local.run_check(&[]);
    assert!(
        out_local.status.success(),
        "valid manakit.toml (LOCAL_ONLY / vault) with matching AGENTS.md must pass:\n{}",
        combined_output(&out_local)
    );
    // Must still NEVER eagerly create local private vault!
    sb_local.assert_no_lazy_private_vault();

    // 3. Invalid privacy_tier enum
    let sb_bad_tier = CheckSandbox::new("toml-bad-tier");
    sb_bad_tier.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-bad-003\"\n",
            "project_slug = \"bad-tier\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"hybrid\"\n",
            "specs_authority = \"repo\"\n",
        ),
    );
    let out_bad_tier = sb_bad_tier.run_check(&[]);
    assert!(
        !out_bad_tier.status.success(),
        "manakit check MUST reject invalid privacy_tier enum:\n{}",
        combined_output(&out_bad_tier)
    );

    // 4. Invalid specs_authority enum
    let sb_bad_auth = CheckSandbox::new("toml-bad-authority");
    sb_bad_auth.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-bad-004\"\n",
            "project_slug = \"bad-auth\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"cloud-ok\"\n",
            "specs_authority = \"wiki\"\n",
        ),
    );
    let out_bad_auth = sb_bad_auth.run_check(&[]);
    assert!(
        !out_bad_auth.status.success(),
        "manakit check MUST reject invalid specs_authority enum:\n{}",
        combined_output(&out_bad_auth)
    );
}

#[test]
fn check_detects_privacy_tier_conflict_with_agents_md_and_overview_md() {
    // Case A: manakit.toml = cloud-ok vs AGENTS.md = LOCAL_ONLY
    let sb_a = CheckSandbox::new("conflict-agents-a");
    sb_a.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-conflict-a\"\n",
            "project_slug = \"conflict-a\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"cloud-ok\"\n",
            "specs_authority = \"repo\"\n",
        ),
    );
    sb_a.append_file("AGENTS.md", "\nprivacy_tier: LOCAL_ONLY\n");

    let out_a = sb_a.run_check(&[]);
    let msg_a = combined_output(&out_a);
    assert!(
        !out_a.status.success(),
        "conflicting privacy_tier (cloud-ok vs AGENTS.md LOCAL_ONLY) must exit non-zero:\n{msg_a}"
    );
    assert!(
        msg_a.contains("PRIVACY_TIER_CONFLICT"),
        "expected PRIVACY_TIER_CONFLICT diagnostic, got:\n{msg_a}"
    );
    sb_a.assert_no_lazy_private_vault();

    // Case B: manakit.toml = LOCAL_ONLY vs AGENTS.md = cloud-ok
    let sb_b = CheckSandbox::new("conflict-agents-b");
    sb_b.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-conflict-b\"\n",
            "project_slug = \"conflict-b\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"LOCAL_ONLY\"\n",
            "specs_authority = \"vault\"\n",
        ),
    );
    sb_b.append_file("AGENTS.md", "\nprivacy_tier: cloud-ok\n");

    let out_b = sb_b.run_check(&[]);
    let msg_b = combined_output(&out_b);
    assert!(
        !out_b.status.success(),
        "conflicting privacy_tier (LOCAL_ONLY vs AGENTS.md cloud-ok) must exit non-zero:\n{msg_b}"
    );
    assert!(
        msg_b.contains("PRIVACY_TIER_CONFLICT"),
        "expected PRIVACY_TIER_CONFLICT diagnostic, got:\n{msg_b}"
    );
    sb_b.assert_no_lazy_private_vault();

    // Case C: manakit.toml = cloud-ok vs docs/project/overview.md = LOCAL_ONLY
    let sb_c = CheckSandbox::new("conflict-overview");
    sb_c.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"proj-conflict-c\"\n",
            "project_slug = \"conflict-c\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"cloud-ok\"\n",
            "specs_authority = \"repo\"\n",
        ),
    );
    sb_c.append_file("docs/project/overview.md", "\nprivacy_tier: LOCAL_ONLY\n");

    let out_c = sb_c.run_check(&[]);
    let msg_c = combined_output(&out_c);
    assert!(
        !out_c.status.success(),
        "conflicting privacy_tier (cloud-ok vs overview.md LOCAL_ONLY) must exit non-zero:\n{msg_c}"
    );
    assert!(
        msg_c.contains("PRIVACY_TIER_CONFLICT"),
        "expected PRIVACY_TIER_CONFLICT diagnostic for overview.md conflict, got:\n{msg_c}"
    );
    sb_c.assert_no_lazy_private_vault();
}

#[test]
fn check_privacy_declarations_distinguish_policy_from_examples() {
    let cases = [
        ("table-bare", "| privacy_tier | LOCAL_ONLY |\n", true),
        ("table-code", "| `privacy_tier` | `LOCAL_ONLY` |\n", true),
        (
            "parenthetical-bullet",
            "- **Privacy Tier (`privacy_tier`)**: `LOCAL_ONLY`\n",
            true,
        ),
        (
            "bullet-note",
            "- privacy_tier: LOCAL_ONLY (private project)\n",
            true,
        ),
        ("assignment", "privacy_tier = \"LOCAL_ONLY\"\n", true),
        (
            "backtick-example",
            "```toml\nprivacy_tier = \"LOCAL_ONLY\"\n```\n",
            false,
        ),
        (
            "tilde-example",
            "~~~toml\nprivacy_tier = \"LOCAL_ONLY\"\n~~~\n",
            false,
        ),
        (
            "prose",
            "When `privacy_tier` `LOCAL_ONLY` is active\n",
            false,
        ),
    ];
    for doc in ["AGENTS.md", "docs/project/overview.md"] {
        for (label, declaration, conflict) in cases {
            let sb = CheckSandbox::new(label);
            sb.write_file(
                "manakit.toml",
                concat!(
                    "project_id = \"privacy-fixture\"\n",
                    "project_slug = \"privacy-fixture\"\n",
                    "manakit_version = \"0.1.0\"\n",
                    "privacy_tier = \"cloud-ok\"\n",
                    "specs_authority = \"repo\"\n",
                ),
            );
            sb.append_file(doc, &format!("\n{declaration}"));
            let out = sb.run_check(&[]);
            let diag = combined_output(&out);
            assert_eq!(
                diag.contains("PRIVACY_TIER_CONFLICT"),
                conflict,
                "{doc}/{label}: {diag}"
            );
            assert_eq!(out.status.success(), !conflict, "{doc}/{label}: {diag}");
        }
    }
}

#[test]
fn check_invalid_privacy_enum_does_not_report_a_policy_conflict() {
    let sb = CheckSandbox::new("invalid-tier-no-conflict");
    sb.write_file(
        "manakit.toml",
        concat!(
            "project_id = \"privacy-fixture\"\n",
            "project_slug = \"privacy-fixture\"\n",
            "manakit_version = \"0.1.0\"\n",
            "privacy_tier = \"hybrid\"\n",
            "specs_authority = \"repo\"\n",
        ),
    );
    sb.append_file("AGENTS.md", "\nprivacy_tier: LOCAL_ONLY\n");
    let out = sb.run_check(&[]);
    let diag = combined_output(&out);
    assert!(!out.status.success(), "{diag}");
    assert!(!diag.contains("PRIVACY_TIER_CONFLICT"), "{diag}");
}

#[test]
fn check_rejects_multiline_toml_strings_in_known_and_unknown_fields() {
    let valid = concat!(
        "project_id = \"toml-fixture\"\n",
        "project_slug = \"toml-fixture\"\n",
        "manakit_version = \"0.1.0\"\n",
        "privacy_tier = \"cloud-ok\"\n",
        "specs_authority = \"repo\"\n",
    );
    for quote in ["\"\"\"", "\x27\x27\x27"] {
        for field in ["known", "unknown"] {
            let sb = CheckSandbox::new("multiline-toml");
            let content = if field == "known" {
                valid.replace("\"toml-fixture\"", &format!("{quote}toml-fixture{quote}"))
            } else {
                format!("notes = {quote}\n{valid}{quote}\n")
            };
            sb.write_file("manakit.toml", &content);
            let out = sb.run_check(&[]);
            assert!(
                !out.status.success(),
                "{field}/{quote}: {}",
                combined_output(&out)
            );
        }
    }
}
