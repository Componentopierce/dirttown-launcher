//! An independent baseline generated from the public base + Tools archives.
//! Never derive trust from the writable .installed records or Workshop data.
use crate::{
    core::*,
    workshop::{self, Inventory},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::OnceLock,
};
type Index = BTreeMap<&'static str, (u64, &'static str)>;
fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        include_str!("official_1548.tsv")
            .lines()
            .map(|s| {
                // Override just this binary in builds paired with the protected beta kit.
                #[cfg(feature = "spawner-studio")]
                let s = if s.ends_with("\tdt_tools/dt_breaker_27366926.dll") {
                    crate::machine_setups::TOOLS
                } else {
                    crate::updater::studio::timber_row(s).unwrap_or(s)
                };
                let mut parts = s.split('\t');
                let hash = parts.next().unwrap();
                let size = parts.next().unwrap().parse().unwrap();
                (parts.next().unwrap(), (size, hash))
            })
            .collect()
    })
}
pub fn reserved() -> BTreeSet<&'static str> {
    index()
        .keys()
        .filter_map(|p| p.split_once('/').map(|pair| pair.0))
        .collect()
}
/// What an official file is on the current build: some were renewed since the packs were made (updater/studio/renewed.rs).
fn renewed(path: &str) -> Option<(u64, &'static str)> {
    #[cfg(feature = "spawner-studio")]
    return crate::updater::studio::renewed::now(path).or_else(|| crate::updater::studio::bigger::card(path));
    #[cfg(not(feature = "spawner-studio"))]
    None
}
pub fn native_source_ok(id: &str, files: &BTreeMap<String, String>) -> bool {
    let prefix = format!("{id}/game_mod/");
    // as the packs brought it, or with its newer model (older builds keep the first)
    let expected = |newer: bool| -> BTreeMap<String, String> {
        index()
            .iter()
            .filter_map(|(k, (_, sha))| {
                let sha = renewed(k).filter(|_| newer).map_or(*sha, |r| r.1);
                k.strip_prefix(&prefix)
                    .map(|rel| (rel.to_string(), sha.to_string()))
            })
            .collect()
    };
    expected(false).is_empty() || &expected(false) == files || &expected(true) == files
}
pub fn managed(game: &Path) -> bool {
    let m = game.join("mods");
    m.join("dt_tools").exists()
        || m.join(".installed/dt_tools.toml").exists()
        || m.join(".installed/ship_classes.toml").exists()
}
#[derive(Default, Clone, Debug)]
pub struct Health {
    pub applicable: bool,
    pub loader: bool,
    pub plugin: bool,
    pub checked: usize,
    pub total: usize,
    pub changed: Vec<String>,
    pub custom: Vec<String>,
}
fn matches_file(path: &Path, len: u64, digest: &str, check: bool) -> bool {
    workshop::regular(path, false).unwrap_or(false)
        && fs::metadata(path).is_ok_and(|m| m.len() == len)
        && (!check || sha_file(path).is_ok_and(|s| s == digest))
}

