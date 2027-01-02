import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, fileName, mb, role, shortPath, modOf, type Mod, type Project, type Standard, type Status, type View } from './api';
import { GlowPanel, useGlow } from './Glow';
import { Others } from './Others';
import { Pack } from './Pack';
import { Preview, type Shoot } from './Preview';
import { Rename, Head, Icon, Modal, Switch, Ticks, type Back } from './ui';

const LABEL: Record<Status['phase'], string> = { idle: 'Стежимо', waiting: 'Чекає на гру', working: 'Вставляємо', applied: 'У грі', error: 'Помилка', paused: 'Вимкнено' };
const IDLE: Status = { phase: 'idle', text: 'Стежимо за папкою', lines: [] };
export const statusOf = (all: Record<string, Status>, p: Project): Status => all[p.id] ?? (p.auto ? IDLE : { phase: 'paused', text: 'Скін вимкнено', lines: [] });
const TONE: Record<Status['phase'], string> = {
  idle: 'bg-primary-container border-primary/40 text-on-primary-container', working: 'bg-primary-container border-primary/40 text-on-primary-container', applied: 'bg-primary-container border-primary/40 text-on-primary-container',
  waiting: 'bg-warning/10 border-warning/50 text-warning', error: 'bg-error/10 border-error/50 text-error', paused: 'bg-surface-container-high border-outline-variant text-on-surface-variant',
};

/** Спершу те, що перемальовують найчастіше: колір, далі рельєф і блиск, наліпки й палітра. */
const order = (t: string) => (/decal|pal$/i.test(t) ? 4 : /_(n|nm|s|sm)$/i.test(t) ? 2 : 0) + +/_mag/i.test(t);

/** Вмикає або вимикає скін і пояснює, що гравець побачить далі. */
export async function flip(p: Project, on: boolean) {
  const r = await api.switch(p.id, on);
  if (on) return '';
  if (r.queued) return 'Скін вимкнеться, щойно закриєте гру';
  return r.stuck ? 'Вимкнено, але ці самі файли стояли в грі ще до HUD+, тому вигляд не зміниться' : r.left.length ? `Скін вимкнено. На цій зброї лишилося: ${r.left.join(', ')}` : 'Скін прибрано з гри';
}

