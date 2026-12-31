//! Текстурні словники .ytd (GTA V Legacy, версія ресурсу 13).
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
pub enum Fmt { Dxt1, Dxt3, Dxt5, Bgra }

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
}

impl Texture {
    fn dim(&self, l: u32) -> (u32, u32) {
        ((self.width >> l).max(1), (self.height >> l).max(1))
    }
    fn bytes(&self, l: u32) -> usize {
        let (w, h) = self.dim(l);
        let b = (w.div_ceil(4) * h.div_ceil(4)) as usize;
        match self.format { Fmt::Dxt1 => b * 8, Fmt::Dxt3 | Fmt::Dxt5 => b * 16, Fmt::Bgra => (w * h * 4) as usize }
    }
    fn bc(&self) -> Option<Format> {
        match self.format { Fmt::Dxt1 => Some(Format::Bc1), Fmt::Dxt3 => Some(Format::Bc2), Fmt::Dxt5 => Some(Format::Bc3), Fmt::Bgra => None }
    }
}

impl Ytd {
    pub fn parse(x: &[u8]) -> Result<Self> {
        ensure!(x.len() > 16 && &x[..4] == b"RSC7", "це не .ytd з GTA V");
        let u = |o: usize| u32::from_le_bytes(x[o..o + 4].try_into().unwrap());
        ensure!(u(4) == 13, "це .ytd для GTA V Enhanced (версія {}). Потрібен файл із Legacy", u(4));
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
        let mut textures = vec![];
        let list = ptr(get(0x30, 8)?)?;
        for i in 0..get(0x38, 2)? as usize {
            let o = ptr(get(list + i * 8, 8)?)?;
            let n = ptr(get(o + 0x28, 8)?)?;
            let e = d[n..].iter().position(|c| *c == 0).context(".ytd пошкоджено")?;
            let name = String::from_utf8_lossy(&d[n..n + e]).into_owned();
            let format = match get(o + 0x58, 4)? as u32 {
                0x3154_5844 => Fmt::Dxt1, 0x3354_5844 => Fmt::Dxt3, 0x3554_5844 => Fmt::Dxt5, 21 => Fmt::Bgra,
                _ => continue, // інші формати лишаємо недоторканими
            };
            let t = Texture { name, width: get(o + 0x50, 2)? as u32, height: get(o + 0x52, 2)? as u32, format, mips: get(o + 0x5D, 1)? as u32, at: ptr(get(o + 0x70, 8)?)? };
            let total: usize = (0..t.mips).map(|l| t.bytes(l)).sum();
            ensure!(t.mips <= 16 && t.at + total <= d.len(), ".ytd пошкоджено");
            textures.push(t);
        }
        Ok(Self { head: x[..16].try_into().unwrap(), d, textures })
    }
    pub fn image(&self, t: &Texture, mip: u32) -> RgbaImage {
        let (w, h) = t.dim(mip);
        let o = t.at + (0..mip).map(|l| t.bytes(l)).sum::<usize>();
        let src = &self.d[o..o + t.bytes(mip)];
        let mut px = vec![0; (w * h * 4) as usize];
        match t.bc() {
            Some(f) => f.decompress(src, w as usize, h as usize, &mut px),
            None => for (a, b) in px.chunks_exact_mut(4).zip(src.chunks_exact(4)) { a.copy_from_slice(&[b[2], b[1], b[0], b[3]]) },
        }
        RgbaImage::from_raw(w, h, px).unwrap()
    }
    /// Замінює пікселі. Якщо PNG непрозорий, альфа береться з гри:
    /// у текстурах зброї вона керує фарбуванням, а не прозорістю.
    pub fn set(&mut self, name: &str, png: &RgbaImage) -> Result<()> {
        let t = self.textures.iter().find(|t| t.name.eq_ignore_ascii_case(name)).with_context(|| format!("у файлі немає текстури {name}"))?.clone();
        ensure!(png.width() as u64 * t.height as u64 == png.height() as u64 * t.width as u64, "{name}: потрібні пропорції {}×{}, а у PNG {}×{}", t.width, t.height, png.width(), png.height());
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
