//! Classic excavator keys (2026-12-11, for 1.5.19). Steam build 27290801 (public, 2026-12-10, the "Out of Ore"
//! keyboard) moved the excavator to W A S D + Q E on the left hand, I J K L + U O on the right and the arrows for
//! driving. A player asked for the keys from before that update (build 27184849) back, with an on/off switch.
//!
//! How: the game reads the player's own bindings from <home>\player\bindings.toml over its defaults (log line
//! "bindings: defaults from <game>/data/bindings.toml, the player's from <home>/player/bindings.toml"). This switch
//! writes the old keyboard cells of eight [excavator.*] rows there and nothing else: no pad or stick cell, no other
//! machine, no other row. Off puts back what those cells held before (or removes them, so the game's new defaults
//! apply).
//!
//! Online: the join check compares the data stamp only, and 27290801 builds it over <game>/data (data.pack and the
//! mods' overlay; sub_1408373b0 -> sub_1408347a0 over sub_1412afce0's "data: tree"). The player's file is in
//! %APPDATA% and is not in it, so friends can have different keys (as with any rebinding). Read 2026-12-11, not run.
//!
//! The game's own migration (27290801 sub_140024c30 at 0x1400292d8): when the player file's `version` is missing or
//! below 5, every excavator.* key cell is put back to the defaults ("excavator.%s's keys from before the Out of Ore
//! keyboard go back to the defaults"). 27290801 itself writes version = 9. So a file is written with version 9 when
//! the switch makes it, and an older file (version below 5) is left alone: the game updates it at its next start.
//!
//! What the switch changed is kept in <home>\player\classic_excavator_keys.toml, and the whole file is copied to
//! <home>\player\bindings.before_classic_keys.toml each time it is turned on.

use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::{value, DocumentMut, Item, Table};

pub type Res<T> = Result<T, String>;

/// The keyboard cells of build 27184849's data/bindings.toml that 27290801 changed: (row, key, key_alt).
/// key_alt None: the old row had none and 27290801 has none, so it is not touched.
/// excavator.stick (S / W) and excavator.slew (D / A) did not change and are not written.
pub const CLASSIC: &[(&str, &str, Option<&str>)] = &[
    ("travel", "Left Shift + W / Left Shift + S", Some("Right Shift + W / Right Shift + S")),
    ("travel_steer", "Left Shift + D / Left Shift + A", Some("Right Shift + D / Right Shift + A")),
    ("lift", "Down / Up", None),
    ("curl", "Left / Right", Some("LMB / RMB")),
    ("thumb", "Left Shift + Up / Left Shift + Down", Some("Right Shift + Up / Right Shift + Down")),
    ("rotator_tilt", "Left Shift + Up / Left Shift + Down", Some("Right Shift + Up / Right Shift + Down")),
    ("rotator_turn", "Left Shift + Right / Left Shift + Left", Some("Right Shift + Right / Right Shift + Left")),
    ("gripper", "Left Alt + Up / Left Alt + Down", Some("Right Alt + Up / Right Alt + Down")),
];

/// The version 27290801 writes; the migration above runs below 5.
const VERSION_WRITTEN: i64 = 9;
const VERSION_MIGRATED_BELOW: i64 = 5;
const STATE: &str = "classic_excavator_keys.toml";
const BACKUP: &str = "bindings.before_classic_keys.toml";

fn player(home: &Path) -> PathBuf {
    home.join("player")
}

/// Every cell the switch writes, as "row.cell" and its classic value.
fn cells() -> Vec<(String, &'static str)> {
    let mut v = Vec::new();
    for (row, key, alt) in CLASSIC {
        v.push((format!("{row}.key"), *key));
        if let Some(a) = alt {
            v.push((format!("{row}.key_alt"), *a));
        }
    }
    v
}

fn read_doc(f: &Path) -> Res<Option<DocumentMut>> {
    match fs::read_to_string(f) {
        Ok(t) => t.parse::<DocumentMut>().map(Some).map_err(|e| format!("{} does not read: {e}", f.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", f.display())),
    }
}

fn get_cell(doc: &DocumentMut, row: &str, cell: &str) -> Option<String> {
    doc.get("excavator")?.get(row)?.get(cell)?.as_str().map(str::to_string)
}

fn excavator_row<'a>(doc: &'a mut DocumentMut, row: &str) -> &'a mut Table {
    if !doc.contains_key("excavator") {
        let mut t = Table::new();
        t.set_implicit(true);
        doc.insert("excavator", Item::Table(t));
    }
    let ex = doc["excavator"].as_table_mut().expect("excavator is a table");
    if !ex.contains_key(row) {
        ex.insert(row, Item::Table(Table::new()));
    }
    ex[row].as_table_mut().expect("excavator row is a table")
}

