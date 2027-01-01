//! Тести на штучних архівах, без файлів гри.
use hudplus::{journal::Journal, keys::Keys, layers::{compose, forget, targets, tidy, Bases}, project, rpf::Rpf, ytd::Ytd};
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
    // Позначка NG на відкритому змісті не заважає, а справді нечитабельний зміст — помилка.
    fs::write(&f, &enc).unwrap();
    assert!(Rpf::open(&f).is_ok());
    enc[16..120].iter_mut().enumerate().for_each(|(i, b)| *b ^= (i * 37 + 91) as u8);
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

/// Власний шифр для тестів: раунди лише переставляють і замінюють байти, тому їх можна обернути.
struct Fake { ng: Vec<u8>, tables: Vec<u8>, perm: Vec<[u8; 256]> }
fn fake() -> Fake {
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut rnd = || { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 20) as usize };
    let ng = (0..272 * 101).map(|_| rnd() as u8).collect();
    let (mut tables, mut perm) = (vec![], vec![]);
    for _ in 0..17 {
        for i in 0..16 {
            let mut p: [u8; 256] = std::array::from_fn(|k| k as u8);
            for k in (1..256).rev() { p.swap(k, rnd() % (k + 1)) }
            // Байт i потрапляє у свою позицію i % 4 всередині слова.
            for v in p { tables.extend(((v as u32) << (8 * (i % 4))).to_le_bytes()) }
            perm.push(p);
        }
    }
    Fake { ng, tables, perm }
}
impl Fake {
    fn lock(&self, b: &mut [u8], name: &str, len: u32) {
        let k = (rage_rpf::crypto::cipher::jenkins_hash(name).wrapping_add(len).wrapping_add(61) % 101) as usize * 272;
        for x in b.chunks_exact_mut(16) {
            for r in (0..17).rev() {
                let mut o = [0u8; 16];
                for w in 0..4 {
                    for c in 0..4 {
                        let i = if (2..16).contains(&r) { c * 4 + (w + 4 - c) % 4 } else { w * 4 + c };
                        // Позиція байта в слові: i % 4. У середніх раундах це теж перестановка.
                        let v = x[w * 4 + i % 4] ^ self.ng[k + r * 16 + w * 4 + i % 4];
                        o[i] = self.perm[r * 16 + i].iter().position(|p| *p == v).unwrap() as u8;
                    }
                }
                x.copy_from_slice(&o);
            }
        }
    }
    fn archive(&self, mut a: Vec<u8>, name: &str) -> Vec<u8> {
        let u = |o: usize| u32::from_le_bytes(a[o..o + 4].try_into().unwrap()) as usize;
        let (n, l, len) = (u(4) * 16, u(8), a.len() as u32);
        a[12..16].copy_from_slice(&0x0FEF_FFFFu32.to_le_bytes());
        self.lock(&mut a[16..16 + n], name, len);
        self.lock(&mut a[16 + n..16 + n + l], name, len);
        a
    }
}

