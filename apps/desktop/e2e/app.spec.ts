// End-to-end tests against the built app (pnpm build first) and the real runtime.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { type ElectronApplication, _electron as electron, expect, type Page, test } from '@playwright/test';

const appDir = path.resolve(__dirname, '..');
const runtimePath =
  process.env.COPILOPS_RUNTIME_PATH ??
  path.join(
    process.env.CARGO_TARGET_DIR ?? path.join(process.env.LOCALAPPDATA ?? os.tmpdir(), 'copilops-dev', 'target'),
    'debug',
    'copilops-runtime.exe',
  );
// Milestone screenshots are committed (pnpm screenshots sets these to docs/screenshots/<phase>
// and a neutral folder root, so no personal path appears in the images).
const shots = process.env.COPILOPS_SCREENSHOT_DIR ?? path.join(appDir, 'test-results', 'screenshots');
const tempRoot = process.env.COPILOPS_E2E_ROOT ?? os.tmpdir();

async function screenshot(page: Page, name: string): Promise<void> {
  mkdirSync(shots, { recursive: true });
  await page.screenshot({ path: path.join(shots, `${name}.png`) });
}

function runtimePids(): Set<number> {
  const out = execFileSync('tasklist', ['/FO', 'CSV', '/NH', '/FI', 'IMAGENAME eq copilops-runtime.exe'], {
    encoding: 'utf8',
  });
  const pids = new Set<number>();
  for (const line of out.split(/\r?\n/)) {
    const match = /^"copilops-runtime\.exe","(\d+)"/i.exec(line);
    if (match?.[1]) pids.add(Number(match[1]));
  }
  return pids;
}

async function launch(userDataDir: string): Promise<{ app: ElectronApplication; page: Page }> {
  const env: Record<string, string> = {};
  for (const [k, v] of Object.entries(process.env)) if (v !== undefined) env[k] = v;
  env.COPILOPS_USER_DATA_DIR = userDataDir;
  env.COPILOPS_RUNTIME_PATH = runtimePath;
  delete env.COPILOPS_DEV_SERVER_URL;
  const app = await electron.launch({ args: [appDir], cwd: appDir, env });
  const page = await app.firstWindow();
  await expect(page.getByTestId('runtime-status')).toHaveText('Runtime connected', { timeout: 20_000 });
  return { app, page };
}

/** Replaces native dialogs in the main process so tests never block on them. */
async function mockNativeDialogs(app: ElectronApplication, folder: string): Promise<void> {
  await app.evaluate(({ dialog }, chosen) => {
    dialog.showOpenDialog = (async () => ({ canceled: false, filePaths: [chosen] })) as typeof dialog.showOpenDialog;
    dialog.showMessageBox = (async () => ({ response: 1, checkboxChecked: false })) as typeof dialog.showMessageBox;
  }, folder);
}

