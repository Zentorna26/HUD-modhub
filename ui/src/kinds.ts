/** Розділи редуксу: за назвою та місцем файлу в архіві. Назви звірено зі справжніми архівами гри.
 *  Перше правило, яке підійшло, перемагає. Звичні файли гри, які до розділів не належать, лишаються в «Інших файлах». */
export type Kind = { id: string; name: string; hint: string; test: RegExp };
export const KINDS: Kind[] = [
  { id: 'map', name: 'Мінікарта й карта', hint: 'Мінікарта в кутку екрана, велика карта в меню паузи та позначки на ній.', test: /(^|\/)(minimap[^/]*|pause_menu_pages_map|pause_map|mapzoomdata)\.[a-z0-9]+$|(^|\/)scaleform_minimap\.rpf\/|(^|\/)minimap\.rpf\// },
  { id: 'aim', name: 'Приціл', hint: 'Точка прицілу та позначки влучання.', test: /(^|\/)[^/]*(reticle|crosshair)[^/]*\.(gfx|ytd)$/ },
  { id: 'load', name: 'Екрани завантаження', hint: 'Картинки, які видно під час входу в гру.', test: /(^|\/)(loadingscreen|loadingnewsscreen)[^/]*\.(gfx|ytd)$/ },
  { id: 'hud', name: 'Інтерфейс', hint: 'Написи, гроші, меню паузи та кольори інтерфейсу.', test: /(^|\/)(hud[_.][^/]*|hud|mphud|frontend|busy_spinner|mouse_pointer|pause_menu_[^/]*|hudcolor|pausemenu[^/]*|fontmap|gfxfontlib|font_lib[^/]*)(\.[a-z0-9]+)?$/ },
  { id: 'sky', name: 'Погода й небо', hint: 'Час доби, погода, кольори картинки, хмари та зорі.', test: /(^|\/)(w_[^/]+|weather|timecycle[^/]*|clouds|cloudkeyframes|time)\.(xml|ymt)$|(^|\/)(skydome|fxweather)\.ytd$|(^|\/)cloudhats\// },
  { id: 'light', name: 'Графіка й світло', hint: 'Налаштування картинки, відблиски, далекі вогні та шейдери.', test: /(^|\/)(visualsettings|distantlights(_hd)?)\.dat$|(^|\/)lensflare[^/]*\.xml$|(^|\/)graphics\.ytd$|(^|\/)lodlights\.rpf\/|\.fxc$/ },
  { id: 'fx', name: 'Ефекти', hint: 'Спалахи пострілів, кров, вибухи, дим та екранні ефекти.', test: /\.ypt$|(^|\/)[^/]*fx\.dat$|(^|\/)decals[^/]*\.dat$|(^|\/)(fxdecal|peddamagedecals)\.ytd$|(^|\/)animpostfx\.ymt$/ },
  { id: 'water', name: 'Вода', hint: 'Колір і хвилі води.', test: /(^|\/)(water|watertune)[^/]*\.(dat|xml|ytd)$|(^|\/)waterfog[^/]*\// },
  { id: 'body', name: 'Одяг і броня', hint: 'Моделі й текстури персонажа мультиплеєра.', test: /(^|\/)mp_[mf]_[^/]*\/|(^|\/)mp_[mf]_[^/]*\.(ymt|ydd|ytd|yft)$/ },
  { id: 'car', name: 'Машини', hint: 'Моделі, текстури й поведінка транспорту.', test: /(^|\/)vehicles\.rpf\/|(^|\/)levels\/gta5\/vehicles\/|(^|\/)(handling\.meta|vehicles\.meta|car(cols|variations|modcols)\.(ymt|meta))$/ },
  { id: 'snd', name: 'Звуки', hint: 'Звуки пострілів, влучань та оточення.', test: /\.awc$|(^|\/)audio\/.*\.(rel|rpf)$/ },
];
const GUN = /(^|\/)w_(ar|pi|sb|sg|sr|sl|mg|lr|me|ex|at|am)_[^/]*\.(ytd|ydr|ydd|yft)$/;
/** Розділ файлу або '' — зброя та решта гри. */
export function kindOf(archive: string, path: string) {
  const p = `${archive}/${path}`.toLowerCase();
  return GUN.test(p) ? '' : KINDS.find((k) => k.test.test(p))?.id ?? '';
}
/** Шматки великої карти: назва закінчується рядком (0–2) і стовпчиком (0–1). */
export function mapTile(path: string): { set: string; row: number; col: number } | null {
  const m = /(?:^|\/)(minimap(?:_sea)?)_([0-2])_([01])\.ytd$/i.exec(path);
  return m && { set: m[1].toLowerCase(), row: +m[2], col: +m[3] };
}
/** Розділ мода, вийнятого з редуксу. У старих і збройових модів його немає. */
export function kindOfMod(places?: Record<string, string>) {
  const [, a, e] = Object.values(places ?? {})[0]?.split('|') ?? [];
  return e ? KINDS.find((k) => k.id === kindOf(a, e)) : undefined;
}
