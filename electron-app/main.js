const { app, BrowserWindow, ipcMain, protocol, session, net } = require('electron');
const path = require('path');
const { fileURLToPath } = require('url');
const fs = require('fs');

// Módulos da aplicação
const TrayManager = require('./tray-manager');
const ProfileManager = require('./profile-manager');
const GlobalShortcutManager = require('./global-shortcuts');
const NotificationManager = require('./notification-manager');

// Forçar instância única (evita que o aplicativo seja aberto múltiplas vezes)
const gotTheLock = app.requestSingleInstanceLock();
if (!gotTheLock) {
  app.quit();
  process.exit(0);
}

// Variáveis globais para manter referências e evitar garbage collection
let mainWindow = null;
let isQuitting = false;
let trayManager = null;
let profileManager = null;
let shortcutManager = null;
let notificationManager = null;

// Caminho do diretório de perfis
const profilesDir = path.join(__dirname, 'profiles');

// Verifica se o app foi iniciado com --hidden (auto-start com Windows)
const startHidden = process.argv.includes('--hidden');

function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 1024,
    minHeight: 700,
    show: !startHidden, // Não mostra a janela se iniciado com --hidden
    title: 'MAD68 Driver',
    darkTheme: true,
    icon: path.join(__dirname, 'icons', 'icon.png'),
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false
    }
  });

  // Remove a barra de menu padrão do Electron
  mainWindow.setMenuBarVisibility(false);

  // --- Configuração para suporte ao WebHID ---
  // Interceptar a seleção de dispositivos HID e aprovar prioritariamente o endpoint Vendor-Defined
  mainWindow.webContents.session.on('select-hid-device', (event, details, callback) => {
    event.preventDefault();
    if (details.deviceList && details.deviceList.length > 0) {
      // Prioriza a coleção Vendor-Defined (usagePage >= 0xFF00) usada por teclados para firmware/config
      let selected = details.deviceList.find(device =>
        device.collections && device.collections.some(c => c.usagePage >= 0xFF00)
      );
      // Fallback: busca coleções que não sejam o teclado de boot padrão (usagePage 1, usage 6)
      if (!selected) {
        selected = details.deviceList.find(device =>
          device.collections && device.collections.some(c => c.usagePage !== 0x0001 || c.usage !== 0x0006)
        );
      }
      if (!selected) {
        selected = details.deviceList[0];
      }
      console.log('[Main] Dispositivo WebHID selecionado:', selected.name || selected.deviceId);
      callback(selected.deviceId);
    }
  });

  // Conceder permissões para WebHID
  mainWindow.webContents.session.setPermissionCheckHandler((webContents, permission) => {
    if (permission === 'hid') return true;
    return true; // Permite outras permissões necessárias para o funcionamento do driver
  });

  mainWindow.webContents.session.setDevicePermissionHandler((details) => {
    if (details.deviceType === 'hid') return true;
    return false;
  });

  // --- Interceptar protocolo file:// para resolver caminhos absolutos ---
  // O site clonado usa caminhos como /assets/... e /devices/... que, no sistema local,
  // seriam resolvidos na raiz do disco (ex: C:\assets\...). Redirecionamos para app/
  protocol.interceptFileProtocol('file', (request, callback) => {
    try {
      let filePath = fileURLToPath(request.url);
      const rootPath = path.parse(filePath).root;

      // Lista de pastas que devem ser redirecionadas para dentro de app/
      const folders = ['assets', 'devices', 'images'];
      for (const folder of folders) {
        const rootFolder = path.join(rootPath, folder);
        if (filePath.startsWith(rootFolder)) {
          const relativePath = filePath.substring(rootPath.length);
          filePath = path.join(__dirname, 'app', relativePath);
          break;
        }
      }

      // Resolve também /logo.svg, /logo-en.svg, /hm.gif na raiz
      const rootFiles = ['logo.svg', 'logo-en.svg', 'hm.gif'];
      const basename = path.basename(filePath);
      const dirname = path.dirname(filePath);
      if (dirname === rootPath || dirname === rootPath.slice(0, -1)) {
        if (rootFiles.includes(basename)) {
          filePath = path.join(__dirname, 'app', basename);
        }
      }

      callback({ path: filePath });
    } catch (error) {
      console.error('Erro ao interceptar protocolo file:', error);
      callback({ error: -2 });
    }
  });

  // Carregar a página principal do aplicativo web clonado
  mainWindow.loadFile(path.join(__dirname, 'app', 'index.html'));

  // Injetar o script de ponte para conectar perfis Electron ↔ App Vue
  mainWindow.webContents.on('did-finish-load', () => {
    try {
      const bridgeScript = fs.readFileSync(
        path.join(__dirname, 'profile-bridge.js'),
        'utf-8'
      );
      mainWindow.webContents.executeJavaScript(bridgeScript)
        .then(() => console.log('[Main] Bridge de perfis injetado com sucesso'))
        .catch(err => console.error('[Main] Erro ao injetar bridge:', err));
    } catch (err) {
      console.error('[Main] Erro ao ler profile-bridge.js:', err);
    }
  });

  // Minimizar para a bandeja do sistema (tray) ao invés de fechar
  mainWindow.on('close', (event) => {
    if (!isQuitting) {
      event.preventDefault();
      mainWindow.hide();
    }
  });
}

