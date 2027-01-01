import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { api, fileName, mb, role, weaponName, type Change, type Gun, type Index, type Redux, type Tex } from './api';
import type { useInstall } from './Mods';
import { Preview, type Shoot } from './Preview';
import { Head, Icon, Modal, Ticks } from './ui';

type Say = (m: string, bad?: boolean) => void;
const PLACE: Record<Redux['place'], string> = { library: 'У бібліотеці', game: 'Стоїть у грі', live: 'Файл гри' };
const PROBLEM: Record<Exclude<Redux['problem'], ''>, string> = {
  covered: 'Зараз замість цього файлу в грі стоїть інший редукс. Приберіть його з гри, щоб відкрити цей.',
  replaced: 'Гра оновилася й повернула власний файл. Редукс уже не діє, тож його можна прибрати зі списку.',
  outdated: 'Гра оновилася після встановлення редуксу. Старий файл HUD+ не поверне, бо він може зламати гру. Перевірте файли гри у Steam, Epic або Rockstar Launcher, а тоді приберіть редукс зі списку.',
  missing: 'Файл не знайдено. Перевірте файли гри або додайте редукс ще раз.',
};

export function useReduxes(say: Say, page: string, go: (p: string) => void, mod: (path: string) => void, moved: () => void) {
  const [list, setList] = useState<Redux[]>([]);
  const [busy, setBusy] = useState('');
  const [pct, setPct] = useState(0);
  const [lack, setLack] = useState<{ r: Redux; dlc: string[] } | null>(null);
  const [drop, setDrop] = useState<Redux | null>(null);
  const [made, setMade] = useState<{ path: string; name: string } | null>(null);
  const [hover, setHover] = useState(false);
  const load = useCallback(() => api.reduxes().then(setList).catch((e) => say(String(e), true)), [say]);
  useEffect(() => { if (page.startsWith('redux')) void load(); }, [page, load]);
  useEffect(() => { const off = listen<number>('redux-progress', (e) => setPct(e.payload)); return () => { void off.then((f) => f()); }; }, []);
  const act = async (id: string, go: () => Promise<string>) => { setBusy(id); setPct(0); try { const m = await go(); if (m) say(m); } catch (e) { say(String(e), true); } setBusy(''); await load(); };
  const install = (r: Redux, force = false) => act(r.id, async () => { setLack(null); const dlc = await api.reduxInstall(r.id, force); if (dlc.length) { setLack({ r, dlc }); return ''; } moved(); return `${r.name}: стоїть у грі, попередній файл збережено`; });
  const uninstall = (r: Redux) => act(r.id, async () => { await api.reduxUninstall(r.id); moved(); return `${r.name}: прибрано з гри, попередній файл повернуто`; });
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
    if (!err && ids.length === 1) go('redux:' + ids[0]);
  };
  const pickDir = async () => { const f = await open({ directory: true }); if (f) setMade({ path: f, name: '' }); };
  const pick = async () => { const f = await open({ multiple: true, filters: [{ name: 'Редукс або ган-пак', extensions: ['rpf', 'zip', 'rar', '7z', 'oiv', 'ytd', 'ydr'] }] }); if (f?.length === 1) setMade({ path: f[0], name: '' }); else if (f?.length) await bring(f); };
  const add = () => { const m = made!; setMade(null); void bring([m.path], m.name); };
  // Перетягування працює всюди, крім проєкту: там своє, для текстур.
  const free = useRef(true);
  free.current = !busy && ['catalog', 'mods', 'reduxes', 'projects', 'settings'].some((p) => p === page) || (!busy && page.startsWith('redux:'));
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
      const mods = all.filter((p) => /\.hudmod$/i.test(p)), packs = all.filter((p) => !/\.hudmod$/i.test(p));
      if (packs.length) { go('reduxes'); void take.current(packs); } else if (mods.length) give.current(mods[0]);
    });
    return () => { void off.then((f) => f()); };
  }, [go]);
  const dialog = (
    <>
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
  return { list, hover, busy, pct, load, install, uninstall, pick, pickDir, drop: setDrop, dialog, target: (r: Redux, t: string) => act(r.id, async () => { await api.reduxTarget(r.id, t); return ''; }) };
}
type Red = ReturnType<typeof useReduxes>;

