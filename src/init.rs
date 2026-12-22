use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::check;
use crate::git;
use crate::templates::{
    detect_builtin_language, load_embedded_files, load_external_template_files,
    validate_required_template_files, BuiltInLang, LoadedTemplateFile,
    DEFAULT_DOCUMENTATION_LANGUAGE, DEFAULT_MERGE_POLICY, DEFAULT_REVIEW_METHOD,
    DEFAULT_TECH_STACK, DEFAULT_USER_IDENTITY, INITIAL_COMMIT_MESSAGE, PROJECT_PLACEHOLDERS,
};

#[derive(Debug, Clone)]
pub struct InitConfig {
    pub target: PathBuf,
    pub template_source: Option<PathBuf>,
    pub project_name: String,
    pub project_type: String,
    pub project_description: String,
    pub documentation_language: String,
    pub base_language: BuiltInLang,
    pub tech_stack: String,
    pub tech_stack_approved: bool,
    pub user_identity: String,
    pub review_method: String,
    pub merge_policy: String,
    pub allow_nonempty: bool,
    pub git_init: bool,
    pub initial_commit: bool,
    pub skip_localization: bool,
    pub finalize_commit: bool,
    pub dry_run: bool,
}

impl Default for InitConfig {
    fn default() -> Self {
        Self {
            target: PathBuf::new(),
            template_source: None,
            project_name: String::new(),
            project_type: String::new(),
            project_description: String::new(),
            documentation_language: DEFAULT_DOCUMENTATION_LANGUAGE.to_string(),
            base_language: BuiltInLang::En,
            tech_stack: DEFAULT_TECH_STACK.to_string(),
            tech_stack_approved: false,
            user_identity: DEFAULT_USER_IDENTITY.to_string(),
            review_method: DEFAULT_REVIEW_METHOD.to_string(),
            merge_policy: DEFAULT_MERGE_POLICY.to_string(),
            allow_nonempty: false,
            git_init: true,
            initial_commit: true,
            skip_localization: false,
            finalize_commit: false,
            dry_run: false,
        }
    }
}

pub fn expand_user_path(path: &Path) -> PathBuf {
    let home = env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|v| !v.is_empty()));
    let expanded = if let Ok(rest) = path.strip_prefix("~") {
        home.map(|h| PathBuf::from(h).join(rest))
            .unwrap_or_else(|| path.to_path_buf())
    } else if let Some(rest) = path.to_string_lossy().strip_prefix("~\\") {
        home.map(|h| PathBuf::from(h).join(rest.trim_start_matches(['/', '\\'])))
            .unwrap_or_else(|| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    if expanded.is_absolute() {
        expanded
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(expanded)
    }
}

fn canonicalize_with_ancestor(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let mut missing = Vec::new();
    let mut cur = path;
    while !cur.exists() {
        let Some(name) = cur.file_name() else {
            return path.to_path_buf();
        };
        missing.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            return path.to_path_buf();
        };
        cur = parent;
    }
    let mut base = fs::canonicalize(cur).unwrap_or_else(|_| cur.to_path_buf());
    for seg in missing.into_iter().rev() {
        base.push(seg);
    }
    base
}

pub fn resolved_template_lang(config: &InitConfig) -> BuiltInLang {
    detect_builtin_language(&config.documentation_language).unwrap_or(config.base_language)
}

pub fn requires_localization(config: &InitConfig) -> bool {
    if config.finalize_commit || config.skip_localization {
        return false;
    }
    detect_builtin_language(&config.documentation_language).is_none()
}

fn require_nonempty(name: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("Missing required value: {name}"));
    }
    Ok(())
}

fn load_template_files(config: &InitConfig) -> Result<Vec<LoadedTemplateFile>, String> {
    let lang = resolved_template_lang(config);
    let files = match &config.template_source {
        Some(dir) => load_external_template_files(dir, lang)?,
        None => load_embedded_files(lang),
    };
    validate_required_template_files(&files)?;
    Ok(files)
}

