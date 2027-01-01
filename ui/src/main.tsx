import '@fontsource/commissioner/400.css';
import '@fontsource/commissioner/600.css';
import '@fontsource/mulish/600.css';
import '@fontsource/mulish/700.css';
import '@fontsource/source-code-pro/500.css';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { api, modOf, shortPath, weaponName, type Config, type Project, type Status, type Keys, type Update, type Weapon, type Mod, type PackInfo } from './api';
import { BuildCard, BuildScreen, NewBuild, useBuilds } from './Build';
import { Bundle, Catalog, ModPage, MyMods, PackPage, useInstall } from './Mods';
import { flip, ProjectScreen } from './Project';
import { ReduxList, ReduxScreen, useReduxes } from './Redux';
import { bySection, fullName } from './parts';
import './style.css';
import { Head, Icon, Logo, Modal, Switch, Ticks, wholeCard, useMaximized, WindowButtons } from './ui';
import { version } from '../../src-tauri/tauri.conf.json';

const IDLE: Status = { phase: 'idle', text: 'Стежимо за папкою', lines: [] };

const NONE: Config['queue'] = [];
const TOP = ['catalog', 'mods', 'reduxes', 'projects'];

function App() {
  const [raw, setConfig] = useState<Config | null>(null);
  // Поки гра запущена, показуємо стан, який буде після виходу з неї.
  const config = useMemo(() => raw && { ...raw, projects: raw.projects.map((p) => { const j = raw.queue.find((q) => q.kind === 'project' && q.id === p.id); return j ? { ...p, auto: j.action === 'on', wait: true } : p; }) }, [raw]);
  const [running, setRunning] = useState(false);
  const [status, setStatus] = useState<Record<string, Status>>({});
  const [update, setUpdate] = useState<Update>({ phase: '', version: '', percent: 0, text: '' });
  const [keys, setKeys] = useState<Keys>('');
  // Шлях сторінок: остання відкрита, попередні потрібні для «Назад».
  const [trail, setTrail] = useState(['catalog']);
  const page = trail[trail.length - 1];
  const setPage = useCallback((p: string) => setTrail((t) => (t[t.length - 1] === p ? t : TOP.includes(p) ? [p] : [...t, p])), []);
  const goBack = useCallback(() => setTrail((t) => (t.length > 1 ? t.slice(0, -1) : t)), []);
  const spots = useRef(new Map<string, number>());
  const [cat, setCat] = useState<{ items: Mod[]; packs: PackInfo[]; error: string | null }>({ items: [], packs: [], error: null });
  const [catBusy, setCatBusy] = useState(true);
  const [library, setMods] = useState<Mod[]>([]);
  const mods = useMemo(() => library.map((m) => { const j = raw?.queue.find((q) => q.kind === 'mod' && q.id === m.id); const on = j?.action === 'on' || j?.action === 'top'; return j && (j.action === 'remove' || on !== m.enabled) ? { ...m, enabled: on, wait: j.action } : m; }), [library, raw]);
  const [making, setMaking] = useState(false);
  const [toast, setToast] = useState<{ m: string; bad: boolean } | null>(null);
  const timer = useRef(0);
  const scroller = useRef<HTMLDivElement>(null);
  const max = useMaximized();
  const say = useCallback((m: string, bad = false) => { clearTimeout(timer.current); setToast({ m, bad }); timer.current = window.setTimeout(() => setToast(null), bad ? 9000 : 3500); }, []);
  const reload = useCallback(() => { api.boot().then((b) => { setConfig(b.config); setRunning(b.running); setStatus(b.status); setUpdate(b.update); setKeys(b.keys); }).catch((e) => say(String(e), true)); }, [say]);
  const refresh = useCallback(() => {
    setCatBusy(true);
    api.catalog().then(setCat).catch((e) => say(String(e), true)).finally(() => setCatBusy(false));
    api.mods().then(setMods).catch((e) => say(String(e), true));
  }, [say]);
  useEffect(refresh, [refresh]);
  // Відкат у проєкті міг вимкнути моди.
  useEffect(() => { if (page === 'mods' || page === 'projects' || page.startsWith('build:')) api.mods().then(setMods).catch(() => {}); }, [page]);
  const inst = useInstall(say, refresh, running);
  const red = useReduxes(say, page, setPage, (f) => void (/\.hudpack$/i.test(f) ? inst.bundle(f).then(() => setPage('mods')) : inst.run({ path: f })), () => { reload(); refresh(); }, running, raw?.queue ?? NONE);
  const col = useBuilds(config?.builds ?? [], () => { reload(); refresh(); }, say);
  const curRed = page.startsWith('redux:') ? red.list.find((r) => r.id === page.slice(6)) : undefined;
  useEffect(() => {
    reload();
    const off = [listen<[string, Status]>('status', (e) => setStatus((s) => ({ ...s, [e.payload[0]]: e.payload[1] }))), listen('projects', () => { reload(); api.mods().then(setMods).catch(() => {}); }), listen<[number, string[]]>('queue-done', (e) => { const [n, bad] = e.payload; say(bad.length ? `Не все вдалося застосувати: ${bad.slice(0, 3).join('; ')}` : `Гру закрито, застосовано змін: ${n}`, !!bad.length); }), listen<boolean>('running', (e) => setRunning(e.payload)), listen<Update>('update', (e) => setUpdate(e.payload)), listen<Keys>('keys', (e) => setKeys(e.payload))];
    return () => off.forEach((o) => void o.then((f) => f()));
  }, [reload, say]);
  // Повертаємось туди, де гортали.
  useEffect(() => { scroller.current?.scrollTo(0, spots.current.get(page) ?? 0); }, [page]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (document.querySelector('dialog[open]') || (e.target as HTMLElement).closest?.('input, textarea, select')) return; if (e.key === 'Escape' || (e.altKey && e.key === 'ArrowLeft')) { e.preventDefault(); goBack(); } };
    const side = (e: MouseEvent) => { if (e.button === 3 && !document.querySelector('dialog[open]')) { e.preventDefault(); goBack(); } };
    addEventListener('keydown', key); addEventListener('mouseup', side);
    return () => { removeEventListener('keydown', key); removeEventListener('mouseup', side); };
  }, [goBack]);
  useEffect(() => { if (update.phase === 'error') say(`Не вдалося оновити до ${update.version}: ${update.text}`, true); }, [update.phase, update.version, update.text, say]);
  if (!config) return null;

  const cur = config.projects.find((p) => p.id === page);
  const build = config.builds.find((b) => 'build:' + b.id === page);
  const id = page.startsWith('mod:') ? page.slice(4) : '';
  const own = mods.find((m) => m.id === id);
  const listed = cat.items.find((m) => m.id === id);
  // У каталозі може бути новіша версія встановленого мода.
  const mod = listed ? { ...listed, installed: own?.version ?? null, enabled: own?.enabled ?? false, wait: own?.wait } : own;
  const items = cat.items.map((m) => { const o = mods.find((x) => x.id === m.id); return { ...m, installed: o?.version ?? null, enabled: o?.enabled ?? false, wait: o?.wait }; });
  const pack = page.startsWith('pack:') ? page.slice(5) : '';
  const nameOf = (p: string) => ({ catalog: 'Каталог', mods: 'Мої моди', reduxes: 'Редукси', projects: 'Проєкти', settings: 'Налаштування' })[p] ?? (p.startsWith('pack:') ? p.slice(5) : p.startsWith('build:') ? config.builds.find((b) => 'build:' + b.id === p)?.name : p.startsWith('redux:') ? red.list.find((r) => r.id === p.slice(6))?.name : undefined) ?? 'Назад';
  const from = trail[trail.length - 2] ?? 'catalog';
  const back = { to: ((n) => (n.length > 34 ? n.slice(0, 33) + '…' : n))(nameOf(from)), go: goBack };
  const toMods = async (p: Project) => { try { const had = await api.projectMod(p.id); say(had ? `${p.name}: оновлено в «Моїх модах»` : `${p.name}: додано в «Мої моди»`); refresh(); } catch (e) { say(String(e), true); } };
  const openMod = (i: string) => setPage('mod:' + i);
  const tab = (id: string, t: string, on: boolean) => <button key={id} aria-current={on ? 'page' : undefined} onClick={() => { if (page === id) scroller.current?.scrollTo(0, 0); setPage(id); }} className={`btn px-gutter-md py-1.5 !rounded-full text-label-sm border whitespace-nowrap ${on ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-transparent text-on-surface-variant hover:text-on-surface'}`}>{t}</button>;
  return (
    <div className={`window ${max ? 'maximized' : ''}`}>
      <div ref={scroller} onScroll={(e) => spots.current.set(page, e.currentTarget.scrollTop)} className="grid-bg h-full overflow-y-auto">
      <div data-tauri-drag-region className="relative min-h-full max-w-[1360px] mx-auto px-page-margin py-gutter-lg flex flex-col gap-gutter-lg">
        <header data-tauri-drag-region className="sticky top-4 z-40 flex justify-center">
          <nav data-tauri-drag-region aria-label="Головна навігація" className="w-full max-w-6xl flex items-center justify-between gap-gutter-sm pl-gutter-lg pr-gutter-md py-gutter-sm rounded-full bg-surface-container/95 border border-outline-variant/70 glow">
            <div className="flex items-center gap-gutter-sm shrink-0 pointer-events-none"><Logo /><span className="font-headline text-title-md whitespace-nowrap">HUD+ ModHub</span><span className="font-mono text-mono-sm text-primary bg-primary-container/60 px-gutter-sm py-gutter-xs rounded-full">v{version}</span></div>
            <div data-tauri-drag-region className="flex items-center gap-gutter-xs min-w-0">
              {tab('catalog', 'Каталог', trail[0] === 'catalog' && page !== 'settings')}
              {tab('mods', 'Мої моди', trail[0] === 'mods' && page !== 'settings')}
              {tab('reduxes', 'Редукси', trail[0] === 'reduxes' && page !== 'settings')}
              {tab('projects', 'Проєкти', trail[0] === 'projects' && page !== 'settings')}
            </div>
            <div className="flex items-center gap-gutter-sm shrink-0">
              <span className="flex items-center gap-gutter-xs whitespace-nowrap px-gutter-md py-gutter-xs rounded-full bg-surface-container-low border border-outline-variant/60 mono"><span className={`w-2 h-2 rounded-full ${running ? 'bg-warning' : 'bg-success'}`} />{running ? 'Гра запущена' : 'Гра закрита'}</span>
              <button aria-label="Налаштування" aria-current={page === 'settings' ? 'page' : undefined} onClick={() => setPage('settings')} className={`btn w-9 h-9 !rounded-full bg-surface-container-high/80 border hover:text-primary ${page === 'settings' ? 'border-primary/60 ring-2 ring-primary/30' : 'border-outline-variant'}`}><Icon n="settings" /></button>
              <WindowButtons max={max} />
            </div>
          </nav>
        </header>
        {page === 'catalog' ? <Catalog items={items} packs={cat.packs} error={cat.error} loading={catBusy} inst={inst} running={running} open={openMod} openPack={(n) => setPage('pack:' + n)} retry={refresh} />
          : pack ? <PackPage name={pack} info={cat.packs.find((p) => p.name === pack)} items={items.filter((m) => m.pack === pack)} inst={inst} running={running} open={openMod} back={back} />
          : page === 'mods' ? <MyMods packs={config.packs} reload={reload} projects={config.projects} author={config.author ?? ''} mods={mods} latest={cat.items} inst={inst} running={running} say={say} changed={refresh} open={openMod} catalog={() => setPage('catalog')} />
          : page === 'reduxes' ? <ReduxList red={red} running={running} open={(i) => setPage('redux:' + i)} />
          : build ? <BuildScreen key={build.id} b={build} back={back} config={config} mods={mods} catalog={cat.items} running={running} say={say} changed={() => { reload(); refresh(); }} open={setPage} reduxes={() => setPage('reduxes')} gone={() => setTrail(['projects'])} />
          : curRed ? <ReduxScreen key={curRed.id} col={col} back={back} r={curRed} red={red} inst={inst} changed={refresh} running={running} say={say} project={(i) => { reload(); setPage(i); }} />
          : mod ? <ModPage key={mod.id} back={back} m={mod} inst={inst} running={running} say={say} changed={refresh} />
          : page === 'settings' ? <Settings config={config} keys={keys} update={update} reload={reload} say={say} /> : cur ? <ProjectScreen key={cur.id} mods={mods} toMods={toMods} back={back} p={cur} author={config.author ?? ''} status={status[cur.id] ?? (cur.auto ? IDLE : { phase: 'paused', text: 'Скін вимкнено', lines: [] })} running={running} reload={reload} say={say} />
          : <Projects config={config} status={status} go={setPage} make={() => setMaking(true)} reload={reload} say={say} mods={mods} catalog={cat.items} toMods={toMods} />}
        {!!config.queue.length && <section aria-label="Черга" className="sticky bottom-4 z-30 card !bg-surface-container-high !border-warning/50 flex items-center justify-between gap-gutter-md px-gutter-lg py-gutter-sm"><div className="min-w-0"><p className="font-label text-label-lg">Чекає на вихід із гри: {config.queue.length}</p><p className="text-body-sm text-on-surface-variant break-words">{config.queue.slice(0, 6).map((q) => `${q.name} (${q.kind === 'batch' ? (q.action === 'off' ? 'відкотити' : q.action === 'swap' ? 'змінити варіант' : 'поставити все') : q.kind === 'redux' ? (q.action === 'off' ? 'прибрати з гри' : 'встановити весь файл') : q.action === 'off' ? 'вимкнути' : q.action === 'remove' ? 'видалити' : 'увімкнути'})`).join(', ')}{config.queue.length > 6 ? ` та ще ${config.queue.length - 6}` : ''}. Якщо закриєте HUD+, зміни чекатимуть до його наступного запуску.</p></div><button className="btn-2 shrink-0" onClick={() => api.clearQueue().then(reload).catch((e) => say(String(e), true))}>Скасувати чергу</button></section>}
        <footer className="flex flex-wrap justify-between gap-gutter-md pt-gutter-md border-t border-outline-variant/40 text-on-surface-variant"><span className="font-mono text-mono-sm">HUD+ MODHUB · DESKTOP CLIENT · {version}</span><span className="text-body-sm">Перед кожною зміною HUD+ зберігає оригінальні дані</span></footer>
      </div>
      </div>
      {(update.phase === 'download' || update.phase === 'install') && <Updating u={update} />}
      {inst.dialog}
      {red.dialog}
      {col.dialog}
      {red.hover && <div className="fixed inset-4 z-50 rounded-xl border-2 border-dashed border-primary bg-surface-dim/90 flex flex-col items-center justify-center gap-gutter-md pointer-events-none"><Icon n="upload" className="text-[48px] text-primary" /><p className="font-headline text-headline-lg">Відпустіть, і HUD+ усе розбере</p><p className="text-on-surface-variant">Редукс або ган-пак (папка, архів, .rpf) чи мод (.hudmod, .hudpack)</p></div>}
      {making && <Create config={config} onClose={() => setMaking(false)} done={(p) => { setMaking(false); reload(); setPage(p.id); }} />}
      {toast && <div role="status" className={`fixed ${config.queue.length ? 'bottom-32' : 'bottom-6'} right-6 z-50 max-w-lg flex items-center gap-gutter-sm px-gutter-lg py-gutter-md rounded-lg bg-surface-container-high border glow ${toast.bad ? 'border-error/60' : 'border-primary/50'}`}><Icon n={toast.bad ? 'warning' : 'check'} className={toast.bad ? 'text-error' : 'text-primary'} /><span className="break-words min-w-0">{toast.m}</span></div>}
    </div>
  );
}

