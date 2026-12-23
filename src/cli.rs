use std::env;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use crate::check;
use crate::init::{self, InitConfig};
use crate::remote::{self, RemoteProvider, RemoteSetupConfig, RepoVisibility};
use crate::templates::{BuiltInLang, DEFAULT_TECH_STACK};
use crate::wizard;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const TOP_HELP: &str = "\
manakit — Project governance CLI (init, docs drift check, remote setup)

USAGE:
    manakit                       Launch interactive setup wizard (TTY) or print help
    manakit init [OPTIONS]        Initialize a governed project repository
    manakit finalize [OPTIONS]    Re-verify docs/placeholders and create initial commit on main
    manakit check [OPTIONS]       Validate managed Markdown frontmatter, links, and line budgets
    manakit remote setup [OPTS]   Optionally create/configure remote repository & merge policy
    manakit remote probe [OPTS]   Read-only probe of remote platform and Merge Queue availability
    manakit conventions <install|list|verify> [OPTIONS]
    manakit vault <init|check>    Initialize or validate a knowledge vault
    manakit hook-guard --host <agy|codex> [--state-file <path>]
    manakit attach [OPTIONS]      Attach a coding repository to a Vault v2
    manakit context sync [OPTIONS]  Refresh the read-only knowledge mirror
    manakit adapter <install|doctor> [OPTIONS]
    manakit --help | --version

Run `manakit <subcommand> --help` for detailed options.
";

const INIT_HELP: &str = "\
manakit init — Initialize a governed project repository

OPTIONS:
    -i, --interactive                   Launch inline interactive setup wizard
    --target <PATH>                     Target project directory (required in non-interactive mode)
    --project-name <NAME>               Project name (<Project Name>)
    --project-type <TYPE>               Project type (<Project Type>)
    --project-description <DESC>        Short project description (<Project Description>)
    --documentation-language <LANG>     Docs language (built-in: zh, en; others trigger localization_pending)
    --base-language <en|zh>             Base template when documentation-language is not built-in [default: en]
    --tech-stack <STACK>                Technology stack baseline (defaults to TBD; does not block initial commit)
    --tech-stack-approved               Optional metadata flag marking an explicit non-default tech stack as approved
    --user-identity <IDENTITY>          User role / collaboration preferences
    --review-method <METHOD>            Configured PR review method
    --merge-policy <POLICY>             Configured Merge Policy (default: auto fallback ladder)
    --template-source <DIR>             Override embedded templates with a local directory
    --allow-nonempty                    Merge into an existing non-empty directory without overwriting
    --no-git-init                       Skip git init
    --no-initial-commit                 Skip initial commit creation
    --skip-localization                 Do not defer commit for non-built-in languages
    --finalize-commit                   Alias for `manakit finalize`
    --dry-run                           Preview actions without writing files
    -h, --help                          Print this help message
";

const FINALIZE_HELP: &str = "\
manakit finalize — Re-verify placeholders & docs check, then create initial commit on main

OPTIONS:
    --target <PATH>                     Target project directory (required)
    --tech-stack <STACK>                Optional technology stack metadata
    --tech-stack-approved               Optional metadata flag marking an explicit non-default tech stack as approved
    --template-source <DIR>             Override embedded templates with a local directory
    --allow-nonempty                    Keep non-empty merge deferral semantics
    --no-git-init                       Keep git init disabled deferral semantics
    --no-initial-commit                 Keep initial commit disabled deferral semantics
    --dry-run                           Preview finalization checks without committing
    -h, --help                          Print this help message
";

const CHECK_HELP: &str = "\
manakit check — Validate Markdown frontmatter, relative links, and soft line budgets

OPTIONS:
    --root <DIR>                        Repository root directory [default: current directory]
    --exclude <REL_PATH>                Relative directory or file path under --root to skip (repeatable)
    -h, --help                          Print this help message
";

const REMOTE_HELP: &str = "\
manakit remote — Probe or optionally configure a remote repository

