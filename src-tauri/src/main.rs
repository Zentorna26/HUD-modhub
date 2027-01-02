#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod batch;
mod glow;
mod intake;
mod mods;
mod net;
mod pack;
mod queue;
mod redux;
mod scan;
mod section;
mod standard;
mod update;

use anyhow::{ensure, Context, Result};
use base64::Engine;
use hudplus::{game_running, journal::Journal, keys, layers, project, rpf::Rpf, ydr::Model, ytd::Ytd};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize, Deserialize, Clone)]
struct Project {
    id: String,
    name: String,
    weapon: String,
    archive: PathBuf,
    dir: PathBuf,
    /// Чи ввімкнено скін у грі. Поки ввімкнено, нові файли проєкту вставляються самі.
    auto: bool,
    /// Коли скін увімкнули або змінили: новіший лежить поверх.
    #[serde(default)]
    top: u64,
    /// Забирати файли з «Завантажень».
    downloads: bool,
    /// Сила світіння, яку автор змінив у HUD+.
    #[serde(default)]
    glow: glow::Glow,
    /// Скін для зброї всередині редуксу: переїжджає разом із ним.
    #[serde(default)]
    redux: Option<String>,
}
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Config {
    game: Option<PathBuf>,
    projects: Vec<Project>,
    /// Порядок важливий: пізніші моди лежать поверх попередніх.
    mods: Vec<mods::Installed>,
    author: Option<String>,
    /// До 0.9.0 призупинений проєкт міг лишатися в грі. Один раз звіряємо це з файлами.
    switches: bool,
    reduxes: Vec<redux::Redux>,
    /// Власні редукси, зібрані з частин.
    builds: Vec<section::Build>,
    /// Набори, поставлені кнопкою «Поставити все одразу».
    batches: Vec<batch::Batch>,
    /// Власні паки в «Моїх модах».
    packs: Vec<mods::Own>,
    /// Що зробити, щойно закриють гру.
    queue: Vec<queue::Job>,
}
#[derive(Serialize, Clone, Default)]
struct Status {
    /// idle | waiting | working | applied | error | paused
    phase: String,
    text: String,
    lines: Vec<String>,
}
#[derive(Default)]
struct App {
    path: PathBuf,
    config: Mutex<Config>,
    status: Mutex<HashMap<String, Status>>,
    seen: Mutex<HashMap<String, HashMap<PathBuf, SystemTime>>>,
    update: Mutex<update::Progress>,
    /// "" | search | ready | offline | missing
    keys: Mutex<&'static str>,
    key_work: Mutex<()>,
    /// Одночасно архів змінює лише одна операція.
    op: Mutex<()>,
    /// Де в грі лежить зброя: щоб не шукати заново для кожного скіна з пака.
    guns: Mutex<Option<Vec<scan::Weapon>>>,
    /// Файли, які зберіг сам HUD+. Їх не можна прийняти за готовий скін у «Завантаженнях».
    saved: Mutex<HashMap<PathBuf, SystemTime>>,
}

type Res<T> = std::result::Result<T, String>;
fn say<T>(r: Result<T>) -> Res<T> {
    r.map_err(|e| format!("{e:#}"))
}

impl App {
    fn edit<T>(&self, f: impl FnOnce(&mut Config) -> Result<T>) -> Result<T> {
        let mut c = self.config.lock().unwrap();
        let mut next = c.clone();
        let r = f(&mut next)?;
        let tmp = self.path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&next)?)?;
        fs::rename(tmp, &self.path)?;
        *c = next;
        Ok(r)
    }
    fn project(&self, id: &str) -> Result<Project> {
        self.config.lock().unwrap().projects.iter().find(|p| p.id == id).cloned().context("проєкт не знайдено")
    }
    fn set(&self, app: &AppHandle, id: &str, phase: &str, text: impl Into<String>, lines: Vec<String>) {
        let s = Status { phase: phase.into(), text: text.into(), lines };
        self.status.lock().unwrap().insert(id.into(), s.clone());
        let _ = app.emit("status", (id, s));
    }
}

