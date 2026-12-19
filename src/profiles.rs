use crate::mad68::{
    DeadBand, KeyAction, KeyPerf, KeyboardFeature, KeyboardSnapshot, LightInfo, SocdPair, COLS,
    KEYMAP_LAYERS, ROWS, SOCD_SLOTS, TOTAL_KEYS,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MadProfileData {
    pub light_info: Option<LightInfo>,
    pub custom_lamplight: Vec<Vec<[u8; 3]>>,
    pub feature: Option<KeyboardFeature>,
    pub deadband: Option<DeadBand>,
    pub apcs: Vec<f32>,
    pub keys_rt: Vec<KeyPerf>,
    pub socd_pairs: Vec<SocdPair>,
    pub keymap: Vec<Vec<KeyAction>>,
}

#[derive(Debug, Clone)]
pub struct ProfileItem {
    pub name: String,
    #[allow(dead_code)]
    pub filename: String,
    pub path: PathBuf,
}

pub struct ProfileStore {
    profiles_dir: PathBuf,
    order_file: PathBuf,
    profiles: HashMap<String, ProfileItem>,
    order: Vec<String>,
    pub current: Option<String>,
}

impl ProfileStore {
    pub fn new() -> Self {
        let app_data = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("mad68-driver");
        let _ = fs::create_dir_all(&app_data);

        let profiles_dir = app_data.join("profiles");
        let first_init = !profiles_dir.exists();
        let _ = fs::create_dir_all(&profiles_dir);
        if first_init {
            seed_initial_profiles(&profiles_dir);
        }
        let order_file = app_data.join("profiles-order.json");

        let order = fs::read_to_string(&order_file)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                vec![
                    "typing".to_string(),
                    "valorant".to_string(),
                    "gaming".to_string(),
                ]
            });

        let mut store = Self {
            profiles_dir,
            order_file,
            profiles: HashMap::new(),
            order,
            current: None,
        };
        store.reload();
        if let Some(first) = store.ordered_list().first() {
            store.current = Some(first.name.clone());
        }
        store
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.profiles_dir.clone()
    }

    pub fn reload(&mut self) {
        self.profiles.clear();
        let Ok(entries) = fs::read_dir(&self.profiles_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("mad-keyboard-config") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let filename = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string();
                    let name = strip_numeric_prefix(stem);
                    self.profiles.insert(
                        name.to_lowercase(),
                        ProfileItem {
                            name,
                            filename,
                            path,
                        },
                    );
                }
            }
        }
    }

    pub fn ordered_list(&self) -> Vec<ProfileItem> {
        let mut list: Vec<(usize, ProfileItem)> = self
            .profiles
            .values()
            .map(|p| {
                let idx = self
                    .order
                    .iter()
                    .position(|n| n.eq_ignore_ascii_case(&p.name))
                    .unwrap_or(9999);
                (idx, p.clone())
            })
            .collect();

        list.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase())));
        list.into_iter().map(|(_, p)| p).collect()
    }

    pub fn move_profile(&mut self, index: usize, delta: isize) -> bool {
        let list = self.ordered_list();
        let len = list.len();
        if index >= len {
            return false;
        }
        let target = index as isize + delta;
        if target < 0 || target >= len as isize {
            return false;
        }
        let mut names: Vec<String> = list.into_iter().map(|p| p.name.to_lowercase()).collect();
        let item = names.remove(index);
        names.insert(target as usize, item);
        self.order = names;
        self.save_order();
        true
    }

    pub fn save_order(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.order) {
            let _ = fs::write(&self.order_file, json);
        }
    }

    pub fn import_file(&mut self, src: &Path) -> Result<String, String> {
        if src.extension().and_then(|e| e.to_str()) != Some("mad-keyboard-config") {
            return Err("Esperado arquivo .mad-keyboard-config".to_string());
        }
        let file_name = src
            .file_name()
            .ok_or_else(|| "Nome inválido".to_string())?;
        let dest = self.profiles_dir.join(file_name);
        fs::copy(src, &dest).map_err(|e| format!("Erro ao copiar perfil: {e}"))?;
        self.reload();
        let stem = dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Perfil");
        Ok(strip_numeric_prefix(stem))
    }

    pub fn delete_profile(&mut self, name: &str) -> Result<(), String> {
        let key = name.to_lowercase();
        let item = self
            .profiles
            .get(&key)
            .cloned()
            .ok_or_else(|| format!("Perfil '{name}' não encontrado"))?;

        fs::remove_file(&item.path).map_err(|e| format!("Erro ao deletar arquivo: {e}"))?;
        self.order.retain(|n| !n.eq_ignore_ascii_case(&item.name));
        self.save_order();
        self.reload();

        if self
            .current
            .as_deref()
            .map(|c| c.eq_ignore_ascii_case(&item.name))
            .unwrap_or(false)
        {
            self.current = self.ordered_list().first().map(|p| p.name.clone());
        }
        Ok(())
    }

    pub fn load_profile_data(&self, name: &str) -> Result<MadProfileData, String> {
        let item = self
            .profiles
            .get(&name.to_lowercase())
            .ok_or_else(|| format!("Perfil '{name}' não encontrado"))?;
        parse_mad_config_file(&item.path)
    }

    pub fn save_snapshot_to_current(&self, snap: &KeyboardSnapshot) -> Result<String, String> {
        let cur = self
            .current
            .as_ref()
            .ok_or_else(|| "Nenhum perfil ativo selecionado".to_string())?;
        let item = self
            .profiles
            .get(&cur.to_lowercase())
            .ok_or_else(|| format!("Perfil '{cur}' não encontrado"))?;
        update_mad_config_file(&item.path, snap)?;
        Ok(item.name.clone())
    }

    pub fn current_index(&self) -> usize {
        let Some(ref cur) = self.current else {
            return 0;
        };
        self.ordered_list()
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(cur))
            .unwrap_or(0)
    }
}

