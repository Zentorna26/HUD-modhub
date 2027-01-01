//! Редукс: цілий .rpf (наприклад, update.rpf). HUD+ працює з власною копією, завантажений файл не чіпає.
//! Під час встановлення копія стає на місце файлу гри, а попередній файл чекає поруч.
use crate::{data_url, ext, load_keys, mods::{self, MARK}, open, say, scan, scene_of, App, Config, Res, Scene};
use anyhow::{bail, ensure, Context, Result};
use hudplus::{game_running, journal::Journal, layers, rpf::{Kind, Rpf}, ytd::Ytd};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::{Read, Write}, path::{Path, PathBuf}, time::SystemTime};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Копія лежить у бібліотеці HUD+.
    Library,
    /// Копія стоїть у грі замість її файлу.
    Game,
    /// Файл самої гри, відкритий без копіювання.
    Live,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Redux {
    pub id: String,
    pub name: String,
    pub file: String,
    /// Шлях від папки гри або "", якщо цілком такий файл встановити не можна.
    pub target: String,
    pub place: Place,
    /// Перелік файлів редуксу та версія гри на момент встановлення.
    #[serde(default)]
    names: String,
    #[serde(default)]
    exe: String,
}

fn root(app: &AppHandle) -> Result<PathBuf> { Ok(app.path().app_local_data_dir()?.join("reduxes")) }
fn beside(p: &Path, x: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(x);
    p.with_file_name(n)
}
/// Попередній файл гри на час, поки стоїть редукс.
fn aside(t: &Path) -> PathBuf { beside(t, ".hudplus-original") }
fn lib(app: &AppHandle, r: &Redux) -> Result<PathBuf> { Ok(root(app)?.join(&r.id).join(&r.file)) }
fn spot(c: &Config, r: &Redux) -> Result<PathBuf> {
    ensure!(!r.target.is_empty(), "оберіть, який файл гри замінює цей редукс");
    let mut p = c.game.clone().context("спершу вкажіть папку гри в налаштуваннях")?;
    p.extend(r.target.split('/'));
    Ok(p)
}
/// Де зараз лежить файл.
pub fn here(app: &AppHandle, c: &Config, r: &Redux) -> Result<PathBuf> {
    if r.place == Place::Library { return lib(app, r) }
    let t = spot(c, r)?;
    ensure!(r.place == Place::Game || !aside(&t).exists(), "цей файл гри зараз замінено редуксом. Спершу приберіть редукс із гри");
    Ok(t)
}
/// Якому редуксу належить архів.
pub fn owner(app: &AppHandle, c: &Config, archive: &Path) -> Option<String> {
    c.reduxes.iter().filter(|r| r.place != Place::Live).find(|r| here(app, c, r).is_ok_and(|p| archive.starts_with(p))).map(|r| r.id.clone())
}

