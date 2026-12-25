//! Dirt Town mod launcher, for the demo (Steam build 26690600) and the full game (build 27140130).
//!
//!   DirtTownLauncher.exe                       the window: Home (Play), Library, Packs, Problems, Settings
//!   DirtTownLauncher.exe some.dtpack           the window, with that pack opened for import (drag a pack onto the exe)
//!   DirtTownLauncher.exe <command> [--game DIR] ...   no window, for scripts and tests:
//!       games                       the games this launcher knows, what Steam's library folders hold, which is used
//!       status                      which game and build, sideloader, mods, what the last start found
//!       install | remove            the sideloader (version.dll)
//!       restore [--purge]           stock again; --purge also removes the mods folder and the logs. The demo's patched
//!                                   exe and pack are put back from .orig; on the full game no game file is written
//!       list                        the mods, in load order
//!       enable ID.. | disable ID..  switch mods
//!       add DIR [--as ID] [--name N] [--description D] [--author A]    copy a mod folder in
//!       remove-mod ID
//!       inspect FILE                what a pack holds
//!       import FILE [--only a,b] [--allow-plugins]
//!       export FILE [--mods a,b] [--off c,d] [--name N] [--author A] [--with-game-files] [--plain]   default: every mod that is ON; an official build locks the pack unless --plain
//!                                   --off: carried too, but out of the pack's order, so an import installs them switched off
//!       play
//!       gui [--page home|library|maps|controls|packs|problems|settings|help|notes] [--pick ID] [--pack FILE] [--shot OUT.png]
//!           [--view YAW,PITCH,ZOOM]  the window, for pictures; --view holds the 3D view still at that angle (degrees)
//!       controls-md                 the Controls page as Markdown (docs/CONTROLS.md)
//!       maps                        the machines and maps the Maps page offers, and what mods\my_spawns adds
//!       map-add SITE CLASS/KIND [X Z YAW]   add a machine to a map (mods\my_spawns); map-remove N takes the Nth away
//! --game DIR works for every command and either game (a Steam folder or a test copy): which game the folder holds
//! is worked out from its exe. Without --game the game is the one in the launcher's settings, else the one Steam
//! has: the full game when both are installed.
//! For tests: DT_LAUNCHER_STEAM_ROOT=<folder> stands in for Steam's own folder, DT_LAUNCHER_CONFIG=<file> for the
//! launcher's settings file.
//!       report                      the Problems page's COPY REPORT text (no user name or Steam id)
//!       compare-report HOST GUEST    compare two saved Problems reports
//!       deps                        what each mod needs from other mods; what is unmet now
//!       tidy                        what a start does: mods the release beside the launcher dropped go
//!       leftovers [--remove]        mods from older releases the release beside the launcher no longer has
//!       saves | restore-save N      the saves the game set aside in its backup folder; put the Nth back
//!       repair-check                find or cache repair packs and check installed files without applying changes
//!       update [--check] [--launcher-only]   check or install the latest release, optionally updating just the launcher
//! Network: `servers` and `join` (servers.rs, plain HTTP to a dtserver), and the update check (updater.rs, one HTTPS
//! GET to GitHub at start unless switched off under Settings; mod packs download when UPDATE is pressed).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod classic_keys;
mod wardrobe;
mod controls;
mod deps;
mod core;
mod scaling;
mod perf_settings;
mod crew;
mod gui;
mod home_mods;
mod cat_native;
mod equipment_020;
mod locked;
mod news;
mod notes;
mod radio_keep;
mod said;
mod shown;
mod report_compare;
mod servers;
#[cfg(feature = "spawner-studio")]
mod machine_setups;
mod spawns;
mod stuck;
mod updater;
mod viewer;
mod workshop;
mod guard;
mod switches;
mod preflight;
mod tools_health;

use core::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// This start is the first after a self-update (updater::first_start_after_update, 1.4.2).
static AFTER_UPDATE: AtomicBool = AtomicBool::new(false);

