//! Pack acquisition for FIX MY INSTALL. This must never run setup, import a
//! mod, trigger the updater or remove a player's files before confirmation.
use super::{download, Asset, Progress, Res};
use crate::core::{self, GameState, PackKind, PackManifest};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

type Set = Vec<(PathBuf, PackManifest)>;

// The same public pair as the updater. Pin both hashes so a player with the
// files can still repair offline, even if Steam or GitHub is unavailable.
pub(super) fn public_pair() -> [Asset; 2] {
    let asset = |name: &str, tag: &str, remote: &str, size, hash: &str| {
        Asset{
        name:name.into(),size,sha256:Some(hash.into()),shared_base:false,
        url:format!("https://github.com/Componentopierce/dirttown-launcher/releases/download/{tag}/{remote}")
    }
    };
    [
        asset(
            "dirttown_base_1.4.5.dtbase",
            "v1.5.24-packs",
            "dirttown_base_1.4.5.dtbase",
            1662404250,
            "be2a5b63292ee7384b0f21d9de88e3b3348526d90db6cd193e98ab7a063889b5",
        ),
        asset(
            "dirttown_public_1.5.48.dtpack",
            "v1.5.48-packs",
            "dirttown_public_1.5.48.dtpublic36",
            498781842,
            "b4a26f842a37021c56ce52e0b165665eb7224c7ad437e60c6a6b027636b65d91",
        ),
    ]
}

pub(crate) fn cancelled(stop: &AtomicBool) -> Res<()> {
    if stop.load(Ordering::Relaxed) {
        return Err("Repair cancelled. No mods were changed.".into());
    }
    Ok(())
}

fn candidates(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in dirs {
        for d in [dir.clone(), dir.join("packs")] {
            if !core::plain_dir(&d) {
                continue;
            }
            let Ok(rd) = fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|s| {
                    core::PACK_EXTENSIONS
                        .iter()
                        .any(|ext| s.eq_ignore_ascii_case(ext))
                }) && e.file_type().is_ok_and(|t| t.is_file())
                    && !out.contains(&p)
                {
                    out.push(p);
                }
            }
        }
    }
    out
}

fn find(paths: &[PathBuf], a: &Asset, pr: &Progress, stop: &AtomicBool) -> Res<Option<PathBuf>> {
    for p in paths {
        cancelled(stop)?;
        let base = |p: &Path| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(core::BASE_EXT))
        };
        if base(p) != base(Path::new(&a.name)) || !fs::metadata(p).is_ok_and(|m| m.len() == a.size)
        {
            continue;
        }
        // Also accept copies renamed by the browser, but only on a full digest match.
        pr.say(&format!("verifying {}", a.name));
        if super::verified(p, a) {
            cancelled(stop)?;
            return Ok(Some(p.to_owned()));
        }
    }
    Ok(None)
}

fn acquire(
    a: &Asset,
    paths: &[PathBuf],
    cache: &Path,
    pr: &Progress,
    stop: &AtomicBool,
) -> Res<PathBuf> {
    cancelled(stop)?;
    if a.size == 0
        || !a
            .sha256
            .as_deref()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        || !a
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || !Path::new(&a.name).extension().is_some_and(|x| {
            x.eq_ignore_ascii_case(core::PACK_EXT) || x.eq_ignore_ascii_case(core::BASE_EXT)
        })
    {
        return Err(
            "The repair pack has no verified release information. Check for a launcher update."
                .into(),
        );
    }
    if let Some(p) = find(paths, a, pr, stop)? {
        return Ok(p);
    }
    // Only use the dedicated repair directory for downloads. A failed download
    // leaves a damaged original or a previously completed pack untouched.
    for dir in [cache.parent().ok_or("Invalid repair folder")?, cache] {
        if !dir.exists() {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Cannot create the repair folder {} ({e}).", dir.display()))?;
        }
        if !core::plain_dir(dir) {
            return Err(format!(
                "Choose a regular repair folder. {} is a link or inaccessible.",
                dir.display()
            ));
        }
    }
    let to = cache.join(&a.name);
    download(a,&to,pr,stop).map_err(|e|format!("Could not get {}. {e} Check your connection and disk space, then retry Fix My Install. Completed packs are kept.",a.name))?;
    Ok(to)
}

