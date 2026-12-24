//! The new machines (1.5.84): mech, monster truck, off-road wagon, rocket truck, the laser's files and the machine
//! buffs, in one download. Put in once, noted in a receipt: what a player switches off, removes or changes afterwards
//! stays the way they left it. A folder that is there already is never written over.
use super::*;
use std::collections::BTreeSet;
const PACK: &str = "New-machines-1.5.84.zip";
const TAG: &str = "v1.5.84";
const SIZE: u64 = 245751828;
const DIGEST: &str = "e87fe397f5c5e42fc59b1a82e9978c1c3242fb41d8bf2ebc4ff835f150779297";
const FILES: &str = include_str!("vehicles.tsv");
const RECEIPT: &str = "mods/.installed/new_machines.txt";
/// The load order they are added in: the buffs change other mods' machines, so they come last.
const ORDER_IDS: [&str; 6] = ["scrap_mech", "monster_truck", "land_cruiser", "rocket_truck", "machine_buffs", "machine_buffs_looks"];

fn rows() -> impl Iterator<Item = (&'static str, u64, &'static str)> {
    FILES.lines().map(|l| {
        let mut c = l.split('\t');
        (c.next().unwrap(), c.next().unwrap().parse().unwrap(), c.next().unwrap())
    })
}
fn id_of(rel: &str) -> &str {
    rel.split('/').nth(1).unwrap_or("")
}
pub(super) fn pending(game: &Path) -> bool {
    !fs::read_to_string(game.join(RECEIPT)).is_ok_and(|t| t.trim() == DIGEST)
}
/// The new load order and the mods to add: not one that is on, switched off, or there already.
fn plan(game: &Path, text: &str) -> Res<(String, BTreeSet<&'static str>)> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let has = |doc: &toml_edit::DocumentMut, key: &str, id: &str| {
        doc.get(key).and_then(|v| v.as_array()).is_some_and(|l| l.iter().any(|v| v.as_str() == Some(id)))
    };
    doc.get("order").and_then(|v| v.as_array()).ok_or("Invalid load order")?;
    let mut add = BTreeSet::new();
    if !has(&doc, "order", "dt_tools") || has(&doc, "off", "dt_tools") {
        return Ok((text.into(), add));
    }
    for id in ORDER_IDS {
        if has(&doc, "order", id) || has(&doc, "off", id) || checked(game, &format!("mods/{id}/mod.toml"))?.parent().unwrap().exists() {
            continue;
        }
        add.insert(id);
        doc["order"].as_array_mut().unwrap().push(id);
    }
    Ok((doc.to_string(), add))
}
pub(super) fn stage(game: &Path, root: &Path, order: &mut String, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    if !pending(game) {
        return Ok(String::new());
    }
    let (next, add) = plan(game, order)?;
    let mut want = Vec::new();
    for (hash, n, rel) in rows() {
        let id = id_of(rel);
        // the laser's and the machines' settings lie in the tools' own folder: only what is missing there
        if id == "dt_tools" && !checked(game, rel)?.exists() || add.contains(id) {
            want.push((hash, n, rel));
        }
    }
    if !want.is_empty() {
        super::super::transfer::check_space(root, want.iter().map(|w| w.1).sum())?;
        let path = cached(game, pr, cancel, PACK, TAG, SIZE, DIGEST)?;
        let mut z = zip::ZipArchive::new(fs::File::open(path).map_err(err)?).map_err(err)?;
        for (hash, n, rel) in want {
            super::super::repair::cancelled(cancel)?;
            let mut entry = z.by_name(rel).map_err(err)?;
            let dst = root.join(rel);
            fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
            let len = std::io::copy(&mut entry, &mut fs::File::create_new(&dst).map_err(err)?).map_err(err)?;
            if len != n || sha_file(&dst)? != hash {
                return Err(format!("{rel} did not arrive whole. Try again."));
            }
            paths.push(rel.into());
        }
    }
    let dst = root.join(RECEIPT);
    fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
    fs::write(&dst, DIGEST).map_err(err)?;
    paths.push(RECEIPT.into());
    *order = next;
    Ok(match add.len() {
        0 => "Your own new machines were kept.".into(),
        n => format!("{n} new machine mods added."),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fresh_install_gets_all_and_the_buffs_come_last() {
        let t = tempfile::tempdir().unwrap();
        let (s, a) = plan(t.path(), "order=['dt_tools','d8t']\noff=[]").unwrap();
        assert_eq!(a.len(), ORDER_IDS.len());
        let at = |id: &str| s.find(&format!("\"{id}\"")).unwrap();
        assert!(ORDER_IDS.windows(2).all(|w| at(w[0]) < at(w[1])) && s.find("'d8t'").unwrap() < at("scrap_mech"));
        assert!(plan(t.path(), &s).unwrap().1.is_empty());
        assert!(plan(t.path(), "order=[]").unwrap().1.is_empty());
        assert!(plan(t.path(), "order=['dt_tools']\noff=['dt_tools']").unwrap().1.is_empty());
    }
    #[test]
    fn what_a_player_has_or_switched_off_stays() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir_all(t.path().join("mods/vtol_jet")).unwrap();
        let (s, a) = plan(t.path(), "order=['dt_tools','scrap_mech']\noff=['machine_buffs']").unwrap();
        assert!(!a.contains("vtol_jet") && !a.contains("scrap_mech") && !a.contains("machine_buffs") && a.len() == 4);
        assert!(!s.contains("\"vtol_jet\"") && !s.contains("\"machine_buffs\""));
    }
    #[test]
    fn the_list_is_complete_and_stays_inside_the_mods() {
        let ids: BTreeSet<_> = rows().map(|r| id_of(r.2)).collect();
        assert!(ORDER_IDS.iter().all(|i| ids.contains(i) && rows().any(|r| r.2 == format!("mods/{i}/mod.toml"))));
        assert_eq!(ids.len(), ORDER_IDS.len() + 1);
        for (h, n, rel) in rows() {
            assert!(h.len() == 64 && n > 0 && rel.starts_with("mods/") && !rel.contains("..") && !rel.contains('\\'), "{rel}");
        }
        assert!(rows().any(|r| r.2 == "mods/rocket_truck/game_mod/rocket_truck.toml"));
        assert!(PACK.starts_with("New-machines-") && TAG.starts_with('v') && DIGEST.len() == 64);
    }
    #[test]
    fn the_receipt_ends_it() {
        let t = tempfile::tempdir().unwrap();
        assert!(pending(t.path()));
        fs::create_dir_all(t.path().join("mods/.installed")).unwrap();
        fs::write(t.path().join(RECEIPT), DIGEST).unwrap();
        assert!(!pending(t.path()));
    }
}
