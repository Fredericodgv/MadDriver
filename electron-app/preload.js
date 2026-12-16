const { contextBridge, ipcRenderer } = require('electron');

/**
 * Mapa para armazenar os wrappers das funções callback registradas no evento 'profile-changed'.
 * Isso permite a remoção limpa dos event listeners do ipcRenderer.
 */
const profileChangedListeners = new Map();

/**
 * Expõe a API segura 'mad68' no objeto global window do processo de renderização.
 */
contextBridge.exposeInMainWorld('mad68', {
  /**
   * Obtém a lista de todos os perfis disponíveis.
   * Invoca o canal IPC 'get-profiles'.
   * @returns {Promise<Array<{name: string, filename: string}>>} Promessa contendo a lista de perfis.
   */
  getProfiles: () => ipcRenderer.invoke('get-profiles'),

  /**
   * Alterna para o perfil especificado.
   * Invoca o canal IPC 'switch-profile' passando o nome do perfil.
   * @param {string} profileName - Nome do perfil a ser ativado.
   * @returns {Promise<{success: boolean, profileName: string}>} Promessa contendo o resultado da operação.
   */
  switchProfile: (profileName) => ipcRenderer.invoke('switch-profile', profileName),

  /**
   * Obtém o nome do perfil atualmente ativo.
   * Invoca o canal IPC 'get-current-profile'.
   * @returns {Promise<string>} Promessa com o nome do perfil ativo.
   */
  getCurrentProfile: () => ipcRenderer.invoke('get-current-profile'),

  /**
   * Obtém os dados brutos de um perfil específico.
   * Invoca o canal IPC 'get-profile-data'.
   * @param {string} profileName - Nome do perfil.
   * @returns {Promise<{success: boolean, name: string, data: Buffer}>} Dados do perfil.
   */
  getProfileData: (profileName) => ipcRenderer.invoke('get-profile-data', profileName),

  /**
   * Abre o diálogo nativo do sistema para importar um arquivo de perfil.
   * @returns {Promise<{success: boolean, profileName?: string, error?: string}>}
   */
  importProfileFile: () => ipcRenderer.invoke('import-profile-file'),

  /**
   * Abre o diálogo nativo do sistema para selecionar um arquivo de firmware (.bin / .zip) do PC.
   * @returns {Promise<{success: boolean, filePath?: string, fileName?: string, sizeBytes?: number, error?: string}>}
   */
  selectLocalFirmwareFile: () => ipcRenderer.invoke('select-local-firmware-file'),

  /**
   * Obtém a lista de arquivos de firmware salvos localmente na aplicação.
   * @returns {Promise<{success: boolean, firmwares?: Array<{name: string, relativePath: string, fullPath: string, sizeBytes: number}>, error?: string}>}
   */
  getLocalFirmwares: () => ipcRenderer.invoke('get-local-firmwares'),

  /**
   * Sincroniza a ordem exata dos perfis conforme exibidos na UI do driver.
   * @param {Array<string>} namesList - Lista ordenada com os nomes dos perfis.
   */
  syncProfilesOrder: (namesList) => ipcRenderer.send('sync-profiles-order', namesList),

  /**
   * Notifica o Electron que o perfil ativo mudou dentro da UI do driver.
   * @param {string} profileName - Nome do perfil ativo.
   */
  reportActiveProfile: (profileName) => ipcRenderer.send('active-profile-changed', profileName),

  /**
   * Registra um callback para ouvir o evento de alteração de perfil vindo do processo principal.
   * @param {Function} callback - Função executada ao alterar o perfil, recebendo os argumentos (event, profileName).
   */
  onProfileChanged: (callback) => {
    if (typeof callback !== 'function') return;

    // Remove ouvinte anterior caso o mesmo callback já esteja registrado
    if (profileChangedListeners.has(callback)) {
      ipcRenderer.removeListener('profile-changed', profileChangedListeners.get(callback));
    }

    const listenerWrapper = (event, profileName) => callback(event, profileName);
    profileChangedListeners.set(callback, listenerWrapper);
    ipcRenderer.on('profile-changed', listenerWrapper);
  },

  /**
   * Remove o ouvinte do evento 'profile-changed'.
   * Se um callback específico for fornecido, remove apenas esse ouvinte.
   * Caso contrário, remove todos os ouvintes do evento.
   * @param {Function} [callback] - Callback opcional a ser removido.
   */
  removeProfileChangedListener: (callback) => {
    if (callback && profileChangedListeners.has(callback)) {
      const listenerWrapper = profileChangedListeners.get(callback);
      ipcRenderer.removeListener('profile-changed', listenerWrapper);
      profileChangedListeners.delete(callback);
    } else {
      profileChangedListeners.forEach((listenerWrapper) => {
        ipcRenderer.removeListener('profile-changed', listenerWrapper);
      });
      profileChangedListeners.clear();
    }
  }
});
