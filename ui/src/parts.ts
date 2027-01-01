/** Яка зброя з якими обвісами працює: зведено з weapons.meta та weaponcomponents.meta гри.
 *  Запис «частина@кріплення»; muz — усі дула Mk II, частини без w_ мають префікс w_at_. */
const MAP = `
w_ar_advancedrifle ar_flsh@F scope_small@S ar_supp@U
w_ar_assaultrifle ar_flsh@F scope_macro@S ar_supp_02@U ar_afgrip@G
w_ar_assaultriflemk2 ar_flsh@F2 sights_1@S2 scope_macro@S2 scope_medium_2@S2 ar_supp_02@U2 muz@U2 afgrip_2@G ar_barrel_1@B ar_barrel_2@B
w_ar_bullpuprifle ar_flsh@F2 scope_small@S2 ar_supp@U2 ar_afgrip@G
w_ar_bullpuprifleh4 ar_flsh@F2 w_ar_bullpuprifleh4_sight@S2 scope_small@S2 ar_supp@U2
w_ar_bullpupriflemk2 ar_flsh@F sights_1@S2 scope_macro_2@S2 scope_small@S2 w_ar_bp_mk2_barrel1@B w_ar_bp_mk2_barrel2@B ar_supp@U muz@U afgrip_2@G
w_ar_carbinerifle ar_flsh@F railcover_01@F scope_medium@S ar_supp@U ar_afgrip@G
w_ar_carbinerifle_reh ar_flsh_reh@X2 ar_supp_02@U2 ar_afgrip@G2
w_ar_carbineriflemk2 ar_flsh@F sights_1@S2 scope_macro@S2 scope_medium_2@S2 ar_supp@U2 muz@U2 afgrip_2@G2 cr_barrel_1@B cr_barrel_2@B
w_ar_heavyrifleh w_ar_heavyrifleh_sight@S3 scope_medium@S3 ar_flsh@F3 ar_supp@U3 ar_afgrip@G3 hrh_camo1@R
w_ar_specialcarbine ar_flsh@F scope_medium@S2 ar_supp_02@U ar_afgrip@G
w_ar_specialcarbinemk2 ar_flsh@F2 sights_1@S2 scope_macro@S2 scope_medium_2@S2 ar_supp_02@U2 muz@U2 afgrip_2@G2 w_ar_sc_barrel_1@B w_ar_sc_barrel_2@B
w_lr_grenadelauncher ar_flsh@F ar_afgrip@G scope_small@S
w_mg_combatmg scope_medium@S ar_afgrip@G
w_mg_combatmgmk2 sights_1@S2 scope_small@S2 scope_medium_2@S2 muz@U afgrip_2@G2 mg_barrel_1@B mg_barrel_2@B
w_mg_mg scope_small_2@S2 scope_small@S
w_pi_appistol pi_flsh@F pi_supp@U
w_pi_ceramic_pistol w_pi_ceramic_supp@U2
w_pi_combatpistol pi_flsh@F pi_supp@U
w_pi_heavypistol pi_flsh@F pi_supp@U2
w_pi_pistol pi_flsh@F pi_supp_2@U pi_supp@U
w_pi_pistol50 pi_flsh@F ar_supp_02@U
w_pi_pistolmk2 pi_rail_1@S pi_flsh_2@F pi_supp_2@U pi_comp_1@U
w_pi_pistolsmg_m31 ar_supp_02@U scope_macro@S2
w_pi_revolvermk2 sights_1@S scope_macro@S pi_flsh@F pi_comp_3@U
w_pi_sns_pistolmk2 pi_snsmk2_flsh_1@F2 pi_rail_2@S pi_supp_2@U2 pi_comp_2@U2
w_pi_vintage_pistol pi_supp@U2
w_sb_assaultsmg ar_flsh@F scope_macro@S ar_supp_02@U
w_sb_compactsmg pi_supp@U
w_sb_microsmg pi_flsh@F scope_macro@S ar_supp_02@U
w_sb_pdw ar_flsh@F ar_afgrip@G2 scope_small@S2
w_sb_smg ar_flsh@F scope_macro_2@S2 pi_supp@U scope_macro@S
w_sb_smgmk2 ar_flsh@F2 sights_smg@S scope_macro_2_mk2@S scope_small_mk2@S pi_supp@U2 muz@U2 sb_barrel_1@B sb_barrel_2@B
w_sg_assaultshotgun ar_flsh@F ar_supp@U ar_afgrip@G
w_sg_bullpupshotgun ar_flsh@F ar_supp_02@U ar_afgrip@G
w_sg_heavyshotgun ar_flsh@F ar_supp_02@U2 ar_afgrip@G2
w_sg_pumpshotgun ar_flsh@F sr_supp@U
w_sg_pumpshotgunh4 ar_flsh@F2 ar_supp@U
w_sg_pumpshotgunmk2 sights_1@S scope_macro@S scope_small@S ar_flsh@F2 sr_supp3@U muzzle_8@U
w_sl_battlerifle_m32 ar_supp@U3
w_sr_heavysniper scope_large@S scope_max@S
w_sr_heavysnipermk2 scope_large@S scope_max@S scope_nv@S sr_supp3@U muzzle_8@U muzzle_9@U sr_barrel_1@B sr_barrel_2@B
w_sr_marksmanrifle ar_flsh@F scope_large@S2 ar_supp@U2 ar_afgrip@G2
w_sr_marksmanriflemk2 ar_flsh@F sights_1@S2 scope_medium_2@S2 scope_large@S2 ar_supp@U2 muz@U2 afgrip_2@G2 w_sr_mr_mk2_barrel_1@B w_sr_mr_mk2_barrel_2@B
w_sr_sniperrifle ar_supp_02@U scope_large@S scope_max@S`;
const BONE: Record<string, string> = { F: 'WAPFlshLasr', S: 'WAPScop', U: 'WAPSupp', G: 'WAPGrip', B: 'WAPBarrel', X: 'WAPFlsh', R: 'gun_root' };
const PARTS = new Map<string, Map<string, string>>(MAP.trim().split('\n').map((l) => {
  const [w, ...a] = l.trim().split(' ');
  const m = new Map<string, string>();
  for (const x of a) {
    const [n, b] = x.split('@');
    const bone = BONE[b[0]] + (b[1] ? `_${b[1]}` : '');
    for (const k of n === 'muz' ? [1, 2, 3, 4, 5, 6, 7].map((i) => `muzzle_${i}`) : [n]) m.set(k.startsWith('w_') ? k : `w_at_${k}`, bone);
  }
  return [w, m];
}));
const ROOTS = [...PARTS.keys()];

