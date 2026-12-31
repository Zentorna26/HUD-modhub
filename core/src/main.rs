use anyhow::{Context, Result};
use hudplus::{game_running, journal::Journal, project, rpf::{Kind, Rpf}, ytd::Ytd};
use std::{collections::HashMap, io::Write, path::{Path, PathBuf}, thread::sleep, time::{Duration, SystemTime}};

const HELP: &str = "HUD+ ядро 0.1

  hudplus list     <архів> [фільтр]           файли в архіві
  hudplus textures <архів> <файл.ytd> <папка> зберегти текстури як PNG
  hudplus export   <архів> <файл> <куди>      дістати файл з архіву
  hudplus apply    <архів> <папка>            вставити PNG та YTD з папки
  hudplus watch    <архів> <папка>            стежити за папкою й вставляти зміни
  hudplus history  <архів>                    що змінено
  hudplus rollback <архів> [all]              повернути попередній стан

<архів> може бути вкладеним: ...\\patchday8ng\\dlc.rpf\\x64\\models\\cdimages\\weapons.rpf";

fn open(p: &Path) -> Result<Rpf> {
    let r = Rpf::open(p)?;
    if Journal::new(&r.file).recover()? {
        println!("Попередній запис було перервано. Архів повернуто до цілого стану.");
        return Rpf::open(p);
    }
    Ok(r)
}

fn apply(archive: &Path, files: &[PathBuf]) -> Result<bool> {
    let r = open(archive)?;
    let (items, log) = project::build(&r, files)?;
    log.iter().for_each(|l| println!("  {l}"));
    if items.is_empty() {
        println!("В архіві вже ці самі текстури.");
        return Ok(false);
    }
    let label = items.iter().map(|i| i.0.as_str()).collect::<Vec<_>>().join(", ");
    let id = r.replace(&label, &items)?;
    println!("Готово, зміна №{id}. Оригінальні дані збережено.");
    Ok(true)
}

fn watch(archive: &Path, dir: &Path) -> Result<()> {
    println!("Стежу за {}. Зупинити: Ctrl+C", dir.display());
    let mut seen: HashMap<PathBuf, SystemTime> = HashMap::new();
    let mut told = false;
    loop {
        let now: HashMap<_, _> = project::files(dir)?.into_iter().filter_map(|p| Some((p.clone(), p.metadata().ok()?.modified().ok()?))).collect();
        let mut fresh: Vec<_> = now.iter().filter(|(p, t)| seen.get(*p) != Some(t)).map(|(p, _)| p.clone()).collect();
        fresh.sort();
        // Чекаємо, поки редактор допише файл.
        let quiet = now.values().all(|t| t.elapsed().map_or(true, |e| e > Duration::from_millis(900)));
        if !fresh.is_empty() && quiet {
            if game_running() {
                if !told { println!("Зміни є, але гра або OpenIV запущені. Вставлю, щойно закриєте.") }
                told = true;
            } else {
                told = false;
                if let Err(e) = apply(archive, &fresh) { println!("Помилка: {e:#}") }
                seen = now;
            }
        }
        sleep(Duration::from_millis(500));
    }
}

fn run() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(PathBuf::from).context("не вистачає параметрів. Запустіть без параметрів, щоб побачити довідку");
    match a.first().map(String::as_str) {
        Some("list") => {
            let f = a.get(2).map(|s| s.to_lowercase()).unwrap_or_default();
            for e in open(&arg(1)?)?.entries().iter().filter(|e| !matches!(e.kind, Kind::Dir { .. }) && e.path.to_lowercase().contains(&f)) {
                println!("{:>11}  {}", e.size, e.path);
            }
        }
        Some("textures") => {
            let r = open(&arg(1)?)?;
            let y = Ytd::parse(&r.read(r.find(&a.get(2).context("який .ytd?")?.clone())?)?)?;
            let d = arg(3)?;
            std::fs::create_dir_all(&d)?;
            for t in &y.textures {
                let safe: String = t.name.chars().map(|c| if c.is_alphanumeric() || "_-+.".contains(c) { c } else { '_' }).collect();
                y.image(t, 0).save(d.join(format!("{safe}.png")))?;
                println!("{}  {}×{}  {:?}", t.name, t.width, t.height, t.format);
            }
        }
        Some("export") => {
            let r = open(&arg(1)?)?;
            std::fs::write(arg(3)?, r.read(r.find(&a[2])?)?)?;
        }
        Some("apply") => {
            anyhow::ensure!(!game_running(), "закрийте гру та OpenIV");
            apply(&arg(1)?, &project::files(&arg(2)?)?)?;
        }
        Some("watch") => watch(&arg(1)?, &arg(2)?)?,
        Some("history") => {
            let r = open(&arg(1)?)?;
            for x in Journal::new(&r.file).records()? { println!("№{}  {}", x.id, x.label) }
        }
        Some("rollback") => {
            anyhow::ensure!(!game_running(), "закрийте гру та OpenIV");
            let j = Journal::new(&open(&arg(1)?)?.file);
            let mut n = 0;
            while let Some(l) = j.rollback_last()? {
                println!("Повернуто: {l}");
                n += 1;
                if a.get(2).map(String::as_str) != Some("all") { break }
            }
            if n == 0 { println!("Змін немає.") }
        }
        _ => println!("{HELP}"),
    }
    std::io::stdout().flush()?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Помилка: {e:#}");
        std::process::exit(1);
    }
}
