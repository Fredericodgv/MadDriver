const { Tray, Menu, nativeImage, app, shell } = require('electron');
const path = require('path');
const fs = require('fs');

/**
 * Classe responsável por gerenciar o ícone e o menu na bandeja do sistema (system tray)
 */
class TrayManager {
  /**
   * Construtor do gerenciador da bandeja.
   * @param {BrowserWindow} mainWindow - A janela principal da aplicação.
   * @param {Object} profileManager - O gerenciador de perfis.
   * @param {Object} notificationManager - O gerenciador de notificações.
   */
  constructor(mainWindow, profileManager, notificationManager) {
    this.mainWindow = mainWindow;
    this.profileManager = profileManager;
    this.notificationManager = notificationManager;
    this.tray = null;
  }

  /**
   * Cria o ícone na bandeja e constrói o menu de contexto.
   */
  init() {
    const iconPath = path.join(__dirname, 'icons', 'tray-icon.png');
    let trayIcon;

    // Verifica se o ícone existe; caso contrário, utiliza um ícone quadrado colorido (fallback)
    if (fs.existsSync(iconPath)) {
      trayIcon = nativeImage.createFromPath(iconPath);
    } else {
      // Pequeno quadrado colorido de fallback (vermelho) em formato base64
      trayIcon = nativeImage.createFromDataURL('data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAHklEQVQ4jWNgYGD4z0ABYBw1gGE0DBpGw6BhIBQAAO98EwGP1L41AAAAAElFTkSuQmCC');
    }

    this.tray = new Tray(trayIcon);
    this.tray.setToolTip('MAD68 Driver');

    // Mostra a janela principal ao dar um clique duplo no ícone da bandeja
    this.tray.on('double-click', () => {
      if (this.mainWindow) {
        this.mainWindow.show();
      }
    });

    this.updateMenu();
  }

  /**
   * Reconstrói o menu de contexto com os perfis atuais e o indicador do perfil ativo.
   */
  updateMenu() {
    if (!this.tray) return;

    const profiles = this.profileManager.getProfiles() || [];
    const currentProfile = typeof this.profileManager.getCurrentProfile === 'function'
      ? this.profileManager.getCurrentProfile()
      : (this.profileManager.currentProfile || 'Nenhum');

    const currentProfileDisplay = currentProfile || 'Nenhum';

    const template = [
      {
        label: 'MAD68 Driver',
        enabled: false
      },
      { type: 'separator' },
      {
        label: `Perfil Atual: ${currentProfileDisplay}`,
        enabled: false
      },
      { type: 'separator' }
    ];

    // Adiciona os itens de perfil como botões de rádio com atalho indicado
    profiles.forEach((profile, index) => {
      const profileName = profile.name || profile;
      const isCurrent = !!currentProfile && (
        profileName.toString().trim().toLowerCase() === currentProfile.toString().trim().toLowerCase()
      );

      // Mostra o atalho correspondente (Ctrl+Alt+1, 2, ..., até 9)
      const shortcutLabel = index < 9 ? `  (Ctrl+Alt+${index + 1})` : '';

      template.push({
        label: `${profileName}${shortcutLabel}`,
        type: 'radio',
        checked: isCurrent,
        click: () => {
          if (typeof this.profileManager.switchProfile === 'function') {
            this.profileManager.switchProfile(profileName);
          }
          this.updateMenu();
          if (this.notificationManager && typeof this.notificationManager.notify === 'function') {
            this.notificationManager.notify(profileName);
          }
        }
      });
    });

    template.push({ type: 'separator' });

    // Abrir a interface principal do driver
    template.push({
      label: 'Abrir Driver',
      click: () => {
        if (this.mainWindow) {
          this.mainWindow.show();
        }
      }
    });

    // Abrir pasta de perfis
    template.push({
      label: 'Abrir Pasta de Perfis',
      click: () => {
        let profilesPath = '';
        if (typeof this.profileManager.getProfilesPath === 'function') {
          profilesPath = this.profileManager.getProfilesPath();
        } else if (this.profileManager.profilesPath) {
          profilesPath = this.profileManager.profilesPath;
        } else if (this.profileManager.profilesDir) {
          profilesPath = this.profileManager.profilesDir;
        } else {
          profilesPath = path.join(app.getPath('userData'), 'profiles');
        }

        if (profilesPath) {
          shell.openPath(profilesPath);
        }
      }
    });

    template.push({ type: 'separator' });

    // Toggle "Iniciar com o Windows"
    const loginSettings = app.getLoginItemSettings();
    template.push({
      label: 'Iniciar com o Windows',
      type: 'checkbox',
      checked: loginSettings.openAtLogin,
      click: (menuItem) => {
        if (!menuItem.checked) {
          app.setLoginItemSettings({ openAtLogin: false });
        } else {
          const args = app.isPackaged
            ? ['--hidden']
            : [path.resolve(__dirname), '--hidden'];
          app.setLoginItemSettings({
            openAtLogin: true,
            path: process.execPath,
            args: args
          });
        }
        console.log(`[Tray] Iniciar com Windows: ${menuItem.checked ? 'Ativado' : 'Desativado'}`);
      }
    });

    template.push({ type: 'separator' });

    // Encerrar a aplicação
    template.push({
      label: 'Sair',
      click: () => {
        app.quit();
      }
    });

    const contextMenu = Menu.buildFromTemplate(template);
    this.tray.setContextMenu(contextMenu);
  }

  /**
   * Destrói a bandeja do sistema.
   */
  destroy() {
    if (this.tray) {
      this.tray.destroy();
      this.tray = null;
    }
  }
}

module.exports = TrayManager;
