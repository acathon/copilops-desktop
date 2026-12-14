// Maps `app://copilops/<path>` requests onto files inside the bundled renderer
// directory. Anything that could escape the directory resolves to null (404).
import path from 'node:path';

const MIME_TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.map': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.txt': 'text/plain; charset=utf-8',
};

export function mimeTypeFor(filePath: string): string {
  return MIME_TYPES[path.extname(filePath).toLowerCase()] ?? 'application/octet-stream';
}

/**
 * Resolves a URL pathname to an absolute file path under `root`, or null when
 * the path is malformed or points outside `root`.
 */
export function resolveAssetPath(root: string, pathname: string): string | null {
  let decoded: string;
  try {
    decoded = decodeURIComponent(pathname);
  } catch {
    return null;
  }
  // NUL bytes, drive letters / alternate data streams (':'), and UNC-style paths are never assets.
  if (decoded.includes('\0') || decoded.includes(':') || decoded.startsWith('//') || decoded.startsWith('\\\\')) {
    return null;
  }
  const relative = decoded === '' || decoded === '/' ? 'index.html' : decoded.replace(/^[/\\]+/, '');
  const absoluteRoot = path.resolve(root);
  const candidate = path.resolve(absoluteRoot, relative);
  const rel = path.relative(absoluteRoot, candidate);
  if (rel === '' || rel.startsWith('..') || path.isAbsolute(rel)) return null;
  return candidate;
}
