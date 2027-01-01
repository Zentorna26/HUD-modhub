//! Каталог і встановлені моди.
use crate::{open, pack::{self, Manifest}, net, say, scan, scene_of, Config, Res, Scene, App};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use hudplus::{game_running, journal::Journal, layers, rpf::Rpf};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::{Path, PathBuf}};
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
pub struct Catalog { items: Vec<Card>, error: Option<String> }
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
        Ok(Catalog { items, error })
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

fn locate(c: &Config, m: &Manifest, files: &[PathBuf]) -> Result<PathBuf> {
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
    let mut v: Vec<_> = scan::run(game)?.weapons.into_iter().filter(|w| w.name == m.weapon).map(|w| w.archive).collect();
    v.sort_by_key(|p| std::cmp::Reverse(scan::rank(p)));
    for p in v { if !layers::targets(&open(&p)?, files)?.is_empty() { return Ok(p) } }
    bail!("не знайшли в грі зброю з цього мода")
}

/// Шари архіву: увімкнені моди по порядку, а поверх них власні проєкти користувача.
pub fn stack(app: &AppHandle, c: &Config, archive: &Path) -> Result<Vec<Vec<PathBuf>>> {
    let dir = root(app)?;
    let mut all = vec![];
    for m in c.mods.iter().filter(|m| m.enabled && m.archive == archive) { all.push(pack::contents(&dir.join(&m.manifest.id))?) }
    for p in c.projects.iter().filter(|p| p.auto && p.archive == archive) { all.push(hudplus::project::files(&p.dir).unwrap_or_default()) }
    Ok(all)
}
/// Перераховує архів після зміни списку модів. `extra`: файли мода, який щойно вимкнули або прибрали.
pub fn rebuild(app: &AppHandle, c: &Config, archive: &Path, extra: &[PathBuf], label: &str) -> Result<()> {
    let r = open(archive)?;
    let base = layers::Bases::new(&r, archive);
    let all = stack(app, c, archive)?;
    let entries: BTreeSet<String> = layers::targets(&r, extra)?.into_keys().collect();
    let items = layers::compose(&r, &base, &entries, &all)?;
    if items.is_empty() { return Ok(()) }
    r.replace(&format!("{MARK}{label}"), &items)?;
    for (n, x) in &items { base.wrote(n, x)? }
    Ok(())
}

#[derive(Serialize)]
pub struct Outcome { name: String, conflicts: Vec<String>, /** Файли мода, яких немає в архіві гри. */ missing: Vec<String> }
/// `order`: None — спитати при конфлікті, "top" — новий мод поверх, "bottom" — під наявними.
#[tauri::command(async)]
pub fn mod_install(app: AppHandle, s: State<App>, id: Option<String>, path: Option<PathBuf>, order: Option<String>) -> Res<Outcome> {
    say((|| {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        let _g = s.op.lock().unwrap();
        let (m, staged) = stage(&app, id.as_deref(), path.as_deref())?;
        let files = pack::contents(&staged)?;
        let cfg = s.config.lock().unwrap().clone();
        crate::load_keys(&app);
        let archive = locate(&cfg, &m, &files)?;
        let r = open(&archive)?;
        let mine = layers::targets(&r, &files)?;
        let dir = root(&app)?;
        let touches = |x: &Installed| -> bool { pack::contents(&dir.join(&x.manifest.id)).and_then(|f| layers::targets(&r, &f)).is_ok_and(|t| t.iter().any(|(e, n)| mine.get(e).is_some_and(|k| !k.is_disjoint(n)))) };
        let rivals: Vec<usize> = cfg.mods.iter().enumerate().filter(|(_, x)| x.enabled && x.manifest.id != m.id && x.archive == archive && touches(x)).map(|(i, _)| i).collect();
        if order.is_none() && !rivals.is_empty() {
            return Ok(Outcome { name: m.name, conflicts: rivals.iter().map(|i| cfg.mods[*i].manifest.name.clone()).collect(), missing: vec![] });
        }
        // Попередня версія цього мода: її файли теж треба перерахувати.
        let home = dir.join(&m.id);
        let prev = cfg.mods.iter().position(|x| x.manifest.id == m.id);
        let mut touched = files.iter().map(|f| f.file_name().unwrap().to_owned()).collect::<Vec<_>>();
        let backup = dir.join(format!(".{}", m.id));
        fs::create_dir_all(&dir)?;
        let _ = fs::remove_dir_all(&backup);
        if home.exists() {
            touched.extend(pack::contents(&home).unwrap_or_default().iter().map(|f| f.file_name().unwrap().to_owned()));
            fs::rename(&home, &backup)?;
        }
        let done = (|| {
            fs::create_dir_all(&home)?;
            for f in fs::read_dir(&staged)? { let f = f?.path(); fs::copy(&f, home.join(f.file_name().unwrap()))?; }
            let mut next = cfg.clone();
            let old = prev.map(|i| next.mods.remove(i));
            let new = Installed { manifest: m.clone(), enabled: true, archive: archive.clone() };
            let at = if order.as_deref() == Some("bottom") { next.mods.iter().position(|x| rivals.iter().any(|r| cfg.mods[*r].manifest.id == x.manifest.id)).unwrap_or(next.mods.len()) } else if order.is_none() { prev.unwrap_or(next.mods.len()).min(next.mods.len()) } else { next.mods.len() };
            next.mods.insert(at, new);
            let names: Vec<PathBuf> = touched.iter().map(PathBuf::from).collect();
            if let Some(o) = old.filter(|o| o.enabled && o.archive != archive && !o.archive.as_os_str().is_empty()) { rebuild(&app, &next, &o.archive, &names, &m.name)? }
            rebuild(&app, &next, &archive, &names, &m.name)?;
            s.edit(|c| { c.mods = next.mods; Ok(()) })
        })();
        if done.is_err() {
            let _ = fs::remove_dir_all(&home);
            if backup.exists() { fs::rename(&backup, &home)? }
        }
        let _ = fs::remove_dir_all(&backup);
        let _ = fs::remove_dir_all(&staged);
        let missing = touched.iter().map(|f| f.to_string_lossy().into_owned()).filter(|f| !f.ends_with(".png") && !mine.keys().any(|e| e.rsplit('/').next().unwrap().eq_ignore_ascii_case(f))).collect();
        done.map(|_| Outcome { name: m.name, conflicts: vec![], missing })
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
        s.edit(|c| { c.mods.push(Installed { manifest: m, enabled: false, archive: PathBuf::new() }); Ok(()) })?;
        Ok(name)
    })())
}

