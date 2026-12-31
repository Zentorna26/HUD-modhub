//! Тести на штучних архівах, без файлів гри.
use hudplus::{journal::Journal, layers::{compose, forget, targets, Bases}, project, rpf::Rpf, ytd::Ytd};
use std::{fs, io::Write, path::{Path, PathBuf}};

fn pad(v: &mut Vec<u8>) { while v.len() % 512 != 0 { v.push(0) } }

/// Мінімальний .ytd: одна текстура 64×64 DXT5 з 3 mip.
fn ytd(name: &str, fill: u8) -> Vec<u8> {
    let mut d = vec![0u8; 8192 + 8192];
    let mut w = |o: usize, b: &[u8]| d[o..o + b.len()].copy_from_slice(b);
    let v = |x: u64| (0x5000_0000 + x).to_le_bytes();
    w(0x30, &v(0x40)); w(0x38, &1u16.to_le_bytes()); w(0x40, &v(0x80));
    let t = 0x80;
    w(t + 0x28, &v(0x200)); w(0x200, name.as_bytes());
    w(t + 0x50, &64u16.to_le_bytes()); w(t + 0x52, &64u16.to_le_bytes()); w(t + 0x58, b"DXT5"); w(t + 0x5D, &[3]);
    w(t + 0x70, &0x6000_0000u64.to_le_bytes());
    d[8192..].fill(fill);
    let mut x = b"RSC7".to_vec();
    for u in [13u32, 0x20000, 0x20000] { x.extend(u.to_le_bytes()) }
    let mut e = flate2::write::DeflateEncoder::new(x, flate2::Compression::fast());
    e.write_all(&d).unwrap();
    e.finish().unwrap()
}

fn rpf(items: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut names = b"\0".to_vec();
    let mut rows = vec![];
    rows.extend(0u32.to_le_bytes()); rows.extend(0x7FFF_FF00u32.to_le_bytes()); rows.extend(1u32.to_le_bytes()); rows.extend((items.len() as u32).to_le_bytes());
    let mut off = 2u64; // зміст займає до 1024 байтів
    let mut body = vec![];
    for (n, d) in items {
        let no = names.len() as u64;
        names.extend(n.as_bytes()); names.push(0);
        let res = &d[..4] == b"RSC7";
        let q = no | if res { (d.len() as u64) << 16 | 1 << 63 } else { 0 } | off << 40;
        rows.extend(q.to_le_bytes());
        if res { rows.extend(&d[8..16]) } else { rows.extend((d.len() as u32).to_le_bytes()); rows.extend(0u32.to_le_bytes()) }
        body.extend(d); pad(&mut body);
        off = 2 + body.len() as u64 / 512;
    }
    let mut o = b"7FPR".to_vec();
    for u in [items.len() as u32 + 1, names.len() as u32, 0x4E45_504F] { o.extend(u.to_le_bytes()) }
    o.extend(rows); o.extend(names);
    o.resize(1024, 0);
    o.extend(body);
    o
}

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("hudplus-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("skin")).unwrap();
    d
}
fn png(p: &Path, w: u32, h: u32) {
    image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 7 ^ y * 13) as u8, (x * 31 + y * 17) as u8, (x * y) as u8, 255])).save(p).unwrap();
}
fn weapons() -> Vec<u8> {
    rpf(&[("w_gun+hi.ytd", ytd("w_gun_tint", 0)), ("w_gun.ytd", ytd("w_gun_tint", 0)), ("w_other.ytd", ytd("w_other", 7))])
}

