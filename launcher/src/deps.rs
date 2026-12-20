//! Mods that need another mod's files (2026-12-07, 1.3.7). A player: "invisible machine issue". Since 1.3.5 single mods
//! can be switched off, and a machine config naming a mesh that only another mod carries then has nothing to draw.
//! Found in the 1.3.7 set: easy_mode (the game's medium loader and Bandvagn on demo meshes) and hotrod_tractor (tractor,
//! front loader, plow) need demo_machine_meshes; driver_clips (its hauler configs) needs cat_637k, kenworth_t800,
//! peterbilt379, liebherr_ta230 and flower_quarries for their meshes.
//!
//! The rule, as the game reads files: a machine config's names (`file = "x.mesh"`, a rig, a tool's mesh, a sound) are
//! looked for beside it, in its own folder, as the game resolves `machines/<name>` through the mods (the last that
//! carries it) and data.pack. A name this mod does not carry and data.pack does not have needs one of the other mods
//! that carry it. A map's machine rows (`kind`) need their config the same way.

use crate::core::{game_file_names, ModEntry};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One need of a mod: any one of `providers` (mod ids) carries the files.
#[derive(Clone, Debug)]
pub struct Need {
    pub providers: Vec<String>,
    pub files: Vec<String>,
}

fn names(v: &toml::Value, out: &mut Vec<String>) {
    match v {
        toml::Value::String(s) => {
            let l = s.to_ascii_lowercase();
            let ok = [".mesh", ".toml", ".coarse", ".finish", ".wav", ".ogg", ".png", ".dds", ".skin"].iter().any(|e| l.ends_with(e));
            if ok && !s.starts_with("../") && !s.contains(':') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/')) {
                out.push(s.clone());
            }
        }
        toml::Value::Array(a) => a.iter().for_each(|x| names(x, out)),
        toml::Value::Table(t) => t.values().for_each(|x| names(x, out)),
        _ => {}
    }
}

