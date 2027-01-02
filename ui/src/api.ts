import { invoke } from '@tauri-apps/api/core';

export type Phase = 'idle' | 'waiting' | 'working' | 'applied' | 'error' | 'paused';
export type Status = { phase: Phase; text: string; lines: string[] };
export type Project = { id: string; name: string; weapon: string; archive: string; dir: string; auto: boolean; downloads: boolean; /** Новіший лежить поверх. */ top: number; /** У проєкті вже є власний скін. */ own?: boolean; /** Стан зміниться після виходу з гри. */ wait?: boolean };
export type Update = { phase: '' | 'checking' | 'none' | 'download' | 'install' | 'error' | 'offline'; version: string; percent: number; text: string };
export type Config = { game: string | null; projects: Project[]; builds: Build[]; packs: OwnPack[]; queue: Job[]; author: string | null };
/** Власний редукс: частини «mod:id» та «project:id» по порядку, нижча лежить поверх. */
export type Build = { id: string; name: string; parts: string[] };
/** Власний пак у «Моїх модах». */
export type OwnPack = { id: string; info: PackInfo; mods: string[] };
/** Дія, яка чекає на вихід із гри. */
export type Job = { kind: 'mod' | 'project' | 'batch' | 'redux'; id: string; action: 'on' | 'top' | 'off' | 'remove' | 'swap'; name: string };
export type Needs = { add: { archive: string; entry: string; why: string }[]; absent: string[] };
export type Clash = { a: string; b: string; files: string[] };
export type Section = { path: string; files: number; same: number; absent: number; skipped: number };
export type Mod = { id: string; name: string; author: string; version: string; category: string; description: string; weapon: string; size: number; cover: string | null; installed: string | null; enabled: boolean; /** Дія чекає на вихід із гри, enabled уже показує майбутній стан. */ wait?: Job['action']; pack?: string; /** Розділ редуксу: куди лягає кожен файл. */ places?: Record<string, string>; files: Record<string, string> };
export type PackInfo = { name: string; author: string; version: string; description: string };
export type Many = { done: number; failed: string[]; ids: string[]; queued: number };
export type Draft = { name: string; author: string; version: string; category: string; description: string; textures: string[]; cover: string | null };
export type Weapon = { name: string; archive: string; main: boolean; skin: boolean };
export type Keys = '' | 'search' | 'ready' | 'offline' | 'missing';
export type Slot = { texture: string; width: number; height: number; inside: string[]; file: boolean; image: string | null };
/** Стандартні файли зброї. sure: архів видала Rockstar, і його не зберігали інші програми. */
export type Standard = { from: string; sure: boolean; files: { name: string; size: number }[]; textures: Tex[] };
export type View = { slots: Slot[]; whole: string[]; changes: { id: number; label: string }[] };
export type Mesh = { positions: number[]; normals: number[]; uvs: number[]; indices: number[]; diffuse: string | null; normal: string | null; palette: string | null; emissive: number; glow: string | null; bucket: number };
export type Lamp = { key: string; author: number; now: number; files: string[] };
export type Redux = { id: string; name: string; file: string; target: string; place: 'library' | 'game' | 'live'; size: number; changes: number; options: string[]; problem: '' | 'covered' | 'replaced' | 'outdated' | 'missing'; /** Записи, додані разом, мають однаковий ключ. */ batch: string; set: string; /** Скільки скінів і наборів файлів звідси ввімкнено. */ on: number };
export type Variant = { archive: string; dir: string };
export type Choice = { name: string; variants: Variant[]; now: number | null };
export type Shelf = { id: string; name: string; guns: Choice[] };
/** Крок «Поставити все одразу». */
export type Step = { id: string; name: string; kind: 'file' | 'parts' | 'none'; target: string; options: string[]; on: boolean; note: string; force: boolean; guns: Choice[]; places: number; lost: string[]; done: boolean };
export type Gun = { name: string; archive: number; dir: string; files: string[]; model: boolean };
export type Index = { archives: string[]; files: [number, string, number][]; weapons: Gun[]; locked: { path: string; why: string }[] };
export type Tex = { name: string; width: number; height: number; image: string };
export type Change = { id: number; label: string };
export type Scene = { parts: { model: { meshes: Mesh[] }; at: [number, number, number] }[]; textures: Record<string, string>; notes: string[] };

