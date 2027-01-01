import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, fileName, mb, role, weaponName, type Change, type Gun, type Index, type Job, type Redux, type Tex, type Needs } from './api';
import { ManyButton, Picked, type useInstall } from './Mods';
import { boneOf, bySection, fullName, isPart, usersOf } from './parts';
import { BatchDialog, SwapDialog, batchesOf, within, type Batch } from './Batch';
import type { Builds } from './Build';
import { kindOf, KINDS, mapTile, type Kind } from './kinds';
import { Preview, type Shoot } from './Preview';
import { Head, Icon, Modal, Tick, Ticks, type Back, wholeCard } from './ui';

type Say = (m: string, bad?: boolean) => void;
const PLACE: Record<Redux['place'], string> = { library: 'У бібліотеці', game: 'Стоїть у грі', live: 'Файл гри' };
const PROBLEM: Record<Exclude<Redux['problem'], ''>, string> = {
  covered: 'Зараз замість цього файлу в грі стоїть інший редукс. Приберіть його з гри, щоб відкрити цей.',
  replaced: 'Гра оновилася й повернула власний файл. Редукс уже не діє, тож його можна прибрати зі списку.',
  outdated: 'Гра оновилася після встановлення редуксу. Старий файл HUD+ не поверне, бо він може зламати гру. Перевірте файли гри у Steam, Epic або Rockstar Launcher, а тоді приберіть редукс зі списку.',
  missing: 'Файл не знайдено. Перевірте файли гри або додайте редукс ще раз.',
};

export function useReduxes(say: Say, page: string, go: (p: string) => void, mod: (path: string) => void, moved: () => void, running: boolean, queue: Job[]) {
  const [all, setAll] = useState<{ b: Batch; skipped: string[] } | null>(null);
  const [placed, setPlaced] = useState<string[]>([]);
  const [swap, setSwap] = useState<Batch | null>(null);
  const [undo, setUndo] = useState<Batch | null>(null);
  const [list, setList] = useState<Redux[]>([]);
  const [busy, setBusy] = useState('');
  const [pct, setPct] = useState(0);
  const [lack, setLack] = useState<{ r: Redux; dlc: string[] } | null>(null);
  const [drop, setDrop] = useState<Redux | null>(null);
  const [made, setMade] = useState<{ path: string; name: string } | null>(null);
  const [hover, setHover] = useState(false);
  const load = useCallback(() => Promise.all([api.reduxes().then(setList), api.batches().then(setPlaced)]).catch((e) => say(String(e), true)), [say]);
  useEffect(() => { if (page.startsWith('redux')) void load(); }, [page, load]);
  // Черга виконалася або щось змінили деінде: оновлюємо картки.
  useEffect(() => { const off = listen('projects', () => void load()); return () => { void off.then((f) => f()); }; }, [load]);
  useEffect(() => { const off = listen<number>('redux-progress', (e) => setPct(e.payload)); return () => { void off.then((f) => f()); }; }, []);
  const act = async (id: string, go: () => Promise<string>) => { setBusy(id); setPct(0); try { const m = await go(); if (m) say(m); } catch (e) { say(String(e), true); } setBusy(''); await load(); };
  const install = (r: Redux, force = false) => act(r.id, async () => { setLack(null); const { lack: dlc, queued } = await api.reduxSwitch(r.id, true, force); if (dlc.length) { setLack({ r, dlc }); return ''; } moved(); return queued ? `${r.name}: стане, щойно закриєте гру` : `${r.name}: стоїть у грі, попередній файл збережено`; });
  const uninstall = (r: Redux) => act(r.id, async () => { const { queued } = await api.reduxSwitch(r.id, false); moved(); return queued ? `${r.name}: прибереться, щойно закриєте гру` : `${r.name}: прибрано з гри, попередній файл повернуто`; });
  const remove = (r: Redux) => act(r.id, async () => { setDrop(null); await api.reduxRemove(r.id); moved(); return `${r.name}: прибрано`; });
  /** Один доданий запис одразу відкриваємо. */
  const bring = async (paths: string[], name = '') => {
    setBusy('new');
    setPct(0);
    let ids: string[] = [], skipped: string[] = [], err = '';
    try { ({ ids, skipped } = await api.reduxAdd(paths, name)); } catch (e) { err = String(e); }
    setBusy('');
    await load();
    if (err) say(err, true); else say(`Додано: ${ids.length}${skipped.length ? `. Пропущено: ${skipped.slice(0, 3).join(', ')}${skipped.length > 3 ? '…' : ''}` : ''}`);
    if (err) return;
    if (ids.length === 1) go('redux:' + ids[0]);
    const mine = (await api.reduxes().catch(() => [])).filter((r) => ids.includes(r.id) && r.place !== 'live');
    if (mine.length) setAll({ b: batchesOf(mine)[0], skipped });
  };
  const pickDir = async () => { const f = await open({ directory: true }); if (f) setMade({ path: f, name: '' }); };
  const pick = async () => { const f = await open({ multiple: true, filters: [{ name: 'Редукс або ган-пак', extensions: ['rpf', 'zip', 'rar', '7z', 'oiv', 'ytd', 'ydr'] }] }); if (f?.length === 1) setMade({ path: f[0], name: '' }); else if (f?.length) await bring(f); };
  const add = () => { const m = made!; setMade(null); void bring([m.path], m.name); };
  // Перетягування працює всюди, крім проєкту: там своє, для текстур.
  const free = useRef(true);
  free.current = !busy && ['catalog', 'mods', 'reduxes', 'projects', 'settings'].some((p) => p === page) || (!busy && /^(redux|pack|mod):/.test(page));
  const take = useRef(bring);
  take.current = bring;
  const give = useRef(mod);
  give.current = mod;
  useEffect(() => {
    const off = getCurrentWebview().onDragDropEvent((e) => {
      const t = e.payload.type;
      setHover(free.current && (t === 'enter' || t === 'over'));
      if (t !== 'drop' || !free.current) return;
      const all = e.payload.type === 'drop' ? e.payload.paths : [];
      const mods = all.filter((p) => /\.hud(mod|pack)$/i.test(p)), packs = all.filter((p) => !/\.hud(mod|pack)$/i.test(p));
      if (packs.length) { go('reduxes'); void take.current(packs); } else if (mods.length) give.current(mods[0]);
    });
    return () => { void off.then((f) => f()); };
  }, [go]);
  const undoAll = (b: Batch) => act(b.key, async () => { setUndo(null); const later = await api.undoAll(b.key); moved(); return later ? `${b.name}: відкотиться, щойно закриєте гру` : `${b.name}: відкочено, файли гри повернуто`; });
  const dialog = (
    <>
      {all && <BatchDialog b={all.b} skipped={all.skipped} running={running} say={say} onClose={() => setAll(null)} done={() => setAll(null)} moved={async () => { await load(); moved(); }} />}
      {swap && <SwapDialog b={swap} running={running} say={say} onClose={() => setSwap(null)} moved={async () => { await load(); moved(); }} />}
      {undo && <Modal title={`Відкотити ${undo.name}?`} onClose={() => setUndo(null)}><p>HUD+ прибере з гри все, що поставили разом із цього редуксу, і поверне попередні файли. Сам редукс залишиться тут, його можна буде поставити знову.</p><p className="text-on-surface-variant">Якщо ви змінювали в цих скінах силу світіння, вона скинеться.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setUndo(null)}>Скасувати</button><button className="btn-1" onClick={() => void undoAll(undo)}>Відкотити</button></div></Modal>}
      {made && <Modal title="Додати редукс або ган-пак" onClose={() => setMade(null)}>
        <p className="mono break-all">{made.path}</p>
        <label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва<input autoFocus className="field" maxLength={60} placeholder={fileName(made.path)} value={made.name} onChange={(e) => setMade({ ...made, name: e.target.value })} onKeyDown={(e) => { if (e.key === 'Enter') add(); }} /></label>
        <p className="text-on-surface-variant">Завантажений файл HUD+ не змінює: працюватиме з власною копією, їй потрібно стільки ж місця на диску. Архів розпакується сам. Файл .rpf із папки гри відкриється без копіювання.</p>
        <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setMade(null)}>Скасувати</button><button className="btn-1" onClick={add}>Додати</button></div>
      </Modal>}
      {lack && <Modal title="Редукс може бути для старішої гри" onClose={() => setLack(null)}>
        <p>У файлі гри є доповнення, яких у редуксі немає ({lack.dlc.length}): <span className="mono">{lack.dlc.slice(0, 8).join(', ')}{lack.dlc.length > 8 ? '…' : ''}</span>. Гра з ним може не запуститися.</p>
        <p className="text-on-surface-variant">Попередній файл HUD+ збереже, тож редукс можна буде прибрати.</p>
        <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setLack(null)}>Не встановлювати</button><button className="btn-1" onClick={() => void install(lack.r, true)}>Усе одно встановити</button></div>
      </Modal>}
      {drop && <Modal title={`Прибрати ${drop.name}?`} onClose={() => setDrop(null)}>
        <p>{drop.place === 'live' ? 'Файл гри та зміни в ньому залишаться. Він лише зникне зі списку.' : drop.place === 'game' && drop.problem ? 'Файл у грі залишиться як є. HUD+ видалить застарілий бекап, який уже не підходить до цієї версії гри. Спершу перевірте файли гри в її лаунчері.' : `${drop.place === 'game' ? 'HUD+ поверне попередній файл гри та' : 'HUD+'} видалить свою копію (${mb(drop.size)}) разом із вашими змінами в ній. Повернути їх не можна. Файл, який ви завантажували, залишиться.`}</p>
        <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDrop(null)}>Скасувати</button><button className="btn-1" onClick={() => void remove(drop)}>{drop.place === 'live' ? 'Прибрати зі списку' : 'Видалити'}</button></div>
      </Modal>}
    </>
  );
  return { queue, swap: setSwap, unqueue: (kind: 'batch' | 'redux', id: string) => act(id, async () => { await api.clearQueue(kind, id); moved(); return ''; }), placed, every: (b: Batch) => setAll({ b, skipped: [] }), undoAll: setUndo, list, hover, busy, pct, load, install, uninstall, pick, pickDir, drop: setDrop, dialog, target: (r: Redux, t: string) => act(r.id, async () => { await api.reduxTarget(r.id, t); return ''; }) };
}
type Red = ReturnType<typeof useReduxes>;

