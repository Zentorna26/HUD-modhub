import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type Lamp } from './api';
import type { Found } from './Preview';
import { Icon } from './ui';

const MAX = 60;
/** Готові режими множать силу, яку задав автор. */
const MODES: [string, number][] = [['Вимкнено', 0], ['Слабко', 0.35], ['Як в автора', 1], ['Яскраво', 2]];
const scaled = (l: Lamp, k: number) => (k === 1 ? l.author : Math.round(Math.min(l.author * k, Math.max(MAX, l.author)) * 10) / 10);

/** Стан світіння скіна: значення повзунків живуть тут, а в гру йдуть лише після «Застосувати». */
export function useGlow(kind: 'mod' | 'project', id: string, on: boolean, rev: number | string) {
  const [lamps, setLamps] = useState<Lamp[]>([]);
  const [values, setValues] = useState<Record<string, number>>({});
  const [hot, setHot] = useState<string | null>(null);
  const [found, setFound] = useState<Found | null>(null);
  const was = useRef<Record<string, number>>({});
  const load = useCallback(async () => {
    const l = on ? await api.glow(kind, id).catch(() => []) : [];
    setLamps(l);
    // Повзунки, яких ще не застосовано, не скидаємо через оновлення сторінки.
    const old = was.current;
    was.current = Object.fromEntries(l.map((x) => [x.key, x.now]));
    setValues((v) => Object.fromEntries(l.map((x) => [x.key, old[x.key] === x.now && x.key in v ? v[x.key] : x.now])));
  }, [kind, id, on]);
  useEffect(() => { void load(); }, [load, rev]);
  return { kind, id, lamps, values, setValues, hot, setHot, found, setFound, load };
}

export function GlowPanel({ g, active, running, say, saved }: { g: ReturnType<typeof useGlow>; /** Скін зараз стоїть у грі. */ active: boolean; running: boolean; say: (m: string, bad?: boolean) => void; saved: () => void }) {
  const [busy, setBusy] = useState(false);
  const { lamps, values, setValues, setHot } = g;
  if (!lamps.length) return null;
  const dirty = lamps.some((l) => values[l.key] !== l.now);
  const mode = MODES.find(([, k]) => lamps.every((l) => values[l.key] === scaled(l, k)))?.[0];
  // Мод у грі змінюється одразу, а проєкт дочекається виходу сам.
  const wait = running && active && g.kind === 'mod';
  const set = (k: string, v: number) => setValues((o) => ({ ...o, [k]: v }));
  const apply = async () => {
    setBusy(true);
    try { await api.setGlow(g.kind, g.id, values); await g.load(); saved(); say(!active ? 'Світіння збережено. Ввімкніть скін, щоб побачити його в грі' : running ? 'Світіння збережено. HUD+ поставить його, щойно закриєте гру' : 'Світіння змінено. Його видно після запуску гри'); } catch (e) { say(String(e), true); }
    setBusy(false);
  };
  return (
    <section aria-label="Світіння" className="flex flex-col gap-gutter-sm pt-gutter-md border-t border-outline-variant/40 min-h-0">
      <header className="flex flex-wrap items-center justify-between gap-gutter-sm"><h3 className="font-headline text-title-md">Світіння</h3>
        <div role="group" aria-label="Режим світіння" className="flex flex-wrap gap-gutter-xs">{MODES.map(([t, k]) => <button key={t} aria-pressed={mode === t} onClick={() => setValues(Object.fromEntries(lamps.map((l) => [l.key, scaled(l, k)])))} className={`btn px-gutter-md py-1 !rounded-full text-label-sm border ${mode === t ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-outline-variant/60 text-on-surface-variant hover:text-on-surface'}`}>{t}</button>)}</div>
      </header>
      <ul className="flex flex-col gap-gutter-xs overflow-y-auto min-h-0 pr-gutter-xs" onMouseLeave={() => setHot(null)}>{lamps.map((l, i) => {
        const far = !!g.found && !(l.key in g.found), mag = l.files.every((f) => f.includes('_mag'));
        const name = `Деталь ${i + 1}${mag ? ', магазин' : ''}`;
        return (
          <li key={l.key} onMouseEnter={() => setHot(far ? null : l.key)} onFocus={() => setHot(far ? null : l.key)} onBlur={() => setHot(null)} title={l.files.join('\n')} className="grid grid-cols-[20px_minmax(96px,auto)_minmax(80px,1fr)_68px_36px] items-center gap-gutter-sm px-gutter-sm py-gutter-xs rounded-md border border-outline-variant/50 bg-surface-container-low/80 hover:border-primary/50">
            <span aria-hidden className="w-5 h-5 rounded-full border border-outline-variant" style={{ background: g.found?.[l.key] }} />
            <span className="text-body-sm">{name}{far && <span className="block text-on-surface-variant">видно лише здалеку</span>}</span>
            <input type="range" aria-label={`Сила: ${name}`} min={0} max={Math.max(MAX, l.author)} step={0.5} value={values[l.key] ?? l.now} onChange={(e) => set(l.key, +e.target.value)} className="w-full accent-primary" />
            <input type="number" aria-label={`Сила числом: ${name}`} min={0} max={Math.max(MAX, l.author)} step={0.1} value={values[l.key] ?? l.now} onChange={(e) => set(l.key, Math.min(Math.max(MAX, l.author), Math.max(0, +e.target.value || 0)))} className="field !px-2 !py-1 text-right font-mono" />
            <button className="btn-2 !px-2" aria-label={`Як в автора: ${name}`} title={`Як в автора: ${l.author}`} disabled={values[l.key] === l.author} onClick={() => set(l.key, l.author)}><Icon n="history" /></button>
          </li>); })}</ul>
      <div className="flex flex-wrap items-center justify-between gap-gutter-sm">
        <p className="flex-1 min-w-[220px] text-body-sm text-on-surface-variant">{wait ? <span className="text-warning">Закрийте гру та OpenIV, щоб застосувати.</span> : 'Перегляд приблизний: у грі яскравість залежить від погоди, часу доби й графіки. Зміни видно після запуску гри.'}</p>
        <span className="flex gap-gutter-sm"><button className="btn-2" disabled={!dirty || busy} onClick={() => setValues(Object.fromEntries(lamps.map((l) => [l.key, l.now])))}>Скинути</button><button className="btn-1 !text-label-sm" disabled={!dirty || busy || wait} onClick={() => void apply()}>{busy ? 'Застосовуємо…' : 'Застосувати'}</button></span>
      </div>
    </section>
  );
}
