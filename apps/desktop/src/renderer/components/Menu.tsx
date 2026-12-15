// Popover menu: a trigger button and a light-dismiss popover (Popover API)
// anchored to it with CSS anchor positioning. Arrow keys, Home and End move
// between items; Esc and clicks outside close it (the browser handles both).
import { type CSSProperties, type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from 'react';
import { CheckIcon } from './icons';
import styles from './Menu.module.css';

export interface MenuItem {
  key: string;
  label: string;
  description?: string | undefined;
  icon?: ReactNode;
  /** Defined for choices (rendered as menuitemradio). */
  checked?: boolean | undefined;
  disabled?: boolean | undefined;
  onSelect: () => void;
  testId?: string | undefined;
}

export interface MenuSection {
  label?: string | undefined;
  items: MenuItem[];
}

export interface MenuProps {
  /** Accessible name of the menu (and of the trigger when `iconOnly`). */
  label: string;
  trigger: ReactNode;
  iconOnly?: boolean;
  triggerClassName?: string | undefined;
  sections: MenuSection[];
  header?: ReactNode;
  placement?: 'below' | 'above';
  align?: 'start' | 'end';
  testId?: string | undefined;
  disabled?: boolean;
}

const ITEM_SELECTOR = '[role^="menuitem"]:not([aria-disabled="true"])';

export function Menu(props: MenuProps) {
  const safeId = useId().replace(/[^a-zA-Z0-9_-]/g, '');
  const menuId = `menu-${safeId}`;
  const anchor = { '--menu-anchor': `--anchor-${safeId}` } as CSSProperties;
  const popover = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    const el = popover.current;
    if (!el) return;
    const onToggle = (event: Event) => {
      const isOpen = (event as ToggleEvent).newState === 'open';
      setOpen(isOpen);
      if (isOpen) {
        const items = [...el.querySelectorAll<HTMLElement>(ITEM_SELECTOR)];
        (items.find((item) => item.getAttribute('aria-checked') === 'true') ?? items[0])?.focus();
      }
    };
    el.addEventListener('toggle', onToggle);
    return () => el.removeEventListener('toggle', onToggle);
  }, []);

  const close = () => {
    popover.current?.hidePopover();
    trigger.current?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const items = [...event.currentTarget.querySelectorAll<HTMLElement>(ITEM_SELECTOR)];
    if (items.length === 0) return;
    const index = items.indexOf(document.activeElement as HTMLElement);
    const focus = (i: number) => items[(i + items.length) % items.length]?.focus();
    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault();
        focus(index + 1);
        break;
      case 'ArrowUp':
        event.preventDefault();
        focus(index - 1);
        break;
      case 'Home':
        event.preventDefault();
        focus(0);
        break;
      case 'End':
        event.preventDefault();
        focus(items.length - 1);
        break;
      case 'Tab':
        popover.current?.hidePopover();
        break;
      default:
        break;
    }
  };

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className={props.triggerClassName}
        style={anchor}
        data-anchor="true"
        aria-label={props.iconOnly ? props.label : undefined}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={menuId}
        popoverTarget={menuId}
        disabled={props.disabled}
        data-testid={props.testId}
      >
        {props.trigger}
      </button>
      <div
        ref={popover}
        id={menuId}
        popover="auto"
        role="menu"
        aria-label={props.label}
        className={styles.menu}
        style={anchor}
        data-placement={props.placement ?? 'below'}
        data-align={props.align ?? 'start'}
        onKeyDown={onKeyDown}
      >
        {props.header ? <div className={styles.header}>{props.header}</div> : null}
        {props.sections.map((section, sectionIndex) => (
          // biome-ignore lint/a11y/useSemanticElements: role=group labels a set of menu items.
          <div key={section.label ?? sectionIndex} role="group" aria-label={section.label} className={styles.section}>
            {section.label ? (
              <div className={styles.sectionLabel} aria-hidden="true">
                {section.label}
              </div>
            ) : null}
            {section.items.map((item) => (
              <button
                key={item.key}
                type="button"
                role={item.checked === undefined ? 'menuitem' : 'menuitemradio'}
                aria-checked={item.checked}
                aria-disabled={item.disabled ? 'true' : undefined}
                tabIndex={-1}
                className={styles.item}
                data-testid={item.testId}
                onClick={() => {
                  if (item.disabled) return;
                  close();
                  item.onSelect();
                }}
              >
                {item.icon ? <span className={styles.icon}>{item.icon}</span> : null}
                <span className={styles.text}>
                  <span className={styles.label}>{item.label}</span>
                  {item.description ? <span className={styles.description}>{item.description}</span> : null}
                </span>
                {item.checked ? (
                  <span className={styles.check}>
                    <CheckIcon size={14} />
                  </span>
                ) : null}
              </button>
            ))}
          </div>
        ))}
      </div>
    </>
  );
}
