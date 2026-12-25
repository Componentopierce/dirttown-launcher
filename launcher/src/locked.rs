//! Locked mods in the launcher (2026-12-06). A mod from a locked (format 2) pack is a folder with mod.toml,
//! preview.png, any plug-in DLLs, and mod.dtenc, which holds all its game files encrypted (the dtcrypt crate). The
//! launcher's own readers (Library pictures, the 3D viewer, spawns) see those files through here as virtual paths
//! `mods\<id>\mod.dtenc\<rel>`: `read` decrypts into memory, nothing is ever written out. Real paths pass through to
//! the file system as before.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub use dtcrypt::{have_key, Container, OpenError, FILE_NAME, NEED_OFFICIAL};

type Cache = HashMap<PathBuf, (u64, std::time::SystemTime, Arc<Container>)>;
fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Drops every open container (before a mod folder is replaced or removed).
pub fn forget_all() {
    if let Ok(mut c) = cache().lock() {
        c.clear();
    }
}

/// The container file of a mod folder, if the mod is locked.
pub fn container_file(mod_dir: &Path) -> Option<PathBuf> {
    let p = mod_dir.join(FILE_NAME);
    p.is_file().then_some(p)
}
pub fn is_locked(mod_dir: &Path) -> bool {
    container_file(mod_dir).is_some()
}

/// Opens (or takes from the cache) the container at `file`.
pub fn open(file: &Path) -> Result<Arc<Container>, OpenError> {
    let md = std::fs::metadata(file).map_err(|e| OpenError::NotContainer(e.to_string()))?;
    let (len, mt) = (md.len(), md.modified().unwrap_or(std::time::UNIX_EPOCH));
    if let Ok(c) = cache().lock() {
        if let Some((l, m, k)) = c.get(file) {
            if *l == len && *m == mt {
                return Ok(k.clone());
            }
        }
    }
    let k = Arc::new(Container::open(file)?);
    if let Ok(mut c) = cache().lock() {
        c.insert(file.to_path_buf(), (len, mt, k.clone()));
    }
    Ok(k)
}

/// A virtual path's container file and the entry's path inside it.
fn split(p: &Path) -> Option<(PathBuf, String)> {
    let mut parts = Vec::new();
    let mut cur = p;
    while let Some(parent) = cur.parent() {
        let name = cur.file_name()?.to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(FILE_NAME) {
            if parts.is_empty() {
                return None; // the container file itself
            }
            parts.reverse();
            return Some((cur.to_path_buf(), parts.join("/")));
        }
        parts.push(name);
        cur = parent;
    }
    None
}

fn not_found(p: &Path) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::NotFound, format!("{} is not in its protected mod", p.display()))
}

