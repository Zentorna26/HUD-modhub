//! Автооновлення з GitHub Releases.
//! Беремо лише файли з власного репозиторію через HTTPS і звіряємо їх із SHA256.txt того ж релізу.
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

/// Змінна потрібна лише тестовій збірці, у готовій програмі адреса незмінна.
const BASE: &str = match option_env!("HUDPLUS_TEST_UPDATE_URL") {
    Some(u) => u,
    None => "https://github.com/Zentorna26/HUD-modhub/releases",
};
const MAX: u64 = 200 << 20;

#[derive(Serialize, Clone, Default)]
pub struct Progress {
    /// checking | none | download | install | error | offline
    pub phase: &'static str,
    pub version: String,
    pub percent: u8,
    pub text: String,
}

pub struct Found {
    pub version: String,
    name: String,
    hash: String,
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .build()
        .new_agent()
}

fn numbers(v: &str) -> Option<Vec<u32>> {
    let n: Option<Vec<u32>> = v.split('.').map(|x| x.parse().ok()).collect();
    n.filter(|n| n.len() == 3)
}
pub fn newer(a: &str, b: &str) -> bool {
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b)
}

/// Рядок SHA256.txt: «хеш *HUDplus-ModHub-0.1.2-setup.exe»
fn pick(list: &str, kind: &str) -> Option<Found> {
    list.lines().find_map(|l| {
        let (hash, name) = l.split_once(' ')?;
        let name = name.trim_start_matches([' ', '*']).trim();
        let version = name.strip_prefix("HUDplus-ModHub-")?.strip_suffix(&format!("-{kind}.exe"))?;
        numbers(version)?;
        (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Found { version: version.into(), name: name.into(), hash: hash.to_lowercase() })
    })
}

fn installed() -> bool {
    std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("uninstall.exe").is_file())).unwrap_or(false)
}

/// Err означає, що перевірити не вдалося (немає мережі або реліз недоступний).
pub fn check(current: &str) -> Result<Option<Found>> {
    let list = agent().get(format!("{BASE}/latest/download/SHA256.txt")).call()?.body_mut().with_config().limit(64 << 10).read_to_string()?;
    Ok(pick(&list, if installed() { "setup" } else { "portable" }).filter(|f| newer(&f.version, current)))
}

fn download(f: &Found, to: &Path, mut progress: impl FnMut(u8)) -> Result<()> {
    let mut r = agent().get(format!("{BASE}/download/v{}/{}", f.version, f.name)).call().context("не вдалося завантажити оновлення")?;
    let total = r.body().content_length().unwrap_or(0);
    ensure!(total <= MAX, "файл оновлення завеликий");
    let mut src = r.body_mut().with_config().limit(MAX).reader();
    let (mut out, mut h, mut buf, mut n, mut shown) = (fs::File::create(to)?, Sha256::new(), vec![0; 64 << 10], 0u64, 0);
    loop {
        let k = src.read(&mut buf).context("завантаження перервалося")?;
        if k == 0 { break }
        out.write_all(&buf[..k])?;
        h.update(&buf[..k]);
        n += k as u64;
        let p = if total > 0 { (n * 100 / total).min(100) as u8 } else { 0 };
        if p != shown { shown = p; progress(p) }
    }
    out.sync_all()?;
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(got == f.hash, "контрольна сума оновлення не збігається, файл відхилено");
    Ok(())
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut n = exe.file_name().unwrap_or_default().to_os_string();
    n.push(suffix);
    exe.with_file_name(n)
}
/// Прибирає попередню версію після вдалого оновлення.
pub fn cleanup() {
    if let Ok(e) = std::env::current_exe() {
        let _ = fs::remove_file(sibling(&e, ".old"));
        let _ = fs::remove_file(sibling(&e, ".new"));
    }
    let _ = fs::remove_dir_all(temp());
}
fn temp() -> PathBuf {
    std::env::temp_dir().join("hudplus-update")
}

/// Готує файл нової версії. Програму ще не змінює.
pub fn fetch(f: &Found, progress: impl FnMut(u8)) -> Result<PathBuf> {
    let to = if installed() {
        fs::create_dir_all(temp())?;
        temp().join(&f.name)
    } else {
        sibling(&std::env::current_exe()?, ".new")
    };
    let r = download(f, &to, progress);
    if r.is_err() { let _ = fs::remove_file(&to); }
    r.map(|_| to)
}

/// Ставить нову версію й запускає її. Після Ok програму треба одразу закрити.
pub fn install(file: &Path) -> Result<()> {
    if installed() {
        Command::new(file).args(["/P", "/R", "/UPDATE"]).spawn().context("не вдалося запустити встановлення")?;
        return Ok(());
    }
    #[cfg(unix)]
    fs::set_permissions(file, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    let exe = std::env::current_exe()?;
    let old = sibling(&exe, ".old");
    let _ = fs::remove_file(&old);
    // Windows дозволяє перейменувати запущений файл, але не замінити його.
    fs::rename(&exe, &old).context("немає доступу до папки програми")?;
    let done = fs::rename(file, &exe).map_err(anyhow::Error::from).and_then(|_| Ok(Command::new(&exe).spawn()?));
    if let Err(e) = done {
        let _ = fs::remove_file(&exe);
        fs::rename(&old, &exe).context("не вдалося повернути попередню версію")?;
        return Err(e.context("не вдалося запустити нову версію, залишаємо попередню"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("0.1.10", "0.1.9") && newer("1.0.0", "0.9.9"));
        assert!(!newer("0.1.2", "0.1.2") && !newer("0.1.1", "0.1.2") && !newer("0.2", "0.1.2") && !newer("x.1.1", "0.0.1"));
    }
    #[test]
    fn list() {
        let h = "a".repeat(64);
        let t = format!("{h} *HUDplus-ModHub-0.1.2-portable.exe\r\n{h}  HUDplus-ModHub-0.1.2-setup.exe\n");
        assert_eq!(pick(&t, "setup").unwrap().version, "0.1.2");
        assert_eq!(pick(&t, "portable").unwrap().name, "HUDplus-ModHub-0.1.2-portable.exe");
        assert!(pick(&format!("{h} *HUDplus-ModHub-../../x-setup.exe"), "setup").is_none());
        assert!(pick("<html>Not Found</html>", "setup").is_none());
        assert!(pick("abc *HUDplus-ModHub-0.1.2-setup.exe", "setup").is_none());
    }
}
