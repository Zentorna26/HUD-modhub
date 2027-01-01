//! RPF7. Зміст може бути відкритим (OPEN, NONE) або зашифрованим (NG, AES).
//! Після зміни зашифрований архів стає OPEN, так само як після збереження в OpenIV.
//! Підтримує вкладені архіви: dlc.rpf/x64/models/cdimages/weapons.rpf/файл.ytd
use crate::{journal::{Journal, Patch}, keys};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::fs::File;
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const BLOCK: u64 = 512;
const DIR: u32 = 0x7FFF_FF00;
const OPEN: u32 = 0x4E45_504F;
const AES: u32 = 0x0FFF_FFF9;
const RSC7: &[u8; 4] = b"RSC7";
const MAX_RES: usize = 0xFF_FFFF;

fn up(v: u64) -> u64 {
    v.div_ceil(BLOCK) * BLOCK
}
fn u32at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Dir { first: u32, count: u32 },
    /// Звичайний файл: size = 0 означає, що дані не стиснуто.
    Bin { plain: u32, enc: u32 },
    Res { sys: u32, gfx: u32 },
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    index: usize,
    /// Зсув і розмір від початку свого архіву.
    off: u64,
    pub size: u64,
    packed: bool,
}
impl Entry {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

struct Level {
    base: u64,
    toc_end: u64,
    entries: Vec<Entry>,
    enc: u32,
    /// Розшифровані заголовок і зміст.
    toc: Vec<u8>,
}

pub struct Rpf {
    pub file: PathBuf,
    levels: Vec<Level>,
    /// Індекс вкладеного архіву в записах попереднього рівня.
    chain: Vec<usize>,
}

fn read_at(f: &mut File, off: u64, len: usize) -> Result<Vec<u8>> {
    let mut b = vec![0; len];
    f.seek(SeekFrom::Start(off))?;
    f.read_exact(&mut b).context("архів обірваний")?;
    Ok(b)
}

fn level(f: &mut File, base: u64, limit: u64, file: &str) -> Result<Level> {
    let h = read_at(f, base, 16)?;
    ensure!(&h[..4] == b"7FPR", "це не архів GTA V (RPF7)");
    // Старші біти довжини назв: зсув для архівів, де назв понад 64 КБ.
    let (n, names_len, shift, enc) = (u32at(&h, 4) as usize, (u32at(&h, 8) & 0x0FFF_FFFF) as usize, (u32at(&h, 8) >> 28) & 7, u32at(&h, 12));
    ensure!(n > 0 && (n as u64) * 16 + names_len as u64 <= limit, "пошкоджений зміст архіву");
    let mut toc = read_at(f, base + 16, n * 16 + names_len)?;
    // Перший запис завжди коренева папка: за ним видно, чи зміст читабельний.
    let root = |b: &[u8]| u32at(b, 4) == DIR && (u32at(b, 8) as u64 + u32at(b, 12) as u64) <= n as u64;
    // Позначку шифрування інші програми іноді лишають неправильною, тому дивимося на сам зміст.
    if !root(&toc) {
        let (rows, names) = toc.split_at_mut(n * 16);
        let done = keys::with(|k| {
            let test = |f: &dyn Fn(&mut [u8])| { let mut b = rows[..16].to_vec(); f(&mut b); root(&b) };
            // Ключ залежить від назви й розміру. Якщо файл перейменували або дописали, підходить інший зі ста одного.
            let first = keys::Keys::ng_index(file, limit as u32);
            if let Some(i) = std::iter::once(first).chain(0..101).find(|i| test(&|b| k.ng_with(b, *i))) { for p in [rows, names] { k.ng_with(p, i) } return true }
            if test(&|b| k.aes(b)) { for p in [rows, names] { k.aes(p) } return true }
            false
        });
        ensure!(done.context("зміст архіву зашифровано, а ключі з GTA5.exe ще не прочитано. Вкажіть папку гри в налаштуваннях або один раз збережіть архів через OpenIV")?, "зміст архіву пошкоджено або зашифровано невідомим способом (тип {enc:08X})");
    }
    let (rows, names) = toc.split_at(n * 16);
    let name = |o: usize| -> Result<String> {
        let s = names.get(o..).context("пошкоджена назва")?;
        let e = s.iter().position(|c| *c == 0).context("пошкоджена назва")?;
        Ok(String::from_utf8_lossy(&s[..e]).into_owned())
    };
    // Один зіпсований запис не має ховати решту архіву.
    let name = |i: usize, o: usize| name(o).unwrap_or_else(|_| format!("невідомий_{i}"));
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        let r = &rows[i * 16..i * 16 + 16];
        let (a, b) = (u32at(r, 8), u32at(r, 12));
        if u32at(r, 4) == DIR {
            entries.push(Entry { path: name(i, (u32at(r, 0) as usize) << shift), kind: Kind::Dir { first: a, count: b }, index: i, off: 0, size: 0, packed: false });
            continue;
        }
        let q = u64::from_le_bytes(r[..8].try_into().unwrap());
        let off = ((q >> 40) & 0x7F_FFFF) * BLOCK;
        let mut size = (q >> 16) & 0xFF_FFFF;
        let kind = if q >> 63 == 1 { Kind::Res { sys: a, gfx: b } } else { Kind::Bin { plain: a, enc: b } };
        let packed = matches!(kind, Kind::Bin { .. }) && size > 0;
        if let (Kind::Bin { plain, .. }, 0) = (&kind, size) {
            size = *plain as u64;
        }
        if matches!(kind, Kind::Res { .. }) && size == MAX_RES as u64 {
            // Великі ресурси тримають справжній розмір у власному заголовку.
            if let Ok(h) = read_at(f, base + off, 16) { size = h[7] as u64 | (h[14] as u64) << 8 | (h[5] as u64) << 16 | (h[2] as u64) << 24; }
        }
        entries.push(Entry { path: name(i, ((q & 0xFFFF) as usize) << shift), kind, index: i, off, size, packed });
    }
    // Повні шляхи.
    let mut stack = vec![(0usize, String::new())];
    let mut seen = 0;
    while let Some((i, prefix)) = stack.pop() {
        seen += 1;
        ensure!(seen <= n, "пошкоджене дерево папок");
        let Kind::Dir { first, count } = entries[i].kind else { bail!("пошкоджене дерево папок") };
        for c in first as usize..first as usize + count as usize {
            let Some(e) = entries.get_mut(c) else { break };
            e.path = format!("{prefix}{}", e.path);
            if matches!(e.kind, Kind::Dir { .. }) {
                stack.push((c, format!("{}/", e.path)));
            }
        }
    }
    let mut whole = h;
    whole[12..16].copy_from_slice(&OPEN.to_le_bytes());
    whole.extend_from_slice(&toc);
    Ok(Level { base, toc_end: up(whole.len() as u64), entries, enc, toc: whole })
}