fn validate_config(config: &InitConfig) -> Result<(), String> {
    if config.target.as_os_str().is_empty() {
        return Err("Missing required value: target".to_string());
    }
    if !config.finalize_commit {
        require_nonempty("project_name", &config.project_name)?;
        require_nonempty("project_type", &config.project_type)?;
        require_nonempty("project_description", &config.project_description)?;
        require_nonempty("documentation_language", &config.documentation_language)?;
        require_nonempty("user_identity", &config.user_identity)?;
        require_nonempty("review_method", &config.review_method)?;
        require_nonempty("merge_policy", &config.merge_policy)?;
    }
    if config.tech_stack_approved
        && (config.tech_stack.trim().is_empty() || config.tech_stack.trim() == DEFAULT_TECH_STACK)
    {
        return Err(
            "Technology stack approval requires an explicit non-default --tech-stack value."
                .to_string(),
        );
    }
    if let Some(tpl) = &config.template_source {
        if !tpl.exists() {
            return Err(format!("Template source does not exist: {}", tpl.display()));
        }
        let canon_tpl = canonicalize_with_ancestor(tpl);
        let canon_target = canonicalize_with_ancestor(&config.target);
        if canon_target == canon_tpl || canon_target.starts_with(&canon_tpl) {
            return Err("Target must not be inside the template directory.".to_string());
        }
    }
    if config.finalize_commit && !config.target.is_dir() {
        return Err(format!(
            "Target directory does not exist for finalize: {}",
            config.target.display()
        ));
    }
    Ok(())
}

fn ensure_target_available(
    config: &InitConfig,
    files: &[LoadedTemplateFile],
) -> Result<(), String> {
    if config.target.exists() {
        let mut existing = Vec::new();
        for entry in fs::read_dir(&config.target)
            .map_err(|e| format!("Failed to read target directory: {e}"))?
        {
            let entry = entry.map_err(|e| format!("Failed to list target directory: {e}"))?;
            if entry.file_name() != ".git" {
                existing.push(entry.path());
            }
        }
        if !existing.is_empty() && !config.allow_nonempty {
            return Err(format!(
                "Target exists and is not empty: {}. Use --allow-nonempty to merge without overwriting.",
                config.target.display()
            ));
        }
    }
    let conflicts: Vec<&str> = files
        .iter()
        .filter(|f| config.target.join(&f.rel_path).exists())
        .map(|f| f.rel_path.as_str())
        .collect();
    if !conflicts.is_empty() {
        let shown: Vec<&str> = conflicts.into_iter().take(5).collect();
        return Err(format!(
            "Target already contains template paths; refusing to overwrite: {}",
            shown.join(", ")
        ));
    }
    Ok(())
}

fn ensure_generated_files_present(
    target: &Path,
    files: &[LoadedTemplateFile],
) -> Result<(), String> {
    let missing: Vec<&str> = files
        .iter()
        .filter(|f| !target.join(&f.rel_path).is_file())
        .map(|f| f.rel_path.as_str())
        .collect();
    if !missing.is_empty() {
        let shown: Vec<&str> = missing.into_iter().take(5).collect();
        return Err(format!(
            "Target is missing expected template files before finalization: {}",
            shown.join(", ")
        ));
    }
    Ok(())
}

fn render_text(text: &str, config: &InitConfig) -> String {
    let replacements = [
        ("<Project Name>", config.project_name.as_str()),
        ("<Project Type>", config.project_type.as_str()),
        ("<Project Description>", config.project_description.as_str()),
        ("<Tech Stack>", config.tech_stack.as_str()),
        (
            "<Documentation Language>",
            config.documentation_language.as_str(),
        ),
        ("<User Identity>", config.user_identity.as_str()),
        ("<Review Method>", config.review_method.as_str()),
        ("<Merge Policy>", config.merge_policy.as_str()),
    ];
    let mut rendered = text.to_string();
    for (placeholder, value) in replacements {
        rendered = rendered.replace(placeholder, value);
    }
    rendered
}

