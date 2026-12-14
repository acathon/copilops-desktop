// Panel geometry and open-tab restoration; pure functions so they are easy to test.
import type { Project } from '@copilops/protocol';

export interface Layout {
  sidebarWidth: number;
  sidebarCollapsed: boolean;
  contextWidth: number;
  contextCollapsed: boolean;
}

export interface Bounds {
  min: number;
  max: number;
  initial: number;
}

export const SIDEBAR_BOUNDS: Bounds = { min: 200, max: 360, initial: 248 };
export const CONTEXT_BOUNDS: Bounds = { min: 260, max: 480, initial: 320 };

/** The context panel starts closed: the conversation gets the space. */
export const DEFAULT_LAYOUT: Layout = {
  sidebarWidth: SIDEBAR_BOUNDS.initial,
  sidebarCollapsed: false,
  contextWidth: CONTEXT_BOUNDS.initial,
  contextCollapsed: true,
};

export function clampToBounds(value: unknown, bounds: Bounds): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return bounds.initial;
  return Math.min(bounds.max, Math.max(bounds.min, Math.round(value)));
}

/** Accepts any stored value and returns a valid layout. */
export function normalizeLayout(value: unknown): Layout {
  const v = typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
  return {
    sidebarWidth: clampToBounds(v.sidebarWidth, SIDEBAR_BOUNDS),
    sidebarCollapsed: v.sidebarCollapsed === true,
    contextWidth: clampToBounds(v.contextWidth, CONTEXT_BOUNDS),
    contextCollapsed: v.contextCollapsed !== false,
  };
}

export interface OpenTabs {
  open: string[];
  active: string | null;
}

/** Restores persisted tabs, dropping projects that no longer exist. */
export function restoreTabs(value: unknown, projects: readonly Project[]): OpenTabs {
  const known = new Set(projects.map((p) => p.id));
  const v = typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
  const open = Array.isArray(v.open)
    ? [...new Set(v.open.filter((id): id is string => typeof id === 'string' && known.has(id)))]
    : [];
  const active = typeof v.active === 'string' && open.includes(v.active) ? v.active : (open[0] ?? null);
  return { open, active };
}
