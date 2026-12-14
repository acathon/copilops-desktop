// URL helpers shared by the security checks. Pure (no Electron), so they are unit-testable.

/**
 * Origin of a URL. Node's WHATWG URL reports "null" as the origin of non-special
 * schemes such as `app:`, so derive scheme://host for those (this matches what
 * Chromium reports for a scheme registered as standard).
 */
export function originOf(url: string): string | undefined {
  try {
    const parsed = new URL(url);
    if (parsed.origin !== 'null') return parsed.origin;
    return parsed.host ? `${parsed.protocol}//${parsed.host}` : undefined;
  } catch {
    return undefined;
  }
}

/** Scheme and host only: enough to diagnose a block without logging full URLs. */
export function describeUrl(url: string): string {
  try {
    const parsed = new URL(url);
    return `${parsed.protocol}//${parsed.host}`;
  } catch {
    return 'invalid URL';
  }
}
