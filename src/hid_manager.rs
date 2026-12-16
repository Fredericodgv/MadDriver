use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

pub fn debug_log(msg: &str) {
    let path = std::env::temp_dir().join("mad68-hid.log");
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}
use std::thread;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidDeviceInfoDto {
    pub device_id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_name: String,
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HidDeviceFilter {
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub usage_page: Option<u16>,
    pub usage: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidInputReportEvent {
    pub device_id: String,
    pub report_id: u8,
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordedHidPacket {
    /// "output" or "feature"
    pub kind: String,
    pub report_id: u8,
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedHidSequence {
    pub profile_name: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub packets: Vec<RecordedHidPacket>,
}

struct OpenDeviceHandle {
    device: Arc<Mutex<HidDevice>>,
    stop_flag: Arc<AtomicBool>,
    info: HidDeviceInfoDto,
}

struct RecordingSession {
    profile_name: String,
    device_info: Option<HidDeviceInfoDto>,
    packets: Vec<RecordedHidPacket>,
    started_at: Instant,
    last_packet_at: Instant,
}

pub struct HidManager {
    open_devices: Mutex<HashMap<String, OpenDeviceHandle>>,
    recording: Mutex<Option<RecordingSession>>,
}

impl HidManager {
    pub fn new() -> Self {
        Self {
            open_devices: Mutex::new(HashMap::new()),
            recording: Mutex::new(None),
        }
    }

    /// Enumerates all HID devices matching optional filters.
    pub fn list_devices(&self, filters: Option<Vec<HidDeviceFilter>>) -> Result<Vec<HidDeviceInfoDto>, String> {
        let api = HidApi::new().map_err(|e| format!("Falha ao inicializar HidApi: {e}"))?;
        let mut results = Vec::new();

        for dev in api.device_list() {
            let path = dev.path().to_string_lossy().to_string();
            let vid = dev.vendor_id();
            let pid = dev.product_id();
            let usage_page = dev.usage_page();
            let usage = dev.usage();
            let product_name = dev
                .product_string()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("HID {:04x}:{:04x}", vid, pid));

            let dto = HidDeviceInfoDto {
                device_id: path,
                vendor_id: vid,
                product_id: pid,
                product_name,
                usage_page,
                usage,
                interface_number: dev.interface_number(),
            };

            if let Some(ref flist) = filters {
                if !flist.is_empty() && !matches_any_filter(&dto, flist) {
                    continue;
                }
            }

            results.push(dto);
        }

        Ok(results)
    }

    /// Auto-selects the best matching HID device (prioritizing Vendor-Defined collections >= 0xFF00).
    pub fn request_device(&self, filters: Vec<HidDeviceFilter>) -> Result<Vec<HidDeviceInfoDto>, String> {
        let mut candidates = self.list_devices(if filters.is_empty() { None } else { Some(filters.clone()) })?;

        // If strict filter matched nothing (e.g. driver passes usagePage: 0x1, usage: 0x0 on Windows),
        // retry matching only VID + PID.
        if candidates.is_empty() && !filters.is_empty() {
            let relaxed: Vec<HidDeviceFilter> = filters
                .iter()
                .map(|f| HidDeviceFilter {
                    vendor_id: f.vendor_id,
                    product_id: f.product_id,
                    usage_page: None,
                    usage: None,
                })
                .collect();
            candidates = self.list_devices(Some(relaxed))?;
        }

        if candidates.is_empty() {
            return Ok(vec![]);
        }

        // Priority 1: Vendor-Defined collection (usage_page >= 0xFF00)
        if let Some(dev) = candidates.iter().find(|d| d.usage_page >= 0xFF00) {
            return Ok(vec![dev.clone()]);
        }

        // Priority 2: Not standard boot keyboard (usage_page 1, usage 6)
        if let Some(dev) = candidates
            .iter()
            .find(|d| !(d.usage_page == 0x0001 && d.usage == 0x0006))
        {
            return Ok(vec![dev.clone()]);
        }

        Ok(vec![candidates[0].clone()])
    }

    /// Opens a HID device by path and starts its background inputreport reader thread.
    pub fn open_device(
        &self,
        device_id: String,
        on_report: Channel<HidInputReportEvent>,
    ) -> Result<(), String> {
        {
            let map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
            if map.contains_key(&device_id) {
                return Ok(());
            }
        }

        let api = HidApi::new().map_err(|e| format!("HidApi init error: {e}"))?;
        let info = api
            .device_list()
            .find(|d| d.path().to_string_lossy() == device_id)
            .map(|d| HidDeviceInfoDto {
                device_id: device_id.clone(),
                vendor_id: d.vendor_id(),
                product_id: d.product_id(),
                product_name: d
                    .product_string()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("HID {:04x}:{:04x}", d.vendor_id(), d.product_id())),
                usage_page: d.usage_page(),
                usage: d.usage(),
                interface_number: d.interface_number(),
            })
            .ok_or_else(|| format!("Dispositivo HID não encontrado: {device_id}"))?;

        let c_path = CString::new(device_id.as_str()).map_err(|e| format!("Caminho inválido: {e}"))?;
        debug_log(&format!("[open_device] opening {:04x}:{:04x} up={:#x} u={:#x} path={}", info.vendor_id, info.product_id, info.usage_page, info.usage, device_id));
        let device = api
            .open_path(c_path.as_c_str())
            .map_err(|e| {
                let err = format!("Erro ao abrir dispositivo HID: {e}");
                debug_log(&format!("[open_device] ERR: {err}"));
                err
            })?;
        let _ = device.set_blocking_mode(false);
        debug_log("[open_device] OK");

        let dev_arc = Arc::new(Mutex::new(device));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let reader_dev = Arc::clone(&dev_arc);
        let reader_stop = Arc::clone(&stop_flag);
        let reader_id = device_id.clone();

        thread::spawn(move || {
            let mut buf = [0u8; 256];
            while !reader_stop.load(Ordering::Relaxed) {
                let read_res = {
                    if let Ok(guard) = reader_dev.lock() {
                        guard.read(&mut buf)
                    } else {
                        break;
                    }
                };

                match read_res {
                    Ok(n) if n > 0 => {
                        let event = HidInputReportEvent {
                            device_id: reader_id.clone(),
                            report_id: 0,
                            data_b64: B64.encode(&buf[..n]),
                        };
                        if let Err(e) = on_report.send(event) {
                            debug_log(&format!("[channel.send] ERR: {e}"));
                        }
                    }
                    Ok(_) => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(e) => {
                        debug_log(&format!("[read] ERR: {e}"));
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        let mut map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
        map.insert(
            device_id,
            OpenDeviceHandle {
                device: dev_arc,
                stop_flag,
                info,
            },
        );
        Ok(())
    }

    pub fn close_device(&self, device_id: &str) -> Result<(), String> {
        let mut map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
        if let Some(handle) = map.remove(device_id) {
            handle.stop_flag.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Closes all WebView-opened HID handles (called when destroying the WebView to free resources).
    pub fn close_all(&self) {
        if let Ok(mut map) = self.open_devices.lock() {
            for (_, handle) in map.drain() {
                handle.stop_flag.store(true, Ordering::Relaxed);
            }
        }
    }

    pub fn send_report(&self, device_id: &str, report_id: u8, data_b64: &str) -> Result<(), String> {
        let payload = B64.decode(data_b64).map_err(|e| format!("Base64 inválido: {e}"))?;
        let packet = build_hid_packet(report_id, &payload);

        let (dev_arc, info) = {
            let map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
            let h = map
                .get(device_id)
                .ok_or_else(|| format!("Dispositivo não está aberto: {device_id}"))?;
            (Arc::clone(&h.device), h.info.clone())
        };

        {
            let guard = dev_arc.lock().map_err(|_| "Device mutex poisoned")?;
            guard
                .write(&packet)
                .map_err(|e| {
                    let err = format!("Erro em hid write: {e}");
                    debug_log(&format!("[send_report] ERR: {err}"));
                    err
                })?;
        }

        self.maybe_record_packet("output", report_id, data_b64, &info);
        Ok(())
    }

    pub fn send_feature_report(&self, device_id: &str, report_id: u8, data_b64: &str) -> Result<(), String> {
        let payload = B64.decode(data_b64).map_err(|e| format!("Base64 inválido: {e}"))?;
        let packet = build_hid_packet(report_id, &payload);

        let (dev_arc, info) = {
            let map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
            let h = map
                .get(device_id)
                .ok_or_else(|| format!("Dispositivo não está aberto: {device_id}"))?;
            (Arc::clone(&h.device), h.info.clone())
        };

        {
            let guard = dev_arc.lock().map_err(|_| "Device mutex poisoned")?;
            guard
                .send_feature_report(&packet)
                .map_err(|e| {
                    let err = format!("Erro em send_feature_report: {e}");
                    debug_log(&format!("[send_feature] ERR: {err}"));
                    err
                })?;
        }

        self.maybe_record_packet("feature", report_id, data_b64, &info);
        Ok(())
    }

    pub fn receive_feature_report(&self, device_id: &str, report_id: u8) -> Result<String, String> {
        let dev_arc = {
            let map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
            let h = map
                .get(device_id)
                .ok_or_else(|| format!("Dispositivo não está aberto: {device_id}"))?;
            Arc::clone(&h.device)
        };

        let mut buf = [0u8; 65];
        buf[0] = report_id;

        let len = {
            let guard = dev_arc.lock().map_err(|_| "Device mutex poisoned")?;
            guard
                .get_feature_report(&mut buf)
                .map_err(|e| format!("Erro em get_feature_report: {e}"))?
        };

        Ok(B64.encode(&buf[..len]))
    }

    /// Starts recording outgoing HID packets for a profile switch so we can replay them later without WebView.
    pub fn start_recording(&self, profile_name: String) {
        if let Ok(mut rec) = self.recording.lock() {
            let now = Instant::now();
            *rec = Some(RecordingSession {
                profile_name,
                device_info: None,
                packets: Vec::new(),
                started_at: now,
                last_packet_at: now,
            });
        }
    }

    /// Finishes recording and returns the captured HID sequence (if any packets were sent).
    pub fn stop_recording(&self) -> Option<CachedHidSequence> {
        let session = self.recording.lock().ok()?.take()?;
        if session.packets.is_empty() {
            return None;
        }
        let info = session.device_info?;
        Some(CachedHidSequence {
            profile_name: session.profile_name,
            vendor_id: info.vendor_id,
            product_id: info.product_id,
            usage_page: info.usage_page,
            usage: info.usage,
            packets: session.packets,
        })
    }

    fn maybe_record_packet(&self, kind: &str, report_id: u8, data_b64: &str, info: &HidDeviceInfoDto) {
        if let Ok(mut guard) = self.recording.lock() {
            if let Some(ref mut session) = *guard {
                // Cap recording window at 15 seconds to avoid capturing unrelated traffic
                if session.started_at.elapsed() > Duration::from_secs(15) {
                    return;
                }
                if session.device_info.is_none() {
                    session.device_info = Some(info.clone());
                }
                session.last_packet_at = Instant::now();
                session.packets.push(RecordedHidPacket {
                    kind: kind.to_string(),
                    report_id,
                    data_b64: data_b64.to_string(),
                });
            }
        }
    }

    /// Replays a cached HID packet sequence directly to the MAD68 keyboard without opening WebView!
    pub fn replay_sequence(&self, seq: &CachedHidSequence) -> Result<usize, String> {
        if seq.packets.is_empty() {
            return Err("Sequência HID vazia".to_string());
        }

        // First check if the target device is already open (e.g. WebView open)
        let existing_dev = {
            let map = self.open_devices.lock().map_err(|_| "Mutex poisoned")?;
            map.values()
                .find(|h| {
                    h.info.vendor_id == seq.vendor_id
                        && h.info.product_id == seq.product_id
                        && h.info.usage_page == seq.usage_page
                })
                .map(|h| Arc::clone(&h.device))
        };

        if let Some(dev_arc) = existing_dev {
            let guard = dev_arc.lock().map_err(|_| "Device mutex poisoned")?;
            return send_packet_sequence(&guard, &seq.packets);
        }

        // Otherwise open the HID device directly via hidapi (zero-WebView background path!)
        let api = HidApi::new().map_err(|e| format!("HidApi init error: {e}"))?;
        let target = api
            .device_list()
            .find(|d| {
                d.vendor_id() == seq.vendor_id
                    && d.product_id() == seq.product_id
                    && d.usage_page() == seq.usage_page
                    && d.usage() == seq.usage
            })
            .or_else(|| {
                api.device_list().find(|d| {
                    d.vendor_id() == seq.vendor_id
                        && d.product_id() == seq.product_id
                        && d.usage_page() >= 0xFF00
                })
            })
            .ok_or_else(|| {
                format!(
                    "Teclado MAD68 ({:04x}:{:04x}) não conectado",
                    seq.vendor_id, seq.product_id
                )
            })?;

        let device = target
            .open_device(&api)
            .map_err(|e| format!("Erro ao abrir MAD68 via HID: {e}"))?;

        send_packet_sequence(&device, &seq.packets)
    }
}

fn build_hid_packet(report_id: u8, payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(1 + payload.len());
    packet.push(report_id);
    packet.extend_from_slice(payload);
    packet
}

fn send_packet_sequence(device: &HidDevice, packets: &[RecordedHidPacket]) -> Result<usize, String> {
    let mut drain_buf = [0u8; 65];
    let mut sent = 0usize;

    for pkt in packets {
        let payload = B64
            .decode(&pkt.data_b64)
            .map_err(|e| format!("Pacote corrompido no cache: {e}"))?;
        let raw = build_hid_packet(pkt.report_id, &payload);

        if pkt.kind == "feature" {
            device
                .send_feature_report(&raw)
                .map_err(|e| format!("Erro ao enviar feature report #{sent}: {e}"))?;
        } else {
            device
                .write(&raw)
                .map_err(|e| format!("Erro ao enviar output report #{sent}: {e}"))?;
        }

        sent += 1;
        // Brief read/pace to let keyboard MCU acknowledge the packet
        let _ = device.read_timeout(&mut drain_buf, 8);
    }

    Ok(sent)
}

fn matches_any_filter(dev: &HidDeviceInfoDto, filters: &[HidDeviceFilter]) -> bool {
    filters.iter().any(|f| {
        if let Some(vid) = f.vendor_id {
            if dev.vendor_id != vid {
                return false;
            }
        }
        if let Some(pid) = f.product_id {
            if dev.product_id != pid {
                return false;
            }
        }
        if let Some(up) = f.usage_page {
            if dev.usage_page != up {
                return false;
            }
        }
        if let Some(u) = f.usage {
            if dev.usage != u {
                return false;
            }
        }
        true
    })
}