pub fn audit(game: &Path, full: bool, pr: &Progress) -> Health {
    if !managed(game) || !which_game(game).is_some_and(|g|matches!(g.build,27345207|27366926|27535554)) {
        return Health::default();
    }
    let current=which_game(game).is_some_and(|g|g.build==27535554);
    let plugin_path=if current {"dt_tools/dt_breaker_27535554.dll"}else if which_game(game).is_some_and(|g|g.build==27366926){"dt_tools/dt_breaker_27366926.dll"}else{"dt_tools/dt_breaker_27345207.dll"};
    let mut out = Health {
        applicable: true,
        ..Default::default()
    };
    out.loader = matches_file(
        &game.join(DLL),
        SIDELOADER.len() as u64,
        &sha_bytes(SIDELOADER),
        true,
    );
    // Older builds may still carry the verified loader from the last stable release.
    if !current && plugin_path!="dt_tools/dt_breaker_27366926.dll" && !out.loader {
        out.loader=sha_file(&game.join(DLL)).is_ok_and(|h|h=="510359e9d954c5bab084f62acf2570da1ddff52889185f23ae2d05808e41d4c1");
    }
    if !out.loader {
        out.changed.push(DLL.into());
    }
    let dirs = game.join("mods");
    let ids = reserved();
    out.total = ids.len();
    let installed: BTreeSet<_> = list_mods(game)
        .into_iter()
        .filter(|m| m.on)
        .map(|m| m.id)
        .collect();
    let home = data_home(game);
    // Hash large assets concurrently without trusting timestamps or a persistent cache.
    // Keep result ordering stable so repair advice is reproducible.
    let mut jobs = Vec::with_capacity(index().len());
    #[cfg(feature="spawner-studio")]
    let extras=crate::updater::studio::steam_020::PAYLOAD;
    #[cfg(not(feature="spawner-studio"))]
    let extras:[(&str,u64,&str);0]=[];
    let upgraded_card = !current && extras.iter().any(|(path,len,hash)| *path=="dt_tools/mod.toml" && matches_file(&dirs.join(path),*len,hash,true));
    let overlay=extras.into_iter().filter(|(p,_,_)|current || (upgraded_card && *p=="dt_tools/mod.toml")).map(|(path,len,hash)|(path,(len,hash)));
    for (path,(len,hash)) in index().iter().map(|(&k,&v)|(k,v)).filter(|(p,_)|!(current || upgraded_card) || *p!="dt_tools/mod.toml").chain(overlay) {
        #[cfg(feature = "spawner-studio")]
        let (len,hash)=if plugin_path=="dt_tools/dt_breaker_27345207.dll" && (path=="dt_tools/dt_breaker_27366926.dll" || crate::updater::studio::timber_asset(path)) {
            let row=include_str!("official_1548.tsv").lines().find(|s|s.ends_with(path)).unwrap();
            let mut cols=row.split('\t');
            let old=cols.next().unwrap();
            (cols.next().unwrap().parse().unwrap(),old)
        } else {(len,hash)};
        let (len, hash) = renewed(path).filter(|_| current).unwrap_or((len, hash));
        let (id, rel) = path.split_once('/').unwrap();
        let critical = rel == "mod.toml" || rel.ends_with(".dll") || rel.starts_with("game_mod/");
        let custom = !critical
            && id == "dt_tools"
            && !rel.contains('/')
            && (rel.ends_with(".toml") || (rel.starts_with("dt_") && rel.ends_with(".txt")));
        jobs.push((
            id,
            path.to_owned(),
            dirs.join(path),
            len,
            hash,
            full || critical,
            custom,
        ));
        if let Some(sub) = rel
            .strip_prefix("game_mod/")
            .filter(|_| installed.contains(id))
        {
            if let Some(h) = &home {
                let (len, hash) = crate::cat_native::definition(id, current.then_some(27535554))
                    .filter(|d| d.file == sub && d.original == hash)
                    .map_or((len, hash), |d| (d.size, d.current));
                jobs.push((
                    id,
                    format!("Local copy of {id}/{sub}"),
                    h.join("mods").join(id).join(sub),
                    len,
                    hash,
                    true,
                    false,
                ));
            }
        }
    }
    #[cfg(feature = "spawner-studio")]
    if current && crate::updater::studio::supported(game) {
        for p in &crate::updater::studio::visual::PARTS {
            jobs.push(("visual_update", p.file.to_owned(), game.join(p.file), p.size, p.sha, full, false));
        }
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let results = std::thread::scope(|scope| {
        let mut threads = Vec::new();
        for _ in 0..workers {
            threads.push(scope.spawn(|| {
                let mut results = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((id, _, p, len, hash, verify, _)) = jobs.get(i) else {
                        break;
                    };
                    if full {
                        pr.say(&format!("checking {id}"));
                    }
                    results.push((i, matches_file(p, *len, hash, *verify)));
                }
                results
            }));
        }
        let mut flags = vec![false; jobs.len()];
        for t in threads {
            for (i, ok) in t.join().unwrap_or_default() {
                flags[i] = ok;
            }
        }
        flags
    });
    let mut damaged = BTreeSet::new();
    for ((id, path, p, _, _, _, custom), ok) in jobs.into_iter().zip(results) {
        if !ok {
            if custom && workshop::regular(&p, false).unwrap_or(false) {
                out.custom.push(path);
                continue;
            }
            damaged.insert(id);
            if out.changed.len() < 16 {
                out.changed.push(path);
            }
        } else if path == plugin_path {
            out.plugin = true;
        }
    }
    out.plugin &= !damaged.contains("dt_tools") && installed.contains("dt_tools");
    out.checked = ids.difference(&damaged).count();
    out
}

