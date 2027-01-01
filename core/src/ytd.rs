//! Текстурні словники .ytd (GTA V Legacy, версія ресурсу 13) і текстури, вшиті в моделі .ydr (версія 165).
//! Замінюються лише пікселі: назви, розміри й формат залишаються оригінальними.
use anyhow::{bail, ensure, Context, Result};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use image::{imageops, imageops::FilterType, RgbaImage};
use std::io::{Read, Write};
use texpresso::{Algorithm, Format, Params};

pub(crate) fn pages(f: u32) -> usize {
    let c = |s: u32, m: u32, k: u32| ((f >> s & m) << k) as usize;
    (0x200usize << (f & 0xF)) * (c(27, 1, 0) + c(26, 1, 1) + c(25, 1, 2) + c(24, 1, 3) + c(17, 0x7F, 4) + c(11, 0x3F, 5) + c(7, 0xF, 6) + c(5, 3, 7) + c(4, 1, 8))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fmt { Dxt1, Dxt3, Dxt5, Bgra, /* далі лише перегляд */ Bc4, Bc5, Bc7, Rgba, Rgb5a1, L8, A8 }

#[derive(Clone, Debug)]
pub struct Texture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub format: Fmt,
    pub mips: u32,
    at: usize,
}

pub struct Ytd {
    head: [u8; 16],
    d: Vec<u8>,
    pub textures: Vec<Texture>,
    /// Текстури у форматах, яких HUD+ не знає.
    pub unknown: Vec<String>,
}

impl Texture {
    pub fn writable(&self) -> bool {
        matches!(self.format, Fmt::Dxt1 | Fmt::Dxt3 | Fmt::Dxt5 | Fmt::Bgra)
    }
    fn dim(&self, l: u32) -> (u32, u32) {
        ((self.width >> l).max(1), (self.height >> l).max(1))
    }
    fn bytes(&self, l: u32) -> usize {
        let (w, h) = self.dim(l);
        let b = (w.div_ceil(4) * h.div_ceil(4)) as usize;
        match self.format {
            Fmt::Dxt1 | Fmt::Bc4 => b * 8,
            Fmt::Dxt3 | Fmt::Dxt5 | Fmt::Bc5 | Fmt::Bc7 => b * 16,
            Fmt::Bgra | Fmt::Rgba => (w * h * 4) as usize,
            Fmt::Rgb5a1 => (w * h * 2) as usize,
            Fmt::L8 | Fmt::A8 => (w * h) as usize,
        }
    }
    fn bc(&self) -> Option<Format> {
        match self.format { Fmt::Dxt1 => Some(Format::Bc1), Fmt::Dxt3 => Some(Format::Bc2), Fmt::Dxt5 => Some(Format::Bc3), _ => None }
    }
}

