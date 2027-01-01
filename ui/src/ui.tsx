import back from '@material-symbols/svg-400/outlined/arrow_back.svg?raw';
import down from '@material-symbols/svg-400/outlined/keyboard_arrow_down.svg?raw';
import add from '@material-symbols/svg-400/outlined/add.svg?raw';
import box from '@material-symbols/svg-400/outlined/deployed_code.svg?raw';
import check from '@material-symbols/svg-400/outlined/check_circle.svg?raw';
import close from '@material-symbols/svg-400/outlined/close.svg?raw';
import deleteI from '@material-symbols/svg-400/outlined/delete.svg?raw';
import download from '@material-symbols/svg-400/outlined/download.svg?raw';
import folder from '@material-symbols/svg-400/outlined/folder_open.svg?raw';
import history from '@material-symbols/svg-400/outlined/history.svg?raw';
import layers from '@material-symbols/svg-400/outlined/layers.svg?raw';
import library from '@material-symbols/svg-400/outlined/playlist_add.svg?raw';
import radar from '@material-symbols/svg-400/outlined/radar.svg?raw';
import search from '@material-symbols/svg-400/outlined/search.svg?raw';
import settings from '@material-symbols/svg-400/outlined/settings.svg?raw';
import sync from '@material-symbols/svg-400/outlined/sync.svg?raw';
import upload from '@material-symbols/svg-400/outlined/upload.svg?raw';
import warning from '@material-symbols/svg-400/outlined/warning.svg?raw';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useRef, useState, type MouseEvent, type ReactNode } from 'react';

const ICONS = { add, back, down, box, download, check, close, delete: deleteI, folder, history, layers, library, radar, search, settings, sync, upload, warning };
export type IconName = keyof typeof ICONS;
export const Icon = ({ n, className = 'text-title-md' }: { n: IconName; className?: string }) => (
  <span aria-hidden className={`inline-block shrink-0 w-[1.15em] h-[1.15em] [&>svg]:w-full [&>svg]:h-full [&>svg]:fill-current ${className}`} dangerouslySetInnerHTML={{ __html: ICONS[n] }} />
);

export const Ticks = () => (
  <>{['top-2 left-2 border-t border-l', 'top-2 right-2 border-t border-r', 'bottom-2 left-2 border-b border-l', 'bottom-2 right-2 border-b border-r'].map((c) => (
    <span key={c} aria-hidden className={`pointer-events-none absolute w-2.5 h-2.5 border-primary/60 ${c}`} />
  ))}</>
);

export const Logo = () => (
  <span className="inline-flex items-center justify-center w-8 h-8 rounded-full bg-primary-container border border-primary/50 text-primary">
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" aria-hidden><path d="M12 2L20 7V17L12 22L4 17V7L12 2Z" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" /><path d="M12 7L16 9.5V14.5L12 17L8 14.5V9.5L12 7Z" fill="currentColor" fillOpacity=".35" /></svg>
  </span>
);

/** Розділ пишемо над назвою, а на вкладених сторінках там кнопка «Назад». */
export const Head = ({ over, note, title, text, back }: { over?: string; note?: string; title: string; text: string; back?: { to: string; go: () => void } }) => (
  <div className="flex flex-col justify-center gap-gutter-xs min-w-0">
    {back ? <button className="btn-2 self-start mb-gutter-xs" title="Назад (Esc або бічна кнопка миші)" onClick={back.go}><Icon n="back" />{back.to}</button> : <div className="flex items-center gap-gutter-sm"><span className="font-mono text-mono-sm text-primary">{over}</span><span className="text-outline">/</span><span className="mono">{note}</span></div>}
    <h1 className={`font-display break-words ${title.length > 42 ? 'text-headline-lg' : 'text-display-lg text-balance'}`}>{title}</h1>
    <p className="text-on-surface-variant max-w-prose text-pretty">{text}</p>
  </div>
);

