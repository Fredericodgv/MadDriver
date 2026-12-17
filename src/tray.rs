use crate::profiles::ProfileItem;
use auto_launch::AutoLaunch;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub fn build_auto_launch() -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    let exe_str = exe.to_string_lossy().to_string();
    Some(AutoLaunch::new("MAD68 Driver", &exe_str, &["--hidden"]))
}

pub fn is_autostart_enabled() -> bool {
    build_auto_launch()
        .and_then(|al| al.is_enabled().ok())
        .unwrap_or(false)
}

pub fn toggle_autostart() -> bool {
    if let Some(al) = build_auto_launch() {
        let enabled = al.is_enabled().unwrap_or(false);
        if enabled {
            let _ = al.disable();
            return false;
        } else {
            let _ = al.enable();
            return true;
        }
    }
    false
}

pub fn load_tray_icon() -> Option<Icon> {
    let img = image::load_from_memory(include_bytes!("../icons/tray-icon.png")).ok()?;
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    Icon::from_rgba(rgba.into_raw(), w, h).ok()
}

pub fn create_tray(profiles: &[ProfileItem], current: Option<&str>) -> Option<TrayIcon> {
    let icon = load_tray_icon()?;
    let menu = build_menu(profiles, current);
    TrayIconBuilder::new()
        .with_tooltip("MAD68 Driver (Rust Native)")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .build()
        .ok()
}

pub fn update_tray(tray: &TrayIcon, profiles: &[ProfileItem], current: Option<&str>) {
    let menu = build_menu(profiles, current);
    tray.set_menu(Some(Box::new(menu)));
}

fn build_menu(profiles: &[ProfileItem], current: Option<&str>) -> Menu {
    let menu = Menu::new();
    let cur_label = current.unwrap_or("Nenhum");

    let _ = menu.append(&MenuItem::with_id("hdr", "MAD68 Driver (Rust Native ⚡)", false, None));
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("cur", format!("Perfil Atual: {cur_label}"), false, None));
    let _ = menu.append(&PredefinedMenuItem::separator());

    for (idx, p) in profiles.iter().enumerate() {
        let active = current
            .map(|c| c.eq_ignore_ascii_case(&p.name))
            .unwrap_or(false);
        let marker = if active { "● " } else { "   " };
        let hint = if idx < 9 {
            format!("  (Ctrl+Alt+{})", idx + 1)
        } else {
            String::new()
        };
        let label = format!("{}{}{}", marker, p.name, hint);
        let item = MenuItem::with_id(format!("profile:{}", p.name), label, true, None);
        let _ = menu.append(&item);
    }

    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("open", "Abrir Driver", true, None));
    let _ = menu.append(&MenuItem::with_id("folder", "Abrir Pasta de Perfis", true, None));
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&CheckMenuItem::with_id(
        "autostart",
        "Iniciar com o Windows",
        true,
        is_autostart_enabled(),
        None,
    ));
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id("quit", "Sair", true, None));

    menu
}
