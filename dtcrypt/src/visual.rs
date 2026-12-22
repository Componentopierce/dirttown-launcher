//! The visual update (2026-12-22): one locked container, `mods/.visual/mod.dtenc`, that holds newer versions of files of
//! many mods. Each file belongs to a mod and is used in place of that mod's own copy, at that mod's place in the load
//! order, so a mod that is off takes its part of the update with it. The mods' own files are never touched: removing
//! the container is the way back. A mod whose files are not the ones the update was made for keeps its own files.
//!
//! A small `mods/.visual/patch/mod.dtenc` may lie on top (2026-12-22): the same format, with only what has changed since
//! the big one, so an update of a few machines is not another 600 MB. Its rows win over the big one's.
//!
//! `map.tsv` in the container: "build <n>" and "version <text>", then one row a file:
//!   mod  kind  own path  own size  own hash or "-"  game path  content entry
//! kind "p" is a picture, checked by itself; "c" is everything else, all or nothing for the mod (meshes and the files
//! that name them by hash belong together). Own size 0: a file the mod does not have.
use crate::{Container, FILE_NAME};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const FOLDER: &str = ".visual";

pub struct Row {
    picture: bool,
    own: String,
    size: u64,
    hash: String,
    pub rel: String,
    pub entry: usize,
}
pub struct Map {
    pub build: u32,
    pub version: String,
    rows: BTreeMap<String, Vec<Row>>,
}

pub fn file(mods: &Path) -> PathBuf {
    mods.join(FOLDER).join(FILE_NAME)
}
/// The containers in the order they are used: the big one, then the patch.
pub fn files(mods: &Path) -> [PathBuf; 2] {
    [file(mods), mods.join(FOLDER).join("patch").join(FILE_NAME)]
}
pub fn short_hash(b: &[u8]) -> String {
    Sha256::digest(b)[..8].iter().map(|x| format!("{x:02x}")).collect()
}

/// None: no visual update installed.
pub fn open(mods: &Path) -> Option<Result<(Container, Map), String>> {
    open_file(&file(mods))
}
pub fn open_file(p: &Path) -> Option<Result<(Container, Map), String>> {
    p.is_file().then(|| {
        let c = Container::open(p).map_err(|e| e.to_string())?;
        let m = Map::read(&c)?;
        Ok((c, m))
    })
}

impl Map {
    pub fn read(c: &Container) -> Result<Map, String> {
        let text = c.read_path("map.tsv").and_then(|b| String::from_utf8(b).ok()).ok_or("the visual update has no file list")?;
        let at: HashMap<&str, usize> = c.entries.iter().enumerate().map(|(i, e)| (e.path.as_str(), i)).collect();
        let mut m = Map { build: 0, version: String::new(), rows: BTreeMap::new() };
        for l in text.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["build", n] => m.build = n.parse().map_err(|_| "the visual update's build number is not readable")?,
                ["version", v] => m.version = v.into(),
                [id, kind, own, size, hash, rel, entry] => {
                    let bad = || format!("the visual update's row for {rel} is not readable");
                    if !crate::safe_rel(rel) || !crate::safe_rel(own) || !crate::safe_rel(id) || id.contains('/') {
                        return Err(bad());
                    }
                    m.rows.entry(id.into()).or_default().push(Row {
                        picture: kind == "p",
                        own: own.into(),
                        size: size.parse().map_err(|_| bad())?,
                        hash: hash.into(),
                        rel: rel.into(),
                        entry: *at.get(entry).ok_or_else(bad)?,
                    });
                }
                _ => return Err("the visual update's file list is not readable".into()),
            }
        }
        Ok(m)
    }
    pub fn mods(&self) -> impl Iterator<Item = &str> {
        self.rows.keys().map(|s| s.as_str())
    }
    /// The rows in use for one mod, and why the others are not: the first of the mod's own files that differs.
    pub fn for_mod(&self, mods: &Path, id: &str) -> (Vec<&Row>, Option<String>) {
        let Some(rows) = self.rows.get(id) else { return (Vec::new(), None) };
        let dir = mods.join(id);
        let locked = dir.join(FILE_NAME);
        let pack = locked.is_file().then(|| Container::open(&locked).ok()).flatten();
        let inside: HashMap<&str, u64> = pack.iter().flat_map(|c| c.entries.iter().map(|e| (e.path.as_str(), e.size))).collect();
        let same = |r: &Row| {
            let loose = dir.join(&r.own);
            let disk = std::fs::metadata(&loose).ok().filter(|m| m.is_file()).map(|m| m.len());
            // the loader lets a locked entry win over a loose file of the same name
            match inside.get(r.own.as_str()).copied().or(disk) {
                None => r.size == 0,
                Some(n) if n != r.size => false,
                Some(_) => r.hash == "-" || inside.contains_key(r.own.as_str()) || std::fs::read(&loose).is_ok_and(|b| short_hash(&b) == r.hash),
            }
        };
        let differs = rows.iter().filter(|r| !r.picture).find(|r| !same(r)).map(|r| r.own.clone());
        let use_ = rows.iter().filter(|r| if r.picture { same(r) } else { differs.is_none() }).collect();
        (use_, differs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_mod_with_other_files_keeps_them() {
        if !crate::have_key() {
            return;
        }
        let g = std::env::temp_dir().join(format!("dtvisual_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&g);
        for d in ["a/machines", "b/machines", ".visual"] {
            std::fs::create_dir_all(g.join(d)).unwrap();
        }
        std::fs::write(g.join("a/machines/x.mesh"), "old").unwrap();
        std::fs::write(g.join("a/machines/x.toml"), "k = 1").unwrap();
        std::fs::write(g.join("b/machines/x.mesh"), "custom").unwrap();
        std::fs::write(g.join("b/pic.jpg"), "jpg").unwrap();
        let map = format!("build\t27535554\nversion\t1\na\tc\tmachines/x.mesh\t3\t-\tmachines/x.mesh\t01\na\tc\tmachines/x.toml\t5\t{}\tmachines/x.toml\t02\na\tc\tmachines/x.base\t0\t-\tmachines/x.base\t02\nb\tc\tmachines/x.mesh\t3\t-\tmachines/x.mesh\t01\nb\tp\tpic.jpg\t3\t-\tpic.jpg\t02\n", short_hash(b"k = 1"));
        let data = [map.into_bytes(), b"new mesh".to_vec(), b"new".to_vec()];
        let mut f = std::fs::OpenOptions::new().create(true).write(true).read(true).truncate(true).open(file(&g)).unwrap();
        crate::write_container(&mut f, &crate::random_salt(), &["map.tsv".into(), "01".into(), "02".into()], |i| Ok(data[i].clone()), |_| {}).unwrap();
        drop(f);
        let (c, m) = open(&g).unwrap().unwrap();
        assert_eq!(m.build, 27535554);
        let (a, why) = m.for_mod(&g, "a");
        assert_eq!((a.len(), why), (3, None));
        assert_eq!(c.read(a[0].entry).unwrap(), b"new mesh");
        let (b, why) = m.for_mod(&g, "b");
        assert_eq!((b.len(), b[0].rel.as_str(), why.as_deref()), (1, "pic.jpg", Some("machines/x.mesh")));
        // an edited settings file of the same length: nothing of that mod is replaced
        std::fs::write(g.join("a/machines/x.toml"), "k = 2").unwrap();
        assert_eq!(m.for_mod(&g, "a").0.len(), 0);
        assert_eq!(m.for_mod(&g, "none").0.len(), 0);
        drop(c);
        std::fs::remove_dir_all(&g).unwrap();
    }
}