#[test]
fn encrypted_archives() {
    let k = fake();
    // Незалежна реалізація має розшифрувати те саме.
    let plain: Vec<u8> = (0..80).collect();
    let mut c = plain.clone();
    k.lock(&mut c, "dlc.rpf", 77);
    let d = dir("ng-keys");
    fs::write(d.join("gtav_aes_key.dat"), [7; 32]).unwrap();
    fs::write(d.join("gtav_ng_key.dat"), &k.ng).unwrap();
    fs::write(d.join("gtav_ng_decrypt_tables.dat"), &k.tables).unwrap();
    let other = rage_rpf::GtaKeys::load_from_path(&d).unwrap();
    assert_eq!(rage_rpf::crypto::cipher::decrypt_ng(&c, &other, "dlc.rpf", 77), plain);

    let inner = k.archive(weapons(), "weapons.rpf");
    let locked = k.archive(rpf(&[("weapons.rpf", inner.clone()), ("setup2.xml", b"<x/>".to_vec())]), "dlc.rpf");
    let d = dir("ng");
    let f = d.join("dlc.rpf");
    fs::write(&f, &locked).unwrap();
    if !hudplus::keys::ready() { assert!(Rpf::open(&f).is_err()) }
    hudplus::keys::set(Keys::raw(&[7; 32], &k.ng, &k.tables));
    assert!(Rpf::open(&f.join("weapons.rpf")).unwrap().encrypted());
    cycle(&d, &f, &f.join("weapons.rpf"));

    // Обрив на кожному кроці, зокрема посеред запису змісту.
    let r = Rpf::open(&f.join("weapons.rpf")).unwrap();
    let plan = r.plan(&[("w_gun.ytd".into(), ytd("w_gun_tint", 3))]).unwrap();
    for stop in 0..plan.len() {
        assert!(Journal::new(&f).commit_until("t", &plan, stop).is_err());
        let mut torn = fs::read(&f).unwrap();
        torn[12..40].fill(0xEE);
        fs::write(&f, torn).unwrap();
        // Пошкодили саме те, що покриває журнал, лише якщо зміст уже мав записатися.
        if stop + 1 < plan.len() || plan[stop].offset != 0 { fs::write(&f, { let mut t = fs::read(&f).unwrap(); t[12..40].copy_from_slice(&locked[12..40]); t }).unwrap() }
        assert!(Rpf::open_safe(&f.join("weapons.rpf")).is_ok());
        assert!(fs::read(&f).unwrap() == locked, "збій на кроці {stop}");
    }

    // Після зміни обидва рівні відкриті, інші файли ті самі, сторонній код це теж читає.
    Rpf::open(&f.join("weapons.rpf")).unwrap().replace("t", &[("w_gun.ytd".into(), ytd("w_gun_tint", 3))]).unwrap();
    let r = Rpf::open(&f.join("weapons.rpf")).unwrap();
    assert!(!r.encrypted());
    assert_eq!(r.read(r.find("w_other.ytd").unwrap()).unwrap(), ytd("w_other", 7));
    Journal::new(&f).rollback_last().unwrap();
    assert!(fs::read(&f).unwrap() == locked);

    // Перейменований архів теж відкривається: ключ знаходимо перебором.
    let g = d.join("copy.rpf");
    fs::write(&g, &locked).unwrap();
    let r = Rpf::open(&g.join("weapons.rpf")).unwrap();
    assert_eq!(r.read(r.find("w_other.ytd").unwrap()).unwrap(), ytd("w_other", 7));
}

#[test]
fn key_found_by_hash() {
    let h = |b: &[u8]| -> [u8; 20] { use sha1::Digest; sha1::Sha1::digest(b).into() };
    let key: [u8; 32] = std::array::from_fn(|i| (i * 37 + 11) as u8);
    for at in [0, 3, (1 << 18) - 7, 600_001] {
        let mut exe = vec![0xCC; 900_000];
        exe[at..at + 32].copy_from_slice(&key);
        assert_eq!(hudplus::keys::find(&exe, &h(&key)), Some(key));
    }
    assert!(hudplus::keys::find(&[1; 100_000], &h(&key)).is_none());
    assert!(Keys::from_bytes(&vec![0; hudplus::keys::SIZE]).is_err());
    assert!(Keys::unlock(&key, &[5; 4096]).is_err());
}

