// Drives the real copilops-runtime binary (built by `pnpm rust:build`).
import { existsSync, mkdtempSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, expect, test } from 'vitest';
import { RuntimeSupervisor } from '../../src/main/runtime-supervisor';
import type { RuntimeState } from '../../src/shared/bridge';

const binary =
  process.env.COPILOPS_RUNTIME_PATH ??
  path.join(
    process.env.CARGO_TARGET_DIR ?? path.join(process.env.LOCALAPPDATA ?? os.tmpdir(), 'copilops-dev', 'target'),
    'debug',
    process.platform === 'win32' ? 'copilops-runtime.exe' : 'copilops-runtime',
  );

async function waitFor(predicate: () => boolean, timeoutMs = 10_000): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (!predicate()) {
    if (Date.now() > deadline) throw new Error('timed out waiting for condition');
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
}

function isAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

const tempDataDir = () => mkdtempSync(path.join(os.tmpdir(), 'copilops-supervisor-'));

describe.skipIf(!existsSync(binary))('RuntimeSupervisor with the real runtime', () => {
  test('connects, relays requests and events, restarts after a crash, and stops cleanly', async () => {
    const states: RuntimeState[] = [];
    const supervisor = new RuntimeSupervisor({ binaryPath: binary, dataDir: tempDataDir(), clientVersion: 'test' });
    supervisor.on('state', (info) => states.push(info.state));
    const events: string[] = [];
    supervisor.on('event', (event) => events.push(event.event_type));

    await supervisor.start();
    expect(supervisor.state.state).toBe('connected');

    const list = await supervisor.request('project.list', {});
    expect(list).toEqual({ ok: true, result: { projects: [] } });

    const bad = await supervisor.request('project.get', { project_id: 'nope' });
    expect(bad.ok).toBe(false);
    if (!bad.ok) {
      expect(bad.error.errorCode).toBe('validation.failed');
      expect(bad.error.fields?.[0]?.field).toBe('project_id');
    }

    const repo = tempDataDir();
    const created = await supervisor.request('project.create', { name: 'Unit', repository_path: repo });
    expect(created.ok).toBe(true);
    await waitFor(() => events.includes('project.created'));

    const firstPid = supervisor.pid;
    expect(firstPid).toBeTypeOf('number');
    process.kill(firstPid as number);
    await waitFor(() => states.includes('reconnecting'));
    await waitFor(() => supervisor.state.state === 'connected' && supervisor.pid !== firstPid, 15_000);
    const afterRestart = await supervisor.request('project.list', {});
    expect(afterRestart.ok && (afterRestart.result as { projects: unknown[] }).projects).toHaveLength(1);

    const pid = supervisor.pid as number;
    await supervisor.stop();
    expect(supervisor.state.state).toBe('stopped');
    expect(isAlive(pid)).toBe(false);
  });

  test('requests fail fast while disconnected', async () => {
    const supervisor = new RuntimeSupervisor({ binaryPath: binary, dataDir: tempDataDir(), clientVersion: 'test' });
    const outcome = await supervisor.request('project.list', {});
    expect(outcome).toMatchObject({ ok: false, error: { errorCode: 'runtime.unavailable', retryable: true } });
  });
});

test('gives up with a failed state when the runtime cannot start', async () => {
  const states: RuntimeState[] = [];
  const supervisor = new RuntimeSupervisor({
    binaryPath: path.join(os.tmpdir(), 'definitely-missing-copilops-runtime.exe'),
    dataDir: tempDataDir(),
    clientVersion: 'test',
    maxRestarts: 1,
  });
  supervisor.on('state', (info) => states.push(info.state));
  await supervisor.start();
  await waitFor(() => supervisor.state.state === 'failed', 10_000);
  expect(states).toContain('reconnecting');
  await supervisor.stop();
});
