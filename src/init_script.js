/**
 * MAD68 Driver - Tauri v2 Initialization Script
 * 1. Shims `navigator.hid` -> Rust `hidapi` (no permission popups, works Windows + Linux)
 * 2. Intercepts CDN firmware requests -> local bundled offline assets
 * 3. Bridges Vue profile sidebar <-> Rust tray/shortcuts + auto-records HID profile cache
 */
(function () {
  'use strict';

  if (window.__mad68TauriInit) return;
  window.__mad68TauriInit = true;

  const LOG = (...a) => {
    console.log('[MAD68 Rust]', ...a);
    invoke('js_debug_log', { msg: a.map(String).join(' ') }).catch(() => {});
  };
  const WARN = (...a) => {
    console.warn('[MAD68 Rust]', ...a);
    invoke('js_debug_log', { msg: 'WARN: ' + a.map(String).join(' ') }).catch(() => {});
  };
  window.addEventListener('error', (e) => {
    invoke('js_debug_log', { msg: 'UNCAUGHT: ' + (e.message || e) }).catch(() => {});
  });
  window.addEventListener('unhandledrejection', (e) => {
    invoke('js_debug_log', { msg: 'UNHANDLED_REJ: ' + (e.reason && e.reason.stack ? e.reason.stack : String(e.reason)) }).catch(() => {});
  });

  function getTauri() {
    return window.__TAURI__;
  }

  async function invoke(cmd, args) {
    const tauri = getTauri();
    if (!tauri || !tauri.core || !tauri.core.invoke) {
      throw new Error('Tauri IPC não disponível');
    }
    return tauri.core.invoke(cmd, args || {});
  }

  function bytesToBase64(bufferSource) {
    let bytes;
    if (bufferSource instanceof ArrayBuffer) {
      bytes = new Uint8Array(bufferSource);
    } else if (ArrayBuffer.isView(bufferSource)) {
      bytes = new Uint8Array(bufferSource.buffer, bufferSource.byteOffset, bufferSource.byteLength);
    } else if (Array.isArray(bufferSource)) {
      bytes = new Uint8Array(bufferSource);
    } else {
      bytes = new Uint8Array(0);
    }
    let bin = '';
    for (let i = 0; i < bytes.length; i++) {
      bin += String.fromCharCode(bytes[i]);
    }
    return btoa(bin);
  }

  function base64ToUint8Array(b64) {
    const bin = atob(b64);
    const len = bin.length;
    const out = new Uint8Array(len);
    for (let i = 0; i < len; i++) {
      out[i] = bin.charCodeAt(i);
    }
    return out;
  }

  // =========================================================================
  // 1. WebHID Shim (navigator.hid -> Rust hidapi)
  // =========================================================================
  const deviceCache = new Map();
  let recordingStopTimer = null;

  function bumpRecordingStopTimer() {
    if (recordingStopTimer) {
      clearTimeout(recordingStopTimer);
      recordingStopTimer = setTimeout(() => {
        recordingStopTimer = null;
        invoke('hid_stop_recording')
          .then((count) => {
            if (count > 0) LOG(`Cache HID gravado com sucesso (${count} pacotes)!`);
          })
          .catch(() => {});
      }, 1500);
    }
  }

  function beginProfileHidRecording(profileName) {
    if (!profileName) return;
    invoke('hid_start_recording', { profileName }).catch(() => {});
    if (recordingStopTimer) clearTimeout(recordingStopTimer);
    recordingStopTimer = setTimeout(() => {
      recordingStopTimer = null;
      invoke('hid_stop_recording')
        .then((count) => {
          if (count > 0) LOG(`Cache HID gravado para "${profileName}" (${count} pacotes)!`);
        })
        .catch(() => {});
    }, 3000);
  }

  class RustHidDevice {
    constructor(dto) {
      this._deviceId = dto.deviceId;
      this.vendorId = dto.vendorId;
      this.productId = dto.productId;
      this.productName = dto.productName || 'MAD68 Keyboard';
      this.opened = false;
      this.collections = [
        {
          usagePage: dto.usagePage,
          usage: dto.usage,
          type: 1,
          inputReports: [{ reportId: 0, items: [] }],
          outputReports: [{ reportId: 0, items: [] }],
          featureReports: [{ reportId: 0, items: [] }],
          children: [],
        },
      ];
      this._listeners = new Map();
      this.oninputreport = null;
    }

    addEventListener(type, cb) {
      if (!cb) return;
      if (!this._listeners.has(type)) this._listeners.set(type, new Set());
      this._listeners.get(type).add(cb);
    }

    removeEventListener(type, cb) {
      if (this._listeners.has(type)) this._listeners.get(type).delete(cb);
    }

    _dispatchInputReport(reportId, dataBytes) {
      const event = {
        type: 'inputreport',
        device: this,
        reportId: reportId || 0,
        data: new DataView(dataBytes.buffer, dataBytes.byteOffset, dataBytes.byteLength),
      };
      if (typeof this.oninputreport === 'function') {
        try {
          this.oninputreport(event);
        } catch (e) {
          WARN('Erro em oninputreport:', e);
        }
      }
      const set = this._listeners.get('inputreport');
      if (set) {
        set.forEach((cb) => {
          try {
            cb(event);
          } catch (e) {
            WARN('Erro em listener inputreport:', e);
          }
        });
      }
    }

    async open() {
      const tauri = getTauri();
      const onReport = new tauri.core.Channel();
      onReport.onmessage = (payload) => {
        if (!payload) return;
        const bytes = base64ToUint8Array(payload.dataB64 || '');
        this._dispatchInputReport(payload.reportId || 0, bytes);
      };
      this._channel = onReport;
      await invoke('hid_open', { deviceId: this._deviceId, onReport });
      this.opened = true;
    }

    async close() {
      await invoke('hid_close', { deviceId: this._deviceId });
      this.opened = false;
    }

    async forget() {
      if (this.opened) await this.close();
      deviceCache.delete(this._deviceId);
    }

    async sendReport(reportId, data) {
      bumpRecordingStopTimer();
      await invoke('hid_send_report', {
        deviceId: this._deviceId,
        reportId: Number(reportId) || 0,
        dataB64: bytesToBase64(data),
      });
    }

    async sendFeatureReport(reportId, data) {
      bumpRecordingStopTimer();
      await invoke('hid_send_feature_report', {
        deviceId: this._deviceId,
        reportId: Number(reportId) || 0,
        dataB64: bytesToBase64(data),
      });
    }

    async receiveFeatureReport(reportId) {
      const b64 = await invoke('hid_receive_feature_report', {
        deviceId: this._deviceId,
        reportId: Number(reportId) || 0,
      });
      const bytes = base64ToUint8Array(b64);
      return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    }
  }

  function wrapDeviceDto(dto) {
    if (deviceCache.has(dto.deviceId)) {
      return deviceCache.get(dto.deviceId);
    }
    const dev = new RustHidDevice(dto);
    deviceCache.set(dto.deviceId, dev);
    return dev;
  }

  const hidListeners = new Map();
  const hidShim = {
    onconnect: null,
    ondisconnect: null,
    addEventListener(type, cb) {
      if (!cb) return;
      if (!hidListeners.has(type)) hidListeners.set(type, new Set());
      hidListeners.get(type).add(cb);
    },
    removeEventListener(type, cb) {
      if (hidListeners.has(type)) hidListeners.get(type).delete(cb);
    },
    async getDevices() {
      const dtos = await invoke('hid_get_devices', { filters: null });
      // Filter to relevant vendor-defined or MAD/FGG devices to avoid cluttering with mouse/standard KB
      const filtered = dtos.filter(
        (d) => d.vendorId === 0x373b || d.usagePage >= 0xff00
      );
      LOG('getDevices ->', filtered.map(d => `${d.vendorId.toString(16)}:${d.productId.toString(16)} up=${d.usagePage.toString(16)} u=${d.usage.toString(16)}`).join(', '));
      return filtered.map(wrapDeviceDto);
    },
    async requestDevice(options) {
      const filters = (options && Array.isArray(options.filters)) ? options.filters : [];
      LOG('requestDevice filters=', JSON.stringify(filters));
      const dtos = await invoke('hid_request_device', { filters });
      LOG('requestDevice ->', dtos.map(d => `${d.vendorId.toString(16)}:${d.productId.toString(16)} up=${d.usagePage.toString(16)} u=${d.usage.toString(16)}`).join(', '));
      return dtos.map(wrapDeviceDto);
    },
  };

  try {
    Object.defineProperty(navigator, 'hid', {
      value: hidShim,
      configurable: true,
      writable: false,
    });
    LOG('WebHID shim (Rust hidapi) ativado.');
  } catch (e) {
    WARN('Não foi possível sobrescrever navigator.hid:', e);
  }

  // HID input reports are delivered directly per-device via Tauri Channel in open().

  // =========================================================================
  // 2. Offline Firmware / CDN Interceptor (fetch + XMLHttpRequest)
  // =========================================================================
  const OFFLINE_HOSTS = ['cdn.vgn.cn', 'cdn.atk.pro', 'fgg.com.cn'];
  function rewriteOfflineUrl(rawUrl) {
    try {
      const u = new URL(rawUrl, window.location.href);
      const host = u.hostname.toLowerCase();
      if (
        OFFLINE_HOSTS.includes(host) ||
        host.endsWith('.atk.pro') ||
        host.endsWith('.fgg.com.cn')
      ) {
        return window.location.origin + u.pathname;
      }
    } catch (_) {}
    return null;
  }

  const origFetch = window.fetch.bind(window);
  window.fetch = async function (input, init) {
    const urlStr = typeof input === 'string' ? input : (input && input.url);
    const localUrl = urlStr ? rewriteOfflineUrl(urlStr) : null;
    if (localUrl) {
      try {
        const res = await origFetch(localUrl, init);
        if (res.ok) {
          LOG('Servindo offline:', urlStr, '->', localUrl);
          return res;
        }
      } catch (_) {}
    }
    return origFetch(input, init);
  };

  const origXhrOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) {
    const localUrl = typeof url === 'string' ? rewriteOfflineUrl(url) : null;
    return origXhrOpen.call(this, method, localUrl || url, ...rest);
  };

  // =========================================================================
  // 3. Profile Bridge (Vue Sidebar <-> Rust Tray & Shortcuts + HID Recording)
  // =========================================================================
  window.mad68 = {
    getProfiles: () => invoke('get_profiles'),
    getCurrentProfile: () => invoke('get_current_profile'),
    switchProfile: (profileName) => invoke('switch_profile', { profileName }),
    getProfileData: (profileName) => invoke('get_profile_data', { profileName }),
    importProfileFile: () => invoke('import_profile_file'),
    syncProfilesOrder: (orderedNames) => invoke('sync_profiles_order', { orderedNames }),
    reportActiveProfile: (profileName) => invoke('report_active_profile', { profileName }),
  };

  let lastActiveProfileName = '';
  let lastOrderKey = '';

  function findProfileItems() {
    const items = document.querySelectorAll('.config-item');
    const profiles = [];
    items.forEach((item) => {
      const walker = document.createTreeWalker(item, NodeFilter.SHOW_TEXT, null, false);
      let node;
      let name = '';
      while ((node = walker.nextNode())) {
        const trimmed = node.textContent.trim();
        if (trimmed && trimmed.length < 100) {
          name = trimmed;
          break;
        }
      }
      const isActive =
        item.classList.contains('active') ||
        item.closest('.active') !== null ||
        item.querySelector('.active') !== null;
      if (name) {
        profiles.push({ element: item, name, isActive });
      }
    });
    return profiles;
  }

  function syncStateToRust() {
    const profiles = findProfileItems();
    if (profiles.length === 0) return;

    const namesOrder = profiles.map((p) => p.name);
    const key = namesOrder.join(',');
    if (key !== lastOrderKey) {
      lastOrderKey = key;
      invoke('sync_profiles_order', { orderedNames: namesOrder }).catch(() => {});
    }

    const active = profiles.find((p) => p.isActive);
    if (active && active.name !== lastActiveProfileName) {
      lastActiveProfileName = active.name;
      invoke('report_active_profile', { profileName: active.name }).catch(() => {});
    }
  }

  function switchToExistingProfile(profileName) {
    const profiles = findProfileItems();
    if (profiles.length === 0) return false;

    const lower = profileName.toLowerCase();
    let target =
      profiles.find((p) => p.name === profileName) ||
      profiles.find((p) => p.name.toLowerCase() === lower) ||
      profiles.find((p) => p.name.toLowerCase().includes(lower) || lower.includes(p.name.toLowerCase()));

    if (target) {
      beginProfileHidRecording(target.name);
      const clickable = target.element.querySelector('span, p, div') || target.element;
      clickable.click();
      lastActiveProfileName = target.name;
      invoke('report_active_profile', { profileName: target.name }).catch(() => {});
      return true;
    }
    return false;
  }

  function initBridge() {
    // Capture manual sidebar clicks so switching profiles in UI also caches HID packets!
    document.addEventListener(
      'click',
      (ev) => {
        const item = ev.target && ev.target.closest && ev.target.closest('.config-item');
        if (!item) return;
        const found = findProfileItems().find((p) => p.element === item);
        if (found && found.name) {
          beginProfileHidRecording(found.name);
        }
      },
      true
    );

    const observer = new MutationObserver(() => syncStateToRust());
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class'],
    });

    const tauri = getTauri();
    if (tauri && tauri.event && tauri.event.listen) {
      tauri.event.listen('profile-changed', (ev) => {
        const name = ev && ev.payload && ev.payload.name;
        if (name) switchToExistingProfile(name);
      });
    }

    let checks = 0;
    const timer = setInterval(() => {
      checks++;
      syncStateToRust();
      if (checks >= 12) clearInterval(timer);
    }, 1000);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', initBridge);
  } else {
    initBridge();
  }
})();
