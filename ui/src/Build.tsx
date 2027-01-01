import { save } from '@tauri-apps/plugin-dialog';
import { useEffect, useState } from 'react';
import { api, mb, type Build, type Clash, type Config, type Mod, type PackInfo, type Project } from './api';
import { KINDS, kindOfMod } from './kinds';
import { fullName } from './parts';
import { Head, Icon, Modal, Switch, Tick, wholeCard, type Back } from './ui';

type Say = (m: string, bad?: boolean) => void;
/** Повертає частини, які треба покласти в редукс, і пояснення, якщо щось не взяли. */
type Gather = () => Promise<{ parts: string[]; note?: string }>;

/** Кнопка «В мій редукс» працює однаково всюди: питаємо, в який, і складаємо туди частини. */
export function useBuilds(builds: Build[], reload: () => void, say: Say) {
  const [ask, setAsk] = useState<{ go: Gather } | null>(null);
  const [busy, setBusy] = useState(false);
  const [name, setName] = useState('');
  const put = async (b: Build | null) => {
    const go = ask!.go;
    setBusy(true);
    try {
      const { parts, note } = await go();
      if (!parts.length) throw new Error(note ?? 'Немає що додати');
      const r = await api.saveBuild(b ? { ...b, parts: [...b.parts.filter((p) => !parts.includes(p)), ...parts] } : { name: name.trim(), parts });
      say(`Додано в «${r.name}»${note ? `. ${note}` : ''}`);
      setAsk(null); setName(''); reload();
    } catch (e) { say(e instanceof Error ? e.message : String(e), true); }
    setBusy(false);
  };
  const dialog = ask && (
    <Modal title="Додати в мій редукс" onClose={() => !busy && setAsk(null)}>
      {!!builds.length && <div className="flex flex-col gap-gutter-xs max-h-72 overflow-auto">{builds.map((b) => <button key={b.id} disabled={busy} className="btn-2 !justify-between !py-3" onClick={() => void put(b)}><span className="break-words text-left">{b.name}</span><span className="mono">частин: {b.parts.length}</span></button>)}</div>}
      <form className="flex flex-wrap items-end gap-gutter-sm" onSubmit={(e) => { e.preventDefault(); if (name.trim()) void put(null); }}>
        <label className="flex-1 min-w-[220px] flex flex-col gap-gutter-xs font-label text-label-sm">{builds.length ? 'Або новий редукс' : 'Назва мого редуксу'}<input autoFocus className="field" maxLength={60} value={name} onChange={(e) => setName(e.target.value)} /></label>
        <button className="btn-1" disabled={busy || !name.trim()}>{busy ? 'Додаємо…' : 'Створити й додати'}</button>
      </form>
      <p className="text-body-sm text-on-surface-variant">Гра поки не зміниться. Частини можна ввімкнути у своєму редуксі.</p>
    </Modal>
  );
  return { collect: (go: Gather) => setAsk({ go }), dialog, busy };
}
export type Builds = ReturnType<typeof useBuilds>;

type Piece = { part: string; name: string; from: string; kind: string; on: boolean; mod?: Mod; project?: Project; /** Є в каталозі, але не на цьому комп'ютері. */ lost?: 'catalog' | 'gone' };
const GUNS = 'Зброя';
function pieces(b: Build, mods: Mod[], catalog: Mod[], projects: Project[]): Piece[] {
  // Проєкти в грі завжди лежать поверх модів, тому й у списку вони нижче.
  const parts = [...b.parts.filter((p) => !p.startsWith('project:')), ...b.parts.filter((p) => p.startsWith('project:'))];
  return parts.map((part): Piece => {
    const id = part.slice(part.indexOf(':') + 1);
    if (part.startsWith('project:')) { const p = projects.find((x) => x.id === id); return p ? { part, name: p.name, from: `Мій проєкт · ${fullName(p.weapon)}`, kind: GUNS, on: p.auto, project: p } : { part, name: 'Видалений проєкт', from: '', kind: GUNS, on: false, lost: 'gone' }; }
    const m = mods.find((x) => x.id === id), c = m ?? catalog.find((x) => x.id === id);
    if (!c) return { part, name: id, from: 'Мод видалено з HUD+', kind: GUNS, on: false, lost: 'gone' };
    return { part, name: c.name, from: [c.pack, c.weapon ? fullName(c.weapon) : ''].filter(Boolean).join(' · ') || c.author, kind: kindOfMod(c.places)?.name ?? GUNS, on: !!m?.enabled, mod: c, lost: m ? undefined : 'catalog' };
  });
}

