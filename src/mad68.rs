use crate::profiles::MadProfileData;
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::thread;
use std::time::{Duration, Instant};

pub const MAD_VID: u16 = 0x373B;
pub const ROWS: usize = 5;
pub const COLS: usize = 15;
pub const TOTAL_KEYS: usize = ROWS * COLS;
pub const KEYMAP_LAYERS: usize = 2;

// DuckBread / VIA command IDs (Mu)
const CMD_GET_KB_VALUE: u8 = 0x02;
const CMD_SET_KB_VALUE: u8 = 0x03;
const CMD_KEYMAP_SET_ONE: u8 = 0x05;
const CMD_LIGHT_SET: u8 = 0x07;
const CMD_LIGHT_GET: u8 = 0x08;
const CMD_KEYMAP_GET_BUF: u8 = 0x12;
const CMD_KEYMAP_SET_BUF: u8 = 0x13;

// DuckBread custom sub-IDs (Bu)
const SUB_CUSTOM_ID: u8 = 0x96;
const SUB_DEADBAND: u8 = 0x0B;
const SUB_BUFFER_TOG_TH: u8 = 0x0D;
const SUB_BUFFER_RT: u8 = 0x0E;
const SUB_FEATURE: u8 = 0x11;
const SUB_SAVE_LAMPLIGHT: u8 = 0x12;
const SUB_CAL_START: u8 = 0x18;
const SUB_CAL_FINISH: u8 = 0x19;
const SUB_CAL_ADC_TRIP_COMP: u8 = 0x1C;
const SUB_RS_SOCD: u8 = 0x20;
const SUB_LIGHT_INFO: u8 = 0x41;
const SUB_SET_CUSTOM_LAMPLIGHT: u8 = 0x42;

const SOCD_SUB_GET: u8 = 0x01;
const SOCD_SUB_SET: u8 = 0x02;
pub const SOCD_SLOTS: usize = 8;

// Flash ops (Eu)
const FLASH_NORMAL: u8 = 0x00;
const FLASH_ERASE: u8 = 0x01;
const FLASH_WRITE: u8 = 0x02;
const FLASH_ERASE_AND_WRITE: u8 = 0x03;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LightInfo {
    pub effect: u8,
    pub speed: u8,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub brightness: u8,
}