pub(crate) fn packs(game: &Path, st: &GameState, pr: &Progress, stop: &AtomicBool) -> Res<Set> {
    if cfg!(feature = "spawner-studio") {
        return Err("Use the matching Equipment Spawner kit to update or repair this test copy.".into());
    }
    let build = st
        .stock_game()
        .ok_or("Repair needs a recognized Steam installation. Verify the game files first.")?
        .build;
    let public = core::same_family(build, core::FULL.build);
    let cache = game.join("out").join("launcher-repair");
    let mut roots = vec![cache.clone(), super::exe_dir()?];
    roots.extend(super::base_search_dirs(game));
    let paths = candidates(&roots);
    let mut assets = Vec::new();
    if public {
        let mut pair = public_pair();
        if core::is_public3(st)
            && super::parse_version(
                &core::read_card(&game.join("mods/dt_tools"), "dt_tools").version,
            )
            .is_some_and(|v| v > (1, 5, 48))
        {
            return Err("Your installed Tools are newer than this launcher's public repair packs. Update the launcher to keep your newer installation.".into());
        }
        // Local test servers may substitute the transport, never the official hashes.
        if super::latest_url() != super::LATEST
            && !pair.iter().all(|a| {
                paths.iter().any(|p| {
                    fs::metadata(p).is_ok_and(|m| m.len() == a.size) && super::verified(p, a)
                })
            })
        {
            let rel = super::check(&[], Some(build))?;
            for a in &mut pair {
                let r = [&rel.pack, &rel.base]
                    .into_iter()
                    .flatten()
                    .find(|r| r.name == a.name && r.sha256 == a.sha256 && r.size == a.size)
                    .ok_or("The repair source does not match the public release.")?;
                a.url = r.url.clone();
            }
        }
        assets.extend(pair);
    } else {
        // Keep existing complete offline staging releases usable. Never select
        // a public Tools archive for a staging game.
        let local = core::release_set(st);
        if !local.is_empty()
            && !core::base_needed_in(&local)
            && local.iter().all(|(_, m)| core::official(m))
            && local
                .iter()
                .any(|(p, m)| core::pack_kind(p, m) != PackKind::Base)
        {
            return Ok(local);
        }
        pr.say("looking for matching repair packs");
        let rel = super::check(&[], Some(build))?;
        let tools = rel
            .pack
            .ok_or("There is no published repair pack for this game build.")?;
        if tools.shared_base {
            assets.push(rel.base.ok_or("The matching base pack is unavailable.")?);
        }
        assets.push(tools);
    }
    let mut verified = Vec::new();
    for a in assets {
        let path = acquire(&a, &paths, &cache, pr, stop)?;
        let manifest = core::read_pack(&path)?;
        if !core::official(&manifest) {
            return Err("This file is not an official repair pack.".into());
        }
        verified.push((path, manifest));
    }
    let set = core::release_set_from(&verified, st);
    if set.len() != verified.len() || core::base_needed_in(&set) {
        return Err(
            "The release packs do not match this build. Check for an update. No mods were changed."
                .into(),
        );
    }
    Ok(set)
}

pub(crate) fn recheck(st: &GameState, set: &Set, pr: &Progress) -> Res<()> {
    if st
        .stock_game()
        .is_some_and(|g| core::same_family(g.build, core::FULL.build))
    {
        let pair = public_pair();
        if set.len() != 2 {
            return Err("Incomplete repair plan. Run Fix My Install again.".into());
        }
        for ((path, _), a) in set.iter().zip(&pair) {
            pr.say(&format!("checking {} before repair", a.name));
            if !super::verified(path, a) {
                return Err(format!(
                    "{} changed after the check. Run Fix My Install again.",
                    a.name
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Asset {
        Asset {
            name: "dirttown_tools.dtpack".into(),
            url: "http://127.0.0.1:1".into(),
            size: 4,
            sha256: Some(core::sha_bytes(b"good")),
            shared_base: false,
        }
    }
    #[test]
    fn moved_launcher_finds_verified_browser_copy() {
        let root = tempfile::tempdir().unwrap();
        let packs = root.path().join("packs");
        fs::create_dir(&packs).unwrap();
        let good = packs.join("dirttown_tools (2).dtpublic36");
        fs::write(&good, b"good").unwrap();
        fs::write(root.path().join("dirttown_tools.dtpack"), b"fake").unwrap();
        let paths = candidates(&[root.path().to_owned()]);
        let cache = root.path().join("cache");
        assert_eq!(
            acquire(
                &fixture(),
                &paths,
                &cache,
                &Progress::default(),
                &AtomicBool::new(false)
            )
            .unwrap(),
            good
        );
        assert!(!cache.exists());
    }
    #[test]
    fn reject_same_size_corruption_partial_and_wrong_pack_kind() {
        let root = tempfile::tempdir().unwrap();
        for (name, data) in [
            ("a.dtpack", "fake"),
            ("b.dtbase", "good"),
            ("c.dtpublic", "cut"),
            ("d.dtpack.part", "good"),
        ] {
            fs::write(root.path().join(name), data).unwrap();
        }
        let paths = candidates(&[root.path().to_owned()]);
        assert_eq!(paths.len(), 3);
        assert!(find(
            &paths,
            &fixture(),
            &Progress::default(),
            &AtomicBool::new(false)
        )
        .unwrap()
        .is_none());
    }
    #[test]
    fn cancelled_or_untrusted_repair_leaves_cache_alone() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("cache");
        let mut a = fixture();
        let get = |a: &Asset, c| acquire(a, &[], &cache, &Progress::default(), &AtomicBool::new(c));
        assert!(get(&a, true).unwrap_err().contains("cancelled"));
        a.name = "../archive.dtpack".into();
        assert!(get(&a, false).is_err());
        a = fixture();
        a.sha256 = None;
        assert!(get(&a, false).is_err());
        assert!(!cache.exists());
    }
    #[test]
    fn repair_cache_survives_an_interrupted_replacement() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("cache");
        fs::create_dir(&cache).unwrap();
        let existing = cache.join("dirttown_tools.dtpack");
        fs::write(&existing, b"fake").unwrap();
        let paths = candidates(&[cache.clone()]);
        assert!(acquire(
            &fixture(),
            &paths,
            &cache,
            &Progress::default(),
            &AtomicBool::new(false)
        )
        .is_err());
        assert_eq!(fs::read(existing).unwrap(), b"fake");
        assert_eq!(fs::read_dir(cache).unwrap().count(), 1);
    }
}