/// Every mod's needs: mod id -> its needs (each a set of mods any one of which carries the files).
pub fn needs(game: &Path, mods: &[ModEntry]) -> BTreeMap<String, Vec<Need>> {
    let pack: BTreeSet<String> = game_file_names(game).unwrap_or_default().into_iter().map(|n| n.replace('\\', "/")).collect();
    let mut files: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut paths: BTreeMap<(String, String), std::path::PathBuf> = BTreeMap::new();
    for m in mods {
        let dir = game.join("mods").join(&m.id);
        let mut set = BTreeSet::new();
        for (rel, p) in crate::locked::walk_all(&dir) {
            set.insert(rel.clone());
            paths.insert((m.id.clone(), rel), p);
        }
        files.insert(m.id.clone(), set);
    }
    let mut out: BTreeMap<String, Vec<Need>> = BTreeMap::new();
    for m in mods {
        let Some(mine) = files.get(&m.id) else { continue };
        let mut groups: BTreeMap<Vec<String>, BTreeSet<String>> = BTreeMap::new();
        for rel in mine {
            if !rel.ends_with(".toml") || rel.contains(".walk.") {
                continue;
            }
            let dir = rel.rsplit_once('/').map(|x| x.0).unwrap_or("");
            let parts: Vec<&str> = rel.split('/').collect();
            let machine_cfg = dir == "machines" || (parts.len() == 4 && parts[0] == "sites" && parts[2] == "machines");
            let site_file = parts.len() == 3 && parts[0] == "sites" && parts[2] == format!("{}.toml", parts[1]);
            if !machine_cfg && !site_file {
                continue;
            }
            let Some(p) = paths.get(&(m.id.clone(), rel.clone())) else { continue };
            let Ok(text) = crate::locked::read_to_string(p) else { continue };
            let Ok(t) = text.parse::<toml::Table>() else { continue };
            let mut refs = Vec::new();
            names(&toml::Value::Table(t.clone()), &mut refs);
            if site_file {
                // a machine row's kind loads machines/<class>_<kind>.toml from the site folder
                for (cls, v) in &t {
                    let rows: Vec<&toml::Table> = match v {
                        toml::Value::Array(a) => a.iter().filter_map(|r| r.as_table()).collect(),
                        toml::Value::Table(r) => vec![r],
                        _ => continue,
                    };
                    for r in rows {
                        if let (Some(k), true, true) = (r.get("kind").and_then(|k| k.as_str()), r.contains_key("x"), r.contains_key("file") || r.contains_key("z")) {
                            refs.push(format!("machines/{cls}_{k}.toml"));
                        }
                    }
                }
            }
            for name in refs.into_iter().collect::<BTreeSet<_>>() {
                let base = name.rsplit('/').next().unwrap_or(&name).to_string();
                let mut cands = vec![if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") }];
                // A site's machine may be supplied by a global machines/ entry.
                if machine_cfg || (site_file && name.starts_with("machines/")) {
                    cands.push(format!("machines/{base}"));
                }
                if cands.iter().any(|c| mine.contains(c) || pack.contains(c)) {
                    continue;
                }
                let mut prov: Vec<String> = files.iter().filter(|(id, set)| *id != &m.id && cands.iter().any(|c| set.contains(c))).map(|(id, _)| id.clone()).collect();
                prov.sort();
                if !prov.is_empty() {
                    groups.entry(prov).or_default().insert(base);
                }
            }
        }
        if !groups.is_empty() {
            out.insert(m.id.clone(), groups.into_iter().map(|(providers, f)| Need { providers, files: f.into_iter().collect() }).collect());
        }
    }
    out
}

/// The provider to switch on for a need: the smallest mod that carries the files (the machine's own mod rather than a
/// big map that happens to carry a copy).
pub fn pick_provider(n: &Need, mods: &[ModEntry]) -> Option<String> {
    n.providers.iter().filter_map(|p| mods.iter().find(|m| &m.id == p)).min_by_key(|m| m.files).map(|m| m.id.clone())
}

/// For rows about to be saved: `from` (the mod just switched on) gets its needs switched on, and those theirs. Only
/// from that mod: a need left unmet on purpose (SWITCH OFF ANYWAY) stays as it is when another mod is ticked.
/// Returns the ids added.
pub fn turn_on_needs(rows: &mut [(String, bool)], deps: &BTreeMap<String, Vec<Need>>, mods: &[ModEntry], from: &str) -> Vec<String> {
    let mut added = Vec::new();
    let mut todo = vec![from.to_string()];
    while let Some(id) = todo.pop() {
        if !rows.iter().any(|r| r.0 == id && r.1) {
            continue;
        }
        for n in deps.get(&id).into_iter().flatten() {
            let on: BTreeSet<&str> = rows.iter().filter(|r| r.1).map(|r| r.0.as_str()).collect();
            if n.providers.iter().any(|p| on.contains(p.as_str())) {
                continue;
            }
            let Some(w) = pick_provider(n, mods) else { continue };
            if let Some(r) = rows.iter_mut().find(|r| r.0 == w && !r.1) {
                r.1 = true;
                added.push(w.clone());
                todo.push(w);
            }
        }
    }
    added
}

/// Enabled mods left without one of their needs when `off` goes off: (mod, the files it needs from it).
pub fn needing(off: &str, rows: &[(String, bool)], deps: &BTreeMap<String, Vec<Need>>) -> Vec<(String, Vec<String>)> {
    let on: BTreeSet<&str> = rows.iter().filter(|r| r.1 && r.0 != off).map(|r| r.0.as_str()).collect();
    let mut out = Vec::new();
    for id in &on {
        for n in deps.get(*id).into_iter().flatten() {
            if n.providers.iter().any(|p| p == off) && !n.providers.iter().any(|p| on.contains(p.as_str())) {
                out.push((id.to_string(), n.files.clone()));
            }
        }
    }
    out
}

/// Enabled mods whose needs are all off: (mod, providers, files), for the Problems page.
pub fn unmet(rows: &[(String, bool)], deps: &BTreeMap<String, Vec<Need>>) -> Vec<(String, Vec<String>, Vec<String>)> {
    let on: BTreeSet<&str> = rows.iter().filter(|r| r.1).map(|r| r.0.as_str()).collect();
    let mut out = Vec::new();
    for id in &on {
        for n in deps.get(*id).into_iter().flatten() {
            if !n.providers.iter().any(|p| on.contains(p.as_str())) {
                out.push((id.to_string(), n.providers.clone(), n.files.clone()));
            }
        }
    }
    out
}
