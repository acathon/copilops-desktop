// Locations used by the main process. Development-only overrides are ignored
// in packaged builds.
import path from 'node:path';
import { app } from 'electron';

export const APP_SCHEME = 'app';
export const APP_HOST = 'copilops';
export const APP_ORIGIN = `${APP_SCHEME}://${APP_HOST}`;
export const APP_ENTRY_URL = `${APP_ORIGIN}/index.html`;

const DEV_SERVER_PATTERN = /^http:\/\/(localhost|127\.0\.0\.1):\d{2,5}\/?$/;

/** Vite dev server URL, only in unpackaged development runs. */
export function devServerUrl(): string | undefined {
  if (app.isPackaged) return undefined;
  const url = process.env.COPILOPS_DEV_SERVER_URL;
  return url && DEV_SERVER_PATTERN.test(url) ? url : undefined;
}

/** dist/main → dist/renderer and dist/preload (both inside app.asar when packaged). */
export function rendererDir(): string {
  return path.join(__dirname, '..', 'renderer');
}

export function preloadPath(): string {
  return path.join(__dirname, '..', 'preload', 'preload.cjs');
}

/**
 * The runtime binary is resolved by absolute path, never through PATH.
 * Packaged: shipped in `resources/`. Development: the cargo build output.
 */
export function runtimeBinaryPath(): string {
  const exe = process.platform === 'win32' ? 'copilops-runtime.exe' : 'copilops-runtime';
  if (app.isPackaged) return path.join(process.resourcesPath, exe);
  const override = process.env.COPILOPS_RUNTIME_PATH;
  if (override) return path.resolve(override);
  const targetDir =
    process.env.CARGO_TARGET_DIR ?? path.join(process.env.LOCALAPPDATA ?? app.getPath('temp'), 'copilops-dev', 'target');
  return path.join(targetDir, 'debug', exe);
}

/** Applies the test/dev user-data override. Must run before `app.whenReady()`. */
export function applyUserDataOverride(): void {
  const override = process.env.COPILOPS_USER_DATA_DIR;
  if (!app.isPackaged && override) app.setPath('userData', path.resolve(override));
}
