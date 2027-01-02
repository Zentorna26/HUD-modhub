import { listen } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { api, category, CATEGORIES, mb, newer, weaponName, type Mod, type OwnPack, type Project, type PackInfo } from './api';
import { bySection, fullName } from './parts';
import { GlowPanel, useGlow } from './Glow';
import { kindOfMod } from './kinds';
import { Others } from './Others';
import { Preview } from './Preview';
import { Head, Icon, Modal, Tick, Ticks, type Back } from './ui';

type Say = (m: string, bad?: boolean) => void;
/** Що міняє мод: зброя або розділ гри. */
const what = (m: Mod) => kindOfMod(m.places)?.name ?? (m.weapon ? fullName(m.weapon) : category(m.category));
type Src = { id?: string; path?: string };

/** Встановлення з каталогу або файлу. Повертає елемент із вибором, коли моди конфліктують. */
export function useInstall(say: Say, changed: () => void, running: boolean) {
  const [busy, setBusy] = useState<string | null>(null);
  const [pct, setPct] = useState(0);
  const [step, setStep] = useState<[number, number] | null>(null);
  const [clash, setClash] = useState<{ src: Src; name: string; with: string[] } | null>(null);
  useEffect(() => { const off = listen<[string, number]>('mod-progress', (e) => setPct(e.payload[1])); return () => { void off.then((f) => f()); }; }, []);
  useEffect(() => { const off = listen<[number, number]>('put-progress', (e) => setStep(e.payload)); return () => { void off.then((f) => f()); }; }, []);
  const run = useCallback(async (src: Src, order?: 'top' | 'bottom') => {
    setClash(null); setPct(0); setBusy(src.id ?? src.path ?? '');
    try {
      if (running) {
        // Під час гри мод лише лягає в бібліотеку й стає в чергу.
        const r = await api.put([src], false);
        if (r.failed.length) throw r.failed.join('; ');
        await api.setMods(r.ids, 'top');
        say('Мод стане в гру, щойно її закриєте'); changed(); setBusy(null);
        return;
      }
      const r = await api.install(src, order);
      if (r.conflicts.length) setClash({ src, name: r.name, with: r.conflicts }); else { say(`${r.name}: встановлено, оригінал збережено${r.missing.length ? `. Без файлів, яких немає в грі: ${r.missing.join(', ')}` : ''}`); changed(); }
    } catch (e) { say(String(e), true); }
    setBusy(null);
  }, [say, changed, running]);
  const dialog = clash && (
    <Modal title="Моди змінюють ті самі текстури" onClose={() => setClash(null)}>
      <p><b>{clash.name}</b> перетинається з: {clash.with.join(', ')}. Чию версію показувати в грі?</p>
      <p className="text-on-surface-variant">Обидва моди залишаться встановленими, тож вибір можна змінити, вимкнувши один із них.</p>
      <div className="flex flex-wrap justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setClash(null)}>Скасувати</button><button className="btn-2" onClick={() => void run(clash.src, 'bottom')}>Залишити наявну</button><button className="btn-1" onClick={() => void run(clash.src, 'top')}>Показувати новий мод</button></div>
    </Modal>
  );
  const quick = async (id: string, go: () => Promise<string>) => { setPct(0); setBusy(id); try { say(await go()); changed(); } catch (e) { say(String(e), true); } setBusy(null); };
  const add = (m: Mod) => quick(m.id, async () => `${await api.addMod({ id: m.id })}: додано в «Мої моди»`);
  const enable = (m: Mod) => quick(m.id, async () => { await api.toggleMod(m.id, true); return running ? `${m.name}: увімкнеться, щойно закриєте гру` : `${m.name}: увімкнено, оригінал збережено`; });
  const addFile = (path: string) => quick(path, async () => `${await api.addMod({ path })}: додано в «Мої моди»`);
  /** Кілька скінів одразу. Невдалі не заважають решті. */
  const many = async (src: Src[], on: boolean) => {
    setBusy('many'); setStep([0, src.length]);
    try {
      const r = await api.put(src, on && !running);
      const wait = on && running;
      if (wait && r.ids.length) await api.setMods(r.ids, 'top');
      const bad = r.failed.length ? `. Не вдалося: ${r.failed.slice(0, 3).join('; ')}${r.failed.length > 3 ? ` та ще ${r.failed.length - 3}` : ''}` : '';
      say(`${wait ? 'Стануть у гру, щойно її закриєте' : on ? 'Встановлено скінів' : 'Додано в «Мої моди»'}: ${r.done}${bad}`, !!bad);
      changed();
    } catch (e) { say(String(e), true); }
    setBusy(null); setStep(null);
  };
  const bundle = (path: string) => many([{ path }], false);
  const pick = async () => { const f = await open({ filters: [{ name: 'Мод або пак HUD+', extensions: ['hudmod', 'hudpack'] }] }); if (f) await (/\.hudpack$/i.test(f) ? bundle(f) : run({ path: f })); };
  return { step, many, bundle, busy, pct, run, add, addFile, enable, pick, dialog };
}
type Inst = ReturnType<typeof useInstall>;