export function BuildCard({ b, mods, catalog, projects, go }: { b: Build; mods: Mod[]; catalog: Mod[]; projects: Project[]; go: () => void }) {
  const l = pieces(b, mods, catalog, projects), on = l.filter((p) => p.on).length;
  return (
    <article {...wholeCard(go)} className={`card flex flex-col justify-between gap-gutter-md p-gutter-lg cursor-pointer transition-colors ${on ? '!border-primary/50 glow' : 'hover:border-primary/50'}`}>
      <div className="flex flex-col gap-gutter-xs"><span className="font-mono text-mono-sm text-primary">МІЙ РЕДУКС</span><h2 className="font-headline text-headline-md break-words">{b.name}</h2><span className="text-body-sm text-on-surface-variant">{[...new Set(l.map((p) => p.kind))].join(', ') || 'Поки порожній'}</span></div>
      <div className="flex items-center justify-between gap-gutter-sm pt-gutter-md border-t border-outline-variant/40"><span className={`text-body-sm ${on ? 'text-primary' : 'text-on-surface-variant'}`}>У грі {on} із {l.length}</span><button className="btn-1 !text-label-sm" onClick={go}>Відкрити</button></div>
    </article>
  );
}

export function BuildScreen({ b, back, config, mods, catalog, running, say, changed, open, reduxes, gone }: { b: Build; back: Back; config: Config; mods: Mod[]; catalog: Mod[]; running: boolean; say: Say; changed: () => void; open: (page: string) => void; reduxes: () => void; gone: () => void }) {
  const [busy, setBusy] = useState('');
  const [add, setAdd] = useState(false);
  const [pack, setPack] = useState(false);
  const [drop, setDrop] = useState(false);
  const [name, setName] = useState<string | null>(null);
  const l = pieces(b, mods, catalog, config.projects);
  const live = l.filter((p) => !p.lost), on = live.filter((p) => p.on).length, lost = l.filter((p) => p.lost === 'catalog');
  const work = async (what: string, go: () => Promise<string | void>) => { setBusy(what); try { const m = await go(); if (m) say(m); } catch (e) { say(String(e), true); } setBusy(''); changed(); };
  const store = (parts: string[]) => api.saveBuild({ ...b, parts });
  /** Вмикаємо по порядку, тому нижча частина лежить поверх. */
  const turn = async (list: Piece[], v: boolean) => {
    const ids = list.filter((p) => p.mod).map((p) => p.mod!.id), bad: string[] = [];
    if (ids.length) bad.push(...(await api.setMods(ids, v ? 'top' : 'off')).failed);
    for (const p of list) if (p.project && (v || p.project.auto)) await api.switch(p.project.id, v).catch((e) => bad.push(`${p.name}: ${e}`));
    if (bad.length) throw `Не вдалося: ${bad.slice(0, 3).join('; ')}${bad.length > 3 ? ` та ще ${bad.length - 3}` : ''}`;
  };
  const fetch = () => work('fetch', async () => { const r = await api.put(lost.map((p) => ({ id: p.mod!.id })), false); if (r.failed.length) throw r.failed.join('; '); return `Завантажено частин: ${r.done}`; });
  const lock = running || !!busy;
  const kinds = [GUNS, ...KINDS.map((k) => k.name)];
  const have = new Set(l.map((p) => p.kind)), none = kinds.filter((k) => !have.has(k));
  const [clash, setClash] = useState<Clash[]>([]);
  const print = b.parts.join() + l.map((p) => `${p.mod?.version ?? ''}${p.lost ?? ''}`).join();
  useEffect(() => { let live = true; api.clashes(b.id).then((c) => live && setClash(c)).catch(() => {}); return () => { live = false; }; }, [b.id, print]);
  /** З ким частина ділить файли. Поверх лежить та, що нижче у списку. */
  const meets = (p: Piece) => clash.flatMap((c) => { const o = c.a === p.part ? c.b : c.b === p.part ? c.a : '', x = l.find((y) => y.part === o); return x ? [{ x, files: c.files, under: l.indexOf(x) > l.indexOf(p) }] : []; });
  const both = clash.filter((c) => [c.a, c.b].every((i) => l.find((p) => p.part === i)?.on)).length;
  const move = (p: Piece) => { const i = b.parts.indexOf(p.part), peers = l.filter((x) => x.kind === p.kind && !x.project === !p.project), j = b.parts.indexOf(peers[peers.indexOf(p) + 1]?.part); if (j < 0) return; const v = [...b.parts]; [v[i], v[j]] = [v[j], v[i]]; void work(p.part, async () => { const r = await store(v); const q = pieces(r, mods, catalog, config.projects).filter((x) => x.on && !x.project === !p.project); if (p.on && q.length) await turn(q, true); }); };
  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="flex flex-wrap items-end justify-between gap-gutter-lg"><Head back={back} title={b.name} text={l.length ? `У грі ${on} із ${l.length} частин. Чого тут немає, те гра бере зі своїх файлів.` : 'Складіть свій редукс із різних редуксів, ган-паків і власних скінів.'} />
        <div className="flex flex-wrap gap-gutter-sm">
          <button className="btn-2" onClick={() => setName(b.name)}>Перейменувати</button>
          <button className="btn-2" disabled={!live.length || !!busy} onClick={() => setPack(true)}><Icon n="box" />Зібрати файл</button>
          <button className={l.length ? 'btn-2' : 'btn-1'} disabled={!!busy} onClick={() => setAdd(true)}><Icon n="add" />Додати частину</button>
          {!!on && <button className="btn-2" disabled={lock} onClick={() => void work('all', async () => { await turn(live.filter((p) => p.on), false); return 'Редукс вимкнено'; })}>Вимкнути все</button>}
          {on < live.length && <button className="btn-1" disabled={lock} onClick={() => void work('all', async () => { await turn(live, true); return 'Редукс стоїть у грі'; })}><Icon n="download" />{busy === 'all' ? 'Ставимо…' : 'Поставити в гру'}</button>}
        </div></section>
      {!!both && <p className="card !border-warning/50 p-gutter-md">{both === 1 ? 'Дві ввімкнені частини міняють ті самі файли.' : `Деякі ввімкнені частини міняють ті самі файли, таких пар: ${both}.`} Поверх лежить та, що нижче у списку. Порядок міняє стрілка, а власні проєкти завжди лежать поверх модів.</p>}
      {running && !!l.length && <p className="text-warning">Гра або OpenIV запущені. Щоб змінювати редукс у грі, закрийте їх.</p>}
      {!!lost.length && <section className="card !border-warning/50 flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md"><p>Цих частин немає на комп'ютері, але вони є в каталозі: {lost.map((p) => p.name).join(', ')}.</p><button className="btn-1 !text-label-sm" disabled={!!busy} onClick={() => void fetch()}><Icon n="download" />{busy === 'fetch' ? 'Завантажуємо…' : 'Завантажити'}</button></section>}
      {kinds.filter((k) => have.has(k)).map((k) => { const g = l.filter((p) => p.kind === k); return (
        <section key={k} className="card flex flex-col px-gutter-lg">
          <header className="flex items-center gap-gutter-sm pt-gutter-md"><h2 className="font-headline text-headline-md">{k}</h2><span className="mono">{g.length}</span></header>
          <ul className="flex flex-col divide-y divide-outline-variant/40">{g.map((p, i) => (
            <li key={p.part} className="flex flex-wrap items-center justify-between gap-gutter-md py-gutter-md">
              <button className="flex items-center gap-gutter-md text-left min-w-0 rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50" disabled={!!p.lost} onClick={() => open(p.project ? p.project.id : 'mod:' + p.mod!.id)}>
                {p.mod?.cover ? <img src={p.mod.cover} alt="" className="w-20 h-12 object-cover rounded-sm border border-outline-variant/60 shrink-0" /> : <span className="w-20 h-12 flex items-center justify-center rounded-sm border border-outline-variant/60 bg-surface-container-lowest text-outline shrink-0"><Icon n={p.kind === GUNS ? 'box' : 'layers'} /></span>}
                <span className="min-w-0"><span className="block font-headline text-title-md break-words">{p.name}</span><span className="mono break-words">{p.from}</span></span></button>
              <span className="flex items-center gap-gutter-sm">
                {p.lost ? <span className="text-body-sm text-warning">{p.lost === 'catalog' ? 'Не завантажено' : 'Немає на диску'}</span> : <Switch on={p.on} disabled={lock} label={`${p.name} у грі`} set={(v) => void work(p.part, () => turn(v ? l.filter((x) => x === p || (x.on && !x.project === !p.project)) : [p], v))}><span className={`w-20 text-body-sm ${p.on ? 'text-primary' : 'text-on-surface-variant'}`}>{busy === p.part ? 'Змінюємо…' : p.on ? 'Увімкнено' : 'Вимкнено'}</span></Switch>}
                {g.length > 1 && <button className="btn-2 !px-2" disabled={!g[i + 1] || !g[i + 1].project !== !p.project || !!busy || (running && p.on)} title="Нижче: покласти поверх наступної" aria-label={`${p.name}: покласти поверх наступної`} onClick={() => move(p)}><Icon n="down" /></button>}
                <button className="btn-2 !px-2" disabled={!!busy || (running && p.on)} title="Прибрати з цього редуксу" aria-label={`Прибрати ${p.name} з редуксу`} onClick={() => void work(p.part, async () => { if (p.on) await turn([p], false); await store(b.parts.filter((x) => x !== p.part)); return `${p.name}: прибрано з редуксу, файли залишилися в HUD+`; })}><Icon n="delete" /></button>
              </span>
              {meets(p).map(({ x, files, under }) => { const win = under ? x : p; return (
                <details key={x.part} className={`w-full rounded-md border px-gutter-md py-gutter-sm text-body-sm ${p.on && x.on ? 'border-warning/50' : 'border-outline-variant/50 text-on-surface-variant'}`}>
                  <summary className="cursor-pointer break-words">Спільні файли з «{x.name}»: {files.length}. {p.on && x.on ? <>Поверх лежить <b>{win === p ? 'ця частина' : `«${x.name}»`}</b>.</> : 'Поки ввімкнено не обидві, вони не заважають одна одній.'}</summary>
                  <p className="pt-gutter-xs font-mono text-mono-sm break-all select-text">{files.slice(0, 40).join(', ')}{files.length > 40 ? ` та ще ${files.length - 40}` : ''}</p>
                </details>); })}
            </li>))}</ul>
        </section>); })}
      {!l.length && <section className="card flex flex-col items-center gap-gutter-md py-section px-gutter-lg text-center"><Icon n="layers" className="text-[36px] text-primary" /><h2 className="font-headline text-headline-lg">Тут будуть частини вашого редуксу</h2><p className="text-on-surface-variant max-w-lg text-balance">Відкрийте будь-який редукс або ган-пак і натисніть «В мій редукс» біля зброї чи розділу. Моди з каталогу та свої скіни додаються кнопкою нижче.</p><div className="flex flex-wrap justify-center gap-gutter-sm"><button className="btn-2" onClick={reduxes}><Icon n="layers" />До редуксів</button><button className="btn-1" onClick={() => setAdd(true)}><Icon n="add" />Додати частину</button></div></section>}
      {!!l.length && !!none.length && <section className="card flex flex-col gap-gutter-sm p-gutter-lg"><h2 className="font-headline text-title-md">Залишиться з вашої гри</h2><p className="text-body-sm text-on-surface-variant">Докачувати це не треба: гра візьме власні файли. Щоб змінити розділ, знайдіть його в якомусь редуксі й додайте сюди.</p><div className="flex flex-wrap gap-gutter-sm">{none.map((k) => <span key={k} className="px-gutter-md py-1 rounded-full border border-outline-variant/60 text-body-sm text-on-surface-variant">{k}</span>)}</div><div><button className="btn-2" onClick={reduxes}><Icon n="layers" />До редуксів</button></div></section>}
      <div><button className="btn-2 hover:!border-error hover:!text-error" disabled={!!busy} onClick={() => setDrop(true)}><Icon n="delete" />Видалити цей редукс</button></div>
      {add && <AddParts b={b} mods={mods} catalog={catalog} projects={config.projects} say={say} reduxes={reduxes} onClose={() => setAdd(false)} done={() => { setAdd(false); changed(); }} />}
      {pack && <PackBuild b={b} list={live} author={config.author ?? ''} onClose={() => setPack(false)} done={(m) => { setPack(false); say(m); }} />}
      {name !== null && <Modal title="Перейменувати редукс" onClose={() => setName(null)}><form className="flex flex-col gap-gutter-md" onSubmit={(e) => { e.preventDefault(); const n = name.trim(); if (n) { setName(null); void work('name', async () => { await api.saveBuild({ ...b, name: n }); }); } }}><label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва<input autoFocus className="field" maxLength={60} value={name} onChange={(e) => setName(e.target.value)} /></label><div className="flex justify-end gap-gutter-sm"><button type="button" className="btn-2" onClick={() => setName(null)}>Скасувати</button><button className="btn-1" disabled={!name.trim()}>Зберегти</button></div></form></Modal>}
      {drop && <Modal title={`Видалити ${b.name}?`} onClose={() => setDrop(false)}><p>{on ? 'HUD+ прибере його частини з гри й видалить цей список.' : 'HUD+ видалить лише цей список.'} Самі моди залишаться в «Моїх модах», а скіни в проєктах.</p>{running && !!on && <p className="text-warning">Спершу закрийте гру та OpenIV.</p>}<div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setDrop(false)}>Скасувати</button><button className="btn-1" disabled={running && !!on} onClick={() => { setDrop(false); void work('drop', async () => { if (on) await turn(live.filter((p) => p.on), false); await api.forgetBuild(b.id); gone(); return 'Редукс видалено'; }); }}>Видалити</button></div></Modal>}
    </main>
  );
}

