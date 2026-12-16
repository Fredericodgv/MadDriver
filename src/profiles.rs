use crate::mad68::{DeadBand, KeyPerf, KeyboardFeature, LightInfo, COLS, ROWS, TOTAL_KEYS};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct MadProfileData {
    pub light_info: Option<LightInfo>,
    pub feature: Option<KeyboardFeature>,
    pub deadband: Option<DeadBand>,
    pub apcs: Vec<f32>,
    pub keys_rt: Vec<KeyPerf>,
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

        let profiles_dir = resolve_profiles_dir(&app_data);
        let _ = fs::create_dir_all(&profiles_dir);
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

    pub fn load_profile_data(&self, name: &str) -> Result<MadProfileData, String> {
        let item = self
            .profiles
            .get(&name.to_lowercase())
            .ok_or_else(|| format!("Perfil '{name}' não encontrado"))?;
        parse_mad_config_file(&item.path)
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

    Ok(MadProfileData {
        light_info,
        feature,
        deadband,
        apcs,
        keys_rt,
    })
}

fn resolve_profiles_dir(app_data: &Path) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("profiles");
            if p.exists() {
                return p;
            }
            if let Some(parent) = dir.parent() {
                let p2 = parent.join("profiles");
                if p2.exists() {
                    return p2;
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let p = cwd.join("profiles");
        if p.exists() {
            return p;
        }
    }
    app_data.join("profiles")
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