fn open(p: &Path) -> Result<Rpf> {
    Rpf::open_safe(p)
}
fn ytds(r: &Rpf, weapon: &str) -> Result<Vec<(String, Ytd)>> {
    r.entries().iter().filter(|e| scan::belongs(&e.path, weapon)).map(|e| Ok((e.path.clone(), Ytd::parse(&r.read(e)?).with_context(|| e.path.clone())?))).collect()
}
/// «w_x_tint (1).png» → «w_x_tint»
fn clean(p: &Path) -> String {
    let s = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    match s.rfind(" (") {
        Some(i) if s.ends_with(')') && s[i + 2..s.len() - 1].chars().all(|c| c.is_ascii_digit()) => s[..i].to_string(),
        _ => s,
    }
}
fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
fn ext(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
/// Точна назва файлу в проєкті, якщо він підходить до цієї зброї.
fn target(files: &[(String, Ytd)], models: &[String], p: &Path) -> Option<String> {
    let n = clean(p);
    match ext(p).as_str() {
        "png" => files.iter().flat_map(|f| &f.1.textures).find(|t| t.name.eq_ignore_ascii_case(&n)).map(|t| format!("{}.png", t.name)),
        // Windows і браузери часом міняють «+hi» на «_hi».
        "ytd" => files.iter().map(|f| f.0.rsplit('/').next().unwrap()).find(|f| { let f = f.to_lowercase(); f == format!("{n}.ytd") || f.replace('+', "_") == format!("{n}.ytd") }).map(str::to_string),
        "ydr" => models.iter().find(|m| m.to_lowercase() == format!("{n}.ydr")).cloned(),
        _ => None,
    }
}
fn models(r: &Rpf, weapon: &str) -> Vec<String> {
    r.entries().iter().filter(|e| ext(Path::new(&e.path)) == "ydr" && scan::part(&e.path, weapon)).map(|e| e.name().to_string()).collect()
}

/// Файл відкритого проєкту CodeWalker. Версію й вміст зафіксовано, сам файл HUD+ не поширює.
const MAGIC_URL: &str = "https://raw.githubusercontent.com/dexyfex/CodeWalker/485d56bec00262ed7fa472261cce7bbc6202b96e/CodeWalker.Core/Resources/magic.dat";
const MAGIC_SHA256: &str = "dc35981f822e892ced3aa81d31e7a96927d573ee28f67417592b5afeaf330832";

/// Готує ключі архівів один раз, далі бере їх зі свого файлу на цьому ж комп'ютері.
pub(crate) fn load_keys(app: &AppHandle) {
    let s = app.state::<App>();
    let _g = s.key_work.lock().unwrap();
    if keys::ready() { return }
    let Some(exe) = s.config.lock().unwrap().game.as_ref().map(|g| g.join("GTA5.exe")) else { return };
    let show = |x: &'static str| { *s.keys.lock().unwrap() = x; let _ = app.emit("keys", x); };
    let offline = std::cell::Cell::new(false);
    let go = || -> Result<()> {
        #[cfg(debug_or_test_keys)]
        {
            let b = fs::read(env!("HUDPLUS_TEST_KEYS"))?;
            keys::set(keys::Keys::raw(&b[..32], &b[32..32 + 272 * 101], &b[32 + 272 * 101..]));
            return Ok(());
        }
        #[allow(unreachable_code)]
        let dir = app.path().app_local_data_dir()?;
        fs::create_dir_all(&dir)?;
        let file = dir.join("archive-keys.bin");
        // Слід версії 0.3.0, яка шукала всі ключі лише в GTA5.exe.
        let _ = fs::remove_file(dir.join("archive-keys-missing.txt"));
        if let Some(k) = fs::read(&file).ok().and_then(|b| keys::Keys::from_bytes(&b).ok()) { keys::set(k); return Ok(()) }
        show("search");
        let aes = keys::Keys::aes_from_exe(&exe)?;
        let magic = net::bytes(MAGIC_URL, 1 << 20).ok().filter(|b| net::hash(b) == MAGIC_SHA256);
        offline.set(magic.is_none());
        let b = keys::Keys::unlock(&aes, &magic.context("не вдалося завантажити дані CodeWalker")?)?;
        keys::set(keys::Keys::from_bytes(&b)?);
        let _ = fs::write(&file, b);
        Ok(())
    };
    show(if go().is_ok() { "ready" } else if offline.get() { "offline" } else { "missing" });
}

#[derive(Serialize)]
struct Boot { keys: &'static str, update: update::Progress, config: Config, running: bool, status: HashMap<String, Status>, /** Проєкти, у яких уже є власний скін. */ filled: Vec<String> }
#[tauri::command(async)]
fn boot(s: State<App>) -> Boot {
    let filled = s.config.lock().unwrap().projects.iter().filter(|p| hudplus::project::files(&p.dir).is_ok_and(|f| !f.is_empty())).map(|p| p.id.clone()).collect();
    Boot { filled, keys: *s.keys.lock().unwrap(), update: s.update.lock().unwrap().clone(), config: s.config.lock().unwrap().clone(), running: game_running(), status: s.status.lock().unwrap().clone() }
}
#[tauri::command(async)]
fn detect_game(app: AppHandle, s: State<App>) -> Res<Option<PathBuf>> {
    let g = scan::find_game();
    if g.is_some() { say(s.edit(|c| { c.game = g.clone(); Ok(()) }))?; *s.guns.lock().unwrap() = None; std::thread::spawn(move || load_keys(&app)); }
    Ok(g)
}
#[tauri::command(async)]
fn set_game(app: AppHandle, s: State<App>, path: PathBuf) -> Res<()> {
    say((|| { ensure!(scan::is_game(&path), "у цій папці немає GTA5.exe"); s.edit(|c| { c.game = Some(path); Ok(()) })?; *s.guns.lock().unwrap() = None; std::thread::spawn(move || load_keys(&app)); Ok(()) })())
}
#[tauri::command(async)]
fn scan_weapons(app: AppHandle, path: PathBuf) -> Res<scan::Scan> {
    load_keys(&app);
    say(scan::run(&path))
}
#[tauri::command(async)]
fn create_project(app: AppHandle, s: State<App>, name: String, weapon: String, archive: PathBuf, auto: Option<bool>) -> Res<Project> {
    say(make_project(&app, &s, name, weapon, archive, auto.unwrap_or(true), |_| Ok(Default::default())))
}
/// `fill` кладе в нову папку готовий скін і повертає його силу світіння.
fn make_project(app: &AppHandle, s: &App, name: String, weapon: String, archive: PathBuf, auto: bool, fill: impl FnOnce(&Path) -> Result<glow::Glow>) -> Result<Project> {
    let name = name.trim().to_string();
    ensure!(!name.is_empty(), "вкажіть назву проєкту");
    let safe: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let root = app.path().document_dir().or_else(|_| app.path().home_dir())?.join("HUD+ ModHub");
    let mut dir = root.join(safe.trim_end_matches(['.', ' ']));
    let mut n = 2;
    while dir.exists() { dir = root.join(format!("{safe} {n}")); n += 1 }
    let r = open(&archive)?;
    let files = ytds(&r, &weapon)?;
    ensure!(!files.is_empty(), "не знайдено текстур цієї зброї");
    fs::create_dir_all(dir.join("з гри"))?;
    let redux = redux::owner(app, &s.config.lock().unwrap().clone(), &archive);
    // Скін із редуксу переробляють на основі самого редуксу, решту починаємо зі стандартних файлів.
    let plain: Vec<Ytd> = if redux.is_some() { vec![] } else { let _g = s.op.lock().unwrap(); standard::files(app, s, &weapon).and_then(|k| k.ytds()).unwrap_or_default() };
    let from: Vec<&Ytd> = if plain.is_empty() { files.iter().map(|f| &f.1).collect() } else { plain.iter().collect() };
    for y in from { save_textures(y, &dir.join("з гри"))? }
    let id = format!("{:x}", SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_millis());
    let glow = match fill(&dir) { Ok(g) => g, Err(e) => { let _ = fs::remove_dir_all(&dir); return Err(e) } };
    let p = Project { id, name, weapon, archive, dir, auto, top: now(), downloads: true, glow, redux };
    s.edit(|c| { c.projects.push(p.clone()); Ok(()) })?;
    if auto { s.set(app, &p.id, "idle", "Чекаємо на першу текстуру", vec![]) }
    Ok(p)
}
fn save_textures(y: &Ytd, dir: &Path) -> Result<()> {
    for t in &y.textures {
        let f = dir.join(format!("{}.png", t.name));
        // Однакова текстура є у звичайному та +hi файлі: лишаємо більшу.
        if image::image_dimensions(&f).map_or(true, |(w, _)| w < t.width) { y.image(t, 0).save(f)? }
    }
    Ok(())
}
/// Міняє лише назву: папка на диску й мод у «Моїх модах» лишаються тими самими.
#[tauri::command(async)]
fn project_rename(s: State<App>, id: String, name: String) -> Res<()> {
    say((|| {
        let name = name.trim().to_string();
        ensure!(!name.is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control), "назва має містити від 1 до 60 символів");
        s.edit(|c| { c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?.name = name; Ok(()) })
    })())
}
#[tauri::command(async)]
fn project_downloads(s: State<App>, id: String, on: bool) -> Res<()> {
    say(s.edit(|c| { c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?.downloads = on; Ok(()) }))
}
fn now() -> u64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

/// Чи стоїть скін проєкту в грі: з увімкненим проєктом архів не мав би змінитися.
fn in_game(app: &AppHandle, s: &App, id: &str) -> Result<bool> {
    let mut c = s.config.lock().unwrap().clone();
    let p = c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?;
    (p.auto, p.top) = (true, u64::MAX);
    let p = p.clone();
    let own = project::files(&p.dir)?;
    if own.is_empty() { return Ok(false) }
    Ok(mods::plan(app, &c, &p.archive, &own)?.is_empty() || project::build(&open(&p.archive)?, &glow::bake(app, own, &p.glow)?)?.0.is_empty())
}
/// Прибирає з гри скін лише цього проєкту. Викликати, тримаючи `op`.
fn take_out(app: &AppHandle, s: &App, id: &str) -> Result<()> {
    let mut c = s.config.lock().unwrap().clone();
    let p = c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?;
    p.auto = false;
    let p = p.clone();
    // Папку могли видалити: тоді відомо лише, що зникло все, і прибирати нічого.
    let own = project::files(&p.dir).unwrap_or_default();
    if game_running() {
        // Скін, який ще чекає на вихід із гри, можна скасувати й зараз.
        ensure!(own.is_empty() || mods::plan(app, &c, &p.archive, &own)?.is_empty(), "скін уже в грі. Закрийте гру та OpenIV, а тоді повторіть");
    } else if !own.is_empty() { mods::rebuild(app, &c, &p.archive, &own, &format!("{}: вимкнено", p.name))? }
    s.edit(|c| { c.projects.iter_mut().filter(|p| p.id == id).for_each(|p| p.auto = false); Ok(()) })
}
/// Чи можна вимкнути скін, не чіпаючи гри: він ще туди не потрапив.
fn idle_now(app: &AppHandle, s: &App, id: &str) -> Result<bool> {
    let mut c = s.config.lock().unwrap().clone();
    let p = c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?;
    p.auto = false;
    let p = p.clone();
    let own = project::files(&p.dir).unwrap_or_default();
    Ok(own.is_empty() || mods::plan(app, &c, &p.archive, &own)?.is_empty())
}
/// Вимкнення з черги.
fn turn_off(app: &AppHandle, s: &App, id: &str) -> Result<()> {
    let _g = s.op.lock().unwrap();
    if s.project(id).is_err() { return Ok(()) }
    take_out(app, s, id)?;
    s.set(app, id, "paused", "Скін вимкнено", vec![]);
    Ok(())
}
#[derive(Serialize, Default)]
struct Switched { /** Гра запущена: вимкнеться після виходу. */ queued: bool, /** Що ще ввімкнено для тих самих файлів. */ left: Vec<String>, /** Скін лишився: він стояв у файлі ще до HUD+. */ stuck: bool }
/// Вмикає або вимикає скін проєкту в грі. Інші скіни й моди лишаються на місці.
#[tauri::command(async)]
fn project_switch(app: AppHandle, s: State<App>, id: String, on: bool) -> Res<Switched> {
    say((|| {
        load_keys(&app);
        let _g = s.op.lock().unwrap();
        if on && queue::drop_project(&s, &id)? && s.project(&id)?.auto {
            // Передумали вимикати: скін і так стоїть у грі.
            s.seen.lock().unwrap().remove(&id);
            s.set(&app, &id, "idle", "Скін увімкнено", vec![]);
            return Ok(Switched::default());
        }
        if on {
            s.edit(|c| { let p = c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?; (p.auto, p.top) = (true, now()); Ok(()) })?;
            s.seen.lock().unwrap().remove(&id);
            s.set(&app, &id, "idle", "Скін увімкнено", vec![]);
            return Ok(Switched::default());
        }
        if game_running() && s.project(&id)?.auto && !idle_now(&app, &s, &id)? {
            queue::add(&app, &s, vec![queue::Job { kind: "project".into(), name: s.project(&id)?.name, action: "off".into(), id: id.clone(), plan: None }])?;
            s.set(&app, &id, "waiting", "Вимкнеться, щойно закриєте гру", vec![]);
            return Ok(Switched { queued: true, ..Default::default() });
        }
        take_out(&app, &s, &id)?;
        s.set(&app, &id, "paused", "Скін вимкнено", vec![]);
        let c = s.config.lock().unwrap().clone();
        let p = s.project(&id)?;
        let name = |f: &PathBuf| f.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let own: BTreeSet<String> = project::files(&p.dir).unwrap_or_default().iter().map(name).collect();
        let meets = |v: Vec<PathBuf>| v.iter().any(|f| own.contains(&name(f)));
        let mut left: Vec<String> = c.projects.iter().filter(|x| x.auto && x.archive == p.archive && meets(project::files(&x.dir).unwrap_or_default())).map(|x| x.name.clone()).collect();
        left.extend(c.mods.iter().filter(|m| m.enabled && m.archive == p.archive && mods::files(&app, &m.manifest.id).is_ok_and(&meets)).map(|m| m.manifest.name.clone()));
        Ok(Switched { stuck: left.is_empty() && in_game(&app, &s, &p.id).unwrap_or(false), left, queued: false })
    })())
}
/// Прибирає проєкт зі списку разом зі скіном у грі. Файли на диску лишаються.
#[tauri::command(async)]
fn forget_project(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    say((|| {
        let _g = s.op.lock().unwrap();
        // Якщо архіву чи папки вже немає, проєкт усе одно має зникнути зі списку.
        if s.project(&id)?.auto { if let Err(e) = take_out(&app, &s, &id) { ensure!(!game_running(), "{e:#}") } }
        queue::drop_project(&s, &id)?;
        s.edit(|c| { c.projects.retain(|p| p.id != id); Ok(()) })
    })())
}

#[derive(Serialize)]
struct Slot { texture: String, width: u32, height: u32, inside: Vec<String>, file: bool, /** Ваша версія, зменшена для списку. */ image: Option<String> }
#[derive(Serialize)]
struct Change { id: u32, label: String }
#[derive(Serialize)]
struct View { slots: Vec<Slot>, whole: Vec<String>, changes: Vec<Change> }
#[tauri::command(async)]
fn project_view(s: State<App>, id: String) -> Res<View> {
    say((|| {
        let p = s.project(&id)?;
        let _g = s.op.lock().unwrap();
        let r = open(&p.archive)?;
        let own = project::files(&p.dir)?;
        let have: Vec<String> = own.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_lowercase()).collect();
        let mut m: BTreeMap<String, Slot> = BTreeMap::new();
        for (f, y) in ytds(&r, &p.weapon)? {
            for t in &y.textures {
                let e = m.entry(t.name.to_lowercase()).or_insert_with(|| Slot { texture: t.name.clone(), width: 0, height: 0, inside: vec![], file: have.contains(&format!("{}.png", t.name.to_lowercase())), image: None });
                if t.width > e.width { (e.width, e.height) = (t.width, t.height) }
                e.inside.push(f.clone());
            }
        }
        for x in m.values_mut().filter(|x| x.file) {
            let f = own.iter().find(|f| ext(f) == "png" && stem(f).eq_ignore_ascii_case(&x.texture));
            // Файл може саме записуватися: тоді просто без мініатюри.
            x.image = f.and_then(|f| standard::thumb(image::open(f).ok()?.thumbnail(512, 512).to_rgba8(), &x.texture).ok());
        }
        let changes = Journal::new(&r.file).records()?.into_iter().map(|c| Change { id: c.id, label: c.label }).collect();
        Ok(View { slots: m.into_values().collect(), whole: have.into_iter().filter(|f| !f.ends_with(".png")).collect(), changes })
    })())
}

