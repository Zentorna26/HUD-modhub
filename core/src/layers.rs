//! Шари модів. Стан кожного .ytd завжди рахується заново: основа + увімкнені моди по порядку.
//! Тому мод зі середини можна вимкнути, не зачепивши інших.
use crate::{journal::Journal, rpf::{Kind, Rpf}, ytd::Ytd};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}
fn is(p: &Path, x: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(x))
}
fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}
fn leaf(e: &str) -> String {
    e.rsplit('/').next().unwrap_or(e).to_lowercase()
}

/// Основа: вміст .ytd до будь-яких змін HUD+.
#[derive(Serialize, Deserialize)]
struct Mark {
    entry: String,
    /// Що HUD+ записав востаннє. Інший вміст означає, що файл змінила інша програма.
    last: String,
}
pub struct Bases {
    dir: PathBuf,
    scope: String,
}
impl Bases {
    /// `archive` — повний шлях, разом із вкладеним архівом.
    pub fn new(r: &Rpf, archive: &Path) -> Self {
        let scope = archive.strip_prefix(&r.file).unwrap_or(Path::new("")).to_string_lossy().replace('\\', "/").to_lowercase();
        Self { dir: Journal::new(&r.file).dir().join("base"), scope }
    }
    fn file(&self, entry: &str, x: &str) -> PathBuf {
        self.dir.join(format!("{}.{x}", &sha(format!("{}|{}", self.scope, entry.to_lowercase()).as_bytes())[..24]))
    }
    /// Повертає основу. Якщо файл змінили поза HUD+, новою основою стає його теперішній вміст.
    pub fn get(&self, r: &Rpf, entry: &str) -> Result<Vec<u8>> {
        let now = r.read(r.find(entry)?)?;
        let mark = fs::read(self.file(entry, "json")).ok().and_then(|b| serde_json::from_slice::<Mark>(&b).ok());
        if mark.is_some_and(|m| m.last == sha(&now)) {
            return fs::read(self.file(entry, "ytd")).context("немає збереженого оригіналу");
        }
        fs::create_dir_all(&self.dir)?;
        let _ = fs::remove_file(self.file(entry, "json"));
        fs::write(self.file(entry, "ytd"), &now)?;
        self.wrote(entry, &now)?;
        Ok(now)
    }
    /// Те саме, що `get`, але нічого не записує: лише для перегляду.
    pub fn original(&self, r: &Rpf, entry: &str) -> Result<Vec<u8>> {
        let now = r.read(r.find(entry)?)?;
        let mark = fs::read(self.file(entry, "json")).ok().and_then(|b| serde_json::from_slice::<Mark>(&b).ok());
        Ok(match mark { Some(m) if m.last == sha(&now) => fs::read(self.file(entry, "ytd")).context("немає збереженого оригіналу")?, _ => now })
    }
    pub fn wrote(&self, entry: &str, data: &[u8]) -> Result<()> {
        Ok(fs::write(self.file(entry, "json"), serde_json::to_vec(&Mark { entry: entry.into(), last: sha(data) })?)?)
    }
    /// Чи є для файлу збережена основа, тобто чи міняли його моди або проєкти.
    pub fn tracked(&self, entry: &str) -> bool {
        self.file(entry, "json").is_file()
    }
    /// Міняє саму основу: правка редуксу лежить під модами. Повертає попередню.
    pub fn set(&self, r: &Rpf, entry: &str, data: &[u8]) -> Result<Vec<u8>> {
        let old = self.get(r, entry)?;
        fs::write(self.file(entry, "ytd"), data)?;
        Ok(old)
    }
    /// Запам'ятовує основу, яку треба повернути разом зі зміною `id`.
    pub fn keep(&self, entry: &str, id: u32, old: &[u8]) -> Result<()> {
        Ok(fs::write(self.file(entry, &format!("{id}.prev")), old)?)
    }
    /// Після скасування останньої зміни архів знову містить старіший вміст від HUD+.
    pub fn resync(&self, r: &Rpf) -> Result<()> {
        for e in r.entries().iter().filter(|e| self.file(&e.path, "json").is_file()) {
            self.wrote(&e.path, &r.read(e)?)?;
        }
        Ok(())
    }
}
/// Якщо в архіві вже нема нічого від HUD+, повертає його байт у байт: старі зміни не займають місця на диску.
/// `mine`: які записи журналу можна прибрати.
pub fn tidy(file: &Path, mine: impl Fn(&str) -> bool) -> Result<bool> {
    let j = Journal::new(file);
    if !j.only(mine)? { return Ok(false) }
    let d = j.dir().join("base");
    if fs::read_dir(&d)?.any(|e| e.is_ok_and(|e| is(&e.path(), "prev"))) { return Ok(false) }
    // Кожен файл, який HUD+ міняв, має збігатися зі своїм оригіналом.
    let left = |r: &Rpf, p: &Path| -> Result<usize> {
        let b = Bases::new(r, p);
        let mut n = 0;
        for e in r.entries().iter().filter(|e| b.tracked(&e.path)) { if r.read(e)? != fs::read(b.file(&e.path, "ytd"))? { return Ok(usize::MAX) } n += 1 }
        Ok(n)
    };
    let top = Rpf::open(file)?;
    let mut n = left(&top, file)?;
    for e in top.inner() { let p = file.join(&e.path); if let Ok(r) = Rpf::open(&p) { n = n.saturating_add(left(&r, &p)?) } }
    // Незнайдений запис означає, що архів уже не той: не чіпаємо.
    if n != fs::read_dir(&d)?.filter(|e| e.as_ref().is_ok_and(|e| is(&e.path(), "json"))).count() { return Ok(false) }
    drop(top);
    j.wipe()?;
    Ok(true)
}
/// Повертає основи, які змінив запис журналу `id`.
pub fn undo(file: &Path, id: u32) -> Result<()> {
    let Ok(d) = fs::read_dir(Journal::new(file).dir().join("base")) else { return Ok(()) };
    let end = format!(".{id}.prev");
    for p in d.filter_map(|e| Some(e.ok()?.path())) {
        if let Some(n) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(&end)) { fs::rename(&p, p.with_file_name(format!("{n}.ytd")))? }
    }
    Ok(())
}
/// Забуває всі основи архіву. Викликається після повного відкату.
pub fn forget(file: &Path) {
    let _ = fs::remove_dir_all(Journal::new(file).dir().join("base"));
}

