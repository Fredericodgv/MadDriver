mod hid_manager;
mod profile_manager;
mod shortcuts;
mod tray;

use hid_manager::{HidDeviceFilter, HidDeviceInfoDto, HidInputReportEvent, HidManager};
use profile_manager::{ProfileEntry, ProfileManager};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;

pub struct AppState {
    pub hid: HidManager,
    pub profiles: ProfileManager,
    pub is_quitting: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileChangedPayload {
    name: String,
}

// --- Tauri IPC Commands (WebHID Shim -> Rust hidapi) ---

#[tauri::command]
fn hid_get_devices(
    state: State<'_, AppState>,
    filters: Option<Vec<HidDeviceFilter>>,
) -> Result<Vec<HidDeviceInfoDto>, String> {
    state.hid.list_devices(filters)
}

#[tauri::command]
fn hid_request_device(
    state: State<'_, AppState>,
    filters: Vec<HidDeviceFilter>,
) -> Result<Vec<HidDeviceInfoDto>, String> {
    state.hid.request_device(filters)
}

#[tauri::command]
fn hid_open(
    state: State<'_, AppState>,
    device_id: String,
    on_report: tauri::ipc::Channel<HidInputReportEvent>,
) -> Result<(), String> {
    state.hid.open_device(device_id, on_report)
}

#[tauri::command]
fn hid_close(state: State<'_, AppState>, device_id: String) -> Result<(), String> {
    state.hid.close_device(&device_id)
}

#[tauri::command]
fn hid_send_report(
    state: State<'_, AppState>,
    device_id: String,
    report_id: u8,
    data_b64: String,
) -> Result<(), String> {
    state.hid.send_report(&device_id, report_id, &data_b64)
}

#[tauri::command]
fn hid_send_feature_report(
    state: State<'_, AppState>,
    device_id: String,
    report_id: u8,
    data_b64: String,
) -> Result<(), String> {
    state
        .hid
        .send_feature_report(&device_id, report_id, &data_b64)
}

#[tauri::command]
fn hid_receive_feature_report(
    state: State<'_, AppState>,
    device_id: String,
    report_id: u8,
) -> Result<String, String> {
    state.hid.receive_feature_report(&device_id, report_id)
}

#[tauri::command]
fn hid_start_recording(state: State<'_, AppState>, profile_name: String) {
    state.hid.start_recording(profile_name);
}

#[tauri::command]
fn hid_stop_recording(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    if let Some(seq) = state.hid.stop_recording() {
        let count = seq.packets.len();
        state.profiles.save_hid_cache(&seq)?;
        tray::update_tray_menu(&app);
        return Ok(count);
    }
    Ok(0)
}

// --- Tauri IPC Commands (Profiles & UI Sync) ---

#[tauri::command]
fn get_profiles(state: State<'_, AppState>) -> Vec<ProfileEntry> {
    state.profiles.get_profiles()
}

#[tauri::command]
fn get_current_profile(state: State<'_, AppState>) -> Option<String> {
    state.profiles.get_current_profile()
}

#[tauri::command]
fn switch_profile(app: AppHandle, profile_name: String) -> Result<(), String> {
    activate_profile(&app, profile_name);
    Ok(())
}

#[tauri::command]
fn get_profile_data(state: State<'_, AppState>, profile_name: String) -> Result<Vec<u8>, String> {
    state
        .profiles
        .get_profile_bytes(&profile_name)
        .ok_or_else(|| "Perfil não encontrado".to_string())
}

#[tauri::command]
fn sync_profiles_order(app: AppHandle, state: State<'_, AppState>, ordered_names: Vec<String>) {
    if state.profiles.set_custom_order(ordered_names, false) {
        shortcuts::register_shortcuts(&app);
        tray::update_tray_menu(&app);
    }
}

#[tauri::command]
fn save_profiles_order(app: AppHandle, state: State<'_, AppState>, ordered_names: Vec<String>) {
    if state.profiles.set_custom_order(ordered_names, true) {
        shortcuts::register_shortcuts(&app);
        tray::update_tray_menu(&app);
    }
}

#[tauri::command]
fn get_saved_profiles_order(state: State<'_, AppState>) -> Vec<String> {
    state.profiles.get_saved_order()
}

#[tauri::command]
fn report_active_profile(app: AppHandle, state: State<'_, AppState>, profile_name: String) {
    let changed = state
        .profiles
        .get_current_profile()
        .map(|cur| !cur.eq_ignore_ascii_case(&profile_name))
        .unwrap_or(true);
    if changed {
        state.profiles.set_current_profile(profile_name);
        tray::update_tray_menu(&app);
    }
}

#[tauri::command]
fn import_profile_file(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let file_path = app
        .dialog()
        .file()
        .set_title("Importar Perfil MAD68")
        .add_filter("MAD68 Config", &["mad-keyboard-config"])
        .blocking_pick_file()
        .ok_or_else(|| "Cancelado pelo usuário".to_string())?;

    let path = file_path
        .into_path()
        .map_err(|_| "Caminho inválido".to_string())?;
    let name = state.profiles.add_profile_file(&path)?;
    shortcuts::register_shortcuts(&app);
    tray::update_tray_menu(&app);
    Ok(name)
}

// --- Core Hybrid Profile Activation & Window Lifecycle ---

pub fn activate_profile(app: &AppHandle, profile_name: String) {
    let state = app.state::<AppState>();
    state.profiles.set_current_profile(profile_name.clone());

    // Case 1: WebView window is currently open -> switch via Vue sidebar (which also records HID cache!)
    if let Some(win) = app.get_webview_window("main") {
        state.hid.start_recording(profile_name.clone());
        let _ = win.emit(
            "profile-changed",
            ProfileChangedPayload {
                name: profile_name.clone(),
            },
        );
        notify_profile(app, &profile_name, None);
        tray::update_tray_menu(app);
        return;
    }

    // Case 2: Hybrid Low-RAM Mode (WebView destroyed) -> Replay cached HID packets directly in Rust!
    if let Some(seq) = state.profiles.load_hid_cache(&profile_name) {
        match state.hid.replay_sequence(&seq) {
            Ok(count) => {
                notify_profile(
                    app,
                    &profile_name,
                    Some(&format!("Perfil '{profile_name}' aplicado via HID ({count} pacotes)")),
                );
            }
            Err(err) => {
                notify_profile(
                    app,
                    &profile_name,
                    Some(&format!("Erro ao aplicar '{profile_name}': {err}")),
                );
            }
        }
        tray::update_tray_menu(app);
        return;
    }

    // Case 3: Not cached yet and window is closed -> open driver once so Vue applies & caches it!
    open_or_focus_driver_window(app);
    notify_profile(
        app,
        &profile_name,
        Some(&format!(
            "Abrindo driver para sincronizar e gravar cache HID de '{profile_name}'..."
        )),
    );
    tray::update_tray_menu(app);
}

fn notify_profile(app: &AppHandle, profile_name: &str, custom_body: Option<&str>) {
    let default_body = format!("Perfil alterado para: {profile_name}");
    let body = custom_body.unwrap_or(&default_body);
    let _ = app
        .notification()
        .builder()
        .title("MAD68 Driver")
        .body(body)
        .show();
}

pub fn open_or_focus_driver_window(app: &AppHandle) {
    open_driver_window_with_visibility(app, true);
}

pub fn open_driver_window_with_visibility(app: &AppHandle, visible: bool) {
    if let Some(win) = app.get_webview_window("main") {
        if visible {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
        return;
    }

    let init_script = include_str!("init_script.js");
    if let Ok(win) = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("MAD68 Driver")
        .inner_size(1280.0, 800.0)
        .min_inner_size(1024.0, 700.0)
        .visible(visible)
        .initialization_script(init_script)
        .build()
    {
        let app_handle = app.clone();
        win.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                let state = app_handle.state::<AppState>();
                state.hid.close_all();
                tray::update_tray_menu(&app_handle);
            }
        });
        tray::update_tray_menu(app);
    }
}

