//! wallenv desktop app. The web UI never receives secret values in bulk: it gets names
//! and metadata, and asks for one value at a time (reveal/copy) after Windows Hello.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hello;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;
use wallenv_core::{Error, Store, VarSource, VaultData, claude, dotenv, model, resolve};

const CLIPBOARD_CLEAR_SECS: u64 = 30;

struct AppState {
    store: Store,
    unlocked: AtomicBool,
    clipboard_generation: AtomicU64,
}

type Res<T> = Result<T, String>;

fn err(e: Error) -> String {
    e.to_string()
}

impl AppState {
    fn guard(&self) -> Res<()> {
        if self.unlocked.load(Ordering::SeqCst) { Ok(()) } else { Err("The vault is locked.".into()) }
    }

    fn update<T>(&self, f: impl FnOnce(&mut VaultData) -> Result<T, Error>) -> Res<T> {
        self.guard()?;
        self.store.update(f).map_err(err)
    }

    fn load(&self) -> Res<VaultData> {
        self.guard()?;
        self.store.load().map_err(err)
    }
}

// ---------- views sent to the UI (no values) ----------

#[derive(Serialize)]
struct GlobalView {
    name: String,
    note: String,
    tags: Vec<String>,
    updated: u64,
    length: usize,
    used_by: Vec<String>,
}

#[derive(Serialize)]
struct VarView {
    name: String,
    kind: &'static str,
    global: Option<String>,
    note: String,
    updated: u64,
    length: usize,
    broken: bool,
}

#[derive(Serialize)]
struct ProjectView {
    name: String,
    note: String,
    paths: Vec<String>,
    vars: Vec<VarView>,
}

#[derive(Serialize)]
struct StateView {
    globals: Vec<GlobalView>,
    projects: Vec<ProjectView>,
    vault_dir: String,
    cli_path: Option<String>,
    claude_ready: bool,
}

fn view(data: &VaultData, store: &Store) -> StateView {
    let globals = data
        .globals
        .iter()
        .map(|s| GlobalView {
            name: s.name.clone(),
            note: s.note.clone(),
            tags: s.tags.clone(),
            updated: s.updated,
            length: s.value.chars().count(),
            used_by: data
                .projects
                .iter()
                .filter(|p| p.vars.iter().any(|v| matches!(&v.source, VarSource::Ref { global } if *global == s.name)))
                .map(|p| p.name.clone())
                .collect(),
        })
        .collect();
    let projects = data
        .projects
        .iter()
        .map(|p| ProjectView {
            name: p.name.clone(),
            note: p.note.clone(),
            paths: p.paths.clone(),
            vars: p
                .vars
                .iter()
                .map(|v| match &v.source {
                    VarSource::Value { value } => VarView {
                        name: v.name.clone(),
                        kind: "value",
                        global: None,
                        note: v.note.clone(),
                        updated: v.updated,
                        length: value.chars().count(),
                        broken: false,
                    },
                    VarSource::Ref { global } => VarView {
                        name: v.name.clone(),
                        kind: "ref",
                        global: Some(global.clone()),
                        note: v.note.clone(),
                        updated: v.updated,
                        length: data.global(global).map(|s| s.value.chars().count()).unwrap_or(0),
                        broken: data.global(global).is_none(),
                    },
                })
                .collect(),
        })
        .collect();
    StateView {
        globals,
        projects,
        vault_dir: store.dir().display().to_string(),
        cli_path: cli_path().map(|p| p.display().to_string()),
        claude_ready: claude_ready(),
    }
}

fn cli_path() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("wallenv.exe");
    if beside.exists() {
        return Some(beside);
    }
    which::which("wallenv").ok()
}

fn claude_ready() -> bool {
    let dir = claude::claude_dir();
    dir.join("skills").join("wallenv").join("SKILL.md").exists()
        && std::fs::read_to_string(dir.join("settings.json")).is_ok_and(|s| s.contains("wallenv") && s.contains(" guard"))
}

fn secret_value(data: &VaultData, project: Option<&str>, name: &str) -> Res<String> {
    match project {
        None => data.global(name).map(|s| s.value.clone()).ok_or_else(|| format!("{name} not found")),
        Some(p) => {
            let pr = data.project(p).ok_or_else(|| format!("project {p} not found"))?;
            let var = pr.vars.iter().find(|v| v.name == name).ok_or_else(|| format!("{name} not found"))?;
            match &var.source {
                VarSource::Value { value } => Ok(value.clone()),
                VarSource::Ref { global } => {
                    data.global(global).map(|s| s.value.clone()).ok_or_else(|| format!("global {global} is missing"))
                }
            }
        }
    }
}