const Cover = ({ m, className }: { m: Mod; className: string }) => m.cover ? <img src={m.cover} alt="" className={`object-cover ${className}`} /> : <span className={`flex items-center justify-center bg-surface-container-lowest text-outline ${className}`}><Icon n="box" className="text-[28px]" /></span>;
const state = (m: Mod) => (!m.installed ? 'new' : newer(m.version, m.installed) ? 'update' : m.enabled ? 'on' : 'off');

function InstallButton({ m, inst, running }: { m: Mod; inst: Inst; running: boolean }) {
  const s = state(m);
  if (inst.busy === m.id) return <button className="btn-1 !text-label-sm !px-gutter-md" disabled>{inst.pct && inst.pct < 100 ? `${inst.pct}%` : 'Зачекайте…'}</button>;
  if (m.wait) return <span className="inline-flex items-center px-gutter-md py-gutter-sm rounded-md border border-warning/50 text-warning font-label text-label-sm">{m.wait === 'remove' ? 'Видалиться' : m.enabled ? 'Увімкнеться' : 'Вимкнеться'} після гри</span>;
  if (s === 'off') return <button className="btn-1 !text-label-sm !px-gutter-md" disabled={!!inst.busy} title={running ? 'Застосується, щойно закриєте гру' : undefined} onClick={() => void inst.enable(m)}><Icon n="check" />Увімкнути</button>;
  if (s === 'on') return <span className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-sm rounded-md bg-primary-container border border-primary/50 text-on-primary-container font-label text-label-sm"><Icon n="check" className="text-primary" />Встановлено</span>;
  return <span className="inline-flex gap-gutter-xs">{s === 'new' && <button className="btn-2 !px-gutter-sm" disabled={!!inst.busy} aria-label={`Додати ${m.name} в «Мої моди»`} title="Додати в «Мої моди» без встановлення" onClick={() => void inst.add(m)}><Icon n="library" />Додати</button>}<button className="btn-1 !text-label-sm !px-gutter-md" disabled={(running && s === 'update') || !!inst.busy} title={running ? (s === 'update' ? 'Оновити можна після виходу з гри' : 'Застосується, щойно закриєте гру') : undefined} onClick={() => void inst.run({ id: m.id })}><Icon n="download" />{s === 'update' ? 'Оновити' : 'Встановити'}</button></span>;
}

/** Кнопка з поступом для встановлення кількох скінів. */
export function ManyButton({ inst, n, running, text, go, main = true }: { inst: Inst; n: number; running: boolean; text: string; go: () => void; main?: boolean }) {
  const on = inst.busy === 'many';
  return <button className={main ? 'btn-1 !text-label-sm' : 'btn-2'} disabled={!n || !!inst.busy} title={running ? 'Застосується, щойно закриєте гру' : undefined} onClick={go}><Icon n="download" />{on && main && inst.step ? `Ставимо ${inst.step[0]} із ${inst.step[1]}` : text}</button>;
}
/** Панель унизу, поки щось вибрано. */
export const Picked = ({ n, clear, children }: { n: number; clear: () => void; children: ReactNode }) => !n ? null : (
  <div className="sticky bottom-4 z-30 card !bg-surface-container-high !border-primary/50 glow flex flex-wrap items-center justify-between gap-gutter-md px-gutter-lg py-gutter-md"><span className="font-label text-label-lg">Вибрано: {n}</span><div className="flex flex-wrap gap-gutter-sm"><button className="btn-2" onClick={clear}>Зняти вибір</button>{children}</div></div>
);
/** До чотирьох обкладинок одним зображенням. */
const Collage = ({ items, className }: { items: Mod[]; className: string }) => {
  const c = items.filter((m) => m.cover).slice(0, 4);
  if (c.length < 2) return <Cover m={c[0] ?? items[0]} className={className} />;
  return <span className={`grid gap-px bg-outline-variant/40 grid-cols-2 ${c.length > 2 ? 'grid-rows-2' : ''} ${className}`}>{c.map((m, i) => <img key={m.id} src={m.cover!} alt="" className={`w-full h-full min-h-0 object-cover ${c.length === 3 && !i ? 'col-span-2' : ''}`} />)}</span>;
};
export const packsOf = (items: Mod[]) => { const m = new Map<string, Mod[]>(); for (const i of items) if (i.pack) m.set(i.pack, [...(m.get(i.pack) ?? []), i]); return m; };

