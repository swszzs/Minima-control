import React, { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { AlertTriangle, Check, ChevronDown, Info, Loader2, Sparkles, X } from 'lucide-react';
import type { ToastItem } from '../types';

export function Panel({
  title,
  right,
  children,
  className = '',
  noPad = false,
  tone,
}: {
  title?: React.ReactNode;
  eyebrow?: React.ReactNode;
  right?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
  noPad?: boolean;
  tone?: 'lime' | 'cyan' | 'green' | 'orange' | 'red';
}) {
  return (
    <section className={`panel ${tone ? `panel--${tone}` : ''} ${className}`}>
      {(title || right) && (
        <header className="panel-head">
          <div className="panel-title-wrap">
            {title && <h3 className="panel-title">{title}</h3>}
          </div>
          {right && <div className="panel-right">{right}</div>}
        </header>
      )}
      <div className={noPad ? 'panel-body panel-body--flush' : 'panel-body'}>{children}</div>
    </section>
  );
}

export function PageHead({
  title,
  desc,
  actions,
}: {
  eyebrow?: string;
  title: string;
  desc?: React.ReactNode;
  actions?: React.ReactNode;
}) {
  return (
    <div className="page-head">
      <div>
        <h1 className="page-title">{title}</h1>
        {desc && <p className="page-desc">{desc}</p>}
      </div>
      {actions && <div className="page-actions">{actions}</div>}
    </div>
  );
}

export function RecommendButton({
  onClick,
  disabled = false,
  label = '一键推荐设置',
}: {
  onClick: () => void;
  disabled?: boolean;
  label?: string;
}) {
  return (
    <button className="btn btn--primary" onClick={onClick} disabled={disabled}>
      <Sparkles size={14} /> {label}
    </button>
  );
}

export interface SelectOption {
  value: string;
  label: string;
}

export function Select({
  value,
  options,
  onChange,
  disabled = false,
  className = '',
  placeholder = '请选择',
  title,
}: {
  value: string | number;
  options: SelectOption[];
  onChange: (value: string) => void;
  disabled?: boolean;
  className?: string;
  placeholder?: string;
  title?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [pos, setPos] = useState({ left: 0, top: 0, width: 128, maxHeight: 260, above: false });
  const btnRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const selectedIndex = options.findIndex((o) => String(o.value) === String(value));
  const current = selectedIndex >= 0 ? options[selectedIndex] : null;

  const place = () => {
    const el = btnRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const width = Math.max(r.width, 132);
    const spaceBelow = window.innerHeight - r.bottom - 12;
    const spaceAbove = r.top - 12;
    const above = spaceBelow < 190 && spaceAbove > spaceBelow;
    const maxHeight = Math.min(280, Math.max(120, above ? spaceAbove : spaceBelow));
    let left = r.left;
    if (left + width > window.innerWidth - 8) left = Math.max(8, window.innerWidth - width - 8);
    setPos({ left, top: above ? r.top - 6 : r.bottom + 6, width, maxHeight, above });
  };

  useLayoutEffect(() => {
    if (open) place();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (panelRef.current?.contains(e.target as Node) || btnRef.current?.contains(e.target as Node)) return;
      setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false);
        btnRef.current?.focus();
      } else if (e.key === 'ArrowDown') {
        e.preventDefault();
        setActive((i) => Math.min(options.length - 1, i + 1));
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setActive((i) => Math.max(0, i - 1));
      } else if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        const o = options[active];
        if (o) {
          onChange(String(o.value));
          setOpen(false);
        }
      }
    };
    const onScroll = (e: Event) => {
      if (panelRef.current?.contains(e.target as Node)) return;
      place();
    };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey);
    window.addEventListener('resize', place);
    window.addEventListener('scroll', onScroll, true);
    return () => {
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('resize', place);
      window.removeEventListener('scroll', onScroll, true);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, options, active, onChange]);

  const toggle = () => {
    if (disabled) return;
    setActive(Math.max(0, selectedIndex));
    setOpen((v) => !v);
  };

  return (
    <div className={`msel ${className}`} title={title}>
      <button
        ref={btnRef}
        type="button"
        className={`msel-trigger ${open ? 'is-open' : ''}`}
        disabled={disabled}
        onClick={toggle}
        aria-haspopup="listbox"
        aria-expanded={open}
      >
        <span className="msel-value">{current?.label ?? placeholder}</span>
        <ChevronDown size={13} className="msel-chevron" />
      </button>
      {open &&
        createPortal(
          <div
            ref={panelRef}
            className={`msel-panel ${pos.above ? 'is-above' : ''}`}
            role="listbox"
            style={{
              left: pos.left,
              top: pos.top,
              width: pos.width,
              maxHeight: pos.maxHeight,
              transform: pos.above ? 'translateY(-100%)' : undefined,
            }}
          >
            {options.map((o, i) => {
              const sel = String(o.value) === String(value);
              return (
                <button
                  key={String(o.value)}
                  type="button"
                  role="option"
                  aria-selected={sel}
                  className={`msel-option ${sel ? 'is-selected' : ''} ${i === active ? 'is-active' : ''}`}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => {
                    onChange(String(o.value));
                    setOpen(false);
                    btnRef.current?.focus();
                  }}
                >
                  <span className="msel-option-label">{o.label}</span>
                  {sel && <Check size={13} className="msel-check" />}
                </button>
              );
            })}
          </div>,
          document.body,
        )}
    </div>
  );
}

