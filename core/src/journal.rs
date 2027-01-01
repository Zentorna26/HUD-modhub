//! Журнал відкату. Старі байти й довжина файлу потрапляють на диск ДО зміни архіву,
//! тому перервана операція завжди повертається назад, а відкат відновлює файл байт у байт.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub struct Patch {
    pub offset: u64,
    pub data: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Undo {
    offset: u64,
    len: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    pub id: u32,
    pub label: String,
    old_len: u64,
    new_len: u64,
    undo: Vec<Undo>,
    pub done: bool,
}

pub struct Journal {
    archive: PathBuf,
    dir: PathBuf,
}

impl Journal {
    pub fn new(archive: &Path) -> Self {
        let mut n = archive.file_name().unwrap_or_default().to_os_string();
        n.push(".hudplus");
        Self { archive: archive.to_path_buf(), dir: archive.with_file_name(n) }
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    fn json(&self, id: u32) -> PathBuf {
        self.dir.join(format!("{id:04}.json"))
    }
    fn bin(&self, id: u32) -> PathBuf {
        self.dir.join(format!("{id:04}.bak"))
    }
    pub fn records(&self) -> Result<Vec<Record>> {
        let mut v = vec![];
        if self.dir.is_dir() {
            for e in fs::read_dir(&self.dir)? {
                let p = e?.path();
                if p.extension().is_some_and(|x| x == "json") {
                    v.push(serde_json::from_slice::<Record>(&fs::read(&p)?).with_context(|| format!("пошкоджений журнал {}", p.display()))?);
                }
            }
        }
        v.sort_by_key(|r| r.id);
        Ok(v)
    }
    /// Байти, які лежали за цим зсувом до першої зміни HUD+. None — HUD+ їх не чіпав.
    pub fn before(&self, offset: u64, len: u64) -> Result<Option<Vec<u8>>> {
        for r in self.records()? {
            let mut at = 0;
            for u in &r.undo {
                if u.offset <= offset && offset + len <= u.offset + u.len {
                    let mut f = File::open(self.bin(r.id))?;
                    let mut b = vec![0; len as usize];
                    f.seek(SeekFrom::Start(at + offset - u.offset))?;
                    f.read_exact(&mut b)?;
                    return Ok(Some(b));
                }
                at += u.len;
            }
        }
        Ok(None)
    }
    fn save(&self, r: &Record) -> Result<()> {
        let tmp = self.dir.join("record.tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(r)?)?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, self.json(r.id))?;
        Ok(())
    }
    /// Повертає архів до цілого стану, якщо попередню операцію перервало.
    pub fn recover(&self) -> Result<bool> {
        if self.marker().is_file() {
            self.wipe()?;
            return Ok(true);
        }
        match self.records()?.last() {
            Some(r) if !r.done => {
                self.undo(r)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
    /// Записує зміни. Останній елемент `patches` робить нові дані видимими для гри.
    pub fn commit(&self, label: &str, patches: &[Patch]) -> Result<u32> {
        self.commit_until(label, patches, usize::MAX)
    }
    /// `limit` потрібен лише тестам: зупиняє запис посередині, ніби вимкнули світло.
    pub fn commit_until(&self, label: &str, patches: &[Patch], limit: usize) -> Result<u32> {
        ensure!(!patches.is_empty(), "немає змін");
        fs::create_dir_all(&self.dir)?;
        let mut f = OpenOptions::new().read(true).write(true).open(&self.archive).context("архів зайнятий або недоступний для запису. Закрийте гру та OpenIV")?;
        let old_len = f.metadata()?.len();
        let new_len = patches.iter().map(|p| p.offset + p.data.len() as u64).max().unwrap().max(old_len);
        let all = self.records()?;
        let id = all.last().map_or(1, |r| r.id + 1);
        // Між нашими записами архів міняла інша програма: повертати його цілком уже не можна.
        match all.last() {
            Some(l) if self.foreign(l)? => fs::write(self.dir.join("foreign"), b"")?,
            None => { let _ = fs::remove_file(self.dir.join("foreign")); }
            _ => (),
        }
        let (mut undo, mut bak) = (vec![], File::create(self.bin(id))?);
        for p in patches {
            let end = (p.offset + p.data.len() as u64).min(old_len);
            if end > p.offset {
                let mut b = vec![0; (end - p.offset) as usize];
                f.seek(SeekFrom::Start(p.offset))?;
                f.read_exact(&mut b)?;
                bak.write_all(&b)?;
                undo.push(Undo { offset: p.offset, len: b.len() as u64 });
            }
        }
        bak.sync_all()?;
        let mut rec = Record { id, label: label.into(), old_len, new_len, undo, done: false };
        self.save(&rec)?;
        let write = |f: &mut File| -> Result<()> {
            let last = patches.len() - 1;
            for (i, p) in patches.iter().enumerate() {
                if i >= limit {
                    bail!("запис перервано");
                }
                if i == last {
                    f.sync_all()?;
                }
                f.seek(SeekFrom::Start(p.offset))?;
                f.write_all(&p.data)?;
            }
            f.sync_all()?;
            Ok(())
        };
        if let Err(e) = write(&mut f) {
            if limit == usize::MAX {
                drop(f);
                self.undo(&rec).context("не вдалося відкотити автоматично; запустіть rollback")?;
            }
            return Err(e.context("файл не змінено"));
        }
        rec.done = true;
        self.save(&rec)?;
        Ok(id)
    }
    fn undo(&self, r: &Record) -> Result<()> {
        let mut f = OpenOptions::new().read(true).write(true).open(&self.archive).context("архів зайнятий. Закрийте гру та OpenIV")?;
        let len = f.metadata()?.len();
        if r.done {
            // Повний відкат могло перервати вже після повернення довжини: тоді його можна повторити.
            ensure!(len == r.new_len || len == r.old_len && self.marker().is_file(), "архів змінила інша програма (наприклад, оновилася гра), тому старий бекап застосовувати не можна");
        }
        let mut bak = File::open(self.bin(r.id))?;
        let mut parts = vec![];
        for u in &r.undo {
            let mut b = vec![0; u.len as usize];
            bak.read_exact(&mut b)?;
            parts.push((u.offset, b));
        }
        for (o, b) in parts.iter().rev() {
            f.seek(SeekFrom::Start(*o))?;
            f.write_all(b)?;
        }
        f.set_len(r.old_len)?;
        f.sync_all()?;
        fs::remove_file(self.json(r.id))?;
        fs::remove_file(self.bin(r.id))?;
        Ok(())
    }
    fn marker(&self) -> PathBuf {
        self.dir.join("wiping")
    }
    /// Повертає архів байт у байт і прибирає всі сліди HUD+. Перерване довершує `recover`.
    pub fn wipe(&self) -> Result<()> {
        let mut going = self.marker().is_file();
        fs::create_dir_all(&self.dir)?;
        File::create(self.marker())?.sync_all()?;
        while let Some(r) = self.records()?.last() {
            if let Err(e) = self.undo(r) {
                // Після першого повернутого запису зупинятися не можна: довершимо наступного разу.
                // Інша довжина означає, що архів уже не той, і чіпати його не слід.
                let len = fs::metadata(&self.archive)?.len();
                if !going || len != r.new_len && len != r.old_len {
                    let _ = fs::remove_file(self.marker());
                }
                return Err(e);
            }
            going = true;
        }
        let _ = fs::remove_dir_all(self.dir.join("base"));
        fs::remove_file(self.marker())?;
        let _ = fs::remove_dir(&self.dir);
        Ok(())
    }
    /// Чи міняли архів після останнього запису HUD+.
    fn foreign(&self, last: &Record) -> Result<bool> {
        let t = |p: &Path| -> Result<std::time::SystemTime> { Ok(fs::metadata(p)?.modified()?) };
        Ok(fs::metadata(&self.archive)?.len() != last.new_len || t(&self.archive)? > t(&self.json(last.id))? + std::time::Duration::from_secs(2))
    }
    /// Чи всі зміни в журналі підходять під `f` і після них архіву ніхто не чіпав.
    pub fn only(&self, f: impl Fn(&str) -> bool) -> Result<bool> {
        let v = self.records()?;
        Ok(match v.last() { Some(l) => v.iter().all(|r| r.done && f(&r.label)) && !self.foreign(l)? && !self.dir.join("foreign").exists(), None => false })
    }
    pub fn rollback_last(&self) -> Result<Option<String>> {
        match self.records()?.last() {
            Some(r) => {
                self.undo(r)?;
                Ok(Some(r.label.clone()))
            }
            None => Ok(None),
        }
    }
}
