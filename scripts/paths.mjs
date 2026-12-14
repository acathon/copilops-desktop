// Shared build paths for CopilOps Desktop development scripts.
//
// Rust build output lives OUTSIDE the repository: on the reference dev machine,
// cargo build scripts written inside the checkout were blocked from executing
// ("Access denied", os error 5) while the same builds succeed elsewhere. Keeping
// `target/` out of the repo also keeps large build artifacts away from file
// indexers and backups. Override with CARGO_TARGET_DIR.
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');

export function cargoTargetDir() {
  if (process.env.CARGO_TARGET_DIR) return path.resolve(process.env.CARGO_TARGET_DIR);
  const base = process.env.LOCALAPPDATA ?? path.join(os.homedir(), '.cache');
  return path.join(base, 'copilops-dev', 'target');
}

export function runtimeBinaryPath(profile = 'debug') {
  const exe = process.platform === 'win32' ? 'copilops-runtime.exe' : 'copilops-runtime';
  return path.join(cargoTargetDir(), profile, exe);
}