export function Modal({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => { ref.current?.showModal(); }, []);
  return (
    <dialog ref={ref} onClose={onClose} onCancel={onClose} aria-label={title} className="m-auto w-full max-w-2xl rounded-lg bg-surface-container border border-primary/50 glow p-0 text-on-surface backdrop:bg-surface-dim/80">
      <div className="flex flex-col gap-gutter-md p-gutter-lg max-h-[84vh]">
        <header className="flex items-center justify-between"><h2 className="font-headline text-headline-md">{title}</h2>
          <button aria-label="Закрити" className="btn-2 !px-2" onClick={onClose}><Icon n="close" /></button></header>
        {children}
      </div>
    </dialog>
  );
}

export type Back = { to: string; go: () => void };
/** Картка-перемикач з прапорцем. */
export const Tick = ({ on, set, label, disabled }: { on: boolean; set: (v: boolean) => void; label: string; disabled?: boolean }) => (
  <input type="checkbox" className="check shrink-0" aria-label={label} checked={on} disabled={disabled} onChange={(e) => set(e.target.checked)} />
);

/** Натиснути можна будь-де на картці, крім її кнопок. З клавіатури картку відкриває кнопка «Відкрити». */
export const wholeCard = (go: () => void) => ({ onClick: (e: MouseEvent<HTMLElement>) => { if (!(e.target as HTMLElement).closest('button, select, input, a, label') && !getSelection()?.toString()) go(); } });

/** Вимикач із підписом стану. */
export const Switch = ({ on, set, label, disabled, children }: { on: boolean; set: (v: boolean) => void; label: string; disabled?: boolean; children?: ReactNode }) => (
  <button role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => set(!on)} className="flex items-center gap-gutter-sm text-left rounded-md focus-visible:outline focus-visible:outline-2 focus-visible:outline-primary disabled:opacity-50">
    <span aria-hidden className={`relative shrink-0 w-11 h-6 rounded-full border transition-colors ${on ? 'bg-primary border-primary' : 'bg-surface-container-lowest border-outline'}`}><span className={`absolute top-[3px] w-4 h-4 rounded-full transition-[left] ${on ? 'left-[23px] bg-surface-dim' : 'left-[3px] bg-outline'}`} /></span>
    {children}
  </button>
);

/** true, коли вікно розгорнуте на весь екран: тоді кути прямі. */
export function useMaximized() {
  const [max, setMax] = useState(false);
  useEffect(() => {
    const w = getCurrentWindow();
    const read = () => { w.isMaximized().then(setMax).catch(() => {}); };
    read();
    const off = w.onResized(read);
    return () => { void off.then((f) => f()); };
  }, []);
  return max;
}

export function WindowButtons({ max }: { max: boolean }) {
  const w = getCurrentWindow();
  const b = (label: string, go: () => Promise<void>, path: string, hover: string) => (
    <button key={label} aria-label={label} title={label} onClick={() => void go()} className={`btn w-8 h-8 !rounded-full text-on-surface-variant ${hover}`}>
      <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden><path d={path} /></svg>
    </button>
  );
  const soft = 'hover:bg-surface-container-highest hover:text-on-surface';
  return (
    <div className="flex items-center pl-gutter-sm border-l border-outline-variant/70">
      {b('Згорнути', () => w.minimize(), 'M2 6h8', soft)}
      {b(max ? 'Зменшити вікно' : 'На весь екран', () => w.toggleMaximize(), max ? 'M4 2h6v6M2 4h6v6H2z' : 'M2 2h8v8H2z', soft)}
      {b('Закрити програму', () => w.close(), 'M2 2l8 8M10 2l-8 8', 'hover:bg-error-container hover:text-on-error-container')}
    </div>
  );
}

/** Вікно з однією назвою. */
export function Rename({ title, name, note, onClose, done }: { title: string; name: string; note?: string; onClose: () => void; done: (name: string) => void }) {
  const [v, setV] = useState(name);
  return <Modal title={title} onClose={onClose}><form className="flex flex-col gap-gutter-md" onSubmit={(e) => { e.preventDefault(); if (v.trim()) done(v.trim()); }}><label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва<input autoFocus className="field" maxLength={60} value={v} onChange={(e) => setV(e.target.value)} /></label>{note && <p className="text-body-sm text-on-surface-variant">{note}</p>}<div className="flex justify-end gap-gutter-sm"><button type="button" className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!v.trim()}>Зберегти</button></div></form></Modal>;
}