function Projects({ config, status, go, make, reload, say, mods, catalog, toMods }: { config: Config; status: Record<string, Status>; go: (id: string) => void; make: () => void; reload: () => void; say: (m: string, bad?: boolean) => void; mods: Mod[]; catalog: Mod[]; toMods: (p: Project) => Promise<void> }) {
  const [pack, setPack] = useState(false);
  const [pics, setPics] = useState<Record<string, string>>({});
  useEffect(() => { api.covers().then(setPics).catch(() => {}); }, [config.projects.length]);
  const [drop, setDrop] = useState<Project | null>(null);
  const [fresh, setFresh] = useState(false);
  const [busy, setBusy] = useState('');
  const turn = async (p: Project, on: boolean) => { setBusy(p.id); await flip(p, on).then((m) => { if (m) say(m); }).catch((e) => say(String(e), true)); setBusy(''); reload(); };
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head over="DEV MODE" note={`ПРОЄКТІВ: ${config.projects.length + config.builds.length}`} title="Мої проєкти" text="Робіть власні скіни або збирайте свій редукс із частин різних редуксів." />
        <div className="flex flex-wrap gap-gutter-sm">{!!config.projects.length && <button className="btn-2" onClick={() => setPack(true)}><Icon n="box" />Зібрати пак</button>}<button className="btn-2" onClick={() => setFresh(true)}><Icon n="layers" />Новий редукс</button>{!!config.projects.length && <button className="btn-1" onClick={make}><Icon n="add" />Новий скін</button>}</div></section>
      {!!config.builds.length && <section className="flex flex-col gap-gutter-md"><h2 className="font-headline text-headline-md">Мої редукси</h2><div className="grid md:grid-cols-2 lg:grid-cols-3 gap-gutter-lg">{config.builds.map((b) => <BuildCard key={b.id} b={b} mods={mods} catalog={catalog} projects={config.projects} go={() => go('build:' + b.id)} />)}</div></section>}
      {!!config.builds.length && !!config.projects.length && <h2 className="font-headline text-headline-md">Мої скіни</h2>}
      {pack && <Bundle mods={mods} projects={config.projects} author={config.author ?? ''} onClose={() => setPack(false)} done={(m) => { setPack(false); say(m); reload(); go('mods'); }} />}
      {fresh && <NewBuild say={say} onClose={() => setFresh(false)} done={(b) => { setFresh(false); reload(); go('build:' + b.id); }} />}
      {config.projects.length ? (
        <section className="grid md:grid-cols-2 lg:grid-cols-3 gap-gutter-lg">{config.projects.map((p) => { const s = status[p.id]; return (
          <article key={p.id} {...wholeCard(() => go(p.id))} className="card flex flex-col justify-between gap-gutter-md p-gutter-lg cursor-pointer hover:border-primary/50 transition-colors">
            {pics[p.id] && <img src={pics[p.id]} alt="" className="w-full h-36 object-cover rounded-md border border-outline-variant/40" />}
            <div className="flex flex-col gap-gutter-xs"><span className="font-mono text-mono-sm text-primary">{weaponName(p.weapon).toUpperCase()}</span><h2 className="font-headline text-headline-md break-words">{p.name}</h2><span className="mono break-words" title={p.archive}>{shortPath(p.archive)}</span></div>
            <p className={`text-body-sm ${s?.phase === 'error' ? 'text-error' : s?.phase === 'waiting' ? 'text-warning' : 'text-on-surface-variant'}`}>{s?.text ?? (p.auto ? IDLE.text : 'Скін вимкнено')}</p>
            <div className="flex items-center gap-gutter-sm pt-gutter-md border-t border-outline-variant/40"><Switch on={p.auto} disabled={!!busy} set={(v) => void turn(p, v)} label={`Скін ${p.name} у грі`}><span className={`text-body-sm ${p.auto ? 'text-primary' : 'text-on-surface-variant'}`}>{busy === p.id ? 'Змінюємо…' : p.wait ? (p.auto ? 'Увімкнеться' : 'Вимкнеться') : p.auto ? 'Увімкнено' : 'Вимкнено'}</span></Switch><button className="btn-2 !px-2 ml-auto" disabled={!!busy} title={modOf(mods, p) ? 'Оновити в «Моїх модах»' : 'Додати в «Мої моди»'} aria-label={`${p.name}: ${modOf(mods, p) ? 'оновити в «Моїх модах»' : 'додати в «Мої моди»'}`} onClick={() => { setBusy('mod'); void toMods(p).finally(() => setBusy('')); }}><Icon n="library" /></button><button className="btn-2 !px-2" aria-label={`Прибрати ${p.name} зі списку`} onClick={() => setDrop(p)}><Icon n="delete" /></button><button className="btn-1 !text-label-sm" onClick={() => go(p.id)}>Відкрити</button></div>
          </article>); })}</section>
      ) : (
        <section className="card relative flex flex-col items-center gap-gutter-md py-section px-gutter-lg text-center"><Ticks /><Logo /><h2 className="font-headline text-headline-lg">Створіть перший скін</h2><p className="text-on-surface-variant max-w-md text-balance">Оберіть зброю, і HUD+ дістане її текстури з гри та покаже модель у 3D.</p><button className="btn-1" onClick={make}><Icon n="add" />Новий скін</button></section>
      )}
      {drop && <Modal title="Прибрати проєкт зі списку?" onClose={() => setDrop(null)}><p>Скін зникне з гри, а папка проєкту з вашими файлами залишиться на диску.</p><div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDrop(null)}>Скасувати</button><button className="btn-1" onClick={() => api.forget(drop.id).then(() => { setDrop(null); reload(); }).catch((e) => say(String(e), true))}>Прибрати</button></div></Modal>}
    </main>
  );
}

