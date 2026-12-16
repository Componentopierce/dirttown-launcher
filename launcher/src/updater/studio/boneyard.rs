//! Assemble the XL from original geometry and the player's installed, hash-pinned
//! rig. Only data members are read from the preview archive. No scripts run.
use super::*;
use std::io::Read;

const ID: &str = "dozer_boneyardxl";
const PACKAGE: &str = "Boneyard-XL-0.1.1.zip";
const URL: &str = "https://github.com/Componentopierce/dirttown-launcher/releases/download/boneyard-xl-0.1.1/Boneyard-XL-0.1.1.zip";
const HASH: &str = "4c46056ce844fa1d8a39963de0a97f576ce26d057e6ff070681027bb148abf81";
const XL: &str = "mods/dozer_xl/machines/dozer_xl.mesh";
const RIG: &str = "mods/dozer_xl/machines/dozer_xl_rig.toml";
const TUNE: &str = "mods/xl_traction/machines/dozer_xl.toml";
const BASE_HASH: &str = "699521b1dbca96c051c42d328341198a5bd2c3590e3ccbaaecd7420676c35f3a";
const RIG_HASH: &str = "9e0366f6ab450c53cfb0f316ff7a824ca93b19d5fb614e5d522e0e3154b81278";
const TUNE_HASH: &str = "a4eb849e31d2679a40001e31af5433c0f9eb05903fe0f35efe5dcde5f6f1f43c";
const PREVIEW_CARD: &str = "fed5cdbf692105698ff4e956d8826c3a714a34d67b6ba9ad9d4a42dace4d1121";
const OUTPUTS: [(&str, &str); 6] = [
    (
        "mod.toml",
        "6026b2101175a2f5a4de137af82946c9ac0c24ac1a7c898858e91f73c47fc584",
    ),
    (
        "machines/dozer_boneyardxl.mesh",
        "0a230ffbf157e95df77f525e066ccd076dc5343ec8c2f829e536a525257d6907",
    ),
    (
        "machines/dozer_boneyardxl.toml",
        "c84cb38d9b385949842e09dbf9788d4ba28d6531135816e8cdbf09aefa1f10cf",
    ),
    ("machines/dozer_boneyardxl_rig.toml", RIG_HASH),
    (
        "machines/dozer_boneyardxl.walk.toml",
        "cb746705cca12e69659d930d99cecc53f159dbbec343ecc01aee9eece8d38dcf",
    ),
    (
        "ui/spawner/dozer_boneyardxl.jpg",
        "486688e887602dca30f0af8867cb2e2e6b479c99d1f1f0c07f6c119aa86694f3",
    ),
];

fn enabled(text: &str) -> Res<Option<String>> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let parents = ["dozer_xl", "dt_tools", "xl_traction"];
    if let Some(off) = doc.get("off") {
        if off
            .as_array()
            .ok_or("Invalid off list")?
            .iter()
            .filter_map(|v| v.as_str())
            .any(|id| id == ID || parents.contains(&id))
        {
            return Ok(None);
        }
    }
    let on = doc
        .get_mut("order")
        .and_then(|v| v.as_array_mut())
        .ok_or("Invalid load order")?;
    if !parents
        .iter()
        .all(|id| on.iter().any(|v| v.as_str() == Some(*id)))
    {
        return Ok(None);
    }
    if !on.iter().any(|v| v.as_str() == Some(ID)) {
        let i = on
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.as_str().filter(|id| parents.contains(id)).map(|_| i))
            .max()
            .unwrap();
        on.insert(i + 1, ID);
        return Ok(Some(doc.to_string()));
    }
    Ok(Some(text.to_owned()))
}

fn config(text: &str) -> Vec<u8> {
    let mut s = text
        .replace("dozer_xl", ID)
        .replace(
            "# Dozer XL six-speed tuning. Only the XL configuration is overridden.",
            "# Boneyard XL | local six-speed configuration",
        )
        .replace("[-1.35, -0.405, 4.545]", "[-1.24, -0.403, 4.456]");
    for sign in ["", "-"] {
        for (a, b) in [
            (
                format!("-2.031, {sign}0.615, 4.5525"),
                format!("-2.009, {sign}0.719, 4.611"),
            ),
            (
                format!("-5.6115, {sign}0.855, 4.44"),
                format!("-5.389, {sign}0.931, 4.58"),
            ),
            (
                format!("-5.3055, {sign}1.245, 2.67"),
                format!("-5.449, {sign}0.754, 2.422"),
            ),
        ] {
            s = s.replace(&a, &b);
        }
    }
    s.into_bytes()
}

