//! Приймає все, в чому приходять паки: папки, ZIP, RAR, 7z, .oiv та окремі файли гри.
//! Дістає лише файли гри. Програми та скрипти не розпаковуються ніколи.
use crate::ext;
use anyhow::{bail, ensure, Context, Result};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}};

/// Типи файлів гри, які має сенс показувати.
const GAME: [&str; 25] = ["ytd", "ydr", "ydd", "yft", "ypt", "ytyp", "ymap", "ybn", "ycd", "ymt", "ymf", "gfx", "gxt2", "awc", "rel", "dat", "xml", "meta", "txt", "ini", "cfg", "fxc", "png", "jpg", "jpeg"];
/// Самі по собі вони ще не пак.
const EXTRA: [&str; 8] = ["txt", "ini", "cfg", "xml", "meta", "png", "jpg", "jpeg"];
const PROGRAM: [&str; 13] = ["exe", "dll", "asi", "bat", "cmd", "ps1", "vbs", "js", "lua", "cs", "msi", "scr", "lnk"];
const PACKED: [&str; 4] = ["zip", "oiv", "rar", "7z"];
const MANY: usize = 20_000;

pub struct Item {
    /// Шлях усередині пака, через «/».
    pub name: String,
    pub at: PathBuf,
    /// Тимчасовий файл HUD+, який можна перемістити замість копіювання.
    pub own: bool,
}
pub struct Intake<'a> {
    dir: PathBuf,
    pub rpfs: Vec<Item>,
    pub loose: Vec<Item>,
    /// Що пропущено: назва або «назва: причина».
    pub skipped: Vec<String>,
    step: &'a dyn Fn(u8),
    next: usize,
}

enum Sort { Rpf, Loose, Packed, Program, Other }
fn sort(name: &str) -> Sort {
    let x = ext(Path::new(name));
    let x = x.as_str();
    if x == "rpf" { Sort::Rpf } else if GAME.contains(&x) { Sort::Loose } else if PACKED.contains(&x) { Sort::Packed } else if PROGRAM.contains(&x) { Sort::Program } else { Sort::Other }
}
fn leaf(n: &str) -> &str { n.rsplit('/').next().unwrap_or(n) }

/// Безпечний шлях з архіву. Шляхи назовні не приймаємо; None — службовий файл.
fn safe(raw: &str) -> Result<Option<String>> {
    let n = raw.replace('\\', "/");
    let parts: Vec<&str> = n.split('/').filter(|x| !x.is_empty() && *x != ".").collect();
    ensure!(!n.starts_with('/') && !parts.iter().any(|x| *x == ".." || x.contains(':') || x.contains('\0')), "в архіві є небезпечний шлях: {n}");
    Ok(parts.last().filter(|l| !l.starts_with('.') && parts[0] != "__MACOSX").map(|_| parts.join("/")))
}
/// Другий і наступні томи RAR: їх читає перший.
fn later_volume(name: &str) -> bool {
    let n = name.to_lowercase();
    n.strip_suffix(".rar").and_then(|s| s.rsplit_once(".part")).and_then(|(_, d)| d.parse::<u32>().ok()).is_some_and(|d| d > 1)
}