/// Файл шару. `entry` — точне місце в архіві: його мають розділи редуксу, бо однакові назви там трапляються в різних папках.
/// Скіни зброї місця не мають, їх шукаємо за назвою.
#[derive(Clone, Debug)]
pub struct File { pub path: PathBuf, pub entry: Option<String> }
impl From<PathBuf> for File { fn from(path: PathBuf) -> Self { Self { path, entry: None } } }
impl File {
    /// Чи замінює цей файл запис архіву цілком.
    fn whole(&self, entry: &str) -> bool {
        match &self.entry {
            Some(e) => e.eq_ignore_ascii_case(entry),
            None => (is(&self.path, "ytd") || is(&self.path, "ydr")) && self.path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == leaf(entry)),
        }
    }
    fn png(&self) -> bool { self.entry.is_none() && is(&self.path, "png") }
}
/// Позначка «увесь файл» серед назв текстур.
pub const ALL: &str = "*";
/// Чи перетинаються зміни одного запису архіву.
pub fn clash(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool { a.contains(ALL) || b.contains(ALL) || !a.is_disjoint(b) }

/// Що змінює набір файлів: запис архіву → назви текстур (для моделі один запис «модель», для розділу редуксу — ALL).
pub fn targets<F: Clone + Into<File>>(r: &Rpf, files: &[F]) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let files: Vec<File> = files.iter().cloned().map(Into::into).collect();
    let pngs: Vec<String> = files.iter().filter(|f| f.png()).map(|f| stem(&f.path)).collect();
    let exact: BTreeSet<String> = files.iter().filter_map(|f| f.entry.as_ref()).map(|e| e.to_lowercase()).collect();
    let loose: Vec<&File> = files.iter().filter(|f| f.entry.is_none() && !f.png()).collect();
    let mut out = BTreeMap::new();
    for e in r.entries().iter().filter(|e| !matches!(e.kind, Kind::Dir { .. })) {
        if exact.contains(&e.path.to_lowercase()) { out.insert(e.path.clone(), BTreeSet::from([ALL.to_string()])); continue }
        if !matches!(e.kind, Kind::Res { .. }) { continue }
        let l = leaf(&e.path);
        let whole = loose.iter().any(|f| f.whole(&e.path));
        if !l.ends_with(".ytd") { if whole { out.insert(e.path.clone(), BTreeSet::from(["модель".to_string()])); } continue }
        let base = l.trim_end_matches(".ytd").trim_end_matches("+hi").trim_end_matches(|c: char| c.is_ascii_digit());
        if !whole && !pngs.iter().any(|n| n.starts_with(base)) { continue }
        let y = Ytd::parse(&r.read(e)?).with_context(|| e.path.clone())?;
        let t: BTreeSet<String> = y.textures.iter().map(|t| t.name.to_lowercase()).filter(|n| whole || pngs.contains(n)).collect();
        if !t.is_empty() { out.insert(e.path.clone(), t); }
    }
    Ok(out)
}

/// Рахує новий вміст для `entries`. Пізніші шари перекривають попередні.
pub fn compose<F: Clone + Into<File>>(r: &Rpf, b: &Bases, entries: &BTreeSet<String>, layers: &[Vec<F>]) -> Result<Vec<(String, Vec<u8>)>> {
    let layers: Vec<Vec<File>> = layers.iter().map(|l| l.iter().cloned().map(Into::into).collect()).collect();
    let mut out = vec![];
    for entry in entries {
        let mut x = b.get(r, entry)?;
        let mut set: HashMap<String, &PathBuf> = HashMap::new();
        for l in &layers {
            if let Some(f) = l.iter().find(|f| f.whole(entry)) {
                x = fs::read(&f.path)?;
                set.clear();
            }
            if entry.to_lowercase().ends_with(".ytd") { set.extend(l.iter().filter(|f| f.png()).map(|f| (stem(&f.path), &f.path))); }
        }
        // Текстури інтерфейсу бувають у форматах, яких HUD+ не розбирає: без PNG зверху це й не потрібно.
        if !set.is_empty() {
            let mut y = Ytd::parse(&x).with_context(|| entry.clone())?;
            let names: Vec<String> = y.textures.iter().map(|t| t.name.clone()).collect();
            let mut changed = false;
            for n in names {
                if let Some(p) = set.get(&n.to_lowercase()) {
                    y.set(&n, &image::open(p).with_context(|| format!("не вдалося прочитати {}", p.display()))?.to_rgba8())?;
                    changed = true;
                }
            }
            if changed { x = y.pack()? }
        }
        if r.read(r.find(entry)?)? != x { out.push((entry.clone(), x)) }
    }
    Ok(out)
}
