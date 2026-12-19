use crate::hotkeys::{HotkeyAction, HotkeyController};
use crate::mad68::{
    CalibrationKeyStatus, KeyAction, KeyboardSnapshot, Mad68Device, SocdPair, COLS, KEYMAP_LAYERS,
    SOCD_SLOTS, TOTAL_KEYS,
};
use crate::profiles::ProfileStore;
use crate::tray;
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Vec2};
use global_hotkey::{GlobalHotKeyEvent, HotKeyState};
use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, Sender},
    Arc, Mutex,
};
use std::thread;
use tray_icon::menu::MenuEvent;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Performance,
    Keymap,
    Socd,
    Calibration,
    Lighting,
    Settings,
}

const KEY_CHOICES: &[(&str, KeyAction)] = &[
    // Especiais / mais usados
    ("ESC", KeyAction { key_class: 0, key_id: 41 }),
    ("` ~", KeyAction { key_class: 0, key_id: 53 }),
    ("OFF", KeyAction { key_class: 0, key_id: 0 }),
    ("TRNS", KeyAction { key_class: 0, key_id: 1 }),
    // Números & símbolos
    ("1", KeyAction { key_class: 0, key_id: 30 }),
    ("2", KeyAction { key_class: 0, key_id: 31 }),
    ("3", KeyAction { key_class: 0, key_id: 32 }),
    ("4", KeyAction { key_class: 0, key_id: 33 }),
    ("5", KeyAction { key_class: 0, key_id: 34 }),
    ("6", KeyAction { key_class: 0, key_id: 35 }),
    ("7", KeyAction { key_class: 0, key_id: 36 }),
    ("8", KeyAction { key_class: 0, key_id: 37 }),
    ("9", KeyAction { key_class: 0, key_id: 38 }),
    ("0", KeyAction { key_class: 0, key_id: 39 }),
    ("-", KeyAction { key_class: 0, key_id: 45 }),
    ("=", KeyAction { key_class: 0, key_id: 46 }),
    ("BKSP", KeyAction { key_class: 0, key_id: 42 }),
    // Letras
    ("Q", KeyAction { key_class: 0, key_id: 20 }),
    ("W", KeyAction { key_class: 0, key_id: 26 }),
    ("E", KeyAction { key_class: 0, key_id: 8 }),
    ("R", KeyAction { key_class: 0, key_id: 21 }),
    ("T", KeyAction { key_class: 0, key_id: 23 }),
    ("Y", KeyAction { key_class: 0, key_id: 28 }),
    ("U", KeyAction { key_class: 0, key_id: 24 }),
    ("I", KeyAction { key_class: 0, key_id: 12 }),
    ("O", KeyAction { key_class: 0, key_id: 18 }),
    ("P", KeyAction { key_class: 0, key_id: 19 }),
    ("[", KeyAction { key_class: 0, key_id: 47 }),
    ("]", KeyAction { key_class: 0, key_id: 48 }),
    ("\\", KeyAction { key_class: 0, key_id: 49 }),
    ("A", KeyAction { key_class: 0, key_id: 4 }),
    ("S", KeyAction { key_class: 0, key_id: 22 }),
    ("D", KeyAction { key_class: 0, key_id: 7 }),
    ("F", KeyAction { key_class: 0, key_id: 9 }),
    ("G", KeyAction { key_class: 0, key_id: 10 }),
    ("H", KeyAction { key_class: 0, key_id: 11 }),
    ("J", KeyAction { key_class: 0, key_id: 13 }),
    ("K", KeyAction { key_class: 0, key_id: 14 }),
    ("L", KeyAction { key_class: 0, key_id: 15 }),
    (";", KeyAction { key_class: 0, key_id: 51 }),
    ("'", KeyAction { key_class: 0, key_id: 52 }),
    ("Z", KeyAction { key_class: 0, key_id: 29 }),
    ("X", KeyAction { key_class: 0, key_id: 27 }),
    ("C", KeyAction { key_class: 0, key_id: 6 }),
    ("V", KeyAction { key_class: 0, key_id: 25 }),
    ("B", KeyAction { key_class: 0, key_id: 5 }),
    ("N", KeyAction { key_class: 0, key_id: 17 }),
    ("M", KeyAction { key_class: 0, key_id: 16 }),
    (",", KeyAction { key_class: 0, key_id: 54 }),
    (".", KeyAction { key_class: 0, key_id: 55 }),
    ("/", KeyAction { key_class: 0, key_id: 56 }),
    // Principais & Navegação
    ("TAB", KeyAction { key_class: 0, key_id: 43 }),
    ("CAPS", KeyAction { key_class: 0, key_id: 57 }),
    ("ENTER", KeyAction { key_class: 0, key_id: 40 }),
    ("SPACE", KeyAction { key_class: 0, key_id: 44 }),
    ("INS", KeyAction { key_class: 0, key_id: 73 }),
    ("HOME", KeyAction { key_class: 0, key_id: 74 }),
    ("PGUP", KeyAction { key_class: 0, key_id: 75 }),
    ("DEL", KeyAction { key_class: 0, key_id: 76 }),
    ("END", KeyAction { key_class: 0, key_id: 77 }),
    ("PGDN", KeyAction { key_class: 0, key_id: 78 }),
    ("UP", KeyAction { key_class: 0, key_id: 82 }),
    ("DN", KeyAction { key_class: 0, key_id: 81 }),
    ("LT", KeyAction { key_class: 0, key_id: 80 }),
    ("RT", KeyAction { key_class: 0, key_id: 79 }),
    ("PRTSC", KeyAction { key_class: 0, key_id: 70 }),
    // Função F1..F12
    ("F1", KeyAction { key_class: 0, key_id: 58 }),
    ("F2", KeyAction { key_class: 0, key_id: 59 }),
    ("F3", KeyAction { key_class: 0, key_id: 60 }),
    ("F4", KeyAction { key_class: 0, key_id: 61 }),
    ("F5", KeyAction { key_class: 0, key_id: 62 }),
    ("F6", KeyAction { key_class: 0, key_id: 63 }),
    ("F7", KeyAction { key_class: 0, key_id: 64 }),
    ("F8", KeyAction { key_class: 0, key_id: 65 }),
    ("F9", KeyAction { key_class: 0, key_id: 66 }),
    ("F10", KeyAction { key_class: 0, key_id: 67 }),
    ("F11", KeyAction { key_class: 0, key_id: 68 }),
    ("F12", KeyAction { key_class: 0, key_id: 69 }),
    // Modificadores
    ("LCTRL", KeyAction { key_class: 0, key_id: 224 }),
    ("LSHFT", KeyAction { key_class: 0, key_id: 225 }),
    ("LALT", KeyAction { key_class: 0, key_id: 226 }),
    ("LWIN", KeyAction { key_class: 0, key_id: 227 }),
    ("RCTRL", KeyAction { key_class: 0, key_id: 228 }),
    ("RSHFT", KeyAction { key_class: 0, key_id: 229 }),
    ("RALT", KeyAction { key_class: 0, key_id: 230 }),
    ("RWIN", KeyAction { key_class: 0, key_id: 231 }),
    // FN Layer Switch (MAD68)
    ("FN", KeyAction { key_class: 82, key_id: 1 }),
];

fn key_action_label(action: KeyAction) -> String {
    if action.key_class == 0 {
        for &(label, a) in KEY_CHOICES {
            if a == action {
                return label.to_string();
            }
        }
        return format!("K{}", action.key_id);
    }
    if action.key_class == 82 {
        return "FN".to_string();
    }
    if action.key_class == 120 {
        return format!("RGB{}", action.key_id);
    }
    format!("{}:{}", action.key_class, action.key_id)
}

const SOCD_MODES: &[(u8, &str)] = &[
    (2, "Última Tecla (Snap Tap / Last Input)"),
    (1, "Rappy Snappy (Mais Profunda Vence)"),
    (3, "Prioridade Tecla 1"),
    (4, "Prioridade Tecla 2"),
    (5, "Neutro (Ambas Cancelam)"),
];

fn key_label_for(row: u8, col: u8) -> &'static str {
    for r in MAD68_LAYOUT {
        for cap in *r {
            if cap.row == row as usize && cap.col == col as usize {
                return cap.label;
            }
        }
    }
    "?"
}

fn socd_mode_name(mode: u8) -> &'static str {
    SOCD_MODES
        .iter()
        .find(|(m, _)| *m == mode)
        .map(|(_, n)| *n)
        .unwrap_or("Desativado")
}

enum WorkerMsg {
    SnapshotLoaded(Result<KeyboardSnapshot, String>),
    ProfileAppliedInBg(String, crate::profiles::MadProfileData, String, bool),
    CalibrationTick(Vec<CalibrationKeyStatus>),
    StatusUpdate(String, bool),
}

struct KeyCap {
    label: &'static str,
    row: usize,
    col: usize,
    width_u: f32,
}

