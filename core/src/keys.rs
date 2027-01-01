//! Читання зашифрованого змісту архівів GTA V Legacy.
//! Ключів у програмі немає: вона знаходить їх за контрольними сумами у файлі GTA5.exe з гри користувача.
//! Запущену гру та її пам'ять не чіпаємо.
use aes::{cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit}, Aes256};
use anyhow::{ensure, Context, Result};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{atomic::{AtomicUsize, Ordering}, Mutex, RwLock};

const KEY: usize = 272;
const TABLE: usize = 1024;
pub const SIZE: usize = 32 + KEY * 101 + TABLE * 272;
static KEY_HASHES: [[u8; 20]; 101] = include!("ng_key_hashes.in");
static TABLE_HASHES: [[u8; 20]; 272] = include!("ng_table_hashes.in");
static AES_HASH: [u8; 20] = [0xA0, 0x79, 0x61, 0x28, 0xA7, 0x75, 0x72, 0x0A, 0xC2, 0x04, 0xD9, 0x81, 0x9F, 0x68, 0xC1, 0x72, 0xE3, 0x95, 0x2C, 0x6D];

pub struct Keys {
    aes: [u8; 32],
    ng: Vec<u32>,
    tables: Vec<u32>,
}
static LOADED: RwLock<Option<Keys>> = RwLock::new(None);

/// Робить ключі доступними для `Rpf::open`.
pub fn set(k: Keys) {
    *LOADED.write().unwrap() = Some(k);
}
pub fn ready() -> bool {
    LOADED.read().unwrap().is_some()
}
pub(crate) fn with<T>(f: impl FnOnce(&Keys) -> T) -> Option<T> {
    LOADED.read().unwrap().as_ref().map(f)
}

fn sha(b: &[u8]) -> [u8; 20] {
    Sha1::digest(b).into()
}
fn words(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

/// Шукає в `data` шматки довжиною `len` з потрібними сумами.
fn search(data: &[u8], hashes: &[[u8; 20]], len: usize, step: usize) -> Vec<Option<Vec<u8>>> {
    let want: HashMap<[u8; 20], usize> = hashes.iter().enumerate().map(|(i, h)| (*h, i)).collect();
    let out = Mutex::new(vec![None; hashes.len()]);
    let (found, next) = (AtomicUsize::new(0), AtomicUsize::new(0));
    const CHUNK: usize = 1 << 16;
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let a = next.fetch_add(CHUNK, Ordering::Relaxed);
                if a + len > data.len() || found.load(Ordering::Relaxed) == want.len() { break }
                let mut i = a;
                while i < a + CHUNK && i + len <= data.len() {
                    let w = &data[i..i + len];
                    // Ключі випадкові, тож порожні ділянки файлу пропускаємо.
                    if w[..8] != [0; 8] && w[..8] != [0xCC; 8] {
                        if let Some(k) = want.get(&sha(w)) {
                            let mut o = out.lock().unwrap();
                            if o[*k].is_none() { o[*k] = Some(w.to_vec()); found.fetch_add(1, Ordering::Relaxed); }
                        }
                    }
                    i += step;
                }
            });
        }
    });
    out.into_inner().unwrap()
}

impl Keys {
    /// Файл ключів, збережений `to_bytes`. Суми перевіряються знову.
    pub fn from_bytes(b: &[u8]) -> Result<Self> {
        ensure!(b.len() == SIZE, "файл ключів пошкоджено");
        let (aes, r) = b.split_at(32);
        let (ng, tables) = r.split_at(KEY * 101);
        let ok = sha(aes) == AES_HASH && ng.chunks(KEY).zip(&KEY_HASHES).all(|(a, h)| &sha(a) == h) && tables.chunks(TABLE).zip(&TABLE_HASHES).all(|(a, h)| &sha(a) == h);
        ensure!(ok, "файл ключів пошкоджено");
        Ok(Self::raw(aes, ng, tables))
    }
    /// Без перевірки сум. Потрібно лише тестам.
    #[doc(hidden)]
    pub fn raw(aes: &[u8], ng: &[u8], tables: &[u8]) -> Self {
        Self { aes: aes.try_into().unwrap(), ng: words(ng), tables: words(tables) }
    }
    /// Знаходить ключі у GTA5.exe. Повертає їх у вигляді для `from_bytes`.
    pub fn extract(exe: &Path) -> Result<Vec<u8>> {
        let data = std::fs::read(exe).with_context(|| format!("не вдалося прочитати {}", exe.display()))?;
        Self::find(&data, &AES_HASH, &KEY_HASHES, &TABLE_HASHES).context("у цій версії GTA5.exe не знайдено ключів архівів")
    }
    #[doc(hidden)]
    pub fn find(data: &[u8], aes: &[u8; 20], keys: &[[u8; 20]], tables: &[[u8; 20]]) -> Option<Vec<u8>> {
        let all = |h: &[[u8; 20]], len: usize| -> Option<Vec<u8>> {
            // Спершу швидко за вирівняними адресами, потім повільно за всіма.
            for step in [8, 1] {
                let v = search(data, h, len, step);
                if v.iter().all(Option::is_some) { return Some(v.into_iter().flatten().flatten().collect()) }
            }
            None
        };
        // AES-ключ короткий: якщо немає його, то немає й решти.
        let mut out = all(&[*aes], 32)?;
        out.extend(all(keys, KEY)?);
        out.extend(all(tables, TABLE)?);
        Some(out)
    }

    pub(crate) fn aes(&self, b: &mut [u8]) {
        let c = Aes256::new(GenericArray::from_slice(&self.aes));
        for x in b.chunks_exact_mut(16) { c.decrypt_block(GenericArray::from_mut_slice(x)) }
    }
    /// Ключ залежить від назви та розміру архіву.
    pub(crate) fn ng(&self, b: &mut [u8], name: &str, len: u32) {
        let k = (joaat(name).wrapping_add(len).wrapping_add(101 - 40) % 101) as usize * (KEY / 4);
        let key = &self.ng[k..k + KEY / 4];
        for x in b.chunks_exact_mut(16) {
            for r in 0..17 {
                let t = |i: usize, b: u8| self.tables[(r * 16 + i) * 256 + b as usize];
                // Крайні раунди беруть байти по порядку, середні — перемішано.
                let mix = (2..16).contains(&r);
                let mut o = [0u32; 4];
                for (w, v) in o.iter_mut().enumerate() {
                    *v = key[r * 4 + w];
                    for c in 0..4 {
                        let i = if mix { c * 4 + (w + 4 - c) % 4 } else { w * 4 + c };
                        *v ^= t(i, x[i]);
                    }
                }
                for (c, v) in x.chunks_exact_mut(4).zip(o) { c.copy_from_slice(&v.to_le_bytes()) }
            }
        }
    }
}
pub(crate) fn joaat(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() { h = h.wrapping_add(b.to_ascii_lowercase() as u32); h = h.wrapping_add(h << 10); h ^= h >> 6; }
    h = h.wrapping_add(h << 3); h ^= h >> 11; h.wrapping_add(h << 15)
}