fn names(p: &Path) -> Result<String> {
    let mut v: Vec<_> = Rpf::open(p)?.entries().iter().map(|e| e.path.to_lowercase()).collect();
    v.sort();
    Ok(Sha256::digest(v.join("\n")).iter().map(|b| format!("{b:02x}")).collect())
}
fn exe(c: &Config) -> String {
    let m = c.game.as_ref().and_then(|g| fs::metadata(g.join("GTA5.exe")).ok());
    m.map(|m| format!("{}-{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()))).unwrap_or_default()
}

fn room(dir: &Path, need: u64) -> Result<()> {
    let have = fs4::available_space(dir).unwrap_or(u64::MAX);
    let gb = |n: u64| format!("{:.1} ГБ", n as f64 / 1e9);
    ensure!(have > need + (300 << 20), "на диску замало місця: потрібно {}, вільно {}", gb(need + (300 << 20)), gb(have));
    Ok(())
}
fn copy(from: &Path, to: &Path, step: &dyn Fn(u8)) -> Result<()> {
    let part = beside(to, ".part");
    let go = || -> Result<()> {
        let mut a = fs::File::open(from).context("не вдалося відкрити файл")?;
        let len = a.metadata()?.len();
        room(to.parent().unwrap(), len)?;
        let mut b = fs::File::create(&part)?;
        let (mut buf, mut done, mut last) = (vec![0; 4 << 20], 0u64, 255u8);
        loop {
            let n = a.read(&mut buf)?;
            if n == 0 { break }
            b.write_all(&buf[..n])?;
            done += n as u64;
            let p = (done * 100 / len.max(1)) as u8;
            if p != last { step(p); last = p }
        }
        ensure!(done == len, "файл змінився під час копіювання");
        b.sync_all()?;
        drop(b);
        Ok(fs::rename(&part, to)?)
    };
    let r = go();
    if r.is_err() { let _ = fs::remove_file(&part); }
    r
}
/// Переносить архів разом із журналом змін. Можна викликати повторно після збою.
fn shift(from: &Path, to: &Path) -> Result<()> {
    if from.exists() && !to.exists() && fs::rename(from, to).is_err() {
        // Інший диск або файл зайнятий: у другому випадку видалення нижче теж не вдасться.
        fs::OpenOptions::new().write(true).open(from).context("файл зайнятий. Закрийте гру, її лаунчер та OpenIV")?;
        copy(from, to, &|_| {})?;
        if let Err(e) = fs::remove_file(from) { let _ = fs::remove_file(to); return Err(e).context("файл зайнятий. Закрийте гру, її лаунчер та OpenIV") }
    }
    let (a, b) = (Journal::new(from).dir().to_path_buf(), Journal::new(to).dir().to_path_buf());
    if a.is_dir() && !b.exists() && fs::rename(&a, &b).is_err() {
        fn tree(a: &Path, b: &Path) -> Result<()> {
            fs::create_dir_all(b)?;
            for e in fs::read_dir(a)? { let e = e?.path(); let t = b.join(e.file_name().unwrap()); if e.is_dir() { tree(&e, &t)? } else { fs::copy(&e, &t)?; } }
            Ok(())
        }
        let tmp = beside(&b, ".part");
        let _ = fs::remove_dir_all(&tmp);
        tree(&a, &tmp)?;
        fs::rename(&tmp, &b)?;
        fs::remove_dir_all(&a)?;
    }
    Ok(())
}
/// Завершує або скасовує заміну, яку перервало. Стан визначаємо за файлами, а не за записом у налаштуваннях.
pub fn repair(app: &AppHandle) -> Result<()> {
    let s = app.state::<App>();
    let _g = s.op.lock().unwrap();
    mend(app, &s)
}
fn mend(app: &AppHandle, s: &App) -> Result<()> {
    let c = s.config.lock().unwrap().clone();
    if let Ok(d) = fs::read_dir(root(app)?) {
        // Копіювання, яке не завершилося.
        for d in d.flatten().filter(|d| !c.reduxes.iter().any(|r| r.id == d.file_name().to_string_lossy())) { let _ = fs::remove_dir_all(d.path()); }
    }
    for r in c.reduxes.iter().filter(|r| r.place != Place::Live) {
        let (l, Ok(t)) = (lib(app, r)?, spot(&c, r)) else { continue };
        let (old, new) = (aside(&t), beside(&t, &format!(".hudplus-{}", r.id)));
        if !t.exists() && old.exists() { shift(&old, &t)? }
        if new.exists() && l.exists() { let _ = fs::remove_file(&new); }
        if new.exists() { shift(&new, &l)? }
        let place = if l.exists() { Place::Library } else if old.exists() && t.exists() {
            if Journal::new(&new).dir().is_dir() { shift(&new, &t)? }
            Place::Game
        } else { continue };
        if place != r.place { moved(app, s, &r.id, place)? }
    }
    Ok(())
}
/// Записує нове місце редуксу та переводить туди його проєкти.
fn moved(app: &AppHandle, s: &App, id: &str, place: Place) -> Result<()> {
    s.edit(|c| {
        let r = c.reduxes.iter().find(|r| r.id == id).context("редукс не знайдено")?.clone();
        let (l, t) = (lib(app, &r)?, spot(c, &r)?);
        let (from, to) = if place == Place::Game { (&l, &t) } else { (&t, &l) };
        for p in c.projects.iter_mut().filter(|p| p.redux.as_deref() == Some(id)) { if let Ok(x) = p.archive.strip_prefix(from) { p.archive = to.join(x) } }
        let e = exe(c);
        let r = c.reduxes.iter_mut().find(|r| r.id == id).unwrap();
        r.place = place;
        if place == Place::Game { r.exe = e; r.names = names(&t)? }
        Ok(())
    })
}

/// Накладає на файл гри увімкнені моди та проєкти. `on`: false — знімає всі, крім проєктів самого редуксу.
fn relayer(app: &AppHandle, c: &Config, file: &Path, on: bool) -> Result<()> {
    let mut c = c.clone();
    let home = mods::root(app)?;
    let mut all: Vec<(PathBuf, Vec<PathBuf>)> = vec![];
    for m in c.mods.iter().filter(|m| m.enabled && m.archive.starts_with(file)) { all.push((m.archive.clone(), hudplus_files(&home.join(&m.manifest.id)))) }
    for p in c.projects.iter().filter(|p| p.auto && p.redux.is_none() && p.archive.starts_with(file)) { all.push((p.archive.clone(), hudplus::project::files(&p.dir).unwrap_or_default())) }
    if !on {
        c.mods.iter_mut().filter(|m| m.archive.starts_with(file)).for_each(|m| m.enabled = false);
        c.projects.iter_mut().filter(|p| p.redux.is_none() && p.archive.starts_with(file)).for_each(|p| p.auto = false);
    }
    for a in all.iter().map(|(a, _)| a.clone()).collect::<BTreeSet<_>>() {
        // У редуксі такого вкладеного архіву може не бути: тоді мод просто не діє.
        if Rpf::open(&a).is_err() { continue }
        let files: Vec<PathBuf> = all.iter().filter(|(x, _)| x == &a).flat_map(|(_, f)| f.clone()).collect();
        mods::rebuild(app, &c, &a, &files, if on { "повторно накладено" } else { "знято перед заміною файлу" })?;
    }
    Ok(())
}
fn hudplus_files(d: &Path) -> Vec<PathBuf> { crate::pack::contents(d).unwrap_or_default() }

#[derive(Serialize)]
pub struct Row { id: String, name: String, file: String, target: String, place: Place, size: u64, changes: usize, options: Vec<String>, problem: &'static str }
fn outer(c: &Config) -> Vec<String> {
    let Some(g) = &c.game else { return vec![] };
    scan::files(g).iter().filter_map(|p| Some(p.strip_prefix(g).ok()?.to_string_lossy().replace('\\', "/"))).collect()
}
fn leaf(p: &str) -> &str { p.rsplit('/').next().unwrap_or(p) }
/// "" | covered: файл гри заступив інший редукс | replaced: гра повернула свій файл | outdated: гра оновилася | missing
fn problem(app: &AppHandle, c: &Config, r: &Redux) -> &'static str {
    match (r.place, here(app, c, r)) {
        (Place::Live, Err(_)) => "covered",
        (_, Err(_)) => "missing",
        (_, Ok(p)) if !p.is_file() => "missing",
        // Та сама версія гри: повернути попередній файл безпечно, навіть якщо редукс міняли в OpenIV.
        (Place::Game, Ok(p)) if exe(c) != r.exe => if names(&p).map_or(true, |n| n != r.names) { "replaced" } else { "outdated" },
        _ => "",
    }
}
#[tauri::command(async)]
pub fn reduxes(app: AppHandle, s: State<App>) -> Res<Vec<Row>> {
    load_keys(&app);
    let c = s.config.lock().unwrap().clone();
    let all = outer(&c);
    Ok(c.reduxes.iter().map(|r| {
        let p = here(&app, &c, r).ok();
        Row {
            id: r.id.clone(), name: r.name.clone(), file: r.file.clone(), target: r.target.clone(), place: r.place,
            size: p.as_ref().and_then(|p| fs::metadata(p).ok()).map_or(0, |m| m.len()),
            changes: p.and_then(|p| Journal::new(&p).records().ok()).map_or(0, |v| v.len()),
            options: all.iter().filter(|t| leaf(t).eq_ignore_ascii_case(&r.file)).cloned().collect(),
            problem: problem(&app, &c, r),
        }
    }).collect())
}

/// «update (1).rpf» → «update.rpf»: від назви залежить і розшифрування, і місце в грі.
fn tidy(p: &Path) -> String { format!("{}.rpf", crate::clean(p)) }
#[tauri::command(async)]
pub fn redux_add(app: AppHandle, s: State<App>, path: PathBuf, name: String) -> Res<String> {
    say((|| {
        ensure!(ext(&path) == "rpf" && path.is_file(), "потрібен файл .rpf");
        load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let id = format!("{:x}", SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_millis());
        let file = tidy(&path);
        let all = outer(&c);
        let inside = c.game.as_ref().and_then(|g| Some(fs::canonicalize(&path).ok()?.strip_prefix(fs::canonicalize(g).ok()?).ok()?.to_string_lossy().replace('\\', "/")));
        let name = if name.trim().is_empty() { file.clone() } else { name.trim().chars().take(60).collect() };
        if let Some(t) = inside {
            ensure!(!c.reduxes.iter().any(|r| r.place != Place::Library && r.target.eq_ignore_ascii_case(&t)), "цей файл гри вже є у списку");
            open(&path)?;
            s.edit(|c| { c.reduxes.push(Redux { id: id.clone(), name, file, target: t, place: Place::Live, names: String::new(), exe: String::new() }); Ok(()) })?;
            return Ok(id);
        }
        let same: Vec<&String> = all.iter().filter(|t| leaf(t).eq_ignore_ascii_case(&file)).collect();
        // dlc.rpf у грі багато: місце підказує папка, в якій він лежав.
        let parent = path.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().to_lowercase();
        let target = if let [t] = same[..] { t.clone() } else { same.iter().find(|t| t.to_lowercase().ends_with(&format!("/{parent}/{}", file.to_lowercase()))).map(|t| t.to_string()).unwrap_or_default() };
        let dir = root(&app)?.join(&id);
        fs::create_dir_all(&dir)?;
        let to = dir.join(&file);
        let done = (|| {
            copy(&path, &to, &|p| { let _ = app.emit("redux-progress", p); })?;
            Rpf::open(&to)?;
            s.edit(|c| { c.reduxes.push(Redux { id: id.clone(), name, file, target, place: Place::Library, names: String::new(), exe: String::new() }); Ok(()) })
        })();
        if done.is_err() { let _ = fs::remove_dir_all(&dir); }
        done.map(|_| id)
    })())
}
#[tauri::command(async)]
pub fn redux_target(s: State<App>, id: String, target: String) -> Res<()> {
    say(s.edit(|c| {
        let ok = outer(c);
        let r = c.reduxes.iter_mut().find(|r| r.id == id).context("редукс не знайдено")?;
        ensure!(r.place == Place::Library, "спершу приберіть редукс із гри");
        ensure!(ok.contains(&target) && leaf(&target).eq_ignore_ascii_case(&r.file), "такого файлу в грі немає");
        r.target = target;
        Ok(())
    }))
}
fn get(c: &Config, id: &str) -> Result<Redux> { c.reduxes.iter().find(|r| r.id == id).cloned().context("редукс не знайдено") }

/// Повертає папки доповнень, яких у редуксі бракує. Порожній список означає, що встановлено.
#[tauri::command(async)]
pub fn redux_install(app: AppHandle, s: State<App>, id: String, force: bool) -> Res<Vec<String>> {
    say((|| {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        load_keys(&app);
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let r = get(&c, &id)?;
        ensure!(r.place == Place::Library, "цей редукс уже стоїть у грі");
        let (l, t) = (lib(&app, &r)?, spot(&c, &r)?);
        ensure!(t.is_file(), "у грі немає файлу {}. Перевірте файли гри у Steam, Epic або Rockstar Launcher", r.target);
        let new = open(&l)?;
        if !force {
            let dlc = |x: &Rpf| -> BTreeSet<String> { x.entries().iter().filter_map(|e| Some(e.path.to_lowercase().strip_prefix("dlc_patch/")?.split('/').next()?.to_string())).collect() };
            let have = dlc(&new);
            let lack: Vec<String> = Rpf::open(&t).map(|x| dlc(&x)).unwrap_or_default().into_iter().filter(|d| !have.contains(d)).collect();
            if !lack.is_empty() { return Ok(lack) }
        }
        if let Some(x) = c.reduxes.iter().find(|x| x.place == Place::Game && x.target == r.target) { out(&app, &s, &x.id.clone())? }
        let c = s.config.lock().unwrap().clone();
        let (old, tmp) = (aside(&t), beside(&t, &format!(".hudplus-{id}")));
        ensure!(!old.exists(), "поруч уже лежить {}. Перемістіть його в інше місце", old.display());
        let done = (|| {
            relayer(&app, &c, &t, false)?;
            shift(&l, &tmp)?;
            shift(&t, &old)?;
            shift(&tmp, &t)?;
            moved(&app, &s, &id, Place::Game)
        })();
        if done.is_err() { mend(&app, &s)? }
        let c = s.config.lock().unwrap().clone();
        relayer(&app, &c, &t, true)?;
        done.map(|_| vec![])
    })())
}
fn out(app: &AppHandle, s: &App, id: &str) -> Result<()> {
    let c = s.config.lock().unwrap().clone();
    let r = get(&c, id)?;
    ensure!(r.place == Place::Game, "цього редуксу немає в грі");
    let (l, t) = (lib(app, &r)?, spot(&c, &r)?);
    let (old, tmp) = (aside(&t), beside(&t, &format!(".hudplus-{id}")));
    match problem(app, &c, &r) {
        "" => ensure!(old.exists(), "немає збереженого файлу гри"),
        "replaced" => bail!("гра вже повернула власний файл {}, тому старий бекап HUD+ не ставить. Приберіть редукс зі списку", r.target),
        _ => bail!("після встановлення редуксу гра оновилася. Старий файл може її зламати, тому HUD+ його не поверне. Перевірте файли гри у Steam, Epic або Rockstar Launcher, а тоді приберіть редукс зі списку"),
    }
    open(&t)?;
    let done = (|| {
        relayer(app, &c, &t, false)?;
        fs::create_dir_all(l.parent().unwrap())?;
        shift(&t, &tmp)?;
        shift(&old, &t)?;
        shift(&tmp, &l)?;
        moved(app, s, id, Place::Library)
    })();
    if done.is_err() { mend(app, s)? }
    let c = s.config.lock().unwrap().clone();
    relayer(app, &c, &t, true)?;
    done
}
/// Прибирає з гри всі редукси. Потрібно для «Повернути оригінальну гру».
pub fn out_all(app: &AppHandle, s: &App) -> Result<()> {
    let v: Vec<String> = s.config.lock().unwrap().reduxes.iter().filter(|r| r.place == Place::Game).map(|r| r.id.clone()).collect();
    for id in v { out(app, s, &id)? }
    Ok(())
}
#[tauri::command(async)]
pub fn redux_uninstall(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    say((|| { ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть"); load_keys(&app); let _g = s.op.lock().unwrap(); out(&app, &s, &id) })())
}
/// Видаляє копію HUD+ разом зі змінами в ній. Файл гри, відкритий без копіювання, лише зникає зі списку.
#[tauri::command(async)]
pub fn redux_remove(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let r = get(&c, &id)?;
        if r.place == Place::Game {
            ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
            let t = spot(&c, &r)?;
            if !problem(&app, &c, &r).is_empty() {
                // Гра вже іншої версії: файл у ній не чіпаємо, прибираємо лише застарілий бекап і журнали.
                let old = aside(&t);
                if old.exists() { fs::remove_file(&old)? }
                let _ = fs::remove_dir_all(Journal::new(&old).dir());
                let _ = fs::remove_dir_all(Journal::new(&t).dir());
            } else { out(&app, &s, &id)? }
        }
        s.edit(|c| { c.reduxes.retain(|r| r.id != id); if r.place != Place::Live { c.projects.iter_mut().filter(|p| p.redux.as_deref() == Some(&id)).for_each(|p| p.auto = false) } Ok(()) })?;
        if r.place != Place::Live { let _ = fs::remove_dir_all(root(&app)?.join(&id)); }
        Ok(())
    })())
}

#[derive(Serialize)]
pub struct Gun { name: String, archive: usize, files: Vec<String> }
#[derive(Serialize)]
pub struct Index { archives: Vec<String>, /** архів, шлях, розмір */ files: Vec<(usize, String, u64)>, weapons: Vec<Gun>, locked: usize }
fn place(app: &AppHandle, s: &App, id: &str) -> Result<PathBuf> { let c = s.config.lock().unwrap().clone(); here(app, &c, &get(&c, id)?) }
fn inner(file: &Path, archive: &str) -> PathBuf { let mut p = file.to_path_buf(); p.extend(archive.split('/').filter(|x| !x.is_empty())); p }

#[tauri::command(async)]
pub fn redux_index(app: AppHandle, s: State<App>, id: String) -> Res<Index> {
    say((|| {
        load_keys(&app);
        let _g = s.op.lock().unwrap();
        let file = place(&app, &s, &id)?;
        let top = open(&file)?;
        let mut x = Index { archives: vec![], files: vec![], weapons: vec![], locked: 0 };
        let add = |x: &mut Index, name: String, r: &Rpf| {
            let n = x.archives.len();
            let mut guns: BTreeSet<String> = BTreeSet::new();
            for e in r.entries().iter().filter(|e| !matches!(e.kind, Kind::Dir { .. })) {
                let l = e.path.to_lowercase();
                if l.ends_with(".rpf") { continue }
                if l.ends_with(".ytd") { let b = scan::base(&e.path); if b.starts_with("w_") && !b.contains("_mag") { guns.insert(b); } }
                let size = if let Kind::Bin { plain, .. } = e.kind { plain as u64 } else { e.size };
                x.files.push((n, e.path.clone(), size));
            }
            for g in guns { x.weapons.push(Gun { archive: n, files: r.entries().iter().filter(|e| scan::belongs(&e.path, &g)).map(|e| e.path.clone()).collect(), name: g }) }
            x.archives.push(name);
        };
        add(&mut x, String::new(), &top);
        for e in top.inner() {
            match Rpf::open(&file.join(&e.path)) { Ok(r) => add(&mut x, e.path.clone(), &r), Err(_) => x.locked += 1 }
        }
        Ok(x)
    })())
}

#[derive(Serialize)]
pub struct Tex { name: String, width: u32, height: u32, image: String }
#[tauri::command(async)]
pub fn redux_textures(app: AppHandle, s: State<App>, id: String, archive: String, entry: String) -> Res<Vec<Tex>> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let y = Ytd::parse(&r.read(r.find(&entry)?)?)?;
        y.textures.iter().map(|t| {
            // Для перегляду досить mip не більшого за 512.
            let m = (0..t.mips.max(1)).find(|m| (t.width.max(t.height) >> m) <= 512).unwrap_or(t.mips.max(1) - 1);
            Ok(Tex { name: t.name.clone(), width: t.width, height: t.height, image: data_url(y.image(t, m))? })
        }).collect()
    })())
}
/// Текст файлу або None, якщо це не текст.
#[tauri::command(async)]
pub fn redux_text(app: AppHandle, s: State<App>, id: String, archive: String, entry: String) -> Res<Option<String>> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let e = r.find(&entry)?;
        let Kind::Bin { plain, .. } = e.kind else { return Ok(None) };
        if plain > 2 << 20 { return Ok(None) }
        Ok(String::from_utf8(r.read(e)?).ok().filter(|t| !t.contains('\0')))
    })())
}
#[tauri::command(async)]
pub fn redux_export(app: AppHandle, s: State<App>, id: String, archive: String, entry: String, texture: Option<String>, to: PathBuf) -> Res<()> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let b = r.read(r.find(&entry)?)?;
        match texture {
            Some(n) => { let y = Ytd::parse(&b)?; y.image(y.textures.iter().find(|t| t.name == n).context("немає такої текстури")?, 0).save(&to)?; }
            None => fs::write(&to, b)?,
        }
        Ok(())
    })())
}
/// Замінює текстуру (PNG), цілий файл або текст. Усе з записом у журнал.
#[tauri::command(async)]
pub fn redux_replace(app: AppHandle, s: State<App>, id: String, archive: String, entry: String, texture: Option<String>, from: Option<PathBuf>, text: Option<String>) -> Res<()> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let d = get(&c, &id)?;
        ensure!(d.place == Place::Library || !game_running(), "цей файл стоїть у грі. Закрийте гру та OpenIV, а тоді повторіть");
        let file = here(&app, &c, &d)?;
        room(file.parent().unwrap(), 0)?;
        let path = inner(&file, &archive);
        let r = open(&path)?;
        let e = r.find(&entry)?;
        let bytes = from.as_ref().map(fs::read).transpose().context("не вдалося прочитати файл")?;
        let make = |old: &[u8]| -> Result<Vec<u8>> {
            if let Some(n) = &texture {
                let im = image::load_from_memory(bytes.as_ref().context("не вибрано файл")?).context("не вдалося прочитати PNG")?.to_rgba8();
                let mut y = Ytd::parse(old)?;
                y.set(n, &im)?;
                return y.pack();
            }
            if let Some(t) = &text {
                // Поле редагування знає лише \n, а файли гри здебільшого мають \r\n.
                let t = t.replace("\r\n", "\n");
                return Ok(if old.windows(2).any(|w| w == b"\r\n") { t.replace('\n', "\r\n") } else { t }.into_bytes());
            }
            let b = bytes.clone().context("не вибрано файл")?;
            if let Kind::Res { .. } = e.kind {
                ensure!(b.len() > 16 && b[..4] == old[..4] && b[4..8] == old[4..8], "це інший тип файлу або файл для GTA V Enhanced");
                if ext(Path::new(&entry)) == "ytd" { Ytd::parse(&b)?; }
            }
            Ok(b)
        };
        let label = format!("{}{}", leaf(&entry), texture.as_ref().map(|t| format!(": {t}")).unwrap_or_default());
        let base = layers::Bases::new(&r, &path);
        if ext(Path::new(&entry)) == "ytd" && base.tracked(&entry) {
            // Правка лягає під увімкнені моди та проєкти, щоб їх і далі можна було вимикати.
            let old = base.get(&r, &entry)?;
            let new = make(&old)?;
            base.set(&r, &entry, &new)?;
            let go = || -> Result<()> {
                let items = layers::compose(&r, &base, &BTreeSet::from([e.path.clone()]), &mods::stack(&app, &c, &path)?)?;
                ensure!(!items.is_empty(), "нічого не змінилося: файл такий самий або його перекриває ваш мод чи проєкт");
                let n = r.replace(&label, &items)?;
                base.keep(&entry, n, &old)?;
                for (n, x) in &items { base.wrote(n, x)? }
                Ok(())
            };
            return go().inspect_err(|_| { let _ = base.set(&r, &entry, &old); });
        }
        let old = r.read(e)?;
        let new = make(&old)?;
        ensure!(new != old, "цей файл уже такий самий");
        r.replace(&label, &[(e.path.clone(), new)])?;
        Ok(())
    })())
}
#[tauri::command(async)]
pub fn redux_changes(app: AppHandle, s: State<App>, id: String) -> Res<Vec<crate::Change>> {
    say((|| Ok(Journal::new(&place(&app, &s, &id)?).records()?.into_iter().map(|c| crate::Change { id: c.id, label: c.label }).collect()))())
}
#[tauri::command(async)]
pub fn redux_undo(app: AppHandle, s: State<App>, id: String, all: bool) -> Res<usize> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let r = get(&c, &id)?;
        ensure!(r.place == Place::Library || !game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        crate::undo(&s, &here(&app, &c, &r)?, all)
    })())
}
/// Зброя редуксу в 3D. Якщо моделі в ньому немає, беремо її з гри.
#[tauri::command(async)]
pub fn redux_scene(app: AppHandle, s: State<App>, id: String, archive: String, weapon: String) -> Res<Scene> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let has = |r: &Rpf| r.entries().iter().any(|e| { let n = e.path.rsplit('/').next().unwrap().to_lowercase(); n == format!("{weapon}.ydr") || n == format!("{weapon}_hi.ydr") });
        if has(&r) { return scene_of(&r, &weapon, &[]) }
        let game = s.config.lock().unwrap().game.clone().context("у редуксі немає моделі цієї зброї, а папку гри не вказано")?;
        let from = scan::run(&game)?.weapons.into_iter().filter(|w| w.name == weapon).find_map(|w| open(&w.archive).ok().filter(|r| has(r))).context("не знайшли моделі цієї зброї ні в редуксі, ні в грі")?;
        let tmp = app.path().app_cache_dir()?.join("redux-view");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        let mut own = vec![];
        for e in r.entries().iter().filter(|e| scan::belongs(&e.path, &weapon)) { let f = tmp.join(e.path.rsplit('/').next().unwrap()); fs::write(&f, r.read(e)?)?; own.push(f) }
        scene_of(&from, &weapon, &own)
    })())
}
/// Звичайний проєкт для зброї всередині редуксу.
#[tauri::command(async)]
pub fn redux_project(app: AppHandle, s: State<App>, id: String, archive: String, weapon: String, name: String) -> Res<crate::Project> {
    let a = say(place(&app, &s, &id).map(|f| inner(&f, &archive)))?;
    crate::create_project(app, s, name, weapon, a)
}
/// Чи зробив цю зміну мод.
pub fn by_mod(label: &str) -> bool { label.starts_with(MARK) }