fn check_name(name: &str) -> Res<()> {
    if model::valid_name(name) {
        Ok(())
    } else {
        Err(format!("\"{name}\" is not a valid name. Use letters, digits and _, not starting with a digit."))
    }
}

// ---------- unlock ----------

#[tauri::command]
async fn unlock(window: WebviewWindow, state: State<'_, AppState>) -> Res<hello::Outcome> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let outcome = tauri::async_runtime::spawn_blocking(move || hello::verify(hwnd, "Unlock your wallenv vault"))
        .await
        .map_err(|e| e.to_string())?;
    if matches!(outcome, hello::Outcome::Verified | hello::Outcome::Unavailable) {
        state.store.load().map_err(err)?;
        state.unlocked.store(true, Ordering::SeqCst);
    }
    let _ = window.set_focus();
    Ok(outcome)
}

#[tauri::command]
fn lock(state: State<'_, AppState>) {
    state.unlocked.store(false, Ordering::SeqCst);
}

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> Res<StateView> {
    Ok(view(&state.load()?, &state.store))
}

// ---------- values ----------

#[tauri::command]
fn reveal(state: State<'_, AppState>, project: Option<String>, name: String) -> Res<String> {
    secret_value(&state.load()?, project.as_deref(), &name)
}

#[tauri::command]
fn copy_value(app: AppHandle, state: State<'_, AppState>, project: Option<String>, name: String) -> Res<u64> {
    let value = secret_value(&state.load()?, project.as_deref(), &name)?;
    app.clipboard().write_text(value.clone()).map_err(|e| e.to_string())?;
    let generation = state.clipboard_generation.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(CLIPBOARD_CLEAR_SECS));
        let state = app.state::<AppState>();
        // Only clear if nothing newer was copied and the clipboard still holds our value.
        if state.clipboard_generation.load(Ordering::SeqCst) == generation
            && app.clipboard().read_text().is_ok_and(|t| t == value)
        {
            let _ = app.clipboard().write_text(String::new());
        }
    });
    Ok(CLIPBOARD_CLEAR_SECS)
}

// ---------- globals ----------

#[derive(Deserialize)]
struct GlobalInput {
    original: Option<String>,
    name: String,
    /// None keeps the current value when editing.
    value: Option<String>,
    note: String,
    tags: Vec<String>,
}

#[tauri::command]
fn save_global(state: State<'_, AppState>, input: GlobalInput) -> Res<()> {
    let name = input.name.trim().to_string();
    check_name(&name)?;
    state.update(|d| {
        let original = input.original.as_deref().unwrap_or(&name).to_string();
        let renaming = original != name;
        if (renaming || input.original.is_none()) && d.global(&name).is_some() {
            return Err(Error::Invalid(format!("{name} already exists in globals")));
        }
        let value = match (&input.value, d.global(&original)) {
            (Some(v), _) if !v.is_empty() => v.clone(),
            (_, Some(existing)) => existing.value.clone(),
            _ => return Err(Error::Invalid("a value is required".into())),
        };
        d.globals.retain(|s| s.name != original);
        d.globals.push(wallenv_core::Secret {
            name: name.clone(),
            value,
            note: input.note.trim().to_string(),
            tags: input.tags.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect(),
            updated: model::now(),
        });
        d.globals.sort_by(|a, b| a.name.cmp(&b.name));
        if renaming {
            for p in d.projects.iter_mut() {
                for v in p.vars.iter_mut() {
                    if let VarSource::Ref { global } = &mut v.source {
                        if *global == original {
                            *global = name.clone();
                        }
                    }
                }
            }
        }
        Ok(())
    })
}

#[tauri::command]
fn delete_global(state: State<'_, AppState>, name: String) -> Res<()> {
    state.update(|d| {
        let users: Vec<String> = d
            .projects
            .iter()
            .filter(|p| p.vars.iter().any(|v| matches!(&v.source, VarSource::Ref { global } if *global == name)))
            .map(|p| p.name.clone())
            .collect();
        if !users.is_empty() {
            return Err(Error::Invalid(format!("{name} is used by: {}. Remove those references first.", users.join(", "))));
        }
        d.globals.retain(|s| s.name != name);
        Ok(())
    })
}

// ---------- projects ----------

