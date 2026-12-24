//! Privacy-limited extension of the existing shareable launcher stamp.
//! Exchange only mod identifiers, versions, public item IDs and content fingerprints.
use crate::{core::*, workshop::Inventory};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub const MARK: &str = " DT2 ";
pub const LIMIT: usize = 256 * 1024;
#[derive(Serialize, Deserialize, Default)]
struct Extra {
    launcher: String,
    versions: BTreeMap<String, String>,
    native: Vec<Entry>,
    incomplete: bool,
    missing_tools: bool,
    #[serde(default)]
    safe_mode: bool,
}
#[derive(Serialize, Deserialize, Default)]
struct Entry {
    id: String,
    v: String,
    item: Option<u64>,
    on: Option<bool>,
    hash: String,
    needs: Vec<String>,
    #[serde(default)]
    minimum: BTreeMap<String, u64>,
    problem: bool,
}

// Fail closed on links, inaccessible data, and unexpectedly large folders.
fn fingerprint(root: &Path) -> Option<String> {
    let mut todo = vec![root.to_owned()];
    let mut files = BTreeMap::new();
    let mut count = 0;
    let mut size = 0u64;
    while let Some(p) = todo.pop() {
        count += 1;
        let meta = p.symlink_metadata().ok()?;
        if count > 16384 || meta.file_type().is_symlink() {
            return None;
        }
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            return None;
        }
        if meta.is_dir() {
            for child in fs::read_dir(&p).ok()? {
                if count + todo.len() >= 16384 {
                    return None;
                }
                todo.push(child.ok()?.path());
            }
        } else if meta.is_file() {
            size = size.checked_add(meta.len())?;
            if size > 256 * 1024 * 1024 {
                return None;
            }
            let name = p.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
            if !is_run_output(&name) {
                files.insert(name, sha_file(&p).ok()?);
            }
        } else {
            return None;
        }
    }
    if !files.contains_key("mod.toml") {
        return None;
    }
    let mut hash = Sha256::new();
    for (name, digest) in files {
        hash.update(name);
        hash.update([0]);
        hash.update(digest);
    }
    Some(format!("{:x}", hash.finalize())[..16].to_owned())
}

pub fn make(
    game: &Path,
    state: &GameState,
    pr: &Progress,
    mods: &[ModEntry],
    inv: &Inventory,
) -> String {
    let base = mod_stamp(game, state, pr);
    if state.steam_build != Some(27345207) && state.stock_game().map(|x| x.build) != Some(27345207)
    {
        return base;
    }
    let mut extra = Extra {
        launcher: env!("CARGO_PKG_VERSION").to_string(),
        versions: mods
            .iter()
            .filter(|m| m.on)
            .map(|m| (m.id.clone(), m.card.version.clone()))
            .collect(),
        safe_mode: inv.safe,
        missing_tools: mods.iter().any(|m| m.id == "dt_tools" && m.on)
            && public_tools_missing(game, state),
        incomplete: !inv.warnings.is_empty() || !inv.pending.is_empty(),
        ..Default::default()
    };
    for m in &inv.mods {
        let hash = if m.enabled == Some(false) {
            String::new()
        } else {
            fingerprint(&m.path).unwrap_or_default()
        };
        extra.native.push(Entry {
            id: m.id.clone(),
            v: m.version.clone(),
            item: m.workshop_id,
            on: m.enabled,
            hash,
            needs: m.requires.clone(),
            minimum: m.minimum.clone(),
            problem: m.pending || !m.issues.is_empty(),
        });
    }
    format!("{base}{MARK}{}", serde_json::to_string(&extra).unwrap())
}

