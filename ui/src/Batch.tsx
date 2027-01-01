import { useEffect, useState } from 'react';
import { api, type Redux, type Step, type Variant } from './api';
import { fullName } from './parts';
import { Icon, Modal, Tick } from './ui';

/** Записи, які додали одним разом. */
export type Batch = { key: string; name: string; list: Redux[] };
export function batchesOf(list: Redux[]): Batch[] {
  const m = new Map<string, Batch>();
  for (const r of list) { const b = m.get(r.batch) ?? { key: r.batch, name: r.set, list: [] }; b.list.push(r); m.set(r.batch, b); }
  return [...m.values()];
}

/** Назву набору вже написано в заголовку. */
export const within = (name: string, set: string) => { const n = name.startsWith(`${set}: `) ? name.slice(set.length + 2) : name; return /\.rpf$/i.test(n) ? n : n[0]?.toUpperCase() + n.slice(1); };
/** Підписи варіантів однієї зброї без спільного початку. */
function labels(v: Variant[]): string[] {
  const all = v.map((x) => [x.archive, x.dir].filter(Boolean).join('/').split('/').filter(Boolean));
  let n = 0;
  while (all.every((a) => a.length > n && a[n] === all[0][n])) n++;
  return all.map((a) => a.slice(n).join(' / ') || 'Основний');
}

const some = (l: string[], n: number) => l.slice(0, n).join(', ') + (l.length > n ? ` та ще ${l.length - n}` : '');
const pieces = (s: Step) => [s.guns.length && `зброя: ${s.guns.length}`, s.places && `окремі файли: ${s.places}`].filter(Boolean).join(', ');

