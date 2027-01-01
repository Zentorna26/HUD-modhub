//! Розділи редуксу як окремі моди та власні редукси, зібрані з частин.
use crate::{open, pack::{self, Manifest}, redux, say, App, Res};
use anyhow::{bail, ensure};
use hudplus::{layers::Bases, rpf::{Kind, Rpf}};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::PathBuf};
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
pub struct Section { path: PathBuf, files: usize, /** Такі самі, як у грі. */ same: usize, /** Немає у файлах гри. */ absent: usize, /** Завеликі або такі, яких моди не міняють. */ skipped: usize }

/// Виймає з редуксу вибрані файли й складає з них мод. Самої гри й редуксу не змінює.
#[tauri::command(async)]
pub fn redux_section(app: AppHandle, s: State<App>, id: String, title: String, files: Vec<(String, String)>) -> Res<Section> {
    say((|| {
        crate::load_keys(&app);
        let _g = s.op.lock().unwrap();
        let c = s.config.lock().unwrap().clone();
        let d = redux::get(&c, &id)?;
        let (from, game) = (redux::place(&app, &s, &id)?, redux::spot(&c, &d)?);
        ensure!(game.is_file(), "у грі немає файлу {}", d.target);
        let key: String = Sha256::digest(format!("{id}|{title}|{files:?}")).iter().take(8).map(|b| format!("{b:02x}")).collect();
        let tmp = app.path().app_cache_dir()?.join("section");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        let mut by: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (a, e) in files { by.entry(a).or_default().insert(e); }
        let mut out = Section { path: PathBuf::new(), files: 0, same: 0, absent: 0, skipped: 0 };
        let (mut places, mut list, mut total) = (BTreeMap::new(), vec![], 0u64);
        for (a, entries) in by {
            let r = open(&redux::inner(&from, &a))?;
            // Порівнюємо з самою грою, навіть якщо її файл зараз замінено редуксом.
            let at = redux::unmasked(&redux::inner(&game, &a));
            let Ok(g) = Rpf::open(&at) else { out.absent += entries.len(); continue };
            // Якщо файл гри вже хтось міняв, однаковий вміст ще не означає стандартний: беремо все.
            let (base, clean) = (Bases::new(&g, &at), g.factory());
            for e in entries {
                if !pack::visual(&a, &e) { out.skipped += 1; continue }
                let (x, Ok(y)) = (r.find(&e)?, g.find(&e)) else { out.absent += 1; continue };
                let res = |k: &Kind| matches!(k, Kind::Res { .. });
                let b = r.read(x)?;
                if res(&x.kind) != res(&y.kind) || b.is_empty() || res(&x.kind) && b.len() >= 0xFF_FFFF { out.skipped += 1; continue }
                if clean && base.original(&g, &y.path)? == b { out.same += 1; continue }
                total += b.len() as u64;
                ensure!(total < 380 << 20, "розділ завеликий: понад 380 МБ. Додайте потрібні файли окремо");
                let leaf: String = e.rsplit('/').next().unwrap().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || "_-+.".contains(c) { c } else { '_' }).collect();
                let n = format!("{:04}-{leaf}", list.len() + 1);
                fs::write(tmp.join(&n), b)?;
                list.push(tmp.join(&n));
                places.insert(n, format!("{}|{a}|{}", d.target, y.path));
            }
        }
        out.files = list.len();
        if list.is_empty() {
            if out.same > 0 { bail!("тут редукс нічого не змінив: файли такі самі, як у вашій грі") }
            if out.absent > 0 { bail!("у файлах вашої гри немає таких файлів, тож замінити нічого. Такий розділ працює лише разом з усім редуксом") }
            bail!("ці файли моди змінювати не можуть. Їх можна поставити лише разом з усім редуксом");
        }
        let m = Manifest { id: format!("part-{key}"), name: title.trim().chars().take(80).collect(), pack: d.name.trim().chars().take(60).collect::<String>().trim().into(), author: "не вказано".into(), version: "1.0.0".into(), category: "redux".into(), description: format!("Частина редуксу «{}».", d.name), places, ..Default::default() };
        out.path = app.path().app_cache_dir()?.join(format!("part-{key}.hudmod"));
        pack::write(m, &list, None, &out.path)?;
        let _ = fs::remove_dir_all(&tmp);
        Ok(out)
    })())
}

/// Власний редукс: список частин. Частина — «mod:id» або «project:id», самі файли лежать у моді чи проєкті.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Build { pub id: String, pub name: String, pub parts: Vec<String> }

#[tauri::command(async)]
pub fn build_save(s: State<App>, id: Option<String>, name: String, parts: Vec<String>) -> Res<Build> {
    say((|| {
        let name = name.trim().to_string();
        ensure!(!name.is_empty() && name.chars().count() <= 60 && !name.chars().any(char::is_control), "назва має містити від 1 до 60 символів");
        let mut seen = BTreeSet::new();
        let parts: Vec<String> = parts.into_iter().filter(|p| (p.starts_with("mod:") || p.starts_with("project:")) && seen.insert(p.clone())).collect();
        s.edit(|c| {
            let b = Build { id: id.clone().unwrap_or_else(|| format!("{:x}", crate::now())), name, parts };
            match c.builds.iter_mut().find(|x| x.id == b.id) { Some(x) => *x = b.clone(), None => { ensure!(id.is_none(), "редукс не знайдено"); c.builds.push(b.clone()) } }
            Ok(b)
        })
    })())
}
/// Прибирає лише сам список: частини лишаються в «Моїх модах» і проєктах.
#[tauri::command(async)]
pub fn build_forget(s: State<App>, id: String) -> Res<()> { say(s.edit(|c| { c.builds.retain(|b| b.id != id); Ok(()) })) }
