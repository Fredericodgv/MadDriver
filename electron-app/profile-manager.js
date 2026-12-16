const fs = require('fs');
const path = require('path');

/**
 * Gerenciador de perfis de teclado para o MAD68.
 */
class ProfileManager {
  /**
   * Construtor da classe ProfileManager.
   * @param {string} profilesDir - Caminho para o diretório de perfis.
   */
  constructor(profilesDir) {
    this.profilesDir = profilesDir;
    this.profiles = new Map();
    this.currentProfile = null;
    this.mainWindow = null;

    // Garante que o diretório de perfis exista
    if (!fs.existsSync(this.profilesDir)) {
      try {
        fs.mkdirSync(this.profilesDir, { recursive: true });
      } catch (error) {
        console.error('Erro ao criar o diretório de perfis:', error);
      }
    }
  }

  /**
   * Define a referência da janela principal para IPC.
   * @param {object} win - Objeto BrowserWindow do Electron.
   */
  setMainWindow(win) {
    this.mainWindow = win;
  }

  /**
   * Lê o diretório de perfis e carrega todos os arquivos .mad-keyboard-config.
   */
  loadProfiles() {
    this.profiles.clear();

    try {
      if (!fs.existsSync(this.profilesDir)) {
        return;
      }

      const files = fs.readdirSync(this.profilesDir);

      for (const file of files) {
        if (path.extname(file) === '.mad-keyboard-config') {
          const name = path.basename(file, '.mad-keyboard-config');
          const filePath = path.join(this.profilesDir, file);

          try {
            const data = fs.readFileSync(filePath);
            this.profiles.set(name, {
              name,
              filename: file,
              data
            });
          } catch (readError) {
            console.error(`Erro ao ler o arquivo de perfil ${file}:`, readError);
          }
        }
      }
    } catch (error) {
      console.error('Erro ao listar o diretório de perfis:', error);
    }
  }

  /**
   * Define uma ordem customizada de perfis recebida da UI do driver.
   * @param {Array<string>} namesList - Lista ordenada de nomes de perfis.
   * @returns {boolean} true se a ordem mudou.
   */
  setCustomOrder(namesList) {
    if (!Array.isArray(namesList) || namesList.length === 0) return false;
    
    const newOrderKey = namesList.join(',');
    if (this._lastOrderKey === newOrderKey) return false;
    
    this.customOrder = namesList.map(n => n.toLowerCase());
    this._lastOrderKey = newOrderKey;
    return true;
  }

  /**
   * Retorna a lista de perfis carregados, ordenados dinamicamente pela ordem exibida na UI.
   * @returns {Array<{name: string, filename: string}>} Lista de perfis.
   */
  getProfiles() {
    const orderRef = this.customOrder || ['typing', 'valorant', 'gaming'];

    const profilesList = Array.from(this.profiles.values()).map(profile => {
      const match = profile.name.match(/^(\d+)[._\-\s]+(.+)$/);
      let displayName = match ? match[2] : profile.name;
      let sortKey = 999;

      const priorityIndex = orderRef.indexOf(displayName.toLowerCase());
      if (priorityIndex !== -1) {
        sortKey = priorityIndex;
      } else if (match) {
        sortKey = parseInt(match[1], 10);
      }

      return {
        name: displayName,
        rawName: profile.name,
        filename: profile.filename,
        sortKey: sortKey
      };
    });

    profilesList.sort((a, b) => a.sortKey - b.sortKey || a.name.localeCompare(b.name));

    return profilesList.map(p => ({
      name: p.name,
      filename: p.filename
    }));
  }

  /**
   * Retorna o nome do perfil atualmente ativo.
   * @returns {string|null} Nome do perfil atual.
   */
  getCurrentProfile() {
    return this.currentProfile;
  }

  /**
   * Alterna para o perfil especificado pelo nome.
   * @param {string} name - Nome do perfil para qual alternar.
   * @returns {object} Objeto contendo o status da operação.
   */
  switchProfile(name) {
    let profile = this.profiles.get(name);

    if (!profile) {
      for (const [key, p] of this.profiles.entries()) {
        const cleanName = key.replace(/^(\d+)[._\-\s]+/, '');
        if (cleanName.toLowerCase() === name.toLowerCase()) {
          profile = p;
          break;
        }
      }
    }

    if (profile) {
      const displayName = profile.name.replace(/^(\d+)[._\-\s]+/, '');
      this.currentProfile = displayName;

      if (this.mainWindow && this.mainWindow.webContents) {
        this.mainWindow.webContents.send('profile-changed', {
          name: displayName,
          data: profile.data
        });
      }

      return { success: true, profileName: displayName };
    }

    return { success: false, error: 'Perfil não encontrado' };
  }

  /**
   * Adiciona um novo perfil copiando um arquivo para o diretório de perfis.
   * @param {string} filePath - Caminho do arquivo a ser adicionado.
   * @returns {object} Objeto com o status da operação.
   */
  addProfile(filePath) {
    try {
      if (!fs.existsSync(filePath)) {
        return { success: false, error: 'Arquivo de origem não encontrado' };
      }

      const fileName = path.basename(filePath);
      if (path.extname(fileName) !== '.mad-keyboard-config') {
        return { success: false, error: 'Extensão de arquivo inválida. Esperado .mad-keyboard-config' };
      }

      const destPath = path.join(this.profilesDir, fileName);
      fs.copyFileSync(filePath, destPath);

      // Recarrega os perfis para incluir o novo arquivo e lê seu conteúdo
      this.loadProfiles();

      const profileName = path.basename(fileName, '.mad-keyboard-config');
      return { success: true, profileName: profileName };
    } catch (error) {
      console.error('Erro ao adicionar perfil:', error);
      return { success: false, error: error.message };
    }
  }

  /**
   * Retorna o índice do perfil atualmente ativo na lista de perfis.
   * @returns {number} Índice do perfil atual (0-based), ou -1 se nenhum estiver ativo.
   */
  getCurrentProfileIndex() {
    if (!this.currentProfile) return -1;
    const profilesList = this.getProfiles();
    return profilesList.findIndex(p => p.name === this.currentProfile);
  }

  /**
   * Retorna os dados brutos de um perfil específico.
   * @param {string} name - Nome do perfil.
   * @returns {Buffer|null} Dados do perfil em Buffer ou null se não for encontrado.
   */
  getProfileData(name) {
    const profile = this.profiles.get(name);
    return profile ? profile.data : null;
  }
}

module.exports = ProfileManager;
