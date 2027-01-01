//! Пакет мода .hudmod: звичайний ZIP із manifest.json, обкладинкою та текстурами.
use crate::net::hash;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::{Read, Write}, path::{Path, PathBuf}};

pub const CATEGORIES: [&str; 5] = ["gunpack", "redux", "audio", "scope", "other"];
const MAX: u64 = 400 << 20;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Manifest {
    /// Версія формату.
    pub format: u32,
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub description: String,
    /// Основна зброя для 3D-перегляду.
    pub weapon: String,
    /// Архів від папки гри, у якому автор перевіряв мод.
    pub archive: String,
    /// Назва пака, до якого належить скін. Порожньо — мод сам по собі.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pack: String,
    /// Шлях у пакеті → SHA-256.
    pub files: BTreeMap<String, String>,
}

/// Дозволяємо лише плоскі назви у відомих папках: жодних програм, скриптів і шляхів назовні.
fn allowed(n: &str) -> bool {
    let Some((dir, f)) = n.split_once('/') else { return n == "cover.jpg" };
    let ok = !f.is_empty() && !f.starts_with('.') && f.chars().all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c));
    let f = f.to_lowercase();
    ok && (dir == "textures" && f.ends_with(".png") || dir == "files" && (f.ends_with(".ytd") || f.ends_with(".ydr")))
}
fn clean(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control() && c != '\n')
}
impl Manifest {
    pub fn check(&self) -> Result<()> {
        ensure!(self.format == 1, "мод створено новішою версією HUD+. Оновіть програму");
        ensure!((3..=64).contains(&self.id.len()) && self.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "неправильний id мода");
        ensure!(clean(&self.name, 80) && clean(&self.author, 60), "у мода має бути назва й автор");
        ensure!(self.pack.is_empty() || clean(&self.pack, 60), "неправильна назва пака");
        ensure!(self.description.chars().count() <= 2000, "опис задовгий");
        ensure!(crate::update::numbers(&self.version).is_some(), "версія мода має бути як 1.0.0");
        ensure!(CATEGORIES.contains(&self.category.as_str()), "невідома категорія мода");
        ensure!(self.weapon.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'), "неправильна назва зброї");
        let a = self.archive.replace('\\', "/");
        ensure!(!a.starts_with('/') && !a.contains(':') && !a.split('/').any(|p| p == ".."), "неправильний шлях архіву");
        ensure!(self.files.keys().any(|f| f != "cover.jpg"), "у моді немає файлів");
        for f in self.files.keys() { ensure!(allowed(f), "у моді є заборонений файл: {f}") }
        Ok(())
    }
}

/// Перевіряє пакет і розпаковує його в `dir`.
pub fn unpack(file: &Path, dir: &Path) -> Result<Manifest> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).context("не вдалося відкрити файл мода")?).context("це не мод HUD+")?;
    let mut m: Manifest = {
        let mut f = z.by_name("manifest.json").context("це не мод HUD+: немає manifest.json")?;
        ensure!(f.size() < 1 << 20, "manifest.json завеликий");
        let mut b = vec![];
        f.by_ref().take(1 << 20).read_to_end(&mut b)?;
        serde_json::from_slice(&b).context("manifest.json пошкоджено")?
    };
    m.archive = m.archive.replace('\\', "/");
    m.check()?;
    for i in 0..z.len() {
        let n = z.by_index(i)?.name().to_string();
        ensure!(n == "manifest.json" || n.ends_with('/') || m.files.contains_key(&n), "у моді є зайвий файл: {n}");
    }
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir)?;
    let mut left = MAX;
    let r = (|| {
        for (n, want) in &m.files {
            let mut b = vec![];
            z.by_name(n).with_context(|| format!("у моді бракує файлу {n}"))?.take(left + 1).read_to_end(&mut b)?;
            ensure!(b.len() as u64 <= left, "мод завеликий");
            left -= b.len() as u64;
            ensure!(&hash(&b) == want, "{n}: файл пошкоджено");
            match n.rsplit('.').next() {
                Some("jpg") => ensure!(b.starts_with(&[0xFF, 0xD8, 0xFF]) && b.len() < 3 << 20, "обкладинку пошкоджено"),
                Some(x) if x.eq_ignore_ascii_case("png") => {
                    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(&b), image::ImageFormat::Png).into_dimensions().with_context(|| format!("{n}: це не PNG"))?;
                    ensure!(w <= 8192 && h <= 8192, "{n}: завелика текстура");
                }
                // Модель не розбираємо: досить, що це ресурс .ydr для Legacy.
                Some(x) if x.eq_ignore_ascii_case("ydr") => ensure!(b.len() > 16 && &b[..4] == b"RSC7" && b[4..8] == 165u32.to_le_bytes(), "{n}: це не модель GTA V Legacy"),
                _ => { hudplus::ytd::Ytd::parse(&b).with_context(|| n.clone())?; }
            }
            fs::write(dir.join(n.rsplit('/').next().unwrap()), b)?;
        }
        fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&m)?)?;
        Ok(())
    })();
    if r.is_err() { let _ = fs::remove_dir_all(dir); }
    r.map(|_| m)
}