function AddParts({ b, mods, catalog, projects, say, reduxes, onClose, done }: { b: Build; mods: Mod[]; catalog: Mod[]; projects: Project[]; say: Say; reduxes: () => void; onClose: () => void; done: () => void }) {
  const [pick, setPick] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [q, setQ] = useState('');
  const free = (p: string) => !b.parts.includes(p);
  const row = (m: Mod): [string, string, string] => ['mod:' + m.id, m.name, [kindOfMod(m.places)?.name ?? fullName(m.weapon), m.pack].filter(Boolean).join(' · ')];
  const groups: [string, [string, string, string][]][] = [
    ['Мої скіни', projects.map((p): [string, string, string] => ['project:' + p.id, p.name, fullName(p.weapon)])],
    ['Мої моди', mods.map(row)],
    ['Каталог', catalog.filter((c) => !mods.some((m) => m.id === c.id)).map(row)],
  ];
  const shown = groups.map(([t, l]): [string, [string, string, string][]] => [t, l.filter(([p, n, w]) => free(p) && `${n} ${w}`.toLowerCase().includes(q.trim().toLowerCase()))]).filter(([, l]) => l.length);
  const go = async () => {
    setBusy(true);
    try {
      const load = [...pick].filter((p) => p.startsWith('mod:') && !mods.some((m) => 'mod:' + m.id === p));
      if (load.length) { const r = await api.put(load.map((p) => ({ id: p.slice(4) })), false); if (r.failed.length) throw r.failed.join('; '); }
      await api.saveBuild({ ...b, parts: [...b.parts, ...pick] });
      say(`Додано частин: ${pick.size}`);
      done();
    } catch (e) { say(String(e), true); setBusy(false); }
  };
  return (
    <Modal title="Додати частину" onClose={onClose}>
      <div className="flex gap-gutter-sm"><input aria-label="Пошук частин" className="field flex-1" placeholder="Назва або зброя" value={q} onChange={(e) => setQ(e.target.value)} /><button className="btn-2 shrink-0" onClick={reduxes}><Icon n="layers" />З редуксу</button></div>
      <div className="flex-1 min-h-[180px] overflow-auto flex flex-col gap-gutter-md pr-gutter-xs">{shown.map(([t, l]) => <section key={t} className="flex flex-col"><h3 className="font-headline text-title-md">{t} <span className="mono">{l.length}</span></h3>{l.map(([p, n, w]) => <label key={p} className="flex items-center gap-gutter-md py-gutter-sm cursor-pointer"><Tick on={pick.has(p)} label={n} set={(v) => setPick((x) => { const y = new Set(x); if (v) y.add(p); else y.delete(p); return y; })} /><span className="min-w-0"><span className="block break-words">{n}</span><span className="mono">{w}</span></span></label>)}</section>)}
        {!shown.length && <p className="m-auto text-center text-on-surface-variant">{q ? 'Нічого не знайдено.' : 'Усе, що є в HUD+, вже додано. Відкрийте якийсь редукс, щоб узяти частини з нього.'}</p>}</div>
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!pick.size || busy} onClick={() => void go()}>{busy ? 'Додаємо…' : `Додати${pick.size ? ` (${pick.size})` : ''}`}</button></div>
    </Modal>
  );
}

