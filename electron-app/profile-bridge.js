/**
 * profile-bridge.js
 * 
 * Script de ponte injetado no renderer para conectar a troca de perfis do Electron
 * (system tray / atalhos globais) com o mecanismo interno do app Vue (driver MAD68),
 * e sincronizar bidirecionalmente o perfil ativo e a ordem entre Vue UI ↔ Electron.
 */

(function () {
  'use strict';

  if (window.__mad68BridgeInitialized) return;
  window.__mad68BridgeInitialized = true;

  const LOG_PREFIX = '[MAD68 Bridge]';

  function log(...args) { console.log(LOG_PREFIX, ...args); }
  function warn(...args) { console.warn(LOG_PREFIX, ...args); }
  function error(...args) { console.error(LOG_PREFIX, ...args); }

  let lastActiveProfileName = '';

  /**
   * Encontra todos os itens de perfil (.config-item) na sidebar na ordem da DOM.
   */
  function findProfileItems() {
    const items = document.querySelectorAll('.config-item');
    const profiles = [];

    items.forEach((item) => {
      const dataKey = item.getAttribute('data-key');
      const textNodes = [];
      const walker = document.createTreeWalker(item, NodeFilter.SHOW_TEXT, null, false);
      let node;
      while ((node = walker.nextNode())) {
        const trimmed = node.textContent.trim();
        if (trimmed && trimmed.length > 0 && trimmed.length < 100) {
          textNodes.push(trimmed);
        }
      }

      const name = textNodes[0] || '';
      const isActive = item.classList.contains('active') ||
                       item.closest('.active') !== null ||
                       item.querySelector('.active') !== null;

      if (name) {
        profiles.push({
          element: item,
          name: name,
          dataKey: dataKey || '',
          isActive: isActive
        });
      }
    });

    return profiles;
  }

  /**
   * Sincroniza a ordem exata e o perfil ativo da UI do Vue com o Electron.
   */
  function syncStateToElectron() {
    const profiles = findProfileItems();
    if (profiles.length === 0) return;

    // 1. Sincroniza Ordem
    const namesOrder = profiles.map(p => p.name);
    if (window.mad68 && typeof window.mad68.syncProfilesOrder === 'function') {
      window.mad68.syncProfilesOrder(namesOrder);
    }

    // 2. Sincroniza Perfil Ativo
    const activeProfile = profiles.find(p => p.isActive);
    if (activeProfile && activeProfile.name !== lastActiveProfileName) {
      lastActiveProfileName = activeProfile.name;
      log(`Perfil ativo detectado na UI: "${activeProfile.name}"`);
      if (window.mad68 && typeof window.mad68.reportActiveProfile === 'function') {
        window.mad68.reportActiveProfile(activeProfile.name);
      }
    }
  }

  /**
   * Alterna o perfil clicando com segurança no elemento da sidebar.
   */
  function switchToExistingProfile(profileName) {
    const profiles = findProfileItems();

    if (profiles.length === 0) {
      warn('Nenhum perfil encontrado na sidebar ou o teclado não está conectado.');
      return false;
    }

    let target = profiles.find(p => p.name === profileName);

    if (!target) {
      target = profiles.find(p => p.name.toLowerCase() === profileName.toLowerCase());
    }

    if (!target) {
      target = profiles.find(p =>
        p.name.toLowerCase().includes(profileName.toLowerCase()) ||
        profileName.toLowerCase().includes(p.name.toLowerCase())
      );
    }

    if (target) {
      log(`Acionando troca para o perfil: "${target.name}"`);

      // Se já estiver ativo, não reaciona
      if (target.isActive) {
        log(`Perfil "${target.name}" já está ativo.`);
        return true;
      }

      // Encontra a área clicável do texto dentro do item para evitar clicar em botões secundários
      const clickableChild = target.element.querySelector('span, p, div') || target.element;
      clickableChild.click();
      log(`Clique enviado para "${target.name}"`);

      // Notifica o Electron imediatamente
      lastActiveProfileName = target.name;
      if (window.mad68 && typeof window.mad68.reportActiveProfile === 'function') {
        window.mad68.reportActiveProfile(target.name);
      }
      return true;
    }

    warn(`Perfil "${profileName}" não encontrado na UI.`);
    return false;
  }

  /**
   * Listener acionado quando o usuário clica no tray ou usa atalho global.
   */
  function handleProfileChanged(event, profileData) {
    if (!profileData || !profileData.name) return;
    const { name } = profileData;
    log(`Solicitação de perfil recebida via IPC: "${name}"`);
    switchToExistingProfile(name);
  }

  /**
   * Observa mudanças no DOM da sidebar para atualizar o perfil ativo e a ordem sempre que a UI alterar.
   */
  function setupDOMObserver() {
    const observer = new MutationObserver(() => {
      syncStateToElectron();
    });

    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['class']
    });

    // Sincroniza periodicamente nos primeiros segundos para garantir
    let checks = 0;
    const interval = setInterval(() => {
      checks++;
      syncStateToElectron();
      if (checks >= 10) clearInterval(interval);
    }, 1000);
  }

  function init() {
    log('Ponte de perfis inicializada.');
    if (window.mad68 && typeof window.mad68.onProfileChanged === 'function') {
      window.mad68.onProfileChanged(handleProfileChanged);
    }
    setupDOMObserver();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