export const api = {
  boot: () => invoke<{ keys: Keys; update: Update; config: Config; running: boolean; status: Record<string, Status>; filled: string[] }>('boot'),
  checkUpdate: () => invoke<void>('check_update'),
  detectGame: () => invoke<string | null>('detect_game'),
  setGame: (path: string) => invoke<void>('set_game', { path }),
  scan: (path: string) => invoke<{ weapons: Weapon[]; locked: number }>('scan_weapons', { path }),
  create: (name: string, w: Weapon, auto = true) => invoke<Project>('create_project', { name, weapon: w.name, archive: w.archive, auto }),
  /** Проєкт на основі скіна з «Моїх модів». */
  modProject: (id: string, name: string, auto: boolean) => invoke<Project>('mod_project', { id, name, auto }),
  downloads: (id: string, on: boolean) => invoke<void>('project_downloads', { id, on }),
  switch: (id: string, on: boolean) => invoke<{ left: string[]; stuck: boolean; queued: boolean }>('project_switch', { id, on }),
  forget: (id: string) => invoke<void>('forget_project', { id }),
  view: (id: string) => invoke<View>('project_view', { id }),
  standard: (id: string) => invoke<Standard>('project_standard', { id }),
  standardScene: (id: string) => invoke<Scene>('standard_scene', { id }),
  standardSave: (id: string, what: string | null, to: string) => invoke<void>('standard_save', { id, what, to }),
  glow: (kind: 'mod' | 'project', id: string) => invoke<Lamp[]>('glow_read', { kind, id }),
  setGlow: (kind: 'mod' | 'project', id: string, values: Record<string, number>) => invoke<void>('glow_write', { kind, id, values }),
  drop: (id: string, file: string) => invoke<boolean>('project_drop', { id, file }),
  scene: (id: string) => invoke<Scene>('project_scene', { id }),
  add: (id: string, paths: string[], texture?: string) => invoke<string[]>('add_files', { id, paths, texture: texture ?? null }),
  catalog: () => invoke<{ items: Mod[]; packs: PackInfo[]; error: string | null }>('catalog'),
  mods: () => invoke<Mod[]>('mods'),
  install: (src: { id?: string; path?: string }, order?: 'top' | 'bottom') => invoke<{ name: string; conflicts: string[]; missing: string[] }>('mod_install', { id: src.id ?? null, path: src.path ?? null, order: order ?? null }),
  addMod: (src: { id?: string; path?: string }) => invoke<string>('mod_add', { id: src.id ?? null, path: src.path ?? null }),
  reduxes: () => invoke<Redux[]>('reduxes'),
  reduxAdd: (paths: string[], name: string) => invoke<{ ids: string[]; skipped: string[] }>('redux_add', { paths, name }),
  plan: (ids: string[]) => invoke<Step[]>('batch_plan', { ids }),
  installAll: (key: string, name: string, picks: { id: string; force: boolean; variants: Record<string, Variant> }[], titles: Record<string, string>) => invoke<{ files: number; mods: number; failed: string[]; queued: boolean }>('batch_install', { plan: { key, name, picks, titles } }),
  undoAll: (key: string) => invoke<boolean>('batch_undo', { key }),
  variants: (key: string) => invoke<Shelf[]>('batch_variants', { key }),
  swap: (key: string, name: string, picks: { id: string; force: boolean; variants: Record<string, Variant> }[], titles: Record<string, string>) => invoke<boolean>('batch_swap', { plan: { key, name, picks, titles } }),
  batches: () => invoke<string[]>('batches'),
  reduxTarget: (id: string, target: string) => invoke<void>('redux_target', { id, target }),
  reduxSwitch: (id: string, on: boolean, force = false) => invoke<{ lack: string[]; queued: boolean }>('redux_switch', { id, on, force }),
  reduxRemove: (id: string) => invoke<void>('redux_remove', { id }),
  reduxIndex: (id: string) => invoke<Index>('redux_index', { id }),
  reduxTextures: (id: string, archive: string, entry: string) => invoke<Tex[]>('redux_textures', { id, archive, entry }),
  reduxText: (id: string, archive: string, entry: string) => invoke<string | null>('redux_text', { id, archive, entry }),
  reduxExport: (id: string, archive: string, entry: string, texture: string | null, to: string) => invoke<void>('redux_export', { id, archive, entry, texture, to }),
  reduxReplace: (id: string, archive: string, entry: string, w: { texture?: string; from?: string; text?: string }) => invoke<void>('redux_replace', { id, archive, entry, texture: w.texture ?? null, from: w.from ?? null, text: w.text ?? null }),
  reduxChanges: (id: string) => invoke<Change[]>('redux_changes', { id }),
  reduxUndo: (id: string, all: boolean) => invoke<number>('redux_undo', { id, all }),
  reduxProject: (id: string, archive: string, weapon: string, name: string) => invoke<Project>('redux_project', { id, archive, weapon, name }),
  reduxScene: (id: string, archive: string, dir: string, weapon: string, extra: [string, string][]) => invoke<Scene>('redux_scene', { id, archive, dir, weapon, extra }),
  reduxMod: (id: string, archive: string, dir: string, weapon: string, title: string, cover: string | null) => invoke<string>('redux_mod', { id, archive, dir, weapon, title, cover }),
  put: (items: { id?: string; path?: string }[], on: boolean) => invoke<Many>('mods_put', { items: items.map((i) => ({ id: i.id ?? null, path: i.path ?? null })), on }),
  setMods: (ids: string[], action: 'on' | 'top' | 'off' | 'remove') => invoke<Many>('mods_set', { ids, action }),
  packMods: (ids: string[], info: PackInfo, to: string, projects: string[] = []) => invoke<number>('mods_pack', { ids, projects, info, to }),
  section: (id: string, title: string, files: [string, string][]) => invoke<Section>('redux_section', { id, title, files }),
  saveBuild: (b: { id?: string; name: string; parts: string[] }) => invoke<Build>('build_save', { id: b.id ?? null, name: b.name, parts: b.parts }),
  clashes: (id: string) => invoke<Clash[]>('build_clashes', { id }),
  projectMod: (id: string) => invoke<boolean>('project_mod', { id }),
  setCover: (id: string, cover: string) => invoke<void>('project_cover', { id, cover }),
  covers: () => invoke<Record<string, string>>('project_covers'),
  needs: (id: string, files: [string, string][]) => invoke<Needs>('redux_needs', { id, files }),
  clearQueue: (kind: Job['kind'] | null = null, id: string | null = null) => invoke<void>('queue_clear', { kind, id }),
  rename: (id: string, name: string) => invoke<void>('project_rename', { id, name }),
  savePack: (id: string | null, info: PackInfo, mods: string[], projects: string[]) => invoke<OwnPack>('pack_save', { id, info, mods, projects }),
  forgetPack: (id: string) => invoke<void>('pack_forget', { id }),
  forgetBuild: (id: string) => invoke<void>('build_forget', { id }),
  toggleMod: (id: string, on: boolean) => invoke<void>('mod_toggle', { id, on }),
  removeMod: (id: string) => invoke<void>('mod_remove', { id }),
  modScene: (id: string) => invoke<Scene>('mod_scene', { id }),
  restoreGame: () => invoke<number>('restore_game'),
  pack: (id: string, draft: Draft, to: string) => invoke<number>('project_pack', { id, draft, to }),
  openFolder: (id: string) => invoke<void>('open_folder', { id }),
  rollback: (id: string, all: boolean) => invoke<number>('rollback', { id, all }),
};

