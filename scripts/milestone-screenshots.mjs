#!/usr/bin/env node
// Captures the milestone's UI screenshots into docs/screenshots/<milestone>/ by
// running the e2e suite against the built app. The folder is derived from the
// current branch (milestone/phase-1-desktop-foundation -> phase-1-desktop-foundation)
// unless given as an argument. Test project folders are created under
// C:\Users\Public so that no personal path appears in committed images.
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, rmSync } from 'node:fs';
import path from 'node:path';
import { repoRoot } from './paths.mjs';

const branch = execFileSync('git', ['rev-parse', '--abbrev-ref', 'HEAD'], { cwd: repoRoot, encoding: 'utf8' }).trim();
const slug = (process.argv[2] ?? branch.replace(/^milestone\//, '')).replace(/[^a-z0-9.-]+/gi, '-').toLowerCase();
const outDir = path.join(repoRoot, 'docs', 'screenshots', slug);
const e2eRoot = path.join(process.env.PUBLIC ?? 'C:\\Users\\Public', 'copilops-e2e');

rmSync(outDir, { recursive: true, force: true });
mkdirSync(outDir, { recursive: true });

const result = spawnSync('pnpm', ['e2e'], {
  cwd: repoRoot,
  stdio: 'inherit',
  shell: process.platform === 'win32', // pnpm is a .cmd shim on Windows; arguments are fixed
  env: { ...process.env, COPILOPS_SCREENSHOT_DIR: outDir, COPILOPS_E2E_ROOT: e2eRoot },
});
rmSync(e2eRoot, { recursive: true, force: true });
if (result.status !== 0) {
  console.error('e2e run failed; screenshots may be incomplete.');
  process.exit(result.status ?? 1);
}
console.log(`Screenshots written to ${path.relative(repoRoot, outDir)}`);
