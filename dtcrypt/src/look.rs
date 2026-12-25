//! The new look (1.5.86): one locked container, `mods/.visual/look/mod.dtenc`, that turns machine models into their
//! newer versions while the game reads them. It holds only what differs from the file the game would load otherwise, so
//! an update of a hundred models is not another gigabyte. Nothing on disk is changed.
//!
//! It belongs to the mod `machine_buffs_looks`: it goes over what all mods together made of a model, and not at all while the
//! mod is off. `map.tsv` in the container: "build <n>" and "version <text>", then one row a file:
//!   group  game path  size before or "-"  content entry
//! A group (a model and the files that name it by its hash) is used only when every file of it is there in the size it was
//! made for. "-": no matter what is there. The content before is checked again, by its hash, when the file is read.
//!
//! An entry: "DTLOOK01", u64 length before, 8 bytes SHA-256 before, u64 length after, 8 bytes SHA-256 after, u32 pieces;
//! a piece: u8 kind (0: difference to the bytes from `at`, 1: new bytes), u32 stride, u64 at, u64 length; then the pieces'
//! bytes. With a stride the bytes stand column by column (deflate likes that), the odd rest after them.
use crate::{Container, FILE_NAME};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const OWNER: &str = "machine_buffs_looks";
const MAGIC: &[u8; 8] = b"DTLOOK01";
const BLOCK: usize = 1024;

pub struct Row {
    pub rel: String,
    size: Option<u64>,
    pub entry: usize,
}
pub struct Map {
    pub build: u32,
    pub version: String,
    groups: BTreeMap<String, Vec<Row>>,
}

pub fn file(mods: &Path) -> PathBuf {
    mods.join(crate::visual::FOLDER).join("look").join(FILE_NAME)
}
/// None: not installed.
pub fn open(mods: &Path) -> Option<Result<(Container, Map), String>> {
    let p = file(mods);
    p.is_file().then(|| {
        let c = Container::open(&p).map_err(|e| e.to_string())?;
        let m = Map::read(&c)?;
        Ok((c, m))
    })
}

impl Map {
    pub fn read(c: &Container) -> Result<Map, String> {
        let text = c.read_path("map.tsv").and_then(|b| String::from_utf8(b).ok()).ok_or("the new look has no file list")?;
        let at: HashMap<&str, usize> = c.entries.iter().enumerate().map(|(i, e)| (e.path.as_str(), i)).collect();
        let mut m = Map { build: 0, version: String::new(), groups: BTreeMap::new() };
        for l in text.lines() {
            let f: Vec<&str> = l.split('\t').collect();
            match f[..] {
                ["build", n] => m.build = n.parse().map_err(|_| "the new look's build number is not readable")?,
                ["version", v] => m.version = v.into(),
                [group, rel, size, entry] => {
                    let bad = || format!("the new look's row for {rel} is not readable");
                    if !crate::safe_rel(rel) {
                        return Err(bad());
                    }
                    let size = if size == "-" { None } else { Some(size.parse().map_err(|_| bad())?) };
                    m.groups.entry(group.into()).or_default().push(Row { rel: rel.into(), size, entry: *at.get(entry).ok_or_else(bad)? });
                }
                _ => return Err("the new look's file list is not readable".into()),
            }
        }
        Ok(m)
    }
    /// Every game path the new look has a file for.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.groups.values().flatten().map(|r| r.rel.as_str())
    }
    /// The files that need nothing before them (the pictures): game path and content entry.
    pub fn whole(&self) -> impl Iterator<Item = (&str, usize)> {
        self.groups.values().filter(|g| g.iter().all(|r| r.size.is_none())).flatten().map(|r| (r.rel.as_str(), r.entry))
    }
    /// The models whose file before has the expected size: game path and content entry. For a view of the model alone.
    pub fn models(&self, size_of: impl Fn(&str) -> Option<u64>) -> Vec<(&str, usize)> {
        self.groups.values().flatten().filter(|r| r.rel.ends_with(".mesh") && r.size.is_some() && size_of(&r.rel) == r.size).map(|r| (r.rel.as_str(), r.entry)).collect()
    }
    /// The rows to use, and the groups left alone with the first file that is not the expected one.
    /// `size_of`: the size of what the game would load for a path now.
    pub fn rows(&self, size_of: impl Fn(&str) -> Option<u64>) -> (Vec<&Row>, Vec<(&str, &str)>) {
        let (mut use_, mut left) = (Vec::new(), Vec::new());
        for (g, rows) in &self.groups {
            match rows.iter().find(|r| r.size.is_some() && size_of(&r.rel) != r.size) {
                Some(r) => left.push((g.as_str(), r.rel.as_str())),
                None => use_.extend(rows),
            }
        }
        (use_, left)
    }
}

