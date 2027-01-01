//! Папка проєкту: PNG з назвою текстури потрапляють у всі .ytd, де така текстура є.
use crate::{rpf::{Kind, Rpf}, ydr::Model, ytd::Ytd};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut v: Vec<_> = std::fs::read_dir(dir).with_context(|| format!("не знайдено папку {}", dir.display()))?.filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| ["png", "ytd", "ydr"].iter().any(|e| x.eq_ignore_ascii_case(e)))).collect();
    v.sort();
    Ok(v)
}

/// Готує нові .ytd. Повертає лише ті, що справді відрізняються від архіву.
pub fn build(rpf: &Rpf, paths: &[PathBuf]) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>)> {
    ensure!(!paths.is_empty(), "у папці немає PNG, YTD чи YDR");
    let mut raw: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut log = vec![];
    let is = |p: &&PathBuf, x: &str| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(x));
    for p in paths.iter().filter(|p| !is(p, "png")) {
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        let e = rpf.entries().iter().find(|e| e.name().eq_ignore_ascii_case(&n)).with_context(|| format!("в архіві немає файлу {n}"))?;
        let x = std::fs::read(p)?;
        if is(&p, "ydr") { Model::parse(&x).with_context(|| n.clone())?; } else { Ytd::parse(&x).with_context(|| n.clone())?; }
        log.push(format!("{n}: весь файл"));
        raw.insert(e.path.clone(), x);
    }
    let pngs: Vec<_> = paths.iter().filter(|p| is(p, "png")).collect();
    if !pngs.is_empty() {
        let names: Vec<String> = pngs.iter().map(|p| p.file_stem().unwrap().to_string_lossy().to_lowercase()).collect();
        let mut hit = vec![false; pngs.len()];
        for e in rpf.entries().iter().filter(|e| matches!(e.kind, Kind::Res { .. }) && e.path.to_lowercase().ends_with(".ytd")) {
            // Назва текстури починається з назви .ytd без «+hi»: так не розпаковуємо весь архів.
            let base = e.path.rsplit('/').next().unwrap().to_lowercase().replace("+hi", "").replace(".ytd", "");
            // mag1 і mag2 мають спільні текстури «…_mag».
            let base = base.trim_end_matches(|c: char| c.is_ascii_digit());
            if !names.iter().any(|n| n.starts_with(base)) { continue }
            let x = match raw.get(&e.path) { Some(x) => x.clone(), None => rpf.read(e)? };
            let mut y = Ytd::parse(&x).with_context(|| e.path.clone())?;
            let mut changed = false;
            for (i, n) in names.iter().enumerate() {
                if y.textures.iter().any(|t| t.name.eq_ignore_ascii_case(n)) {
                    let im = image::open(pngs[i]).with_context(|| format!("не вдалося прочитати {}", pngs[i].display()))?.to_rgba8();
                    y.set(n, &im)?;
                    log.push(format!("{n}.png → {}", e.path));
                    (hit[i], changed) = (true, true);
                }
            }
            if changed { raw.insert(e.path.clone(), y.pack()?); }
        }
        if let Some(i) = hit.iter().position(|h| !h) {
            bail!("{}.png: в архіві немає текстури з такою назвою", names[i]);
        }
    }
    let mut out = vec![];
    for (n, x) in raw {
        if rpf.read(rpf.find(&n)?)? != x { out.push((n, x)) }
    }
    Ok((out, log))
}
