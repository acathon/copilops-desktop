// Renderer ⇄ main IPC (docs/ELECTRON_SECURITY.md §7). Main validates the sender,
// the envelope and the command allowlist, then relays to the runtime, which
// validates payload semantics authoritatively.
import { BrowserWindow, dialog, type IpcMainInvokeEvent, ipcMain } from 'electron';
import { parseRendererRequest, type RequestOutcome } from '@copilops/protocol';
import { IPC, type RuntimeStateInfo, type ShellMessage } from '../shared/bridge';
import type { Logger, RuntimeSupervisor } from './runtime-supervisor';
import { isTrustedFrame } from './security';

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

  ipcMain.handle(IPC.getRuntimeState, (event): RuntimeStateInfo | null => {
    if (!trusted(event)) return null;
    return supervisor.state;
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
