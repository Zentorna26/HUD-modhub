//! Стандартні файли зброї: такі, якими їх видала Rockstar, без модів і скінів.
use crate::{data_url, ext, open, redux::{self, Tex}, scan, scene_of, say, App, Res, Scene};
use anyhow::{ensure, Context, Result};
use hudplus::{game_running, layers::Bases, rpf::{Kind, Rpf}, ytd::{Texture, Ytd}};
use serde::Serialize;
use std::{collections::BTreeMap, fs, io::{Read, Write}, path::{Path, PathBuf}};
use tauri::{AppHandle, Manager, State};

pub struct Kit {
    /// Архів, з якого взято файли.
    pub from: PathBuf,
    /// Чи точно це файли Rockstar: цей архів не зберігали інші програми.
    pub sure: bool,
    /// Копії файлів у кеші HUD+.
    pub files: Vec<PathBuf>,
}
impl Kit {
    pub fn ytds(&self) -> Result<Vec<Ytd>> {
        self.files.iter().filter(|f| ext(f) == "ytd").map(|f| Ytd::parse(&fs::read(f)?)).collect()
    }
}

/// Дістає стандартні файли зброї. Викликати, тримаючи `op`.
/// Найновіший архів могли змінити ще до HUD+. Тоді беремо попередню версію зброї, яку ніхто не чіпав.
pub fn files(app: &AppHandle, s: &App, weapon: &str) -> Result<Kit> {
    let list: Vec<PathBuf> = {
        let mut guns = s.guns.lock().unwrap();
        if guns.is_none() {
            let game = s.config.lock().unwrap().game.clone().context("спершу вкажіть папку гри в налаштуваннях")?;
            *guns = Some(scan::run(&game)?.weapons);
        }
        guns.iter().flatten().filter(|w| w.name == weapon).map(|w| redux::unmasked(&w.archive)).collect()
    };
    let mut pick: Option<(PathBuf, Rpf, bool)> = None;
    for a in list {
        let Ok(r) = open(&a) else { continue };
        let has = |x: &str| r.entries().iter().any(|e| ext(Path::new(&e.path)) == x && scan::part(&e.path, weapon));
        // Без моделі чи текстур показувати нічого.
        if !has("ytd") { continue }
        let sure = r.factory() && has("ydr");
        if sure || pick.is_none() { pick = Some((a, r, sure)) }
        if sure { break }
    }
    let (from, r, sure) = pick.context("цієї зброї немає в архівах вашої гри")?;
    let dir = app.path().app_cache_dir()?.join("standard").join(weapon);
    fs::create_dir_all(&dir)?;
    let base = Bases::new(&r, &from);
    let mut files: Vec<PathBuf> = vec![];
    for e in r.entries().iter().filter(|e| matches!(e.kind, Kind::Res { .. }) && scan::part(&e.path, weapon)) {
        let f = dir.join(e.name());
        if files.contains(&f) { continue }
        let b = base.original(&r, &e.path)?;
        if fs::read(&f).ok().as_ref() != Some(&b) { fs::write(&f, b)? }
        files.push(f);
    }
    files.sort();
    Ok(Kit { from, sure, files })
}

#[derive(Serialize)]
struct Item { name: String, size: u64 }
#[derive(Serialize)]
pub struct Standard { from: PathBuf, sure: bool, files: Vec<Item>, textures: Vec<Tex> }

/// Найбільша версія кожної текстури: вона буває і у звичайному, і в +hi файлі.
fn best(y: &[Ytd]) -> BTreeMap<String, (&Ytd, &Texture)> {
    let mut m: BTreeMap<String, (&Ytd, &Texture)> = BTreeMap::new();
    for a in y {
        for t in &a.textures {
            let e = m.entry(t.name.to_lowercase()).or_insert((a, t));
            if t.width > e.1.width { *e = (a, t) }
        }
    }
    m
}
/// Мініатюра. Альфа корпусу — це номер кольору палітри, тому ховати за нею малюнок не треба.
pub fn thumb(mut im: image::RgbaImage, name: &str) -> Result<String> {
    if !name.to_lowercase().contains("decal") { im.pixels_mut().for_each(|p| p[3] = 255) }
    data_url(im)
}

#[tauri::command(async)]
pub fn project_standard(app: AppHandle, s: State<App>, id: String) -> Res<Standard> {
    say((|| {
        let p = s.project(&id)?;
        let _g = s.op.lock().unwrap();
        let k = files(&app, &s, &p.weapon)?;
        let y = k.ytds()?;
        let textures = best(&y).into_values().map(|(y, t)| {
            let m = (0..t.mips.max(1)).find(|m| (t.width.max(t.height) >> m) <= 512).unwrap_or(t.mips.max(1) - 1);
            Ok(Tex { name: t.name.clone(), width: t.width, height: t.height, image: thumb(y.image(t, m), &t.name)? })
        }).collect::<Result<_>>()?;
        let files = k.files.iter().map(|f| Ok(Item { name: leaf(f), size: fs::metadata(f)?.len() })).collect::<Result<_>>()?;
        Ok(Standard { from: k.from, sure: k.sure, files, textures })
    })())
}
#[tauri::command(async)]
pub fn standard_scene(app: AppHandle, s: State<App>, id: String) -> Res<Scene> {
    say((|| {
        let p = s.project(&id)?;
        let _g = s.op.lock().unwrap();
        let k = files(&app, &s, &p.weapon)?;
        let r = open(&k.from)?;
        scene_of(&[(&r, "")], &p.weapon, &k.files, &[])
    })())
}
fn leaf(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }

