use crate::AppState;
use std::sync::atomic::Ordering;
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_opener::OpenerExt;

pub const TRAY_ID: &str = "mad68-tray";

pub fn init_tray(app: &AppHandle) -> tauri::Result<()> {
    let icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))
        .or_else(|_| Image::from_bytes(include_bytes!("../icons/32x32.png")))?;

    let menu = build_tray_menu(app)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("MAD68 Driver (Rust Hybrid)")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            handle_tray_menu_event(app, event.id.as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
            | TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                crate::open_or_focus_driver_window(app);
            }
        })
        .build(app)?;

    Ok(())
}

pub fn update_tray_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<AppState>();
    let profiles = state.profiles.get_profiles();
    let current = state
        .profiles
        .get_current_profile()
        .unwrap_or_else(|| "Nenhum".to_string());
    let window_open = app.get_webview_window("main").is_some();

    let menu = Menu::new(app)?;

    let header = MenuItem::with_id(
        app,
        "header",
        if window_open {
            "MAD68 Driver (UI Aberta)"
        } else {
            "MAD68 Driver (Modo Leve ⚡)"
        },
        false,
        None::<&str>,
    )?;
    menu.append(&header)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let current_item = MenuItem::with_id(
        app,
        "current_profile",
        format!("Perfil Atual: {current}"),
        false,
        None::<&str>,
    )?;
    menu.append(&current_item)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    for (idx, prof) in profiles.iter().enumerate() {
        let is_active = prof.name.eq_ignore_ascii_case(&current);
        let shortcut_hint = if idx < 9 {
            format!("  (Ctrl+Alt+{})", idx + 1)
        } else {
            String::new()
        };
        let hid_badge = if prof.cached_hid { " ⚡" } else { "" };
        let label = format!("{}{}{}", prof.name, hid_badge, shortcut_hint);
        let item_id = format!("profile:{}", prof.name);

        let item = CheckMenuItem::with_id(app, item_id, label, true, is_active, None::<&str>)?;
        menu.append(&item)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let open_item = MenuItem::with_id(app, "open_driver", "Abrir Driver", true, None::<&str>)?;
    menu.append(&open_item)?;

    let folder_item = MenuItem::with_id(
        app,
        "open_profiles_dir",
        "Abrir Pasta de Perfis",
        true,
        None::<&str>,
    )?;
    menu.append(&folder_item)?;

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart_item = CheckMenuItem::with_id(
        app,
        "toggle_autostart",
        "Iniciar com o Windows",
        true,
        autostart_enabled,
        None::<&str>,
    )?;
    menu.append(&autostart_item)?;

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let quit_item = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    menu.append(&quit_item)?;

    Ok(menu)
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    if let Some(profile_name) = id.strip_prefix("profile:") {
        crate::activate_profile(app, profile_name.to_string());
        return;
    }

    match id {
        "open_driver" => {
            crate::open_or_focus_driver_window(app);
        }
        "open_profiles_dir" => {
            let state = app.state::<AppState>();
            let dir = state.profiles.profiles_dir();
            let _ = app.opener().open_path(dir.to_string_lossy().to_string(), None::<&str>);
        }
        "toggle_autostart" => {
            let autostart = app.autolaunch();
            let enabled = autostart.is_enabled().unwrap_or(false);
            if enabled {
                let _ = autostart.disable();
            } else {
                let _ = autostart.enable();
            }
            update_tray_menu(app);
        }
        "quit" => {
            let state = app.state::<AppState>();
            state.is_quitting.store(true, Ordering::SeqCst);
            state.hid.close_all();
            app.exit(0);
        }
        _ => {}
    }
}