/// Звичайні файли редуксу (visualsettings.dat, timecycle): стиснуті й ні, у вкладеному архіві теж.
#[test]
fn plain_files() {
    let d = dir("bin");
    let text = "heightReflect.width 100.0\r\n".repeat(400).into_bytes();
    let inner = rpf(&[("a.dat", text.clone()), ("w_other.ytd", ytd("w_other", 7)), ("b.xml", b"<x/>".to_vec())]);
    let f = d.join("update.rpf");
    fs::write(&f, rpf(&[("in.rpf", inner), ("zz.ytd", ytd("zz", 1))])).unwrap();
    let before = fs::read(&f).unwrap();
    let p = f.join("in.rpf");
    let open = || Rpf::open(&p).unwrap();
    let get = |n: &str| { let r = open(); r.read(r.find(n).unwrap()).unwrap() };
    assert_eq!(get("a.dat"), text);
    let (long, short) = ("new value 1\r\n".repeat(3000).into_bytes(), b"<y/>".to_vec());
    open().replace("t", &[("a.dat".into(), long.clone()), ("b.xml".into(), short.clone())]).unwrap();
    assert!(get("a.dat") == long && get("b.xml") == short);
    assert_eq!(get("w_other.ytd"), ytd("w_other", 7));
    let o = Rpf::open(&f).unwrap();
    assert_eq!(o.read(o.find("zz.ytd").unwrap()).unwrap(), ytd("zz", 1));
    assert!(o.replace("t", &[("in.rpf".into(), b"x".to_vec())]).is_err(), "вкладений архів цілком не міняємо");
    Journal::new(&f).rollback_last().unwrap();
    assert!(fs::read(&f).unwrap() == before);
}

/// Правка редуксу лежить під модом: вимкнений мод її не губить, а відкат повертає і файл, і основу.
#[test]
fn edit_under_mod() {
    let d = dir("under");
    let f = d.join("weapons.rpf");
    fs::write(&f, weapons()).unwrap();
    let before = fs::read(&f).unwrap();
    let m = d.join("skin/w_gun_tint.png");
    png(&m, 64, 64);
    let apply = |layers: &[Vec<PathBuf>]| {
        let r = Rpf::open(&f).unwrap();
        let b = Bases::new(&r, &f);
        let e = targets(&r, &[m.clone()]).unwrap().into_keys().collect();
        let items = compose(&r, &b, &e, layers).unwrap();
        let id = r.replace("t", &items).unwrap();
        for (n, x) in &items { b.wrote(n, x).unwrap() }
        id
    };
    let get = || { let r = Rpf::open(&f).unwrap(); r.read(r.find("w_gun.ytd").unwrap()).unwrap() };
    let orig = get();
    apply(&[vec![m.clone()]]);
    let modded = get();
    // Правка основи з увімкненим модом, а потім мод вимикають.
    let edit = ytd("w_gun_tint", 9);
    let r = Rpf::open(&f).unwrap();
    let b = Bases::new(&r, &f);
    assert!(b.tracked("w_gun.ytd"));
    let old = b.set(&r, "w_gun.ytd", &edit).unwrap();
    assert_eq!(old, orig);
    assert!(get() == modded, "поки мод увімкнено, видно його");
    let id = apply(&[]);
    b.keep("w_gun.ytd", id, &old).unwrap();
    assert!(get() == edit);
    Journal::new(&f).rollback_last().unwrap();
    hudplus::layers::undo(&f, id).unwrap();
    b.resync(&Rpf::open(&f).unwrap()).unwrap();
    apply(&[]);
    assert!(get() == orig, "після відкату основа знову оригінальна");
    while Journal::new(&f).rollback_last().unwrap().is_some() {}
    assert!(fs::read(&f).unwrap() == before);
}

