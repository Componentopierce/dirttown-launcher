//! First run after a launcher-only update and the last step of normal mod setup.
//! Read only allowlisted members. Never execute the archive's scripts or launcher.
use super::{download, verified, Asset};
use crate::{core::*, machine_setups, workshop};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
mod boneyard;
mod high_pass;
mod vehicles;
pub(crate) mod bigger;
pub(crate) mod renewed;
pub(crate) mod steam_020;
pub(crate) mod visual;
mod paving;
mod soil;
mod stride;
mod xl;
const ARCHIVE: &str = "Machine-Art-1.5.74.zip";
const HASH: &str = "f8cbe40db3bf3ed31cf0e518a5e6ddefd9c059319a1b6b70bb7149526bd89111";
const V73: &str = "6e57756bf9813df51ef5b3cceef249f03e90eb300f627b675240602e4c0c029d";
const V72: &str = "06399ad7a299c1c0c232b5f655faa096124c62bebcdc28313ec47144efa7f362";
const V71: &str = "26617994699a4d60700948b85fd7054aeb75950aa35ce009ba41047a5c3c3c40";
const V69: &str = "e40906f12fb765cc6362881ebd069d2eeb0f66d18e23bccfadc431cfe8e76234";
const V68: &str = "c83089494b4d29d6835573134ee284df1a8390b9b1f3e6747043885f774710b9";
const V66: &str = "0de41e5a0c43dca2abfa35366a12fbba656d915bc3742ef3561647efef439846";
const V65: &str = "e7edcca61ddc82fc0b065128d983d64175f02c412d8cd63d12a82a540ec78c16";
const V64: &str = "3745889dff681e502d064a157876981065ad639f47fadccfe0c43ca01a8c2536";
const V63: &str = "e926da21d0e8d52d520c3c9209797516fe3e38f6f898d3c6799f1d2d5953bb19";
const V62: &str = "339215f0323479f571e093fe1aa0e86681f4c2e20da07c145365011528ad47bb";
const V61: &str = "9e284a570a632538169852681a0392014fe067333b4b85c1452e6cbe0e19b57d";
const V60: &str = "205403a61671854328b53d76e451eba0ac63207c7c816b2d2c394f0afc10cf23";
const V59: &str = "6abef7fcdcd3351f8fb62a5e4a8790abc6e06fa2de2e274e3743edd7c2329088";
const V58: &str = "96a394a868bd270f835db8a3aa037874eee6ef831a9db2a00f71d8a23dcce21d";
const V57: &str = "69759df6822fe3d9420c555c405166ee383de81eab121375194ac446885d4ad2";
const V56: &str = "aafbc1ded259ea352193f6870c94220e011435c98d66a8966810a74c6a69578e";
const V55: &str = "452c9ec5814d4464d2bf3d31c4986d4c2ebf11496dd7a0ec6eb0994319116f34";
const DRAFT56: &str = "404375ddb6dc5caa14e02d38ee6fb84e4a0ec04077ea0303fe5766756811cfb1";
const FLIGHT: &str = "6c3a044cd7398f24551991461e4645ae12ac7ab7d599f00fd32b55fc381874ab";
const V54: &str = "90c723a6facc61cb2f24212e92b8a28639225ffbc20063c485ce3c7b68f8f0c8";
const PRE_FLIGHT: &str = "d14f27deec34e44f2d1d9556c03911218402426702ce921ba0e9ea79ced53ea7";
const V53: &str = "f4f177c8113f21f9ce089077e04f12f181de71559aaa2031b4e246142cd6479c";
const MP2: &str = "f3ac5928021e2919a127174486434b84292f8c1353a289fd7fd7f7b27de82ff7";
const TOOLS_ARCHIVE: &str = "Equipment-Spawner-Tools-1.5.74.zip";
const TOOLS_HASH: &str = "a034fd04a7e98cd9452a543ea016e6e67571f983120da9f0cb14084f8f9a1d03";
const OLD: &str = "0d4d482c5d79a67f8fecbafef68e09468654bd272e40b8919e8bae728d0405ed";
const BETA: &str = "ab381a393f10e46ea074dd3841dbb18f059dee821273a525ef2a421d6a4fac9c";
const V84_LOADER: &str = "588e8cb6db2b3ebb01bc23af0f64ca98bea45fcc4429c25fe078a7e15dc5600b";
const V82_LOADER: &str = "b7d09ae6fd07504096e89cb7f6eca0060ea796bddb9fbf6d94e68dc64c2a5555";
const V81_LOADER: &str = "c07b4d2b07d46f0f38c224c6908d2131326c020f9552c0a58cc3bf90645915e5";
const LOADER: &str = "510359e9d954c5bab084f62acf2570da1ddff52889185f23ae2d05808e41d4c1";
const DLL_PATH: &str = "mods/dt_tools/dt_breaker_27366926.dll";
const RECORD: &str = "mods/.installed/dt_tools.toml";
const ORDER: &str = "mods/loadorder.toml";
fn err(e: impl std::fmt::Display) -> String {
    format!("Equipment Spawner: {e}")
}
const TIMBER: &str = include_str!("../timber.tsv");
const SAW_SETTINGS: &str = "dt_tools/dt_chainsaw.txt";