pub fn parse_mad_config_file(path: &Path) -> Result<MadProfileData, String> {
    let raw_csv = fs::read_to_string(path).map_err(|e| format!("Erro ao ler arquivo: {e}"))?;
    let ascii_bytes: Vec<u8> = raw_csv
        .split(',')
        .filter_map(|s| s.trim().parse::<u8>().ok())
        .collect();
    let b64_outer = String::from_utf8(ascii_bytes).map_err(|e| format!("UTF-8 inválido: {e}"))?;
    let outer_bytes = B64
        .decode(b64_outer.trim())
        .map_err(|e| format!("Base64 externo inválido: {e}"))?;
    let outer_json: Value =
        serde_json::from_slice(&outer_bytes).map_err(|e| format!("JSON externo inválido: {e}"))?;

    let inner_b64 = outer_json
        .get("data")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Campo 'data' ausente no perfil".to_string())?;
    let inner_bytes = B64
        .decode(inner_b64.trim())
        .map_err(|e| format!("Base64 interno inválido: {e}"))?;
    let inner_json: Value =
        serde_json::from_slice(&inner_bytes).map_err(|e| format!("JSON interno inválido: {e}"))?;

    let data = inner_json.get("data").unwrap_or(&inner_json);

    let light_info = data.get("lightInfo").map(|v| LightInfo {
        effect: v.get("effect").and_then(|x| x.as_u64()).unwrap_or(1) as u8,
        speed: v.get("speed").and_then(|x| x.as_u64()).unwrap_or(128) as u8,
        r: v.pointer("/color/r").and_then(|x| x.as_u64()).unwrap_or(255) as u8,
        g: v.pointer("/color/g").and_then(|x| x.as_u64()).unwrap_or(255) as u8,
        b: v.pointer("/color/b").and_then(|x| x.as_u64()).unwrap_or(255) as u8,
        brightness: v.get("brightness").and_then(|x| x.as_u64()).unwrap_or(180) as u8,
    });

    let feature = data.get("feature").map(|v| KeyboardFeature {
        rgb_area: v.get("rgbArea").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
        wasd_switch: v.get("wasdSwitch").and_then(|x| x.as_u64()).unwrap_or(0) != 0,
        mac_switch: v.get("macSwitch").and_then(|x| x.as_u64()).unwrap_or(0) != 0,
        win_lock: v.get("winLock").and_then(|x| x.as_u64()).unwrap_or(0) != 0,
        nkro_switch: v.get("nKroSwitch").and_then(|x| x.as_u64()).unwrap_or(1) != 0,
    });

    let deadband = data.get("deadBand").map(|v| DeadBand {
        top: v.get("top").and_then(|x| x.as_f64()).unwrap_or(0.16) as f32,
        bottom: v.get("bottom").and_then(|x| x.as_f64()).unwrap_or(0.16) as f32,
    });

    let mut apcs = vec![1.50f32; TOTAL_KEYS];
    if let Some(rows) = data.get("togThs").and_then(|v| v.as_array()) {
        for (r_idx, row_val) in rows.iter().take(ROWS).enumerate() {
            if let Some(cols) = row_val.as_array() {
                for (c_idx, cell) in cols.iter().take(COLS).enumerate() {
                    if let Some(apc) = cell.get("apc").and_then(|x| x.as_f64()) {
                        let r = cell.get("row").and_then(|x| x.as_u64()).unwrap_or(r_idx as u64) as usize;
                        let c = cell.get("col").and_then(|x| x.as_u64()).unwrap_or(c_idx as u64) as usize;
                        if r < ROWS && c < COLS {
                            apcs[r * COLS + c] = apc as f32;
                        }
                    }
                }
            }
        }
    }

    let mut keys_rt = vec![KeyPerf::default(); TOTAL_KEYS];
    for i in 0..TOTAL_KEYS {
        keys_rt[i].apc = apcs[i];
    }
    if let Some(rows) = data.get("rtKeys").and_then(|v| v.as_array()) {
        for (r_idx, row_val) in rows.iter().take(ROWS).enumerate() {
            if let Some(cols) = row_val.as_array() {
                for (c_idx, cell) in cols.iter().take(COLS).enumerate() {
                    let r = cell.get("row").and_then(|x| x.as_u64()).unwrap_or(r_idx as u64) as usize;
                    let c = cell.get("col").and_then(|x| x.as_u64()).unwrap_or(c_idx as u64) as usize;
                    if r < ROWS && c < COLS {
                        let idx = r * COLS + c;
                        keys_rt[idx].rt_on = cell.get("on").and_then(|x| x.as_u64()).unwrap_or(0) != 0;
                        keys_rt[idx].rt_release = cell.get("release").and_then(|x| x.as_f64()).unwrap_or(0.3) as f32;
                        keys_rt[idx].rt_press = cell.get("press").and_then(|x| x.as_f64()).unwrap_or(0.3) as f32;
                    }
                }
            }
        }
    }

    let mut socd_pairs = Vec::with_capacity(SOCD_SLOTS);
    for slot in 0..SOCD_SLOTS as u8 {
        let slot_key = slot.to_string();
        let pair = data
            .pointer(&format!("/advancedAction/rsActions/{slot_key}/raw"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                let bytes: Vec<u8> = arr
                    .iter()
                    .filter_map(|x| x.as_u64().map(|n| n as u8))
                    .collect();
                SocdPair::from_raw(slot, &bytes)
            })
            .unwrap_or_else(|| SocdPair::empty(slot));
        socd_pairs.push(pair);
    }

    let mut custom_lamplight = Vec::new();
    if let Some(rows) = data.get("customLamplight").and_then(|v| v.as_array()) {
        for row_val in rows.iter().take(ROWS) {
            let mut row_rgb = Vec::with_capacity(COLS);
            if let Some(cols) = row_val.as_array() {
                for cell in cols.iter().take(COLS) {
                    if let Some(arr) = cell.as_array() {
                        let r = arr.first().and_then(|x| x.as_u64()).unwrap_or(0) as u8;
                        let g = arr.get(1).and_then(|x| x.as_u64()).unwrap_or(0) as u8;
                        let b = arr.get(2).and_then(|x| x.as_u64()).unwrap_or(0) as u8;
                        row_rgb.push([r, g, b]);
                    } else {
                        row_rgb.push([0, 0, 0]);
                    }
                }
            }
            if !row_rgb.is_empty() {
                custom_lamplight.push(row_rgb);
            }
        }
    }

    let mut keymap = Vec::new();
    if let Some(layers) = data.get("keyboardAction").and_then(|v| v.as_array()) {
        for layer_val in layers.iter().take(KEYMAP_LAYERS) {
            let mut layer_keys = vec![KeyAction::default(); TOTAL_KEYS];
            if let Some(rows) = layer_val.as_array() {
                for (r_idx, row_val) in rows.iter().take(ROWS).enumerate() {
                    if let Some(cols) = row_val.as_array() {
                        for (c_idx, cell) in cols.iter().take(COLS).enumerate() {
                            let key_class =
                                cell.get("keyClass").and_then(|x| x.as_u64()).unwrap_or(0) as u8;
                            let key_id =
                                cell.get("keyId").and_then(|x| x.as_u64()).unwrap_or(0) as u8;
                            layer_keys[r_idx * COLS + c_idx] = KeyAction { key_class, key_id };
                        }
                    }
                }
            }
            keymap.push(layer_keys);
        }
    }

    Ok(MadProfileData {
        light_info,
        custom_lamplight,
        feature,
        deadband,
        apcs,
        keys_rt,
        socd_pairs,
        keymap,
    })
}

