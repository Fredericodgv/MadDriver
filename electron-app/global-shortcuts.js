const { globalShortcut } = require('electron');

/**
 * Gerenciador de atalhos globais de teclado para o driver de teclado MAD68.
 * Registra atalhos dinamicamente com base nos perfis disponíveis.
 */
class GlobalShortcutManager {
  /**
   * Construtor do GlobalShortcutManager.
   * @param {Object} profileManager - Gerenciador de perfis do teclado.
   * @param {Object} notificationManager - Gerenciador de notificações do sistema.
   * @param {Object} trayManager - Gerenciador do menu da bandeja do sistema (tray).
   */
  constructor(profileManager, notificationManager, trayManager) {
    this.profileManager = profileManager;
    this.notificationManager = notificationManager;
    this.trayManager = trayManager;
    this.currentProfileIndex = 0;
  }

  /**
   * Registra os atalhos globais de teclado no sistema.
   * Cria atalhos numéricos (Ctrl+Alt+1 a Ctrl+Alt+9) dinamicamente
   * conforme a quantidade de perfis existentes, além dos atalhos
   * de navegação (próximo/anterior).
   *
   * Atalhos:
   * - 'Ctrl+Alt+<N>': Alterna para o N-ésimo perfil (1-9, conforme disponíveis)
   * - 'Ctrl+Alt+N': Avança para o próximo perfil
   * - 'Ctrl+Alt+P': Volta para o perfil anterior
   */
  register() {
    // Desregistra todos antes de registrar novamente (para re-registro seguro)
    this.unregister();

    const profiles = this.profileManager.getProfiles();
    const count = Math.min(profiles.length, 9); // Suporta até 9 atalhos numéricos

    // Registra atalhos numéricos dinamicamente
    for (let i = 0; i < count; i++) {
      const key = `Ctrl+Alt+${i + 1}`;
      const index = i;

      const success = globalShortcut.register(key, () => {
        this._switchToProfileByIndex(index);
      });

      if (success) {
        console.log(`[Shortcuts] Registrado: ${key} → "${profiles[i].name}"`);
      } else {
        console.warn(`[Shortcuts] Falha ao registrar: ${key}`);
      }
    }

    // Registra atalho para avançar para o próximo perfil
    globalShortcut.register('Ctrl+Alt+N', () => {
      this._cycleProfile('next');
    });

    // Registra atalho para voltar ao perfil anterior
    globalShortcut.register('Ctrl+Alt+P', () => {
      this._cycleProfile('prev');
    });

    console.log(`[Shortcuts] ${count} atalhos numéricos + N/P registrados`);
  }

  /**
   * Desregistra todos os atalhos globais de teclado.
   */
  unregister() {
    globalShortcut.unregisterAll();
  }

  /**
   * Alterna para o perfil no índice especificado.
   * @param {number} index - Índice do perfil a ser ativado (0-based).
   * @private
   */
  _switchToProfileByIndex(index) {
    if (!this.profileManager || typeof this.profileManager.getProfiles !== 'function') {
      return;
    }

    const profiles = this.profileManager.getProfiles();
    if (!Array.isArray(profiles) || profiles.length === 0) {
      return;
    }

    if (index >= 0 && index < profiles.length) {
      this.currentProfileIndex = index;
      this._activateProfile(profiles[index]);
    }
  }

  /**
   * Circula entre os perfis disponíveis (próximo ou anterior).
   * @param {'next'|'prev'} direction - Direção da alternância.
   * @private
   */
  _cycleProfile(direction) {
    if (!this.profileManager || typeof this.profileManager.getProfiles !== 'function') {
      return;
    }

    const profiles = this.profileManager.getProfiles();
    if (!Array.isArray(profiles) || profiles.length === 0) {
      return;
    }

    // Sincroniza com o índice do perfil atual
    if (typeof this.profileManager.getCurrentProfileIndex === 'function') {
      const activeIdx = this.profileManager.getCurrentProfileIndex();
      if (typeof activeIdx === 'number' && activeIdx >= 0) {
        this.currentProfileIndex = activeIdx;
      }
    }

    if (direction === 'next') {
      this.currentProfileIndex = (this.currentProfileIndex + 1) % profiles.length;
    } else if (direction === 'prev') {
      this.currentProfileIndex = (this.currentProfileIndex - 1 + profiles.length) % profiles.length;
    }

    const targetProfile = profiles[this.currentProfileIndex];
    this._activateProfile(targetProfile);
  }

  /**
   * Notifica os gerenciadores sobre a alteração de perfil.
   * @param {Object} profile - Objeto contendo name e filename do perfil.
   * @private
   */
  _activateProfile(profile) {
    if (!profile) return;

    if (this.profileManager && typeof this.profileManager.switchProfile === 'function') {
      this.profileManager.switchProfile(profile.name || profile);
    }

    if (this.notificationManager && typeof this.notificationManager.notify === 'function') {
      this.notificationManager.notify(profile.name);
    }

    if (this.trayManager && typeof this.trayManager.updateMenu === 'function') {
      this.trayManager.updateMenu();
    }
  }
}

module.exports = GlobalShortcutManager;
