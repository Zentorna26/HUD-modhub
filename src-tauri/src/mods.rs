//! Каталог і встановлені моди.
use crate::{open, pack::{self, Manifest}, net, say, scan, scene_of, Config, Res, Scene, App};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use hudplus::{game_running, journal::Journal, layers::{self, File}, rpf::Rpf};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};
use tauri::{AppHandle, Emitter, Manager, State};

const BASE: &str = match option_env!("HUDPLUS_TEST_CATALOG_URL") {
    Some(u) => u,
    None => "https://raw.githubusercontent.com/Zentorna26/HUD-modhub/main/catalog",
};
/// Позначка в журналі: ці зміни скасовують у «Моїх модах», а не в проєкті.
pub const MARK: &str = "Моди: ";

#[derive(Serialize, Deserialize, Clone)]
pub struct Installed {
    pub manifest: Manifest,
    pub enabled: bool,
    pub archive: PathBuf,
    /// Сила світіння, яку гравець змінив під себе.
    #[serde(default)]
    pub glow: crate::glow::Glow,
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Item {
    #[serde(flatten)]
    manifest: Manifest,
    file: String,
    sha256: String,
    size: u64,
}
#[derive(Serialize)]
pub struct Card { #[serde(flatten)] manifest: Manifest, size: u64, cover: Option<String>, installed: Option<String>, enabled: bool }

pub fn root(app: &AppHandle) -> Result<PathBuf> { Ok(app.path().app_local_data_dir()?.join("mods")) }
fn cache(app: &AppHandle) -> Result<PathBuf> { let d = app.path().app_cache_dir()?.join("catalog"); fs::create_dir_all(&d)?; Ok(d) }
fn jpg(b: &[u8]) -> Option<String> { b.starts_with(&[0xFF, 0xD8, 0xFF]).then(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(b))) }
fn safe(f: &str) -> bool { !f.is_empty() && !f.starts_with('.') && f.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) }

fn index(app: &AppHandle, fresh: bool) -> Result<Vec<Item>> {
    let f = cache(app)?.join("index.json");
    if fresh {
        let b = net::bytes(&format!("{BASE}/index.json"), 4 << 20)?;
        let v: Vec<Item> = serde_json::from_slice(&b).context("каталог пошкоджено")?;
        fs::write(&f, &b)?;
        return Ok(good(v));
    }
    Ok(good(serde_json::from_slice(&fs::read(f)?)?))
}
fn good(v: Vec<Item>) -> Vec<Item> { v.into_iter().filter(|i| i.manifest.check().is_ok() && safe(&i.file)).collect() }

#[derive(Serialize)]
pub struct Catalog { items: Vec<Card>, packs: Vec<pack::Info>, error: Option<String> }
/// Описи паків. Немає файлу — немає й описів: скіни однаково покажемо.
fn packs(app: &AppHandle) -> Vec<pack::Info> {
    let go = || -> Result<Vec<pack::Info>> {
        let f = cache(app)?.join("packs.json");
        if let Ok(b) = net::bytes(&format!("{BASE}/packs.json"), 1 << 20) { if serde_json::from_slice::<Vec<pack::Info>>(&b).is_ok() { fs::write(&f, &b)? } }
        Ok(serde_json::from_slice(&fs::read(f)?)?)
    };
    go().unwrap_or_default().into_iter().filter(|p| p.check().is_ok()).collect()
}
#[tauri::command(async)]
pub fn catalog(app: AppHandle, s: State<App>) -> Res<Catalog> {
    say((|| {
        let (items, error) = match index(&app, true) { Ok(v) => (v, None), Err(e) => (index(&app, false).unwrap_or_default(), Some(format!("{e:#}"))) };
        let have = s.config.lock().unwrap().mods.clone();
        let dir = cache(&app)?;
        let items = items.into_iter().map(|i| {
            let f = dir.join(format!("{}-{}.jpg", i.manifest.id, i.manifest.version));
            let cover = fs::read(&f).ok().or_else(|| {
                let want = i.manifest.files.get("cover.jpg")?;
                let b = net::bytes(&format!("{BASE}/{}.jpg", i.manifest.id), 3 << 20).ok().filter(|b| &net::hash(b) == want)?;
                let _ = fs::write(&f, &b);
                Some(b)
            });
            let m = have.iter().find(|m| m.manifest.id == i.manifest.id);
            Card { cover: cover.as_deref().and_then(jpg), size: i.size, installed: m.map(|m| m.manifest.version.clone()), enabled: m.is_some_and(|m| m.enabled), manifest: i.manifest }
        }).collect();
        Ok(Catalog { items, packs: packs(&app), error })
    })())
}
#[tauri::command(async)]
pub fn mods(app: AppHandle, s: State<App>) -> Res<Vec<Card>> {
    say((|| {
        let r = root(&app)?;
        Ok(s.config.lock().unwrap().mods.iter().map(|m| Card { cover: fs::read(r.join(&m.manifest.id).join("cover.jpg")).ok().as_deref().and_then(jpg), size: 0, installed: Some(m.manifest.version.clone()), enabled: m.enabled, manifest: m.manifest.clone() }).collect())
    })())
}

/// Розпаковує мод у тимчасову папку: з каталогу за id або з файлу.
fn stage(app: &AppHandle, id: Option<&str>, path: Option<&Path>) -> Result<(Manifest, PathBuf)> {
    let dir = cache(app)?.join("staged");
    if let Some(p) = path { return Ok((pack::unpack(p, &dir)?, dir)) }
    let id = id.context("не вибрано мод")?;
    let i = index(app, false)?.into_iter().find(|i| i.manifest.id == id).context("мода немає в каталозі")?;
    let f = cache(app)?.join(format!("{}-{}.hudmod", i.manifest.id, i.manifest.version));
    if !fs::read(&f).is_ok_and(|b| net::hash(&b) == i.sha256.to_lowercase()) {
        net::download(&format!("{BASE}/{}", i.file), &i.sha256, &f, 400 << 20, |p| { let _ = app.emit("mod-progress", (id, p)); })?;
    }
    let m = pack::unpack(&f, &dir)?;
    ensure!(m.id == i.manifest.id && m.version == i.manifest.version, "мод не відповідає каталогу");
    Ok((m, dir))
}