/** Один файл .hudpack з усіма частинами: для себе або для тих, кому автори дозволили його передати. */
function PackBuild({ b, list, author, onClose, done }: { b: Build; list: Piece[]; author: string; onClose: () => void; done: (m: string) => void }) {
  const [f, setF] = useState<PackInfo>({ name: b.name, author, version: '1.0.0', description: '' });
  const [mine, setMine] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const set = (k: keyof PackInfo) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const go = async () => {
    const to = await save({ defaultPath: `${f.name.replace(/[<>:"/\\|?*]/g, '_')}.hudpack`, filters: [{ name: 'Пак HUD+', extensions: ['hudpack'] }] });
    if (!to) return;
    setBusy(true); setErr('');
    try { done(`Файл зібрано: частин ${list.length}, ${mb(await api.packMods(list.filter((p) => p.mod).map((p) => p.mod!.id), { ...f, name: f.name.trim(), author: f.author.trim() }, to, list.filter((p) => p.project).map((p) => p.project!.id)))}`); } catch (e) { setErr(String(e)); setBusy(false); }
  };
  const L = 'flex flex-col gap-gutter-xs font-label text-label-sm';
  return (
    <Modal title="Зібрати редукс в один файл" onClose={onClose}>
      <p className="text-on-surface-variant">Вийде файл .hudpack із частинами: {list.length}. У HUD+ його можна додати одним рухом на будь-якому комп'ютері.</p>
      <div className="grid grid-cols-[1fr_1fr_96px] gap-gutter-md"><label className={L}>Назва<input className="field" maxLength={60} value={f.name} onChange={set('name')} /></label><label className={L}>Хто зібрав<input className="field" maxLength={60} placeholder="Ваш нік" value={f.author} onChange={set('author')} /></label><label className={L}>Версія<input className="field" maxLength={12} value={f.version} onChange={set('version')} /></label></div>
      <label className="flex items-start gap-gutter-sm cursor-pointer"><Tick on={mine} set={setMine} label="Підтвердити права" /><span>Файл лише для мене, або автори частин дозволили їх поширювати.</span></label>
      {err && <p role="alert" className="text-error break-words">{err}</p>}
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={busy || !mine || !f.name.trim() || !f.author.trim() || !/^\d+\.\d+\.\d+$/.test(f.version)} onClick={() => void go()}><Icon n="box" />{busy ? 'Збираємо…' : 'Зберегти .hudpack'}</button></div>
    </Modal>
  );
}

export function NewBuild({ onClose, done, say }: { onClose: () => void; done: (b: Build) => void; say: Say }) {
  const [name, setName] = useState('');
  return <Modal title="Новий редукс" onClose={onClose}><form className="flex flex-col gap-gutter-md" onSubmit={(e) => { e.preventDefault(); api.saveBuild({ name, parts: [] }).then(done).catch((x) => say(String(x), true)); }}><label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва<input autoFocus className="field" maxLength={60} placeholder="Наприклад, Мій зимовий редукс" value={name} onChange={(e) => setName(e.target.value)} /></label><p className="text-on-surface-variant">Це порожня збірка. Далі ви додаєте в неї зброю та розділи з будь-яких редуксів.</p><div className="flex justify-end gap-gutter-sm"><button type="button" className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!name.trim()}>Створити</button></div></form></Modal>;
}
