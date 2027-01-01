//! Ядро HUD+ ModHub.
pub mod gfx;
pub mod journal;
pub mod keys;
pub mod layers;
pub mod project;
pub mod rpf;
pub mod ydr;
pub mod ytd;

/// Чи запущено гру, клієнт мультиплеєра або OpenIV: тоді архіви чіпати не можна.
pub fn game_running() -> bool {
    let mut s = sysinfo::System::new();
    s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
    let hit = s.processes().values().any(|p| {
        let n = p.name().to_string_lossy().to_lowercase();
        ["gta5", "ragemp", "altv", "fivem"].iter().any(|x| n.starts_with(x)) || n == "openiv.exe"
    });
    hit
}