export function PackPage({ name, info, items, inst, running, open: go, back }: { name: string; info?: PackInfo; items: Mod[]; inst: Inst; running: boolean; open: (id: string) => void; back: Back }) {
  const [pick, setPick] = useState<Set<string>>(new Set());
  const todo = items.filter((m) => state(m) !== 'on');
  const flip = (ids: string[], on: boolean) => setPick((p) => { const n = new Set(p); for (const i of ids) if (on) n.add(i); else n.delete(i); return n; });
  const put = async (l: Mod[], on: boolean) => { await inst.many(l.map((m) => ({ id: m.id })), on); setPick(new Set()); };
  const size = items.reduce((n, m) => n + m.size, 0);
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head back={back} title={name} text={info?.description || 'Виберіть окремі скіни або встановіть усі одразу.'} />
        {todo.length ? <ManyButton inst={inst} n={todo.length} running={running} text={todo.length === items.length ? `Встановити всі (${items.length})` : `Встановити решту (${todo.length})`} go={() => void put(todo, true)} /> : <span className="inline-flex items-center gap-gutter-xs text-primary font-label text-label-lg"><Icon n="check" />Увесь пак встановлено</span>}</section>
      <p className="mono">Автор: {info?.author ?? items[0]?.author} · скінів: {items.length} · {mb(size)}{info ? ` · v${info.version}` : ''}</p>
      {bySection(items, (m) => m.weapon).map(([s, l]) => { const free = l.filter((m) => state(m) !== 'on').map((m) => m.id); const all = !!free.length && free.every((i) => pick.has(i)); return (
        <section key={s} className="flex flex-col gap-gutter-md">
          <header className="flex items-center gap-gutter-sm"><Tick on={all} disabled={!free.length} label={`Вибрати всі: ${s}`} set={(v) => flip(free, v)} /><h2 className="font-headline text-headline-md">{s}</h2><span className="mono">{l.length}</span></header>
          <div className="grid sm:grid-cols-2 lg:grid-cols-4 gap-gutter-md">{l.map((m) => { const on = state(m) === 'on'; return (
            <article key={m.id} className={`card relative flex flex-col overflow-hidden ${pick.has(m.id) || on ? '!border-primary/60 glow' : 'hover:border-primary/50'}`}>
              <button className="text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => go(m.id)}><Cover m={m} className="w-full h-32" /><span className="flex flex-col gap-gutter-xs p-gutter-md pb-0"><span className="font-headline text-title-md break-words">{m.name}</span><span className="mono">{what(m)} · {mb(m.size)}</span></span></button>
              <footer className="flex items-center justify-between gap-gutter-sm p-gutter-md">{m.wait ? <span className="text-warning font-label text-label-sm">{on ? 'Увімкнеться' : 'Зміниться'} після гри</span> : on ? <span className="inline-flex items-center gap-gutter-xs text-primary font-label text-label-sm"><Icon n="check" />Встановлено</span> : <label className="flex items-center gap-gutter-sm cursor-pointer text-body-sm"><Tick on={pick.has(m.id)} set={(v) => flip([m.id], v)} label={`Вибрати ${m.name}`} />Вибрати</label>}</footer>
            </article>); })}</div>
        </section>); })}
      <Picked n={pick.size} clear={() => setPick(new Set())}><button className="btn-2" disabled={!!inst.busy} onClick={() => void put(items.filter((m) => pick.has(m.id)), false)}><Icon n="library" />В «Мої моди»</button><ManyButton inst={inst} n={pick.size} running={running} text={`Встановити вибрані (${pick.size})`} go={() => void put(items.filter((m) => pick.has(m.id)), true)} /></Picked>
    </main>
  );
}

