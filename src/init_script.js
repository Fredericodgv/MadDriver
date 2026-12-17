/**
 * MAD68 Driver - Tauri v2 Initialization Script
 * 1. Shims `navigator.hid` -> Rust `hidapi` (no permission popups, works Windows + Linux)
 * 2. Intercepts CDN firmware requests -> local bundled offline assets
 * 3. Bridges Vue profile sidebar <-> Rust tray/shortcuts, auto-records HID cache,
 *    and adds drag-and-drop + up/down profile reordering persisted in Rust.
 */
(function () {
  'use strict';

  if (window.__mad68TauriInit) return;
  window.__mad68TauriInit = true;

  const LOG = (...a) => console.log('[MAD68 Rust]', ...a);
  const WARN = (...a) => console.warn('[MAD68 Rust]', ...a);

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
  // 1. WebHID Shim (navigator.hid -> Rust hidapi via Tauri Channel)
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
            if (count > 0) LOG(`Cache HID gravado (${count} pacotes).`);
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
          if (count > 0) LOG(`Cache HID gravado para "${profileName}" (${count} pacotes).`);
        })
        .catch(() => {});
    }, 3000);
  }

  class RustHidDevice {
    constructor(dto) {
      // Prevent Vue 3 reactive() from wrapping this native-like host object in a Proxy
      Object.defineProperty(this, '__v_skip', { value: true, enumerable: false });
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

    get [Symbol.toStringTag]() {
      return 'HIDDevice';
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
      const filtered = dtos.filter((d) => d.vendorId === 0x373b || d.usagePage >= 0xff00);
      return filtered.map(wrapDeviceDto);
    },
    async requestDevice(options) {
      const filters = options && Array.isArray(options.filters) ? options.filters : [];
      const dtos = await invoke('hid_request_device', { filters });
      return dtos.map(wrapDeviceDto);
    },
  };

  try {
    Object.defineProperty(navigator, 'hid', {
      value: hidShim,
      configurable: true,
      writable: false,
    });
  } catch (e) {
    WARN('Não foi possível sobrescrever navigator.hid:', e);
  }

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
    const urlStr = typeof input === 'string' ? input : input && input.url;
    const localUrl = urlStr ? rewriteOfflineUrl(urlStr) : null;
    if (localUrl) {
      try {
        const res = await origFetch(localUrl, init);
        if (res.ok) return res;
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
  // 3. Profile Bridge + Reordering UI (Drag & Drop + Up/Down persisted in Rust)
  // =========================================================================
  window.mad68 = {
    getProfiles: () => invoke('get_profiles'),
    getCurrentProfile: () => invoke('get_current_profile'),
    switchProfile: (profileName) => invoke('switch_profile', { profileName }),
    getProfileData: (profileName) => invoke('get_profile_data', { profileName }),
    importProfileFile: () => invoke('import_profile_file'),
    syncProfilesOrder: (orderedNames) => invoke('sync_profiles_order', { orderedNames }),
    saveProfilesOrder: (orderedNames) => invoke('save_profiles_order', { orderedNames }),
    getSavedProfilesOrder: () => invoke('get_saved_profiles_order'),
    reportActiveProfile: (profileName) => invoke('report_active_profile', { profileName }),
  };

  let lastActiveProfileName = '';
  let savedOrder = [];
  let draggedProfileName = null;
  let autoConnectDone = false;

  function tryAutoConnectKeyboard() {
    if (autoConnectDone) return;
    if (document.querySelector('.config-item')) {
      autoConnectDone = true;
      return;
    }
    const cards = document.querySelectorAll('.equipment-card');
    if (cards.length > 0) {
      autoConnectDone = true;
      LOG(`Auto-conectando diretamente ao teclado (${cards.length} card encontrado)...`);
      setTimeout(() => {
        const card = document.querySelector('.equipment-card');
        if (card) card.click();
      }, 250);
    }
  }

  function injectReorderStyles() {
    if (document.getElementById('mad68-reorder-style')) return;
    const style = document.createElement('style');
    style.id = 'mad68-reorder-style';
    style.textContent = `
      .mad68-flex-col {
        display: flex !important;
        flex-direction: column !important;
      }
      .config-item {
        position: relative;
        transition: border-color 0.12s ease, opacity 0.12s ease;
      }
      .config-item.mad68-dragging {
        opacity: 0.45;
      }
      .config-item.mad68-drag-over {
        box-shadow: inset 0 2px 0 0 #3b82f6;
      }
      .mad68-reorder-controls {
        display: inline-flex;
        align-items: center;
        gap: 2px;
        margin-left: auto;
        margin-right: 4px;
        opacity: 0;
        transition: opacity 0.15s ease;
      }
      .config-item:hover .mad68-reorder-controls {
        opacity: 1;
      }
      .mad68-shortcut-badge {
        font-size: 10px;
        font-weight: 600;
        opacity: 0.55;
        margin-right: 4px;
        user-select: none;
        pointer-events: none;
      }
      .mad68-move-btn {
        background: rgba(128, 128, 128, 0.18);
        border: none;
        color: inherit;
        border-radius: 4px;
        width: 18px;
        height: 18px;
        font-size: 9px;
        line-height: 18px;
        text-align: center;
        cursor: pointer;
        padding: 0;
      }
      .mad68-move-btn:hover {
        background: rgba(59, 130, 246, 0.35);
      }
      .mad68-move-btn:disabled {
        opacity: 0.25;
        cursor: default;
      }
    `;
    document.head.appendChild(style);
  }

  function extractProfileName(item) {
    const walker = document.createTreeWalker(item, NodeFilter.SHOW_TEXT, null, false);
    let node;
    while ((node = walker.nextNode())) {
      if (node.parentElement && node.parentElement.closest('.mad68-reorder-controls, .mad68-shortcut-badge')) {
        continue;
      }
      const trimmed = node.textContent.trim();
      if (trimmed && trimmed.length < 100) {
        return trimmed;
      }
    }
    return '';
  }

  function findProfileItems() {
    const items = document.querySelectorAll('.config-item');
    const profiles = [];
    items.forEach((item) => {
      const name = extractProfileName(item);
      const isActive =
        item.classList.contains('active') ||
        item.closest('.active') !== null ||
        item.querySelector('.active') !== null ||
        item.classList.contains('bg-light-fill3') ||
        item.classList.contains('dark:bg-dark-fill3');
      if (name) {
        profiles.push({ element: item, name, isActive });
      }
    });
    return profiles;
  }

  function computeOrderedProfiles(profiles) {
    if (!savedOrder || savedOrder.length === 0) return profiles;
    const orderMap = new Map(savedOrder.map((n, i) => [n.toLowerCase(), i]));
    return [...profiles].sort((a, b) => {
      const ia = orderMap.has(a.name.toLowerCase()) ? orderMap.get(a.name.toLowerCase()) : 9999;
      const ib = orderMap.has(b.name.toLowerCase()) ? orderMap.get(b.name.toLowerCase()) : 9999;
      return ia - ib;
    });
  }

  function commitNewOrder(orderedNames) {
    savedOrder = orderedNames.map((n) => n.toLowerCase());
    applyOrderAndControls();
    invoke('save_profiles_order', { orderedNames }).catch(() => {});
  }

  function moveProfileByDelta(profileName, delta) {
    const ordered = computeOrderedProfiles(findProfileItems());
    const names = ordered.map((p) => p.name);
    const idx = names.findIndex((n) => n.toLowerCase() === profileName.toLowerCase());
    if (idx === -1) return;
    const targetIdx = idx + delta;
    if (targetIdx < 0 || targetIdx >= names.length) return;
    const [moved] = names.splice(idx, 1);
    names.splice(targetIdx, 0, moved);
    commitNewOrder(names);
  }

  function moveProfileToTarget(sourceName, targetName) {
    if (!sourceName || !targetName || sourceName.toLowerCase() === targetName.toLowerCase()) return;
    const ordered = computeOrderedProfiles(findProfileItems());
    const names = ordered.map((p) => p.name);
    const fromIdx = names.findIndex((n) => n.toLowerCase() === sourceName.toLowerCase());
    const toIdx = names.findIndex((n) => n.toLowerCase() === targetName.toLowerCase());
    if (fromIdx === -1 || toIdx === -1) return;
    const [moved] = names.splice(fromIdx, 1);
    names.splice(toIdx, 0, moved);
    commitNewOrder(names);
  }

  function attachItemControls(item, name, index, total) {
    // Enable drag & drop once per element
    if (!item.dataset.mad68DragBound) {
      item.dataset.mad68DragBound = '1';
      item.setAttribute('draggable', 'true');

      item.addEventListener('dragstart', (e) => {
        draggedProfileName = extractProfileName(item);
        item.classList.add('mad68-dragging');
        if (e.dataTransfer) {
          e.dataTransfer.effectAllowed = 'move';
          e.dataTransfer.setData('text/plain', draggedProfileName);
        }
      });

      item.addEventListener('dragend', () => {
        draggedProfileName = null;
        item.classList.remove('mad68-dragging');
        document.querySelectorAll('.config-item.mad68-drag-over').forEach((el) => {
          el.classList.remove('mad68-drag-over');
        });
      });

      item.addEventListener('dragover', (e) => {
        if (!draggedProfileName) return;
        e.preventDefault();
        if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
        item.classList.add('mad68-drag-over');
      });

      item.addEventListener('dragleave', () => {
        item.classList.remove('mad68-drag-over');
      });

      item.addEventListener('drop', (e) => {
        e.preventDefault();
        e.stopPropagation();
        item.classList.remove('mad68-drag-over');
        const targetName = extractProfileName(item);
        if (draggedProfileName && targetName) {
          moveProfileToTarget(draggedProfileName, targetName);
        }
      });
    }

    // Inject/update shortcut badge + Up/Down buttons
    let controls = item.querySelector(':scope > .mad68-reorder-controls');
    if (!controls) {
      controls = document.createElement('span');
      controls.className = 'mad68-reorder-controls';

      const badge = document.createElement('span');
      badge.className = 'mad68-shortcut-badge';
      controls.appendChild(badge);

      const upBtn = document.createElement('button');
      upBtn.type = 'button';
      upBtn.className = 'mad68-move-btn mad68-up';
      upBtn.title = 'Mover perfil para cima';
      upBtn.textContent = '▲';
      upBtn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        moveProfileByDelta(extractProfileName(item), -1);
      });

      const downBtn = document.createElement('button');
      downBtn.type = 'button';
      downBtn.className = 'mad68-move-btn mad68-down';
      downBtn.title = 'Mover perfil para baixo';
      downBtn.textContent = '▼';
      downBtn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        moveProfileByDelta(extractProfileName(item), 1);
      });

      controls.appendChild(upBtn);
      controls.appendChild(downBtn);

      // Insert before the right-side "..." menu button if present
      if (item.children.length >= 2) {
        item.insertBefore(controls, item.lastElementChild);
      } else {
        item.appendChild(controls);
      }
    }

    const badge = controls.querySelector('.mad68-shortcut-badge');
    if (badge) {
      badge.textContent = index < 9 ? `#${index + 1}` : '';
    }
    const upBtn = controls.querySelector('.mad68-up');
    const downBtn = controls.querySelector('.mad68-down');
    if (upBtn) upBtn.disabled = index === 0;
    if (downBtn) downBtn.disabled = index === total - 1;
  }

  function applyOrderAndControls() {
    const profiles = findProfileItems();
    if (profiles.length === 0) return;

    injectReorderStyles();

    const parent = profiles[0].element.parentElement;
    if (parent && !parent.classList.contains('mad68-flex-col')) {
      parent.classList.add('mad68-flex-col');
    }

    const ordered = computeOrderedProfiles(profiles);
    ordered.forEach((p, idx) => {
      p.element.style.order = String(idx);
      attachItemControls(p.element, p.name, idx, ordered.length);
    });

    const active = ordered.find((p) => p.isActive);
    if (active && active.name !== lastActiveProfileName) {
      lastActiveProfileName = active.name;
      invoke('report_active_profile', { profileName: active.name }).catch(() => {});
    }
  }

  function switchToExistingProfile(profileName) {
    const profiles = computeOrderedProfiles(findProfileItems());
    if (profiles.length === 0) return false;

    const lower = profileName.toLowerCase();
    const target =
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

  async function initBridge() {
    try {
      const order = await invoke('get_saved_profiles_order');
      if (Array.isArray(order) && order.length > 0) {
        savedOrder = order.map((n) => String(n).toLowerCase());
      }
    } catch (_) {}

    // Capture manual sidebar clicks so switching profiles in UI also caches HID packets
    document.addEventListener(
      'click',
      (ev) => {
        if (ev.target && ev.target.closest && ev.target.closest('.mad68-reorder-controls')) {
          return;
        }
        const item = ev.target && ev.target.closest && ev.target.closest('.config-item');
        if (!item) return;
        const name = extractProfileName(item);
        if (name) beginProfileHidRecording(name);
      },
      true
    );

    let rafPending = false;
    const observer = new MutationObserver(() => {
      if (rafPending) return;
      rafPending = true;
      requestAnimationFrame(() => {
        rafPending = false;
        tryAutoConnectKeyboard();
        applyOrderAndControls();
      });
    });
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
      tryAutoConnectKeyboard();
      applyOrderAndControls();
      if (checks >= 15) clearInterval(timer);
    }, 600);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', initBridge);
  } else {
    initBridge();
  }
})();