#[derive(Serialize)]
struct Part { model: Model, at: [f32; 3] }
#[derive(Serialize)]
struct Scene { parts: Vec<Part>, textures: HashMap<String, String>, /** Чого перегляд не зміг показати точно. */ notes: Vec<String> }
fn data_url(im: image::RgbaImage) -> Result<String> {
    let im = if im.width().max(im.height()) > 1024 { let k = im.width().max(im.height()) as f32 / 1024.0; image::imageops::resize(&im, (im.width() as f32 / k) as u32, (im.height() as f32 / k) as u32, image::imageops::FilterType::Triangle) } else { im };
    let mut b = Cursor::new(vec![]);
    im.write_to(&mut b, image::ImageFormat::Png)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b.into_inner())))
}
/// Модель і текстури. Спершу шукаємо в `own` (файли на диску), далі в архівах по порядку.
/// Поруч з архівом вказано папку в ньому, якій віддаємо перевагу. Другий архів — звичайна гра.
fn scene_of(from: &[(&Rpf, &str)], weapon: &str, own: &[PathBuf], extra: &[(String, String)]) -> Result<Scene> {
    let load = |n: String| -> Result<Option<(Model, Ytd)>> {
        let both = |b: Vec<u8>| Ok(Some((Model::parse(&b)?, Ytd::parse(&b)?)));
        if let Some(f) = own.iter().find(|f| f.file_name().is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case(&n))) { return both(fs::read(f)?) }
        for (r, dir) in from {
            let mut v: Vec<_> = r.entries().iter().filter(|e| e.name().eq_ignore_ascii_case(&n)).collect();
            v.sort_by_key(|e| !e.path.starts_with(dir));
            if let Some(e) = v.first() { return both(r.read(e)?) }
        }
        Ok(None)
    };
    let body = match load(format!("{weapon}_hi.ydr"))? { Some(m) => m, None => load(format!("{weapon}.ydr"))?.context("у цьому архіві немає моделі зброї, тому 3D-перегляд недоступний")? };
    let clip = body.0.bones.iter().find(|b| b.name.eq_ignore_ascii_case("WAPClip")).map(|b| b.position);
    let mut list = vec![(body, [0.0; 3])];
    if let (Some(at), Ok(Some(m))) = (clip, load(format!("{weapon}_mag1.ydr"))) { list.push((m, at)) }
    // Обвіси: точка кріплення на зброї має збігтися з точкою на самому обвісі.
    for (name, bone) in extra {
        let bones = &list[0].0 .0.bones;
        let Some(at) = bones.iter().find(|b| b.name.eq_ignore_ascii_case(bone)).map(|b| b.position) else { continue };
        let Ok(Some(m)) = load(format!("{name}_hi.ydr")).and_then(|m| if m.is_some() { Ok(m) } else { load(format!("{name}.ydr")) }) else { continue };
        let own = m.0.bones.iter().find(|b| b.name.to_uppercase().starts_with("AAP")).map_or([0.0; 3], |b| b.position);
        list.push((m, [at[0] - own[0], at[1] - own[1], at[2] - own[2]]));
    }
    // Кожен наступний набір використовуємо, лише якщо в попередніх текстури немає.
    let mut sets: Vec<Vec<Ytd>> = vec![own.iter().filter(|f| ext(f) == "ytd").map(|f| Ytd::parse(&fs::read(f)?)).collect::<Result<_>>()?];
    for (r, _) in from { 
        let mut v: Vec<Ytd> = ytds(r, weapon)?.into_iter().map(|x| x.1).collect();
        for (n, _) in extra { v.extend(ytds(r, n)?.into_iter().map(|x| x.1)) }
        sets.push(v);
    }
    let pick = |s: &[Ytd], k: &str| s.iter().flat_map(|y| y.textures.iter().map(move |t| (y, t))).filter(|(_, t)| t.name.eq_ignore_ascii_case(k)).max_by_key(|(_, t)| t.width.min(1024)).map(|(y, t)| y.image(t, 0));
    let odd = |s: &[Ytd], k: &str| s.iter().any(|y| y.unknown.iter().any(|n| n.eq_ignore_ascii_case(k)));
    let (mut textures, mut parts) = (HashMap::new(), vec![]);
    let (mut lost, mut strange, mut plain) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for (i, ((mut model, built), at)) in list.into_iter().enumerate() {
        let built = [built];
        for m in &mut model.meshes {
            for (main, n) in [(true, &mut m.diffuse), (false, &mut m.normal), (false, &mut m.palette)] {
                let Some(name) = n.clone() else { continue };
                let k = name.to_lowercase();
                // Вшиті в модель текстури гра бере першими. Назви в корпусі й магазині можуть збігатися.
                let inside = built[0].textures.iter().any(|t| t.name.eq_ignore_ascii_case(&k));
                let key = if inside { format!("{i}|{k}") } else { k.clone() };
                *n = Some(key.clone());
                if textures.contains_key(&key) { continue }
                let im = if inside { pick(&built, &k) } else if odd(&built, &k) { None } else {
                    match own.iter().find(|f| ext(f) == "png" && clean(f) == k) {
                        Some(f) => Some(image::open(f)?.to_rgba8()),
                        None => {
                            let at = sets.iter().position(|s| odd(s, &k) || s.iter().any(|y| y.textures.iter().any(|t| t.name.eq_ignore_ascii_case(&k))));
                            if at == Some(2) && main { plain.insert(name.clone()); }
                            at.and_then(|a| pick(&sets[a], &k))
                        }
                    }
                };
                match im {
                    Some(im) => { textures.insert(key, data_url(im)?); }
                    None if odd(&built, &k) || sets.iter().any(|s| odd(s, &k)) => { strange.insert(name); }
                    // Сховані деталі автори зводять до одного-двох невидимих трикутників.
                    None if main && m.indices.len() > 12 => { lost.insert(name); }
                    None => {}
                }
            }
        }
        parts.push(Part { model, at });
    }
    let names = |s: BTreeSet<String>| s.into_iter().collect::<Vec<_>>().join(", ");
    let mut notes = vec![];
    if !strange.is_empty() { notes.push(format!("Формат цих текстур HUD+ не знає, тому їх не показано: {}.", names(strange))) }
    if !lost.is_empty() { notes.push(format!("Не знайдено текстур: {}. Ці частини показано сірими.", names(lost))) }
    if !plain.is_empty() { notes.push(format!("Цих текстур у паку немає, тому їх узято з вашої гри: {}.", names(plain))) }
    Ok(Scene { parts, textures, notes })
}
#[tauri::command(async)]
fn project_scene(s: State<App>, id: String) -> Res<Scene> {
    say((|| { let p = s.project(&id)?; let _g = s.op.lock().unwrap(); scene_of(&[(&open(&p.archive)?, "")], &p.weapon, &project::files(&p.dir)?, &[]) })())
}

