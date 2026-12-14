#!/usr/bin/env node
// Development loop: builds the runtime and the main/preload bundles, starts the
// Vite dev server for the renderer (hot reload) and launches Electron against it.
// Closing the app stops everything. `--exit-after <seconds>` quits automatically
// (used to smoke-test this script).
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import path from 'node:path';
import { cargoTargetDir, repoRoot, runtimeBinaryPath } from './paths.mjs';

const DEV_URL = 'http://127.0.0.1:5173/';
const desktopDir = path.join(repoRoot, 'apps', 'desktop');
const isWindows = process.platform === 'win32';
const exitAfterIndex = process.argv.indexOf('--exit-after');
const exitAfterSeconds = exitAfterIndex > -1 ? Number(process.argv[exitAfterIndex + 1]) : undefined;

function run(command, args, cwd, env = process.env) {
  const result = spawnSync(command, args, { cwd, stdio: 'inherit', env, shell: isWindows });
  if (result.status !== 0) process.exit(result.status ?? 1);
}

const children = [];
function stopAll(code = 0) {
  for (const child of children) {
    if (child.exitCode !== null || !child.pid) continue;
    try {
      if (isWindows) execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
      else child.kill();
    } catch {}
  }
  process.exit(code);
}
process.on('SIGINT', () => stopAll(130));
process.on('SIGTERM', () => stopAll(143));

console.log('Building runtime…');
run('cargo', ['build', '-p', 'copilops-runtime'], repoRoot, { ...process.env, CARGO_TARGET_DIR: cargoTargetDir() });
console.log('Building main and preload…');
run('pnpm', ['run', 'build:main'], desktopDir);
run('pnpm', ['run', 'build:preload'], desktopDir);

console.log('Starting renderer dev server…');
const vite = spawn('pnpm', ['run', 'dev:renderer'], { cwd: desktopDir, stdio: 'inherit', shell: isWindows });
children.push(vite);

async function waitForServer(url, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(url);
      if (response.ok) return true;
    } catch {}
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  return false;
}
if (!(await waitForServer(DEV_URL, 30_000))) {
  console.error('Vite dev server did not start on', DEV_URL);
  stopAll(1);
}

const electronBinary = path.join(repoRoot, 'node_modules', 'electron', 'dist', isWindows ? 'electron.exe' : 'electron');
const electron = spawn(electronBinary, ['.'], {
  cwd: desktopDir,
  stdio: 'inherit',
  env: { ...process.env, COPILOPS_DEV_SERVER_URL: DEV_URL, COPILOPS_RUNTIME_PATH: runtimeBinaryPath('debug') },
});
children.push(electron);
electron.on('exit', (code) => stopAll(code ?? 0));

if (exitAfterSeconds) {
  setTimeout(() => {
    console.log(`--exit-after ${exitAfterSeconds}s reached; stopping.`);
    stopAll(0);
  }, exitAfterSeconds * 1000);
}
