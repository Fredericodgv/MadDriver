use crate::AppState;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const DIGIT_CODES: [Code; 9] = [
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];

pub fn register_shortcuts(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let state = app.state::<AppState>();
    let profiles = state.profiles.get_profiles();
    let count = profiles.len().min(9);

    let mods = Some(Modifiers::CONTROL | Modifiers::ALT);

    // Ctrl+Alt+1 .. Ctrl+Alt+9
    for idx in 0..count {
        let shortcut = Shortcut::new(mods, DIGIT_CODES[idx]);
        let app_handle = app.clone();
        let _ = gs.on_shortcut(shortcut, move |_app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                switch_profile_by_index(&app_handle, idx);
            }
        });
    }

    // Ctrl+Alt+N (next profile)
    {
        let shortcut = Shortcut::new(mods, Code::KeyN);
        let app_handle = app.clone();
        let _ = gs.on_shortcut(shortcut, move |_app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                cycle_profile(&app_handle, true);
            }
        });
    }

    // Ctrl+Alt+P (previous profile)
    {
        let shortcut = Shortcut::new(mods, Code::KeyP);
        let app_handle = app.clone();
        let _ = gs.on_shortcut(shortcut, move |_app, _sc, event| {
            if event.state == ShortcutState::Pressed {
                cycle_profile(&app_handle, false);
            }
        });
    }
}

fn switch_profile_by_index(app: &AppHandle, idx: usize) {
    let state = app.state::<AppState>();
    let profiles = state.profiles.get_profiles();
    if let Some(target) = profiles.get(idx) {
        crate::activate_profile(app, target.name.clone());
    }
}

fn cycle_profile(app: &AppHandle, next: bool) {
    let state = app.state::<AppState>();
    let profiles = state.profiles.get_profiles();
    if profiles.is_empty() {
        return;
    }

    let current_idx = state.profiles.get_current_profile_index().unwrap_or(0);
    let len = profiles.len();
    let next_idx = if next {
        (current_idx + 1) % len
    } else {
        (current_idx + len - 1) % len
    };

    if let Some(target) = profiles.get(next_idx) {
        crate::activate_profile(app, target.name.clone());
    }
}