function Create({ config, onClose, done }: { config: Config; onClose: () => void; done: (p: Project) => void }) {
  const [list, setList] = useState<Weapon[]>([]);
  const [locked, setLocked] = useState(0);
  const [busy, setBusy] = useState('');
  const [err, setErr] = useState('');
  const [q, setQ] = useState('');
  const [older, setOlder] = useState(false);
  const [w, setW] = useState<Weapon | null>(null);
  const [name, setName] = useState('');
  const [sec, setSec] = useState('');
  // Назва, яку підставили самі: її можна міняти разом зі зброєю.
  const auto = useRef('');
  const scan = useCallback(async (path: string) => {
    setBusy('Шукаємо зброю в архівах гри…'); setErr(''); setW(null); setList([]);
    try { const s = await api.scan(path); setList(s.weapons); setLocked(s.locked); } catch (e) { setErr(String(e)); }
    setBusy('');
  }, []);
  useEffect(() => { void (async () => { const g = config.game ?? (await api.detectGame().catch(() => null)); if (g) await scan(g); })(); }, [config.game, scan]);
  const pick = async () => { const f = await open({ filters: [{ name: 'Архів GTA V', extensions: ['rpf'] }] }); if (f) await scan(f); };
  const make = async () => { if (!w) return; setBusy('Дістаємо стандартні файли…'); setErr(''); try { done(await api.create(name, w)); } catch (e) { setErr(String(e)); setBusy(''); } };
  const all = bySection(list.filter((x) => x.skin && (older || x.main)), (x) => x.name);
  const text = q.trim().toLowerCase();
  // Пошук іде по всіх розділах, а без нього показуємо один.
  const groups = all.map(([t, l]): [string, Weapon[]] => [t, l.filter((x) => !text || (x.name + fullName(x.name) + x.archive).toLowerCase().includes(text))]).filter(([t, l]) => l.length && (text || t === (sec || all[0][0])));
  return (
    <Modal title="Яку зброю переробляємо?" onClose={onClose}>
      <div className="flex gap-gutter-sm"><div className="relative flex-1"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук зброї" className="field !pl-10" placeholder="Пошук, наприклад special carbine" value={q} onChange={(e) => setQ(e.target.value)} /></div><button className="btn-2 shrink-0" onClick={pick}><Icon n="folder" />Вибрати .rpf</button></div>
      {!busy && all.length > 1 && !text && <div role="group" aria-label="Розділи" className="flex flex-wrap gap-gutter-xs">{all.map(([t, l], i) => { const on = sec ? sec === t : !i; return <button key={t} aria-pressed={on} onClick={() => setSec(t)} className={`btn px-gutter-md py-1 !rounded-full text-label-sm border ${on ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-outline-variant/60 text-on-surface-variant hover:text-on-surface'}`}>{t} <span className="opacity-70">{l.length}</span></button>; })}</div>}
      <div className="flex-1 min-h-[220px] max-h-[340px] overflow-auto flex flex-col gap-gutter-sm pr-gutter-xs">
        {busy ? <p className="m-auto text-on-surface-variant">{busy}</p> : groups.map(([t, l]) => <section key={t} className="flex flex-col gap-gutter-xs">{!!text && <h3 className="mono">{t}</h3>}<div className="grid sm:grid-cols-2 gap-gutter-xs">{l.map((x) => { const on = x === w; return (
          <button key={x.name + x.archive} aria-pressed={on} title={x.archive} onClick={() => { setW(x); if (auto.current === name) { auto.current = `Скін ${fullName(x.name)}`.slice(0, 60); setName(auto.current); } }} className={`flex flex-col px-gutter-md py-gutter-sm rounded-md border text-left min-w-0 ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/50 hover:border-primary/50'}`}><span className="font-label text-label-lg break-words">{fullName(x.name)}</span>{older && <span className="mono break-words">{x.main ? '' : 'старіший · '}{shortPath(x.archive)}</span>}</button>); })}</div></section>)}
        {!busy && !groups.length && <p className="m-auto text-center text-on-surface-variant max-w-sm">{list.length ? 'Такої зброї не знайдено.' : 'Виберіть архів .rpf зі зброєю або вкажіть папку гри в налаштуваннях.'}</p>}
      </div>
      {!busy && list.some((x) => !x.main) && <label className="flex items-center gap-gutter-sm cursor-pointer text-body-sm text-on-surface-variant"><input type="checkbox" className="check" checked={older} onChange={(e) => setOlder(e.target.checked)} />Показати старіші архіви. Гра зазвичай бере зброю з найновішого, тож потрібні вони рідко.</label>}
      {!!locked && !busy && <p className="text-body-sm text-on-surface-variant">Не вдалося прочитати архівів: {locked}. Якщо вашої зброї немає в списку, один раз збережіть її архів через OpenIV.</p>}
      <label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва проєкту<input className="field" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} /></label>
      {err && <p role="alert" className="text-error break-words">{err}</p>}
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!w || !name.trim() || !!busy} onClick={make}>Відкрити зброю</button></div>
    </Modal>
  );
}