export function Catalog({ items, packs, error, loading, inst, running, open: go, openPack, retry }: { items: Mod[]; packs: PackInfo[]; openPack: (name: string) => void; error: string | null; loading: boolean; inst: Inst; running: boolean; open: (id: string) => void; retry: () => void }) {
  const [cat, setCat] = useState('');
  const [q, setQ] = useState('');
  const shown = items.filter((m) => (!cat || m.category === cat) && `${m.name} ${m.author} ${weaponName(m.weapon)}`.toLowerCase().includes(q.trim().toLowerCase()));
  const groups = [...packsOf(shown)].map(([n]): [string, Mod[]] => [n, items.filter((m) => m.pack === n)]);
  const single = shown.filter((m) => !m.pack);
  const chip = (k: string, t: string, n: number) => <button key={k} aria-pressed={cat === k} onClick={() => setCat(k)} className={`btn px-gutter-md py-1.5 !rounded-full text-label-sm border ${cat === k ? 'bg-primary-container border-primary/60 text-on-primary-container' : 'bg-surface-container-high/80 border-outline-variant text-on-surface-variant hover:border-primary/50'}`}>{t} ({n})</button>;
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="MODS" note="SHA-256 VERIFIED" title="Каталог модифікацій" text="Встановлення в один клік. Оригінальні файли гри HUD+ збереже сам." /><button className="btn-2" disabled={!!inst.busy} onClick={() => void inst.pick()}><Icon n="folder" />Встановити з файлу</button></section>
      <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md">
        <div role="group" aria-label="Категорії" className="flex flex-wrap gap-gutter-sm">{chip('', 'Усі', items.length)}{CATEGORIES.filter(([k]) => items.some((m) => m.category === k)).map(([k, t]) => chip(k, t, items.filter((m) => m.category === k).length))}</div>
        <div className="relative w-full md:w-80"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук модів" className="field !pl-10" placeholder="Назва, автор або зброя" value={q} onChange={(e) => setQ(e.target.value)} /></div>
      </section>
      {error && <p className="card !border-warning/50 p-gutter-md flex flex-wrap items-center justify-between gap-gutter-md"><span>Каталог недоступний: перевірте інтернет.{items.length ? ' Показуємо збережену копію.' : ' Моди з файлів .hudmod можна встановлювати й так.'}</span><button className="btn-2" disabled={loading} onClick={retry}><Icon n="sync" />Спробувати ще раз</button></p>}
      {shown.length ? <section className="grid md:grid-cols-2 lg:grid-cols-3 gap-gutter-lg">{groups.map(([n, l]) => { const on = l.filter((m) => state(m) === 'on').length; return (
        <article key={'pack:' + n} className={`card flex flex-col justify-between gap-gutter-md p-gutter-md transition-colors ${on ? '!border-primary/50 glow' : 'hover:border-primary/50'}`}>
          <button className="text-left flex flex-col gap-gutter-md rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => openPack(n)}>
            <span className="relative block w-full overflow-hidden rounded-md border border-outline-variant/40"><Collage items={l} className="w-full h-44" /><span className="absolute top-2 right-2 inline-flex items-center gap-gutter-xs px-gutter-sm py-gutter-xs rounded-sm bg-surface-container-lowest/90 border border-primary/50 font-label text-label-sm"><Icon n="folder" />Пак: {l.length}</span></span>
            <span className="flex flex-col gap-gutter-xs w-full"><span className="font-headline text-title-md">{n}</span><span className="text-body-sm text-on-surface-variant line-clamp-2">{packs.find((p) => p.name === n)?.description || l.map((m) => m.name).join(', ')}</span></span>
          </button>
          <footer className="flex items-center justify-between gap-gutter-sm pt-gutter-sm border-t border-outline-variant/40"><span className="mono">{mb(l.reduce((a, m) => a + m.size, 0))}{on ? ` · встановлено ${on}` : ''}</span><button className="btn-1 !text-label-sm !px-gutter-md" onClick={() => openPack(n)}><Icon n="folder" />Відкрити пак</button></footer>
        </article>); })}{single.map((m) => (
        <article key={m.id} className={`card flex flex-col justify-between gap-gutter-md p-gutter-md transition-colors ${state(m) === 'on' ? '!border-primary/50 glow' : 'hover:border-primary/50'}`}>
          <button className="text-left flex flex-col gap-gutter-md rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => go(m.id)}>
            <span className="relative block w-full overflow-hidden rounded-md border border-outline-variant/40"><Cover m={m} className="w-full h-44" /><span className="absolute top-2 right-2 px-gutter-sm py-gutter-xs rounded-sm bg-surface-container-lowest/90 border border-outline-variant/70 font-label text-label-sm">{category(m.category)}</span></span>
            <span className="flex flex-col gap-gutter-xs w-full"><span className="flex justify-between gap-gutter-sm"><span className="font-headline text-title-md">{m.name}</span><span className="mono">v{m.version}</span></span><span className="text-body-sm text-on-surface-variant line-clamp-2">{m.description}</span></span>
          </button>
          <footer className="flex items-center justify-between gap-gutter-sm pt-gutter-sm border-t border-outline-variant/40"><span className="mono">{mb(m.size)} · {m.author}</span><InstallButton m={m} inst={inst} running={running} /></footer>
        </article>))}</section>
        : <p className="py-section text-center text-on-surface-variant">{loading ? 'Завантажуємо каталог…' : items.length ? 'Нічого не знайдено. Спробуйте іншу назву або категорію.' : error ? '' : 'У каталозі ще немає модів.'}</p>}
    </main>
  );
}