function Actions({ r, red, running }: { r: Redux; red: Red; running: boolean }) {
  const lock = running || !!red.busy;
  const tip = running ? 'Спершу закрийте гру та OpenIV' : undefined;
  if (red.busy === r.id) return <button className="btn-1 !text-label-sm" disabled>Зачекайте…</button>;
  if (r.problem || r.place === 'live') return null;
  if (r.place === 'game') return <button className="btn-2" disabled={lock} title={tip} onClick={() => void red.uninstall(r)}><Icon n="history" />Прибрати з гри</button>;
  return r.options.length ? <button className="btn-1 !text-label-sm" disabled={lock || !r.target} title={r.target ? tip : 'Спершу оберіть файл гри'} onClick={() => void red.install(r)}><Icon n="download" />Встановити в гру</button> : null;
}
function Target({ r, red }: { r: Redux; red: Red }) {
  if (r.place !== 'library' || r.options.length < 2) return <span className="mono break-all">{r.target || 'Скіни звідси ставляться в гру окремо'}</span>;
  return <select aria-label="Який файл гри замінити" className="field !py-1.5 font-mono !text-mono-sm" value={r.target} onChange={(e) => void red.target(r, e.target.value)}><option value="" disabled>Який файл гри замінити?</option>{r.options.map((o) => <option key={o}>{o}</option>)}</select>;
}

export function ReduxList({ red, running, open: go }: { red: Red; running: boolean; open: (id: string) => void }) {
  const adding = red.busy === 'new';
  const add = <div className="flex flex-wrap justify-center gap-gutter-sm"><button className="btn-2" disabled={!!red.busy} onClick={() => void red.pickDir()}><Icon n="folder" />Додати папку</button><button className="btn-1" disabled={!!red.busy} onClick={() => void red.pick()}><Icon n="add" />{adding ? (red.pct ? `Копіюємо ${red.pct}%` : 'Розбираємо…') : 'Додати файли'}</button></div>;
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="REDUX" note={`ФАЙЛІВ: ${red.list.length}`} title="Редукси та ган-паки" text="Перетягніть у вікно папку, архів або файли. HUD+ усе розбере й покаже кожен скін." />{!!red.list.length && add}</section>
      {adding && <div role="progressbar" aria-valuenow={red.pct} aria-valuemin={0} aria-valuemax={100} className="w-full h-1.5 rounded-full bg-outline-variant overflow-hidden"><div className="h-full bg-primary transition-[width]" style={{ width: `${red.pct}%` }} /></div>}
      {red.list.length ? <section className="grid md:grid-cols-2 gap-gutter-lg">{red.list.map((r) => (
        <article key={r.id} className={`card flex flex-col justify-between gap-gutter-md p-gutter-lg ${r.place === 'game' ? '!border-primary/50 glow' : ''}`}>
          <div className="flex flex-col gap-gutter-sm"><div className="flex items-start justify-between gap-gutter-md"><h2 className="font-headline text-headline-md break-words min-w-0">{r.name}</h2><span className={`shrink-0 px-gutter-sm py-gutter-xs rounded-full border font-mono text-mono-sm ${r.place === 'library' ? 'border-outline-variant text-on-surface-variant' : 'bg-primary-container border-primary/40 text-on-primary-container'}`}>{PLACE[r.place]}</span></div>
            <span className="mono">{r.file} · {mb(r.size)} · змін: {r.changes}</span><Target r={r} red={red} />
            {r.problem && <p className="text-warning text-body-sm">{PROBLEM[r.problem]}</p>}</div>
          <footer className="flex items-center justify-between gap-gutter-sm pt-gutter-md border-t border-outline-variant/40"><button className="btn-2 !px-2" disabled={!!red.busy} aria-label={`Прибрати ${r.name}`} onClick={() => red.drop(r)}><Icon n="delete" /></button><span className="flex flex-wrap justify-end gap-gutter-sm"><Actions r={r} red={red} running={running} /><button className="btn-2" disabled={!!red.busy || r.problem === 'covered' || r.problem === 'missing'} onClick={() => go(r.id)}><Icon n="folder" />Відкрити</button></span></footer>
        </article>))}</section>
        : <section className="card relative flex flex-col items-center gap-gutter-md py-section px-gutter-lg text-center"><Ticks /><Icon n="layers" className="text-[36px] text-primary" /><h2 className="font-headline text-headline-lg">Перетягніть сюди редукс або ган-пак</h2><p className="text-on-surface-variant max-w-lg text-balance">Підійде папка на кшталт patchday8ng, .rpf, ZIP, RAR, 7z або окремі .ytd. Якщо редукс уже стоїть у грі, виберіть update.rpf у її папці: копіювати його не доведеться.</p>{add}</section>}
      {running && !!red.list.length && <p className="text-warning">Гра або OpenIV запущені. Щоб ставити й прибирати редукси, закрийте їх.</p>}
    </main>
  );
}