/** Мод, зібраний із цього проєкту. */
export const modOf = (mods: Mod[], p: Project) => mods.find((m) => m.id.endsWith('-' + p.id));
export { weaponName } from './parts';
/** Зрозуміла роль текстури за закінченням її назви. */
export function role(t: string) {
  const n = t.toLowerCase();
  const part = n.includes('_mag') ? ' магазина' : n.includes('decal') ? ' наліпок' : '';
  if (n.endsWith('pal')) return 'Палітра фарбування';
  if (n.endsWith('_n') || n.endsWith('_nm')) return 'Рельєф' + part;
  if (n.endsWith('_s') || n.endsWith('_sm')) return 'Блиск' + part;
  return 'Колір' + (part || ' корпусу');
}
/** Останні частини шляху: patchday8ng\dlc.rpf\…\weapons.rpf */
export function shortPath(p: string) {
  const a = p.split(/[\\/]/).filter(Boolean);
  const i = a.findIndex((x) => x.toLowerCase().endsWith('.rpf'));
  return a.length <= 2 ? p : (i === a.length - 1 ? a.slice(-2) : [a[i - 1], a[i], '…', a[a.length - 1]]).join(' \\ ');
}
export const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

export const CATEGORIES: [string, string][] = [['gunpack', 'Ган-паки'], ['redux', 'Редукси'], ['audio', 'Звуки'], ['scope', 'Приціли'], ['other', 'Інше']];
export const category = (c: string) => ({ gunpack: 'Ган-пак', redux: 'Редукс', audio: 'Звук', scope: 'Приціл' })[c] ?? 'Інше';
export const mb = (n: number) => (n >= 1e9 ? (n / 1e9).toFixed(2) + ' ГБ' : n >= 1e6 ? (n / 1e6).toFixed(1) + ' МБ' : Math.max(1, Math.round(n / 1e3)) + ' КБ');
export const newer = (a: string, b: string) => { const [x, y] = [a, b].map((v) => v.split('.').map(Number)); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };
