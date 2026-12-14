// Content Security Policy for the renderer (docs/ELECTRON_SECURITY.md §4).

const PRODUCTION_DIRECTIVES = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "img-src 'self' data: blob:",
  "font-src 'self'",
  "connect-src 'none'",
  "worker-src 'self' blob:",
  "frame-src 'none'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
];

/**
 * Returns the CSP header value. Development (Vite dev server) relaxes only what
 * HMR needs: the React Refresh preamble and injected style tags, and the HMR
 * websocket on localhost. Packaged builds always use the strict policy.
 */
export function contentSecurityPolicy(dev: boolean): string {
  if (!dev) return PRODUCTION_DIRECTIVES.join('; ');
  return PRODUCTION_DIRECTIVES.map((directive) => {
    if (directive.startsWith('script-src')) return "script-src 'self' 'unsafe-inline'";
    if (directive.startsWith('style-src')) return "style-src 'self' 'unsafe-inline'";
    if (directive.startsWith('connect-src')) return "connect-src 'self' ws://localhost:* ws://127.0.0.1:*";
    return directive;
  }).join('; ');
}
