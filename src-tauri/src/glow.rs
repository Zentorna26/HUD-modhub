//! Сила світіння скінів. Файли автора не змінюються: налаштування лежать окремо,
//! а готові моделі HUD+ збирає в кеші щоразу, коли рахує шари.
use crate::{ext, mods, project, say, App, Config, Res};
use anyhow::{ensure, Context, Result};
use hudplus::{game_running, ydr};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, path::PathBuf};
use tauri::{AppHandle, Manager, State};

/// Ознака матеріалу → сила.
pub type Glow = BTreeMap<String, f32>;

fn cache(app: &AppHandle) -> Result<PathBuf> { Ok(app.path().app_cache_dir()?.join("glow")) }
/// Копії збираються заново за потреби, тому старі прибираємо на старті.
pub fn sweep(app: &AppHandle) { if let Ok(d) = cache(app) { let _ = fs::remove_dir_all(d); } }

/// Підставляє замість моделей їхні копії з потрібною силою. Решта файлів лишається тією самою.
pub fn bake(app: &AppHandle, files: Vec<PathBuf>, glow: &Glow) -> Result<Vec<PathBuf>> {
    if glow.is_empty() { return Ok(files) }
    files.into_iter().map(|f| {
        if ext(&f) != "ydr" { return Ok(f) }
        let b = fs::read(&f)?;
        // Моделі, якої HUD+ не розуміє, не чіпаємо: вона піде в гру такою, як у автора.
        let Ok(new) = ydr::set_glow(&b, glow) else { return Ok(f) };
        if new == b { return Ok(f) }
        let key: String = Sha256::digest(&new).iter().take(12).map(|b| format!("{b:02x}")).collect();
        let to = cache(app)?.join(key).join(f.file_name().context("немає назви файлу")?);
        if fs::read(&to).ok().as_ref() != Some(&new) { fs::create_dir_all(to.parent().unwrap())?; fs::write(&to, new)? }
        Ok(to)
    }).collect()
}

#[derive(Serialize)]
pub struct Lamp { key: String, author: f32, now: f32, /** У яких моделях є цей матеріал. */ files: Vec<String> }

/// Файли автора й збережені налаштування.
fn source(app: &AppHandle, c: &Config, kind: &str, id: &str) -> Result<(Vec<PathBuf>, Glow)> {
    if kind == "project" {
        let p = c.projects.iter().find(|p| p.id == id).context("проєкт не знайдено")?;
        return Ok((project::files(&p.dir)?, p.glow.clone()));
    }
    let m = c.mods.iter().find(|m| m.manifest.id == id).context("спершу додайте мод у «Мої моди»")?;
    Ok((mods::files(app, id)?, m.glow.clone()))
}
fn lamps(files: &[PathBuf], glow: &Glow) -> Result<Vec<Lamp>> {
    let mut m: BTreeMap<String, Lamp> = BTreeMap::new();
    for f in files.iter().filter(|f| ext(f) == "ydr") {
        for (key, author) in ydr::glows(&fs::read(f)?).unwrap_or_default() {
            let now = glow.get(&key).copied().unwrap_or(author);
            m.entry(key.clone()).or_insert(Lamp { key, author, now, files: vec![] }).files.push(f.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
        }
    }
    let mut v: Vec<Lamp> = m.into_values().collect();
    v.sort_by(|a, b| b.author.total_cmp(&a.author).then(a.key.cmp(&b.key)));
    Ok(v)
}

#[tauri::command(async)]
pub fn glow_read(app: AppHandle, s: State<App>, kind: String, id: String) -> Res<Vec<Lamp>> {
    say((|| { let c = s.config.lock().unwrap().clone(); let (f, g) = source(&app, &c, &kind, &id)?; lamps(&f, &g) })())
}
/// Зберігає силу й переносить її в гру. Значення, як у автора, не зберігаємо, тому після оновлення мода
/// вони беруться з нової версії. Власні лишаються для матеріалів, які автор не змінив.
#[tauri::command(async)]
pub fn glow_write(app: AppHandle, s: State<App>, kind: String, id: String, values: Glow) -> Res<()> {
    say((|| {
        crate::load_keys(&app);
        let _g = s.op.lock().unwrap();
        let mut c = s.config.lock().unwrap().clone();
        let (files, _) = source(&app, &c, &kind, &id)?;
        let mut glow = Glow::new();
        for l in lamps(&files, &Glow::new())? {
            let Some(v) = values.get(&l.key) else { continue };
            ensure!(v.is_finite() && (0.0..=1000.0).contains(v), "сила світіння має бути від 0 до 1000");
            if *v != l.author { glow.insert(l.key, *v); }
        }
        if kind == "project" {
            s.edit(|c| { let p = c.projects.iter_mut().find(|p| p.id == id).context("проєкт не знайдено")?; p.glow = glow; Ok(()) })?;
            // Увімкнений скін спостерігач вставить сам, щойно гру закриють.
            s.seen.lock().unwrap().remove(&id);
            return Ok(());
        }
        let m = c.mods.iter_mut().find(|m| m.manifest.id == id).context("мод не знайдено")?;
        m.glow = glow.clone();
        let m = m.clone();
        if m.enabled {
            ensure!(!game_running(), "закрийте гру та OpenIV, а тоді повторіть");
            let models: Vec<PathBuf> = files.iter().filter(|f| ext(f) == "ydr").map(|f| PathBuf::from(f.file_name().unwrap())).collect();
            mods::rebuild(&app, &c, &m.archive, &models, &format!("{}: сила світіння", m.manifest.name))?;
        }
        s.edit(|c| { c.mods.iter_mut().filter(|m| m.manifest.id == id).for_each(|m| m.glow = glow.clone()); Ok(()) })
    })())
}
