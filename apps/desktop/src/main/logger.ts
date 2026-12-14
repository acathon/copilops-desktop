// Minimal file logger for the main process (and runtime stderr) with size-based rotation.
import { appendFileSync, mkdirSync, renameSync, statSync } from 'node:fs';
import path from 'node:path';
import type { Logger, LogLevel } from './runtime-supervisor';

const MAX_BYTES = 5 * 1024 * 1024;

export function createFileLogger(dir: string, name: string, echo: boolean): Logger {
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, `${name}.log`);
  return (level: LogLevel, message: string) => {
    const line = `${new Date().toISOString()} ${level.toUpperCase()} ${message}\n`;
    if (echo) process.stderr.write(line);
    try {
      try {
        if (statSync(file).size > MAX_BYTES) renameSync(file, `${file}.1`);
      } catch {
        // File does not exist yet.
      }
      appendFileSync(file, line);
    } catch {
      // Logging must never take the app down.
    }
  };
}
