//! Game mods a release carries (1.5.20, the Cat 6090 FS by blake). On build 27290801 the game loads its own format-2
//! mods only from its data home, <home>\mods (%APPDATA%\Dirt Town\<account>\mods), and the sideloader leaves them to the
//! game. A release pack can only put mods in <game>\mods, so such a mod ships inside an ordinary release mod whose card
//! names the folder that holds the game mod (`home_mod = "game_mod"`; the card's own files_root keeps the sideloader
//! from serving those files). This module copies that folder to <home>\mods\<id> while the release mod is on:
//!   - only on a build whose game mods live in the data home (core::native_to), and never while the game runs;
//!   - a copy that already matches is left alone, so a start or a second setup changes nothing;
//!   - a folder of that name the launcher did not put there (the player's own copy, or one the player changed) is moved
//!     to <home>\mods_backup\<id>-<time>, outside the mods folder, so it is kept and the game never loads it twice;
//!   - the player's other data-home mods are never touched.
//! What was copied is listed in <game>\mods\.installed\<id>.home.toml (path and SHA-256 per file).

use crate::core::{e, native_card, native_to, sha_file, valid_id, NativeTo, Res};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The card key naming the game mod's folder inside a release mod.
pub const KEY: &str = "home_mod";

fn walk(dir: &Path, rel: &str, out: &mut BTreeMap<String, PathBuf>) {
    for x in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = x.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        if x.path().is_dir() {
            walk(&x.path(), &r, out);
        } else {
            out.insert(r, x.path());
        }
    }
}

/// rel path -> SHA-256 of every file under `dir`.
fn hashes(dir: &Path) -> Res<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    walk(dir, "", &mut files);
    files.into_iter().map(|(r, p)| Ok((r, sha_file(&p)?))).collect()
}

fn record_path(game: &Path, id: &str) -> PathBuf {
    game.join("mods").join(".installed").join(format!("{id}.home.toml"))
}

