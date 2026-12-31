import { invoke } from '@tauri-apps/api/core';

export type Phase = 'idle' | 'waiting' | 'working' | 'applied' | 'error' | 'paused';
export type Status = { phase: Phase; text: string; lines: string[] };
export type Project = { id: string; name: string; weapon: string; archive: string; dir: string; auto: boolean; downloads: boolean };
export type Update = { phase: '' | 'checking' | 'none' | 'download' | 'install' | 'error' | 'offline'; version: string; percent: number; text: string };
export type Config = { game: string | null; projects: Project[] };
export type Weapon = { name: string; archive: string };
export type Slot = { texture: string; width: number; height: number; inside: string[]; file: boolean };
export type View = { slots: Slot[]; whole: string[]; changes: { id: number; label: string }[] };
export type Mesh = { positions: number[]; normals: number[]; uvs: number[]; indices: number[]; diffuse: string | null; normal: string | null };
export type Scene = { parts: { model: { meshes: Mesh[] }; at: [number, number, number] }[]; textures: Record<string, string> };

export const api = {
  boot: () => invoke<{ update: Update; config: Config; running: boolean; status: Record<string, Status> }>('boot'),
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