fn write_template_files(config: &InitConfig, files: &[LoadedTemplateFile]) -> Result<(), String> {
    if config.dry_run {
        return Ok(());
    }
    fs::create_dir_all(&config.target).map_err(|e| {
        format!(
            "Failed to create target directory {}: {e}",
            config.target.display()
        )
    })?;
    for file in files {
        let dst = config.target.join(&file.rel_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
        let bytes = match std::str::from_utf8(&file.bytes) {
            Ok(text) => render_text(text, config).into_bytes(),
            Err(_) => file.bytes.clone(),
        };
        fs::write(&dst, bytes).map_err(|e| format!("Failed to write {}: {e}", dst.display()))?;
    }
    Ok(())
}

fn remaining_project_placeholders(
    target: &Path,
    files: &[LoadedTemplateFile],
) -> Vec<(String, &'static str)> {
    let mut findings = Vec::new();
    for file in files {
        let path = target.join(&file.rel_path);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        for &placeholder in PROJECT_PLACEHOLDERS {
            if text.contains(placeholder) {
                findings.push((file.rel_path.clone(), placeholder));
            }
        }
    }
    findings
}

fn static_commit_deferral_reasons(config: &InitConfig) -> Vec<&'static str> {
    let mut reasons = Vec::new();
    if !config.initial_commit {
        reasons.push("initial_commit_disabled");
    }
    if !config.git_init {
        reasons.push("git_initialization_disabled");
    }
    if config.allow_nonempty {
        reasons.push("nonempty_merge_mode");
    }
    if requires_localization(config) {
        reasons.push("localization_pending");
    }
    reasons
}

