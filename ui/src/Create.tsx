import { open } from '@tauri-apps/plugin-dialog';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, shortPath, type Config, type Project, type Weapon } from './api';
import { bySection, fullName } from './parts';
import { Icon, Modal } from './ui';

/** Вибір стандартної зброї з гри. `many`: для свого редуксу можна взяти кілька одразу. */
export function Create({ config, many, auto: live = true, onClose, done }: { config: Config; /** Як назвати скін для зброї. */ many?: (weapon: string) => string; /** Чи вмикати скін одразу. */ auto?: boolean; onClose: () => void; done: (p: Project[], err?: string) => void }) {
  const [list, setList] = useState<Weapon[]>([]);
  const [locked, setLocked] = useState(0);
  const [busy, setBusy] = useState('');
  const [err, setErr] = useState('');
  const [q, setQ] = useState('');
  const [older, setOlder] = useState(false);
  const [ws, setWs] = useState<Weapon[]>([]);
  const w = ws[0] ?? null;
  const [name, setName] = useState('');
  const [sec, setSec] = useState('');
  // Назва, яку підставили самі: її можна міняти разом зі зброєю.
  const auto = useRef('');
  const scan = useCallback(async (path: string) => {
    setBusy('Шукаємо зброю в архівах гри…'); setErr(''); setWs([]); setList([]);
    try { const s = await api.scan(path); setList(s.weapons); setLocked(s.locked); } catch (e) { setErr(String(e)); }
    setBusy('');
  }, []);
  useEffect(() => { void (async () => { const g = config.game ?? (await api.detectGame().catch(() => null)); if (g) await scan(g); })(); }, [config.game, scan]);
  const pick = async () => { const f = await open({ filters: [{ name: 'Архів GTA V', extensions: ['rpf'] }] }); if (f) await scan(f); };
  const make = async () => {
    setErr('');
    const made: Project[] = [];
    try { for (const x of ws) { setBusy(ws.length > 1 ? `Дістаємо стандартні файли: ${made.length + 1} із ${ws.length}…` : 'Дістаємо стандартні файли…'); made.push(await api.create(many ? many(x.name) : name, x, live)); } } catch (e) { if (!made.length) { setErr(String(e)); setBusy(''); return; } return done(made, String(e)); }
    done(made);
  };
  const all = bySection(list.filter((x) => x.skin && (older || x.main)), (x) => x.name);
  const text = q.trim().toLowerCase();
  // Пошук іде по всіх розділах, а без нього показуємо один.
  const groups = all.map(([t, l]): [string, Weapon[]] => [t, l.filter((x) => !text || (x.name + fullName(x.name) + x.archive).toLowerCase().includes(text))]).filter(([t, l]) => l.length && (text || t === (sec || all[0][0])));
  return (
    <Modal title={many ? 'Яку зброю додати?' : 'Яку зброю переробляємо?'} onClose={onClose}>
      <div className="flex gap-gutter-sm"><div className="relative flex-1"><Icon n="search" className="absolute left-3 top-3 text-outline" /><input aria-label="Пошук зброї" className="field !pl-10" placeholder="Пошук, наприклад special carbine" value={q} onChange={(e) => setQ(e.target.value)} /></div><button className="btn-2 shrink-0" onClick={pick}><Icon n="folder" />Вибрати .rpf</button></div>
      {!busy && all.length > 1 && !text && <div role="group" aria-label="Розділи" className="flex flex-wrap gap-gutter-xs">{all.map(([t, l], i) => { const on = sec ? sec === t : !i; return <button key={t} aria-pressed={on} onClick={() => setSec(t)} className={`btn px-gutter-md py-1 !rounded-full text-label-sm border ${on ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-outline-variant/60 text-on-surface-variant hover:text-on-surface'}`}>{t} <span className="opacity-70">{l.length}</span></button>; })}</div>}
      <div className="flex-1 min-h-[220px] max-h-[340px] overflow-auto flex flex-col gap-gutter-sm pr-gutter-xs">
        {busy ? <p className="m-auto text-on-surface-variant">{busy}</p> : groups.map(([t, l]) => <section key={t} className="flex flex-col gap-gutter-xs">{!!text && <h3 className="mono">{t}</h3>}<div className="grid sm:grid-cols-2 gap-gutter-xs">{l.map((x) => { const on = ws.includes(x); return (
          <button key={x.name + x.archive} aria-pressed={on} title={x.archive} onClick={() => { if (many) { setWs((v) => (on ? v.filter((y) => y !== x) : [...v, x])); return; } setWs([x]); if (auto.current === name) { auto.current = `Скін ${fullName(x.name)}`.slice(0, 60); setName(auto.current); } }} className={`flex flex-col px-gutter-md py-gutter-sm rounded-md border text-left min-w-0 ${on ? 'bg-primary-container/60 border-primary/60' : 'bg-surface-container-low/80 border-outline-variant/50 hover:border-primary/50'}`}><span className="font-label text-label-lg break-words">{fullName(x.name)}</span>{older && <span className="mono break-words">{x.main ? '' : 'старіший · '}{shortPath(x.archive)}</span>}</button>); })}</div></section>)}
        {!busy && !groups.length && <p className="m-auto text-center text-on-surface-variant max-w-sm">{list.length ? 'Такої зброї не знайдено.' : 'Виберіть архів .rpf зі зброєю або вкажіть папку гри в налаштуваннях.'}</p>}
      </div>
      {!busy && list.some((x) => !x.main) && <label className="flex items-center gap-gutter-sm cursor-pointer text-body-sm text-on-surface-variant"><input type="checkbox" className="check" checked={older} onChange={(e) => setOlder(e.target.checked)} />Показати старіші архіви. Гра зазвичай бере зброю з найновішого, тож потрібні вони рідко.</label>}
      {!!locked && !busy && <p className="text-body-sm text-on-surface-variant">Не вдалося прочитати архівів: {locked}. Якщо вашої зброї немає в списку, один раз збережіть її архів через OpenIV.</p>}
      {many ? <p className="text-body-sm text-on-surface-variant break-words">{ws.length ? `Вибрано: ${ws.map((x) => fullName(x.name)).join(', ')}` : 'Можна вибрати кілька. HUD+ додасть стандартну зброю, а скіни ви зміните просто в редуксі.'}</p> : <label className="flex flex-col gap-gutter-xs font-label text-label-sm">Назва проєкту<input className="field" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} /></label>}
      {err && <p role="alert" className="text-error break-words">{err}</p>}
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={!w || (!many && !name.trim()) || !!busy} onClick={() => void make()}>{many ? `Додати${ws.length ? ` (${ws.length})` : ''}` : 'Відкрити зброю'}</button></div>
    </Modal>
  );
}