type Item = { archive: string; path: string; size: number };
type Tab = 'guns' | 'tex' | 'files';
const MAX = 200;

export function ReduxScreen({ r, red, inst, running, say, changed, project }: { r: Redux; red: Red; inst: ReturnType<typeof useInstall>; running: boolean; say: Say; changed: () => void; project: (id: string) => void }) {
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
  const [step, setStep] = useState(0);
  const shoot = useRef<Shoot | null>(null);
  const fail = useCallback((e: unknown) => say(String(e), true), [say]);
  const lock = busy || !!red.busy || (r.place !== 'library' && running);
  useEffect(() => {
    api.reduxIndex(r.id).then((i) => { setX(i); setTab((t) => (t === 'guns' && !i.weapons.length ? 'tex' : t)); setGun((g) => g ?? i.weapons[0] ?? null); }).catch((e) => setErr(String(e)));
  }, [r.id, r.place]);
  useEffect(() => { api.reduxChanges(r.id).then(setChanges).catch(() => {}); }, [r.id, r.place, rev]);

  const items = useMemo(() => (x?.files ?? []).map(([a, path, size]) => ({ archive: x!.archives[a], path, size })), [x]);
  const isTex = (i: Item) => /\.(ytd|png|jpe?g)$/i.test(i.path);
  const nTex = useMemo(() => items.filter(isTex).length, [items]);
  const needle = q.trim().toLowerCase();
  const found = useMemo(() => items.filter((i) => isTex(i) === (tab === 'tex') && `${i.archive}/${i.path}`.toLowerCase().includes(needle)), [items, tab, needle]);
  const guns = (x?.weapons ?? []).filter((g) => `${g.name} ${weaponName(g.name)} ${x!.archives[g.archive]} ${g.dir}`.toLowerCase().includes(needle));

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
  const title = (g: Gun) => `${weaponName(g.name)}${g.dir && twins ? ` (${fileName(g.dir)})` : ''}`;
  const make = (g: Gun, cover: string | null) => api.reduxMod(r.id, x!.archives[g.archive], g.dir, g.name, `${r.name}: ${title(g)}`, cover);
  const put = async (g: Gun, only: boolean) => { setBusy(true); try { const f = await make(g, shoot.current?.() ?? null); await (only ? inst.addFile(f) : inst.run({ path: f })); } catch (e) { fail(e); } setBusy(false); };
  const putAll = async () => {
    setEvery(false); setBusy(true);
    let n = 0; const bad: string[] = [];
    for (const g of x!.weapons) { setStep(n + bad.length + 1); try { await api.install({ path: await make(g, null) }, 'top'); n += 1; } catch { bad.push(weaponName(g.name)); } }
    setBusy(false); setStep(0); changed();
    say(bad.length ? `Встановлено: ${n}. Не вдалося: ${bad.slice(0, 4).join(', ')}${bad.length > 4 ? ` та ще ${bad.length - 4}` : ''}` : `Встановлено скінів: ${n}`, !!bad.length);
  };
  const chip = (k: Tab, t: string, n: number) => <button key={k} aria-pressed={tab === k} onClick={() => setTab(k)} className={`btn px-gutter-md py-1.5 !rounded-full text-label-sm border ${tab === k ? 'bg-primary-container border-primary/60 text-on-primary-container' : 'bg-surface-container-high/80 border-outline-variant text-on-surface-variant hover:border-primary/50'}`}>{t} ({n})</button>;
  const line = (key: string, on: boolean, go: () => void, a: ReactNode, b: string) => <button key={key} aria-pressed={on} onClick={go} className={`flex flex-col items-start px-gutter-md py-gutter-sm rounded-md border text-left min-w-0 ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/50 hover:border-primary/50'}`}><span className="font-label text-label-lg break-all">{a}</span><span className="mono break-all">{b}</span></button>;
  const scene = useCallback((id: string) => { const [a, d, w] = id.split('|'); return api.reduxScene(r.id, a, d, w); }, [r.id]);

  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="REDUX" note={PLACE[r.place].toUpperCase()} title={r.name} text={`${r.file}, ${mb(r.size)}${r.target ? `. Місце в грі: ${r.target}` : ''}`} /><div className="flex flex-wrap gap-gutter-sm">{r.place === 'library' && !twins && (x?.weapons.length ?? 0) > 1 && <button className="btn-2" disabled={busy || running || !!inst.busy || !!red.busy} title={running ? 'Спершу закрийте гру та OpenIV' : undefined} onClick={() => setEvery(true)}><Icon n="layers" />{step ? `Ставимо ${step} із ${x!.weapons.length}` : `Поставити всі скіни (${x!.weapons.length})`}</button>}<Actions r={r} red={red} running={running} /></div></section>
      {r.problem && <p className="card !border-warning/50 p-gutter-md">{PROBLEM[r.problem]}</p>}
      {err ? <p role="alert" className="card !border-error/50 p-gutter-lg text-error break-words">{err}</p> : !x ? <p className="py-section text-center text-on-surface-variant">Розбираємо на файли…</p> : (
        <>
          <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md">
            <div role="group" aria-label="Що показати" className="flex flex-wrap gap-gutter-sm">{chip('guns', 'Зброя', x.weapons.length)}{chip('tex', 'Текстури', nTex)}{chip('files', 'Інші файли', items.length - nTex)}</div>
            <div className="relative w-full md:w-80"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук у файлі" className="field !pl-10" placeholder={tab === 'files' ? 'Наприклад, visualsettings' : 'Назва або архів'} value={q} onChange={(e) => setQ(e.target.value)} /></div>
          </section>
          {!!x.locked.length && <section role="alert" className="card !border-warning/50 flex flex-col gap-gutter-xs p-gutter-md"><h2 className="font-label text-label-lg text-warning">Не вдалося прочитати вкладених архівів: {x.locked.length}</h2>{x.locked.slice(0, 6).map((l) => <p key={l.path} className="text-body-sm break-words select-text"><span className="mono">{l.path}</span>: {l.why}</p>)}</section>}
          <section className="grid lg:grid-cols-12 gap-gutter-lg items-start">
            <article className="card lg:col-span-4 flex flex-col gap-gutter-xs p-gutter-md h-[620px] overflow-y-auto">
              {tab === 'guns' ? guns.map((g) => line(`${g.archive}|${g.dir}|${g.name}`, g === gun, () => setGun(g), weaponName(g.name), [x.archives[g.archive], g.dir].filter(Boolean).join(' / ') || r.file))
                : found.slice(0, MAX).map((i) => line(`${i.archive}|${i.path}`, item?.path === i.path && item.archive === i.archive, () => setItem(i), fileName(i.path), `${i.archive || i.path} · ${mb(i.size)}`))}
              {tab !== 'guns' && found.length > MAX && <p className="p-gutter-sm text-body-sm text-on-surface-variant">Показано {MAX} із {found.length}. Уточніть пошук.</p>}
              {!(tab === 'guns' ? guns : found).length && <p className="m-auto p-gutter-md text-center text-on-surface-variant">{needle ? 'Нічого не знайдено.' : tab === 'guns' ? 'Текстур зброї тут немає.' : 'Таких файлів немає.'}</p>}
            </article>
            <article className="card lg:col-span-8 flex flex-col gap-gutter-md p-gutter-lg min-h-[620px]">
              {tab === 'guns' ? (gun ? <>
                <header className="flex flex-wrap items-center justify-between gap-gutter-md"><h2 className="font-headline text-headline-md">{title(gun)}</h2><div className="flex flex-wrap gap-gutter-sm">
                  {gun.files.some((f) => /\.ytd$/i.test(f)) && <button className="btn-2" disabled={busy} onClick={() => void skin(gun)}><Icon n="add" />Зробити свій скін</button>}
                  {r.place === 'library' && <><button className="btn-2" disabled={busy || !!inst.busy} title="Зберегти вимкненим, без змін у грі" onClick={() => void put(gun, true)}><Icon n="library" />В «Мої моди»</button><button className="btn-1 !text-label-sm" disabled={busy || running || !!inst.busy} title={running ? 'Спершу закрийте гру та OpenIV' : undefined} onClick={() => void put(gun, false)}><Icon n="download" />Поставити скін</button></>}</div></header>
                {gun.model && r.place === 'library' && <p className="text-body-sm text-on-surface-variant">У паку є власна модель цієї зброї, вона встановиться разом із текстурами.</p>}
                <div className="h-[360px] flex"><Preview id={`${x.archives[gun.archive]}|${gun.dir}|${gun.name}`} rev={rev} load={scene} shoot={shoot} /></div>
                {[...gun.files].sort((a, b) => +/\.ydr$/i.test(a) - +/\.ydr$/i.test(b)).map((f) => <Textures key={f} r={r} i={{ archive: x.archives[gun.archive], path: f, size: 0 }} rev={rev} lock={lock} change={change} say={say} />)}
              </> : <Empty t="Виберіть зброю зі списку." />)
                : item && isTex(item) === (tab === 'tex') ? (tab === 'tex' ? <Textures key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} /> : <File key={item.archive + item.path} r={r} i={item} rev={rev} lock={lock} change={change} say={say} />)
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
      {every && <Modal title="Поставити всі скіни?" onClose={() => setEvery(false)}><p>HUD+ поставить у гру скінів: {x!.weapons.length}. Кожен стане окремим модом у «Моїх модах», тож будь-який можна буде вимкнути.</p><p className="text-on-surface-variant">Якщо на цю зброю вже стоїть інший мод, видно буде новий.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setEvery(false)}>Скасувати</button><button className="btn-1" onClick={() => void putAll()}>Поставити всі</button></div></Modal>}
      {undo && <Modal title="Повернути все?" onClose={() => setUndo(false)}><p>Буде скасовано змін: {changes.length}, разом зі змінами модів і проєктів у цьому файлі. Він стане таким, яким HUD+ його отримав.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setUndo(false)}>Скасувати</button><button className="btn-1" onClick={() => void back(true)}>Повернути все</button></div></Modal>}
    </main>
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
