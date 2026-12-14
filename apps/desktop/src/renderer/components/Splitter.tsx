// Window splitter (WAI-ARIA "separator" pattern): drag with a pointer, or focus
// it and use the arrow keys, Home/End, and Enter (collapse/expand when supported).
import type { KeyboardEvent, PointerEvent } from 'react';
import { useRef } from 'react';
import styles from './Splitter.module.css';

export interface SplitterProps {
  label: string;
  /** id of the panel this splitter resizes. */
  controls: string;
  value: number;
  min: number;
  max: number;
  /** `start`: the panel is before the splitter (sidebar); `end`: after it (context panel). */
  side: 'start' | 'end';
  onChange: (value: number) => void;
  onToggle?: () => void;
}

const STEP = 16;
const LARGE_STEP = 64;

export function Splitter({ label, controls, value, min, max, side, onChange, onToggle }: SplitterProps) {
  const drag = useRef<{ startX: number; startValue: number } | null>(null);
  const clamp = (v: number) => Math.min(max, Math.max(min, Math.round(v)));
  const grow = side === 'start' ? 1 : -1;

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { startX: event.clientX, startValue: value };
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    onChange(clamp(drag.current.startValue + grow * (event.clientX - drag.current.startX)));
  };
  const endDrag = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current = null;
    event.currentTarget.releasePointerCapture(event.pointerId);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? LARGE_STEP : STEP;
    switch (event.key) {
      case 'ArrowLeft':
        onChange(clamp(value - grow * step));
        break;
      case 'ArrowRight':
        onChange(clamp(value + grow * step));
        break;
      case 'Home':
        onChange(min);
        break;
      case 'End':
        onChange(max);
        break;
      case 'Enter':
        if (!onToggle) return;
        onToggle();
        break;
      default:
        return;
    }
    event.preventDefault();
  };

  return (
    // biome-ignore lint/a11y/useSemanticElements: an <hr> cannot be focusable or interactive.
    <div
      role="separator"
      tabIndex={0}
      aria-label={label}
      aria-controls={controls}
      aria-orientation="vertical"
      aria-valuenow={value}
      aria-valuemin={min}
      aria-valuemax={max}
      className={styles.splitter}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
      onKeyDown={onKeyDown}
    />
  );
}
