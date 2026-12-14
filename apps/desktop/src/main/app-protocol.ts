// Serves the bundled renderer from `app://copilops/` (no file:// loading).
import { readFile } from 'node:fs/promises';
import { protocol } from 'electron';
import { mimeTypeFor, resolveAssetPath } from './asset-path';
import { APP_HOST, APP_SCHEME } from './paths';

/** Must run before `app.whenReady()`. */
export function registerAppSchemePrivileges(): void {
  protocol.registerSchemesAsPrivileged([
    {
      scheme: APP_SCHEME,
      privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: false, stream: false },
    },
  ]);
}

function notFound(csp: string): Response {
  return new Response('Not found', {
    status: 404,
    headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Content-Security-Policy': csp },
  });
}

export function handleAppProtocol(rendererRoot: string, csp: string): void {
  protocol.handle(APP_SCHEME, async (request) => {
    const url = new URL(request.url);
    if (url.host !== APP_HOST || request.method !== 'GET') return notFound(csp);
    const filePath = resolveAssetPath(rendererRoot, url.pathname);
    if (!filePath) return notFound(csp);
    try {
      const body = await readFile(filePath);
      return new Response(body, {
        status: 200,
        headers: {
          'Content-Type': mimeTypeFor(filePath),
          'Content-Security-Policy': csp,
          'X-Content-Type-Options': 'nosniff',
          'Cache-Control': 'no-store',
        },
      });
    } catch {
      return notFound(csp);
    }
  });
}