/** `inside`: редактор скіна всередині власного редуксу. Перемикач і назва там уже є в рядку. */
export function ProjectScreen({ p, mods, projects, toMods, status, author, running, reload, say, back, inside }: { inside?: () => void; back?: Back; projects: Project[]; /** Мод, уже зібраний із цього проєкту. */ mods: Mod[]; toMods: (p: Project) => Promise<void>; p: Project; author: string; status: Status; running: boolean; reload: () => void; say: (m: string, bad?: boolean) => void }) {
  const [view, setView] = useState<View | null>(null);
  const [rev, setRev] = useState(0);
  const [std, setStd] = useState<Standard | null>(null);
  const [noStd, setNoStd] = useState('');
  const [side, setSide] = useState<'std' | 'mine' | null>(null);
  const [zoom, setZoom] = useState<{ name: string; image: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [adding, setAdding] = useState(false);
  const [naming, setNaming] = useState(false);
  // Картинка скіна для списку проєктів і обкладинка мода.
  const snap = useRef(0);
  const shot = (mine: boolean) => { clearTimeout(snap.current); if (mine) snap.current = window.setTimeout(() => { const c = shoot.current?.(); if (c) api.setCover(p.id, c).catch(() => {}); }, 500); };
  useEffect(() => () => clearTimeout(snap.current), []);
  const [drop, setDrop] = useState(false);
  const [ask, setAsk] = useState<string[]>([]);
  const [pack, setPack] = useState(false);
  const shoot = useRef<Shoot | null>(null);
  const glow = useGlow('project', p.id, true, rev);
  const [undo, setUndo] = useState(false);
  const fail = useCallback((e: unknown) => say(String(e), true), [say]);
  const refresh = useCallback(() => { api.view(p.id).then(setView).catch(fail); setRev((r) => r + 1); reload(); }, [p.id, fail, reload]);

  useEffect(() => { let live = true; api.standard(p.id).then((v) => live && setStd(v)).catch((e) => live && setNoStd(String(e))); return () => { live = false; }; }, [p.id]);
  useEffect(refresh, [refresh, status.phase, status.text, status.lines.join()]);
  const add = useCallback(async (paths: string[]) => {
    try {
      const left = await api.add(p.id, paths);
      setAsk(left);
      if (left.length < paths.length) say('Файли додано в проєкт');
      refresh();
    } catch (e) { fail(e); }
  }, [p.id, refresh, say, fail]);
  useEffect(() => {
    const off = getCurrentWebview().onDragDropEvent((e) => {
      setDrop(e.payload.type === 'enter' || e.payload.type === 'over');
      if (e.payload.type === 'drop' && e.payload.paths.length) void add(e.payload.paths);
    });
    return () => { void off.then((f) => f()); };
  }, [add]);

  const pick = async () => { const f = await open({ multiple: true, filters: [{ name: 'Скін', extensions: ['png', 'ytd', 'ydr', 'zip', 'hudmod'] }] }); if (f) await add(f); };
  const [turning, setTurning] = useState(false);
  const turn = async (on: boolean) => { setTurning(true); await flip(p, on).then((m) => { if (m) say(m); }).catch(fail); setTurning(false); reload(); refresh(); };
  const rollback = () => { setUndo(false); api.rollback(p.id, true).then((n) => { say(n ? 'Файли гри повернуто, скіни вимкнено' : 'Змін немає'); reload(); refresh(); }).catch(fail); };

  const put = async (texture: string) => { const f = await open({ filters: [{ name: 'PNG', extensions: ['png'] }] }); if (f) api.add(p.id, [f], texture).then(() => { say('Файл додано в проєкт'); setSide('mine'); refresh(); }).catch(fail); };
  const out = async (what: string | null) => {
    const x = what === null ? 'zip' : /\.(ytd|ydr)$/i.exec(what)?.[1] ?? 'png';
    const name = what === null ? `${p.weapon} стандартні файли.zip` : x === 'png' ? `${what}.png` : what;
    const to = await save({ defaultPath: name, filters: [{ name: x.toUpperCase(), extensions: [x] }] });
    if (!to) return;
    setBusy(true);
    await api.standardSave(p.id, what, to).then(() => say(`Збережено: ${fileName(to)}`)).catch(fail);
    setBusy(false);
  };
  const drop1 = (file: string) => api.drop(p.id, file).then((game) => { say(game ? 'Файл прибрано, зміну в грі скасовано' : p.auto ? 'Файл прибрано з проєкту' : 'Файл прибрано з проєкту. Гру не змінено, бо скін вимкнено'); refresh(); }).catch(fail);

  // Текстури гри разом зі стандартними: у різних версіях зброї набір трохи відрізняється.
  const key = (t: string) => t.toLowerCase();
  const rows = [
    ...(view?.slots ?? []).map((s) => { const o = std?.textures.find((t) => key(t.name) === key(s.texture)); return { name: s.texture, width: (s.file ? null : o?.width) ?? s.width, height: (s.file ? null : o?.height) ?? s.height, std: !!o, mine: s.file, slot: true, image: s.image ?? o?.image ?? null }; }),
    ...(view ? std?.textures ?? [] : []).filter((t) => !view!.slots.some((s) => key(s.texture) === key(t.name))).map((t) => ({ name: t.name, width: t.width, height: t.height, std: true, mine: false, slot: false, image: t.image })),
  ].sort((a, b) => order(a.name) - order(b.name));
  const own = !!view && (view.whole.length > 0 || view.slots.some((s) => s.file));
  const now = noStd ? 'mine' : side ?? (own ? 'mine' : 'std');

  const done = status.phase === 'applied';
  const has = done || status.phase === 'waiting' || status.phase === 'working';
  const steps = [
    ['Нова текстура', has ? 'Знайдено' : 'Очікуємо', has], ['Збірка .ytd', done || status.phase === 'working' ? 'DDS + mipmaps' : 'Автоматично', done || status.phase === 'working'],
    ['Заміна в .rpf', done ? 'Бекап збережено' : status.phase === 'waiting' ? 'Після закриття гри' : 'З бекапом', done],
  ] as const;

  const Box = inside ? 'div' : 'main';
  return (
    <Box className={`flex flex-col ${inside ? 'gap-gutter-md' : 'gap-gutter-lg'}`}>
      {!inside && <section className="grid lg:grid-cols-12 gap-gutter-lg items-stretch">
        <div className="lg:col-span-5"><Head back={back!} title={p.name} text="Перетягніть сюди свою текстуру, .ytd, .ydr або ZIP. Решту зробить HUD+." /><button className="btn-2 mt-gutter-sm" onClick={() => setNaming(true)}>Перейменувати</button></div>
        <article aria-live="polite" className="card relative lg:col-span-7 flex flex-col justify-between gap-gutter-md p-gutter-lg">
          <Ticks />
          <header className="flex items-start justify-between gap-gutter-md">
            <div className="flex items-start gap-gutter-sm min-w-0"><Icon n={status.phase === 'error' ? 'warning' : 'sync'} className="text-headline-md text-primary" />
              <div className="min-w-0"><h2 className="font-headline text-title-md break-words">{status.text}</h2><p className="mono truncate" title={status.lines.join('\n')}>{status.lines[0] ?? shortPath(p.archive)}{status.lines.length > 1 && ` та ще ${status.lines.length - 1}`}</p></div></div>
            <span className={`shrink-0 px-gutter-sm py-gutter-xs rounded-full border font-mono text-mono-sm ${TONE[status.phase]}`}>{LABEL[status.phase]}</span>
          </header>
          <ol className="grid grid-cols-3 gap-gutter-md pt-gutter-sm border-t border-outline-variant/40">
            {steps.map(([t, n, on], i) => <li key={t} className="flex flex-col gap-gutter-xs"><span className={`h-1 rounded-full mb-gutter-xs ${on ? 'bg-primary' : status.phase === 'waiting' && i === 2 ? 'bg-warning' : 'bg-outline-variant'}`} /><span className="font-label text-label-sm">{t}</span><span className="mono">{n}</span></li>)}
          </ol>
        </article>
      </section>}

      <section className={`flex flex-wrap items-center justify-between gap-gutter-md ${inside ? '' : 'card p-gutter-md'}`}>
        <div className="flex flex-wrap gap-x-gutter-lg gap-y-gutter-sm">
          {inside ? <p className={`self-center text-body-sm ${status.phase === 'error' ? 'text-error' : status.phase === 'waiting' ? 'text-warning' : 'text-on-surface-variant'}`}>{own ? status.text : 'Тут стандартна зброя. Перетягніть сюди свою текстуру, .ytd, .ydr або ZIP.'}</p> : <Switch on={p.auto} set={(v) => void turn(v)} disabled={turning} label="Скін у грі"><span><span className="block font-label text-label-lg">Скін у грі: {turning ? 'змінюємо…' : p.wait ? (p.auto ? 'увімкнеться' : 'вимкнеться') : p.auto ? 'увімкнено' : 'вимкнено'}</span><span className="block text-body-sm text-on-surface-variant">{p.wait ? 'Щойно закриєте гру' : !p.auto ? 'Файли проєкту на місці, у гру не потрапляють' : own ? 'Нові файли вставляються самі' : 'З\'явиться, щойно додасте файл'}</span></span></Switch>}
          <label className="flex items-center gap-gutter-sm cursor-pointer"><input type="checkbox" className="check" checked={p.downloads} onChange={(e) => api.downloads(p.id, e.target.checked).then(reload).catch(fail)} />Забирати із «Завантажень»</label>
        </div>
        <div className="flex flex-wrap gap-gutter-sm">
          <button className="btn-2" onClick={() => api.openFolder(p.id).catch(fail)}><Icon n="folder" />Папка проєкту</button>
          <button className="btn-2" disabled={!own || adding} title={own ? 'Зберегти скін у бібліотеці, щоб вмикати його там і збирати паки' : 'Спершу додайте свій скін'} onClick={() => { setAdding(true); void toMods(p).finally(() => setAdding(false)); }}><Icon n="library" />{adding ? 'Додаємо…' : modOf(mods, p) ? 'Оновити в «Моїх модах»' : 'В «Мої моди»'}</button>
          {inside ? <button className="btn-2" onClick={inside}>Відкрити окремо</button> : <button className="btn-2" onClick={() => setPack(true)}><Icon n="box" />Зібрати мод</button>}
          <button className="btn-1" onClick={pick}><Icon n="add" />{own ? 'Вибрати інший скін' : 'Додати скін'}</button>
        </div>
        {!inside && <Others me={'project:' + p.id} mods={mods} projects={projects} />}
      </section>

      <section className="grid lg:grid-cols-12 gap-gutter-lg">
        <article className="card lg:col-span-5 flex flex-col gap-gutter-md p-gutter-lg lg:h-[720px]">
          <header className="flex items-start justify-between gap-gutter-md">
            <div className="min-w-0"><h2 className="font-headline text-headline-md">Файли зброї</h2><p className="text-body-sm text-on-surface-variant">{noStd ? 'Стандартних файлів немає.' : 'Завантажте стандартний файл, перемалюйте й додайте назад.'}</p></div>
            <button className="btn-2 shrink-0" disabled={!std || busy} title="Усі текстури в PNG та файли гри одним ZIP" onClick={() => void out(null)}><Icon n="download" />Усе в ZIP</button>
          </header>
          <div className="flex-1 min-h-0 overflow-y-auto flex flex-col gap-gutter-md pr-gutter-xs">
            {noStd && <p className="text-body-sm text-warning break-words">{noStd}</p>}
            {std && !std.sure && <p className="text-body-sm text-warning">Архіви з цією зброєю змінювали ще до HUD+, тому тут файли з вашої гри, а не точно оригінали Rockstar.</p>}
            <ul aria-label="Текстури" className="flex flex-col gap-gutter-sm">
              {rows.map((t) => (
                <li key={t.name} className={`flex items-center gap-gutter-sm p-gutter-sm rounded-md border ${t.mine ? 'bg-primary-container/60 border-primary/60 glow' : 'bg-surface-container-low/80 border-outline-variant/70'}`}>
                  {t.image ? <button aria-label={`Збільшити ${t.name}`} className="checker shrink-0 w-14 h-14 rounded border border-outline-variant/60 overflow-hidden hover:border-primary" onClick={() => setZoom({ name: t.name, image: t.image! })}><img src={t.image} alt="" className="w-full h-full object-cover" /></button> : <span className="shrink-0 w-14 h-14 rounded border border-outline-variant/40" />}
                  <span className="flex-1 min-w-0"><span className="block font-label text-label-lg">{role(t.name)}</span><span className="mono block break-all select-text">{t.name}</span><span className="text-body-sm text-on-surface-variant">{t.width}×{t.height} · <span className={t.mine ? 'text-primary' : ''}>{t.mine ? 'Ваша' : t.std ? 'Стандартна' : 'З гри'}</span></span></span>
                  <span className="shrink-0 flex gap-gutter-xs">
                    {t.std && <button className="btn-2 !px-2" disabled={busy} title="Завантажити стандартну, PNG" aria-label={`Завантажити стандартну ${t.name}`} onClick={() => void out(t.name)}><Icon n="download" /></button>}
                    {t.slot && <button className="btn-2 !px-2" title="Поставити свою" aria-label={`Поставити свою ${t.name}`} onClick={() => void put(t.name)}><Icon n="upload" /></button>}
                    {t.mine && <button className="btn-2 !px-2" disabled={p.auto && running} title="Прибрати мою" aria-label={`Прибрати мою ${t.name}`} onClick={() => void drop1(`${t.name}.png`)}><Icon n="delete" /></button>}
                  </span>
                </li>
              ))}
            </ul>
            {!!view?.whole.length && <section className="flex flex-col gap-gutter-sm"><h3 className="font-headline text-title-md">Мої цілі файли</h3>{view.whole.map((f) => <div key={f} className="flex items-center justify-between gap-gutter-sm px-gutter-sm py-gutter-xs rounded-md border bg-primary-container/60 border-primary/60"><span className="mono break-all">{f}</span><button className="btn-2 !px-2" disabled={p.auto && running} title="Прибрати мій файл" aria-label={`Прибрати мій ${f}`} onClick={() => void drop1(f)}><Icon n="delete" /></button></div>)}</section>}
            {!!std && <section className="flex flex-col gap-gutter-sm"><h3 className="font-headline text-title-md">Файли гри для OpenIV</h3><ul className="flex flex-col divide-y divide-outline-variant/40">{std.files.map((f) => <li key={f.name} className="flex items-center justify-between gap-gutter-sm py-gutter-xs"><span className="min-w-0"><span className="block break-all select-text font-mono text-mono-sm">{f.name}</span><span className="text-body-sm text-on-surface-variant">{/ydr$/i.test(f.name) ? 'Модель' : 'Текстури'} · {mb(f.size)}</span></span><button className="btn-2 !px-2" disabled={busy} title="Завантажити" aria-label={`Завантажити ${f.name}`} onClick={() => void out(f.name)}><Icon n="download" /></button></li>)}</ul></section>}
          </div>
        </article>
        <article className="card lg:col-span-7 flex flex-col gap-gutter-md p-gutter-lg min-h-[420px] lg:h-[720px]">
          <header className="flex flex-wrap items-center justify-between gap-gutter-sm"><h2 className="font-headline text-headline-md">Перегляд</h2>
            {!noStd && <div role="group" aria-label="Що показувати" className="flex gap-gutter-xs p-gutter-xs rounded-full border border-outline-variant/60 bg-surface-container-low">{([['std', 'Стандартна'], ['mine', own ? 'Мій скін' : 'Зараз у грі']] as const).map(([k, t]) => <button key={k} aria-pressed={now === k} onClick={() => setSide(k)} className={`btn px-gutter-md py-1 !rounded-full text-label-sm border ${now === k ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-transparent text-on-surface-variant hover:text-on-surface'}`}>{t}</button>)}</div>}
          </header>
          {view && <Preview id={p.id} rev={rev} load={now === 'std' ? api.standardScene : api.scene} shoot={shoot} glow={now === 'std' ? undefined : glow.values} hot={now === 'std' ? null : glow.hot} found={(f) => { glow.setFound(f); shot(now === 'mine' && own); }} />}
          {now === 'mine' && <div className="flex flex-col max-h-[300px] empty:hidden"><GlowPanel g={glow} active={p.auto} running={running} say={say} saved={reload} /></div>}
          <p className="mono">{now === 'std' && std ? `Стандартні файли: ${shortPath(std.from)}` : 'Крутіть мишею, наближуйте коліщатком'}</p>
        </article>
      </section>

      {!inside && <section className="card flex flex-col gap-gutter-md p-gutter-lg">
        <header className="flex flex-wrap items-center justify-between gap-gutter-sm">
          <div><h2 className="font-headline text-headline-md">Зміни в архіві гри</h2><p className="mono select-text" title={p.archive}>{shortPath(p.archive)}</p></div>
          <div className="flex gap-gutter-sm">
            <button className="btn-2" disabled={!view?.changes.length || running} onClick={() => setUndo(true)}><Icon n="history" />Повернути все</button>
          </div>
        </header>
        {running && !!view?.changes.length && <p className="text-body-sm text-warning">Щоб повернути файли, закрийте гру та OpenIV.</p>}
        {view?.changes.length ? <ol className="flex flex-col divide-y divide-outline-variant/40">{[...view.changes].reverse().slice(0, 6).map((c, i) => <li key={c.id} className="flex items-center justify-between gap-gutter-md py-gutter-sm"><span className="flex gap-gutter-md min-w-0"><span className="font-mono text-mono-sm text-primary pt-[3px]">{String(c.id).padStart(3, '0')}</span><span className="break-words min-w-0">{c.label}</span></span>{!i && <span className="mono shrink-0">Остання</span>}</li>)}</ol>
          : <p className="text-on-surface-variant">HUD+ ще нічого не змінював у цьому архіві.</p>}
      </section>}

      {drop && <div className="fixed inset-4 z-50 rounded-xl border-2 border-dashed border-primary bg-surface-dim/90 flex flex-col items-center justify-center gap-gutter-md pointer-events-none"><Icon n="upload" className="text-[48px] text-primary" /><p className="font-headline text-headline-lg">Відпустіть, щоб додати в проєкт</p></div>}
      {zoom && <Modal title={role(zoom.name)} onClose={() => setZoom(null)}><div className="checker rounded-md flex justify-center p-gutter-sm"><img src={zoom.image} alt={zoom.name} className="max-h-[60vh] object-contain" /></div><p className="mono break-all select-text">{zoom.name}</p></Modal>}
      {ask[0] && view && (
        <Modal key={ask[0]} title="Що це за текстура?" onClose={() => setAsk((a) => a.slice(1))}>
          <p className="text-on-surface-variant">Назва <span className="font-mono text-on-surface break-all">{fileName(ask[0])}</span> не збігається з жодною текстурою зброї. Оберіть, яку вона замінює.</p>
          <div className="flex flex-col gap-gutter-sm overflow-auto">
            {view.slots.map((s) => <button key={s.texture} className="btn-2 !justify-between !py-3" onClick={() => api.add(p.id, [ask[0]], s.texture).then(() => { setAsk((a) => a.slice(1)); refresh(); }).catch(fail)}><span>{role(s.texture)}</span><span className="mono break-all text-right">{s.texture} · {s.width}×{s.height}</span></button>)}
          </div>
        </Modal>
      )}
      {naming && <Rename title="Перейменувати проєкт" name={p.name} note="Папка проєкту на диску лишиться зі старою назвою." onClose={() => setNaming(false)} done={(n) => { setNaming(false); void api.rename(p.id, n).then(reload).catch(fail); }} />}
      {pack && view && <Pack p={p} view={view} author={author} cover={now === 'std' ? null : shoot.current?.() ?? null} onClose={() => setPack(false)} done={(m) => { setPack(false); say(m); reload(); }} />}
      {undo && (
        <Modal title="Повернути всі файли?" onClose={() => setUndo(false)}>
          <p>Буде скасовано змін: {view?.changes.length}. Архів стане таким, яким був до першої вставки через HUD+, разом зі змінами інших проєктів і модів у ньому. Файли в папках проєктів залишаться. Щоб прибрати лише цей скін, вистачить перемикача «Скін у грі».</p>
          <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setUndo(false)}>Скасувати</button><button className="btn-1" onClick={rollback}>Повернути все</button></div>
        </Modal>
      )}
    </Box>
  );
}