/** Зброя, оздобленням якої є ця модель: w_ar_carbineriflemk2_camo3, w_at_armk2_camo3 → база. */
function parent(n: string): string | undefined {
  const at = /^w_at_(armk2|smgmk2|heavysnipermk2)_camo/.exec(n);
  if (at) return { armk2: 'w_ar_assaultriflemk2', smgmk2: 'w_sb_smgmk2', heavysnipermk2: 'w_sr_heavysnipermk2' }[at[1]];
  return /^(w_[a-z]+_.+?)_(luxe|camo\w*|slide_camo\w*|sl_camo\w*|sight|m31|m32|m41|boxmag|xm3\w*|sts|las|chs|shell|b|g)$/.exec(n)?.[1];
}
/** Точка кріплення частини на зброї або undefined, якщо вони не пов'язані. */
export const boneOf = (weapon: string, part: string) => PARTS.get(weapon)?.get(part) ?? (!NAMES[part] && parent(part) === weapon ? 'gun_root' : undefined);
/** Кілька зброй можуть мати спільний обвіс. */
export const usersOf = (part: string) => ROOTS.filter((w) => PARTS.get(w)!.has(part));
/** Чи це частина, а не самостійна зброя. */
export const isPart = (n: string) => !NAMES[n] && (n.startsWith('w_at_') || ROOTS.some((w) => PARTS.get(w)!.has(n)) || !!parent(n));

