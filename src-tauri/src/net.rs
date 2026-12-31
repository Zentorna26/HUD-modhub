//! Завантаження через HTTPS з перевіркою контрольної суми.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::Path, time::Duration};

pub fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .build()
        .new_agent()
}
pub fn hash(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}
/// Невеликий файл цілком у пам'ять.
pub fn bytes(url: &str, max: u64) -> Result<Vec<u8>> {
    Ok(agent().get(url).call()?.body_mut().with_config().limit(max).read_to_vec()?)
}
/// Файл на диск. Якщо сума не збігається, файл видаляється.
pub fn download(url: &str, want: &str, to: &Path, max: u64, mut progress: impl FnMut(u8)) -> Result<()> {
    let mut go = || -> Result<()> {
        let mut r = agent().get(url).call().context("не вдалося завантажити файл")?;
        let total = r.body().content_length().unwrap_or(0);
        ensure!(total <= max, "файл завеликий");
        let mut src = r.body_mut().with_config().limit(max).reader();
        let (mut out, mut h, mut buf, mut n, mut shown) = (fs::File::create(to)?, Sha256::new(), vec![0; 64 << 10], 0u64, 0);
        loop {
            let k = src.read(&mut buf).context("завантаження перервалося")?;
            if k == 0 { break }
            out.write_all(&buf[..k])?;
            h.update(&buf[..k]);
            n += k as u64;
            let p = (n * 100).checked_div(total).unwrap_or(0).min(100) as u8;
            if p != shown { shown = p; progress(p) }
        }
        out.sync_all()?;
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        ensure!(got == want.to_lowercase(), "контрольна сума не збігається, файл відхилено");
        Ok(())
    };
    let r = go();
    if r.is_err() { let _ = fs::remove_file(to); }
    r
}