// Manipulador do evento de segunda instância (abre a janela existente)
app.on('second-instance', () => {
  if (mainWindow) {
    if (mainWindow.isMinimized()) mainWindow.restore();
    mainWindow.show();
    mainWindow.focus();
  }
});

// Ao ficar pronto, criar a janela e instanciar os gerenciadores
app.whenReady().then(() => {
  // --- Interceptador de requisições HTTPS/HTTP para arquivos de firmware e recursos locais ---
  // Serve os arquivos de firmware (.bin, .json, .zip) salvos em app/device/download/... 100% offline
  const handleRemoteOrLocal = async (request) => {
    try {
      const urlObj = new URL(request.url);
      const host = urlObj.hostname;
      if (
        host === 'cdn.vgn.cn' ||
        host === 'cdn.atk.pro' ||
        host.endsWith('.atk.pro') ||
        host.endsWith('.fgg.com.cn') ||
        host === 'fgg.com.cn'
      ) {
        let relPath = urlObj.pathname;
        const localPath = path.join(__dirname, 'app', relPath);

        if (fs.existsSync(localPath) && fs.statSync(localPath).isFile()) {
          console.log(`[Main Net Intercept] Servindo firmware/recurso local: ${request.url} -> ${localPath}`);
          return net.fetch('file:///' + localPath.replace(/\\/g, '/'));
        }
      }
    } catch (e) {
      console.error('[Main Net Intercept] Erro ao interceptar:', e);
    }
    return net.fetch(request);
  };

  try {
    protocol.handle('https', handleRemoteOrLocal);
    protocol.handle('http', handleRemoteOrLocal);
  } catch (err) {
    console.error('[Main] Erro ao registrar protocol handle:', err);
  }

  createWindow();

  // --- Inicializa os módulos de gerenciamento ---

  // Gerenciador de notificações
  notificationManager = new NotificationManager();

  // Gerenciador de perfis - lê os arquivos .mad-keyboard-config da pasta profiles/
  profileManager = new ProfileManager(profilesDir);
  profileManager.setMainWindow(mainWindow);
  profileManager.loadProfiles();

  // Define o primeiro perfil como ativo ao iniciar
  const profiles = profileManager.getProfiles();
  if (profiles.length > 0 && !profileManager.getCurrentProfile()) {
    profileManager.switchProfile(profiles[0].name);
  }

  // Gerenciador da bandeja do sistema (System Tray)
  trayManager = new TrayManager(mainWindow, profileManager, notificationManager);
  trayManager.init();

  // Gerenciador de atalhos globais de teclado
  shortcutManager = new GlobalShortcutManager(profileManager, notificationManager, trayManager);
  shortcutManager.register();

  // --- Canais IPC para comunicação com o Preload/Frontend ---

  // Obter a lista de perfis disponíveis
  ipcMain.handle('get-profiles', () => {
    return profileManager.getProfiles();
  });

  // Obter o perfil atualmente ativo
  ipcMain.handle('get-current-profile', () => {
    return profileManager.getCurrentProfile();
  });

  // Mudar para um perfil específico via frontend
  ipcMain.handle('switch-profile', (event, profileName) => {
    const result = profileManager.switchProfile(profileName);
    if (result.success) {
      notificationManager.notify(profileName);
      trayManager.updateMenu();
    }
    return result;
  });

  // Obter os dados brutos de um perfil para importação direta
  ipcMain.handle('get-profile-data', (event, profileName) => {
    const data = profileManager.getProfileData(profileName);
    if (data) {
      return { success: true, name: profileName, data: data };
    }
    return { success: false, error: 'Perfil não encontrado' };
  });

  // Importar um perfil via seleção de arquivo no diálogo nativo do sistema
  ipcMain.handle('import-profile-file', async () => {
    const { dialog } = require('electron');
    const result = await dialog.showOpenDialog(mainWindow, {
      title: 'Importar Perfil MAD68',
      filters: [
        { name: 'MAD68 Config', extensions: ['mad-keyboard-config'] }
      ],
      properties: ['openFile']
    });

    if (result.canceled || result.filePaths.length === 0) {
      return { success: false, error: 'Cancelado pelo usuário' };
    }

    const addResult = profileManager.addProfile(result.filePaths[0]);
    if (addResult.success) {
      // Re-registra atalhos e atualiza o tray para incluir o novo perfil
      shortcutManager.register();
      trayManager.updateMenu();
    }
    return addResult;
  });

  // Diálogo nativo para selecionar um arquivo de firmware (.bin / .zip) do PC
  ipcMain.handle('select-local-firmware-file', async () => {
    const { dialog } = require('electron');
    const result = await dialog.showOpenDialog(mainWindow, {
      title: 'Selecionar Arquivo de Firmware Local (MAD68)',
      defaultPath: path.join(__dirname, 'app', 'device', 'download'),
      filters: [
        { name: 'Firmware MAD68 (*.bin, *.zip)', extensions: ['bin', 'zip'] },
        { name: 'Todos os Arquivos', extensions: ['*'] }
      ],
      properties: ['openFile']
    });

    if (result.canceled || result.filePaths.length === 0) {
      return { success: false, error: 'Seleção cancelada pelo usuário' };
    }

    const filePath = result.filePaths[0];
    try {
      const stats = fs.statSync(filePath);
      return {
        success: true,
        filePath: filePath,
        fileName: path.basename(filePath),
        sizeBytes: stats.size
      };
    } catch (e) {
      return { success: false, error: e.message };
    }
  });

  // Retorna a lista de arquivos de firmware salvos localmente
  ipcMain.handle('get-local-firmwares', () => {
    try {
      const fwDir = path.join(__dirname, 'app', 'device', 'download');
      const filesList = [];
      function scanDir(dir) {
        if (!fs.existsSync(dir)) return;
        const items = fs.readdirSync(dir);
        items.forEach(item => {
          const full = path.join(dir, item);
          const stat = fs.statSync(full);
          if (stat.isDirectory()) scanDir(full);
          else if (item.endsWith('.bin') || item.endsWith('.zip')) {
            filesList.push({
              name: item,
              relativePath: path.relative(fwDir, full).replace(/\\/g, '/'),
              fullPath: full,
              sizeBytes: stat.size
            });
          }
        });
      }
      scanDir(fwDir);
      return { success: true, firmwares: filesList };
    } catch (err) {
      return { success: false, error: err.message };
    }
  });

  // Sincronizar a ordem dos perfis conforme exibidos na UI do driver Vue
  ipcMain.on('sync-profiles-order', (event, orderedNames) => {
    if (profileManager && profileManager.setCustomOrder(orderedNames)) {
      console.log('[Main] Ordem dos perfis sincronizada com a UI:', orderedNames.join(', '));
      if (shortcutManager) shortcutManager.register();
      if (trayManager) trayManager.updateMenu();
    }
  });

  // Notificação vinda do renderer quando o perfil ativo muda dentro da página do driver
  ipcMain.on('active-profile-changed', (event, profileName) => {
    if (profileManager && profileManager.getCurrentProfile() !== profileName) {
      profileManager.currentProfile = profileName;
      console.log(`[Main] Perfil ativo atualizado via UI: "${profileName}"`);
      if (trayManager) trayManager.updateMenu();
    }
  });

  // Em macOS, recriar a janela ao clicar no ícone do dock se não houver outras janelas
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) {
      createWindow();
    }
  });
});

// Evento disparado antes da aplicação sair efetivamente
app.on('before-quit', () => {
  isQuitting = true;
});

// Desregistrar atalhos ao sair
app.on('will-quit', () => {
  if (shortcutManager) shortcutManager.unregister();
  if (trayManager) trayManager.destroy();
});

// Fechar quando todas as janelas forem fechadas (exceto macOS)
app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    app.quit();
  }
});
