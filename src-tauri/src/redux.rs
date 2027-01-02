//! Редукс: цілий .rpf (наприклад, update.rpf). HUD+ працює з власною копією, завантажений файл не чіпає.
//! Під час встановлення копія стає на місце файлу гри, а попередній файл чекає поруч.
use crate::{data_url, ext, load_keys, mods::{self, MARK}, open, say, scan, scene_of, App, Config, Res, Scene};
use anyhow::{bail, ensure, Context, Result};
use hudplus::{game_running, journal::Journal, layers, rpf::{Kind, Rpf}, ytd::Ytd};
use base64::Engine;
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
    /// Записи, які додали одним разом: їх можна поставити й прибрати однією кнопкою.
    #[serde(default)]
    pub batch: String,
    #[serde(default)]
    pub set: String,
}

fn root(app: &AppHandle) -> Result<PathBuf> { Ok(app.path().app_local_data_dir()?.join("reduxes")) }
fn beside(p: &Path, x: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(x);
    p.with_file_name(n)
}
/// Попередній файл гри на час, поки стоїть редукс.
pub fn aside(t: &Path) -> PathBuf { beside(t, ".hudplus-original") }
/// Якщо файл гри замінено редуксом, показує на збережений файл самої гри.
pub fn unmasked(archive: &Path) -> PathBuf {
    let Some(f) = archive.ancestors().find(|p| p.is_file()) else { return archive.into() };
    let a = aside(f);
    if !a.is_file() { return archive.into() }
    match archive.strip_prefix(f) { Ok(x) if !x.as_os_str().is_empty() => a.join(x), _ => a }
}
fn lib(app: &AppHandle, r: &Redux) -> Result<PathBuf> { Ok(root(app)?.join(&r.id).join(&r.file)) }
pub fn spot(c: &Config, r: &Redux) -> Result<PathBuf> {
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

pub fn room(dir: &Path, need: u64) -> Result<()> {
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
    *s.guns.lock().unwrap() = None;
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
    let mut all: Vec<(PathBuf, Vec<layers::File>)> = vec![];
    for m in c.mods.iter().filter(|m| m.enabled) { all.extend(mods::spread(app, &c, m).unwrap_or_default().into_iter().filter(|(a, _)| a.starts_with(file))) }
    for p in c.projects.iter().filter(|p| p.auto && p.redux.is_none() && p.archive.starts_with(file)) { all.push((p.archive.clone(), hudplus::project::files(&p.dir).unwrap_or_default().into_iter().map(Into::into).collect())) }
    if !on {
        // Розділ, який міняє ще й інші файли, тут вимкнено лише на час перестановки цього.
        let hit: BTreeSet<String> = c.mods.iter().filter(|m| mods::reach(&c, m).iter().any(|a| a.starts_with(file))).map(|m| m.manifest.id.clone()).collect();
        c.mods.iter_mut().filter(|m| hit.contains(&m.manifest.id)).for_each(|m| m.enabled = false);
        c.projects.iter_mut().filter(|p| p.redux.is_none() && p.archive.starts_with(file)).for_each(|p| p.auto = false);
    }
    for a in all.iter().map(|(a, _)| a.clone()).collect::<BTreeSet<_>>() {
        // У редуксі такого вкладеного архіву може не бути: тоді мод просто не діє.
        if Rpf::open(&a).is_err() { continue }
        let files: Vec<layers::File> = all.iter().filter(|(x, _)| x == &a).flat_map(|(_, f)| f.clone()).collect();
        mods::rebuild(app, &c, &a, &files, if on { "повторно накладено" } else { "знято перед заміною файлу" })?;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Row { id: String, name: String, file: String, target: String, place: Place, size: u64, changes: usize, options: Vec<String>, problem: &'static str, /** Ключ набору: усе, що додали разом. */ batch: String, set: String, /** Скільки скінів і наборів файлів звідси ввімкнено в грі. */ on: usize }
pub fn outer(c: &Config) -> Vec<String> {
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
    let mut c = s.config.lock().unwrap().clone();
    let all = outer(&c);
    // Записи, яким колись вибрали чуже місце, виправляємо.
    let known: Vec<Option<String>> = c.reduxes.iter().map(|r| if r.place == Place::Library && r.file == "dlc.rpf" { here(&app, &c, r).ok().and_then(|p| exact(&all, &Rpf::open(&p).ok()?)) } else { None }).collect();
    if c.reduxes.iter().zip(&known).any(|(r, k)| k.as_ref().is_some_and(|k| *k != r.target)) {
        for (r, k) in c.reduxes.iter_mut().zip(&known) { if let Some(k) = k { r.target = k.clone() } }
        let fixed = c.reduxes.clone();
        say(s.edit(|c| { for r in &mut c.reduxes { if let Some(f) = fixed.iter().find(|f| f.id == r.id && r.place == Place::Library) { r.target = f.target.clone() } } Ok(()) }))?;
    }
    Ok(c.reduxes.iter().zip(known).map(|(r, known)| {
        let p = here(&app, &c, r).ok();
        Row {
            id: r.id.clone(), name: nice(&r.name, &r.file), file: r.file.clone(), target: r.target.clone(), place: r.place,
            size: p.as_ref().and_then(|p| fs::metadata(p).ok()).map_or(0, |m| m.len()),
            changes: p.and_then(|p| Journal::new(&p).records().ok()).map_or(0, |v| v.len()),
            options: known.map_or_else(|| all.iter().filter(|t| leaf(t).eq_ignore_ascii_case(&r.file)).cloned().collect(), |k| vec![k]),
            problem: problem(&app, &c, r),
            batch: if r.batch.is_empty() { r.id.clone() } else { r.batch.clone() },
            on: c.mods.iter().filter(|m| m.enabled && (m.manifest.id == format!("files-{}", r.id) || m.manifest.id.starts_with("skin-") && m.manifest.description.starts_with(&format!("Скін із «{}»", r.name)))).count(),
            set: if r.set.is_empty() { r.name.clone() } else { r.set.clone() },
        }
    }).collect())
}

/// «update (1).rpf» → «update.rpf»: від назви залежить і розшифрування, і місце в грі.
fn tidy(p: &Path) -> String { format!("{}.rpf", crate::clean(p)) }
#[derive(Serialize, Default)]
pub struct Added { ids: Vec<String>, /** Програми, скрипти та вкладені архіви, які HUD+ не бере. */ skipped: Vec<String> }
#[allow(deprecated)]
fn new_id() -> Result<String> {
    // Кілька файлів з одного ZIP не мають отримати однаковий id.
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_millis() as u64;
    let old = LAST.fetch_update(std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst, |l| Some(now.max(l + 1))).unwrap();
    Ok(format!("{:x}", now.max(old + 1)))
}
/// «Neon City: Neon City.zip/update.rpf» → «Neon City: update.rpf». Назва архіву, в якому все принесли, нічого не додає.
pub fn nice(name: &str, file: &str) -> String {
    let Some((title, rest)) = name.split_once(": ") else { return name.into() };
    let pack = |x: &str| ["zip", "rar", "7z", "oiv"].contains(&ext(Path::new(x)).as_str());
    let v: Vec<&str> = rest.split('/').filter(|x| !pack(x)).collect();
    let v = v.join("/");
    format!("{title}: {}", if v.is_empty() || v.eq_ignore_ascii_case(title) { file } else { &v })
}
fn short(s: &str) -> String { s.trim().chars().take(110).collect() }
/// «Patchday 8», «patchday8ng_guns» → 8
fn patchday(s: &str) -> Option<u32> {
    let l = s.to_lowercase();
    l.split("patchday").nth(1)?.trim_start_matches([' ', '_', '-']).chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}
/// Назва доповнення з setup2.xml усередині dlc.rpf: «dlc_PATCHDAY18NG» → «patchday18ng».
fn dlc_name(r: &Rpf) -> Option<String> {
    let t = String::from_utf8(r.read(r.find("setup2.xml").ok()?).ok()?).ok()?.to_lowercase();
    let n = t.split("<devicename>").nth(1)?.split('<').next()?.trim().trim_start_matches("dlc_").to_string();
    (!n.is_empty()).then_some(n)
}
/// Папка доповнення, для якого зроблено dlc.rpf. Це надійніше за назву папки, в якій його завантажили.
fn exact(all: &[String], r: &Rpf) -> Option<String> {
    let n = dlc_name(r)?;
    all.iter().find(|t| t.to_lowercase().ends_with(&format!("/{n}/dlc.rpf"))).cloned()
}
/// Куди в грі стає файл. dlc.rpf у грі багато: місце підказують папки, в яких він лежав.
fn guess(all: &[String], file: &str, path: &str) -> String {
    let same: Vec<&String> = all.iter().filter(|t| leaf(t).eq_ignore_ascii_case(file)).collect();
    if let [t] = same[..] { return t.clone() }
    for d in path.rsplit('/').skip(1) {
        let d = d.to_lowercase();
        if let Some(t) = same.iter().find(|t| t.to_lowercase().ends_with(&format!("/{d}/{}", file.to_lowercase()))) { return t.to_string() }
        if let Some(n) = patchday(&d) { if let Some(t) = same.iter().find(|t| t.to_lowercase().contains(&format!("/patchday{n}ng/"))) { return t.to_string() } }
    }
    String::new()
}
fn push(s: &App, id: &str, name: String, file: String, target: String, place: Place) -> Result<()> {
    s.edit(|c| { c.reduxes.push(Redux { id: id.into(), name: short(&name), file, target, place, names: String::new(), exe: String::new(), batch: String::new(), set: String::new() }); Ok(()) })
}

/// Додає файли, папки та архіви. Кожен .rpf стає окремим записом, а розсипані файли збираються в один.
#[tauri::command(async)]
pub fn redux_add(app: AppHandle, s: State<App>, paths: Vec<PathBuf>, name: String) -> Res<Added> {
    say((|| {
        load_keys(&app);
        let base = root(&app)?;
        let mut made: Vec<String> = vec![];
        let stage = base.join(format!("tmp-{}", new_id()?));
        let r = add(&app, &s, &paths, name.trim(), &base, &stage, &mut made);
        let _ = fs::remove_dir_all(&stage);
        if r.is_err() {
            // Або все, або нічого.
            let _ = s.edit(|c| { c.reduxes.retain(|r| !made.contains(&r.id)); Ok(()) });
            for id in &made { let _ = fs::remove_dir_all(base.join(id)); }
        }
        let skipped = r?;
        let set = if !name.trim().is_empty() { name.trim().to_string() } else if let [p] = &paths[..] { if p.is_dir() { p.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { crate::stem(p) } } else { "Набір файлів".into() };
        s.edit(|c| { for r in c.reduxes.iter_mut().filter(|r| made.contains(&r.id)) { r.batch = made[0].clone(); r.set = if made.len() > 1 { short(&set) } else { String::new() }; } Ok(()) })?;
        Ok(Added { ids: made, skipped })
    })())
}
fn add(app: &AppHandle, s: &App, paths: &[PathBuf], name: &str, base: &Path, stage: &Path, made: &mut Vec<String>) -> Result<Vec<String>> {
    let c = s.config.lock().unwrap().clone();
    let all = outer(&c);
    let step = |p: u8| { let _ = app.emit("redux-progress", p); };
    let mut x = crate::intake::Intake::new(stage.into(), &step)?;
    let one = paths.len() == 1;
    for p in paths {
        let l = p.file_name().unwrap_or_default().to_string_lossy();
        // Папка, в якій лежав файл, підказує місце в грі: patchday8ng/dlc.rpf.
        let up = p.parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy();
        x.take(p, &if p.is_dir() || up.is_empty() { l.into_owned() } else { format!("{up}/{l}") }, false, 0, one)?;
    }
    let note = |v: &[String]| if v.is_empty() { String::new() } else { format!(" Пропущено: {}", v.iter().take(4).cloned().collect::<Vec<_>>().join("; ")) };
    ensure!(x.has_game_files(), "не знайдено файлів гри (.rpf, .ytd, .ydr).{}", note(&x.skipped));
    ensure!(x.rpfs.len() <= 60, "тут {} архівів .rpf. Виберіть папку самого пака, а не всієї гри", x.rpfs.len());
    let (rpfs, mut loose, mut skipped) = (x.rpfs, x.loose, x.skipped);
    // Без .rpf і зброї поруч картинки та тексти не потрібні: вони лише описують пак.
    if !loose.iter().any(|i| ["ytd", "ydr", "ydd", "yft"].contains(&ext(Path::new(&i.name)).as_str())) && !rpfs.is_empty() { loose.retain(|i| crate::pack::visual("", &i.name)) }
    let title = if !name.is_empty() { name.to_string() } else if one {
        let n = crate::stem(&paths[0]);
        let dir = paths[0].parent().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
        // Самі назви dlc та weapons нічого не кажуть.
        if paths[0].is_dir() { paths[0].file_name().unwrap_or_default().to_string_lossy().into_owned() } else if ["dlc", "weapons"].contains(&n.to_lowercase().as_str()) && !dir.is_empty() { if n.eq_ignore_ascii_case("dlc") { dir } else { format!("{dir}: {n}") } } else { n }
    } else { String::new() };
    let many = rpfs.len() + !loose.is_empty() as usize > 1;
    let label = |t: &str| match (many, title.is_empty()) { (false, false) => title.clone(), (_, true) => t.to_string(), _ => format!("{title}: {t}") };
    let game = c.game.as_ref().and_then(|g| fs::canonicalize(g).ok());
    for i in &rpfs {
        let file = tidy(Path::new(leaf(&i.name)));
        let t = { let mut v: Vec<&str> = i.name.rsplit('/').take(2).collect(); v.reverse(); if v.len() == 2 && v[1].eq_ignore_ascii_case("dlc.rpf") { v.pop(); } label(&v.join("/")) };
        let inside = if i.own { None } else { game.as_ref().and_then(|g| Some(fs::canonicalize(&i.at).ok()?.strip_prefix(g).ok()?.to_string_lossy().replace('\\', "/"))) };
        let id = new_id()?;
        let go = || -> Result<()> {
            if let Some(t2) = inside {
                ensure!(!s.config.lock().unwrap().reduxes.iter().any(|r| r.place != Place::Library && r.target.eq_ignore_ascii_case(&t2)), "цей файл гри вже є у списку");
                open(&i.at)?;
                return push(s, &id, t.clone(), file.clone(), t2, Place::Live);
            }
            let to = base.join(&id).join(&file);
            fs::create_dir_all(to.parent().unwrap())?;
            if !(i.own && fs::rename(&i.at, &to).is_ok()) { copy(&i.at, &to, &step)? }
            let r = Rpf::open(&to)?;
            let at = if file == "dlc.rpf" { exact(&all, &r) } else { None };
            push(s, &id, t.clone(), file.clone(), at.unwrap_or_else(|| guess(&all, &file, &i.name)), Place::Library)
        };
        made.push(id.clone());
        if let Err(e) = go() {
            made.pop();
            let _ = fs::remove_dir_all(base.join(&id));
            if !many { return Err(e) }
            skipped.push(format!("{}: {e}", leaf(&i.name)));
            continue;
        }
        // Вкладені архіви, які стиснуто або зашифровано окремо: на місці їх не прочитати, тому дістаємо поруч.
        let Ok(top) = Rpf::open(&base.join(&id).join(&file)) else { continue };
        for e in top.entries().iter().filter(|e| e.path.to_lowercase().ends_with(".rpf") && matches!(e.kind, Kind::Bin { plain, .. } if plain < 1 << 31)) {
            if Rpf::open(&top.file.join(&e.path)).is_ok() { continue }
            let Ok(b) = top.read(e) else { continue };
            if !b.starts_with(b"7FPR") { continue }
            let id = new_id()?;
            let to = base.join(&id).join(tidy(Path::new(e.name())));
            fs::create_dir_all(to.parent().unwrap())?;
            made.push(id.clone());
            fs::write(&to, b)?;
            if Rpf::open(&to).is_err() { made.pop(); let _ = fs::remove_dir_all(base.join(&id)); continue }
            push(s, &id, format!("{t}: {}", e.name()), leaf(&to.to_string_lossy().replace('\\', "/")).to_string(), String::new(), Place::Library)?;
        }
    }
    ensure!(!made.is_empty() || !loose.is_empty(), "жоден файл не вдалося прочитати.{}", note(&skipped));
    if loose.is_empty() { return Ok(skipped) }
    // Спільну верхню папку ховаємо, решта папок розрізняє варіанти скінів.
    while let Some(d) = loose[0].name.split_once('/').map(|(a, _)| format!("{a}/")) {
        if !loose.iter().all(|i| i.name.starts_with(&d)) { break }
        loose.iter_mut().for_each(|i| i.name = i.name[d.len()..].to_string());
    }
    room(base, loose.iter().filter_map(|i| fs::metadata(&i.at).ok()).map(|m| m.len()).sum())?;
    // Назви в одному архіві вміщують до 64 КБ.
    let (mut groups, mut left) = (vec![vec![]], 60_000usize);
    for i in loose {
        if left < i.name.len() + 1 { groups.push(vec![]); left = 60_000 }
        left = left.saturating_sub(i.name.len() + 1);
        groups.last_mut().unwrap().push((i.name, i.at));
    }
    let n = groups.len();
    for (k, g) in groups.into_iter().enumerate() {
        let id = new_id()?;
        let to = base.join(&id).join("skins.rpf");
        fs::create_dir_all(to.parent().unwrap())?;
        made.push(id.clone());
        hudplus::rpf::build(&g, &to)?;
        push(s, &id, format!("{}{}", label("окремі файли"), if n > 1 { format!(", частина {}", k + 1) } else { String::new() }), "skins.rpf".into(), String::new(), Place::Library)?;
    }
    Ok(skipped)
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
pub fn get(c: &Config, id: &str) -> Result<Redux> { c.reduxes.iter().find(|r| r.id == id).cloned().context("редукс не знайдено") }

/// Доповнення, які є у файлі гри `t`, але яких немає в редуксі.
pub fn lacks(new: &Rpf, t: &Path) -> Vec<String> {
    let dlc = |x: &Rpf| -> BTreeSet<String> { x.entries().iter().filter_map(|e| Some(e.path.to_lowercase().strip_prefix("dlc_patch/")?.split('/').next()?.to_string())).collect() };
    let have = dlc(new);
    Rpf::open(t).map(|x| dlc(&x)).unwrap_or_default().into_iter().filter(|d| !have.contains(d)).collect()
}
/// Чи підходить файл до свого місця в грі. Повертає доповнення, яких у ньому бракує.
fn check(app: &AppHandle, c: &Config, r: &Redux) -> Result<Vec<String>> {
    let (l, t) = (lib(app, r)?, spot(c, r)?);
    ensure!(t.is_file(), "у грі немає файлу {}. Перевірте файли гри у Steam, Epic або Rockstar Launcher", r.target);
    let new = open(&l)?;
    if r.file == "dlc.rpf" {
        let was = Rpf::open(&t).ok().and_then(|t| dlc_name(&t));
        if let (Some(a), Some(b)) = (dlc_name(&new), was) { ensure!(a == b, "цей файл зроблено для {a}, а вибрано місце {b}. Така заміна зламала б гру") }
    }
    Ok(lacks(&new, &t))
}
#[derive(Serialize)]
pub struct Put { lack: Vec<String>, /** Гра запущена: зробиться після виходу. */ queued: bool }
/// Ставить або прибирає весь файл: одразу чи після виходу з гри.
#[tauri::command(async)]
pub fn redux_switch(app: AppHandle, s: State<App>, id: String, on: bool, force: bool) -> Res<Put> {
    if !game_running() {
        let lack = if on { redux_install(app, s, id, force)? } else { redux_uninstall(app, s, id)?; vec![] };
        return Ok(Put { lack, queued: false });
    }
    say((|| {
        load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let r = get(&c, &id)?;
        ensure!(r.place == if on { Place::Library } else { Place::Game }, "цей файл уже {}", if on { "стоїть у грі" } else { "прибрано з гри" });
        // Перевіряємо зараз, поки людина тут і може відповісти.
        if on { let lack = check(&app, &c, &r)?; if !force && !lack.is_empty() { return Ok(Put { lack, queued: false }) } }
        crate::queue::add(&app, &s, vec![crate::queue::Job { kind: "redux".into(), id, action: if on { "on" } else { "off" }.into(), name: nice(&r.name, &r.file), plan: None }])?;
        Ok(Put { lack: vec![], queued: true })
    })())
}
/// Виконує дію з черги. Якщо файл уже в потрібному стані, робити нічого.
pub fn queued(app: &AppHandle, s: &App, id: &str, on: bool) -> Res<()> {
    let at = say(get(&s.config.lock().unwrap(), id))?.place;
    match (on, at) { (true, Place::Library) => redux_install(app.clone(), app.state(), id.into(), true).map(|_| ()), (false, Place::Game) => redux_uninstall(app.clone(), app.state(), id.into()), _ => Ok(()) }
}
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
        let lack = check(&app, &c, &r)?;
        if !force && !lack.is_empty() { return Ok(lack) }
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
        s.edit(|c| { c.reduxes.retain(|r| r.id != id); c.queue.retain(|q| !(q.kind == "redux" && q.id == id) && !q.plan.as_ref().is_some_and(|p| p.picks.iter().any(|p| p.id == id))); if r.place != Place::Live { c.projects.iter_mut().filter(|p| p.redux.as_deref() == Some(&id)).for_each(|p| p.auto = false) } Ok(()) })?;
        if r.place != Place::Live { let _ = fs::remove_dir_all(root(&app)?.join(&id)); }
        Ok(())
    })())
}

fn folder(p: &str) -> &str { p.rsplit_once('/').map_or("", |x| x.0) }
#[derive(Serialize)]
pub struct Gun { pub name: String, pub archive: usize, /** Папка всередині архіву: у паках так розділяють варіанти. */ pub dir: String, files: Vec<String>, model: bool }
#[derive(Serialize)]
pub struct Index { pub archives: Vec<String>, /** архів, шлях, розмір */ pub files: Vec<(usize, String, u64)>, pub weapons: Vec<Gun>, locked: Vec<Locked> }
/// Вкладений архів, який не вдалося прочитати, і чому.
#[derive(Serialize)]
pub struct Locked { path: String, why: String }
pub fn place(app: &AppHandle, s: &App, id: &str) -> Result<PathBuf> { let c = s.config.lock().unwrap().clone(); here(app, &c, &get(&c, id)?) }
pub fn inner(file: &Path, archive: &str) -> PathBuf { let mut p = file.to_path_buf(); p.extend(archive.split('/').filter(|x| !x.is_empty())); p }

#[tauri::command(async)]
pub fn redux_index(app: AppHandle, s: State<App>, id: String) -> Res<Index> {
    say((|| {
        load_keys(&app);
        let _g = s.op.lock().unwrap();
        let file = place(&app, &s, &id)?;
        let top = open(&file)?;
        let mut x = Index { archives: vec![], files: vec![], weapons: vec![], locked: vec![] };
        let add = |x: &mut Index, name: String, r: &Rpf| {
            let n = x.archives.len();
            let mut guns: BTreeSet<(String, String)> = BTreeSet::new();
            for e in r.entries().iter().filter(|e| !matches!(e.kind, Kind::Dir { .. })) {
                let l = e.path.to_lowercase();
                if l.ends_with(".rpf") { continue }
                if let Some(b) = scan::gun(&e.path) { guns.insert((b, folder(&e.path).into())); }
                let size = if let Kind::Bin { plain, .. } = e.kind { plain as u64 } else { e.size };
                x.files.push((n, e.path.clone(), size));
            }
            for (g, d) in guns {
                let files: Vec<String> = r.entries().iter().filter(|e| folder(&e.path) == d && scan::part(&e.path, &g)).map(|e| e.path.clone()).collect();
                x.weapons.push(Gun { archive: n, model: files.iter().any(|f| f.to_lowercase().ends_with(".ydr")), files, name: g, dir: d })
            }
            x.archives.push(name);
        };
        add(&mut x, String::new(), &top);
        // Архіви всередині архівів, скільки б рівнів не було.
        let mut todo = vec![(String::new(), top)];
        while let Some((at, r)) = todo.pop() {
            for e in r.entries().iter().filter(|e| e.path.to_lowercase().ends_with(".rpf") && matches!(e.kind, Kind::Bin { .. })) {
                let path = if at.is_empty() { e.path.clone() } else { format!("{at}/{}", e.path) };
                match Rpf::open(&inner(&file, &path)) {
                    Ok(i) => { add(&mut x, path.clone(), &i); if path.to_lowercase().matches(".rpf").count() < 5 { todo.push((path, i)) } }
                    Err(e) => x.locked.push(Locked { path, why: format!("{e:#}") }),
                }
            }
        }
        Ok(x)
    })())
}

#[derive(Serialize)]
pub struct Tex { pub name: String, pub width: u32, pub height: u32, pub image: String }
#[tauri::command(async)]
pub fn redux_textures(app: AppHandle, s: State<App>, id: String, archive: String, entry: String) -> Res<Vec<Tex>> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let b = r.read(r.find(&entry)?)?;
        let y = match ext(Path::new(&entry)).as_str() {
            x @ ("png" | "jpg" | "jpeg") => {
                let (name, (width, height)) = (leaf(&entry).to_string(), image::load_from_memory(&b).map(|i| (i.width(), i.height())).unwrap_or_default());
                return Ok(vec![Tex { name, width, height, image: format!("data:image/{};base64,{}", if x == "png" { "png" } else { "jpeg" }, base64::engine::general_purpose::STANDARD.encode(b)) }]);
            }
            _ => Ytd::parse(&b)?,
        };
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
                if ["ytd", "ydr"].contains(&ext(Path::new(&entry)).as_str()) { Ytd::parse(&b)?; }
            }
            Ok(b)
        };
        let label = format!("{}{}", leaf(&entry), texture.as_ref().map(|t| format!(": {t}")).unwrap_or_default());
        let base = layers::Bases::new(&r, &path);
        if base.tracked(&entry) {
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
        crate::undo(&app, &s, &here(&app, &c, &r)?, all)
    })())
}
/// Дістає файли скіна в порожню папку.
/// Той самий скін із того самого пака завжди має однаковий id.
pub fn skin_id(id: &str, archive: &str, dir: &str, weapon: &str) -> String {
    format!("skin-{}", Sha256::digest(format!("{id}|{archive}|{dir}|{weapon}")).iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}
fn skin(app: &AppHandle, r: &Rpf, dir: &str, weapon: &str) -> Result<Vec<PathBuf>> {
    let tmp = app.path().app_cache_dir()?.join("redux-skin");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let mut v = vec![];
    for e in r.entries().iter().filter(|e| folder(&e.path) == dir && scan::part(&e.path, weapon)) { let f = tmp.join(e.name()); fs::write(&f, r.read(e)?)?; v.push(f) }
    ensure!(!v.is_empty(), "не знайдено файлів цієї зброї");
    Ok(v)
}
/// Скін у 3D. Чого немає в паку (моделі, магазина, окремих текстур), те беремо з гри.
#[tauri::command(async)]
pub fn redux_scene(app: AppHandle, s: State<App>, id: String, archive: String, dir: String, weapon: String, extra: Vec<(String, String)>) -> Res<Scene> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let r = open(&inner(&place(&app, &s, &id)?, &archive))?;
        let own = skin(&app, &r, &dir, &weapon)?;
        let has = |r: &Rpf| r.entries().iter().any(|e| [".ydr", "_hi.ydr"].iter().any(|x| e.name().eq_ignore_ascii_case(&format!("{weapon}{x}"))));
        // Чого немає в паку, те гра візьме зі своїх файлів. Робимо так само.
        let mut guns = s.guns.lock().unwrap();
        if guns.is_none() { *guns = s.config.lock().unwrap().game.clone().and_then(|g| Some(scan::run(&g).ok()?.weapons)); }
        let from = guns.iter().flatten().filter(|w| w.name == weapon).find_map(|w| open(&w.archive).ok().filter(|r| has(r)));
        match &from {
            Some(g) => scene_of(&[(&r, &dir), (g, "")], &weapon, &own, &extra),
            None => { ensure!(has(&r), "моделі цієї зброї немає ні в паку, ні в грі. Текстури нижче можна переглянути й так"); scene_of(&[(&r, &dir)], &weapon, &own, &extra) }
        }
    })())
}
/// Збирає зі скіна звичайний мод, який далі встановлюється так само, як із каталогу.
#[tauri::command(async)]
pub fn redux_mod(app: AppHandle, s: State<App>, id: String, archive: String, dir: String, weapon: String, title: String, cover: Option<String>) -> Res<PathBuf> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let d = get(&c, &id)?;
        let r = open(&inner(&here(&app, &c, &d)?, &archive))?;
        let files = skin(&app, &r, &dir, &weapon)?;
        let key = skin_id(&id, &archive, &dir, &weapon);
        let m = crate::pack::Manifest { id: key.clone(), name: title.chars().take(80).collect(), pack: d.name.trim().chars().take(60).collect::<String>().trim().into(), author: "не вказано".into(), version: "1.0.0".into(), category: "gunpack".into(), description: format!("Скін із «{}»{}.", d.name, if dir.is_empty() { String::new() } else { format!(", папка {dir}") }), weapon, ..Default::default() };
        let cover = cover.as_deref().and_then(|c| c.strip_prefix("data:image/jpeg;base64,")).map(|c| base64::engine::general_purpose::STANDARD.decode(c)).transpose()?;
        let to = app.path().app_cache_dir()?.join(format!("{key}.hudmod"));
        crate::pack::write(m, &files, cover, &to)?;
        Ok(to)
    })())
}
/// Звичайний проєкт для зброї всередині редуксу.
#[tauri::command(async)]
pub fn redux_project(app: AppHandle, s: State<App>, id: String, archive: String, weapon: String, name: String) -> Res<crate::Project> {
    let a = say(place(&app, &s, &id).map(|f| inner(&f, &archive)))?;
    crate::create_project(app, s, name, weapon, a, None)
}
/// Чи зробив цю зміну мод.
pub fn by_mod(label: &str) -> bool { label.starts_with(MARK) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for (a, f, b) in [("Neon City: Neon City.zip/update.rpf", "update.rpf", "Neon City: update.rpf"), ("Neon: Neon.rar", "dlc.rpf", "Neon: dlc.rpf"), ("Two: A/update.rpf", "update.rpf", "Two: A/update.rpf"), ("Neon: patchday8ng", "dlc.rpf", "Neon: patchday8ng"), ("Neon: окремі файли", "skins.rpf", "Neon: окремі файли"), ("Просто", "dlc.rpf", "Просто")] { assert_eq!(nice(a, f), b) }
    }
    #[test]
    fn places() {
        let all: Vec<String> = ["update/update.rpf", "update/x64/dlcpacks/patchday8ng/dlc.rpf", "update/x64/dlcpacks/patchday12ng/dlc.rpf", "update/x64/dlcpacks/mpapartment/dlc.rpf"].map(String::from).into();
        for (p, want) in [("x/update.rpf", 0), ("patchday8ng/dlc.rpf", 1), ("patchday12/dlc.rpf", 2), ("Patchday 8 guns.zip/dlc.rpf", 1), ("MpApartment/dlc.rpf", 3), ("pack.rar/patchday12ng/files/dlc.rpf", 2)] { assert_eq!(guess(&all, leaf(p), p), all[want], "{p}") }
        assert_eq!(guess(&all, "dlc.rpf", "Downloads/dlc.rpf"), "");
        // Без самого patchday18ng у грі сусідній patchday8ng не підставляємо.
        assert_eq!(guess(&all, "dlc.rpf", "pack/patchday18ng/dlc.rpf"), "");
    }
}
