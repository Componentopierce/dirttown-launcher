//! Put machines on any map (2026-12-06). The launcher writes one small mod of its own, `mods/my_spawns`, that adds
//! machine rows to sites, the same way the mods do it: a site's `.toml` names its machines in tables such as
//! `[[excavator]] x z yaw_deg kind file`, and a mod carries the site file it wants. my_spawns carries a copy of each
//! site it adds to, taken from whichever mod (or the game's data.pack) gives that site today, with its rows added at
//! the end, and loads last so its copy wins. It never writes another mod's files: everything it writes is under
//! mods/my_spawns, rebuilt from its own list (`spawns.toml`) on every change.
//!
//! A row's `file = "machines/x.toml"` is read from the site's own folder (docs/ONLINE_PLAYERS.md, seen on the full
//! game), so when no loaded mod has that file under the site already, my_spawns carries a copy beside its site file,
//! with the rig it names. The game reads a config's mesh, rig and walk files beside the config, so the copy's bare names are rewritten to point back where the mod keeps them (point_back); meshes are never copied.

use crate::core::{list_mods, pretty, read_game_file, game_file_names, save_order, Res};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub const SPAWN_MOD: &str = "my_spawns";
const MARK: &str = "Made by the Dirt Town launcher's Maps page";
/// The machine classes a site can place (the longest first, so "medium_loader_x" is not read as "medium" + ...).
const CLASSES: [&str; 12] = ["medium_loader", "large_loader", "snowmobile", "excavator", "compactor", "dirtbike", "bandvagn", "hooklift", "tractor", "hauler", "dozer", "truck"];
/// Loose pieces you lift on a chain or a hook (2026-12-10, mods/liftables: concrete pipes, barriers, curbs ...): a mod's
/// `machines/flatrack_<kind>.toml` or `machines/pipe_<kind>.toml`. A site places one as `[[attachment]]` with
/// `kind = "<class>"` and the variant's `file` (the row reader 0x1404CC550 keeps it); the plug-in's liftables.rs reads
/// that file when the piece is built. Only a mod's variants are listed, not the game's own flatrack and creek pipe.
const LIFT_CLASSES: [&str; 2] = ["flatrack", "pipe"];

/// The site table a class's rows go in: a liftable piece is an `[[attachment]]` row.
fn table_of(class: &str) -> &str {
    if LIFT_CLASSES.contains(&class) { "attachment" } else { class }
}

#[derive(Clone, Debug)]
pub struct Machine {
    pub class: String,
    /// the variant ("sk480"); empty for the game's own class
    pub kind: String,
    /// the row's `file`, "machines/<name>.toml"; empty for the game's own class and the tractor's built-in kinds
    pub file: String,
    /// the mod it comes from; empty: the game
    pub from: String,
    /// the config on disk, for the copy and the mesh
    pub src: Option<PathBuf>,
    /// keys other rows of this machine carry (an excavator's tiltrotator, a loader's attachment, a tractor's loader)
    pub extra: toml::Table,
    pub mesh: String,
    pub paint: Option<([f32; 3], [f32; 3])>,
    pub name: String,
}
impl Machine {
    pub fn key(&self) -> String {
        format!("{}/{}", self.class, self.kind)
    }
}

#[derive(Clone, Debug)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// the mod that gives it today; empty: the game's own
    pub from: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Spawn {
    pub site: String,
    pub class: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub file: String,
    pub x: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw_deg: f64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub extra: toml::Table,
}
#[derive(Serialize, Deserialize, Default)]
struct SpawnFile {
    #[serde(default)]
    spawn: Vec<Spawn>,
}

/// The mods that load, in order, without my_spawns.
/// Classes the game keeps one of per map (2026-12-07, both builds): a second dirt bike or snowmobile, from a table
/// row or a recipe row, is removed when the map starts ("remove: dirtbike_2, the site's own, away at tick 0").
pub const MOUNTS: [&str; 2] = ["dirtbike", "snowmobile"];

/// Why `class` can't be added to `site`: the map has one already (a table row, or a recipe `machine` or `spawn` row
/// naming it), or one is added there on this page. None when it can.
pub fn mount_clash(game: &Path, on: &[String], site: &str, class: &str, added: &[Spawn]) -> Option<String> {
    if !MOUNTS.contains(&class) {
        return None;
    }
    let what = if class == "dirtbike" { "dirt bike" } else { "snowmobile" };
    let why = |had: &str| format!("The game keeps one {what} per map and removes any other when the map starts. {had}");
    if added.iter().any(|s| s.site == site && s.class == class) {
        return Some(why(&format!("You added one to this map already: remove it below first, or pick another map.")));
    }
    let text = site_text(game, on, site).ok()?.0;
    let t: toml::Table = text.parse().ok()?;
    let table_row = match t.get(class) {
        Some(toml::Value::Array(a)) => a.iter().any(|r| r.get("x").is_some()),
        Some(toml::Value::Table(r)) => r.contains_key("x"),
        _ => false,
    };
    let recipe_row = t.get("recipe").and_then(|r| r.as_array()).is_some_and(|a| a.iter().any(|r| {
        let tool = r.get("tool").and_then(|v| v.as_str()).unwrap_or("");
        (tool == "machine" && r.get("name").and_then(|v| v.as_str()) == Some(class)) || (tool == "spawn" && r.get("machine").and_then(|v| v.as_str()) == Some(class))
    }));
    (table_row || recipe_row).then(|| why(&format!("This map has its own already: pick another map.")))
}

pub fn on_mods(game: &Path) -> Vec<String> {
    list_mods(game).into_iter().filter(|m| m.on && m.id != SPAWN_MOD).map(|m| m.id).collect()
}

/// After an update took mods away (1.3.8): the added machines whose machine or map no installed mod (on or off) and
/// not the game has any more come off their maps, and my_spawns is written again from what is there now (a config
/// it copied may have come from a removed mod). Returns the names taken off.
pub fn drop_missing(game: &Path) -> Res<Vec<String>> {
    let list = read_spawns(game);
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let all: Vec<String> = list_mods(game).into_iter().filter(|m| m.id != SPAWN_MOD).map(|m| m.id).collect();
    let have = machines(game, &all);
    let (keep, gone): (Vec<Spawn>, Vec<Spawn>) = list.into_iter().partition(|s| {
        let machine = have.iter().any(|m| m.class == s.class && m.kind == s.kind);
        machine && site_text(game, &all, &s.site).is_ok()
    });
    save_spawns(game, &keep, &machines(game, &on_mods(game)))?;
    Ok(gone.into_iter().map(|s| if s.name.is_empty() { format!("{}/{}", s.class, s.kind) } else { s.name }).collect())
}

/// The copy of `rel` the game would read: the last loaded mod that has it, else data.pack. Returns the bytes and the
/// mod's id (empty for the game).
pub fn find_file(game: &Path, on: &[String], rel: &str) -> Option<(Vec<u8>, String)> {
    for id in on.iter().rev() {
        let p = mod_path(game, id, rel);
        if crate::locked::is_file(&p) {
            return crate::locked::read(&p).ok().map(|b| (b, id.clone()));
        }
    }
    read_game_file(game, rel).ok().map(|b| (b, String::new()))
}