/// True when every classic cell is in the player's file.
pub fn is_on(home: &Path) -> bool {
    let Ok(Some(doc)) = read_doc(&player(home).join("bindings.toml")) else { return false };
    cells().iter().all(|(rc, v)| {
        let (row, cell) = rc.split_once('.').unwrap();
        get_cell(&doc, row, cell).as_deref() == Some(*v)
    })
}

/// Writes the classic cells into <home>\player\bindings.toml. Returns a line for the player.
pub fn turn_on(home: &Path) -> Res<String> {
    let dir = player(home);
    let f = dir.join("bindings.toml");
    let existing = read_doc(&f)?;
    let created = existing.is_none();
    let mut doc = match existing {
        Some(d) => {
            let v = d.get("version").and_then(|v| v.as_integer());
            if v.map_or(true, |v| v < VERSION_MIGRATED_BELOW) {
                return Err("Your controls file is from before the December 10 update. Start the game once (it updates the file), close it, then turn this on.".into());
            }
            d
        }
        None => {
            let mut d = DocumentMut::new();
            d["version"] = value(VERSION_WRITTEN);
            d
        }
    };
    // what the cells held before, kept so OFF can put it back (only on the first ON: a second ON keeps the first record)
    let state_f = dir.join(STATE);
    let mut state = match read_doc(&state_f)? {
        Some(s) if s.get("before").is_some() => s,
        _ => {
            let mut s = DocumentMut::new();
            s["created_file"] = value(created);
            let mut before = Table::new();
            for (rc, _) in cells() {
                let (row, cell) = rc.split_once('.').unwrap();
                if let Some(old) = get_cell(&doc, row, cell) {
                    before.insert(&rc, value(old));
                }
            }
            s.insert("before", Item::Table(before));
            s
        }
    };
    for (rc, v) in cells() {
        let (row, cell) = rc.split_once('.').unwrap();
        excavator_row(&mut doc, row)[cell] = value(v);
    }
    fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    if !created {
        fs::copy(&f, dir.join(BACKUP)).map_err(|e| format!("cannot back up {}: {e}", f.display()))?;
    }
    state.decor_mut().set_prefix("# The launcher's Classic excavator keys switch: what it changed in bindings.toml, so it can put it back.\n");
    fs::write(&state_f, state.to_string()).map_err(|e| format!("cannot write {}: {e}", state_f.display()))?;
    fs::write(&f, doc.to_string()).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    Ok("Classic excavator keys are on. They work from the next start of the game.".into())
}