const Waits = ({ text, busy, stop }: { text: string; busy: boolean; stop: () => void }) => <span className="flex flex-wrap items-center justify-end gap-gutter-sm"><span className="text-body-sm text-warning">{text} після виходу з гри</span><button className="btn-2" disabled={busy} onClick={stop}>Скасувати</button></span>;
function Actions({ r, red, running }: { r: Redux; red: Red; running: boolean }) {
  const lock = !!red.busy;
  const tip = running ? 'Зробиться, щойно закриєте гру' : undefined;
  if (red.busy === r.id) return <button className="btn-1 !text-label-sm" disabled>Зачекайте…</button>;
  const wait = red.queue.find((q) => q.kind === 'redux' && q.id === r.id);
  if (wait) return <Waits text={wait.action === 'off' ? 'Прибереться' : 'Стане'} busy={lock} stop={() => red.unqueue('redux', r.id)} />;
  if (r.problem || r.place === 'live') return null;
  if (r.place === 'game') return <button className="btn-2" disabled={lock} title={tip} onClick={() => void red.uninstall(r)}><Icon n="history" />Прибрати з гри</button>;
  return r.options.length ? <button className="btn-1 !text-label-sm" disabled={lock || !r.target} title={r.target ? tip : 'Спершу оберіть файл гри'} onClick={() => void red.install(r)}><Icon n="download" />Встановити весь файл</button> : null;
}
/** Поставити чи прибрати все, що додали разом. */
function All({ b, red, running }: { b: Batch; red: Red; running: boolean }) {
  if (red.busy === b.key) return <button className="btn-1 !text-label-sm" disabled>Зачекайте…</button>;
  const wait = red.queue.find((q) => q.kind === 'batch' && q.id === b.key);
  if (wait) return <Waits text={wait.action === 'off' ? 'Відкотиться' : wait.action === 'swap' ? 'Варіант зміниться' : 'Стане'} busy={!!red.busy} stop={() => red.unqueue('batch', b.key)} />;
  if (b.list.every((r) => r.place === 'live' || r.problem)) return null;
  if (red.placed.includes(b.key)) return <span className="flex flex-wrap justify-end gap-gutter-sm">{b.list.some((r) => r.place === 'library' && !r.target && r.on > 0) && <button className="btn-2" disabled={!!red.busy} onClick={() => red.swap(b)}>Змінити варіант</button>}<button className="btn-2" disabled={!!red.busy} title={running ? 'Відкотиться, щойно закриєте гру' : undefined} onClick={() => red.undoAll(b)}><Icon n="history" />Відкотити цей редукс</button></span>;
  return <button className="btn-1 !text-label-sm" disabled={!!red.busy} onClick={() => red.every(b)}><Icon n="download" />Поставити все одразу</button>;
}
function Target({ r, red }: { r: Redux; red: Red }) {
  if (r.place !== 'library' || r.options.length < 2) return <span className="mono break-all">{r.target || 'Стає в гру окремими скінами'}</span>;
  return <select aria-label="Який файл гри замінити" className="field !py-1.5 font-mono !text-mono-sm" value={r.target} onChange={(e) => void red.target(r, e.target.value)}><option value="" disabled>Який файл гри замінити?</option>{r.options.map((o) => <option key={o}>{o}</option>)}</select>;
}

