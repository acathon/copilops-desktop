// End-to-end tests against the built app (pnpm build first) and the real runtime.
// The runtime uses its deterministic fake provider here (COPILOPS_PROVIDER=fake,
// honoured only by unpackaged debug builds), so these tests spend no Copilot credits.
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
  await page.waitForTimeout(350); // let entrance transitions settle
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

async function launch(
  userDataDir: string,
  extraEnv: Record<string, string> = { COPILOPS_PROVIDER: 'fake' },
): Promise<{ app: ElectronApplication; page: Page }> {
  const env: Record<string, string> = {};
  for (const [k, v] of Object.entries(process.env)) if (v !== undefined) env[k] = v;
  env.COPILOPS_USER_DATA_DIR = userDataDir;
  env.COPILOPS_RUNTIME_PATH = runtimePath;
  delete env.COPILOPS_DEV_SERVER_URL;
  delete env.COPILOPS_PROVIDER;
  Object.assign(env, extraEnv);
  const app = await electron.launch({ args: [appDir], cwd: appDir, env });
  const page = await app.firstWindow();
  await expect(page.getByTestId('account')).toHaveAttribute('data-runtime-state', 'connected', { timeout: 20_000 });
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
      bridge: ['getRuntimeState', 'onMessage', 'request', 'selectDirectory', 'setTheme'],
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

test('conversations stream, persist, stop on request and follow the theme', async () => {
  const userData = tempDir('conversations');
  const before = runtimePids();
  let { app, page } = await launch(userData);
  await addProject(app, page, tempDir('repo-alpha'), 'Alpha', '02-add-project-dialog');
  const alpha = page.getByRole('tabpanel', { name: 'Alpha' });
  await expect(alpha.getByRole('heading', { level: 1 })).toContainText('What are we working on in Alpha?');
  await screenshot(page, '03-new-conversation');

  // Send a message: it streams in, then the conversation appears in the sidebar.
  await alpha.getByTestId('composer-input').fill('Summarize the **architecture** of this repo');
  await alpha.getByTestId('composer-input').press('Enter');
  await expect(alpha.getByTestId('user-message')).toHaveText('Summarize the **architecture** of this repo');
  await expect(alpha.getByTestId('assistant-message')).toContainText('You said: Summarize the architecture of this repo');
  await expect(page.getByTestId('conversation-list').getByRole('button')).toHaveText([
    'Summarize the **architecture** of this repo',
  ]);
  await screenshot(page, '04-conversation');

  // Stop a slow reply: the partial answer is kept and marked as stopped.
  await alpha.getByTestId('composer-input').fill('[slow] walk me through every module one by one please');
  await alpha.getByTestId('composer-input').press('Enter');
  await expect(alpha.getByTestId('streaming-message')).toContainText('You', { timeout: 10_000 });
  await alpha.getByRole('button', { name: 'Stop response' }).click();
  await expect(alpha.getByText('Stopped before completion.')).toBeVisible();

  // A second project keeps its own draft and conversations.
  await addProject(app, page, tempDir('repo-beta'), 'Beta');
  const beta = page.getByRole('tabpanel', { name: 'Beta' });
  await beta.getByTestId('composer-input').fill('Draft for Beta');
  await page.getByRole('tab', { name: 'Alpha' }).click();
  await expect(alpha.getByTestId('assistant-message')).toHaveCount(2);
  await page.getByRole('tab', { name: 'Beta' }).click();
  await expect(beta.getByTestId('composer-input')).toHaveValue('Draft for Beta');
  await page.getByRole('tab', { name: 'Alpha' }).click();

  // Theme switch: light mode with the native caption buttons following along.
  await page.getByRole('button', { name: 'Switch to light theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await screenshot(page, '05-conversation-light');
  await page.getByRole('button', { name: 'Context panel' }).click();
  await expect(page.getByRole('complementary', { name: 'Context' })).toBeVisible();
  await screenshot(page, '06-context-panel-light');
  await page.getByRole('button', { name: 'Context panel' }).click();
  await page.waitForTimeout(600); // let debounced settings writes land
  await app.close();
  await expect.poll(() => [...runtimePids()].filter((pid) => !before.has(pid)).length, { timeout: 10_000 }).toBe(0);

  // Restart: projects, tabs, theme and conversations are restored.
  ({ app, page } = await launch(userData));
  try {
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.getByRole('tab', { name: 'Alpha', selected: true })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Beta' })).toBeVisible();
    await page.getByTestId('conversation-list').getByRole('button').first().click();
    await expect(page.getByRole('tabpanel', { name: 'Alpha' }).getByTestId('user-message')).toHaveCount(2);
  } finally {
    await app.close();
  }
});

test('the app explains what is missing when the Copilot CLI is not installed', async () => {
  const { app, page } = await launch(tempDir('no-cli'), {
    COPILOPS_COPILOT_CLI: path.join(os.tmpdir(), 'not-installed', 'copilot.exe'),
  });
  try {
    await addProject(app, page, tempDir('repo-no-cli'), 'Gamma');
    const card = page.getByTestId('copilot-sign-in');
    await expect(card.getByRole('heading')).toHaveText('GitHub Copilot CLI needed');
    await expect(card).toContainText('was not found');
    await expect(page.getByTestId('account')).toContainText('Copilot CLI not found');
    await screenshot(page, '07-copilot-cli-missing');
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

    await expect(page.getByText('Connection to the runtime was lost. Reconnecting…')).toBeVisible({ timeout: 10_000 });
    await screenshot(page, '08-runtime-reconnecting');
    await expect(page.getByTestId('account')).toHaveAttribute('data-runtime-state', 'connected', { timeout: 20_000 });
    await expect(page.getByTestId('project-list').getByRole('button', { name: 'Survivor' })).toBeVisible();
  } finally {
    await app.close();
  }
});