fn catalog_row(catalog: &'static str, path: &str) -> Option<&'static str> {
    catalog.lines().find(|row| row.rsplit_once('\t').is_some_and(|(_, p)| p == path))
}

pub(crate) fn timber_asset(path: &str) -> bool {
    catalog_row(TIMBER, path.strip_prefix("mods/").unwrap_or(path)).is_some()
}

pub(crate) fn timber_row(row: &str) -> Option<&'static str> {
    catalog_row(TIMBER, row.rsplit_once('\t')?.1)
}

fn timber_pending(game: &Path) -> bool {
    TIMBER.lines().any(|row| {
        let mut parts = row.split('\t');
        let digest = parts.next().unwrap();
        let size = parts.next().unwrap().parse::<u64>().unwrap();
        let rel = parts.next().unwrap();
        let path = game.join("mods").join(rel);
        if rel == SAW_SETTINGS {
            return !path.is_file();
        }
        !fs::metadata(&path).is_ok_and(|m| m.len() == size)
            || (rel.ends_with(".toml") && !sha_file(&path).is_ok_and(|h| h == digest))
    })
}

// Only replace the known stock assets. A player-edited settings file stays in place.
fn plan_timber(
    game: &Path,
    text: &str,
    changes: &mut Vec<(String, u64, &'static str)>,
) -> Res<String> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let files = doc.get_mut("file").and_then(|x| x.as_array_of_tables_mut())
        .ok_or("Missing Tools inventory")?;
    for row in TIMBER.lines() {
        let mut cols = row.split('\t');
        let hash = cols.next().unwrap();
        let size = cols.next().unwrap().parse::<u64>().unwrap();
        let rel = cols.next().unwrap();
        let path = rel.strip_prefix("dt_tools/").ok_or("Invalid chainsaw path")?;
        let old = catalog_row(include_str!("../official_1548.tsv"), rel)
            .and_then(|s| s.split_once('\t')).ok_or("Missing original chainsaw entry")?.0;
        let prior_box = |s: &str| rel == "dt_tools/machines/flatrack_chainsaw.toml" && s == "ec475998ce271dc2977709639cf54ed9e5b771963654f5b89a047f99c84f88bc";
        let dest = format!("mods/{rel}");
        let file = checked(game, &dest)?;
        let mut matches = files.iter_mut()
            .filter(|entry| entry.get("path").and_then(|p| p.as_str()) == Some(path));
        let item = matches.next().ok_or_else(|| format!("Missing {rel} in Tools. Run Set Up Mods."))?;
        if matches.next().is_some() || !item.get("sha256").and_then(|v| v.as_str())
            .is_some_and(|s| s == old || s == hash || prior_box(s)) {
            return Err(format!("Unexpected inventory entry for {rel}. Run Set Up Mods."));
        }
        let current = if file.exists() { Some(sha_file(&file)?) } else { None };
        if let Some(ref h) = current {
            if h != old && h != hash && !prior_box(h) {
                if rel == SAW_SETTINGS { continue; }
                return Err(format!("Custom {rel} left in place. Move it aside before retrying."));
            }
        }
        if current.as_deref() != Some(hash) {
            changes.push((dest, size, hash));
        }
        item["sha256"] = toml_edit::value(hash);
        item["size"] = toml_edit::value(size as i64);
    }
    Ok(doc.to_string())
}

