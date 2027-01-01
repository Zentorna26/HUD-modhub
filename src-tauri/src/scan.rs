//! Пошук гри та архівів зі зброєю.
use anyhow::{bail, Result};
use hudplus::rpf::Rpf;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
pub struct Weapon {
    pub name: String,
    pub archive: PathBuf,
    /// Найновіший архів із цією зброєю: саме його показує гра.
    pub main: bool,
    /// Чи є окремі текстури .ytd, тобто чи можна зробити проєкт.
    pub skin: bool,
}
#[derive(Serialize)]
pub struct Scan {
    pub weapons: Vec<Weapon>,
    /// Архіви, зміст яких прочитати не вдалося.
    pub locked: usize,
}

pub fn is_game(p: &Path) -> bool {
    p.join("GTA5.exe").is_file()
}

/// Основа назви: w_ar_x+hi.ytd → w_ar_x
pub fn base(entry: &str) -> String {
    entry.rsplit('/').next().unwrap_or(entry).to_lowercase().trim_end_matches(".ytd").trim_end_matches("+hi").to_string()
}
/// Чи належить .ytd цій зброї (сам корпус або її магазини).
pub fn belongs(entry: &str, weapon: &str) -> bool {
    entry.to_lowercase().ends_with(".ytd") && base(entry).strip_prefix(weapon).is_some_and(|r| r.is_empty() || r.strip_prefix("_mag").is_some_and(|d| d.chars().all(|c| c.is_ascii_digit())))
}

/// Файли зброї, які можна поставити в гру: текстури та моделі корпусу й магазинів.
pub fn part(entry: &str, weapon: &str) -> bool {
    let l = entry.rsplit('/').next().unwrap_or(entry).to_lowercase();
    let Some(s) = l.strip_suffix(".ydr") else { return belongs(entry, weapon) };
    s.strip_prefix(weapon).map(|r| r.trim_end_matches("_hi")).is_some_and(|r| r.is_empty() || r.strip_prefix("_mag").is_some_and(|d| d.chars().all(|c| c.is_ascii_digit())))
}

/// Зброя, якій належить файл корпусу (.ytd або .ydr). Магазини самі по собі зброєю не рахуємо.
pub fn gun(entry: &str) -> Option<String> {
    let b = base(entry);
    let b = if let Some(m) = b.strip_suffix(".ydr") { m.trim_end_matches("_hi").to_string() } else if entry.to_lowercase().ends_with(".ytd") { b } else { return None };
    let mag = b.rsplit_once("_mag").is_some_and(|(_, d)| d.starts_with(|c: char| c.is_ascii_digit()) && d.split('_').count() <= 2);
    (b.starts_with("w_") && !mag).then_some(b)
}

fn weapons(r: &Rpf, archive: &Path, out: &mut Vec<Weapon>) {
    let mut names: Vec<_> = r.entries().iter().filter_map(|e| gun(&e.path)).collect();
    names.sort();
    names.dedup();
    out.extend(names.into_iter().map(|name| Weapon { skin: r.entries().iter().any(|e| belongs(&e.path, &name)), name, archive: archive.to_path_buf(), main: false }));
}

pub fn archive(p: &Path, s: &mut Scan) {
    let Ok(r) = Rpf::open(p) else { s.locked += 1; return };
    weapons(&r, p, &mut s.weapons);
    // У зашифрованих архівах гри зброя лежить лише у файлах на кшталт weapons.rpf, решту не відкриваємо.
    let all = !r.encrypted();
    for e in r.inner().filter(|e| all || e.path.to_lowercase().contains("weapon")) {
        let q = p.join(&e.path);
        match Rpf::open(&q) {
            Ok(i) => weapons(&i, &q, &mut s.weapons),
            Err(_) if e.path.to_lowercase().contains("weapon") => s.locked += 1,
            Err(_) => {}
        }
    }
}