fn copy_in(from: &Path, to: &Path) -> Result<()> {
    let tmp = to.with_extension("part");
    fs::copy(from, &tmp)?;
    fs::rename(&tmp, to)?;
    // Свіжа дата, щоб спостерігач точно помітив файл.
    fs::File::options().write(true).open(to)?.set_modified(SystemTime::now())?;
    Ok(())
}
/// Копіює файли в проєкт. Повертає ті, для яких треба обрати текстуру вручну.
#[tauri::command(async)]
fn add_files(app: AppHandle, s: State<App>, id: String, paths: Vec<PathBuf>, texture: Option<String>) -> Res<Vec<PathBuf>> {
    say((|| {
        let p = s.project(&id)?;
        let (files, models) = { let _g = s.op.lock().unwrap(); let r = open(&p.archive)?; (ytds(&r, &p.weapon)?, models(&r, &p.weapon)) };
        let (mut ask, mut all) = (vec![], vec![]);
        for f in paths {
            if !["zip", "hudmod"].contains(&ext(&f).as_str()) { all.push(f); continue }
            // З архіву беремо лише те, що підходить цій зброї.
            let inside: Vec<_> = standard::unzip(&f, &app.path().app_cache_dir()?.join("drop"))?.into_iter().filter(|x| target(&files, &models, x).is_some()).collect();
            ensure!(!inside.is_empty(), "{}: усередині немає файлів для цієї зброї", f.file_name().unwrap_or_default().to_string_lossy());
            // Стандартні файли, які збирали тим самим HUD+, не є частиною скіна.
            let same = |x: &Path| fs::read(app.path().app_cache_dir().unwrap_or_default().join("standard").join(&p.weapon).join(x.file_name().unwrap())).ok().is_some_and(|b| fs::read(x).ok() == Some(b));
            for x in inside { if same(&x) { continue } copy_in(&x, &p.dir.join(target(&files, &models, &x).unwrap()))? }
        }
        for f in all {
            ensure!(["png", "ytd", "ydr"].contains(&ext(&f).as_str()), "{}: потрібен PNG, YTD, YDR або архів із ними", f.file_name().unwrap_or_default().to_string_lossy());
            let t = match &texture { Some(t) => Some(format!("{}.png", files.iter().flat_map(|f| &f.1.textures).find(|x| x.name.eq_ignore_ascii_case(t)).context("немає такої текстури")?.name)), None => target(&files, &models, &f) };
            match t { Some(t) => copy_in(&f, &p.dir.join(t))?, None if ext(&f) == "png" => ask.push(f), None => anyhow::bail!("{}: цей файл не від обраної зброї", f.file_name().unwrap_or_default().to_string_lossy()) }
        }
        Ok(ask)
    })())
}
#[tauri::command(async)]
fn open_folder(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    say((|| Ok(app.opener().open_path(s.project(&id)?.dir.to_string_lossy(), None::<&str>)?))())
}
/// Після відкату скіни вимикаються, інакше скін одразу повернувся б.
#[tauri::command(async)]
fn rollback(app: AppHandle, s: State<App>, id: String, all: bool) -> Res<usize> {
    say((|| {
        let p = s.project(&id)?;
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        let _g = s.op.lock().unwrap();
        let file = open(&p.archive)?.file;
        let n = undo(&app, &s, &file, all)?;
        s.set(&app, &id, "paused", if all { "Файли гри повернуто" } else { "Останню зміну скасовано" }, vec![]);
        Ok(n)
    })())
}

