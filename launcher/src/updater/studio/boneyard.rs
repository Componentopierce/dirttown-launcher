//! Built-in Boneyard XL for normal Equipment Spawner setup. The launcher
//! carries only the original surfaces, walk data, card and descriptor.
//! The local XL provides the transform table, rig and handling.
use super::*;
use std::io::Read;

const ID: &str = "dozer_boneyardxl";
const SURFACES: &[u8] = include_bytes!("../../../assets/xl/surfaces.zlib");
const FOOTPRINT: &[u8] = include_bytes!("../../../assets/xl/footprint.zlib");
const IMAGE: &[u8] = include_bytes!("../../../assets/xl/card.jpg");
const CARD: &str = include_str!("../../../assets/xl/machine.toml");
const NODES: usize = 336;
const TABLE_END: usize = 24 + NODES * 64;
const MESH_SIZE: usize = 35_983_704;
const EARLY_CARD: &str = "6026b2101175a2f5a4de137af82946c9ac0c24ac1a7c898858e91f73c47fc584";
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
        "6af5b240a5c59975bbd530acaf75f679df661ba763aca6ea22056e2bcb3e0c7a",
    ),
    (
        "machines/dozer_boneyardxl.mesh",
        "1bfec8e68c36471cf624aeb7da02e75762d854ccbc8cb11574084be81d333e9e",
    ),
    (
        "machines/dozer_boneyardxl.toml",
        "c84cb38d9b385949842e09dbf9788d4ba28d6531135816e8cdbf09aefa1f10cf",
    ),
    ("machines/dozer_boneyardxl_rig.toml", RIG_HASH),
    (
        "machines/dozer_boneyardxl.walk.toml",
        "4334e55c0fce936548b6860bfb3c7d205a73a41c96a9d757a0e2f9b10c886f67",
    ),
    (
        "ui/spawner/dozer_boneyardxl.jpg",
        "7908af0452eef1fb6f9be9b050ff2c2d67f451a4ee75e5952f1033ae0dfd7f52",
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
            // Only migrate byte-identical files from the original XL. A local edit
            // to any component leaves the entire machine alone.
            let official = match i {
                0 => matches!(got.as_str(), PREVIEW_CARD | EARLY_CARD | "f7540e73bd8a160005829c72e6bb9b167274a2de3b177ee80dc75eb08a27c36b"),
                1 => got == "0a230ffbf157e95df77f525e066ccd076dc5343ec8c2f829e536a525257d6907",
                4 => got == "cb746705cca12e69659d930d99cecc53f159dbbec343ecc01aee9eece8d38dcf",
                5 => got == "486688e887602dca30f0af8867cb2e2e6b479c99d1f1f0c07f6c119aa86694f3",
                _ => false,
            };
            if !official {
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
fn inflate(compressed: &[u8], length: usize) -> Res<Vec<u8>> {
    let mut data = Vec::with_capacity(length);
    flate2::read::ZlibDecoder::new(compressed)
        .take(length as u64 + 1)
        .read_to_end(&mut data)
        .map_err(err)?;
    if data.len() != length {
        return Err(err("Invalid embedded XL artwork"));
    }
    Ok(data)
}

fn mesh(base: &[u8]) -> Res<Vec<u8>> {
    let nodes = base.get(24..TABLE_END).ok_or("Incomplete Dozer XL")?;
    let mut out = Vec::with_capacity(MESH_SIZE);
    out.extend_from_slice(b"DIGM");
    // DIGM v2. Part, vertex and index counts describe the original artwork.
    for n in [2, NODES as u32, 170, 874_808, 2_866_038] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(nodes);
    out.extend_from_slice(&inflate(SURFACES, MESH_SIZE - TABLE_END)?);
    Ok(out)
}

fn assemble(game: &Path, stage: &Path) -> Res<[Vec<u8>; 6]> {
    let mesh = mesh(&fs::read(checked(game, XL)?).map_err(err)?)?;
    let from = if stage.join(TUNE).is_file() {
        stage
    } else {
        game
    };
    let tune = fs::read_to_string(checked(from, TUNE)?).map_err(err)?;
    let data = [
        CARD.replace("\r\n", "\n").into_bytes(),
        mesh,
        config(&tune),
        fs::read(checked(game, RIG)?).map_err(err)?,
        inflate(FOOTPRINT, 8258)?,
        IMAGE.to_vec(),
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
            let data = assemble(game, stage)?;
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
    fn embedded_art_needs_only_the_local_node_table() {
        let card = CARD.replace("\r\n", "\n");
        assert_eq!(sha_bytes(card.as_bytes()), OUTPUTS[0].1);
        assert_eq!(
            card.parse::<toml::Table>().unwrap()["id"].as_str(),
            Some(ID)
        );
        assert_eq!(sha_bytes(&inflate(FOOTPRINT, 8258).unwrap()), OUTPUTS[4].1);
        assert_eq!(sha_bytes(IMAGE), OUTPUTS[5].1);
        assert!(mesh(&[0; 24]).is_err());
        let mut base = vec![0; TABLE_END + 256];
        base[24..TABLE_END].fill(37);
        let built = mesh(&base).unwrap();
        assert_eq!(&built[24..TABLE_END], &base[24..TABLE_END]);
        assert_eq!(built.len(), MESH_SIZE);
        assert_eq!(
            sha_bytes(&built[TABLE_END..]),
            "56e573ecba1e037e75b3e188c77ba06337fe2a37ed85bf2f1c914068a70cab3b"
        );
    }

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
    #[ignore = "requires the three official local XL inputs under DT_XL_FIXTURE"]
    fn boneyard_local_upgrade() {
        let root = PathBuf::from(std::env::var_os("DT_XL_FIXTURE").unwrap());
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path();
        let staging = tempfile::tempdir().unwrap();
        for rel in [XL, RIG, TUNE] {
            let dst = game.join(rel);
            fs::create_dir_all(dst.parent().unwrap()).unwrap();
            fs::copy(root.join(rel), dst).unwrap();
        }
        fs::write(game.join(ORDER), ORDERED).unwrap();
        assert!(pending(game));
        let mut doc = ORDERED.to_owned();
        let mut paths = Vec::new();
        let run = |doc: &mut String, paths: &mut Vec<String>| {
            stage(game, staging.path(), doc, paths).unwrap()
        };
        run(&mut doc, &mut paths);
        assert_eq!(paths.len(), 6);
        assert!(!game.join("Spawner backups/cache").exists());
        assert_eq!(doc.matches(ID).count(), 1);
        // A fresh install may have only the staged Six Speed config.
        let staged_tune = staging.path().join(TUNE);
        fs::create_dir_all(staged_tune.parent().unwrap()).unwrap();
        fs::rename(game.join(TUNE), &staged_tune).unwrap();
        assert!(compatible(game, Some(staging.path())).unwrap());
        assert!(!compatible(game, None).unwrap());
        let built = assemble(game, staging.path()).unwrap();
        for ((rel, _), bytes) in OUTPUTS.iter().zip(&built) {
            assert_eq!(&fs::read(staging.path().join(target(rel))).unwrap(), bytes);
        }
        fs::rename(staged_tune, game.join(TUNE)).unwrap();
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
