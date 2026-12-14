import path from 'node:path';
import { parseRendererRequest } from '@copilops/protocol';
import { describe, expect, test } from 'vitest';
import { mimeTypeFor, resolveAssetPath } from '../../src/main/asset-path';
import { contentSecurityPolicy } from '../../src/main/csp';
import { LineSplitter } from '../../src/main/line-splitter';
import { sanitizedEnv } from '../../src/main/runtime-supervisor';
import { describeUrl, originOf } from '../../src/main/url-origin';

const root = path.resolve('C:\\app\\renderer');

describe('resolveAssetPath', () => {
  test('maps the root and nested assets inside the renderer directory', () => {
    expect(resolveAssetPath(root, '/')).toBe(path.join(root, 'index.html'));
    expect(resolveAssetPath(root, '/assets/index.js')).toBe(path.join(root, 'assets', 'index.js'));
  });

  test.each([
    '/../secret.txt',
    '/assets/../../secret.txt',
    '/%2e%2e/secret.txt',
    '/%2e%2e%5csecret.txt',
    '/..%5c..%5cWindows%5cwin.ini',
    '/C:/Windows/win.ini',
    '/index.html:stream',
    '/index.html%00.png',
    '//server/share/file',
    '/%E0%A4%A',
  ])('rejects %s', (pathname) => {
    expect(resolveAssetPath(root, pathname)).toBeNull();
  });

  test('serves known content types and defaults to octet-stream', () => {
    expect(mimeTypeFor('a/index.html')).toMatch(/^text\/html/);
    expect(mimeTypeFor('a/app.JS')).toMatch(/^text\/javascript/);
    expect(mimeTypeFor('a/font.woff2')).toBe('font/woff2');
    expect(mimeTypeFor('a/file.exe')).toBe('application/octet-stream');
  });
});

describe('contentSecurityPolicy', () => {
  test('production policy is strict', () => {
    const csp = contentSecurityPolicy(false);
    expect(csp).toContain("default-src 'none'");
    expect(csp).toContain("script-src 'self'");
    expect(csp).toContain("connect-src 'none'");
    expect(csp).not.toContain('unsafe');
    expect(csp).not.toContain('ws:');
  });

  test('development relaxes only what HMR needs', () => {
    const csp = contentSecurityPolicy(true);
    expect(csp).toContain("script-src 'self' 'unsafe-inline'");
    expect(csp).toContain('ws://localhost:*');
    expect(csp).not.toContain('unsafe-eval');
    expect(csp).toContain("object-src 'none'");
  });
});

describe('LineSplitter', () => {
  test('reassembles lines across chunks and strips CR', () => {
    const splitter = new LineSplitter(64);
    expect(splitter.push(Buffer.from('{"a":'))).toEqual([]);
    expect(splitter.push(Buffer.from('1}\r\n{"b":2}\n{"c"'))).toEqual(['{"a":1}', '{"b":2}']);
    expect(splitter.push(Buffer.from(':3}\n'))).toEqual(['{"c":3}']);
  });

  test('throws on an oversized line', () => {
    const splitter = new LineSplitter(8);
    expect(() => splitter.push(Buffer.from('0123456789\n'))).toThrow(/exceeds/);
  });
});

describe('originOf', () => {
  test('derives origins for the custom app scheme', () => {
    expect(originOf('app://copilops/index.html')).toBe('app://copilops');
    expect(originOf('http://127.0.0.1:5173/src/main.tsx')).toBe('http://127.0.0.1:5173');
    expect(originOf('file:///C:/Windows/win.ini')).toBeUndefined();
    expect(originOf('not a url')).toBeUndefined();
    expect(describeUrl('https://example.com/path?q=secret')).toBe('https://example.com');
  });
});

describe('parseRendererRequest', () => {
  test('accepts allowlisted commands', () => {
    const r = parseRendererRequest({ command: 'project.list', payload: {} });
    expect(r).toEqual({ ok: true, value: { command: 'project.list', payload: {} } });
    const keyed = parseRendererRequest({ command: 'project.create', payload: { name: 'x' }, idempotencyKey: 'k' });
    expect(keyed.ok && keyed.value.idempotencyKey).toBe('k');
  });

  test.each([
    [null, 'request must be an object'],
    [[], 'request must be an object'],
    [{ command: 'app.shutdown', payload: {} }, 'command is not allowed'],
    [{ command: 'app.handshake', payload: {} }, 'command is not allowed'],
    [{ command: 'project.list', payload: [] }, 'payload must be an object'],
    [{ command: 'project.list', payload: {}, extra: 1 }, "unexpected field 'extra'"],
    [{ command: 'project.list', payload: {}, idempotencyKey: '' }, 'idempotencyKey'],
    [{ command: 'project.list', payload: {}, idempotencyKey: 'x'.repeat(129) }, 'idempotencyKey'],
  ])('rejects %j', (input, reason) => {
    const r = parseRendererRequest(input);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.reason).toContain(reason);
  });
});

describe('sanitizedEnv', () => {
  test('keeps system variables and drops secrets and Node/Electron options', () => {
    const env = sanitizedEnv({
      PATH: 'C:\\Windows',
      SystemRoot: 'C:\\Windows',
      TEMP: 'C:\\Temp',
      NODE_OPTIONS: '--require evil.js',
      ELECTRON_RUN_AS_NODE: '1',
      GH_TOKEN: 'secret',
      GITHUB_TOKEN: 'secret',
      AWS_SECRET_ACCESS_KEY: 'secret',
    });
    expect(env).toEqual({ PATH: 'C:\\Windows', SystemRoot: 'C:\\Windows', TEMP: 'C:\\Temp' });
  });
});