/// The command line's start steps that a window start also does: an older sideloader replaced, and after a
/// self-update the base pack fetched and set up when the release's is not installed.
fn cli_start(game: &Path, pr: &Progress) -> Res<()> {
    println!("{}", refresh_sideloader(game).unwrap_or_else(|| "The sideloader is as it should be.".into()));
    if AFTER_UPDATE.swap(false, Ordering::Relaxed) && updater::after_update_needed(game, &game_state(game)) {
        println!("{}", updater::after_update(game, pr, &AtomicBool::new(false))?);
    }
    Ok(())
}
use std::path::{Path, PathBuf};

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(pid: u32) -> i32;
}

fn resolve_game(opt: Option<String>) -> Res<PathBuf> {
    if let Some(g) = opt {
        return Ok(PathBuf::from(g));
    }
    match default_game(&load_config())? {
        Some((p, how)) => {
            println!("no --game: {how}");
            Ok(p)
        }
        None => Err("neither Dirt Town nor Dirt Town Demo was found through Steam; pass --game DIR".into()),
    }
}

/// `games`: the table, what Steam has, and which folder a command without --game would use. Reads only.
fn games_cmd() -> Res<()> {
    println!("launcher {}; carries {}", env!("CARGO_PKG_VERSION"), sideloader_line());
    println!("known games (the preferred first):");
    for g in GAMES {
        println!("  {:15} app {}  build {}  exe {} bytes sha256 {}  pack {} bytes sha256 {}  sideloader knows it: {}", g.name, g.app_id, g.build, g.exe_size, g.exe_sha256, g.pack_size, g.pack_sha256, if sideloader_knows(g) { "yes" } else { "NO" });
    }
    let found = find_games();
    println!("in Steam's library folders: {}", if found.is_empty() { "none" } else { "" });
    for f in &found {
        let look = match guess_game(&f.path) {
            Some((g, how)) if g.build == f.game.build => format!("looks like build {} by {how}", g.build),
            Some((g, how)) => format!("but looks like {} by {how}", g.name),
            None => "its exe has no known size (updated or patched?)".to_string(),
        };
        println!("  {:15} {}  ({}; {look})", f.game.name, f.path.display(), match (f.manifest, f.steam_build) {
            (true, Some(b)) => format!("Steam's manifest: build {b}"),
            (true, None) => "Steam's manifest names it".to_string(),
            _ => "no Steam manifest, only the folder".to_string(),
        });
    }
    match default_game(&load_config()) {
        Ok(Some((p, how))) => println!("without --game: {} ({how})", p.display()),
        Ok(None) => println!("without --game: no game folder (none saved, none found)"),
        Err(x) => println!("without --game: {x}"),
    }
    Ok(())
}