/// A file of a mod by its path in the mod: `mods/<id>/<rel>`, or inside a locked mod's container
/// (`mods/<id>/mod.dtenc/<rel>`, locked.rs). 2026-12-06, v1.3.2's locked pack: the plain path never found a locked
/// mod's mesh, so the Maps page said "t800.mesh is not in the mods or the game" for the Cat 637K, Kenworth T800,
/// Peterbilt 379 and Liebherr TA230 (their configs come from driver_clips, their meshes from their own mods).
pub fn mod_path(game: &Path, id: &str, rel: &str) -> PathBuf {
    let dir = game.join("mods").join(id);
    match crate::locked::container_file(&dir) {
        Some(c) if !dir.join(rel).is_file() => c.join(rel),
        _ => dir.join(rel),
    }
}

fn color3(v: Option<&toml::Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    let f = |i: usize| a.get(i).and_then(|x| x.as_float().or_else(|| x.as_integer().map(|n| n as f64))).map(|x| x as f32);
    Some([f(0)?, f(1)?, f(2)?])
}
/// A machine config's mesh file name and paint.
fn config_look(text: &str) -> (String, Option<([f32; 3], [f32; 3])>) {
    let Ok(t) = text.parse::<toml::Table>() else { return (String::new(), None) };
    // a liftable pipe's own model is [pipe] mesh (the game draws it at the 400 mm pipe's scale)
    let mesh = t.get("mesh").and_then(|m| m.get("file")).or_else(|| t.get("pipe").and_then(|p| p.get("mesh")))
        .and_then(|f| f.as_str()).unwrap_or("").to_string();
    let body = t.get("body");
    let paint = body.and_then(|b| color3(b.get("color"))).map(|c| (c, body.and_then(|b| color3(b.get("trim"))).unwrap_or([0.25, 0.25, 0.27])));
    (mesh, paint)
}

fn class_of(stem: &str) -> Option<(&'static str, String)> {
    CLASSES.iter().chain(LIFT_CLASSES.iter()).find_map(|c| stem.strip_prefix(c).and_then(|r| r.strip_prefix('_')).filter(|k| !k.is_empty()).map(|k| (*c, k.to_string())))
}

/// The site files the game would load: its own (data.pack) and every loaded mod's, the winning one each.
pub fn sites(game: &Path, on: &[String]) -> Vec<Site> {
    let mut out: BTreeMap<String, Site> = BTreeMap::new();
    for n in game_file_names(game).unwrap_or_default() {
        let parts: Vec<&str> = n.split('/').collect();
        if parts.len() == 3 && parts[0] == "sites" && parts[2] == format!("{}.toml", parts[1]) {
            out.insert(parts[1].to_string(), Site { id: parts[1].to_string(), name: String::new(), from: String::new() });
        }
    }
    for id in on {
        for (s, dp, _) in crate::locked::read_dir(&game.join("mods").join(id).join("sites")) {
            if crate::locked::is_file(&dp.join(format!("{s}.toml"))) {
                out.insert(s.clone(), Site { id: s, name: String::new(), from: id.clone() });
            }
        }
    }
    for (key, _) in custom_maps(game) {
        out.insert(key.clone(), Site { id: key, name: String::new(), from: "custom".into() });
    }
    for s in out.values_mut() {
        let text = site_text(game, on, &s.id).map(|x| x.0).unwrap_or_default();
        let name = text.lines().take(40).find_map(|l| l.trim().strip_prefix("name = \"").and_then(|r| r.strip_suffix('"')).map(|x| x.to_string()));
        s.name = name.unwrap_or_else(|| pretty(&s.id));
    }
    let mut v: Vec<Site> = out.into_values().collect();
    v.sort_by(|a, b| a.from.is_empty().cmp(&b.from.is_empty()).reverse().then(a.name.cmp(&b.name)));
    v
}

// ------------------------------------------------------------------ custom maps (2026-12-06, 1.3.4)
// Players' own maps live outside the game folder, in the game's data home (docs/WORKSHOP.md, seen in the full game):
//   <home>\sites\<id>\<id>.toml                 made in the game's editor ("YOUR SITES")
//   <home>\workshop\<file id>\<site>.toml       a Workshop subscription ("WORKSHOP SITES")
// <home> is %APPDATA%\Dirt Town\<account>\ (a copy with steam_appid.txt: <game>\out\home\<account>\). The sideloader's
// overlay serves only the game's data tree, so a mod cannot change those files. my_spawns instead carries a copy of
// the custom map in the data tree, under a new id `<id>_machines` and the name "<name> + my machines", with the added
// rows: it shows in the game's site list beside the others, with its own saves; the player's map is not written.

pub const CUSTOM: &str = "custom:";

/// The game's data homes (one per Steam account) for this game folder.
pub fn homes(game: &Path) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = if game.join("steam_appid.txt").is_file() {
        vec![game.join("out").join("home")]
    } else {
        let title = crate::core::guess_game(game).map(|g| g.0.name).unwrap_or("Dirt Town");
        std::env::var_os("APPDATA").map(|a| vec![PathBuf::from(a).join(title)]).unwrap_or_default()
    };
    let mut out = Vec::new();
    for r in roots {
        let Ok(rd) = fs::read_dir(&r) else { continue };
        let mut v: Vec<PathBuf> = rd.flatten().map(|d| d.path()).filter(|p| p.is_dir() && p.join("sites").is_dir() || p.join("workshop").is_dir()).collect();
        v.sort();
        out.extend(v);
    }
    out
}

// ------------------------------------------------------------------ saves (2026-12-07, 1.3.7)
// A player: "I was trying to load mods into my save but when I loaded in with the mods it reset the save." The game
// refuses a save whose map no longer matches its stamp and moves it into <home>\backup ("save: refused, set %s aside
// as %s", "{0} Starting fresh."), so nothing is deleted, but a player does not know where it went. The launcher now
// copies the saves (and the player's own maps) before SET UP MODS and before its first start of the game, and the
// Problems page names saves the game set aside.

fn stamp_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

