use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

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

enum HotkeyCmd {
    Register(usize),
}

pub struct HotkeyController {
    cmd_tx: Sender<HotkeyCmd>,
    actions: Arc<Mutex<HashMap<u32, HotkeyAction>>>,
}

impl HotkeyController {
    pub fn new(initial_count: usize) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<HotkeyCmd>();
        let actions = Arc::new(Mutex::new(HashMap::new()));
        let actions_thread = Arc::clone(&actions);

        // Dedicated OS thread with its own Win32 message pump so global hotkeys work
        // immediately on Windows boot (--hidden) even before the egui window is ever shown.
        thread::spawn(move || {
            let mgr = GlobalHotKeyManager::new().ok();
            let mut registered: Vec<HotKey> = Vec::new();

            let apply_registration = |mgr: &Option<GlobalHotKeyManager>,
                                      registered: &mut Vec<HotKey>,
                                      actions: &Arc<Mutex<HashMap<u32, HotkeyAction>>>,
                                      profile_count: usize| {
                let Some(ref m) = mgr else {
                    return;
                };
                let mut map = actions.lock().unwrap();
                if !registered.is_empty() {
                    let _ = m.unregister_all(registered);
                    registered.clear();
                    map.clear();
                }

                let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
                let count = profile_count.min(9);

                for idx in 0..count {
                    let hk = HotKey::new(mods, DIGIT_CODES[idx]);
                    if m.register(hk).is_ok() {
                        map.insert(hk.id(), HotkeyAction::ProfileIndex(idx));
                        registered.push(hk);
                    }
                }

                let hk_next = HotKey::new(mods, Code::KeyN);
                if m.register(hk_next).is_ok() {
                    map.insert(hk_next.id(), HotkeyAction::NextProfile);
                    registered.push(hk_next);
                }

                let hk_prev = HotKey::new(mods, Code::KeyP);
                if m.register(hk_prev).is_ok() {
                    map.insert(hk_prev.id(), HotkeyAction::PrevProfile);
                    registered.push(hk_prev);
                }
            };

            apply_registration(&mgr, &mut registered, &actions_thread, initial_count);

            loop {
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        HotkeyCmd::Register(count) => {
                            apply_registration(&mgr, &mut registered, &actions_thread, count);
                        }
                    }
                }

                // Pump Win32 thread messages so WM_HOTKEY events are always dispatched
                #[cfg(target_os = "windows")]
                unsafe {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{
                        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
                    };
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                thread::sleep(Duration::from_millis(20));
            }
        });

        Self { cmd_tx, actions }
    }

    pub fn actions_handle(&self) -> Arc<Mutex<HashMap<u32, HotkeyAction>>> {
        Arc::clone(&self.actions)
    }

    pub fn register_for_count(&mut self, profile_count: usize) {
        let _ = self.cmd_tx.send(HotkeyCmd::Register(profile_count));
    }
}
