//! `wallenv` command line. No command ever prints a secret value.

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use wallenv_core::{Error, Project, Store, VarSource, VaultData, dotenv, guard, model, resolve, runner};

#[derive(Parser)]
#[command(name = "wallenv", version, about = "Local encrypted wallet for environment variables")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run a command with the secrets injected and masked in its output
    Run {
        /// Project to use (default: the project linked to the current folder)
        #[arg(short, long)]
        project: Option<String>,
        /// Command and its arguments, after `--`
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
    /// List variable names available here (never values)
    Ls {
        #[arg(short, long)]
        project: Option<String>,
    },
    /// List projects and their linked folders
    Projects,
    /// Show which project the current folder is linked to
    Which,
    /// Create a project for the current folder (or --path) and link it. The name defaults to
    /// the folder name
    Init {
        name: Option<String>,
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Create a project by name, optionally linking a folder
    New {
        name: String,
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Declare variables without a value; the user fills them in the wallenv app
    Need {
        #[arg(required = true)]
        names: Vec<String>,
        /// Target project (default: the project linked to this folder)
        #[arg(short, long)]
        project: Option<String>,
        /// Declare them as globals even inside a linked folder
        #[arg(long, conflicts_with = "project")]
        global: bool,
        /// What the value is or where to get it (shown to the user in the app)
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Make a project variable point to a global (e.g. OPENAI_API_KEY -> DEEPSEEK_API_KEY)
    Ref {
        /// Variable name inside the project
        name: String,
        /// Existing global it reads its value from (default: same name)
        global: Option<String>,
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Link the current folder (or --path) to a project, creating it if needed
    Link {
        project: String,
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Remove the link between the current folder (or --path) and its project
    Unlink {
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Add or replace a variable; the value is typed in a hidden prompt
    Add {
        name: String,
        /// Store it in this project instead of the globals
        #[arg(short, long)]
        project: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Delete a variable
    Rm {
        name: String,
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Import variables from an existing .env file
    Import {
        file: PathBuf,
        /// Target project (default: linked project, or globals if none)
        #[arg(short, long)]
        project: Option<String>,
        /// Import into the globals even inside a linked folder
        #[arg(long, conflicts_with = "project")]
        global: bool,
        /// Replace variables that already exist
        #[arg(long)]
        overwrite: bool,
        /// Delete the source file after a successful import
        #[arg(long)]
        delete: bool,
    },
    /// Write a real .env file (only for tools that need one; prefer `run`)
    Envfile {
        #[arg(short, long)]
        project: Option<String>,
        #[arg(long, default_value = ".env")]
        out: PathBuf,
    },
    /// Export an encrypted, password-protected backup
    Backup { file: PathBuf },
    /// Restore a backup, replacing the current vault
    Restore { file: PathBuf },
    /// Open the desktop app
    Open,
    /// Install the Claude Code integration (skill, guard hook, deny rules)
    SetupClaude,
    /// Claude Code PreToolUse hook entry point (reads hook JSON from stdin)
    #[command(hide = true)]
    Guard,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match exec(cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("wallenv: {e}");
            ExitCode::from(1)
        }
    }
}

fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Explicit `-p` wins; otherwise the project linked to the current folder, if any.
fn pick_project<'a>(data: &'a VaultData, name: Option<&str>) -> Result<Option<&'a Project>, Error> {
    match name {
        Some(n) => data.project(n).map(Some).ok_or_else(|| Error::Invalid(format!("no project named '{n}'"))),
        None => Ok(resolve::project_for_dir(data, &cwd())),
    }
}

fn exec(cmd: Cmd) -> Result<ExitCode, Error> {
    let store = Store::open_default();
    match cmd {
        Cmd::Run { project, command } => {
            let data = store.load()?;
            let project = pick_project(&data, project.as_deref())?;
            let env = resolve::build_env(&data, project)?;
            let missing: Vec<String> = resolve::pending(&data, project).into_iter().map(|(n, _)| n).collect();
            if !missing.is_empty() {
                eprintln!("wallenv: no value yet for {}. Add them in the wallenv app.", missing.join(", "));
            }
            drop(data);
            // Ctrl+C reaches the child directly (same console); we only wait for it to exit.
            let _ = ctrlc::set_handler(|| {});
            let code = runner::run(&command, &env)?;
            Ok(ExitCode::from(code.clamp(0, 255) as u8))
        }
        Cmd::Ls { project } => {
            let data = store.load()?;
            let project = pick_project(&data, project.as_deref())?;
            let env = resolve::build_env(&data, project)?;
            match project {
                Some(p) => println!("Project: {}", p.name),
                None => println!("Project: (none linked to this folder; globals only)"),
            }
            let missing = resolve::pending(&data, project);
            if env.is_empty() && missing.is_empty() {
                println!("No variables yet. Add them in the wallenv app or with `wallenv add NAME`.");
            }
            let width = env.iter().map(|e| e.name.len()).chain(missing.iter().map(|m| m.0.len())).max().unwrap_or(0);
            for e in &env {
                let note = note_for(&data, project, &e.name);
                println!("  {:width$}  {:<8} {}", e.name, e.origin, note);
            }
            if !missing.is_empty() {
                println!("Waiting for a value (the user fills these in the wallenv app):");
                for (name, origin) in &missing {
                    println!("  {:width$}  {:<8} {}", name, origin, note_for(&data, project, name));
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Need { names, project, global, note } => {
            if let Some(bad) = names.iter().find(|n| !model::valid_name(n)) {
                return Err(Error::Invalid(format!("'{bad}' is not a valid variable name")));
            }
            let data = store.load()?;
            let target = if global { None } else { pick_project(&data, project.as_deref())?.map(|p| p.name.clone()) };
            drop(data);
            let (added, skipped) = store.update(|d| Ok(d.add_pending(target.as_deref(), &names, &note)))?;
            let place = target.as_deref().unwrap_or("globals");
            println!("Declared {added} variable(s) in {place} without a value{}.", if skipped > 0 { format!(" ({skipped} already existed)") } else { String::new() });
            if added > 0 {
                println!("Ask the user to fill them in the wallenv app: {}", names.join(", "));
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Projects => {
            let data = store.load()?;
            if data.projects.is_empty() {
                println!("No projects yet.");
            }
            for p in &data.projects {
                println!("{}  ({} vars)", p.name, p.vars.len());
                for path in &p.paths {
                    println!("    {path}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Which => {
            let data = store.load()?;
            match resolve::project_for_dir(&data, &cwd()) {
                Some(p) => println!("{}", p.name),
                None => println!("(no project linked to {})", cwd().display()),
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Init { name, path } => {
            let dir = absolute(path.unwrap_or_else(cwd));
            if !dir.is_dir() {
                return Err(Error::Invalid(format!("{} is not a folder", dir.display())));
            }
            let shown = dir.display().to_string();
            let data = store.load()?;
            if let Some(existing) = resolve::project_for_dir(&data, &dir) {
                let same_folder = existing.paths.iter().any(|p| resolve::normalize(p) == resolve::normalize(&shown));
                if same_folder && name.as_deref().is_none_or(|n| n.eq_ignore_ascii_case(&existing.name)) {
                    println!("Already set up: {shown} -> {}", existing.name);
                    return Ok(ExitCode::SUCCESS);
                }
            }
            let name = match name {
                Some(n) => n,
                None => model::folder_name(&shown).ok_or_else(|| Error::Invalid("give the project a name".into()))?,
            };
            link_and_report(&store, &name, &shown)
        }
        Cmd::New { name, path } => {
            match path {
                Some(p) => {
                    let dir = absolute(p);
                    if !dir.is_dir() {
                        return Err(Error::Invalid(format!("{} is not a folder", dir.display())));
                    }
                    link_and_report(&store, &name, &dir.display().to_string())
                }
                None => {
                    let created = store.update(|d| Ok(d.ensure_project(&name)))?;
                    println!("{}", if created { format!("Created project '{name}'.") } else { format!("Project '{name}' already exists.") });
                    Ok(ExitCode::SUCCESS)
                }
            }
        }
        Cmd::Ref { name, global, project } => {
            if !model::valid_name(&name) {
                return Err(Error::Invalid(format!("'{name}' is not a valid variable name")));
            }
            let global = global.unwrap_or_else(|| name.clone());
            let data = store.load()?;
            let target = pick_project(&data, project.as_deref())?
                .map(|p| p.name.clone())
                .ok_or_else(|| Error::Invalid("no project linked to this folder; run `wallenv init` or pass -p".into()))?;
            if data.global(&global).is_none() {
                return Err(Error::Invalid(format!("there is no global named {global} (see `wallenv ls`)")));
            }
            drop(data);
            store.update(|d| Ok(d.set_project_var(&target, &name, VarSource::Ref { global: global.clone() })))?;
            println!("{target}: {name} -> {global}");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Link { project, path } => link_and_report(&store, &project, &absolute(path.unwrap_or_else(cwd)).display().to_string()),
        Cmd::Unlink { path } => {
            let norm = resolve::normalize(&absolute(path.unwrap_or_else(cwd)).to_string_lossy());
            let removed = store.update(|d| {
                let mut n = 0;
                for p in d.projects.iter_mut() {
                    let before = p.paths.len();
                    p.paths.retain(|x| resolve::normalize(x) != norm);
                    n += before - p.paths.len();
                }
                Ok(n)
            })?;
            println!("{}", if removed > 0 { "Unlinked." } else { "This folder was not linked." });
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Add { name, project, note } => {
            if !model::valid_name(&name) {
                return Err(Error::Invalid(format!("'{name}' is not a valid variable name")));
            }
            if !std::io::stdin().is_terminal() {
                return Err(Error::Invalid(
                    "`wallenv add` needs an interactive terminal. Add the value in the wallenv app.".into(),
                ));
            }
            let value = rpassword::prompt_password(format!("Value for {name} (hidden): "))?;
            if value.is_empty() {
                return Err(Error::Invalid("empty value, nothing saved".into()));
            }
            store.update(|d| {
                match &project {
                    Some(p) => {
                        d.set_project_var(p, &name, VarSource::Value { value: value.clone() });
                        if let Some(n) = &note {
                            let pr = d.project_mut(p).unwrap();
                            pr.vars.iter_mut().find(|v| v.name == name).unwrap().note = n.clone();
                        }
                    }
                    None => {
                        d.set_global(&name, value.clone());
                        if let Some(n) = &note {
                            d.globals.iter_mut().find(|s| s.name == name).unwrap().note = n.clone();
                        }
                    }
                }
                Ok(())
            })?;
            println!("Saved {name} in {}.", project.as_deref().unwrap_or("globals"));
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Rm { name, project } => {
            let removed = store.update(|d| {
                Ok(match &project {
                    Some(p) => {
                        let pr = d.project_mut(p).ok_or_else(|| Error::Invalid(format!("no project named '{p}'")))?;
                        let before = pr.vars.len();
                        pr.vars.retain(|v| v.name != name);
                        before != pr.vars.len()
                    }
                    None => {
                        let before = d.globals.len();
                        d.globals.retain(|s| s.name != name);
                        before != d.globals.len()
                    }
                })
            })?;
            println!("{}", if removed { format!("Deleted {name}.") } else { format!("{name} not found.") });
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Import { file, project, global, overwrite, delete } => {
            let text = std::fs::read_to_string(&file)?;
            let pairs = dotenv::parse(&text);
            let target = if global {
                None
            } else {
                match project {
                    Some(p) => Some(p),
                    None => resolve::project_for_dir(&store.load()?, &cwd()).map(|p| p.name.clone()),
                }
            };
            let (added, skipped) = store.update(|d| Ok(d.import(target.as_deref(), &pairs, overwrite)))?;
            println!(
                "Imported {added} variable(s) into {}{}.",
                target.as_deref().unwrap_or("globals"),
                if skipped > 0 { format!(", skipped {skipped} existing (use --overwrite)") } else { String::new() }
            );
            if delete {
                std::fs::remove_file(&file)?;
                println!("Deleted {}.", file.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Envfile { project, out } => {
            let data = store.load()?;
            let project = pick_project(&data, project.as_deref())?;
            let env = resolve::build_env(&data, project)?;
            let header = format!(
                "Generated by wallenv for {}. Do not commit. Regenerate with `wallenv envfile`.",
                project.map(|p| p.name.as_str()).unwrap_or("globals")
            );
            for note in dotenv::write_envfile(&out, &env, &header)? {
                println!("{note}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Backup { file } => {
            let pw = rpassword::prompt_password("Backup password: ")?;
            if pw.chars().count() < 8 {
                return Err(Error::Invalid("use at least 8 characters".into()));
            }
            if rpassword::prompt_password("Repeat password: ")? != pw {
                return Err(Error::Invalid("passwords do not match".into()));
            }
            store.export_backup(&file, &pw)?;
            println!("Backup written to {}. Keep the password somewhere safe.", file.display());
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Restore { file } => {
            let pw = rpassword::prompt_password("Backup password: ")?;
            let restored = Store::read_backup(&file, &pw)?;
            print!(
                "Replace the current vault with {} globals and {} projects from the backup? [y/N] ",
                restored.globals.len(),
                restored.projects.len()
            );
            std::io::stdout().flush()?;
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer)?;
            if !answer.trim().eq_ignore_ascii_case("y") {
                println!("Cancelled.");
                return Ok(ExitCode::SUCCESS);
            }
            store.update(|d| {
                *d = restored;
                Ok(())
            })?;
            println!("Vault restored.");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Open => {
            let exe = app_exe().ok_or_else(|| Error::Invalid("the wallenv app is not installed".into()))?;
            std::process::Command::new(exe).spawn()?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::SetupClaude => {
            let exe = std::env::current_exe()?;
            for line in wallenv_core::claude::install(&exe)? {
                println!("{line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Guard => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input)?;
            match guard::check_hook_input(&input) {
                Some(reason) => {
                    eprintln!("{reason}");
                    Ok(ExitCode::from(2))
                }
                None => Ok(ExitCode::SUCCESS),
            }
        }
    }
}

fn link_and_report(store: &Store, project: &str, path: &str) -> Result<ExitCode, Error> {
    let created = store.update(|d| Ok(d.link_folder(project, path)))?;
    if created {
        println!("Created project '{project}'.");
    }
    println!("Linked {path} -> {project}");
    Ok(ExitCode::SUCCESS)
}

fn note_for(data: &VaultData, project: Option<&Project>, name: &str) -> String {
    let project_note = project
        .and_then(|p| p.vars.iter().find(|v| v.name == name))
        .map(|v| match &v.source {
            VarSource::Ref { global } if v.note.is_empty() => format!("-> {global}"),
            _ => v.note.clone(),
        });
    let note = project_note.or_else(|| data.global(name).map(|s| s.note.clone())).unwrap_or_default();
    // Notes can span lines in the app; `ls` keeps one line per variable.
    note.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn absolute(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

/// The desktop app: next to this binary, or where the installer puts it.
fn app_exe() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("wallenv-app.exe");
    if beside.exists() {
        return Some(beside);
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("wallenv").join("wallenv-app.exe");
    local.exists().then_some(local)
}
