//! AIOPM desktop app: holds the unlocked vault in memory, shows the vault
//! window, and answers the browser extension (through the native host).

mod browser_link;
mod commands;

use aiopm_core::{paths, Vault};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Windows starts AIOPM with this flag at login: stay hidden in the tray.
const MINIMIZED_FLAG: &str = "--minimized";

/// Turns "start with Windows" on the first time the installed app runs.
/// After that the user's choice in Settings is kept.
fn enable_autostart_first_time(app: &AppHandle) {
    let marker = paths::data_dir().join("autostart-configured");
    if cfg!(debug_assertions) || marker.exists() {
        return;
    }
    if app.autolaunch().enable().is_ok() {
        let _ = std::fs::write(marker, "1");
    }
}

/// Shared state. The vault is `None` while locked.
pub struct Shared {
    pub vault: Mutex<Option<Vault>>,
    pub last_activity: Mutex<Instant>,
}

impl Shared {
    pub fn touch(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }

    /// Forgets the key and the decrypted entries.
    pub fn lock(&self, app: &AppHandle) {
        let was_unlocked = self.vault.lock().unwrap().take().is_some();
        if was_unlocked {
            let _ = app.emit("vault-locked", ());
        }
    }
}

pub type SharedState = Arc<Shared>;

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Locks the vault after the chosen number of idle minutes.
fn start_auto_lock(app: AppHandle, shared: SharedState) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        let minutes = match shared.vault.lock().unwrap().as_ref() {
            Some(v) => v.data.settings.auto_lock_minutes,
            None => continue,
        };
        if minutes == 0 {
            continue;
        }
        let idle = shared.last_activity.lock().unwrap().elapsed();
        if idle >= Duration::from_secs(minutes as u64 * 60) {
            shared.lock(&app);
        }
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open AIOPM", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock vault", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit AIOPM", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &lock, &quit])?;
    let mut tray = TrayIconBuilder::with_id("aiopm-tray")
        .tooltip("AIOPM password manager")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "lock" => app.state::<SharedState>().lock(app),
            "quit" => {
                app.state::<SharedState>().lock(app);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shared: SharedState = Arc::new(Shared { vault: Mutex::new(None), last_activity: Mutex::new(Instant::now()) });

    tauri::Builder::default()
        // A second copy of the app just brings the first one to the front.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![MINIMIZED_FLAG])))
        .manage(shared.clone())
        .setup(move |app| {
            std::fs::create_dir_all(paths::data_dir())?;
            build_tray(app.handle())?;
            start_auto_lock(app.handle().clone(), shared.clone());
            browser_link::start(app.handle().clone(), shared.clone())?;
            enable_autostart_first_time(app.handle());
            // The window starts hidden (see tauri.conf.json). Show it unless
            // Windows launched us at login, in which case we wait in the tray.
            if !std::env::args().any(|a| a == MINIMIZED_FLAG) {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps AIOPM running in the tray, so the browser
            // extension can still reach it. Use the tray menu to quit.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_status,
            commands::create_vault,
            commands::unlock,
            commands::lock,
            commands::touch,
            commands::list_entries,
            commands::get_entry,
            commands::add_entry,
            commands::update_entry,
            commands::delete_entry,
            commands::import_csv,
            commands::generate_password,
            commands::set_auto_lock,
            commands::change_master,
            commands::list_never_sites,
            commands::remove_never_site,
            commands::list_trash,
            commands::restore_entry,
            commands::purge_entry,
            commands::get_autostart,
            commands::set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AIOPM");
}