export function ReduxList({ red, running, open: go }: { red: Red; running: boolean; open: (id: string) => void }) {
  const adding = red.busy === 'new';
  const add = <div className="flex flex-wrap justify-center gap-gutter-sm"><button className="btn-2" disabled={!!red.busy} onClick={() => void red.pickDir()}><Icon n="folder" />Додати папку</button><button className="btn-1" disabled={!!red.busy} onClick={() => void red.pick()}><Icon n="add" />{adding ? (red.pct ? `Копіюємо ${red.pct}%` : 'Розбираємо…') : 'Додати файли'}</button></div>;
  const card = (r: Redux, solo: boolean) => (
        <article key={r.id} {...(red.busy || r.problem === 'covered' || r.problem === 'missing' ? {} : wholeCard(() => go(r.id)))} className={`card flex flex-col justify-between gap-gutter-md p-gutter-lg cursor-pointer hover:border-primary/50 transition-colors ${r.place === 'game' || r.on ? '!border-primary/50 glow' : ''}`}>
          <div className="flex flex-col gap-gutter-sm"><div className="flex items-start justify-between gap-gutter-md"><h2 className="font-headline text-headline-md break-words min-w-0">{solo ? r.name : within(r.name, r.set)}</h2><span className={`shrink-0 px-gutter-sm py-gutter-xs rounded-full border font-mono text-mono-sm ${r.place === 'library' && !r.on ? 'border-outline-variant text-on-surface-variant' : 'bg-primary-container border-primary/40 text-on-primary-container'}`}>{r.place === 'library' && r.on ? `У грі: ${r.on}` : PLACE[r.place]}</span></div>
            <span className="mono">{r.file} · {mb(r.size)} · змін: {r.changes}</span><Target r={r} red={red} />
            {r.problem && <p className="text-warning text-body-sm">{PROBLEM[r.problem]}</p>}</div>
          <footer className="flex items-center justify-between gap-gutter-sm pt-gutter-md border-t border-outline-variant/40"><button className="btn-2 !px-2" disabled={!!red.busy} aria-label={`Прибрати ${r.name}`} onClick={() => red.drop(r)}><Icon n="delete" /></button><span className="flex flex-wrap justify-end gap-gutter-sm">{solo && (red.placed.includes(r.batch) || r.place === 'library') ? <All b={{ key: r.batch, name: r.set, list: [r] }} red={red} running={running} /> : <Actions r={r} red={red} running={running} />}<button className="btn-2" disabled={!!red.busy || r.problem === 'covered' || r.problem === 'missing'} onClick={() => go(r.id)}><Icon n="folder" />Відкрити</button></span></footer>
        </article>);
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="REDUX" note={`ФАЙЛІВ: ${red.list.length}`} title="Редукси та ган-паки" text="Перетягніть у вікно папку, архів або файли. HUD+ усе розбере й покаже кожен скін." />{!!red.list.length && add}</section>
      {adding && <div role="progressbar" aria-valuenow={red.pct} aria-valuemin={0} aria-valuemax={100} className="w-full h-1.5 rounded-full bg-outline-variant overflow-hidden"><div className="h-full bg-primary transition-[width]" style={{ width: `${red.pct}%` }} /></div>}
      {red.list.length ? <>{batchesOf(red.list).filter((b) => b.list.length > 1).map((b) => (
        <section key={b.key} aria-label={`Набір ${b.name}`} className="flex flex-col gap-gutter-md rounded-xl border border-outline-variant/60 p-gutter-md">
          <header className="flex flex-wrap items-center justify-between gap-gutter-md px-gutter-sm"><div className="min-w-0"><h2 className="font-headline text-headline-md break-words">{b.name}</h2><span className="mono">Додано разом: {b.list.length}</span></div><All b={b} red={red} running={running} /></header>
          <div className="grid md:grid-cols-2 gap-gutter-md">{b.list.map((r) => card(r, false))}</div>
        </section>))}
        <section className="grid md:grid-cols-2 gap-gutter-lg empty:hidden">{batchesOf(red.list).filter((b) => b.list.length === 1).map((b) => card(b.list[0], true))}</section></>
        : <section className="card relative flex flex-col items-center gap-gutter-md py-section px-gutter-lg text-center"><Ticks /><Icon n="layers" className="text-[36px] text-primary" /><h2 className="font-headline text-headline-lg">Перетягніть сюди редукс або ган-пак</h2><p className="text-on-surface-variant max-w-lg text-balance">Підійде папка на кшталт patchday8ng, .rpf, ZIP, RAR, 7z або окремі .ytd. Якщо редукс уже стоїть у грі, виберіть update.rpf у її папці: копіювати його не доведеться.</p>{add}</section>}
    </main>
  );
}

type Item = { archive: string; path: string; size: number };
type Tab = 'guns' | 'tex' | 'files' | (string & {});
const MAX = 200;