fn cycle(root: &Path, file: &Path, archive: &Path) {
    let before = fs::read(file).unwrap();
    png(&root.join("skin/w_gun_tint.png"), 128, 128);
    let r = Rpf::open(archive).unwrap();
    let other = r.read(r.find("w_other.ytd").unwrap()).unwrap();
    let (items, _) = project::build(&r, &project::files(&root.join("skin")).unwrap()).unwrap();
    assert_eq!(items.len(), 2, "скін має потрапити і в звичайний, і в +hi файл");
    r.replace("t", &items).unwrap();
    let r = Rpf::open(archive).unwrap();
    for (n, d) in &items { assert_eq!(&r.read(r.find(n).unwrap()).unwrap(), d) }
    assert_eq!(r.read(r.find("w_other.ytd").unwrap()).unwrap(), other, "сусідній мод не змінено");
    assert!(project::build(&r, &project::files(&root.join("skin")).unwrap()).unwrap().0.is_empty(), "повторна вставка нічого не змінює");
    Journal::new(file).rollback_last().unwrap();
    assert!(fs::read(file).unwrap() == before, "після відкату файл має збігатися байт у байт");
}

#[test]
fn replace_and_rollback() {
    let d = dir("plain");
    let f = d.join("weapons.rpf");
    fs::write(&f, weapons()).unwrap();
    cycle(&d, &f, &f);
}

#[test]
fn nested_last_and_nested_in_the_middle() {
    for (n, mid) in [("last", false), ("mid", true)] {
        let d = dir(n);
        let f = d.join("dlc.rpf");
        let mut v = vec![("weapons.rpf", weapons())];
        if mid { v.push(("setup2.xml", b"<x/>".to_vec())) }
        fs::write(&f, rpf(&v)).unwrap();
        cycle(&d, &f, &f.join("weapons.rpf"));
    }
}

#[test]
fn power_loss_at_every_step() {
    let d = dir("crash");
    let f = d.join("dlc.rpf");
    let before = rpf(&[("weapons.rpf", weapons()), ("setup2.xml", b"<x/>".to_vec())]);
    fs::write(&f, &before).unwrap();
    png(&d.join("skin/w_gun_tint.png"), 64, 64);
    let r = Rpf::open(&f.join("weapons.rpf")).unwrap();
    let (items, _) = project::build(&r, &project::files(&d.join("skin")).unwrap()).unwrap();
    let plan = r.plan(&items).unwrap();
    for stop in 0..plan.len() {
        assert!(Journal::new(&f).commit_until("t", &plan, stop).is_err());
        assert!(Journal::new(&f).recover().unwrap());
        assert!(fs::read(&f).unwrap() == before, "збій на кроці {stop}");
    }
}

#[test]
fn undo_stack_and_changed_by_game_update() {
    let d = dir("stack");
    let f = d.join("weapons.rpf");
    let a = weapons();
    fs::write(&f, &a).unwrap();
    for i in 1..4u8 {
        Rpf::open(&f).unwrap().replace("t", &[("w_gun.ytd".into(), ytd("w_gun_tint", i))]).unwrap();
    }
    let j = Journal::new(&f);
    assert_eq!(j.records().unwrap().len(), 3);
    while j.rollback_last().unwrap().is_some() {}
    assert!(fs::read(&f).unwrap() == a);
    Rpf::open(&f).unwrap().replace("t", &[("w_gun.ytd".into(), ytd("w_gun_tint", 9))]).unwrap();
    let mut x = fs::read(&f).unwrap();
    x.extend([0; 512]);
    fs::write(&f, &x).unwrap();
    assert!(j.rollback_last().is_err());
    assert!(fs::read(&f).unwrap() == x, "чужі зміни не чіпаємо");
}

#[test]
fn bad_input_changes_nothing() {
    let d = dir("bad");
    let f = d.join("weapons.rpf");
    fs::write(&f, weapons()).unwrap();
    let r = Rpf::open(&f).unwrap();
    png(&d.join("skin/w_gun_tint.png"), 100, 64);
    assert!(project::build(&r, &project::files(&d.join("skin")).unwrap()).is_err());
    fs::rename(d.join("skin/w_gun_tint.png"), d.join("skin/typo.png")).unwrap();
    assert!(project::build(&r, &project::files(&d.join("skin")).unwrap()).is_err());
    assert!(Ytd::parse(&ytd("x", 0)[..100]).is_err());
    assert!(r.replace("t", &[("w_gun.ytd".into(), b"MZ garbage garbage".to_vec())]).is_err());
    let mut enc = weapons();
    enc[12..16].copy_from_slice(&0x0FEF_FFFFu32.to_le_bytes());
    fs::write(&f, enc).unwrap();
    assert!(Rpf::open(&f).is_err());
}