/// Розсипані файли з ZIP складаються в архів, а модель із пака ставиться й знімається разом із текстурою.
#[test]
fn loose_files_and_models() {
    let d = dir("loose");
    let w = |n: &str, b: &[u8]| { let p = d.join(n); fs::write(&p, b).unwrap(); p };
    let mut ydr = ytd("x", 3); ydr[4] = 165;
    let mut big = b"RSC7".to_vec(); big.extend([13, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 0xD0]); big.resize(0x1234567, 9);
    let list = vec![("red/w_gun.ytd".to_string(), w("a", &ytd("w_gun_tint", 9))), ("red/w_gun_hi.ydr".into(), w("b", &ydr)), ("blue/w_gun.ytd".into(), w("c", &ytd("w_gun_tint", 5))), ("big.ytd".into(), w("e", &big)), ("read me.txt".into(), w("f", b"hi"))];
    let p = d.join("skins.rpf");
    hudplus::rpf::build(&list, &p).unwrap();
    let r = Rpf::open(&p).unwrap();
    for (n, f) in &list { assert!(r.read(r.find(n).unwrap()).unwrap() == fs::read(f).unwrap(), "{n}") }
    let g = d.join("weapons.rpf");
    let old = ytd("m", 1);
    fs::write(&g, rpf(&[("w_gun.ytd", ytd("w_gun_tint", 0)), ("w_gun_hi.ydr", old.clone())])).unwrap();
    let mine = vec![w("w_gun.ytd", &ytd("w_gun_tint", 9)), w("w_gun_hi.ydr", &ydr)];
    for (l, want) in [(vec![mine.clone()], &ydr), (vec![], &old)] {
        let r = Rpf::open(&g).unwrap();
        let b = Bases::new(&r, &g);
        let t = targets(&r, &mine).unwrap();
        assert_eq!(t.len(), 2);
        let items = compose(&r, &b, &t.into_keys().collect(), &l).unwrap();
        assert_eq!(items.len(), 2);
        r.replace("t", &items).unwrap();
        for (n, x) in &items { b.wrote(n, x).unwrap() }
        let r = Rpf::open(&g).unwrap();
        assert!(&r.read(r.find("w_gun_hi.ydr").unwrap()).unwrap() == want);
    }
}

/// Чужі програми лишають в архівах дрібний безлад: чужу позначку шифрування, зіпсовану назву.
#[test]
fn untidy_archives() {
    let d = dir("untidy");
    let mut inner = rpf(&[("w_gun.ytd", ytd("w_gun", 1)), ("zz.dat", b"text".to_vec())]);
    inner[12..16].copy_from_slice(&0x5058_4643u32.to_le_bytes());
    // Назва другого файлу вказує в нікуди.
    let o = (0..3).map(|i| 16 + i * 16).find(|o| u32::from_le_bytes(inner[o + 4..o + 8].try_into().unwrap()) != 0x7FFF_FF00 && inner[o + 7] >> 7 == 0).unwrap();
    inner[o..o + 2].copy_from_slice(&0xFFF0u16.to_le_bytes());
    let f = d.join("dlc.rpf");
    fs::write(&f, rpf(&[("weapons.rpf", inner)])).unwrap();
    let r = Rpf::open(&f.join("weapons.rpf")).unwrap();
    assert_eq!(r.read(r.find("w_gun.ytd").unwrap()).unwrap(), ytd("w_gun", 1));
    assert_eq!(r.entries().len(), 3);
}

#[test]
fn factory_archives_and_originals() {
    let g = fake();
    let d = dir("factory");
    let inner = g.archive(weapons(), "weapons.rpf");
    let f = d.join("dlc.rpf");
    fs::write(&f, g.archive(rpf(&[("weapons.rpf", inner)]), "dlc.rpf")).unwrap();
    hudplus::keys::set(Keys::raw(&[7; 32], &g.ng, &g.tables));
    let at = f.join("weapons.rpf");
    assert!(Rpf::open(&at).unwrap().factory());
    // Своя заміна відкриває архів, але він лишається стандартним, а оригінал читається зі сховища.
    let r = Rpf::open(&at).unwrap();
    let e = r.entries().iter().find(|e| e.path.ends_with(".ytd")).unwrap().path.clone();
    let (b, was) = (Bases::new(&r, &at), r.read(r.find(&e).unwrap()).unwrap());
    b.get(&r, &e).unwrap();
    let mut y = Ytd::parse(&was).unwrap();
    let t = y.textures[0].name.clone();
    y.set(&t, &image::RgbaImage::from_pixel(64, 64, image::Rgba([9, 200, 9, 255]))).unwrap();
    let new = y.pack().unwrap();
    r.replace("x", &[(e.clone(), new.clone())]).unwrap();
    b.wrote(&e, &new).unwrap();
    let r = Rpf::open(&at).unwrap();
    assert!(!r.encrypted() && r.factory());
    assert!(r.read(r.find(&e).unwrap()).unwrap() == new && b.original(&r, &e).unwrap() == was);
    // Архів, який зберегли іншою програмою, стандартним не вважаємо, навіть після змін HUD+.
    let o = d.join("open.rpf");
    fs::write(&o, weapons()).unwrap();
    let r = Rpf::open(&o).unwrap();
    assert!(!r.factory());
    r.replace("x", &[(e.clone(), new)]).unwrap();
    assert!(!Rpf::open(&o).unwrap().factory());
}

