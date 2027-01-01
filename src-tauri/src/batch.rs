//! «Поставити все одразу»: усе, що додали разом, стає в гру однією дією і так само прибирається.
use crate::{load_keys, mods::{self, Src}, open, pack::{self, Manifest}, queue::{self, Job}, redux::{self, Place}, say, scan, App, Config, Res};
use anyhow::{ensure, Context, Result};
use hudplus::{game_running, rpf::{Kind, Rpf}};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, fs, path::{Path, PathBuf}};
use tauri::{AppHandle, Manager, State};

/// Варіант скіна для однієї зброї: архів і папка в паку.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Variant { archive: String, dir: String }
#[derive(Serialize)]
pub struct Choice { name: String, variants: Vec<Variant>, /** Який варіант стоїть у грі. */ now: Option<usize> }

/// Що поставили одним натисканням.
#[derive(Serialize, Deserialize, Clone)]
pub struct Batch { pub key: String, pub name: String, pub reduxes: Vec<String>, pub mods: Vec<String> }

#[derive(Serialize, Default)]
pub struct Step {
    id: String, name: String,
    /// file: замінити весь файл гри | parts: зброя та окремі файли | none: поставити нічого
    kind: &'static str,
    target: String, options: Vec<String>,
    /// Чи вибрати одразу.
    on: bool,
    /// Чому краще не ставити або чому не вийде.
    note: String,
    /// Чи ставити попри застереження.
    force: bool,
    guns: Vec<Choice>, /** Скільки окремих файлів знайшли своє місце. */ places: usize, /** Файли без місця в грі. */ lost: Vec<String>,
    done: bool,
}

/// Місце файлу: (файл гри, вкладений архів, шлях).
type Spot = (String, String, String);
fn leaf(p: &str) -> String { p.rsplit('/').next().unwrap_or(p).to_lowercase() }
/// Де в грі лежать файли з такими назвами. Доповнення не дивимося: там однакових назв забагато.
fn index(game: &Path, want: &BTreeSet<String>) -> HashMap<String, Vec<Spot>> {
    let mut out: HashMap<String, Vec<Spot>> = HashMap::new();
    if want.is_empty() { return out }
    for f in scan::files(game) {
        let Some(rel) = f.strip_prefix(game).ok().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        if rel.to_lowercase().contains("dlcpacks") { continue }
        let Ok(top) = Rpf::open(&redux::unmasked(&f)) else { continue };
        let mut add = |r: &Rpf, a: &str| for e in r.entries().iter().filter(|e| !matches!(e.kind, Kind::Dir { .. })) {
            let l = leaf(&e.path);
            if want.contains(&l) { out.entry(l).or_default().push((rel.clone(), a.to_string(), e.path.clone())) }
        };
        add(&top, "");
        for e in top.inner() { if let Ok(r) = Rpf::open(&top.file.join(&e.path)) { add(&r, &e.path) } }
    }
    out
}
/// Вибирає місце для файлу пака. `name` — його шлях у паку: папки підказують, куди автор його призначав.
fn choose(name: &str, all: &[Spot]) -> Vec<Spot> {
    let parts: Vec<String> = name.to_lowercase().split('/').rev().map(String::from).collect();
    let score = |s: &Spot| { let full = format!("{}/{}/{}", s.0, s.1, s.2).to_lowercase(); full.split('/').filter(|x| !x.is_empty()).rev().zip(&parts).take_while(|(a, b)| a == b).count() };
    let all: Vec<&Spot> = all.iter().filter(|s| pack::visual(&s.1, &s.2)).collect();
    let best = all.iter().map(|s| score(s)).max().unwrap_or(0);
    let mut v: Vec<&Spot> = all.into_iter().filter(|s| score(s) == best).collect();
    // Файли з update.rpf гра бере замість старіших.
    if v.iter().any(|s| s.0.eq_ignore_ascii_case("update/update.rpf")) { v.retain(|s| s.0.eq_ignore_ascii_case("update/update.rpf")) }
    // Дві копії бувають в основного та виправленого архіву інтерфейсу. Більше — вже здогад, а не місце.
    let one = v.iter().all(|s| s.0 == v[0].0 && leaf(&s.1) == leaf(&v[0].1));
    if v.len() == 1 || v.len() == 2 && one && !v[0].1.is_empty() { v.into_iter().cloned().collect() } else { vec![] }
}