pub fn inspect(inv: &mut Inventory) {
    let reserved = reserved();
    let catalog: BTreeSet<_> = include_str!("official_items_1537.txt").lines().collect();
    let locals: BTreeSet<_> = inv
        .mods
        .iter()
        .filter(|m| m.workshop_id.is_none())
        .map(|m| m.id.clone())
        .collect();
    let mut overlap = BTreeMap::<String, BTreeSet<String>>::new();
    for m in &inv.mods {
        if m.enabled != Some(false) && !(m.workshop_id.is_some() && locals.contains(&m.id)) {
            for item in &m.items {
                overlap
                    .entry(item.to_ascii_lowercase())
                    .or_default()
                    .insert(m.id.clone());
            }
        }
    }
    for m in inv.mods.iter_mut().filter(|m| m.workshop_id.is_some()) {
        if reserved.contains(m.id.to_ascii_lowercase().as_str()) {
            m.issues
                .push(format!("{} is reserved by the public mod pack.", m.id));
        }
        if locals.contains(&m.id) {
            // The game's mod_off setting affects a shared ID, including the local copy.
            m.shadowed = true;
            continue;
        }
        for item in &m.items {
            let k = item.to_ascii_lowercase();
            if catalog.contains(k.as_str()) || reserved.contains(k.as_str()) {
                m.issues
                    .push(format!("Item {item} overlaps the official catalog."));
            }
            if let Some(ids) = overlap.get(&k).filter(|ids| ids.len() > 1) {
                let other = ids.iter().find(|s| **s != m.id).unwrap();
                m.issues
                    .push(format!("Item {item} also appears in {other}."));
            }
        }
    }
    // A disabled or broken prerequisite can invalidate the whole chain.
    let mut bad: BTreeSet<String> = inv
        .mods
        .iter()
        .filter(|m| {
            !m.shadowed
                && (m.issues.iter().any(|s| {
                    blocking(s) && !(m.workshop_id.is_none() && s.starts_with("Duplicate ID."))
                }) || m.enabled == Some(false))
        })
        .map(|m| m.id.clone())
        .collect();
    loop {
        let before = bad.len();
        for m in &mut inv.mods {
            if m.shadowed || bad.contains(&m.id) {
                continue;
            }
            if let Some(id) = m.requires.iter().find(|id| bad.contains(*id)) {
                m.issues.push(format!(
                    "Dependency {id} has a conflict. Check it before playing."
                ));
                bad.insert(m.id.clone());
            }
        }
        if before == bad.len() {
            break;
        }
    }
}
fn blocking(issue: &str) -> bool {
    !issue.starts_with("Steam has the files.") && !issue.starts_with("Steam's copy differs")
}
pub fn conflicts(inv: &Inventory) -> Vec<String> {
    inv.mods
        .iter()
        .filter(|m| m.workshop_id.is_some() && !m.shadowed && m.enabled != Some(false))
        .filter_map(|m| {
            m.issues
                .iter()
                .find(|s| blocking(s))
                .map(|issue| format!("{} â€” {issue}", m.id))
        })
        .collect()
}

pub fn check(game: &Path, pr: &Progress, launch: bool) -> Res<Health> {
    let state = audit(game, true, pr);
    if !state.applicable && !which_game(game).is_some_and(|g|matches!(g.build,27345207|27366926|27535554)) {
        return Ok(state);
    }
    if !state.changed.is_empty() {
        return Err(crate::said::with_details("A part of the mod tools is missing or changed. Open More, Fix a problem, and press Fix my mods.", &format!(
            "{}",
            state
                .changed
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    #[cfg(feature = "spawner-studio")]
    if crate::updater::studio::supported(game) {
        crate::machine_setups::check_kit(game)?;
        if launch {
            crate::equipment_020::check_map(game)?;
        }
        if launch {
            crate::machine_setups::refresh(game)?;
        } else {
            crate::machine_setups::validate(game, &list_mods(game), false)?;
        }
    }
    let inv = workshop::scan(game);
    if let Some(issue) = conflicts(&inv).first() {
        return Err(format!(
            "Workshop conflict. {issue} Open Workshop to isolate the mod or enable safe mode."
        ));
    }
    if inv.unreadable {
        return Err(
            "Cannot verify Workshop switches. Review the settings warning in Workshop.".into(),
        );
    }
    if crate::switches::missed(&inv) {
        return Err(
            "Workshop switches changed. Open Workshop and reapply safe mode or restore switches."
                .into(),
        );
    }
    if !inv.missing.is_empty() {
        return Err(format!("Save check. Missing or disabled since last launch: {}. Restore required mods, or review intentional removals in Workshop.",inv.missing.join(", ")));
    }
    if launch {
        crate::switches::record(game, &inv)?;
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_baseline_is_complete() {
        assert_eq!(reserved().len(), 94);
        assert_eq!(index().len(), 1046);
        assert!(index()
            .values()
            .all(|(_, hash)| hash.len() == 64 && hash.bytes().all(|x| x.is_ascii_hexdigit())));
        assert_eq!(
            include_str!("official_items_1537.txt")
                .lines()
                .collect::<BTreeSet<_>>()
                .len(),
            94
        );
        assert!(index().contains_key("dt_tools/dt_breaker_27345207.dll"));
        assert!(!native_source_ok("cat_ap655f", &BTreeMap::new()));
    }
    #[test]
    fn same_length_change_requires_digest() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("demo");
        fs::write(&file, b"abc").unwrap();
        let hash = sha_bytes(b"abc");
        assert!(matches_file(&file, 3, &hash, true));
        fs::write(&file, b"abd").unwrap();
        assert!(!matches_file(&file, 3, &hash, true));
    }
}