#[test]
fn opaque_png_keeps_game_alpha() {
    let mut y = Ytd::parse(&ytd("a", 0x55)).unwrap();
    let t = y.textures[0].clone();
    let old = y.image(&t, 0);
    let im = image::RgbaImage::from_pixel(64, 64, image::Rgba([10, 200, 210, 255]));
    y.set("a", &im).unwrap();
    let new = Ytd::parse(&y.pack().unwrap()).unwrap().image(&t, 0);
    for (a, b) in old.pixels().zip(new.pixels()) {
        assert!((a[3] as i32 - b[3] as i32).abs() <= 3);
        assert!((b[1] as i32 - 200).abs() < 8);
    }
}

fn color(p: &Path, c: [u8; 3]) -> Vec<PathBuf> {
    fs::create_dir_all(p).unwrap();
    let f = p.join("w_gun_tint.png");
    image::RgbaImage::from_pixel(64, 64, image::Rgba([c[0], c[1], c[2], 255])).save(&f).unwrap();
    vec![f]
}
fn seen(f: &Path, e: &str) -> [u8; 3] {
    let r = Rpf::open(f).unwrap();
    let y = Ytd::parse(&r.read(r.find(e).unwrap()).unwrap()).unwrap();
    let p = y.image(&y.textures[0], 0).get_pixel(20, 20).0;
    [p[0], p[1], p[2]]
}

#[test]
fn mods_as_layers() {
    let d = dir("layers");
    let f = d.join("dlc.rpf");
    let start = rpf(&[("weapons.rpf", weapons()), ("setup2.xml", b"<x/>".to_vec())]);
    fs::write(&f, &start).unwrap();
    let a = f.join("weapons.rpf");
    let (red, blue) = (color(&d.join("a"), [248, 0, 0]), color(&d.join("b"), [0, 0, 248]));
    let orig = { let r = Rpf::open(&a).unwrap(); r.read(r.find("w_gun.ytd").unwrap()).unwrap() };
    let apply = |layers: &[Vec<PathBuf>]| {
        let r = Rpf::open(&a).unwrap();
        let b = Bases::new(&r, &a);
        let e = targets(&r, &red).unwrap().into_keys().collect();
        let items = compose(&r, &b, &e, layers).unwrap();
        if items.is_empty() { return 0 }
        r.replace("m", &items).unwrap();
        for (n, x) in &items { b.wrote(n, x).unwrap() }
        items.len()
    };
    assert_eq!(targets(&Rpf::open(&a).unwrap(), &red).unwrap().len(), 2);
    assert_eq!(apply(&[red.clone(), blue.clone()]), 2);
    assert!(seen(&a, "w_gun.ytd")[2] > 230, "верхній мод перекриває нижній");
    assert_eq!(apply(&[red.clone(), blue.clone()]), 0);
    apply(&[red.clone()]);
    assert!(seen(&a, "w_gun+hi.ytd")[0] > 230, "під вимкненим модом видно попередній");
    apply(&[]);
    let r = Rpf::open(&a).unwrap();
    assert!(r.read(r.find("w_gun.ytd").unwrap()).unwrap() == orig, "без модів повертається оригінал");
    // Інша програма замінила файл: це нова основа.
    apply(&[red.clone()]);
    let foreign = ytd("w_gun_tint", 0x33);
    Rpf::open(&a).unwrap().replace("openiv", &[("w_gun.ytd".into(), foreign.clone())]).unwrap();
    apply(&[blue.clone()]);
    apply(&[]);
    let r = Rpf::open(&a).unwrap();
    assert!(r.read(r.find("w_gun.ytd").unwrap()).unwrap() == foreign);
    let j = Journal::new(&f);
    while j.rollback_last().unwrap().is_some() {}
    forget(&f);
    assert!(fs::read(&f).unwrap() == start);
}