impl Ytd {
    pub fn parse(x: &[u8]) -> Result<Self> {
        ensure!(x.len() > 16 && &x[..4] == b"RSC7", "це не .ytd з GTA V");
        let u = |o: usize| u32::from_le_bytes(x[o..o + 4].try_into().unwrap());
        let model = u(4) == 165;
        ensure!(model || u(4) == 13, "це .ytd для GTA V Enhanced (версія {}). Потрібен файл із Legacy", u(4));
        let (sys, gfx) = (pages(u(8)), pages(u(12)));
        let mut d = Vec::with_capacity(sys + gfx);
        DeflateDecoder::new(&x[16..]).take((sys + gfx) as u64 + 1).read_to_end(&mut d).context("не вдалося розпакувати .ytd")?;
        ensure!(d.len() == sys + gfx, ".ytd пошкоджено: неправильний розмір");
        let get = |o: usize, n: usize| -> Result<u64> {
            let s = d.get(o..o + n).context(".ytd пошкоджено")?;
            Ok(s.iter().rev().fold(0, |a, b| a << 8 | *b as u64))
        };
        let ptr = |v: u64| -> Result<usize> {
            match v >> 28 { 5 => Ok((v & 0xFFF_FFFF) as usize), 6 => Ok(sys + (v & 0xFFF_FFFF) as usize), _ => bail!(".ytd пошкоджено") }
        };
        let (mut textures, mut unknown) = (vec![], vec![]);
        // У моделі словник текстур лежить у групі матеріалів, і його може не бути.
        let mut root = 0;
        if model {
            let group = get(0x10, 8)?;
            let dict = if group == 0 { 0 } else { get(ptr(group)? + 8, 8)? };
            if dict == 0 { return Ok(Self { head: x[..16].try_into().unwrap(), d, textures, unknown }) }
            root = ptr(dict)?;
        }
        let count = get(root + 0x38, 2)? as usize;
        let list = if count == 0 { 0 } else { ptr(get(root + 0x30, 8)?)? };
        for i in 0..count {
            let o = ptr(get(list + i * 8, 8)?)?;
            let n = ptr(get(o + 0x28, 8)?)?;
            let e = d[n..].iter().position(|c| *c == 0).context(".ytd пошкоджено")?;
            let name = String::from_utf8_lossy(&d[n..n + e]).into_owned();
            let format = match get(o + 0x58, 4)? as u32 {
                0x3154_5844 => Fmt::Dxt1, 0x3354_5844 => Fmt::Dxt3, 0x3554_5844 => Fmt::Dxt5, 21 => Fmt::Bgra,
                0x3149_5441 => Fmt::Bc4, 0x3249_5441 => Fmt::Bc5, 0x2037_4342 => Fmt::Bc7, 32 => Fmt::Rgba, 25 => Fmt::Rgb5a1, 50 => Fmt::L8, 28 => Fmt::A8,
                _ => { unknown.push(name); continue } // інші формати лишаємо недоторканими
            };
            let t = Texture { name, width: get(o + 0x50, 2)? as u32, height: get(o + 0x52, 2)? as u32, format, mips: get(o + 0x5D, 1)? as u32, at: ptr(get(o + 0x70, 8)?)? };
            let total: usize = (0..t.mips).map(|l| t.bytes(l)).sum();
            ensure!(t.mips <= 16 && t.at + total <= d.len(), ".ytd пошкоджено");
            textures.push(t);
        }
        Ok(Self { head: x[..16].try_into().unwrap(), d, textures, unknown })
    }
    pub fn image(&self, t: &Texture, mip: u32) -> RgbaImage {
        let (w, h) = t.dim(mip);
        let o = t.at + (0..mip).map(|l| t.bytes(l)).sum::<usize>();
        let src = &self.d[o..o + t.bytes(mip)];
        let mut px = vec![0; (w * h * 4) as usize];
        match t.bc() {
            Some(f) => f.decompress(src, w as usize, h as usize, &mut px),
            None if !t.writable() => view(t.format, src, w as usize, h as usize, &mut px),
            None => for (a, b) in px.chunks_exact_mut(4).zip(src.chunks_exact(4)) { a.copy_from_slice(&[b[2], b[1], b[0], b[3]]) },
        }
        RgbaImage::from_raw(w, h, px).unwrap()
    }
    /// Замінює пікселі. Якщо PNG непрозорий, альфа береться з гри:
    /// у текстурах зброї вона керує фарбуванням, а не прозорістю.
    pub fn set(&mut self, name: &str, png: &RgbaImage) -> Result<()> {
        let t = self.textures.iter().find(|t| t.name.eq_ignore_ascii_case(name)).with_context(|| format!("у файлі немає текстури {name}"))?.clone();
        ensure!(png.width() as u64 * t.height as u64 == png.height() as u64 * t.width as u64, "{name}: потрібні пропорції {}×{}, а у PNG {}×{}", t.width, t.height, png.width(), png.height());
        ensure!(t.writable(), "{name}: текстури формату {:?} HUD+ поки лише показує. Замініть увесь файл", t.format);
        let opaque = png.pixels().all(|p| p[3] == 255);
        let mut o = t.at;
        for l in 0..t.mips {
            let (w, h) = t.dim(l);
            let mut im = if (w, h) == png.dimensions() { png.clone() } else { imageops::resize(png, w, h, FilterType::Triangle) };
            if opaque && t.format != Fmt::Dxt1 {
                for (a, b) in im.pixels_mut().zip(self.image(&t, l).pixels()) { a[3] = b[3] }
            }
            let n = t.bytes(l);
            let dst = &mut self.d[o..o + n];
            match t.bc() {
                Some(f) => f.compress(im.as_raw(), w as usize, h as usize, Params { algorithm: Algorithm::ClusterFit, ..Default::default() }, dst),
                None => for (a, b) in dst.chunks_exact_mut(4).zip(im.as_raw().chunks_exact(4)) { a.copy_from_slice(&[b[2], b[1], b[0], b[3]]) },
            }
            o += n;
        }
        Ok(())
    }
    pub fn pack(&self) -> Result<Vec<u8>> {
        let mut e = DeflateEncoder::new(self.head.to_vec(), Compression::best());
        e.write_all(&self.d)?;
        Ok(e.finish()?)
    }
}

/// Розпаковує формати, які HUD+ лише показує.
fn view(f: Fmt, src: &[u8], w: usize, h: usize, px: &mut [u8]) {
    let mut put = |x: usize, y: usize, c: [u8; 4]| if x < w && y < h { px[(y * w + x) * 4..][..4].copy_from_slice(&c) };
    let size = match f { Fmt::Bc4 => 8, Fmt::Bc5 | Fmt::Bc7 => 16, _ => 0 };
    if size > 0 {
        for (i, b) in src.chunks_exact(size).enumerate() {
            let (bx, by) = (i % w.div_ceil(4) * 4, i / w.div_ceil(4) * 4);
            let mut o = [0u8; 64];
            match f { Fmt::Bc4 => bcdec_rs::bc4(b, &mut o, 4, false), Fmt::Bc5 => bcdec_rs::bc5(b, &mut o, 8, false), _ => bcdec_rs::bc7(b, &mut o, 16) }
            for k in 0..16 {
                let c = match f {
                    Fmt::Bc4 => [o[k], o[k], o[k], 255],
                    // Карта рельєфу з двома каналами: третій відновлюємо.
                    Fmt::Bc5 => { let (x, y) = (o[k * 2] as f32 / 127.5 - 1.0, o[k * 2 + 1] as f32 / 127.5 - 1.0); [o[k * 2], o[k * 2 + 1], ((1.0 - x * x - y * y).max(0.0).sqrt() * 127.5 + 127.5) as u8, 255] }
                    _ => [o[k * 4], o[k * 4 + 1], o[k * 4 + 2], o[k * 4 + 3]],
                };
                put(bx + k % 4, by + k / 4, c);
            }
        }
        return;
    }
    for i in 0..w * h {
        let c = match f {
            Fmt::Rgba => src[i * 4..][..4].try_into().unwrap(),
            Fmt::Rgb5a1 => { let v = u16::from_le_bytes([src[i * 2], src[i * 2 + 1]]) as u32; let k = |s: u32| ((v >> s & 31) * 255 / 31) as u8; [k(10), k(5), k(0), if v >> 15 == 1 { 255 } else { 0 }] }
            Fmt::A8 => [255, 255, 255, src[i]],
            _ => [src[i], src[i], src[i], 255],
        };
        put(i % w, i / w, c);
    }
}
