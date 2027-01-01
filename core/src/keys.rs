//! Читання зашифрованого змісту архівів GTA V Legacy.
//! Ключів у програмі немає. AES-ключ HUD+ знаходить за контрольною сумою у файлі GTA5.exe користувача.
//! Решту сучасний GTA5.exe ховає, тому беремо magic.dat з відкритого проєкту CodeWalker: він закодований
//! тим самим AES-ключем, тож без власної копії гри марний.
//! Запущену гру та її пам'ять не чіпаємо.
use aes::{cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit}, Aes256};
use anyhow::{ensure, Context, Result};
use sha1::{Digest, Sha1};
use std::io::Read;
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

fn decrypt_aes(key: &[u8; 32], b: &mut [u8]) {
    let c = Aes256::new(GenericArray::from_slice(key));
    for x in b.chunks_exact_mut(16) { c.decrypt_block(GenericArray::from_mut_slice(x)) }
}

/// Шукає 32 байти з потрібною сумою.
#[doc(hidden)]
pub fn find(data: &[u8], want: &[u8; 20]) -> Option<[u8; 32]> {
    const CHUNK: usize = 1 << 18;
    let (next, out) = (AtomicUsize::new(0), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let a = next.fetch_add(CHUNK, Ordering::Relaxed);
                if a + 32 > data.len() || out.lock().unwrap().is_some() { break }
                for w in data[a..data.len().min(a + CHUNK + 31)].windows(32) {
                    // Ключ випадковий, тож порожні ділянки файлу пропускаємо.
                    if w[..8] != [0; 8] && w[..8] != [0xCC; 8] && &sha(w) == want { *out.lock().unwrap() = Some(w.try_into().unwrap()); }
                }
            });
        }
    });
    out.into_inner().unwrap()
}

/// Генератор System.Random із .NET: ним CodeWalker маскує magic.dat.
struct NetRandom { a: [i32; 56], i: usize, j: usize }
impl NetRandom {
    fn new(seed: i32) -> Self {
        let mut a = [0i32; 56];
        let mut mj = 161_803_398i32.wrapping_sub(if seed == i32::MIN { i32::MAX } else { seed.abs() });
        a[55] = mj;
        let mut mk = 1i32;
        for i in 1..55 {
            let k = 21 * i % 55;
            a[k] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 { mk = mk.wrapping_add(i32::MAX) }
            mj = a[k];
        }
        for _ in 0..4 {
            for i in 1..56 {
                a[i] = a[i].wrapping_sub(a[1 + (i + 30) % 55]);
                if a[i] < 0 { a[i] = a[i].wrapping_add(i32::MAX) }
            }
        }
        Self { a, i: 0, j: 21 }
    }
    fn byte(&mut self) -> u8 {
        self.i = if self.i >= 55 { 1 } else { self.i + 1 };
        self.j = if self.j >= 55 { 1 } else { self.j + 1 };
        let mut r = self.a[self.i].wrapping_sub(self.a[self.j]);
        if r == i32::MAX { r -= 1 }
        if r < 0 { r = r.wrapping_add(i32::MAX) }
        self.a[self.i] = r;
        r as u8
    }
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
    /// Знаходить AES-ключ у GTA5.exe.
    pub fn aes_from_exe(exe: &Path) -> Result<[u8; 32]> {
        let data = std::fs::read(exe).with_context(|| format!("не вдалося прочитати {}", exe.display()))?;
        find(&data, &AES_HASH).context("у цій версії GTA5.exe не знайдено ключа архівів")
    }
    /// Розкодовує magic.dat ключем із гри. Повертає дані для `from_bytes`, уже перевірені за сумами.
    pub fn unlock(aes: &[u8; 32], magic: &[u8]) -> Result<Vec<u8>> {
        let mut seed = 0u32;
        for b in aes { seed = seed.wrapping_add(*b as u32); seed = seed.wrapping_add(seed << 10); seed ^= seed >> 6; }
        seed = seed.wrapping_add(seed << 3); seed ^= seed >> 11; seed = seed.wrapping_add(seed << 15);
        let mut rnd = NetRandom::new(seed as i32);
        let mut b = magic.to_vec();
        for _ in 0..4 { for x in &mut b { *x = x.wrapping_sub(rnd.byte()) } }
        decrypt_aes(aes, &mut b);
        let mut out = aes.to_vec();
        flate2::read::DeflateDecoder::new(&b[..]).take((SIZE - 32) as u64).read_to_end(&mut out).context("не вдалося розкодувати ключі")?;
        Self::from_bytes(&out)?;
        Ok(out)
    }

    pub(crate) fn aes(&self, b: &mut [u8]) {
        decrypt_aes(&self.aes, b)
    }
    /// Ключ залежить від назви та розміру архіву.
    pub(crate) fn ng(&self, b: &mut [u8], name: &str, len: u32) {
        self.ng_with(b, Self::ng_index(name, len))
    }
    pub(crate) fn ng_index(name: &str, len: u32) -> usize {
        (joaat(name).wrapping_add(len).wrapping_add(101 - 40) % 101) as usize
    }
    /// Те саме з відомим номером ключа (0..101).
    pub(crate) fn ng_with(&self, b: &mut [u8], index: usize) {
        let k = index * (KEY / 4);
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