export function ModPage({ back, mods, projects, m, inst, running, say, changed }: { back: Back; mods: Mod[]; projects: Project[]; m: Mod; inst: Inst; running: boolean; say: Say; changed: () => void }) {
  const [show, setShow] = useState(!!m.installed && !m.places);
  const glow = useGlow('mod', m.id, !!m.installed, m.installed ?? '');
  const spots = Object.values(m.places ?? {}).map((p) => p.split('|'));
  const tex = m.places ? [`${spots.length} у ${new Set(spots.map((s) => s[0])).size > 1 ? 'кількох файлах гри' : spots[0]?.[0]}`] : Object.keys(m.files).filter((f) => f.includes('/')).map((f) => f.split('/')[1]);
  return (
    <main className="flex flex-col gap-gutter-lg">
      <Head back={back} title={m.name} text={`${m.pack ? `Пак «${m.pack}». ` : ''}Автор: ${m.author}`} />
      <section className="grid lg:grid-cols-12 gap-gutter-lg items-start">
        <article className="card lg:col-span-8 flex flex-col gap-gutter-md p-gutter-lg min-h-[460px]">
          <header className="flex items-center justify-between"><h2 className="font-headline text-headline-md">{m.places ? 'Що міняє цей мод' : 'Перегляд'}</h2>{show && <span className="mono">Крутіть мишею, наближуйте коліщатком</span>}</header>
          {m.places ? <ul className="flex flex-col divide-y divide-outline-variant/40 max-h-[560px] overflow-auto">{spots.map(([f, a, e]) => <li key={f + a + e} className="py-gutter-sm"><span className="block font-label text-label-lg break-all select-text">{e.split('/').pop()}</span><span className="mono break-all">{[f, a, e.split('/').slice(0, -1).join('/')].filter(Boolean).join(' / ')}</span></li>)}</ul> : show ? <><div className="flex min-h-[360px]"><Preview id={m.id} rev={0} load={api.modScene} glow={glow.values} hot={glow.hot} found={glow.setFound} /></div><GlowPanel g={glow} active={m.enabled} running={running} say={say} saved={changed} /></> : <div className="relative flex-1 min-h-[340px] rounded-md overflow-hidden border border-outline-variant/40"><Cover m={m} className="absolute inset-0 w-full h-full" /><button className="btn-2 absolute bottom-4 left-1/2 -translate-x-1/2 !bg-surface-container-high" onClick={() => setShow(true)}><Icon n="box" />Показати у 3D, завантажить {mb(m.size)}</button></div>}
        </article>
        <div className="lg:col-span-4 flex flex-col gap-gutter-lg">
          <article className="card relative flex flex-col gap-gutter-md p-gutter-lg !border-primary/50 glow"><Ticks />
            <h2 className="font-headline text-headline-md">{state(m) === 'new' ? 'Встановити в один клік' : state(m) === 'update' ? `Є версія ${m.version}` : 'Мод у вашій бібліотеці'}</h2>
            <p className="text-on-surface-variant">{running ? 'Гра запущена: зміни застосуються, щойно її закриєте.' : state(m) === 'new' ? '«Додати» лише збереже мод у «Моїх модах». Увімкнути його можна пізніше.' : 'Повернути оригінальні файли можна будь-коли.'}</p>
            <Others me={'mod:' + m.id} mods={mods} projects={projects} />
            <div className="flex flex-wrap gap-gutter-sm"><InstallButton m={m} inst={inst} running={running} />{m.installed && !!m.wait && m.wait !== 'remove' && <button className="btn-2" onClick={() => api.toggleMod(m.id, !m.enabled).then(changed).catch((e) => say(String(e), true))}>Передумати</button>}{m.installed && m.enabled && !m.wait && <button className="btn-2" disabled={!!inst.busy} onClick={() => api.toggleMod(m.id, false).then(changed).catch((e) => say(String(e), true))}>Вимкнути</button>}</div>
          </article>
          <article className="card flex flex-col gap-gutter-md p-gutter-lg"><h2 className="font-headline text-headline-md">Про мод</h2>{m.description && <p className="whitespace-pre-line break-words">{m.description}</p>}
            <dl className="grid grid-cols-[92px_minmax(0,1fr)] gap-y-gutter-sm"><dt className="text-outline">Версія</dt><dd>{m.version}</dd><dt className="text-outline">{m.places ? 'Розділ' : 'Зброя'}</dt><dd>{what(m)}</dd><dt className="text-outline">Гра</dt><dd>GTA V Legacy</dd><dt className="text-outline">Файли</dt><dd className="font-mono text-mono-sm break-all pt-1">{tex.map((t) => <span key={t} className="block">{t}</span>)}</dd><dt className="text-outline">Правила</dt><dd className="text-warning">Кожен сервер має свої. Перевірте, чи дозволено цей мод.</dd></dl></article>
        </div>
      </section>
    </main>
  );
}

