//! The visual update (1.5.82): one locked file, mods/.visual/mod.dtenc, with newer versions of the mods' own files
//! (dtcrypt visual.rs says how the loader uses it). No file of any mod is changed.
use super::*;
use std::io::Read;

pub(crate) const FILE: &str = "mods/.visual/mod.dtenc";
pub(crate) const ARCHIVE: &str = "Visual-1.5.82.dtenc";
const TAG: &str = "v1.5.82";
pub(crate) const SIZE: u64 = 603086656;
pub(crate) const SHA: &str = "5b5022e90bcd02f0900a0d83895692f37e29c0c8bd3c4e18eed7a9099bbee467";
/// SHA-256 of the first 60 bytes (they hold a random salt): tells two versions apart without reading 600 MB.
const HEAD: &str = "09db7ccbfcee2c1a24e821991955ac262225da79ff0556159e2df883e9b59983";

pub(crate) fn current(file: &Path) -> bool {
    let mut b = [0u8; 60];
    fs::metadata(file).is_ok_and(|m| m.len() == SIZE)
        && fs::File::open(file).and_then(|mut f| f.read_exact(&mut b)).is_ok()
        && sha_bytes(&b) == HEAD
}
pub(super) fn pending(game: &Path) -> bool {
    !current(&game.join(FILE))
}
pub(super) fn stage(game: &Path, root: &Path, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<&'static str> {
    if current(&checked(game, FILE)?) {
        return Ok("Visual update is current.");
    }
    let asset = Asset {
        name: ARCHIVE.into(),
        size: SIZE,
        sha256: Some(SHA.into()),
        shared_base: false,
        url: format!("https://github.com/Componentopierce/dirttown-launcher/releases/download/{TAG}/{ARCHIVE}"),
    };
    let to = root.join(FILE);
    fs::create_dir_all(to.parent().unwrap()).map_err(err)?;
    let local = super::super::exe_dir()?.join(ARCHIVE);
    if verified(&local, &asset) {
        super::super::transfer::check_space(root, SIZE)?;
        fs::copy(&local, &to).map_err(err)?;
    } else {
        // straight into place: a second copy in the download cache would cost another 600 MB
        download(&asset, &to, pr, cancel)?;
    }
    if !current(&to) || sha_file(&to)? != SHA {
        return Err("The visual update did not arrive whole. Try again.".into());
    }
    paths.push(FILE.into());
    Ok("Visual update installed.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_or_other_visual_update_is_pending() {
        let t = tempfile::tempdir().unwrap();
        assert!(pending(t.path()));
        let f = t.path().join(FILE);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        // the right length, another version's first bytes
        fs::File::create(&f).unwrap().set_len(SIZE).unwrap();
        assert!(pending(t.path()));
        assert!(SHA.len() == 64 && HEAD.len() == 64 && SHA != HEAD);
    }
}