fn parse(s: &str) -> Res<Extra> {
    let e: Extra = serde_json::from_str(s).map_err(|_| {
        "Incomplete Workshop details. Copy the full stamp or share a saved stamp file."
    })?;
    let valid = |v: &str| v.len() <= 192 && !v.chars().any(char::is_control);
    if e.native.len() > 2048
        || !valid(&e.launcher)
        || e.versions.iter().any(|(k, v)| !valid(k) || !valid(v))
        || e.native.iter().any(|m| {
            m.id.is_empty()
                || !valid(&m.id)
                || !valid(&m.v)
                || m.needs.iter().any(|n| !valid(n))
                || (!m.hash.is_empty()
                    && (m.hash.len() != 16 || !m.hash.bytes().all(|b| b.is_ascii_hexdigit())))
        })
    {
        return Err("Invalid mod details. Ask for a new stamp.".into());
    }
    Ok(e)
}

fn active<'a>(
    extra: &'a Extra,
    who: &str,
    lines: &mut Vec<String>,
) -> BTreeMap<&'a str, &'a Entry> {
    let mut on = BTreeMap::new();
    let mut ids = BTreeSet::new();
    if extra.missing_tools {
        lines.push(format!("{who} • Missing Tools for build 27345207. Close Dirt Town and use Fix my install in More, Fix a problem."));
    }
    if extra.incomplete {
        lines.push(format!(
            "{who} • Steam downloads or scan warnings need review in Workshop."
        ));
    }
    for m in &extra.native {
        let id = m.id.as_str();
        if !ids.insert(id) {
            lines.push(format!(
                "{who} • Duplicate {id}. Keep one copy of this mod."
            ));
        }
        if m.on == Some(false) {
            continue;
        }
        if m.on.is_none() {
            lines.push(format!(
                "{who} • Confirm whether {id} is enabled on the game's Mods page."
            ));
        }
        if m.hash.is_empty() {
            lines.push(format!("{who} • Could not verify files for {id}."));
        }
        if m.problem {
            lines.push(format!(
                "{who} • Check {id} in Workshop for installation warnings."
            ));
        }
        on.insert(id, m);
    }
    for (id, m) in &on {
        for n in &m.needs {
            if let Some(dep) = on.get(n.as_str()) {
                if let Some(min) = m.minimum.get(n) {
                    if !dep.v.parse::<u64>().is_ok_and(|v| v >= *min) {
                        lines.push(format!(
                            "{who} • {id} needs {n} version {min} or newer. Found {}.",
                            dep.v
                        ));
                    }
                }
            } else {
                let action = if ids.contains(n.as_str()) {
                    "Enable"
                } else {
                    "Install"
                };
                lines.push(format!(
                    "{who} • {id} needs {n}. {action} {n} and reload mods."
                ));
            }
        }
    }
    on
}