export function Toggle({
  checked,
  onChange,
  disabled = false,
  title,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  title?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={title || '切换'}
      title={title}
      disabled={disabled}
      className={`switch ${checked ? 'is-on' : ''}`}
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled) onChange(!checked);
      }}
    >
      <span className="switch-knob" />
    </button>
  );
}

export function Tag({
  tone = 'muted',
  children,
  outline = false,
}: {
  tone?: 'lime' | 'cyan' | 'green' | 'orange' | 'red' | 'muted' | 'violet';
  children: React.ReactNode;
  outline?: boolean;
}) {
  return <span className={`tag tag--${tone} ${outline ? 'tag--outline' : ''}`}>{children}</span>;
}

export function Segmented<T extends string>({
  options,
  value,
  onChange,
  size = 'md',
}: {
  options: { value: T; label: React.ReactNode; disabled?: boolean; title?: string }[];
  value: T;
  onChange: (v: T) => void;
  size?: 'sm' | 'md';
}) {
  return (
    <div className={`segmented segmented--${size}`}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          title={o.title}
          disabled={o.disabled}
          className={`segmented-item ${value === o.value ? 'is-active' : ''}`}
          onClick={() => onChange(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Spinner({ size = 16 }: { size?: number }) {
  return <Loader2 size={size} className="spin" />;
}

export function ProgressBar({ value, tone = 'lime', height = 6 }: { value: number; tone?: string; height?: number }) {
  return (
    <div className="progress" style={{ height }}>
      <div className={`progress-fill progress-fill--${tone}`} style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
    </div>
  );
}

export function EmptyState({ icon, title, desc }: { icon?: React.ReactNode; title: string; desc?: string }) {
  return (
    <div className="empty">
      {icon && <div className="empty-icon">{icon}</div>}
      <div className="empty-title">{title}</div>
      {desc && <div className="empty-desc">{desc}</div>}
    </div>
  );
}

export function Modal({
  open,
  title,
  eyebrow,
  children,
  footer,
  onClose,
  tone = 'default',
  width = 520,
}: {
  open: boolean;
  title: string;
  eyebrow?: string;
  children: React.ReactNode;
  footer?: React.ReactNode;
  onClose: () => void;
  tone?: 'default' | 'danger' | 'lime';
  width?: number;
}) {
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div className="modal-backdrop" onMouseDown={onClose}>
      <div className={`modal modal--${tone}`} style={{ maxWidth: width }} onMouseDown={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <h3>{title}</h3>
          </div>
          <button className="icon-btn" onClick={onClose} aria-label="关闭">
            <X size={18} />
          </button>
        </div>
        <div className="modal-body">{children}</div>
        {footer && <div className="modal-foot">{footer}</div>}
      </div>
    </div>
  );
}

export function Toasts({ toasts, onDismiss }: { toasts: ToastItem[]; onDismiss: (id: number) => void }) {
  return (
    <div className="toasts" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast toast--${t.type}`}>
          <div className="toast-icon">
            {t.type === 'success' ? <Check size={16} /> : t.type === 'error' || t.type === 'warn' ? <AlertTriangle size={16} /> : <Info size={16} />}
          </div>
          <div className="toast-content">
            <div className="toast-title">{t.title}</div>
            {t.message && <div className="toast-msg">{t.message}</div>}
          </div>
          <button className="toast-close" onClick={() => onDismiss(t.id)} aria-label="关闭提示">
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

export function KeyValue({ label, children, mono = false }: { label: React.ReactNode; children: React.ReactNode; mono?: boolean }) {
  return (
    <div className="kv">
      <span className="kv-label">{label}</span>
      <span className={`kv-value ${mono ? 'mono' : ''}`}>{children}</span>
    </div>
  );
}