/// Puts back what the classic cells held before (or removes them, so the game's defaults apply).
pub fn turn_off(home: &Path) -> Res<String> {
    let dir = player(home);
    let f = dir.join("bindings.toml");
    let state_f = dir.join(STATE);
    let state = read_doc(&state_f)?.unwrap_or_default();
    let Some(mut doc) = read_doc(&f)? else {
        let _ = fs::remove_file(&state_f);
        return Ok("Classic excavator keys are off.".into());
    };
    let before = state.get("before").and_then(|b| b.as_table());
    for (rc, v) in cells() {
        let (row, cell) = rc.split_once('.').unwrap();
        let old = before.and_then(|b| b.get(&rc)).and_then(|x| x.as_str()).map(str::to_string);
        // a cell the player changed in the game since is theirs now: leave it
        if get_cell(&doc, row, cell).as_deref() != Some(v) {
            continue;
        }
        match old {
            Some(o) => excavator_row(&mut doc, row)[cell] = value(o),
            None => {
                let t = excavator_row(&mut doc, row);
                t.remove(cell);
                if t.is_empty() {
                    doc["excavator"].as_table_mut().unwrap().remove(row);
                }
            }
        }
    }
    if doc.get("excavator").and_then(|e| e.as_table()).is_some_and(|t| t.is_empty()) {
        doc.remove("excavator");
    }
    let created = state.get("created_file").and_then(|v| v.as_bool()).unwrap_or(false);
    if created && doc.iter().all(|(k, _)| k == "version") {
        fs::remove_file(&f).map_err(|e| format!("cannot remove {}: {e}", f.display()))?;
    } else {
        fs::write(&f, doc.to_string()).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    }
    let _ = fs::remove_file(&state_f);
    Ok("Classic excavator keys are off: the game's new keys from the next start.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dtl_classic_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("player")).unwrap();
        d
    }
    fn read(h: &Path) -> String {
        fs::read_to_string(h.join("player").join("bindings.toml")).unwrap()
    }

    // a file as the game and our pad layout write it: version 6, comments, pad cells, other machines
    const PLAYER: &str = "# my pad layout\nversion = 6\n\n[machines.drive]\npad = '-LS y'\npad_alt = ''\n\n[excavator.lift]\npad = 'RS y'\n\n[excavator.curl]\nkey = 'J / L'\nkey_alt = 'Mouse4 / Mouse5'\n\n[dozer.lift]\nkey = 'Q / Z'\n";

    #[test]
    fn on_writes_only_the_excavator_keyboard_cells_and_off_restores_the_file() {
        let h = home("roundtrip");
        fs::write(h.join("player/bindings.toml"), PLAYER).unwrap();
        assert!(!is_on(&h));
        turn_on(&h).unwrap();
        assert!(is_on(&h));
        let on: DocumentMut = read(&h).parse().unwrap();
        for (row, key, alt) in CLASSIC {
            assert_eq!(get_cell(&on, row, "key").as_deref(), Some(*key), "{row}");
            if let Some(a) = alt {
                assert_eq!(get_cell(&on, row, "key_alt").as_deref(), Some(*a), "{row}");
            }
        }
        // the rest is untouched: comment, version, pad cells, other machines, the unchanged excavator rows
        let t = read(&h);
        assert!(t.starts_with("# my pad layout\nversion = 6\n"));
        assert_eq!(get_cell(&on, "lift", "pad").as_deref(), Some("RS y"));
        assert_eq!(on["dozer"]["lift"]["key"].as_str(), Some("Q / Z"));
        assert_eq!(on["machines"]["drive"]["pad"].as_str(), Some("-LS y"));
        assert!(get_cell(&on, "stick", "key").is_none() && get_cell(&on, "slew", "key").is_none());
        assert_eq!(fs::read_to_string(h.join("player").join(BACKUP)).unwrap(), PLAYER);
        turn_off(&h).unwrap();
        assert!(!is_on(&h));
        let off: toml::Table = read(&h).parse().unwrap();
        let orig: toml::Table = PLAYER.parse().unwrap();
        assert_eq!(off, orig);
        assert!(read(&h).starts_with("# my pad layout\n"));
        assert!(!h.join("player").join(STATE).exists());
    }

    #[test]
    fn no_file_makes_a_version_9_file_and_off_removes_it() {
        let h = home("nofile");
        turn_on(&h).unwrap();
        let on: DocumentMut = read(&h).parse().unwrap();
        assert_eq!(on["version"].as_integer(), Some(9));
        assert!(is_on(&h));
        assert!(on.iter().all(|(k, _)| k == "version" || k == "excavator"));
        turn_off(&h).unwrap();
        assert!(!h.join("player/bindings.toml").exists());
    }

    #[test]
    fn old_files_are_left_for_the_game_to_migrate() {
        let h = home("old");
        let old = "version = 4\n[machines.drive]\npad = '-LS y'\n";
        fs::write(h.join("player/bindings.toml"), old).unwrap();
        assert!(turn_on(&h).is_err());
        assert_eq!(read(&h), old);
        fs::write(h.join("player/bindings.toml"), "[machines.drive]\npad = '-LS y'\n").unwrap();
        assert!(turn_on(&h).is_err());
    }

    #[test]
    fn twice_on_keeps_the_first_record_and_a_cell_changed_in_game_stays() {
        let h = home("twice");
        fs::write(h.join("player/bindings.toml"), PLAYER).unwrap();
        turn_on(&h).unwrap();
        turn_on(&h).unwrap();
        // the player rebinds travel in the game while classic is on
        let t = read(&h).replace("key = \"Left Shift + W / Left Shift + S\"", "key = \"T / G\"");
        fs::write(h.join("player/bindings.toml"), t).unwrap();
        turn_off(&h).unwrap();
        let off: DocumentMut = read(&h).parse().unwrap();
        assert_eq!(get_cell(&off, "travel", "key").as_deref(), Some("T / G"));
        assert_eq!(get_cell(&off, "curl", "key").as_deref(), Some("J / L"));
        assert_eq!(get_cell(&off, "curl", "key_alt").as_deref(), Some("Mouse4 / Mouse5"));
        assert!(get_cell(&off, "gripper", "key").is_none());
    }

    /// The table matches the two builds' data/bindings.toml where they are on disk (skipped elsewhere).
    #[test]
    fn classic_matches_build_27184849() {
        let old = std::env::var("DT_BINDINGS_27184849").ok().and_then(|p| fs::read_to_string(p).ok());
        let Some(old) = old else { return };
        let old: toml::Table = old.parse().unwrap();
        for (row, key, alt) in CLASSIC {
            let r = &old["excavator"][*row];
            assert_eq!(r["key"].as_str(), Some(*key), "{row}");
            assert_eq!(r.get("key_alt").and_then(|v| v.as_str()), *alt, "{row}");
        }
    }
}