fn read_record(game: &Path, id: &str) -> Option<BTreeMap<String, String>> {
    let t: toml::Table = fs::read_to_string(record_path(game, id)).ok()?.parse().ok()?;
    let files = t.get("file")?.as_table()?;
    Some(files.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
}

fn write_record(game: &Path, id: &str, files: &BTreeMap<String, String>) -> Res<()> {
    let mut t = format!("# {id}: the game mod the launcher copied to the game's data home (home_mods.rs). Path and SHA-256 per file.\n[file]\n");
    for (r, h) in files {
        t.push_str(&format!("{} = \"{h}\"\n", toml::Value::String(r.clone())));
    }
    fs::create_dir_all(record_path(game, id).parent().unwrap()).map_err(e("making mods\\.installed"))?;
    fs::write(record_path(game, id), t).map_err(e("writing the data home record"))
}

fn copy_dir(from: &Path, to: &Path) -> Res<()> {
    let mut files = BTreeMap::new();
    walk(from, "", &mut files);
    for (r, p) in files {
        let dst = to.join(&r);
        fs::create_dir_all(dst.parent().unwrap()).map_err(e("making a folder in your game data folder"))?;
        fs::copy(&p, &dst).map_err(e(&format!("copying {r} to your game data folder")))?;
    }
    Ok(())
}

/// The release mods that carry a game mod: (id, the game mod's folder), switched on, in `game`\mods.
pub fn carriers(game: &Path) -> Vec<(String, PathBuf)> {
    crate::core::list_mods(game).into_iter().filter(|m| m.on).filter_map(|m| {
        let dir = game.join("mods").join(&m.id);
        let card: toml::Table = fs::read_to_string(dir.join("mod.toml")).ok()?.parse().ok()?;
        let sub = card.get(KEY)?.as_str()?.to_string();
        if !valid_id(&sub) || !valid_id(&m.id) {
            return None;
        }
        let src = dir.join(&sub);
        let inner: toml::Table = fs::read_to_string(src.join("mod.toml")).ok()?.parse().ok()?;
        native_card(&inner).then_some((m.id, src))
    }).collect()
}

/// At the launcher's start and after a setup, update or FIX MY INSTALL. Some(what it did) when it did anything.
pub fn sync(game: &Path) -> Option<String> {
    let mut notes = crate::equipment_020::repair(game);
    notes.extend(sync_to(game, &native_to(game)));
    (!notes.is_empty()).then(|| crate::said::join(notes))
}

pub fn sync_to(game: &Path, to: &NativeTo) -> Option<String> {
    let NativeTo::Home(home) = to else { return None };
    if crate::core::game_running(game) {
        return None;
    }
    // one line for the player, with the mods' names as the Mods page shows them; ids and paths are the details
    let (mut copied, mut failed, mut details) = (Vec::new(), Vec::new(), Vec::new());
    for (id, src) in carriers(game) {
        let card = crate::core::read_card(&game.join("mods").join(&id), &id);
        let name = crate::gui::category::title(&id, &card.name);
        match sync_one(game, home, &id, &src) {
            Ok(Some(kept)) => {
                if let Some(at) = kept {
                    details.push(format!("Your own copy of {name} is kept in {}.", at.display()));
                }
                details.push(format!("{id}: copied to your game data folder."));
                copied.push(name);
            }
            Ok(None) => {}
            Err(x) => {
                details.push(format!("{id}: {x}"));
                failed.push(name);
            }
        }
    }
    let mut short = Vec::new();
    if !copied.is_empty() {
        let (was, it) = if copied.len() == 1 { ("was", "it") } else { ("were", "them") };
        short.push(format!("Ready: {} {was} copied where the game loads {it}.", list(&copied)));
    }
    if details.iter().any(|d| d.starts_with("Your own copy")) {
        short.push("Your own copy was kept aside.".to_string());
    }
    if !failed.is_empty() {
        short.push(format!("{} could not be copied where the game loads {}. Close the game, then press Fix my mods.", list(&failed), if failed.len() == 1 { "it" } else { "them" }));
    }
    (!short.is_empty()).then(|| crate::said::with_details(&short.join(" "), &details.join("\n")))
}

/// "A", "A and B", "A, B and C".
fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// Some when something was copied: with where the player's own copy of that name went, if there was one.
fn sync_one(game: &Path, home: &Path, id: &str, src: &Path) -> Res<Option<Option<PathBuf>>> {
    let want = hashes(src)?;
    if crate::guard::managed(game) && crate::core::which_game(game).is_some_and(|g|matches!(g.build,27345207|27366926|27535554))
        && !crate::guard::native_source_ok(id,&want){
        return Err("The official source files changed. Use Fix my mods before copying them.".into());
    }
    // Validate the untouched carrier against its package first. Only the
    // installed data-home definition and its receipt use the 0.2.0 digest.
    let cat = crate::cat_native::definition(id, crate::core::which_game(game).map(|g| g.build))
        .filter(|d| want.get(d.file).is_some_and(|h| h == d.original));
    let mut want = want;
    if let Some(d) = cat {
        want.insert(d.file.to_owned(), d.current.to_owned());
    }
    let mods = home.join("mods");
    let target = mods.join(id);
    let mut kept = None;
    if target.exists() {
        let have = hashes(&target)?;
        if have == want {
            if read_record(game, id).as_ref() != Some(&want) {
                write_record(game, id, &want)?;
            }
            return Ok(None);
        }
        if let Some(d) = cat {
            // When every file matches the old official package, replace just
            // the single TOML with an atomic write. Never rewrite its meshes.
            let mut before = want.clone();
            before.insert(d.file.to_owned(), d.original.to_owned());
            if have == before {
                d.convert(&target)?;
                write_record(game, id, &want)?;
                return Ok(Some(None));
            }
        }
        if read_record(game, id).as_ref() == Some(&have) {
            fs::remove_dir_all(&target).map_err(e(&format!("replacing {id} in your game data folder")))?;
        } else {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let keep = home.join("mods_backup").join(format!("{id}-{stamp}"));
            fs::create_dir_all(keep.parent().unwrap()).map_err(e("making mods_backup in your game data folder"))?;
            fs::rename(&target, &keep).map_err(e(&format!("moving your own {id} to mods_backup")))?;
            kept = Some(keep);
        }
    }
    let tmp = mods.join(".incoming_launcher");
    if tmp.exists() {
        fs::remove_dir_all(&tmp).map_err(e("clearing .incoming_launcher"))?;
    }
    let r = copy_dir(src, &tmp.join(id)).and_then(|_| {
        if let Some(d) = cat {
            d.convert(&tmp.join(id))?;
        }
        fs::rename(tmp.join(id), &target).map_err(e(&format!("putting {id} in your game data folder")))
    });
    fs::remove_dir_all(&tmp).ok();
    r?;
    write_record(game, id, &want)?;
    Ok(Some(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(n: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("dtl_homemods_{n}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game = root.join("game");
        let home = root.join("home").join("789");
        fs::create_dir_all(home.join("mods").join("players_own")).unwrap();
        fs::write(home.join("mods").join("players_own").join("mod.toml"), "format = 2\n").unwrap();
        let carrier = game.join("mods").join("cat6090_fs");
        fs::create_dir_all(carrier.join("game_mod").join("machines")).unwrap();
        fs::write(carrier.join("mod.toml"), "id = \"cat6090_fs\"\nname = \"Cat 6090 FS\"\nfiles_root = \"none\"\nhome_mod = \"game_mod\"\n").unwrap();
        fs::write(carrier.join("game_mod").join("mod.toml"), "format = 2\n[[item]]\nkind = \"x\"\n").unwrap();
        fs::write(carrier.join("game_mod").join("machines").join("cat.toml"), "a = 1\n").unwrap();
        fs::write(game.join("mods").join("loadorder.toml"), "order = [\"cat6090_fs\"]\noff = []\n").unwrap();
        (game, home)
    }

    #[test]
    fn copies_once_and_then_leaves_it() {
        let (game, home) = tree("once");
        let to = NativeTo::Home(home.clone());
        let said = sync_to(&game, &to).unwrap();
        let (short, details) = crate::said::split(&said);
        assert_eq!(short, "Ready: Cat 6090 FS was copied where the game loads it.");
        assert!(details.contains("cat6090_fs"), "{details}");
        assert_eq!(fs::read_to_string(home.join("mods/cat6090_fs/machines/cat.toml")).unwrap(), "a = 1\n");
        assert_eq!(sync_to(&game, &to), None, "a second run changes nothing");
        assert!(home.join("mods/players_own/mod.toml").is_file(), "the player's other game mods stay");
        assert!(!home.join("mods_backup").exists());
    }

    #[test]
    fn the_players_own_copy_is_kept_outside_the_mods_folder() {
        let (game, home) = tree("own");
        fs::create_dir_all(home.join("mods/cat6090_fs")).unwrap();
        fs::write(home.join("mods/cat6090_fs/mod.toml"), "format = 2\n# the player's own download\n").unwrap();
        let said = sync_to(&game, &NativeTo::Home(home.clone())).unwrap();
        assert!(said.contains("kept"), "{said}");
        let kept: Vec<_> = fs::read_dir(home.join("mods_backup")).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1);
        assert!(fs::read_to_string(kept[0].path().join("mod.toml")).unwrap().contains("own download"));
        let in_mods: Vec<String> = fs::read_dir(home.join("mods")).unwrap().flatten().map(|x| x.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(in_mods.iter().filter(|n| n.starts_with("cat6090")).count(), 1, "no second copy the game would load: {in_mods:?}");
    }

    #[test]
    fn an_update_replaces_only_what_the_launcher_put_there() {
        let (game, home) = tree("update");
        let to = NativeTo::Home(home.clone());
        sync_to(&game, &to).unwrap();
        fs::write(game.join("mods/cat6090_fs/game_mod/machines/cat.toml"), "a = 2\n").unwrap();
        let said = sync_to(&game, &to).unwrap();
        assert!(!said.contains("kept"), "the launcher's own copy is replaced, not backed up: {said}");
        assert_eq!(fs::read_to_string(home.join("mods/cat6090_fs/machines/cat.toml")).unwrap(), "a = 2\n");
        assert!(!home.join("mods_backup").exists());
    }

    #[test]
    fn nothing_on_older_builds_or_when_switched_off() {
        let (game, home) = tree("older");
        assert_eq!(sync_to(&game, &NativeTo::Install), None);
        fs::write(game.join("mods").join("loadorder.toml"), "order = []\noff = [\"cat6090_fs\"]\n").unwrap();
        assert_eq!(sync_to(&game, &NativeTo::Home(home.clone())), None);
        assert!(!home.join("mods/cat6090_fs").exists());
    }
}