struct Parts { guns: Vec<Choice>, /** (вкладений архів, шлях, місця) */ files: Vec<(String, String, Vec<Spot>)>, lost: Vec<String> }
/// Зброя запису з усіма варіантами скінів. Разом їх не поставити: гравець вибирає, а без вибору беремо перший.
fn choices(x: &redux::Index) -> Vec<Choice> {
    let mut out: Vec<Choice> = vec![];
    for g in &x.weapons {
        let v = Variant { archive: x.archives[g.archive].clone(), dir: g.dir.clone() };
        match out.iter_mut().find(|c| c.name == g.name) { Some(c) => c.variants.push(v), None => out.push(Choice { name: g.name.clone(), variants: vec![v], now: None }) }
    }
    out
}
/// Розкладає запис на зброю та окремі файли з відомим місцем.
fn parts(app: &AppHandle, s: &App, id: &str) -> Result<Parts> {
    let x = redux::redux_index(app.clone(), app.state(), id.into()).map_err(anyhow::Error::msg)?;
    let c = s.config.lock().unwrap().clone();
    let game = c.game.clone().context("спершу вкажіть папку гри в налаштуваннях")?;
    let have: BTreeSet<String> = {
        let mut g = s.guns.lock().unwrap();
        if g.is_none() { *g = Some(scan::run(&game)?.weapons) }
        g.iter().flatten().map(|w| w.name.clone()).collect()
    };
    let (mut guns, mut lost) = (vec![], vec![]);
    for g in choices(&x) { if have.contains(&g.name) { guns.push(g) } else { lost.push(g.name) } }
    let loose: Vec<(String, String)> = x.files.iter().filter(|f| !leaf(&f.1).starts_with("w_") || !["ytd", "ydr"].contains(&crate::ext(Path::new(&f.1)).as_str())).map(|f| (x.archives[f.0].clone(), f.1.clone())).collect();
    let at = index(&game, &loose.iter().map(|f| leaf(&f.1)).collect());
    let mut files = vec![];
    for (a, e) in loose {
        let v = at.get(&leaf(&e)).map(|v| choose(&if a.is_empty() { e.clone() } else { format!("{a}/{e}") }, v)).unwrap_or_default();
        // Тексти й картинки з опису пака — не втрата.
        if v.is_empty() { if !["txt", "ini", "cfg", "png", "jpg", "jpeg"].contains(&crate::ext(Path::new(&e)).as_str()) { lost.push(leaf(&e)) } continue }
        files.push((a, e, v));
    }
    lost.sort();
    lost.dedup();
    Ok(Parts { guns, files, lost })
}

/// Що станеться після «Поставити все одразу». Нічого не змінює.
#[tauri::command(async)]
pub fn batch_plan(app: AppHandle, s: State<App>, ids: Vec<String>) -> Res<Vec<Step>> {
    say((|| {
        load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let all = redux::outer(&c);
        let (mut out, mut taken) = (vec![], BTreeSet::new());
        for id in &ids {
            let r = redux::get(&c, id)?;
            let mut t = Step { id: id.clone(), name: redux::nice(&r.name, &r.file), target: r.target.clone(), options: all.iter().filter(|t| leaf(t) == r.file.to_lowercase()).cloned().collect(), ..Default::default() };
            if r.place == Place::Live { t.kind = "none"; t.note = "це файл самої гри, ставити його не треба".into(); out.push(t); continue }
            if r.place == Place::Game { t.kind = "file"; t.done = true; out.push(t); continue }
            if !r.target.is_empty() {
                t.kind = "file";
                let new = open(&redux::here(&app, &c, &r)?)?;
                let lack = redux::lacks(&new, &redux::spot(&c, &r)?);
                if !lack.is_empty() { t.force = true; t.note = format!("схоже, зроблено для старішої гри: бракує доповнень ({}), яких потребує ваша. Гра може не запуститися", lack.len()) }
                if !taken.insert(r.target.clone()) { t.note = "це інший варіант того самого файлу гри. Поставити можна лише один".into() }
                t.on = t.note.is_empty();
                out.push(t);
                continue;
            }
            let p = parts(&app, &s, id)?;
            t.kind = if p.guns.is_empty() && p.files.is_empty() { "none" } else { "parts" };
            t.on = t.kind == "parts";
            if t.kind == "none" { t.note = if t.options.is_empty() { "HUD+ не знає, куди в грі це ставити" } else { "оберіть, який файл гри він замінює" }.into() }
            t.guns = p.guns;
            t.places = p.files.len();
            t.lost = p.lost;
            out.push(t);
        }
        Ok(out)
    })())
}