/// Скасовує останню зміну файлу або всі.
fn undo(app: &AppHandle, s: &App, file: &Path, all: bool) -> Result<usize> {
    let j = Journal::new(file);
    let last = j.records()?.pop();
    if !all && last.as_ref().is_some_and(|r| redux::by_mod(&r.label)) { anyhow::bail!("останню зміну зробив мод. Вимкніть його у «Моїх модах» або поверніть усе") }
    let here = |a: &Path| a.starts_with(file);
    let before = s.config.lock().unwrap().clone();
    let hit: BTreeSet<String> = before.mods.iter().filter(|x| mods::reach(&before, x).iter().any(|a| here(a))).map(|m| m.manifest.id.clone()).collect();
    s.edit(|c| {
        c.projects.iter_mut().filter(|x| here(&x.archive)).for_each(|x| x.auto = false);
        if all { c.mods.iter_mut().filter(|x| hit.contains(&x.manifest.id)).for_each(|x| x.enabled = false) }
        Ok(())
    })?;
    let mut n = 0;
    while j.rollback_last()?.is_some() { n += 1; if !all { break } }
    if all {
        layers::forget(file);
        // Розділ редуксу міг міняти ще й інші файли гри: прибираємо його і звідти.
        let c = s.config.lock().unwrap().clone();
        for m in before.mods.iter().filter(|m| m.enabled && hit.contains(&m.manifest.id)) {
            for (a, f) in mods::spread(app, &before, m).unwrap_or_default().into_iter().filter(|(a, _)| !here(a)) { if Rpf::open(&a).is_ok() { mods::rebuild(app, &c, &a, &f, &m.manifest.name)? } }
        }
        return Ok(n);
    }
    if let Some(l) = last { layers::undo(file, l.id)? }
    // Основи ведуться окремо для кожного вкладеного архіву.
    let top = open(file)?;
    layers::Bases::new(&top, file).resync(&top)?;
    for e in top.inner() { let p = file.join(&e.path); if let Ok(r) = Rpf::open(&p) { layers::Bases::new(&r, &p).resync(&r)? } }
    Ok(n)
}

