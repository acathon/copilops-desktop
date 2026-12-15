// End-to-end tests against the built app (pnpm build first) and the real runtime.
// The runtime uses its deterministic fake provider here (COPILOPS_PROVIDER=fake,
// honoured only by unpackaged debug builds), so these tests spend no Copilot credits.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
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
const GREETING = /^(Good (morning|afternoon|evening)|Working late), fake-user$/;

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
async function mockNativeDialogs(app: ElectronApplication, chosen: string): Promise<void> {
  await app.evaluate(({ dialog }, picked) => {
    dialog.showOpenDialog = (async () => ({ canceled: false, filePaths: [picked] })) as typeof dialog.showOpenDialog;
    dialog.showMessageBox = (async () => ({ response: 1, checkboxChecked: false })) as typeof dialog.showMessageBox;
  }, chosen);
}

/** Adds a project from the Projects page; the app opens it as a Code tab. */
async function addProject(
  app: ElectronApplication,
  page: Page,
  folder: string,
  name: string,
  shotName?: string,
): Promise<void> {
  await mockNativeDialogs(app, folder);
  await page.getByTestId('nav-projects').click();
  await page.getByTestId('projects-add').click();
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

const tempDirs: string[] = [];

function tempDir(tag: string): string {
  mkdirSync(tempRoot, { recursive: true });
  const dir = mkdtempSync(path.join(tempRoot, `copilops-e2e-${tag}-`));
  tempDirs.push(dir);
  return dir;
}

test.afterAll(() => {
  for (const dir of tempDirs) rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
});

async function send(page: Page, text: string): Promise<void> {
  const input = page.getByTestId('composer-input');
  await input.fill(text);
  await input.press('Enter');
}

test('renderer is sandboxed and the shell enforces its security baseline', async () => {
  const { app, page } = await launch(tempDir('security'));
  try {
    await mockNativeDialogs(app, os.tmpdir());
    expect(page.url()).toBe('app://copilops/index.html');

    // First launch: the Work home screen, greeting the signed-in account.
    await expect(page.getByTestId('greeting')).toHaveText(GREETING);
    await expect(page.getByTestId('account')).toContainText('fake-user');
    await screenshot(page, '01-work-home');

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
      bridge: ['getRuntimeState', 'onMessage', 'request', 'selectDirectory', 'selectFiles', 'setTheme'],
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
  } finally {
    await app.close();
  }
});

test('work and code conversations, attachments, plan mode, search and history', async () => {
  const userData = tempDir('conversations');
  const before = runtimePids();
  let { app, page } = await launch(userData);

  // Work: a conversation without a project streams in and lands in Recents.
  await send(page, 'Plan the **launch** checklist');
  const conversation = page.getByTestId('conversation');
  await expect(conversation.getByTestId('user-message')).toHaveText('Plan the **launch** checklist');
  await expect(conversation.getByTestId('assistant-message')).toContainText('You said: Plan the launch checklist');
  await expect(page.getByTestId('conversation-item')).toHaveText(['Plan the **launch** checklist']);
  await expect(page.getByTestId('header-title')).toHaveText('Plan the **launch** checklist');
  await screenshot(page, '02-work-conversation');

  // Code: adding a project opens it as a tab on its home screen.
  const repo = tempDir('repo-alpha');
  writeFileSync(path.join(repo, 'notes.md'), 'Remember the release window.\n');
  await page.getByTestId('mode-code').click();
  await expect(page.getByTestId('home')).toContainText('Code conversations are tied to a project');
  await addProject(app, page, repo, 'Alpha', '03-add-project-dialog');
  const alpha = page.getByRole('tabpanel', { name: 'Alpha' });
  await expect(alpha.getByTestId('greeting')).toHaveText(GREETING);
  await expect(alpha.getByTestId('project-picker')).toContainText('Alpha');
  await screenshot(page, '04-code-home');

  // Attach a project file and ask in Plan mode: the runtime reads the file into the prompt.
  await mockNativeDialogs(app, path.join(repo, 'notes.md'));
  await alpha.getByTestId('composer-add').click();
  await page.getByTestId('attach-files').click();
  await expect(alpha.getByTestId('attachment-chip')).toHaveText('notes.md');
  await alpha.getByTestId('mode-menu').click();
  await page.getByTestId('execution-plan').click();
  await expect(alpha.getByTestId('mode-menu')).toContainText('Plan');
  await send(page, 'Review this file');
  await expect(alpha.getByTestId('user-message')).toHaveText('Review this file');
  await expect(alpha.getByLabel('Message details')).toContainText('Plan');
  await expect(alpha.getByLabel('Message details')).toContainText('notes.md');
  await expect(alpha.getByTestId('assistant-message')).toContainText('[plan] You said: Review this file');
  await expect(alpha.getByTestId('assistant-message')).toContainText('Remember the release window.');
  await screenshot(page, '05-code-conversation');

  // Stop a slow reply: the partial answer is kept and marked as stopped.
  await alpha.getByTestId('mode-menu').click();
  await page.getByTestId('execution-ask').click();
  await send(page, '[slow] walk me through every module one by one please');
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

  // Pin a project from the sidebar.
  await page.getByRole('button', { name: 'Pin Alpha' }).first().click();
  await expect(page.getByRole('button', { name: 'Unpin Alpha' }).first()).toBeVisible();

  // Library lists both modes; Back returns to the conversation.
  await page.getByTestId('nav-library').click();
  const library = page.getByTestId('page-library');
  await expect(library.getByRole('button', { name: /Plan the \*\*launch\*\* checklist/ })).toBeVisible();
  await library.getByRole('button', { name: 'Work', exact: true }).click();
  await expect(library.getByRole('listitem')).toHaveCount(1);
  await library.getByRole('button', { name: 'All', exact: true }).click();
  await screenshot(page, '06-library');
  await page.getByTestId('nav-back').click();
  await expect(alpha.getByTestId('assistant-message')).toHaveCount(2);

  // Search (Ctrl+K) opens the Work conversation.
  await page.keyboard.press('Control+k');
  const search = page.getByTestId('search-dialog');
  await expect(search).toBeVisible();
  await search.getByTestId('search-input').fill('launch');
  await screenshot(page, '07-search');
  await page.keyboard.press('Enter');
  await expect(search).toBeHidden();
  await expect(page.getByTestId('mode-work')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('conversation').getByTestId('user-message')).toHaveText('Plan the **launch** checklist');

  // Agents and Integrations show the real provider state.
  await page.getByTestId('nav-agents').click();
  await expect(page.getByTestId('agent-copilot-chat')).toContainText('Connected');
  await page.getByTestId('nav-integrations').click();
  await expect(page.getByTestId('integration-copilot')).toContainText('Signed in as fake-user');
  await screenshot(page, '08-integrations');

  // Theme: light mode, then the diagnostics panel.
  await page.getByTestId('mode-code').click();
  await page.getByRole('button', { name: 'Use light theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await screenshot(page, '09-code-conversation-light');
  await page.getByRole('button', { name: 'Project panel' }).click();
  await expect(page.getByTestId('project-panel')).toBeVisible();
  await screenshot(page, '10-project-panel-light');
  await page.getByRole('button', { name: 'Project panel' }).click();
  await page.waitForTimeout(600); // let debounced settings writes land
  await app.close();
  await expect.poll(() => [...runtimePids()].filter((pid) => !before.has(pid)).length, { timeout: 10_000 }).toBe(0);

  // Restart: mode, tabs, pins, theme and conversations are restored.
  ({ app, page } = await launch(userData));
  try {
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect(page.getByTestId('mode-code')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('tab', { name: 'Alpha', selected: true })).toBeVisible();
    await expect(page.getByRole('tab', { name: 'Beta' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Unpin Alpha' }).first()).toBeVisible();
    await page.getByTestId('conversation-item').first().click();
    await expect(page.getByRole('tabpanel', { name: 'Alpha' }).getByTestId('user-message')).toHaveCount(2);
  } finally {
    await app.close();
  }
});

test('a coding task: the agent reads, proposes edits, the user reviews, edits and runs commands', async () => {
  const { app, page } = await launch(tempDir('coding'));
  try {
    const repo = tempDir('repo-task');
    writeFileSync(path.join(repo, 'greet.js'), "export const greet = () => 'helo';\n");
    writeFileSync(path.join(repo, 'AGENTS.md'), '# Rules\n');
    const git = (...args: string[]) => execFileSync('git', ['-C', repo, ...args], { stdio: 'ignore' });
    git('init', '-b', 'main');
    git('add', '.');
    git('-c', 'user.name=Test', '-c', 'user.email=test@example.com', 'commit', '-m', 'start');
    await addProject(app, page, repo, 'Greeter');
    const workspace = page.getByRole('tabpanel', { name: 'Greeter' });

    // The agent reads freely, then proposes an edit that waits for review.
    await send(
      page,
      'Fix the typo [tool project_read_file {"path":"greet.js"}] [tool project_edit_file {"path":"greet.js","old_text":"helo","new_text":"hello"}]',
    );
    const card = workspace.getByTestId('approval-card');
    await expect(card).toBeVisible({ timeout: 15_000 });
    await expect(card.getByTestId('diff-view')).toContainText("+export const greet = () => 'hello';");
    expect(readFileSync(path.join(repo, 'greet.js'), 'utf8')).toContain('helo');
    await screenshot(page, '13-review-change');

    // It is also listed on the Tasks page; approve it from there.
    await page.getByTestId('nav-tasks').click();
    await expect(page.getByTestId('page-tasks').getByTestId('approval-card')).toHaveCount(1);
    await page.getByTestId('approve-change').click();
    await expect(page.getByTestId('page-tasks').getByTestId('approval-card')).toHaveCount(0);
    await page.getByTestId('nav-back').click();
    await expect(workspace.getByTestId('assistant-message')).toContainText('was updated', { timeout: 15_000 });
    expect(readFileSync(path.join(repo, 'greet.js'), 'utf8')).toContain("'hello'");
    await expect(workspace.getByTestId('tool-activity')).toHaveCount(2);

    // Review the change in Git.
    await page.getByRole('button', { name: 'Project panel' }).click();
    const panel = page.getByTestId('project-panel');
    await panel.getByTestId('panel-tab-changes').click();
    await panel.getByTestId('git-change').filter({ hasText: 'greet.js' }).click();
    await expect(panel.getByTestId('diff-view')).toContainText("+export const greet = () => 'hello';");
    await screenshot(page, '14-git-changes');

    // Open the file in the editor, change it and save with Ctrl+S.
    await panel.getByTestId('panel-tab-files').click();
    await panel.getByTestId('file-node').filter({ hasText: 'greet.js' }).click();
    const editor = page.getByTestId('editor');
    await expect(editor.locator('.cm-content')).toContainText('hello');
    // CodeMirror's own styles must survive the strict CSP (they live in a shadow root).
    await expect(editor.locator('.cm-editor')).toHaveCSS('display', 'flex');
    await editor.locator('.cm-content').click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type('// reviewed');
    await page.keyboard.press('Control+s');
    await expect(editor.getByRole('status')).toHaveText('Saved');
    expect(readFileSync(path.join(repo, 'greet.js'), 'utf8')).toContain('// reviewed');
    await screenshot(page, '15-editor');

    // Unsaved text survives closing the editor and is not written by itself.
    await page.keyboard.type(' draft');
    await editor.getByRole('button', { name: 'Close editor' }).click();
    await panel.getByTestId('file-node').filter({ hasText: 'greet.js' }).click();
    await expect(editor.locator('.cm-content')).toContainText('// reviewed draft');
    await expect(editor.getByRole('status')).toHaveText('Unsaved changes restored');
    expect(readFileSync(path.join(repo, 'greet.js'), 'utf8')).not.toContain('draft');
    await editor.getByRole('button', { name: 'Close editor' }).click();

    // Run a command in the project's terminal.
    await panel.getByTestId('panel-tab-terminal').click();
    await panel.getByTestId('terminal-input').fill('Get-Content greet.js');
    await panel.getByTestId('terminal-input').press('Enter');
    await expect(panel.getByTestId('terminal-output')).toContainText('// reviewed', { timeout: 30_000 });
    await expect(panel.getByTestId('terminal-output')).toContainText('Exit 0', { timeout: 30_000 });
    await screenshot(page, '16-terminal');

    // Project instructions are saved; repository instruction files are listed.
    await panel.getByTestId('panel-tab-project').click();
    await panel.getByTestId('project-instructions').fill('Use plain JavaScript.');
    await panel.getByRole('button', { name: 'Save instructions' }).click();
    await expect(panel.getByRole('status')).toHaveText('Saved');
    await expect(panel.getByRole('button', { name: 'AGENTS.md' })).toBeVisible();
    await screenshot(page, '17-project-instructions');
  } finally {
    await app.close();
  }
});

test('a plan runs several agents; the dashboard and the task board follow them', async () => {
  const { app, page } = await launch(tempDir('agents'));
  try {
    const repo = tempDir('repo-agents');
    writeFileSync(path.join(repo, 'readme.md'), 'Shop\n');
    await addProject(app, page, repo, 'Shop');
    const plan = {
      goal: 'Ship the checkout page',
      tasks: [
        { key: 'api', title: 'Checkout API', agent: 'backend-engineer', description: '[steady] [tool project_list_files {}] Build the endpoint that creates an order.' },
        { key: 'ui', title: 'Checkout form', agent: 'frontend-engineer', description: '[steady] [tool project_list_files {}] Build the form with address and payment.' },
        {
          key: 'review',
          title: 'Review the checkout',
          agent: 'code-reviewer',
          description: 'Review both parts.',
          depends_on: ['api', 'ui'],
          acceptance_criteria: ['Every finding names a file'],
        },
      ],
    };
    await send(page, `Build the checkout [tool project_plan_tasks ${JSON.stringify(plan)}] [tool project_wait_for_tasks {}]`);

    // The plan is reviewed before anything starts.
    const card = page.getByTestId('approval-card');
    await expect(card).toContainText('Start 3 tasks');
    await expect(card).toContainText('Ship the checkout page');
    await expect(card).toContainText('Review the checkout — Code Reviewer (after 1, 2)');
    await screenshot(page, '18-review-plan');
    await card.getByTestId('approve-change').click();

    // Dashboard: the supervisor and two agents at work, as a tree.
    await page.getByTestId('nav-agents').click();
    const live = page.getByTestId('executions-live').getByTestId('execution-row');
    await expect(live).toHaveCount(3, { timeout: 15_000 });
    await expect(page.getByTestId('agents-summary')).toContainText('3 working');
    await screenshot(page, '19-agents-working');

    // Board: the dependent task waits, then everything finishes.
    await page.getByTestId('nav-tasks').click();
    await expect(page.getByTestId('column-working').getByTestId('task-card')).toHaveCount(2);
    await expect(page.getByTestId('column-todo')).toContainText('After Checkout API, Checkout form');
    await screenshot(page, '20-task-board');
    await expect(page.getByTestId('column-finished').getByTestId('task-card')).toHaveCount(3, { timeout: 60_000 });

    // Details and the agent's own conversation.
    await page.getByTestId('task-card').filter({ hasText: 'Review the checkout' }).getByRole('button').first().click();
    const details = page.getByTestId('task-dialog');
    await expect(details).toContainText('Every finding names a file');
    await expect(details).toContainText('Checkout API (Done)');
    await screenshot(page, '21-task-details');
    await details.getByTestId('open-agent-conversation').click();
    await expect(page.getByTestId('task-banner')).toContainText('Code Reviewer');
    await expect(page.getByTestId('conversation-item')).toHaveCount(1); // agents' conversations are not chats

    // A task created by hand, saved first and started later.
    await page.getByTestId('nav-tasks').click();
    await page.getByTestId('new-task').click();
    const form = page.getByTestId('new-task-dialog');
    await form.getByLabel('Title').fill('Document the shop');
    await form.getByLabel('Agent').selectOption({ label: 'Documentation Agent' });
    await form.getByLabel('Assignment').fill('Describe the shop in one sentence.');
    await screenshot(page, '22-new-task');
    await form.getByRole('button', { name: 'Save for later' }).click();
    const saved = page.getByTestId('column-todo').getByTestId('task-card');
    await expect(saved).toContainText('Documentation Agent');
    await saved.getByRole('button', { name: 'Start' }).click();
    await expect(page.getByTestId('column-finished').getByTestId('task-card')).toHaveCount(4, { timeout: 30_000 });
  } finally {
    await app.close();
  }
});

test('the app explains what is missing when the Copilot CLI is not installed', async () => {
  const { app, page } = await launch(tempDir('no-cli'), {
    COPILOPS_COPILOT_CLI: path.join(os.tmpdir(), 'not-installed', 'copilot.exe'),
  });
  try {
    const notice = page.getByTestId('copilot-notice');
    await expect(notice).toContainText('GitHub Copilot CLI was not found');
    await expect(notice.getByRole('button', { name: 'Check again' })).toBeVisible();
    await expect(page.getByTestId('account')).toContainText('Copilot CLI not found');
    await expect(page.getByRole('button', { name: 'Send message' })).toHaveAttribute('aria-disabled', 'true');
    await screenshot(page, '11-copilot-cli-missing');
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
    await screenshot(page, '12-runtime-reconnecting');
    await expect(page.getByTestId('account')).toHaveAttribute('data-runtime-state', 'connected', { timeout: 20_000 });
    await expect(page.getByTestId('project-item').filter({ hasText: 'Survivor' })).toBeVisible();
  } finally {
    await app.close();
  }
});