/// `guns`: список зброї гри, щоб не шукати заново для кожного скіна з пака.
fn locate(c: &Config, m: &Manifest, files: &[PathBuf], guns: &mut Option<Vec<scan::Weapon>>) -> Result<PathBuf> {
    let game = c.game.as_ref().context("спершу вкажіть папку гри в налаштуваннях")?;
    // Редукс може мати власну версію цієї зброї, і вона перекриває ту, що в доповненнях.
    for r in c.reduxes.iter().filter(|r| r.place != crate::redux::Place::Library && !r.target.is_empty()) {
        let mut f = game.clone();
        f.extend(r.target.split('/'));
        for w in scan::run(&f).map(|s| s.weapons).unwrap_or_default().into_iter().filter(|w| w.name == m.weapon) {
            if !layers::targets(&open(&w.archive)?, files)?.is_empty() { return Ok(w.archive) }
        }
    }
    if !m.archive.is_empty() {
        let mut p = game.clone();
        p.extend(m.archive.split('/'));
        let mut outer = game.clone();
        for x in m.archive.split('/') { outer.push(x); if outer.is_file() { break } }
        if outer.is_file() {
            let r = open(&p).with_context(|| format!("{}", outer.strip_prefix(game).unwrap_or(&outer).display()))?;
            if !layers::targets(&r, files)?.is_empty() { return Ok(p) }
        }
    }
    if guns.is_none() { *guns = Some(scan::run(game)?.weapons) }
    let mut v: Vec<_> = guns.iter().flatten().filter(|w| w.name == m.weapon).map(|w| w.archive.clone()).collect();
    v.sort_by_key(|p| std::cmp::Reverse(scan::rank(p)));
    for p in v { if !layers::targets(&open(&p)?, files)?.is_empty() { return Ok(p) } }
    bail!("не знайшли в грі зброю з цього мода")
}

/// Моделі й текстури скіна. Розділ редуксу їх не має.
pub fn files(app: &AppHandle, id: &str) -> Result<Vec<PathBuf>> {
    let d = root(app)?.join(id);
    if d.join("manifest.json").is_file() && serde_json::from_slice::<Manifest>(&fs::read(d.join("manifest.json"))?).is_ok_and(|m| !m.places.is_empty()) { return Ok(vec![]) }
    pack::contents(&d)
}
/// Які архіви міняє мод.
pub fn reach(c: &Config, m: &Installed) -> BTreeSet<PathBuf> {
    if m.manifest.places.is_empty() { return if m.archive.as_os_str().is_empty() { BTreeSet::new() } else { [m.archive.clone()].into() } }
    let Some(g) = &c.game else { return BTreeSet::new() };
    m.manifest.places.values().filter_map(|p| Some(pack::Spot::parse(p)?.path(g))).collect()
}
/// Архів → файли, які туди лягають.
pub type Todo = BTreeMap<PathBuf, Vec<File>>;
fn spread_at(app: &AppHandle, c: &Config, dir: &Path, m: &Installed) -> Result<Todo> {
    if m.manifest.places.is_empty() {
        if m.archive.as_os_str().is_empty() { return Ok(Todo::new()) }
        return Ok([(m.archive.clone(), crate::glow::bake(app, pack::contents(dir)?, &m.glow)?.into_iter().map(File::from).collect())].into());
    }
    let game = c.game.as_ref().context("спершу вкажіть папку гри в налаштуваннях")?;
    let mut out = Todo::new();
    for (n, p) in &m.manifest.places {
        let s = pack::Spot::parse(p).context("неправильне місце файлу")?;
        out.entry(s.path(game)).or_default().push(File { path: dir.join(n), entry: Some(s.entry) });
    }
    Ok(out)
}
pub fn spread(app: &AppHandle, c: &Config, m: &Installed) -> Result<Todo> { spread_at(app, c, &root(app)?.join(&m.manifest.id), m) }
/// Шари архіву: увімкнені моди по порядку, а поверх них власні проєкти користувача.
pub fn stack(app: &AppHandle, c: &Config, archive: &Path) -> Result<Vec<Vec<File>>> {
    let mut all = vec![];
    for m in c.mods.iter().filter(|m| m.enabled && reach(c, m).contains(archive)) { all.extend(spread(app, c, m)?.remove(archive)) }
    let mut own: Vec<_> = c.projects.iter().filter(|p| p.auto && p.archive == archive).collect();
    own.sort_by_key(|p| p.top);
    for p in own { all.push(crate::glow::bake(app, hudplus::project::files(&p.dir).unwrap_or_default(), &p.glow)?.into_iter().map(File::from).collect()) }
    Ok(all)
}
/// Що зміниться в архіві з таким списком модів. `extra`: файли, які щойно вимкнули або прибрали.
pub fn plan<F: Clone + Into<File>>(app: &AppHandle, c: &Config, archive: &Path, extra: &[F]) -> Result<Vec<(String, Vec<u8>)>> {
    let r = open(archive)?;
    let entries: BTreeSet<String> = layers::targets(&r, extra)?.into_keys().collect();
    layers::compose(&r, &layers::Bases::new(&r, archive), &entries, &stack(app, c, archive)?)
}
/// Перераховує архів після зміни списку модів.
pub fn rebuild<F: Clone + Into<File>>(app: &AppHandle, c: &Config, archive: &Path, extra: &[F], label: &str) -> Result<()> {
    let items = plan(app, c, archive, extra)?;
    if items.is_empty() { return Ok(()) }
    let r = open(archive)?;
    // Нові дані дописуються в архів, а старі лишаються в бекапі.
    crate::redux::room(r.file.parent().unwrap(), 2 * items.iter().map(|i| i.1.len() as u64).sum::<u64>())?;
    r.replace(&format!("{MARK}{label}"), &items)?;
    let base = layers::Bases::new(&r, archive);
    for (n, x) in &items { base.wrote(n, x)? }
    Ok(())
}
/// Переписує всі зачеплені архіви або жодного. `back`: список модів, до якого повертаємося після помилки.
fn push(app: &AppHandle, next: &Config, back: &Config, todo: &Todo, label: &str, restore: impl FnOnce()) -> Result<()> {
    for (i, (a, f)) in todo.iter().enumerate() {
        if let Err(e) = rebuild(app, next, a, f, label) {
            restore();
            for (a, f) in todo.iter().take(i) { let _ = rebuild(app, back, a, f, "повернуто після помилки"); }
            return Err(e);
        }
    }
    Ok(())
}
/// Лишає тільки архіви, які в цій грі є. Повертає ще й назви файлів, для яких місця не знайшлося.
fn able(todo: Todo) -> Result<(Todo, Vec<String>)> {
    let (mut ok, mut lost) = (Todo::new(), vec![]);
    for (a, f) in todo {
        let have: Option<BTreeSet<String>> = Rpf::open(&a).ok().map(|r| r.entries().iter().map(|e| e.path.to_lowercase()).collect());
        let (yes, no): (Vec<File>, Vec<File>) = f.into_iter().partition(|f| have.as_ref().is_some_and(|h| f.entry.as_ref().map_or(true, |e| h.contains(&e.to_lowercase()))));
        lost.extend(no.iter().map(|f| f.entry.as_deref().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string()));
        if !yes.is_empty() { ok.insert(a, yes); }
    }
    ensure!(!ok.is_empty(), "у вашій грі немає файлів, які міняє цей мод");
    Ok((ok, lost))
}
fn merge(a: &mut Todo, b: Todo) { for (k, v) in b { a.entry(k).or_default().extend(v) } }