const NAMES: Record<string, string> = {
  w_ar_advancedrifle: 'Advanced Rifle', w_ar_assaultrifle: 'Assault Rifle', w_ar_assaultrifle_smg: 'Compact Rifle', w_ar_bullpuprifle: 'Bullpup Rifle', w_ar_bullpuprifleh4: 'Military Rifle', w_ar_carbinerifle: 'Carbine Rifle', w_ar_carbinerifle_reh: 'Service Carbine', w_ar_heavyrifleh: 'Heavy Rifle', w_ar_musket: 'Musket', w_ar_railgun: 'Railgun', w_ar_specialcarbine: 'Special Carbine', w_sl_battlerifle_m32: 'Battle Rifle',
  w_pi_appistol: 'AP Pistol', w_pi_ceramic_pistol: 'Ceramic Pistol', w_pi_combatpistol: 'Combat Pistol', w_pi_flaregun: 'Flare Gun', w_pi_heavypistol: 'Heavy Pistol', w_pi_pistol: 'Pistol', w_pi_pistol50: 'Pistol .50', w_pi_pistol_xm3: 'WM 29 Pistol', w_pi_pistolsmg_m31: 'Tactical SMG', w_pi_revolver: 'Heavy Revolver', w_pi_singleshot: 'Marksman Pistol', w_pi_singleshoth4: 'Perico Pistol', w_pi_sns_pistol: 'SNS Pistol', w_pi_stungun: 'Stun Gun', w_pi_vintage_pistol: 'Vintage Pistol', w_pi_wep1_gun: 'Double-Action Revolver', w_pi_wep2_gun: 'Navy Revolver',
  w_sb_assaultsmg: 'Assault SMG', w_sb_compactsmg: 'Machine Pistol', w_sb_gusenberg: 'Gusenberg', w_sb_microsmg: 'Micro SMG', w_sb_minismg: 'Mini SMG', w_sb_pdw: 'Combat PDW', w_sb_smg: 'SMG', w_mg_combatmg: 'Combat MG', w_mg_mg: 'MG', w_mg_minigun: 'Minigun',
  w_sg_assaultshotgun: 'Assault Shotgun', w_sg_bullpupshotgun: 'Bullpup Shotgun', w_sg_doublebarrel: 'Double Barrel Shotgun', w_sg_heavyshotgun: 'Heavy Shotgun', w_sg_pumpshotgun: 'Pump Shotgun', w_sg_pumpshotgunh4: 'Combat Shotgun', w_sg_sawnoff: 'Sawed-Off Shotgun', w_sg_sweeper: 'Sweeper Shotgun',
  w_sr_heavysniper: 'Heavy Sniper', w_sr_marksmanrifle: 'Marksman Rifle', w_sr_precisionrifle_reh: 'Precision Rifle', w_sr_sniperrifle: 'Sniper Rifle',
  w_lr_grenadelauncher: 'Grenade Launcher', w_lr_rpg: 'RPG', w_lr_homing: 'Homing Launcher', w_lr_firework: 'Firework Launcher', w_lr_compactgl: 'Compact Grenade Launcher',
  w_me_bat: 'Baseball Bat', w_me_battleaxe: 'Battle Axe', w_me_crowbar: 'Crowbar', w_me_flashlight: 'Flashlight', w_me_gclub: 'Golf Club', w_me_hammer: 'Hammer', w_me_hatchet: 'Hatchet', w_me_knife_01: 'Knife', w_me_knuckle: 'Knuckle Dusters', w_me_machette_lr: 'Machete', w_me_nightstick: 'Nightstick', w_me_poolcue: 'Pool Cue', w_me_switchblade: 'Switchblade', w_me_wrench: 'Pipe Wrench',
  w_ex_grenadefrag: 'Grenade', w_ex_molotov: 'Molotov', w_ex_pe: 'Sticky Bomb', w_ex_apmine: 'Proximity Mine', w_ex_pipebomb: 'Pipe Bomb', w_ex_grenadesmoke: 'Tear Gas', w_ex_snowball: 'Snowball',
};
/** Назви обвісів: збіг за початком, перший підходить. */
const AT: [RegExp, string][] = [
  [/_slide_camo|_sl_camo|_camo_sl_/, 'Камуфляж затвора'], [/_camo/, 'Камуфляж'], [/_luxe$/, 'Розкішне оздоблення'], [/boxmag/, 'Великий магазин'], [/_shell$/, 'Набій'], [/barrel_?2/, 'Важкий ствол'], [/barrel/, 'Ствол'], [/muzzle/, 'Дульне гальмо'], [/comp_/, 'Компенсатор'], [/supp/, 'Глушник'], [/flsh/, 'Ліхтарик'], [/grip/, 'Руків\'я'], [/railcover/, 'Накладка'], [/rail/, 'Кріплення з прицілом'],
  [/scope_(macro|small)/, 'Малий приціл'], [/scope_medium/, 'Середній приціл'], [/scope_large/, 'Снайперський приціл'], [/scope_max/, 'Потужний приціл'], [/scope_nv/, 'Нічний приціл'], [/scope|sight/, 'Приціл'],
];
export function weaponName(w: string): string {
  if (NAMES[w]) return NAMES[w];
  if (isPart(w)) {
    const t = AT.find(([r]) => r.test(w))?.[1];
    const n = /(?:camo|muzzle_|comp_)(?:_?ind)?(\d+)/.exec(w)?.[1];
    if (t) return t + (n ? ` ${n}` : '');
    const p = parent(w);
    return p ? `${weaponName(p)}: варіант ${w.slice(p.length + 1)}` : w;
  }
  const mk = /^(.+)mk2$/.exec(w);
  return mk && NAMES[mk[1]] ? `${NAMES[mk[1]]} Mk II` : w;
}
/** Повна назва: для оздоблення додаємо зброю, для обвісів модель, бо однакових назв багато. */
export function fullName(w: string) {
  if (!isPart(w)) return weaponName(w);
  const p = parent(w);
  return p ? `${weaponName(p)}: ${weaponName(w).replace(`${weaponName(p)}: `, '').toLowerCase()}` : `${weaponName(w)} (${w.replace(/^w_at_/, '')})`;
}

const CLASS: [string, string][] = [['ar', 'Автомати'], ['sl', 'Автомати'], ['pi', 'Пістолети'], ['sb', 'Пістолети-кулемети'], ['sg', 'Дробовики'], ['sr', 'Снайперські'], ['mg', 'Кулемети'], ['lr', 'Гранатомети'], ['me', 'Холодна зброя'], ['ex', 'Вибухівка']];
export const SECTIONS = [...new Set(CLASS.map((c) => c[1])), 'Інше', 'Обвіси'];
export const section = (w: string) => (w.startsWith('w_at_') ? 'Обвіси' : CLASS.find(([k]) => w.startsWith(`w_${k}_`))?.[1] ?? 'Інше');
export const bySection = <T,>(list: T[], name: (t: T) => string): [string, T[]][] =>
  SECTIONS.map((s): [string, T[]] => [s, list.filter((t) => section(name(t)) === s)]).filter(([, l]) => l.length);