/// Creates or edits a project. A new project can be given a name, a folder, or both; with
/// only a folder, the folder's name becomes the project name. Returns the final name.
#[tauri::command]
fn save_project(
    state: State<'_, AppState>,
    original: Option<String>,
    name: String,
    note: String,
    path: Option<String>,
) -> Res<String> {
    let path = path.map(|p| p.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty());
    if let Some(p) = &path {
        if !std::path::Path::new(p).is_dir() {
            return Err(format!("{p} is not a folder."));
        }
    }
    let mut name = name.trim().to_string();
    if name.is_empty() {
        name = path.as_deref().and_then(model::folder_name).ok_or("Give the project a name or choose a folder.")?;
    }
    let result = name.clone();
    state.update(|d| {
        let Some(orig) = original else {
            if d.project(&name).is_some() {
                return Err(Error::Invalid(format!("a project named {name} already exists")));
            }
            d.ensure_project(&name);
            d.project_mut(&name).unwrap().note = note.trim().to_string();
            if let Some(p) = &path {
                d.link_folder(&name, p);
            }
            return Ok(());
        };
        if !orig.eq_ignore_ascii_case(&name) && d.project(&name).is_some() {
            return Err(Error::Invalid(format!("a project named {name} already exists")));
        }
        let p = d.project_mut(&orig).ok_or_else(|| Error::Invalid(format!("project {orig} not found")))?;
        p.name = name;
        p.note = note.trim().to_string();
        d.projects.sort_by_key(|p| p.name.to_lowercase());
        Ok(())
    })?;
    Ok(result)
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Res<Option<String>> {
    let picked = app.dialog().file().set_title("Choose the project folder").blocking_pick_folder();
    match picked {
        Some(p) => Ok(Some(p.into_path().map_err(|e| e.to_string())?.display().to_string())),
        None => Ok(None),
    }
}

#[tauri::command]
fn delete_project(state: State<'_, AppState>, name: String) -> Res<()> {
    state.update(|d| {
        d.projects.retain(|p| !p.name.eq_ignore_ascii_case(&name));
        Ok(())
    })
}

#[derive(Deserialize)]
struct VarInput {
    project: String,
    original: Option<String>,
    name: String,
    /// "value" or "ref"
    kind: String,
    value: Option<String>,
    global: Option<String>,
    note: String,
}

#[tauri::command]
fn save_var(state: State<'_, AppState>, input: VarInput) -> Res<()> {
    let name = input.name.trim().to_string();
    check_name(&name)?;
    state.update(|d| {
        let original = input.original.clone().unwrap_or_else(|| name.clone());
        let project = d.project(&input.project).ok_or_else(|| Error::Invalid(format!("project {} not found", input.project)))?;
        if (original != name || input.original.is_none()) && project.vars.iter().any(|v| v.name == name) {
            return Err(Error::Invalid(format!("{name} already exists in {}", project.name)));
        }
        let existing = project.vars.iter().find(|v| v.name == original).map(|v| v.source.clone());
        let source = match input.kind.as_str() {
            "ref" => {
                let global = input.global.clone().unwrap_or_default();
                if d.global(&global).is_none() {
                    return Err(Error::Invalid("choose an existing global".into()));
                }
                VarSource::Ref { global }
            }
            _ => match (&input.value, existing) {
                (Some(v), _) if !v.is_empty() => VarSource::Value { value: v.clone() },
                (_, Some(VarSource::Value { value })) => VarSource::Value { value },
                _ => return Err(Error::Invalid("a value is required".into())),
            },
        };
        let p = d.project_mut(&input.project).unwrap();
        p.vars.retain(|v| v.name != original);
        p.vars.push(wallenv_core::ProjectVar { name, source, note: input.note.trim().to_string(), updated: model::now() });
        p.vars.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(())
    })
}

#[tauri::command]
fn delete_var(state: State<'_, AppState>, project: String, name: String) -> Res<()> {
    state.update(|d| {
        if let Some(p) = d.project_mut(&project) {
            p.vars.retain(|v| v.name != name);
        }
        Ok(())
    })
}

#[tauri::command]
async fn link_folder(app: AppHandle, state: State<'_, AppState>, project: String) -> Res<Option<String>> {
    state.guard()?;
    let Some(picked) = app.dialog().file().set_title("Link a folder to this project").blocking_pick_folder() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?.display().to_string();
    state.update(|d| {
        if d.project(&project).is_none() {
            return Err(Error::Invalid("project not found".into()));
        }
        d.link_folder(&project, &path);
        Ok(())
    })?;
    Ok(Some(path))
}

#[tauri::command]
fn unlink_folder(state: State<'_, AppState>, project: String, path: String) -> Res<()> {
    state.update(|d| {
        if let Some(p) = d.project_mut(&project) {
            p.paths.retain(|x| x != &path);
        }
        Ok(())
    })
}

// ---------- import / export ----------

#[derive(Serialize)]
struct ImportResult {
    added: usize,
    skipped: usize,
}

#[tauri::command]
fn import_text(state: State<'_, AppState>, project: Option<String>, text: String, overwrite: bool) -> Res<ImportResult> {
    let pairs = dotenv::parse(&text);
    if pairs.is_empty() {
        return Err("No KEY=value lines found.".into());
    }
    let (added, skipped) = state.update(|d| Ok(d.import(project.as_deref(), &pairs, overwrite)))?;
    Ok(ImportResult { added, skipped })
}

#[tauri::command]
async fn import_file(app: AppHandle, state: State<'_, AppState>, project: Option<String>, overwrite: bool) -> Res<Option<ImportResult>> {
    state.guard()?;
    let Some(picked) = app.dialog().file().set_title("Import a .env file").blocking_pick_file() else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    import_text(state, project, text, overwrite).map(Some)
}

#[tauri::command]
async fn write_envfile(app: AppHandle, state: State<'_, AppState>, project: String) -> Res<Option<Vec<String>>> {
    let data = state.load()?;
    let p = data.project(&project).ok_or("project not found")?;
    let env = resolve::build_env(&data, Some(p)).map_err(err)?;
    let mut dialog = app.dialog().file().set_title("Save .env file").set_file_name(".env");
    if let Some(dir) = p.paths.first() {
        dialog = dialog.set_directory(dir);
    }
    let Some(picked) = dialog.blocking_save_file() else { return Ok(None) };
    let out = picked.into_path().map_err(|e| e.to_string())?;
    let header = format!("Generated by wallenv for {}. Do not commit. Regenerate with `wallenv envfile`.", p.name);
    dotenv::write_envfile(&out, &env, &header).map(Some).map_err(err)
}

#[tauri::command]
async fn export_backup(app: AppHandle, state: State<'_, AppState>, password: String) -> Res<Option<String>> {
    state.guard()?;
    if password.chars().count() < 8 {
        return Err("Use at least 8 characters.".into());
    }
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Save backup")
        .set_file_name("wallenv.wallenvbak")
        .add_filter("wallenv backup", &["wallenvbak"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    state.store.export_backup(&path, &password).map_err(err)?;
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
async fn import_backup(app: AppHandle, state: State<'_, AppState>, password: String) -> Res<Option<ImportResult>> {
    state.guard()?;
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Restore backup")
        .add_filter("wallenv backup", &["wallenvbak"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let restored = Store::read_backup(&path, &password).map_err(err)?;
    let counts = ImportResult { added: restored.globals.len(), skipped: restored.projects.len() };
    state.update(|d| {
        *d = restored;
        Ok(())
    })?;
    Ok(Some(counts))
}

#[tauri::command]
fn setup_claude(state: State<'_, AppState>) -> Res<Vec<String>> {
    state.guard()?;
    let exe = cli_path().ok_or("Install the wallenv command line first (see README).")?;
    claude::install(&exe).map_err(err)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AppState {
            store: Store::open_default(),
            unlocked: AtomicBool::new(false),
            clipboard_generation: AtomicU64::new(0),
        })
        .setup(|app| {
            // Tell the UI when the CLI or Claude changes the vault, so it updates without a restart.
            let handle = app.handle().clone();
            let vault = app.state::<AppState>().store.dir().join("vault.bin");
            std::thread::spawn(move || {
                let stamp = || std::fs::metadata(&vault).and_then(|m| m.modified()).ok();
                let mut last = stamp();
                loop {
                    std::thread::sleep(Duration::from_millis(700));
                    let now = stamp();
                    if now != last {
                        last = now;
                        let _ = handle.emit("vault-changed", ());
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            unlock,
            lock,
            get_state,
            reveal,
            copy_value,
            save_global,
            delete_global,
            save_project,
            delete_project,
            save_var,
            delete_var,
            link_folder,
            pick_folder,
            unlink_folder,
            import_text,
            import_file,
            write_envfile,
            export_backup,
            import_backup,
            setup_claude,
        ])
        .run(tauri::generate_context!())
        .expect("error while running wallenv");
}