pub fn compare(host: &str, guest: &str) -> Res<Vec<String>> {
    let h = parse(host)?;
    let g = parse(guest)?;
    let mut lines = Vec::new();
    if h.safe_mode != g.safe_mode {
        lines.push(
            "Workshop safe mode differs. Check which native mods each player enabled.".into(),
        );
    }
    if h.launcher != g.launcher {
        lines.push(format!(
            "Launcher versions differ. Host {}. Yours {}. Update both launchers.",
            h.launcher, g.launcher
        ));
    }
    for (id, v) in &h.versions {
        if let Some(other) = g.versions.get(id).filter(|o| *o != v) {
            lines.push(format!(
                "Launcher mod {id} differs. Host {v}. Yours {other}."
            ));
        }
    }
    let hm = active(&h, "Host", &mut lines);
    let gm = active(&g, "You", &mut lines);
    let disabled: BTreeSet<_> = g
        .native
        .iter()
        .filter(|m| m.on == Some(false))
        .map(|m| m.id.as_str())
        .collect();
    for (id, m) in &hm {
        match gm.get(id){
            None=>{
                let action=if disabled.contains(id){"Enable it on the game's Mods page.".into()}
                else if let Some(i)=m.item{format!("Check Workshop item {i}.")}
                else{"Ask the host for the native mod or accept the game's session download if offered.".into()};
                lines.push(format!("Missing host mod {id} ({}). {action}",m.v));
            },
            Some(o) if m.v!=o.v=>lines.push(format!("Native mod {id} differs. Host {}. Yours {}. Update the older copy.",m.v,o.v)),
            Some(o) if m.hash!=o.hash=>lines.push(format!("File fingerprints differ for {id} at version {}. Check for local edits or an unfinished update.",m.v)),
            _=>{}
        }
    }
    for id in gm.keys() {
        if !hm.contains_key(id) {
            lines.push(format!(
                "Only you have {id} enabled. Check the host's setup before joining."
            ));
        }
    }
    // The guest may not have the requiring mod installed yet.
    let mut seen = BTreeSet::new();
    for (id, m) in &hm {
        if gm.contains_key(id) {
            continue;
        }
        for n in &m.needs {
            if let Some(dep) = gm.get(n.as_str()) {
                if let Some(min) = m.minimum.get(n) {
                    if !dep.v.parse::<u64>().is_ok_and(|v| v >= *min) {
                        lines.push(format!("Host mod {id} needs {n} version {min} or newer."));
                    }
                }
            } else if seen.insert((id, n)) {
                lines.push(format!(
                    "Host mod {id} needs {n}. You also need to {} {n}.",
                    if disabled.contains(n.as_str()) {
                        "enable"
                    } else {
                        "install"
                    }
                ));
            }
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report_compare::compare_stamps;
    fn entry(id: &str, v: &str) -> Entry {
        Entry {
            id: id.into(),
            v: v.into(),
            on: Some(true),
            hash: "0102030405060708".into(),
            ..Default::default()
        }
    }
    fn line(mods: Vec<Entry>) -> String {
        let x = Extra {
            native: mods,
            launcher: "1.5.38".into(),
            ..Default::default()
        };
        format!(
            "DT-STAMP abcdef123456 build 27345207 mods tools=1234ffff{MARK}{}",
            serde_json::to_string(&x).unwrap()
        )
    }
    #[test]
    fn host_dependency_missing_disabled_or_outdated() {
        let mut loader = entry("carrier", "3");
        loader.needs.push("bucket".into());
        loader.minimum.insert("bucket".into(), 2);
        loader.item = Some(34567);
        let h = line(vec![loader, entry("bucket", "2")]);
        let cmp = |x| compare_stamps(&h, &line(x)).unwrap();
        let none = cmp(vec![]);
        assert!(
            none.contains("Workshop item 34567") && none.contains("carrier needs bucket"),
            "{none}"
        );
        let mut off = entry("bucket", "2");
        off.on = Some(false);
        assert!(cmp(vec![off]).contains("enable bucket"));
        assert!(cmp(vec![entry("bucket", "1")]).contains("version 2 or newer"));
        assert!(compare_stamps(&h, &h).unwrap().starts_with("Same stamp"));
    }
    #[test]
    fn identical_legacy_prefix_does_not_mask_changes() {
        let h = line(vec![entry("bucket", "2")]);
        let check = |s: &str| assert!(!compare_stamps(&h, s).unwrap().starts_with("Same stamp"));
        check(&h.replace("0102030405060708", "ffeeddcc88888888"));
        check(&h.replace("1234ffff", "1234aaaa"));
        check(&h.replace("27345207", "?"));
        check(h.split_once(MARK).unwrap().0);
        check(&h.replace("\"missing_tools\":false", "\"missing_tools\":true"));
        check(&line(vec![entry("bucket", "2"), entry("bucket", "2")]));
        assert!(compare_stamps(&h, &h[..h.len() - 1]).is_err());
        assert!(compare_stamps(
            &h,
            &h.replace("tools=1234ffff", "tools=1234ffff,tools=00000000")
        )
        .is_err());
    }
    #[test]
    fn native_fingerprint_uses_relative_paths_and_contents() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("123");
        let b = dir.path().join("other");
        for root in [&a, &b] {
            fs::create_dir(root).unwrap();
            fs::write(root.join("mod.toml"), "format=2").unwrap();
            fs::write(root.join("asset.mesh"), "aa").unwrap();
        }
        fs::write(b.join("play.log"), "private").unwrap();
        assert_eq!(fingerprint(&a), fingerprint(&b));
        fs::write(b.join("asset.mesh"), "bb").unwrap();
        assert_ne!(fingerprint(&a), fingerprint(&b));
    }
}
