#!/usr/bin/env node
// Smoke test for the packaged app (pnpm --filter copilops-desktop package first).
// Playwright cannot attach to the packaged build because the inspect fuse is off,
// so this drives the real executable directly:
//   1. launch it and wait for "runtime connected" in the main log (cold start time),
//   2. let it idle and record the memory of every app process (idle baseline),
//   3. hard-kill the main process and verify the runtime does not outlive it.
// Uses the real per-user data folder (%APPDATA%\CopilOps Desktop), as a user would.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { repoRoot } from './paths.mjs';

const exe = path.join(repoRoot, 'apps', 'desktop', 'out', 'CopilOps Desktop-win32-x64', 'copilops-desktop.exe');
const logFile = path.join(process.env.APPDATA ?? '', 'CopilOps Desktop', 'logs', 'main.log');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function pids(image) {
  const out = execFileSync('tasklist', ['/FO', 'CSV', '/NH', '/FI', `IMAGENAME eq ${image}`], { encoding: 'utf8' });
  return new Set([...out.matchAll(/^"[^"]+","(\d+)"/gm)].map((m) => Number(m[1])));
}

function memoryMb() {
  const json = execFileSync(
    'powershell',
    [
      '-NoProfile',
      '-Command',
      'Get-Process -Name copilops-desktop,copilops-runtime -ErrorAction SilentlyContinue | Select-Object Name,WorkingSet64,PrivateMemorySize64 | ConvertTo-Json -Compress',
    ],
    { encoding: 'utf8' },
  ).trim();
  const list = json ? [].concat(JSON.parse(json)) : [];
  const sum = (name, field) =>
    Math.round(list.filter((p) => !name || p.Name === name).reduce((acc, p) => acc + p[field], 0) / 1024 / 1024);
  return {
    processes: list.length,
    workingSetMb: { total: sum(null, 'WorkingSet64'), shell: sum('copilops-desktop', 'WorkingSet64'), runtime: sum('copilops-runtime', 'WorkingSet64') },
    privateMb: { total: sum(null, 'PrivateMemorySize64'), runtime: sum('copilops-runtime', 'PrivateMemorySize64') },
  };
}

if (!existsSync(exe)) {
  console.error(`Packaged app not found: ${exe}`);
  process.exit(1);
}
if (pids('copilops-desktop.exe').size > 0) {
  console.error('CopilOps Desktop is already running; close it first.');
  process.exit(1);
}

const logOffset = existsSync(logFile) ? statSync(logFile).size : 0;
const runtimesBefore = pids('copilops-runtime.exe');
const started = Date.now();
const child = spawn(exe, [], { detached: true, stdio: 'ignore' });
child.unref();

let coldStartMs = null;
for (let waited = 0; waited < 30_000; waited += 100) {
  if (existsSync(logFile) && readFileSync(logFile, 'utf8').slice(logOffset).includes('runtime connected')) {
    coldStartMs = Date.now() - started;
    break;
  }
  await sleep(100);
}
const result = { coldStartMs, idle: null, runtimeExitedWithApp: false, ok: false };
if (coldStartMs === null) {
  console.error('Runtime did not connect within 30 s; see', logFile);
} else {
  await sleep(5_000);
  result.idle = memoryMb();
}

// Hard kill of the main process only (no /T): the runtime must exit on its own (stdin EOF).
try {
  execFileSync('taskkill', ['/PID', String(child.pid), '/F'], { stdio: 'ignore' });
} catch {}
for (let waited = 0; waited < 10_000; waited += 200) {
  const leftover = [...pids('copilops-runtime.exe')].filter((pid) => !runtimesBefore.has(pid));
  if (leftover.length === 0 && pids('copilops-desktop.exe').size === 0) {
    result.runtimeExitedWithApp = true;
    break;
  }
  await sleep(200);
}
result.ok = coldStartMs !== null && result.runtimeExitedWithApp;
console.log(JSON.stringify(result, null, 2));
process.exit(result.ok ? 0 : 1);