// Reserve the directory before copying. More than one operation can share a timestamp.
fn reserve_backup(home: &Path, label: &str) -> Res<PathBuf> {
    let root = home.join("saves_backups");
    fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    for n in 0..10000 {
        let path = if n == 0 { root.join(label) } else { root.join(format!("{label}-{n}")) };
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err("Could not reserve a new save backup folder.".into())
}

#[test]
fn repeated_backup_names_preserve_the_first_copy() {
    let root = tempfile::tempdir().unwrap();
    for label in ["20261212-121212-before-restore", "20261212-121212-before-setup"] {
        let a = reserve_backup(root.path(), label).unwrap();
        fs::write(a.join("map.save"), b"original").unwrap();
        let b = reserve_backup(root.path(), label).unwrap();
        fs::write(b.join("map.save"), b"next").unwrap();
        assert_ne!(a, b);
        assert_eq!(fs::read(a.join("map.save")).unwrap(), b"original");
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<u64> {
    let mut n = 0;
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let e = entry?;
        let p = e.path();
        if p.is_dir() {
            n += copy_tree(&p, &to.join(e.file_name()))?;
        } else {
            fs::copy(&p, to.join(e.file_name()))?;
            n += 1;
        }
    }
    Ok(n)
}

/// Copies every account's saves\ (and sites\, the player's own maps) into <home>\saves_backups\<date>-<why>\.
/// Returns where, one line per account that had any; nothing when there is nothing to keep.
pub fn backup_saves(game: &Path, why: &str) -> Res<Vec<PathBuf>> {
    let mut out = Vec::new();
    for h in homes_all(game) {
        let saves = h.join("saves");
        let has = |d: &Path| fs::read_dir(d).map(|r| r.flatten().next().is_some()).unwrap_or(false);
        if !has(&saves) && !has(&h.join("sites")) {
            continue;
        }
        let to = reserve_backup(&h, &format!("{}-{why}", stamp_now()))?;
        if saves.is_dir() {
            copy_tree(&saves, &to.join("saves")).map_err(|x| format!("backing up {}: {x}", saves.display()))?;
        }
        if has(&h.join("sites")) {
            copy_tree(&h.join("sites"), &to.join("sites")).map_err(|x| format!("backing up {}: {x}", h.display()))?;
        }
        out.push(to);
    }
    Ok(out)
}

/// Once per game folder: the saves backed up before the launcher's first start of the game (a marker in each home).
pub fn backup_saves_once(game: &Path) -> Res<Vec<PathBuf>> {
    let marked = homes_all(game).iter().all(|h| h.join("saves_backups").join("launcher_first_start.txt").is_file());
    if marked {
        return Ok(Vec::new());
    }
    let done = backup_saves(game, "before-mods")?;
    for h in homes_all(game) {
        let _ = fs::create_dir_all(h.join("saves_backups"));
        let _ = fs::write(h.join("saves_backups").join("launcher_first_start.txt"), "The Dirt Town launcher backed up the saves here before its first start of the game with mods.\n");
    }
    Ok(done)
}

/// What the game's latest run said about refused saves ("save: refused ..." lines of the newest log/run.*.log in each
/// data home). The backup folder alone does not tell: the game also keeps a dated copy of every save there.
pub fn refused_saves(game: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for h in homes_all(game) {
        let mut logs: Vec<PathBuf> = fs::read_dir(h.join("log")).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().map_or(false, |n| n.to_string_lossy().starts_with("run."))).collect();
        logs.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
        if let Some(last) = logs.last() {
            for l in fs::read_to_string(last).unwrap_or_default().lines() {
                if l.contains("save: refused") {
                    out.push(l.trim().to_string());
                }
            }
        }
    }
    out
}

/// Every account's data home for this game folder (also those without sites or workshop yet).
pub fn homes_all(game: &Path) -> Vec<PathBuf> {
    let roots: Vec<PathBuf> = if game.join("steam_appid.txt").is_file() {
        vec![game.join("out").join("home")]
    } else {
        let title = crate::core::guess_game(game).map(|g| g.0.name).unwrap_or("Dirt Town");
        std::env::var_os("APPDATA").map(|a| vec![PathBuf::from(a).join(title)]).unwrap_or_default()
    };
    let mut out = Vec::new();
    for r in roots {
        for d in fs::read_dir(&r).into_iter().flatten().flatten() {
            let p = d.path();
            let n = d.file_name().to_string_lossy().to_string();
            if p.is_dir() && n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A save the game set aside in <home>/backup: the file, the save's own name it goes back to (flower_quarries.2.save,
/// player-<id>.save) and when it was set aside ("2026-12-06 11:26:45"). Names seen in the game's log (2026-12-07):
/// "set .../saves/flower_quarries.2.save aside as .../backup/flower_quarries.2-20261206-112645.save".
pub struct Backup {
    pub file: PathBuf,
    pub save_name: String,
    pub when: String,
    pub bytes: u64,
}
pub fn backups(game: &Path) -> Vec<Backup> {
    let mut v = Vec::new();
    for h in homes_all(game) {
        for e in fs::read_dir(h.join("backup")).into_iter().flatten().flatten() {
            let p = e.path();
            let Some(name) = p.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
            let Some(stem) = name.strip_suffix(".save") else { continue };
            // <stem>-YYYYMMDD-HHMMSS
            if stem.len() < 17 || !p.is_file() {
                continue;
            }
            let (base, date) = stem.split_at(stem.len() - 16);
            let d = &date[1..];
            if !date.starts_with('-') || d.len() != 15 || d.as_bytes()[8] != b'-' || !d.chars().filter(|c| *c != '-').all(|c| c.is_ascii_digit()) {
                continue;
            }
            let when = format!("{}-{}-{} {}:{}:{}", &d[0..4], &d[4..6], &d[6..8], &d[9..11], &d[11..13], &d[13..15]);
            v.push(Backup { file: p.clone(), save_name: format!("{base}.save"), when, bytes: fs::metadata(&p).map(|m| m.len()).unwrap_or(0) });
        }
    }
    v.sort_by(|a, b| b.when.cmp(&a.when));
    v
}

/// Puts a set-aside save back: the save now in its place is copied to saves_backups first, the chosen one copied into
/// saves under its own name with the time of now (so Steam Cloud takes it as the newest). The game must be closed.
pub fn restore_save(game: &Path, b: &Backup) -> Res<String> {
    if crate::core::game_running(game) {
        return Err("Close the game first, then restore.".into());
    }
    let home = b.file.parent().and_then(|p| p.parent()).ok_or("the backup's folder is not in a data home")?;
    let target = home.join("saves").join(&b.save_name);
    let mut kept = String::new();
    if target.is_file() {
        let to = reserve_backup(home, &format!("{}-before-restore", stamp_now()))?.join("saves");
        fs::create_dir_all(&to).map_err(|x| format!("{}: {x}", to.display()))?;
        fs::copy(&target, to.join(&b.save_name)).map_err(|x| format!("keeping the current {}: {x}", b.save_name))?;
        kept = format!(" The save that was there is kept in {}.", to.display());
    }
    fs::create_dir_all(home.join("saves")).map_err(|x| format!("{x}"))?;
    let tmp = target.with_extension("save.restoring");
    fs::copy(&b.file, &tmp).map_err(|x| format!("copying {}: {x}", b.file.display()))?;
    fs::rename(&tmp, &target).map_err(|x| format!("putting {} in place: {x}", b.save_name))?;
    if let Ok(f) = fs::OpenOptions::new().write(true).open(&target) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Ok(format!("{} is back (from {}). Start the game and pick that map: it continues from this save.{kept}", b.save_name, b.when))
}

/// The custom maps: (key "custom:sites/<id>" or "custom:workshop/<file id>/<stem>", its file).
pub fn custom_maps(game: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for h in homes(game) {
        if let Ok(rd) = fs::read_dir(h.join("sites")) {
            for d in rd.flatten() {
                let id = d.file_name().to_string_lossy().to_string();
                let f = d.path().join(format!("{id}.toml"));
                if f.is_file() && !out.iter().any(|(k, _): &(String, PathBuf)| k == &format!("{CUSTOM}sites/{id}")) {
                    out.push((format!("{CUSTOM}sites/{id}"), f));
                }
            }
        }
        if let Ok(rd) = fs::read_dir(h.join("workshop")) {
            for d in rd.flatten() {
                let fid = d.file_name().to_string_lossy().to_string();
                for f in fs::read_dir(d.path()).into_iter().flatten().flatten().map(|x| x.path()) {
                    let name = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    if name.ends_with(".toml") && name != "workshop.toml" && !name.contains(".edits.") {
                        let stem = name.trim_end_matches(".toml").to_string();
                        out.push((format!("{CUSTOM}workshop/{fid}/{stem}"), f));
                    }
                }
            }
        }
    }
    out
}

/// The site id my_spawns gives its copy of a custom map: `<id>_machines` (letters, digits and _ only).
pub fn custom_out_id(key: &str) -> String {
    let stem = key.rsplit('/').next().unwrap_or(key);
    let clean: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("{clean}_machines")
}

/// The site's top `name = "..."` set to `name` (added at the top when it has none).
fn with_name(text: &str, name: &str) -> String {
    let line = format!("name = {}", toml::Value::String(name.to_string()));
    let mut done = false;
    let mut out = Vec::new();
    for l in text.lines() {
        if !done && l.trim_start().starts_with('[') {
            done = true; // past the top-level keys: add it before the first table
            out.push(line.clone());
        }
        if !done && l.trim_start().starts_with("name") && l.contains('=') && l.split('=').next().map_or(false, |k| k.trim() == "name") {
            out.push(line.clone());
            done = true;
            continue;
        }
        out.push(l.to_string());
    }
    if !done {
        out.insert(0, line);
    }
    out.join("\n") + "\n"
}

/// The text of a site's file as the game would read it without my_spawns, and where it comes from.
pub fn site_text(game: &Path, on: &[String], site: &str) -> Res<(String, String)> {
    if site.starts_with(CUSTOM) {
        let f = custom_maps(game).into_iter().find(|(k, _)| k == site).map(|x| x.1).ok_or_else(|| format!("{site}: this custom map is not there any more"))?;
        let t = fs::read_to_string(&f).map_err(|x| format!("{}: {x}", f.display()))?;
        return Ok((t, String::new()));
    }
    let rel = format!("sites/{site}/{site}.toml");
    let (b, from) = find_file(game, on, &rel).ok_or_else(|| format!("{site}: no mod and not the game has this site"))?;
    Ok((String::from_utf8_lossy(&b).to_string(), from))
}

/// The site's own machines placed by recipe `spawn` rows, class -> (x, z, yaw_deg), in file order: a later
/// `spawn_delete` of the class takes it away again.
pub fn spawn_rows(text: &str) -> BTreeMap<String, (f64, f64, f64)> {
    let t: toml::Table = text.parse().unwrap_or_default();
    fn walk(v: &toml::Value, out: &mut BTreeMap<String, (f64, f64, f64)>) {
        match v {
            toml::Value::Table(t) => {
                let s = |k: &str| t.get(k).and_then(|x| x.as_str());
                let n = |k: &str| t.get(k).and_then(|x| x.as_float().or_else(|| x.as_integer().map(|n| n as f64)));
                match (s("tool"), s("machine")) {
                    (Some("spawn"), Some(m)) => {
                        if let (Some(x), Some(z)) = (n("x"), n("z")) {
                            out.insert(m.to_string(), (x, z, n("yaw_deg").unwrap_or(0.0)));
                        }
                    }
                    (Some("spawn_delete"), Some(m)) => {
                        out.remove(m);
                    }
                    _ => {}
                }
                // a machine the recipe places itself, `{ tool = "machine", name = "<class>" }` (Flower Hill's locked
                // excavator): it too takes the class's first table (seen 2026-12-06: with a plain first table at its
                // spot, an added SK480 on Flower Hill stood as itself, not as the game's excavator)
                if s("tool") == Some("machine") {
                    if let (Some(m), Some(x), Some(z)) = (s("name"), n("x"), n("z")) {
                        out.entry(format!("machine:{m}")).or_insert((x, z, n("yaw_deg").unwrap_or(0.0)));
                    }
                }
                t.values().for_each(|x| walk(x, out));
            }
            toml::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    walk(&toml::Value::Table(t), &mut out);
    out
}

/// Where a new machine goes by default: beside the spot the player starts on. The sites start the player at a
/// recipe row `{ tool = "spawn", machine = "avatar", x, z, yaw_deg }`; `[avatar] position` is only the old way and
/// can be far off (Flower Hill: (64, 70) against the real start (83.5, 147.8)). 2026-12-06: machines added at the
/// old spot stood some 70 m from the start, out of view ("they aren't on the map").
pub fn start_spot(text: &str) -> (f64, f64, f64) {
    let t: toml::Table = text.parse().unwrap_or_default();
    let f = |v: Option<&toml::Value>| v.and_then(|x| x.as_float().or_else(|| x.as_integer().map(|n| n as f64)));
    fn find(v: &toml::Value, out: &mut Option<(f64, f64, f64)>) {
        match v {
            toml::Value::Table(t) => {
                let s = |k: &str| t.get(k).and_then(|x| x.as_str());
                let n = |k: &str| t.get(k).and_then(|x| x.as_float().or_else(|| x.as_integer().map(|n| n as f64)));
                if s("tool") == Some("spawn") && s("machine") == Some("avatar") {
                    if let (Some(x), Some(z)) = (n("x"), n("z")) {
                        *out = Some((x, z, n("yaw_deg").unwrap_or(0.0))); // the last one wins, as later rows do
                    }
                }
                t.values().for_each(|x| find(x, out));
            }
            toml::Value::Array(a) => a.iter().for_each(|x| find(x, out)),
            _ => {}
        }
    }
    let mut spawn = None;
    find(&toml::Value::Table(t.clone()), &mut spawn);
    if let Some(s) = spawn {
        return s;
    }
    let a = t.get("avatar");
    let p = a.and_then(|a| a.get("position")).and_then(|p| p.as_array()).cloned().unwrap_or_default();
    let yaw = f(a.and_then(|a| a.get("yaw"))).unwrap_or(0.0);
    (f(p.first()).unwrap_or(64.0), f(p.get(1)).unwrap_or(64.0), yaw)
}

/// Every machine a row can name: the mods' configs (`machines/<class>_<kind>.toml`, at a mod's top or under one of
/// its sites) and the game's own classes and built-in kinds as the sites place them.
pub fn machines(game: &Path, on: &[String]) -> Vec<Machine> {
    let mods = game.join("mods");
    let mut out: BTreeMap<String, Machine> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for m in list_mods(game) {
        // the same name the Mods page shows
        names.insert(m.id.clone(), crate::gui::category::title(&m.id, &m.card.name));
    }
    let add_config = |id: &str, dir: &Path, top: bool, out: &mut BTreeMap<String, Machine>| {
        let mut v: Vec<PathBuf> = crate::locked::read_dir(dir).into_iter().map(|d| d.1).collect();
        v.sort();
        for p in v {
            let Some(fname) = p.file_name().map(|x| x.to_string_lossy().to_string()) else { continue };
            let Some(stem) = fname.strip_suffix(".toml") else { continue };
            if stem.contains('.') || stem.ends_with("_rig") {
                continue;
            }
            let Some((class, kind)) = class_of(stem) else { continue };
            let key = format!("{class}/{kind}");
            if !top && out.contains_key(&key) {
                continue; // a site's own copy only when no mod has it at its top
            }
            let (mesh, paint) = config_look(&crate::locked::read_to_string(&p).unwrap_or_default());
            if let Some(m) = out.get_mut(&key) {
                // a later mod's copy wins (as in the game), but the machine stays the first mod's
                m.src = Some(p.clone());
                if !mesh.is_empty() {
                    m.mesh = mesh;
                }
                m.paint = paint.or(m.paint);
                continue;
            }
            out.insert(key, Machine { class: class.to_string(), kind, file: format!("machines/{fname}"), from: id.to_string(), src: Some(p.clone()), extra: toml::Table::new(), mesh, paint, name: String::new() });
        }
    };
    for id in on {
        add_config(id, &mods.join(id).join("machines"), true, &mut out);
    }
    for id in on {
        for (_, dp, _) in crate::locked::read_dir(&mods.join(id).join("sites")) {
            add_config(id, &dp.join("machines"), false, &mut out);
        }
    }
    // the rows the sites have: the game's classes, the tractor's kinds, and the keys rows carry beside kind and file
    let mut fileless: BTreeSet<String> = BTreeSet::new();
    let mut seen_rows: BTreeSet<String> = BTreeSet::new();
    for s in sites(game, on) {
        let Ok((text, _)) = site_text(game, on, &s.id) else { continue };
        let Ok(t) = text.parse::<toml::Table>() else { continue };
        for c in CLASSES {
            let rows: Vec<toml::Table> = match t.get(c) {
                Some(toml::Value::Array(a)) => a.iter().filter_map(|r| r.as_table().cloned()).collect(),
                Some(toml::Value::Table(r)) => vec![r.clone()],
                _ => continue,
            };
            for r in rows {
                if !r.contains_key("x") {
                    continue;
                }
                let kind = r.get("kind").and_then(|k| k.as_str()).unwrap_or("").to_string();
                let file = r.get("file").and_then(|k| k.as_str()).unwrap_or("").to_string();
                let key = format!("{c}/{kind}");
                seen_rows.insert(key.clone());
                if file.is_empty() && !kind.is_empty() {
                    fileless.insert(key.clone());
                }
                let extra: toml::Table = r.iter().filter(|(k, _)| !matches!(k.as_str(), "x" | "z" | "y" | "yaw_deg" | "kind" | "file")).map(|(k, v)| (k.clone(), v.clone())).collect();
                match out.get_mut(&key) {
                    Some(m) => {
                        if m.extra.is_empty() {
                            m.extra = extra;
                        }
                    }
                    None if file.is_empty() => {
                        let mesh = format!("{}.mesh", if kind.is_empty() { c } else { &kind });
                        out.insert(key, Machine { class: c.to_string(), kind, file, from: String::new(), src: None, extra, mesh, paint: None, name: String::new() });
                    }
                    None => {}
                }
            }
        }
    }
    // the tractor's kinds are built into the game ("terror", the rollers): sites name them with no file, and a
    // tractor config no site places is not a kind the game knows (mods/mixer's tractor_mixer is the drum trailer)
    for k in &fileless {
        if let Some(m) = out.get_mut(k) {
            m.file.clear();
            m.src = None;
        }
    }
    out.retain(|k, m| m.class != "tractor" || seen_rows.contains(k) || m.kind.is_empty());
    // the game's own mounts are offered whether or not some map places one with a table row (2026-12-07: a plain
    // [[snowmobile]] or [[dirtbike]] row spawns one on both builds); its config is in data.pack, the game draws it
    let pack: BTreeSet<String> = game_file_names(game).unwrap_or_default().into_iter().map(|n| n.replace('\\', "/")).collect();
    for c in MOUNTS {
        let key = format!("{c}/");
        if !out.contains_key(&key) && pack.contains(&format!("machines/{c}.toml")) {
            out.insert(key, Machine { class: c.to_string(), kind: String::new(), file: String::new(), from: String::new(), src: None, extra: toml::Table::new(), mesh: String::new(), paint: None, name: String::new() });
        }
    }
    // the scenery mod's carrier (an invisible hauler that holds the props) is not a machine to place
    out.retain(|_, m| !m.kind.contains("scenery"));
    let mut v: Vec<Machine> = out.into_values().collect();
    // a name: the mod's own when it brings one machine, else the variant's
    let mut per_mod: BTreeMap<String, usize> = BTreeMap::new();
    for m in &v {
        *per_mod.entry(m.from.clone()).or_default() += 1;
    }
    // a liftable piece's name: the in-game spawner's [names] row for its file ("Name | TAG", the name part), so both
    // lists say the same; else its kind ("Concrete 1200 (pipe)")
    let spawner_names: toml::Table = find_file(game, on, "dt_spawner.toml").and_then(|b| String::from_utf8_lossy(&b.0).parse::<toml::Table>().ok())
        .and_then(|t| t.get("names").and_then(|n| n.as_table()).cloned()).unwrap_or_default();
    for m in v.iter_mut() {
        let cls = pretty(&m.class);
        let tidy = |w: &str| crate::gui::category::title(w, &pretty(w));
        if LIFT_CLASSES.contains(&m.class.as_str()) {
            let stem = format!("{}_{}", m.class, m.kind);
            m.name = spawner_names.get(&stem).and_then(|n| n.as_str()).map(|n| n.split('|').next().unwrap_or(n).trim().to_string())
                .filter(|n| !n.is_empty() && n != "-").unwrap_or_else(|| format!("{} ({})", pretty(&m.kind), m.class));
            if m.mesh.is_empty() {
                m.mesh = format!("{}.mesh", m.class);
            }
            continue;
        }
        m.name = if m.from.is_empty() {
            if m.kind.is_empty() { format!("The game's {}", cls.to_lowercase()) } else { format!("{} ({})", tidy(&m.kind), cls.to_lowercase()) }
        } else if per_mod.get(&m.from) == Some(&1) {
            names.get(&m.from).cloned().unwrap_or_else(|| tidy(&m.kind))
        } else {
            // the mod's name and what the variant adds to it: volvo_l90 + "volvo_l90_dd99" is "Volvo L90 Dd99"
            let own: BTreeSet<&str> = m.from.split('_').collect();
            let rest: Vec<&str> = m.kind.split('_').filter(|w| !own.contains(w)).collect();
            let base = names.get(&m.from).cloned().unwrap_or_else(|| tidy(&m.from));
            if rest.is_empty() { base } else { format!("{base} {}", pretty(&rest.join("_"))) }
        };
        if m.mesh.is_empty() {
            m.mesh = format!("{}.mesh", m.class);
        }
    }
    #[cfg(feature = "spawner-studio")]
    crate::machine_setups::decorate(game, &mut v);
    v.sort_by(|a, b| a.class.cmp(&b.class).then(a.name.cmp(&b.name)));
    v
}

/// The mesh of a machine, from the mods (the last that has it) or the game.
pub fn machine_mesh(game: &Path, on: &[String], m: &Machine) -> Option<Vec<u8>> {
    if let Some(src) = &m.src {
        if let Some(dir) = src.parent() {
            if let Ok(b) = crate::shown::mesh(game, &dir.join(&m.mesh)) {
                return Some(b);
            }
        }
    }
    // the machine's own mod first (a later mod may carry only its config, as driver_clips does), then any
    if !m.from.is_empty() {
        if let Ok(b) = crate::shown::mesh(game, &mod_path(game, &m.from, &format!("machines/{}", m.mesh))) {
            return Some(b);
        }
    }
    let rel = format!("machines/{}", m.mesh);
    crate::shown::by_path(game, &rel).or_else(|| find_file(game, on, &rel).map(|x| x.0))
}

/// The meshes a mod carries, biggest first, with the paint its config gives each (Library's 3D view).
pub fn mod_meshes(game: &Path, id: &str) -> Vec<(String, PathBuf, Option<([f32; 3], [f32; 3])>)> {
    let dir = game.join("mods").join(id);
    let files = crate::locked::walk_all(&dir);
    let mut looks: BTreeMap<String, ([f32; 3], [f32; 3])> = BTreeMap::new();
    for (rel, p) in &files {
        if rel.ends_with(".toml") && !rel.ends_with(".walk.toml") {
            let (mesh, paint) = config_look(&crate::locked::read_to_string(p).unwrap_or_default());
            if let (false, Some(pt)) = (mesh.is_empty(), paint) {
                looks.entry(mesh).or_insert(pt);
            }
        }
    }
    let mut v: Vec<(String, PathBuf, u64)> = files.into_iter().filter(|(r, _)| r.ends_with(".mesh"))
        .map(|(r, p)| { let n = crate::locked::len(&p).unwrap_or(0); (r, p, n) }).collect();
    v.sort_by(|a, b| b.2.cmp(&a.2));
    let mut seen = BTreeSet::new();
    v.into_iter().filter(|(r, _, _)| seen.insert(r.rsplit('/').next().unwrap_or(r).to_string())).map(|(r, p, _)| {
        let name = r.rsplit('/').next().unwrap_or(&r).to_string();
        let look = looks.get(&name).copied();
        (name, p, look)
    }).collect()
}

pub fn read_spawns(game: &Path) -> Vec<Spawn> {
    fs::read_to_string(game.join("mods").join(SPAWN_MOD).join("spawns.toml")).ok().and_then(|t| toml::from_str::<SpawnFile>(&t).ok()).map(|f| f.spawn).unwrap_or_default()
}

fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// A loaded mod has `sites/<site>/machines/<name>` already (the machine's home site): nothing to write there.
fn site_has(game: &Path, on: &[String], site: &str, name: &str) -> bool {
    on.iter().any(|id| crate::locked::is_file(&mod_path(game, id, &format!("sites/{site}/machines/{name}"))))
}

/// A machine's config and the folder its mod keeps it in, from the data root ("machines", or
/// "sites/<home site>/machines" for a machine only a site mod carries).
fn config_source(game: &Path, on: &[String], m: Option<&Machine>, name: &str) -> Option<(Vec<u8>, String)> {
    if let Some(m) = m {
        if let Some(src) = &m.src {
            let root = game.join("mods").join(&m.from);
            if let (Ok(b), Some(dir)) = (crate::locked::read(src), src.parent().and_then(|d| d.strip_prefix(&root).ok())) {
                // a locked mod's virtual path: mods\<id>\mod.dtenc\<rel>
                let rel: Vec<String> = dir.components().map(|c| c.as_os_str().to_string_lossy().to_string()).filter(|c| c != crate::locked::FILE_NAME).collect();
                return Some((b, rel.join("/")));
            }
        }
    }
    find_file(game, on, &format!("machines/{name}")).map(|(b, _)| (b, "machines".to_string()))
}

/// A config's bare file names (`file = "d4.mesh"`, `rig = "d4_rig.toml"`, a tool's own mesh) made to point from
/// data/sites/<site>/machines/ back to where its mod keeps them: `../../../<rel>/d4.mesh`. Seen working in a test copy
/// (2026-12-06): "walk surface: .../sites/valley/machines/../../../machines/d4.walk.toml".
fn point_back(text: &str, rel: &str) -> String {
    point_back_from(text, rel, 3)
}
/// The same from a folder `ups` levels under the data root (5 for sites/<site>/versions/<stamp>/machines).
fn point_back_from(text: &str, rel: &str, ups: usize) -> String {
    let up = "../".repeat(ups);
    let mut out = String::with_capacity(text.len() + 256);
    for line in text.lines() {
        // only key = "value" lines; comments and tables pass as they are
        let t = line.trim_start();
        if t.starts_with('#') || !t.contains('"') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut rest = line;
        let mut done = String::new();
        while let Some(a) = rest.find('"') {
            let after = &rest[a + 1..];
            let Some(b) = after.find('"') else { break };
            let v = &after[..b];
            let bare = !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
            let ext = [".mesh", ".toml", ".coarse", ".finish", ".wav", ".ogg"].iter().any(|e| v.to_ascii_lowercase().ends_with(e));
            done.push_str(&rest[..a + 1]);
            if bare && ext {
                done.push_str(&format!("{up}{rel}/{v}"));
            } else {
                done.push_str(v);
            }
            done.push('"');
            rest = &after[b + 1..];
        }
        done.push_str(rest);
        out.push_str(&done);
        out.push('\n');
    }
    out
}

/// The rows of one spawn as the site file's text.
/// At the launcher's start (1.3.8.1): my_spawns written before the kept versions were known (or before a game update
/// brought new ones) is written again, so Continue shows the added machines. Returns what it said when it did.
pub fn refresh_versions(game: &Path) -> Option<String> {
    let list = read_spawns(game);
    if list.is_empty() || crate::core::game_running(game) {
        return None;
    }
    let on = on_mods(game);
    let dir = game.join("mods").join(SPAWN_MOD);
    let sites: BTreeSet<&str> = list.iter().map(|s| s.site.as_str()).filter(|s| !s.starts_with(CUSTOM)).collect();
    let stale = sites.iter().any(|s| site_versions(game, &on, s).iter().any(|(rel, _)| !dir.join(rel).is_file()));
    if !stale {
        return None;
    }
    match drop_missing(game) {
        Ok(_) => Some("Your machines on maps were written again: they now show when you continue a save too.".into()),
        Err(x) => Some(format!("Your machines on maps could not be written again ({x}). Open More, Maps, and add or remove one to try again.")),
    }
}

/// The kept versions of a map the game continues saves on (sites/<site>/versions/<stamp>/<site>.toml), from the
/// loaded mods (the last that has one wins) and data.pack, with their text.
fn site_versions(game: &Path, on: &[String], site: &str) -> Vec<(String, String)> {
    let mut rels: BTreeSet<String> = BTreeSet::new();
    let want = |r: &str| {
        let p: Vec<&str> = r.split('/').collect();
        p.len() == 5 && p[0] == "sites" && p[1] == site && p[2] == "versions" && p[4] == format!("{site}.toml")
    };
    for n in game_file_names(game).unwrap_or_default() {
        let n = n.replace('\\', "/");
        if want(&n) {
            rels.insert(n);
        }
    }
    for id in on {
        for (rel, _) in crate::locked::walk_all(&game.join("mods").join(id)) {
            let rel = format!("sites/{}", rel.strip_prefix("sites/").unwrap_or(""));
            if want(&rel) {
                rels.insert(rel);
            }
        }
    }
    rels.into_iter().filter_map(|r| find_file(game, on, &r).map(|(b, _)| (r, String::from_utf8_lossy(&b).to_string()))).collect()
}

/// The added rows on another copy of a map (a kept version): what save_spawns does to the site file, without the
/// configs (those are written once, beside the site file).
fn add_rows(text: &str, list: &[&Spawn]) -> Res<String> {
    let mut text = text.to_string();
    let before: toml::Table = text.parse().map_err(|x| format!("it does not read ({x})"))?;
    let spawns_here = spawn_rows(&text);
    let mut kept: BTreeSet<String> = BTreeSet::new();
    let mut want: BTreeMap<String, usize> = BTreeMap::new();
    for s in list {
        let table = table_of(&s.class);
        if let Some(toml::Value::Table(_)) = before.get(table) {
            let head = format!("[{table}]");
            let lines: Vec<String> = text.lines().map(|l| if l.trim() == head { format!("[[{table}]]") } else { l.to_string() }).collect();
            text = lines.join("\n");
            text.push('\n');
        }
        if table == s.class && before.get(&s.class).is_none() && !kept.contains(&s.class) {
            if let Some((x, z, yaw)) = spawns_here.get(&s.class).or_else(|| spawns_here.get(&format!("machine:{}", s.class))) {
                text.push_str(&format!("\n# {SPAWN_MOD}: the map's own {} on its spawn row, so the added one does not take its place\n[[{}]]\nx = {}\nz = {}\nyaw_deg = {}\n",
                    s.class, s.class, num(*x), num(*z), num(*yaw)));
                kept.insert(s.class.clone());
                *want.entry(s.class.clone()).or_insert(0) += 1;
            }
        }
        text.push_str(&row_text(s));
        let had = match before.get(table) {
            Some(toml::Value::Array(a)) => a.len(),
            Some(toml::Value::Table(_)) => 1,
            _ => 0,
        };
        *want.entry(table.to_string()).or_insert(had) += 1;
    }
    let after: toml::Table = text.parse().map_err(|x| format!("the rows could not be added ({x})"))?;
    for (c, n) in &want {
        let got = after.get(c).and_then(|v| v.as_array()).map_or(0, |a| a.len());
        if got != *n {
            return Err(format!("{c} rows came out {got}, not {n}; nothing was written"));
        }
    }
    Ok(text)
}

fn row_text(s: &Spawn) -> String {
    let mut t = format!("\n# {SPAWN_MOD}: {}, added on the launcher's Maps page\n[[{}]]\nx = {}\nz = {}\nyaw_deg = {}\n", if s.name.is_empty() { &s.class } else { &s.name }, table_of(&s.class), num(s.x), num(s.z), num(s.yaw_deg));
    if LIFT_CLASSES.contains(&s.class.as_str()) {
        // an [[attachment]] row's kind is the class; the variant is its file
        t.push_str(&format!("kind = {}\n", toml::Value::String(s.class.clone())));
    } else if !s.kind.is_empty() {
        t.push_str(&format!("kind = {}\n", toml::Value::String(s.kind.clone())));
    }
    if !s.file.is_empty() {
        t.push_str(&format!("file = {}\n", toml::Value::String(s.file.clone())));
    }
    for (k, v) in &s.extra {
        if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            t.push_str(&format!("{k} = {v}\n"));
        }
    }
    t
}

/// Writes mods/my_spawns from the list and puts it last in the load order (or takes it away when the list is empty).
/// Returns what it did.
pub fn save_spawns(game: &Path, spawns: &[Spawn], machines: &[Machine]) -> Res<String> {
    let mods = game.join("mods");
    let dir = mods.join(SPAWN_MOD);
    if dir.exists() {
        let card = fs::read_to_string(dir.join("mod.toml")).unwrap_or_default();
        if !card.contains(MARK) {
            return Err(format!("mods\\{SPAWN_MOD} is a mod this launcher did not make: it is left alone. Rename it to use this page."));
        }
    }
    let on = on_mods(game);
    let rows: Vec<(String, bool)> = list_mods(game).into_iter().map(|m| (m.id, m.on)).collect();
    if spawns.is_empty() {
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|x| format!("removing mods\\{SPAWN_MOD}: {x}"))?;
        }
        save_order(game, &rows.into_iter().filter(|r| r.0 != SPAWN_MOD).collect::<Vec<_>>())?;
        return Ok("No machines added any more: my_spawns is gone, every map is as its mod made it.".into());
    }
    // build the new folder beside, then swap it in
    let tmp = mods.join(format!(".{SPAWN_MOD}.new"));
    let _ = fs::remove_dir_all(&tmp);
    let mut depends: BTreeSet<String> = BTreeSet::new();
    let mut variants = false;
    let mut by_site: BTreeMap<String, Vec<&Spawn>> = BTreeMap::new();
    for s in spawns {
        by_site.entry(s.site.clone()).or_default().push(s);
    }
    for (key, list) in &by_site {
        let custom = key.starts_with(CUSTOM);
        let out_id = if custom { custom_out_id(key) } else { key.clone() };
        let site = &out_id;
        let (mut text, from) = site_text(game, &on, key)?;
        if custom {
            let name = text.lines().take(40).find_map(|l| l.trim().strip_prefix("name = \"").and_then(|r| r.strip_suffix('"')).map(|x| x.to_string()))
                .unwrap_or_else(|| pretty(key.rsplit('/').next().unwrap_or(key)));
            text = with_name(&text, &format!("{name} + my machines"));
        }
        if !from.is_empty() {
            depends.insert(from.clone());
        }
        let before: toml::Table = text.parse().map_err(|x| format!("{site}: its site file does not read ({x})"))?;
        let mut configs: Vec<(String, String)> = Vec::new();
        let spawns_here = spawn_rows(&text);
        let mut kept: BTreeSet<String> = BTreeSet::new();
        let mut want: BTreeMap<String, usize> = BTreeMap::new();
        for s in list {
            // a class written as one table ([truck]) becomes the first of a list ([[truck]]): TOML reads what
            // follows it ([truck.x]) as that first row's, as before
            let table = table_of(&s.class);
            if let Some(toml::Value::Table(_)) = before.get(table) {
                let head = format!("[{table}]");
                let lines: Vec<String> = text.lines().map(|l| if l.trim() == head { format!("[[{table}]]") } else { l.to_string() }).collect();
                text = lines.join("\n");
                text.push('\n');
            }
            // The machine's config goes into the site's own folder under its usual name: the variants patch builds
            // a kind's config path there (`machines/<class>_<kind>.toml`), and without it an excavator stood as the
            // game's own (seen on Valley and Flower Hill, 2026-12-06). Its mesh, rig and walk names are rewritten
            // to point back where the mod keeps them ("../../../machines/sk480.mesh"), because the game reads them
            // beside the config: a plain copy had it look for "sites/valley/machines/d4.mesh" and draw a stand-in.
            // So only the small config is written, never a mesh.
            // "A class's first table stands on the class's spawn recipe row" (README, 2026-12-05): on a map with no
            // table of this class, the added row would take the place of the map's own machine at its spawn point
            // (seen 2026-12-06: an added D4 stood where Valley's own dozer stands, an added SK480 went to Valley's
            // excavator spot, far from the start). So the map's own machine gets a plain first table on its spawn
            // row, and the added one stands where it was put.
            if table == s.class && before.get(&s.class).is_none() && !kept.contains(&s.class) {
                if let Some((x, z, yaw)) = spawns_here.get(&s.class).or_else(|| spawns_here.get(&format!("machine:{}", s.class))) {
                    text.push_str(&format!("
# {SPAWN_MOD}: the map's own {} on its spawn row, so the added one does not take its place
[[{}]]
x = {}
z = {}
yaw_deg = {}
",
                        s.class, s.class, num(*x), num(*z), num(*yaw)));
                    kept.insert(s.class.clone());
                    *want.entry(s.class.clone()).or_insert(0) += 1;
                }
            }
            if !s.file.is_empty() {
                let m = machines.iter().find(|m| m.class == s.class && m.kind == s.kind);
                if let Some(m) = m.filter(|m| !m.from.is_empty()) {
                    depends.insert(m.from.clone());
                }
                let name = s.file.rsplit('/').next().unwrap_or(&s.file).to_string();
                if !site_has(game, &on, site, &name) && !configs.iter().any(|(n, _)| n == &name) {
                    let (bytes, rel) = config_source(game, &on, m, &name).ok_or_else(|| format!("{}: its file {name} is in no loaded mod", s.name))?;
                    configs.push((name, point_back(&String::from_utf8_lossy(&bytes), &rel)));
                }
            }
            text.push_str(&row_text(s));
            let had = match before.get(table) {
                Some(toml::Value::Array(a)) => a.len(),
                Some(toml::Value::Table(_)) => 1,
                _ => 0,
            };
            *want.entry(table.to_string()).or_insert(had) += 1;
            if !s.kind.is_empty() {
                variants = true;
            }
        }
        let after: toml::Table = text.parse().map_err(|x| format!("{site}: the rows could not be added ({x})"))?;
        for (c, n) in &want {
            let got = after.get(c).and_then(|v| v.as_array()).map_or(0, |a| a.len());
            if got != *n {
                return Err(format!("{site}: {c} rows came out {got}, not {n}; nothing was written"));
            }
        }
        let sdir = tmp.join("sites").join(site);
        if custom {
            // the custom map's own files beside it (imprints, baked water) come along under their names; the editor's
            // logs and the Workshop's id file stay behind
            if let Some(dir) = custom_maps(game).into_iter().find(|(k, _)| k == key).and_then(|(_, f)| f.parent().map(Path::to_path_buf)) {
                fs::create_dir_all(&sdir).map_err(|x| format!("writing my_spawns: {x}"))?;
                for f in fs::read_dir(&dir).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_file()) {
                    let n = f.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    let skip = n.ends_with(".toml") && (n == "workshop.toml" || n.contains(".edits.") || n.ends_with(".workshop.toml") || f.file_stem().map_or(false, |st| st.to_string_lossy() == key.rsplit('/').next().unwrap_or("")));
                    if !skip {
                        fs::copy(&f, sdir.join(&n)).map_err(|x| format!("copying {}: {x}", f.display()))?;
                    }
                }
            }
        }
        fs::create_dir_all(&sdir).map_err(|x| format!("writing my_spawns: {x}"))?;
        fs::write(sdir.join(format!("{site}.toml")), text).map_err(|x| format!("writing my_spawns: {x}"))?;
        // 1.3.8.1: build 27184849 continues a save on the copy of the map it was made on, kept as
        // sites/<site>/versions/<stamp>/<site>.toml ("played from ...versions\550cfe12e06bf614\flower_hill.toml"),
        // so rows added to the site file alone never showed on Continue. Each kept version gets the same rows
        // (its own ground stays, so its stamp and the save's match as before).
        if !custom {
            for (rel, base) in site_versions(game, &on, key) {
                let with = add_rows(&base, list).map_err(|x| format!("{site} ({rel}): {x}"))?;
                let to = tmp.join(&rel);
                let vdir = to.parent().unwrap().to_path_buf();
                fs::create_dir_all(&vdir).map_err(|x| format!("writing my_spawns: {x}"))?;
                fs::write(&to, with).map_err(|x| format!("writing my_spawns: {x}"))?;
                // the game reads a row's `file` beside the version it plays: each added kind's config goes there too
                for s in list.iter().filter(|s| !s.file.is_empty()) {
                    let name = s.file.rsplit('/').next().unwrap_or(&s.file).to_string();
                    let m = machines.iter().find(|m| m.class == s.class && m.kind == s.kind);
                    let (bytes, crel) = config_source(game, &on, m, &name).ok_or_else(|| format!("{}: its file {name} is in no loaded mod", s.name))?;
                    fs::create_dir_all(vdir.join("machines")).map_err(|x| format!("writing my_spawns: {x}"))?;
                    fs::write(vdir.join("machines").join(&name), point_back_from(&String::from_utf8_lossy(&bytes), &crel, 5)).map_err(|x| format!("writing my_spawns: {x}"))?;
                }
            }
        }
        if !configs.is_empty() {
            fs::create_dir_all(sdir.join("machines")).map_err(|x| format!("writing my_spawns: {x}"))?;
        }
        for (name, body) in configs {
            fs::write(sdir.join("machines").join(&name), body).map_err(|x| format!("writing my_spawns: {x}"))?;
        }
    }
    let mut list = SpawnFile { spawn: spawns.to_vec() };
    list.spawn.sort_by(|a, b| a.site.cmp(&b.site));
    let card = format!(
        "# {MARK}. Do not edit: the page writes this folder again from spawns.toml on every change.\nid = \"{SPAWN_MOD}\"\nname = \"My machines on maps\"\nversion = \"1\"\ndescription = \"Machines you added to maps on the launcher's Maps page: {} on {} map(s).\"\nneeds_patches = [{}]\ndepends = [{}]\n",
        spawns.len(), by_site.len(),
        if variants { "\"variants\"" } else { "" },
        depends.iter().map(|d| format!("\"{d}\"")).collect::<Vec<_>>().join(", "));
    fs::write(tmp.join("mod.toml"), card).map_err(|x| format!("writing my_spawns: {x}"))?;
    fs::write(tmp.join("spawns.toml"), toml::to_string(&list).map_err(|x| x.to_string())?).map_err(|x| format!("writing my_spawns: {x}"))?;
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|x| format!("replacing mods\\{SPAWN_MOD}: {x}"))?;
    }
    fs::rename(&tmp, &dir).map_err(|x| format!("replacing mods\\{SPAWN_MOD}: {x}"))?;
    // last in the load order, so its site copies win
    let mut rows: Vec<(String, bool)> = rows.into_iter().filter(|r| r.0 != SPAWN_MOD).collect();
    let at = rows.iter().rposition(|r| r.1).map_or(0, |i| i + 1);
    rows.insert(at, (SPAWN_MOD.to_string(), true));
    save_order(game, &rows)?;
    Ok(format!("{} machine(s) on {} map(s), in mods\\{SPAWN_MOD}. They show the next time the game starts.", spawns.len(), by_site.len()))
}