fn target(rel: &str) -> String {
    format!("mods/{ID}/{rel}")
}
fn changes(game: &Path) -> Res<Option<Vec<usize>>> {
    let mut out = Vec::new();
    for (i, (rel, hash)) in OUTPUTS.iter().enumerate() {
        let p = checked(game, &target(rel))?;
        if p.exists() {
            let got = sha_file(&p)?;
            if got == *hash {
                continue;
            }
            if i != 0 || got != PREVIEW_CARD {
                return Ok(None);
            }
        }
        out.push(i);
    }
    Ok(Some(out))
}

fn compatible(game: &Path, stage: Option<&Path>) -> Res<bool> {
    for (rel, hash) in [(XL, BASE_HASH), (RIG, RIG_HASH), (TUNE, TUNE_HASH)] {
        let p = match stage.filter(|s| rel == TUNE && s.join(rel).is_file()) {
            Some(s) => checked(s, rel)?,
            None => checked(game, rel)?,
        };
        if !p.is_file() || sha_file(&p)? != hash {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn pending(game: &Path) -> bool {
    let Ok(text) = checked(game, ORDER).and_then(|p| fs::read_to_string(p).map_err(err)) else {
        return false;
    };
    let Ok(Some(next)) = enabled(&text) else {
        return false;
    };
    let Ok(Some(missing)) = changes(game) else {
        return false;
    };
    (!missing.is_empty() || text != next) && compatible(game, None) == Ok(true)
}
fn package(game: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<PathBuf> {
    let asset = Asset {
        name: PACKAGE.into(),
        url: URL.into(),
        size: 2093257,
        sha256: Some(HASH.into()),
        shared_base: false,
    };
    let cache = checked(game, &format!("Spawner backups/cache/{PACKAGE}"))?;
    if verified(&cache, &asset) {
        return Ok(cache);
    }
    let local = super::super::exe_dir()?.join(PACKAGE);
    if verified(&local, &asset) {
        return Ok(local);
    }
    if cache.exists() {
        return Err(err(
            "Boneyard XL cache differs from the download. Keep a copy and move it aside.",
        ));
    }
    fs::create_dir_all(cache.parent().unwrap()).map_err(err)?;
    download(&asset, &cache, pr, cancel)?;
    Ok(cache)
}
fn assemble(game: &Path, stage: &Path, file: &Path) -> Res<[Vec<u8>; 6]> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).map_err(err)?).map_err(err)?;
    let mut member = |name: &str, size: u64| -> Res<Vec<u8>> {
        let f = zip.by_name(name).map_err(err)?;
        if f.size() != size {
            return Err(err(name));
        }
        let mut bytes = vec![];
        f.take(size + 1).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len() as u64 != size {
            return Err(err(name));
        }
        Ok(bytes)
    };
    let base = fs::read(checked(game, XL)?).map_err(err)?;
    let mut mesh = member("XL.geometry", 10468292)?;
    // DIGM header followed by 336 local node transforms. All surfaces are new.
    const END: usize = 24 + 336 * 64;
    mesh[24..END].copy_from_slice(base.get(24..END).ok_or("Incomplete Dozer XL")?);
    let from = if stage.join(TUNE).is_file() {
        stage
    } else {
        game
    };
    let tune = fs::read_to_string(checked(from, TUNE)?).map_err(err)?;
    let data = [
        member("XL.toml", 398)?,
        mesh,
        config(&tune),
        fs::read(checked(game, RIG)?).map_err(err)?,
        member("XL.walk.toml", 8258)?,
        member("XL.jpg", 33708)?,
    ];
    for ((rel, hash), bytes) in OUTPUTS.iter().zip(&data) {
        if sha_bytes(bytes) != *hash {
            return Err(err(format!("Boneyard XL verification failed for {rel}")));
        }
    }
    Ok(data)
}

pub(super) fn stage(
    game: &Path,
    stage: &Path,
    order: &mut String,
    paths: &mut Vec<String>,
    pr: &Progress,
    cancel: &AtomicBool,
) -> Res<&'static str> {
    let Some(next) = enabled(order)? else {
        return Ok("Boneyard XL or a prerequisite is disabled.");
    };
    let Some(ids) = changes(game)? else {
        return Ok("Custom Boneyard XL files preserved.");
    };
    if !ids.is_empty() || next != *order {
        if !compatible(game, Some(stage))? {
            return Ok("Boneyard XL needs the official Dozer XL and Six Speed.");
        }
        if !ids.is_empty() {
            let archive = match package(game, pr, cancel) {
                Ok(path) => path,
                Err(_) => {
                    super::super::repair::cancelled(cancel)?;
                    return Ok(
                        "Boneyard XL download unavailable. Check the cache and retry Set Up Mods.",
                    );
                }
            };
            let data = assemble(game, stage, &archive)?;
            for i in ids {
                let rel = target(OUTPUTS[i].0);
                let path = stage.join(&rel);
                fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
                fs::write(path, &data[i]).map_err(err)?;
                paths.push(rel);
            }
        }
        *order = next;
    }
    Ok("Boneyard XL enabled.")
}
#[cfg(test)]
mod tests {
    use super::*;
    const ORDERED: &str = "order=['dozer_xl','dt_tools','xl_traction','mine']\noff=['another']";
    #[test]
    fn boneyard_preserves_choices() {
        let doc = enabled(ORDERED).unwrap().unwrap();
        assert_eq!(enabled(&doc).unwrap().unwrap(), doc);
        let parsed: toml::Table = doc.parse().unwrap();
        assert_eq!(parsed["order"][3].as_str(), Some(ID));
        assert_eq!(parsed["order"][4].as_str(), Some("mine"));
        assert!(enabled(&ORDERED.replace("another", ID)).unwrap().is_none());
        for id in ["dt_tools", "dozer_xl", "xl_traction"] {
            assert!(enabled(&ORDERED.replace(id, "other")).unwrap().is_none());
        }
    }
    #[test]
    fn boneyard_preserves_custom_files() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        assert_eq!(changes(game).unwrap().unwrap().len(), 6);
        let path = game.join(target("mod.toml"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "personal").unwrap();
        assert!(changes(game).unwrap().is_none());
        assert!(!compatible(game, None).unwrap());
    }
    #[test]
    #[ignore = "requires an isolated official XL fixture and the published preview ZIP"]
    fn boneyard_local_upgrade() {
        let root = PathBuf::from(std::env::var_os("DT_XL_FIXTURE").unwrap());
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let staging = tempfile::tempdir().unwrap();
        for rel in [XL, RIG, TUNE, &format!("Spawner backups/cache/{PACKAGE}")] {
            let dst = game.join(rel);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            fs::copy(root.join(rel), dst).unwrap();
        }
        fs::write(game.join(ORDER), ORDERED).unwrap();
        assert!(pending(game));
        let mut doc = ORDERED.to_owned();
        let mut paths = Vec::new();
        let run = |doc: &mut String, paths: &mut Vec<String>| {
            stage(
                game,
                staging.path(),
                doc,
                paths,
                &Progress::default(),
                &AtomicBool::new(false),
            )
            .unwrap()
        };
        run(&mut doc, &mut paths);
        assert_eq!(paths.len(), 6);
        // The standalone import route and the Studio updater must agree.
        let standalone = tempfile::tempdir().unwrap();
        let dest = standalone.path();
        fs::create_dir_all(dest.join("mods/dt_tools")).unwrap();
        fs::write(
            dest.join("mods/dt_tools/mod.toml"),
            "id='dt_tools'\nname='Equipment Spawner'\nversion='1'\n",
        )
        .unwrap();
        fs::write(dest.join(ORDER), ORDERED).unwrap();
        let src = staging.path().join("mods").join(ID);
        assert_eq!(add_own_folder(dest, &src).unwrap(), ID);
        assert_eq!(changes(dest).unwrap(), Some(vec![]));
        let imported = fs::read_to_string(dest.join(ORDER)).unwrap();
        assert_eq!(imported.matches(ID).count(), 1);
        let zipped = root.join("dozer_boneyardxl.zip");
        if zipped.exists() {
            let player = tempfile::tempdir().unwrap();
            let game = player.path();
            fs::create_dir_all(game.join("mods/dt_tools")).unwrap();
            fs::copy(
                dest.join("mods/dt_tools/mod.toml"),
                game.join("mods/dt_tools/mod.toml"),
            )
            .unwrap();
            fs::write(game.join(ORDER), ORDERED).unwrap();
            assert_eq!(scan_mod_zip(game, &zipped).unwrap().len(), 1);
            install_mod_zip(game, &zipped, &Default::default()).unwrap();
            assert_eq!(changes(game).unwrap(), Some(vec![]));
            assert_eq!(
                fs::read_to_string(game.join(ORDER))
                    .unwrap()
                    .matches(ID)
                    .count(),
                1
            );
        }
        for rel in &paths {
            let dst = game.join(rel);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            fs::copy(staging.path().join(rel), dst).unwrap();
        }
        fs::write(game.join(ORDER), &doc).unwrap();
        assert!(!pending(game));
        paths.clear();
        run(&mut doc, &mut paths);
        assert!(paths.is_empty());
        fs::write(game.join(target("mod.toml")), "mine").unwrap();
        run(&mut doc, &mut paths);
        assert!(paths.is_empty());
    }
}
