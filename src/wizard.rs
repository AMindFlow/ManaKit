use std::env;
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

use crate::init::{self, InitConfig};
use crate::remote::{self, RemoteProvider, RemoteSetupConfig, RepoVisibility};
use crate::templates::{
    BuiltInLang, DEFAULT_MERGE_POLICY, DEFAULT_REVIEW_METHOD, DEFAULT_TECH_STACK,
    DEFAULT_USER_IDENTITY,
};

struct Style {
    color: bool,
}

impl Style {
    fn auto() -> Self {
        let no_color = env::var_os("NO_COLOR").is_some();
        let is_tty = std::io::stdout().is_terminal();
        Self {
            color: is_tty && !no_color,
        }
    }

    fn plain() -> Self {
        Self { color: false }
    }

    fn heading(&self, text: &str) -> String {
        if self.color {
            format!("\x1b[1;36m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn dim(&self, text: &str) -> String {
        if self.color {
            format!("\x1b[2m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn warn(&self, text: &str) -> String {
        if self.color {
            format!("\x1b[33m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn ok(&self, text: &str) -> String {
        if self.color {
            format!("\x1b[32m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

fn prompt_line<R: BufRead, W: Write>(
    reader: &mut R,
    out: &mut W,
    label: &str,
    default: Option<&str>,
    required: bool,
) -> Result<String, String> {
    loop {
        match default {
            Some(def) => write!(out, "{label} [{def}]: "),
            None => write!(out, "{label}: "),
        }
        .map_err(|e| format!("I/O error: {e}"))?;
        out.flush().map_err(|e| format!("I/O error: {e}"))?;

        let mut buf = String::new();
        let read = reader
            .read_line(&mut buf)
            .map_err(|e| format!("Failed reading input: {e}"))?;
        if read == 0 {
            if let Some(def) = default {
                return Ok(def.to_string());
            }
            return Err(format!("Aborted while prompting for '{label}'."));
        }
        let trimmed = buf.trim();
        if trimmed.is_empty() {
            if let Some(def) = default {
                return Ok(def.to_string());
            }
            if required {
                let _ = writeln!(out, "  Value is required.");
                continue;
            }
            return Ok(String::new());
        }
        return Ok(trimmed.to_string());
    }
}

fn prompt_yes_no<R: BufRead, W: Write>(
    reader: &mut R,
    out: &mut W,
    label: &str,
    default_yes: bool,
) -> Result<bool, String> {
    let hint = if default_yes { "Y/n" } else { "y/N" };
    loop {
        write!(out, "{label} [{hint}]: ").map_err(|e| format!("I/O error: {e}"))?;
        out.flush().map_err(|e| format!("I/O error: {e}"))?;
        let mut buf = String::new();
        let read = reader
            .read_line(&mut buf)
            .map_err(|e| format!("Failed reading input: {e}"))?;
        if read == 0 {
            return Ok(default_yes);
        }
        match buf.trim().to_ascii_lowercase().as_str() {
            "" => return Ok(default_yes),
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => {
                let _ = writeln!(out, "  Please enter y or n.");
            }
        }
    }
}

fn prompt_choice<R: BufRead, W: Write>(
    reader: &mut R,
    out: &mut W,
    label: &str,
    options: &[&str],
    default_index: usize,
) -> Result<usize, String> {
    let _ = writeln!(out, "{label}:");
    for (idx, opt) in options.iter().enumerate() {
        let marker = if idx == default_index {
            " (default)"
        } else {
            ""
        };
        let _ = writeln!(out, "  {}) {}{}", idx + 1, opt, marker);
    }
    let default_str = (default_index + 1).to_string();
    loop {
        let ans = prompt_line(reader, out, "Select option", Some(&default_str), true)?;
        if let Ok(num) = ans.parse::<usize>() {
            if (1..=options.len()).contains(&num) {
                return Ok(num - 1);
            }
        }
        let _ = writeln!(out, "  Please enter a number from 1 to {}.", options.len());
    }
}

pub fn run_init_wizard<R: BufRead, W: Write>(
    reader: &mut R,
    out: &mut W,
    seed: InitConfig,
    use_auto_color: bool,
) -> Result<(), String> {
    let style = if use_auto_color {
        Style::auto()
    } else {
        Style::plain()
    };

    let _ = writeln!(
        out,
        "{}",
        style.heading("manakit — Interactive Project Setup")
    );
    let _ = writeln!(
        out,
        "{}",
        style.dim("Root AGENTS.md stays in English; project docs support built-in en / zh.")
    );
    let _ = writeln!(out);

    let default_target = if seed.target.as_os_str().is_empty() {
        None
    } else {
        Some(seed.target.display().to_string())
    };
    let target_raw = prompt_line(
        reader,
        out,
        "Target directory",
        default_target.as_deref(),
        true,
    )?;
    let target = init::expand_user_path(&PathBuf::from(&target_raw));

    let inferred_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty());
    let default_name = if seed.project_name.is_empty() {
        inferred_name
    } else {
        Some(seed.project_name.as_str())
    };
    let project_name = prompt_line(reader, out, "Project name", default_name, true)?;

    let default_type = if seed.project_type.is_empty() {
        Some("CLI tool")
    } else {
        Some(seed.project_type.as_str())
    };
    let project_type = prompt_line(reader, out, "Project type", default_type, true)?;

    let default_desc = if seed.project_description.is_empty() {
        None
    } else {
        Some(seed.project_description.as_str())
    };
    let project_description = prompt_line(reader, out, "Project description", default_desc, true)?;

    let default_lang_idx =
        match crate::templates::detect_builtin_language(&seed.documentation_language) {
            Some(BuiltInLang::Zh) => 1,
            _ => 0,
        };
    let lang_choice = prompt_choice(
        reader,
        out,
        "Documentation language (non-root docs/)",
        &[
            "English (built-in, ready to commit)",
            "中文 (built-in, ready to commit)",
            "Other language (agent-assisted localization)",
        ],
        default_lang_idx,
    )?;

    let (documentation_language, base_language) = match lang_choice {
        0 => ("English".to_string(), BuiltInLang::En),
        1 => ("中文".to_string(), BuiltInLang::Zh),
        _ => {
            let _ = writeln!(
                out,
                "\n{}",
                style.warn(
                    "Built-in templates ship in English (en) and Chinese (zh). For other languages, ask an agent to localize docs/**/*.md and run `manakit finalize`."
                )
            );
            let proceed = prompt_yes_no(
                reader,
                out,
                "Generate the English base scaffold now with localization_pending?",
                false,
            )?;
            if !proceed {
                let _ = writeln!(
                    out,
                    "Cancelled. Localize the scaffold with an agent when ready."
                );
                return Ok(());
            }
            let custom_lang = prompt_line(
                reader,
                out,
                "Target documentation language (e.g., 日本語, 한국어)",
                None,
                true,
            )?;
            (custom_lang, BuiltInLang::En)
        }
    };

    let stack_default = if seed.tech_stack.trim().is_empty() {
        DEFAULT_TECH_STACK
    } else {
        seed.tech_stack.as_str()
    };
    let stack_input = prompt_line(
        reader,
        out,
        "Tech stack (leave blank for TBD)",
        Some(stack_default),
        false,
    )?;
    let (tech_stack, tech_stack_approved) =
        if stack_input.is_empty() || stack_input == DEFAULT_TECH_STACK {
            (DEFAULT_TECH_STACK.to_string(), false)
        } else {
            (stack_input, true)
        };

    let identity_default = if seed.user_identity.trim().is_empty() {
        DEFAULT_USER_IDENTITY
    } else {
        seed.user_identity.as_str()
    };
    let user_identity = prompt_line(
        reader,
        out,
        "User identity / collaboration role",
        Some(identity_default),
        true,
    )?;

    let review_default_label = if seed.review_method.trim().is_empty() {
        DEFAULT_REVIEW_METHOD
    } else {
        seed.review_method.as_str()
    };
    let review_choice = prompt_choice(
        reader,
        out,
        "PR review method",
        &[
            review_default_label,
            "independent subagent or local CLI review",
            "human-only review",
            "custom",
        ],
        0,
    )?;
    let review_method = match review_choice {
        0 => review_default_label.to_string(),
        1 => "independent subagent or local CLI review".to_string(),
        2 => "human-only review".to_string(),
        _ => prompt_line(reader, out, "Custom PR review method", None, true)?,
    };

    let merge_default_label = if seed.merge_policy.trim().is_empty() {
        DEFAULT_MERGE_POLICY
    } else {
        seed.merge_policy.as_str()
    };
    let merge_choice = prompt_choice(
        reader,
        out,
        "Merge policy",
        &[
            merge_default_label,
            "pr-update-and-merge (sync main + green checks + PR merge)",
            "merge-queue (GitHub Merge Queue / GitLab Merge Trains)",
            "local-verify-and-merge (no remote CI / local-only)",
            "custom",
        ],
        0,
    )?;
    let merge_policy = match merge_choice {
        0 => merge_default_label.to_string(),
        1 => "pr-update-and-merge".to_string(),
        2 => "merge-queue".to_string(),
        3 => "local-verify-and-merge".to_string(),
        _ => prompt_line(reader, out, "Custom merge policy", None, true)?,
    };

    let config = InitConfig {
        target: target.clone(),
        template_source: seed.template_source,
        project_name,
        project_type,
        project_description,
        documentation_language,
        base_language,
        tech_stack,
        tech_stack_approved,
        user_identity,
        review_method,
        merge_policy,
        allow_nonempty: seed.allow_nonempty,
        git_init: seed.git_init,
        initial_commit: seed.initial_commit,
        skip_localization: seed.skip_localization,
        finalize_commit: false,
        dry_run: seed.dry_run,
    };

    let _ = writeln!(out, "\n{}", style.heading("Summary"));
    let _ = writeln!(out, "  target: {}", config.target.display());
    let _ = writeln!(
        out,
        "  project: {} ({})",
        config.project_name, config.project_type
    );
    let _ = writeln!(out, "  language: {}", config.documentation_language);
    let _ = writeln!(
        out,
        "  tech_stack: {} (approved={})",
        config.tech_stack, config.tech_stack_approved
    );
    let _ = writeln!(out, "  review_method: {}", config.review_method);
    let _ = writeln!(out, "  merge_policy: {}", config.merge_policy);

    let confirm = prompt_yes_no(reader, out, "Proceed with initialization?", true)?;
    if !confirm {
        let _ = writeln!(out, "Initialization cancelled.");
        return Ok(());
    }

    let _ = writeln!(out);
    init::init_project(&config, out)?;
    let _ = writeln!(out, "{}", style.ok("Local repository setup finished."));

    if !config.dry_run && config.git_init {
        let _ = writeln!(out);
        let setup_remote = prompt_yes_no(
            reader,
            out,
            "Set up a remote repository now (manakit remote setup)?",
            false,
        )?;
        if setup_remote {
            run_remote_setup_wizard(
                reader,
                out,
                RemoteSetupConfig {
                    target,
                    ..RemoteSetupConfig::default()
                },
                use_auto_color,
            )?;
        }
    }

    Ok(())
}

pub fn run_remote_setup_wizard<R: BufRead, W: Write>(
    reader: &mut R,
    out: &mut W,
    seed: RemoteSetupConfig,
    use_auto_color: bool,
) -> Result<(), String> {
    let style = if use_auto_color {
        Style::auto()
    } else {
        Style::plain()
    };
    let _ = writeln!(
        out,
        "{}",
        style.heading("manakit — Remote Repository Setup")
    );

    let default_target = seed.target.display().to_string();
    let target_raw = prompt_line(reader, out, "Repository path", Some(&default_target), true)?;
    let target = init::expand_user_path(&PathBuf::from(&target_raw));

    let provider_choice = prompt_choice(
        reader,
        out,
        "Remote provider",
        &[
            "GitHub via authenticated `gh` CLI (create repo + branch rules)",
            "Custom Git remote URL (git remote add origin + optional push)",
        ],
        0,
    )?;

    let mut cfg = RemoteSetupConfig {
        target: target.clone(),
        provider: if provider_choice == 0 {
            RemoteProvider::GitHub
        } else {
            RemoteProvider::Custom
        },
        dry_run: seed.dry_run,
        ..RemoteSetupConfig::default()
    };

    if cfg.provider == RemoteProvider::GitHub {
        let default_name = target
            .file_name()
            .and_then(|s| s.to_str())
            .map(str::to_string);
        let slug = prompt_line(
            reader,
            out,
            "GitHub repository (<owner/name> or <name>)",
            seed.repo_slug.as_deref().or(default_name.as_deref()),
            true,
        )?;
        cfg.repo_slug = Some(slug);

        let vis_choice = prompt_choice(
            reader,
            out,
            "Repository visibility",
            &["private (recommended default)", "public"],
            0,
        )?;
        cfg.visibility = if vis_choice == 0 {
            RepoVisibility::Private
        } else {
            RepoVisibility::Public
        };

        let has_commits = crate::git::git_has_history(&target);
        if !has_commits {
            let _ = writeln!(
                out,
                "{}",
                style.warn("No initial commit exists yet on `main`; pushing is disabled by default until you commit.")
            );
        }
        cfg.push = prompt_yes_no(
            reader,
            out,
            "Push `main` branch after creation?",
            has_commits,
        )?;
        cfg.configure_protection = prompt_yes_no(
            reader,
            out,
            "Configure `main` branch protection and dual-track merge settings?",
            true,
        )?;
        if cfg.configure_protection {
            cfg.enable_merge_queue = prompt_yes_no(
                reader,
                out,
                "Attempt to enable Merge Queue (falls back to pr-update-and-merge if plan does not support it)?",
                false,
            )?;
        }
        cfg.write_ci_workflow = prompt_yes_no(
            reader,
            out,
            "Add `.github/workflows/docs-check.yml` for automated `manakit check` in CI?",
            cfg.enable_merge_queue,
        )?;
    } else {
        let url = prompt_line(
            reader,
            out,
            "Remote Git URL",
            seed.remote_url.as_deref(),
            true,
        )?;
        cfg.remote_url = Some(url);
        cfg.push = prompt_yes_no(reader, out, "Push `main` branch now?", false)?;
    }

    let confirm = prompt_yes_no(reader, out, "Execute remote setup now?", true)?;
    if !confirm {
        let _ = writeln!(out, "Remote setup cancelled.");
        return Ok(());
    }

    remote::setup_remote(&cfg, out)
}