/// Найпростіша модель з матеріалами: (назва текстури, сила світіння або None).
fn lamp(mats: &[(&str, Option<f32>)]) -> Vec<u8> {
    use hudplus::keys::joaat;
    let mut d = vec![0u8; 8192];
    let p = |v: usize| 0x5000_0000u64 + v as u64;
    let put = |d: &mut Vec<u8>, o: usize, b: &[u8]| d[o..o + b.len()].copy_from_slice(b);
    put(&mut d, 0x10, &p(0x100).to_le_bytes());
    put(&mut d, 0x110, &p(0x140).to_le_bytes());
    put(&mut d, 0x118, &(mats.len() as u16).to_le_bytes());
    for (i, (tex, v)) in mats.iter().enumerate() {
        let (s, q) = (0x200 + i * 0x200, 0x240 + i * 0x200);
        put(&mut d, 0x140 + i * 8, &p(s).to_le_bytes());
        put(&mut d, s, &p(q).to_le_bytes());
        put(&mut d, s + 8, &joaat(if v.is_some() { "emissivestrong" } else { "default" }).to_le_bytes());
        d[s + 0x10] = 1 + v.is_some() as u8;
        let (t, n) = (q + 0x80, q + 0xC0);
        put(&mut d, q + 8, &p(t).to_le_bytes());
        put(&mut d, t + 0x28, &p(n).to_le_bytes());
        put(&mut d, n, tex.as_bytes());
        let count = 1 + v.is_some() as usize;
        let names = q + count * 16 + v.is_some() as usize * 16;
        put(&mut d, names, &joaat("DiffuseSampler").to_le_bytes());
        if let Some(v) = v {
            d[q + 16] = 1;
            put(&mut d, q + 24, &p(q + 32).to_le_bytes());
            put(&mut d, q + 32, &v.to_le_bytes());
            put(&mut d, q + 36, &7.5f32.to_le_bytes());
            put(&mut d, names + 4, &joaat("emissiveMultiplier").to_le_bytes());
        }
    }
    let mut x = b"RSC7".to_vec();
    for u in [165u32, 1 << 17, 0] { x.extend(u.to_le_bytes()) }
    let mut e = flate2::write::DeflateEncoder::new(x, flate2::Compression::fast());
    e.write_all(&d).unwrap();
    e.finish().unwrap()
}
fn raw(x: &[u8]) -> Vec<u8> { let mut o = vec![]; std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&x[16..]), &mut o).unwrap(); o }