impl<'a> Intake<'a> {
    pub fn new(dir: PathBuf, step: &'a dyn Fn(u8)) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir, rpfs: vec![], loose: vec![], skipped: vec![], step, next: 0 })
    }
    pub fn has_game_files(&self) -> bool {
        !self.rpfs.is_empty() || self.loose.iter().any(|i| !EXTRA.contains(&ext(Path::new(&i.name)).as_str()) || crate::pack::visual("", &i.name))
    }
    /// `strict`: нечитабельний файл є помилкою, інакше лише потрапляє до пропущених.
    pub fn take(&mut self, p: &Path, name: &str, own: bool, depth: u32, strict: bool) -> Result<()> {
        ensure!(self.rpfs.len() + self.loose.len() < MANY, "тут понад {MANY} файлів. Виберіть папку самого пака");
        let m = fs::symlink_metadata(p).with_context(|| format!("не знайдено {name}"))?;
        if m.is_symlink() { return Ok(()) }
        if m.is_dir() {
            ensure!(depth < 24, "завелика вкладеність папок");
            let mut v: Vec<PathBuf> = fs::read_dir(p).with_context(|| format!("немає доступу до {name}"))?.filter_map(|e| Some(e.ok()?.path())).collect();
            v.sort();
            for c in v {
                let l = c.file_name().unwrap_or_default().to_string_lossy().into_owned();
                // Бекапи самого HUD+ поруч з архівами гри.
                if l.starts_with('.') || l.ends_with(".hudplus") { continue }
                self.take(&c, &format!("{name}/{l}"), own, depth + 1, false)?;
            }
            return Ok(());
        }
        let item = Item { name: name.to_string(), at: p.to_path_buf(), own };
        match sort(name) {
            Sort::Rpf => self.rpfs.push(item),
            Sort::Loose => self.loose.push(item),
            Sort::Program => self.skipped.push(leaf(name).into()),
            Sort::Packed if later_volume(name) => {}
            Sort::Packed => {
                let before = (self.rpfs.len(), self.loose.len());
                if let Err(e) = self.unpack(p, name, depth) {
                    self.rpfs.truncate(before.0);
                    self.loose.truncate(before.1);
                    if strict { return Err(e) }
                    self.skipped.push(format!("{}: {e}", leaf(name)));
                }
                if own { let _ = fs::remove_file(p); }
            }
            Sort::Other => if strict { bail!("{}: такі файли HUD+ не читає. Підійдуть папка, .rpf, .zip, .rar, .7z, .ytd, .ydr", leaf(name)) },
        }
        Ok(())
    }
    fn unpack(&mut self, p: &Path, name: &str, depth: u32) -> Result<()> {
        ensure!(depth < 24 && name.matches(".zip/").count() + name.matches(".rar/").count() + name.matches(".7z/").count() < 3, "забагато архівів один в одному");
        // Зміст буває іншим, ніж каже розширення.
        let mut h = [0; 6];
        let n = fs::File::open(p)?.read(&mut h)?;
        let got = match &h[..n] {
            [b'P', b'K', ..] => self.zip(p)?,
            [b'R', b'a', b'r', b'!', ..] => self.rar(p)?,
            [b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C] => self.seven(p)?,
            _ => bail!("файл пошкоджено або завантажено не повністю"),
        };
        for (n, f) in got { self.take(&f, &format!("{name}/{n}"), true, depth + 1, false)?; }
        Ok(())
    }
    fn temp(&mut self) -> PathBuf { self.next += 1; self.dir.join(self.next.to_string()) }
    /// Чи діставати файл. Програми одразу записує до пропущених.
    fn wanted(&mut self, n: &str) -> bool {
        match sort(n) { Sort::Other => false, Sort::Program => { self.skipped.push(leaf(n).into()); false } _ => true }
    }
    fn ready(&self, total: u64, count: usize) -> Result<()> {
        ensure!(count < MANY, "в архіві забагато файлів");
        crate::redux::room(&self.dir, total)
    }
    fn save(&self, r: &mut dyn Read, len: u64, to: &Path, name: &str, done: &mut u64, total: u64) -> Result<()> {
        let mut r = r.take(len + 1);
        let mut w = fs::File::create(to)?;
        let (mut buf, mut n) = (vec![0; 1 << 20], 0u64);
        loop {
            let k = r.read(&mut buf).with_context(|| format!("{name}: пошкоджено в архіві"))?;
            if k == 0 { break }
            w.write_all(&buf[..k])?;
            n += k as u64;
            let old = *done * 100 / total.max(1);
            *done += k as u64;
            let p = *done * 100 / total.max(1);
            if p != old { (self.step)(p.min(100) as u8) }
        }
        ensure!(n == len, "{name}: розмір не збігається з указаним в архіві");
        Ok(())
    }
    fn zip(&mut self, p: &Path) -> Result<Vec<(String, PathBuf)>> {
        let mut z = zip::ZipArchive::new(fs::File::open(p)?).context("файл пошкоджено або завантажено не повністю")?;
        let (mut v, mut total) = (vec![], 0u64);
        for i in 0..z.len() {
            let f = z.by_index_raw(i)?;
            if f.is_dir() { continue }
            let Some(n) = safe(f.name())? else { continue };
            let (len, locked) = (f.size(), f.encrypted());
            drop(f);
            if !self.wanted(&n) { continue }
            ensure!(!locked, "архів захищено паролем. Розпакуйте його й додайте папку");
            total += len;
            v.push((i, n, len));
        }
        self.ready(total, v.len())?;
        let (mut out, mut done) = (vec![], 0);
        for (i, n, len) in v {
            let to = self.temp();
            let mut f = z.by_index(i).context("цей спосіб стиснення ZIP не підтримується. Розпакуйте архів і додайте папку")?;
            self.save(&mut f, len, &to, &n, &mut done, total)?;
            out.push((n, to));
        }
        Ok(out)
    }
    fn seven(&mut self, p: &Path) -> Result<Vec<(String, PathBuf)>> {
        use sevenz_rust2::{ArchiveReader, Error, Password};
        let mut z = ArchiveReader::open(p, Password::empty()).map_err(|e| match e {
            Error::PasswordRequired | Error::MaybeBadPassword(_) => anyhow::anyhow!("архів захищено паролем. Розпакуйте його й додайте папку"),
            e => anyhow::anyhow!("не вдалося прочитати 7z: {e}"),
        })?;
        let (mut total, mut count) = (0u64, 0);
        for f in z.archive().files.iter().filter(|f| !f.is_directory()) {
            if safe(f.name())?.is_some_and(|n| !matches!(sort(&n), Sort::Other | Sort::Program)) { total += f.size(); count += 1 }
        }
        self.ready(total, count)?;
        let (mut out, mut done, mut bad) = (vec![], 0, None);
        let r = z.for_each_entries(|f, r| {
            let mut one = || -> Result<()> {
                if f.is_directory() { return Ok(()) }
                let keep = match safe(f.name())? { Some(n) if self.wanted(&n) => Some(n), _ => None };
                // Суцільний архів читається підряд, тому зайве теж проходимо.
                let Some(n) = keep else { std::io::copy(r, &mut std::io::sink())?; return Ok(()) };
                let to = self.temp();
                self.save(r, f.size(), &to, &n, &mut done, total)?;
                out.push((n, to));
                Ok(())
            };
            Ok(match one() { Ok(()) => true, Err(e) => { bad = Some(e); false } })
        });
        if let Some(e) = bad { return Err(e) }
        r.map_err(|e| match e {
            Error::PasswordRequired | Error::MaybeBadPassword(_) => anyhow::anyhow!("архів захищено паролем. Розпакуйте його й додайте папку"),
            e => anyhow::anyhow!("7z пошкоджено: {e}"),
        })?;
        Ok(out)
    }
    fn rar(&mut self, p: &Path) -> Result<Vec<(String, PathBuf)>> {
        let why = |e: unrar::error::UnrarError| {
            let t = format!("{e:?}");
            if t.contains("Password") { anyhow::anyhow!("архів захищено паролем. Розпакуйте його й додайте папку") } else if t.contains("EOpen") { anyhow::anyhow!("бракує частини RAR. Покладіть усі томи в одну папку") } else { anyhow::anyhow!("RAR пошкоджено: {e}") }
        };
        let (mut total, mut count) = (0u64, 0);
        for h in unrar::Archive::new(p).open_for_listing().map_err(why)? {
            let h = h.map_err(why)?;
            if h.is_directory() { continue }
            if safe(&h.filename.to_string_lossy())?.is_some_and(|n| !matches!(sort(&n), Sort::Other | Sort::Program)) {
                ensure!(!h.is_encrypted(), "архів захищено паролем. Розпакуйте його й додайте папку");
                total += h.unpacked_size;
                count += 1;
            }
        }
        self.ready(total, count)?;
        let (mut out, mut done) = (vec![], 0u64);
        let mut a = unrar::Archive::new(p).open_for_processing().map_err(why)?;
        while let Some(h) = a.read_header().map_err(why)? {
            let (len, dir) = (h.entry().unpacked_size, h.entry().is_directory());
            let n = if dir { None } else { safe(&h.entry().filename.to_string_lossy())?.filter(|n| self.wanted(n)) };
            let Some(n) = n else { a = h.skip().map_err(why)?; continue };
            let to = self.temp();
            a = h.extract_to(&to).map_err(why)?;
            // Посилання з архіву замість файлу не приймаємо.
            let m = fs::symlink_metadata(&to).with_context(|| format!("{n}: не вдалося розпакувати"))?;
            ensure!(m.is_file() && m.len() == len, "{n}: розмір не збігається з указаним в архіві");
            done += len;
            (self.step)((done * 100 / total.max(1)).min(100) as u8);
            out.push((n, to));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        for bad in ["../a.ytd", "a/../../b.ytd", "/etc/x.ytd", "C:\\x.ytd", "a\\..\\..\\x.ytd"] { assert!(safe(bad).is_err(), "{bad}") }
        assert_eq!(safe("Pack\\patchday8ng/./dlc.rpf").unwrap().unwrap(), "Pack/patchday8ng/dlc.rpf");
        assert!(safe("__MACOSX/a.ytd").unwrap().is_none() && safe("a/.DS_Store").unwrap().is_none());
        assert!(later_volume("x.part2.rar") && later_volume("x.part03.RAR") && !later_volume("x.part1.rar") && !later_volume("x.rar"));
    }
}
