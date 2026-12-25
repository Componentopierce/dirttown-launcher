//! What the game shows for a model (1.5.86): what all mods together made of it, the visual update in their place, and the
//! new look over that (dtcrypt visual.rs and look.rs). The 3D view reads through here, so a machine looks in the launcher
//! as it does in the game. Only models the new look has are found here; every other one is the mod's own file.
use crate::locked;
use dtcrypt::{look, visual, Container};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

const BUILD: u32 = 27535554;
enum Before {
    File(PathBuf),
    Entry(Arc<Container>, usize),
}
struct Table {
    file: PathBuf,
    when: (u64, SystemTime, SystemTime),
    look: Container,
    /// game path -> entry of the look file, and the file before (none: no mod has one)
    rows: HashMap<String, (usize, Option<Before>)>,
}

/// The game path of a file in a mod's folder, loose, locked or in this build's own folder.
fn game_path(mods: &Path, path: &Path) -> Option<String> {
    let mut v: Vec<String> = path.strip_prefix(mods).ok()?.components().skip(1).map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    if v.first().is_some_and(|x| x == locked::FILE_NAME) {
        v.remove(0);
    }
    if v.len() > 2 && v[0] == "builds" {
        v.drain(..2);
    }
    Some(v.join("/"))
}

/// Which copy of each wanted path wins, as the loader chooses: later mods first; in a mod this build's folder before the
/// common files, locked files before loose ones, and its part of the visual update over all.
fn winners(mods: &Path, order: &[String], want: &HashSet<&str>) -> HashMap<String, Before> {
    let newer: Vec<(Arc<Container>, visual::Map)> = visual::files(mods).iter().filter_map(|f| visual::open_file(f)?.ok()).filter(|(_, m)| m.build == BUILD).map(|(c, m)| (Arc::new(c), m)).collect();
    let own = format!("builds/{BUILD}/");
    let mut out = HashMap::new();
    for id in order {
        let dir = mods.join(id);
        let card: toml::Table = std::fs::read_to_string(dir.join("mod.toml")).ok().and_then(|t| t.parse().ok()).unwrap_or_default();
        let list = |key: &str| card.get(key).and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let native = card.get("format").is_some_and(|f| f.as_integer() == Some(2)) || card.get("item").is_some_and(|i| i.is_array());
        if native || card.get("files_root").and_then(|v| v.as_str()).is_some_and(|r| !r.is_empty())
            || list("excluded_builds").iter().any(|b| b.as_integer() == Some(BUILD as i64))
            || list("only_with").iter().any(|w| !order.iter().any(|o| Some(o.as_str()) == w.as_str()))
        {
            continue;
        }
        let pack = locked::container_file(&dir).and_then(|f| locked::open(&f).ok());
        for common in [true, false] {
            for rel in want {
                let name = if common { rel.to_string() } else { format!("{own}{rel}") };
                if let Some(i) = pack.as_ref().and_then(|k| k.find(&name)) {
                    out.insert(rel.to_string(), Before::Entry(pack.clone().unwrap(), i));
                } else if dir.join(&name).is_file() {
                    out.insert(rel.to_string(), Before::File(dir.join(&name)));
                }
            }
        }
        for (c, m) in &newer {
            for r in m.for_mod(mods, id).0 {
                if want.contains(r.rel.as_str()) {
                    out.insert(r.rel.clone(), Before::Entry(c.clone(), r.entry));
                }
            }
        }
    }
    out
}
fn table(mods: &Path) -> Option<Table> {
    let file = look::file(mods);
    let md = std::fs::metadata(&file).ok()?;
    let lo = mods.join("loadorder.toml");
    let when = (md.len(), md.modified().ok()?, std::fs::metadata(&lo).ok()?.modified().ok()?);
    let t: toml::Table = std::fs::read_to_string(lo).ok()?.parse().ok()?;
    let order: Vec<String> = t.get("order")?.as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let (c, m) = look::open(mods)?.ok()?;
    if m.build != BUILD || !order.iter().any(|i| i == look::OWNER) {
        return Some(Table { file, when, look: c, rows: HashMap::new() });
    }
    // the models only: the other files are of no use here
    let want: HashSet<&str> = m.paths().filter(|p| p.ends_with(".mesh")).collect();
    let mut before = winners(mods, &order, &want);
    let size = |b: &Before| match b { Before::File(p) => std::fs::metadata(p).ok().map(|m| m.len()), Before::Entry(c, i) => Some(c.entries[*i].size) };
    let rows = m.models(|rel| size(before.get(rel)?)).into_iter().map(|r| (r.0.to_string(), r.1)).collect::<Vec<_>>();
    let rows = rows.into_iter().map(|(rel, entry)| { let b = before.remove(&rel); (rel, (entry, b)) }).collect();
    Some(Table { file, when, look: c, rows })
}

