//! Functions the vault window calls with `invoke(...)`.

use crate::SharedState;
use aiopm_core::{
    generator::{self, GenOptions},
    import::{self, ImportReport},
    paths,
    vault::MIN_MASTER_LEN,
    Entry, EntryInput, Vault,
};
use serde::Serialize;
use tauri::{AppHandle, State};
use uuid::Uuid;

type Res<T> = Result<T, String>;

fn with_vault<T>(state: &SharedState, f: impl FnOnce(&mut Vault) -> Result<T, aiopm_core::VaultError>) -> Res<T> {
    state.touch();
    let mut guard = state.vault.lock().unwrap();
    let vault = guard.as_mut().ok_or("The vault is locked")?;
    f(vault).map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    has_vault: bool,
    unlocked: bool,
    auto_lock_minutes: u32,
    vault_path: String,
    min_master_len: usize,
}

#[tauri::command]
pub fn app_status(state: State<SharedState>) -> AppStatus {
    let guard = state.vault.lock().unwrap();
    AppStatus {
        has_vault: Vault::exists(&paths::vault_path()),
        unlocked: guard.is_some(),
        auto_lock_minutes: guard.as_ref().map(|v| v.data.settings.auto_lock_minutes).unwrap_or(15),
        vault_path: paths::vault_path().to_string_lossy().into_owned(),
        min_master_len: MIN_MASTER_LEN,
    }
}

// Key derivation is slow on purpose, so these run off the UI thread (async).
#[tauri::command]
pub async fn create_vault(state: State<'_, SharedState>, master: String) -> Res<()> {
    let vault = Vault::create(&paths::vault_path(), &master).map_err(|e| e.to_string())?;
    *state.vault.lock().unwrap() = Some(vault);
    state.touch();
    Ok(())
}

#[tauri::command]
pub async fn unlock(state: State<'_, SharedState>, master: String) -> Res<()> {
    let vault = Vault::unlock(&paths::vault_path(), &master).map_err(|e| e.to_string())?;
    *state.vault.lock().unwrap() = Some(vault);
    state.touch();
    Ok(())
}

#[tauri::command]
pub fn lock(app: AppHandle, state: State<SharedState>) {
    state.lock(&app);
}

/// Called by the window on user activity, to delay auto-lock.
#[tauri::command]
pub fn touch(state: State<SharedState>) {
    state.touch();
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySummary {
    id: Uuid,
    name: String,
    url: String,
    site: String,
    username: String,
    updated: i64,
    needs_review: bool,
}

#[tauri::command]
pub fn list_entries(state: State<SharedState>) -> Res<Vec<EntrySummary>> {
    with_vault(&state, |v| {
        let mut list: Vec<EntrySummary> = v
            .data
            .entries
            .iter()
            .map(|e| EntrySummary {
                id: e.id,
                name: e.name.clone(),
                url: e.url.clone(),
                site: e.site.clone(),
                username: e.username.clone(),
                updated: e.updated,
                needs_review: e.needs_review,
            })
            .collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.username.cmp(&b.username)));
        Ok(list)
    })
}

#[tauri::command]
pub fn get_entry(state: State<SharedState>, id: Uuid) -> Res<Entry> {
    with_vault(&state, |v| v.get(id).cloned().ok_or(aiopm_core::VaultError::NotFound))
}

#[tauri::command]
pub fn add_entry(state: State<SharedState>, input: EntryInput) -> Res<Entry> {
    with_vault(&state, |v| v.add(input))
}

#[tauri::command]
pub fn update_entry(state: State<SharedState>, id: Uuid, input: EntryInput) -> Res<Entry> {
    with_vault(&state, |v| v.update(id, input))
}

#[tauri::command]
pub fn delete_entry(state: State<SharedState>, id: Uuid) -> Res<()> {
    with_vault(&state, |v| v.delete(id))
}

#[tauri::command]
pub fn import_csv(state: State<SharedState>, text: String) -> Res<ImportReport> {
    with_vault(&state, |v| import::import_csv(v, &text))
}

#[tauri::command]
pub fn generate_password(options: Option<GenOptions>) -> String {
    generator::generate(&options.unwrap_or_default())
}

#[tauri::command]
pub fn set_auto_lock(state: State<SharedState>, minutes: u32) -> Res<()> {
    with_vault(&state, |v| v.set_auto_lock(minutes))
}

#[tauri::command]
pub async fn change_master(state: State<'_, SharedState>, current: String, new: String) -> Res<()> {
    with_vault(&state, |v| v.change_master(&current, &new))
}

#[tauri::command]
pub fn list_never_sites(state: State<SharedState>) -> Res<Vec<String>> {
    with_vault(&state, |v| Ok(v.data.never_save.clone()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashSummary {
    id: Uuid,
    name: String,
    username: String,
    site: String,
    deleted: i64,
    reason: String,
}

#[tauri::command]
pub fn list_trash(state: State<SharedState>) -> Res<Vec<TrashSummary>> {
    with_vault(&state, |v| {
        Ok(v.data
            .trash
            .iter()
            .map(|t| TrashSummary {
                id: t.entry.id,
                name: t.entry.name.clone(),
                username: t.entry.username.clone(),
                site: t.entry.site.clone(),
                deleted: t.deleted,
                reason: t.reason.clone(),
            })
            .collect())
    })
}

#[tauri::command]
pub fn restore_entry(state: State<SharedState>, id: Uuid) -> Res<Entry> {
    with_vault(&state, |v| v.restore(id))
}

#[tauri::command]
pub fn purge_entry(state: State<SharedState>, id: Uuid) -> Res<()> {
    with_vault(&state, |v| v.purge(id))
}

/// Is "start with Windows" on?
#[tauri::command]
pub fn get_autostart(app: AppHandle) -> Res<bool> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Res<()> {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    let result = if enabled { launcher.enable() } else { launcher.disable() };
    let _ = std::fs::write(paths::data_dir().join("autostart-configured"), "1");
    result.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_never_site(state: State<SharedState>, site: String) -> Res<()> {
    with_vault(&state, |v| {
        v.data.never_save.retain(|s| s != &site);
        v.save()
    })
}
