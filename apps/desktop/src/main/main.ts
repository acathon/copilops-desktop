// CopilOps Desktop main process: a thin, hardened shell around the Rust runtime.
import path from 'node:path';
import { app, BrowserWindow, Menu, nativeTheme, session } from 'electron';
import { handleAppProtocol, registerAppSchemePrivileges } from './app-protocol';
import { contentSecurityPolicy } from './csp';
import { HEADER_HEIGHT, registerIpc, WINDOW_COLORS } from './ipc';
import { createFileLogger } from './logger';
import {
  APP_ENTRY_URL,
  applyUserDataOverride,
  devServerUrl,
  preloadPath,
  rendererDir,
  runtimeBinaryPath,
} from './paths';
import { RuntimeSupervisor } from './runtime-supervisor';
import { hardenSession, installNavigationGuards, secureWebPreferences, trustedOrigins } from './security';

/** Development/test-only runtime switches; packaged builds never forward them. */
function devRuntimeEnv(): Record<string, string> | undefined {
  if (app.isPackaged) return undefined;
  const env: Record<string, string> = {};
  for (const key of ['COPILOPS_PROVIDER', 'COPILOPS_COPILOT_CLI']) {
    const value = process.env[key];
    if (value) env[key] = value;
  }
  return Object.keys(env).length > 0 ? env : undefined;
}

applyUserDataOverride();
registerAppSchemePrivileges();
app.enableSandbox();
nativeTheme.themeSource = 'dark';

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  void bootstrap();
}

async function bootstrap(): Promise<void> {
  const logger = createFileLogger(path.join(app.getPath('userData'), 'logs'), 'main', !app.isPackaged);
  const devUrl = devServerUrl();
  const csp = contentSecurityPolicy(devUrl !== undefined);
  const origins = trustedOrigins(devUrl);

  const supervisor = new RuntimeSupervisor({
    binaryPath: runtimeBinaryPath(),
    dataDir: app.getPath('userData'),
    clientVersion: app.getVersion(),
    logger,
    ...(devRuntimeEnv() ? { extraEnv: devRuntimeEnv() as Record<string, string> } : {}),
  });

  installNavigationGuards(origins, logger);
  let mainWindow: BrowserWindow | undefined;

  app.on('second-instance', () => {
    if (!mainWindow) return;
    if (mainWindow.isMinimized()) mainWindow.restore();
    mainWindow.focus();
  });

  let shuttingDown = false;
  app.on('before-quit', (event) => {
    if (shuttingDown) return;
    shuttingDown = true;
    event.preventDefault();
    void supervisor.stop().finally(() => app.quit());
  });
  app.on('window-all-closed', () => app.quit());

  await app.whenReady();
  logger('info', `starting CopilOps Desktop ${app.getVersion()} (electron ${process.versions.electron})`);
  hardenSession(session.defaultSession, csp, origins, logger);
  handleAppProtocol(rendererDir(), csp);
  registerIpc(supervisor, origins, logger);
  if (app.isPackaged) Menu.setApplicationMenu(null);

  mainWindow = new BrowserWindow({
    width: 1440,
    height: 900,
    minWidth: 960,
    minHeight: 600,
    show: false,
    title: 'CopilOps Desktop',
    backgroundColor: WINDOW_COLORS.dark.background,
    titleBarStyle: 'hidden',
    titleBarOverlay: {
      color: WINDOW_COLORS.dark.background,
      symbolColor: WINDOW_COLORS.dark.symbols,
      height: HEADER_HEIGHT,
    },
    webPreferences: secureWebPreferences(preloadPath()),
  });
  mainWindow.once('ready-to-show', () => mainWindow?.show());
  mainWindow.on('closed', () => {
    mainWindow = undefined;
  });

  void supervisor.start();
  await mainWindow.loadURL(devUrl ?? APP_ENTRY_URL);
}
