// Electron security baseline (docs/ELECTRON_SECURITY.md §2–§5).
import {
  app,
  dialog,
  type Session,
  shell,
  type WebContents,
  type WebFrameMain,
  type WebPreferences,
} from 'electron';
import { APP_ORIGIN } from './paths';
import type { Logger } from './runtime-supervisor';

export function secureWebPreferences(preload: string): WebPreferences {
  return {
    preload,
    contextIsolation: true,
    sandbox: true,
    nodeIntegration: false,
    nodeIntegrationInWorker: false,
    nodeIntegrationInSubFrames: false,
    webSecurity: true,
    allowRunningInsecureContent: false,
    webviewTag: false,
    experimentalFeatures: false,
    spellcheck: true,
    devTools: !app.isPackaged,
  };
}

/** Origins allowed to host the UI: the app scheme, plus the Vite dev server in development. */
export function trustedOrigins(devUrl: string | undefined): Set<string> {
  const origins = new Set([APP_ORIGIN]);
  if (devUrl) origins.add(new URL(devUrl).origin);
  return origins;
}

/**
 * Origin of a URL. Node's WHATWG URL reports "null" as the origin of non-special
 * schemes such as `app:`, so derive scheme://host for those ourselves (this matches
 * what Chromium reports for a scheme registered as standard).
 */
export function originOf(url: string): string | undefined {
  try {
    const parsed = new URL(url);
    if (parsed.origin !== 'null') return parsed.origin;
    return parsed.host ? `${parsed.protocol}//${parsed.host}` : undefined;
  } catch {
    return undefined;
  }
}

/** Scheme and host only: enough to diagnose a block without logging full URLs. */
function describeUrl(url: string): string {
  try {
    const parsed = new URL(url);
    return `${parsed.protocol}//${parsed.host}`;
  } catch {
    return 'invalid URL';
  }
}

/** IPC senders must be the top-level frame of a trusted origin. */
export function isTrustedFrame(frame: WebFrameMain | null | undefined, origins: Set<string>): boolean {
  if (!frame || frame.parent !== null) return false;
  return origins.has(frame.origin);
}

/** Opens https links in the user's browser after an explicit confirmation. */
export async function openExternalWithConfirmation(url: string, logger: Logger): Promise<void> {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return;
  }
  if (parsed.protocol !== 'https:') {
    logger('warn', `blocked external link with protocol ${parsed.protocol}`);
    return;
  }
  const { response } = await dialog.showMessageBox({
    type: 'question',
    buttons: ['Open in browser', 'Cancel'],
    defaultId: 1,
    cancelId: 1,
    title: 'Open external link',
    message: 'Open this link in your browser?',
    detail: parsed.href,
    noLink: true,
  });
  if (response === 0) await shell.openExternal(parsed.href);
}

export function hardenSession(ses: Session, csp: string, origins: Set<string>, logger: Logger): void {
  const fromTrusted = (url: string) => {
    const origin = originOf(url);
    return origin !== undefined && origins.has(origin);
  };

  ses.setPermissionRequestHandler((contents, permission, callback) => {
    const allowed = permission === 'clipboard-sanitized-write' && fromTrusted(contents.getURL());
    if (!allowed) logger('warn', `denied permission request: ${permission}`);
    callback(allowed);
  });
  ses.setPermissionCheckHandler((_contents, permission, requestingOrigin) => {
    return permission === 'clipboard-sanitized-write' && origins.has(requestingOrigin);
  });
  ses.setDevicePermissionHandler(() => false);
  ses.on('will-download', (event) => {
    event.preventDefault();
    logger('warn', 'blocked a download initiated by web content');
  });

  // Backstop: only the app scheme, the dev server and in-memory URLs may load.
  ses.webRequest.onBeforeRequest((details, callback) => {
    const url = details.url;
    const allowed =
      fromTrusted(url) || url.startsWith('devtools:') || url.startsWith('data:') || url.startsWith('blob:') ||
      (!app.isPackaged && url.startsWith('ws://') && fromTrusted(url.replace(/^ws:/, 'http:')));
    if (!allowed) logger('warn', `blocked request to ${describeUrl(url)}`);
    callback({ cancel: !allowed });
  });
  ses.webRequest.onHeadersReceived((details, callback) => {
    const headers = { ...details.responseHeaders };
    headers['Content-Security-Policy'] = [csp];
    headers['X-Content-Type-Options'] = ['nosniff'];
    callback({ responseHeaders: headers });
  });
}

/** Locks navigation and window creation for every web contents (§3). */
export function installNavigationGuards(origins: Set<string>, logger: Logger): void {
  app.on('web-contents-created', (_event, contents: WebContents) => {
    const guard = (event: { preventDefault(): void }, url: string) => {
      const origin = originOf(url);
      if (origin === undefined || !origins.has(origin)) {
        event.preventDefault();
        logger('warn', `blocked navigation to ${describeUrl(url)}`);
      }
    };
    contents.on('will-navigate', guard);
    contents.on('will-redirect', guard);
    contents.on('will-attach-webview', (event) => {
      event.preventDefault();
      logger('warn', 'blocked <webview> attachment');
    });
    contents.setWindowOpenHandler(({ url }) => {
      void openExternalWithConfirmation(url, logger);
      return { action: 'deny' };
    });
  });
}