#[test]
fn chainsaw_upgrade_preserves_settings_and_rejects_custom_art() {
    let root = tempfile::tempdir().unwrap();
    let mut text = String::new();
    for line in include_str!("../official_1548.tsv").lines().filter(|s| timber_row(s).is_some()) {
        let mut cols = line.split('\t');
        let hash = cols.next().unwrap();
        let size = cols.next().unwrap();
        let path = cols.next().unwrap().strip_prefix("dt_tools/").unwrap();
        text.push_str(&format!("[[file]]\npath='{path}'\nsha256='{hash}'\nsize={size}\n"));
    }
    let dir = root.path().join("mods/dt_tools");
    fs::create_dir_all(dir.join("machines")).unwrap();
    fs::write(dir.join("dt_chainsaw.txt"), "enabled = false").unwrap();
    let mut changes = Vec::new();
    let updated = plan_timber(root.path(), &text, &mut changes).unwrap();
    assert_eq!(changes.len(), 4);
    assert!(changes.iter().all(|(path, _, _)| timber_asset(path) && !path.ends_with(SAW_SETTINGS)));
    assert_eq!(plan_timber(root.path(), &updated, &mut Vec::new()).unwrap(), updated);
    fs::write(dir.join("machines/flatrack_chainsaw.mesh"), "custom").unwrap();
    assert!(plan_timber(root.path(), &text, &mut Vec::new()).is_err());
}

