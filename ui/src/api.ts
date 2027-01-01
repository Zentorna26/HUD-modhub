import { invoke } from '@tauri-apps/api/core';

export type Phase = 'idle' | 'waiting' | 'working' | 'applied' | 'error' | 'paused';
export type Status = { phase: Phase; text: string; lines: string[] };
export type Project = { id: string; name: string; weapon: string; archive: string; dir: string; auto: boolean; downloads: boolean };
export type Update = { phase: '' | 'checking' | 'none' | 'download' | 'install' | 'error' | 'offline'; version: string; percent: number; text: string };
export type Config = { game: string | null; projects: Project[]; author: string | null };
export type Mod = { id: string; name: string; author: string; version: string; category: string; description: string; weapon: string; size: number; cover: string | null; installed: string | null; enabled: boolean; files: Record<string, string> };
export type Draft = { name: string; author: string; version: string; category: string; description: string; textures: string[]; cover: string | null };
export type Weapon = { name: string; archive: string; main: boolean };
export type Keys = '' | 'search' | 'ready' | 'offline' | 'missing';
export type Slot = { texture: string; width: number; height: number; inside: string[]; file: boolean };
export type View = { slots: Slot[]; whole: string[]; changes: { id: number; label: string }[] };
export type Mesh = { positions: number[]; normals: number[]; uvs: number[]; indices: number[]; diffuse: string | null; normal: string | null; palette: string | null; emissive: number; bucket: number };
export type Redux = { id: string; name: string; file: string; target: string; place: 'library' | 'game' | 'live'; size: number; changes: number; options: string[]; problem: '' | 'covered' | 'replaced' | 'outdated' | 'missing' };
export type Gun = { name: string; archive: number; dir: string; files: string[]; model: boolean };
export type Index = { archives: string[]; files: [number, string, number][]; weapons: Gun[]; locked: { path: string; why: string }[] };
export type Tex = { name: string; width: number; height: number; image: string };
export type Change = { id: number; label: string };
export type Scene = { parts: { model: { meshes: Mesh[] }; at: [number, number, number] }[]; textures: Record<string, string>; notes: string[] };

export const api = {
  boot: () => invoke<{ keys: Keys; update: Update; config: Config; running: boolean; status: Record<string, Status> }>('boot'),
  checkUpdate: () => invoke<void>('check_update'),
  detectGame: () => invoke<string | null>('detect_game'),
  setGame: (path: string) => invoke<void>('set_game', { path }),
  scan: (path: string) => invoke<{ weapons: Weapon[]; locked: number }>('scan_weapons', { path }),
  create: (name: string, w: Weapon) => invoke<Project>('create_project', { name, weapon: w.name, archive: w.archive }),
  update: (id: string, auto: boolean, downloads: boolean) => invoke<void>('update_project', { id, auto, downloads }),
  forget: (id: string) => invoke<void>('forget_project', { id }),
  view: (id: string) => invoke<View>('project_view', { id }),
  scene: (id: string) => invoke<Scene>('project_scene', { id }),
  add: (id: string, paths: string[], texture?: string) => invoke<string[]>('add_files', { id, paths, texture: texture ?? null }),
  catalog: () => invoke<{ items: Mod[]; error: string | null }>('catalog'),
  mods: () => invoke<Mod[]>('mods'),
  install: (src: { id?: string; path?: string }, order?: 'top' | 'bottom') => invoke<{ name: string; conflicts: string[]; missing: string[] }>('mod_install', { id: src.id ?? null, path: src.path ?? null, order: order ?? null }),
  addMod: (src: { id?: string; path?: string }) => invoke<string>('mod_add', { id: src.id ?? null, path: src.path ?? null }),
  reduxes: () => invoke<Redux[]>('reduxes'),
  reduxAdd: (paths: string[], name: string) => invoke<{ ids: string[]; skipped: string[] }>('redux_add', { paths, name }),
  reduxTarget: (id: string, target: string) => invoke<void>('redux_target', { id, target }),
  reduxInstall: (id: string, force: boolean) => invoke<string[]>('redux_install', { id, force }),
  reduxUninstall: (id: string) => invoke<void>('redux_uninstall', { id }),
  reduxRemove: (id: string) => invoke<void>('redux_remove', { id }),
  reduxIndex: (id: string) => invoke<Index>('redux_index', { id }),
  reduxTextures: (id: string, archive: string, entry: string) => invoke<Tex[]>('redux_textures', { id, archive, entry }),
  reduxText: (id: string, archive: string, entry: string) => invoke<string | null>('redux_text', { id, archive, entry }),
  reduxExport: (id: string, archive: string, entry: string, texture: string | null, to: string) => invoke<void>('redux_export', { id, archive, entry, texture, to }),
  reduxReplace: (id: string, archive: string, entry: string, w: { texture?: string; from?: string; text?: string }) => invoke<void>('redux_replace', { id, archive, entry, texture: w.texture ?? null, from: w.from ?? null, text: w.text ?? null }),
  reduxChanges: (id: string) => invoke<Change[]>('redux_changes', { id }),
  reduxUndo: (id: string, all: boolean) => invoke<number>('redux_undo', { id, all }),
  reduxProject: (id: string, archive: string, weapon: string, name: string) => invoke<Project>('redux_project', { id, archive, weapon, name }),
  reduxScene: (id: string, archive: string, dir: string, weapon: string) => invoke<Scene>('redux_scene', { id, archive, dir, weapon }),
  reduxMod: (id: string, archive: string, dir: string, weapon: string, title: string, cover: string | null) => invoke<string>('redux_mod', { id, archive, dir, weapon, title, cover }),
  toggleMod: (id: string, on: boolean) => invoke<void>('mod_toggle', { id, on }),
  removeMod: (id: string) => invoke<void>('mod_remove', { id }),
  modScene: (id: string) => invoke<Scene>('mod_scene', { id }),
  restoreGame: () => invoke<number>('restore_game'),
  pack: (id: string, draft: Draft, to: string) => invoke<number>('project_pack', { id, draft, to }),
  openFolder: (id: string) => invoke<void>('open_folder', { id }),
  rollback: (id: string, all: boolean) => invoke<number>('rollback', { id, all }),
};