export function MyMods({ author, packs, reload, projects, mods, latest, inst, running, say, changed, open: go, catalog }: { author: string; packs: OwnPack[]; reload: () => void; projects: Project[]; mods: Mod[]; latest: Mod[]; inst: Inst; running: boolean; say: Say; changed: () => void; open: (id: string) => void; catalog: () => void }) {
  const [busy, setBusy] = useState(false);
  const [drop, setDrop] = useState<Mod | null>(null);
  const [all, setAll] = useState(false);
  const [dropPack, setDropPack] = useState<string | null>(null);
  const [shut, setShut] = useState<Set<string>>(new Set());
  const [making, setMaking] = useState<OwnPack | true | null>(null);
  const [dropOwn, setDropOwn] = useState<OwnPack | null>(null);
  const [saving, setSaving] = useState('');
  const own = packs.map((p) => ({ p, l: p.mods.flatMap((i) => mods.find((m) => m.id === i) ?? []) }));
  const inOwn = new Set(packs.flatMap((p) => p.mods));
  const download = async (p: OwnPack, l: Mod[]) => {
    const to = await save({ defaultPath: `${p.info.name.replace(/[<>:"/\\|?*]/g, '_')}.hudpack`, filters: [{ name: 'Пак HUD+', extensions: ['hudpack'] }] });
    if (!to) return;
    setSaving(p.id);
    await api.packMods(l.map((m) => m.id), p.info, to).then((n) => say(`Пак збережено: скінів ${l.length}, ${mb(n)}`)).catch((e) => say(String(e), true));
    setSaving('');
  };
  const groups = packsOf(mods);
  const act = async (f: () => Promise<unknown>, ok: string) => { setBusy(true); try { await f(); say(ok); } catch (e) { say(String(e), true); } setBusy(false); changed(); };
  const lock = busy || !!inst.busy;
  const later = (now: string) => (running ? 'Застосується, щойно закриєте гру' : now);
  const bulk = async (l: Mod[], what: 'on' | 'off' | 'remove', ok: string) => { setBusy(true); try { const r = await api.setMods(l.map((m) => m.id), what); say(r.failed.length ? `Не вдалося: ${r.failed.slice(0, 3).join('; ')}` : later(ok), !!r.failed.length); } catch (e) { say(String(e), true); } setBusy(false); changed(); };
  const row = (m: Mod) => { const up = latest.find((x) => x.id === m.id && newer(x.version, m.version)); return (
    <div key={m.id} className="flex flex-wrap items-center justify-between gap-gutter-md py-gutter-md">
      <button className="flex items-center gap-gutter-md text-left min-w-0 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => go(m.id)}><Cover m={m} className="w-24 h-14 rounded-sm border border-outline-variant/60 shrink-0" /><span className="min-w-0"><span className="block font-headline text-title-md break-words">{m.name}</span><span className="mono">{m.pack || m.places ? what(m) : `v${m.version} · ${category(m.category)} · ${m.author}`}</span></span></button>
      <div className="flex items-center gap-gutter-md">
        {up && <button className="btn-1 !text-label-sm !px-gutter-md" disabled={lock || running} onClick={() => void inst.run({ id: m.id })}>Оновити до {up.version}</button>}
        <label className="flex items-center gap-gutter-sm cursor-pointer w-36"><input type="checkbox" className="check" disabled={lock || m.wait === 'remove'} checked={m.enabled} onChange={(e) => { const on = e.target.checked; void act(() => api.toggleMod(m.id, on), later(`${m.name}: ${on ? 'увімкнено' : 'вимкнено'}`)); }} /><span className={m.wait ? 'text-warning' : m.enabled ? 'text-success' : 'text-outline'}>{m.wait ? `${m.wait === 'remove' ? 'Видалиться' : m.enabled ? 'Увімкнеться' : 'Вимкнеться'} після гри` : m.enabled ? 'Увімкнено' : 'Вимкнено'}</span></label>
        <button className="btn-2 !px-2 hover:!border-error hover:!text-error" disabled={lock} aria-label={`Видалити ${m.name}`} onClick={() => setDrop(m)}><Icon n="delete" /></button>
      </div>
      <div className="w-full empty:hidden"><Others me={'mod:' + m.id} mods={mods} projects={projects} /></div>
    </div>); };
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="LIBRARY" note={`УВІМКНЕНО: ${mods.filter((m) => m.enabled).length}`} title="Мої моди" text="Вимкнений мод залишається тут. Якщо два моди міняють ту саму зброю, видно встановлений останнім." />
        <div className="flex flex-wrap gap-gutter-sm">{!!(mods.length + projects.length) && <button className="btn-2" disabled={busy || !!inst.busy} onClick={() => setMaking(true)}><Icon n="box" />Зібрати пак</button>}<button className="btn-2" disabled={lock || running} onClick={() => setAll(true)}><Icon n="history" />Повернути оригінальну гру</button><button className="btn-1" disabled={lock} onClick={() => void inst.pick()}><Icon n="folder" />Встановити з файлу</button></div></section>
      {mods.length ? <>
        {own.map(({ p, l }) => { const on = l.filter((m) => m.enabled).length, hide = shut.has('own:' + p.id); return (
          <section key={p.id} aria-label={`Мій пак ${p.info.name}`} className="card flex flex-col px-gutter-lg !border-primary/40">
            <header className="flex flex-wrap items-center justify-between gap-gutter-md py-gutter-md">
              <button aria-expanded={!hide} className="flex items-center gap-gutter-md text-left min-w-0 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => setShut((x) => { const y = new Set(x), k = 'own:' + p.id; if (!y.delete(k)) y.add(k); return y; })}><Icon n="down" className={`text-headline-md text-outline transition-transform ${hide ? '-rotate-90' : ''}`} />{l.length ? <Collage items={l} className="w-24 h-14 rounded-sm overflow-hidden border border-outline-variant/60 shrink-0" /> : null}<span className="min-w-0"><span className="block font-headline text-title-md break-words">{p.info.name}</span><span className="mono">Мій пак · v{p.info.version} · увімкнено {on} із {l.length}</span></span></button>
              <div className="flex flex-wrap items-center gap-gutter-sm"><button className="btn-1 !text-label-sm" disabled={!l.length || !!saving} onClick={() => void download(p, l)}><Icon n="download" />{saving === p.id ? 'Збираємо…' : 'Завантажити пак'}</button>{on < l.length && <button className="btn-2" disabled={lock} onClick={() => void bulk(l, 'on', `${p.info.name}: увімкнено скінів ${l.length}`)}>Увімкнути всі</button>}{!!on && <button className="btn-2" disabled={lock} onClick={() => void bulk(l, 'off', `${p.info.name}: вимкнено`)}>Вимкнути всі</button>}<button className="btn-2" disabled={lock} onClick={() => setMaking(p)}>Змінити</button><button className="btn-2 !px-2 hover:!border-error hover:!text-error" disabled={lock} aria-label={`Прибрати пак ${p.info.name}`} onClick={() => setDropOwn(p)}><Icon n="delete" /></button></div>
            </header>
            {!hide && <div className="flex flex-col divide-y divide-outline-variant/40 border-t border-outline-variant/40 pl-gutter-lg">{l.length ? l.map(row) : <p className="py-gutter-md text-on-surface-variant">Скіни з цього пака видалено. Додайте інші кнопкою «Змінити».</p>}</div>}
          </section>); })}
        {[...groups].map(([n, l]) => { const on = l.filter((m) => m.enabled).length, hide = !shut.has(n); return (
          <section key={n} className={`card flex flex-col px-gutter-lg ${on ? '!border-primary/40' : ''}`}>
            <header className="flex flex-wrap items-center justify-between gap-gutter-md py-gutter-md">
              <button aria-expanded={!hide} className="flex items-center gap-gutter-md text-left min-w-0 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => setShut((x) => { const y = new Set(x); if (!y.delete(n)) y.add(n); return y; })}><Icon n="down" className={`text-headline-md text-outline transition-transform ${hide ? '-rotate-90' : ''}`} /><Collage items={l} className="w-24 h-14 rounded-sm overflow-hidden border border-outline-variant/60 shrink-0" /><span className="min-w-0"><span className="block font-headline text-title-md break-words">{n}</span><span className="mono">Пак · увімкнено {on} із {l.length}</span></span></button>
              <div className="flex flex-wrap items-center gap-gutter-sm">{on < l.length && <button className="btn-1 !text-label-sm" disabled={lock} onClick={() => void bulk(l, 'on', `${n}: увімкнено скінів ${l.length}`)}>Увімкнути всі</button>}{!!on && <button className="btn-2" disabled={lock} onClick={() => void bulk(l, 'off', `${n}: вимкнено`)}>Вимкнути всі</button>}<button className="btn-2 !px-2 hover:!border-error hover:!text-error" disabled={lock} aria-label={`Видалити пак ${n}`} onClick={() => setDropPack(n)}><Icon n="delete" /></button></div>
            </header>
            {!hide && <div className="flex flex-col divide-y divide-outline-variant/40 border-t border-outline-variant/40 pl-gutter-lg">{l.map(row)}</div>}
          </section>); })}
        {mods.some((m) => !m.pack && !inOwn.has(m.id)) && <section className="card flex flex-col divide-y divide-outline-variant/40 px-gutter-lg">{mods.filter((m) => !m.pack && !inOwn.has(m.id)).map(row)}</section>}</>
        : <section className="card relative flex flex-col items-center gap-gutter-md py-section text-center"><Ticks /><Icon n="box" className="text-[36px] text-primary" /><h2 className="font-headline text-headline-lg">Тут будуть ваші моди</h2><p className="text-on-surface-variant">Додайте мод із каталогу або встановіть файл .hudmod.</p><button className="btn-1" onClick={catalog}>До каталогу</button></section>}
      {drop && <Modal title={`Видалити ${drop.name}?`} onClose={() => setDrop(null)}><p>HUD+ поверне в грі попередні текстури й видалить файли мода.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDrop(null)}>Скасувати</button><button className="btn-1" onClick={() => { const m = drop; setDrop(null); void act(() => api.removeMod(m.id), m.enabled ? later(`${m.name}: видалено`) : `${m.name}: видалено`); }}>Видалити мод</button></div></Modal>}
      {dropPack && <Modal title={`Видалити пак ${dropPack}?`} onClose={() => setDropPack(null)}><p>HUD+ поверне в грі попередні файли й видалить скінів: {groups.get(dropPack)?.length ?? 0}.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDropPack(null)}>Скасувати</button><button className="btn-1" onClick={() => { const n = dropPack; setDropPack(null); void bulk(groups.get(n) ?? [], 'remove', `${n}: видалено`); }}>Видалити пак</button></div></Modal>}
      {making && <Bundle edit={making === true ? undefined : making} mods={mods} projects={projects} author={author} onClose={() => setMaking(null)} done={(m) => { setMaking(null); say(m); reload(); changed(); }} />}
      {dropOwn && <Modal title={`Прибрати пак ${dropOwn.info.name}?`} onClose={() => setDropOwn(null)}><p>Зникне лише пак. Скіни з нього залишаться в «Моїх модах», а в грі нічого не зміниться.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDropOwn(null)}>Скасувати</button><button className="btn-1" onClick={() => { const p = dropOwn; setDropOwn(null); api.forgetPack(p.id).then(() => { say(`${p.info.name}: пак прибрано`); reload(); }).catch((e) => say(String(e), true)); }}>Прибрати пак</button></div></Modal>}
      {all && <Modal title="Повернути оригінальну гру?" onClose={() => setAll(false)}><p>Усі змінені архіви стануть такими, якими були до HUD+. Моди вимкнуться, а автовставка в проєктах зупиниться. Редукси повернуться в бібліотеку HUD+. Файли модів, проєктів і редуксів залишаться.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setAll(false)}>Скасувати</button><button className="btn-1" onClick={() => { setAll(false); void act(() => api.restoreGame(), 'Оригінальні файли гри повернуто'); }}>Повернути гру</button></div></Modal>}
    </main>
  );
}

