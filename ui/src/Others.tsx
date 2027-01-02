import { modOf, type Mod, type Project } from './api';

type One = { key: string; text: string; rank: number; weapon: string; spots: string[] };
const ofMod = (m: Mod, i: number): One => ({ key: 'mod:' + m.id, text: `мод «${m.name}»`, rank: i, weapon: m.places ? '' : m.weapon.toLowerCase(), spots: Object.values(m.places ?? {}).map((p) => p.toLowerCase()) });
// Проєкти завжди лежать поверх модів.
const ofProject = (p: Project): One => ({ key: 'project:' + p.id, text: `проєкт «${p.name}»`, rank: 1e9 + p.top, weapon: p.weapon.toLowerCase(), spots: [] });

/** Що ще ввімкнене міняє ту саму зброю або ті самі файли: пояснює, чому скін не зник після вимкнення. */
export function Others({ me, mods, projects, skip = [] }: { /** «mod:id» або «project:id» */ me: string; mods: Mod[]; projects: Project[]; /** Про ці вже сказано поруч. */ skip?: string[] }) {
  const id = me.slice(me.indexOf(':') + 1), mine = me.startsWith('project:');
  const p = mine ? projects.find((x) => x.id === id) : undefined, at = mods.findIndex((x) => x.id === id), m = mine ? undefined : mods[at];
  const self = p ? ofProject(p) : m ? ofMod(m, at) : null;
  if (!self) return null;
  const on = p ? p.auto && p.own : m!.enabled;
  const list = [...mods.flatMap((x, i) => (x.enabled ? [ofMod(x, i)] : [])), ...projects.filter((x) => x.auto && x.own).map(ofProject)]
    .filter((x) => x.key !== me && !skip.includes(x.key) && (self.weapon ? x.weapon === self.weapon : x.spots.some((s) => self.spots.includes(s)))).sort((a, b) => b.rank - a.rank);
  if (!list.length) return null;
  const copy = p ? modOf(mods, p)?.id : projects.find((x) => modOf([m!], x))?.id;
  const say = (x: One) => x.text + (copy && x.key.endsWith(':' + copy) ? (p ? ' (копія цього скіна)' : ' (цей мод зроблено з нього)') : '');
  const names = list.slice(0, 3).map(say).join(', ') + (list.length > 3 ? ` та ще ${list.length - 3}` : '');
  const what = self.weapon ? 'Цю зброю' : 'Ці файли';
  return <p className={`text-body-sm break-words ${on ? 'text-warning' : 'text-on-surface-variant'}`}>{on ? <>{what} міняє також {names}{list[0].rank < self.rank ? `. Зверху лежить ${p ? 'цей проєкт' : 'цей мод'}` : list.length === 1 ? ', і він лежить зверху' : `. Зверху лежить ${list[0].text}`}.</> : <>{what} зараз міняє {names}.</>}</p>;
}