/// Забирає з «Завантажень» нові файли, назви яких підходять до проєкту.
fn pull_downloads(app: &AppHandle, p: &Project, since: &mut SystemTime) -> Result<()> {
    let from = *since;
    let fresh: Vec<_> = fs::read_dir(app.path().download_dir()?)?.filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| ["png", "ytd", "ydr"].contains(&ext(f).as_str()) && clean(f).starts_with(&p.weapon))
        .filter(|f| f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t > from && t.elapsed().is_ok_and(|e| e > Duration::from_millis(900)))).collect();
    if fresh.is_empty() { return Ok(()) }
    let r = open(&p.archive)?;
    let (files, models) = (ytds(&r, &p.weapon)?, models(&r, &p.weapon));
    for f in fresh {
        let t = f.metadata()?.modified()?;
        *since = (*since).max(t);
        if app.state::<App>().saved.lock().unwrap().get(&f) == Some(&t) { continue }
        if let Some(t) = target(&files, &models, &f) { copy_in(&f, &p.dir.join(t))? }
    }
    Ok(())
}

fn tick(app: &AppHandle, s: &App, p: &Project, since: &mut SystemTime, running: bool) -> Result<()> {
    let _g = s.op.lock().unwrap();
    // Поки чекали на чергу, скін могли вимкнути.
    if !s.project(&p.id).is_ok_and(|p| p.auto) { return Ok(()) }
    if p.downloads { let _ = pull_downloads(app, p, since); }
    let have: HashMap<_, _> = project::files(&p.dir)?.into_iter().filter_map(|f| { let t = f.metadata().ok()?.modified().ok()?; Some((f, t)) }).collect();
    let old = s.seen.lock().unwrap().get(&p.id).cloned().unwrap_or_default();
    let mut fresh: Vec<_> = have.iter().filter(|(f, t)| old.get(*f) != Some(t)).map(|(f, _)| f.clone()).collect();
    if fresh.is_empty() || have.values().any(|t| t.elapsed().is_ok_and(|e| e < Duration::from_millis(900))) { return Ok(()) }
    // Після помилки повторюємо всі файли, бо жоден із них не потрапив у гру.
    if s.status.lock().unwrap().get(&p.id).is_some_and(|x| x.phase == "error") { fresh = have.keys().cloned().collect() }
    fresh.sort();
    let names = || fresh.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
    if running {
        if s.status.lock().unwrap().get(&p.id).map_or(true, |x| x.phase != "waiting" || x.lines != names()) {
            s.set(app, &p.id, "waiting", "Чекаємо, поки закриєте гру або OpenIV", names());
        }
        return Ok(());
    }
    s.set(app, &p.id, "working", "Вставляємо в гру", names());
    // Помилковий файл не пробуємо знову, доки його не змінять.
    s.seen.lock().unwrap().insert(p.id.clone(), have);
    let r = open(&p.archive)?;
    let (items, log) = project::build(&r, &glow::bake(app, fresh.clone(), &s.project(&p.id)?.glow)?)?;
    if items.is_empty() {
        s.set(app, &p.id, "applied", "Ці текстури вже в грі", names());
    } else {
        // Запам'ятовуємо вміст до змін, щоб моди й проєкти можна було вимикати незалежно.
        let base = layers::Bases::new(&r, &p.archive);
        for (n, _) in &items { base.get(&r, n)?; }
        r.replace(&format!("{}: {}", p.name, names().join(", ")), &items)?;
        for (n, x) in &items { base.wrote(n, x)? }
        s.edit(|c| { c.projects.iter_mut().filter(|x| x.id == p.id).for_each(|x| x.top = now()); Ok(()) })?;
        s.set(app, &p.id, "applied", "Скін у грі", log);
    }
    Ok(())
}

