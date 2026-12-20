//! Reversible use of Dirt Town's per-ID switches. Never move Steam files.
use crate::{
    core::*,
    workshop::{self, Inventory},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, io::Write, path::Path};
use toml_edit::{value, ArrayOfTables, DocumentMut, Item, Table};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Safe,
    Isolate(String),
    Restore,
    Accept,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
struct State {
    safe: bool,
    added: BTreeSet<String>,
    last: BTreeSet<String>,
}
const NAME: &str = "dt_workshop_state.json";
const SETTINGS: &str = "settings.machine.toml";
fn read(path: &Path) -> Res<String> {
    if !workshop::regular(path, false).unwrap_or(false)
        || !fs::metadata(path).is_ok_and(|m| m.len() <= 1024 * 1024)
    {
        return Err(format!("Cannot safely read {}.", path.display()));
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}
fn state(home: &Path) -> Res<State> {
    let p = home.join(NAME);
    if !p.try_exists().map_err(|e| e.to_string())? {
        return Ok(State::default());
    }
    serde_json::from_str(&read(&p)?).map_err(|_| {
        "Cannot read Workshop recovery settings. Keep the backup and check the file.".to_owned()
    })
}
fn atomic(home: &Path, name: &str, body: &str) -> Res<()> {
    let mut f = tempfile::NamedTempFile::new_in(home).map_err(|e| e.to_string())?;
    f.write_all(body.as_bytes())
        .and_then(|_| f.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    f.persist(home.join(name)).map_err(|e| e.to_string())?;
    Ok(())
}
fn store(home: &Path, s: &State) -> Res<()> {
    atomic(
        home,
        NAME,
        &serde_json::to_string_pretty(s).map_err(|e| e.to_string())?,
    )
}
fn active(inv: &Inventory) -> BTreeSet<String> {
    inv.mods
        .iter()
        .filter(|m| !m.shadowed && m.enabled == Some(true))
        .map(|m| m.id.clone())
        .collect()
}
pub fn annotate(home: &Path, inv: &mut Inventory) {
    match state(home) {
        Err(e) => {
            inv.warnings.push(e);
            inv.unreadable = true;
        }
        Ok(s) => {
            inv.paused = s.added;
            inv.safe = s.safe;
            if home
                .join("saves")
                .read_dir()
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| {
                    e.path()
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("save"))
                })
            {
                inv.missing = s.last.difference(&active(inv)).cloned().collect();
            }
        }
    }
}
fn eligible(inv: &Inventory) -> BTreeSet<String> {
    let local: BTreeSet<_> = inv
        .mods
        .iter()
        .filter(|m| m.workshop_id.is_none())
        .map(|m| m.id.to_lowercase())
        .collect();
    inv.mods
        .iter()
        .filter(|m| {
            m.workshop_id.is_some()
                && !m.shadowed
                && !local.contains(&m.id.to_lowercase())
                && m.enabled != Some(false)
        })
        .map(|m| m.id.clone())
        .collect()
}
pub fn missed(inv: &Inventory) -> bool {
    let ids = eligible(inv);
    (inv.safe && !ids.is_empty())
        || !inv.paused.is_disjoint(&ids)
        || inv
            .mods
            .iter()
            .any(|m| m.workshop_id.is_none() && inv.paused.contains(&m.id))
}
pub fn record(game: &Path, inv: &Inventory) -> Res<()> {
    let Some(home) = data_home(game) else {
        return Ok(());
    };
    let mut s = state(&home)?;
    let now = active(inv);
    if s.last != now {
        s.last = now;
        store(&home, &s)?;
    }
    Ok(())
}
fn change(home: &Path, inv: &Inventory, action: Action) -> Res<String> {
    if !plain_dir(home) {
        return Err("Check the data folder before changing Workshop switches.".into());
    }
    let mut s = state(home)?;
    if action == Action::Accept {
        s.last = active(inv);
        store(home, &s)?;
        return Ok("Current mod list accepted. Keep the backup for older saves.".into());
    }
    let path = home.join(SETTINGS);
    let raw = read(&path)?;
    let mut doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(|_| "Invalid settings. No switches changed.")?;
    let mut rows = match doc.get("mod_off") {
        None => ArrayOfTables::new(),
        Some(v) => v
            .as_array_of_tables()
            .ok_or("Unrecognized mod switch format. No changes made.")?
            .clone(),
    };
    let disabled = rows
        .iter()
        .map(|r| {
            r.get("id")
                .and_then(|x| x.as_str())
                .map(str::to_owned)
                .ok_or("Invalid mod switch.")
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let restoring = action == Action::Restore;
    let mut changed = 0;
    if restoring {
        for i in (0..rows.len()).rev() {
            let id = rows.get(i).unwrap()["id"].as_str().unwrap();
            if s.added.contains(id) {
                rows.remove(i);
                changed += 1;
            }
        }
        s.safe = false;
        s.added.clear();
    } else {
        let mut ids = eligible(inv);
        if let Action::Isolate(id) = action {
            if !ids.contains(&id) {
                return Err(
                    "This switch is shared with a local mod or unavailable. Rescan first.".into(),
                );
            }
            ids.retain(|x| *x == id);
        } else {
            s.safe = true;
        }
        for id in ids.difference(&disabled) {
            if id.len() > 256 || id.is_empty() || id.chars().any(char::is_control) {
                return Err("Invalid mod ID.".into());
            }
            let mut row = Table::new();
            row.insert("id", value(id.clone()));
            rows.push(row);
            s.added.insert(id.clone());
            changed += 1;
        }
        // The switch change is explicit and backed up. Avoid a second prompt for these same IDs.
        s.last.retain(|id| !s.added.contains(id));
    }
    if changed > 0 {
        doc.remove("mod_off");
        if !rows.is_empty() {
            doc.insert("mod_off", Item::ArrayOfTables(rows));
        }
        let out = doc.to_string();
        let _: toml::Table = out
            .parse()
            .map_err(|_| "Could not validate the settings change.")?;
        if read(&path)? != raw {
            return Err("Settings changed during the check. Rescan and retry.".into());
        }
        atomic(home, "dt_workshop_settings.before.toml", &raw)?;
        // On interruption the recovery list must outlive every switch we add.
        if !restoring {
            store(home, &s)?;
        }
        atomic(home, SETTINGS, &out)?;
    }
    store(home, &s)?;
    Ok(format!(
        "{} {changed} Workshop switches. Steam subscriptions unchanged.",
        if restoring { "Restored" } else { "Paused" }
    ))
}
pub fn apply(game: &Path, action: Action) -> Res<String> {
    need_closed(game)?;
    if !which_game(game).is_some_and(|g|matches!(g.build,27345207|27366926|27535554)) {
        return Err("Workshop switching requires build 27345207 or 27366926.".into());
    }
    let h =
        data_home(game).ok_or("Start Dirt Town once to create your settings, then close it.")?;
    let inv = workshop::scan(game);
    let backups = crate::spawns::backup_saves(game, "workshop")?;
    need_closed(game)?;
    if data_home(game).as_ref() != Some(&h) {
        return Err("The player profile changed. Rescan first.".into());
    }
    let result = change(&h, &inv, action)?;
    Ok(format!(
        "{result} Save backups created in {} profiles.",
        backups.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Inventory {
        let mut inv = Inventory::default();
        for (id, workshop_id, enabled) in [
            ("local", None, true),
            ("local", Some(1), true),
            ("old", Some(2), false),
            ("kit", Some(3), true),
        ] {
            inv.mods.push(workshop::Mod {
                id: id.into(),
                workshop_id,
                enabled: Some(enabled),
                ..Default::default()
            });
        }
        crate::guard::inspect(&mut inv);
        inv
    }
    #[test]
    fn safe_and_restore_keep_local_and_existing_settings() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        let p = h.join(SETTINGS);
        let before = "volume = 0.3\n[[mod_off]]\nid = 'old'\n";
        fs::write(&p, before).unwrap();
        let mut inv = fixture();
        assert!(change(h, &inv, Action::Isolate("local".into())).is_err());
        change(h, &inv, Action::Safe).unwrap();
        annotate(h, &mut inv);
        assert!(inv.safe && missed(&inv));
        assert_eq!(inv.paused, BTreeSet::from(["kit".into()]));
        inv.mods.last_mut().unwrap().enabled = Some(false);
        assert!(!missed(&inv));
        inv.mods.push(workshop::Mod {
            id: "another".into(),
            workshop_id: Some(7),
            ..Default::default()
        });
        assert!(missed(&inv));
        assert_eq!(
            read(&h.join("dt_workshop_settings.before.toml")).unwrap(),
            before
        );
        fs::write(&p, read(&p).unwrap().replace("0.3", "0.6")).unwrap();
        change(h, &inv, Action::Restore).unwrap();
        let text = read(&p).unwrap();
        assert!(text.contains("0.6") && text.contains("old") && !text.contains("kit"));
        assert!(!state(h).unwrap().safe);
    }
    #[test]
    fn malformed_settings_or_journal_are_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        fs::write(h.join(SETTINGS), "mod_off=[").unwrap();
        assert!(change(h, &fixture(), Action::Safe).is_err());
        assert_eq!(read(&h.join(SETTINGS)).unwrap(), "mod_off=[");
        fs::write(h.join(NAME), "{").unwrap();
        let mut inv = fixture();
        annotate(h, &mut inv);
        assert!(inv.unreadable && change(h, &inv, Action::Restore).is_err());
    }
    #[test]
    fn missing_mod_with_save_requires_review() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        let mut inv = fixture();
        change(h, &inv, Action::Accept).unwrap();
        inv.mods.pop();
        annotate(h, &mut inv);
        assert!(inv.missing.is_empty());
        fs::create_dir(h.join("saves")).unwrap();
        fs::write(h.join("saves/world.save"), "demo").unwrap();
        annotate(h, &mut inv);
        assert_eq!(inv.missing, ["kit"]);
        change(h, &inv, Action::Accept).unwrap();
        annotate(h, &mut inv);
        assert!(inv.missing.is_empty());
    }
}