SUBCOMMANDS:
    manakit remote probe [--target <DIR>]
        Read-only probe of origin URL, hosting platform, and Merge Queue availability.

    manakit remote setup [OPTIONS]
        -i, --interactive               Launch interactive remote setup wizard
        --target <DIR>                  Local Git repository path [default: .]
        --provider <github|custom>      Remote provider [default: github]
        --repo <OWNER/NAME|NAME>        GitHub repository slug (github provider)
        --visibility <private|public>   GitHub visibility [default: private]
        --remote-url <URL>              Remote Git URL (custom provider)
        --push                          Push main branch after configuring origin
        --no-protection                 Skip branch protection / ruleset configuration
        --enable-merge-queue            Attempt to enable GitHub Merge Queue (falls back if unsupported)
        --write-ci-workflow             Create .github/workflows/docs-check.yml
        --dry-run                       Preview planned actions without calling remote APIs
";

pub fn run(program: &str, args: &[String]) -> Result<i32, String> {
    let invoked_name = match std::path::Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
    {
        Some("managit") => "managit",
        _ => "manakit",
    };
    let top_help = TOP_HELP.replace("manakit", invoked_name);
    let mut stdout = io::stdout();

    if args.is_empty() {
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            let stdin = io::stdin();
            let mut locked = stdin.lock();
            wizard::run_init_wizard(&mut locked, &mut stdout, InitConfig::default(), true)?;
            return Ok(0);
        }
        let _ = write!(stdout, "{top_help}");
        return Ok(0);
    }

    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            let _ = write!(stdout, "{top_help}");
            Ok(0)
        }
        "-V" | "--version" | "version" => {
            let _ = writeln!(stdout, "manakit {VERSION}");
            Ok(0)
        }
        "init" => handle_init(&args[1..], &mut stdout),
        "finalize" => handle_finalize(&args[1..], &mut stdout),
        "check" => handle_check(&args[1..], &mut stdout),
        "remote" => handle_remote(&args[1..], &mut stdout),
        "conventions" => handle_conventions(&args[1..], &mut stdout),
        "vault" => handle_vault(&args[1..], &mut stdout),
        "hook-guard" => Ok(crate::hook_guard::run(&args[1..], &mut stdout)),
        "context" => crate::context::run(&args[1..], &mut stdout),
        "attach" => crate::adapter::attach(&args[1..], &mut stdout),
        "adapter" => crate::adapter::run(&args[1..], &mut stdout),
        other => Err(format!(
            "Unknown subcommand '{other}'. Run `manakit --help` for usage."
        )),
    }
}

fn next_val<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("Option {flag} requires a value."))
}

fn handle_init(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    let mut cfg = InitConfig::default();
    let mut interactive = false;
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                let _ = write!(out, "{INIT_HELP}");
                return Ok(0);
            }
            "-i" | "--interactive" => interactive = true,
            "--target" => {
                cfg.target =
                    init::expand_user_path(&PathBuf::from(next_val(args, &mut i, "--target")?))
            }
            "--project-name" => {
                cfg.project_name = next_val(args, &mut i, "--project-name")?.to_string()
            }
            "--project-type" => {
                cfg.project_type = next_val(args, &mut i, "--project-type")?.to_string()
            }
            "--project-description" => {
                cfg.project_description =
                    next_val(args, &mut i, "--project-description")?.to_string()
            }
            "--documentation-language" => {
                cfg.documentation_language =
                    next_val(args, &mut i, "--documentation-language")?.to_string()
            }
            "--base-language" => {
                let val = next_val(args, &mut i, "--base-language")?;
                cfg.base_language = BuiltInLang::parse_code(val).ok_or_else(|| {
                    format!("Unsupported --base-language '{val}' (expected 'en' or 'zh').")
                })?;
            }
            "--tech-stack" => {
                let val = next_val(args, &mut i, "--tech-stack")?;
                cfg.tech_stack = if val.is_empty() {
                    DEFAULT_TECH_STACK.to_string()
                } else {
                    val.to_string()
                };
            }
            "--tech-stack-approved" => cfg.tech_stack_approved = true,
            "--user-identity" => {
                cfg.user_identity = next_val(args, &mut i, "--user-identity")?.to_string()
            }
            "--review-method" => {
                cfg.review_method = next_val(args, &mut i, "--review-method")?.to_string()
            }
            "--merge-policy" => {
                cfg.merge_policy = next_val(args, &mut i, "--merge-policy")?.to_string()
            }
            "--template-source" => {
                cfg.template_source = Some(init::expand_user_path(&PathBuf::from(next_val(
                    args,
                    &mut i,
                    "--template-source",
                )?)))
            }
            "--allow-nonempty" => cfg.allow_nonempty = true,
            "--no-git-init" => cfg.git_init = false,
            "--no-initial-commit" => cfg.initial_commit = false,
            "--skip-localization" => cfg.skip_localization = true,
            "--finalize-commit" => cfg.finalize_commit = true,
            "--dry-run" => cfg.dry_run = true,
            other => return Err(format!("Unknown option for init: '{other}'")),
        }
        i += 1;
    }

    if interactive {
        let stdin = io::stdin();
        let mut locked = stdin.lock();
        wizard::run_init_wizard(&mut locked, out, cfg, true)?;
        return Ok(0);
    }

    init::init_project(&cfg, out)?;
    Ok(0)
}

