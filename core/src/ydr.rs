//! Читання моделей зброї .ydr для 3D-перегляду. Змінювати вміємо лише силу світіння.
use crate::{keys::joaat, ytd::pages};
use anyhow::{bail, ensure, Context, Result};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::{Read, Write};

#[derive(Serialize, Clone)]
pub struct Mesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u16>,
    /// Назви текстур: колір, рельєф, блиск.
    pub diffuse: Option<String>,
    pub normal: Option<String>,
    pub specular: Option<String>,
    /// Палітра фарбування: гра множить колір текстури на неї за альфою.
    pub palette: Option<String>,
    /// У скільки разів матеріал світиться. 0 — не світиться.
    pub emissive: f32,
    /// Ознака світного матеріалу, за якою міняють його силу.
    pub glow: Option<String>,
    /// Черга малювання: 0 — суцільне, 1 — прозоре, 2 — наліпка, 3 — з вирізами.
    pub bucket: u8,
}
#[derive(Clone, Default)]
struct Mat { shader: u32, tex: [Option<String>; 4], emissive: f32, /** Де лежить сила світіння. */ at: Option<usize>, bucket: u8 }
#[derive(Serialize, Clone)]
pub struct Bone {
    pub name: String,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
}
#[derive(Serialize, Clone)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    pub bones: Vec<Bone>,
}

struct R { d: Vec<u8>, sys: usize }
impl R {
    fn get<const N: usize>(&self, o: usize) -> Result<[u8; N]> {
        Ok(self.d.get(o..o.saturating_add(N)).context("модель пошкоджено")?.try_into()?)
    }
    fn u16(&self, o: usize) -> Result<usize> { Ok(u16::from_le_bytes(self.get(o)?) as usize) }
    fn u32(&self, o: usize) -> Result<u32> { Ok(u32::from_le_bytes(self.get(o)?)) }
    fn f32(&self, o: usize) -> Result<f32> { Ok(f32::from_le_bytes(self.get(o)?)) }
    fn u64(&self, o: usize) -> Result<u64> { Ok(u64::from_le_bytes(self.get(o)?)) }
    /// None, якщо вказівник порожній.
    fn opt(&self, o: usize) -> Result<Option<usize>> {
        let v = self.u64(o)?;
        Ok(match v >> 28 { 5 => Some((v & 0xFFF_FFFF) as usize), 6 => Some(self.sys + (v & 0xFFF_FFFF) as usize), _ if v == 0 => None, _ => bail!("модель пошкоджено") })
    }
    fn ptr(&self, o: usize) -> Result<usize> { self.opt(o)?.context("модель пошкоджено") }
    fn str(&self, o: usize) -> Result<String> {
        let s = self.d.get(o..).context("модель пошкоджено")?;
        Ok(String::from_utf8_lossy(&s[..s.iter().take(256).position(|c| *c == 0).context("модель пошкоджено")?]).into_owned())
    }
}
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let ([x, y, z, w], [i, j, k, r]) = (a, b);
    [w * i + x * r + y * k - z * j, w * j - x * k + y * r + z * i, w * k + x * j - y * i + z * r, w * r - x * i - y * j - z * k]
}
fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let p = qmul(qmul(q, [v[0], v[1], v[2], 0.0]), [-q[0], -q[1], -q[2], q[3]]);
    [p[0], p[1], p[2]]
}

/// Розпаковує ресурс і повертає дані разом із заголовком.
fn unpack(x: &[u8]) -> Result<R> {
    ensure!(x.len() > 16 && &x[..4] == b"RSC7", "це не модель GTA V");
    let u = |o: usize| u32::from_le_bytes(x[o..o + 4].try_into().unwrap());
    ensure!(u(4) == 165, "непідтримувана версія моделі {}", u(4));
    let (sys, gfx) = (pages(u(8)), pages(u(12)));
    let mut d = Vec::new();
    DeflateDecoder::new(&x[16..]).take((sys + gfx) as u64).read_to_end(&mut d).context("не вдалося розпакувати модель")?;
    ensure!(d.len() == sys + gfx, "модель пошкоджено");
    Ok(R { d, sys })
}
fn materials(r: &R) -> Result<Vec<Mat>> {
    let mut mats = vec![];
    let Some(g) = r.opt(0x10)? else { return Ok(mats) };
    let list = r.ptr(g + 0x10)?;
    for i in 0..r.u16(g + 0x18)? {
        let s = r.ptr(list + i * 8)?;
        let (p, n) = (r.ptr(s)?, r.get::<1>(s + 0x10)?[0] as usize);
        let mut data = 0;
        for k in 0..n { data += r.get::<1>(p + k * 16)?[0] as usize * 16 }
        let mut m = Mat { shader: r.u32(s + 8)?, bucket: r.get::<1>(s + 0x11)?[0], ..Default::default() };
        for k in 0..n {
            let h = r.u32(p + n * 16 + data + k * 4)?;
            if r.get::<1>(p + k * 16)?[0] != 0 {
                if h == joaat("emissiveMultiplier") { if let Some(v) = r.opt(p + k * 16 + 8)? { (m.at, m.emissive) = (Some(v), r.f32(v)?) } }
                continue;
            }
            if let (Some(j), Some(t)) = (["DiffuseSampler", "BumpSampler", "SpecSampler", "TextureSamplerDiffPal"].iter().position(|s| joaat(s) == h), r.opt(p + k * 16 + 8)?) {
                m.tex[j] = Some(r.str(r.ptr(t + 0x28)?)?);
            }
        }
        mats.push(m);
    }
    Ok(mats)
}
impl Mat {
    /// Ознака світного матеріалу, однакова в усіх моделях скіна: шейдер, текстура й сила, яку задав автор.
    /// Номери матеріалів у звичайній моделі та _hi можуть не збігатися, тому на них не спираємося.
    fn glow(&self) -> Option<String> {
        (self.at.is_some() && self.emissive.is_finite() && self.emissive > 0.0).then(|| format!("{:08x}|{}|{}", self.shader, self.tex[0].as_deref().unwrap_or("").to_lowercase(), self.emissive))
    }
}
/// Світні матеріали моделі: ознака → сила.
pub fn glows(x: &[u8]) -> Result<BTreeMap<String, f32>> {
    Ok(materials(&unpack(x)?)?.iter().filter_map(|m| Some((m.glow()?, m.emissive))).collect())
}
/// Міняє силу світіння. Розмір даних і заголовок лишаються, у розпакованих даних міняються лише ці числа.
/// Якщо міняти нічого, повертає той самий файл байт у байт.
pub fn set_glow(x: &[u8], want: &BTreeMap<String, f32>) -> Result<Vec<u8>> {
    let mut r = unpack(x)?;
    let mut changed = false;
    for m in materials(&r)? {
        let (Some(v), Some(at)) = (m.glow().and_then(|k| want.get(&k)), m.at) else { continue };
        ensure!(v.is_finite() && (0.0..=1000.0).contains(v), "сила світіння має бути від 0 до 1000");
        if *v == m.emissive { continue }
        r.d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        changed = true;
    }
    if !changed { return Ok(x.to_vec()) }
    let mut e = DeflateEncoder::new(x[..16].to_vec(), Compression::best());
    e.write_all(&r.d)?;
    Ok(e.finish()?)
}

