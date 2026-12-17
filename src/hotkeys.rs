use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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

#[derive(Debug, Clone, Copy)]
pub enum HotkeyAction {
    ProfileIndex(usize),
    NextProfile,
    PrevProfile,
}

pub struct HotkeyController {
    manager: Option<GlobalHotKeyManager>,
    registered: Vec<HotKey>,
    actions: Arc<Mutex<HashMap<u32, HotkeyAction>>>,
}

impl HotkeyController {
    pub fn new() -> Self {
        Self {
            manager: GlobalHotKeyManager::new().ok(),
            registered: Vec::new(),
            actions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn actions_handle(&self) -> Arc<Mutex<HashMap<u32, HotkeyAction>>> {
        Arc::clone(&self.actions)
    }

    pub fn register_for_count(&mut self, profile_count: usize) {
        let Some(ref mgr) = self.manager else {
            return;
        };

        let mut map = self.actions.lock().unwrap();
        if !self.registered.is_empty() {
            let _ = mgr.unregister_all(&self.registered);
            self.registered.clear();
            map.clear();
        }

        let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
        let count = profile_count.min(9);

        for idx in 0..count {
            let hk = HotKey::new(mods, DIGIT_CODES[idx]);
            if mgr.register(hk).is_ok() {
                map.insert(hk.id(), HotkeyAction::ProfileIndex(idx));
                self.registered.push(hk);
            }
        }

        let hk_next = HotKey::new(mods, Code::KeyN);
        if mgr.register(hk_next).is_ok() {
            map.insert(hk_next.id(), HotkeyAction::NextProfile);
            self.registered.push(hk_next);
        }

        let hk_prev = HotKey::new(mods, Code::KeyP);
        if mgr.register(hk_prev).is_ok() {
            map.insert(hk_prev.id(), HotkeyAction::PrevProfile);
            self.registered.push(hk_prev);
        }
    }
}