pub fn run(root: &Path) -> Result<Scan> {
    let mut s = Scan { weapons: vec![], locked: 0 };
    if root.is_file() {
        archive(root, &mut s);
        if s.weapons.is_empty() {
            Rpf::open(root)?;
            bail!("у цьому архіві немає текстур зброї");
        }
        s.weapons.iter_mut().for_each(|w| w.main = true);
        return Ok(s);
    }
    for f in files(root) {
        archive(&f, &mut s);
    }
    s.weapons.sort_by(|a, b| a.name.cmp(&b.name).then(rank(&b.archive).cmp(&rank(&a.archive))).then(a.archive.cmp(&b.archive)));
    for i in 0..s.weapons.len() { s.weapons[i].main = i == 0 || s.weapons[i].name != s.weapons[i - 1].name }
    Ok(s)
}

/// Усі окремі архіви гри, в яких може бути зброя або які замінює редукс.
pub fn files(root: &Path) -> Vec<PathBuf> {
    let mut files = vec![root.join("update/update.rpf"), root.join("update/update2.rpf")];
    for dir in ["update/x64/dlcpacks", "x64/dlcpacks"] {
        if let Ok(d) = std::fs::read_dir(root.join(dir)) {
            files.extend(d.filter_map(|e| Some(e.ok()?.path().join("dlc.rpf"))));
        }
    }
    if let Ok(d) = std::fs::read_dir(root) {
        files.extend(d.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|x| x == "rpf")));
    }
    files.retain(|f| f.is_file());
    files.sort();
    files
}

/// Пізніші оновлення гри перекривають попередні: patchday > інші DLC > основні архіви.
pub fn rank(p: &Path) -> u32 {
    let s = p.to_string_lossy().to_lowercase();
    let n = s.split("patchday").nth(1).map(|t| t.chars().take_while(char::is_ascii_digit).collect::<String>()).and_then(|t| t.parse::<u32>().ok());
    n.map_or(s.contains("dlcpacks") as u32, |n| n + 2)
}

pub fn find_game() -> Option<PathBuf> {
    candidates().into_iter().find(|p| is_game(p))
}

#[cfg(windows)]
fn candidates() -> Vec<PathBuf> {
    use winreg::{enums::*, RegKey};
    let mut v: Vec<PathBuf> = vec![];
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    for k in ["SOFTWARE\\WOW6432Node\\Rockstar Games\\Grand Theft Auto V", "SOFTWARE\\WOW6432Node\\Rockstar Games\\GTAV", "SOFTWARE\\Rockstar Games\\Grand Theft Auto V"] {
        if let Ok(k) = lm.open_subkey(k) {
            for n in ["InstallFolder", "InstallFolderSteam", "InstallFolderEpic"] {
                if let Ok(p) = k.get_value::<String, _>(n) {
                    let p = PathBuf::from(p);
                    v.extend(p.parent().map(Path::to_path_buf));
                    v.push(p);
                }
            }
        }
    }
    if let Ok(p) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").and_then(|k| k.get_value::<String, _>("SteamPath")) {
        if let Ok(t) = std::fs::read_to_string(Path::new(&p).join("steamapps/libraryfolders.vdf")) {
            for l in t.lines().filter(|l| l.trim_start().starts_with("\"path\"")) {
                if let Some(x) = l.split('"').nth(3) { v.push(Path::new(&x.replace("\\\\", "\\")).join("steamapps/common/Grand Theft Auto V")) }
            }
        }
    }
    if let Ok(d) = std::fs::read_dir("C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests") {
        for f in d.flatten() {
            let j = std::fs::read(f.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
            if let Some(p) = j.as_ref().and_then(|j| j["InstallLocation"].as_str()) { v.push(p.into()) }
        }
    }
    for d in 'C'..='Z' {
        for p in ["Games", "SteamLibrary\\steamapps\\common", "Epic Games", "Program Files\\Epic Games", "Program Files\\Rockstar Games", "Program Files (x86)\\Steam\\steamapps\\common", "Rockstar Games", ""] {
            for n in ["Grand Theft Auto V", "GTAV"] { v.push(Path::new(&format!("{d}:\\")).join(p).join(n)) }
        }
    }
    v
}
#[cfg(not(windows))]
fn candidates() -> Vec<PathBuf> {
    std::env::var_os("HUDPLUS_GAME").map(PathBuf::from).into_iter().collect()
}
