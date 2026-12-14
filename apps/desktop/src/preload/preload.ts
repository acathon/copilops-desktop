// Sandboxed preload: exposes the minimal, typed `window.copilops` API.
// No Node or Electron objects cross the context boundary, only functions and data.
import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron';
import { type CopilopsBridge, IPC, type ShellMessage } from '../shared/bridge';

const bridge: CopilopsBridge = {
  request(command, payload, options) {
    const message: Record<string, unknown> = { command, payload };
    if (options?.idempotencyKey) message.idempotencyKey = options.idempotencyKey;
    return ipcRenderer.invoke(IPC.request, message);
  },
  selectDirectory() {
    return ipcRenderer.invoke(IPC.selectDirectory);
  },
  selectFiles(defaultPath) {
    return ipcRenderer.invoke(IPC.selectFiles, defaultPath);
  },
  getRuntimeState() {
    return ipcRenderer.invoke(IPC.getRuntimeState);
  },
  setTheme(theme) {
    return ipcRenderer.invoke(IPC.setTheme, theme);
  },
  onMessage(listener) {
    const handler = (_event: IpcRendererEvent, message: ShellMessage) => listener(message);
    ipcRenderer.on(IPC.event, handler);
    return () => {
      ipcRenderer.removeListener(IPC.event, handler);
    };
  },
};

contextBridge.exposeInMainWorld('copilops', bridge);
