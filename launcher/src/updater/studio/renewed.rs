//! Newer files of mods a player has already (1.5.86): the machine settings, the models of the three machines the game
//! loads itself (the new look cannot reach those), and the repaired maps. A file is replaced only while it is still one
//! that a release put there; a file the player changed stays, and a mod they removed does not come back. Noted in a
//! receipt; after Fix my mods has put the older files back, it runs again.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
const PACK: &str = "Machines-and-maps-1.5.86.zip";
const TAG: &str = "v1.5.86";
const SIZE: u64 = 11710174;
const DIGEST: &str = "e605168a7b7d9a4fd90e3b16020416785e1ef842c5bf87de5314fed07f3aaf17";
const FILES: &str = include_str!("renewed.tsv");
const RECEIPT: &str = "mods/.installed/renewed.txt";

struct Row {
    hash: &'static str,
    size: u64,
    /// the released file it takes the place of: size and hash; none: a new file in a mod that is there
    old: Option<(u64, &'static str)>,
    rel: &'static str,
}
fn rows() -> impl Iterator<Item = Row> {
    FILES.lines().map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        Row { hash: c[0], size: c[1].parse().unwrap(), old: (c[2] != "-").then(|| (c[2].parse().unwrap(), c[3])), rel: c[4] }
    })
}
fn id_of(rel: &str) -> &str {
    rel.split('/').nth(1).unwrap_or("")
}
/// The size and hash a renewed official file has now, for the check of the official files ("<mod>/<path>").
pub(crate) fn now(path: &str) -> Option<(u64, &'static str)> {
    rows().find(|r| r.rel.strip_prefix("mods/") == Some(path)).map(|r| (r.size, r.hash))
}
pub(super) fn pending(game: &Path) -> bool {
    !fs::read_to_string(game.join(RECEIPT)).is_ok_and(|t| t.trim() == DIGEST)
        || rows().any(|r| r.old.is_some_and(|(n, _)| n != r.size && fs::metadata(game.join(r.rel)).is_ok_and(|m| m.len() == n)))
}
/// The files to put in, and how many of the player's own stay.
fn plan(game: &Path, root: &Path) -> Res<(Vec<Row>, usize)> {
    let (mut want, mut kept) = (Vec::new(), 0);
    for r in rows() {
        // a step of this same update may just have brought the older file (a first install)
        let at = |rel: &str| -> Res<PathBuf> { let s = root.join(rel); if s.is_file() { Ok(s) } else { checked(game, rel) } };
        let file = at(r.rel)?;
        if file.is_file() {
            let have = sha_file(&file)?;
            if have == r.hash {
                continue;
            }
            if r.old.is_some_and(|(_, h)| h == have) { want.push(r) } else { kept += 1 }
        } else if r.old.is_none() && at(&format!("mods/{}/mod.toml", id_of(r.rel)))?.is_file() {
            want.push(r)
        }
    }
    Ok((want, kept))
}
/// The mod's own file list (mods/.installed/<id>.toml) with newer files in it (path in the game, size, hash). None: it
/// has no such list.
pub(super) fn listed(game: &Path, id: &str, files: &[(&str, u64, &str)]) -> Res<Option<String>> {
    let p = checked(game, &format!("mods/.installed/{id}.toml"))?;
    if !p.is_file() {
        return Ok(None);
    }
    let mut doc = fs::read_to_string(p).map_err(err)?.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let Some(list) = doc.get_mut("file").and_then(|x| x.as_array_of_tables_mut()) else { return Ok(None) };
    for (rel, size, hash) in files {
        let own = rel.splitn(3, '/').nth(2).unwrap();
        let mut found = false;
        for e in list.iter_mut().filter(|e| e.get("path").and_then(|v| v.as_str()) == Some(own)) {
            e["size"] = toml_edit::value(*size as i64);
            e["sha256"] = toml_edit::value(*hash);
            found = true;
        }
        if !found {
            let mut e = toml_edit::Table::new();
            e["path"] = toml_edit::value(own);
            e["size"] = toml_edit::value(*size as i64);
            e["sha256"] = toml_edit::value(*hash);
            list.push(e);
        }
    }
    Ok(Some(doc.to_string()))
}
pub(super) fn stage(game: &Path, root: &Path, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    if !pending(game) {
        return Ok(String::new());
    }
    let (want, kept) = plan(game, root)?;
    let mods: BTreeSet<&str> = want.iter().map(|r| id_of(r.rel)).collect();
    if !want.is_empty() {
        super::super::transfer::check_space(root, want.iter().map(|r| r.size).sum())?;
        let path = cached(game, pr, cancel, PACK, TAG, SIZE, DIGEST)?;
        let mut z = zip::ZipArchive::new(fs::File::open(path).map_err(err)?).map_err(err)?;
        let mut by_mod: BTreeMap<&str, Vec<(&str, u64, &str)>> = BTreeMap::new();
        for r in &want {
            super::super::repair::cancelled(cancel)?;
            let mut entry = z.by_name(r.rel).map_err(err)?;
            let dst = root.join(r.rel);
            fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
            let len = std::io::copy(&mut entry, &mut fs::File::create(&dst).map_err(err)?).map_err(err)?;
            if len != r.size || sha_file(&dst)? != r.hash {
                return Err(format!("{} did not arrive whole. Try again.", r.rel));
            }
            if !paths.iter().any(|p| p == r.rel) {
                paths.push(r.rel.into());
            }
            by_mod.entry(id_of(r.rel)).or_default().push((r.rel, r.size, r.hash));
        }
        for (id, files) in by_mod {
            if let Some(text) = listed(game, id, &files)? {
                let rel = format!("mods/.installed/{id}.toml");
                let dst = root.join(&rel);
                fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
                fs::write(dst, text).map_err(err)?;
                if !paths.contains(&rel) {
                    paths.push(rel);
                }
            }
        }
    }
    let dst = root.join(RECEIPT);
    fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
    fs::write(&dst, DIGEST).map_err(err)?;
    paths.push(RECEIPT.into());
    let own = if kept > 0 { " Files you changed yourself were kept." } else { "" };
    Ok(match mods.len() {
        0 => own.trim().into(),
        n => format!("{n} mods renewed.{own}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    #[test]
    fn the_list_is_complete_and_stays_inside_the_mods() {
        let mut seen = BTreeSet::new();
        for r in rows() {
            assert!(r.hash.len() == 64 && r.size > 0 && r.rel.starts_with("mods/") && !r.rel.contains("..") && !r.rel.contains('\\') && seen.insert(r.rel), "{}", r.rel);
            assert!(r.old.is_none_or(|(n, h)| n > 0 && h.len() == 64 && h != r.hash), "{}", r.rel);
        }
        let has = |id: &str| rows().any(|r| id_of(r.rel) == id);
        for id in ["machine_buffs", "rocket_truck", "cat_ap655f", "cat6090_fs", "las_medulas", "emberfall_valley", "sign_fixes", "amber_creek"] {
            assert!(has(id), "{id}");
        }
        // settings a player keeps are never in it
        assert!(!has("dt_tools"));
        assert!(PACK.contains(TAG.trim_start_matches('v')) && DIGEST.len() == 64 && SIZE > 0);
    }
    #[test]
    fn a_players_own_file_and_a_removed_mod_stay() {
        let (game, stage) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (g, s) = (game.path(), stage.path());
        // nothing is there: nothing to renew
        let (want, kept) = plan(g, s).unwrap();
        assert!(want.is_empty() && kept == 0);
        // the mod is there with a file of the player's: that one is kept, the files it never had are added
        let changed = rows().find(|r| id_of(r.rel) == "machine_buffs" && r.old.is_some() && !r.rel.ends_with("mod.toml")).unwrap().rel;
        put(g, "mods/machine_buffs/mod.toml", b"id = 'machine_buffs'");
        put(g, changed, b"their own");
        let (want, kept) = plan(g, s).unwrap();
        assert!(kept == 2 && !want.is_empty() && want.iter().all(|r| r.old.is_none() && id_of(r.rel) == "machine_buffs"));
    }
    #[test]
    fn it_runs_again_when_older_files_are_back() {
        let t = tempfile::tempdir().unwrap();
        assert!(pending(t.path()));
        put(t.path(), RECEIPT, DIGEST.as_bytes());
        assert!(!pending(t.path()));
        let r = rows().find(|r| r.old.is_some_and(|(n, _)| n != r.size && n < 1 << 20)).unwrap();
        put(t.path(), r.rel, &vec![0; r.old.unwrap().0 as usize]);
        assert!(pending(t.path()));
        put(t.path(), r.rel, &vec![0; r.size as usize]);
        assert!(!pending(t.path()));
    }
    #[test]
    fn the_mods_own_list_follows() {
        let t = tempfile::tempdir().unwrap();
        let r = rows().find(|r| id_of(r.rel) == "las_medulas").unwrap();
        let own = r.rel.splitn(3, '/').nth(2).unwrap();
        let row = [(r.rel, r.size, r.hash)];
        assert!(listed(t.path(), "las_medulas", &row).unwrap().is_none());
        put(t.path(), "mods/.installed/las_medulas.toml", format!("[[file]]\npath = '{own}'\nsize = 1\nsha256 = 'x'\n[[file]]\npath = 'other'\nsize = 2\nsha256 = 'y'\n").as_bytes());
        let d: toml::Table = listed(t.path(), "las_medulas", &row).unwrap().unwrap().parse().unwrap();
        assert!(d["file"][0]["sha256"].as_str() == Some(r.hash) && d["file"][0]["size"].as_integer() == Some(r.size as i64) && d["file"][1]["sha256"].as_str() == Some("y"));
    }
}