async function addProject(
  app: ElectronApplication,
  page: Page,
  folder: string,
  name: string,
  shotName?: string,
): Promise<void> {
  await mockNativeDialogs(app, folder);
  await page.getByRole('button', { name: 'Add project' }).first().click();
  const dialog = page.getByRole('dialog', { name: 'Add project' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Choose folder…' }).click();
  await expect(dialog.getByLabel('Project folder')).toHaveValue(folder);
  await dialog.getByLabel('Name').fill(name);
  if (shotName) await screenshot(page, shotName);
  await dialog.getByRole('button', { name: 'Add project' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('tab', { name, selected: true })).toBeVisible();
}

function tempDir(tag: string): string {
  mkdirSync(tempRoot, { recursive: true });
  return mkdtempSync(path.join(tempRoot, `${tag}-`));
}

test('renderer is sandboxed and the shell enforces its security baseline', async () => {
  const { app, page } = await launch(tempDir('security'));
  try {
    await mockNativeDialogs(app, os.tmpdir());
    expect(page.url()).toBe('app://copilops/index.html');

    const globals = await page.evaluate(() => {
      const w = window as unknown as Record<string, unknown>;
      return {
        require: typeof w.require,
        process: typeof w.process,
        module: typeof w.module,
        bridge: Object.keys(window.copilops).sort(),
      };
    });
    expect(globals).toEqual({
      require: 'undefined',
      process: 'undefined',
      module: 'undefined',
      bridge: ['getRuntimeState', 'onMessage', 'request', 'selectDirectory'],
    });

    // CSP: inline script does not run; the renderer cannot reach the network.
    const inlineRan = await page.evaluate(() => {
      const script = document.createElement('script');
      script.textContent = 'window.__inlineRan = true';
      document.head.append(script);
      return (window as unknown as { __inlineRan?: boolean }).__inlineRan === true;
    });
    expect(inlineRan).toBe(false);
    const fetchResult = await page.evaluate(async () => {
      try {
        await fetch('https://example.com/');
        return 'reached';
      } catch {
        return 'blocked';
      }
    });
    expect(fetchResult).toBe('blocked');

    // Lifecycle commands are main-process only; unknown commands are rejected before the runtime.
    const denied = await page.evaluate(async () => {
      const bridge = window.copilops as unknown as {
        request(c: string, p: object): Promise<{ ok: boolean; error?: { errorCode: string } }>;
      };
      return Promise.all([bridge.request('app.shutdown', {}), bridge.request('project.delete_all', {})]);
    });
    for (const outcome of denied) {
      expect(outcome.ok).toBe(false);
      expect(outcome.error?.errorCode).toBe('protocol.invalid_request');
    }

    // New windows and foreign navigation are refused.
    expect(await page.evaluate(() => window.open('https://example.com/') === null)).toBe(true);
    await page.evaluate(() => {
      window.location.href = 'https://example.com/';
    });
    await page.waitForTimeout(500);
    expect(page.url()).toBe('app://copilops/index.html');
    expect(app.windows()).toHaveLength(1);

    await screenshot(page, '01-welcome');
  } finally {
    await app.close();
  }
});

test('projects persist across restarts and each tab keeps its own state', async () => {
  const userData = tempDir('projects');
  const repoA = tempDir('repo-alpha');
  const repoB = tempDir('repo-beta');
  const before = runtimePids();

  let { app, page } = await launch(userData);
  await addProject(app, page, repoA, 'Alpha', '02-add-project-dialog');
  await addProject(app, page, repoB, 'Beta');
  await expect(page.getByTestId('project-list').getByRole('button')).toHaveCount(2);

  // Per-tab state: a draft typed in Alpha survives switching to Beta and back.
  await page.getByRole('tab', { name: 'Alpha' }).click();
  const alphaPanel = page.getByRole('tabpanel', { name: 'Alpha' });
  await alphaPanel.getByTestId('composer-draft').fill('Refactor the parser');
  await page.getByRole('tab', { name: 'Beta' }).click();
  await expect(page.getByRole('tabpanel', { name: 'Beta' })).toBeVisible();
  await expect(alphaPanel).toBeHidden();
  await page.getByRole('tab', { name: 'Alpha' }).click();
  await expect(alphaPanel.getByTestId('composer-draft')).toHaveValue('Refactor the parser');

  // Keyboard: Ctrl+Tab moves to the next project tab.
  await page.keyboard.press('Control+Tab');
  await expect(page.getByRole('tab', { name: 'Beta', selected: true })).toBeVisible();

  await screenshot(page, '03-project-workspace');
  await page.getByRole('button', { name: 'Context panel' }).click();
  await expect(page.getByRole('complementary', { name: 'Context' })).toBeHidden();
  await screenshot(page, '04-context-panel-collapsed');
  await page.getByRole('button', { name: 'Context panel' }).click();
  await page.waitForTimeout(600); // let debounced settings writes land
  await app.close();

  // The runtime must not outlive the app.
  await expect.poll(() => [...runtimePids()].filter((pid) => !before.has(pid)).length, { timeout: 10_000 }).toBe(0);

  ({ app, page } = await launch(userData));
  try {
    await expect(page.getByTestId('project-list').getByRole('button')).toHaveCount(2);
    await expect(page.getByRole('tab', { name: 'Alpha' })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Beta', selected: true })).toBeVisible();
  } finally {
    await app.close();
  }
});

test('the app reconnects after the runtime crashes', async () => {
  const before = runtimePids();
  const { app, page } = await launch(tempDir('crash'));
  try {
    await addProject(app, page, tempDir('repo-crash'), 'Survivor');
    const spawned = [...runtimePids()].filter((pid) => !before.has(pid));
    expect(spawned).toHaveLength(1);
    execFileSync('taskkill', ['/PID', String(spawned[0]), '/F']);

    await expect(page.getByTestId('runtime-status')).toHaveText('Reconnecting…', { timeout: 10_000 });
    await expect(page.getByRole('status')).toContainText('Reconnecting');
    await screenshot(page, '05-runtime-reconnecting');
    await expect(page.getByTestId('runtime-status')).toHaveText('Runtime connected', { timeout: 20_000 });
    await expect(page.getByTestId('project-list').getByRole('button', { name: 'Survivor' })).toBeVisible();
  } finally {
    await app.close();
  }
});