impl Default for LightInfo {
    fn default() -> Self {
        Self {
            effect: 1,
            speed: 128,
            r: 59,
            g: 130,
            b: 246,
            brightness: 180,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardFeature {
    pub rgb_area: u8,
    pub wasd_switch: bool,
    pub mac_switch: bool,
    pub win_lock: bool,
    pub nkro_switch: bool,
}

impl Default for KeyboardFeature {
    fn default() -> Self {
        Self {
            rgb_area: 0,
            wasd_switch: false,
            mac_switch: false,
            win_lock: false,
            nkro_switch: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DeadBand {
    pub top: f32,
    pub bottom: f32,
}

impl Default for DeadBand {
    fn default() -> Self {
        Self {
            top: 0.16,
            bottom: 0.16,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct KeyPerf {
    pub apc: f32,
    pub rt_on: bool,
    pub rt_press: f32,
    pub rt_release: f32,
}

impl Default for KeyPerf {
    fn default() -> Self {
        Self {
            apc: 1.50,
            rt_on: false,
            rt_press: 0.30,
            rt_release: 0.30,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct SocdPair {
    pub slot: u8,
    /// 0=Off, 1=Rappy Snappy, 2=Last Input Priority (SOCD), 3=Key 1 Priority, 4=Key 2 Priority, 5=Neutral
    pub mode: u8,
    pub rs_apc_lv: u16,
    pub gapc_sw: u8,
    pub rt_sw: u8,
    pub key1_row: u8,
    pub key1_col: u8,
    pub key2_row: u8,
    pub key2_col: u8,
    pub layer: u8,
}

impl SocdPair {
    pub fn empty(slot: u8) -> Self {
        Self {
            slot,
            mode: 0,
            rs_apc_lv: 0,
            gapc_sw: 0,
            rt_sw: 0,
            key1_row: 0,
            key1_col: 0,
            key2_row: 0,
            key2_col: 0,
            layer: 0,
        }
    }

    pub fn from_raw(slot: u8, raw: &[u8]) -> Self {
        if raw.len() < 18 {
            return Self::empty(slot);
        }
        Self {
            slot,
            mode: raw[7],
            rs_apc_lv: u16::from_be_bytes([raw[9], raw[10]]),
            gapc_sw: raw[11],
            rt_sw: raw[12],
            key1_row: raw[13],
            key1_col: raw[14],
            key2_row: raw[15],
            key2_col: raw[16],
            layer: raw[17],
        }
    }

    pub fn to_raw_bytes(&self, cmd: u8, sub_field: u8) -> [u8; 32] {
        let mut raw = [0u8; 32];
        raw[0] = cmd;
        raw[1] = SUB_CUSTOM_ID;
        raw[2] = SUB_RS_SOCD;
        raw[5] = sub_field;
        raw[6] = self.slot;
        raw[7] = self.mode;
        raw[8] = self.slot;
        if self.mode != 0 {
            let apc = self.rs_apc_lv.to_be_bytes();
            raw[9] = apc[0];
            raw[10] = apc[1];
            raw[11] = self.gapc_sw;
            raw[12] = self.rt_sw;
            raw[13] = self.key1_row;
            raw[14] = self.key1_col;
            raw[15] = self.key2_row;
            raw[16] = self.key2_col;
            raw[17] = self.layer;
        }
        raw
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CalibrationKeyStatus {
    pub adc: u16,
    pub trip_mm: f32,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyAction {
    pub key_class: u8,
    pub key_id: u8,
}

impl Default for KeyAction {
    fn default() -> Self {
        Self {
            key_class: 0,
            key_id: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeyboardSnapshot {
    pub product_name: String,
    #[allow(dead_code)]
    pub product_id: u16,
    pub firmware_version: String,
    pub light: LightInfo,
    pub feature: KeyboardFeature,
    pub deadband: DeadBand,
    pub keys: Vec<KeyPerf>, // length = ROWS * COLS (75)
    pub socd: Vec<SocdPair>,
    pub keymap: Vec<Vec<KeyAction>>, // [layer][row * COLS + col]
}

impl Default for KeyboardSnapshot {
    fn default() -> Self {
        Self {
            product_name: "MAD68".to_string(),
            product_id: 0,
            firmware_version: String::new(),
            light: LightInfo::default(),
            feature: KeyboardFeature::default(),
            deadband: DeadBand::default(),
            keys: vec![KeyPerf::default(); TOTAL_KEYS],
            socd: (0..SOCD_SLOTS as u8).map(SocdPair::empty).collect(),
            keymap: vec![vec![KeyAction::default(); TOTAL_KEYS]; KEYMAP_LAYERS],
        }
    }
}

pub struct Mad68Device {
    device: HidDevice,
    pub product_name: String,
    pub product_id: u16,
}

impl Mad68Device {
    pub fn connect() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| format!("HidApi init error: {e}"))?;

        let info = api
            .device_list()
            .find(|d| d.vendor_id() == MAD_VID && d.usage_page() == 0xFF60 && d.usage() == 0x61)
            .or_else(|| {
                api.device_list()
                    .find(|d| d.vendor_id() == MAD_VID && d.usage_page() >= 0xFF00)
            })
            .ok_or_else(|| "Teclado MAD68 não encontrado".to_string())?;

        let product_name = info
            .product_string()
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("MAD68 ({:04X})", info.product_id()));
        let product_id = info.product_id();

        let device = info
            .open_device(&api)
            .map_err(|e| format!("Erro ao abrir MAD68: {e}"))?;

        Ok(Self {
            device,
            product_name,
            product_id,
        })
    }

    /// Sends a 32-byte Raw HID command (prepended with 0x00 report ID) and waits for matching response.
    pub fn transfer(&self, payload: &[u8; 32]) -> Result<[u8; 32], String> {
        let mut out = [0u8; 33];
        out[0] = 0x00;
        out[1..33].copy_from_slice(payload);

        self.device
            .write(&out)
            .map_err(|e| format!("Erro ao escrever HID: {e}"))?;

        let expected_cmd = payload[0];
        let deadline = Instant::now() + Duration::from_millis(600);
        let mut buf = [0u8; 64];

        while Instant::now() < deadline {
            match self.device.read_timeout(&mut buf, 50) {
                Ok(n) if n >= 32 => {
                    if buf[0] == expected_cmd {
                        let mut resp = [0u8; 32];
                        resp.copy_from_slice(&buf[..32]);
                        return Ok(resp);
                    }
                }
                Ok(_) => {}
                Err(e) => return Err(format!("Erro ao ler HID: {e}")),
            }
        }

        Err(format!("Timeout aguardando resposta HID (cmd {expected_cmd:#04x})"))
    }

    pub fn get_protocol_version(&self) -> Result<String, String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_GET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        let rx = self.transfer(&tx)?;
        Ok(format!("{:x}.{:02x}", rx[5], rx[6]))
    }

    pub fn get_light_info(&self) -> Result<LightInfo, String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_LIGHT_GET;
        tx[1] = SUB_LIGHT_INFO;
        let rx = self.transfer(&tx)?;
        Ok(LightInfo {
            effect: rx[2],
            speed: rx[4],
            r: rx[5],
            g: rx[6],
            b: rx[7],
            brightness: rx[8],
        })
    }

    pub fn set_light_info(&self, info: &LightInfo) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_LIGHT_SET;
        tx[1] = SUB_LIGHT_INFO;
        tx[2] = info.effect;
        tx[4] = info.speed;
        tx[5] = info.r;
        tx[6] = info.g;
        tx[7] = info.b;
        tx[8] = info.brightness;
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn get_feature(&self) -> Result<KeyboardFeature, String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_GET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_FEATURE;
        let rx = self.transfer(&tx)?;
        Ok(KeyboardFeature {
            rgb_area: rx[3],
            wasd_switch: rx[4] != 0,
            mac_switch: rx[5] != 0,
            win_lock: rx[6] != 0,
            nkro_switch: rx[7] != 0,
        })
    }

    pub fn set_feature(&self, feat: &KeyboardFeature) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_SET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_FEATURE;
        tx[3] = feat.rgb_area;
        tx[4] = u8::from(feat.wasd_switch);
        tx[5] = u8::from(feat.mac_switch);
        tx[6] = u8::from(feat.win_lock);
        tx[7] = u8::from(feat.nkro_switch);
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn get_deadband(&self) -> Result<DeadBand, String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_GET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_DEADBAND;
        let rx = self.transfer(&tx)?;
        let top = u16::from_be_bytes([rx[3], rx[4]]) as f32 * 0.01;
        let bottom = u16::from_be_bytes([rx[5], rx[6]]) as f32 * 0.01;
        Ok(DeadBand { top, bottom })
    }

    pub fn set_deadband(&self, db: DeadBand) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_SET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_DEADBAND;
        let top_u16 = (db.top.clamp(0.0, 2.0) * 100.0).round() as u16;
        let bot_u16 = (db.bottom.clamp(0.0, 2.0) * 100.0).round() as u16;
        tx[3..5].copy_from_slice(&top_u16.to_be_bytes());
        tx[5..7].copy_from_slice(&bot_u16.to_be_bytes());
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn get_tog_th_all_v2(&self) -> Result<Vec<f32>, String> {
        let chunks = (TOTAL_KEYS + 11) / 12;
        let mut result = Vec::with_capacity(chunks * 12);

        for i in 0..chunks {
            let offset = (i * 12) as u16;
            let mut tx = [0u8; 32];
            tx[0] = CMD_GET_KB_VALUE;
            tx[1] = SUB_CUSTOM_ID;
            tx[2] = SUB_BUFFER_TOG_TH;
            tx[5..7].copy_from_slice(&offset.to_be_bytes());
            tx[7] = 12;
            let rx = self.transfer(&tx)?;
            for k in 0..12 {
                let raw = u16::from_be_bytes([rx[8 + k * 2], rx[9 + k * 2]]);
                result.push((raw as f32 * 0.01).clamp(0.02, 4.0));
            }
        }

        result.truncate(TOTAL_KEYS);
        Ok(result)
    }

    pub fn set_tog_th_all_v2(&self, apcs: &[f32]) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(apcs.len() * 2);
        for &apc in apcs {
            let raw = (apc.clamp(0.02, 4.0) * 100.0).round() as u16;
            bytes.extend_from_slice(&raw.to_be_bytes());
        }

        let chunks: Vec<&[u8]> = bytes.chunks(22).collect();
        let total = chunks.len();
        for (i, chunk) in chunks.iter().enumerate() {
            let flash_op = if total == 1 {
                FLASH_ERASE_AND_WRITE
            } else if i == 0 {
                FLASH_ERASE
            } else if i == total - 1 {
                FLASH_WRITE
            } else {
                FLASH_NORMAL
            };

            let offset = (i * 11) as u16;
            let mut tx = [0u8; 32];
            tx[0] = CMD_SET_KB_VALUE;
            tx[1] = SUB_CUSTOM_ID;
            tx[2] = SUB_BUFFER_TOG_TH;
            tx[5..7].copy_from_slice(&offset.to_be_bytes());
            tx[7] = (chunk.len() / 2) as u8;
            tx[8] = flash_op;
            tx[9..9 + chunk.len()].copy_from_slice(chunk);

            self.transfer(&tx)?;
            if i == 0 || i == total - 1 {
                thread::sleep(Duration::from_millis(180));
            }
        }
        Ok(())
    }

    pub fn get_rt_all_v2(&self) -> Result<Vec<(bool, f32, f32)>, String> {
        let chunks = (TOTAL_KEYS + 3) / 4;
        let mut result = Vec::with_capacity(chunks * 4);

        for i in 0..chunks {
            let offset = (i * 4) as u16;
            let mut tx = [0u8; 32];
            tx[0] = CMD_GET_KB_VALUE;
            tx[1] = SUB_CUSTOM_ID;
            tx[2] = SUB_BUFFER_RT;
            tx[5..7].copy_from_slice(&offset.to_be_bytes());
            tx[7] = 4;
            let rx = self.transfer(&tx)?;
            for k in 0..4 {
                let base = 8 + k * 5;
                let on = rx[base] != 0;
                let release = (u16::from_be_bytes([rx[base + 1], rx[base + 2]]) as f32 * 0.01)
                    .clamp(0.02, 4.0);
                let press = (u16::from_be_bytes([rx[base + 3], rx[base + 4]]) as f32 * 0.01)
                    .clamp(0.02, 4.0);
                result.push((on, press, release));
            }
        }

        result.truncate(TOTAL_KEYS);
        Ok(result)
    }

    pub fn set_rt_all_v2(&self, keys: &[KeyPerf]) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(keys.len() * 5);
        for k in keys {
            bytes.push(u8::from(k.rt_on));
            let rel = (k.rt_release.clamp(0.02, 4.0) * 100.0).round() as u16;
            let prs = (k.rt_press.clamp(0.02, 4.0) * 100.0).round() as u16;
            bytes.extend_from_slice(&rel.to_be_bytes());
            bytes.extend_from_slice(&prs.to_be_bytes());
        }

        let chunks: Vec<&[u8]> = bytes.chunks(20).collect();
        let total = chunks.len();
        for (i, chunk) in chunks.iter().enumerate() {
            let flash_op = if total == 1 {
                FLASH_ERASE_AND_WRITE
            } else if i == 0 {
                FLASH_ERASE
            } else if i == total - 1 {
                FLASH_WRITE
            } else {
                FLASH_NORMAL
            };

            let offset = (i * 4) as u16;
            let mut tx = [0u8; 32];
            tx[0] = CMD_SET_KB_VALUE;
            tx[1] = SUB_CUSTOM_ID;
            tx[2] = SUB_BUFFER_RT;
            tx[5..7].copy_from_slice(&offset.to_be_bytes());
            tx[7] = (chunk.len() / 5) as u8;
            tx[8] = flash_op;
            tx[9..9 + chunk.len()].copy_from_slice(chunk);

            self.transfer(&tx)?;
            if i == 0 || i == total - 1 {
                thread::sleep(Duration::from_millis(180));
            }
        }
        Ok(())
    }

    pub fn set_custom_lamplight(&self, rows: &[Vec<[u8; 3]>]) -> Result<(), String> {
        for (r_idx, row) in rows.iter().take(ROWS).enumerate() {
            for (chunk_idx, chunk) in row.chunks(8).enumerate() {
                let mut tx = [0u8; 32];
                tx[0] = CMD_LIGHT_SET; // 0x07 (id_custom_set_value)
                tx[1] = SUB_SET_CUSTOM_LAMPLIGHT; // 0x42
                tx[2] = r_idx as u8;
                tx[3] = (chunk_idx * 8) as u8;
                tx[4] = chunk.len() as u8;
                for (k, rgb) in chunk.iter().enumerate() {
                    let base = 5 + k * 3;
                    tx[base] = rgb[0];
                    tx[base + 1] = rgb[1];
                    tx[base + 2] = rgb[2];
                }
                self.transfer(&tx)?;
            }
        }
        let mut save_tx = [0u8; 32];
        save_tx[0] = CMD_SET_KB_VALUE;
        save_tx[1] = SUB_CUSTOM_ID;
        save_tx[2] = SUB_SAVE_LAMPLIGHT;
        let _ = self.transfer(&save_tx);
        thread::sleep(Duration::from_millis(80));
        Ok(())
    }

    pub fn get_keymap_all(&self, layers: usize) -> Result<Vec<Vec<KeyAction>>, String> {
        let total_entries = layers * TOTAL_KEYS;
        let total_bytes = total_entries * 2;
        let mut flat = Vec::with_capacity(total_entries);
        let mut offset = 0usize;

        while offset < total_bytes {
            let chunk_len = (total_bytes - offset).min(28);
            let mut tx = [0u8; 32];
            tx[0] = CMD_KEYMAP_GET_BUF;
            tx[1..3].copy_from_slice(&(offset as u16).to_be_bytes());
            tx[3] = chunk_len as u8;
            let rx = self.transfer(&tx)?;
            for i in 0..(chunk_len / 2) {
                flat.push(KeyAction {
                    key_class: rx[4 + i * 2],
                    key_id: rx[5 + i * 2],
                });
            }
            offset += chunk_len;
        }

        let mut result = Vec::with_capacity(layers);
        for l in 0..layers {
            let start = l * TOTAL_KEYS;
            let end = start + TOTAL_KEYS;
            if end <= flat.len() {
                result.push(flat[start..end].to_vec());
            } else {
                result.push(vec![KeyAction::default(); TOTAL_KEYS]);
            }
        }
        Ok(result)
    }

    pub fn set_keymap_all(&self, keymap: &[Vec<KeyAction>]) -> Result<(), String> {
        let mut bytes = Vec::with_capacity(keymap.len() * TOTAL_KEYS * 2);
        for layer in keymap {
            for i in 0..TOTAL_KEYS {
                let act = layer.get(i).copied().unwrap_or_default();
                bytes.push(act.key_class);
                bytes.push(act.key_id);
            }
        }

        let mut offset = 0usize;
        while offset < bytes.len() {
            let chunk_len = (bytes.len() - offset).min(28);
            let mut tx = [0u8; 32];
            tx[0] = CMD_KEYMAP_SET_BUF;
            tx[1..3].copy_from_slice(&(offset as u16).to_be_bytes());
            tx[3] = chunk_len as u8;
            tx[4..4 + chunk_len].copy_from_slice(&bytes[offset..offset + chunk_len]);
            self.transfer(&tx)?;
            offset += chunk_len;
        }
        Ok(())
    }

    pub fn set_one_key_action(
        &self,
        layer: u8,
        row: u8,
        col: u8,
        action: KeyAction,
    ) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_KEYMAP_SET_ONE;
        tx[1] = layer;
        tx[2] = row;
        tx[3] = col;
        tx[4] = action.key_class;
        tx[5] = action.key_id;
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn start_calibration(&self) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_SET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_CAL_START;
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn finish_calibration(&self) -> Result<(), String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_SET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_CAL_FINISH;
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn get_calibration_status_v2(&self) -> Result<Vec<CalibrationKeyStatus>, String> {
        let chunks = (TOTAL_KEYS + 3) / 4;
        let mut result = Vec::with_capacity(chunks * 4);

        for i in 0..chunks {
            let offset = (i * 4) as u16;
            let mut tx = [0u8; 32];
            tx[0] = CMD_GET_KB_VALUE;
            tx[1] = SUB_CUSTOM_ID;
            tx[2] = SUB_CAL_ADC_TRIP_COMP;
            tx[5..7].copy_from_slice(&offset.to_be_bytes());
            tx[7] = 4;
            let rx = self.transfer(&tx)?;
            for k in 0..4 {
                let base = 8 + k * 5;
                let adc = u16::from_be_bytes([rx[base], rx[base + 1]]);
                let trip_mm =
                    (u16::from_be_bytes([rx[base + 2], rx[base + 3]]) as f32 * 0.01).clamp(0.0, 5.0);
                let complete = rx[base + 4] != 0;
                result.push(CalibrationKeyStatus {
                    adc,
                    trip_mm,
                    complete,
                });
            }
        }

        result.truncate(TOTAL_KEYS);
        Ok(result)
    }

    pub fn get_socd_slot(&self, slot: u8) -> Result<SocdPair, String> {
        let mut tx = [0u8; 32];
        tx[0] = CMD_GET_KB_VALUE;
        tx[1] = SUB_CUSTOM_ID;
        tx[2] = SUB_RS_SOCD;
        tx[5] = SOCD_SUB_GET;
        tx[6] = slot;
        tx[8] = slot;
        let rx = self.transfer(&tx)?;
        Ok(SocdPair::from_raw(slot, &rx))
    }

    pub fn set_socd_slot(&self, pair: &SocdPair) -> Result<(), String> {
        let tx = pair.to_raw_bytes(CMD_SET_KB_VALUE, SOCD_SUB_SET);
        self.transfer(&tx)?;
        Ok(())
    }

    pub fn read_snapshot(&self) -> Result<KeyboardSnapshot, String> {
        let firmware_version = self.get_protocol_version()?;
        let light = self.get_light_info().unwrap_or_default();
        let feature = self.get_feature().unwrap_or_default();
        let deadband = self.get_deadband().unwrap_or_default();
        let apcs = self.get_tog_th_all_v2().unwrap_or_else(|_| vec![1.5; TOTAL_KEYS]);
        let rts = self
            .get_rt_all_v2()
            .unwrap_or_else(|_| vec![(false, 0.3, 0.3); TOTAL_KEYS]);

        let mut keys = Vec::with_capacity(TOTAL_KEYS);
        for i in 0..TOTAL_KEYS {
            let (rt_on, rt_press, rt_release) = rts.get(i).copied().unwrap_or((false, 0.3, 0.3));
            keys.push(KeyPerf {
                apc: apcs.get(i).copied().unwrap_or(1.5),
                rt_on,
                rt_press,
                rt_release,
            });
        }

        let mut socd = Vec::with_capacity(SOCD_SLOTS);
        for slot in 0..SOCD_SLOTS as u8 {
            socd.push(self.get_socd_slot(slot).unwrap_or_else(|_| SocdPair::empty(slot)));
        }

        let keymap = self
            .get_keymap_all(KEYMAP_LAYERS)
            .unwrap_or_else(|_| vec![vec![KeyAction::default(); TOTAL_KEYS]; KEYMAP_LAYERS]);

        Ok(KeyboardSnapshot {
            product_name: self.product_name.clone(),
            product_id: self.product_id,
            firmware_version,
            light,
            feature,
            deadband,
            keys,
            socd,
            keymap,
        })
    }

    pub fn apply_profile(&self, data: &MadProfileData) -> Result<(), String> {
        if let Some(ref light) = data.light_info {
            let _ = self.set_light_info(light);
        }
        if !data.custom_lamplight.is_empty() {
            let _ = self.set_custom_lamplight(&data.custom_lamplight);
        }
        if let Some(ref feat) = data.feature {
            let _ = self.set_feature(feat);
        }
        if let Some(db) = data.deadband {
            let _ = self.set_deadband(db);
        }
        if !data.keymap.is_empty() {
            let _ = self.set_keymap_all(&data.keymap);
        }
        if !data.apcs.is_empty() {
            self.set_tog_th_all_v2(&data.apcs)?;
        }
        if !data.keys_rt.is_empty() {
            self.set_rt_all_v2(&data.keys_rt)?;
        }
        for pair in &data.socd_pairs {
            let _ = self.set_socd_slot(pair);
        }
        Ok(())
    }
}
