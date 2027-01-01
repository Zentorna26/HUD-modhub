//! Файли інтерфейсу гри .gfx (Scaleform). Потрібні лише посилання на інші файли.
use flate2::read::ZlibDecoder;
use std::collections::BTreeSet;
use std::io::Read;

/// Назви файлів .gfx, без яких цей файл не працює. У ньому вони записані як «назва.swf».
pub fn links(x: &[u8]) -> BTreeSet<String> {
    let mut d = vec![];
    let body: &[u8] = match x.get(..3) {
        Some(b"GFX" | b"FWS") => x,
        Some(b"CFX" | b"CWS") if x.len() > 8 => { let _ = ZlibDecoder::new(&x[8..]).take(64 << 20).read_to_end(&mut d); &d }
        _ => return BTreeSet::new(),
    };
    body.split(|c| !(c.is_ascii_alphanumeric() || b"_-./".contains(c))).filter_map(|w| {
        let w = std::str::from_utf8(w).ok()?.to_lowercase();
        let n = w.rsplit('/').next()?.strip_suffix(".swf")?.to_string();
        (!n.is_empty()).then(|| format!("{n}.gfx"))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn finds_links() {
        let body = b"\0\x07minimap.swf\0blips.dds\0../store/Pause_Menu.swf\0plain\0.swf\0";
        let want: BTreeSet<String> = ["minimap.gfx", "pause_menu.gfx"].map(String::from).into();
        assert_eq!(links(&[b"GFX\x08....", &body[..]].concat()), want);
        let mut z = flate2::write::ZlibEncoder::new(b"CFX\x08....".to_vec(), flate2::Compression::fast());
        z.write_all(body).unwrap();
        assert_eq!(links(&z.finish().unwrap()), want);
        assert!(links(b"RSC7 minimap.swf").is_empty() && links(b"").is_empty());
    }
}