fn cli(args: &[String]) -> Res<()> {
    let flags_with_value = ["--game", "--as", "--name", "--description", "--author", "--only", "--mods", "--off", "--page", "--pick", "--pack", "--shot", "--view"];
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let has = |name: &str| args.iter().any(|a| a == name);
    let mut pos: Vec<String> = Vec::new();
    let mut i = 1;
    while i < args.len() {
        if flags_with_value.contains(&args[i].as_str()) {
            i += 2;
        } else if args[i].starts_with("--") {
            i += 1;
        } else {
            pos.push(args[i].clone());
            i += 1;
        }
    }
    let cmd = args[0].as_str();
    if cmd == "release-notes" {
        // the GitHub release text for a version, from the bundled CHANGES.md (1.5.22)
        let v = pos.first().cloned().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
        let n = notes::bundled(&v).ok_or_else(|| format!("CHANGES.md has no {v}"))?;
        print!("{}", notes::github_body(&n));
        return Ok(());
    }
    if cmd == "inspect" {
        let m = read_pack(Path::new(pos.first().ok_or("inspect FILE")?))?;
        println!("pack \"{}\"{}, format {}, for {} build {}, {} mods:", m.name, if m.author.is_empty() { String::new() } else { format!(" by {}", m.author) }, m.format, m.game.name, m.game.build, m.mods.len());
        for md in &m.mods {
            println!("  {:22} {:8} {:>5} files {:>8}{}{}{}", md.id, md.version, md.files.len(), mb(md.bytes),
                     if md.third_party { format!("  3rd party: {}", md.source) } else { String::new() },
                     if md.game_files { "  GAME FILES" } else { "" }, if md.plugins.is_empty() { String::new() } else { format!("  PLUG-IN DLL: {}", md.plugins.join(", ")) });
        }
        return Ok(());
    }
    if cmd == "games" {
        return games_cmd();
    }
    if cmd == "mesh-check" {
        // the 3D view's reader on mesh files: size, and parts far outside the middle of the model
        for f in &pos {
            let b = std::fs::read(f).map_err(|x| format!("{f}: {x}"))?;
            match viewer::parse(&b, Default::default(), 1) {
                Ok(m) => {
                    println!("{f}: {:.1} x {:.1} x {:.1} m, {} parts", m.size[0], m.size[1], m.size[2], m.parts.len());
                    if has("--parts") {
                        for (n, lo, hi) in &m.parts {
                            println!("  {n:32} {:6.1} {:6.1} {:6.1}  {:6.1} {:6.1} {:6.1}", lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]);
                        }
                    }
                }
                Err(x) => println!("{f}: {x}"),
            }
        }
        return Ok(());
    }
    if matches!(cmd, "workshop-safe"|"workshop-isolate"|"workshop-restore"|"workshop-accept") {
        use switches::Action;
        if !has("--confirm"){return Err("Close the game and pass --confirm to back up saves and change Workshop settings.".into());}
        let game = resolve_game(opt("--game"))?;
        let action=match cmd{
            "workshop-safe"=>Action::Safe,
            "workshop-isolate"=>Action::Isolate(pos.first().ok_or("Specify a Workshop mod ID.")?.clone()),
            "workshop-restore"=>Action::Restore,
            _=>Action::Accept,
        };
        println!("{}",switches::apply(&game,action)?);
        return Ok(());
    }
    if cmd == "protection" {
        let game = resolve_game(opt("--game"))?;
        let result = guard::check(&game, &Progress::default(), false)?;
        if !result.applicable {return Err("No managed public installation on build 27345207, 27366926 or 27535554 was found.".into());}
        println!("Loader verified. Tools active {}. {} official mods checked. Custom settings {:?}.",result.plugin,result.checked,result.custom);
        return Ok(());
    }
    if cmd == "workshop" || cmd == "stamp" {
        let game = resolve_game(opt("--game"))?;
        let inv = workshop::scan(&game);
        if cmd == "stamp" {
            println!("{}", preflight::make(&game, &game_state(&game), &Progress::default(), &list_mods(&game), &inv));
        } else {
            println!("Safe mode {}. Paused {:?}. Missing since last launch {:?}.",inv.safe,inv.paused,inv.missing);
            println!("{} native mods, {} Workshop sites, {} pending",inv.mods.len(),inv.sites.len(),inv.pending.len());
            for m in inv.mods {
                println!("{} ({}) v{}  {:?}  enabled {:?}  needs {:?}  {:?}", m.name,m.id,m.version,m.workshop_id,m.enabled,m.requires,m.issues);
            }
            for w in inv.warnings { println!("{w}"); }
        }
        return Ok(());
    }
    if cmd == "compare-stamps" {
        let [host, guest] = pos.as_slice() else { return Err("compare-stamps HOST GUEST".into()) };
        println!("{}",report_compare::compare_stamps(&report_compare::read(Path::new(host))?,&report_compare::read(Path::new(guest))?)?);
        return Ok(());
    }
    if cmd == "compare-report" {
        let [host, guest] = pos.as_slice() else { return Err("compare-report HOST GUEST".into()) };
        let host = report_compare::read(Path::new(host))?;
        let guest = report_compare::read(Path::new(guest))?;
        println!("{}", report_compare::compare(&host, &guest)?);
        return Ok(());
    }
    if cmd == "repair-check" {
        let game = resolve_game(opt("--game"))?;
        let stop = std::sync::atomic::AtomicBool::new(false);
        let plan = fix_plan(&game, &game_state(&game), &Progress::default(), &stop)?;
        for (p, name) in &plan.packs { println!("Verified {name} ({})",p.display()); }
        println!("{} release mods. Missing {:?}. Changed {:?}. No mods changed.",plan.release.len(), plan.missing, plan.changed);
        return Ok(());
    }
    if cmd == "report" {
        // the Problems page's COPY REPORT, printed
        print!("{}", gui::report_for(&resolve_game(opt("--game"))?));
        return Ok(());
    }
    if cmd == "update" {
        let game = resolve_game(opt("--game")).ok();
        let build = game.as_deref().and_then(|p| game_state(p).stock_game()).map(|g| g.build);
        let rel = updater::check(&updater::packs_here(), build)?;
        println!("latest release {} (version {}); this launcher {}", rel.tag, rel.version_text(), env!("CARGO_PKG_VERSION"));
        if let Some(a) = &rel.launcher {
            println!("  launcher {} bytes, sha256 {}{}", a.size, a.sha256.as_deref().unwrap_or("NONE"), if rel.newer_launcher() { "  NEWER" } else { "" });
        }
        if let Some(a) = &rel.base {
            println!("  base pack {} ({} bytes, from {}), sha256 {}  NOT BESIDE THE LAUNCHER", a.name, a.size, rel.base_tag, a.sha256.as_deref().unwrap_or("NONE"));
        }
        if let Some(a) = &rel.pack {
            println!("  mods pack {} ({} bytes, from {}), sha256 {}  NOT BESIDE THE LAUNCHER", a.name, a.size, rel.pack_tag, a.sha256.as_deref().unwrap_or("NONE"));
        }
        let launcher_only = has("--launcher-only");
        let available = if launcher_only { rel.newer_launcher() } else { rel.anything() };
        if has("--check") || !available {
            println!("{}", if available { "an update is there" } else { "up to date" });
            return Ok(());
        }
        let pr = Progress::default();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let update = if launcher_only { updater::run_launcher } else { updater::run };
        let (said, restart) = update(&rel, game.as_deref(), &pr, &cancel)?;
        println!("{said}{}", if restart { " Start the launcher again to use the new one." } else { "" });
        return Ok(());
    }
    if cmd == "controls-md" {
        print!("{}", controls::markdown());
        return Ok(());
    }
    if cmd == "servers" {
        // dtserver servers: the addresses given, plus those that answer on this network
        let mut found: Vec<(String, servers::ServerInfo)> = Vec::new();
        for a in &pos {
            match servers::fetch_info(a) {
                Ok(i) => found.push((a.clone(), i)),
                Err(x) => println!("{a}: {x}"),
            }
        }
        if pos.is_empty() || has("--lan") {
            found.extend(servers::discover(std::time::Duration::from_millis(900)));
        }
        if found.is_empty() {
            println!("no Dirt Town server answered");
        }
        for (a, i) in &found {
            println!("{a}  \"{}\"  site {}  players {}/{}  host {}  build {}  packs {}  patches {}", i.name, i.site, i.players, i.max_players,
                     if i.has_host || i.game_up { "up" } else { "not yet" }, i.build, i.packs.iter().map(|p| format!("{} ({})", p.name, mb(p.size))).collect::<Vec<_>>().join(", "), i.required_patches.join(" "));
        }
        return Ok(());
    }
    let game = resolve_game(opt("--game"))?;
    if !is_game_folder(&game) {
        return Err(format!("{} does not hold dirttown.exe and data.pack", game.display()));
    }
    println!("game folder: {}", game.display());
    let pr = Progress::default();
    match cmd {
        #[cfg(feature = "spawner-studio")]
        "setup-spawner" => {
            println!("{}",updater::studio::install(&game,&pr,&std::sync::atomic::AtomicBool::new(false))?);
            if let Some(msg) = home_mods::sync(&game) { println!("{}", said::flat(&msg)); }
        }
        #[cfg(feature = "spawner-studio")]
        "setup-verify" => {
            need_closed(&game)?;
            let h = guard::check(&game, &pr, false)?;
            equipment_020::check_map(&game)?;
            if !h.applicable || !h.plugin || !h.loader {
                return Err("Equipment Spawner needs the matching Tools and loader.".into());
            }
            println!("Equipment Spawner files, setup IDs and parents verified.");
        }
        "status" => {
            let st = game_state(&game);
            let mods = list_mods(&game);
            println!("{}", st.summary());
            if st.game.is_some() && !st.sure {
                println!("which game: a guess from {} (the exe is no stock exe this launcher knows)", st.told_by);
            }
            println!("mods: {} installed, {} on", mods.len(), mods.iter().filter(|m| m.on).count());
            for (who, text) in preflight(&game, &st, &mods) {
                println!("PROBLEM{}: {text}", if who.is_empty() { String::new() } else { format!(" ({who})") });
            }
            match last_start(&game) {
                None => println!("last start: no record (the game has not been started with the sideloader)"),
                Some(l) => {
                    println!("last start: sideloader {}, build check {}{}, {} mods loaded, {} patches applied, {} skipped, code: {}", l.sideloader,
                             if l.build_ok { "passed" } else { "FAILED" }, if l.build_note.is_empty() { String::new() } else { format!(" ({})", l.build_note) }, l.loaded.len(), l.patches_applied, l.patches_skipped, if l.features.is_empty() { "none".to_string() } else { l.features.join(", ") });
                    for x in &l.issue {
                        println!("  PROBLEM{}: {}", if x.mod_id.is_empty() { String::new() } else { format!(" ({})", x.mod_id) }, x.text);
                    }
                }
            }
        }
        "install" => println!("{}", install_sideloader(&game)?),
        "remove" => println!("{}", remove_sideloader(&game)?),
        "restore" => {
            let r = restore_stock(&game, has("--purge"))?;
            for l in &r.done {
                println!("{l}");
            }
            if let Some(x) = r.refused {
                return Err(x);
            }
        }
        "maps" => {
            let on = spawns::on_mods(&game);
            for s in spawns::sites(&game, &on) {
                println!("map {:24} {:28} {}", s.id, s.name, if s.from.is_empty() { "the game" } else { &s.from });
            }
            for m in spawns::machines(&game, &on) {
                // --meshes: whether the Maps page's 3D view finds the machine's mesh (plain or locked mods)
                let mesh = if has("--meshes") {
                    match spawns::machine_mesh(&game, &on, &m) {
                        Some(b) => format!("  mesh {} OK ({} KB)", m.mesh, b.len() / 1024),
                        None => format!("  mesh {} NOT FOUND", m.mesh),
                    }
                } else {
                    String::new()
                };
                println!("machine {:36} {:40} {} {}{mesh}", m.key(), m.name, if m.from.is_empty() { "the game" } else { &m.from }, m.file);
            }
            for (i, s) in spawns::read_spawns(&game).iter().enumerate() {
                println!("added {i}: {}/{} on {} at {} {} {}", s.class, s.kind, s.site, s.x, s.z, s.yaw_deg);
            }
        }
        "deps" => {
            // what each mod needs from other mods (deps.rs), and what is unmet with the mods as they are on now
            let mods = list_mods(&game);
            let d = deps::needs(&game, &mods);
            for (id, ns) in &d {
                for n in ns {
                    println!("{id:22} needs {}: {}", n.providers.join(" or "), n.files.join(", "));
                }
            }
            let rows: Vec<(String, bool)> = mods.iter().map(|m| (m.id.clone(), m.on)).collect();
            for (id, prov, files) in deps::unmet(&rows, &d) {
                println!("UNMET: {id} is on, {} is off ({})", prov.join(" / "), files.join(", "));
            }
        }
        "tidy" => {
            // the start's tidy-up (core::refresh_sideloader, tidy_dropped, spawns::refresh_versions), for tests
            cli_start(&game, &pr)?;
            println!("{}", tidy_dropped(&game, &game_state(&game)).unwrap_or_else(|| "Nothing to tidy.".into()));
            println!("{}", said::flat(&crate::home_mods::sync(&game).unwrap_or_else(|| "No game mod to put in the data home.".into())));
            println!("{}", spawns::refresh_versions(&game).unwrap_or_else(|| "my_spawns is up to date.".into()));
        }
        "leftovers" => {
            // Problems, REMOVE LEFTOVER MODS FROM OLD VERSIONS: lists them, and with --remove takes them out
            let ids = leftover_mods(&game, &game_state(&game))?;
            if ids.is_empty() {
                println!("No leftover mods from old versions.");
            } else if args.iter().any(|a| a == "--remove") {
                println!("{}", remove_leftovers(&game, &ids)?);
            } else {
                println!("{} leftover mods from old versions: {}", ids.len(), ids.join(", "));
            }
        }
        "saves" => {
            // the saves the game set aside in its backup folder (Settings, RESTORE A SAVE)
            for (i, b) in spawns::backups(&game).iter().enumerate() {
                println!("{i:3}  {:28} set aside {}  {}", b.save_name, b.when, mb(b.bytes));
            }
        }
        "restore-save" => {
            let i: usize = pos.first().and_then(|x| x.parse().ok()).ok_or("restore-save N (a number from `saves`)")?;
            let list = spawns::backups(&game);
            let b = list.get(i).ok_or_else(|| format!("there are {} set-aside saves", list.len()))?;
            println!("{}", spawns::restore_save(&game, b)?);
        }
        "map-play" => {
            let site = pos.first().ok_or("map-play SITE [--dry]")?;
            println!("{}", gui::play_map_with(&game, site, &spawns::read_spawns(&game), !has("--dry"))?);
        }
        "map-add" | "map-remove" => {
            let on = spawns::on_mods(&game);
            let machines = spawns::machines(&game, &on);
            let mut list = spawns::read_spawns(&game);
            if cmd == "map-add" {
                let site = pos.first().ok_or("map-add SITE CLASS/KIND [X Z YAW]")?.clone();
                let key = pos.get(1).ok_or("map-add SITE CLASS/KIND [X Z YAW]")?;
                let m = machines.iter().find(|m| &m.key() == key || (m.kind.is_empty() && &m.class == key)).ok_or_else(|| format!("{key}: no such machine (see `maps`)"))?;
                if let Some(why) = spawns::mount_clash(&game, &on, &site, &m.class, &list) {
                    return Err(why);
                }
                let (sx, sz, syaw) = spawns::start_spot(&spawns::site_text(&game, &on, &site)?.0);
                let n = |i: usize, d: f64| pos.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(d);
                list.push(spawns::Spawn { site, class: m.class.clone(), kind: m.kind.clone(), file: m.file.clone(), x: n(2, sx + 10.0), z: n(3, sz + 8.0), yaw_deg: n(4, syaw), name: m.name.clone(), extra: m.extra.clone() });
            } else {
                let i: usize = pos.first().and_then(|x| x.parse().ok()).ok_or("map-remove N")?;
                if i >= list.len() {
                    return Err(format!("there are {} added machines", list.len()));
                }
                list.remove(i);
            }
            println!("{}", spawns::save_spawns(&game, &list, &machines)?);
        }
        "list" => {
            for m in list_mods(&game) {
                println!("{:3} {:24} {:8} {:>5} files {:>8}  {}{}{}{}", if m.on { "ON" } else { "off" }, m.id, m.card.version, m.files, mb(m.bytes), m.card.name,
                         if m.third_party() { "  [3rd party]" } else { "" }, if m.game_files { "  [game files]" } else { "" },
                         match &m.locked { None => String::new(), Some(None) => "  [protected]".into(), Some(Some(x)) => format!("  [protected, NOT readable: {x}]") });
            }
        }
        "enable" | "disable" => {
            let unknown = set_enabled(&game, &pos, cmd == "enable")?;
            if !unknown.is_empty() {
                return Err(format!("not installed: {}", unknown.join(", ")));
            }
            println!("{cmd}d: {}", pos.join(", "));
        }
        "add" => {
            let src = PathBuf::from(pos.first().ok_or("add DIR")?);
            let id = opt("--as").unwrap_or_else(|| src.file_name().map(|n| n.to_string_lossy().trim_start_matches('_').to_string()).unwrap_or_default());
            let mut extra = BTreeMap::new();
            for k in ["name", "description", "author"] {
                if let Some(v) = opt(&format!("--{k}")) {
                    extra.insert(k.to_string(), v);
                }
            }
            let (n, b) = add_folder(&game, &src, &id, &extra)?;
            let mut rows: Vec<(String, bool)> = list_mods(&game).into_iter().map(|m| (m.id, m.on)).collect();
            if let Some(r) = rows.iter_mut().find(|r| r.0 == id) {
                r.1 = true;
            }
            save_order(&game, &rows)?;
            println!("added {id}: {n} files, {}", mb(b));
        }
        "remove-mod" => {
            remove_mod(&game, pos.first().ok_or("remove-mod ID")?)?;
            println!("removed {}", pos[0]);
        }
        "import" => {
            let only: Option<Vec<String>> = opt("--only").map(|s| s.split(',').map(String::from).collect());
            let st = game_state(&game);
            let rep = import_pack(&game, Path::new(pos.first().ok_or("import FILE")?), only.as_deref(), has("--allow-plugins"), &st, &pr)?;
            println!("imported {} files, {}: every file matched the pack's SHA-256 list", rep.files, mb(rep.bytes));
            println!("added: {}", if rep.added.is_empty() { "none".to_string() } else { rep.added.join(", ") });
            println!("replaced: {}", if rep.replaced.is_empty() { "none".to_string() } else { rep.replaced.join(", ") });
            println!("removed: {}", if rep.removed.is_empty() { "none".to_string() } else { rep.removed.join(", ") });
            if !rep.spawns_dropped.is_empty() {
                println!("taken off the maps: {}", rep.spawns_dropped.join(", "));
            }
            if let Some(n) = &rep.note {
                println!("note: {n}");
            }
        }
        "export" => {
            let out = PathBuf::from(pos.first().ok_or("export FILE")?);
            let mut ids: Vec<String> = match opt("--mods") {
                Some(s) => s.split(',').map(String::from).collect(),
                None => list_mods(&game).into_iter().filter(|m| m.on).map(|m| m.id).collect(),
            };
            let off: Vec<String> = opt("--off").map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();
            for id in &off {
                if !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
            let name = opt("--name").unwrap_or_else(|| out.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
            crate::core::EXPORT_PLAIN.store(has("--plain"), std::sync::atomic::Ordering::Relaxed);
            let locks = crate::core::export_locks();
            let rep = export_pack(&game, &ids, &off, has("--with-game-files"), &out, &name, &opt("--author").unwrap_or_default(), &pr)?;
            println!("{} pack written: {} ({}), {} mods, {} files, {} unpacked", if locks { "protected (format 2)" } else { "plain (format 1)" }, out.display(), mb(rep.pack_bytes), rep.mods.len(), rep.files, mb(rep.bytes));
            println!("third party work in it ({}): {}", rep.third_party.len(), if rep.third_party.is_empty() { "none".to_string() } else { rep.third_party.join(", ") });
            println!("left out, built from another game's own files: {}", if rep.left_out.is_empty() { "none".to_string() } else { rep.left_out.join(", ") });
        }
        // the start page's two buttons, for scripts and tests (2026-12-06)
        "setup" => {
            let st = game_state(&game);
            let set = release_set(&st);
            println!("packs beside the launcher that it sets up: {}", if set.is_empty() { "none".to_string() } else { set.iter().map(|(p, m)| format!("{} ({:?})", p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(), pack_kind(p, m))).collect::<Vec<_>>().join(", ") });
            println!("{}", updater::setup(&game, &st, &pr, &std::sync::atomic::AtomicBool::new(false))?);
        }
        "add-own" => {
            let src = PathBuf::from(pos.first().ok_or("add-own FOLDER_OR_ZIP")?);
            if src.is_dir() {
                let id = add_own_folder(&game, &src)?;
                println!("added {id} and switched it on");
            } else {
                // a mod .zip (1.5.12): what it holds first; a mod already installed is replaced only with --replace
                let found = scan_mod_zip(&game, &src)?;
                for m in &found {
                    let was = m.existing.as_ref().map_or(String::new(), |(v, b)| format!(", installed: {v} {}", mb(*b)));
                    let was = if m.to_home { format!("{was}, game mod: goes to the game data folder") } else { was };
                    println!("{:22} {} {} ({} files, {}){was}{}", m.id, m.name, m.version, m.files, mb(m.bytes), if m.source.is_empty() { String::new() } else { format!("
{:22} source: {}", "", m.source) });
                }
                let replace: BTreeSet<String> = if args.iter().any(|a| a == "--replace") { found.iter().map(|m| m.id.clone()).collect() } else { BTreeSet::new() };
                println!("{}", install_mod_zip(&game, &src, &replace)?);
            }
        }
        "play" => {
            cli_start(&game, &pr)?;
            println!("{}", play(&game)?);
        }
        "join" => {
            let addr = pos.first().ok_or("join HOST[:47102] [--game FOLDER] [--no-start] [--allow-plugins]")?;
            let info = servers::fetch_info(addr)?;
            println!("server \"{}\": site {}, {} of {} players, packs: {}", info.name, info.site, info.players, info.max_players, info.packs.iter().map(|p| p.name.clone()).collect::<Vec<_>>().join(", "));
            let r = servers::prepare(&game, addr, &info, has("--allow-plugins"), &pr)?;
            println!("profile {}: downloaded {:?}, already here {:?}, {} mods on: {}", r.profile.display(), r.downloaded, r.kept, r.mods.len(), r.mods.join(" "));
            for w in &r.warnings {
                println!("WARNING: {w}");
            }
            if !has("--no-start") {
                println!("{}", servers::join(&game, addr, &info, &r.profile)?);
            }
        }
        other => return Err(format!("unknown command {other}; run without arguments for the window, or see the top of launcher/src/main.rs")),
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let dropped = args.len() == 1 && args[0].to_lowercase().ends_with(".dtpack") && Path::new(&args[0]).is_file();
    // the first start after a self-update (the window, or `tidy` / `play`) takes the after-update step once; any other
    // command leaves the .old launcher, the sign of it, for that start
    let starts = args.is_empty() || dropped || ["gui", "tidy", "play"].contains(&args[0].as_str());
    let after = updater::first_start_after_update();
    if after && starts {
        updater::mark_after_update();
        AFTER_UPDATE.store(true, Ordering::Relaxed);
    }
    if !after || starts {
        updater::tidy_old(); // the .old launcher a finished self-update left
    }
    if args.is_empty() || dropped || args[0] == "gui" {
        let o = gui::Opts {
            game: opt("--game").map(PathBuf::from),
            page: opt("--page"),
            pick: opt("--pick"),
            pack: if dropped { Some(PathBuf::from(&args[0])) } else { opt("--pack").map(PathBuf::from) },
            shot: opt("--shot").map(PathBuf::from),
            view: opt("--view").map(|v| v.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect()),
            after_update: AFTER_UPDATE.load(Ordering::Relaxed),
        };
        if let Err(x) = gui::run(o) {
            eprintln!("{x}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    unsafe {
        AttachConsole(u32::MAX); // started from a console: its window gets the text (a redirected output already has it)
    }
    if let Err(x) = cli(&args) {
        println!("STOPPED: {x}");
        eprintln!("STOPPED: {x}");
        std::process::exit(1);
    }
}
