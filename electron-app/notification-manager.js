const { Notification } = require('electron');
const path = require('path');
const fs = require('fs');

/**
 * Gerenciador de notificações de sistema para o aplicativo Electron do driver MAD68.
 */
class NotificationManager {
  /**
   * Construtor do NotificationManager.
   * Não recebe parâmetros.
   */
  constructor() {}

  /**
   * Exibe uma notificação no sistema informando a alteração do perfil ativado.
   * @param {string} profileName - Nome do perfil ativado.
   */
  notify(profileName) {
    const iconPath = path.join(__dirname, 'icons', 'icon.png');
    const options = {
      title: 'MAD68 Driver',
      body: `Perfil alterado para: ${profileName}`,
      silent: false
    };

    if (fs.existsSync(iconPath)) {
      options.icon = iconPath;
    }

    if (!Notification.isSupported || Notification.isSupported()) {
      const notification = new Notification(options);
      notification.show();
    }
  }

  /**
   * Exibe uma notificação de erro do sistema.
   * @param {string} message - Mensagem de erro a ser exibida.
   */
  notifyError(message) {
    const iconPath = path.join(__dirname, 'icons', 'icon.png');
    const options = {
      title: 'MAD68 Driver - Erro',
      body: message,
      silent: false
    };

    if (fs.existsSync(iconPath)) {
      options.icon = iconPath;
    }

    if (!Notification.isSupported || Notification.isSupported()) {
      const notification = new Notification(options);
      notification.show();
    }
  }
}

module.exports = NotificationManager;