fn watch(app: AppHandle) {
    let start = SystemTime::now();
    let mut since: HashMap<String, SystemTime> = HashMap::new();
    let mut was = None;
    // Скільки разів поспіль гра закрита і скільки разів не вдалася черга.
    let (mut calm, mut tries) = (0, 0);
    loop {
        std::thread::sleep(Duration::from_millis(700));
        let s = app.state::<App>();
        let running = game_running();
        if was != Some(running) { let _ = app.emit("running", running); was = Some(running) }
        if matches!(*s.keys.lock().unwrap(), "" | "search") && s.config.lock().unwrap().game.is_some() { continue }
        if !s.config.lock().unwrap().switches {
            let _g = s.op.lock().unwrap();
            let off: Vec<_> = s.config.lock().unwrap().projects.iter().filter(|p| !p.auto).cloned().collect();
            let on: Vec<String> = off.iter().filter(|p| in_game(&app, &s, &p.id).unwrap_or(false)).map(|p| p.id.clone()).collect();
            let _ = s.edit(|c| { c.projects.iter_mut().filter(|p| on.contains(&p.id)).for_each(|p| p.auto = true); c.switches = true; Ok(()) });
            if !on.is_empty() { let _ = app.emit("projects", ()); }
        }
        calm = if running { tries = 0; 0 } else { calm + 1 };
        // Гра ще мить тримає свої файли після закриття.
        if calm >= 3 && !s.config.lock().unwrap().queue.is_empty() {
            let n = s.config.lock().unwrap().queue.len();
            let failed = queue::run(&app, &s);
            tries += 1;
            let left = s.config.lock().unwrap().queue.len();
            if left > 0 && tries < 4 && !failed.is_empty() { std::thread::sleep(Duration::from_secs(2)); } else if !failed.is_empty() || left == 0 {
                // Не крутимо ту саму помилку без кінця: показуємо її й забуваємо.
                let _ = s.edit(|c| { c.queue.clear(); Ok(()) });
                tries = 0;
                let _ = app.emit("queue-done", (n.saturating_sub(left), failed));
            }
            let _ = app.emit("projects", ());
        }
        let held: Vec<String> = s.config.lock().unwrap().queue.iter().filter(|q| q.kind == "project").map(|q| q.id.clone()).collect();
        let mut list = s.config.lock().unwrap().projects.clone();
        list.retain(|p| !held.contains(&p.id));
        // Якщо вставити треба кілька скінів, увімкнений останнім має лягти поверх.
        list.sort_by_key(|p| p.top);
        for p in list.iter().filter(|p| p.auto) {
            if let Err(e) = tick(&app, &s, p, since.entry(p.id.clone()).or_insert(start), running) {
                let text = format!("{e:#}");
                if s.status.lock().unwrap().get(&p.id).map_or(true, |x| x.text != text) { s.set(&app, &p.id, "error", text, vec![]) }
            }
        }
    }
}