function Variants({ name, value, list, set, disabled, hint }: { name: string; value: string; list: string[][]; set: (v: string) => void; disabled: boolean; hint?: string }) {
  return <label className="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-center gap-gutter-sm text-body-sm"><span className="break-words">{name}</span><select className="field !py-1.5 !text-body-sm" disabled={disabled} value={value} onChange={(e) => set(e.target.value)}>{hint && <option value="" disabled>{hint}</option>}{list.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></label>;
}

/** Одне вікно: що знайдено, куди стане і що поставити не вийде. */
export function BatchDialog({ b, skipped, running, onClose, done, say, moved }: { b: Batch; /** Чого HUD+ не взяв з архіву. */ skipped: string[]; running: boolean; onClose: () => void; done: () => void; say: (m: string, bad?: boolean) => void; moved: () => Promise<unknown> }) {
  const [plan, setPlan] = useState<Step[] | null>(null);
  const [pick, setPick] = useState<Set<string>>(new Set());
  /** «запис|зброя» → номер варіанта. */
  const [chosen, setChosen] = useState<Record<string, number>>({});
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const ids = b.list.map((r) => r.id).join();
  const load = () => api.plan(ids.split(',')).then((p) => { setPlan(p); setPick(new Set(p.filter((s) => s.on).map((s) => s.id))); }).catch((e) => setErr(String(e)));
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { void load(); }, [ids]);
  // Той самий файл гри може замінити лише один варіант.
  const flip = (s: Step, on: boolean) => setPick((p) => { const n = new Set(p); if (!on) { n.delete(s.id); return n; } if (s.kind === 'file') for (const x of plan!) if (x.kind === 'file' && x.target === s.target) n.delete(x.id); return n.add(s.id); });
  const target = (s: Step, t: string) => api.reduxTarget(s.id, t).then(async () => { await moved(); setPlan(null); await load(); }).catch((e) => setErr(String(e)));
  // Папка варіанта, спільна для кількох зброй, дає вибрати його для всіх одразу.
  const multi = (s: Step) => s.guns.filter((g) => g.variants.length > 1);
  const sets = (s: Step) => { const n = new Map<string, number>(); for (const g of multi(s)) for (const l of new Set(labels(g.variants).map((l) => l.split(' / ')[0]))) n.set(l, (n.get(l) ?? 0) + 1); return [...n].filter(([, k]) => k > 1).map(([l]) => l); };
  const everyGun = (s: Step, set: string) => setChosen((c) => ({ ...c, ...Object.fromEntries(multi(s).flatMap((g) => { const i = labels(g.variants).findIndex((l) => l.split(' / ')[0] === set); return i < 0 ? [] : [[`${s.id}|${g.name}`, i]]; })) }));
  const go = async () => {
    setBusy(true); setErr('');
    const list = plan!.filter((s) => pick.has(s.id));
    try {
      const r = await api.installAll(b.key, b.name, list.map((s) => ({ id: s.id, force: s.force, variants: Object.fromEntries(multi(s).map((g) => [g.name, g.variants[chosen[`${s.id}|${g.name}`] ?? 0]])) })), Object.fromEntries(list.flatMap((s) => s.guns).map((g) => [g.name, fullName(g.name)])));
      if (r.queued) { say(`${b.name}: стане, щойно закриєте гру`); done(); await moved(); return; }
      const text = [r.files && `файлів гри: ${r.files}`, r.mods && `скінів і наборів файлів: ${r.mods}`].filter(Boolean).join(', ');
      say(`${b.name}: стоїть у грі (${text})${r.failed.length ? `. Не стало: ${some(r.failed, 3)}` : ''}`, !!r.failed.length);
      done();
    } catch (e) { setErr(String(e)); setBusy(false); }
    await moved();
  };
  const lost = [...new Set(plan?.flatMap((s) => s.lost) ?? [])], wait = !plan && !err;
  return (
    <Modal title={b.name} onClose={() => !busy && onClose()}>
      {wait && <p className="py-gutter-lg text-center text-on-surface-variant">Дивимося, що тут і куди це стане…</p>}
      {plan && <div className="flex flex-col gap-gutter-md overflow-auto pr-gutter-xs">
        <p className="text-on-surface-variant">HUD+ поставить у гру все позначене. Попередні файли він збереже, тому повернути їх можна однією кнопкою.</p>
        <ul className="flex flex-col gap-gutter-sm">{plan.map((s) => { const on = pick.has(s.id), can = s.kind !== 'none' && !s.done; return (
          <li key={s.id} className={`flex items-start gap-gutter-md rounded-md border p-gutter-md ${on ? 'bg-primary-container/40 border-primary/50' : 'border-outline-variant/60'}`}>
            <Tick on={on || s.done} disabled={!can || busy} set={(v) => flip(s, v)} label={`Поставити ${s.name}`} />
            <span className="min-w-0 flex-1 flex flex-col gap-gutter-xs">
              <span className="font-label text-label-lg break-words">{within(s.name, b.name)}</span>
              {s.done ? <span className="text-body-sm text-primary">Уже стоїть у грі</span> : s.kind === 'file' ? <span className="text-body-sm break-words">Замінить файл гри <span className="font-mono text-mono-sm break-all">{s.target}</span></span> : s.kind === 'parts' ? <span className="text-body-sm">Стане в гру: {pieces(s)}</span> : null}
              {s.kind === 'parts' && !!s.guns.length && <span className="text-body-sm text-on-surface-variant break-words">{some(s.guns.map((g) => fullName(g.name)), 6)}</span>}
              {s.kind === 'parts' && on && !!multi(s).length && <span className="flex flex-col gap-gutter-xs pt-gutter-xs">
                <span className="text-body-sm">Кілька варіантів скіна. Оберіть, який поставити:</span>
                {multi(s).length > 1 && !!sets(s).length && <Variants name="Для всієї зброї" value="" list={sets(s).map((l) => [l, l])} set={(v) => everyGun(s, v)} disabled={busy} hint="Вибрати для всіх" />}
                {multi(s).map((g) => <Variants key={g.name} name={fullName(g.name)} value={String(chosen[`${s.id}|${g.name}`] ?? 0)} list={labels(g.variants).map((l, i) => [String(i), l])} set={(v) => setChosen((c) => ({ ...c, [`${s.id}|${g.name}`]: +v }))} disabled={busy} />)}
              </span>}
              {s.note && !s.done && <span className="text-body-sm text-warning break-words">{s.note[0].toUpperCase() + s.note.slice(1)}.</span>}
              {s.kind === 'none' && s.options.length > 1 && <select aria-label="Який файл гри замінити" className="field !py-1.5 font-mono !text-mono-sm" value="" onChange={(e) => void target(s, e.target.value)}><option value="" disabled>Який файл гри замінити?</option>{s.options.map((o) => <option key={o}>{o}</option>)}</select>}
            </span>
          </li>); })}</ul>
        {!!(lost.length || skipped.length) && <section className="rounded-md border border-warning/50 p-gutter-md flex flex-col gap-gutter-xs text-body-sm">
          <h3 className="font-label text-label-lg text-warning">Це поставити не вийде</h3>
          {!!lost.length && <details><summary className="cursor-pointer">Для них немає відомого місця в грі або HUD+ такі файли не міняє: {lost.length}</summary><p className="pt-gutter-xs break-all select-text font-mono text-mono-sm">{some(lost, 60)}</p></details>}
          {!!skipped.length && <details><summary className="cursor-pointer">HUD+ не бере програми, скрипти та нечитабельні файли: {skipped.length}</summary><p className="pt-gutter-xs break-all select-text font-mono text-mono-sm">{some(skipped, 40)}</p></details>}
        </section>}
      </div>}
      {err && <p role="alert" className="text-error break-words">{err}</p>}
      {running && <p className="text-warning text-body-sm">Гра або OpenIV запущені. HUD+ поставить усе, щойно ви їх закриєте.</p>}
      <div className="flex flex-wrap justify-end gap-gutter-sm"><button className="btn-2" disabled={busy} onClick={onClose}>Поставити окремо</button><button className="btn-1" disabled={busy || !pick.size} onClick={() => void go()}><Icon n="download" />{busy ? 'Ставимо…' : running ? 'Поставити після виходу з гри' : 'Поставити все одразу'}</button></div>
    </Modal>
  );
}