/// The bytes of a file: a real file, or a locked mod's file decrypted in memory.
pub fn read(p: &Path) -> std::io::Result<Vec<u8>> {
    match split(p) {
        None => std::fs::read(p),
        Some((file, rel)) => {
            let k = open(&file).map_err(|e| std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string()))?;
            let i = k.find(&rel).ok_or_else(|| not_found(p))?;
            k.read(i).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        }
    }
}
pub fn read_to_string(p: &Path) -> std::io::Result<String> {
    String::from_utf8(read(p)?).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
pub fn is_file(p: &Path) -> bool {
    match split(p) {
        None => p.is_file(),
        Some((file, rel)) => open(&file).map(|k| k.find(&rel).is_some()).unwrap_or(false),
    }
}
/// Plain size of a file, real or locked.
pub fn len(p: &Path) -> Option<u64> {
    match split(p) {
        None => std::fs::metadata(p).ok().map(|m| m.len()),
        Some((file, rel)) => open(&file).ok().and_then(|k| k.find(&rel).map(|i| k.entries[i].size)),
    }
}

/// A picture the new look brings (dtcrypt look.rs), while its mod is switched on: `rel` is the game path, as in
/// `ui/spawner/dozer_d8t.jpg`.
pub fn new_picture(game: &Path, rel: &str) -> Option<Vec<u8>> {
    type Kept = (PathBuf, u64, std::time::SystemTime, Arc<Container>, HashMap<String, usize>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let mods = game.join("mods");
    let file = dtcrypt::look::file(&mods);
    let md = std::fs::metadata(&file).ok()?;
    let when = md.modified().unwrap_or(std::time::UNIX_EPOCH);
    let order: toml::Table = std::fs::read_to_string(mods.join("loadorder.toml")).ok()?.parse().ok()?;
    if !order.get("order")?.as_array()?.iter().any(|v| v.as_str() == Some(dtcrypt::look::OWNER)) {
        return None;
    }
    let (k, i) = {
        let mut kept = KEPT.lock().ok()?;
        if !kept.as_ref().is_some_and(|x| x.0 == file && x.1 == md.len() && x.2 == when) {
            let (c, m) = dtcrypt::look::open(&mods)?.ok()?;
            let rows = m.whole().filter(|r| r.0.starts_with("ui/")).map(|(r, i)| (r.to_string(), i)).collect();
            *kept = Some((file, md.len(), when, Arc::new(c), rows));
        }
        let x = kept.as_ref()?;
        (x.3.clone(), *x.4.get(rel)?)
    };
    dtcrypt::look::apply(&[], &k.read(i).ok()?).ok()
}

/// A folder's entries (name, path, is a folder), the real ones and, inside a locked mod, the container's. `dir` may
/// be a real folder under mods\<id> (e.g. mods\<id>\sites): the locked mod's files under the same place are added
/// as virtual paths.
pub fn read_dir(dir: &Path) -> Vec<(String, PathBuf, bool)> {
    let mut out: Vec<(String, PathBuf, bool)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|d| !d.file_name().to_string_lossy().eq_ignore_ascii_case(FILE_NAME))
        .map(|d| (d.file_name().to_string_lossy().to_string(), d.path(), d.path().is_dir())).collect();
    // where is this folder in a locked mod? the virtual form, or a real folder beside a mod.dtenc further up
    let (file, prefix) = match split(dir) {
        Some((f, rel)) => (f, format!("{rel}/")),
        None => {
            let mut cur = dir;
            let mut parts = Vec::new();
            let mut found = None;
            for _ in 0..8 {
                if let Some(f) = container_file(cur) {
                    found = Some(f);
                    break;
                }
                let Some(n) = cur.file_name() else { break };
                parts.push(n.to_string_lossy().to_string());
                let Some(up) = cur.parent() else { break };
                cur = up;
            }
            let Some(f) = found else { return out };
            parts.reverse();
            (f, if parts.is_empty() { String::new() } else { format!("{}/", parts.join("/")) })
        }
    };
    let Ok(k) = open(&file) else { return out };
    let mut seen: std::collections::BTreeSet<String> = out.iter().map(|x| x.0.clone()).collect();
    for e in &k.entries {
        let Some(rest) = e.path.strip_prefix(&prefix) else { continue };
        let (name, is_dir) = match rest.split_once('/') {
            Some((d, _)) => (d.to_string(), true),
            None => (rest.to_string(), false),
        };
        if seen.insert(name.clone()) {
            let vp = rest_path(&file, &format!("{prefix}{name}"));
            out.push((name, vp, is_dir));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}
fn rest_path(file: &Path, rel: &str) -> PathBuf {
    let mut p = file.to_path_buf();
    for s in rel.split('/') {
        p.push(s);
    }
    p
}

/// Every file of a mod folder, real files and a locked mod's entries (as virtual paths), sorted by path.
pub fn walk_all(mod_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    crate::core::walk(mod_dir, "", &mut out);
    out.retain(|(r, _)| r != FILE_NAME);
    if let Some(f) = container_file(mod_dir) {
        if let Ok(k) = open(&f) {
            for e in &k.entries {
                if !out.iter().any(|(r, _)| r == &e.path) {
                    out.push((e.path.clone(), rest_path(&f, &e.path)));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A locked mod's file count and plain bytes, from its index; Err says why it cannot be read here.
pub fn summary(mod_dir: &Path) -> Option<Result<(usize, u64), String>> {
    let f = container_file(mod_dir)?;
    Some(open(&f).map(|k| (k.entries.len(), k.entries.iter().map(|e| e.size).sum())).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_paths() {
        let p = Path::new(r"C:\g\mods\x\mod.dtenc\machines\a.mesh");
        let (f, r) = split(p).unwrap();
        assert_eq!(f, Path::new(r"C:\g\mods\x\mod.dtenc"));
        assert_eq!(r, "machines/a.mesh");
        assert!(split(Path::new(r"C:\g\mods\x\mod.dtenc")).is_none());
        assert!(split(Path::new(r"C:\g\mods\x\machines\a.mesh")).is_none());
    }
}