impl Rpf {
    /// Спершу завершує відкат, якщо попередній запис перервало, бо зміст міг лишитися нечитабельним.
    pub fn open_safe(path: &Path) -> Result<Self> {
        if let Some(f) = path.ancestors().find(|p| p.is_file()) { Journal::new(f).recover()?; }
        Self::open(path)
    }
    /// Відкриває архів. У шляху можуть бути вкладені архіви.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = PathBuf::new();
        let mut rest = vec![];
        for c in path.components() {
            if file.is_file() { rest.push(c.as_os_str().to_string_lossy().into_owned()) } else { file.push(c) }
        }
        let mut f = File::open(&file).with_context(|| format!("не знайдено {}", file.display()))?;
        let len = f.metadata()?.len();
        let name = |p: &str| p.rsplit('/').next().unwrap_or_default().to_string();
        let mut levels = vec![level(&mut f, 0, len, &name(&file.file_name().unwrap_or_default().to_string_lossy()))?];
        let (mut chain, mut cur) = (vec![], String::new());
        for part in rest {
            if !cur.is_empty() { cur.push('/') }
            cur += &part;
            if !part.to_lowercase().ends_with(".rpf") { continue }
            let l = levels.last().unwrap();
            let e = l.entries.iter().find(|e| e.path.eq_ignore_ascii_case(&cur)).with_context(|| format!("в архіві немає {cur}"))?;
            let Kind::Bin { plain, .. } = e.kind else { bail!("{cur} не є архівом") };
            ensure!(!e.packed, "архів стиснуто. Під час додавання HUD+ дістає такі архіви окремим записом");
            let _ = plain;
            let (i, base, size) = (e.index, l.base + e.off, e.size);
            let n = name(&e.path);
            levels.push(level(&mut f, base, size, &n)?);
            chain.push(i);
            cur.clear();
        }
        ensure!(cur.is_empty(), "у архіві немає вкладеного архіву {cur}");
        Ok(Self { file, levels, chain })
    }
    /// Чи був зміст цього архіву або його обгортки зашифрований.
    pub fn encrypted(&self) -> bool {
        self.levels.iter().any(|l| l.enc != OPEN && l.enc != 0)
    }
    /// Чи лежить тут те, що видала Rockstar. Її архіви зашифровані, а OpenIV та інші програми
    /// після першої ж заміни зберігають їх відкритими. Власні зміни HUD+ видно в журналі.
    pub fn factory(&self) -> bool {
        let shut = |e: u32| e != OPEN && e != 0;
        let j = Journal::new(&self.file);
        let ours = j.records().is_ok_and(|r| !r.is_empty());
        let first = j.before(12, 4).ok().flatten().map_or(self.levels[0].enc, |b| u32at(&b, 0));
        shut(first) && (ours || self.levels.iter().all(|l| shut(l.enc)))
    }
    pub fn entries(&self) -> &[Entry] {
        &self.levels.last().unwrap().entries
    }
    /// Нестиснуті вкладені архіви цього рівня.
    pub fn inner(&self) -> impl Iterator<Item = &Entry> {
        self.entries().iter().filter(|e| e.path.to_lowercase().ends_with(".rpf") && matches!(e.kind, Kind::Bin { .. }) && !e.packed)
    }
    pub fn find(&self, name: &str) -> Result<&Entry> {
        self.entries().iter().find(|e| e.path.eq_ignore_ascii_case(name)).with_context(|| format!("в архіві немає файлу {name}"))
    }
    /// Читає файл: звичайні розшифровує й розпаковує. Ресурси повертаються з правильним заголовком RSC7, як після експорту з OpenIV.
    pub fn read(&self, e: &Entry) -> Result<Vec<u8>> {
        let mut f = File::open(&self.file)?;
        let mut b = read_at(&mut f, self.levels.last().unwrap().base + e.off, e.size as usize)?;
        match e.kind {
            Kind::Res { sys, gfx } => {
                ensure!(b.len() > 16, "порожній ресурс");
                if &b[..4] != RSC7 {
                    let ver = ((sys >> 28) << 4) | (gfx >> 28);
                    b[..4].copy_from_slice(RSC7);
                    b[4..8].copy_from_slice(&ver.to_le_bytes());
                }
                b[8..12].copy_from_slice(&sys.to_le_bytes());
                b[12..16].copy_from_slice(&gfx.to_le_bytes());
            }
            Kind::Bin { plain, enc } => {
                if enc != 0 {
                    // Ключ окремого файлу залежить від його назви та розпакованого розміру.
                    let aes = self.levels.last().unwrap().enc == AES;
                    keys::with(|k| if aes { k.aes(&mut b) } else { k.ng(&mut b, e.name(), plain) }).context("файл зашифровано, а ключі ще не прочитано. Вкажіть папку гри в налаштуваннях")?;
                }
                if e.packed {
                    let mut out = Vec::with_capacity(plain as usize);
                    DeflateDecoder::new(&b[..]).take(plain as u64 + 1).read_to_end(&mut out).context("не вдалося розпакувати файл")?;
                    ensure!(out.len() == plain as usize, "файл в архіві пошкоджено");
                    b = out;
                }
            }
            Kind::Dir { .. } => bail!("це папка"),
        }
        Ok(b)
    }
    /// Вільне місце на рівні `l`: дірки, що лишаються після попередніх замін.
    fn gap(&self, l: usize, need: u64, end: u64) -> Option<u64> {
        let lv = &self.levels[l];
        let mut used: Vec<_> = lv.entries.iter().filter(|e| !matches!(e.kind, Kind::Dir { .. }) && e.off < end).map(|e| (e.off, up(e.off + e.size))).collect();
        used.sort();
        let mut p = lv.toc_end;
        for (a, b) in used {
            if a >= p + need { return Some(p) }
            p = p.max(b);
        }
        (end >= p + need).then_some(p)
    }
    /// Готує заміну кількох файлів, не чіпаючи архів.
    pub fn plan(&self, items: &[(String, Vec<u8>)]) -> Result<Vec<Patch>> {
        let last = self.levels.len() - 1;
        let lv = &self.levels[last];
        let file_len = std::fs::metadata(&self.file)?.len();
        let (inner_len, parent) = match self.chain.last() {
            Some(i) => { let e = &self.levels[last - 1].entries[*i]; (e.size, Some(e)) }
            None => (file_len, None),
        };
        // Окремі файли в AES-архіві після зміни типу стали б нечитабельними для гри.
        ensure!(!self.levels.iter().any(|l| l.enc == AES && l.entries.iter().any(|e| matches!(e.kind, Kind::Bin { enc, .. } if enc != 0))), "цей старий тип архіву HUD+ змінювати не вміє");
        ensure!(self.levels.len() <= 2, "у цьому архіві зміни поки не підтримуються: він лежить надто глибоко. Поставте скін у гру або зробіть із нього проєкт у файлі гри");
        // Дані в тому вигляді, в якому вони лежатимуть в архіві: (рядок запису, вміст, чи стиснуто).
        let mut ready = vec![];
        for (name, d) in items {
            let e = self.find(name)?;
            match e.kind {
                Kind::Res { .. } => {
                    ensure!(d.len() > 16 && &d[..4] == RSC7, "{name}: файл пошкоджено, немає заголовка RSC7");
                    ensure!(d.len() < MAX_RES, "{name}: файл завеликий (понад 16 МБ)");
                    ready.push((e, d.clone(), false));
                }
                Kind::Bin { .. } => {
                    ensure!(!name.to_lowercase().ends_with(".rpf"), "{name}: вкладений архів цілком замінити не можна, міняйте файли в ньому");
                    ensure!(!d.is_empty() && d.len() < u32::MAX as usize, "{name}: неправильний розмір файлу");
                    // Нестиснуті файли гра читає напряму, тому такими й лишаємо.
                    let z = if e.packed { let mut z = DeflateEncoder::new(vec![], Compression::best()); z.write_all(d)?; z.finish()? } else { vec![] };
                    let packed = !z.is_empty() && z.len() < d.len() && z.len() < MAX_RES;
                    ready.push((e, if packed { z } else { d.clone() }, packed));
                }
                Kind::Dir { .. } => bail!("{name}: це папка"),
            }
        }
        let total: u64 = ready.iter().map(|(_, d, _)| up(d.len() as u64)).sum();
        let (mut data, mut rows) = (vec![], vec![]);
        // Одне місце для всіх файлів: дірка або кінець архіву.
        let start = self.gap(last, total, inner_len).unwrap_or_else(|| up(inner_len));
        let grown = (start + total).max(inner_len);
        let mut at = start;
        for ((e, d, packed), (_, src)) in ready.into_iter().zip(items) {
            ensure!(at / BLOCK < 0x7F_FFFF, "архів завеликий (понад 4 ГБ)");
            let len = d.len() as u64;
            let old = &lv.toc[16 + e.index * 16..][..16];
            let name = u64::from_le_bytes(old[..8].try_into().unwrap()) & 0xFFFF;
            let mut row;
            if matches!(e.kind, Kind::Res { .. }) {
                row = (name | len << 16 | (at / BLOCK) << 40 | 1 << 63).to_le_bytes().to_vec();
                row.extend_from_slice(&d[8..16]);
            } else {
                row = (name | if packed { len << 16 } else { 0 } | (at / BLOCK) << 40).to_le_bytes().to_vec();
                row.extend_from_slice(&(src.len() as u32).to_le_bytes());
                row.extend_from_slice(&0u32.to_le_bytes());
            }
            let mut padded = d;
            padded.resize(up(len) as usize, 0);
            rows.push((e.index as u64, row));
            data.push((at, padded));
            at += up(len);
        }
        let mut out = vec![];
        let mut base = lv.base;
        let mut outer_row = None;
        if let (Some(p), true) = (parent, grown > inner_len) {
            let outer = &self.levels[last - 1];
            // Чи є одразу за вкладеним архівом вільне місце для росту?
            let next = outer.entries.iter().filter(|e| !matches!(e.kind, Kind::Dir { .. }) && e.off > p.off && e.off < file_len).map(|e| e.off).min();
            let room = next.map_or(true, |n| up(p.off + grown) <= n);
            ensure!(grown <= u32::MAX as u64, "вкладений архів завеликий");
            let new_off = if room { p.off } else { up(file_len - outer.base) };
            if !room {
                let mut f = File::open(&self.file)?;
                let mut copy = read_at(&mut f, base, inner_len as usize)?;
                copy.resize(up(inner_len) as usize, 0);
                base = outer.base + new_off;
                out.push(Patch { offset: base, data: copy });
            }
            ensure!(new_off / BLOCK < 0x7F_FFFF, "архів завеликий (понад 4 ГБ)");
            let ro = outer.base + 16 + p.index as u64 * 16;
            let old = outer.toc[16 + p.index * 16..][..16].to_vec();
            let q = u64::from_le_bytes(old[..8].try_into().unwrap());
            let mut row = ((q & 0xFF_FFFF_FFFF) | (new_off / BLOCK) << 40).to_le_bytes().to_vec();
            row.extend_from_slice(&(grown as u32).to_le_bytes());
            row.extend_from_slice(&old[12..16]);
            outer_row = Some(Patch { offset: ro, data: row });
        }
        out.extend(data.into_iter().map(|(o, data)| Patch { offset: base + o, data }));
        let inner = rows.into_iter().map(|(i, data)| Patch { offset: base + 16 + i * 16, data });
        // Якщо зміст був зашифрований, записуємо його весь відкритим.
        let commit = |l: &Level, at: u64, rows: Vec<Patch>| -> Vec<Patch> {
            if l.enc == OPEN || l.enc == 0 { return rows }
            let mut toc = l.toc.clone();
            for p in rows { let o = (p.offset - at) as usize; toc[o..o + p.data.len()].copy_from_slice(&p.data) }
            vec![Patch { offset: at, data: toc }]
        };
        out.extend(commit(lv, base, inner.collect()));
        if last > 0 { out.extend(commit(&self.levels[last - 1], self.levels[last - 1].base, outer_row.into_iter().collect())) }
        Ok(out)
    }
    pub fn replace(&self, label: &str, items: &[(String, Vec<u8>)]) -> Result<u32> {
        let j = Journal::new(&self.file);
        let id = j.commit(label, &self.plan(items)?)?;
        // Перечитуємо архів і звіряємо байти. Якщо щось не так, повертаємо як було.
        let check = || -> Result<()> {
            let mut p = self.file.clone();
            for (l, i) in self.chain.iter().enumerate() {
                p.push(&self.levels[l].entries[*i].path);
            }
            let r = Rpf::open(&p)?;
            for (n, d) in items {
                ensure!(&r.read(r.find(n)?)? == d, "{n}: після запису вміст не збігається");
            }
            Ok(())
        };
        if let Err(e) = check() {
            j.rollback_last()?;
            return Err(e.context("перевірка не пройшла, архів повернуто до попереднього стану"));
        }
        Ok(id)
    }
}