impl Model {
    pub fn parse(x: &[u8]) -> Result<Self> {
        let r = unpack(x)?;
        let mats = materials(&r)?;
        let mut meshes = vec![];
        // Найдокладніший рівень, який є в моделі.
        let mut lod = None;
        for o in [0x50, 0x58, 0x60, 0x68] { if lod.is_none() { lod = r.opt(o)? } }
        if let Some(l) = lod {
            let models = r.ptr(l)?;
            for m in 0..r.u16(l + 8)? {
                let mo = r.ptr(models + m * 8)?;
                let (geo, map) = (r.ptr(mo + 8)?, r.opt(mo + 0x20)?);
                for g in 0..r.u16(mo + 0x10)? {
                    let go = r.ptr(geo + g * 8)?;
                    let (vb, ib) = (r.ptr(go + 0x18)?, r.ptr(go + 0x38)?);
                    let (stride, vd, n, info) = (r.u16(vb + 8)?, r.ptr(vb + 0x10)?, r.u32(vb + 0x18)? as usize, r.ptr(vb + 0x30)?);
                    let (flags, types) = (r.u32(info)?, r.u64(info + 8)?);
                    ensure!(n <= 65536, "модель пошкоджено");
                    let (mut at, mut off) = ([None; 16], 0);
                    for (b, a) in at.iter_mut().enumerate() {
                        if flags >> b & 1 == 1 {
                            let t = types >> (b * 4) & 15;
                            *a = Some((off, t));
                            off += match t { 5 => 8, 6 => 12, 7 => 16, _ => 4 };
                        }
                    }
                    let need = |i: usize, t: &[u64]| at[i].filter(|a| t.contains(&a.1)).map(|a| a.0).context("непідтримуваний формат вершин");
                    let (po, no, uo) = (need(0, &[6, 7])?, need(3, &[6, 7])?, need(6, &[5])?);
                    let mut q = Mesh { positions: Vec::with_capacity(n * 3), normals: Vec::with_capacity(n * 3), uvs: Vec::with_capacity(n * 2), indices: vec![], diffuse: None, normal: None, specular: None, palette: None, emissive: 0.0, glow: None, bucket: 0 };
                    for v in 0..n {
                        let b = vd + v * stride;
                        for k in 0..3 { q.positions.push(r.f32(b + po + k * 4)?); q.normals.push(r.f32(b + no + k * 4)?) }
                        for k in 0..2 { q.uvs.push(r.f32(b + uo + k * 4)?) }
                    }
                    let (c, ip) = (r.u32(ib + 8)? as usize, r.ptr(ib + 0x10)?);
                    for i in 0..c.min(1 << 20) {
                        let v = r.u16(ip + i * 2)?;
                        ensure!(v < n, "модель пошкоджено");
                        q.indices.push(v as u16);
                    }
                    if let Some(p) = map {
                        if let Some(m) = mats.get(r.u16(p + g * 2)?).cloned() { (q.glow, q.emissive, q.bucket) = (m.glow(), if m.emissive.is_finite() { m.emissive.clamp(0.0, 1000.0) } else { 0.0 }, m.bucket); [q.diffuse, q.normal, q.specular, q.palette] = m.tex }
                    }
                    meshes.push(q);
                }
            }
        }
        let mut bones: Vec<Bone> = vec![];
        if let Some(s) = r.opt(0x18)? {
            if let Some(b) = r.opt(s + 0x20)? {
                for i in 0..r.u16(s + 0x5E)? {
                    let o = b + i * 80;
                    let mut rotation = [0.0; 4];
                    let mut position = [0.0; 3];
                    for k in 0..4 { rotation[k] = r.f32(o + k * 4)? }
                    for k in 0..3 { position[k] = r.f32(o + 16 + k * 4)? }
                    if let Some(p) = bones.get(r.u16(o + 0x32)?) {
                        let v = rotate(p.rotation, position);
                        for k in 0..3 { position[k] = p.position[k] + v[k] }
                        rotation = qmul(p.rotation, rotation);
                    }
                    bones.push(Bone { name: r.str(r.ptr(o + 0x38)?)?, position, rotation });
                }
            }
        }
        Ok(Self { meshes, bones })
    }
}
