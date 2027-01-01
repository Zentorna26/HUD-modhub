import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useState } from 'react';
import { api, category, CATEGORIES, mb, newer, weaponName, type Mod } from './api';
import { Preview } from './Preview';
import { Head, Icon, Modal, Ticks } from './ui';

type Say = (m: string, bad?: boolean) => void;
type Src = { id?: string; path?: string };

/** Встановлення з каталогу або файлу. Повертає елемент із вибором, коли моди конфліктують. */
export function useInstall(say: Say, changed: () => void) {
  const [busy, setBusy] = useState<string | null>(null);
  const [pct, setPct] = useState(0);
  const [clash, setClash] = useState<{ src: Src; name: string; with: string[] } | null>(null);
  useEffect(() => { const off = listen<[string, number]>('mod-progress', (e) => setPct(e.payload[1])); return () => { void off.then((f) => f()); }; }, []);
  const run = useCallback(async (src: Src, order?: 'top' | 'bottom') => {
    setClash(null); setPct(0); setBusy(src.id ?? src.path ?? '');
    try {
      const r = await api.install(src, order);
      if (r.conflicts.length) setClash({ src, name: r.name, with: r.conflicts }); else { say(`${r.name}: встановлено, оригінал збережено${r.missing.length ? `. Без файлів, яких немає в грі: ${r.missing.join(', ')}` : ''}`); changed(); }
    } catch (e) { say(String(e), true); }
    setBusy(null);
  }, [say, changed]);
  const dialog = clash && (
    <Modal title="Моди змінюють ті самі текстури" onClose={() => setClash(null)}>
      <p><b>{clash.name}</b> перетинається з: {clash.with.join(', ')}. Чию версію показувати в грі?</p>
      <p className="text-on-surface-variant">Обидва моди залишаться встановленими, тож вибір можна змінити, вимкнувши один із них.</p>
      <div className="flex flex-wrap justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setClash(null)}>Скасувати</button><button className="btn-2" onClick={() => void run(clash.src, 'bottom')}>Залишити наявну</button><button className="btn-1" onClick={() => void run(clash.src, 'top')}>Показувати новий мод</button></div>
    </Modal>
  );
  const quick = async (id: string, go: () => Promise<string>) => { setPct(0); setBusy(id); try { say(await go()); changed(); } catch (e) { say(String(e), true); } setBusy(null); };
  const add = (m: Mod) => quick(m.id, async () => `${await api.addMod({ id: m.id })}: додано в «Мої моди»`);
  const enable = (m: Mod) => quick(m.id, async () => { await api.toggleMod(m.id, true); return `${m.name}: увімкнено, оригінал збережено`; });
  const addFile = (path: string) => quick(path, async () => `${await api.addMod({ path })}: додано в «Мої моди»`);
  const pick = async () => { const f = await open({ filters: [{ name: 'Мод HUD+', extensions: ['hudmod'] }] }); if (f) await run({ path: f }); };
  return { busy, pct, run, add, addFile, enable, pick, dialog };
}
type Inst = ReturnType<typeof useInstall>;

const Cover = ({ m, className }: { m: Mod; className: string }) => m.cover ? <img src={m.cover} alt="" className={`object-cover ${className}`} /> : <span className={`flex items-center justify-center bg-surface-container-lowest text-outline ${className}`}><Icon n="box" className="text-[28px]" /></span>;
const state = (m: Mod) => (!m.installed ? 'new' : newer(m.version, m.installed) ? 'update' : m.enabled ? 'on' : 'off');

function InstallButton({ m, inst, running }: { m: Mod; inst: Inst; running: boolean }) {
  const s = state(m);
  if (inst.busy === m.id) return <button className="btn-1 !text-label-sm !px-gutter-md" disabled>{inst.pct && inst.pct < 100 ? `${inst.pct}%` : 'Зачекайте…'}</button>;
  if (s === 'off') return <button className="btn-1 !text-label-sm !px-gutter-md" disabled={running || !!inst.busy} title={running ? 'Спершу закрийте гру та OpenIV' : undefined} onClick={() => void inst.enable(m)}><Icon n="check" />Увімкнути</button>;
  if (s === 'on') return <span className="inline-flex items-center gap-gutter-xs px-gutter-md py-gutter-sm rounded-md bg-primary-container border border-primary/50 text-on-primary-container font-label text-label-sm"><Icon n="check" className="text-primary" />Встановлено</span>;
  return <span className="inline-flex gap-gutter-xs">{s === 'new' && <button className="btn-2 !px-gutter-sm" disabled={!!inst.busy} aria-label={`Додати ${m.name} в «Мої моди»`} title="Додати в «Мої моди» без встановлення" onClick={() => void inst.add(m)}><Icon n="library" />Додати</button>}<button className="btn-1 !text-label-sm !px-gutter-md" disabled={running || !!inst.busy} title={running ? 'Спершу закрийте гру та OpenIV' : undefined} onClick={() => void inst.run({ id: m.id })}><Icon n="download" />{s === 'update' ? 'Оновити' : 'Встановити'}</button></span>;
}