fn handle_finalize(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    let mut cfg = InitConfig {
        finalize_commit: true,
        ..InitConfig::default()
    };
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                let _ = write!(out, "{FINALIZE_HELP}");
                return Ok(0);
            }
            "--target" => {
                cfg.target =
                    init::expand_user_path(&PathBuf::from(next_val(args, &mut i, "--target")?))
            }
            "--tech-stack" => {
                let val = next_val(args, &mut i, "--tech-stack")?;
                cfg.tech_stack = if val.is_empty() {
                    DEFAULT_TECH_STACK.to_string()
                } else {
                    val.to_string()
                };
            }
            "--tech-stack-approved" => cfg.tech_stack_approved = true,
            "--template-source" => {
                cfg.template_source = Some(init::expand_user_path(&PathBuf::from(next_val(
                    args,
                    &mut i,
                    "--template-source",
                )?)))
            }
            "--allow-nonempty" => cfg.allow_nonempty = true,
            "--no-git-init" => cfg.git_init = false,
            "--no-initial-commit" => cfg.initial_commit = false,
            "--dry-run" => cfg.dry_run = true,
            other => return Err(format!("Unknown option for finalize: '{other}'")),
        }
        i += 1;
    }

    init::init_project(&cfg, out)?;
    Ok(0)
}

fn handle_check(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    let mut root = env::current_dir().map_err(|e| format!("Failed to read cwd: {e}"))?;
    let mut excludes: Vec<PathBuf> = Vec::new();
    let mut i = 0;

    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                let _ = write!(out, "{CHECK_HELP}");
                return Ok(0);
            }
            "--root" => {
                root = init::expand_user_path(&PathBuf::from(next_val(args, &mut i, "--root")?))
            }
            "--exclude" => excludes.push(PathBuf::from(next_val(args, &mut i, "--exclude")?)),
            other => return Err(format!("Unknown option for check: '{other}'")),
        }
        i += 1;
    }

    let result = check::check_docs(&root, &excludes)?;
    let _ = writeln!(out, "{}", result.format_report());
    Ok(if result.passed() { 0 } else { 1 })
}