#[derive(Serialize)]
pub struct Outcome { name: String, conflicts: Vec<String>, /** Файли мода, яких немає в архіві гри. */ missing: Vec<String> }
/// `order`: None — спитати при конфлікті, "top" — новий мод поверх, "bottom" — під наявними.
#[tauri::command(async)]
pub fn mod_install(app: AppHandle, s: State<App>, id: Option<String>, path: Option<PathBuf>, order: Option<String>) -> Res<Outcome> {
    say((|| {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        let _g = s.op.lock().unwrap();
        let (m, staged) = stage(&app, id.as_deref(), path.as_deref())?;
        let cfg = s.config.lock().unwrap().clone();
        crate::load_keys(&app);
        let prev = cfg.mods.iter().position(|x| x.manifest.id == m.id);
        let mut new = Installed { archive: if m.places.is_empty() { locate(&cfg, &m, &pack::contents(&staged)?, &mut None)? } else { PathBuf::new() }, manifest: m.clone(), enabled: true, glow: prev.map(|i| cfg.mods[i].glow.clone()).unwrap_or_default() };
        let mut mine = spread_at(&app, &cfg, &staged, &new)?;
        let mut missing = vec![];
        if !m.places.is_empty() { (mine, missing) = able(mine)?; }
        let mut hits: BTreeMap<PathBuf, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
        for (a, f) in &mine { hits.insert(a.clone(), layers::targets(&open(a)?, f)?); }
        if m.places.is_empty() {
            let have: Vec<String> = hits.values().flat_map(|h| h.keys()).map(|e| e.rsplit('/').next().unwrap().to_lowercase()).collect();
            missing = pack::contents(&staged)?.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).filter(|f| !f.ends_with(".png") && !have.contains(&f.to_lowercase())).collect();
        }
        let touches = |x: &Installed| -> bool {
            if !reach(&cfg, x).iter().any(|a| hits.contains_key(a)) { return false }
            spread(&app, &cfg, x).is_ok_and(|t| t.iter().any(|(a, f)| hits.get(a).is_some_and(|h| open(a).and_then(|r| layers::targets(&r, f)).is_ok_and(|t| t.iter().any(|(e, n)| h.get(e).is_some_and(|k| layers::clash(k, n)))))))
        };
        let rivals: Vec<usize> = cfg.mods.iter().enumerate().filter(|(_, x)| x.enabled && x.manifest.id != m.id && touches(x)).map(|(i, _)| i).collect();
        if order.is_none() && !rivals.is_empty() {
            return Ok(Outcome { name: m.name, conflicts: rivals.iter().map(|i| { let m = &cfg.mods[*i].manifest; if m.pack.is_empty() { m.name.clone() } else { format!("{} ({})", m.name, m.pack) } }).collect(), missing: vec![] });
        }
        // Попередня версія цього мода: її файли теж треба перерахувати.
        let dir = root(&app)?;
        let home = dir.join(&m.id);
        let mut todo = mine;
        if let Some(o) = prev.map(|i| &cfg.mods[i]).filter(|o| o.enabled) { merge(&mut todo, spread(&app, &cfg, o).unwrap_or_default()) }
        let backup = dir.join(format!(".{}", m.id));
        fs::create_dir_all(&dir)?;
        let _ = fs::remove_dir_all(&backup);
        if home.exists() { fs::rename(&home, &backup)? }
        let undo = || { let _ = fs::remove_dir_all(&home); if backup.exists() { let _ = fs::rename(&backup, &home); } };
        let put = (|| -> Result<()> { fs::create_dir_all(&home)?; for f in fs::read_dir(&staged)? { let f = f?.path(); fs::copy(&f, home.join(f.file_name().unwrap()))?; } Ok(()) })();
        if let Err(e) = put { undo(); return Err(e) }
        let mut next = cfg.clone();
        if let Some(i) = prev { next.mods.remove(i); }
        let at = if order.as_deref() == Some("bottom") { next.mods.iter().position(|x| rivals.iter().any(|r| cfg.mods[*r].manifest.id == x.manifest.id)).unwrap_or(next.mods.len()) } else if order.as_deref() != Some("top") { prev.unwrap_or(next.mods.len()).min(next.mods.len()) } else { next.mods.len() };
        new.enabled = true;
        next.mods.insert(at, new);
        push(&app, &next, &cfg, &todo, &m.name, undo)?;
        s.edit(|c| { c.mods = next.mods; Ok(()) })?;
        let _ = fs::remove_dir_all(&backup);
        let _ = fs::remove_dir_all(&staged);
        Ok(Outcome { name: m.name, conflicts: vec![], missing })
    })())
}