export function Catalog({ items, error, loading, inst, running, open: go, retry }: { items: Mod[]; error: string | null; loading: boolean; inst: Inst; running: boolean; open: (id: string) => void; retry: () => void }) {
  const [cat, setCat] = useState('');
  const [q, setQ] = useState('');
  const shown = items.filter((m) => (!cat || m.category === cat) && `${m.name} ${m.author} ${weaponName(m.weapon)}`.toLowerCase().includes(q.trim().toLowerCase()));
  const chip = (k: string, t: string, n: number) => <button key={k} aria-pressed={cat === k} onClick={() => setCat(k)} className={`btn px-gutter-md py-1.5 !rounded-full text-label-sm border ${cat === k ? 'bg-primary-container border-primary/60 text-on-primary-container' : 'bg-surface-container-high/80 border-outline-variant text-on-surface-variant hover:border-primary/50'}`}>{t} ({n})</button>;
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="MODS" note="SHA-256 VERIFIED" title="Каталог модифікацій" text="Встановлення в один клік. Оригінальні файли гри HUD+ збереже сам." /><button className="btn-2" disabled={running || !!inst.busy} onClick={() => void inst.pick()}><Icon n="folder" />Встановити з файлу</button></section>
      <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md">
        <div role="group" aria-label="Категорії" className="flex flex-wrap gap-gutter-sm">{chip('', 'Усі', items.length)}{CATEGORIES.filter(([k]) => items.some((m) => m.category === k)).map(([k, t]) => chip(k, t, items.filter((m) => m.category === k).length))}</div>
        <div className="relative w-full md:w-80"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук модів" className="field !pl-10" placeholder="Назва, автор або зброя" value={q} onChange={(e) => setQ(e.target.value)} /></div>
      </section>
      {error && <p className="card !border-warning/50 p-gutter-md flex flex-wrap items-center justify-between gap-gutter-md"><span>Каталог недоступний: перевірте інтернет.{items.length ? ' Показуємо збережену копію.' : ' Моди з файлів .hudmod можна встановлювати й так.'}</span><button className="btn-2" disabled={loading} onClick={retry}><Icon n="sync" />Спробувати ще раз</button></p>}
      {shown.length ? <section className="grid md:grid-cols-2 lg:grid-cols-3 gap-gutter-lg">{shown.map((m) => (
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

export function ModPage({ m, inst, running, say, changed }: { m: Mod; inst: Inst; running: boolean; say: Say; changed: () => void }) {
  const [show, setShow] = useState(!!m.installed);
  const tex = Object.keys(m.files).filter((f) => f.includes('/')).map((f) => f.split('/')[1]);
  return (
    <main className="flex flex-col gap-gutter-lg">
      <Head over={category(m.category).toUpperCase()} note={weaponName(m.weapon).toUpperCase()} title={m.name} text={`Автор: ${m.author}`} />
      <section className="grid lg:grid-cols-12 gap-gutter-lg items-start">
        <article className="card lg:col-span-8 flex flex-col gap-gutter-md p-gutter-lg min-h-[460px]">
          <header className="flex items-center justify-between"><h2 className="font-headline text-headline-md">Перегляд</h2>{show && <span className="mono">Крутіть мишею, наближуйте коліщатком</span>}</header>
          {show ? <Preview id={m.id} rev={0} load={api.modScene} /> : <div className="relative flex-1 min-h-[340px] rounded-md overflow-hidden border border-outline-variant/40"><Cover m={m} className="absolute inset-0 w-full h-full" /><button className="btn-2 absolute bottom-4 left-1/2 -translate-x-1/2 !bg-surface-container-high" onClick={() => setShow(true)}><Icon n="box" />Показати у 3D, завантажить {mb(m.size)}</button></div>}
        </article>
        <div className="lg:col-span-4 flex flex-col gap-gutter-lg">
          <article className="card relative flex flex-col gap-gutter-md p-gutter-lg !border-primary/50 glow"><Ticks />
            <h2 className="font-headline text-headline-md">{state(m) === 'new' ? 'Встановити в один клік' : state(m) === 'update' ? `Є версія ${m.version}` : 'Мод у вашій бібліотеці'}</h2>
            <p className="text-on-surface-variant">{running ? 'Щоб змінювати моди, закрийте гру та OpenIV.' : state(m) === 'new' ? '«Додати» лише збереже мод у «Моїх модах». Увімкнути його можна пізніше.' : 'Повернути оригінальні файли можна будь-коли.'}</p>
            <div className="flex flex-wrap gap-gutter-sm"><InstallButton m={m} inst={inst} running={running} />{m.installed && m.enabled && <button className="btn-2" disabled={running || !!inst.busy} onClick={() => api.toggleMod(m.id, false).then(changed).catch((e) => say(String(e), true))}>Вимкнути</button>}</div>
          </article>
          <article className="card flex flex-col gap-gutter-md p-gutter-lg"><h2 className="font-headline text-headline-md">Про мод</h2>{m.description && <p className="whitespace-pre-line break-words">{m.description}</p>}
            <dl className="grid grid-cols-[92px_minmax(0,1fr)] gap-y-gutter-sm"><dt className="text-outline">Версія</dt><dd>{m.version}</dd><dt className="text-outline">Зброя</dt><dd>{weaponName(m.weapon)}</dd><dt className="text-outline">Гра</dt><dd>GTA V Legacy</dd><dt className="text-outline">Файли</dt><dd className="font-mono text-mono-sm break-all pt-1">{tex.map((t) => <span key={t} className="block">{t}</span>)}</dd><dt className="text-outline">Правила</dt><dd className="text-warning">Кожен сервер має свої. Перевірте, чи дозволено цей мод.</dd></dl></article>
        </div>
      </section>
    </main>
  );
}

export function MyMods({ mods, latest, inst, running, say, changed, open: go, catalog }: { mods: Mod[]; latest: Mod[]; inst: Inst; running: boolean; say: Say; changed: () => void; open: (id: string) => void; catalog: () => void }) {
  const [busy, setBusy] = useState(false);
  const [drop, setDrop] = useState<Mod | null>(null);
  const [all, setAll] = useState(false);
  const act = async (f: () => Promise<unknown>, ok: string) => { setBusy(true); try { await f(); say(ok); } catch (e) { say(String(e), true); } setBusy(false); changed(); };
  const lock = running || busy || !!inst.busy;
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="LIBRARY" note={`УВІМКНЕНО: ${mods.filter((m) => m.enabled).length}`} title="Мої моди" text="Моди нижче в списку лежать поверх попередніх. Вимкнений мод залишається в бібліотеці." />
        <div className="flex gap-gutter-sm"><button className="btn-2" disabled={lock} onClick={() => setAll(true)}><Icon n="history" />Повернути оригінальну гру</button><button className="btn-1" disabled={lock} onClick={() => void inst.pick()}><Icon n="folder" />Встановити з файлу</button></div></section>
      {running && <p className="text-warning">Гра або OpenIV запущені. Щоб змінювати моди, закрийте їх.</p>}
      {mods.length ? <section className="card flex flex-col divide-y divide-outline-variant/40 px-gutter-lg">{mods.map((m) => { const up = latest.find((x) => x.id === m.id && newer(x.version, m.version)); return (
        <div key={m.id} className="flex flex-wrap items-center justify-between gap-gutter-md py-gutter-md">
          <button className="flex items-center gap-gutter-md text-left min-w-0 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" onClick={() => go(m.id)}><Cover m={m} className="w-24 h-14 rounded-sm border border-outline-variant/60 shrink-0" /><span className="min-w-0"><span className="block font-headline text-title-md break-words">{m.name}</span><span className="mono">v{m.version} · {category(m.category)} · {m.author}</span></span></button>
          <div className="flex items-center gap-gutter-md">
            {up && <button className="btn-1 !text-label-sm !px-gutter-md" disabled={lock} onClick={() => void inst.run({ id: m.id })}>Оновити до {up.version}</button>}
            <label className="flex items-center gap-gutter-sm cursor-pointer w-28"><input type="checkbox" className="check" disabled={lock} checked={m.enabled} onChange={(e) => { const on = e.target.checked; void act(() => api.toggleMod(m.id, on), `${m.name}: ${on ? 'увімкнено' : 'вимкнено'}`); }} /><span className={m.enabled ? 'text-success' : 'text-outline'}>{m.enabled ? 'Увімкнено' : 'Вимкнено'}</span></label>
            <button className="btn-2 !px-2 hover:!border-error hover:!text-error" disabled={lock} aria-label={`Видалити ${m.name}`} onClick={() => setDrop(m)}><Icon n="delete" /></button>
          </div>
        </div>); })}</section>
        : <section className="card relative flex flex-col items-center gap-gutter-md py-section text-center"><Ticks /><Icon n="box" className="text-[36px] text-primary" /><h2 className="font-headline text-headline-lg">Тут будуть ваші моди</h2><p className="text-on-surface-variant">Додайте мод із каталогу або встановіть файл .hudmod.</p><button className="btn-1" onClick={catalog}>До каталогу</button></section>}
      {drop && <Modal title={`Видалити ${drop.name}?`} onClose={() => setDrop(null)}><p>HUD+ поверне в грі попередні текстури й видалить файли мода.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDrop(null)}>Скасувати</button><button className="btn-1" onClick={() => { const m = drop; setDrop(null); void act(() => api.removeMod(m.id), `${m.name}: видалено`); }}>Видалити мод</button></div></Modal>}
      {all && <Modal title="Повернути оригінальну гру?" onClose={() => setAll(false)}><p>Усі змінені архіви стануть такими, якими були до HUD+. Моди вимкнуться, а автовставка в проєктах зупиниться. Редукси повернуться в бібліотеку HUD+. Файли модів, проєктів і редуксів залишаться.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setAll(false)}>Скасувати</button><button className="btn-1" onClick={() => { setAll(false); void act(() => api.restoreGame(), 'Оригінальні файли гри повернуто'); }}>Повернути гру</button></div></Modal>}
    </main>
  );
}
