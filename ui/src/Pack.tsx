import { save } from '@tauri-apps/plugin-dialog';
import { useState } from 'react';
import { api, CATEGORIES, mb, role, type Project, type View } from './api';
import { Icon, Modal } from './ui';

/** Збирає проєкт у файл .hudmod, який можна передати іншим гравцям. */
export function Pack({ p, view, author, cover, onClose, done }: { p: Project; view: View; author: string; cover: string | null; onClose: () => void; done: (m: string) => void }) {
  const [f, setF] = useState({ name: p.name, author, version: '1.0.0', category: 'gunpack', description: '' });
  const [tex, setTex] = useState(() => view.slots.filter((s) => s.file).map((s) => s.texture));
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState('');
  const set = (k: keyof typeof f) => (e: { target: { value: string } }) => setF({ ...f, [k]: e.target.value });
  const bad = !/^\d+\.\d+\.\d+$/.test(f.version) ? 'Версія має бути як 1.0.0.' : !tex.length && !view.whole.length ? 'Оберіть хоча б одну текстуру.' : '';
  const go = async () => {
    const to = await save({ defaultPath: `${f.name.replace(/[<>:"/\\|?*]/g, '_')} ${f.version}.hudmod`, filters: [{ name: 'Мод HUD+', extensions: ['hudmod'] }] });
    if (!to) return;
    setBusy(true); setErr('');
    try { done(`Мод зібрано, ${mb(await api.pack(p.id, { ...f, textures: tex, cover }, to))}`); } catch (e) { setErr(String(e)); setBusy(false); }
  };
  const L = 'flex flex-col gap-gutter-xs font-label text-label-sm';
  return (
    <Modal title="Зібрати мод" onClose={onClose}>
      <div className="flex flex-col gap-gutter-md overflow-auto pr-gutter-xs">
        {cover && <img src={cover} alt="Обкладинка мода" className="w-full rounded-md border border-outline-variant/40" />}
        {!cover && <p className="text-body-sm text-warning">Мод буде без обкладинки. Щоб вона з'явилася, закрийте це вікно й перемкніть перегляд на «Мій скін».</p>}
        <div className="grid grid-cols-2 gap-gutter-md">
          <label className={L}>Назва<input className="field" maxLength={80} value={f.name} onChange={set('name')} /></label>
          <label className={L}>Автор<input className="field" maxLength={60} placeholder="Ваш нік" value={f.author} onChange={set('author')} /></label>
          <label className={L}>Версія<input className="field" maxLength={12} value={f.version} onChange={set('version')} /></label>
          <label className={L}>Категорія<select className="field" value={f.category} onChange={set('category')}>{CATEGORIES.map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select></label>
        </div>
        <label className={L}>Опис<textarea className="field" rows={3} maxLength={2000} placeholder="Що змінює мод" value={f.description} onChange={set('description')} /></label>
        <fieldset className="flex flex-col gap-gutter-xs"><legend className="font-label text-label-sm pb-gutter-xs">Текстури в моді</legend>
          <p className="text-body-sm text-on-surface-variant pb-gutter-xs">Ваші вже вибрано. Якщо скін стояв у грі ще до HUD+, позначте і його текстури, інакше в інших гравців їх не буде. Для кольорового скіна потрібна й палітра.</p>
          {view.slots.map((s) => <label key={s.texture} className="flex items-center gap-gutter-sm py-1 cursor-pointer"><input type="checkbox" className="check" checked={tex.includes(s.texture)} onChange={(e) => setTex(e.target.checked ? [...tex, s.texture] : tex.filter((t) => t !== s.texture))} /><span className="flex-1">{role(s.texture)}</span><span className="mono break-all text-right">{s.texture}</span><span className={`w-12 text-right text-body-sm ${s.file ? 'text-primary' : 'text-outline'}`}>{s.file ? 'Ваша' : 'З гри'}</span></label>)}
        </fieldset>
      </div>
      {(err || bad) && <p role="alert" className={`break-words ${err ? 'text-error' : 'text-warning'}`}>{err || bad}</p>}
      <div className="flex justify-end gap-gutter-sm"><button className="btn-2" onClick={onClose}>Скасувати</button><button className="btn-1" disabled={busy || !!bad || !f.name.trim() || !f.author.trim()} onClick={go}><Icon n="box" />{busy ? 'Збираємо…' : 'Зберегти .hudmod'}</button></div>
    </Modal>
  );
}