const MAD68_LAYOUT: &[&[KeyCap]] = &[
    &[
        KeyCap { label: "ESC", row: 0, col: 0, width_u: 1.0 },
        KeyCap { label: "1", row: 0, col: 1, width_u: 1.0 },
        KeyCap { label: "2", row: 0, col: 2, width_u: 1.0 },
        KeyCap { label: "3", row: 0, col: 3, width_u: 1.0 },
        KeyCap { label: "4", row: 0, col: 4, width_u: 1.0 },
        KeyCap { label: "5", row: 0, col: 5, width_u: 1.0 },
        KeyCap { label: "6", row: 0, col: 6, width_u: 1.0 },
        KeyCap { label: "7", row: 0, col: 7, width_u: 1.0 },
        KeyCap { label: "8", row: 0, col: 8, width_u: 1.0 },
        KeyCap { label: "9", row: 0, col: 9, width_u: 1.0 },
        KeyCap { label: "0", row: 0, col: 10, width_u: 1.0 },
        KeyCap { label: "-", row: 0, col: 11, width_u: 1.0 },
        KeyCap { label: "=", row: 0, col: 12, width_u: 1.0 },
        KeyCap { label: "BKSP", row: 0, col: 13, width_u: 2.0 },
        KeyCap { label: "INS", row: 0, col: 14, width_u: 1.0 },
    ],
    &[
        KeyCap { label: "TAB", row: 1, col: 0, width_u: 1.5 },
        KeyCap { label: "Q", row: 1, col: 1, width_u: 1.0 },
        KeyCap { label: "W", row: 1, col: 2, width_u: 1.0 },
        KeyCap { label: "E", row: 1, col: 3, width_u: 1.0 },
        KeyCap { label: "R", row: 1, col: 4, width_u: 1.0 },
        KeyCap { label: "T", row: 1, col: 5, width_u: 1.0 },
        KeyCap { label: "Y", row: 1, col: 6, width_u: 1.0 },
        KeyCap { label: "U", row: 1, col: 7, width_u: 1.0 },
        KeyCap { label: "I", row: 1, col: 8, width_u: 1.0 },
        KeyCap { label: "O", row: 1, col: 9, width_u: 1.0 },
        KeyCap { label: "P", row: 1, col: 10, width_u: 1.0 },
        KeyCap { label: "[", row: 1, col: 11, width_u: 1.0 },
        KeyCap { label: "]", row: 1, col: 12, width_u: 1.0 },
        KeyCap { label: "\\", row: 1, col: 13, width_u: 1.5 },
        KeyCap { label: "DEL", row: 1, col: 14, width_u: 1.0 },
    ],
    &[
        KeyCap { label: "CAPS", row: 2, col: 0, width_u: 1.75 },
        KeyCap { label: "A", row: 2, col: 1, width_u: 1.0 },
        KeyCap { label: "S", row: 2, col: 2, width_u: 1.0 },
        KeyCap { label: "D", row: 2, col: 3, width_u: 1.0 },
        KeyCap { label: "F", row: 2, col: 4, width_u: 1.0 },
        KeyCap { label: "G", row: 2, col: 5, width_u: 1.0 },
        KeyCap { label: "H", row: 2, col: 6, width_u: 1.0 },
        KeyCap { label: "J", row: 2, col: 7, width_u: 1.0 },
        KeyCap { label: "K", row: 2, col: 8, width_u: 1.0 },
        KeyCap { label: "L", row: 2, col: 9, width_u: 1.0 },
        KeyCap { label: ";", row: 2, col: 10, width_u: 1.0 },
        KeyCap { label: "'", row: 2, col: 11, width_u: 1.0 },
        KeyCap { label: "ENTER", row: 2, col: 13, width_u: 2.25 },
        KeyCap { label: "PGUP", row: 2, col: 14, width_u: 1.0 },
    ],
    &[
        KeyCap { label: "LSHIFT", row: 3, col: 0, width_u: 2.25 },
        KeyCap { label: "Z", row: 3, col: 2, width_u: 1.0 },
        KeyCap { label: "X", row: 3, col: 3, width_u: 1.0 },
        KeyCap { label: "C", row: 3, col: 4, width_u: 1.0 },
        KeyCap { label: "V", row: 3, col: 5, width_u: 1.0 },
        KeyCap { label: "B", row: 3, col: 6, width_u: 1.0 },
        KeyCap { label: "N", row: 3, col: 7, width_u: 1.0 },
        KeyCap { label: "M", row: 3, col: 8, width_u: 1.0 },
        KeyCap { label: ",", row: 3, col: 9, width_u: 1.0 },
        KeyCap { label: ".", row: 3, col: 10, width_u: 1.0 },
        KeyCap { label: "/", row: 3, col: 11, width_u: 1.0 },
        KeyCap { label: "RSHIFT", row: 3, col: 12, width_u: 1.75 },
        KeyCap { label: "UP", row: 3, col: 13, width_u: 1.0 },
        KeyCap { label: "PGDN", row: 3, col: 14, width_u: 1.0 },
    ],
    &[
        KeyCap { label: "CTRL", row: 4, col: 0, width_u: 1.25 },
        KeyCap { label: "WIN", row: 4, col: 1, width_u: 1.25 },
        KeyCap { label: "ALT", row: 4, col: 2, width_u: 1.25 },
        KeyCap { label: "SPACE", row: 4, col: 6, width_u: 6.25 },
        KeyCap { label: "ALT", row: 4, col: 9, width_u: 1.0 },
        KeyCap { label: "FN", row: 4, col: 10, width_u: 1.0 },
        KeyCap { label: "CTRL", row: 4, col: 11, width_u: 1.0 },
        KeyCap { label: "LT", row: 4, col: 12, width_u: 1.0 },
        KeyCap { label: "DN", row: 4, col: 13, width_u: 1.0 },
        KeyCap { label: "RT", row: 4, col: 14, width_u: 1.0 },
    ],
];

const RGB_EFFECTS: &[(u8, &str)] = &[
    (0, "Desligado"),
    (1, "Estático"),
    (2, "Respiração"),
    (3, "Arco-Íris"),
    (4, "Onda Colorida"),
    (5, "Espectro"),
    (6, "Reativo (Toque)"),
    (7, "Ondulação"),
    (10, "Chuva"),
    (15, "Neon"),
    (19, "Customizado"),
];

pub struct Mad68App {
    tab: Tab,
    connected: bool,
    busy: bool,
    busy_label: String,
    status_text: String,
    status_is_error: bool,
    snapshot: KeyboardSnapshot,
    selected_keys: HashSet<usize>,
    edit_apc: f32,
    edit_rt_on: bool,
    edit_rt_press: f32,
    edit_rt_release: f32,
    socd_pick_step: u8, // 1 = picking key1, 2 = picking key2
    socd_key1: (u8, u8),
    socd_key2: (u8, u8),
    socd_mode: u8,
    socd_apc_mm: f32,
    socd_rt_sw: bool,
    keymap_layer: usize,
    keymap_selected: (usize, usize),
    calibrating: bool,
    cal_stop: Arc<AtomicBool>,
    cal_status: Vec<CalibrationKeyStatus>,
    confirm_delete_profile: Option<String>,
    profiles: Arc<Mutex<ProfileStore>>,
    tray: Option<TrayIcon>,
    hotkeys: HotkeyController,
    rx: Receiver<WorkerMsg>,
    tx: Sender<WorkerMsg>,
    busy_atomic: Arc<AtomicBool>,
    should_quit: Arc<AtomicBool>,
    start_hidden_pending: bool,
    autostart_enabled: bool,
    last_reconnect_try: std::time::Instant,
}

