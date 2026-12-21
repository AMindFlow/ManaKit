use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn collect_files(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read template dir {}: {e}", dir.display()))
        .map(|entry| entry.expect("failed to read dir entry").path())
        .collect();
    entries.sort();

    for path in entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == ".DS_Store" || name == "__pycache__" {
            continue;
        }
        if path.is_dir() {
            collect_files(base, &path, out);
        } else if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
            let rel = path
                .strip_prefix(base)
                .expect("failed to strip template prefix")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let rel = rel.strip_suffix(".tmpl").unwrap_or(&rel).to_string();
            out.push((rel, path));
        }
    }
}

fn write_slice(out: &mut fs::File, const_name: &str, files: &[(String, PathBuf)]) {
    writeln!(out, "pub const {const_name}: &[TemplateFile] = &[").unwrap();
    for (rel, abs) in files {
        let abs_str = abs.to_string_lossy();
        writeln!(
            out,
            "    TemplateFile {{ rel_path: {rel:?}, bytes: include_bytes!({abs_str:?}) }},"
        )
        .unwrap();
    }
    writeln!(out, "];\n").unwrap();
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let template_dir = manifest_dir.join("project-template");
    let common_dir = template_dir.join("common");
    let zh_dir = template_dir.join("zh");
    let en_dir = template_dir.join("en");

    let mut common = Vec::new();
    let mut zh = Vec::new();
    let mut en = Vec::new();

    collect_files(&common_dir, &common_dir, &mut common);
    collect_files(&zh_dir, &zh_dir, &mut zh);
    collect_files(&en_dir, &en_dir, &mut en);

    let common_set: BTreeSet<&str> = common.iter().map(|(r, _)| r.as_str()).collect();
    let zh_set: BTreeSet<&str> = zh.iter().map(|(r, _)| r.as_str()).collect();
    let en_set: BTreeSet<&str> = en.iter().map(|(r, _)| r.as_str()).collect();

    for files in [&common, &zh, &en] {
        let paths: BTreeSet<_> = files.iter().map(|(rel, _)| rel).collect();
        assert_eq!(paths.len(), files.len(), "duplicate rendered template path");
    }

    assert_eq!(
        zh_set, en_set,
        "project-template/zh and project-template/en must have identical relative file sets"
    );
    let overlap_zh: Vec<&&str> = common_set.intersection(&zh_set).collect();
    assert!(
        overlap_zh.is_empty(),
        "project-template/common overlaps with zh/en: {overlap_zh:?}"
    );

    let conventions_dir = manifest_dir.join("conventions");
    let mut conventions = Vec::new();
    collect_files(&conventions_dir, &conventions_dir, &mut conventions);
    let expected: BTreeSet<&str> = [
        "sdd.md",
        "git-flow.md",
        "testing-and-oracles.md",
        "security-fence.md",
        "feedback-templates.json",
    ]
    .into_iter()
    .collect();
    let actual: BTreeSet<&str> = conventions.iter().map(|(rel, _)| rel.as_str()).collect();
    assert_eq!(
        actual, expected,
        "conventions bundle must contain exactly five required files"
    );
    assert_eq!(
        conventions.len(),
        expected.len(),
        "duplicate convention path"
    );

    let vault_dir = manifest_dir.join("vault-template");
    let mut vault = Vec::new();
    collect_files(&vault_dir, &vault_dir, &mut vault);
    let vault_paths: BTreeSet<_> = vault.iter().map(|(rel, _)| rel).collect();
    assert_eq!(
        vault_paths.len(),
        vault.len(),
        "duplicate vault template path"
    );

    let adapters_dir = manifest_dir.join("adapters");
    let mut adapters = Vec::new();
    collect_files(&adapters_dir, &adapters_dir, &mut adapters);
    let adapter_paths: BTreeSet<_> = adapters.iter().map(|(rel, _)| rel).collect();
    assert_eq!(
        adapter_paths.len(),
        adapters.len(),
        "duplicate rendered adapter path"
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dest = out_dir.join("embedded_templates.rs");
    let mut file = fs::File::create(&dest).expect("failed to create embedded_templates.rs");

    writeln!(
        file,
        "#[derive(Debug, Clone, Copy)]\npub struct TemplateFile {{\n    pub rel_path: &'static str,\n    pub bytes: &'static [u8],\n}}\n"
    )
    .unwrap();
    write_slice(&mut file, "COMMON_FILES", &common);
    write_slice(&mut file, "ZH_FILES", &zh);
    write_slice(&mut file, "EN_FILES", &en);
    write_slice(&mut file, "CONVENTIONS_FILES", &conventions);
    write_slice(&mut file, "VAULT_TEMPLATE_FILES", &vault);
    write_slice(&mut file, "ADAPTER_FILES", &adapters);
}