function Settings({ config, keys, update, reload, say }: { config: Config; keys: Keys; update: Update; reload: () => void; say: (m: string, bad?: boolean) => void }) {
  const detect = () => api.detectGame().then((g) => { say(g ? 'Гру знайдено' : 'Не знайшли GTA V. Виберіть папку вручну.', !g); reload(); }).catch((e) => say(String(e), true));
  const pick = async () => { const d = await open({ directory: true }); if (d) api.setGame(d).then(() => { say('Папку гри збережено'); reload(); }).catch((e) => say(String(e), true)); };
  return (
    <main className="flex flex-col gap-gutter-lg">
      <Head over="SYS-CFG" note="GTA V LEGACY" title="Налаштування" text="HUD+ шукає зброю в архівах цієї папки." />
      <section className="card flex flex-col gap-gutter-md p-gutter-lg max-w-3xl">
        <div className="flex items-center justify-between"><h2 className="font-headline text-headline-md">Папка гри</h2><span className={`font-mono text-mono-sm ${config.game ? 'text-success' : 'text-warning'}`}>{config.game ? 'GTA5.exe знайдено' : 'Не вказано'}</span></div>
        <p className="field font-mono !text-mono-md select-text break-all min-h-[40px]">{config.game ?? 'Grand Theft Auto V'}</p>
        <div className="flex gap-gutter-sm"><button className="btn-2" onClick={detect}><Icon n="radar" />Знайти автоматично</button><button className="btn-2" onClick={pick}><Icon n="folder" />Вибрати папку</button></div>
        {config.game && <p className={`text-body-sm ${keys === 'missing' || keys === 'offline' ? 'text-warning' : 'text-on-surface-variant'}`}>{keys === 'ready' ? 'Зашифровані архіви гри: HUD+ їх відкриває.' : keys === 'missing' ? 'Зашифровані архіви гри відкрити не вдалося: у вашому GTA5.exe не знайдено ключа. Працюють архіви, які вже зберігали через OpenIV.'   : keys === 'offline' ? 'Щоб відкривати зашифровані архіви, HUD+ потрібно один раз завантажити невеликий файл. Перевірте інтернет і перезапустіть програму.' : 'Вчимося читати архіви вашої гри. Це робиться один раз.'}</p>}
      </section>
      <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-lg max-w-3xl">
        <div className="min-w-0"><h2 className="font-headline text-headline-md">Оновлення</h2><p className="text-on-surface-variant">Версія {version}. {update.phase === 'checking' ? 'Перевіряємо…' : update.phase === 'none' ? 'У вас найновіша.' : update.phase === 'offline' ? 'Не вдалося перевірити: немає зв\'язку з GitHub або реліз недоступний.' : update.phase === 'error' ? `Версію ${update.version} не встановлено.` : 'HUD+ перевіряє їх під час кожного запуску.'}</p></div>
        <button className="btn-2" disabled={update.phase === 'checking'} onClick={() => void api.checkUpdate()}><Icon n="sync" />Перевірити зараз</button>
      </section>
      <section className="card flex flex-col gap-gutter-sm p-gutter-lg max-w-3xl"><h2 className="font-headline text-headline-md">Бекапи</h2><p className="text-on-surface-variant">Оригінальні дані лежать поруч з архівом у папці <span className="font-mono text-on-surface">назва.rpf.hudplus</span>. Не видаляйте її, поки скін стоїть у грі, інакше повернути файли буде неможливо.</p></section>
    </main>
  );
}

function Updating({ u }: { u: Update }) {
  return (
    <div role="alertdialog" aria-label="Оновлення" className="absolute inset-0 z-50 flex items-center justify-center bg-surface-dim/90">
      <div className="card relative w-full max-w-md !bg-surface-container !border-primary/50 glow flex flex-col items-center gap-gutter-md p-gutter-xl text-center"><Ticks /><Logo />
        <h2 className="font-headline text-headline-lg">Оновлюємо до {u.version}</h2>
        <p className="text-on-surface-variant">{u.phase === 'install' ? 'Зараз HUD+ перезапуститься.' : 'Це займе кілька секунд. Проєкти й бекапи залишаться.'}</p>
        <div role="progressbar" aria-valuenow={u.percent} aria-valuemin={0} aria-valuemax={100} className="w-full h-1.5 rounded-full bg-outline-variant overflow-hidden"><div className="h-full bg-primary transition-[width]" style={{ width: `${u.percent}%` }} /></div>
        <span className="mono">{u.percent}%</span>
      </div>
    </div>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