impl Mad68App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        start_hidden: bool,
        show_requested: Arc<AtomicBool>,
    ) -> Self {
        apply_dark_theme(&cc.egui_ctx);

        let profiles_store = ProfileStore::new();
        let list = profiles_store.ordered_list();
        let cur = profiles_store.current.clone();

        let tray_icon = tray::create_tray(&list, cur.as_deref());
        let hotkeys = HotkeyController::new(list.len());
        let hk_actions_bg = hotkeys.actions_handle();

        let (tx, rx) = mpsc::channel();
        let profiles = Arc::new(Mutex::new(profiles_store));
        let should_quit = Arc::new(AtomicBool::new(false));
        let busy_atomic = Arc::new(AtomicBool::new(false));

        // Dedicated background thread handles Tray clicks, Menu items, Global Hotkeys,
        // and second-instance focus requests EVEN WHEN the egui window is hidden!
        {
            let ctx_bg = cc.egui_ctx.clone();
            let quit_bg = Arc::clone(&should_quit);
            let show_bg = Arc::clone(&show_requested);
            let profiles_bg = Arc::clone(&profiles);
            let busy_bg = Arc::clone(&busy_atomic);
            let tx_bg = tx.clone();

            thread::spawn(move || {
                while !quit_bg.load(Ordering::Relaxed) {
                    // 1. Second instance requested window focus
                    if show_bg.swap(false, Ordering::SeqCst) {
                        restore_native_window(&ctx_bg);
                    }

                    // 2. Tray icon left-click or double-click -> show & focus window
                    while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                        if let TrayIconEvent::DoubleClick {
                            button: MouseButton::Left,
                            ..
                        }
                        | TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = ev
                        {
                            restore_native_window(&ctx_bg);
                        }
                    }

                    // 3. Tray context menu items
                    while let Ok(ev) = MenuEvent::receiver().try_recv() {
                        let id = ev.id.0.as_str();
                        if let Some(name) = id.strip_prefix("profile:") {
                            apply_profile_bg(
                                name.to_string(),
                                &profiles_bg,
                                &busy_bg,
                                &tx_bg,
                                &ctx_bg,
                            );
                        } else {
                            match id {
                                "open" => restore_native_window(&ctx_bg),
                                "folder" => {
                                    let dir = profiles_bg.lock().unwrap().profiles_dir();
                                    open_folder_in_explorer(&dir);
                                }
                                "autostart" => {
                                    tray::toggle_autostart();
                                    ctx_bg.request_repaint();
                                }
                                "quit" => {
                                    quit_bg.store(true, Ordering::SeqCst);
                                    std::process::exit(0);
                                }
                                _ => {}
                            }
                        }
                    }

                    // 4. Global hotkeys (Ctrl+Alt+1..9, Ctrl+Alt+N, Ctrl+Alt+P)
                    while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
                        if ev.state != HotKeyState::Pressed {
                            continue;
                        }
                        let action = hk_actions_bg
                            .lock()
                            .ok()
                            .and_then(|m| m.get(&ev.id).copied());
                        if let Some(action) = action {
                            let target_name = {
                                let store = profiles_bg.lock().unwrap();
                                let list = store.ordered_list();
                                if list.is_empty() {
                                    None
                                } else {
                                    match action {
                                        HotkeyAction::ProfileIndex(i) => {
                                            list.get(i).map(|p| p.name.clone())
                                        }
                                        HotkeyAction::NextProfile => {
                                            let cur = store.current_index();
                                            list.get((cur + 1) % list.len())
                                                .map(|p| p.name.clone())
                                        }
                                        HotkeyAction::PrevProfile => {
                                            let cur = store.current_index();
                                            let len = list.len();
                                            list.get((cur + len - 1) % len)
                                                .map(|p| p.name.clone())
                                        }
                                    }
                                }
                            };
                            if let Some(name) = target_name {
                                apply_profile_bg(name, &profiles_bg, &busy_bg, &tx_bg, &ctx_bg);
                            }
                        }
                    }

                    thread::sleep(std::time::Duration::from_millis(50));
                }
            });
        }

        let mut app = Self {
            tab: Tab::Performance,
            connected: false,
            busy: false,
            busy_label: String::new(),
            status_text: "Conectando ao MAD68...".to_string(),
            status_is_error: false,
            snapshot: KeyboardSnapshot::default(),
            selected_keys: HashSet::new(),
            edit_apc: 1.50,
            edit_rt_on: false,
            edit_rt_press: 0.30,
            edit_rt_release: 0.30,
            socd_pick_step: 1,
            socd_key1: (2, 1), // A
            socd_key2: (2, 3), // D
            socd_mode: 2,      // Last Input Priority (Snap Tap)
            socd_apc_mm: 0.10,
            socd_rt_sw: true,
            keymap_layer: 0,
            keymap_selected: (0, 0), // ESC by default
            calibrating: false,
            cal_stop: Arc::new(AtomicBool::new(true)),
            cal_status: vec![CalibrationKeyStatus::default(); TOTAL_KEYS],
            confirm_delete_profile: None,
            profiles,
            tray: tray_icon,
            hotkeys,
            rx,
            tx,
            busy_atomic,
            should_quit,
            start_hidden_pending: start_hidden,
            autostart_enabled: tray::is_autostart_enabled(),
            last_reconnect_try: std::time::Instant::now(),
        };

        app.trigger_refresh_keyboard();
        app
    }

    fn trigger_refresh_keyboard(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.busy_label = "Lendo dados do MAD68...".to_string();
        self.status_text = "Lendo dados do MAD68 via HID...".to_string();
        self.status_is_error = false;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = Mad68Device::connect().and_then(|dev| dev.read_snapshot());
            let _ = tx.send(WorkerMsg::SnapshotLoaded(res));
        });
    }

    fn trigger_apply_profile(&mut self, profile_name: String) {
        if self.busy {
            return;
        }
        let data_res = {
            let mut store = self.profiles.lock().unwrap();
            store.current = Some(profile_name.clone());
            store.load_profile_data(&profile_name)
        };
        self.refresh_tray();

        let data = match data_res {
            Ok(d) => d,
            Err(e) => {
                self.status_text = format!("Erro ao ler perfil: {e}");
                self.status_is_error = true;
                return;
            }
        };

        // Update local UI snapshot immediately so sliders/RGB reflect the profile
        if let Some(ref l) = data.light_info {
            self.snapshot.light = l.clone();
        }
        if let Some(ref f) = data.feature {
            self.snapshot.feature = f.clone();
        }
        if let Some(db) = data.deadband {
            self.snapshot.deadband = db;
        }
        if data.keys_rt.len() == TOTAL_KEYS {
            self.snapshot.keys = data.keys_rt.clone();
        }
        if data.socd_pairs.len() == SOCD_SLOTS {
            self.snapshot.socd = data.socd_pairs.clone();
        }
        if !data.keymap.is_empty() {
            self.snapshot.keymap = data.keymap.clone();
        }

        self.busy = true;
        self.busy_atomic.store(true, Ordering::SeqCst);
        self.busy_label = format!("Aplicando perfil '{profile_name}'...");
        self.status_text = format!("Aplicando perfil '{profile_name}' via HID...");
        self.status_is_error = false;
        let tx = self.tx.clone();
        let busy_flag = Arc::clone(&self.busy_atomic);
        thread::spawn(move || {
            let start = std::time::Instant::now();
            let res = Mad68Device::connect().and_then(|dev| dev.apply_profile(&data));
            busy_flag.store(false, Ordering::SeqCst);
            match res {
                Ok(()) => {
                    let ms = start.elapsed().as_millis();
                    let msg = format!("Perfil '{profile_name}' aplicado ({ms} ms)");
                    show_windows_toast("MAD68 Driver", &msg);
                    let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                }
                Err(e) => {
                    let msg = format!("Falha ao aplicar '{profile_name}': {e}");
                    show_windows_toast("MAD68 Driver", &msg);
                    let _ = tx.send(WorkerMsg::StatusUpdate(msg, true));
                }
            }
        });
    }

    fn refresh_tray(&mut self) {
        let (list, cur) = {
            let store = self.profiles.lock().unwrap();
            (store.ordered_list(), store.current.clone())
        };
        if let Some(ref t) = self.tray {
            tray::update_tray(t, &list, cur.as_deref());
        }
        self.hotkeys.register_for_count(list.len());
    }

    fn poll_system_events(&mut self, _ctx: &egui::Context) {
        self.autostart_enabled = tray::is_autostart_enabled();

        // Drain worker messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::CalibrationTick(list) => {
                    if list.len() == TOTAL_KEYS {
                        self.cal_status = list;
                    }
                    continue;
                }
                other => {
                    self.busy = false;
                    self.busy_atomic.store(false, Ordering::SeqCst);
                    self.busy_label.clear();
                    match other {
                        WorkerMsg::CalibrationTick(_) => unreachable!(),
                        WorkerMsg::SnapshotLoaded(Ok(snap)) => {
                    self.connected = true;
                    self.status_text = format!(
                        "{} conectado (FW {})",
                        snap.product_name, snap.firmware_version
                    );
                    self.status_is_error = false;
                    self.snapshot = snap;
                    if let Some(first) = self.snapshot.keys.first() {
                        self.edit_apc = first.apc;
                        self.edit_rt_on = first.rt_on;
                        self.edit_rt_press = first.rt_press;
                        self.edit_rt_release = first.rt_release;
                    }
                }
                WorkerMsg::SnapshotLoaded(Err(e)) => {
                    self.connected = false;
                    self.status_text = e;
                    self.status_is_error = true;
                }
                WorkerMsg::ProfileAppliedInBg(_name, data, status, is_err) => {
                    if let Some(ref l) = data.light_info {
                        self.snapshot.light = l.clone();
                    }
                    if let Some(ref f) = data.feature {
                        self.snapshot.feature = f.clone();
                    }
                    if let Some(db) = data.deadband {
                        self.snapshot.deadband = db;
                    }
                    if data.keys_rt.len() == TOTAL_KEYS {
                        self.snapshot.keys = data.keys_rt;
                    }
                    if data.socd_pairs.len() == SOCD_SLOTS {
                        self.snapshot.socd = data.socd_pairs;
                    }
                    if !data.keymap.is_empty() {
                        self.snapshot.keymap = data.keymap;
                    }
                    self.status_text = status;
                    self.status_is_error = is_err;
                    if !is_err {
                        self.connected = true;
                    }
                    self.refresh_tray();
                }
                WorkerMsg::StatusUpdate(text, is_err) => {
                    self.status_text = text;
                    self.status_is_error = is_err;
                    if !is_err {
                        self.connected = true;
                    }
                    self.refresh_tray();
                }
                    }
                }
            }
        }
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.label(RichText::new("PERFIS").size(12.0).strong().color(Color32::from_rgb(148, 163, 184)));
        ui.add_space(6.0);

        let (list, current) = {
            let store = self.profiles.lock().unwrap();
            (store.ordered_list(), store.current.clone())
        };

        let mut move_req: Option<(usize, isize)> = None;
        let mut apply_req: Option<String> = None;
        let mut delete_req: Option<String> = None;

        egui::ScrollArea::vertical().id_salt("profiles_scroll").show(ui, |ui| {
            let total = list.len();
            for (idx, item) in list.iter().enumerate() {
                let is_active = current
                    .as_deref()
                    .map(|c| c.eq_ignore_ascii_case(&item.name))
                    .unwrap_or(false);

                let bg = if is_active {
                    Color32::from_rgb(30, 58, 138)
                } else {
                    Color32::from_rgb(28, 33, 44)
                };
                let hover_bg = if is_active {
                    Color32::from_rgb(37, 73, 173)
                } else {
                    Color32::from_rgb(42, 50, 66)
                };
                let border = if is_active {
                    Color32::from_rgb(59, 130, 246)
                } else {
                    Color32::from_rgb(45, 52, 68)
                };

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);

                    // Full-width clickable profile button with hover highlight
                    let btn_width = (ui.available_width() - 78.0).max(80.0);
                    let label_text = if idx < 9 {
                        format!("#{}  {}", idx + 1, item.name)
                    } else {
                        item.name.clone()
                    };

                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(btn_width, 34.0),
                        if self.busy {
                            egui::Sense::hover()
                        } else {
                            egui::Sense::click()
                        },
                    );
                    let hovered = resp.hovered() && !self.busy;
                    let fill = if hovered { hover_bg } else { bg };
                    let stroke_col = if hovered {
                        Color32::from_rgb(96, 165, 250)
                    } else {
                        border
                    };
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(8),
                        fill,
                        Stroke::new(1.0, stroke_col),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label_text,
                        egui::FontId::proportional(13.0),
                        Color32::WHITE,
                    );
                    if hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        apply_req = Some(item.name.clone());
                    }

                    // Vector arrow buttons (Up / Down) — never depend on font glyphs!
                    if paint_arrow_button(ui, true, !self.busy && idx > 0)
                        .on_hover_text("Mover para cima")
                        .clicked()
                    {
                        move_req = Some((idx, -1));
                    }
                    if paint_arrow_button(ui, false, !self.busy && idx + 1 < total)
                        .on_hover_text("Mover para baixo")
                        .clicked()
                    {
                        move_req = Some((idx, 1));
                    }
                    if paint_delete_button(ui, !self.busy)
                        .on_hover_text("Deletar perfil")
                        .clicked()
                    {
                        delete_req = Some(item.name.clone());
                    }
                });
                ui.add_space(5.0);
            }
        });

        if let Some((idx, delta)) = move_req {
            let changed = self.profiles.lock().unwrap().move_profile(idx, delta);
            if changed {
                self.refresh_tray();
                self.status_text = "Ordem dos perfis salva (atalhos atualizados)".to_string();
                self.status_is_error = false;
            }
        }
        if let Some(name) = apply_req {
            self.trigger_apply_profile(name);
        }
        if let Some(name) = delete_req {
            self.confirm_delete_profile = Some(name);
        }

        ui.with_layout(
            egui::Layout::bottom_up(egui::Align::Center).with_cross_justify(true),
            |ui| {
            ui.add_space(6.0);
            if ui.button("Abrir Pasta de Perfis").clicked() {
                let dir = self.profiles.lock().unwrap().profiles_dir();
                open_folder_in_explorer(&dir);
            }
            ui.add_space(4.0);
            if ui.button("+ Importar .mad-keyboard-config").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Importar Perfil MAD68")
                    .add_filter("MAD68 Config", &["mad-keyboard-config"])
                    .pick_file()
                {
                    let res = self.profiles.lock().unwrap().import_file(&path);
                    match res {
                        Ok(name) => {
                            self.refresh_tray();
                            self.status_text = format!("Perfil '{name}' importado!");
                            self.status_is_error = false;
                        }
                        Err(e) => {
                            self.status_text = e;
                            self.status_is_error = true;
                        }
                    }
                }
            }
        });
    }

    fn render_performance_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Layout MAD68 (68%)").size(15.0).strong());
            ui.add_space(12.0);
            if ui.button("Selecionar Todas").clicked() {
                self.selected_keys = (0..TOTAL_KEYS)
                    .filter(|&idx| !self.is_socd_key(idx / COLS, idx % COLS))
                    .collect();
            }
            if ui.button("WASD").clicked() {
                self.selected_keys.clear();
                for &(r, c) in &[(1, 2), (2, 1), (2, 2), (2, 3)] {
                    if !self.is_socd_key(r, c) {
                        self.selected_keys.insert(r * COLS + c);
                    }
                }
            }
            if ui.button("Limpar Seleção").clicked() {
                self.selected_keys.clear();
            }
            ui.label(
                RichText::new(format!("({} selecionada(s))", self.selected_keys.len()))
                    .size(12.0)
                    .color(Color32::from_rgb(148, 163, 184)),
            );
        });

        ui.add_space(8.0);

        // Interactive 68% Keyboard Visual Grid
        let unit = 44.0;
        let gap = 4.0;
        let ctrl_held = ui.input(|i| i.modifiers.ctrl);

        egui::Frame::new()
            .fill(Color32::from_rgb(18, 22, 30))
            .stroke(Stroke::new(1.0, Color32::from_rgb(40, 48, 64)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                for row in MAD68_LAYOUT {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        for cap in *row {
                            let idx = cap.row * COLS + cap.col;
                            let perf = self.snapshot.keys.get(idx).copied().unwrap_or_default();
                            let has_socd = self.is_socd_key(cap.row, cap.col);
                            let selected = !has_socd && self.selected_keys.contains(&idx);
                            let w = cap.width_u * unit + (cap.width_u - 1.0) * gap;
                            let h = 52.0;

                            let fill = if has_socd {
                                Color32::from_rgb(107, 33, 168)
                            } else if selected {
                                Color32::from_rgb(37, 99, 235)
                            } else if perf.rt_on {
                                Color32::from_rgb(18, 56, 78)
                            } else {
                                Color32::from_rgb(30, 36, 48)
                            };
                            let stroke = if has_socd {
                                Stroke::new(1.5, Color32::from_rgb(192, 132, 252))
                            } else if selected {
                                Stroke::new(1.5, Color32::from_rgb(147, 197, 253))
                            } else if perf.rt_on {
                                Stroke::new(1.0, Color32::from_rgb(14, 165, 233))
                            } else {
                                Stroke::new(1.0, Color32::from_rgb(55, 65, 81))
                            };

                            let sense = if has_socd {
                                egui::Sense::hover()
                            } else {
                                egui::Sense::click()
                            };
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
                            let hovered = !has_socd && resp.hovered();
                            let draw_fill = if hovered && !selected {
                                Color32::from_rgb(45, 55, 72)
                            } else {
                                fill
                            };

                            ui.painter().rect(
                                rect,
                                CornerRadius::same(6),
                                draw_fill,
                                stroke,
                                egui::StrokeKind::Inside,
                            );

                            // Line 1: Key label
                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.top() + 11.0),
                                egui::Align2::CENTER_CENTER,
                                cap.label,
                                egui::FontId::proportional(10.5),
                                Color32::WHITE,
                            );

                            if has_socd {
                                // SOCD badge + actuation
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.top() + 27.0),
                                    egui::Align2::CENTER_CENTER,
                                    "SOCD",
                                    egui::FontId::proportional(9.5),
                                    Color32::from_rgb(233, 213, 255),
                                );
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.bottom() - 9.0),
                                    egui::Align2::CENTER_CENTER,
                                    format!("{:.2}", perf.apc),
                                    egui::FontId::proportional(8.5),
                                    Color32::from_rgb(216, 180, 254),
                                );
                            } else {
                                // Line 2: Actuation point
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.top() + 27.0),
                                    egui::Align2::CENTER_CENTER,
                                    format!("{:.2}", perf.apc),
                                    egui::FontId::proportional(9.5),
                                    Color32::from_rgb(203, 213, 225),
                                );
                                // Line 3: Rapid Trigger value (cyan when active)
                                if perf.rt_on {
                                    let rt_txt = if (perf.rt_press - perf.rt_release).abs() < 0.005 {
                                        format!("RT {:.2}", perf.rt_press)
                                    } else {
                                        format!("{:.1}/{:.1}", perf.rt_press, perf.rt_release)
                                    };
                                    ui.painter().text(
                                        egui::pos2(rect.center().x, rect.bottom() - 9.0),
                                        egui::Align2::CENTER_CENTER,
                                        rt_txt,
                                        egui::FontId::proportional(8.5),
                                        Color32::from_rgb(56, 189, 248),
                                    );
                                }
                            }

                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            if has_socd {
                                resp.on_hover_text(format!(
                                    "{} — Tecla com SOCD ativo ({:.2} mm). Configure na aba SOCD.",
                                    cap.label, perf.apc
                                ));
                            } else {
                                let clicked = resp.clicked();
                                let tip = if perf.rt_on {
                                    format!(
                                        "{} — Atuação: {:.2} mm | RT ON (Press {:.2} / Soltar {:.2} mm)",
                                        cap.label, perf.apc, perf.rt_press, perf.rt_release
                                    )
                                } else {
                                    format!("{} — Atuação: {:.2} mm | RT OFF", cap.label, perf.apc)
                                };
                                resp.on_hover_text(tip);
                                if clicked {
                                    if ctrl_held {
                                        if !self.selected_keys.remove(&idx) {
                                            self.selected_keys.insert(idx);
                                        }
                                    } else {
                                        self.selected_keys.clear();
                                        self.selected_keys.insert(idx);
                                    }
                                    self.edit_apc = perf.apc;
                                    self.edit_rt_on = perf.rt_on;
                                    self.edit_rt_press = perf.rt_press;
                                    self.edit_rt_release = perf.rt_release;
                                }
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            });

        ui.add_space(12.0);

        // Actuation & Rapid Trigger Controls
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 27, 36))
            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 52, 68)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    cols[0].label(RichText::new("Ponto de Atuação & Rapid Trigger").strong());
                    cols[0].add_space(6.0);
                    cols[0].add(
                        egui::Slider::new(&mut self.edit_apc, 0.10..=4.00)
                            .step_by(0.02)
                            .text("Atuação (mm)"),
                    );
                    cols[0].checkbox(&mut self.edit_rt_on, "Ativar Rapid Trigger (RT)");
                    cols[0].add_enabled(
                        self.edit_rt_on,
                        egui::Slider::new(&mut self.edit_rt_press, 0.02..=2.00)
                            .step_by(0.02)
                            .text("RT Pressionar (mm)"),
                    );
                    cols[0].add_enabled(
                        self.edit_rt_on,
                        egui::Slider::new(&mut self.edit_rt_release, 0.02..=2.00)
                            .step_by(0.02)
                            .text("RT Soltar (mm)"),
                    );

                    cols[1].label(RichText::new("Zona Morta (Deadzone Global)").strong());
                    cols[1].add_space(6.0);
                    cols[1].add(
                        egui::Slider::new(&mut self.snapshot.deadband.top, 0.00..=1.00)
                            .step_by(0.02)
                            .text("Topo (mm)"),
                    );
                    cols[1].add(
                        egui::Slider::new(&mut self.snapshot.deadband.bottom, 0.00..=1.00)
                            .step_by(0.02)
                            .text("Fundo (mm)"),
                    );
                    cols[1].add_space(10.0);

                    let apply_btn = cols[1].add_enabled(
                        !self.busy,
                        egui::Button::new(RichText::new("Aplicar no Teclado").strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(37, 99, 235))
                            .min_size(Vec2::new(190.0, 32.0)),
                    );

                    if apply_btn.clicked() {
                        let targets: Vec<usize> = if self.selected_keys.is_empty() {
                            (0..TOTAL_KEYS)
                                .filter(|&idx| !self.is_socd_key(idx / COLS, idx % COLS))
                                .collect()
                        } else {
                            self.selected_keys
                                .iter()
                                .copied()
                                .filter(|&idx| !self.is_socd_key(idx / COLS, idx % COLS))
                                .collect()
                        };
                        for idx in targets {
                            if let Some(k) = self.snapshot.keys.get_mut(idx) {
                                k.apc = self.edit_apc;
                                k.rt_on = self.edit_rt_on;
                                k.rt_press = self.edit_rt_press;
                                k.rt_release = self.edit_rt_release;
                            }
                        }

                        let saved_name = self.save_current_profile_silently();
                        let apcs: Vec<f32> = self.snapshot.keys.iter().map(|k| k.apc).collect();
                        let keys = self.snapshot.keys.clone();
                        let db = self.snapshot.deadband;
                        self.busy = true;
                        self.busy_label = "Gravando performance no MAD68...".to_string();
                        self.status_text = "Gravando performance no MAD68...".to_string();
                        self.status_is_error = false;
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let res = Mad68Device::connect().and_then(|dev| {
                                dev.set_deadband(db)?;
                                dev.set_tog_th_all_v2(&apcs)?;
                                dev.set_rt_all_v2(&keys)?;
                                Ok(())
                            });
                            match res {
                                Ok(()) => {
                                    let msg = match saved_name {
                                        Some(n) => format!("Performance aplicada e salva no perfil '{n}'!"),
                                        None => "Performance gravada no teclado!".to_string(),
                                    };
                                    let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                                }
                                Err(e) => {
                                    let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                                }
                            }
                        });
                    }
                });
            });
    }

    fn is_socd_key(&self, row: usize, col: usize) -> bool {
        let pos = (row as u8, col as u8);
        self.snapshot.socd.iter().any(|p| {
            p.mode != 0 && ((p.key1_row, p.key1_col) == pos || (p.key2_row, p.key2_col) == pos)
        })
    }

    fn save_current_profile_silently(&self) -> Option<String> {
        let store = self.profiles.lock().unwrap();
        store.save_snapshot_to_current(&self.snapshot).ok()
    }

    fn apply_socd_and_save(&mut self) {
        // Keep key APCs in sync with SOCD pair actuation points
        for p in &self.snapshot.socd {
            if p.mode != 0 {
                let apc_mm = (p.rs_apc_lv as f32 * 0.01).clamp(0.10, 4.00);
                for &(r, c) in &[(p.key1_row, p.key1_col), (p.key2_row, p.key2_col)] {
                    let idx = (r as usize) * COLS + (c as usize);
                    if let Some(k) = self.snapshot.keys.get_mut(idx) {
                        k.apc = apc_mm;
                        k.rt_on = p.rt_sw != 0;
                    }
                    self.selected_keys.remove(&idx);
                }
            }
        }

        let saved_name = self.save_current_profile_silently();
        let pairs = self.snapshot.socd.clone();
        let apcs: Vec<f32> = self.snapshot.keys.iter().map(|k| k.apc).collect();
        self.busy = true;
        self.busy_label = "Gravando SOCD no MAD68...".to_string();
        self.status_text = "Gravando SOCD no MAD68...".to_string();
        self.status_is_error = false;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = Mad68Device::connect().and_then(|dev| {
                dev.set_tog_th_all_v2(&apcs)?;
                for p in &pairs {
                    dev.set_socd_slot(p)?;
                }
                Ok(())
            });
            match res {
                Ok(()) => {
                    let msg = match saved_name {
                        Some(n) => format!("SOCD aplicado no MAD68 e salvo no perfil '{n}'!"),
                        None => "SOCD aplicado no MAD68!".to_string(),
                    };
                    let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                }
            }
        });
    }

    fn render_socd_tab(&mut self, ui: &mut egui::Ui) {
        let active_profile = self
            .profiles
            .lock()
            .unwrap()
            .current
            .clone()
            .unwrap_or_else(|| "Nenhum".to_string());

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("SOCD / Snap Tap — Perfil: {active_profile}"))
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(12.0);
            if ui
                .add_enabled(
                    !self.busy,
                    egui::Button::new("Preset A + D (Snap Tap)")
                        .fill(Color32::from_rgb(37, 99, 235)),
                )
                .clicked()
            {
                self.upsert_socd_pair((2, 1), (2, 3), 2);
                self.apply_socd_and_save();
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new("Preset W + S"))
                .clicked()
            {
                self.upsert_socd_pair((1, 2), (2, 2), 2);
                self.apply_socd_and_save();
            }
            if ui
                .add_enabled(!self.busy, egui::Button::new("Limpar Todos"))
                .clicked()
            {
                for (i, p) in self.snapshot.socd.iter_mut().enumerate() {
                    *p = SocdPair::empty(i as u8);
                }
                self.apply_socd_and_save();
            }
        });

        ui.add_space(8.0);

        // Active SOCD pairs list
        let mut remove_slot: Option<usize> = None;
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 27, 36))
            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 52, 68)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                let active_pairs: Vec<(usize, SocdPair)> = self
                    .snapshot
                    .socd
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.mode != 0)
                    .map(|(i, p)| (i, *p))
                    .collect();

                if active_pairs.is_empty() {
                    ui.label(
                        RichText::new("Nenhum par SOCD ativo neste perfil. Use um preset acima ou selecione 2 teclas abaixo.")
                            .size(12.0)
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for (idx, p) in active_pairs {
                            let k1 = key_label_for(p.key1_row, p.key1_col);
                            let k2 = key_label_for(p.key2_row, p.key2_col);
                            let m = socd_mode_name(p.mode);
                            egui::Frame::new()
                                .fill(Color32::from_rgb(30, 58, 138))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let apc_mm = (p.rs_apc_lv as f32 * 0.01).clamp(0.10, 4.00);
                                        let pill = ui.add(
                                            egui::Button::new(
                                                RichText::new(format!("{k1} + {k2}  ({m} | {apc_mm:.2}mm)"))
                                                    .size(12.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            )
                                            .frame(false),
                                        );
                                        if pill.on_hover_text("Clique para editar este par").clicked() {
                                            self.socd_key1 = (p.key1_row, p.key1_col);
                                            self.socd_key2 = (p.key2_row, p.key2_col);
                                            self.socd_mode = p.mode;
                                            self.socd_apc_mm = apc_mm;
                                            self.socd_rt_sw = p.rt_sw != 0;
                                        }
                                        if ui
                                            .add_enabled(!self.busy, egui::Button::new(" X ").frame(false))
                                            .clicked()
                                        {
                                            remove_slot = Some(idx);
                                        }
                                    });
                                });
                        }
                    });
                }
            });

        if let Some(slot) = remove_slot {
            if let Some(p) = self.snapshot.socd.get_mut(slot) {
                *p = SocdPair::empty(slot as u8);
            }
            self.apply_socd_and_save();
        }

        ui.add_space(10.0);

        // Visual key picker for Key 1 (Green) & Key 2 (Orange)
        ui.horizontal(|ui| {
            let k1_label = key_label_for(self.socd_key1.0, self.socd_key1.1);
            let k2_label = key_label_for(self.socd_key2.0, self.socd_key2.1);

            let b1 = ui.selectable_label(
                self.socd_pick_step == 1,
                RichText::new(format!("Tecla 1: [{k1_label}]"))
                    .strong()
                    .color(Color32::from_rgb(74, 222, 128)),
            );
            if b1.clicked() {
                self.socd_pick_step = 1;
            }

            let b2 = ui.selectable_label(
                self.socd_pick_step == 2,
                RichText::new(format!("Tecla 2: [{k2_label}]"))
                    .strong()
                    .color(Color32::from_rgb(251, 146, 60)),
            );
            if b2.clicked() {
                self.socd_pick_step = 2;
            }

            ui.add_space(8.0);
            egui::ComboBox::from_id_salt("socd_mode_combo")
                .selected_text(socd_mode_name(self.socd_mode))
                .show_ui(ui, |ui| {
                    for &(m, name) in SOCD_MODES {
                        ui.selectable_value(&mut self.socd_mode, m, name);
                    }
                });

            ui.add_space(8.0);
            if ui
                .add_enabled(
                    !self.busy && self.socd_key1 != self.socd_key2,
                    egui::Button::new(RichText::new("Salvar Par SOCD").strong().color(Color32::WHITE))
                        .fill(Color32::from_rgb(22, 163, 74)),
                )
                .clicked()
            {
                self.upsert_socd_pair(self.socd_key1, self.socd_key2, self.socd_mode);
                self.apply_socd_and_save();
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.socd_apc_mm, 0.10..=4.00)
                    .step_by(0.02)
                    .text("Ponto de Atuação SOCD (mm)"),
            );
            ui.add_space(12.0);
            ui.checkbox(&mut self.socd_rt_sw, "Rapid Trigger nas teclas SOCD");
        });

        ui.add_space(6.0);

        let unit = 44.0;
        let gap = 4.0;
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 22, 30))
            .stroke(Stroke::new(1.0, Color32::from_rgb(40, 48, 64)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                for row in MAD68_LAYOUT {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        for cap in *row {
                            let pos = (cap.row as u8, cap.col as u8);
                            let is_k1 = self.socd_key1 == pos;
                            let is_k2 = self.socd_key2 == pos;
                            let in_active = self.snapshot.socd.iter().any(|p| {
                                p.mode != 0
                                    && ((p.key1_row, p.key1_col) == pos
                                        || (p.key2_row, p.key2_col) == pos)
                            });

                            let fill = if is_k1 {
                                Color32::from_rgb(22, 163, 74)
                            } else if is_k2 {
                                Color32::from_rgb(234, 88, 12)
                            } else if in_active {
                                Color32::from_rgb(30, 58, 138)
                            } else {
                                Color32::from_rgb(30, 36, 48)
                            };
                            let w = cap.width_u * unit + (cap.width_u - 1.0) * gap;
                            let btn = egui::Button::new(
                                RichText::new(cap.label).size(11.0).color(Color32::WHITE),
                            )
                            .fill(fill)
                            .stroke(Stroke::new(1.0, Color32::from_rgb(55, 65, 81)))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(w, 40.0));

                            if ui.add(btn).clicked() {
                                if self.socd_pick_step == 1 {
                                    self.socd_key1 = pos;
                                    self.socd_pick_step = 2;
                                } else {
                                    self.socd_key2 = pos;
                                    self.socd_pick_step = 1;
                                }
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            });
    }

    fn upsert_socd_pair(&mut self, k1: (u8, u8), k2: (u8, u8), mode: u8) {
        let apc_lv = (self.socd_apc_mm.clamp(0.10, 4.00) * 100.0).round() as u16;
        let rt_sw = u8::from(self.socd_rt_sw);
        // Update existing pair if same keys already configured
        if let Some(existing) = self.snapshot.socd.iter_mut().find(|p| {
            p.mode != 0
                && (((p.key1_row, p.key1_col) == k1 && (p.key2_row, p.key2_col) == k2)
                    || ((p.key1_row, p.key1_col) == k2 && (p.key2_row, p.key2_col) == k1))
        }) {
            existing.mode = mode;
            existing.key1_row = k1.0;
            existing.key1_col = k1.1;
            existing.key2_row = k2.0;
            existing.key2_col = k2.1;
            existing.rs_apc_lv = apc_lv;
            existing.rt_sw = rt_sw;
            return;
        }
        // Otherwise use first empty slot
        if let Some(empty) = self.snapshot.socd.iter_mut().find(|p| p.mode == 0) {
            empty.mode = mode;
            empty.key1_row = k1.0;
            empty.key1_col = k1.1;
            empty.key2_row = k2.0;
            empty.key2_col = k2.1;
            empty.rs_apc_lv = apc_lv;
            empty.rt_sw = rt_sw;
            empty.gapc_sw = 0;
            empty.layer = 0;
        }
    }

    fn apply_keymap_and_save(&mut self, layer: usize, row: usize, col: usize, action: KeyAction) {
        while self.snapshot.keymap.len() < KEYMAP_LAYERS {
            self.snapshot.keymap.push(vec![KeyAction::default(); TOTAL_KEYS]);
        }
        let idx = row * COLS + col;
        if let Some(l) = self.snapshot.keymap.get_mut(layer) {
            if let Some(cell) = l.get_mut(idx) {
                *cell = action;
            }
        }

        let saved_name = self.save_current_profile_silently();
        let label = key_action_label(action);
        let phys = key_label_for(row as u8, col as u8);
        let layer_name = if layer == 0 { "Base" } else { "FN" };

        self.busy = true;
        self.busy_atomic.store(true, Ordering::SeqCst);
        self.busy_label = format!("Mapeando {phys} -> {label} ({layer_name})...");
        self.status_text = self.busy_label.clone();
        self.status_is_error = false;
        let tx = self.tx.clone();
        let busy_flag = Arc::clone(&self.busy_atomic);

        thread::spawn(move || {
            let res = Mad68Device::connect()
                .and_then(|dev| dev.set_one_key_action(layer as u8, row as u8, col as u8, action));
            busy_flag.store(false, Ordering::SeqCst);
            match res {
                Ok(()) => {
                    let msg = match saved_name {
                        Some(n) => format!(
                            "Tecla {phys} -> {label} ({layer_name}) gravada e salva em '{n}'!"
                        ),
                        None => format!("Tecla {phys} -> {label} ({layer_name}) gravada no teclado!"),
                    };
                    let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                }
                Err(e) => {
                    let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                }
            }
        });
    }

    fn render_keymap_tab(&mut self, ui: &mut egui::Ui) {
        let active_profile = self
            .profiles
            .lock()
            .unwrap()
            .current
            .clone()
            .unwrap_or_else(|| "Nenhum".to_string());

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Mapeamento de Teclas — Perfil: {active_profile}"))
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(16.0);
            ui.selectable_value(&mut self.keymap_layer, 0, "Camada Base (Normal)");
            ui.selectable_value(&mut self.keymap_layer, 1, "Camada FN (Segurando FN)");
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "Clique em uma tecla do teclado abaixo e escolha a função desejada. Exemplo: no perfil Typing, coloque ESC -> ` ~ na Camada Base e ESC -> ESC na Camada FN.",
            )
            .size(11.5)
            .color(Color32::from_rgb(148, 163, 184)),
        );
        ui.add_space(8.0);

        let unit = 44.0;
        let gap = 4.0;
        let cur_layer = self.keymap_layer;

        egui::Frame::new()
            .fill(Color32::from_rgb(18, 22, 30))
            .stroke(Stroke::new(1.0, Color32::from_rgb(40, 48, 64)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                for row in MAD68_LAYOUT {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        for cap in *row {
                            let idx = cap.row * COLS + cap.col;
                            let act = self
                                .snapshot
                                .keymap
                                .get(cur_layer)
                                .and_then(|l| l.get(idx))
                                .copied()
                                .unwrap_or_default();
                            let mapped_label = key_action_label(act);
                            let selected = self.keymap_selected == (cap.row, cap.col);
                            let is_custom = cur_layer == 0
                                && !mapped_label.eq_ignore_ascii_case(cap.label)
                                && !(cap.label == "LSHIFT" && mapped_label == "LSHFT")
                                && !(cap.label == "RSHIFT" && mapped_label == "RSHFT")
                                && !(cap.label == "CTRL" && mapped_label == "LCTRL")
                                && !(cap.label == "ALT" && (mapped_label == "LALT" || mapped_label == "RALT"))
                                && !(cap.label == "WIN" && mapped_label == "LWIN");

                            let fill = if selected {
                                Color32::from_rgb(37, 99, 235)
                            } else if is_custom {
                                Color32::from_rgb(161, 98, 7)
                            } else {
                                Color32::from_rgb(30, 36, 48)
                            };
                            let stroke = if selected {
                                Stroke::new(1.5, Color32::from_rgb(147, 197, 253))
                            } else if is_custom {
                                Stroke::new(1.2, Color32::from_rgb(251, 191, 36))
                            } else {
                                Stroke::new(1.0, Color32::from_rgb(55, 65, 81))
                            };

                            let w = cap.width_u * unit + (cap.width_u - 1.0) * gap;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(w, 46.0), egui::Sense::click());
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(6),
                                fill,
                                stroke,
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.top() + 12.0),
                                egui::Align2::CENTER_CENTER,
                                cap.label,
                                egui::FontId::proportional(9.5),
                                Color32::from_rgb(148, 163, 184),
                            );
                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.bottom() - 14.0),
                                egui::Align2::CENTER_CENTER,
                                mapped_label,
                                egui::FontId::proportional(11.0),
                                Color32::WHITE,
                            );
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                self.keymap_selected = (cap.row, cap.col);
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            });

        ui.add_space(10.0);

        // Key picker panel for the selected physical key
        let (sel_r, sel_c) = self.keymap_selected;
        let phys_label = key_label_for(sel_r as u8, sel_c as u8);
        let cur_act = self
            .snapshot
            .keymap
            .get(cur_layer)
            .and_then(|l| l.get(sel_r * COLS + sel_c))
            .copied()
            .unwrap_or_default();
        let cur_mapped = key_action_label(cur_act);
        let layer_name = if cur_layer == 0 { "Base" } else { "FN" };

        let mut assign_req: Option<KeyAction> = None;

        egui::Frame::new()
            .fill(Color32::from_rgb(22, 27, 36))
            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 52, 68)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Tecla física [{phys_label}] na Camada {layer_name}  ->  Atual: [{cur_mapped}]"
                        ))
                        .size(13.0)
                        .strong()
                        .color(Color32::WHITE),
                    );
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("keymap_choices_scroll")
                    .max_height(170.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                            for &(label, action) in KEY_CHOICES {
                                let is_cur = cur_act == action;
                                let btn = egui::Button::new(
                                    RichText::new(label).size(11.5).color(Color32::WHITE),
                                )
                                .fill(if is_cur {
                                    Color32::from_rgb(22, 163, 74)
                                } else {
                                    Color32::from_rgb(35, 42, 56)
                                })
                                .min_size(Vec2::new(46.0, 26.0));
                                if ui.add_enabled(!self.busy, btn).clicked() {
                                    assign_req = Some(action);
                                }
                            }
                        });
                    });
            });

        if let Some(action) = assign_req {
            self.apply_keymap_and_save(cur_layer, sel_r, sel_c, action);
        }
    }

    fn start_calibration_mode(&mut self, ctx: &egui::Context) {
        if self.calibrating || self.busy {
            return;
        }
        self.cal_status = vec![CalibrationKeyStatus::default(); TOTAL_KEYS];
        let stop_flag = Arc::new(AtomicBool::new(false));
        self.cal_stop = Arc::clone(&stop_flag);
        self.calibrating = true;
        self.status_text =
            "Modo de calibração ativo — pressione cada tecla completamente até o fundo."
                .to_string();
        self.status_is_error = false;

        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        let quit_flag = Arc::clone(&self.should_quit);

        thread::spawn(move || {
            let dev = match Mad68Device::connect() {
                Ok(d) => d,
                Err(e) => {
                    let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                    return;
                }
            };
            if let Err(e) = dev.start_calibration() {
                let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                return;
            }
            thread::sleep(std::time::Duration::from_millis(120));

            while !stop_flag.load(Ordering::Relaxed) && !quit_flag.load(Ordering::Relaxed) {
                if let Ok(list) = dev.get_calibration_status_v2() {
                    let _ = tx.send(WorkerMsg::CalibrationTick(list));
                    ctx_clone.request_repaint();
                }
                thread::sleep(std::time::Duration::from_millis(60));
            }

            let _ = dev.finish_calibration();
        });
    }

    fn finish_calibration_mode(&mut self) {
        if !self.calibrating {
            return;
        }
        self.cal_stop.store(true, Ordering::SeqCst);
        self.calibrating = false;
        self.status_text = "Calibração finalizada e salva no MAD68!".to_string();
        self.status_is_error = false;
    }

    fn render_calibration_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let total_layout: usize = MAD68_LAYOUT.iter().map(|r| r.len()).sum();
        let done_count: usize = MAD68_LAYOUT
            .iter()
            .flat_map(|r| r.iter())
            .filter(|cap| {
                self.cal_status
                    .get(cap.row * COLS + cap.col)
                    .map(|s| s.complete)
                    .unwrap_or(false)
            })
            .count();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Calibração dos Switches Magnéticos")
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(16.0);
            if !self.calibrating {
                if ui
                    .add_enabled(
                        !self.busy,
                        egui::Button::new(
                            RichText::new("Iniciar Calibração")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(37, 99, 235))
                        .min_size(Vec2::new(150.0, 28.0)),
                    )
                    .clicked()
                {
                    self.start_calibration_mode(ctx);
                }
            } else if ui
                .add(
                    egui::Button::new(
                        RichText::new("Finalizar & Salvar")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(22, 163, 74))
                    .min_size(Vec2::new(150.0, 28.0)),
                )
                .clicked()
            {
                self.finish_calibration_mode();
            }

            ui.add_space(12.0);
            ui.label(
                RichText::new(format!("{done_count} / {total_layout} calibradas"))
                    .size(12.5)
                    .color(if done_count == total_layout {
                        Color32::from_rgb(74, 222, 128)
                    } else {
                        Color32::from_rgb(148, 163, 184)
                    }),
            );
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(
                "1) Clique em Iniciar Calibração.  2) Pressione cada tecla até o final devagar (elas ficarão verdes ao concluir).  3) Clique em Finalizar & Salvar.",
            )
            .size(11.5)
            .color(Color32::from_rgb(148, 163, 184)),
        );
        ui.add_space(8.0);

        let unit = 44.0;
        let gap = 4.0;
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 22, 30))
            .stroke(Stroke::new(1.0, Color32::from_rgb(40, 48, 64)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                for row in MAD68_LAYOUT {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        for cap in *row {
                            let idx = cap.row * COLS + cap.col;
                            let st = self.cal_status.get(idx).copied().unwrap_or_default();
                            let w = cap.width_u * unit + (cap.width_u - 1.0) * gap;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(w, 48.0), egui::Sense::hover());

                            let (fill, stroke_col) = if st.complete {
                                (
                                    Color32::from_rgb(22, 101, 52),
                                    Color32::from_rgb(74, 222, 128),
                                )
                            } else if st.trip_mm > 0.05 {
                                (
                                    Color32::from_rgb(29, 78, 216),
                                    Color32::from_rgb(96, 165, 250),
                                )
                            } else {
                                (
                                    Color32::from_rgb(30, 36, 48),
                                    Color32::from_rgb(55, 65, 81),
                                )
                            };

                            ui.painter().rect(
                                rect,
                                CornerRadius::same(6),
                                fill,
                                Stroke::new(1.2, stroke_col),
                                egui::StrokeKind::Inside,
                            );

                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.top() + 14.0),
                                egui::Align2::CENTER_CENTER,
                                cap.label,
                                egui::FontId::proportional(10.5),
                                Color32::WHITE,
                            );

                            let sub_txt = if self.calibrating || st.complete || st.trip_mm > 0.05 {
                                if st.complete {
                                    "OK".to_string()
                                } else {
                                    format!("{:.2}", st.trip_mm)
                                }
                            } else {
                                "-".to_string()
                            };
                            ui.painter().text(
                                egui::pos2(rect.center().x, rect.bottom() - 13.0),
                                egui::Align2::CENTER_CENTER,
                                sub_txt,
                                egui::FontId::proportional(9.5),
                                if st.complete {
                                    Color32::from_rgb(134, 239, 172)
                                } else {
                                    Color32::from_rgb(148, 163, 184)
                                },
                            );

                            resp.on_hover_text(format!(
                                "{} — ADC: {} | Curso: {:.2} mm | {}",
                                cap.label,
                                st.adc,
                                st.trip_mm,
                                if st.complete { "Calibrada" } else { "Pendente" }
                            ));
                        }
                    });
                    ui.add_space(gap);
                }
            });

        ui.add_space(10.0);
        let progress = if total_layout > 0 {
            done_count as f32 / total_layout as f32
        } else {
            0.0
        };
        ui.add(
            egui::ProgressBar::new(progress)
                .text(format!("Progresso: {:.0}%", progress * 100.0))
                .fill(Color32::from_rgb(22, 163, 74)),
        );
    }

    fn render_lighting_tab(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 27, 36))
            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 52, 68)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Iluminação RGB do MAD68").size(16.0).strong());
                ui.add_space(10.0);

                let cur_name = RGB_EFFECTS
                    .iter()
                    .find(|(id, _)| *id == self.snapshot.light.effect)
                    .map(|(_, n)| *n)
                    .unwrap_or("Outro");

                egui::ComboBox::from_label("Efeito")
                    .selected_text(format!("{} ({})", cur_name, self.snapshot.light.effect))
                    .show_ui(ui, |ui| {
                        for &(id, name) in RGB_EFFECTS {
                            ui.selectable_value(&mut self.snapshot.light.effect, id, name);
                        }
                    });

                ui.add_space(8.0);
                ui.add(egui::Slider::new(&mut self.snapshot.light.brightness, 0..=255).text("Brilho"));
                ui.add(egui::Slider::new(&mut self.snapshot.light.speed, 0..=255).text("Velocidade"));

                ui.add_space(8.0);
                let mut rgb = [
                    self.snapshot.light.r,
                    self.snapshot.light.g,
                    self.snapshot.light.b,
                ];
                ui.horizontal(|ui| {
                    ui.label("Cor:");
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        self.snapshot.light.r = rgb[0];
                        self.snapshot.light.g = rgb[1];
                        self.snapshot.light.b = rgb[2];
                    }
                });

                ui.add_space(12.0);
                if ui
                    .add_enabled(
                        !self.busy,
                        egui::Button::new(RichText::new("Aplicar RGB").strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(37, 99, 235))
                            .min_size(Vec2::new(160.0, 32.0)),
                    )
                    .clicked()
                {
                    let saved_name = self.save_current_profile_silently();
                    let light = self.snapshot.light.clone();
                    self.busy = true;
                    self.busy_label = "Aplicando RGB no MAD68...".to_string();
                    self.status_text = "Aplicando RGB...".to_string();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let res = Mad68Device::connect().and_then(|dev| dev.set_light_info(&light));
                        match res {
                            Ok(()) => {
                                let msg = match saved_name {
                                    Some(n) => format!("RGB aplicado e salvo no perfil '{n}'!"),
                                    None => "RGB atualizado no MAD68!".to_string(),
                                };
                                let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                            }
                            Err(e) => {
                                let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                            }
                        }
                    });
                }
            });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 27, 36))
            .stroke(Stroke::new(1.0, Color32::from_rgb(45, 52, 68)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.label(RichText::new("Recursos do Teclado").size(15.0).strong());
                ui.add_space(8.0);
                ui.checkbox(&mut self.snapshot.feature.win_lock, "Bloquear tecla Windows (Win Lock)");
                ui.checkbox(&mut self.snapshot.feature.nkro_switch, "N-Key Rollover (NKRO)");
                ui.checkbox(&mut self.snapshot.feature.wasd_switch, "Trocar WASD / Setas");
                ui.checkbox(&mut self.snapshot.feature.mac_switch, "Modo macOS");

                ui.add_space(8.0);
                if ui
                    .add_enabled(
                        !self.busy,
                        egui::Button::new("Salvar Recursos no Teclado"),
                    )
                    .clicked()
                {
                    let saved_name = self.save_current_profile_silently();
                    let feat = self.snapshot.feature.clone();
                    self.busy = true;
                    self.busy_label = "Salvando recursos no MAD68...".to_string();
                    let tx = self.tx.clone();
                    thread::spawn(move || {
                        let res = Mad68Device::connect().and_then(|dev| dev.set_feature(&feat));
                        match res {
                            Ok(()) => {
                                let msg = match saved_name {
                                    Some(n) => format!("Recursos salvos no teclado e no perfil '{n}'!"),
                                    None => "Recursos salvos no MAD68!".to_string(),
                                };
                                let _ = tx.send(WorkerMsg::StatusUpdate(msg, false));
                            }
                            Err(e) => {
                                let _ = tx.send(WorkerMsg::StatusUpdate(e, true));
                            }
                        }
                    });
                }

                ui.separator();
                ui.label(RichText::new("Sistema & Atalhos Globais").size(15.0).strong());
                ui.add_space(6.0);
                if ui
                    .checkbox(
                        &mut self.autostart_enabled,
                        "Iniciar automaticamente com o Windows (minimizado no tray)",
                    )
                    .changed()
                {
                    self.autostart_enabled = tray::toggle_autostart();
                    self.refresh_tray();
                }

                ui.add_space(8.0);
                ui.label("- Ctrl + Alt + 1..9  ->  Trocar direto para o perfil na posição 1..9");
                ui.label("- Ctrl + Alt + N     ->  Próximo perfil");
                ui.label("- Ctrl + Alt + P     ->  Perfil anterior");
                ui.add_space(6.0);
                ui.label(
                    RichText::new("100% Rust Nativo (egui + hidapi) — Zero WebView2 / Zero Chromium.")
                        .size(12.0)
                        .color(Color32::from_rgb(74, 222, 128)),
                );
            });
    }
}