/** Складає вибрані скіни в пак у «Моїх модах». Файл .hudpack завантажують уже звідти. */
export function Bundle({ edit, mods, projects, author, onClose, done }: { /** Пак, який міняємо. */ edit?: OwnPack; mods: Mod[]; projects: Project[]; author: string; onClose: () => void; done: (m: string) => void }) {
  const [f, setF] = useState<PackInfo>(edit?.info ?? { name: '', author, version: '1.0.0', description: '' });
  const [pick, setPick] = useState<Set<string>>(new Set(edit?.mods.filter((i) => mods.some((m) => m.id === i))));
  const [mine, setMine] = useState(!!edit);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const set = (k: keyof PackInfo) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  // Проєкт і мод із нього — той самий скін, тому разом вони рахуються за один.
  const all = [...projects.map((p) => ({ id: 'project:' + p.id, name: p.name, sub: `Мій проєкт · ${fullName(p.weapon)}` })), ...mods.map((m) => ({ id: m.id, name: m.name, sub: `${what(m)}${m.pack ? ` · ${m.pack}` : ''}` }))];
  const twins = (i: string) => { const p = projects.find((p) => (i.startsWith('project:') ? 'project:' + p.id === i : i.endsWith('-' + p.id))); return p ? ['project:' + p.id, ...mods.filter((m) => m.id.endsWith('-' + p.id)).map((m) => m.id)].filter((x) => x !== i) : []; };
  const one = (i: string, on: boolean) => setPick((s) => { const n = new Set(s); if (on) { twins(i).forEach((t) => n.delete(t)); n.add(i); } else n.delete(i); return n; });
  const most = all.filter((a) => a.id.startsWith('project:') || !twins(a.id).length).map((a) => a.id);
  const ready = f.name.trim() && f.author.trim() && /^\d+\.\d+\.\d+$/.test(f.version) && pick.size && mine;
  const go = async () => {
    setBusy(true); setErr('');
    const ids = [...pick].filter((i) => !i.startsWith('project:')), own = [...pick].filter((i) => i.startsWith('project:')).map((i) => i.slice(8));
    try { const p = await api.savePack(edit?.id ?? null, { ...f, name: f.name.trim(), author: f.author.trim() }, ids, own); done(edit ? `${p.info.name}: зміни збережено` : `Пак «${p.info.name}» у «Моїх модах». Завантажити його файл можна звідти`); } catch (e) { setErr(String(e)); setBusy(false); }
  };
  const L = 'flex flex-col gap-gutter-xs font-label text-label-sm';
  return (
    <Modal title={edit ? 'Змінити пак' : 'Зібрати пак'} onClose={onClose}>
      <div className="flex flex-col gap-gutter-md overflow-auto pr-gutter-xs">
        <div className="grid grid-cols-[1fr_1fr_96px] gap-gutter-md"><label className={L}>Назва<input autoFocus className="field" maxLength={60} value={f.name} onChange={set('name')} /></label><label className={L}>Автор<input className="field" maxLength={60} placeholder="Ваш нік" value={f.author} onChange={set('author')} /></label><label className={L}>Версія<input className="field" maxLength={12} value={f.version} onChange={set('version')} /></label></div>
        <label className={L}>Опис<textarea className="field" rows={2} maxLength={2000} value={f.description} onChange={set('description')} /></label>
        <div className="flex items-center justify-between"><span className="font-label text-label-lg">Скіни в паку: {pick.size}</span><button className="btn-2" onClick={() => setPick(new Set(pick.size < most.length ? most : []))}>{pick.size < most.length ? 'Вибрати всі' : 'Зняти вибір'}</button></div>
        <div className="flex flex-col max-h-60 overflow-auto rounded-md border border-outline-variant/50 px-gutter-md divide-y divide-outline-variant/30">{all.map((m) => <label key={m.id} className="flex items-center gap-gutter-md py-gutter-sm cursor-pointer"><Tick on={pick.has(m.id)} set={(v) => one(m.id, v)} label={m.name} /><span className="min-w-0"><span className="block break-words">{m.name}</span><span className="mono">{m.sub}</span></span></label>)}</div>
        <label className="flex items-start gap-gutter-sm cursor-pointer"><Tick on={mine} set={setMine} label="Підтвердити права" /><span>Пак лише для мене, або автори скінів дозволили ними ділитися.</span></label>
        {err && <p role="alert" className="text-error break-words">{err}</p>}
      </div>
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!ready || busy} onClick={() => void go()}>{busy ? 'Збираємо…' : edit ? 'Зберегти зміни' : 'Зібрати пак'}</button></div>
    </Modal>
  );
}