/// Зберігає стандартну текстуру (PNG), цілий файл гри або все разом у ZIP (`what` = None).
#[tauri::command(async)]
pub fn standard_save(app: AppHandle, s: State<App>, id: String, what: Option<String>, to: PathBuf) -> Res<()> {
    say((|| {
        let p = s.project(&id)?;
        ensure!(to.parent() != Some(p.dir.as_path()), "у цю папку кладуть готовий скін, і HUD+ одразу поставив би файл у гру. Оберіть іншу папку, наприклад «Завантаження»");
        let _g = s.op.lock().unwrap();
        let k = files(&app, &s, &p.weapon)?;
        let y = k.ytds()?;
        let all = best(&y);
        let png = |(y, t): &(&Ytd, &Texture)| -> Result<Vec<u8>> {
            let mut b = std::io::Cursor::new(vec![]);
            y.image(t, 0).write_to(&mut b, image::ImageFormat::Png)?;
            Ok(b.into_inner())
        };
        let data = match &what {
            Some(w) => match k.files.iter().find(|f| leaf(f).eq_ignore_ascii_case(w)) {
                Some(f) => fs::read(f)?,
                None => png(all.get(&w.to_lowercase()).context("немає такого файлу")?)?,
            },
            None => {
                let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
                let o = zip::write::SimpleFileOptions::default();
                for x in all.values() { z.start_file(format!("PNG/{}.png", x.1.name), o)?; z.write_all(&png(x)?)? }
                for f in &k.files { z.start_file(format!("GTA/{}", leaf(f)), o)?; z.write_all(&fs::read(f)?)? }
                z.finish()?.into_inner()
            }
        };
        // Позначаємо файл до того, як він з'явиться під справжньою назвою: спостерігач дивиться в ту саму папку.
        let tmp = to.with_extension("hudplus-part");
        fs::write(&tmp, data)?;
        s.saved.lock().unwrap().insert(to.clone(), fs::metadata(&tmp)?.modified()?);
        fs::rename(tmp, &to)?;
        Ok(())
    })())
}

/// Прибирає з проєкту ваш файл. Якщо автовставку ввімкнено, у гру повертається те, що було під ним.
/// Повертає true, коли файл гри справді змінено.
#[tauri::command(async)]
pub fn project_drop(app: AppHandle, s: State<App>, id: String, file: String) -> Res<bool> {
    say((|| {
        let _g = s.op.lock().unwrap();
        let p = s.project(&id)?;
        ensure!(!p.auto || !game_running(), "закрийте гру та OpenIV, а тоді повторіть");
        let f = hudplus::project::files(&p.dir)?.into_iter().find(|f| leaf(f).eq_ignore_ascii_case(&file)).context("цього файлу вже немає в проєкті")?;
        // Малюнок не видаляємо, а відкладаємо.
        let old = p.dir.join("прибране");
        fs::create_dir_all(&old)?;
        let (mut to, mut n) = (old.join(leaf(&f)), 2);
        while to.exists() { to = old.join(format!("{} ({n}).{}", f.file_stem().unwrap_or_default().to_string_lossy(), ext(&f))); n += 1 }
        fs::rename(&f, &to)?;
        if !p.auto { return Ok(false) }
        let c = s.config.lock().unwrap().clone();
        let count = || open(&p.archive).and_then(|r| Ok(hudplus::journal::Journal::new(&r.file).records()?.len()));
        let was = count()?;
        if let Err(e) = crate::mods::rebuild(&app, &c, &p.archive, &[PathBuf::from(leaf(&f))], &format!("{}: прибрано {}", p.name, leaf(&f))) { fs::rename(&to, &f)?; return Err(e) }
        Ok(count()? > was)
    })())
}

/// Дістає з ZIP або .hudmod лише текстури й моделі, без папок. Більше нічого з архіву на диск не потрапляє.
pub fn unzip(file: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).context("не вдалося відкрити архів")?).context("архів пошкоджено")?;
    ensure!(z.len() <= 2000, "в архіві забагато файлів");
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir)?;
    let (mut left, mut out) = (400u64 << 20, vec![]);
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let n = f.name().replace('\\', "/");
        let n = n.rsplit('/').next().unwrap_or_default().to_string();
        if f.is_dir() || n.starts_with('.') || n.contains(':') || !["png", "ytd", "ydr"].contains(&ext(Path::new(&n)).as_str()) { continue }
        let mut b = vec![];
        f.by_ref().take(left + 1).read_to_end(&mut b)?;
        ensure!(b.len() as u64 <= left, "архів завеликий");
        left -= b.len() as u64;
        let to = dir.join(&n);
        ensure!(!out.contains(&to), "в архіві кілька файлів з назвою {n}. Додайте потрібний окремо");
        fs::write(&to, b)?;
        out.push(to);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zip_gives_only_skin_files() {
        let d = std::env::temp_dir().join(format!("hudzip-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let pack = |names: &[&str]| {
            let mut z = zip::ZipWriter::new(fs::File::create(d.join("a.zip")).unwrap());
            for n in names { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(b"x").unwrap() }
            z.finish().unwrap();
        };
        pack(&["PNG/w_x_tint.png", "../../w_x.ytd", "run.exe", "a/b.dll", "..\\w_x.ydr", "readme.txt"]);
        let v = unzip(&d.join("a.zip"), &d.join("o")).unwrap();
        assert_eq!(v.iter().map(|f| leaf(f)).collect::<Vec<_>>(), ["w_x_tint.png", "w_x.ytd", "w_x.ydr"]);
        assert!(v.iter().all(|f| f.parent() == Some(&d.join("o"))) && !d.join("w_x.ytd").exists());
        pack(&["a/w_x.png", "b/w_x.png"]);
        assert!(unzip(&d.join("a.zip"), &d.join("o")).is_err());
        fs::remove_dir_all(d).unwrap();
    }
}