impl eframe::App for Mad68App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.start_hidden_pending {
            self.start_hidden_pending = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // Intercept close button (X) -> hide to System Tray unless quitting explicitly
        if ctx.input(|i| i.viewport().close_requested()) && !self.should_quit.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        self.poll_system_events(ctx);

        // Auto-reconnect silently every 5s if keyboard was unplugged or booted late
        if !self.connected
            && !self.busy
            && self.last_reconnect_try.elapsed() >= std::time::Duration::from_secs(5)
        {
            self.last_reconnect_try = std::time::Instant::now();
            self.trigger_refresh_keyboard();
        }

        // Top Header Bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 18, 25))
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("MAD68 DRIVER").size(16.0).strong().color(Color32::WHITE));
                    ui.label(
                        RichText::new("RUST NATIVE")
                            .size(10.0)
                            .strong()
                            .color(Color32::from_rgb(74, 222, 128)),
                    );
                    ui.add_space(16.0);

                    ui.selectable_value(&mut self.tab, Tab::Performance, "Performance");
                    ui.selectable_value(&mut self.tab, Tab::Keymap, "Teclas");
                    ui.selectable_value(&mut self.tab, Tab::Socd, "SOCD");
                    ui.selectable_value(&mut self.tab, Tab::Calibration, "Calibrar");
                    ui.selectable_value(&mut self.tab, Tab::Lighting, "Iluminação");
                    ui.selectable_value(&mut self.tab, Tab::Settings, "Configurações");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(!self.busy, egui::Button::new("Reconectar")).clicked() {
                            self.trigger_refresh_keyboard();
                        }
                        let (dot_color, conn_txt) = if self.connected {
                            (
                                Color32::from_rgb(74, 222, 128),
                                format!("● {} (FW {})", self.snapshot.product_name, self.snapshot.firmware_version),
                            )
                        } else {
                            (Color32::from_rgb(248, 113, 113), "● Desconectado".to_string())
                        };
                        ui.label(RichText::new(conn_txt).size(12.0).color(dot_color));
                    });
                });
            });

        // Bottom Status Bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 18, 25))
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                let color = if self.status_is_error {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Color32::from_rgb(148, 163, 184)
                };
                ui.label(RichText::new(&self.status_text).size(12.0).color(color));
            });

        // Left Sidebar (Profiles + Reordering)
        egui::SidePanel::left("profiles_panel")
            .exact_width(260.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(18, 22, 30))
                    .inner_margin(egui::Margin::symmetric(10, 8)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui);
            });

        // Main Content Area
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(13, 16, 22))
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                match self.tab {
                    Tab::Performance => self.render_performance_tab(ui),
                    Tab::Keymap => self.render_keymap_tab(ui),
                    Tab::Socd => self.render_socd_tab(ui),
                    Tab::Calibration => self.render_calibration_tab(ui, ctx),
                    Tab::Lighting => self.render_lighting_tab(ui),
                    Tab::Settings => self.render_settings_tab(ui),
                }
            });

        // Confirmation modal for deleting a profile
        if let Some(target_name) = self.confirm_delete_profile.clone() {
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("delete_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                    ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(150));
                });

            egui::Area::new(egui::Id::new("delete_modal"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 27, 36))
                        .stroke(Stroke::new(1.5, Color32::from_rgb(239, 68, 68)))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(24, 18))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(format!("Deletar perfil '{target_name}'?"))
                                        .size(15.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Remove o perfil do app (seu arquivo original de backup não será apagado).")
                                        .size(12.0)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(egui::Button::new("Cancelar").min_size(Vec2::new(100.0, 30.0)))
                                        .clicked()
                                    {
                                        self.confirm_delete_profile = None;
                                    }
                                    ui.add_space(8.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Deletar").strong().color(Color32::WHITE),
                                            )
                                            .fill(Color32::from_rgb(220, 38, 38))
                                            .min_size(Vec2::new(100.0, 30.0)),
                                        )
                                        .clicked()
                                    {
                                        let res = self.profiles.lock().unwrap().delete_profile(&target_name);
                                        self.confirm_delete_profile = None;
                                        match res {
                                            Ok(()) => {
                                                self.refresh_tray();
                                                self.status_text = format!("Perfil '{target_name}' deletado.");
                                                self.status_is_error = false;
                                            }
                                            Err(e) => {
                                                self.status_text = e;
                                                self.status_is_error = true;
                                            }
                                        }
                                    }
                                });
                            });
                        });
                });
        }

        // Blocking modal overlay while transferring HID data (prevents double profile switches)
        if self.busy {
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("busy_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (rect, _resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
                    ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(150));
                });

            egui::Area::new(egui::Id::new("busy_modal"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 27, 36))
                        .stroke(Stroke::new(1.5, Color32::from_rgb(59, 130, 246)))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(egui::Margin::symmetric(28, 20))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Spinner::new().size(32.0).color(Color32::from_rgb(59, 130, 246)));
                                ui.add_space(10.0);
                                let msg = if self.busy_label.is_empty() {
                                    "Sincronizando com o MAD68..."
                                } else {
                                    self.busy_label.as_str()
                                };
                                ui.label(RichText::new(msg).size(15.0).strong().color(Color32::WHITE));
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Aguarde a conclusão antes de trocar de perfil novamente.")
                                        .size(12.0)
                                        .color(Color32::from_rgb(148, 163, 184)),
                                );
                            });
                        });
                });
        }
    }
}

