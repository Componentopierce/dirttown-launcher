//! The visual update (1.5.82): locked files with newer versions of the mods' own files (dtcrypt visual.rs says how the
//! loader uses them). No file of any mod is changed. Two parts since 1.5.83: the big one, which stays as it was released,
//! and a small patch on top with what has changed since, so a change to a few machines is a small download. A third since
//! 1.5.86: the new look, which holds only the differences.
use super::*;
use std::io::Read;

pub(crate) struct Part {
    pub file: &'static str,
    archive: &'static str,
    tag: &'static str,
    pub size: u64,
    pub sha: &'static str,
    /// SHA-256 of the first 60 bytes (they hold a random salt): tells two versions apart without reading 600 MB.
    head: &'static str,
}
pub(crate) const PARTS: [Part; 3] = [
    Part {
        file: "mods/.visual/mod.dtenc",
        archive: "Visual-1.5.82.dtenc",
        tag: "v1.5.82",
        size: 603086656,
        sha: "5b5022e90bcd02f0900a0d83895692f37e29c0c8bd3c4e18eed7a9099bbee467",
        head: "09db7ccbfcee2c1a24e821991955ac262225da79ff0556159e2df883e9b59983",
    },
    Part {
        file: "mods/.visual/patch/mod.dtenc",
        archive: "Visual-patch-1.5.83.dtenc",
        tag: "v1.5.83",
        size: 4878537,
        sha: "beb8eb4298a3403bf8ad5d07bcf25f7a69b6dc1c122f8fb5c1d257f8da37da25",
        head: "4f02ffbde936e4dec0e43d87574d2af644d56b8a353b7cd12b263e095b91b723",
    },
    // the new look (1.5.86): only what differs from the models above, put together by the loader (dtcrypt look.rs)
    Part {
        file: "mods/.visual/look/mod.dtenc",
        archive: "Look-1.5.86.dtenc",
        tag: "v1.5.86",
        size: 135766447,
        sha: "bd4e8edfcc7e55af5a2ff11b9d1020c445349a4fad720f16d1973ec5e85f1242",
        head: "fe1be61927bd32e95655ea72abce4f4d2335ada60f19ff0ca98c6d003ca91561",
    },
];

fn current(p: &Part, file: &Path) -> bool {
    let mut b = [0u8; 60];
    fs::metadata(file).is_ok_and(|m| m.len() == p.size)
        && fs::File::open(file).and_then(|mut f| f.read_exact(&mut b)).is_ok()
        && sha_bytes(&b) == p.head
}
pub(super) fn pending(game: &Path) -> bool {
    PARTS.iter().any(|p| !current(p, &game.join(p.file)))
}
pub(super) fn stage(game: &Path, root: &Path, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<&'static str> {
    let mut done = "Visual update is current.";
    for p in &PARTS {
        if current(p, &checked(game, p.file)?) {
            continue;
        }
        let asset = Asset {
            name: p.archive.into(),
            size: p.size,
            sha256: Some(p.sha.into()),
            shared_base: false,
            url: format!("https://github.com/Componentopierce/dirttown-launcher/releases/download/{}/{}", p.tag, p.archive),
        };
        let to = root.join(p.file);
        fs::create_dir_all(to.parent().unwrap()).map_err(err)?;
        let local = super::super::exe_dir()?.join(p.archive);
        if verified(&local, &asset) {
            super::super::transfer::check_space(root, p.size)?;
            fs::copy(&local, &to).map_err(err)?;
        } else {
            // straight into place: a second copy in the download cache would cost another 600 MB
            download(&asset, &to, pr, cancel)?;
        }
        if !current(p, &to) || sha_file(&to)? != p.sha {
            return Err("The visual update did not arrive whole. Try again.".into());
        }
        paths.push(p.file.into());
        done = "Visual update installed.";
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_missing_or_other_visual_update_is_pending() {
        let t = tempfile::tempdir().unwrap();
        assert!(pending(t.path()));
        for p in &PARTS {
            let f = t.path().join(p.file);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            // the right length, another version's first bytes
            fs::File::create(&f).unwrap().set_len(p.size).unwrap();
            assert!(!current(p, &f));
            assert!(p.sha.len() == 64 && p.head.len() == 64 && p.sha != p.head && p.size > 60);
            assert!(p.archive.contains(p.tag.trim_start_matches('v')));
        }
        // where the loader looks for them
        let mods = t.path().join("mods");
        let [big, patch] = dtcrypt::visual::files(&mods);
        assert_eq!(PARTS.each_ref().map(|p| t.path().join(p.file)), [big, patch, dtcrypt::look::file(&mods)]);
        assert!(pending(t.path()));
    }
}
