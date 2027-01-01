//! Черга: що ввімкнути, вимкнути чи видалити, щойно закриють гру.
use crate::{batch, mods, redux, say, App, Res};
use anyhow::Result;
use hudplus::game_running;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Job { /** mod | project | batch | redux */ pub kind: String, pub id: String, /** on | top | off | remove | swap */ pub action: String, pub name: String, /** Що саме ставити, якщо це набір. */ #[serde(default, skip_serializing_if = "Option::is_none")] pub plan: Option<batch::Plan> }

/// Ставить у чергу. Нове рішення про той самий скін замінює попереднє.
pub fn add(app: &AppHandle, s: &App, jobs: Vec<Job>) -> Result<()> {
    s.edit(|c| {
        for j in jobs {
            c.queue.retain(|q| q.kind != j.kind || q.id != j.id);
            if j.kind == "batch" || j.kind == "redux" { c.queue.push(j); continue }
            let on = if j.kind == "project" { c.projects.iter().find(|p| p.id == j.id).map(|p| p.auto) } else { c.mods.iter().find(|m| m.manifest.id == j.id).map(|m| m.enabled) };
            // Повернули, як є зараз: робити нічого не треба.
            let idle = match j.action.as_str() { "on" => on == Some(true), "off" => on == Some(false), _ => false };
            if on.is_some() && !idle { c.queue.push(j) }
        }
        Ok(())
    })?;
    let _ = app.emit("projects", ());
    Ok(())
}
pub fn drop_project(s: &App, id: &str) -> Result<bool> {
    s.edit(|c| { let n = c.queue.len(); c.queue.retain(|q| q.kind != "project" || q.id != id); Ok(c.queue.len() != n) })
}
/// Виконує чергу по порядку. Повертає те, що не вдалося: його варто спробувати ще раз.
pub fn run(app: &AppHandle, s: &App) -> Vec<String> {
    let mut failed = vec![];
    let list = s.config.lock().unwrap().queue.clone();
    let mut i = 0;
    while i < list.len() {
        if game_running() { return vec![] }
        let j = &list[i];
        // Однакові дії поспіль виконуємо разом: так кожен архів переписується один раз.
        let n = if j.kind == "mod" { list[i..].iter().take_while(|x| x.kind == "mod" && x.action == j.action).count() } else { 1 };
        let part = &list[i..i + n];
        if j.kind == "batch" || j.kind == "redux" {
            // Набір ставиться весь або ніяк, тому те, що йому не вдалося частково, повторювати нема сенсу.
            let r = match &j.plan { _ if j.kind == "redux" => redux::queued(app, s, &j.id, j.action == "on").map(|_| vec![]), Some(p) if j.action == "swap" => batch::swap(app, s, p.clone()).map(|_| vec![]), Some(p) => batch::install(app, s, p.clone()).map(|o| o.failed), None => batch::undo(app, s, j.id.clone()).map(|_| vec![]) };
            match r {
                Ok(f) => { failed.extend(f); let _ = s.edit(|c| { c.queue.retain(|q| q != j); Ok(()) }); }
                Err(e) => failed.push(format!("{}: {e}", j.name)),
            }
            i += 1;
            continue;
        }
        let r: Result<Vec<String>> = if j.kind == "project" { crate::turn_off(app, s, &j.id).map(|_| vec![]) } else { mods::set_many(app, s, &part.iter().map(|j| j.id.clone()).collect::<Vec<_>>(), &j.action).map(|m| m.failed) };
        match r {
            Ok(f) if f.is_empty() => { let _ = s.edit(|c| { c.queue.retain(|q| !part.contains(q)); Ok(()) }); }
            Ok(f) => failed.extend(f),
            Err(e) => failed.push(format!("{}: {e:#}", j.name)),
        }
        i += n;
    }
    failed
}
/// Скасовує всю чергу або одну дію.
#[tauri::command(async)]
pub fn queue_clear(app: AppHandle, s: State<App>, kind: Option<String>, id: Option<String>) -> Res<()> {
    let gone: Vec<Job> = s.config.lock().unwrap().queue.iter().filter(|q| kind.as_ref().map_or(true, |k| *k == q.kind) && id.as_ref().map_or(true, |i| *i == q.id)).cloned().collect();
    say(s.edit(|c| { c.queue.retain(|q| !gone.contains(q)); Ok(()) }))?;
    for j in gone.iter().filter(|j| j.kind == "project") { s.set(&app, &j.id, "idle", "Скін у грі", vec![]) }
    let _ = app.emit("projects", ());
    Ok(())
}