fn paint_arrow_button(ui: &mut egui::Ui, up: bool, enabled: bool) -> egui::Response {
    let size = Vec2::new(22.0, 34.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();

    let bg = if hovered {
        Color32::from_rgb(59, 130, 246)
    } else if enabled {
        Color32::from_rgb(30, 36, 48)
    } else {
        Color32::from_rgb(22, 26, 35)
    };
    let tri_color = if enabled {
        Color32::WHITE
    } else {
        Color32::from_rgb(80, 90, 110)
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        bg,
        Stroke::new(1.0, Color32::from_rgb(45, 52, 68)),
        egui::StrokeKind::Inside,
    );

    let c = rect.center();
    let dx = 4.5;
    let dy = 3.5;
    let pts = if up {
        vec![
            egui::pos2(c.x, c.y - dy),
            egui::pos2(c.x - dx, c.y + dy),
            egui::pos2(c.x + dx, c.y + dy),
        ]
    } else {
        vec![
            egui::pos2(c.x - dx, c.y - dy),
            egui::pos2(c.x + dx, c.y - dy),
            egui::pos2(c.x, c.y + dy),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, tri_color, Stroke::NONE));

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn paint_delete_button(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let size = Vec2::new(22.0, 34.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();

    let bg = if hovered {
        Color32::from_rgb(220, 38, 38)
    } else if enabled {
        Color32::from_rgb(30, 36, 48)
    } else {
        Color32::from_rgb(22, 26, 35)
    };
    let x_color = if hovered {
        Color32::WHITE
    } else if enabled {
        Color32::from_rgb(248, 113, 113)
    } else {
        Color32::from_rgb(80, 90, 110)
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(6),
        bg,
        Stroke::new(1.0, Color32::from_rgb(45, 52, 68)),
        egui::StrokeKind::Inside,
    );

    let c = rect.center();
    let d = 3.8;
    ui.painter().line_segment(
        [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
        Stroke::new(1.6, x_color),
    );
    ui.painter().line_segment(
        [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
        Stroke::new(1.6, x_color),
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn apply_dark_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = Color32::from_rgb(13, 16, 22);
    visuals.panel_fill = Color32::from_rgb(13, 16, 22);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(30, 36, 48);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 55, 72);
    visuals.widgets.active.bg_fill = Color32::from_rgb(37, 99, 235);
    ctx.set_visuals(visuals);
}

fn apply_profile_bg(
    profile_name: String,
    profiles: &Arc<Mutex<ProfileStore>>,
    busy: &Arc<AtomicBool>,
    tx: &Sender<WorkerMsg>,
    ctx: &egui::Context,
) {
    if busy.swap(true, Ordering::SeqCst) {
        return;
    }

    let data_res = {
        let mut store = profiles.lock().unwrap();
        store.current = Some(profile_name.clone());
        store.load_profile_data(&profile_name)
    };

    let data = match data_res {
        Ok(d) => d,
        Err(e) => {
            busy.store(false, Ordering::SeqCst);
            let msg = format!("Erro ao ler perfil '{profile_name}': {e}");
            show_windows_toast("MAD68 Driver", &msg);
            let _ = tx.send(WorkerMsg::StatusUpdate(msg, true));
            ctx.request_repaint();
            return;
        }
    };

    let tx_clone = tx.clone();
    let busy_clone = Arc::clone(busy);
    let ctx_clone = ctx.clone();
    thread::spawn(move || {
        let start = std::time::Instant::now();
        let res = Mad68Device::connect().and_then(|dev| dev.apply_profile(&data));
        busy_clone.store(false, Ordering::SeqCst);
        match res {
            Ok(()) => {
                let ms = start.elapsed().as_millis();
                let msg = format!("Perfil '{profile_name}' aplicado ({ms} ms)");
                show_windows_toast("MAD68 Driver", &msg);
                let _ = tx_clone.send(WorkerMsg::ProfileAppliedInBg(
                    profile_name,
                    data,
                    msg,
                    false,
                ));
            }
            Err(e) => {
                let msg = format!("Falha ao aplicar '{profile_name}': {e}");
                show_windows_toast("MAD68 Driver", &msg);
                let _ = tx_clone.send(WorkerMsg::StatusUpdate(msg, true));
            }
        }
        ctx_clone.request_repaint();
    });
}

fn restore_native_window(ctx: &egui::Context) {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
        };
        let title: Vec<u16> = "MAD68 Driver (Rust Native)\0".encode_utf16().collect();
        unsafe {
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
        }
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

fn show_windows_toast(title: &str, body: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = tauri_winrt_notification::Toast::new(
            tauri_winrt_notification::Toast::POWERSHELL_APP_ID,
        )
        .title(title)
        .text1(body)
        .duration(tauri_winrt_notification::Duration::Short)
        .show();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (title, body);
    }
}

fn open_folder_in_explorer(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}