fn resolve_profiles_dir(app: &AppHandle) -> PathBuf {
    // 1. Check `profiles/` next to the executable (portable mode)
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let portable = exe_dir.join("profiles");
            if portable.exists() {
                return portable;
            }
        }
    }

    // 2. Check workspace `profiles/` during local development
    if let Ok(cwd) = std::env::current_dir() {
        let cwd_profiles = cwd.join("profiles");
        if cwd_profiles.exists() {
            return cwd_profiles;
        }
        if let Some(parent) = cwd.parent() {
            let parent_profiles = parent.join("profiles");
            if parent_profiles.exists() {
                return parent_profiles;
            }
        }
    }

    // 3. Fallback to AppData directory
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("profiles")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let start_hidden = std::env::args().any(|a| a == "--hidden");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_or_focus_driver_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            hid_get_devices,
            hid_request_device,
            hid_open,
            hid_close,
            hid_send_report,
            hid_send_feature_report,
            hid_receive_feature_report,
            hid_start_recording,
            hid_stop_recording,
            get_profiles,
            get_current_profile,
            switch_profile,
            get_profile_data,
            sync_profiles_order,
            save_profiles_order,
            get_saved_profiles_order,
            report_active_profile,
            import_profile_file,
        ])
        .setup(move |app| {
            let handle = app.handle();
            let app_data = handle
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let profiles_dir = resolve_profiles_dir(handle);
            let cache_dir = app_data.join("hid-cache");
            let order_file = app_data.join("profiles-order.json");

            let profile_manager = ProfileManager::new(profiles_dir, cache_dir, order_file);
            if let Some(first) = profile_manager.get_profiles().first() {
                profile_manager.set_current_profile(first.name.clone());
            }

            app.manage(AppState {
                hid: HidManager::new(),
                profiles: profile_manager,
                is_quitting: AtomicBool::new(false),
            });

            tray::init_tray(handle)?;
            shortcuts::register_shortcuts(handle);

            if !start_hidden {
                open_or_focus_driver_window(handle);
            } else {
                // If started hidden with Windows and no HID cache exists yet,
                // start WebView hidden so it auto-connects to the keyboard immediately
                let any_cached = handle
                    .state::<AppState>()
                    .profiles
                    .get_profiles()
                    .iter()
                    .any(|p| p.cached_hid);
                if !any_cached {
                    open_driver_window_with_visibility(handle, false);
                }
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Falha ao inicializar MAD68 Driver");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<AppState>();
            if !state.is_quitting.load(Ordering::SeqCst) {
                // Keep Rust tray + global shortcuts alive after WebView window is destroyed!
                api.prevent_exit();
            }
        }
    });
}