fn handle_remote(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        let _ = write!(out, "{REMOTE_HELP}");
        return Ok(0);
    }

    match args[0].as_str() {
        "probe" => {
            let mut target = env::current_dir().map_err(|e| format!("Failed to read cwd: {e}"))?;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => {
                        let _ = write!(out, "{REMOTE_HELP}");
                        return Ok(0);
                    }
                    "--target" => {
                        target = init::expand_user_path(&PathBuf::from(next_val(
                            args, &mut i, "--target",
                        )?))
                    }
                    other => return Err(format!("Unknown option for remote probe: '{other}'")),
                }
                i += 1;
            }
            remote::probe_remote(&target, out)?;
            Ok(0)
        }
        "setup" => {
            let mut cfg = RemoteSetupConfig {
                target: env::current_dir().map_err(|e| format!("Failed to read cwd: {e}"))?,
                ..RemoteSetupConfig::default()
            };
            let mut interactive = false;
            let mut i = 1;

            while i < args.len() {
                match args[i].as_str() {
                    "-h" | "--help" => {
                        let _ = write!(out, "{REMOTE_HELP}");
                        return Ok(0);
                    }
                    "-i" | "--interactive" => interactive = true,
                    "--target" => {
                        cfg.target = init::expand_user_path(&PathBuf::from(next_val(
                            args, &mut i, "--target",
                        )?))
                    }
                    "--provider" => {
                        let val = next_val(args, &mut i, "--provider")?;
                        cfg.provider = match val.to_ascii_lowercase().as_str() {
                            "github" => RemoteProvider::GitHub,
                            "custom" => RemoteProvider::Custom,
                            _ => {
                                let msg = format!(
                                    "Unsupported --provider '{val}' (expected 'github' or 'custom')."
                                );
                                return Err(msg);
                            }
                        };
                    }
                    "--repo" => cfg.repo_slug = Some(next_val(args, &mut i, "--repo")?.to_string()),
                    "--visibility" => {
                        let val = next_val(args, &mut i, "--visibility")?;
                        cfg.visibility = match val.to_ascii_lowercase().as_str() {
                            "private" => RepoVisibility::Private,
                            "public" => RepoVisibility::Public,
                            _ => {
                                let msg = format!(
                                    "Unsupported --visibility '{val}' (expected 'private' or 'public')."
                                );
                                return Err(msg);
                            }
                        };
                    }
                    "--remote-url" => {
                        cfg.remote_url = Some(next_val(args, &mut i, "--remote-url")?.to_string())
                    }
                    "--push" => cfg.push = true,
                    "--no-protection" => cfg.configure_protection = false,
                    "--enable-merge-queue" => cfg.enable_merge_queue = true,
                    "--write-ci-workflow" => cfg.write_ci_workflow = true,
                    "--dry-run" => cfg.dry_run = true,
                    other => return Err(format!("Unknown option for remote setup: '{other}'")),
                }
                i += 1;
            }

            if interactive {
                let stdin = io::stdin();
                let mut locked = stdin.lock();
                wizard::run_remote_setup_wizard(&mut locked, out, cfg, true)?;
                return Ok(0);
            }

            remote::setup_remote(&cfg, out)?;
            Ok(0)
        }
        other => Err(format!(
            "Unknown remote subcommand '{other}'. Expected `probe` or `setup`."
        )),
    }
}

fn handle_conventions(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    const HELP: &str = "manakit conventions <install|list|verify> [--coco-home <DIR>] [--version <VER>]\nDefault home: COCO_HOME or $HOME/.agents/.coco. Install defaults to the CLI version; verify defaults to all installed versions.\n";
    let Some(action) = args.first().map(String::as_str) else {
        write!(out, "{HELP}").map_err(|e| e.to_string())?;
        return Ok(0);
    };
    if matches!(action, "--help" | "-h") {
        write!(out, "{HELP}").map_err(|e| e.to_string())?;
        return Ok(0);
    }
    if !matches!(action, "install" | "list" | "verify") {
        return Err(format!("Unknown conventions subcommand '{action}'"));
    }
    let mut home = None;
    let mut version = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--coco-home" => home = Some(PathBuf::from(next_val(args, &mut i, "--coco-home")?)),
            "--version" if action != "list" => version = Some(next_val(args, &mut i, "--version")?),
            "-h" | "--help" => {
                write!(out, "{HELP}").map_err(|e| e.to_string())?;
                return Ok(0);
            }
            other => {
                return Err(format!(
                    "Unknown option for conventions {action}: '{other}'"
                ))
            }
        }
        i += 1;
    }
    let home = home
        .or_else(|| env::var_os("COCO_HOME").map(PathBuf::from))
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".agents/.coco")))
        .ok_or("Set --coco-home, COCO_HOME, or HOME")?;
    if home.as_os_str().is_empty() {
        return Err("COCO_HOME must not be empty".into());
    }
    let home = init::expand_user_path(&home);
    match action {
        "install" => {
            let version = version.unwrap_or(VERSION);
            crate::conventions::install_conventions(&home, version)?;
            writeln!(out, "Installed conventions {version}").map_err(|e| e.to_string())?;
        }
        "list" => {
            for version in crate::conventions::list_conventions(&home)? {
                writeln!(out, "{version}").map_err(|e| e.to_string())?;
            }
        }
        "verify" => {
            crate::conventions::verify_conventions(&home, version)?;
            writeln!(out, "Conventions verified").map_err(|e| e.to_string())?;
        }
        _ => unreachable!(),
    }
    Ok(0)
}