#[test]
fn glow_strength() {
    use hudplus::ydr::{glows, set_glow, Model};
    use std::collections::BTreeMap;
    // Ті самі матеріали, але в іншому порядку: так буває у звичайній моделі та _hi.
    let (lo, hi) = (lamp(&[("Gun", None), ("Gun", Some(3.0)), ("Gun", Some(1.8)), ("Mag", Some(3.0))]), lamp(&[("gun", Some(1.8)), ("gun", Some(3.0)), ("mag", Some(3.0))]));
    let g = glows(&lo).unwrap();
    assert!(g.len() == 3 && g == glows(&hi).unwrap(), "{g:?}");
    let key = g.keys().find(|k| k.contains("|gun|3")).unwrap().clone();
    let want = BTreeMap::from([(key.clone(), 42.5f32)]);
    for x in [&lo, &hi] {
        let y = set_glow(x, &want).unwrap();
        assert_eq!(x[..16], y[..16]);
        let (a, b) = (raw(x), raw(&y));
        // Змінилося рівно одне число, його сусіди й решта байтів ті самі.
        let at: Vec<usize> = (0..a.len()).filter(|i| a[*i] != b[*i]).collect();
        assert!(a.len() == b.len() && !at.is_empty() && at.last().unwrap() - at[0] < 4);
        let mut v: Vec<f32> = glows(&y).unwrap().into_values().collect();
        v.sort_by(f32::total_cmp);
        assert_eq!(v, [1.8, 3.0, 42.5]);
        Model::parse(&y).unwrap();
        // Без налаштувань або зі значенням автора файл лишається байт у байт.
        assert!(&set_glow(x, &BTreeMap::new()).unwrap() == x && &set_glow(x, &BTreeMap::from([(key.clone(), 3.0)])).unwrap() == x);
        assert!(set_glow(x, &BTreeMap::from([(key.clone(), f32::NAN)])).is_err());
    }
    // Модель без світіння не ламається й нічого не показує.
    let plain = lamp(&[("gun", None)]);
    assert!(glows(&plain).unwrap().is_empty() && set_glow(&plain, &want).unwrap() == plain);
    assert!(glows(b"junk").is_err());
    // Вимкнене автором світіння вмикати нема чого.
    assert!(glows(&lamp(&[("gun", Some(0.0))])).unwrap().is_empty());
}

#[test]
fn tidy_after_mods() {
    let d = dir("tidy");
    let f = d.join("dlc.rpf");
    // Вкладений архів посередині: перший запис копіює його в кінець.
    let start = rpf(&[("weapons.rpf", weapons()), ("setup2.xml", b"<x/>".to_vec())]);
    let a = f.join("weapons.rpf");
    let (red, blue) = (color(&d.join("a"), [248, 0, 0]), color(&d.join("b"), [0, 0, 248]));
    let apply = |label: &str, layers: &[Vec<PathBuf>]| {
        let r = Rpf::open(&a).unwrap();
        let b = Bases::new(&r, &a);
        let e = targets(&r, &red).unwrap().into_keys().collect();
        let items = compose(&r, &b, &e, layers).unwrap();
        r.replace(label, &items).unwrap();
        for (n, x) in &items { b.wrote(n, x).unwrap() }
    };
    let j = Journal::new(&f);
    let (mine, same) = (|l: &str| l.starts_with("m"), || fs::read(&f).unwrap() == start);
    let fresh = || { let _ = fs::remove_dir_all(j.dir()); fs::write(&f, &start).unwrap() };
    let touch = || { let t = std::time::SystemTime::now() + std::time::Duration::from_secs(60); fs::File::options().write(true).open(&f).unwrap().set_modified(t).unwrap() };
    fresh();
    assert!(!tidy(&f, mine).unwrap());
    apply("m1", &[red.clone()]);
    apply("m2", &[red.clone(), blue.clone()]);
    assert!(!tidy(&f, mine).unwrap(), "мод ще стоїть");
    apply("m3", &[]);
    assert!(!same());
    assert!(!tidy(&f, |_| false).unwrap(), "чужі записи не чіпаємо");
    assert!(tidy(&f, mine).unwrap() && same() && !j.dir().exists());
    // Повний відкат перервало: наступне відкриття його довершує.
    apply("m1", &[red.clone()]);
    apply("m2", &[]);
    fs::write(j.dir().join("wiping"), b"").unwrap();
    j.rollback_last().unwrap();
    Rpf::open_safe(&f).unwrap();
    assert!(same() && !j.dir().exists());
    // Після нас архів міняла інша програма.
    apply("m1", &[red.clone()]);
    apply("m2", &[]);
    touch();
    assert!(!tidy(&f, mine).unwrap());
    // Або між нашими записами.
    fresh();
    apply("m1", &[red.clone()]);
    touch();
    apply("m2", &[]);
    assert!(j.dir().join("foreign").exists() && !tidy(&f, mine).unwrap());
}