pub fn write(mut m: Manifest, files: &[PathBuf], cover: Option<Vec<u8>>, to: &Path) -> Result<Manifest> {
    let mut data = vec![];
    m.format = 1;
    m.files.clear();
    if let Some(c) = cover { data.push(("cover.jpg".to_string(), c)) }
    for f in files {
        let n = f.file_name().unwrap().to_string_lossy();
        data.push((format!("{}/{n}", if n.to_lowercase().ends_with(".png") { "textures" } else { "files" }), fs::read(f)?));
    }
    for (n, b) in &data { m.files.insert(n.clone(), hash(b)); }
    m.check()?;
    let tmp = to.with_extension("part");
    let mut z = zip::ZipWriter::new(fs::File::create(&tmp)?);
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("manifest.json", o)?;
    z.write_all(&serde_json::to_vec_pretty(&m)?)?;
    for (n, b) in data { z.start_file(n, o)?; z.write_all(&b)?; }
    z.finish()?.sync_all()?;
    fs::rename(tmp, to)?;
    Ok(m)
}
/// Опис пака в каталозі та у файлі .hudpack.
#[derive(Serialize, Deserialize, Clone)]
pub struct Info {
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
}
impl Info {
    pub fn check(&self) -> Result<()> {
        ensure!(clean(&self.name, 60) && clean(&self.author, 60), "у пака має бути назва й автор");
        ensure!(self.description.chars().count() <= 2000 && crate::update::numbers(&self.version).is_some(), "неправильний опис або версія пака");
        Ok(())
    }
}
/// .hudpack — ZIP із pack.json та готовими .hudmod у папці skins.
pub fn bundle(info: &Info, mods: &[PathBuf], to: &Path) -> Result<()> {
    info.check()?;
    let tmp = to.with_extension("part");
    let mut z = zip::ZipWriter::new(fs::File::create(&tmp)?);
    // Скіни всередині вже стиснуто.
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    z.start_file("pack.json", o)?;
    z.write_all(&serde_json::to_vec_pretty(info)?)?;
    for f in mods { z.start_file(format!("skins/{}", f.file_name().unwrap().to_string_lossy()), o)?; std::io::copy(&mut fs::File::open(f)?, &mut z)?; }
    z.finish()?.sync_all()?;
    Ok(fs::rename(tmp, to)?)
}
/// Дістає скіни з .hudpack у порожню папку. Кожен потім перевіряється як звичайний мод.
pub fn unbundle(file: &Path, dir: &Path) -> Result<(Info, Vec<PathBuf>)> {
    let mut z = zip::ZipArchive::new(fs::File::open(file).context("не вдалося відкрити пак")?).context("це не пак HUD+")?;
    let mut b = vec![];
    z.by_name("pack.json").context("це не пак HUD+: немає pack.json")?.take(1 << 20).read_to_end(&mut b)?;
    let info: Info = serde_json::from_slice(&b).context("pack.json пошкоджено")?;
    info.check()?;
    ensure!(z.len() <= 501, "у паку забагато скінів");
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir)?;
    let (mut out, mut left) = (vec![], 4u64 << 30);
    for i in 0..z.len() {
        let f = z.by_index(i)?;
        if f.name() == "pack.json" || f.is_dir() { continue }
        let n = f.name().strip_prefix("skins/").filter(|n| n.to_lowercase().ends_with(".hudmod") && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))).with_context(|| format!("у паку є зайвий файл: {}", f.name()))?.to_string();
        let to = dir.join(n);
        let k = std::io::copy(&mut f.take(left.min(MAX) + 1), &mut fs::File::create(&to)?)?;
        ensure!(k <= left.min(MAX), "пак завеликий");
        left -= k;
        out.push(to);
    }
    ensure!(!out.is_empty(), "у паку немає скінів");
    Ok((info, out))
}
/// Файли мода на диску: текстури, .ytd та .ydr.
pub fn contents(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).context("файли мода зникли з диска. Встановіть його знову")?.filter_map(|e| Some(e.ok()?.path())).filter(|p| ["png", "ytd", "ydr"].contains(&crate::ext(p).as_str())).collect();
    v.sort();
    if v.is_empty() { bail!("файли мода зникли з диска. Встановіть його знову") }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for ok in ["cover.jpg", "textures/w_ar_x_tint.png", "files/w_ar_x+hi.ytd", "files/w_ar_x_hi.ydr"] { assert!(allowed(ok), "{ok}") }
        for bad in ["a.png", "textures/../x.png", "textures/a/b.png", "files/x.exe", "files/x.dll", "scripts/x.ytd", "/x.png", "textures/C:x.png", "textures/.png", "files\\x.ytd", "textures/x.png.exe"] { assert!(!allowed(bad), "{bad}") }
    }
    #[test]
    fn packs() {
        let d = std::env::temp_dir().join(format!("hudbundle-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a-1.0.0.hudmod"), b"x").unwrap();
        let i = Info { name: "Пак".into(), author: "Я".into(), version: "1.0.0".into(), description: String::new() };
        bundle(&i, &[d.join("a-1.0.0.hudmod")], &d.join("p.hudpack")).unwrap();
        let (j, v) = unbundle(&d.join("p.hudpack"), &d.join("o")).unwrap();
        assert!(j.name == "Пак" && v.len() == 1 && fs::read(&v[0]).unwrap() == b"x");
        fs::write(d.join("evil.exe"), b"MZ").unwrap();
        bundle(&i, &[d.join("evil.exe")], &d.join("q.hudpack")).unwrap();
        assert!(unbundle(&d.join("q.hudpack"), &d.join("o")).is_err());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn round_trip_and_tampering() {
        let d = std::env::temp_dir().join(format!("hudpack-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        image::RgbaImage::new(8, 8).save(d.join("w_x_tint.png")).unwrap();
        let m = Manifest { id: "test-mod".into(), name: "Тест".into(), author: "Я".into(), version: "1.0.0".into(), category: "gunpack".into(), weapon: "w_x".into(), archive: "update/x.rpf".into(), ..Default::default() };
        let f = d.join("a.hudmod");
        write(m.clone(), &[d.join("w_x_tint.png")], None, &f).unwrap();
        assert_eq!(unpack(&f, &d.join("o")).unwrap().name, "Тест");
        assert!(d.join("o/w_x_tint.png").is_file());
        assert!(write(Manifest { archive: "../../x.rpf".into(), ..m.clone() }, &[d.join("w_x_tint.png")], None, &f).is_err());
        let mut z = zip::ZipWriter::new(fs::File::create(&f).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        let mut bad = Manifest { format: 1, ..m };
        bad.files.insert("textures/w_x_tint.png".into(), "0".repeat(64));
        z.start_file("manifest.json", o).unwrap();
        z.write_all(&serde_json::to_vec(&bad).unwrap()).unwrap();
        z.start_file("textures/w_x_tint.png", o).unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
        assert!(unpack(&f, &d.join("o")).is_err() && !d.join("o").exists());
        fs::remove_dir_all(d).unwrap();
    }
}