const NAMES: Record<string, string> = {
  w_ar_specialcarbine: 'Special Carbine', w_ar_specialcarbine_luxe: 'Special Carbine Luxe', w_ar_specialcarbinemk2: 'Special Carbine Mk II', w_ar_carbinerifle: 'Carbine Rifle', w_ar_carbinerifle_luxe: 'Carbine Rifle Luxe', w_ar_carbineriflemk2: 'Carbine Rifle Mk II',
  w_ar_assaultrifle: 'Assault Rifle', w_ar_assaultrifle_luxe: 'Assault Rifle Luxe', w_ar_assaultriflemk2: 'Assault Rifle Mk II', w_ar_advancedrifle: 'Advanced Rifle', w_ar_bullpuprifle: 'Bullpup Rifle', w_ar_bullpupriflemk2: 'Bullpup Rifle Mk II', w_ar_musket: 'Musket', w_ar_advancedrifle_luxe: 'Advanced Rifle Luxe', w_ar_bullpuprifle_luxe: 'Bullpup Rifle Luxe',
  w_pi_pistol: 'Pistol', w_pi_pistol50: 'Pistol .50', w_pi_combatpistol: 'Combat Pistol', w_pi_heavypistol: 'Heavy Pistol', w_pi_appistol: 'AP Pistol', w_pi_revolver: 'Heavy Revolver', w_pi_vintage_pistol: 'Vintage Pistol', w_pi_sns_pistol: 'SNS Pistol', w_pi_stungun: 'Stun Gun',
  w_sb_microsmg: 'Micro SMG', w_sb_smg: 'SMG', w_sb_assaultsmg: 'Assault SMG', w_sb_gusenberg: 'Gusenberg', w_mg_mg: 'MG', w_mg_combatmg: 'Combat MG', w_mg_minigun: 'Minigun',
  w_sg_pumpshotgun: 'Pump Shotgun', w_sg_sawnoff: 'Sawed-Off Shotgun', w_sg_assaultshotgun: 'Assault Shotgun', w_sg_bullpupshotgun: 'Bullpup Shotgun', w_sg_heavyshotgun: 'Heavy Shotgun',
  w_sr_sniperrifle: 'Sniper Rifle', w_sr_heavysniper: 'Heavy Sniper', w_sr_marksmanrifle: 'Marksman Rifle',
};
export const weaponName = (w: string) => NAMES[w] ?? w;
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