fn files() -> impl Iterator<Item = (String, u64, &'static str)> {
    include_str!("../spawner_studio.tsv")
        .lines()
        .chain([machine_setups::TOOLS])
        .map(|s| {
            let mut f = s.split('\t');
            let h = f.next().unwrap();
            let size = f.next().unwrap().parse().unwrap();
            let p = f.next().unwrap();
            (
                if p.starts_with("dt_tools/") {
                    format!("mods/{p}")
                } else {
                    p.into()
                },
                size,
                h,
            )
        })
}
fn checked(game: &Path, rel: &str) -> Res<PathBuf> {
    let mut p = game.to_owned();
    for part in rel.split('/') {
        p.push(part);
        match p.symlink_metadata() {
            Ok(_) if p == game.join(rel) && workshop::regular(&p, false).unwrap_or(false) => {}
            Ok(_) if p != game.join(rel) && plain_dir(&p) => {}
            Ok(_) => return Err(format!("Unsafe file or directory at {}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
    }
    Ok(p)
}
pub fn supported(game: &Path) -> bool {
    which_game(game).is_some_and(|g| matches!(g.build,27366926|27535554)) && game.join(RECORD).is_file()
}
pub fn pending(game: &Path) -> bool {
    supported(game)
        && ((which_game(game).is_some_and(|g|g.build==27535554) && (steam_020::pending(game) || visual::pending(game) || vehicles::pending(game) || bigger::pending(game) || renewed::pending(game))) || paving::pending(game)
            || stride::pending(game)
            || xl::pending(game)
            || boneyard::pending(game)
            // The 1.5.60 and 1.5.59 DLLs have the same byte length.
            || checked(game, RECORD).ok().and_then(|p| fs::read_to_string(p).ok())
                .is_some_and(|record| record.contains(V59) || record.contains(V60) || record.contains(V61) || record.contains(V62) || record.contains(V63) || record.contains(V64) || record.contains(V65) || record.contains(V66) || record.contains(V68) || record.contains(V69) || record.contains(V71) || record.contains(V72) || record.contains(V73))
            || timber_pending(game)
            || files().any(|(p, n, _)| !fs::metadata(game.join(p)).is_ok_and(|v| v.len() == n))
            || !fs::metadata(game.join("version.dll"))
                .is_ok_and(|v| v.len() == SIDELOADER.len() as u64))
}
fn archive(game: &Path, pr: &Progress, cancel: &AtomicBool, tools: bool) -> Res<PathBuf> {
    let (name, tag, size, hash) = if tools {
        (TOOLS_ARCHIVE, "v1.5.74", 63268455, TOOLS_HASH)
    } else {
        (ARCHIVE, "v1.5.74", 140719839, HASH)
    };
    cached(game,pr,cancel,name,tag,size,hash)
}
fn cached(game:&Path,pr:&Progress,cancel:&AtomicBool,name:&str,tag:&str,size:u64,hash:&str)->Res<PathBuf>{
    let asset = Asset {
        name: name.into(),
        size,
        sha256: Some(hash.into()),
        shared_base: false,
        url: format!(
            "https://github.com/Componentopierce/dirttown-launcher/releases/download/{tag}/{name}"
        ),
    };
    let cache = checked(game, &format!("Spawner backups/cache/{name}"))?;
    if verified(&cache, &asset) {
        return Ok(cache);
    }
    let local = super::exe_dir()?.join(name);
    if verified(&local, &asset) {
        return Ok(local);
    }
    fs::create_dir_all(cache.parent().unwrap()).map_err(err)?;
    if cache.exists() {
        let keep = tempfile::Builder::new()
            .prefix("incomplete-")
            .tempdir_in(cache.parent().unwrap())
            .map_err(err)?
            .keep();
        fs::rename(&cache, keep.join(name)).map_err(err)?;
    }
    download(&asset, &cache, pr, cancel)?;
    Ok(cache)
}
fn record(text: &str, old: &str, size: u64, hash: &str) -> Res<String> {
    let mut t = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let a = t
        .get_mut("file")
        .and_then(|x| x.as_array_of_tables_mut())
        .ok_or("Missing Tools inventory")?;
    let mut count = 0;
    for row in a
        .iter_mut()
        .filter(|v| v.get("path").and_then(|x| x.as_str()) == Some("dt_breaker_27366926.dll"))
    {
        if !row
            .get("sha256")
            .and_then(|x| x.as_str())
            .is_some_and(|s| s == old || s == hash)
        {
            return Err("Tools record differs. Run Set Up Mods.".into());
        }
        row["sha256"] = toml_edit::value(hash);
        row["size"] = toml_edit::value(size as i64);
        count += 1;
    }
    if count != 1 {
        return Err("Expected one installed Tools entry. Run Set Up Mods.".into());
    }
    Ok(t.to_string())
}
fn order(text: &str) -> Res<String> {
    let mut t = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let ids = files()
        .filter_map(|(p, _, _)| {
            p.strip_prefix("mods/")?
                .strip_suffix("/mod.toml")
                .map(str::to_string)
        })
        .collect::<Vec<_>>();
    if ids.len() != 6 {
        return Err("Incomplete Studio package".into());
    }
    let on = t
        .get_mut("order")
        .and_then(|x| x.as_array_mut())
        .ok_or("No load order")?;
    let ready = ["dt_tools", "machine_pbr", "d8t", "dozer_d8t_live_screen"]
        .iter()
        .all(|id| on.iter().any(|x| x.as_str() == Some(*id)));
    if !ready {
        // Preserve the player's choice to disable the parent machines.
        on.retain(|x| !ids.iter().any(|id| x.as_str() == Some(id)));
        if !t.contains_key("off") {
            t["off"] = toml_edit::value(toml_edit::Array::new());
        }
        let off = t["off"].as_array_mut().ok_or("Invalid off list")?;
        for id in &ids {
            if !off.iter().any(|v| v.as_str() == Some(id)) {
                off.push(id.as_str());
            }
        }
        return Ok(t.to_string());
    }
    for id in &ids {
        if !on.iter().any(|x| x.as_str() == Some(id)) {
            on.push(id.as_str());
        }
    }
    if let Some(off) = t.get_mut("off").and_then(|x| x.as_array_mut()) {
        off.retain(|x| !ids.iter().any(|id| x.as_str() == Some(id)));
    }
    Ok(t.to_string())
}
pub fn install(game: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    need_closed(game)?;
    if !supported(game) {
        return Err("Set up the official Tools on a supported Steam build first.".into());
    }
    let old = sha_file(&checked(game, DLL_PATH)?)?;
    let (_, size, hash) = files().last().unwrap();
    if ![OLD, BETA, MP2, V53, V54, V55, V56, V57, V58, V59, V60, V61, V62, V63, V64, V65, V66, V68, V69, V71, V72, V73, hash].contains(&old.as_str()) {
        return Err(
            "Custom Tools plugin preserved. Back it up and restore the official Tools plugin before updating."
                .into(),
        );
    }
    let loader = checked(game, "version.dll")?;
    let current = sha_bytes(SIDELOADER);
    if loader.exists() && ![LOADER, PRE_FLIGHT, FLIGHT, DRAFT56, "cfa1c4891ca657612d91f05c3b7ca1847722c81afe6d0587f2ec3e48283393fa", V81_LOADER, V82_LOADER, V84_LOADER, &current].contains(&sha_file(&loader)?.as_str()) {
        return Err("Unknown version.dll left in place. Use Set Up Mods first.".into());
    }
    let mut changes = Vec::new();
    for (rel, n, h) in files() {
        let path = checked(game, &rel)?;
        if path.exists()
            && rel != DLL_PATH
            && (fs::metadata(&path).map_err(err)?.len() != n || sha_file(&path)? != h)
        {
            return Err(format!(
                "Existing {rel} differs from the official package. Move it aside before retrying."
            ));
        }
        if !path.exists() || (rel == DLL_PATH && old != hash) {
            changes.push((rel, n, h))
        }
    }
    let updated = record(
        &fs::read_to_string(checked(game, RECORD)?).map_err(err)?,
        &old,
        size,
        hash,
    )?;
    let mut updated = plan_timber(game, &updated, &mut changes)?;
    let mut enabled = order(&fs::read_to_string(checked(game, ORDER)?).map_err(err)?)?;
    let paving_status = paving::plan(game, &mut enabled, &mut changes)?;
    let stage = tempfile::Builder::new()
        .prefix("studio-")
        .tempdir_in(game)
        .map_err(err)?;
    let mut paths = Vec::new();
    // Keep machine art independent from the versioned gameplay plugin.
    for tools in [false, true] {
        let mut batch = changes
            .iter()
            .filter(|(rel, _, _)| (rel == DLL_PATH || paving::asset(rel) || timber_asset(rel)) == tools)
            .cloned()
            .peekable();
        if batch.peek().is_none() {
            continue;
        }
        super::repair::cancelled(cancel)?;
        let z = archive(game, pr, cancel, tools)?;
        let mut zip = zip::ZipArchive::new(fs::File::open(z).map_err(err)?).map_err(err)?;
        for (rel, n, h) in batch {
            super::repair::cancelled(cancel)?;
            let dst = stage.path().join(&rel);
            fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
            let member = if paving::asset(&rel) || timber_asset(&rel) {
                rel.trim_start_matches("mods/").to_owned()
            } else if tools {
                "Tools.dll".to_owned()
            } else {
                rel.clone()
            };
            let mut f = zip.by_name(&member).map_err(err)?;
            if f.size() != n {
                return Err(err(&rel));
            }
            std::io::copy(&mut f, &mut fs::File::create(&dst).map_err(err)?).map_err(err)?;
            if sha_file(&dst)? != h {
                return Err(err(&rel));
            }
            paths.push(rel);
        }
    }
    let winter_status=if which_game(game).is_some_and(|g|g.build==27535554) {
        updated=steam_020::stage(game,stage.path(),&updated,&mut paths,pr,cancel)?;
        let winter=high_pass::stage(game,stage.path(),&mut enabled,&mut paths,pr,cancel)?;
        let looks=visual::stage(game,stage.path(),&mut paths,pr,cancel)?;
        let vehicles=vehicles::stage(game,stage.path(),&mut enabled,&mut paths,pr,cancel)?;
        let bigger=bigger::stage(game,stage.path(),&mut enabled,&mut paths,pr,cancel)?;
        let renewed=renewed::stage(game,stage.path(),&mut paths,pr,cancel)?;
        format!("{winter} {looks} {vehicles} {bigger} {renewed}")
    }else{String::new()};
    let xl_status = xl::stage(game, stage.path(), &mut enabled, &mut paths)?;
    super::repair::cancelled(cancel)?;
    let soil_status = soil::stage(game, stage.path(), &mut enabled, &mut paths)?;
    let stride_status = stride::stage(game, stage.path(), &mut enabled, &mut paths)?;
    let boneyard_status = boneyard::stage(game, stage.path(), &mut enabled, &mut paths)?;
    for (rel, bytes) in [
        (RECORD, updated.as_bytes()),
        (ORDER, enabled.as_bytes()),
        ("version.dll", SIDELOADER),
    ] {
        if fs::read(game.join(rel)).is_ok_and(|x| x == bytes) {
            continue;
        }
        let dst = stage.path().join(rel);
        fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
        fs::File::create(dst)
            .and_then(|mut f| f.write_all(bytes))
            .map_err(err)?;
        paths.push(rel.into());
    }
    if paths.is_empty() {
        if which_game(game).is_some_and(|g|g.build==27535554) {
            for (name,_,hash) in steam_020::PAYLOAD {
                if sha_file(&checked(game,&format!("mods/{name}"))?)?!=hash {
                    return Err(format!("Incomplete Steam 0.2.0 installation for {name}"));
                }
            }
        }
        machine_setups::check_kit(game)?;
        return Ok(format!("Equipment Spawner is current. {xl_status} {paving_status} {boneyard_status} {soil_status} {stride_status}"));
    }
    super::repair::cancelled(cancel)?;
    need_closed(game)?;
    checked(game, "Spawner backups/placeholder")?;
    let root = game.join("Spawner backups");
    fs::create_dir_all(&root).map_err(err)?;
    let backup = tempfile::Builder::new()
        .prefix("v1.5.78-")
        .tempdir_in(root)
        .map_err(err)?
        .keep();
    let mut applied = Vec::new();
    let result = (|| -> Res<()> {
        for rel in &paths {
            let dst = checked(game, rel)?;
            let saved = backup.join(rel);
            fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
            if dst.exists() {
                fs::create_dir_all(saved.parent().unwrap()).map_err(err)?;
                fs::rename(&dst, &saved).map_err(err)?;
            }
            applied.push((dst.clone(), saved));
            if !bigger::goes(rel) {
                fs::rename(stage.path().join(rel), dst).map_err(err)?;
            }
        }
        if which_game(game).is_some_and(|g|g.build==27535554) {
            for (name,_,hash) in steam_020::PAYLOAD {
                if sha_file(&checked(game,&format!("mods/{name}"))?)?!=hash {
                    return Err(format!("Incomplete Steam 0.2.0 installation for {name}"));
                }
            }
        }
        machine_setups::check_kit(game)?;
        Ok(())
    })();
    if let Err(e) = result {
        let mut failed = false;
        for (dst, saved) in applied.into_iter().rev() {
            if saved.exists() {
                failed |= fs::rename(saved, dst).is_err()
            } else if dst.exists() {
                failed |= fs::remove_file(dst).is_err()
            }
        }
        return Err(format!(
            "{e} Rollback {}. Backup: {}",
            if failed { "incomplete" } else { "complete" },
            backup.display()
        ));
    }
    Ok(format!(
        "Equipment Spawner installed. {winter_status} {xl_status} {paving_status} {boneyard_status} {soil_status} {stride_status} Backup: {}",
        backup.display()
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_54_preserves_other_inventory_entries() {
        let before = format!("[[file]]\npath='dt_breaker_27366926.dll'\nsize=63804416\nsha256='{V54}'\n[[file]]\npath='dt_spawner.toml'\nsize=24\nsha256='unchanged'\n");
        let (_, size, hash) = files().last().unwrap();
        assert_ne!(hash, V54);
        let updated = record(&before, V54, size, hash).unwrap();
        let parsed: toml::Table = updated.parse().unwrap();
        assert_eq!(parsed["file"][0]["sha256"].as_str(), Some(hash));
        assert_eq!(parsed["file"][1]["sha256"].as_str(), Some("unchanged"));
        assert_eq!(record(&updated, hash, size, hash).unwrap(), updated);
        assert!(files().all(|(path, _, _)| path == DLL_PATH ||
            matches!(path.rsplit('.').next(), Some("png" | "toml" | "dtenc" | "tsv"))));
    }
    #[test]
    fn mp2_tools_upgrade() {
        let txt =
            format!("[[file]]\npath='dt_breaker_27366926.dll'\nsize=63751680\nsha256='{MP2}'\n");
        let (path, size, hash) = files().last().unwrap();
        assert_eq!(path, DLL_PATH);
        assert_ne!(hash, MP2);
        let new = record(&txt, MP2, size, hash).unwrap();
        assert_eq!(record(&new, hash, size, hash).unwrap(), new);
        assert!(record(&txt, "unknown", size, hash).is_err());
    }
    #[test]
    fn studio_inventory_upgrade() {
        let txt = format!("[[file]]\npath='dt_breaker_27366926.dll'\nsize=8\nsha256='{OLD}'\n");
        let new = record(&txt, OLD, 123, "xyz").unwrap();
        let parsed: toml::Table = new.parse().unwrap();
        assert_eq!(parsed["file"][0]["size"].as_integer(), Some(123));
        assert_eq!(parsed["file"][0]["sha256"].as_str(), Some("xyz"));
        assert!(record(&txt.repeat(2), OLD, 123, "xyz").is_err());
    }
    #[test]
    fn studio_enabled_order() {
        let first =
            order("order=['dt_tools','machine_pbr','d8t','dozer_d8t_live_screen']").unwrap();
        assert_eq!(first, order(&first).unwrap());
        assert_eq!(
            first.parse::<toml::Table>().unwrap()["order"]
                .as_array()
                .unwrap()
                .len(),
            10
        );
    }
    #[test]
    fn studio_load_order_stable() {
        let first = order("order=['d8t','mine']\noff=['other']").unwrap();
        assert_eq!(first, order(&first).unwrap());
        assert!(first.contains("mine") && first.contains("other"));
    }
}
