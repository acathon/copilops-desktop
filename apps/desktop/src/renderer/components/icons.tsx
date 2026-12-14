// One icon family: 24px grid, 1.75px round strokes. Every icon is aria-hidden:
// the control around it carries the accessible name.
import { type ReactNode, useId } from 'react';

interface IconProps {
  size?: number;
}

function Icon({ children, size = 18 }: { children: ReactNode; size?: number | undefined }) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

/** CopilOps mark: an orbit shaped like a C around a four-point spark. */
export function LogoMark({ size = 22 }: IconProps) {
  const gradient = `logo-${useId().replace(/[^a-zA-Z0-9_-]/g, '')}`;
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none">
      <defs>
        <linearGradient id={gradient} x1="4" y1="4" x2="20" y2="20" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#3b82f6" />
          <stop offset="1" stopColor="#22d3ee" />
        </linearGradient>
      </defs>
      <path d="M17.66 6.34A8 8 0 1 0 17.66 17.66" stroke={`url(#${gradient})`} strokeWidth="3.2" strokeLinecap="round" />
      <path
        d="M12 7.6c.4 2.4 1.6 3.6 4 4-2.4.4-3.6 1.6-4 4-.4-2.4-1.6-3.6-4-4 2.4-.4 3.6-1.6 4-4z"
        fill="var(--accent-text)"
      />
    </svg>
  );
}

export const PlusIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M12 5v14M5 12h14" />
  </Icon>
);

export const SearchIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m20 20-4.2-4.2" />
  </Icon>
);

export const FolderIcon = ({ size = 17 }: IconProps) => (
  <Icon size={size}>
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  </Icon>
);

export const FolderPlusIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    <path d="M12 11v5M9.5 13.5h5" />
  </Icon>
);

export const LibraryIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M5 4h3v16H5zM10.5 4h3v16h-3z" />
    <path d="m16 5.2 2.9-.8 3 14.6-2.9.8z" />
  </Icon>
);

export const AgentsIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <rect x="4" y="8" width="16" height="11" rx="3.5" />
    <path d="M12 8V5M9.5 13.5v.5M14.5 13.5v.5" />
    <circle cx="12" cy="4" r="1" />
  </Icon>
);

export const TasksIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M10 6.5h10M10 12h10M10 17.5h10" />
    <path d="m3.5 6.5 1.5 1.5 2.5-3M3.5 12l1.5 1.5 2.5-3" />
    <circle cx="5" cy="17.5" r="1" />
  </Icon>
);

export const IntegrationsIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M9 3.5V7M15 3.5V7" />
    <path d="M6.5 7h11v3.5a5.5 5.5 0 0 1-11 0z" />
    <path d="M12 16v4.5" />
  </Icon>
);

export const SkillsIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M13 3 5.5 13.5H11l-1 7.5 7.5-10.5H12z" />
  </Icon>
);

export const ChatIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="M5 5h14v10H10l-5 4z" />
  </Icon>
);

export const CodeIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="m8.5 8-4 4 4 4M15.5 8l4 4-4 4" />
  </Icon>
);

export const PlanIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="M9 6.5h11M9 12h11M9 17.5h7" />
    <path d="M4.5 6.5h.01M4.5 12h.01M4.5 17.5h.01" />
  </Icon>
);

export const SparkIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="M12 4c.6 3.7 2.3 5.4 6 6-3.7.6-5.4 2.3-6 6-.6-3.7-2.3-5.4-6-6 3.7-.6 5.4-2.3 6-6z" />
  </Icon>
);

export const SidebarIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M9 4v16" />
  </Icon>
);

export const PanelRightIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <rect x="3" y="4" width="18" height="16" rx="3" />
    <path d="M15 4v16" />
  </Icon>
);

export const ChevronLeftIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="m14.5 6-6 6 6 6" />
  </Icon>
);

export const ChevronRightIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="m9.5 6 6 6-6 6" />
  </Icon>
);

export const ChevronDownIcon = ({ size = 14 }: IconProps) => (
  <Icon size={size}>
    <path d="M6 9l6 6 6-6" />
  </Icon>
);

export const ArrowUpIcon = ({ size = 18 }: IconProps) => (
  <Icon size={size}>
    <path d="M12 19V5M6 11l6-6 6 6" />
  </Icon>
);

export const StopIcon = () => (
  <svg aria-hidden="true" width="14" height="14" viewBox="0 0 24 24">
    <rect x="5" y="5" width="14" height="14" rx="3" fill="currentColor" />
  </svg>
);

export const PaperclipIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="m20 11.5-8.2 8.2a5 5 0 0 1-7.1-7.1L13 4.3a3.4 3.4 0 0 1 4.8 4.8l-8.3 8.3a1.7 1.7 0 0 1-2.4-2.4l7.6-7.6" />
  </Icon>
);

export const FileIcon = ({ size = 14 }: IconProps) => (
  <Icon size={size}>
    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" />
    <path d="M14 3v5h5" />
  </Icon>
);

export const PinIcon = ({ size = 15 }: IconProps) => (
  <Icon size={size}>
    <path d="M9 4h6l-1 5.5 3 2.5v2H7v-2l3-2.5z" />
    <path d="M12 14v6" />
  </Icon>
);

export const CloseIcon = ({ size = 14 }: IconProps) => (
  <Icon size={size}>
    <path d="M6 6l12 12M18 6 6 18" />
  </Icon>
);

export const RefreshIcon = ({ size = 16 }: IconProps) => (
  <Icon size={size}>
    <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3" />
    <path d="M19.5 4.5v4h-4" />
  </Icon>
);

export const SettingsIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M4 7h9M17 7h3M4 17h3M11 17h9" />
    <circle cx="15" cy="7" r="2" />
    <circle cx="9" cy="17" r="2" />
  </Icon>
);

export const SunIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <circle cx="12" cy="12" r="4" />
    <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
  </Icon>
);

export const MoonIcon = ({ size }: IconProps) => (
  <Icon size={size}>
    <path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z" />
  </Icon>
);

export const CopyIcon = () => (
  <Icon size={15}>
    <rect x="8" y="8" width="12" height="12" rx="2.5" />
    <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
  </Icon>
);

export const CheckIcon = ({ size = 15 }: IconProps) => (
  <Icon size={size}>
    <path d="M5 12.5l4.5 4.5L19 7.5" />
  </Icon>
);

export const WarningIcon = () => (
  <Icon size={16}>
    <path d="M12 3 2 20h20z" />
    <path d="M12 10v4M12 17h.01" />
  </Icon>
);

export const GitHubIcon = ({ size = 18 }: IconProps) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="currentColor">
    <path d="M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.61.07-.61 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22-.25-4.56-1.11-4.56-4.95 0-1.09.39-1.99 1.03-2.69-.1-.25-.45-1.27.1-2.65 0 0 .84-.27 2.75 1.03a9.5 9.5 0 0 1 5 0c1.91-1.3 2.75-1.03 2.75-1.03.55 1.38.2 2.4.1 2.65.64.7 1.03 1.6 1.03 2.69 0 3.85-2.34 4.7-4.57 4.94.36.31.68.92.68 1.86v2.75c0 .27.18.58.69.48A10 10 0 0 0 12 2z" />
  </svg>
);