fn change(app: &AppHandle, s: &App, id: &str, f: impl FnOnce(&mut Vec<Installed>, usize)) -> Result<()> {
    let _g = s.op.lock().unwrap();
    let mut c = s.config.lock().unwrap().clone();
    let i = c.mods.iter().position(|m| m.manifest.id == id).context("мод не знайдено")?;
    let m = c.mods[i].clone();
    let files: Vec<PathBuf> = m.manifest.files.keys().filter(|f| f.contains('/')).map(|f| PathBuf::from(f.rsplit('/').next().unwrap())).collect();
    f(&mut c.mods, i);
    let on = c.mods.get(i).is_some_and(|x| x.manifest.id == id && x.enabled);
    if on || m.enabled {
        ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        crate::load_keys(app);
        let mut at = m.archive.clone();
        if on && !m.enabled {
            at = locate(&c, &m.manifest, &pack::contents(&root(app)?.join(id))?)?;
            c.mods[i].archive = at.clone();
        }
        rebuild(app, &c, &at, &files, &m.manifest.name)?;
    }
    s.edit(|x| { x.mods = c.mods; Ok(()) })
}
#[tauri::command(async)]
pub fn mod_toggle(app: AppHandle, s: State<App>, id: String, on: bool) -> Res<()> {
    say(change(&app, &s, &id, |m, i| m[i].enabled = on))
}
#[tauri::command(async)]
pub fn mod_remove(app: AppHandle, s: State<App>, id: String) -> Res<()> {
    say(change(&app, &s, &id, |m, i| { m.remove(i); }).and_then(|_| { let _ = fs::remove_dir_all(root(&app)?.join(&id)); Ok(()) }))
}

/// 3D-перегляд. Мод із каталогу спершу завантажується, але не встановлюється.
#[tauri::command(async)]
pub fn mod_scene(app: AppHandle, s: State<App>, id: String) -> Res<Scene> {
    say((|| {
        let _g = s.op.lock().unwrap();
        crate::load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let (m, dir) = match c.mods.iter().find(|m| m.manifest.id == id) { Some(m) => (m.manifest.clone(), root(&app)?.join(&id)), None => stage(&app, Some(&id), None)? };
        let files = pack::contents(&dir)?;
        // Мод може мати власну модель.
        let r = open(&locate(&c, &m, &files)?)?;
        scene_of(&[(&r, "")], &m.weapon, &files)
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
        let mut files: Vec<PathBuf> = own.iter().filter(|f| crate::ext(f) == "ytd").cloned().collect();
        let ytds = crate::ytds(&r, &p.weapon)?;
        for t in &draft.textures {
            if let Some(f) = own.iter().find(|f| crate::ext(f) == "png" && crate::clean(f) == t.to_lowercase()) { files.push(f.clone()); continue }
            let (y, x) = ytds.iter().flat_map(|(_, y)| y.textures.iter().map(move |t| (y, t))).filter(|(_, x)| x.name.eq_ignore_ascii_case(t)).max_by_key(|(_, x)| x.width).context("немає такої текстури")?;
            let f = tmp.join(format!("{}.png", x.name));
            y.image(x, 0).save(&f)?;
            files.push(f);
        }
        ensure!(!files.is_empty(), "оберіть хоча б одну текстуру");
        let slug: String = p.weapon.trim_start_matches("w_").replace('_', "-");
        let m = Manifest {
            // Однаковий id у наступних версіях, щоб гравці отримували оновлення, а не другий мод.
            id: format!("{}-{}", slug.chars().take(40).collect::<String>(), p.id),
            name: draft.name.trim().into(), author: draft.author.trim().into(), version: draft.version.trim().into(), category: draft.category, description: draft.description.trim().into(),
            weapon: p.weapon.clone(),
            archive: s.config.lock().unwrap().game.as_ref().and_then(|g| p.archive.strip_prefix(g).ok()).map(|a| a.to_string_lossy().replace('\\', "/")).unwrap_or_default(),
            ..Default::default()
        };
        let cover = draft.cover.as_deref().and_then(|c| c.strip_prefix("data:image/jpeg;base64,")).map(|c| STANDARD.decode(c)).transpose()?;
        let m = pack::write(m, &files, cover, &to)?;
        let _ = fs::remove_dir_all(&tmp);
        s.edit(|c| { c.author = Some(m.author); Ok(()) })?;
        Ok(fs::metadata(&to)?.len())
    })())
}
