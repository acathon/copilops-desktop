// Renderer ⇄ main IPC (docs/ELECTRON_SECURITY.md §7). Main validates the sender,
// the envelope and the command allowlist, then relays to the runtime, which
// validates payload semantics authoritatively.
import { BrowserWindow, dialog, type IpcMainInvokeEvent, ipcMain, nativeTheme } from 'electron';
import { parseRendererRequest, type RequestOutcome } from '@copilops/protocol';
import {
  IPC,
  MAX_SELECTED_FILES,
  type RuntimeStateInfo,
  type ShellMessage,
  THEMES,
  type ThemeName,
} from '../shared/bridge';
import type { Logger, RuntimeSupervisor } from './runtime-supervisor';
import { isTrustedFrame } from './security';

/** Header height shared with the renderer (`--header-height`). */
export const HEADER_HEIGHT = 40;

export const WINDOW_COLORS: Record<ThemeName, { background: string; symbols: string }> = {
  dark: { background: '#0f141b', symbols: '#c5cdd8' },
  light: { background: '#ffffff', symbols: '#334155' },
};

export function applyWindowTheme(window: BrowserWindow | null, theme: ThemeName): void {
  nativeTheme.themeSource = theme;
  if (!window || window.isDestroyed()) return;
  const colors = WINDOW_COLORS[theme];
  window.setBackgroundColor(colors.background);
  window.setTitleBarOverlay({ color: colors.background, symbolColor: colors.symbols, height: HEADER_HEIGHT });
}

/** Upper bound for one renderer request (main-side; the runtime enforces its own limit). */
export const MAX_RENDERER_REQUEST_BYTES = 1024 * 1024;

function rejected(errorCode: string, message: string): RequestOutcome<never> {
  return { ok: false, error: { code: -32600, message, errorCode, retryable: false } };
}

export function registerIpc(supervisor: RuntimeSupervisor, origins: Set<string>, logger: Logger): void {
  const trusted = (event: IpcMainInvokeEvent) => {
    const ok = isTrustedFrame(event.senderFrame, origins);
    if (!ok) logger('warn', 'rejected IPC from an untrusted frame');
    return ok;
  };

  ipcMain.handle(IPC.request, async (event, raw: unknown) => {
    if (!trusted(event)) return rejected('ipc.untrusted_sender', 'Request rejected');
    let size: number;
    try {
      size = Buffer.byteLength(JSON.stringify(raw) ?? '', 'utf8');
    } catch {
      return rejected('protocol.invalid_request', 'Request is not serializable');
    }
    if (size > MAX_RENDERER_REQUEST_BYTES) return rejected('protocol.message_too_large', 'Request is too large');
    const parsed = parseRendererRequest(raw);
    if (!parsed.ok) return rejected('protocol.invalid_request', `Invalid request: ${parsed.reason}`);
    const { command, payload, idempotencyKey } = parsed.value;
    return supervisor.request(command, payload, idempotencyKey === undefined ? {} : { idempotencyKey });
  });

  ipcMain.handle(IPC.selectDirectory, async (event) => {
    if (!trusted(event)) return null;
    const window = BrowserWindow.fromWebContents(event.sender);
    const options: Electron.OpenDialogOptions = {
      title: 'Choose the project folder',
      properties: ['openDirectory', 'dontAddToRecent'],
    };
    const result = window ? await dialog.showOpenDialog(window, options) : await dialog.showOpenDialog(options);
    return result.canceled ? null : (result.filePaths[0] ?? null);
  });

  ipcMain.handle(IPC.selectFiles, async (event, defaultPath: unknown): Promise<string[]> => {
    if (!trusted(event)) return [];
    const window = BrowserWindow.fromWebContents(event.sender);
    const options: Electron.OpenDialogOptions = {
      title: 'Attach files',
      properties: ['openFile', 'multiSelections', 'dontAddToRecent'],
      // Only a starting folder; the runtime decides which files may be attached.
      ...(typeof defaultPath === 'string' && defaultPath.length > 0 && defaultPath.length <= 1024 ? { defaultPath } : {}),
    };
    const result = window ? await dialog.showOpenDialog(window, options) : await dialog.showOpenDialog(options);
    return result.canceled ? [] : result.filePaths.slice(0, MAX_SELECTED_FILES);
  });

  ipcMain.handle(IPC.getRuntimeState, (event): RuntimeStateInfo | null => {
    if (!trusted(event)) return null;
    return supervisor.state;
  });

  ipcMain.handle(IPC.setTheme, (event, theme: unknown) => {
    if (!trusted(event) || !THEMES.includes(theme as ThemeName)) return;
    applyWindowTheme(BrowserWindow.fromWebContents(event.sender), theme as ThemeName);
  });

  const broadcast = (message: ShellMessage) => {
    for (const window of BrowserWindow.getAllWindows()) {
      const frame = window.webContents.mainFrame;
      if (!window.isDestroyed() && isTrustedFrame(frame, origins)) {
        window.webContents.send(IPC.event, message);
      }
    }
  };
  supervisor.on('state', (info) => broadcast({ kind: 'runtime-state', info }));
  supervisor.on('event', (event) => broadcast({ kind: 'runtime-event', event }));
}