fn short(b: &[u8]) -> [u8; 8] {
    Sha256::digest(b)[..8].try_into().unwrap()
}
/// The file after, from the file before (empty when there is none) and an entry of the container.
pub fn apply(before: &[u8], e: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "the new look's data is damaged".to_string();
    let u64_at = |p: usize| Some(u64::from_le_bytes(e.get(p..p + 8)?.try_into().ok()?) as usize);
    if e.get(..8) != Some(MAGIC) {
        return Err(bad());
    }
    let (was, len) = (u64_at(8).ok_or_else(bad)?, u64_at(24).ok_or_else(bad)?);
    if was > 0 && (before.len() != was || short(before) != e[16..24]) {
        return Err("the file before is another one".into());
    }
    let n = u32::from_le_bytes(e.get(40..44).ok_or_else(bad)?.try_into().unwrap()) as usize;
    let mut at = n.checked_mul(21).and_then(|x| x.checked_add(44)).ok_or_else(bad)?;
    let mut out = Vec::with_capacity(len.min(1 << 30));
    for k in 0..n {
        let p = 44 + 21 * k;
        let (kind, stride) = (*e.get(p).ok_or_else(bad)?, u32::from_le_bytes(e.get(p + 1..p + 5).ok_or_else(bad)?.try_into().unwrap()) as usize);
        let (from, size) = (u64_at(p + 5).ok_or_else(bad)?, u64_at(p + 13).ok_or_else(bad)?);
        let end = at.checked_add(size).ok_or_else(bad)?;
        let data = e.get(at..end).ok_or_else(bad)?;
        at = end;
        let to = out.len();
        if stride > 1 {
            let rows = size / stride;
            out.resize(to + size, 0);
            let part = &mut out[to..];
            // some rows at a time, so that they stay in the processor's cache: a big model has millions
            for (k, some) in part[..rows * stride].chunks_mut(BLOCK * stride).enumerate() {
                let n = some.len() / stride;
                for c in 0..stride {
                    let column = &data[c * rows + k * BLOCK..][..n];
                    for (row, v) in some.chunks_exact_mut(stride).zip(column) {
                        row[c] = *v;
                    }
                }
            }
            part[rows * stride..].copy_from_slice(&data[rows * stride..]);
        } else {
            out.extend_from_slice(data);
        }
        if kind == 0 {
            let old = from.checked_add(size).and_then(|z| before.get(from..z)).ok_or_else(bad)?;
            for (a, b) in out[to..].iter_mut().zip(old) {
                *a = a.wrapping_add(*b);
            }
        }
    }
    // the entry is authenticated and the file before is the right one, so the length is enough here (hashing 50 MB twice costs loading time)
    if out.len() != len {
        return Err(bad());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// an entry as delta86.py writes it: (kind, stride, from, bytes of the file after)
    fn entry(before: &[u8], after: &[u8], pieces: &[(u8, usize, usize, &[u8])]) -> Vec<u8> {
        let mut e = MAGIC.to_vec();
        e.extend((before.len() as u64).to_le_bytes());
        e.extend(if before.is_empty() { [0; 8] } else { short(before) });
        e.extend((after.len() as u64).to_le_bytes());
        e.extend(short(after));
        e.extend((pieces.len() as u32).to_le_bytes());
        let mut body = Vec::new();
        for (kind, stride, from, bytes) in pieces {
            e.push(*kind);
            e.extend((*stride as u32).to_le_bytes());
            e.extend((*from as u64).to_le_bytes());
            e.extend((bytes.len() as u64).to_le_bytes());
            let d: Vec<u8> = bytes.iter().enumerate().map(|(i, b)| if *kind == 0 { b.wrapping_sub(before[from + i]) } else { *b }).collect();
            let rows = d.len() / stride;
            for c in 0..*stride {
                body.extend((0..rows).map(|r| d[r * stride + c]));
            }
            body.extend(&d[rows * stride..]);
        }
        e.extend(body);
        e
    }
    #[test]
    fn a_file_is_put_together_from_what_was_there_and_what_is_new() {
        // more rows than one block, a rest behind the last whole row, a piece from further on in the file before
        let before: Vec<u8> = (0..200_000u32).map(|x| (x * 31 >> 3) as u8).collect();
        let mut after = before[..28 * 5000 + 9].to_vec();
        after.iter_mut().step_by(5).for_each(|b| *b = b.wrapping_add(200));
        after.extend(&before[150_000..150_000 + 28 * 1024]);
        after.extend((0..777u32).map(|x| (x * 7) as u8));
        let (a, b) = (28 * 5000 + 9, 28 * 5000 + 9 + 28 * 1024);
        let e = entry(&before, &after, &[(0, 28, 0, &after[..a]), (0, 28, 150_000, &after[a..b]), (1, 4, 0, &after[b..b + 700]), (1, 1, 0, &after[b + 700..])]);
        assert!(apply(&before, &e).unwrap() == after);
        // another file before, one cut short, a damaged entry
        let mut other = before.clone();
        other[199_999] ^= 1;
        assert_eq!(apply(&other, &e).unwrap_err(), "the file before is another one");
        assert!(apply(&before[..1000], &e).is_err() && apply(&before, &e[..e.len() - 1]).is_err() && apply(&before, b"DTLOOK01").is_err() && apply(&before, b"").is_err());
        // a whole new file needs nothing before it
        assert!(apply(&[], &entry(&[], &after, &[(1, 1, 0, &after)])).unwrap() == after);
    }
    #[test]
    fn a_model_that_is_not_the_expected_one_is_left_alone_with_all_its_files() {
        if !crate::have_key() {
            return;
        }
        let f = std::env::temp_dir().join(format!("dtlook_{}", std::process::id()));
        let map = "build\t27535554\nversion\t1\nmachines/a.mesh\tmachines/a.mesh\t10\t01\nmachines/a.mesh\tmachines/a.base\t-\t02\nmachines/b.mesh\tmachines/b.mesh\t10\t01\nmachines/b.mesh\tmachines/b.walk.toml\t5\t02\nui/x.jpg\tui/x.jpg\t-\t02\n";
        let data = [map.as_bytes().to_vec(), b"one".to_vec(), b"two".to_vec()];
        let mut o = std::fs::OpenOptions::new().create(true).write(true).read(true).truncate(true).open(&f).unwrap();
        crate::write_container(&mut o, &crate::random_salt(), &["map.tsv".into(), "01".into(), "02".into()], |i| Ok(data[i].clone()), |_| {}).unwrap();
        drop(o);
        let c = Container::open(&f).unwrap();
        let m = Map::read(&c).unwrap();
        // b's walk file has another size: b's model stays too; a and the picture are used
        let (rows, left) = m.rows(|r| match r { "machines/a.mesh" | "machines/b.mesh" => Some(10), "machines/b.walk.toml" => Some(6), _ => None });
        assert_eq!(rows.iter().map(|r| r.rel.as_str()).collect::<Vec<_>>(), ["machines/a.mesh", "machines/a.base", "ui/x.jpg"]);
        assert_eq!(left, [("machines/b.mesh", "machines/b.walk.toml")]);
        assert_eq!(m.whole().map(|r| r.0).collect::<Vec<_>>(), ["ui/x.jpg"]);
        assert_eq!(m.paths().count(), 5);
        // a model no mod has here: nothing to turn into the newer one
        assert_eq!(m.rows(|_| None).0.len(), 1);
        drop(c);
        std::fs::remove_file(&f).unwrap();
    }
}