fn commit_deferral_reasons(
    config: &InitConfig,
    placeholder_findings: &[(String, &'static str)],
    docs_check_passed: bool,
) -> Result<Vec<&'static str>, String> {
    let mut reasons = static_commit_deferral_reasons(config);
    if !docs_check_passed {
        reasons.push("docs_check_failed");
    }
    if !placeholder_findings.is_empty() {
        reasons.push("project_placeholders_remain");
    }
    if !config.target.join(".git").exists() {
        reasons.push("standalone_git_repository_missing");
        return Ok(reasons);
    }
    if !git::is_git_repo_root(&config.target) {
        reasons.push("git_top_level_mismatch");
    }
    if git::git_has_history(&config.target) {
        reasons.push("git_history_exists");
    }
    if !git::git_author_available(&config.target) {
        reasons.push("git_author_identity_unavailable");
    }
    if !git::staged_paths(&config.target)?.is_empty() {
        reasons.push("preexisting_staged_content");
    }
    Ok(reasons)
}

fn write_commit_status(out: &mut impl Write, status: &str, reasons: &[&str]) {
    let _ = writeln!(out, "initial_commit: {status}");
    for r in reasons {
        let _ = writeln!(out, "initial_commit_reason: {r}");
    }
}

pub fn init_project(config: &InitConfig, out: &mut impl Write) -> Result<(), String> {
    validate_config(config)?;
    let files = load_template_files(config)?;
    let resolved_lang = resolved_template_lang(config);
    let template_label = config
        .template_source
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| format!("embedded ({})", resolved_lang.code()));

    let _ = writeln!(out, "target: {}", config.target.display());
    let _ = writeln!(out, "template: {template_label}");
    let _ = writeln!(out, "template_files: {}", files.len());
    let _ = writeln!(
        out,
        "mode: {}",
        if config.finalize_commit {
            "finalize"
        } else {
            "initialize"
        }
    );

    if config.finalize_commit {
        ensure_generated_files_present(&config.target, &files)?;
        let _ = writeln!(out, "tech_stack: {}", config.tech_stack);
        let _ = writeln!(out, "tech_stack_approved: {}", config.tech_stack_approved);
        if config.dry_run {
            let _ = writeln!(out, "dry_run: true");
            let _ = writeln!(out, "docs_check: skipped_dry_run");
            let reasons = static_commit_deferral_reasons(config);
            if reasons.is_empty() {
                write_commit_status(out, "would_create", &[]);
                let _ = writeln!(out, "initial_commit_message: {INITIAL_COMMIT_MESSAGE}");
                let _ = writeln!(out, "final_branch: main");
            } else {
                write_commit_status(out, "would_defer", &reasons);
            }
            let _ = writeln!(out, "finalization: preview");
            return Ok(());
        }
    } else {
        ensure_target_available(config, &files)?;
        let localization_needed = requires_localization(config);
        let _ = writeln!(out, "human_inputs: confirmed");
        let _ = writeln!(
            out,
            "documentation_language: {}",
            config.documentation_language
        );
        let _ = writeln!(out, "template_language: {}", resolved_lang.code());
        let _ = writeln!(out, "localization_required: {localization_needed}");
        let _ = writeln!(out, "tech_stack: {}", config.tech_stack);
        let _ = writeln!(out, "tech_stack_approved: {}", config.tech_stack_approved);
        let _ = writeln!(out, "user_identity: {}", config.user_identity);
        let _ = writeln!(out, "review_method: {}", config.review_method);
        let _ = writeln!(out, "merge_policy: {}", config.merge_policy);
        if config.dry_run {
            let _ = writeln!(out, "dry_run: true");
        }
        write_template_files(config, &files)?;
        let (git_msg, _) = git::init_git_main(&config.target, config.git_init, config.dry_run)?;
        let _ = writeln!(out, "{git_msg}");
        if config.dry_run {
            let _ = writeln!(out, "docs_check: skipped_dry_run");
            let reasons = static_commit_deferral_reasons(config);
            if reasons.is_empty() {
                write_commit_status(out, "would_create", &[]);
                let _ = writeln!(out, "initial_commit_message: {INITIAL_COMMIT_MESSAGE}");
                let _ = writeln!(out, "final_branch: main");
            } else {
                write_commit_status(out, "would_defer", &reasons);
            }
            let _ = writeln!(out, "initialization: preview");
            return Ok(());
        }
    }

    let findings = remaining_project_placeholders(&config.target, &files);
    if findings.is_empty() {
        let _ = writeln!(out, "project-level placeholders: none");
    } else {
        for (rel, placeholder) in &findings {
            let _ = writeln!(out, "remaining_placeholder: {rel}: {placeholder}");
        }
    }

    let check_res = check::check_docs(&config.target, &[])?;
    let docs_ok = check_res.passed();
    let _ = writeln!(
        out,
        "docs_check: {}",
        if docs_ok { "passed" } else { "failed" }
    );
    for line in check_res.format_report().lines() {
        let _ = writeln!(out, "docs_check_output: {line}");
    }

    let reasons = commit_deferral_reasons(config, &findings, docs_ok)?;
    if !reasons.is_empty() {
        write_commit_status(out, "deferred", &reasons);
        if config.target.join(".git").exists() {
            let _ = writeln!(out, "final_branch: {}", git::current_branch(&config.target));
        }
        if reasons.contains(&"localization_pending") {
            let _ = writeln!(
                out,
                "next_step: ask an agent to localize docs/**/*.md into {} (keep root AGENTS.md in English), then run `manakit finalize --target {}`",
                config.documentation_language,
                config.target.display()
            );
        }
        if !findings.is_empty() {
            return Err("Project-level placeholders remain after initialization.".to_string());
        }
        if !docs_ok && !config.allow_nonempty {
            return Err("Documentation drift check failed after initialization.".to_string());
        }
        let _ = writeln!(
            out,
            "{}: complete",
            if config.finalize_commit {
                "finalization"
            } else {
                "initialization"
            }
        );
        return Ok(());
    }

    let expected_paths: Vec<String> = files.iter().map(|f| f.rel_path.clone()).collect();
    let commit_hash = git::create_initial_commit(&config.target, &expected_paths)?;
    write_commit_status(out, "created", &[]);
    let _ = writeln!(out, "initial_commit_hash: {commit_hash}");
    let _ = writeln!(out, "initial_commit_message: {INITIAL_COMMIT_MESSAGE}");
    let _ = writeln!(out, "final_branch: {}", git::current_branch(&config.target));
    let _ = writeln!(
        out,
        "{}: complete",
        if config.finalize_commit {
            "finalization"
        } else {
            "initialization"
        }
    );
    Ok(())
}

pub fn finalize_project(config: &InitConfig, out: &mut impl Write) -> Result<(), String> {
    let mut config = config.clone();
    config.finalize_commit = true;
    init_project(&config, out)
}
