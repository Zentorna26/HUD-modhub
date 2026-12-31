import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, fileName, role, shortPath, weaponName, type Project, type Status, type View } from './api';
import { Pack } from './Pack';
import { Preview, type Shoot } from './Preview';
import { Head, Icon, Modal, Ticks } from './ui';

const LABEL: Record<Status['phase'], string> = { idle: 'Стежимо', waiting: 'Чекає на гру', working: 'Вставляємо', applied: 'У грі', error: 'Помилка', paused: 'Пауза' };
const TONE: Record<Status['phase'], string> = {
  idle: 'bg-primary-container border-primary/40 text-on-primary-container', working: 'bg-primary-container border-primary/40 text-on-primary-container', applied: 'bg-primary-container border-primary/40 text-on-primary-container',
  waiting: 'bg-warning/10 border-warning/50 text-warning', error: 'bg-error/10 border-error/50 text-error', paused: 'bg-surface-container-high border-outline-variant text-on-surface-variant',
};

export function ProjectScreen({ p, status, author, running, reload, say }: { p: Project; author: string; status: Status; running: boolean; reload: () => void; say: (m: string, bad?: boolean) => void }) {
  const [view, setView] = useState<View | null>(null);
  const [rev, setRev] = useState(0);
  const [drop, setDrop] = useState(false);
  const [ask, setAsk] = useState<string[]>([]);
  const [pack, setPack] = useState(false);
  const shoot = useRef<Shoot | null>(null);
  const [undo, setUndo] = useState(false);
  const fail = useCallback((e: unknown) => say(String(e), true), [say]);
  const refresh = useCallback(() => { api.view(p.id).then(setView).catch(fail); setRev((r) => r + 1); }, [p.id, fail]);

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

  const pick = async () => { const f = await open({ multiple: true, filters: [{ name: 'Текстури', extensions: ['png', 'ytd'] }] }); if (f) await add(f); };
  const toggle = (auto: boolean, downloads: boolean) => api.update(p.id, auto, downloads).then(reload).catch(fail);
  const rollback = (all: boolean) => { setUndo(false); api.rollback(p.id, all).then((n) => { say(n ? 'Файли гри повернуто. Автовставку призупинено.' : 'Змін немає'); reload(); refresh(); }).catch(fail); };

  const done = status.phase === 'applied';
  const has = done || status.phase === 'waiting' || status.phase === 'working';
  const steps = [
    ['Нова текстура', has ? 'Знайдено' : 'Очікуємо', has], ['Збірка .ytd', done || status.phase === 'working' ? 'DDS + mipmaps' : 'Автоматично', done || status.phase === 'working'],
    ['Заміна в .rpf', done ? 'Бекап збережено' : status.phase === 'waiting' ? 'Після закриття гри' : 'З бекапом', done],
  ] as const;

  return (
    <main className="flex flex-col gap-gutter-lg">
      <section className="grid lg:grid-cols-12 gap-gutter-lg items-stretch">
        <div className="lg:col-span-5"><Head over={weaponName(p.weapon).toUpperCase()} note={p.auto ? 'AUTO-SYNC ON' : 'AUTO-SYNC OFF'} title={p.name} text="Збережіть текстуру в папку проєкту або перетягніть у це вікно. Решту зробить HUD+." /></div>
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
      </section>

      <section className="card flex flex-wrap items-center justify-between gap-gutter-md p-gutter-md">
        <div className="flex flex-wrap gap-x-gutter-lg gap-y-gutter-sm">
          <label className="flex items-center gap-gutter-sm cursor-pointer"><input type="checkbox" className="check" checked={p.auto} onChange={(e) => toggle(e.target.checked, p.downloads)} />Вставляти автоматично</label>
          <label className="flex items-center gap-gutter-sm cursor-pointer"><input type="checkbox" className="check" checked={p.downloads} onChange={(e) => toggle(p.auto, e.target.checked)} />Забирати із «Завантажень»</label>
        </div>
        <div className="flex flex-wrap gap-gutter-sm">
          <button className="btn-2" onClick={() => api.openFolder(p.id).catch(fail)}><Icon n="folder" />Папка проєкту</button>
          <button className="btn-2" onClick={() => setPack(true)}><Icon n="box" />Зібрати мод</button>
          <button className="btn-1" onClick={pick}><Icon n="add" />Додати текстуру</button>
        </div>
      </section>

      <section className="grid lg:grid-cols-12 gap-gutter-lg">
        <article className="card lg:col-span-4 flex flex-col gap-gutter-md p-gutter-lg">
          <div><h2 className="font-headline text-headline-md">Текстури</h2><p className="text-body-sm text-on-surface-variant">Чинні версії лежать у папці «з гри».</p></div>
          <ul className="flex flex-col gap-gutter-sm">
            {view?.slots.filter((s) => s.file || !/decal|pal$/i.test(s.texture)).map((s) => (
              <li key={s.texture} title={s.inside.join('\n')} className={`flex items-center justify-between gap-gutter-md px-gutter-md py-gutter-sm rounded-md border ${s.file ? 'bg-primary-container/60 border-primary/60 glow' : 'bg-surface-container-low/80 border-outline-variant/70'}`}>
                <span className="min-w-0"><span className="block font-label text-label-lg">{role(s.texture)}</span><span className="mono block break-all select-text">{s.texture}</span></span>
                <span className="shrink-0 text-right"><span className="mono block">{s.width}×{s.height}</span><span className={`text-body-sm ${s.file ? 'text-primary' : 'text-outline'}`}>{s.file ? 'Ваша' : 'З гри'}</span></span>
              </li>
            ))}
            {view?.whole.map((f) => <li key={f} className="px-gutter-md py-gutter-sm rounded-md border bg-primary-container/60 border-primary/60"><span className="block font-label text-label-lg">Готовий файл</span><span className="mono break-all">{f}</span></li>)}
          </ul>
        </article>
        <article className="card lg:col-span-8 flex flex-col gap-gutter-md p-gutter-lg min-h-[420px]">
          <header className="flex items-center justify-between gap-gutter-md"><h2 className="font-headline text-headline-md">Перегляд</h2><span className="mono">Крутіть мишею, наближуйте коліщатком</span></header>
          <Preview id={p.id} rev={rev} load={api.scene} shoot={shoot} />
        </article>
      </section>

      <section className="card flex flex-col gap-gutter-md p-gutter-lg">
        <header className="flex flex-wrap items-center justify-between gap-gutter-sm">
          <div><h2 className="font-headline text-headline-md">Зміни в архіві гри</h2><p className="mono select-text" title={p.archive}>{shortPath(p.archive)}</p></div>
          <div className="flex gap-gutter-sm">
            <button className="btn-2" disabled={!view?.changes.length || running} onClick={() => rollback(false)}><Icon n="history" />Скасувати останню</button>
            <button className="btn-2" disabled={!view?.changes.length || running} onClick={() => setUndo(true)}>Повернути все</button>
          </div>
        </header>
        {running && !!view?.changes.length && <p className="text-body-sm text-warning">Щоб повернути файли, закрийте гру та OpenIV.</p>}
        {view?.changes.length ? <ol className="flex flex-col divide-y divide-outline-variant/40">{[...view.changes].reverse().slice(0, 6).map((c, i) => <li key={c.id} className="flex items-center justify-between gap-gutter-md py-gutter-sm"><span className="flex gap-gutter-md min-w-0"><span className="font-mono text-mono-sm text-primary pt-[3px]">{String(c.id).padStart(3, '0')}</span><span className="break-words min-w-0">{c.label}</span></span>{!i && <span className="mono shrink-0">Остання</span>}</li>)}</ol>
          : <p className="text-on-surface-variant">HUD+ ще нічого не змінював у цьому архіві.</p>}
      </section>

      {drop && <div className="fixed inset-4 z-50 rounded-xl border-2 border-dashed border-primary bg-surface-dim/90 flex flex-col items-center justify-center gap-gutter-md pointer-events-none"><Icon n="upload" className="text-[48px] text-primary" /><p className="font-headline text-headline-lg">Відпустіть, щоб додати в проєкт</p></div>}
      {ask[0] && view && (
        <Modal key={ask[0]} title="Що це за текстура?" onClose={() => setAsk((a) => a.slice(1))}>
          <p className="text-on-surface-variant">Назва <span className="font-mono text-on-surface break-all">{fileName(ask[0])}</span> не збігається з жодною текстурою зброї. Оберіть, яку вона замінює.</p>
          <div className="flex flex-col gap-gutter-sm overflow-auto">
            {view.slots.map((s) => <button key={s.texture} className="btn-2 !justify-between !py-3" onClick={() => api.add(p.id, [ask[0]], s.texture).then(() => { setAsk((a) => a.slice(1)); refresh(); }).catch(fail)}><span>{role(s.texture)}</span><span className="mono break-all text-right">{s.texture} · {s.width}×{s.height}</span></button>)}
          </div>
        </Modal>
      )}
      {pack && view && <Pack p={p} view={view} author={author} cover={shoot.current?.() ?? null} onClose={() => setPack(false)} done={(m) => { setPack(false); say(m); reload(); }} />}
      {undo && (
        <Modal title="Повернути всі файли?" onClose={() => setUndo(false)}>
          <p>Буде скасовано змін: {view?.changes.length}. Архів стане таким, яким був до першої вставки через HUD+, разом зі змінами інших проєктів і модів у ньому. PNG у папках проєктів залишаться.</p>
          <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={() => setUndo(false)}>Скасувати</button><button className="btn-1" onClick={() => rollback(true)}>Повернути все</button></div>
        </Modal>
      )}
    </main>
  );
}
