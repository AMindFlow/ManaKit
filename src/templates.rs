use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/embedded_templates.rs"));

pub const DEFAULT_DOCUMENTATION_LANGUAGE: &str = "the user's language";
pub const DEFAULT_TECH_STACK: &str =
    "TBD - select during the first SDD cycle based on requirements.";
pub const DEFAULT_USER_IDENTITY: &str =
    "Project Owner (update role & collaboration preferences as needed)";
pub const DEFAULT_REVIEW_METHOD: &str =
    "Local Codex GPT-6 Astra medium read-only review + cross-family Gemini review for Codex-authored diffs";
pub const DEFAULT_MERGE_POLICY: &str =
    "auto (Merge Queue if enabled, fallback: update-branch + verified PR merge)";
pub const INITIAL_COMMIT_MESSAGE: &str = "chore: initialize repository";

pub const PROJECT_PLACEHOLDERS: &[&str] = &[
    "<Project Name>",
    "<Project Type>",
    "<Project Description>",
    "<Tech Stack>",
    "<Documentation Language>",
    "<User Identity>",
    "<Review Method>",
    "<Merge Policy>",
];

pub const REQUIRED_TEMPLATE_FILES: &[&str] = &[
    "AGENTS.md",
    "GEMINI.md",
    ".gitignore",
    "docs/project/overview.md",
    "docs/project/current-state.md",
    "docs/project/roadmap.md",
    "docs/requirements/overview.md",
    "docs/specs/AGENTS.md",
    "docs/workflow/sdd.md",
    "docs/workflow/git.md",
    "docs/.agent/handoff.md",
    "docs/templates/handoff.md",
    "docs/templates/spec.md",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltInLang {
    Zh,
    En,
}

impl BuiltInLang {
    pub fn code(self) -> &'static str {
        match self {
            BuiltInLang::Zh => "zh",
            BuiltInLang::En => "en",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            BuiltInLang::Zh => "中文",
            BuiltInLang::En => "English",
        }
    }

    pub fn parse_code(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh-hans" | "chinese" | "中文" => Some(BuiltInLang::Zh),
            "en" | "en-us" | "en-gb" | "english" | "英文" => Some(BuiltInLang::En),
            _ => None,
        }
    }
}

pub fn detect_builtin_language(language: &str) -> Option<BuiltInLang> {
    let normalized = language
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    match normalized.as_str() {
        "中文" | "汉语" | "简体中文" | "繁体中文" | "chinese" | "zh" | "zh-cn" | "zh-hans"
        | "zh-tw" | "zh-hant" => Some(BuiltInLang::Zh),
        "english" | "en" | "en-us" | "en-gb" | "英文" | "英语" => Some(BuiltInLang::En),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct LoadedTemplateFile {
    pub rel_path: String,
    pub bytes: Vec<u8>,
}

pub fn load_embedded_files(lang: BuiltInLang) -> Vec<LoadedTemplateFile> {
    let mut map: BTreeMap<&str, &[u8]> = BTreeMap::new();
    for f in COMMON_FILES {
        map.insert(f.rel_path, f.bytes);
    }
    let lang_files = match lang {
        BuiltInLang::Zh => ZH_FILES,
        BuiltInLang::En => EN_FILES,
    };
    for f in lang_files {
        map.insert(f.rel_path, f.bytes);
    }
    map.into_iter()
        .map(|(rel_path, bytes)| LoadedTemplateFile {
            rel_path: rel_path.to_string(),
            bytes: bytes.to_vec(),
        })
        .collect()
}

pub fn load_embedded_conventions() -> Vec<LoadedTemplateFile> {
    CONVENTIONS_FILES
        .iter()
        .map(|file| LoadedTemplateFile {
            rel_path: file.rel_path.to_string(),
            bytes: file.bytes.to_vec(),
        })
        .collect()
}

pub fn load_embedded_vault_files() -> Vec<LoadedTemplateFile> {
    VAULT_TEMPLATE_FILES
        .iter()
        .map(|file| LoadedTemplateFile {
            rel_path: file.rel_path.to_string(),
            bytes: file.bytes.to_vec(),
        })
        .collect()
}

pub fn load_external_template_files(
    template_root: &Path,
    lang: BuiltInLang,
) -> Result<Vec<LoadedTemplateFile>, String> {
    if !template_root.exists() {
        return Err(format!(
            "Template source does not exist: {}",
            template_root.display()
        ));
    }
    let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let common_dir = template_root.join("common");
    let lang_dir = template_root.join(lang.code());
    if common_dir.is_dir() && lang_dir.is_dir() {
        walk_dir(&common_dir, &common_dir, &mut map)?;
        walk_dir(&lang_dir, &lang_dir, &mut map)?;
    } else {
        walk_dir(template_root, template_root, &mut map)?;
    }
    Ok(map
        .into_iter()
        .map(|(rel_path, bytes)| LoadedTemplateFile { rel_path, bytes })
        .collect())
}

fn walk_dir(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read template directory {}: {e}", dir.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("Failed to list template directory {}: {e}", dir.display()))?
        .into_iter()
        .map(|e| e.path())
        .collect();
    entries.sort();

    for path in entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if matches!(
            name,
            ".DS_Store" | "__pycache__" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache"
        ) {
            continue;
        }
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("Failed to inspect template path {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_dir(base, &path, out)?;
        } else if meta.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| format!("Path strip error: {e}"))?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let bytes = fs::read(&path)
                .map_err(|e| format!("Failed to read template file {}: {e}", path.display()))?;
            let rel = rel.strip_suffix(".tmpl").unwrap_or(&rel).to_string();
            if out.insert(rel.clone(), bytes).is_some() {
                return Err(format!("Duplicate rendered template path: {rel}"));
            }
        }
    }
    Ok(())
}

pub fn validate_required_template_files(files: &[LoadedTemplateFile]) -> Result<(), String> {
    let present: std::collections::HashSet<&str> =
        files.iter().map(|f| f.rel_path.as_str()).collect();
    let missing: Vec<&str> = REQUIRED_TEMPLATE_FILES
        .iter()
        .copied()
        .filter(|req| !present.contains(req))
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "Template source is missing required default files: {}",
            missing.join(", ")
        ));
    }
    Ok(())
}

pub fn load_embedded_adapters() -> Vec<LoadedTemplateFile> {
    ADAPTER_FILES
        .iter()
        .map(|file| LoadedTemplateFile {
            rel_path: file.rel_path.to_string(),
            bytes: file.bytes.to_vec(),
        })
        .collect()
}