const VAULT_HELP: &str = "\
manakit vault init [--workspace-home <PATH>] [--vault <PATH>] [--private-vault <PATH>]
    [--new-project <slug> | --new-private-project <slug>] [--code-path <PATH>] [--force]
    Workspace: --workspace-home > COCO_WORKSPACE_HOME > config.json > $HOME/Documents/CoCo.
    Vault: --vault > repo manakit.toml > config.json > <workspace_home>/Cloud.
    --private-vault is created only for private projects; --code-path defaults to <codesktop_dir>/<slug>.
manakit vault check [--root <PATH>] [--exclude <REL>] [--strict] [--check-orphans]
    [--repo <PATH>] [--allow-local-only] [--verify-approvals] [--pubkey <PATH>]
    --exclude is repeatable.
";

fn handle_vault(args: &[String], out: &mut impl Write) -> Result<i32, String> {
    use crate::vault::{self, CheckConfig, InitConfig};
    let Some(command) = args.first() else {
        let _ = write!(out, "{VAULT_HELP}");
        return Ok(0);
    };
    if matches!(command.as_str(), "-h" | "--help") {
        let _ = write!(out, "{VAULT_HELP}");
        return Ok(0);
    }
    if !matches!(command.as_str(), "init" | "check") {
        return Err(format!("Unknown vault subcommand: '{command}'"));
    }
    let cwd = env::current_dir().map_err(|e| format!("Failed to read cwd: {e}"))?;
    let mut init_config = InitConfig::default();
    let mut check_config = CheckConfig {
        root: cwd,
        ..Default::default()
    };
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        if matches!(flag, "-h" | "--help") {
            let _ = write!(out, "{VAULT_HELP}");
            return Ok(0);
        }
        let path_value = |i: &mut usize| -> Result<PathBuf, String> {
            let raw = next_val(args, i, flag)?;
            if raw.trim().is_empty() || raw.starts_with("--") || raw.chars().any(char::is_control) {
                return Err(format!("Option {flag} requires a valid path value."));
            }
            let expanded = vault::expand_tilde(Path::new(raw))?;
            std::path::absolute(expanded).map_err(|e| e.to_string())
        };
        match (command.as_str(), flag) {
            ("init", "--vault") => init_config.vault = Some(path_value(&mut i)?),
            ("init", "--workspace-home") => init_config.workspace_home = Some(path_value(&mut i)?),
            ("init", "--private-vault") => init_config.private_vault = Some(path_value(&mut i)?),
            ("init", "--code-path") => init_config.code_path = Some(path_value(&mut i)?),
            ("init", "--new-project") => {
                init_config.new_project = Some(next_val(args, &mut i, flag)?.to_string())
            }
            ("init", "--new-private-project") => {
                init_config.new_private_project = Some(next_val(args, &mut i, flag)?.to_string())
            }
            ("init", "--force") => init_config.force = true,
            ("check", "--root") => check_config.root = path_value(&mut i)?,
            ("check", "--exclude") => check_config
                .excludes
                .push(next_val(args, &mut i, flag)?.to_string()),
            ("check", "--strict") => check_config.strict = true,
            ("check", "--check-orphans") => check_config.check_orphans = true,
            ("check", "--repo") => check_config.repo = Some(path_value(&mut i)?),
            ("check", "--allow-local-only") => check_config.allow_local_only = true,
            ("check", "--verify-approvals") => check_config.verify_approvals = true,
            ("check", "--pubkey") => check_config.pubkey = Some(path_value(&mut i)?),
            _ => return Err(format!("Unknown option for vault {command}: '{flag}'")),
        }
        i += 1;
    }
    if command == "init" {
        vault::init(&init_config)?;
        let _ = writeln!(out, "Vault initialization complete.");
        Ok(0)
    } else {
        vault::check(&check_config)
    }
}
