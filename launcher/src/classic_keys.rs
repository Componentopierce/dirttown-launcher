//! Classic excavator keys (2026-12-11, for 1.5.19). Steam build 27290801 (public, 2026-12-10, the "Out of Ore"
//! keyboard) moved the excavator to W A S D + Q E on the left hand, I J K L + U O on the right and the arrows for
//! driving. Players asked for the keys from before that update (build 27184849) back, with an on/off switch, shown in
//! the game's own SETTINGS > Controls as the excavator's DEFAULT keys.
//!
//! In the game F2 flips the same switch file and the live keys (the plug-in). How: on by default (the user, 2026-12-11: "Yes, on by default"; no file is on). This switch writes `on = true` / `on = false` into dt_classic_keys_user.toml in each data home
//! (%APPDATA%\Dirt Town\<account>). The plug-in (dt_breaker classic_keys.rs, build 27290801) reads it when the game
//! loads its key defaults and, when on, gives the game classic_bindings_27290801.toml (27290801's data/bindings.toml
//! with 27184849's excavator keyboard rows) as the defaults. So the Controls page shows the classic keys as defaults,
//! its reset gives them, and the player can still rebind. It works from the next start of the game.
//!
//! Online: the join check compares the data stamp over <game>/data only (data.pack and the mods' overlay; 27290801
//! sub_1408373b0). Both files sit in the data home, outside it, so friends may have the switch either way.
//!
//! A player's own excavator key cells in <home>\player\bindings.toml still win over any default. The game writes
//! there only cells that differ from its defaults, so most players have none; those who rebound excavator keys can
//! clear them here (the file is copied to bindings.before_classic_keys.toml first).

use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

pub type Res<T> = Result<T, String>;

pub const USER_FILE: &str = "dt_classic_keys_user.toml";
const BACKUP: &str = "bindings.before_classic_keys.toml";

fn bindings(home: &Path) -> PathBuf {
    home.join("player").join("bindings.toml")
}

/// On unless the switch file says `on = false` (2026-12-11, the user: "Yes, on by default"): no file is on, as in the
/// plug-in's switched_on.
pub fn is_on(home: &Path) -> bool {
    let off = fs::read_to_string(home.join(USER_FILE)).ok().and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("on").and_then(|v| v.as_bool())) == Some(false);
    !off
}

pub fn set(home: &Path, on: bool) -> Res<String> {
    let f = home.join(USER_FILE);
    let text = format!(
        "# Classic excavator keys (the launcher's Settings page): true makes the excavator keyboard from before the\n\
         # December 10 update the game's default keys (dt_breaker classic_keys.rs, build 27290801). From the next start.\n\
         # This player only: online play does not compare it.\non = {on}\n"
    );
    fs::write(&f, text).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    Ok(if on {
        "Classic excavator keys are on: they are the excavator's default keys from the next start of the game.".into()
    } else {
        "Classic excavator keys are off: the game's new keys from the next start.".into()
    })
}

/// The player's own excavator keyboard cells ("row.key" / "row.key_alt"), which win over the defaults.
pub fn own_excavator_keys(home: &Path) -> Vec<String> {
    let Some(doc) = fs::read_to_string(bindings(home)).ok().and_then(|t| t.parse::<DocumentMut>().ok()) else { return vec![] };
    let mut out = Vec::new();
    if let Some(ex) = doc.get("excavator").and_then(|e| e.as_table()) {
        for (row, t) in ex.iter() {
            for cell in ["key", "key_alt"] {
                if t.get(cell).is_some() {
                    out.push(format!("{row}.{cell}"));
                }
            }
        }
    }
    out
}

/// Removes the player's own excavator keyboard cells (not pad or stick, not other machines), after a backup.
pub fn clear_own_excavator_keys(home: &Path) -> Res<String> {
    let f = bindings(home);
    let text = fs::read_to_string(&f).map_err(|e| format!("cannot read {}: {e}", f.display()))?;
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("{} does not read: {e}", f.display()))?;
    let mut n = 0;
    if let Some(ex) = doc.get_mut("excavator").and_then(|e| e.as_table_mut()) {
        let rows: Vec<String> = ex.iter().map(|(k, _)| k.to_string()).collect();
        for row in rows {
            if let Some(t) = ex.get_mut(&row).and_then(|t| t.as_table_mut()) {
                for cell in ["key", "key_alt"] {
                    if t.remove(cell).is_some() {
                        n += 1;
                    }
                }
                if t.is_empty() {
                    ex.remove(&row);
                }
            }
        }
        if ex.is_empty() {
            doc.remove("excavator");
        }
    }
    if n == 0 {
        return Ok("You have no excavator keys of your own: nothing to clear.".into());
    }
    let b = home.join("player").join(BACKUP);
    fs::write(&b, &text).map_err(|e| format!("cannot back up {}: {e}", f.display()))?;
    fs::write(&f, doc.to_string()).map_err(|e| format!("cannot write {}: {e}", f.display()))?;
    Ok(format!("Cleared your own excavator keys ({n}); the old file is in {}.", b.display()))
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

    const PLAYER: &str = "# my pad layout\nversion = 9\n\n[machines.drive]\npad = '-LS y'\n\n[excavator.lift]\npad = 'RS y'\nkey = 'T / G'\n\n[excavator.curl]\nkey = 'J / L'\nkey_alt = 'Mouse4 / Mouse5'\n\n[dozer.lift]\nkey = 'Q / Z'\n";

    #[test]
    fn the_switch_writes_on_and_off() {
        let h = home("switch");
        assert!(is_on(&h)); // no file: on by default
        set(&h, false).unwrap();
        assert!(!is_on(&h));
        set(&h, true).unwrap();
        assert!(is_on(&h));
        set(&h, false).unwrap();
        assert!(!is_on(&h));
        // the switch never touches the player's bindings
        assert!(!bindings(&h).exists());
    }

    #[test]
    fn clearing_takes_only_the_excavator_keyboard_cells() {
        let h = home("clear");
        fs::write(bindings(&h), PLAYER).unwrap();
        assert_eq!(own_excavator_keys(&h), vec!["lift.key", "curl.key", "curl.key_alt"]);
        clear_own_excavator_keys(&h).unwrap();
        assert!(own_excavator_keys(&h).is_empty());
        let t = fs::read_to_string(bindings(&h)).unwrap();
        assert!(t.starts_with("# my pad layout\nversion = 9\n"));
        let d: toml::Table = t.parse().unwrap();
        assert_eq!(d["excavator"]["lift"]["pad"].as_str(), Some("RS y"));
        assert!(d["excavator"].get("curl").is_none());
        assert_eq!(d["dozer"]["lift"]["key"].as_str(), Some("Q / Z"));
        assert_eq!(d["machines"]["drive"]["pad"].as_str(), Some("-LS y"));
        assert_eq!(fs::read_to_string(h.join("player").join(BACKUP)).unwrap(), PLAYER);
        // a second clear finds nothing and keeps the first backup
        assert!(clear_own_excavator_keys(&h).unwrap().contains("nothing"));
        assert_eq!(fs::read_to_string(h.join("player").join(BACKUP)).unwrap(), PLAYER);
    }
}