export function ReduxScreen({ back: leave, col, r, red, inst, running, say, changed, project }: { back: Back; col: Builds; r: Redux; red: Red; inst: ReturnType<typeof useInstall>; running: boolean; say: Say; changed: () => void; project: (id: string) => void }) {
  const [x, setX] = useState<Index | null>(null);
  const [err, setErr] = useState('');
  const [tab, setTab] = useState<Tab>('guns');
  const [q, setQ] = useState('');
  const [gun, setGun] = useState<Gun | null>(null);
  const [item, setItem] = useState<Item | null>(null);
  const [changes, setChanges] = useState<Change[]>([]);
  const [rev, setRev] = useState(0);
  const [undo, setUndo] = useState(false);
  const [busy, setBusy] = useState(false);
  const [every, setEvery] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [shut, setShut] = useState<Set<string>>(new Set(['Обвіси']));
  // Обвіси вибраної зброї, які ставити й показувати разом із нею.
  const [off, setOff] = useState<Set<string>>(new Set());
  const shoot = useRef<Shoot | null>(null);
  const fail = useCallback((e: unknown) => say(String(e), true), [say]);
  const lock = busy || !!red.busy || (r.place !== 'library' && running);
  useEffect(() => {
    api.reduxIndex(r.id).then((i) => { setX(i); setTab((t) => (t !== 'guns' || i.weapons.length ? t : KINDS.find((k) => i.files.some(([a, p]) => kindOf(i.archives[a], p) === k.id))?.id ?? 'tex')); setGun((g) => g ?? i.weapons.find((w) => !isPart(w.name)) ?? i.weapons[0] ?? null); }).catch((e) => setErr(String(e)));
  }, [r.id, r.place]);
  useEffect(() => { api.reduxChanges(r.id).then(setChanges).catch(() => {}); }, [r.id, r.place, rev]);

  const items = useMemo(() => (x?.files ?? []).map(([a, path, size]) => ({ archive: x!.archives[a], path, size })), [x]);
  // Розділи: мінікарта, приціл, погода тощо. Показуємо лише ті, що є в цьому файлі.
  const kinds = useMemo(() => { const m = new Map<string, Item[]>(); for (const i of items) { const k = kindOf(i.archive, i.path); if (k) m.set(k, [...(m.get(k) ?? []), i]); } return m; }, [items]);
  const kind = KINDS.find((k) => k.id === tab);
  const isTex = (i: Item) => /\.(ytd|png|jpe?g)$/i.test(i.path);
  const nTex = useMemo(() => items.filter(isTex).length, [items]);
  const needle = q.trim().toLowerCase();
  const found = useMemo(() => (kinds.get(tab) ?? items.filter((i) => isTex(i) === (tab === 'tex'))).filter((i) => `${i.archive}/${i.path}`.toLowerCase().includes(needle)).sort((a, b) => (kinds.has(tab) ? +isTex(b) - +isTex(a) : 0)), [items, kinds, tab, needle]);
  const guns = (x?.weapons ?? []).filter((g) => `${g.name} ${fullName(g.name)} ${x!.archives[g.archive]} ${g.dir}`.toLowerCase().includes(needle));

  const change = async (i: Item, w: { texture?: string; from?: string; text?: string }) => {
    setBusy(true);
    try { await api.reduxReplace(r.id, i.archive, i.path, w); say(`${w.texture ?? fileName(i.path)}: змінено`); setRev((n) => n + 1); void red.load(); } catch (e) { fail(e); }
    setBusy(false);
  };
  const back = async (all: boolean) => { setUndo(false); setBusy(true); try { const n = await api.reduxUndo(r.id, all); say(n ? 'Зміни скасовано' : 'Змін немає'); setRev((v) => v + 1); void red.load(); } catch (e) { fail(e); } setBusy(false); };
  const skin = async (g: Gun) => {
    setBusy(true);
    try { const p = await api.reduxProject(r.id, x!.archives[g.archive], g.name, `${r.name}: ${weaponName(g.name)}`); project(p.id); } catch (e) { fail(e); setBusy(false); }
  };
  // Один і той самий ствол у різних папках пака: це варіанти, тому всі разом не поставити.
  const twins = new Set(x?.weapons.map((g) => g.name)).size !== x?.weapons.length;
  const title = (g: Gun) => `${fullName(g.name)}${g.dir && twins ? ` (${fileName(g.dir)})` : ''}`;
  const key = (g: Gun) => `${g.archive}|${g.dir}|${g.name}`;
  /** Обвіси й варіанти оздоблення з того самого місця пака. */
  const partsOf = (g: Gun) => (x?.weapons ?? []).filter((p) => p !== g && p.archive === g.archive && p.dir === g.dir && boneOf(g.name, p.name));
  const parts = gun ? partsOf(gun) : [];
  const chosen = parts.filter((p) => !off.has(p.name));
  const put = async (list: Gun[], on: boolean) => {
    setEvery(false); setBusy(true);
    try {
      const src = [];
      for (const g of list) src.push({ path: await api.reduxMod(r.id, x!.archives[g.archive], g.dir, g.name, title(g), g === gun ? (shoot.current?.() ?? null) : null) });
      await inst.many(src, on);
      setPicked(new Set());
      changed();
    } catch (e) { fail(e); }
    setBusy(false);
  };
  /** Кладе скіни пака в бібліотеку вимкненими й додає їх у власний редукс. */
  const collect = (list: Gun[]) => col.collect(async () => {
    const src = [];
    for (const g of list) src.push({ path: await api.reduxMod(r.id, x!.archives[g.archive], g.dir, g.name, title(g), g === gun ? (shoot.current?.() ?? null) : null) });
    const m = await api.put(src, false);
    setPicked(new Set());
    return { parts: m.ids.map((i) => 'mod:' + i), note: m.failed.length ? `Не вдалося: ${m.failed.slice(0, 3).join('; ')}` : undefined };
  });
  const flip = (ids: string[], on: boolean) => setPicked((p) => { const n = new Set(p); for (const i of ids) if (on) n.add(i); else n.delete(i); return n; });
  const chip = (k: Tab, t: string, n: number) => <button key={k} aria-pressed={tab === k} onClick={() => { setTab(k); setItem(null); }} className={`btn px-gutter-md py-1.5 !rounded-full text-label-sm border ${tab === k ? 'bg-primary-container border-primary/60 text-on-primary-container' : 'bg-surface-container-high/80 border-outline-variant text-on-surface-variant hover:border-primary/50'}`}>{t} ({n})</button>;
  const line = (key: string, on: boolean, go: () => void, a: ReactNode, b: string) => <button key={key} aria-pressed={on} onClick={go} className={`flex flex-col items-start px-gutter-md py-gutter-sm rounded-md border text-left min-w-0 ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/50 hover:border-primary/50'}`}><span className="font-label text-label-lg break-all">{a}</span><span className="mono break-words max-w-full">{b}</span></button>;
  const scene = useCallback((id: string) => { const [a, d, w, e] = id.split('|'); return api.reduxScene(r.id, a, d, w, e ? e.split(',').map((v) => v.split(':') as [string, string]) : []); }, [r.id]);
  // На одному кріпленні показуємо один обвіс, а камуфляжі не накладаємо.
  const worn = new Map<string, string>();
  for (const p of chosen) { const b = boneOf(gun!.name, p.name)!; if (b !== 'gun_root' && !worn.has(b)) worn.set(b, p.name); }
  const look = gun ? `${x!.archives[gun.archive]}|${gun.dir}|${gun.name}|${[...worn].map(([b, n]) => `${n}:${b}`).join(',')}` : '';
  // Варіанти й обвіси, чия зброя теж у паку, не засмічують список: вони видні в самій зброї.
  const nested = new Set((x?.weapons ?? []).filter((g) => !isPart(g.name)).flatMap((g) => partsOf(g)).filter((p) => !p.name.startsWith('w_at_')).map(key));
  const listed = needle ? guns : guns.filter((g) => !nested.has(key(g)));
  const canPut = r.place === 'library';
  const row = (g: Gun) => { const n = isPart(g.name) ? 0 : partsOf(g).length, on = gun && key(g) === key(gun); return (
    <div key={key(g)} className={`flex items-center rounded-md border min-w-0 ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/50 hover:border-primary/50'}`}>
      {canPut && <span className="pl-gutter-md flex"><Tick on={picked.has(key(g))} set={(v) => flip([key(g)], v)} label={`Вибрати ${title(g)}`} /></span>}
      <button aria-pressed={!!on} onClick={() => { setGun(g); setOff(new Set()); }} className="flex-1 min-w-0 flex flex-col items-start px-gutter-md py-gutter-sm text-left"><span className="font-label text-label-lg break-words max-w-full">{isPart(g.name) ? weaponName(g.name) : title(g)}</span><span className="mono break-all">{[isPart(g.name) ? g.name.replace(/^w_(at_)?/, '') : g.dir && !twins ? g.dir : '', n ? `обвісів: ${n}` : ''].filter(Boolean).join(' · ') || (g.model ? 'модель і текстури' : 'текстури')}</span></button>
    </div>); };

  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head back={leave} title={r.name} text={`${PLACE[r.place]}. ${r.file}, ${mb(r.size)}${r.target ? `. Місце в грі: ${r.target}` : ''}`} /><div className="flex flex-wrap gap-gutter-sm">{canPut && !twins && (x?.weapons.length ?? 0) > 1 && <button className="btn-2" disabled={busy || !!inst.busy || !!red.busy} title={running ? 'Застосується, щойно закриєте гру' : undefined} onClick={() => setEvery(true)}><Icon n="layers" />{`Поставити всі скіни (${x!.weapons.length})`}</button>}<Actions r={r} red={red} running={running} /></div></section>
      {r.problem && <p className="card !border-warning/50 p-gutter-md">{PROBLEM[r.problem]}</p>}
      {err ? <p role="alert" className="card !border-error/50 p-gutter-lg text-error break-words">{err}</p> : !x ? <p className="py-section text-center text-on-surface-variant">Розбираємо на файли…</p> : (
        <>
          <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md">
            <div role="group" aria-label="Що показати" className="flex flex-wrap gap-gutter-sm">{(!!x.weapons.length || !kinds.size) && chip('guns', 'Зброя', x.weapons.length)}{KINDS.filter((k) => kinds.has(k.id)).map((k) => chip(k.id, k.name, kinds.get(k.id)!.length))}{chip('tex', kinds.size ? 'Усі текстури' : 'Текстури', nTex)}{chip('files', 'Інші файли', items.length - nTex)}</div>
            <div className="relative w-full md:w-80"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук у файлі" className="field !pl-10" placeholder={tab === 'files' ? 'Наприклад, visualsettings' : 'Назва або архів'} value={q} onChange={(e) => setQ(e.target.value)} /></div>
          </section>
          {!!x.locked.length && <section role="alert" className="card !border-warning/50 flex flex-col gap-gutter-xs p-gutter-md"><h2 className="font-label text-label-lg text-warning">Не вдалося прочитати вкладених архівів: {x.locked.length}</h2>{x.locked.slice(0, 6).map((l) => <p key={l.path} className="text-body-sm break-words select-text"><span className="mono">{l.path}</span>: {l.why}</p>)}</section>}
          <section className="grid lg:grid-cols-12 gap-gutter-lg items-start">
            <article className="card lg:col-span-4 flex flex-col gap-gutter-xs p-gutter-md h-[620px] overflow-y-auto">
              {tab === 'guns' ? bySection(listed, (g) => g.name).map(([t, l], _, all) => { const open = !!needle || all.length === 1 || !shut.has(t), ids = l.map(key); return (
                <section key={t} className="flex flex-col gap-gutter-xs pb-gutter-sm">
                  <header className="flex items-center gap-gutter-sm py-gutter-xs">{canPut && <span className="pl-gutter-md flex"><Tick on={ids.every((i) => picked.has(i))} set={(v) => flip(ids, v)} label={`Вибрати всі: ${t}`} /></span>}<button aria-expanded={open} className="flex-1 flex items-center justify-between gap-gutter-sm text-left px-gutter-xs" onClick={() => setShut((v) => { const n = new Set(v); if (!n.delete(t)) n.add(t); return n; })}><span className="font-headline text-title-md">{t} <span className="mono">{l.length}</span></span><Icon n="down" className={`text-headline-md text-outline transition-transform ${open ? '' : '-rotate-90'}`} /></button></header>
                  {open && l.map(row)}
                </section>); })
                : found.slice(0, MAX).map((i) => line(`${i.archive}|${i.path}`, item?.path === i.path && item.archive === i.archive, () => setItem(i), fileName(i.path), `${i.archive || i.path} · ${mb(i.size)}`))}
              {tab !== 'guns' && found.length > MAX && <p className="p-gutter-sm text-body-sm text-on-surface-variant">Показано {MAX} із {found.length}. Уточніть пошук.</p>}
              {!(tab === 'guns' ? guns : found).length && <p className="m-auto p-gutter-md text-center text-on-surface-variant">{needle ? 'Нічого не знайдено.' : tab === 'guns' ? 'Текстур зброї тут немає.' : 'Таких файлів немає.'}</p>}
            </article>
            <article className="card lg:col-span-8 flex flex-col gap-gutter-md p-gutter-lg min-h-[620px]">
              {tab === 'guns' ? (gun ? <>
                <header className="flex flex-wrap items-center justify-between gap-gutter-md"><h2 className="font-headline text-headline-md">{title(gun)}</h2><div className="flex flex-wrap gap-gutter-sm">
                  {gun.files.some((f) => /\.ytd$/i.test(f)) && <button className="btn-2" disabled={busy} onClick={() => void skin(gun)}><Icon n="add" />Зробити свій скін</button>}
                  <button className="btn-2" disabled={busy || !!inst.busy} title="Додати цю зброю у власний редукс" onClick={() => collect([gun, ...chosen])}><Icon n="layers" />В мій редукс</button>
                  {canPut && <><button className="btn-2" disabled={busy || !!inst.busy} title="Зберегти вимкненим, без змін у грі" onClick={() => void put([gun, ...chosen], false)}><Icon n="library" />В «Мої моди»</button><ManyButton inst={inst} n={busy ? 0 : 1} running={running} text={!chosen.length ? 'Поставити скін' : chosen.length === parts.length ? 'Поставити все на зброю' : `Поставити вибране (${chosen.length + 1})`} go={() => void put([gun, ...chosen], true)} /></>}</div></header>
                {!!parts.length && <fieldset className="flex flex-col gap-gutter-sm"><legend className="text-body-sm text-on-surface-variant pb-gutter-sm">У паку є й обвіси для цієї зброї. Зніміть ті, які не потрібні.</legend><div className="flex flex-wrap gap-gutter-sm">{parts.map((p) => { const on = !off.has(p.name); return <label key={p.name} title={p.name} className={`inline-flex items-center gap-gutter-sm px-gutter-md py-1.5 rounded-full border cursor-pointer text-body-sm ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/60 text-on-surface-variant'}`}><Tick on={on} set={(v) => setOff((o) => { const n = new Set(o); if (v) n.delete(p.name); else n.add(p.name); return n; })} label={weaponName(p.name)} />{weaponName(p.name).replace(`${weaponName(gun.name)}: `, '')}</label>; })}</div></fieldset>}
                {isPart(gun.name) && !!usersOf(gun.name).length && <p className="text-body-sm text-on-surface-variant">Цей обвіс спільний для: {usersOf(gun.name).map(weaponName).join(', ')}.</p>}
                <div className="h-[360px] flex"><Preview id={look} rev={rev} load={scene} shoot={shoot} /></div>
                {[...gun.files].sort((a, b) => +/\.ydr$/i.test(a) - +/\.ydr$/i.test(b)).map((f) => <Textures key={f} r={r} i={{ archive: x.archives[gun.archive], path: f, size: 0 }} rev={rev} lock={lock} change={change} say={say} />)}
              </> : <Empty t="Виберіть зброю зі списку." />)
                : kind ? <><SectionBar key={'bar:' + kind.id + (item && found.includes(item) ? item.path : '')} r={r} kind={kind} files={item && found.includes(item) ? [item] : kinds.get(kind.id)!} one={!!item && found.includes(item)} whole={() => setItem(null)} col={col} inst={inst} running={running} say={say} />{!item || !found.includes(item) ? <Overview key={kind.id} r={r} kind={kind} items={kinds.get(kind.id)!} rev={rev} pick={setItem} /> : isTex(item) ? <Textures key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} /> : <File key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} />}</>
                : item && isTex(item) === (tab === 'tex') ? (isTex(item) ? <Textures key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} /> : <File key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} />)
                : <Empty t={tab === 'tex' ? 'Виберіть файл текстур зі списку.' : 'Виберіть файл зі списку. Текстові можна редагувати просто тут.'} />}
            </article>
          </section>
          <section className="card flex flex-col gap-gutter-md p-gutter-lg">
            <header className="flex flex-wrap items-center justify-between gap-gutter-sm"><h2 className="font-headline text-headline-md">Зміни у файлі</h2><div className="flex gap-gutter-sm"><button className="btn-2" disabled={!changes.length || lock} onClick={() => void back(false)}><Icon n="history" />Скасувати останню</button><button className="btn-2" disabled={!changes.length || lock} onClick={() => setUndo(true)}>Повернути все</button></div></header>
            {r.place !== 'library' && running && <p className="text-body-sm text-warning">Щоб міняти файл, який стоїть у грі, закрийте гру та OpenIV.</p>}
            {changes.length ? <ol className="flex flex-col divide-y divide-outline-variant/40">{[...changes].reverse().slice(0, 8).map((c) => <li key={c.id} className="flex gap-gutter-md py-gutter-sm"><span className="font-mono text-mono-sm text-primary pt-[3px]">{String(c.id).padStart(3, '0')}</span><span className="break-words min-w-0">{c.label}</span></li>)}</ol> : <p className="text-on-surface-variant">Тут з'являться ваші зміни. Кожну можна скасувати.</p>}
          </section>
        </>
      )}
      <Picked n={picked.size} clear={() => setPicked(new Set())}><button className="btn-2" disabled={busy || !!inst.busy} onClick={() => collect(x!.weapons.filter((g) => picked.has(key(g))))}><Icon n="layers" />В мій редукс</button><button className="btn-2" disabled={busy || !!inst.busy} onClick={() => void put(x!.weapons.filter((g) => picked.has(key(g))), false)}><Icon n="library" />В «Мої моди»</button><ManyButton inst={inst} n={busy ? 0 : picked.size} running={running} text={`Поставити вибрані (${picked.size})`} go={() => void put(x!.weapons.filter((g) => picked.has(key(g))), true)} /></Picked>
      {every && <Modal title="Поставити всі скіни?" onClose={() => setEvery(false)}><p>HUD+ поставить у гру скінів: {x!.weapons.length}. Вони з'являться в «Моїх модах» одним паком, і будь-який можна буде вимкнути.</p><p className="text-on-surface-variant">Якщо на цю зброю вже стоїть інший мод, видно буде новий.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setEvery(false)}>Скасувати</button><button className="btn-1" onClick={() => void put(x!.weapons, true)}>Поставити всі</button></div></Modal>}
      {undo && <Modal title="Повернути все?" onClose={() => setUndo(false)}><p>Буде скасовано змін: {changes.length}, разом зі змінами модів і проєктів у цьому файлі. Він стане таким, яким HUD+ його отримав.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setUndo(false)}>Скасувати</button><button className="btn-1" onClick={() => void back(true)}>Повернути все</button></div></Modal>}
    </main>
  );
}
/** Узяти з редуксу лише цей розділ або один його файл. */
function SectionBar({ r, kind, files, one, whole, col, inst, running, say }: { r: Redux; kind: Kind; files: Item[]; one: boolean; whole: () => void; col: Builds; inst: ReturnType<typeof useInstall>; running: boolean; say: Say }) {
  const [busy, setBusy] = useState(false);
  const name = one ? `${kind.name}: ${fileName(files[0].path)}` : kind.name;
  const [need, setNeed] = useState<Needs | null>(null);
  const [full, setFull] = useState(true);
  const list = useMemo(() => files.map((f): [string, string] => [f.archive, f.path]), [files]);
  const sign = list.map((f) => f.join('|')).join();
  useEffect(() => { let live = true; setNeed(null); if (r.target) api.needs(r.id, list).then((n) => live && setNeed(n)).catch(() => live && setNeed({ add: [], absent: [] })); return () => { live = false; }; /* eslint-disable-next-line react-hooks/exhaustive-deps */ }, [r.id, r.target, sign]);
  const more = full ? need?.add ?? [] : [];
  const take = async () => {
    const x = await api.section(r.id, name, [...list, ...more.map((m): [string, string] => [m.archive, m.entry])]);
    const left = [x.same && `таких самих, як у грі: ${x.same}`, x.absent && `немає у вашій грі: ${x.absent}`, x.skipped && `не можна перенести: ${x.skipped}`].filter(Boolean).join(', ');
    return { path: x.path, note: `Узято файлів: ${x.files}${left ? ` (${left})` : ''}` };
  };
  const run = async (go: (t: { path: string; note: string }) => Promise<void>) => { setBusy(true); try { await go(await take()); } catch (e) { say(String(e), true); } setBusy(false); };
  const lock = busy || !!inst.busy || !r.target || !need;
  return (
    <div className="flex flex-col gap-gutter-sm pb-gutter-md border-b border-outline-variant/40">
      <div className="flex flex-wrap items-center gap-gutter-sm">
        {one && <button className="btn-2" onClick={whole}><Icon n="back" />Увесь розділ</button>}
        <span className="flex-1" />
        <button className="btn-2" disabled={lock} onClick={() => col.collect(async () => { const t = await take(); const m = await api.put([{ path: t.path }], false); if (m.failed.length) throw new Error(m.failed.join('; ')); return { parts: m.ids.map((i) => 'mod:' + i), note: t.note }; })}><Icon n="layers" />В мій редукс</button>
        {r.place === 'library' && <><button className="btn-2" disabled={lock} title="Зберегти вимкненим, без змін у грі" onClick={() => void run((t) => inst.many([{ path: t.path }], false))}><Icon n="library" />В «Мої моди»</button>
          <button className="btn-1 !text-label-sm" disabled={lock} title={running ? 'Застосується, щойно закриєте гру' : undefined} onClick={() => void run((t) => inst.run({ path: t.path }))}><Icon n="download" />{busy ? 'Виймаємо…' : r.target && !need ? 'Перевіряємо файли…' : more.length ? 'Поставити повністю' : one ? 'Поставити лише цей файл' : 'Поставити лише цей розділ'}</button></>}
      </div>
      {!!need?.add.length && <div className="flex flex-col gap-gutter-xs rounded-md border border-primary/50 bg-primary-container/40 p-gutter-md">
        <label className="flex items-start gap-gutter-sm cursor-pointer"><Tick on={full} set={setFull} label="Додати пов'язані файли" /><span><span className="block font-label text-label-lg">{one ? 'Цьому файлу' : 'Цьому розділу'} потрібні ще файли: {need.add.length}</span><span className="text-body-sm text-on-surface-variant">{full ? 'Вони є в цьому редуксі, тому HUD+ поставить їх разом.' : 'Без них частина може виглядати зламаною або не змінитися.'}</span></span></label>
        <details className="text-body-sm"><summary className="cursor-pointer">Які саме</summary><ul className="pt-gutter-xs flex flex-col gap-gutter-xs max-h-48 overflow-auto">{need.add.slice(0, 200).map((m) => <li key={m.archive + m.entry}><span className="font-mono text-mono-sm break-all select-text">{fileName(m.entry)}</span><span className="text-on-surface-variant">: {m.why}</span></li>)}</ul></details>
      </div>}
      {!!need?.absent.length && <div className="rounded-md border border-warning/50 p-gutter-md text-body-sm"><p className="text-warning">У редуксі є файли, яких немає у вашій грі: {need.absent.length}. Додати нові файли в гру HUD+ не може, тому розділ може виглядати не так, як задумав автор.</p><details><summary className="cursor-pointer">Які саме</summary><p className="pt-gutter-xs font-mono text-mono-sm break-all select-text">{need.absent.slice(0, 60).join(', ')}{need.absent.length > 60 ? ` та ще ${need.absent.length - 60}` : ''}</p></details></div>}
      <p className="text-body-sm text-on-surface-variant">{r.target ? 'Решта редуксу в гру не потрапить. Якщо він зроблений для старішої версії гри, розділ може працювати неправильно: тоді вимкніть його в «Моїх модах».' : <span className="text-warning">Поверніться до списку редуксів і оберіть, який файл гри він замінює. Без цього незрозуміло, куди ставити розділ.</span>}</p>
    </div>
  );
}
/** Перша сторінка розділу: що тут лежить, а для карти ще й складена з шматків картинка. */
function Overview({ r, kind, items, rev, pick }: { r: Redux; kind: Kind; items: Item[]; rev: number; pick: (i: Item) => void }) {
  const tiles = kind.id === 'map' ? items.flatMap((i) => { const t = mapTile(i.path); return t ? [{ ...t, i }] : []; }) : [];
  const sets = [...new Set(tiles.map((t) => `${t.i.archive}|${t.set}`))];
  const [pics, setPics] = useState<Record<string, string>>({});
  useEffect(() => {
    let live = true;
    void (async () => { for (const t of tiles) { const x = await api.reduxTextures(r.id, t.i.archive, t.i.path).catch(() => []); if (!live) return; if (x[0]) setPics((p) => ({ ...p, [`${t.i.archive}|${t.i.path}`]: x[0].image })); } })();
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [r.id, items, rev]);
  return (
    <section className="flex flex-col gap-gutter-md">
      <div><h2 className="font-headline text-headline-md">{kind.name}</h2><p className="text-on-surface-variant">{kind.hint} {sets.length ? 'Натисніть на шматок карти, щоб його замінити або зберегти.' : 'Виберіть файл зі списку: текстури видно одразу, текстові файли можна редагувати.'}</p></div>
      <div className="flex flex-wrap gap-gutter-lg">{sets.map((s) => (
        <figure key={s} className="flex flex-col gap-gutter-sm w-[300px]">
          <div className="checker grid grid-cols-2 rounded-md overflow-hidden border border-outline-variant/60" style={{ aspectRatio: '2 / 3' }}>{[0, 1, 2].flatMap((row) => [0, 1].map((col) => { const t = tiles.find((t) => `${t.i.archive}|${t.set}` === s && t.row === row && t.col === col), src = t && pics[`${t.i.archive}|${t.i.path}`]; return t ? <button key={`${row}${col}`} aria-label={fileName(t.i.path)} title={fileName(t.i.path)} onClick={() => pick(t.i)} className="relative overflow-hidden hover:outline hover:outline-2 hover:-outline-offset-2 hover:outline-primary focus-visible:outline focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-primary">{src && <img src={src} alt="" className="w-full h-full object-cover" />}</button> : <span key={`${row}${col}`} className="flex items-center justify-center text-body-sm text-outline">немає</span>; }))}</div>
          <figcaption><span className="block font-label text-label-lg">{s.endsWith('_sea') ? 'Карта з морем' : 'Карта'}</span><span className="mono break-all">{s.split('|')[0]}</span></figcaption>
        </figure>))}</div>
    </section>
  );
}
const Empty = ({ t }: { t: string }) => <p className="m-auto text-center text-on-surface-variant">{t}</p>;

type Part = { r: Redux; i: Item; rev: number; lock: boolean; change: (i: Item, w: { texture?: string; from?: string; text?: string }) => Promise<void>; say: Say };
function FileHead({ r, i, lock, change, say }: Part) {
  const ext = i.path.split('.').pop() ?? '';
  const out = async () => { const f = await save({ defaultPath: fileName(i.path) }); if (f) api.reduxExport(r.id, i.archive, i.path, null, f).then(() => say('Файл збережено')).catch((e) => say(String(e), true)); };
  const swap = async () => { const f = await open({ filters: [{ name: ext.toUpperCase(), extensions: [ext] }] }); if (f) await change(i, { from: f }); };
  return <header className="flex flex-wrap items-center justify-between gap-gutter-sm"><div className="min-w-0"><h2 className="font-headline text-title-md break-all">{fileName(i.path)}</h2><span className="mono break-all">{[i.archive, i.path].filter(Boolean).join(' / ')}</span></div><div className="flex gap-gutter-sm"><button className="btn-2" onClick={() => void out()}><Icon n="download" />Зберегти файл</button><button className="btn-2" disabled={lock} onClick={() => void swap()}><Icon n="upload" />Замінити файл</button></div></header>;
}
function Textures(p: Part) {
  const { r, i, rev, lock, change, say } = p;
  const [t, setT] = useState<Tex[] | null>(null);
  const [err, setErr] = useState('');
  useEffect(() => { let live = true; api.reduxTextures(r.id, i.archive, i.path).then((v) => { if (live) { setT(v); setErr(''); } }).catch((e) => live && setErr(String(e))); return () => { live = false; }; }, [r.id, i.archive, i.path, rev]);
  const out = async (x: Tex) => { const f = await save({ defaultPath: `${x.name.replace(/[<>:"/\\|?*]/g, '_')}.png`, filters: [{ name: 'PNG', extensions: ['png'] }] }); if (f) api.reduxExport(r.id, i.archive, i.path, x.name, f).then(() => say('PNG збережено')).catch((e) => say(String(e), true)); };
  const swap = async (x: Tex) => { const f = await open({ filters: [{ name: 'PNG', extensions: ['png'] }] }); if (f) await change(i, { texture: x.name, from: f }); };
  return (
    <section className="flex flex-col gap-gutter-md">
      <FileHead {...p} />
      {err ? <p className="text-error break-words">{err}</p> : !t ? <p className="text-on-surface-variant">Читаємо текстури…</p> : !t.length ? <p className="text-on-surface-variant">{/\.ydr$/i.test(i.path) ? 'У цю модель текстури не вшито.' : 'Текстури в цьому файлі мають формат, який HUD+ поки не показує. Файл можна зберегти або замінити цілком.'}</p>
        : <div className="grid sm:grid-cols-2 xl:grid-cols-3 gap-gutter-md">{t.map((x) => (
          <figure key={x.name} className="flex flex-col rounded-md border border-outline-variant/60 bg-surface-container-low/80 overflow-hidden">
            <div className="checker h-36 flex items-center justify-center p-gutter-sm"><img src={x.image} alt={x.name} className="max-w-full max-h-full object-contain" /></div>
            <figcaption className="flex flex-col gap-gutter-sm p-gutter-sm"><span><span className="block font-label text-label-sm break-all select-text" title={x.name.toLowerCase().startsWith('w_') ? role(x.name) : undefined}>{x.name}</span><span className="mono">{x.width}×{x.height}</span></span>
              {/\.(ytd|ydr)$/i.test(i.path) && <span className="flex gap-gutter-xs"><button className="btn-2 !px-gutter-sm flex-1" disabled={lock} onClick={() => void swap(x)}><Icon n="upload" />Замінити</button><button className="btn-2 !px-2" aria-label={`Зберегти ${x.name} як PNG`} title="Зберегти PNG" onClick={() => void out(x)}><Icon n="download" /></button></span>}</figcaption>
          </figure>))}</div>}
    </section>
  );
}
function File(p: Part) {
  const { r, i, rev, lock, change } = p;
  const [was, setWas] = useState<string | null | undefined>(undefined);
  const [now, setNow] = useState('');
  const [err, setErr] = useState('');
  useEffect(() => { let live = true; api.reduxText(r.id, i.archive, i.path).then((t) => { const n = t?.replace(/\r\n?/g, '\n') ?? null; if (live) { setWas(n); setNow(n ?? ''); setErr(''); } }).catch((e) => live && setErr(String(e))); return () => { live = false; }; }, [r.id, i.archive, i.path, rev]);
  return (
    <section className="flex flex-col gap-gutter-md flex-1">
      <FileHead {...p} />
      {err ? <p className="text-error break-words">{err}</p> : was === undefined ? <p className="text-on-surface-variant">Читаємо файл…</p> : was === null ? <p className="text-on-surface-variant">Це не текстовий файл. Його можна зберегти на диск або замінити іншим.</p> : <>
        <textarea aria-label="Вміст файлу" spellCheck={false} wrap="off" className="field flex-1 min-h-[440px] font-mono !text-mono-sm resize-none select-text" value={now} onChange={(e) => setNow(e.target.value)} />
        <div className="flex justify-end gap-gutter-sm"><button className="btn-2" disabled={now === was} onClick={() => setNow(was)}>Скинути</button><button className="btn-1 !text-label-sm" disabled={lock || now === was} onClick={() => void change(i, { text: now })}>Зберегти зміни</button></div>
      </>}
    </section>
  );
}