/// Складає окремі файли у відкритий архів, щоб переглядати їх так само, як решту.
/// Архів призначений лише для бібліотеки HUD+, у гру цілком він не потрапляє.
pub fn build(files: &[(String, PathBuf)], to: &Path) -> Result<()> {
    enum Node<'a> { Dir(BTreeMap<String, Node<'a>>), File(&'a Path) }
    let mut root = BTreeMap::new();
    for (name, p) in files {
        let mut d = &mut root;
        let (dirs, leaf) = name.rsplit_once('/').unwrap_or(("", name));
        for x in dirs.split('/').filter(|x| !x.is_empty()) {
            d = match d.entry(x.to_string()).or_insert_with(|| Node::Dir(BTreeMap::new())) { Node::Dir(d) => d, Node::File(_) => bail!("{name}: файл і папка мають однакову назву") };
        }
        d.insert(leaf.to_string(), Node::File(p));
    }
    // Записи папки мають іти підряд, тому обходимо дерево в ширину.
    let root = Node::Dir(root);
    let mut flat: Vec<(&str, &Node, u32)> = vec![("", &root, 0)];
    let mut i = 0;
    while i < flat.len() {
        if let Node::Dir(d) = flat[i].1 { flat[i].2 = flat.len() as u32; flat.extend(d.iter().map(|(n, x)| (n.as_str(), x, 0))) }
        i += 1;
    }
    let (mut names, mut at) = (vec![0u8], BTreeMap::from([("", 0u64)]));
    for (n, ..) in &flat { if !at.contains_key(n) { at.insert(n, names.len() as u64); names.extend(n.as_bytes()); names.push(0) } }
    ensure!(names.len() < 0xFFFF, "забагато файлів для одного архіву");
    let head = up((16 + flat.len() * 16 + names.len()) as u64);
    let mut f = File::create(to)?;
    f.set_len(head)?;
    f.seek(SeekFrom::Start(head))?;
    let (mut rows, mut off) = (vec![], head);
    for (n, x, first) in &flat {
        match x {
            Node::Dir(d) => for v in [at[n] as u32, DIR, *first, d.len() as u32] { rows.extend(v.to_le_bytes()) },
            Node::File(p) => {
                let mut b = std::fs::read(p)?;
                let len = b.len() as u64;
                ensure!(len < u32::MAX as u64 && off / BLOCK < 0x7F_FFFF, "файли завеликі для одного архіву");
                if len > 16 && &b[..4] == RSC7 {
                    rows.extend((at[n] | len.min(MAX_RES as u64) << 16 | (off / BLOCK) << 40 | 1 << 63).to_le_bytes());
                    rows.extend(&b[8..16]);
                    if len >= MAX_RES as u64 { (b[7], b[14], b[5], b[2]) = (len as u8, (len >> 8) as u8, (len >> 16) as u8, (len >> 24) as u8) }
                } else {
                    rows.extend((at[n] | (off / BLOCK) << 40).to_le_bytes());
                    rows.extend((len as u32).to_le_bytes());
                    rows.extend(0u32.to_le_bytes());
                }
                b.resize(up(len) as usize, 0);
                f.write_all(&b)?;
                off += b.len() as u64;
            }
        }
    }
    f.seek(SeekFrom::Start(0))?;
    f.write_all(b"7FPR")?;
    for v in [flat.len() as u32, names.len() as u32, OPEN] { f.write_all(&v.to_le_bytes())? }
    f.write_all(&rows)?;
    f.write_all(&names)?;
    Ok(f.sync_all()?)
}