pub fn update_mad_config_file(path: &Path, snap: &KeyboardSnapshot) -> Result<(), String> {
    let raw_csv = fs::read_to_string(path).map_err(|e| format!("Erro ao ler perfil: {e}"))?;
    let ascii_bytes: Vec<u8> = raw_csv
        .split(',')
        .filter_map(|s| s.trim().parse::<u8>().ok())
        .collect();
    let b64_outer = String::from_utf8(ascii_bytes).map_err(|e| format!("UTF-8 inválido: {e}"))?;
    let outer_bytes = B64
        .decode(b64_outer.trim())
        .map_err(|e| format!("Base64 externo inválido: {e}"))?;
    let mut outer_json: Value =
        serde_json::from_slice(&outer_bytes).map_err(|e| format!("JSON externo inválido: {e}"))?;

    let inner_b64 = outer_json
        .get("data")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Campo 'data' ausente no perfil".to_string())?;
    let inner_bytes = B64
        .decode(inner_b64.trim())
        .map_err(|e| format!("Base64 interno inválido: {e}"))?;
    let mut inner_json: Value =
        serde_json::from_slice(&inner_bytes).map_err(|e| format!("JSON interno inválido: {e}"))?;

    let target = if inner_json.get("data").is_some() {
        inner_json.get_mut("data").unwrap()
    } else {
        &mut inner_json
    };

    target["lightInfo"] = json!({
        "effect": snap.light.effect,
        "speed": snap.light.speed,
        "color": { "r": snap.light.r, "g": snap.light.g, "b": snap.light.b },
        "brightness": snap.light.brightness
    });

    target["feature"] = json!({
        "rgbArea": snap.feature.rgb_area,
        "wasdSwitch": u8::from(snap.feature.wasd_switch),
        "macSwitch": u8::from(snap.feature.mac_switch),
        "winLock": u8::from(snap.feature.win_lock),
        "nKroSwitch": u8::from(snap.feature.nkro_switch)
    });

    target["deadBand"] = json!({
        "top": (snap.deadband.top * 100.0).round() / 100.0,
        "bottom": (snap.deadband.bottom * 100.0).round() / 100.0
    });

    // Update togThs & rtKeys rows 0..ROWS while preserving any extra rows if present
    let mut tog_rows = Vec::with_capacity(ROWS);
    let mut rt_rows = Vec::with_capacity(ROWS);
    for r in 0..ROWS {
        let mut tog_row = Vec::with_capacity(COLS);
        let mut rt_row = Vec::with_capacity(COLS);
        for c in 0..COLS {
            let k = snap.keys.get(r * COLS + c).copied().unwrap_or_default();
            tog_row.push(json!({
                "row": r,
                "col": c,
                "apc": (k.apc * 100.0).round() / 100.0
            }));
            rt_row.push(json!({
                "row": r,
                "col": c,
                "on": u8::from(k.rt_on),
                "release": (k.rt_release * 100.0).round() / 100.0,
                "press": (k.rt_press * 100.0).round() / 100.0
            }));
        }
        tog_rows.push(Value::Array(tog_row));
        rt_rows.push(Value::Array(rt_row));
    }
    target["togThs"] = Value::Array(tog_rows);
    target["rtKeys"] = Value::Array(rt_rows);

    // Update keyboardAction layers 0..snap.keymap.len() while preserving extra layers if present
    if !snap.keymap.is_empty() {
        let mut existing_layers = target
            .get("keyboardAction")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        for (l_idx, layer_keys) in snap.keymap.iter().enumerate() {
            let mut rows_json = Vec::with_capacity(ROWS);
            for r in 0..ROWS {
                let mut cols_json = Vec::with_capacity(COLS);
                for c in 0..COLS {
                    let act = layer_keys.get(r * COLS + c).copied().unwrap_or_default();
                    cols_json.push(json!({
                        "keyClass": act.key_class,
                        "keyId": act.key_id
                    }));
                }
                rows_json.push(Value::Array(cols_json));
            }
            let new_layer = Value::Array(rows_json);
            if l_idx < existing_layers.len() {
                existing_layers[l_idx] = new_layer;
            } else {
                existing_layers.push(new_layer);
            }
        }
        target["keyboardAction"] = Value::Array(existing_layers);
    }

    // Update advancedAction.rsActions slots 0..SOCD_SLOTS
    if target.get("advancedAction").is_none() || !target["advancedAction"].is_object() {
        target["advancedAction"] = json!({
            "tapDanceActions": {},
            "dksActions": {},
            "rsActions": {}
        });
    }
    if target["advancedAction"].get("rsActions").is_none()
        || !target["advancedAction"]["rsActions"].is_object()
    {
        target["advancedAction"]["rsActions"] = json!({});
    }
    for pair in &snap.socd {
        let raw = pair.to_raw_bytes(0x02, 0x01);
        target["advancedAction"]["rsActions"][pair.slot.to_string()] = json!({
            "raw": raw.to_vec()
        });
    }

    let new_inner_str =
        serde_json::to_string(&inner_json).map_err(|e| format!("Erro JSON interno: {e}"))?;
    outer_json["data"] = Value::String(B64.encode(new_inner_str.as_bytes()));

    let new_outer_str =
        serde_json::to_string(&outer_json).map_err(|e| format!("Erro JSON externo: {e}"))?;
    let new_b64_outer = B64.encode(new_outer_str.as_bytes());
    let csv_out: String = new_b64_outer
        .as_bytes()
        .iter()
        .map(|b| b.to_string())
        .collect::<Vec<_>>()
        .join(",");

    fs::write(path, csv_out).map_err(|e| format!("Erro ao gravar arquivo de perfil: {e}"))?;
    Ok(())
}

fn seed_initial_profiles(dest_dir: &Path) {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("profiles"));
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("profiles"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("profiles"));
    }

    for src_dir in candidates {
        if src_dir.exists() && src_dir != dest_dir {
            if let Ok(entries) = fs::read_dir(&src_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("mad-keyboard-config") {
                        if let Some(name) = p.file_name() {
                            let _ = fs::copy(&p, dest_dir.join(name));
                        }
                    }
                }
            }
            break;
        }
    }
}

fn strip_numeric_prefix(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && matches!(bytes[i] as char, '.' | '_' | '-' | ' ') {
        let mut j = i;
        while j < bytes.len() && matches!(bytes[j] as char, '.' | '_' | '-' | ' ') {
            j += 1;
        }
        if j < bytes.len() {
            return name[j..].to_string();
        }
    }
    name.to_string()
}
