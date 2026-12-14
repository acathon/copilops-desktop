#!/usr/bin/env node
// Runs cargo with the repository's out-of-tree target directory.
// Usage: node scripts/cargo.mjs <cargo args...>
import { spawnSync } from 'node:child_process';
import { cargoTargetDir, repoRoot } from './paths.mjs';

const result = spawnSync('cargo', process.argv.slice(2), {
  cwd: repoRoot,
  stdio: 'inherit',
  env: { ...process.env, CARGO_TARGET_DIR: cargoTargetDir() },
  shell: false,
});
if (result.error) {
  console.error(`Failed to run cargo: ${result.error.message}`);
  process.exit(1);
}
process.exit(result.status ?? 1);