/// The model the game shows for a game path, when the new look has one for it.
pub fn by_path(game: &Path, rel: &str) -> Option<Vec<u8>> {
    static KEPT: Mutex<Option<Table>> = Mutex::new(None);
    let mods = game.join("mods");
    let file = look::file(&mods);
    let md = std::fs::metadata(&file).ok()?;
    let when = (md.len(), md.modified().ok()?, std::fs::metadata(mods.join("loadorder.toml")).ok()?.modified().ok()?);
    let mut kept = KEPT.lock().ok()?;
    if !kept.as_ref().is_some_and(|t| t.file == file && t.when == when) {
        *kept = table(&mods);
    }
    let t = kept.as_ref()?;
    let (entry, before) = t.rows.get(rel)?;
    let before = match before {
        None => Vec::new(),
        Some(Before::File(p)) => std::fs::read(p).ok()?,
        Some(Before::Entry(c, i)) => c.read(*i).ok()?,
    };
    look::apply(&before, &t.look.read(*entry).ok()?).ok()
}
/// The same for a mesh file in a mod's folder, else the file itself.
pub fn mesh(game: &Path, path: &Path) -> std::io::Result<Vec<u8>> {
    let mods = game.join("mods");
    match game_path(&mods, path).filter(|r| r.ends_with(".mesh")).and_then(|r| by_path(game, &r)) {
        Some(b) => Ok(b),
        None => locked::read(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_game_path_of_a_mods_file() {
        let m = Path::new("g/mods");
        for p in ["g/mods/d8t/machines/d8t.mesh", "g/mods/d8t/mod.dtenc/machines/d8t.mesh", "g/mods/d8t/builds/27535554/machines/d8t.mesh", "g/mods/d8t/mod.dtenc/builds/27535554/machines/d8t.mesh"] {
            assert_eq!(game_path(m, Path::new(p)).unwrap(), "machines/d8t.mesh");
        }
        assert!(game_path(m, Path::new("g/other/x.mesh")).is_none());
    }
    #[test]
    fn a_model_is_shown_with_the_new_look_only_while_it_is_on() {
        if !dtcrypt::have_key() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let mods = t.path().join("mods");
        for (id, text) in [("a", "first"), ("b", "later")] {
            std::fs::create_dir_all(mods.join(id).join("machines")).unwrap();
            std::fs::write(mods.join(id).join("machines/x.mesh"), text).unwrap();
        }
        std::fs::create_dir_all(mods.join(look::OWNER)).unwrap();
        std::fs::create_dir_all(look::file(&mods).parent().unwrap()).unwrap();
        // one new file of three bytes, whatever was there (was: 0 bytes, so nothing is compared)
        let mut e = b"DTLOOK01".to_vec();
        for n in [0u64, 0, 3, 0] { e.extend(n.to_le_bytes()); }
        e.extend(1u32.to_le_bytes()); e.push(1); e.extend(1u32.to_le_bytes()); e.extend(0u64.to_le_bytes()); e.extend(3u64.to_le_bytes()); e.extend(b"new");
        let data = [format!("build\t{BUILD}\nversion\t1\nmachines/x.mesh\tmachines/x.mesh\t5\t01\nmachines/y.mesh\tmachines/y.mesh\t9\t01\n").into_bytes(), e];
        let mut f = std::fs::OpenOptions::new().create(true).write(true).read(true).truncate(true).open(look::file(&mods)).unwrap();
        dtcrypt::write_container(&mut f, &dtcrypt::random_salt(), &["map.tsv".into(), "01".into()], |i| Ok(data[i].clone()), |_| {}).unwrap();
        drop(f);
        let order = |s: &str, at: u64| {
            std::fs::write(mods.join("loadorder.toml"), s).unwrap();
            let f = std::fs::OpenOptions::new().write(true).open(mods.join("loadorder.toml")).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + at)).unwrap();
        };
        let at = mods.join("a/machines/x.mesh");
        order("order = ['a', 'b', 'machine_buffs_looks']", 1);
        assert_eq!(mesh(t.path(), &at).unwrap(), b"new");
        assert!(by_path(t.path(), "machines/y.mesh").is_none(), "no mod has this one");
        // switched off: the mod's own file
        order("order = ['a', 'b']\noff = ['machine_buffs_looks']", 2);
        assert_eq!(mesh(t.path(), &at).unwrap(), b"first");
        // a player's own model of another size stays
        std::fs::write(mods.join("b/machines/x.mesh"), "their own").unwrap();
        order("order = ['a', 'b', 'machine_buffs_looks']", 3);
        assert_eq!(mesh(t.path(), &at).unwrap(), b"first");
    }
}