/// Складає окремі файли запису в один мод. None: усе таке саме, як у грі.
fn bundle(app: &AppHandle, c: &Config, id: &str, files: &[(String, String, Vec<Spot>)]) -> Result<Option<PathBuf>> {
    let d = redux::get(c, id)?;
    let (from, game) = (redux::here(app, c, &d)?, c.game.clone().context("спершу вкажіть папку гри в налаштуваннях")?);
    let tmp = app.path().app_cache_dir()?.join("batch");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let (mut places, mut list, mut total) = (BTreeMap::new(), vec![], 0u64);
    let mut games: HashMap<PathBuf, Option<Rpf>> = HashMap::new();
    for (a, e, spots) in files {
        let r = open(&redux::inner(&from, a))?;
        let b = r.read(r.find(e)?)?;
        for (f, ga, ge) in spots {
            let at = redux::unmasked(&redux::inner(&game.join(f), ga));
            let Some(g) = games.entry(at.clone()).or_insert_with(|| Rpf::open(&at).ok()) else { continue };
            let Ok(y) = g.find(ge) else { continue };
            let res = matches!(y.kind, Kind::Res { .. });
            if b.is_empty() || res != b.starts_with(b"RSC7") || res && b.len() >= 0xFF_FFFF || g.read(y).is_ok_and(|x| x == b) { continue }
            total += b.len() as u64;
            ensure!(total < 380 << 20, "окремих файлів понад 380 МБ. Поставте потрібні частинами");
            let l: String = leaf(ge).chars().map(|c| if c.is_ascii_alphanumeric() || "_-+.".contains(c) { c } else { '_' }).collect();
            let n = format!("{:04}-{l}", list.len() + 1);
            fs::write(tmp.join(&n), &b)?;
            list.push(tmp.join(&n));
            places.insert(n, format!("{f}|{ga}|{ge}"));
        }
    }
    if list.is_empty() { return Ok(None) }
    let m = Manifest { id: format!("files-{id}"), name: format!("{}: файли гри", d.name.chars().take(60).collect::<String>().trim()), pack: d.name.trim().chars().take(60).collect::<String>().trim().into(), author: "не вказано".into(), version: "1.0.0".into(), category: "redux".into(), description: format!("Окремі файли з «{}».", d.name), places, ..Default::default() };
    let to = app.path().app_cache_dir()?.join(format!("files-{id}.hudmod"));
    pack::write(m, &list, None, &to)?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(Some(to))
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Pick { pub id: String, force: bool, /** Зброя → вибраний варіант. */ #[serde(default)] variants: BTreeMap<String, Variant> }
/// Усе, що треба знати, щоб поставити набір: зараз або після виходу з гри.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Plan { key: String, name: String, pub picks: Vec<Pick>, /** Зрозумілі назви зброї для «Моїх модів». */ titles: BTreeMap<String, String> }
#[derive(Serialize, Default)]
pub struct Outcome { files: usize, mods: usize, pub failed: Vec<String>, /** Гра запущена: стане після виходу. */ queued: bool }

/// Ставить вибране разом. Якщо щось ламається посередині, повертає все, як було до натискання.
#[tauri::command(async)]
pub fn batch_install(app: AppHandle, s: State<App>, plan: Plan) -> Res<Outcome> {
    if game_running() {
        say(queue::add(&app, &s, vec![Job { kind: "batch".into(), id: plan.key.clone(), action: "on".into(), name: plan.name.clone(), plan: Some(plan) }]))?;
        return Ok(Outcome { queued: true, ..Default::default() });
    }
    install(&app, &s, plan)
}
pub fn install(app: &AppHandle, s: &App, Plan { key, name, picks, titles }: Plan) -> Res<Outcome> {
    if game_running() { return Err("закрийте гру та OpenIV, а тоді повторіть".into()) }
    load_keys(app);
    let before = s.config.lock().unwrap().clone();
    let old: BTreeSet<String> = before.mods.iter().map(|m| m.manifest.id.clone()).collect();
    let (mut placed, mut fresh): (Vec<(String, Option<String>)>, Vec<String>) = (vec![], vec![]);
    let mut go = || -> Res<Outcome> {
        // Спершу цілі файли, а на них лягає решта.
        for p in &picks {
            let r = say(redux::get(&before, &p.id))?;
            if r.place != Place::Library || r.target.is_empty() { continue }
            let prev = before.reduxes.iter().find(|x| x.place == Place::Game && x.target == r.target).map(|x| x.id.clone());
            // Попередній редукс прибирається всередині, тому записуємо його до дії.
            placed.push((p.id.clone(), prev));
            let lack = redux::redux_install(app.clone(), app.state(), p.id.clone(), p.force).map_err(|e| format!("{}: {e}", r.name))?;
            if !lack.is_empty() { return Err(format!("{}: файл зроблено для старішої гри", r.name)) }
        }
        let mut src = vec![];
        for p in &picks {
            let r = say(redux::get(&before, &p.id))?;
            if r.place != Place::Library || !r.target.is_empty() { continue }
            let x = say(parts(app, s, &p.id))?;
            for g in x.guns {
                let t = titles.get(&g.name).cloned().unwrap_or_else(|| g.name.clone());
                let v = p.variants.get(&g.name).filter(|v| g.variants.contains(v)).unwrap_or(&g.variants[0]).clone();
                src.push(redux::redux_mod(app.clone(), app.state(), p.id.clone(), v.archive, v.dir, g.name, t, None)?);
            }
            let c = s.config.lock().unwrap().clone();
            let f = { let _g = s.op.lock().unwrap(); say(bundle(app, &c, &p.id, &x.files))? };
            src.extend(f);
        }
        let mut failed = vec![];
        if !src.is_empty() {
            let m = mods::mods_put(app.clone(), app.state(), src.into_iter().map(|p| Src { id: None, path: Some(p) }).collect(), true)?;
            fresh = m.ids.clone();
            if m.broken || m.done == 0 { return Err(m.failed.into_iter().take(3).collect::<Vec<_>>().join("; ")) }
            failed = m.failed;
        }
        if placed.is_empty() && fresh.is_empty() { return Err("усе це вже стоїть у грі або нічого не міняє".into()) }
        Ok(Outcome { files: placed.len(), mods: fresh.len() - failed.len().min(fresh.len()), failed, queued: false })
    };
    match go() {
        Ok(r) => {
            say(s.edit(|c| {
                let ids: Vec<String> = placed.iter().map(|p| p.0.clone()).collect();
                match c.batches.iter_mut().find(|b| b.key == key) {
                    Some(b) => { b.reduxes.extend(ids); b.reduxes.dedup(); for m in &fresh { if !b.mods.contains(m) { b.mods.push(m.clone()) } } }
                    None => c.batches.push(Batch { key, name, reduxes: ids, mods: fresh.clone() }),
                }
                Ok(())
            }))?;
            Ok(r)
        }
        Err(e) => {
            let mut stuck = vec![];
            let gone: Vec<String> = s.config.lock().unwrap().mods.iter().map(|m| m.manifest.id.clone()).filter(|m| !old.contains(m)).collect();
            if !gone.is_empty() { if let Err(e) = mods::set_many(app, s, &gone, "remove") { stuck.push(format!("{e:#}")) } }
            for (id, prev) in placed.iter().rev() {
                let at = |i: &str| s.config.lock().unwrap().reduxes.iter().find(|r| r.id == i).map(|r| r.place);
                if at(id) == Some(Place::Game) { if let Err(e) = redux::redux_uninstall(app.clone(), app.state(), id.clone()) { stuck.push(e); continue } }
                if let Some(p) = prev { if at(p) == Some(Place::Library) { if let Err(e) = redux::redux_install(app.clone(), app.state(), p.clone(), true) { stuck.push(e) } } }
            }
            Err(if stuck.is_empty() { format!("{e}. Гру повернуто до попереднього стану") } else { format!("{e}. Повернути все не вдалося: {}. Натисніть «Повернути оригінальну гру» в «Моїх модах»", stuck.join("; ")) })
        }
    }
}

/// «Відкотити цей редукс»: прибирає з гри все, що поставили разом. Самі редукси лишаються в бібліотеці.
/// true: гра запущена, відкотиться після виходу.
#[tauri::command(async)]
pub fn batch_undo(app: AppHandle, s: State<App>, key: String) -> Res<bool> {
    if game_running() {
        let name = say(s.config.lock().unwrap().batches.iter().find(|b| b.key == key).map(|b| b.name.clone()).context("цей редукс уже відкочено"))?;
        say(queue::add(&app, &s, vec![Job { kind: "batch".into(), id: key, action: "off".into(), name, plan: None }]))?;
        return Ok(true);
    }
    undo(&app, &s, key).map(|_| false)
}
pub fn undo(app: &AppHandle, s: &App, key: String) -> Res<()> {
    if game_running() { return Err("закрийте гру та OpenIV, а тоді повторіть".into()) }
    load_keys(app);
    let b = say(s.config.lock().unwrap().batches.iter().find(|b| b.key == key).cloned().context("цей редукс уже відкочено"))?;
    let m = say(mods::set_many(app, s, &b.mods, "remove"))?;
    if !m.failed.is_empty() { return Err(m.failed.join("; ")) }
    for id in b.reduxes.iter().rev() {
        let on = s.config.lock().unwrap().reduxes.iter().any(|r| r.id == *id && r.place == Place::Game);
        if on { redux::redux_uninstall(app.clone(), app.state(), id.clone())? }
    }
    say(s.edit(|c| { c.batches.retain(|b| b.key != key); Ok(()) }))
}
#[derive(Serialize)]
pub struct Shelf { id: String, name: String, guns: Vec<Choice> }
/// Зброя поставленого набору, для якої в ньому є й інші скіни.
#[tauri::command(async)]
pub fn batch_variants(app: AppHandle, s: State<App>, key: String) -> Res<Vec<Shelf>> {
    say((|| {
        load_keys(&app);
        let c = s.config.lock().unwrap().clone();
        let b = c.batches.iter().find(|b| b.key == key).context("цей редукс уже відкочено")?;
        let on = |id: &str| b.mods.iter().any(|m| m == id) && c.mods.iter().any(|m| m.manifest.id == id);
        let mut out = vec![];
        for r in c.reduxes.iter().filter(|r| r.place == Place::Library && r.target.is_empty() && (r.batch == key || r.id == key)) {
            let x = redux::redux_index(app.clone(), app.state(), r.id.clone()).map_err(anyhow::Error::msg)?;
            let guns: Vec<Choice> = choices(&x).into_iter().filter(|g| g.variants.len() > 1).filter_map(|mut g| {
                g.now = Some(g.variants.iter().position(|v| on(&redux::skin_id(&r.id, &v.archive, &v.dir, &g.name)))?);
                Some(g)
            }).collect();
            if !guns.is_empty() { out.push(Shelf { id: r.id.clone(), name: redux::nice(&r.name, &r.file), guns }) }
        }
        Ok(out)
    })())
}
/// «Змінити варіант»: нові скіни стають на місце попередніх. true: гра запущена, зробиться після виходу.
#[tauri::command(async)]
pub fn batch_swap(app: AppHandle, s: State<App>, plan: Plan) -> Res<bool> {
    if game_running() {
        say(queue::add(&app, &s, vec![Job { kind: "batch".into(), id: plan.key.clone(), action: "swap".into(), name: plan.name.clone(), plan: Some(plan) }]))?;
        return Ok(true);
    }
    swap(&app, &s, plan).map(|_| false)
}
pub fn swap(app: &AppHandle, s: &App, Plan { key, picks, titles, .. }: Plan) -> Res<()> {
    if game_running() { return Err("закрийте гру та OpenIV, а тоді повторіть".into()) }
    load_keys(app);
    let c = s.config.lock().unwrap().clone();
    let b = say(c.batches.iter().find(|b| b.key == key).context("цей редукс уже відкочено"))?;
    let old: BTreeSet<String> = c.mods.iter().map(|m| m.manifest.id.clone()).collect();
    let (mut src, mut gone) = (vec![], vec![]);
    for p in &picks {
        let x = redux::redux_index(app.clone(), app.state(), p.id.clone())?;
        for g in choices(&x) {
            let Some(v) = p.variants.get(&g.name).filter(|v| g.variants.contains(v)) else { continue };
            let id = |v: &Variant| redux::skin_id(&p.id, &v.archive, &v.dir, &g.name);
            gone.extend(g.variants.iter().filter(|x| *x != v).map(id).filter(|i| b.mods.contains(i) && old.contains(i)));
            let t = titles.get(&g.name).cloned().unwrap_or_else(|| g.name.clone());
            src.push(redux::redux_mod(app.clone(), app.state(), p.id.clone(), v.archive.clone(), v.dir.clone(), g.name.clone(), t, None)?);
        }
    }
    if src.is_empty() { return Err("не вибрано іншого варіанта".into()) }
    // Спершу нові скіни лягають поверх попередніх. Не вийшло: прибираємо їх, і в грі лишається те, що було.
    let m = mods::mods_put(app.clone(), app.state(), src.into_iter().map(|p| Src { id: None, path: Some(p) }).collect(), true);
    let fresh: Vec<String> = s.config.lock().unwrap().mods.iter().map(|m| m.manifest.id.clone()).filter(|i| !old.contains(i)).collect();
    let bad = match &m { Ok(m) if m.failed.is_empty() => None, Ok(m) => Some(m.failed.join("; ")), Err(e) => Some(e.clone()) };
    if let Some(e) = bad {
        let back = fresh.is_empty() || mods::set_many(app, s, &fresh, "remove").is_ok_and(|m| m.failed.is_empty());
        return Err(if back { format!("{e}. Попередній варіант лишився на місці") } else { format!("{e}. Вимкніть зайві скіни в «Моїх модах»") });
    }
    let fresh = m?.ids;
    say(s.edit(|c| { if let Some(b) = c.batches.iter_mut().find(|b| b.key == key) { for i in fresh { if !b.mods.contains(&i) { b.mods.push(i) } } } Ok(()) }))?;
    let r = say(mods::set_many(app, s, &gone, "remove"))?;
    say(s.edit(|c| { let have: BTreeSet<String> = c.mods.iter().map(|m| m.manifest.id.clone()).collect(); if let Some(b) = c.batches.iter_mut().find(|b| b.key == key) { b.mods.retain(|i| !gone.contains(i) || have.contains(i)) } Ok(()) }))?;
    if r.failed.is_empty() { Ok(()) } else { Err(format!("новий варіант стоїть, але попередній прибрати не вдалося: {}", r.failed.join("; "))) }
}
/// Набори, з яких у грі або в бібліотеці ще щось лишилося.
pub fn live(c: &Config) -> Vec<String> {
    c.batches.iter().filter(|b| c.reduxes.iter().any(|r| r.place == Place::Game && b.reduxes.contains(&r.id)) || c.mods.iter().any(|m| b.mods.contains(&m.manifest.id))).map(|b| b.key.clone()).collect()
}
#[tauri::command(async)]
pub fn batches(s: State<App>) -> Vec<String> { live(&s.config.lock().unwrap()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        let s = |f: &str, a: &str, e: &str| (f.to_string(), a.to_string(), e.to_string());
        let (u, g) = ("update/update.rpf", "x64/data/cdimages/scaleform_generic.rpf");
        let vs = [s("common.rpf", "", "data/visualsettings.dat"), s(u, "", "common/data/visualsettings.dat")];
        assert_eq!(choose("readme/visualsettings.dat", &vs), [vs[1].clone()]);
        // Автор прямо вказав common.rpf.
        assert_eq!(choose("common.rpf/data/visualsettings.dat", &vs), [vs[0].clone()]);
        let mm = [s("x64b.rpf", "data/cdimages/scaleform_minimap.rpf", "minimap.ytd"), s(u, "x64/patch/data/cdimages/scaleform_minimap.rpf", "minimap.ytd"), s(u, "x64/data/cdimages/scaleform_minimap.rpf", "minimap.ytd")];
        assert_eq!(choose("minimap.ytd", &mm).len(), 2);
        let cars: Vec<_> = ["a", "b", "c"].iter().map(|d| s(u, "", &format!("dlc_patch/{d}/common/data/carcols.meta"))).collect();
        assert!(choose("carcols.meta", &cars).is_empty());
        assert_eq!(choose("x/b/common/data/carcols.meta", &cars), [cars[1].clone()]);
        assert!(choose("handling.meta", &[s(u, "", "common/data/handling.meta")]).is_empty() && choose("hud.ytd", &[]).is_empty());
        assert_eq!(choose("hud.ytd", &[s(u, g, "hud.ytd")]).len(), 1);
    }
}