/// Додає мод у «Мої моди» вимкненим. Гру не чіпає, тому працює й під час гри.
#[tauri::command(async)]
pub fn mod_add(app: AppHandle, s: State<App>, id: Option<String>, path: Option<PathBuf>) -> Res<String> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let (m, staged) = stage(&app, id.as_deref(), path.as_deref())?;
        ensure!(!s.config.lock().unwrap().mods.iter().any(|x| x.manifest.id == m.id), "цей мод уже є у «Моїх модах»");
        let home = root(&app)?.join(&m.id);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home)?;
        for f in fs::read_dir(&staged)? { let f = f?.path(); fs::copy(&f, home.join(f.file_name().unwrap()))?; }
        let _ = fs::remove_dir_all(&staged);
        let name = m.name.clone();
        // Архів шукаємо, коли мод увімкнуть: до того гра може змінитися.
        s.edit(|c| { c.mods.push(Installed { manifest: m, enabled: false, archive: PathBuf::new(), glow: Default::default() }); Ok(()) })?;
        Ok(name)
    })())
}

fn change(app: &AppHandle, s: &App, id: &str, f: impl FnOnce(&mut Vec<Installed>, usize)) -> Result<()> {
    let _g = s.op.lock().unwrap();
    let old = s.config.lock().unwrap().clone();
    let mut c = old.clone();
    let i = c.mods.iter().position(|m| m.manifest.id == id).context("мод не знайдено")?;
    let m = c.mods[i].clone();
    f(&mut c.mods, i);
    let on = c.mods.get(i).is_some_and(|x| x.manifest.id == id && x.enabled);
    if on || m.enabled {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        crate::load_keys(app);
        if on && !m.enabled && m.manifest.places.is_empty() { c.mods[i].archive = locate(&c, &m.manifest, &pack::contents(&root(app)?.join(id))?, &mut None)?; }
        // Файли могли зникнути з диска. Тоді для вимкнення досить назв із опису мода.
        let now = if on { c.mods[i].clone() } else { m.clone() };
        let todo = if on { able(spread(app, &c, &now)?)?.0 } else { spread(app, &c, &now).unwrap_or_else(|_| named(&c, &now)).into_iter().filter(|(a, _)| now.manifest.places.is_empty() || Rpf::open(a).is_ok()).collect() };
        push(app, &c, &old, &todo, &m.manifest.name, || {})?;
        if c.mods.len() < old.mods.len() { tidy(&todo) }
    }
    s.edit(|x| { x.mods = c.mods; Ok(()) })
}
/// Те саме, що `spread`, але з самих назв: для скіна, файлів якого вже немає.
fn named(c: &Config, m: &Installed) -> Todo {
    reach(c, m).into_iter().map(|a| (a, m.manifest.files.keys().filter(|f| f.contains('/')).map(|f| File::from(PathBuf::from(f.rsplit('/').next().unwrap()))).collect())).collect()
}
#[derive(Deserialize)]
pub struct Src { pub id: Option<String>, pub path: Option<PathBuf> }
#[derive(Serialize, Default)]
pub struct Many { pub done: usize, /** «назва: причина» */ pub failed: Vec<String>, /** Моди, які тепер є в бібліотеці. */ pub ids: Vec<String>, /** Гра запущена: стільки дій чекає на вихід із неї. */ queued: usize, /** Якийсь архів переписати не вдалося. */ #[serde(skip)] pub broken: bool }
/// Переписує кожен зачеплений архів один раз. Повертає архіви, які змінити не вдалося: вони лишилися, як були.
fn apply(app: &AppHandle, next: &Config, todo: &Todo, label: &str) -> Vec<(PathBuf, String)> {
    todo.iter().filter_map(|(a, f)| rebuild(app, next, a, f, label).err().map(|e| (a.clone(), format!("{e:#}")))).collect()
}

/// Після видалення модів повертає архіви, у яких більше нічого від HUD+ немає, байт у байт. Вміст при цьому не міняється, тож невдача не страшна.
fn tidy(todo: &Todo) {
    let files: BTreeSet<&Path> = todo.keys().filter_map(|a| a.ancestors().find(|p| p.is_file())).collect();
    for f in files { let _ = layers::tidy(f, |l| l.starts_with(MARK)); }
}
/// Частина архівів не змінилася: моди, які на них розраховували, повертаємо в попередній стан і прибираємо з решти архівів.
fn retreat(app: &AppHandle, old: &Config, next: &mut Config, bad: &[(PathBuf, String)], mine: impl Fn(&Installed) -> bool, state: impl Fn(&Installed) -> bool) -> Vec<(String, String)> {
    let (mut out, mut again) = (vec![], Todo::new());
    for i in 0..next.mods.len() {
        let m = next.mods[i].clone();
        if !mine(&m) { continue }
        let Some((_, e)) = bad.iter().find(|(a, _)| reach(old, &m).contains(a)) else { continue };
        merge(&mut again, spread(app, old, &m).unwrap_or_else(|_| named(old, &m)).into_iter().filter(|(a, _)| !bad.iter().any(|b| &b.0 == a) && Rpf::open(a).is_ok()).collect());
        next.mods[i].enabled = state(&m);
        out.push((m.manifest.name.clone(), e.clone()));
    }
    if !again.is_empty() { apply(app, next, &again, "повернуто після помилки"); }
    out
}

/// Встановлює (on) або лише додає кілька модів за раз. Новіші лягають поверх наявних.
#[tauri::command(async)]
pub fn mods_put(app: AppHandle, s: State<App>, items: Vec<Src>, on: bool) -> Res<Many> {
    say((|| {
        ensure!(!on || !game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        crate::load_keys(&app);
        let _g = s.op.lock().unwrap();
        // Файл .hudpack розкладаємо на окремі скіни.
        let mut all: Vec<Src> = vec![];
        for (k, i) in items.into_iter().enumerate() {
            match &i.path { Some(p) if crate::ext(p) == "hudpack" => all.extend(pack::unbundle(p, &cache(&app)?.join(format!("bundle-{k}")))?.1.into_iter().map(|p| Src { id: None, path: Some(p) })), _ => all.push(i) }
        }
        let cfg = s.config.lock().unwrap().clone();
        let (mut next, mut out, mut todo, mut guns, mut fresh) = (cfg.clone(), Many::default(), Todo::new(), None, BTreeSet::new());
        let mut out_ids: Vec<String> = vec![];
        let (home, n) = (root(&app)?, all.len());
        fs::create_dir_all(&home)?;
        for (k, i) in all.iter().enumerate() {
            let _ = app.emit("put-progress", (k + 1, n));
            let mut title = i.id.clone().or_else(|| i.path.as_deref().map(crate::stem)).unwrap_or_default();
            let mut one = || -> Result<()> {
                let (m, staged) = stage(&app, i.id.as_deref(), i.path.as_deref())?;
                title = m.name.clone();
                let prev = next.mods.iter().position(|x| x.manifest.id == m.id);
                out_ids.push(m.id.clone());
                if !on && prev.is_some() { return Ok(()) }
                let archive = if on && m.places.is_empty() { locate(&cfg, &m, &pack::contents(&staged)?, &mut guns)? } else { PathBuf::new() };
                let (dir, old) = (home.join(&m.id), home.join(format!(".{}", m.id)));
                // Файли попередньої версії: їх місця теж треба перерахувати.
                let was = prev.map(|p| &next.mods[p]).filter(|x| x.enabled).map(|x| spread(&app, &cfg, x).unwrap_or_else(|_| named(&cfg, x)));
                let _ = fs::remove_dir_all(&old);
                if dir.exists() { fs::rename(&dir, &old)? }
                let put = (|| -> Result<()> { fs::create_dir_all(&dir)?; for f in fs::read_dir(&staged)? { let f = f?.path(); fs::copy(&f, dir.join(f.file_name().unwrap()))?; } Ok(()) })();
                if let Err(e) = put { let _ = fs::remove_dir_all(&dir); if old.exists() { fs::rename(&old, &dir)? } return Err(e) }
                let _ = fs::remove_dir_all(&old);
                let prev = prev.map(|p| next.mods.remove(p));
                let glow = prev.as_ref().map(|x| x.glow.clone()).unwrap_or_default();
                let new = Installed { manifest: m, enabled: on, archive, glow };
                let mine = if on { let t = spread(&app, &cfg, &new)?; if new.manifest.places.is_empty() { t } else { able(t)?.0 } } else { Todo::new() };
                merge(&mut todo, was.unwrap_or_default());
                merge(&mut todo, mine);
                fresh.insert(new.manifest.id.clone());
                next.mods.push(new);
                Ok(())
            };
            if let Err(e) = one() { out.failed.push(format!("{title}: {e:#}")) } else { out.done += 1 }
        }
        let bad = apply(&app, &next, &todo, &format!("встановлено скінів: {}", fresh.len()));
        out.broken = !bad.is_empty();
        for (id, e) in retreat(&app, &cfg, &mut next, &bad, |m| fresh.contains(&m.manifest.id) && m.enabled, |_| false) { out.done -= 1; out.failed.push(format!("{id}: {e}")) }
        for k in 0..n { let _ = fs::remove_dir_all(cache(&app)?.join(format!("bundle-{k}"))); }
        out.ids = out_ids;
        s.edit(|c| { c.mods = next.mods; Ok(()) })?;
        Ok(out)
    })())
}
/// Вмикає, вимикає або видаляє кілька модів за раз.
#[tauri::command(async)]
pub fn mods_set(app: AppHandle, s: State<App>, ids: Vec<String>, action: String) -> Res<Many> {
    if game_running() {
        let have = s.config.lock().unwrap().mods.clone();
        let jobs: Vec<crate::queue::Job> = ids.iter().filter_map(|i| have.iter().find(|m| m.manifest.id == *i)).map(|m| crate::queue::Job { kind: "mod".into(), id: m.manifest.id.clone(), action: action.clone(), name: m.manifest.name.clone(), plan: None }).collect();
        // Вимкнені моди гри не торкаються, їх можна видалити одразу.
        if !(action == "remove" && have.iter().all(|m| !m.enabled || !ids.contains(&m.manifest.id))) {
            let n = jobs.len();
            say(crate::queue::add(&app, &s, jobs))?;
            return Ok(Many { done: n, queued: n, ..Default::default() });
        }
    }
    say(set_many(&app, &s, &ids, &action))
}
pub fn set_many(app: &AppHandle, s: &App, ids: &[String], action: &str) -> Result<Many> {
    let _g = s.op.lock().unwrap();
        let cfg = s.config.lock().unwrap().clone();
        let mine: BTreeSet<String> = cfg.mods.iter().map(|m| m.manifest.id.clone()).filter(|i| ids.contains(i)).collect();
        // top: увімкнути й покласти поверх решти в тому порядку, в якому їх передали.
        let on = action == "on" || action == "top";
        ensure!(["on", "top", "off", "remove"].contains(&action), "невідома дія");
        let (mut next, mut out, mut todo, mut guns) = (cfg.clone(), Many::default(), Todo::new(), None);
        if on || cfg.mods.iter().any(|m| m.enabled && mine.contains(&m.manifest.id)) { ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть"); crate::load_keys(app); }
        let home = root(app)?;
        if action == "top" { next.mods.sort_by_key(|m| ids.iter().position(|i| *i == m.manifest.id).map_or(0, |p| p + 1)); }
        for i in 0..next.mods.len() {
            let m = next.mods[i].clone();
            if !mine.contains(&m.manifest.id) || m.enabled == on && action != "top" { continue }
            let one = || -> Result<(PathBuf, Todo)> {
                if !on { return Ok((m.archive.clone(), spread(app, &cfg, &m).unwrap_or_else(|_| named(&cfg, &m)).into_iter().filter(|(a, _)| m.manifest.places.is_empty() || Rpf::open(a).is_ok()).collect())) }
                if !m.manifest.places.is_empty() { return Ok((PathBuf::new(), able(spread(app, &cfg, &m)?)?.0)) }
                let a = locate(&cfg, &m.manifest, &pack::contents(&home.join(&m.manifest.id))?, &mut guns)?;
                let t = spread(app, &cfg, &Installed { archive: a.clone(), ..m.clone() })?;
                Ok((a, t))
            };
            let mut one = one;
            match one() {
                Ok((a, t)) => { merge(&mut todo, t); next.mods[i].archive = a; next.mods[i].enabled = on; }
                Err(e) => out.failed.push(format!("{}: {e:#}", m.manifest.name)),
            }
        }
        let bad = apply(app, &next, &todo, if on { "увімкнено пак" } else { "вимкнено пак" });
        for (n, e) in retreat(app, &cfg, &mut next, &bad, |m| mine.contains(&m.manifest.id), |m| cfg.mods.iter().any(|x| x.manifest.id == m.manifest.id && x.enabled)) { out.failed.push(format!("{n}: {e}")) }
        if action == "remove" {
            let gone: Vec<String> = next.mods.iter().filter(|m| mine.contains(&m.manifest.id) && !m.enabled).map(|m| m.manifest.id.clone()).collect();
            next.mods.retain(|m| !gone.contains(&m.manifest.id));
            s.edit(|c| { c.mods = next.mods; Ok(()) })?;
            for i in gone { let _ = fs::remove_dir_all(home.join(i)); }
            tidy(&todo);
        } else { s.edit(|c| { c.mods = next.mods; Ok(()) })? }
        out.done = mine.len().saturating_sub(out.failed.len());
        Ok(out)
}
/// Збирає вибрані моди в один файл .hudpack.
#[tauri::command(async)]
pub fn mods_pack(app: AppHandle, s: State<App>, ids: Vec<String>, projects: Option<Vec<String>>, info: pack::Info, to: PathBuf) -> Res<u64> {
    say((|| {
        info.check()?;
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let (home, tmp) = (root(&app)?, cache(&app)?.join("bundling"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        let mut v = vec![];
        let from: Vec<&crate::Project> = c.projects.iter().filter(|p| projects.iter().flatten().any(|i| *i == p.id)).collect();
        // Якщо вибрано і проєкт, і мод із нього, беремо проєкт: він новіший.
        let twin: Vec<String> = from.iter().map(|p| identity(&c, p).id).collect();
        for m in c.mods.iter().filter(|m| ids.contains(&m.manifest.id) && !twin.contains(&m.manifest.id)) {
            let d = home.join(&m.manifest.id);
            let f = tmp.join(format!("{}-{}.hudmod", m.manifest.id, m.manifest.version));
            pack::write(Manifest { pack: info.name.clone(), ..m.manifest.clone() }, &pack::stored(&d, &m.manifest)?, fs::read(d.join("cover.jpg")).ok(), &f).with_context(|| m.manifest.name.clone())?;
            v.push(f);
        }
        for p in from {
            let files = crate::glow::bake(&app, hudplus::project::files(&p.dir)?, &p.glow)?;
            ensure!(!files.is_empty(), "{}: у проєкті ще немає вашого скіна", p.name);
            let m = Manifest { name: p.name.trim().into(), author: info.author.clone(), version: info.version.clone(), category: "gunpack".into(), pack: info.name.clone(), ..identity(&c, p) };
            let f = tmp.join(format!("{}-{}.hudmod", m.id, m.version));
            pack::write(m, &files, cover_of(&app, &p.id), &f).with_context(|| p.name.clone())?;
            v.push(f);
        }
        ensure!(!v.is_empty(), "не вибрано жодного скіна");
        pack::bundle(&info, &v, &to)?;
        let _ = fs::remove_dir_all(&tmp);
        s.edit(|c| { c.author = Some(info.author.clone()); Ok(()) })?;
        Ok(fs::metadata(&to)?.len())
    })())
}
#[tauri::command(async)]
pub fn mod_toggle(app: AppHandle, s: State<App>, id: String, on: bool) -> Res<()> {
    if game_running() { return mods_set(app, s, vec![id], if on { "on" } else { "off" }.into()).map(|_| ()) }
    say(change(&app, &s, &id, |m, i| m[i].enabled = on))
}
#[tauri::command(async)]
pub fn mod_remove(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    if game_running() { return mods_set(app, s, vec![id], "remove".into()).map(|_| ()) }
    say(change(&app, &s, &id, |m, i| { m.remove(i); }).and_then(|_| { let _ = fs::remove_dir_all(root(&app)?.join(&id)); Ok(()) }))
}

/// 3D-перегляд. Мод із каталогу спершу завантажується, але не встановлюється.
#[tauri::command(async)]
pub fn mod_scene(app: AppHandle, s: State<App>, id: String) -> Res<Scene> {
    say((|| {
        let _g = s.op.lock().unwrap();
        crate::load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        ensure!(!c.mods.iter().any(|m| m.manifest.id == id && !m.manifest.places.is_empty()), "у цьому моді немає зброї");
        let (m, dir) = match c.mods.iter().find(|m| m.manifest.id == id) { Some(m) => (m.manifest.clone(), root(&app)?.join(&id)), None => stage(&app, Some(&id), None)? };
        let files = pack::contents(&dir)?;
        // Мод може мати власну модель.
        let r = open(&locate(&c, &m, &files, &mut None)?)?;
        scene_of(&[(&r, "")], &m.weapon, &files, &[])
    })())
}

/// Повертає всі архіви, яких торкався HUD+, до першої зміни.
#[tauri::command(async)]
pub fn restore_game(app: AppHandle, s: State<App>) -> Res<usize> {
    say((|| {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        crate::load_keys(&app);
        let _g = s.op.lock().unwrap();
        // Спершу повертаємо файли, які заступили редукси, а тоді скасовуємо зміни в них.
        crate::redux::out_all(&app, &s)?;
        let c = s.config.lock().unwrap().clone();
        let live: Vec<PathBuf> = c.reduxes.iter().filter(|r| r.place == crate::redux::Place::Live).filter_map(|r| crate::redux::here(&app, &c, r).ok()).collect();
        let files: BTreeSet<PathBuf> = c.mods.iter().map(|m| &m.archive).chain(c.projects.iter().filter(|p| p.redux.is_none()).map(|p| &p.archive)).chain(&live).filter_map(|a| Some(Rpf::open(a).ok()?.file))
            // Архіви видалених модів і проєктів: їх уже немає в списках, але бекап поруч лишився.
            .chain(c.game.iter().flat_map(|g| scan::files(g)).filter(|f| Journal::new(f).dir().is_dir())).collect();
        s.edit(|c| { c.mods.iter_mut().for_each(|m| m.enabled = false); c.projects.iter_mut().filter(|p| p.redux.is_none()).for_each(|p| p.auto = false); Ok(()) })?;
        let mut n = 0;
        for f in files {
            open(&f)?;
            let j = Journal::new(&f);
            while j.rollback_last().with_context(|| f.display().to_string())?.is_some() { n += 1 }
            layers::forget(&f);
        }
        Ok(n)
    })())
}

#[derive(Deserialize)]
pub struct Draft { name: String, author: String, version: String, category: String, description: String, textures: Vec<String>, cover: Option<String> }
/// Збирає .hudmod із проєкту. Текстури, яких немає в папці, беруться з гри.
#[tauri::command(async)]
pub fn project_pack(app: AppHandle, s: State<App>, id: String, draft: Draft, to: PathBuf) -> Res<u64> {
    say((|| {
        let p = s.project(&id)?;
        let _g = s.op.lock().unwrap();
        let r = open(&p.archive)?;
        let tmp = cache(&app)?.join("packing");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        let own = hudplus::project::files(&p.dir)?;
        let mut files = crate::glow::bake(&app, own.iter().filter(|f| crate::ext(f) != "png").cloned().collect(), &p.glow)?;
        let ytds = crate::ytds(&r, &p.weapon)?;
        for t in &draft.textures {
            if let Some(f) = own.iter().find(|f| crate::ext(f) == "png" && crate::clean(f) == t.to_lowercase()) { files.push(f.clone()); continue }
            let (y, x) = ytds.iter().flat_map(|(_, y)| y.textures.iter().map(move |t| (y, t))).filter(|(_, x)| x.name.eq_ignore_ascii_case(t)).max_by_key(|(_, x)| x.width).context("немає такої текстури")?;
            let f = tmp.join(format!("{}.png", x.name));
            y.image(x, 0).save(&f)?;
            files.push(f);
        }
        ensure!(!files.is_empty(), "оберіть хоча б одну текстуру");
        let m = Manifest {
            name: draft.name.trim().into(), author: draft.author.trim().into(), version: draft.version.trim().into(), category: draft.category, description: draft.description.trim().into(),
            ..identity(&s.config.lock().unwrap(), &p)
        };
        let cover = draft.cover.as_deref().and_then(|c| c.strip_prefix("data:image/jpeg;base64,")).map(|c| STANDARD.decode(c)).transpose()?;
        let m = pack::write(m, &files, cover, &to)?;
        let _ = fs::remove_dir_all(&tmp);
        s.edit(|c| { c.author = Some(m.author); Ok(()) })?;
        Ok(fs::metadata(&to)?.len())
    })())
}
/// Незмінна частина опису мода, зібраного з проєкту. Однаковий id у наступних версіях, щоб гравці отримували оновлення, а не другий мод.
/// Власний проєкт на основі скіна з «Моїх модів»: його файли можна міняти, а сам мод лишається як був.
#[tauri::command(async)]
pub fn mod_project(app: AppHandle, s: State<App>, id: String, name: String, auto: bool) -> Res<crate::Project> {
    say((|| {
        crate::load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let m = c.mods.iter().find(|m| m.manifest.id == id).context("мод не знайдено")?.clone();
        ensure!(m.manifest.places.is_empty() && !m.manifest.weapon.is_empty(), "так можна міняти лише скіни зброї");
        let list = files(&app, &id)?;
        ensure!(!list.is_empty(), "у моді немає файлів скіна");
        let at = if m.archive.is_file() { m.archive.clone() } else { locate(&c, &m.manifest, &list, &mut None)? };
        crate::make_project(&app, &s, name, m.manifest.weapon.clone(), at, auto, |dir| {
            for f in &list { fs::copy(f, dir.join(f.file_name().context("немає назви файлу")?))?; }
            Ok(m.glow.clone())
        })
    })())
}
fn identity(c: &Config, p: &crate::Project) -> Manifest {
    let slug: String = p.weapon.trim_start_matches("w_").replace('_', "-");
    Manifest {
        id: format!("{}-{}", slug.chars().take(40).collect::<String>(), p.id), weapon: p.weapon.clone(),
        archive: c.game.as_ref().and_then(|g| p.archive.strip_prefix(g).ok()).map(|a| a.to_string_lossy().replace('\\', "/")).unwrap_or_default(), ..Default::default()
    }
}
fn cover_file(app: &AppHandle, id: &str) -> Result<PathBuf> {
    ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()), "неправильний проєкт");
    Ok(app.path().app_local_data_dir()?.join("covers").join(format!("{id}.jpg")))
}
fn cover_of(app: &AppHandle, id: &str) -> Option<Vec<u8>> { fs::read(cover_file(app, id).ok()?).ok().filter(|b| b.starts_with(&[0xFF, 0xD8, 0xFF]) && b.len() < 3 << 20) }
/// Знімок 3D-перегляду: картинка для списку проєктів і обкладинка мода.
#[tauri::command(async)]
pub fn project_cover(app: AppHandle, s: State<App>, id: String, cover: String) -> Res<()> {
    say((|| {
        s.project(&id)?;
        let b = STANDARD.decode(cover.strip_prefix("data:image/jpeg;base64,").context("неправильна обкладинка")?)?;
        ensure!(b.len() < 3 << 20, "обкладинка завелика");
        let f = cover_file(&app, &id)?;
        fs::create_dir_all(f.parent().unwrap())?;
        Ok(fs::write(f, b)?)
    })())
}
#[tauri::command(async)]
pub fn project_covers(app: AppHandle, s: State<App>) -> Res<BTreeMap<String, String>> {
    let v = s.config.lock().unwrap().projects.clone();
    Ok(v.iter().filter_map(|p| Some((p.id.clone(), jpg(&cover_of(&app, &p.id)?)?))).collect())
}
/// Кладе скін із проєкту в «Мої моди». Повторно — оновлює той самий мод. Повертає true, якщо мод уже був.
#[tauri::command(async)]
pub fn project_mod(app: AppHandle, s: State<App>, id: String) -> Res<bool> {
    let made = (|| -> Result<(PathBuf, bool, bool)> {
        let p = s.project(&id)?;
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let files = crate::glow::bake(&app, hudplus::project::files(&p.dir)?, &p.glow)?;
        ensure!(!files.is_empty(), "у проєкті ще немає вашого скіна. Спершу додайте свою текстуру або модель");
        let base = identity(&c, &p);
        let old = c.mods.iter().find(|m| m.manifest.id == base.id);
        let version = old.and_then(|o| crate::update::numbers(&o.manifest.version)).map_or("1.0.0".into(), |v| format!("{}.{}.{}", v[0], v[1], v[2] + 1));
        let author = c.author.clone().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "не вказано".into());
        let m = Manifest { name: p.name.trim().into(), author, version, category: "gunpack".into(), ..base };
        let to = cache(&app)?.join(format!("own-{}.hudmod", p.id));
        let keep = old.and_then(|o| fs::read(root(&app).ok()?.join(&o.manifest.id).join("cover.jpg")).ok());
        let m = pack::write(m, &files, cover_of(&app, &p.id).or(keep), &to)?;
        if old.is_some_and(|o| o.enabled) { return Ok((to, true, true)) }
        // Вимкнений мод гри не торкається, тож досить замінити файли.
        let (home, staged) = (root(&app)?.join(&m.id), cache(&app)?.join("staged"));
        let m = pack::unpack(&to, &staged)?;
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home)?;
        for f in fs::read_dir(&staged)? { let f = f?.path(); fs::copy(&f, home.join(f.file_name().unwrap()))?; }
        let _ = fs::remove_dir_all(&staged);
        let had = old.is_some();
        s.edit(|c| {
            match c.mods.iter_mut().find(|x| x.manifest.id == m.id) { Some(x) => x.manifest = m, None => c.mods.push(Installed { manifest: m, enabled: false, archive: PathBuf::new(), glow: Default::default() }) }
            Ok(())
        })?;
        Ok((to, had, false))
    })();
    let (to, had, live) = say(made)?;
    if live { mod_install(app, s, None, Some(to), Some("keep".into()))?; }
    Ok(had)
}
/// Власний пак: список модів із «Моїх модів» та опис. Файл .hudpack збирається з нього, коли його завантажують.
#[derive(Serialize, Deserialize, Clone)]
pub struct Own { pub id: String, pub info: pack::Info, pub mods: Vec<String> }
/// Створює або змінює пак. Скіни з проєктів спершу лягають у «Мої моди».
#[tauri::command(async)]
pub fn pack_save(app: AppHandle, s: State<App>, id: Option<String>, info: pack::Info, mods: Vec<String>, projects: Vec<String>) -> Res<Own> {
    say(info.check())?;
    let same = s.config.lock().unwrap().packs.iter().any(|p| p.info.name == info.name && Some(&p.id) != id.as_ref());
    if same { return Err(format!("пак «{}» уже є. Оберіть іншу назву", info.name)) }
    // Нік потрібен уже зараз: з ним скіни проєктів ляжуть у бібліотеку.
    say(s.edit(|c| { c.author = Some(info.author.clone()); Ok(()) }))?;
    let mut all = mods;
    for p in &projects {
        project_mod(app.clone(), app.state(), p.clone())?;
        let c = s.config.lock().unwrap();
        if let Some(p) = c.projects.iter().find(|x| x.id == *p) { all.push(identity(&c, p).id) }
    }
    say((|| {
        let have: BTreeSet<String> = s.config.lock().unwrap().mods.iter().map(|m| m.manifest.id.clone()).collect();
        let mut seen = BTreeSet::new();
        all.retain(|i| have.contains(i) && seen.insert(i.clone()));
        ensure!(!all.is_empty(), "виберіть хоча б один скін");
        s.edit(|c| {
            let p = Own { id: id.clone().unwrap_or_else(|| format!("{:x}", crate::now())), info, mods: all };
            match c.packs.iter_mut().find(|x| x.id == p.id) { Some(x) => *x = p.clone(), None => { ensure!(id.is_none(), "пак не знайдено"); c.packs.push(p.clone()) } }
            Ok(p)
        })
    })())
}
/// Прибирає лише пак: моди з нього лишаються.
#[tauri::command(async)]
pub fn pack_forget(s: State<App>, id: String) -> Res<()> { say(s.edit(|c| { c.packs.retain(|p| p.id != id); Ok(()) })) }
