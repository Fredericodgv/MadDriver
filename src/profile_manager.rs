use crate::hid_manager::CachedHidSequence;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileEntry {
    pub name: String,
    pub filename: String,
    pub cached_hid: bool,
}

#[derive(Debug, Clone)]
struct StoredProfile {
    raw_name: String,
    display_name: String,
    filename: String,
    path: PathBuf,
}

pub struct ProfileManager {
    profiles_dir: PathBuf,
    cache_dir: PathBuf,
    order_file: PathBuf,
    profiles: Mutex<HashMap<String, StoredProfile>>,
    custom_order: Mutex<Vec<String>>,
    current_profile: Mutex<Option<String>>,
}

impl ProfileManager {
    pub fn new(profiles_dir: PathBuf, cache_dir: PathBuf, order_file: PathBuf) -> Self {
        let _ = fs::create_dir_all(&profiles_dir);
        let _ = fs::create_dir_all(&cache_dir);
        if let Some(parent) = order_file.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let initial_order = fs::read_to_string(&order_file)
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

        let manager = Self {
            profiles_dir,
            cache_dir,
            order_file,
            profiles: Mutex::new(HashMap::new()),
            custom_order: Mutex::new(initial_order),
            current_profile: Mutex::new(None),
        };
        manager.load_profiles();
        manager
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.profiles_dir.clone()
    }

    pub fn load_profiles(&self) {
        let mut map = match self.profiles.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        map.clear();

        let entries = match fs::read_dir(&self.profiles_dir) {
            Ok(e) => e,
            Err(_) => return,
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
                    let display_name = strip_numeric_prefix(stem);
                    map.insert(
                        stem.to_string(),
                        StoredProfile {
                            raw_name: stem.to_string(),
                            display_name,
                            filename,
                            path,
                        },
                    );
                }
            }
        }
    }

    /// Sets custom profile order and optionally persists it to disk. Returns true if changed.
    pub fn set_custom_order(&self, names: Vec<String>, persist: bool) -> bool {
        if names.is_empty() {
            return false;
        }
        let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
        if let Ok(mut guard) = self.custom_order.lock() {
            if *guard == lower && !persist {
                return false;
            }
            let changed = *guard != lower;
            *guard = lower.clone();
            if persist {
                if let Ok(json) = serde_json::to_string_pretty(&lower) {
                    let _ = fs::write(&self.order_file, json);
                }
            }
            return changed || persist;
        }
        false
    }

    pub fn get_saved_order(&self) -> Vec<String> {
        self.custom_order
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn get_profiles(&self) -> Vec<ProfileEntry> {
        let order_ref = self
            .custom_order
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        let map = match self.profiles.lock() {
            Ok(g) => g,
            Err(_) => return vec![],
        };

        let mut items: Vec<(usize, String, String, bool)> = map
            .values()
            .map(|p| {
                let lower = p.display_name.to_lowercase();
                let sort_key = order_ref
                    .iter()
                    .position(|x| x == &lower)
                    .or_else(|| parse_numeric_prefix(&p.raw_name))
                    .unwrap_or(999);
                let cached = self.has_hid_cache(&p.display_name);
                (sort_key, p.display_name.clone(), p.filename.clone(), cached)
            })
            .collect();

        items.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));

        items
            .into_iter()
            .map(|(_, name, filename, cached_hid)| ProfileEntry {
                name,
                filename,
                cached_hid,
            })
            .collect()
    }

    pub fn get_current_profile(&self) -> Option<String> {
        self.current_profile.lock().ok().and_then(|g| g.clone())
    }

    pub fn set_current_profile(&self, name: String) {
        if let Ok(mut g) = self.current_profile.lock() {
            *g = Some(name);
        }
    }

    pub fn get_current_profile_index(&self) -> Option<usize> {
        let current = self.get_current_profile()?;
        let profiles = self.get_profiles();
        profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&current))
    }

    pub fn add_profile_file(&self, src_path: &Path) -> Result<String, String> {
        if !src_path.exists() {
            return Err("Arquivo não encontrado".to_string());
        }
        if src_path.extension().and_then(|e| e.to_str()) != Some("mad-keyboard-config") {
            return Err("Extensão inválida. Esperado .mad-keyboard-config".to_string());
        }
        let file_name = src_path
            .file_name()
            .ok_or_else(|| "Nome de arquivo inválido".to_string())?;
        let dest = self.profiles_dir.join(file_name);
        fs::copy(src_path, &dest).map_err(|e| format!("Erro ao copiar perfil: {e}"))?;
        self.load_profiles();
        let stem = dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Perfil");
        Ok(strip_numeric_prefix(stem))
    }

    pub fn get_profile_bytes(&self, name: &str) -> Option<Vec<u8>> {
        let map = self.profiles.lock().ok()?;
        let found = map
            .values()
            .find(|p| p.display_name.eq_ignore_ascii_case(name) || p.raw_name.eq_ignore_ascii_case(name))?;
        fs::read(&found.path).ok()
    }

    fn cache_path_for(&self, profile_name: &str) -> PathBuf {
        let slug: String = profile_name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.cache_dir.join(format!("{slug}.json"))
    }

    pub fn has_hid_cache(&self, profile_name: &str) -> bool {
        self.cache_path_for(profile_name).exists()
    }

    pub fn save_hid_cache(&self, seq: &CachedHidSequence) -> Result<(), String> {
        let path = self.cache_path_for(&seq.profile_name);
        let json = serde_json::to_string_pretty(seq)
            .map_err(|e| format!("Erro ao serializar cache HID: {e}"))?;
        fs::write(path, json).map_err(|e| format!("Erro ao gravar cache HID: {e}"))
    }

    pub fn load_hid_cache(&self, profile_name: &str) -> Option<CachedHidSequence> {
        let path = self.cache_path_for(profile_name);
        let content = fs::read_to_string(path).ok()?;
        serde_json::from_str(&content).ok()
    }
}

fn strip_numeric_prefix(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() {
        let sep = bytes[i] as char;
        if matches!(sep, '.' | '_' | '-' | ' ') {
            let mut j = i;
            while j < bytes.len() && matches!(bytes[j] as char, '.' | '_' | '-' | ' ') {
                j += 1;
            }
            if j < bytes.len() {
                return name[j..].to_string();
            }
        }
    }
    name.to_string()
}

fn parse_numeric_prefix(name: &str) -> Option<usize> {
    let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<usize>().ok()
    }
}