fn show_update(app: &AppHandle, phase: &'static str, version: &str, percent: u8, text: impl Into<String>) {
    let p = update::Progress { phase, version: version.into(), percent, text: text.into() };
    *app.state::<App>().update.lock().unwrap() = p.clone();
    let _ = app.emit("update", p);
}
/// Перевіряє й ставить оновлення. `auto`: запуск програми, а не кнопка в налаштуваннях.
fn run_update(app: AppHandle, auto: bool) {
    let s = app.state::<App>();
    let current = app.package_info().version.to_string();
    // Якщо встановлення цієї версії вже не змінило програму, не перезапускаємося по колу.
    let mark = s.path.with_file_name("update-tried.txt");
    show_update(&app, "checking", "", 0, "");
    let f = match update::check(&current) {
        Ok(Some(f)) => f,
        Ok(None) => { let _ = fs::remove_file(&mark); return show_update(&app, "none", &current, 0, "") }
        Err(e) => return show_update(&app, "offline", "", 0, format!("{e:#}")),
    };
    if auto && fs::read_to_string(&mark).is_ok_and(|t| t.trim() == f.version) {
        return show_update(&app, "error", &f.version, 0, "минулого разу встановлення не завершилося. Спробуйте ще раз у налаштуваннях");
    }
    show_update(&app, "download", &f.version, 0, "");
    let r = update::fetch(&f, |p| show_update(&app, "download", &f.version, p, "")).and_then(|file| {
        show_update(&app, "install", &f.version, 100, "");
        // Чекаємо, поки завершиться запис в архів гри, і нового вже не починаємо.
        let _g = s.op.lock().unwrap();
        fs::write(&mark, &f.version)?;
        update::install(&file)?;
        app.exit(0);
        std::thread::sleep(Duration::from_secs(10));
        Ok(())
    });
    if let Err(e) = r { show_update(&app, "error", &f.version, 0, format!("{e:#}")) }
}
#[tauri::command(async)]
fn check_update(app: AppHandle, s: State<App>) {
    let busy = matches!(s.update.lock().unwrap().phase, "checking" | "download" | "install");
    if !busy { run_update(app.clone(), false) }
}

/// Вікно завжди відкривається посередині екрана і не більше за нього (без панелі завдань).
fn place(w: &tauri::WebviewWindow) -> tauri::Result<()> {
    if let Some(m) = w.current_monitor()?.or(w.primary_monitor()?) {
        let (k, a) = (m.scale_factor(), *m.work_area());
        let (sw, sh) = (a.size.width as f64, a.size.height as f64);
        let (ww, wh) = ((1360.0 * k).min(sw * 0.96), (900.0 * k).min(sh * 0.96));
        w.set_size(tauri::PhysicalSize::new(ww as u32, wh as u32))?;
        w.set_position(tauri::PhysicalPosition::new(a.position.x + ((sw - ww) / 2.0) as i32, a.position.y + ((sh - wh) / 2.0) as i32))?;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            fs::create_dir_all(&dir)?;
            let path = dir.join("config.json");
            let config = match fs::read(&path) {
                Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| { let _ = fs::copy(&path, dir.join("config.broken.json")); Config::default() }),
                Err(_) => Config::default(),
            };
            app.manage(App { path, config: Mutex::new(config), ..Default::default() });
            if let Some(w) = app.get_webview_window("main") {
                let _ = place(&w);
                w.show()?;
            }
            glow::sweep(app.handle());
            let h = app.handle().clone();
            let k = h.clone();
            std::thread::spawn(move || { load_keys(&k); let _ = redux::repair(&k); });
            let u = h.clone();
            std::thread::spawn(move || { update::cleanup(); run_update(u, true) });
            std::thread::spawn(move || watch(h));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![boot, check_update, detect_game, set_game, scan_weapons, create_project, project_rename, queue::queue_clear, section::redux_needs, project_downloads, project_switch, forget_project, glow::glow_read, glow::glow_write, project_view, project_scene, add_files, standard::project_standard, standard::standard_scene, standard::standard_save, standard::project_drop, section::redux_section, section::build_save, section::build_clashes, mods::project_mod, mods::pack_save, batch::batch_plan, batch::batch_install, batch::batch_undo, batch::batches, batch::batch_variants, batch::batch_swap, mods::mod_project, redux::redux_switch, mods::pack_forget, mods::project_cover, mods::project_covers, section::build_forget, open_folder, rollback, mods::catalog, mods::mods, mods::mod_install, mods::mod_add, mods::mods_put, mods::mods_set, mods::mods_pack, mods::mod_toggle, mods::mod_remove, mods::mod_scene, mods::restore_game, mods::project_pack, redux::reduxes, redux::redux_add, redux::redux_target, redux::redux_install, redux::redux_uninstall, redux::redux_remove, redux::redux_index, redux::redux_textures, redux::redux_text, redux::redux_export, redux::redux_replace, redux::redux_changes, redux::redux_undo, redux::redux_scene, redux::redux_mod, redux::redux_project])
        .run(tauri::generate_context!())
        .expect("не вдалося запустити HUD+ ModHub");
}
