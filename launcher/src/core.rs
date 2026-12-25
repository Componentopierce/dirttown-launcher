//! Everything the launcher does to files, with no window: finding the game, the build check, the sideloader, the mod
//! list and load order, share packs (.dtpack), restoring stock. The window (gui.rs) and the command line (main.rs)
//! both call into here. Nothing in this file opens a network connection (updater.rs and servers.rs do). 2026-11-25, game build 26690600.
//! 2026-12-04: two games are known, the demo (build 26690600) and the full game (build 27140130), in the table GAMES.
//! Which one a folder holds is worked out from the exe's SHA-256 (its size, steam_appid.txt and the folder's name are
//! the quick look before the hash, and the guess when the exe is no stock exe). On the full game the launcher writes
//! version.dll, the mods folder and its own settings, and never dirttown.exe or data.pack.
//!
//! A game folder under the sideloader:
//!   version.dll               the sideloader (built from loader/, carried inside this exe)
//!   mods\<id>\mod.toml ...    one folder a mod, its files laid out as the game's data tree
//!   mods\loadorder.toml       order = [...] (what loads, later wins), off = [...]
//!   mods\.installed\<id>.toml the file list of a mod that came from a pack (the sideloader checks it at start)
//!   mods\last_start.toml      written by the sideloader: what the last start loaded and what went wrong
//! A share pack is a zip: pack.toml (manifest: game build, mods, every file's size and SHA-256) and mods/<id>/...

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub type Res<T> = Result<T, String>;

/// One stock build of one game (2026-12-04). A pack records these values; the sideloader carries the two hashes.
#[derive(Debug)]
pub struct KnownGame {
    /// Steam's name for it, its folder under steamapps\common, and the name a pack records
    pub name: &'static str,
    pub app_id: u32,
    pub build: u64,
    pub exe_sha256: &'static str,
    pub pack_sha256: &'static str,
    pub exe_size: u64,
    pub pack_size: u64,
    /// The older installer route (exe patched on disk, data.pack rebuilt, .orig backups, dt_breaker.dll beside the
    /// exe) only ever existed here: Restore puts the .orig files back. false: the launcher never writes dirttown.exe
    /// or data.pack, and nothing beside the exe but version.dll.
    pub installer_route: bool,
    /// The game can dial `+connect host:port` (the demo's own TCP + UDP transport, opened by the `coop` patch group):
    /// what a dtserver join needs. The full game's exe imports no winsock: it hosts and joins through Steam only.
    pub dtserver_join: bool,
}
pub static FULL: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27140130, // exe 0.1.0-32f1c090b71d, installed 2026-12-04
    exe_sha256: "2c00bcf74f0c00ba3afa26fb5290cf8ffe9e77e64d12885ad0e3b2d5cff731ee",
    pack_sha256: "50aa0cd265220977800b8cd3fd660cb6b15089bda5784a34d8408dbcf21456c7",
    exe_size: 31_878_144,
    pack_size: 297_636_888,
    installer_route: false,
    dtserver_join: false,
};
/// The full game's Steam staging branch (2026-12-06; the same app and folder as the public build). The sideloader
/// loads data mods and the exe patch groups on it; its code features and the plug-in are not ported yet.
pub static STAGING: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27184849, // Steam staging branch, build of 2026-12-06 10:30; the public branch too since 2026-12-07
    exe_sha256: "7de2c8575898322ab337147cba25dfff372b83295862123b93fe945a0c8ca140",
    pack_sha256: "0646eafd932afa9cebf4f38b8f9bfad05d5a93ff68cb1c0d64356f3f862b1163",
    exe_size: 32_428_544,
    pack_size: 304_134_112,
    installer_route: false,
    dtserver_join: false,
};
/// The staging branch's build of 2026-12-07 ("staging2", Steam build 27212622): data mods, the exe patch groups and the
/// players8 join patch are ported; the code features and the plug-in are not yet.
pub static STAGING2: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27212622,
    exe_sha256: "8c925a20d58b20dcbc3f771c275141bb1bd112b61261dfa49f98cb25d0f28d42",
    pack_sha256: "2a305a1b52d3c6da179f7385dc9b305799092a623e41bba3d51c8dc5736c21c0",
    exe_size: 32_177_152,
    pack_size: 305_970_704,
    installer_route: false,
    dtserver_join: false,
};
/// Steam Windows staging 27236198, identified by its exact executable and data pack.
pub static STAGING3: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27236198,
    exe_sha256: "180d7ec06ff178c2ae2adbf7dee3d6d5cfc2d6e60701e0561c5132ae6148423e",
    pack_sha256: "051e4451709bab3503d8f5ec7aab6e67b959356e4a8f094b1e88c71ec9154325",
    exe_size: 32_364_032,
    pack_size: 308_876_859,
    installer_route: false,
    dtserver_join: false,
};
/// Steam Windows staging 27267753 (48a77946f76f).
pub static STAGING4: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27267753,
    exe_sha256: "bde071012dc9fd1dff41ebf5cc85c10862aa9f9600db3478d3d045487915f16f",
    pack_sha256: "624607ffe89a395dcea25eacc10a2a762266a470a9aa474123cdaf98152a0fbf",
    exe_size: 32_450_048,
    pack_size: 308_903_675,
    installer_route: false,
    dtserver_join: false,
};
/// Steam's public build of 2026-12-10 (27290801), ported from staging 27267753: data mods, exe patch groups and the
/// plug-in (dt_breaker_27290801.dll).
pub static PUBLIC2: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27290801,
    exe_sha256: "669f09a3627b38e7ca06119b6f39a6220142ea0dd7d417cf2765d531291c73e1",
    pack_sha256: "5e8abf264947f3e25e741cf5937c1a087e21cb69e4c560aa150173dbacf9fe28",
    exe_size: 32_745_472,
    pack_size: 308_908_078,
    installer_route: false,
    dtserver_join: false,
};
/// Public Windows build released 2026-12-13.
pub static PUBLIC3: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27345207,
    exe_sha256: "7591b6ba38a780c349a2e4f73e5a85c415ec5369a78e1aa24fbd988fd9fdc481",
    pack_sha256: "fb4889ebe7fee6e00262a4397a6eb68be55145b8521cc0fb69ba5d9d5798359c",
    exe_size: 33_298_944,
    pack_size: 308_951_859,
    installer_route: false,
    dtserver_join: false,
};
pub static PUBLIC4: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27366926,
    exe_sha256: "c8569b9d05f75550d7adc4ef868e2826fe792bcf194290c20979ca76e01acf35",
    pack_sha256: "fe1d13fd40eba34f324d5a571d3856a35e6f75bfa8083e9235ca8c1be89ce6aa",
    exe_size: 33303552,
    pack_size: 308961907,
    installer_route: false,
    dtserver_join: false,
};
pub static PUBLIC5: KnownGame = KnownGame {
    name: "Dirt Town",
    app_id: 5275590,
    build: 27535554,
    exe_sha256: "9f02cd8c62056b51927afb3ed1f094f2ffa8d0e5589c74083d604a2231cc906c",
    pack_sha256: "3827dc4bd9906fdae0b8ac4317e82b9d4ef337016a0ad54e84db0d22aead9cb4",
    exe_size: 34397464,
    pack_size: 309799262,
    installer_route: false,
    dtserver_join: false,
};
pub static DEMO: KnownGame = KnownGame {
    name: "Dirt Town Demo",
    app_id: 5471710,
    build: 26690600,
    exe_sha256: "d8fddd701778b9c4e19ffeedc68243d49bac983c87e6900cc6d14f6997c0e898",
    pack_sha256: "11cfc6ea042f327f3a6819517c9075ee4dadd209e1347dfc11dd96213f694264",
    exe_size: 24_559_104,
    pack_size: 190_849_807,
    installer_route: true,
    dtserver_join: true,
};
/// The games this launcher knows, the preferred one first: when Steam has both, the full game is taken unless
/// --game or the saved setting names the other.
pub static GAMES: [&KnownGame; 10] = [&FULL, &PUBLIC5, &PUBLIC4, &PUBLIC3, &PUBLIC2, &STAGING, &STAGING2, &STAGING3, &STAGING4, &DEMO];
/// Builds of one game whose mods are the same files: a pack made on one of them imports on the other (2026-12-06,
/// the full game's public and staging branches; the sideloader ports the exe side per build).
pub const FAMILIES: [&[u64]; 1] = [&[27140130, 27184849, 27212622, 27290801, 27345207, 27366926, 27535554]];
pub fn same_family(a: u64, b: u64) -> bool {
    a == b || FAMILIES.iter().any(|f| f.contains(&a) && f.contains(&b))
}
/// "26690600 and 27140130", for messages.
pub fn known_builds() -> String {
    let mut b: Vec<u64> = GAMES.iter().map(|g| g.build).collect();
    b.sort();
    b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" and ")
}

pub const EXE: &str = "dirttown.exe";
pub const PACK: &str = "data.pack";
pub const DLL: &str = "version.dll";
pub const PACK_FORMAT: u32 = 1;
/// A locked pack (2026-12-06): each mod's game files are in one encrypted container, mods/<id>/mod.dtenc (the
/// dtcrypt crate); mod.toml, preview.png and plug-in DLLs stay plain. Made and read only by an official build, which
/// carries the pack master key.
pub const PACK_FORMAT_LOCKED: u32 = 2;
/// The About lines (side bar; `--help` on the command line).
/// Who made the launcher (1.5.13, the user's wish): a small line on the start page and in the About lines.
pub const MADE_BY: &str = "Made by mrniceguy";
pub const ABOUT_SHORT: &str = "Code: MIT licence. Mods: all rights reserved, no re-upload to the Workshop or elsewhere.";
pub const ABOUT_LICENCE: &str = "The launcher and sideloader source code is open source under the MIT licence (LICENSE in the GitHub repository). The mod packs and everything in them (maps, models, textures, shaders, sounds, plug-ins) are all rights reserved: play them through the launcher, but do not extract, copy or re-upload them to the Steam Workshop or anywhere else. Some mods are converted from other people's work; the Library shows each one's source.";
pub const ABOUT_BUILD: &str = if dtcrypt::HAVE_KEY { "official build: opens protected packs" } else { "public source build: plain mods only, protected packs need the official launcher" };
/// Set: export writes a plain (format 1) pack even when this build could lock it. Default: an official build locks.
pub static EXPORT_PLAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether an export now makes a locked pack.
pub fn export_locks() -> bool {
    crate::locked::have_key() && !EXPORT_PLAIN.load(Ordering::Relaxed)
}
pub const PACK_EXT: &str = "dtpack";
/// The base pack's extension (1.4.1 split packs: models, maps and sounds, about 1.5 GB, uploaded only when they
/// change). Launchers up to 1.4.0 look for .dtpack alone, so they never pick it up.
pub const BASE_EXT: &str = "dtbase";
pub const PUBLIC_PACK_EXT: &str = "dtpublic";
pub const PUBLIC36_PACK_EXT: &str = "dtpublic36";
pub const PACK_EXTENSIONS: [&str; 4] = [PACK_EXT, BASE_EXT, PUBLIC_PACK_EXT, PUBLIC36_PACK_EXT];

// Public packs share the older family build in pack.toml. The plug-in list tells us
// whether the Tools in that pack actually support the December 13 game.
const PUBLIC3_DLL: &str = "dt_breaker_27345207.dll";
const PUBLIC5_DLL: &str = "dt_breaker_27535554.dll";
const PUBLIC4_DLL: &str = "dt_breaker_27366926.dll";
pub(crate) fn public_dll(st: &GameState) -> &'static str {
    if st.stock_game().is_some_and(|g| g.build==PUBLIC5.build) { PUBLIC5_DLL } else if st.stock_game().is_some_and(|g| g.build==PUBLIC4.build) { PUBLIC4_DLL } else { PUBLIC3_DLL }
}
pub(crate) fn is_public3(st: &GameState) -> bool {
    st.stock_game().is_some_and(|g| g.build == PUBLIC3.build || g.build == PUBLIC4.build || g.build == PUBLIC5.build)
}

pub fn public_tools_missing(game: &Path, st: &GameState) -> bool {
    if !is_public3(st) { return false; }
    let dir = game.join("mods/dt_tools");
    !fs::metadata(dir.join(public_dll(st))).is_ok_and(|m| m.is_file() && m.len() > 0)
        || !read_card(&dir, "dt_tools").plugins.iter().any(|p| p == public_dll(st))
}

fn public_tools_fit(st:&GameState, m: &PackManifest) -> bool {
    // The pinned 1.5.48 parent kit is followed by the build-specific Studio overlay.
    // Accept only its original card and Tools binary for this setup path.
    #[cfg(feature="spawner-studio")]
    if st.stock_game().is_some_and(|g|g.build==PUBLIC5.build) && m.name=="Dirt Town 1.5.48 public game update"
        && m.mods.iter().any(|md| md.id=="dt_tools" && md.plugins.iter().any(|p|p==PUBLIC4_DLL)
        && md.files.iter().any(|f|f.path=="mod.toml" && f.sha256==crate::updater::studio::steam_020::BASE_CARD)
        && md.files.iter().any(|f|f.path==PUBLIC4_DLL && f.sha256=="0d4d482c5d79a67f8fecbafef68e09468654bd272e40b8919e8bae728d0405ed")) {
        return true;
    }
    m.mods.iter().any(|md| md.id == "dt_tools" && md.plugins.iter().any(|p| p == public_dll(st))
        && md.files.iter().any(|f| f.path == public_dll(st) && f.size > 0))
}

fn check_tools_version(game: &Path, st: &GameState, set: &[(PathBuf, PackManifest)]) -> Res<()> {
    if !is_public3(st) { return Ok(()); }
    let Some(tools) = set.iter().filter(|(_, m)| official(m)).flat_map(|(_, m)| &m.mods)
        .find(|md| md.id == "dt_tools") else { return Ok(()) };
    let installed = read_card(&game.join("mods/dt_tools"), "dt_tools").version;
    if let Some(v) = crate::updater::parse_version(&installed) {
        if crate::updater::parse_version(&tools.version).map_or(true, |candidate| candidate < v) {
            return Err(format!("Keeping installed Tools {installed}. This pack has Tools {}. Get a matching or newer Tools pack before setup.", tools.version));
        }
    }
    Ok(())
}
pub(crate) fn public_tools_update(m: &PackManifest) -> bool {
    m.game.app_id == FULL.app_id && same_family(m.game.build, FULL.build)
        && m.name.strip_prefix("Dirt Town ").and_then(|name| name.strip_suffix(" public game update"))
            .is_some_and(|version| version.split('.').count() == 3 && version.split('.').all(|part| part.parse::<u32>().is_ok()))
}

/// A release pack's kind (1.4.1): the base pack (.dtbase), the tools pack (a .dtpack whose name says "tools":
/// dt_tools, settings, small config mods) or a classic full pack (any other .dtpack: everything in one).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PackKind {
    Base,
    Tools,
    Full,
}
pub fn pack_kind(path: &Path, m: &PackManifest) -> PackKind {
    if path.extension().map_or(false, |x| x.eq_ignore_ascii_case(BASE_EXT)) {
        PackKind::Base
    } else if public_tools_update(m) || m.name.to_ascii_lowercase().contains("tools") {
        PackKind::Tools
    } else {
        PackKind::Full
    }
}

/// Rows (the load order) with the mods `order` names put in that order, in the places those mods hold now; every
/// other mod (the player's own) keeps its place, and my_spawns stays last. Two players who imported the same
/// release then load its mods in one order, whatever they had installed before.
pub fn in_release_order(rows: Vec<(String, bool)>, order: &[String]) -> Vec<(String, bool)> {
    let wanted: Vec<&String> = order.iter().filter(|id| rows.iter().any(|r| &r.0 == *id)).collect();
    let mut next = wanted.iter();
    let mut out: Vec<(String, bool)> = rows.iter().map(|r| {
        if order.contains(&r.0) {
            let id = next.next().expect("as many slots as release mods");
            let on = rows.iter().find(|x| &x.0 == *id).map_or(true, |x| x.1);
            ((*id).clone(), on)
        } else {
            r.clone()
        }
    }).collect();
    if let Some(i) = out.iter().position(|r| r.0 == crate::spawns::SPAWN_MOD) {
        let s = out.remove(i);
        out.push(s);
    }
    out
}
/// The load order of a release set: its packs' orders one after another, a mod named twice where it comes first.
pub fn set_order(set: &[(PathBuf, PackManifest)]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for (_, m) in set {
        for id in m.setup_order() {
            if !v.contains(id) {
                v.push(id.clone());
            }
        }
    }
    v
}
/// Library, RESET TO RELEASE ORDER: the release set beside the launcher's order, the player's own mods where they are.
pub fn reset_release_order(game: &Path, st: &GameState) -> Res<String> {
    if let Some(e) = unsupported_build(st) {
        return Err(e);
    }
    reset_order_to(game, &release_set(st))
}
fn reset_order_to(game: &Path, set: &[(PathBuf, PackManifest)]) -> Res<String> {
    let order = set_order(set);
    if order.is_empty() {
        return Err("No release pack is beside the launcher to take the order from.".into());
    }
    let rows: Vec<(String, bool)> = list_mods(game).into_iter().map(|m| (m.id, m.on)).collect();
    save_order(game, &in_release_order(rows, &order))?;
    Ok("The mods are in the release's order again (your own mods stay where they were).".into())
}

/// The packs SET UP MODS installs, in order, from `packs` (beside the launcher, read): the newest base pack and the
/// newest .dtpack (a release one before any other) that fit the game. A full pack at least as new as the base stands
/// alone; otherwise the base goes in first, and a full pack older than the base before it, so the newer files win.
pub fn release_set_from(packs: &[(PathBuf, PackManifest)], st: &GameState) -> Vec<(PathBuf, PackManifest)> {
    let fits: Vec<&(PathBuf, PackManifest)> = packs.iter().filter(|(_, m)| pack_fits(m, st).is_ok()).collect();
    let dt = fits.iter().filter(|(p, m)| pack_kind(p, m) != PackKind::Base)
        .max_by_key(|(_, m)| (is_release(m) || public_tools_update(m), m.made_unix)).copied();
    let base = if let Some((_, tools)) = dt.filter(|(_, m)| staging_tools_needs_base(m)) {
        packs.iter().find(|(p, m)| is_shared_staging_base(p, m, tools, st))
    } else {
        fits.iter().filter(|(p, m)| pack_kind(p, m) == PackKind::Base).max_by_key(|(_, m)| m.made_unix).copied()
    };
    match (base, dt) {
        (None, None) => Vec::new(),
        // A base alone would make cleanup treat all the installed Tools as leftovers.
        (Some(b), None) if is_public3(st) && official(&b.1) => Vec::new(),
        (Some(b), None) => vec![b.clone()],
        (None, Some(d)) => vec![d.clone()],
        (Some(b), Some(d)) => {
            if pack_kind(&d.0, &d.1) == PackKind::Full {
                if d.1.made_unix >= b.1.made_unix { vec![d.clone()] } else { vec![d.clone(), b.clone()] }
            } else {
                vec![b.clone(), d.clone()]
            }
        }
    }
}
pub(crate) fn staging_tools_needs_base(tools: &PackManifest) -> bool {
    tools.game.build == STAGING4.build
        && tools.game.app_id == STAGING4.app_id
        && tools.name.starts_with(RELEASE_NAME)
        && tools.name.to_ascii_lowercase().contains("tools")
        && tools.base_manifest_sha256.len() == 64
        && tools.base_manifest_sha256.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_shared_staging_base(path: &Path, base: &PackManifest, tools: &PackManifest, st: &GameState) -> bool {
    st.stock_game().is_some_and(|g| g.build == STAGING4.build)
        && staging_tools_needs_base(tools)
        && pack_fits(tools, st).is_ok()
        && pack_kind(path, base) == PackKind::Base
        && is_release(base)
        && base.game.app_id == FULL.app_id
        && same_family(base.game.build, FULL.build)
        && base.manifest_sha256 == tools.base_manifest_sha256
}

/// A public base is usable on staging only with the matching ported Tools package.
pub fn validate_setup_pack(path: &Path, manifest: &PackManifest, st: &GameState, set: &[(PathBuf, PackManifest)]) -> Res<()> {
    match pack_fits(manifest, st) {
        Err(_) if set.iter().any(|(_, tools)| is_shared_staging_base(path, manifest, tools, st)) => Ok(()),
        result => result,
    }
}

/// The same from the packs beside the launcher now.
pub fn release_set(st: &GameState) -> Vec<(PathBuf, PackManifest)> {
    let packs: Vec<(PathBuf, PackManifest)> = bundled_packs().into_iter().filter_map(|p| read_pack(&p).ok().map(|m| (p, m))).collect();
    release_set_from(&packs, st)
}
/// A tools pack is here without its base pack: SET UP MODS fetches the base first (a zip from 1.4.2 on holds the
/// launcher and the tools pack only).
pub fn base_needed_in(set: &[(PathBuf, PackManifest)]) -> bool {
    set.iter().any(|(p, m)| pack_kind(p, m) == PackKind::Tools) && !set.iter().any(|(p, m)| pack_kind(p, m) == PackKind::Base)
}
/// A release base pack's name ("Dirt Town mods (full game), base 1.4.5").
pub(crate) fn is_base_pack_name(name: &str) -> bool {
    name.starts_with(RELEASE_NAME) && name.to_ascii_lowercase().contains(", base ")
}
/// A release base pack's mods are installed (1.5.25): at least one mod folder whose file list in mods\.installed
/// names a base pack, as Packs > IMPORT A PACK leaves it. Its file need not be beside the launcher then.
pub fn base_installed(mods: &Path) -> bool {
    fs::read_dir(mods.join(".installed")).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(id) = name.strip_suffix(".toml") else { return false };
        valid_id(id) && mods.join(id).join("mod.toml").is_file() && installed_from(mods, id).is_some_and(|n| is_base_pack_name(&n))
    })
}
/// The set needs a base pack that is neither beside the launcher nor installed.
pub fn base_missing(game: &Path, set: &[(PathBuf, PackManifest)]) -> bool {
    base_needed_in(set) && !base_installed(&game.join("mods"))
}
/// A base pack file a player put somewhere else (1.5.25: the game folder, Downloads): `dirttown_base_*.dtbase` files
/// directly in `dirs`. With `want` (the release's base asset: name and size) only that file at that size counts;
/// without it, any such file whose pack.toml reads as a base pack. Newest name first.
pub fn found_bases(dirs: &[PathBuf], want: Option<(&str, u64)>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for d in dirs {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.starts_with("dirttown_base_") || !name.ends_with(&format!(".{BASE_EXT}")) || out.contains(&p) {
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let ok = match want {
                Some((n, size)) => name.eq_ignore_ascii_case(n) && meta.len() == size,
                None => read_pack(&p).is_ok_and(|m| pack_kind(&p, &m) == PackKind::Base && is_base_pack_name(&m.name)),
            };
            if ok {
                out.push(p);
            }
        }
    }
    out.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    out
}
/// The release's base pack is not installed at the release's version (1.4.2): it is not beside the launcher (an old
/// launcher's UPDATE fetched only the tools pack), or one of its mods is missing or came from another pack.
pub fn base_out_of_date(game: &Path, set: &[(PathBuf, PackManifest)]) -> bool {
    let mods = game.join("mods");
    base_needed_in(set) || set.iter().filter(|(p, m)| pack_kind(p, m) == PackKind::Base)
        .any(|(_, m)| m.mods.iter().any(|x| installed_from(&mods, &x.id).as_deref() != Some(m.name.as_str())))
}

/// The sideloader this launcher installs, carried inside the exe. build.rs picks the file: DT_SIDELOADER_DLL if set,
/// else loader/ built with `cargo build --release --target-dir target_sideload`.
pub static SIDELOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/version.dll"));
pub const SIDELOADER_VERSION: &str = env!("DT_SIDELOADER_VERSION_BUILT");
/// Text every build of the sideloader carries (its first log line).
const MARK: &[u8] = b"Dirt Town mod loader";

fn holds(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}
/// Whether the carried sideloader knows a build: it checks the exe and the pack against SHA-256 text it holds, so a
/// DLL that knows a build has both of that build's hashes in its bytes (the demo-only 2.0.0 has the demo's two, the
/// ported one has all four; checked on both files 2026-12-04). On a build it does not know it does nothing.
fn sideloader_supports(bytes: &[u8], game: &KnownGame) -> bool {
    holds(bytes, game.exe_sha256.as_bytes()) && holds(bytes, game.pack_sha256.as_bytes())
}

// A plain launcher can use an installed sideloader that recognizes the stock
// game. Keep it so installing a plain update cannot disable protected mods.
fn keep_installed_sideloader(bytes: &[u8], game: Option<&KnownGame>) -> bool {
    !dtcrypt::HAVE_KEY
        && bytes.starts_with(b"MZ")
        && holds(bytes, MARK)
        && game.is_some_and(|g| sideloader_supports(bytes, g))
}

pub fn sideloader_knows(g: &KnownGame) -> bool {
    static KNOWS: std::sync::OnceLock<Vec<bool>> = std::sync::OnceLock::new();
    let v = KNOWS.get_or_init(|| GAMES.iter().map(|k| sideloader_supports(SIDELOADER, k)).collect());
    GAMES.iter().position(|k| k.build == g.build).map_or(false, |i| v[i])
}
/// "sideloader 2.0.0, knows build 26690600 and 27140130"
pub fn sideloader_line() -> String {
    let mut b: Vec<u64> = GAMES.iter().filter(|g| sideloader_knows(g)).map(|g| g.build).collect();
    b.sort();
    format!("sideloader {SIDELOADER_VERSION}, {} bytes, knows build {}", SIDELOADER.len(), if b.is_empty() { "NONE of this launcher's".to_string() } else { b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" and ") })
}

/// Files the older installer route leaves beside the exe (dt_breaker.dll and its settings and sounds). Demo only.
pub const OLD_ROUTE_FILES: [&str; 6] = ["dt_breaker.dll", "dt_breaker.wav", "dt_blower.toml", "dt_blower_run.wav", "dt_blower_snow.wav", "dt_wings.toml"];
/// Files the sideloader and its code features write in the game's folder.
pub const OUR_LOGS: [&str; 4] = ["dirttown_loader.log", "dt_scraper.log", "dt_blower.log", "dt_wings.log"];

pub(crate) fn e<T: std::fmt::Display>(what: &str) -> impl Fn(T) -> String + '_ {
    move |err| format!("{what}: {err}")
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn sha_bytes(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}
pub fn sha_file(p: &Path) -> Res<String> {
    let mut f = File::open(p).map_err(e(&p.display().to_string()))?;
    let mut h = Sha256::new();
    io::copy(&mut f, &mut h).map_err(e("reading"))?;
    Ok(hex(&h.finalize()))
}

/// Progress of a long job, read by the window while a worker thread runs it.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub what: Mutex<String>,
}
impl Progress {
    pub fn say(&self, s: &str) {
        if let Ok(mut g) = self.what.lock() {
            *g = s.to_string();
        }
    }
}

// ------------------------------------------------------------------ finding the game
#[cfg(windows)]
fn steam_roots() -> Vec<PathBuf> {
    use winreg::enums::*;
    // for tests on scratch folders: one made-up Steam folder in place of the registry's
    if let Some(p) = std::env::var_os("DT_LAUNCHER_STEAM_ROOT") {
        return vec![PathBuf::from(p)];
    }
    let mut v = Vec::new();
    for (hive, key, val) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Ok(k) = winreg::RegKey::predef(hive).open_subkey(key) {
            if let Ok(s) = k.get_value::<String, _>(val) {
                v.push(PathBuf::from(s.replace('/', "\\")));
            }
        }
    }
    v.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    v
}
#[cfg(not(windows))]
fn steam_roots() -> Vec<PathBuf> {
    Vec::new()
}

/// The value of the first `"key"  "value"` line of one of Steam's text files (libraryfolders.vdf, appmanifest_*.acf).
fn vdf_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        // 		"path"		"D:\\SteamLibrary"
        let q: Vec<&str> = line.split('"').collect();
        (q.len() >= 4 && q[1].eq_ignore_ascii_case(key)).then(|| q[3].replace("\\\\", "\\"))
    })
}
fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().trim_end_matches(['\\', '/']).eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

/// A game folder found in one of Steam's library folders.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    /// which game Steam installed there (by its app id's manifest, or by the folder's name): not hashed yet
    pub game: &'static KnownGame,
    /// Steam's appmanifest_<app id>.acf names this folder (false: only the folder is there)
    pub manifest: bool,
    /// the build Steam says is installed (appmanifest "buildid")
    pub steam_build: Option<u64>,
}

/// Every known game Steam's library folders hold, the preferred first: the full game before the demo, a folder
/// Steam's manifest names before one that is only there. Read only: libraryfolders.vdf, the manifests, the folders.
pub fn find_games() -> Vec<Found> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let mut add = vec![root.clone()];
        if let Ok(t) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
            for line in t.lines() {
                if let Some(p) = vdf_value(line, "path") {
                    add.push(PathBuf::from(p));
                }
            }
        }
        for l in add {
            if !libs.iter().any(|o| same_path(o, &l)) {
                libs.push(l);
            }
        }
    }
    let mut out: Vec<Found> = Vec::new();
    for g in GAMES {
        for l in &libs {
            let apps = l.join("steamapps");
            let acf = fs::read_to_string(apps.join(format!("appmanifest_{}.acf", g.app_id))).ok();
            let dir = acf.as_deref().and_then(|t| vdf_value(t, "installdir")).unwrap_or_else(|| g.name.to_string());
            let p = apps.join("common").join(dir);
            if p.join(EXE).is_file() && !out.iter().any(|o| same_path(&o.path, &p)) {
                let steam_build = acf.as_deref().and_then(|t| vdf_value(t, "buildid")).and_then(|b| b.parse().ok());
                out.push(Found { path: p, game: g, manifest: acf.is_some(), steam_build });
            }
        }
    }
    let rank = |f: &Found| (GAMES.iter().position(|g| g.build == f.game.build).unwrap_or(usize::MAX), !f.manifest);
    out.sort_by_key(rank);
    out
}

/// The one of `found` to use when nobody named a folder: the first (the full game before the demo). Two copies of
/// that same game that Steam knows equally well are an error: the person has to say which.
pub fn pick_found(found: &[Found]) -> Res<Option<&Found>> {
    let Some(top) = found.first() else { return Ok(None) };
    let same: Vec<String> = found.iter().filter(|f| f.game.build == top.game.build && f.manifest == top.manifest).map(|f| f.path.display().to_string()).collect();
    if same.len() > 1 {
        return Err(format!("more than one copy of {} found ({}); pass --game DIR or set the folder under Settings", top.game.name, same.join(", ")));
    }
    Ok(Some(top))
}

/// The build Steam says it has in this folder, when the folder is <library>\steamapps\common\<installdir> of `g`.
fn steam_build_of(game: &Path, g: &KnownGame) -> Option<u64> {
    let common = game.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") {
        return None;
    }
    let t = fs::read_to_string(common.parent()?.join(format!("appmanifest_{}.acf", g.app_id))).ok()?;
    if !vdf_value(&t, "installdir")?.eq_ignore_ascii_case(&game.file_name()?.to_string_lossy()) {
        return None;
    }
    vdf_value(&t, "buildid")?.parse().ok()
}

/// The Steam branch of this folder's install ("BetaKey" in the app manifest), when it is not the normal one.
/// 2026-12-06: players on the staging branch found the mods off ("they work if you are not on the staging branch").
fn steam_beta_of(game: &Path, g: &KnownGame) -> Option<String> {
    let common = game.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") {
        return None;
    }
    let t = fs::read_to_string(common.parent()?.join(format!("appmanifest_{}.acf", g.app_id))).ok()?;
    vdf_value(&t, "BetaKey").map(|b| b.trim().to_string()).filter(|b| !b.is_empty() && !b.eq_ignore_ascii_case("public"))
}

/// The quick look at a folder, nothing hashed: which game it seems to hold, and what said so. The exe's size first
/// (the two stock exes differ in size), then a test copy's steam_appid.txt, then the folder's name.
pub fn guess_game(game: &Path) -> Option<(&'static KnownGame, &'static str)> {
    let size = fs::metadata(game.join(EXE)).map(|m| m.len()).ok();
    if let Some(g) = GAMES.iter().copied().find(|g| Some(g.exe_size) == size) {
        return Some((g, "the exe's size"));
    }
    let app: Option<u32> = fs::read_to_string(game.join("steam_appid.txt")).ok().and_then(|t| t.trim().parse().ok());
    if let Some(g) = GAMES.iter().copied().find(|g| Some(g.app_id) == app) {
        return Some((g, "steam_appid.txt"));
    }
    let name = game.file_name()?.to_string_lossy().to_string();
    GAMES.iter().copied().find(|g| g.name.eq_ignore_ascii_case(&name)).map(|g| (g, "the folder's name"))
}

/// The game whose stock exe this folder's dirttown.exe is, by SHA-256 (hashed only if the size is a stock exe's).
pub fn game_by_exe(game: &Path) -> (Option<&'static KnownGame>, FileState) {
    let p = game.join(EXE);
    let Ok(md) = fs::metadata(&p) else { return (None, FileState::Missing) };
    if !md.is_file() {
        return (None, FileState::Missing);
    }
    if !GAMES.iter().any(|g| g.exe_size == md.len()) {
        return (None, FileState::Changed(format!("{} bytes", md.len())));
    }
    match sha_file(&p) {
        Ok(h) => match GAMES.iter().copied().find(|g| g.exe_sha256 == h) {
            Some(g) => (Some(g), FileState::Stock),
            None => (None, FileState::Changed(h)),
        },
        Err(_) => (None, FileState::Missing),
    }
}

/// Which game a folder holds, for starting it: by the exe's hash, else the quick look.
pub fn which_game(game: &Path) -> Option<&'static KnownGame> {
    game_by_exe(game).0.or_else(|| guess_game(game).map(|x| x.0))
}

// ------------------------------------------------------------------ the state of a game folder
#[derive(Clone, PartialEq, Debug)]
pub enum FileState {
    Stock,
    Changed(String),
    Missing,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Sideloader {
    Missing,
    Current,
    /// a version.dll that is not the one this launcher carries (an older sideloader, or something else)
    Other(String),
}
#[derive(Clone, Debug)]
pub struct GameState {
    /// Which game the folder holds: by the exe's SHA-256 when it is a stock exe (`sure`), else the quick look's
    /// guess (`told_by` says what it went by). None: nothing tells.
    pub game: Option<&'static KnownGame>,
    pub sure: bool,
    pub told_by: &'static str,
    /// the build Steam's manifest names for this folder, when it is a Steam install of `game`
    pub steam_build: Option<u64>,
    /// the Steam branch the game is on (the manifest's "BetaKey", e.g. "staging"); None on the normal branch
    pub steam_beta: Option<String>,
    pub exe: FileState,
    /// against the stock pack of `game`
    pub pack: FileState,
    pub exe_orig: bool,
    pub pack_orig: bool,
    pub sideloader: Sideloader,
    pub old_route: Vec<String>,
}
impl GameState {
    pub fn stock(&self) -> bool {
        self.exe == FileState::Stock && self.pack == FileState::Stock
    }
    /// The stock build in the folder, if its files are that.
    pub fn stock_game(&self) -> Option<&'static KnownGame> {
        if self.stock() { self.game } else { None }
    }
    /// The game's name for a heading: the folder's game, or plain "Dirt Town" when nothing tells.
    pub fn title(&self) -> &'static str {
        self.game.map_or("Dirt Town", |g| g.name)
    }
    /// Steam has another build of this game than the one the launcher knows: the game has updated.
    pub fn updated_to(&self) -> Option<u64> {
        match (self.game, self.steam_build) {
            (Some(g), Some(b)) if b != g.build && !self.stock() => Some(b),
            _ => None,
        }
    }
    /// What to do when the game's files are not the build the mods are for, in plain words (2026-12-06). A player on
    /// the staging or a beta branch is told how to go back to the normal one; Steam's build id is shown when known.
    pub fn wrong_build_help(&self) -> String {
        let want = self.game.map_or_else(known_builds, |g| g.build.to_string());
        let back = "In Steam: right-click Dirt Town, Properties, Betas, choose None, let it update, then open the launcher again.";
        match (&self.steam_beta, self.steam_build) {
            (Some(beta), b) => format!("Your game is on Steam's \"{beta}\" branch{}. The mods only work on the normal branch (build {want}). {back}",
                b.map_or(String::new(), |b| format!(" (build {b})"))),
            (None, Some(b)) if !GAMES.iter().any(|g| g.build == b) => format!(
                "Steam build {b} is newer or different from the builds this launcher supports. Mods are off. Press UPDATE to check for a compatible release. You can still play without mods."),
            _ => format!("The game's files are not the build these mods are for ({want}). On the staging or a beta branch? {back} Otherwise: Properties, Installed Files, \"Verify integrity of game files\", then open the launcher again."),
        }
    }
    /// The same in two sentences, for the Play page.
    pub fn wrong_build_short(&self) -> String {
        match (&self.steam_beta, self.steam_build) {
            (Some(beta), _) => format!("Your game is on Steam's \"{beta}\" version. In Steam: right-click Dirt Town, Properties, Betas, choose None. Then open the launcher again."),
            (None, Some(b)) if !GAMES.iter().any(|g| g.build == b) => "Steam updated the game and the mods for it aren't out yet. You can play without mods until then.".into(),
            _ => "In Steam: right-click Dirt Town, Properties, Installed Files, \"Verify integrity of game files\". Then open the launcher again.".into(),
        }
    }
    /// The game files, in one line: which game and build, stock or not and why.
    pub fn files_line(&self) -> String {
        if self.exe == FileState::Missing || self.pack == FileState::Missing {
            return "dirttown.exe or data.pack is missing".to_string();
        }
        if let Some(g) = self.stock_game() {
            return format!("{} build {}: game files are stock", g.name, g.build);
        }
        let which = match (self.exe != FileState::Stock, self.pack != FileState::Stock) {
            (true, true) => "dirttown.exe and data.pack are",
            (true, false) => "dirttown.exe is",
            _ => "data.pack is",
        };
        let why = if let (Some(b), Some(g)) = (self.updated_to(), self.game) {
            format!(" (Steam has build {b} installed and this launcher knows build {}: the game has updated, and mods stay off until a release supports build {b}; updating the launcher does not help before then)", g.build)
        } else if self.exe_orig || self.pack_orig {
            " (patched on disk by the older installer, .orig backups are there)".to_string()
        } else {
            " (a game update, or patched on disk)".to_string()
        };
        match self.game {
            Some(g) if self.sure => format!("{} build {}: {which} not stock{why}", g.name, g.build),
            Some(g) if self.updated_to().is_some() => format!("{} (going by {}): {which} not stock{why}", g.name, self.told_by),
            Some(g) => format!("{} (going by {}): {which} not the stock files of build {}{why}", g.name, self.told_by, g.build),
            None => format!("{which} not stock, and neither the exe's size nor the folder's name says which game this is{why}"),
        }
    }
    /// One line a person can act on.
    pub fn summary(&self) -> String {
        let sl = match &self.sideloader {
            Sideloader::Missing => "sideloader not installed".to_string(),
            Sideloader::Current => match self.stock_game() {
                Some(g) if !sideloader_knows(g) => format!("sideloader {SIDELOADER_VERSION} installed, but that sideloader does not know build {}: it loads nothing here", g.build),
                _ => format!("sideloader {SIDELOADER_VERSION} installed"),
            },
            Sideloader::Other(_) => "the version.dll in the game folder is not the sideloader this launcher carries (another build of it, or something else)".to_string(),
        };
        format!("{}; {sl}", self.files_line())
    }
}

/// A file against a stock file's size and SHA-256; hashed only if the size is the stock one.
fn file_state(p: &Path, want: &str, want_size: u64) -> FileState {
    let Ok(md) = fs::metadata(p) else { return FileState::Missing };
    if !md.is_file() {
        return FileState::Missing;
    }
    if md.len() != want_size {
        return FileState::Changed(format!("{} bytes", md.len()));
    }
    match sha_file(p) {
        Ok(h) if h == want => FileState::Stock,
        Ok(h) => FileState::Changed(h),
        Err(_) => FileState::Missing,
    }
}

/// Works out which game the folder holds, hashes the exe and the pack (the pack takes a second or more) and looks at
/// what else is in the folder. Reads only.
pub fn game_state(game: &Path) -> GameState {
    let (by_hash, exe) = game_by_exe(game);
    let dll = game.join(DLL);
    let sideloader = match fs::read(&dll) {
        Err(_) => Sideloader::Missing,
        Ok(b) if b == SIDELOADER || keep_installed_sideloader(&b, by_hash) => Sideloader::Current,
        Ok(b) => Sideloader::Other(sha_bytes(&b)),
    };
    let guess = guess_game(game);
    let (g, told_by) = match (by_hash, guess) {
        (Some(g), _) => (Some(g), "the exe's SHA-256"),
        (None, Some((g, how))) => (Some(g), how),
        (None, None) => (None, ""),
    };
    let pack = match g {
        Some(g) => file_state(&game.join(PACK), g.pack_sha256, g.pack_size),
        None if game.join(PACK).is_file() => FileState::Changed(String::new()),
        None => FileState::Missing,
    };
    GameState {
        game: g,
        sure: by_hash.is_some(),
        told_by,
        steam_build: g.and_then(|g| steam_build_of(game, g)),
        steam_beta: g.and_then(|g| steam_beta_of(game, g)),
        exe,
        pack,
        exe_orig: game.join("dirttown.exe.orig").is_file(),
        pack_orig: game.join("data.pack.orig").is_file(),
        sideloader,
        old_route: if g.map_or(true, |g| g.installer_route) { OLD_ROUTE_FILES.iter().filter(|f| game.join(f).is_file()).map(|s| s.to_string()).collect() } else { Vec::new() },
    }
}

pub fn is_game_folder(game: &Path) -> bool {
    game.join(EXE).is_file() && game.join(PACK).is_file()
}

/// Checks the selected game's executable path rather than treating a file lock as a running game.
#[cfg(windows)]
pub fn game_running(game: &Path) -> bool {
    !game_pids(game).is_empty()
}

/// The process ids of every dirttown.exe started from the selected game's own folder (its image path, a junction or
/// short path resolved), none from another copy (crash 1882, 2026-12-12: what the stuck-game check may end).
#[cfg(windows)]
pub fn game_pids(game: &Path) -> Vec<u32> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let mut pids = Vec::new();
    let Ok(expected) = std::path::absolute(game.join(EXE)) else {
        return pids;
    };
    let expected_path: Vec<u16> = expected.as_os_str().encode_wide().collect();
    let expected_name: Vec<u16> = EXE.encode_utf16().collect();
    let canonical_path = expected.canonicalize().ok().map(|path| {
        path.as_os_str().encode_wide().collect::<Vec<_>>()
    });
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return pids;
    }
    // The snapshot and the process handles are closed on every return path.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut found = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    let mut image = vec![0; 32_768];
    while found != 0 {
        let name = entry.szExeFile.split(|unit| *unit == 0).next().unwrap_or_default();
        if same_windows_path(name, &expected_name) && image_is(entry.th32ProcessID, &expected_path, canonical_path.as_deref(), &mut image) {
            pids.push(entry.th32ProcessID);
        }
        found = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    pids
}

/// Whether process `pid` runs the image at `expected` (or at `canonical`, the same file through a junction or short path).
#[cfg(windows)]
pub(crate) fn image_is(pid: u32, expected: &[u16], canonical: Option<&[u16]>, image: &mut [u16]) -> bool {
    process_image_path(pid, image).is_some_and(|path| same_image(path, expected, canonical))
}

/// Whether a process's image path is `expected`, or `canonical` (the same file through a junction or short path).
#[cfg(windows)]
pub(crate) fn same_image(path: &[u16], expected: &[u16], canonical: Option<&[u16]>) -> bool {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    if same_windows_path(path, expected) {
        return true;
    }
    // A game may have been started through a junction or by its short Windows path.
    let Some(expected) = canonical else { return false };
    let Ok(actual) = PathBuf::from(OsString::from_wide(path)).canonicalize() else { return false };
    let actual: Vec<u16> = actual.as_os_str().encode_wide().collect();
    same_windows_path(&actual, expected)
}

#[cfg(windows)]
fn process_image_path(pid: u32, buffer: &mut [u16]) -> Option<&[u16]> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut len = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process.as_raw_handle(), 0, buffer.as_mut_ptr(), &mut len) };
    (ok != 0).then(|| &buffer[..len as usize])
}

#[cfg(windows)]
fn same_windows_path(left: &[u16], right: &[u16]) -> bool {
    use windows_sys::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};

    unsafe {
        CompareStringOrdinal(left.as_ptr(), left.len() as i32, right.as_ptr(), right.len() as i32, 1)
            == CSTR_EQUAL
    }
}

#[cfg(not(windows))]
pub fn game_running(game: &Path) -> bool {
    game.join(EXE).is_file() && fs::OpenOptions::new().write(true).open(game.join(EXE)).is_err()
}
pub(crate) fn need_closed(game: &Path) -> Res<()> {
    if game_running(game) {
        return Err("Dirt Town is running. Close the game and try again.".into());
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod game_running_tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    struct RunningChild(Child);

    impl Drop for RunningChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn start_dummy(game: &Path) -> RunningChild {
        RunningChild(
            Command::new(game.join(EXE))
                .args(["/d", "/q", "/k"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    #[test]
    fn only_the_selected_games_process_blocks_launcher_actions() {
        let root = std::env::temp_dir().join(format!("dtl_running_test_{}", std::process::id()));
        let selected = root.join("Selected Dirt Town");
        let other = root.join("Other Dirt Town");
        fs::create_dir_all(&selected).unwrap();
        fs::create_dir_all(&other).unwrap();
        let dummy = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
        let exe = selected.join(EXE);
        fs::copy(&dummy, &exe).unwrap();
        fs::copy(&dummy, other.join(EXE)).unwrap();

        let mut permissions = fs::metadata(&exe).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&exe, permissions.clone()).unwrap();
        assert!(fs::OpenOptions::new().write(true).open(&exe).is_err());
        assert!(need_closed(&selected).is_ok());
        permissions.set_readonly(false);
        fs::set_permissions(&exe, permissions).unwrap();

        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&exe).unwrap();
        assert!(fs::OpenOptions::new().write(true).open(&exe).is_err());
        assert!(need_closed(&selected).is_ok());
        drop(lock);

        let other_process = start_dummy(&other);
        assert!(need_closed(&other).is_err());
        assert!(need_closed(&selected).is_ok());
        let selected_process = start_dummy(&selected);
        assert!(need_closed(&selected).is_err());
        assert!(need_closed(&selected.canonicalize().unwrap()).is_err());
        drop(selected_process);
        assert!(need_closed(&selected).is_ok());
        assert!(need_closed(&other).is_err());
        drop(other_process);

        fs::remove_file(exe).unwrap();
        fs::remove_file(other.join(EXE)).unwrap();
        fs::remove_dir(selected).unwrap();
        fs::remove_dir(other).unwrap();
        fs::remove_dir(root).unwrap();
    }
}

// ------------------------------------------------------------------ the sideloader
pub fn install_sideloader(game: &Path) -> Res<String> {
    if !is_game_folder(game) {
        return Err(format!("{} does not hold dirttown.exe and data.pack", game.display()));
    }
    need_closed(game)?;
    // a stock build the carried sideloader does not know: it would stand down there, so it is not put in
    let (known, _) = game_by_exe(game);
    if let Some(g) = known {
        if !sideloader_knows(g) {
            return Err(format!("The sideloader this launcher carries ({SIDELOADER_VERSION}) does not know {} build {}, so it would load no mods there: nothing was changed. Use a launcher built with the sideloader for that build.", g.name, g.build));
        }
    }
    let dll = game.join(DLL);
    let mut note = String::new();
    if let Ok(b) = fs::read(&dll) {
        if b == SIDELOADER {
            fs::create_dir_all(game.join("mods")).map_err(e("making the mods folder"))?;
            return Ok(format!("sideloader {SIDELOADER_VERSION} is already installed"));
        }
        if keep_installed_sideloader(&b, known) {
            fs::create_dir_all(game.join("mods")).map_err(e("making the mods folder"))?;
            return Ok("keeping the installed sideloader for this Steam build".to_string());
        }
        // another build of this sideloader is simply replaced; anything else is kept: beside the exe on the demo (as
        // always), inside the mods folder everywhere else, so that nothing but version.dll is written beside the exe
        let ours = b.windows(MARK.len()).any(|w| w == MARK);
        if ours {
            note = " (it replaces another build of the sideloader)".to_string();
        } else if known.or_else(|| guess_game(game).map(|x| x.0)).map_or(false, |g| g.installer_route) {
            let keep = game.join("version.dll.before-launcher");
            fs::write(&keep, &b).map_err(e("keeping the old version.dll"))?;
            note = " (the version.dll that was there is not this sideloader; it is kept as version.dll.before-launcher)".to_string();
        } else {
            fs::create_dir_all(game.join("mods")).map_err(e("making the mods folder"))?;
            fs::write(game.join("mods").join("version.dll.before-launcher"), &b).map_err(e("keeping the old version.dll"))?;
            note = " (the version.dll that was there is not this sideloader; it is kept as mods\\version.dll.before-launcher)".to_string();
        }
    }
    fs::write(&dll, SIDELOADER).map_err(e("writing version.dll"))?;
    fs::create_dir_all(game.join("mods")).map_err(e("making the mods folder"))?;
    Ok(format!("sideloader {SIDELOADER_VERSION} installed: version.dll, {} bytes{note}", SIDELOADER.len()))
}

/// The version an official sideloader DLL names in its first log line ("Dirt Town mod loader 2.0.0 (version.dll
/// proxy)"); None for a DLL without that line (not ours).
fn sideloader_version_of(b: &[u8]) -> Option<(u32, u32, u32)> {
    let at = b.windows(MARK.len()).position(|w| w == MARK)? + MARK.len();
    let rest = &b[at..b.len().min(at + 24)];
    let text: String = rest.iter().map(|&c| c as char).skip_while(|c| *c == ' ').take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    crate::updater::parse_version(&text)
}

/// At the launcher's start (1.4.0). An UPDATE runs in the old launcher, whose setup puts ITS sideloader in, so the
/// new launcher found "another version.dll" and left the player on PLAY WITHOUT MODS. Now an official sideloader
/// older than the one this launcher carries is replaced with it (install_sideloader: the game closed, a build the
/// carried one knows). A version.dll that is not ours, or ours at the same or a newer version, is left as it is.
/// Returns what it did, when it did anything.
pub fn refresh_sideloader(game: &Path) -> Option<String> {
    let have = fs::read(game.join(DLL)).ok()?;
    if have == SIDELOADER || game_running(game) {
        return None;
    }
    let installed = sideloader_version_of(&have)?;
    let ours = sideloader_version_of(SIDELOADER).or_else(|| crate::updater::parse_version(SIDELOADER_VERSION))?;
    if installed >= ours || keep_installed_sideloader(&have, game_by_exe(game).0) {
        return None;
    }
    match install_sideloader(game) {
        Ok(_) => Some(format!("The sideloader was updated to {}.{}.{} (from {}.{}.{}).", ours.0, ours.1, ours.2, installed.0, installed.1, installed.2)),
        Err(x) => Some(format!("The sideloader could not be updated: {x}")),
    }
}

pub fn remove_sideloader(game: &Path) -> Res<String> {
    need_closed(game)?;
    let dll = game.join(DLL);
    if !dll.is_file() {
        return Ok("no version.dll in the game folder".to_string());
    }
    fs::remove_file(&dll).map_err(e("removing version.dll"))?;
    Ok("version.dll removed: the game starts without mods (the mods folder is kept)".to_string())
}

/// What Restore did, line by line, and what it would not do.
#[derive(Debug, Default)]
pub struct Restored {
    pub done: Vec<String>,
    /// One sentence: a game file is not stock and this launcher does not write game files in this folder.
    pub refused: Option<String>,
}

/// Stock again: the sideloader out. With `purge` the mods folder and the logs go too.
/// On the demo (and in a folder nothing tells the game of, as before): where the older installer patched the exe or
/// the pack on disk, the .orig copies are put back (only if they hash as the demo's stock files), and that route's
/// own files beside the exe are moved into `modded_backup`, never deleted.
/// On the full game dirttown.exe and data.pack are never written and nothing else beside the exe is moved: if one of
/// the two is not stock, `refused` says so (2026-12-04; Steam's own files stay Steam's).
pub fn restore_stock(game: &Path, purge: bool) -> Res<Restored> {
    need_closed(game)?;
    let st = game_state(game);
    let mut r = Restored::default();
    if game.join(DLL).is_file() {
        fs::remove_file(game.join(DLL)).map_err(e("removing version.dll"))?;
        r.done.push("version.dll removed".to_string());
    }
    // the game whose stock files may be put back from .orig copies: the demo; None on any game without that route
    let writes: Option<&KnownGame> = match st.game {
        Some(g) if g.installer_route => Some(g),
        Some(_) => None,
        None => Some(&DEMO),
    };
    match writes {
        Some(g) => {
            for (name, want, size) in [(EXE, g.exe_sha256, g.exe_size), (PACK, g.pack_sha256, g.pack_size)] {
                let p = game.join(name);
                if file_state(&p, want, size) == FileState::Stock {
                    r.done.push(format!("{name} is stock"));
                    continue;
                }
                let o = game.join(format!("{name}.orig"));
                if !o.is_file() {
                    r.done.push(format!("{name} is NOT stock and there is no {name}.orig: use Steam's \"Verify integrity of game files\""));
                    continue;
                }
                if sha_file(&o)? != want {
                    r.done.push(format!("{name}.orig is not the stock file either: use Steam's \"Verify integrity of game files\""));
                    continue;
                }
                let n = game.join(format!("{name}.new"));
                fs::copy(&o, &n).map_err(e("copying the backup"))?;
                fs::rename(&n, &p).map_err(e("putting the stock file back"))?;
                r.done.push(format!("{name}: stock file put back from {name}.orig"));
            }
            let old: Vec<&str> = OLD_ROUTE_FILES.iter().copied().filter(|f| game.join(f).is_file()).collect();
            if !old.is_empty() {
                let keep = game.join("modded_backup");
                fs::create_dir_all(&keep).map_err(e("making modded_backup"))?;
                for f in &old {
                    fs::rename(game.join(f), keep.join(f)).map_err(e(f))?;
                }
                r.done.push(format!("moved into modded_backup: {}", old.join(", ")));
            }
        }
        None => {
            let g = st.game.unwrap();
            let mut bad = Vec::new();
            for (name, state) in [(EXE, &st.exe), (PACK, &st.pack)] {
                if *state == FileState::Stock {
                    r.done.push(format!("{name} is stock"));
                } else {
                    bad.push(name);
                }
            }
            if !bad.is_empty() {
                r.refused = Some(format!("{} {} not the stock file of {} build {}, and on the full game this launcher never writes dirttown.exe or data.pack (they are Steam's files): use Steam's \"Verify integrity of game files\".",
                    bad.join(" and "), if bad.len() > 1 { "are" } else { "is" }, g.name, g.build));
            }
        }
    }
    if purge {
        if game.join("mods").is_dir() {
            fs::remove_dir_all(game.join("mods")).map_err(e("removing the mods folder"))?;
            r.done.push("mods folder removed".to_string());
        }
        for f in OUR_LOGS.iter().chain(["version.dll.before-launcher"].iter()) {
            if game.join(f).is_file() {
                fs::remove_file(game.join(f)).ok();
                r.done.push(format!("{f} removed"));
            }
        }
    }
    Ok(r)
}

// ------------------------------------------------------------------ mods
#[derive(Deserialize, Serialize, Default, Clone, Debug)]
pub struct Card {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub needs_patches: Vec<String>,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub embeds: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub code: Vec<String>,
    #[serde(default)]
    pub plugins: Vec<String>,
    /// false: never goes into a share pack unless asked for by name with the game-files switch
    #[serde(default)]
    pub redistribute: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct ModEntry {
    pub id: String,
    pub on: bool,
    pub card: Card,
    pub files: usize,
    pub bytes: u64,
    /// built from another game's own files (RoadCraft): left out of share packs by default
    pub game_files: bool,
    pub from_pack: bool,
    /// third party mods whose machine files this one carries its own copy of (a site does that)
    pub carries_third: Vec<String>,
    /// from a locked pack: its game files are in mod.dtenc. Some(error) when this launcher cannot read it.
    pub locked: Option<Option<String>>,
}
impl ModEntry {
    pub fn third_party(&self) -> bool {
        !self.card.source.trim().is_empty() || !self.carries_third.is_empty()
    }
    /// What to tell a person about whose work is in it.
    pub fn source_note(&self) -> String {
        if !self.card.source.trim().is_empty() {
            self.card.source.clone()
        } else if !self.carries_third.is_empty() {
            format!("carries its own copies of third party mods: {}", self.carries_third.join(", "))
        } else {
            String::new()
        }
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && !id.starts_with('.') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub fn pretty(id: &str) -> String {
    id.split('_').filter(|w| !w.is_empty()).map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// mod.toml of a mod folder. A missing name is made from the id; a missing description is the file's leading comment.
pub fn read_card(dir: &Path, id: &str) -> Card {
    let text = fs::read_to_string(dir.join("mod.toml")).unwrap_or_default();
    let mut c: Card = toml::from_str(&text).unwrap_or_default();
    c.id = id.to_string();
    if c.name.is_empty() {
        c.name = pretty(id);
    }
    if c.description.is_empty() {
        let d = text.lines().take_while(|l| l.starts_with('#')).map(|l| l.trim_start_matches('#').trim()).collect::<Vec<_>>().join(" ");
        if !d.is_empty() && !d.starts_with("Written by tools/") && !d.starts_with("Parked") {
            c.description = d;
        }
    }
    c
}

/// A mod made from another game's own files: its `source` says so (the project writes "RoadCraft (Steam ...), user's
/// install" for those), or mod.toml says `redistribute = false`.
pub fn from_game_files(c: &Card) -> bool {
    let s = c.source.to_lowercase();
    c.redistribute == Some(false) || s.contains("user's install") || s.contains("own game files") || s.starts_with("roadcraft (steam")
}

pub fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut v: Vec<_> = rd.flatten().collect();
    v.sort_by_key(|x| x.file_name());
    for x in v {
        let name = x.file_name().to_string_lossy().to_string();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let p = x.path();
        if p.is_dir() {
            walk(&p, &r, out);
        } else {
            out.push((r, p));
        }
    }
}

/// Files a game run or a crash leaves in a mod folder (the plug-in's dt_*.log, the sideloader's log, crash dumps, an
/// unfinished copy): never part of a mod, so an export leaves them out (2026-12-09, after a release pack carried
/// mods/dt_tools/dt_breaker.log).
pub fn is_run_output(rel: &str) -> bool {
    let low = rel.to_lowercase();
    let name = low.rsplit('/').next().unwrap_or(&low);
    [".log", ".dmp", ".mdmp", ".part", ".tmp"].iter().any(|x| name.ends_with(x)) || name == "thumbs.db" || name == "desktop.ini"
}

#[derive(Deserialize, Default)]
struct LoadOrder {
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    off: Vec<String>,
}

fn mod_folders(mods: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(mods).into_iter().flatten().flatten().filter(|x| x.path().is_dir())
        .map(|x| x.file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with('_') && !n.starts_with('.')).collect();
    v.sort();
    v
}

pub(crate) fn plain_dir(path: &Path) -> bool {
    let Ok(info) = fs::symlink_metadata(path) else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT includes Windows junctions.
        if info.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    info.is_dir()
}

/// Back up copies nested under the same mod's active folder. A shared marker confirms that
/// the outer directory also has mod data before we move the copy away.
pub fn reset_duplicate_mod_folders(game: &Path) -> Res<String> {
    need_closed(game)?;
    let mods = game.join("mods");
    if !plain_dir(&mods) {
        return Ok("No duplicate mod folders found.".into());
    }
    let markers = ["mod.toml", "sites", "override", "machines"];
    let duplicates: Vec<_> = mod_folders(&mods).into_iter().filter(|id| {
        let outer = mods.join(id);
        let inner = outer.join(id);
        plain_dir(&outer) && plain_dir(&inner)
            && markers.iter().any(|name| outer.join(name).exists() && inner.join(name).exists())
    }).collect();
    if duplicates.is_empty() {
        return Ok("No duplicate mod folders found.".into());
    }
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let backup = game.join(format!("mods-duplicate-backup-{stamp}"));
    fs::create_dir(&backup).map_err(e("creating the duplicate mods backup"))?;
    let mut moved = Vec::new();
    let mut failed = Vec::new();
    for id in duplicates {
        match fs::rename(mods.join(&id).join(&id), backup.join(&id)) {
            Ok(()) => moved.push(id),
            Err(err) => failed.push(format!("{id} ({err})")),
        }
    }
    if moved.is_empty() {
        let _ = fs::remove_dir(&backup);
        return Err(format!("Could not back up {}.", failed.join(", ")));
    }
    let result = format!("Backed up duplicate folders for {} in {}.", moved.join(", "), backup.display());
    if failed.is_empty() {
        Ok(format!("{result} Restart Dirt Town before trying to join again."))
    } else {
        Err(format!("{result} Could not move {}.", failed.join(", ")))
    }
}

/// The installed mods: those in the load order first, in that order, then the rest (off) by name.
pub fn list_mods(game: &Path) -> Vec<ModEntry> {
    list_mods_in(&game.join("mods"))
}
/// The same for any mods folder (a server profile's, 2026-11-29).
pub fn list_mods_in(mods: &Path) -> Vec<ModEntry> {
    let mods = mods.to_path_buf();
    let mut folders = mod_folders(&mods);
    folders.retain(|id| id != "grader120m" || !crate::equipment_020::empty_grader(&mods));
    // C.A.E.G. Smooth Grading is built into the Tools and has been on since 1.5.42; this folder only holds the player's
    // road stick anchors. Listed as a mod it looked switched off, and its switch did nothing.
    folders.retain(|id| id != "caeg_smooth_grading" || mods.join(id).join("mod.toml").is_file());
    let lo_path = mods.join("loadorder.toml");
    let lo: LoadOrder = fs::read_to_string(&lo_path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default();
    let no_file = !lo_path.is_file();
    let mut ids: Vec<(String, bool)> = lo.order.iter().filter(|i| folders.contains(i)).map(|i| (i.clone(), true)).collect();
    for f in &folders {
        if !ids.iter().any(|(i, _)| i == f) {
            ids.push((f.clone(), no_file)); // without a loadorder.toml the sideloader loads every folder
        }
    }
    let mut out: Vec<ModEntry> = ids.into_iter().map(|(id, on)| {
        let dir = mods.join(&id);
        let card = read_card(&dir, &id);
        let mut files = Vec::new();
        walk(&dir, "", &mut files);
        let mut bytes: u64 = files.iter().filter_map(|(_, p)| fs::metadata(p).ok()).map(|m| m.len()).sum();
        let mut n_files = files.len();
        let mut locked = None;
        if let Some(s) = crate::locked::summary(&dir) {
            // a locked mod: count what is in its container, not the container file
            let cf = fs::metadata(dir.join(crate::locked::FILE_NAME)).map(|m| m.len()).unwrap_or(0);
            n_files -= 1;
            bytes -= cf;
            match s {
                Ok((n, b)) => {
                    n_files += n;
                    bytes += b;
                    locked = Some(None);
                }
                Err(x) => locked = Some(Some(x)),
            }
        }
        let game_files = from_game_files(&card);
        let from_pack = mods.join(".installed").join(format!("{id}.toml")).is_file();
        ModEntry { id, on, card, files: n_files, bytes, game_files, from_pack, carries_third: Vec::new(), locked }
    }).collect();
    // a site that carries its own copy of a game-file mod's machine is game-file work too
    let gf: BTreeSet<String> = out.iter().filter(|m| m.game_files).map(|m| m.id.clone()).collect();
    let third: BTreeSet<String> = out.iter().filter(|m| !m.card.source.trim().is_empty()).map(|m| m.id.clone()).collect();
    for m in out.iter_mut() {
        if m.card.embeds.iter().any(|x| gf.contains(x)) {
            m.game_files = true;
        }
        m.carries_third = m.card.embeds.iter().filter(|x| third.contains(*x)).cloned().collect();
    }
    out
}

pub fn save_order(game: &Path, rows: &[(String, bool)]) -> Res<()> {
    save_order_in(&game.join("mods"), rows)
}
pub fn save_order_in(mods: &Path, rows: &[(String, bool)]) -> Res<()> {
    let mods = mods.to_path_buf();
    fs::create_dir_all(&mods).map_err(e("making the mods folder"))?;
    let mut t = String::from("# The mods that load, in this order. When two carry the same file, the later one wins.\n# Written by the Dirt Town launcher. `off` is only its memory of what is switched off.\norder = [\n");
    for (id, _) in rows.iter().filter(|r| r.1) {
        t.push_str(&format!("  \"{id}\",\n"));
    }
    t.push_str("]\noff = [\n");
    for (id, _) in rows.iter().filter(|r| !r.1) {
        t.push_str(&format!("  \"{id}\",\n"));
    }
    t.push_str("]\n");
    let (p, tmp) = (mods.join("loadorder.toml"), mods.join("loadorder.toml.new"));
    fs::write(&tmp, t).map_err(e("writing loadorder.toml"))?;
    fs::rename(&tmp, &p).map_err(e("writing loadorder.toml"))
}

pub fn set_enabled(game: &Path, ids: &[String], on: bool) -> Res<Vec<String>> {
    let mut rows: Vec<(String, bool)> = list_mods(game).into_iter().map(|m| (m.id, m.on)).collect();
    let mut unknown = Vec::new();
    for id in ids {
        match rows.iter_mut().find(|r| &r.0 == id) {
            Some(r) => r.1 = on,
            None => unknown.push(id.clone()),
        }
    }
    save_order(game, &rows)?;
    Ok(unknown)
}

/// Copies a mod folder into the game's mods folder under `id` (a leading underscore of the source name is dropped by
/// the caller). `card_extra` lines (name, author, description) are added to the copy's mod.toml where it has none.
pub fn add_folder(game: &Path, src: &Path, id: &str, card_extra: &BTreeMap<String, String>) -> Res<(usize, u64)> {
    if !valid_id(id) {
        return Err(format!("{id}: a mod's folder name may hold letters, digits, _ and - only"));
    }
    if !src.is_dir() {
        return Err(format!("{} is not a folder", src.display()));
    }
    #[cfg(feature = "spawner-studio")]
    crate::machine_setups::installing(game, src, id)?;
    let dst = game.join("mods").join(id);
    if dst.exists() {
        fs::remove_dir_all(&dst).map_err(e("replacing the mod's folder"))?;
    }
    let mut files = Vec::new();
    walk(src, "", &mut files);
    let mut bytes = 0;
    for (rel, p) in &files {
        let to = dst.join(rel);
        fs::create_dir_all(to.parent().unwrap()).map_err(e("making a folder"))?;
        bytes += fs::copy(p, &to).map_err(e(rel))?;
    }
    fs::create_dir_all(&dst).map_err(e("making the mod's folder"))?;
    // the copy's card: id as installed, and the extra keys it lacks
    let mt = dst.join("mod.toml");
    let mut text = fs::read_to_string(&mt).unwrap_or_default();
    let have: toml::Table = toml::from_str(&text).unwrap_or_default();
    if have.get("id").and_then(|v| v.as_str()) != Some(id) {
        let mut lines: Vec<String> = text.lines().filter(|l| !l.trim_start().starts_with("id ") && !l.trim_start().starts_with("id=")).map(String::from).collect();
        lines.push(format!("id = \"{id}\""));
        text = lines.join("\n") + "\n";
    }
    for (k, v) in card_extra {
        if !have.contains_key(k) && !v.is_empty() {
            if !text.ends_with('\n') && !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&format!("{k} = {}\n", toml::Value::String(v.clone())));
        }
    }
    fs::write(&mt, text).map_err(e("writing mod.toml"))?;
    fs::remove_file(game.join("mods").join(".installed").join(format!("{id}.toml"))).ok();
    Ok((files.len(), bytes))
}

pub fn remove_mod(game: &Path, id: &str) -> Res<()> {
    if !valid_id(id) {
        return Err(format!("{id} is not a mod id"));
    }
    need_closed(game)?;
    #[cfg(feature = "spawner-studio")]
    crate::machine_setups::removing(game, id)?;
    let dir = game.join("mods").join(id);
    if dir.is_dir() {
        crate::locked::forget_all();
        fs::remove_dir_all(&dir).map_err(e("removing the mod's folder"))?;
    }
    fs::remove_file(game.join("mods").join(".installed").join(format!("{id}.toml"))).ok();
    let rows: Vec<(String, bool)> = list_mods(game).into_iter().map(|m| (m.id, m.on)).collect();
    save_order(game, &rows)
}

// ------------------------------------------------------------------ what the last start found
#[derive(Deserialize, Default, Clone, Debug)]
pub struct LastStart {
    #[serde(default)]
    pub sideloader: String,
    #[serde(default)]
    pub unix_time: u64,
    #[serde(default)]
    pub build_ok: bool,
    #[serde(default)]
    pub build_note: String,
    #[serde(default)]
    pub patches_applied: u32,
    #[serde(default)]
    pub patches_skipped: u32,
    #[serde(default)]
    pub loaded: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub issue: Vec<StartIssue>,
}
#[derive(Deserialize, Default, Clone, Debug)]
pub struct StartIssue {
    #[serde(default, rename = "mod")]
    pub mod_id: String,
    #[serde(default)]
    pub text: String,
}
/// What the last start found (mods\last_start.toml, written by the sideloader at each game start). 1.5.23: a "files of
/// the pack are missing or of another size" item is checked again against the files as they are now, and left out
/// when they all match: an update or import since that start put the pack's files back (a player's 1.5.22 launcher
/// showed PROBLEMS 1 for a file the update had already replaced, until the game was started again).
pub fn last_start(game: &Path) -> Option<LastStart> {
    let mut l: LastStart = toml::from_str(&fs::read_to_string(game.join("mods").join("last_start.toml")).ok()?).ok()?;
    l.issue.retain(|i| !(i.text.contains(PACK_FILES_ISSUE) && pack_files_match(&game.join("mods"), &i.mod_id) == Some(true)));
    crate::tools_health::explain(game, &mut l);
    Some(l)
}
/// The words of the sideloader's pack-files item (loader lib.rs: "{gone} file(s) of the pack are missing and ...").
const PACK_FILES_ISSUE: &str = "file(s) of the pack are missing and";

/// Whether every file in a mod's file list (mods\.installed\<id>.toml, mod.toml aside) is there at its listed size:
/// the sideloader's own check at a start. None without a readable list.
pub fn pack_files_match(mods: &Path, id: &str) -> Option<bool> {
    if id.is_empty() || id.contains(['/', '\\', '.']) {
        return None;
    }
    let t: toml::Value = toml::from_str(&fs::read_to_string(mods.join(".installed").join(format!("{id}.toml"))).ok()?).ok()?;
    let dir = mods.join(id);
    for f in t.get("file")?.as_array()? {
        let path = f.get("path")?.as_str()?;
        if path == "mod.toml" {
            continue;
        }
        let size = f.get("size")?.as_integer()? as u64;
        if fs::metadata(dir.join(path)).map(|m| m.len()).ok() != Some(size) {
            return Some(false);
        }
    }
    Some(true)
}

#[cfg(test)]
#[test]
fn a_pack_files_item_from_before_a_fix_is_left_out() {
    let g = std::env::temp_dir().join(format!("dtl_stale_{}", std::process::id()));
    let mods = g.join("mods");
    fs::create_dir_all(mods.join(".installed")).unwrap();
    fs::create_dir_all(mods.join("dt_tools")).unwrap();
    let list = ["pack = \"p\"", "[[file]]", "path = \"mod.toml\"", "size = 1", "sha256 = \"x\"", "[[file]]", "path = \"a.dll\"", "size = 3", "sha256 = \"x\""];
    fs::write(mods.join(".installed/dt_tools.toml"), list.join("\n")).unwrap();
    let start = [
        "sideloader = \"2.2.8\"",
        "[[issue]]", "mod = \"dt_tools\"", "text = \"0 file(s) of the pack are missing and 1 have another size (first: a.dll); import the pack again\"",
        "[[issue]]", "mod = \"other\"", "text = \"something else\"",
    ];
    fs::write(mods.join("last_start.toml"), start.join("\n")).unwrap();
    // the file still of another size: the item stays
    fs::write(mods.join("dt_tools/a.dll"), "abcd").unwrap();
    assert_eq!(last_start(&g).unwrap().issue.len(), 2);
    // put right since that start: it goes, the other item stays
    fs::write(mods.join("dt_tools/a.dll"), "abc").unwrap();
    let l = last_start(&g).unwrap();
    assert_eq!(l.issue.len(), 1);
    assert_eq!(l.issue[0].mod_id, "other");
    // without a file list nothing is left out
    fs::remove_file(mods.join(".installed/dt_tools.toml")).unwrap();
    assert_eq!(last_start(&g).unwrap().issue.len(), 2);
    fs::remove_dir_all(&g).ok();
}

/// Problems the launcher can see without starting the game: the build, the sideloader, needs between mods.
pub fn preflight(game: &Path, st: &GameState, mods: &[ModEntry]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    #[cfg(feature = "spawner-studio")]
    if let Err(problem) = crate::machine_setups::validate(game, mods, false) {
        out.push((String::new(), problem));
    }
    // a save the game refused at its last start (1.3.7): it is moved, not lost; how to get it back
    let refused = crate::spawns::refused_saves(game);
    if !refused.is_empty() {
        out.push((String::new(), format!("At its last start the game refused a save (its map had changed since the save was made) and started that map fresh: {}. The save is not lost: the game keeps it, with a date in its name, in the backup folder next to your saves folder (%APPDATA%\\Dirt Town\\<your number>\\backup). To play it again: close the game, copy it back into saves under the map's name (for example flower_hill.save), and play it on the same Steam branch and with the same mods it was made with. The launcher also keeps copies in saves_backups there.",
            refused.join(" | "))));
    }
    if !st.stock() {
        out.push((String::new(), format!("{}. The sideloader only works on the stock files of a build it knows ({}) and stands down otherwise. {}", st.files_line(), known_builds(), st.wrong_build_help())));
    }
    if let Some(g) = st.stock_game() {
        if !sideloader_knows(g) {
            out.push((String::new(), format!("The sideloader this launcher carries ({SIDELOADER_VERSION}) does not know {} build {}: it loads no mods there. A launcher built with the sideloader for that build is needed.", g.name, g.build)));
        }
    }
    match &st.sideloader {
        Sideloader::Missing => out.push((String::new(), "The mod loader is not installed: the game starts without mods.".to_string())),
        Sideloader::Other(_) => out.push((String::new(), crate::said::with_details("The game folder has another mod loader than this launcher's. Press Fix my mods to replace it.", "version.dll"))),
        Sideloader::Current => {}
    }
    if !st.old_route.is_empty() && st.stock() {
        out.push((String::new(), format!("Files of the older installer route are still beside the exe ({}). They do nothing on a stock exe; Restore stock moves them away.", st.old_route.join(", "))));
    }
    let on: BTreeSet<&str> = mods.iter().filter(|m| m.on).map(|m| m.id.as_str()).collect();
    let all: BTreeSet<&str> = mods.iter().map(|m| m.id.as_str()).collect();
    for m in mods.iter().filter(|m| m.on) {
        for d in &m.card.depends {
            if !on.contains(d.as_str()) {
                let need = mods.iter().find(|x| &x.id == d).map(|x| crate::gui::category::title(d, &x.card.name)).unwrap_or_else(|| crate::gui::category::title(d, &pretty(d)));
                out.push((m.id.clone(), format!("needs the mod {need}, which is {}", if all.contains(d.as_str()) { "switched off" } else { "not installed" })));
            }
        }
        for p in &m.card.plugins {
            if !game.join("mods").join(&m.id).join(p).is_file() {
                out.push((m.id.clone(), crate::said::with_details("A part of this mod is missing. Press Fix my mods.", p)));
            }
        }
    }
    out
}

// ------------------------------------------------------------------ share packs
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct PackManifest {
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub made_unix: u64,
    #[serde(default)]
    pub made_with: String,
    #[serde(default)]
    pub sideloader_min: String,
    /// a locked pack's salt (hex): with the master key it gives the pack key
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub salt: String,
    pub game: PackGame,
    /// Load order for legacy launchers. A newer release can limit this to newly introduced mods.
    pub order: Vec<String>,
    /// Default load order for a fresh setup, when different from the legacy order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_order: Option<Vec<String>>,
    /// The exact shared base manifest this staging Tools pack was ported against.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    base_manifest_sha256: String,
    #[serde(skip)]
    manifest_sha256: String,
    #[serde(default, rename = "mod")]
    pub mods: Vec<PackMod>,
}

impl PackManifest {
    fn setup_order(&self) -> &[String] {
        self.setup_order.as_deref().unwrap_or(&self.order)
    }
}
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct PackGame {
    pub name: String,
    pub app_id: u32,
    pub build: u64,
    pub exe_sha256: String,
    pub pack_sha256: String,
}
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct PackMod {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// what third-party work the files came from; empty for the pack maker's own
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub third_party: bool,
    #[serde(default)]
    pub game_files: bool,
    #[serde(default)]
    pub code: Vec<String>,
    #[serde(default)]
    pub plugins: Vec<String>,
    #[serde(default)]
    pub needs_patches: Vec<String>,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub bytes: u64,
    /// in a locked pack: how many game files its mod.dtenc holds (they are listed nowhere in the clear)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub locked_files: usize,
    #[serde(default, rename = "file")]
    pub files: Vec<PackFile>,
}
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct PackFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn safe_rel(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.contains('\\') && !p.contains(':') && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

fn open_zip(p: &Path) -> Res<zip::ZipArchive<File>> {
    zip::ZipArchive::new(File::open(p).map_err(e(&p.display().to_string()))?).map_err(|_| format!("{} is not a pack file (not a zip)", p.display()))
}

/// The manifest of a pack file, checked for shape: format, ids, paths.
pub fn read_pack(path: &Path) -> Res<PackManifest> {
    let mut z = open_zip(path)?;
    let mut text = String::new();
    z.by_name("pack.toml").map_err(|_| "this file has no pack.toml: not a Dirt Town share pack".to_string())?.read_to_string(&mut text).map_err(e("pack.toml"))?;
    let mut m: PackManifest = toml::from_str(&text).map_err(e("pack.toml"))?;
    m.manifest_sha256 = format!("{:x}", Sha256::digest(text.as_bytes()));
    if m.format == PACK_FORMAT_LOCKED && !crate::locked::have_key() {
        return Err(format!("\"{}\" is a protected pack: {}. Nothing was changed.", m.name, crate::locked::NEED_OFFICIAL));
    }
    if m.format != PACK_FORMAT && m.format != PACK_FORMAT_LOCKED {
        return Err(format!("this launcher reads pack formats {PACK_FORMAT} and {PACK_FORMAT_LOCKED}; the pack is format {} (made with a newer launcher?)", m.format));
    }
    for md in &m.mods {
        if !valid_id(&md.id) {
            return Err(format!("the pack names a mod \"{}\", which is not a valid id", md.id));
        }
        for f in &md.files {
            if !safe_rel(&f.path) {
                return Err(format!("the pack names a file \"{}\" in {}, which is not a plain relative path", f.path, md.id));
            }
        }
        for p in &md.plugins {
            if !safe_rel(p) {
                return Err(format!("the pack names a plug-in \"{p}\" in {}, which is not a plain relative path", md.id));
            }
        }
    }
    Ok(m)
}

/// Why a pack cannot go into this game, if it cannot: the build it was made for, the files in the game folder.
pub fn pack_fits(m: &PackManifest, st: &GameState) -> Res<()> {
    if is_public3(st) && official(m) && (public_tools_update(m) || m.mods.iter().any(|md| md.id == "dt_tools"))
        && !public_tools_fit(st,m) {
        return Err(format!("This Tools pack lacks {}. Restore the matching pack beside this launcher.",public_dll(st)));
    }
    // a pack is for one build: the demo's mods do not go into the full game, nor the other way (2026-12-04)
    if let Some(g) = st.game {
        let same_build = m.game.exe_sha256 == g.exe_sha256 && m.game.pack_sha256 == g.pack_sha256;
        if !same_build && !same_family(m.game.build, g.build) {
            return Err(format!("This pack was made for {} build {}, and this game folder holds {} build {}{}: mods need porting between builds, so nothing was imported.",
                m.game.name, m.game.build, g.name, g.build, if st.sure { String::new() } else { format!(" (going by {})", st.told_by) }));
        }
    }
    if !st.stock() {
        return Err(format!("This game folder is not a stock build this launcher knows ({}; it knows build {}), and the pack was made for {} build {}. Put the stock files back first ({}). Nothing was changed.",
            st.files_line(), known_builds(), m.game.name, m.game.build,
            if st.game.map_or(false, |g| g.installer_route) { "Restore stock, or Steam's \"Verify integrity of game files\"" } else { "Steam's \"Verify integrity of game files\"" }));
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct ImportReport {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub files: usize,
    pub bytes: u64,
    /// Set when the pack was made on another build of the same game (2026-12-06), for the message and support reports.
    pub note: Option<String>,
    /// Mods an earlier protected pack put in that this one no longer carries, taken away (1.3.8).
    pub removed: Vec<String>,
    /// Machines the Maps page had added from a removed mod, taken off their maps.
    pub spawns_dropped: Vec<String>,
}

/// The pack name every official release so far carries ("Dirt Town mods (full game), 2026-12-06"): a file list
/// written before 1.3.8 with this name came from a release.
pub const RELEASE_NAME: &str = "Dirt Town mods";

/// Every mod id a GitHub release pack has carried (shipped_ids.txt, written by shipped_ids.py from the packs'
/// pack.toml files). A folder with one of these ids came from us, whether or not a file list in mods\.installed
/// says so: launchers before 1.3.8 wrote none, and from 1.5.2 the public update packs were not taken for releases.
const SHIPPED_IDS: &str = include_str!("../shipped_ids.txt");
pub(crate) fn shipped_ids() -> std::collections::BTreeSet<&'static str> {
    SHIPPED_IDS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}

/// One of our release packs: a "Dirt Town mods" release, or (1.5.2 on) a "Dirt Town 1.5.x public game update".
pub(crate) fn official(m: &PackManifest) -> bool {
    is_release(m) || public_tools_update(m)
}

/// The mods a release pack (SET UP MODS, UPDATE) takes away: those an earlier release put in (their id is one we
/// shipped, or their file list in mods\.installed says `release = true` or names a release pack) that this one no
/// longer carries. The player's own mods and mods from packs opened on the Packs page are never in it.
fn dropped_by(mods: &Path, m: &PackManifest) -> Vec<String> {
    dropped_by_set(mods, &[m])
}
/// The same over a release's whole set of packs (1.4.1: the base pack and the tools pack): a mod is dropped only when
/// none of them carries it, so moving a mod from one pack to the other takes nothing away.
fn dropped_by_set(mods: &Path, set: &[&PackManifest]) -> Vec<String> {
    let out = leftovers_in(mods, set, &shipped_ids());
    // a release drops a mod or two; one that would take away more than a quarter of what it carries is not the
    // next release of these mods, so nothing goes
    let carried: std::collections::BTreeSet<&str> = set.iter().flat_map(|m| m.mods.iter().map(|md| md.id.as_str())).collect();
    if out.len() * 4 > carried.len() {
        return Vec::new();
    }
    out
}
/// The leftovers in a mods folder against a release set, with no limit on how many: every folder with a mod.toml
/// whose id we shipped (or whose file list marks it a release mod) that no pack of the set carries. Nothing when
/// the set is not ours, or is a tools pack without the base it goes with (its carried list would be a tenth of the
/// release).
fn leftovers_in(mods: &Path, set: &[&PackManifest], shipped: &std::collections::BTreeSet<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if set.is_empty() || !set.iter().all(|m| official(m)) {
        return out;
    }
    let has_tools = set.iter().any(|m| public_tools_update(m) || m.name.to_ascii_lowercase().contains("tools"));
    if has_tools && set.len() < 2 {
        return out;
    }
    let carried: std::collections::BTreeSet<&str> = set.iter().flat_map(|m| m.mods.iter().map(|md| md.id.as_str())).collect();
    for e in fs::read_dir(mods).into_iter().flatten().flatten() {
        let p = e.path();
        let id = e.file_name().to_string_lossy().to_string();
        if !valid_id(&id) || id == crate::spawns::SPAWN_MOD || carried.contains(id.as_str()) || !p.is_dir() {
            continue;
        }
        let text = fs::read_to_string(mods.join(".installed").join(format!("{id}.toml"))).unwrap_or_default();
        let release = text.lines().any(|l| l.trim() == "release = true")
            || text.lines().find_map(|l| l.trim().strip_prefix("pack = \"")).map_or(false, |n| n.starts_with(RELEASE_NAME));
        // a player's own mod can reuse an id we shipped: only a card shaped like ours is taken away
        let card = fs::read_to_string(p.join("mod.toml")).ok().and_then(|t| toml::from_str::<toml::Table>(&t).ok());
        if card.as_ref().is_some_and(|c| !ours_card(c, &id)) {
            continue;
        }
        if release || (shipped.contains(id.as_str()) && card.is_some()) {
            out.push(id);
        }
    }
    out.sort();
    out
}
/// A mod.toml as our packs ship it: no game-native `format` / `[[item]]` manifest, and its own id (every shipped
/// card has one) is the folder's.
fn ours_card(card: &toml::Table, id: &str) -> bool {
    !card.contains_key("format") && !card.contains_key("item") && card.get("id").and_then(|v| v.as_str()) == Some(id)
}
/// Mods from older releases that the release set beside the launcher no longer has (Problems, REMOVE LEFTOVER MODS):
/// listed first, removed only when the player says so.
pub fn leftover_mods(game: &Path, st: &GameState) -> Res<Vec<String>> {
    if let Some(e) = unsupported_build(st) {
        return Err(e);
    }
    let set = release_set(st);
    let ms: Vec<&PackManifest> = set.iter().map(|x| &x.1).collect();
    if ms.is_empty() || !ms.iter().all(|m| official(m)) {
        return Err("No release pack of these mods is beside the launcher, so there is nothing to compare the mods folder with.".into());
    }
    if base_needed_in(&set) {
        return Err("The release's base pack is not beside the launcher yet (Set up mods fetches it), so the check waits for it.".into());
    }
    Ok(leftovers_in(&game.join("mods"), &ms, &shipped_ids()))
}
/// Takes these mods out of the mods folder: their folders, file lists, load order rows, and the machines the Maps
/// page put on maps from them. Returns what it did.
pub fn remove_leftovers(game: &Path, ids: &[String]) -> Res<String> {
    need_closed(game)?;
    let mods = game.join("mods");
    crate::locked::forget_all();
    let mut rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for id in ids.iter().filter(|id| valid_id(id) && id.as_str() != crate::spawns::SPAWN_MOD) {
        if mods.join(id).is_dir() && fs::remove_dir_all(mods.join(id)).is_err() {
            failed.push(id.clone());
            continue;
        }
        fs::remove_file(mods.join(".installed").join(format!("{id}.toml"))).ok();
        rows.retain(|r| &r.0 != id);
        done.push(id.clone());
    }
    save_order_in(&mods, &rows)?;
    let mut said = if done.is_empty() { "Nothing was removed.".to_string() } else { format!("Removed {} (older releases had {}; this one does not).", done.join(", "), if done.len() == 1 { "it" } else { "them" }) };
    if !failed.is_empty() {
        said.push_str(&format!(" Could not remove {} (a file in use?).", failed.join(", ")));
    }
    if !done.is_empty() && !crate::spawns::read_spawns(game).is_empty() {
        match crate::spawns::drop_missing(game) {
            Ok(d) if !d.is_empty() => said.push_str(&format!(" Taken off your maps: {}.", d.join(", "))),
            Ok(_) => {}
            Err(x) => said.push_str(&format!(" The machines you added to maps could not be written again ({x}).")),
        }
    }
    Ok(said)
}

/// The pack is a release of the official mods: protected and named as one. SET UP MODS takes any pack beside the
/// launcher, and a player's own pack there must never be taken for a release (its mods marked, others removed).
pub(crate) fn is_release(m: &PackManifest) -> bool {
    !m.salt.is_empty() && m.name.starts_with(RELEASE_NAME)
}

/// "made for build 27140130, this is 27184849, same family" when a fitting pack was made on another build.
pub fn family_note(m: &PackManifest, st: &GameState) -> Option<String> {
    let g = st.game?;
    (m.game.build != g.build).then(|| format!("pack made for build {}, this game is build {}, same family", m.game.build, g.build))
}

/// Imports a pack: every file is checked against the manifest's size and SHA-256 as it is unpacked into
/// mods\.incoming; only when all of a pack's mods are whole are they moved into place. `only`: a subset of its mods.
pub fn import_pack(game: &Path, path: &Path, only: Option<&[String]>, allow_plugins: bool, st: &GameState, pr: &Progress) -> Res<ImportReport> {
    import_pack_into(game, &game.join("mods"), path, only, allow_plugins, st, pr)
}
/// The same into any mods folder: a server profile's `profiles\<server>\mods` (2026-11-29), so a server's pack never
/// touches the player's own mods.
pub fn import_pack_into(game: &Path, mods: &Path, path: &Path, only: Option<&[String]>, allow_plugins: bool, st: &GameState, pr: &Progress) -> Res<ImportReport> {
    import_inner(game, mods, path, only, allow_plugins, st, pr, PackImport::Manual)
}
/// A whole pack into a mods folder the way SET UP MODS does it: when the pack is a release, the mods an earlier
/// release put there that it no longer carries go (a server's profile, so online play has the same mod set).
pub fn import_release_into(game: &Path, mods: &Path, path: &Path, allow_plugins: bool, st: &GameState, pr: &Progress) -> Res<ImportReport> {
    import_inner(game, mods, path, None, allow_plugins, st, pr, PackImport::Server)
}
/// The pack named in a mod's file list (mods\.installed\<id>.toml), if any.
pub(crate) fn installed_from(mods: &Path, id: &str) -> Option<String> {
    let t = fs::read_to_string(mods.join(".installed").join(format!("{id}.toml"))).ok()?;
    toml::from_str::<toml::Value>(&t).ok()?.get("pack")?.as_str().map(str::to_string)
}
/// For a release's base or tools pack (1.4.2): the release's order over what is installed. A base pack's mods, then
/// the installed mods of a release tools pack; or the installed mods of the release's other packs, then a tools
/// pack's mods. None for any other pack.
fn split_release_order(mods: &Path, path: &Path, m: &PackManifest, rows: &[(String, bool)]) -> Option<Vec<String>> {
    let kind = pack_kind(path, m);
    if kind == PackKind::Full || !m.name.starts_with(RELEASE_NAME) {
        return None;
    }
    let order = m.setup_order();
    let partner: Vec<String> = rows.iter().map(|r| &r.0).filter(|id| !order.contains(id)).filter(|id| {
        installed_from(mods, id).map_or(false, |n| n.starts_with(RELEASE_NAME) && n.to_ascii_lowercase().contains("tools") == (kind == PackKind::Base))
    }).cloned().collect();
    Some(if kind == PackKind::Base { order.iter().cloned().chain(partner).collect() } else { partner.into_iter().chain(order.iter().cloned()).collect() })
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PackImport<'a> {
    Manual,
    Setup,
    SharedBaseSetup(&'a str),
    Server,
}

#[allow(clippy::too_many_arguments)]
fn import_inner(game: &Path, mods: &Path, path: &Path, only: Option<&[String]>, allow_plugins: bool, st: &GameState, pr: &Progress, mode: PackImport<'_>) -> Res<ImportReport> {
    let m = read_pack(path)?;
    let release = mode != PackImport::Manual && is_release(&m);
    match mode {
        PackImport::SharedBaseSetup(expected) if m.manifest_sha256 == expected => {}
        PackImport::SharedBaseSetup(_) => return Err("The shared base pack changed before setup could read it.".into()),
        _ => pack_fits(&m, st)?,
    }
    need_closed(game)?;
    let chosen: Vec<&PackMod> = m.mods.iter().filter(|md| only.map_or(true, |o| o.contains(&md.id))).collect();
    if chosen.is_empty() {
        return Err("none of the pack's mods was chosen".into());
    }
    let with_code: Vec<String> = chosen.iter().filter(|md| !md.plugins.is_empty()).map(|md| format!("{} ({})", md.id, md.plugins.join(", "))).collect();
    if !with_code.is_empty() && !allow_plugins {
        return Err(format!("this pack carries plug-in DLLs, which is program code that runs inside the game: {}. Import it only if you trust who made it, with plug-ins allowed. Nothing was changed.", with_code.join("; ")));
    }
    let mods = mods.to_path_buf();
    let incoming = mods.join(".incoming");
    if incoming.exists() {
        fs::remove_dir_all(&incoming).map_err(e("clearing mods\\.incoming"))?;
    }
    pr.total.store(chosen.iter().map(|md| md.files.iter().map(|f| f.size).sum::<u64>()).sum(), Ordering::Relaxed);
    pr.done.store(0, Ordering::Relaxed);
    let mut z = open_zip(path)?;
    let mut rep = ImportReport { note: family_note(&m, st), ..Default::default() };
    let result = (|| -> Res<()> {
        for md in &chosen {
            pr.say(&format!("unpacking and checking {}", md.id));
            let dir = incoming.join(&md.id);
            fs::create_dir_all(&dir).map_err(e("making a folder"))?;
            for f in &md.files {
                let name = format!("mods/{}/{}", md.id, f.path);
                let mut zf = z.by_name(&name).map_err(|_| format!("the pack lists {name} but does not hold it"))?;
                let to = dir.join(&f.path);
                fs::create_dir_all(to.parent().unwrap()).map_err(e("making a folder"))?;
                let mut out = io::BufWriter::new(File::create(&to).map_err(e(&name))?);
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 1 << 16];
                let mut n = 0u64;
                loop {
                    let k = zf.read(&mut buf).map_err(|x| format!("{name} could not be unpacked ({x}): the pack file is damaged. Nothing was installed."))?;
                    if k == 0 {
                        break;
                    }
                    n += k as u64;
                    if n > f.size {
                        break;
                    }
                    h.update(&buf[..k]);
                    out.write_all(&buf[..k]).map_err(e(&name))?;
                    pr.done.fetch_add(k as u64, Ordering::Relaxed);
                }
                out.flush().map_err(e(&name))?;
                if n != f.size || hex(&h.finalize()) != f.sha256 {
                    return Err(format!("{name} does not match the pack's own list (size or SHA-256): the pack file is damaged or was changed. Nothing was installed."));
                }
                rep.files += 1;
                rep.bytes += n;
            }
            if !dir.join("mod.toml").is_file() {
                return Err(format!("the pack's mod {} has no mod.toml. Nothing was installed.", md.id));
            }
            // a locked mod: its container must open with this launcher's key and every file in it must decrypt
            // (in memory, then dropped: nothing decrypted is written)
            let cf = dir.join(crate::locked::FILE_NAME);
            // (a mod of a locked pack with nothing but its card, picture and plug-ins has no container)
            if cf.is_file() {
                pr.say(&format!("checking {} (protected)", md.id));
                let k = crate::locked::Container::open(&cf).map_err(|x| format!("{}: {x}. Nothing was installed.", md.id))?;
                k.verify().map_err(|x| format!("{}: {x}. Nothing was installed.", md.id))?;
            }
        }
        Ok(())
    })();
    if let Err(x) = result {
        fs::remove_dir_all(&incoming).ok();
        return Err(x);
    }
    // all whole: move into place, write the file lists, extend the load order
    pr.say("moving the mods into place");
    crate::locked::forget_all();
    fs::create_dir_all(mods.join(".installed")).map_err(e("making mods\\.installed"))?;
    let before: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
    for md in &chosen {
        let dst = mods.join(&md.id);
        // the radio keeps the player's favourites, range and own stations in dt_tools (radio_keep.rs)
        let carried = (md.id == "dt_tools" && dst.exists()).then(|| crate::radio_keep::carry_out(&dst));
        if dst.exists() {
            fs::remove_dir_all(&dst).map_err(e("replacing a mod's folder"))?;
            rep.replaced.push(md.id.clone());
        } else {
            rep.added.push(md.id.clone());
        }
        fs::rename(incoming.join(&md.id), &dst).map_err(e("moving a mod into place"))?;
        if let Some(c) = carried {
            crate::radio_keep::carry_in(&dst, c);
        }
        let mut t = format!("# The files of {} as the pack \"{}\" listed them. Written by the launcher at import; the sideloader checks names and sizes at start.\npack = {}\n", md.id, m.name, toml::Value::String(m.name.clone()));
        if release {
            // a later release that no longer carries this mod takes it away (dropped_by)
            t.push_str("release = true\n");
        }
        for f in &md.files {
            t.push_str(&format!("\n[[file]]\npath = {}\nsize = {}\nsha256 = \"{}\"\n", toml::Value::String(f.path.clone()), f.size, f.sha256));
        }
        fs::write(mods.join(".installed").join(format!("{}.toml", md.id)), t).map_err(e("writing the file list"))?;
    }
    fs::remove_dir_all(&incoming).ok();
    let mut rows = before;
    for id in m.setup_order().iter().filter(|i| chosen.iter().any(|md| &md.id == *i)) {
        match rows.iter_mut().find(|r| &r.0 == id) {
            Some(r) if matches!(mode, PackImport::Manual | PackImport::Server) => r.1 = true,
            // Setup and Update keep the player's existing choice for this mod.
            Some(_) => {}
            None => rows.push((id.clone(), true)),
        }
    }
    // 1.4.1: the pack's mods in the pack's own order, so every player who imported it has the same merged data
    // (the game's data stamp covers it; "game data differs" turned guests away on Ironwood)
    // 1.4.2: a release's base or tools pack, also from the Packs page and in either sequence: the whole release's
    // order, the base pack's mods before the tools pack's
    if let Some(order) = split_release_order(&mods, path, &m, &rows) {
        rows = in_release_order(rows, &order);
    } else if only.is_none() {
        rows = in_release_order(rows, m.setup_order());
    }
    // 1.3.8: a whole release pack takes away the mods the last one had and this one dropped
    if release && mode == PackImport::Server && only.is_none() {
        for id in dropped_by(&mods, &m) {
            pr.say(&format!("removing {id} (the new pack no longer has it)"));
            fs::remove_dir_all(mods.join(&id)).map_err(e("removing a mod the new pack dropped"))?;
            fs::remove_file(mods.join(".installed").join(format!("{id}.toml"))).ok();
            rows.retain(|r| r.0 != id);
            rep.removed.push(id);
        }
    }
    save_order_in(&mods, &rows)?;
    // my_spawns holds its own copy of each map it adds machines to, taken when it was written: after any import
    // (a mod may have changed a map, or gone) it is written again from what is installed now, or a stale copy would
    // stand over the new map and the game would refuse saves made on it
    if mods == game.join("mods") && !crate::spawns::read_spawns(game).is_empty() {
        match crate::spawns::drop_missing(game) {
            Ok(d) => rep.spawns_dropped = d,
            // the mods are in place already: say it, and the Maps page writes my_spawns again on its next change
            Err(x) => rep.note = Some([rep.note.take().unwrap_or_default(), format!("the machines you added to maps could not be written again ({x})")].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("; ")),
        }
    }
    Ok(rep)
}

/// At the launcher's start (1.3.8). An UPDATE runs in the old launcher, so a 1.3.7 set the 1.3.8 release up with its
/// own step, which takes nothing away. The new launcher does it here: the newest release pack beside it, when it is
/// the one set up here (every one of its mods installed), takes away the mods an earlier release put in that it no
/// longer carries, by dropped_by's rules (release mods only, the quarter limit). Nothing while the game runs.
/// Returns what it did, when it did anything.
pub fn tidy_dropped(game: &Path, st: &GameState) -> Option<String> {
    if game_running(game) {
        return None;
    }
    let mods = game.join("mods");
    let set = release_set(st);
    let ms: Vec<&PackManifest> = set.iter().map(|x| &x.1).collect();
    if ms.is_empty() || !ms.iter().all(|m| official(m)) || !ms.iter().all(|m| m.mods.iter().all(|x| mods.join(&x.id).join("mod.toml").is_file())) {
        return None;
    }
    let gone = dropped_by_set(&mods, &ms);
    if gone.is_empty() {
        return None;
    }
    crate::locked::forget_all();
    let mut rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
    let mut done = Vec::new();
    for id in gone {
        if fs::remove_dir_all(mods.join(&id)).is_err() {
            continue;
        }
        fs::remove_file(mods.join(".installed").join(format!("{id}.toml"))).ok();
        rows.retain(|r| r.0 != id);
        done.push(id);
    }
    if done.is_empty() {
        return None;
    }
    let _ = save_order_in(&mods, &rows);
    let mut said = format!("Removed {} (the new mods no longer have {}).", done.join(", "), if done.len() == 1 { "it" } else { "them" });
    if !crate::spawns::read_spawns(game).is_empty() {
        match crate::spawns::drop_missing(game) {
            Ok(d) if !d.is_empty() => said.push_str(&format!(" Taken off your maps: {}.", d.join(", "))),
            Ok(_) => {}
            Err(x) => said.push_str(&format!(" The machines you added to maps could not be written again ({x}).")),
        }
    }
    Some(said)
}

#[derive(Debug, Default)]
pub struct ExportReport {
    pub mods: Vec<String>,
    pub third_party: Vec<String>,
    pub left_out: Vec<String>,
    pub files: usize,
    pub bytes: u64,
    pub pack_bytes: u64,
}

/// Which of `ids` a pack may carry: mods built from another game's own files are left out unless `with_game_files`.
/// A chosen mod that needs one that is not chosen (and is installed) is an error, so a pack is never half a thing.
pub fn export_plan(all: &[ModEntry], ids: &[String], with_game_files: bool) -> Res<(Vec<String>, Vec<String>)> {
    let mut take = Vec::new();
    let mut left = Vec::new();
    for id in ids {
        let Some(m) = all.iter().find(|m| &m.id == id) else { return Err(format!("{id} is not an installed mod")) };
        if m.game_files && !with_game_files {
            left.push(id.clone());
        } else {
            take.push(id.clone());
        }
    }
    for id in &take {
        let m = all.iter().find(|m| &m.id == id).unwrap();
        for d in &m.card.depends {
            if !take.contains(d) {
                return Err(format!("{id} needs the mod {d}, which the pack would not carry{}. Add it or leave {id} out.", if left.contains(d) { " (it is built from another game's files)" } else { "" }));
            }
        }
    }
    // keep the installed load order
    let order: Vec<String> = all.iter().filter(|m| take.contains(&m.id)).map(|m| m.id.clone()).collect();
    Ok((order, left))
}

/// `off`: mods of `ids` the pack carries but leaves out of its load order (1.4.2, the trainer): an import installs them
/// switched off, and later imports leave them as the player set them. Launchers before this read such a pack the same way.
pub fn export_pack(game: &Path, ids: &[String], off: &[String], with_game_files: bool, out: &Path, name: &str, author: &str, pr: &Progress) -> Res<ExportReport> {
    // the pack records the build its mods were made for: the stock exe in this folder says which
    let Some(kg) = game_by_exe(game).0 else {
        return Err(format!("dirttown.exe in {} is not a stock exe this launcher knows (build {}), so the pack could not say which build its mods are for. No pack was written.", game.display(), known_builds()));
    };
    let out_name = out.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if [EXE, PACK, DLL].contains(&out_name.as_str()) || out.is_dir() {
        return Err(format!("{} is not a place for a pack file (a game file's name, or a folder). No pack was written.", out.display()));
    }
    let all = list_mods(game);
    let (order, left_out) = export_plan(&all, ids, with_game_files)?;
    if order.is_empty() {
        return Err("no mod left to put in the pack".into());
    }
    let chosen: Vec<&ModEntry> = order.iter().map(|id| all.iter().find(|m| &m.id == id).unwrap()).collect();
    pr.total.store(chosen.iter().map(|m| m.bytes).sum(), Ordering::Relaxed);
    pr.done.store(0, Ordering::Relaxed);
    let lock = export_locks();
    if !lock {
        // a locked mod never leaves as loose files: it travels only inside a locked pack
        let shut: Vec<&str> = chosen.iter().filter(|m| m.locked.is_some()).map(|m| m.id.as_str()).collect();
        if !shut.is_empty() {
            return Err(format!("{} {} protected (from an official pack), so {} only go into a protected pack, which only the official launcher makes. No pack was written.",
                shut.join(", "), if shut.len() == 1 { "is" } else { "are" }, if shut.len() == 1 { "it can" } else { "they can" }));
        }
    }
    if let Some(m) = chosen.iter().find(|m| matches!(m.locked, Some(Some(_)))) {
        return Err(format!("{}: {}. No pack was written.", m.id, m.locked.clone().flatten().unwrap_or_default()));
    }
    let salt = crate::locked::have_key().then(dtcrypt::random_salt).unwrap_or([0; 16]);
    let tmp = out.with_extension("dtpack.part");
    let enc_tmp = out.with_extension("dtenc.part");
    let mut rep = ExportReport { left_out, ..Default::default() };
    let result = (|| -> Res<()> {
        let mut zw = zip::ZipWriter::new(io::BufWriter::with_capacity(1 << 20, File::create(&tmp).map_err(e(&tmp.display().to_string()))?));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        let mut man = PackManifest {
            format: if lock { PACK_FORMAT_LOCKED } else { PACK_FORMAT },
            salt: if lock { dtcrypt::salt_hex(&salt) } else { String::new() },
            name: name.to_string(),
            author: author.to_string(),
            made_unix: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            made_with: format!("Dirt Town launcher {}", env!("CARGO_PKG_VERSION")),
            sideloader_min: SIDELOADER_VERSION.to_string(),
            game: PackGame { name: kg.name.to_string(), app_id: kg.app_id, build: kg.build, exe_sha256: kg.exe_sha256.to_string(), pack_sha256: kg.pack_sha256.to_string() },
            order: order.iter().filter(|id| !off.contains(id)).cloned().collect(),
            setup_order: None,
            mods: Vec::new(),
            ..Default::default()
        };
        for m in &chosen {
            pr.say(&format!("packing {}", m.id));
            let mut files = crate::locked::walk_all(&game.join("mods").join(&m.id));
            files.retain(|(r, _)| !is_run_output(r));
            let mut pm = PackMod {
                id: m.id.clone(), name: m.card.name.clone(), version: m.card.version.clone(), author: m.card.author.clone(), description: m.card.description.clone(),
                source: m.source_note(), third_party: m.third_party(), game_files: m.game_files, code: m.card.code.clone(), plugins: m.card.plugins.clone(),
                needs_patches: m.card.needs_patches.clone(), depends: m.card.depends.clone(), bytes: 0, locked_files: 0, files: Vec::new(),
            };
            for (rel, _) in &files {
                let low = rel.to_lowercase();
                if [EXE, PACK, "dirttown.exe.orig", "data.pack.orig"].iter().any(|g| low.ends_with(g)) {
                    return Err(format!("{}/{rel} is a game file; a pack never carries the game", m.id));
                }
            }
            // locked: everything but the card, the picture and plug-in DLLs goes into one container, written to a
            // temporary file beside the pack (encrypted, never plain) and then stored in the zip as mods/<id>/mod.dtenc
            // a mod that carries a plug-in stays plain even in a locked pack (2026-12-06, v1.3.3): the plug-in reads its
            // own settings and sounds (dt_*.toml, *.wav, md500e/, skycrane/) from its folder on disk, so in mod.dtenc
            // they would be invisible to it and its modules would stay off. The DLL is plain anyway.
            let plain_mod = !m.card.plugins.is_empty();
            let (files, inner): (Vec<(String, PathBuf)>, Vec<(String, PathBuf)>) = if lock && !plain_mod {
                files.into_iter().partition(|(r, _)| r == "mod.toml" || r == "preview.png" || m.card.plugins.contains(r))
            } else {
                (files, Vec::new())
            };
            if !inner.is_empty() {
                let names: Vec<String> = inner.iter().map(|x| x.0.clone()).collect();
                let mut ef = fs::OpenOptions::new().create(true).truncate(true).read(true).write(true).open(&enc_tmp).map_err(e(&enc_tmp.display().to_string()))?;
                let entries = dtcrypt::write_container(&mut io::BufWriter::new(&mut ef), &salt, &names,
                    |i| crate::locked::read(&inner[i].1).map_err(|x| format!("{}/{}: {x}", m.id, inner[i].0)),
                    |n| { pr.done.fetch_add(n, Ordering::Relaxed); })?;
                drop(ef);
                pm.locked_files = entries.len();
                pm.bytes += entries.iter().map(|x| x.size).sum::<u64>();
                rep.files += entries.len();
                zw.start_file(format!("mods/{}/{}", m.id, crate::locked::FILE_NAME), zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true)).map_err(e("mod.dtenc"))?;
                let mut f = File::open(&enc_tmp).map_err(e("mod.dtenc"))?;
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 1 << 16];
                let mut n = 0u64;
                loop {
                    let k = f.read(&mut buf).map_err(e("mod.dtenc"))?;
                    if k == 0 {
                        break;
                    }
                    h.update(&buf[..k]);
                    zw.write_all(&buf[..k]).map_err(e("mod.dtenc"))?;
                    n += k as u64;
                }
                drop(f);
                fs::remove_file(&enc_tmp).ok();
                pm.files.push(PackFile { path: crate::locked::FILE_NAME.to_string(), size: n, sha256: hex(&h.finalize()) });
            }
            for (rel, p) in files {
                let low = rel.to_lowercase();
                if [EXE, PACK, "dirttown.exe.orig", "data.pack.orig"].iter().any(|g| low.ends_with(g)) {
                    return Err(format!("{}/{rel} is a game file; a pack never carries the game", m.id));
                }
                let in_container = p.ancestors().skip(1).any(|a| a.file_name().map_or(false, |n| n.eq_ignore_ascii_case(crate::locked::FILE_NAME)));
                if in_container && !(lock && plain_mod) {
                    return Err(format!("{}/{rel}: a protected mod's file cannot go into a plain pack", m.id)); // never reached: checked above
                }
                zw.start_file(format!("mods/{}/{rel}", m.id), opts).map_err(e(&rel))?;
                // a plug-in mod installed from an older locked pack: its files come out of its container, in memory
                let mut f: Box<dyn Read> = if in_container {
                    Box::new(io::Cursor::new(crate::locked::read(&p).map_err(e(&rel))?))
                } else {
                    Box::new(File::open(&p).map_err(e(&rel))?)
                };
                let mut h = Sha256::new();
                let mut buf = vec![0u8; 1 << 16];
                let mut n = 0u64;
                loop {
                    let k = f.read(&mut buf).map_err(e(&rel))?;
                    if k == 0 {
                        break;
                    }
                    h.update(&buf[..k]);
                    zw.write_all(&buf[..k]).map_err(e(&rel))?;
                    n += k as u64;
                    pr.done.fetch_add(k as u64, Ordering::Relaxed);
                }
                pm.bytes += n;
                pm.files.push(PackFile { path: rel, size: n, sha256: hex(&h.finalize()) });
            }
            rep.files += pm.files.iter().filter(|f| f.path != crate::locked::FILE_NAME).count();
            rep.bytes += pm.bytes;
            if pm.third_party {
                rep.third_party.push(m.id.clone());
            }
            rep.mods.push(m.id.clone());
            man.mods.push(pm);
        }
        zw.start_file("pack.toml", opts).map_err(e("pack.toml"))?;
        let text = format!("# Dirt Town share pack. Open it with DirtTownLauncher.exe (Packs, Import). It holds mods only, no game file.\n{}", toml::to_string(&man).map_err(e("pack.toml"))?);
        zw.write_all(text.as_bytes()).map_err(e("pack.toml"))?;
        zw.finish().map_err(e("finishing the pack"))?.flush().map_err(e("finishing the pack"))?;
        Ok(())
    })();
    fs::remove_file(&enc_tmp).ok();
    if let Err(x) = result {
        fs::remove_file(&tmp).ok();
        return Err(x);
    }
    fs::rename(&tmp, out).or_else(|_| fs::remove_file(out).and_then(|_| fs::rename(&tmp, out))).map_err(e("writing the pack file"))?;
    rep.pack_bytes = fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    Ok(rep)
}

// ------------------------------------------------------------------ starting the game
/// Starts the game. A copy with a steam_appid.txt (a test copy) is started directly; the Steam install is started
/// through Steam, so Steam's own launch (overlay, play time) is as always. The sideloader loads either way.
fn kept_note(kept: &[PathBuf]) -> String {
    if kept.is_empty() { String::new() } else { format!("; your saves were backed up first in {}", kept.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")) }
}

pub fn play(game: &Path) -> Res<String> {
    if game_running(game) {
        // crash 1882 (2026-12-12): a copy left with no window looks closed to the player
        let stuck = crate::stuck::look(game).iter().any(|l| crate::stuck::judge(l, std::time::Duration::ZERO).is_some());
        return Err(if stuck {
            "Dirt Town is already running, stuck in the background with no window. Use End the stuck Dirt Town on the Play page, then press Play again.".into()
        } else {
            "Dirt Town is already running.".into()
        });
    }
    crate::guard::check(game,&Progress::default(),true)?;
    if which_game(game).is_some_and(|g| matches!(g.build,27366926 | 27535554)) {
        let inv = crate::workshop::scan(game);
        if crate::workshop::prepare::on_play(game, &inv) > 0 {
            crate::guard::check(game,&Progress::default(),true)?;
        }
    }
    // the first start with mods from this launcher: the saves are copied first (1.3.7)
    let kept = crate::spawns::backup_saves_once(game)?;
    if started_directly(game) {
        let child = std::process::Command::new(game.join(EXE)).current_dir(game).spawn().map_err(e("starting dirttown.exe"))?;
        Ok(format!("started dirttown.exe directly (pid {}){}", child.id(), kept_note(&kept)))
    } else {
        // Steam starts an app by its id: the demo and the full game have their own
        let g = which_game(game).ok_or_else(|| format!("which game {} holds could not be told (its exe is no build this launcher knows, and neither its size nor the folder's name says), so Steam was not asked: start it from Steam", game.display()))?;
        std::process::Command::new("cmd").args(["/C", "start", "", &format!("steam://rungameid/{}", g.app_id)]).spawn().map_err(e("asking Steam to start the game"))?;
        Ok(format!("asked Steam to start {} (app {}){}", g.name, g.app_id, kept_note(&kept)))
    }
}
/// A copy with a steam_appid.txt, or a folder outside Steam's libraries (a test copy), is started by its exe.
pub fn started_directly(game: &Path) -> bool {
    game.join("steam_appid.txt").is_file() || !game.to_string_lossy().to_lowercase().contains("steamapps")
}

pub fn open_in_explorer(p: &Path) {
    let _ = std::process::Command::new("explorer").arg(p).spawn();
}

// ------------------------------------------------------------------ the launcher's own settings
#[derive(Deserialize, Serialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub game: String,
    /// the name put on exported packs; empty unless the person types one
    #[serde(default)]
    pub author: String,
    /// look for a new release on GitHub when the launcher starts (None: yes, the default)
    #[serde(default)]
    pub update_check: Option<bool>,
    /// install newer launchers when the game is closed (None: yes, the default)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update_launcher: Option<bool>,
    /// Automatically set up a new or Tools-only installation when Dirt Town is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_setup_mods: Option<bool>,
    /// the first-run tip was closed (1.3.6)
    #[serde(default)]
    pub tip_seen: bool,
    /// the launcher version whose "what's new" was last shown (1.3.6)
    #[serde(default)]
    pub seen_version: String,
    /// the launcher version whose first start after a self-update ran its after-update step (1.4.2), so it runs once
    #[serde(default)]
    pub after_update_for: String,
}
pub(crate) fn config_path() -> Option<PathBuf> {
    // for tests: a settings file of their own, so the person's is neither read nor written
    if let Some(p) = std::env::var_os("DT_LAUNCHER_CONFIG") {
        return Some(PathBuf::from(p));
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("DirtTownLauncher").join("config.toml"))
}
/// The game folder to use when none was named on the command line: the saved setting while it still holds a game,
/// else what Steam's library folders hold, the full game before the demo. The second value says how it was found.
pub fn default_game(cfg: &Config) -> Res<Option<(PathBuf, String)>> {
    if !cfg.game.is_empty() && is_game_folder(Path::new(&cfg.game)) {
        return Ok(Some((PathBuf::from(&cfg.game), "the folder saved in the launcher's settings".to_string())));
    }
    let found = find_games();
    let Some(top) = pick_found(&found)? else { return Ok(None) };
    let others: Vec<String> = found.iter().filter(|f| !same_path(&f.path, &top.path)).map(|f| format!("{} in {}", f.game.name, f.path.display())).collect();
    Ok(Some((top.path.clone(), format!("{} found through Steam{}", top.game.name, if others.is_empty() { String::new() } else { format!("; also there: {} (--game DIR or Settings picks it)", others.join(", ")) }))))
}
pub fn load_config() -> Config {
    config_path().and_then(|p| fs::read_to_string(p).ok()).and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}
fn write_config(path: &Path, c: &Config) -> Res<()> {
    let data = toml::to_string(c).map_err(|e| e.to_string())?;
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut file, data.as_bytes()).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn save_config_checked(c: &Config) -> Res<()> {
    let path = config_path().ok_or("The launcher has no settings folder.")?;
    write_config(&path, c).map_err(|e| format!("Settings could not be saved to {} ({e})", path.display()))
}

pub fn save_config(c: &Config) {
    if let Err(e) = save_config_checked(c) { eprintln!("{e}"); }
}

#[test]
fn settings_replace_an_existing_file_without_leftovers() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings/config.toml");
    write_config(&path, &Config::default()).unwrap();
    let cfg = Config { game: "Dirt Town".into(), ..Config::default() };
    write_config(&path, &cfg).unwrap();
    let saved: Config = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.game, cfg.game);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
}

pub fn mb(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.2} GB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{:.0} KB", (b as f64 / 1024.0).max(1.0))
    }
}

// ------------------------------------------------------------------ reading one file out of the game's data.pack
// (2026-12-06) For the launcher's look: the game's own fonts and logo, read from the player's own game at start, so
// the launcher carries none of the game's files. Read only. DIGP format: past the 4-byte magic every byte is XORed
// with a 32-byte key by (file offset - 4) mod 32; the header names the index; each entry is zlib or stored.
// key: df022f76cac10a0a53bec444b6d5165d27bff9685ee55d3fecd6f75a13d27a8a (tools/digp.py)
const DIGP_KEY: [u8; 32] = [0xdf, 0x02, 0x2f, 0x76, 0xca, 0xc1, 0x0a, 0x0a, 0x53, 0xbe, 0xc4, 0x44, 0xb6, 0xd5, 0x16, 0x5d,
                            0x27, 0xbf, 0xf9, 0x68, 0x5e, 0xe5, 0x5d, 0x3f, 0xec, 0xd6, 0xf7, 0x5a, 0x13, 0xd2, 0x7a, 0x8a];
fn digp_read_at(f: &mut File, off: u64, len: usize) -> Res<Vec<u8>> {
    use std::io::Seek;
    f.seek(io::SeekFrom::Start(off)).map_err(e("data.pack"))?;
    let mut b = vec![0u8; len];
    f.read_exact(&mut b).map_err(e("data.pack"))?;
    for (i, x) in b.iter_mut().enumerate() {
        *x ^= DIGP_KEY[((off - 4 + i as u64) & 31) as usize];
    }
    Ok(b)
}
/// Every file name in the game's data.pack (2026-12-06: the "put machines on any map" page lists the game's own sites).
pub fn game_file_names(game: &Path) -> Res<Vec<String>> {
    let mut f = File::open(game.join(PACK)).map_err(e("data.pack"))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).map_err(e("data.pack"))?;
    if &magic != b"DIGP" {
        return Err("data.pack is not a pack this launcher reads".into());
    }
    let h = digp_read_at(&mut f, 4, 20)?;
    let ioff = u64::from_le_bytes(h[4..12].try_into().unwrap());
    let isz = u64::from_le_bytes(h[12..20].try_into().unwrap());
    if isz > 64 << 20 {
        return Err("data.pack's index is not readable".into());
    }
    let ix = digp_read_at(&mut f, ioff, isz as usize)?;
    let rd = |p: usize, n: usize| ix.get(p..p + n).ok_or_else(|| "data.pack's index is cut short".to_string());
    let count = u32::from_le_bytes(rd(0, 4)?.try_into().unwrap());
    let mut p = 4;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let ln = u16::from_le_bytes(rd(p, 2)?.try_into().unwrap()) as usize;
        p += 2;
        out.push(String::from_utf8_lossy(rd(p, ln)?).to_string());
        p += ln + 25;
    }
    Ok(out)
}

/// One file of the game's data.pack, unpacked, by its name in the pack (e.g. "fonts/Roboto-Bold.ttf").
pub fn read_game_file(game: &Path, name: &str) -> Res<Vec<u8>> {
    let mut f = File::open(game.join(PACK)).map_err(e("data.pack"))?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).map_err(e("data.pack"))?;
    if &magic != b"DIGP" {
        return Err("data.pack is not a pack this launcher reads".into());
    }
    let h = digp_read_at(&mut f, 4, 20)?;
    let ioff = u64::from_le_bytes(h[4..12].try_into().unwrap());
    let isz = u64::from_le_bytes(h[12..20].try_into().unwrap());
    if isz > 64 << 20 {
        return Err("data.pack's index is not readable".into());
    }
    let ix = digp_read_at(&mut f, ioff, isz as usize)?;
    let rd = |p: usize, n: usize| ix.get(p..p + n).ok_or_else(|| "data.pack's index is cut short".to_string());
    let count = u32::from_le_bytes(rd(0, 4)?.try_into().unwrap());
    let mut p = 4;
    for _ in 0..count {
        let ln = u16::from_le_bytes(rd(p, 2)?.try_into().unwrap()) as usize;
        p += 2;
        let nm = rd(p, ln)?;
        p += ln;
        let comp = rd(p, 1)?[0];
        let off = u64::from_le_bytes(rd(p + 1, 8)?.try_into().unwrap());
        let usz = u64::from_le_bytes(rd(p + 9, 8)?.try_into().unwrap());
        let csz = u64::from_le_bytes(rd(p + 17, 8)?.try_into().unwrap());
        p += 25;
        if nm != name.as_bytes() {
            continue;
        }
        if csz > 256 << 20 || usz > 256 << 20 {
            return Err(format!("{name} in data.pack is too big to read here"));
        }
        let raw = digp_read_at(&mut f, off, csz as usize)?;
        if comp == 0 {
            return Ok(raw);
        }
        let mut out = Vec::with_capacity(usz as usize);
        if flate2::read::ZlibDecoder::new(&raw[..]).read_to_end(&mut out).is_ok() && out.len() as u64 == usz {
            return Ok(out);
        }
        out.clear();
        if flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut out).is_ok() && out.len() as u64 == usz {
            return Ok(out);
        }
        return Err(format!("{name} in data.pack could not be unpacked"));
    }
    Err(format!("{name} is not in data.pack"))
}

// ------------------------------------------------------------------ the easy start page (2026-12-06)
// For friends who only have the game and this launcher: the packs that came with the launcher are found by
// themselves, and a mod someone downloaded (a folder or a .zip) goes in with one button.

/// Packs beside the launcher executable or in its `packs` folder.
pub fn bundled_packs() -> Vec<PathBuf> {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return Vec::new() };
    let mut out = Vec::new();
    for d in [dir.clone(), dir.join("packs")] {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        let mut v: Vec<PathBuf> = rd.flatten().map(|x| x.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|ext| PACK_EXTENSIONS.iter().any(|kind| ext.eq_ignore_ascii_case(kind)))).collect();
        v.sort();
        out.extend(v);
    }
    out
}

/// The start page's one button: the sideloader if it is missing, then the pack that came with the launcher (its
/// plug-ins allowed: the pack beside the launcher came with it, and its README names them).
pub fn easy_setup(game: &Path, packs: &[PathBuf], st: &GameState, pr: &Progress) -> Res<String> {
    let set: Vec<(PathBuf, PackManifest)> = packs.iter().map(|p| Ok((p.clone(), read_pack(p)?))).collect::<Res<_>>()?;
    check_tools_version(game, st, &set)?;
    if base_needed_in(&set) && set.iter().any(|(_, m)| staging_tools_needs_base(m)) {
        return Err("The staging Tools pack needs its matching models and maps pack.".into());
    }
    for (p, m) in &set {
        validate_setup_pack(p, m, st, &set)?;
    }
    let mut said = Vec::new();
    // the saves first (1.3.7): a save the game refuses after a change is moved, not lost, but players lose track of it
    pr.say("backing up your saves");
    for d in crate::spawns::backup_saves(game, "before-setup")? {
        said.push(format!("your saves are backed up in {}", d.display()));
    }
    if st.sideloader != Sideloader::Current {
        pr.say("putting version.dll beside the game");
        install_sideloader(game)?;
        said.push("the sideloader is in".to_string());
    }
    // On staging, install the compatibility overrides before mounting the shared base.
    // Preserve the set's canonical load order when applying the installed mods below.
    let mut install_order: Vec<_> = set.iter().collect();
    install_order.sort_by_key(|(_, manifest)| pack_fits(manifest, st).is_err());
    let mut n = 0;
    for (p, m) in install_order {
        let mode = if pack_fits(m, st).is_ok() {
            PackImport::Setup
        } else {
            PackImport::SharedBaseSetup(&m.manifest_sha256)
        };
        let r = import_inner(game, &game.join("mods"), p, None, true, st, pr, mode)?;
        n += r.added.len() + r.replaced.len();
    }
    if !packs.is_empty() {
        said.push(format!("{n} mods installed"));
        let mods = game.join("mods");
        // the whole set's order (base, then tools), so a split release loads like one full pack
        let order = set_order(&set);
        let rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
        save_order_in(&mods, &in_release_order(rows, &order))?;
        let refs: Vec<&PackManifest> = set.iter().map(|(_, manifest)| manifest).collect();
        let gone = dropped_by_set(&mods, &refs);
        if !gone.is_empty() {
            crate::locked::forget_all();
            let mut rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
            let mut done = Vec::new();
            for id in gone {
                pr.say(&format!("removing {id} (the new mods no longer have it)"));
                fs::remove_dir_all(mods.join(&id)).map_err(e("removing a mod the new pack dropped"))?;
                fs::remove_file(mods.join(".installed").join(format!("{id}.toml"))).ok();
                rows.retain(|r| r.0 != id);
                done.push(id);
            }
            save_order_in(&mods, &rows)?;
            said.push(format!("removed {} (the new mods no longer have {})", done.join(", "), if done.len() == 1 { "it" } else { "them" }));
            if !crate::spawns::read_spawns(game).is_empty() {
                if let Ok(d) = crate::spawns::drop_missing(game) {
                    if !d.is_empty() {
                        said.push(format!("taken off your maps: {}", d.join(", ")));
                    }
                }
            }
        }
    }
    #[cfg(feature = "spawner-studio")]
    if crate::updater::studio::supported(game) {
        said.push(crate::updater::studio::install(game,pr,&std::sync::atomic::AtomicBool::new(false))?);
    }
    // a release's game mods go to the data home on the builds that load them only there (1.5.20, home_mods.rs)
    if let Some(s) = crate::home_mods::sync(game) {
        said.push(s);
    }
    if said.is_empty() {
        return Ok("Nothing to do: everything is set up.".into());
    }
    Ok(format!("All set: {}. Press PLAY.", said.join(", ")))
}

/// The pack beside the launcher that fits this game, if any.
pub fn fitting_bundled(st: &GameState) -> Option<PathBuf> {
    bundled_packs().into_iter().find(|p| read_pack(p).map_or(false, |m| pack_fits(&m, st).is_ok()))
}

/// A mod id from a folder or file name someone downloaded: lower case, anything but letters, digits, _ and - made _,
/// no leading _ or . (the sideloader skips those folders). "" when nothing is left.
pub fn id_from_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '_' }).collect();
    let s = s.trim_start_matches(['_', '.', '-']).trim_end_matches('_').to_string();
    s.chars().take(64).collect()
}

/// Adds a mod folder someone downloaded and switches it on (a new folder is off by default once a load order exists).
/// Returns the id it was installed under.
pub fn add_own_folder(game: &Path, src: &Path) -> Res<String> {
    need_closed(game)?;
    let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // a mod.toml with its own id wins over the folder's name
    let card_id = fs::read_to_string(src.join("mod.toml")).ok().and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("id").and_then(|v| v.as_str()).map(id_from_name)).filter(|i| valid_id(i));
    let id = card_id.unwrap_or_else(|| id_from_name(&name));
    if !valid_id(&id) {
        return Err(format!("\"{name}\" could not be turned into a mod name; rename the folder to letters and digits"));
    }
    add_folder(game, src, &id, &BTreeMap::new())?;
    set_enabled(game, &[id.clone()], true)?;
    Ok(id)
}

// ------------------------------------------------------------------ game mods in the data home (1.5.18)
// From Steam build 27290801 (public, 2026-12-10) the game loads its own format-2 mods (mod.toml with `format = 2`
// and [[item]] rows, the Workshop's kind) only from its data home, <home>\mods (%APPDATA%\Dirt Town\<account>\mods),
// and no longer from <game>\mods; the sideloader stops serving them from there on that build. Our own mods (our
// mod.toml) stay in <game>\mods. The game's join check compares the data home's mods by name ("They do not have:
// Liebherr R9400"), so the stamp carries them too.

/// The first Steam build whose game loads format-2 mods only from the data home.
pub const NATIVE_HOME_BUILD: u64 = 27290801;

/// A mod.toml in the game's own format: `format = 2`, or [[item]] rows.
pub fn native_card(card: &toml::Table) -> bool {
    card.get("format").and_then(|v| v.as_integer()) == Some(2) || card.contains_key("item")
}
/// A mod folder whose mod.toml is in the game's own format.
pub fn native_mod_dir(dir: &Path) -> bool {
    fs::read_to_string(dir.join("mod.toml")).is_ok_and(|t| native_card(&card_of(&t)))
}

/// The folder's build without hashing anything: Steam's manifest, else the build of the game the folder seems to hold.
pub fn quick_build(game: &Path) -> Option<u64> {
    let (g, _) = guess_game(game)?;
    steam_build_of(game, g).or(Some(g.build))
}
/// The build to go by for a game whose state was read: Steam's, else the known game's.
pub fn state_build(st: &GameState) -> Option<u64> {
    st.steam_build.or(st.game.map(|g| g.build))
}

/// Where the game's data homes are for this game folder: %APPDATA%\<title>, or <game>\out\home for a copy that has
/// steam_appid.txt (as spawns::homes).
fn home_roots(game: &Path) -> Vec<PathBuf> {
    if game.join("steam_appid.txt").is_file() {
        vec![game.join("out").join("home"), game.join("appdata").join("Dirt Town")]
    } else {
        let title = guess_game(game).map(|g| g.0.name).unwrap_or("Dirt Town");
        std::env::var_os("APPDATA").map(|a| vec![PathBuf::from(a).join(title)]).unwrap_or_default()
    }
}
/// The data home under one root, picked as the game does: the only numeric (Steam account) folder, else the one whose
/// saves changed last (the folder itself when it has no saves folder).
pub fn data_home_in(root: &Path) -> Option<PathBuf> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(root).ok()?.flatten()
        .filter(|d| d.path().is_dir() && { let n = d.file_name().to_string_lossy().to_string(); !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) })
        .map(|d| {
            let p = d.path();
            let saves = p.join("saves");
            let t = fs::metadata(if saves.is_dir() { &saves } else { &p }).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            (t, p)
        }).collect();
    v.sort();
    v.pop().map(|x| x.1)
}
/// The game's data home for this game folder, if the game made one (it does on its first start).
pub fn data_home(game: &Path) -> Option<PathBuf> {
    home_roots(game).iter().find_map(|r| data_home_in(r))
}

/// Where a game mod (format 2) goes for this game.
#[derive(Clone, Debug, PartialEq)]
pub enum NativeTo {
    /// an older build: <game>\mods, as every mod
    Install,
    /// build 27290801 and later: <home>\mods
    Home(PathBuf),
    /// build 27290801 and later, but the game has not made its data home yet
    NoHome,
}
pub fn native_to_for(game: &Path, build: Option<u64>) -> NativeTo {
    if !build.is_some_and(|b| b >= NATIVE_HOME_BUILD) {
        return NativeTo::Install;
    }
    data_home(game).map_or(NativeTo::NoHome, NativeTo::Home)
}
pub fn native_to(game: &Path) -> NativeTo {
    native_to_for(game, quick_build(game))
}
const NO_HOME: &str = "On this build the game loads game mods (format 2) only from its data folder, %APPDATA%\\Dirt Town\\<your number>\\mods, which the game makes on its first start. Start the game once and close it, then try again.";

/// A game mod in the data home's mods folder (the Library shows them, the stamp counts them).
#[derive(Clone, Debug, PartialEq)]
pub struct GameMod {
    /// the folder's name
    pub id: String,
    pub name: String,
    pub version: String,
    pub files: usize,
    pub bytes: u64,
}
/// The game mods in a data home: each folder of <home>\mods holding a mod.toml, by name.
pub fn game_mods_in(home: &Path) -> Vec<GameMod> {
    let mods = home.join("mods");
    mod_folders(&mods).into_iter().filter(|id| mods.join(id).join("mod.toml").is_file()).map(|id| {
        let dir = mods.join(&id);
        let card = card_of(&fs::read_to_string(dir.join("mod.toml")).unwrap_or_default());
        let s = |k: &str| card.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let mut fl = Vec::new();
        walk(&dir, "", &mut fl);
        let bytes = fl.iter().map(|(_, p)| fs::metadata(p).map_or(0, |m| m.len())).sum();
        let name = if s("name").is_empty() { pretty(&id) } else { s("name") };
        let version = card.get("version").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default();
        GameMod { id, name, version, files: fl.len(), bytes }
    }).collect()
}
/// The game mods for this game folder (none when there is no data home).
pub fn game_mods(game: &Path) -> Vec<GameMod> {
    data_home(game).map(|h| game_mods_in(&h)).unwrap_or_default()
}
/// Game mods (format 2) sitting in <game>\mods, which build 27290801 and later no longer loads from there.
pub fn native_in_install(game: &Path) -> Vec<String> {
    let mods = game.join("mods");
    mod_folders(&mods).into_iter().filter(|id| native_mod_dir(&mods.join(id))).collect()
}

/// A folder moved whole: a rename, else (another drive) a copy checked file by file, then the source removed.
fn move_dir(src: &Path, dst: &Path) -> Res<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    let mut fl = Vec::new();
    walk(src, "", &mut fl);
    let r = (|| -> Res<()> {
        for (rel, p) in &fl {
            let to = dst.join(rel);
            fs::create_dir_all(to.parent().unwrap()).map_err(e("making a folder"))?;
            fs::copy(p, &to).map_err(e(rel))?;
            if fs::metadata(&to).map(|m| m.len()).ok() != fs::metadata(p).map(|m| m.len()).ok() {
                return Err(format!("{rel} did not copy whole"));
            }
        }
        Ok(())
    })();
    if let Err(x) = r {
        fs::remove_dir_all(dst).ok();
        return Err(format!("Could not move {}: {x}. It was left where it was.", src.display()));
    }
    fs::remove_dir_all(src).map_err(e(&format!("removing {} after copying it", src.display())))
}

/// Moves game mods (format 2) from <game>\mods to <home>\mods, where build 27290801 and later loads them. Nothing is
/// deleted or written over: a mod whose name is already in the data home is left where it is, and said so. Folders
/// that are not game mods are never moved. Their install records and load-order rows go with them.
pub fn move_native_mods(game: &Path, home: &Path, ids: &[String]) -> Res<String> {
    need_closed(game)?;
    let mods = game.join("mods");
    let to = home.join("mods");
    fs::create_dir_all(&to).map_err(e("making the data folder's mods folder"))?;
    let (mut moved, mut kept) = (Vec::new(), Vec::new());
    for id in ids {
        let src = mods.join(id);
        if !valid_id(id) || !src.is_dir() || !native_mod_dir(&src) {
            continue;
        }
        if to.join(id).exists() {
            kept.push(id.clone());
            continue;
        }
        move_dir(&src, &to.join(id))?;
        fs::remove_file(mods.join(".installed").join(format!("{id}.toml"))).ok();
        moved.push(id.clone());
    }
    if !moved.is_empty() {
        let rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
        save_order_in(&mods, &rows)?;
    }
    let mut said = Vec::new();
    if !moved.is_empty() {
        said.push(format!("Moved the game {} {} to your game data folder, where the game loads {}.", if moved.len() == 1 { "mod" } else { "mods" }, moved.join(", "), if moved.len() == 1 { "it" } else { "them" }));
    }
    if !kept.is_empty() {
        said.push(format!("Left {} in the game's mods folder: your game data folder already has a mod of that name (compare the two and remove one yourself).", kept.join(", ")));
    }
    Ok(said.join(" "))
}

/// One mod found in a .zip a player shared (1.5.12): read from the zip's file list, nothing unpacked yet.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ZipMod {
    /// where the mod sits in the zip: "" (mod.toml at the top), "D11/" or "Wrapper/D11/"
    pub prefix: String,
    pub id: String,
    pub name: String,
    pub version: String,
    /// the card's `source` line (a third-party mod names where it came from)
    pub source: String,
    pub files: usize,
    pub bytes: u64,
    /// a folder with this id is already where it goes: its version and size
    pub existing: Option<(String, u64)>,
    /// a game mod (format 2)
    pub native: bool,
    /// it goes to the data home's mods folder (a game mod on build 27290801 and later)
    pub to_home: bool,
}

/// The most a mod .zip may unpack to, all mods in it together.
pub const ZIP_MAX_BYTES: u64 = 4 << 30;
/// Files a mod never needs, refused inside a mod .zip: programs and scripts.
const ZIP_REFUSED: [&str; 10] = ["exe", "dll", "bat", "ps1", "cmd", "scr", "com", "vbs", "msi", "lnk"];

fn zip_entry_safe(name: &str) -> bool {
    let n = name.replace('\\', "/");
    !n.starts_with('/') && !n.contains(':') && !n.split('/').any(|c| c == "..")
}

fn card_of(text: &str) -> toml::Table {
    toml::from_str::<toml::Table>(text).unwrap_or_default()
}

/// Reads a mod .zip's file list (nothing is unpacked) and finds the mods in it: a folder holding mod.toml (ours, or
/// the game's own format = 2) at the top, one folder down, or inside one wrapper folder. Refuses a zip with unsafe
/// paths, program files, more than ZIP_MAX_BYTES, or no mod at all.
pub fn scan_mod_zip(game: &Path, zip_path: &Path) -> Res<Vec<ZipMod>> {
    scan_mod_zip_to(game, zip_path, &native_to(game))
}
/// The same, with where game mods (format 2) go.
pub fn scan_mod_zip_to(game: &Path, zip_path: &Path, to: &NativeTo) -> Res<Vec<ZipMod>> {
    let mut z = zip::ZipArchive::new(File::open(zip_path).map_err(e(&zip_path.display().to_string()))?)
        .map_err(|_| format!("{} is not a zip file (or it is damaged)", zip_path.display()))?;
    let mut names = Vec::new();
    let mut unsafe_paths = Vec::new();
    let mut programs = Vec::new();
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z.by_index_raw(i).map_err(|x| format!("the zip is damaged ({x})"))?;
        let name = f.name().map_err(|x| format!("Cannot read ZIP entry {i} ({x})"))?.replace('\\', "/");
        if !zip_entry_safe(&name) || f.enclosed_name().is_none() {
            unsafe_paths.push(name);
            continue;
        }
        if !f.is_dir() {
            let ext = name.rsplit('/').next().and_then(|b| b.rsplit_once('.')).map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
            if ZIP_REFUSED.contains(&ext.as_str()) {
                programs.push(name.clone());
            }
            total += f.size();
            names.push((name, f.size()));
        }
    }
    if !unsafe_paths.is_empty() {
        return Err(format!("This zip holds paths that would land outside the mods folder ({}). Nothing was added.", unsafe_paths.join(", ")));
    }
    if !programs.is_empty() {
        return Err(format!("This zip holds program files: {}. A Dirt Town mod never needs a program or a DLL, so the launcher does not add it. Nothing was added.", programs.join(", ")));
    }
    if total > ZIP_MAX_BYTES {
        return Err(format!("This zip unpacks to {}, more than the {} a mod .zip may hold. Nothing was added.", mb(total), mb(ZIP_MAX_BYTES)));
    }
    if names.iter().any(|(n, _)| n == "pack.toml") {
        return Err("This zip is a Dirt Town pack: open it in More, Share a mod pack.".into());
    }
    // the mods: mod.toml at the top is one mod; else each folder one down holding mod.toml; else two down
    let cards: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).filter(|n| n.rsplit('/').next() == Some("mod.toml")).collect();
    let depth = |n: &str| n.matches('/').count();
    let prefixes: Vec<String> = match (0..=2).find(|d| cards.iter().any(|c| depth(c) == *d)) {
        Some(d) => cards.iter().filter(|c| depth(c) == d).map(|c| c[..c.len() - "mod.toml".len()].to_string()).collect(),
        None => {
            let packs: Vec<&str> = names.iter().map(|(n, _)| n.as_str()).filter(|n| PACK_EXTENSIONS.iter().any(|x| n.to_ascii_lowercase().ends_with(&format!(".{x}")))).collect();
            if let Some(p) = packs.first() {
                return Err(format!("This zip has no Dirt Town mod in it, but it holds a pack ({p}): unzip it and open the pack in More, Share a mod pack."));
            }
            return Err("This zip has no Dirt Town mod in it (no mod.toml anywhere).".into());
        }
    };
    let stem = zip_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut out: Vec<ZipMod> = Vec::new();
    for prefix in prefixes {
        let mut text = String::new();
        z.by_name(&format!("{prefix}mod.toml")).map_err(|x| format!("the zip is damaged ({x})"))?
            .take(1 << 20).read_to_string(&mut text).map_err(|_| format!("{prefix}mod.toml is not text"))?;
        let card = card_of(&text);
        let s = |k: &str| card.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let folder = prefix.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
        let id = [id_from_name(&s("id")), id_from_name(&folder), id_from_name(&stem)].into_iter().find(|i| valid_id(i))
            .ok_or_else(|| format!("the mod in \"{prefix}\" has no usable name; rename its folder to letters and digits"))?;
        if out.iter().any(|m| m.id == id) {
            return Err(format!("This zip holds two mods named {id}. Nothing was added."));
        }
        let (files, bytes) = names.iter().filter(|(n, _)| n.starts_with(&prefix)).fold((0, 0), |(f, b), (_, sz)| (f + 1, b + sz));
        let native = native_card(&card);
        let to_home = native && matches!(to, NativeTo::Home(_));
        if native && *to == NativeTo::NoHome {
            return Err(format!("{id} is a game mod (format 2). {NO_HOME} Nothing was added."));
        }
        let dir = match to {
            NativeTo::Home(h) if to_home => h.join("mods").join(&id),
            _ => game.join("mods").join(&id),
        };
        let existing = dir.is_dir().then(|| {
            let v = card_of(&fs::read_to_string(dir.join("mod.toml")).unwrap_or_default()).get("version").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default();
            let mut fl = Vec::new();
            walk(&dir, "", &mut fl);
            (v, fl.iter().map(|(_, p)| fs::metadata(p).map_or(0, |m| m.len())).sum())
        });
        let version = card.get("version").map(|v| v.to_string().trim_matches('"').to_string()).unwrap_or_default();
        let name = if s("name").is_empty() { id.clone() } else { s("name") };
        out.push(ZipMod { prefix, id, name, version, source: s("source"), files, bytes, existing, native, to_home });
    }
    Ok(out)
}

/// Installs the mods `scan_mod_zip` found: each mod's files unpacked (paths checked again, sizes held to what the zip
/// says) into mods\.incoming_zip, then put in mods\<id> so mod.toml sits directly in it. A mod already there is
/// replaced only when its id is in `replace`, else skipped. Added mods are switched on, at the end of the load order.
/// A game mod (format 2) on build 27290801 and later goes to the data home's mods folder instead (1.5.18): the game
/// loads it from there itself, so it has no install record and no load-order row.
pub fn install_mod_zip(game: &Path, zip_path: &Path, replace: &BTreeSet<String>) -> Res<String> {
    install_mod_zip_to(game, zip_path, replace, &native_to(game))
}
pub fn install_mod_zip_to(game: &Path, zip_path: &Path, replace: &BTreeSet<String>, to: &NativeTo) -> Res<String> {
    need_closed(game)?;
    let found = scan_mod_zip_to(game, zip_path, to)?;
    let mut z = zip::ZipArchive::new(File::open(zip_path).map_err(e(&zip_path.display().to_string()))?).map_err(|x| format!("the zip is damaged ({x})"))?;
    let tmp = game.join("mods").join(".incoming_zip");
    let home_mods = match to {
        NativeTo::Home(h) => Some(h.join("mods")),
        _ => None,
    };
    let home_tmp = home_mods.as_ref().map(|m| m.join(".incoming_zip"));
    for t in [Some(&tmp), home_tmp.as_ref()].into_iter().flatten() {
        if t.exists() {
            fs::remove_dir_all(t).map_err(e("clearing .incoming_zip"))?;
        }
    }
    let mut added = Vec::new();
    let mut added_home = Vec::new();
    let mut skipped = Vec::new();
    let r = (|| -> Res<()> {
        for m in &found {
            if m.existing.is_some() && !replace.contains(&m.id) {
                skipped.push(m.id.clone());
                continue;
            }
            let dst = match (&home_tmp, m.to_home) {
                (Some(t), true) => t.join(&m.id),
                _ => tmp.join(&m.id),
            };
            fs::create_dir_all(&dst).map_err(e("making .incoming_zip"))?;
            for i in 0..z.len() {
                let mut f = z.by_index(i).map_err(|x| format!("the zip is damaged ({x})"))?;
                let name = f.name().map_err(|x| format!("Cannot read ZIP entry {i} ({x})"))?.replace('\\', "/");
                let Some(rel) = name.strip_prefix(&m.prefix) else { continue };
                if f.is_dir() || rel.is_empty() {
                    continue;
                }
                if !zip_entry_safe(rel) || f.enclosed_name().is_none() {
                    return Err(format!("the zip holds an unsafe path \"{name}\"; nothing was added"));
                }
                let to = dst.join(rel);
                fs::create_dir_all(to.parent().unwrap()).map_err(e("making a folder"))?;
                let want = f.size();
                let mut out = File::create(&to).map_err(e(&name))?;
                let got = io::copy(&mut (&mut f).take(want + 1), &mut out).map_err(|x| format!("the zip is damaged ({x})"))?;
                if got != want {
                    return Err(format!("{name} is not the size the zip says; the zip is damaged. Nothing was added."));
                }
            }
            if m.to_home { added_home.push(m.id.clone()) } else { added.push(m.id.clone()) }
        }
        crate::locked::forget_all();
        for id in &added {
            add_folder(game, &tmp.join(id), id, &BTreeMap::new())?;
        }
        if let (Some(hm), Some(ht)) = (&home_mods, &home_tmp) {
            for id in &added_home {
                let target = hm.join(id);
                if target.exists() {
                    fs::remove_dir_all(&target).map_err(e(&format!("replacing {id} in your game data folder")))?;
                }
                fs::rename(ht.join(id), &target).map_err(e(&format!("putting {id} in your game data folder")))?;
            }
        }
        Ok(())
    })();
    fs::remove_dir_all(&tmp).ok();
    if let Some(t) = &home_tmp {
        fs::remove_dir_all(t).ok();
    }
    r?;
    // on, and last in the load order (my_spawns stays after everything)
    let mut rows: Vec<(String, bool)> = list_mods(game).into_iter().map(|x| (x.id, x.on)).filter(|r| !added.contains(&r.0)).collect();
    let at = rows.iter().position(|r| r.0 == crate::spawns::SPAWN_MOD).unwrap_or(rows.len());
    for (k, id) in added.iter().enumerate() {
        rows.insert(at + k, (id.clone(), true));
    }
    save_order(game, &rows)?;
    let mut said = if added.is_empty() && added_home.is_empty() { "Nothing was added.".to_string() } else if added.is_empty() { String::new() } else { format!("Added {} and switched {} on. {} load the next time the game starts.", added.join(", "), if added.len() == 1 { "it" } else { "them" }, if added.len() == 1 { "It" } else { "They" }) };
    if !added_home.is_empty() {
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&format!("Put the game {} {} in your game data folder (%APPDATA%\\Dirt Town\\<your number>\\mods), where the game loads {} on this build.", if added_home.len() == 1 { "mod" } else { "mods" }, added_home.join(", "), if added_home.len() == 1 { "it" } else { "them" }));
    }
    if !skipped.is_empty() {
        said.push_str(&format!(" Kept the installed {}.", skipped.join(", ")));
    }
    Ok(said)
}

// ------------------------------------------------------------------ FIX MY INSTALL (1.5.13)

/// What FIX MY INSTALL would change, worked out first (the release mods hashed) and shown before anything happens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FixPlan {
    game_path: PathBuf,
    build: Option<u64>,
    manifests: Vec<String>,
    /// the release set's pack files and names, in install order
    pub packs: Vec<(PathBuf, String)>,
    /// mods from older releases this one no longer has (leftover_mods)
    pub leftovers: Vec<String>,
    /// release mods with no folder
    pub missing: Vec<String>,
    /// release mods whose files are not the pack's (a listed file gone, or another size or SHA-256)
    pub changed: Vec<String>,
    /// version.dll is not the launcher's own sideloader (or the kept one for this build)
    pub sideloader: bool,
    /// the release's mods in the release's order
    pub release: Vec<String>,
    /// mods the player added (not shipped by us, not in the release): kept, off unless they keep them on
    pub own: Vec<String>,
    /// release mods that are off now
    pub release_off: Vec<String>,
    /// game mods (format 2) in <game>\mods, which build 27290801 and later no longer loads from there: moved to the
    /// data home's mods folder (`native_home`) when the player ticks them in the list
    pub move_native: Vec<String>,
    pub native_home: Option<PathBuf>,
    /// the same when the game has no data home yet: only named
    pub native_no_home: Vec<String>,
}
impl FixPlan {
    pub fn repairs(&self) -> Vec<String> {
        self.missing.iter().chain(&self.changed).cloned().collect()
    }
}

/// Whether a mod folder holds the files a pack lists for it (path, size, SHA-256). Files the pack does not list are
/// left out of it: plug-ins keep small settings files beside their DLL (dt_tools\dt_radio_radius.txt).
pub fn mod_files_match(dir: &Path, files: &[PackFile]) -> bool {
    files.iter().all(|f| {
        let p = dir.join(&f.path);
        fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == f.size) && sha_file(&p).is_ok_and(|h| h.eq_ignore_ascii_case(&f.sha256))
    })
}

/// The release's file list for each of its mods: the last pack of the set that carries a mod wins, as on install.
fn release_files(set: &[(PathBuf, PackManifest)]) -> BTreeMap<String, (usize, Vec<PackFile>)> {
    let mut out = BTreeMap::new();
    for (i, (_, m)) in set.iter().enumerate() {
        for md in &m.mods {
            out.insert(md.id.clone(), (i, md.files.clone()));
        }
    }
    out
}

/// Step one may cache verified archives, but never changes installed mods.
pub fn fix_plan(game: &Path, st: &GameState, pr: &Progress, stop: &std::sync::atomic::AtomicBool) -> Res<FixPlan> {
    if let Some(e) = unsupported_build(st) {
        return Err(e);
    }
    crate::updater::repair::cancelled(stop)?;
    pr.say("looking for repair packs");
    let set = crate::updater::repair::packs(game, st, pr, stop)?;
    crate::updater::repair::cancelled(stop)?;
    let plan = fix_plan_with(game, st, &set, &shipped_ids(), &native_to_for(game, state_build(st)), pr)?;
    crate::updater::repair::cancelled(stop)?;
    Ok(plan)
}
/// The game updated to a build no release of the mods supports (2026-12-10): no release pack fits it, so the checks
/// that compare against one say so, instead of asking for packs or an UPDATE that cannot help yet.
pub fn unsupported_build(st: &GameState) -> Option<String> {
    st.updated_to().map(|b| format!("This launcher does not support Steam build {b}. Press UPDATE to check for a compatible release. You can still play without mods."))
}
fn fix_plan_with(game: &Path, st: &GameState, set: &[(PathBuf, PackManifest)], shipped: &BTreeSet<&str>, to: &NativeTo, pr: &Progress) -> Res<FixPlan> {
    check_tools_version(game, st, set)?;
    let ms: Vec<&PackManifest> = set.iter().map(|x| &x.1).collect();
    if ms.is_empty() || !ms.iter().all(|m| official(m)) {
        return Err("No compatible official repair packs are available for this build. Check for a launcher update.".into());
    }
    if base_needed_in(set) {
        return Err("The matching base pack is unavailable. Check your connection and press Fix my mods again.".into());
    }
    let mods = game.join("mods");
    let release = set_order(set);
    let files = release_files(set);
    let mut plan = FixPlan {
        game_path: game.to_owned(),
        build: state_build(st),
        manifests: set.iter().map(|(_,m)|m.manifest_sha256.clone()).collect(),
        packs: set.iter().map(|(p, m)| (p.clone(), m.name.clone())).collect(),
        leftovers: leftovers_in(&mods, &ms, shipped),
        sideloader: st.sideloader != Sideloader::Current,
        ..Default::default()
    };
    let mut ids: Vec<&String> = files.keys().collect();
    ids.sort_by_key(|id| release.iter().position(|r| r == *id).unwrap_or(usize::MAX));
    pr.total.store(ids.len() as u64, Ordering::Relaxed);
    for (k, id) in ids.iter().enumerate() {
        pr.say(&format!("checking {id}"));
        pr.done.store(k as u64, Ordering::Relaxed);
        let dir = mods.join(id);
        if !dir.join("mod.toml").is_file() {
            plan.missing.push((*id).clone());
        } else if !mod_files_match(&dir, &files[*id].1) {
            plan.changed.push((*id).clone());
        }
    }
    let rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
    plan.release = release.iter().filter(|id| files.contains_key(*id)).cloned().collect();
    plan.release.extend(files.keys().filter(|id| !release.contains(id)).cloned());
    plan.release_off = rows.iter().filter(|r| !r.1 && files.contains_key(&r.0)).map(|r| r.0.clone()).collect();
    let natives: Vec<String> = match to {
        NativeTo::Install => Vec::new(),
        _ => native_in_install(game).into_iter().filter(|id| !files.contains_key(id) && !plan.leftovers.contains(id)).collect(),
    };
    plan.own = rows.iter().map(|r| &r.0).filter(|id| !files.contains_key(*id) && !plan.leftovers.contains(id) && !natives.contains(id) && id.as_str() != crate::spawns::SPAWN_MOD).cloned().collect();
    match to {
        NativeTo::Home(h) => {
            plan.move_native = natives;
            plan.native_home = Some(h.clone());
        }
        NativeTo::NoHome => plan.native_no_home = natives,
        NativeTo::Install => {}
    }
    Ok(plan)
}

/// The load order after FIX MY INSTALL: every release mod on, in the release's order; the player's own mods after
/// them in the order they had, off unless `keep_own_on`; my_spawns (the Maps page's machines) last, as it was.
pub fn fix_rows(rows: &[(String, bool)], release: &[String], keep_own_on: bool) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = release.iter().map(|id| (id.clone(), true)).collect();
    for r in rows.iter().filter(|r| !release.contains(&r.0) && r.0 != crate::spawns::SPAWN_MOD) {
        out.push((r.0.clone(), keep_own_on && r.1));
    }
    if let Some(s) = rows.iter().find(|r| r.0 == crate::spawns::SPAWN_MOD) {
        out.push(s.clone());
    }
    out
}

/// FIX MY INSTALL, step two, after the player saw the plan: leftovers out, missing or changed release mods put in
/// again from the release packs (only those), the launcher's own version.dll, every release mod on in the release's
/// order, the player's own mods kept (off unless `keep_own_on`), the game mods in `move_ids` (of plan.move_native,
/// the ones the player ticked) moved to the data home. Saves are not touched. Returns the summary.
pub fn fix_install(game: &Path, st: &GameState, plan: &FixPlan, keep_own_on: bool, move_ids: &[String], pr: &Progress) -> Res<String> {
    let set: Vec<(PathBuf, PackManifest)> = plan.packs.iter().map(|(p, _)| Ok((p.clone(), read_pack(p)?))).collect::<Res<_>>()?;
    need_closed(game)?;
    let current = game_state(game);
    if game != plan.game_path || current.stock_game().is_none() || state_build(&current) != plan.build
        || state_build(st) != plan.build || !set.iter().map(|(_,m)| &m.manifest_sha256).eq(plan.manifests.iter()) {
        return Err("The installation or packs changed. Press Fix my mods again.".into());
    }
    check_tools_version(game, &current, &set)?;
    crate::updater::repair::recheck(&current, &set, pr)?;
    let result=fix_install_with(game, &current, &set, plan, keep_own_on, move_ids, pr)?;
    #[cfg(feature = "spawner-studio")]
    if crate::updater::studio::supported(game) {
        return Ok(format!("{} {}",result,crate::updater::studio::install(game,pr,&std::sync::atomic::AtomicBool::new(false))?));
    }
    Ok(result)
}
fn fix_install_with(game: &Path, st: &GameState, set: &[(PathBuf, PackManifest)], plan: &FixPlan, keep_own_on: bool, move_ids: &[String], pr: &Progress) -> Res<String> {
    need_closed(game)?;
    let mods = game.join("mods");
    let mut said = Vec::new();
    let moving: Vec<String> = move_ids.iter().filter(|id| plan.move_native.contains(id)).cloned().collect();
    if let (Some(home), false) = (&plan.native_home, moving.is_empty()) {
        pr.say("moving game mods to your game data folder");
        said.push(move_native_mods(game, home, &moving)?);
    }
    if !plan.leftovers.is_empty() {
        pr.say("removing leftover mods");
        said.push(remove_leftovers(game, &plan.leftovers)?);
    }
    let repairs = plan.repairs();
    if !repairs.is_empty() {
        let files = release_files(set);
        for (i, (p, m)) in set.iter().enumerate() {
            let here: Vec<String> = repairs.iter().filter(|id| files.get(*id).is_some_and(|f| f.0 == i)).cloned().collect();
            if here.is_empty() {
                continue;
            }
            pr.say(&format!("putting back {}", here.join(", ")));
            let mode = if pack_fits(m, st).is_ok() { PackImport::Setup } else { PackImport::SharedBaseSetup(&m.manifest_sha256) };
            import_inner(game, &mods, p, Some(&here), true, st, pr, mode)?;
        }
        said.push(format!("Put back {} from the release packs.", repairs.join(", ")));
    }
    if plan.sideloader {
        pr.say("putting the launcher's version.dll beside the game");
        install_sideloader(game)?;
        said.push("version.dll is the launcher's own again.".into());
    }
    let rows: Vec<(String, bool)> = list_mods_in(&mods).into_iter().map(|x| (x.id, x.on)).collect();
    let rows = fix_rows(&rows, &plan.release, keep_own_on);
    save_order_in(&mods, &rows)?;
    if mods == game.join("mods") {
        said.extend(crate::home_mods::sync(game));
    }
    Ok(said.join(" "))
}

/// What the game itself logged about its data stamp (dirttown.log): the last stamp it worked out when a lobby was
/// made ("data stamp: bd2ac13a94b895fe over ... in 24493 ms"), and the last join it turned away for another stamp
/// ("net: a joiner's data stamps 43413b68dd6f3f94 and this tree's bd2ac13a94b895fe, turned away"): (theirs, ours).
/// Only the hex stamps are kept: nothing else from the log (no Steam ids) is shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameStamps {
    pub hosted: Option<String>,
    pub turned_away: Option<(String, String)>,
}
fn hex_word(w: Option<&str>) -> Option<String> {
    let w = w?.trim_matches(|c: char| !c.is_ascii_hexdigit());
    (w.len() >= 8 && w.len() <= 64 && w.bytes().all(|b| b.is_ascii_hexdigit())).then(|| w.to_ascii_lowercase())
}
/// The same from a log's text; later lines win.
pub fn parse_game_stamps(text: &str, into: &mut GameStamps) {
    for line in text.lines() {
        if let Some(rest) = line.split_once("data stamp: ").map(|x| x.1) {
            if let Some(h) = hex_word(rest.split_whitespace().next()) {
                into.hosted = Some(h);
            }
        }
        if line.contains("turned away") {
            if let Some(rest) = line.split_once("data stamps ").map(|x| x.1) {
                let theirs = hex_word(rest.split_whitespace().next());
                let ours = rest.split_once("tree's ").and_then(|x| hex_word(x.1.split_whitespace().next()));
                if let (Some(t), Some(o)) = (theirs, ours) {
                    into.turned_away = Some((t, o));
                }
            }
        }
    }
}
/// The game's log folder: %APPDATA%\<title> for the full game (its dirttown.log and dirttown.prev.log), the game's
/// out\home for the demo.
pub fn game_stamps(game: &Path) -> GameStamps {
    let dirs: Vec<PathBuf> = if game.join("steam_appid.txt").is_file() {
        vec![game.join("out").join("home"), game.to_path_buf()]
    } else {
        let title = guess_game(game).map(|g| g.0.name).unwrap_or("Dirt Town");
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(title)).into_iter().chain([game.to_path_buf()]).collect()
    };
    let mut out = GameStamps::default();
    for d in dirs {
        for f in ["dirttown.prev.log", "dirttown.log"] {
            if let Ok(t) = fs::read(d.join(f)) {
                parse_game_stamps(&String::from_utf8_lossy(&t), &mut out);
            }
        }
    }
    out
}

/// The "Ready for online" line: the enabled mods in load order with a short hash of each one's files, and one stamp
/// over all of it and the Steam build. Two players with the same stamp load the same mod files in the same order.
/// A release mod's hash covers the files its pack lists (plug-ins' own settings files beside them are left out); a
/// player's own mod's covers all its files but logs and run output.
pub fn mod_stamp(game: &Path, st: &GameState, pr: &Progress) -> String {
    mod_stamp_with(game, st, data_home(game).as_deref(), pr)
}
/// The same with the data home whose game mods it adds ("game id=hash,...").
pub fn mod_stamp_with(game: &Path, st: &GameState, home: Option<&Path>, pr: &Progress) -> String {
    let mods = game.join("mods");
    let lists: BTreeMap<String, Vec<String>> = fs::read_dir(mods.join(".installed")).into_iter().flatten().flatten().filter_map(|e| {
        let id = e.path().file_stem()?.to_string_lossy().to_string();
        let t: toml::Table = toml::from_str(&fs::read_to_string(e.path()).ok()?).ok()?;
        let paths = t.get("file")?.as_array()?.iter().filter_map(|f| f.get("path")?.as_str().map(str::to_string)).collect();
        Some((id, paths))
    }).collect();
    let on: Vec<String> = list_mods_in(&mods).into_iter().filter(|m| m.on).map(|m| m.id).collect();
    let mut parts = Vec::new();
    for (k, id) in on.iter().enumerate() {
        pr.say(&format!("stamping {id}"));
        pr.done.store(k as u64, Ordering::Relaxed);
        let dir = mods.join(id);
        let files: Vec<String> = match lists.get(id) {
            Some(l) => l.clone(),
            None => {
                let mut v = Vec::new();
                walk(&dir, "", &mut v);
                v.into_iter().map(|(r, _)| r).filter(|r| !is_run_output(r)).collect()
            }
        };
        parts.push(format!("{id}={}", files_hash8(&dir, files)));
    }
    // the visual update changes what the mods above load, so both players need the same one
    let visual: Vec<String> = dtcrypt::visual::files(&mods).iter().chain([&dtcrypt::look::file(&mods)]).filter(|f| f.is_file()).filter_map(|f| f.strip_prefix(&mods).ok())
        .map(|f| f.to_string_lossy().replace('\\', "/")).collect();
    if !visual.is_empty() {
        parts.push(format!("visual_update={}", files_hash8(&mods, visual)));
    }
    let build = st.steam_build.or_else(|| st.stock_game().map(|g| g.build)).map_or("?".to_string(), |b| b.to_string());
    let mut body = format!("build {build} mods {}", parts.join(","));
    // the game's own mods in the data home (1.5.18), by folder; left out when there are none, so stamps without any
    // stay as they were
    let game_parts: Vec<String> = home.map(|h| game_mods_in(h)).unwrap_or_default().into_iter().map(|m| {
        let dir = h_mods(home.unwrap()).join(&m.id);
        let mut v = Vec::new();
        walk(&dir, "", &mut v);
        format!("{}={}", m.id, files_hash8(&dir, v.into_iter().map(|(r, _)| r).filter(|r| !is_run_output(r)).collect()))
    }).collect();
    if !game_parts.is_empty() {
        body.push_str(&format!(" game {}", game_parts.join(",")));
    }
    format!("DT-STAMP {} {body}", &sha_bytes(body.as_bytes())[..12])
}
fn h_mods(home: &Path) -> PathBuf {
    home.join("mods")
}
/// A short hash of some files of a folder: path, size and SHA-256 of each, sorted by path.
fn files_hash8(dir: &Path, mut files: Vec<String>) -> String {
    files.sort();
    let mut h = Sha256::new();
    for f in &files {
        let p = dir.join(f);
        h.update(format!("{f}\t{}\t{}\n", fs::metadata(&p).map_or(0, |m| m.len()), sha_file(&p).unwrap_or_default()).as_bytes());
    }
    hex(&h.finalize())[..8].to_string()
}

#[cfg(test)]
mod order_tests {
    #[test]
    fn run_output_stays_out_of_packs() {
        for r in ["dt_breaker.log", "sites/x/DT_WINGS.LOG", "crash.dmp", "a.mdmp", "big.mesh.part", "x.tmp", "Thumbs.db", "desktop.ini"] {
            assert!(super::is_run_output(r), "{r}");
        }
        for r in ["mod.toml", "dt_breaker.dll", "machines/grader.mesh", "logs.toml", "catalog/log_truck.toml", "preview.png"] {
            assert!(!super::is_run_output(r), "{r}");
        }
    }
    use super::*;

    const RELEASE: [&str; 6] = ["a", "b", "c", "d", "t1", "t2"];

    fn pack(dir: &Path, file: &str, name: &str, made: u64, ids: &[&str]) -> PathBuf {
        pack_off(dir, file, name, made, ids, &[])
    }
    /// `off`: carried, but out of the pack's order (export --off)
    fn pack_off(dir: &Path, file: &str, name: &str, made: u64, ids: &[&str], off: &[&str]) -> PathBuf {
        let path = dir.join(file);
        let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let mut m = PackManifest { format: PACK_FORMAT, name: name.into(), made_unix: made, order: ids.iter().filter(|s| !off.contains(s)).map(|s| s.to_string()).collect(), ..Default::default() };
        for id in ids {
            let body = format!("name = \"{id}\"\n");
            z.start_file(format!("mods/{id}/mod.toml"), opt).unwrap();
            z.write_all(body.as_bytes()).unwrap();
            m.mods.push(PackMod { id: id.to_string(), files: vec![PackFile { path: "mod.toml".into(), size: body.len() as u64, sha256: hex(&Sha256::digest(body.as_bytes())) }], ..Default::default() });
        }
        z.start_file("pack.toml", opt).unwrap();
        z.write_all(toml::to_string(&m).unwrap().as_bytes()).unwrap();
        z.finish().unwrap();
        path
    }

    fn st() -> GameState {
        GameState { game: None, sure: false, told_by: "", steam_build: None, steam_beta: None, exe: FileState::Stock, pack: FileState::Stock,
            exe_orig: false, pack_orig: false, sideloader: Sideloader::Current, old_route: Vec::new() }
    }

    /// A fake game folder (steam_appid.txt keeps the save backup inside it) with these mods in this load order.
    fn game(root: &Path, name: &str, order: &[&str]) -> PathBuf {
        let g = root.join(name);
        fs::create_dir_all(g.join("mods")).unwrap();
        fs::write(g.join("steam_appid.txt"), "0").unwrap();
        for id in order {
            fs::create_dir_all(g.join("mods").join(id)).unwrap();
            fs::write(g.join("mods").join(id).join("mod.toml"), format!("name = \"{id}\"\n")).unwrap();
        }
        let rows: Vec<(String, bool)> = order.iter().map(|s| (s.to_string(), true)).collect();
        save_order(&g, &rows).unwrap();
        g
    }

    fn order(g: &Path) -> Vec<String> {
        list_mods(g).into_iter().filter(|m| m.on).map(|m| m.id).collect()
    }
    fn release_only(v: &[String]) -> Vec<String> {
        v.iter().filter(|id| RELEASE.contains(&id.as_str())).cloned().collect()
    }
    fn loadorder(g: &Path) -> String {
        fs::read_to_string(g.join("mods").join("loadorder.toml")).unwrap()
    }

    fn carrying(name: &str, salt: &str, ids: &[&str]) -> PackManifest {
        PackManifest {
            name: name.into(), salt: salt.into(),
            game: PackGame { name: FULL.name.into(), app_id: FULL.app_id, build: FULL.build,
                exe_sha256: FULL.exe_sha256.into(), pack_sha256: FULL.pack_sha256.into() },
            mods: ids.iter().map(|id| PackMod { id: id.to_string(), ..Default::default() }).collect(),
            ..Default::default()
        }
    }
    /// mods: a, b (carried), old_one (shipped before, no file list), rec_old (a file list marks it a release mod),
    /// liebherr_r9400 (the player's own), my_spawns, and no_card (a shipped id with no mod.toml)
    fn leftover_game(root: &Path) -> PathBuf {
        let g = game(root, "left", &["a", "b", "old_one", "rec_old", "liebherr_r9400", "my_spawns", "reused", "other_id"]);
        for id in ["a", "b", "old_one", "rec_old"] {
            fs::write(g.join("mods").join(id).join("mod.toml"), format!("id = \"{id}\"
version = \"1.0.0\"
")).unwrap();
        }
        // shipped ids a player reused: a game-native manifest, and a card naming another id
        fs::write(g.join("mods").join("reused").join("mod.toml"), "format = 2
id = \"reused\"

[[item]]
id = \"reused\"
file = \"r.toml\"
").unwrap();
        fs::write(g.join("mods").join("other_id").join("mod.toml"), "id = \"something_else\"
").unwrap();
        fs::create_dir_all(g.join("mods").join("no_card")).unwrap();
        fs::create_dir_all(g.join("mods").join(".installed")).unwrap();
        fs::write(g.join("mods").join(".installed").join("rec_old.toml"), "pack = \"x\"
release = true
").unwrap();
        g
    }

    #[test]
    fn leftovers_are_shipped_ids_the_release_set_no_longer_carries() {
        let root = std::env::temp_dir().join(format!("dtl_left_a_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let g = leftover_game(root.as_path());
        let mods = g.join("mods");
        let shipped: std::collections::BTreeSet<&str> = ["a", "b", "old_one", "no_card", "reused", "other_id"].into_iter().collect();
        let base = carrying("Dirt Town mods (full game), base 1.4.5", "signed", &["a"]);
        let public = carrying("Dirt Town 1.5.10 public game update", "", &["b"]);
        // the 1.5.x public update pack counts as ours (it did not before, so nothing was dropped from 1.5.2 on)
        assert_eq!(leftovers_in(&mods, &[&base, &public], &shipped), ["old_one", "rec_old"]);
        let tools = carrying("Dirt Town mods (full game), tools 1.4.8", "signed", &["b"]);
        assert_eq!(leftovers_in(&mods, &[&base, &tools], &shipped), ["old_one", "rec_old"]);
        // a tools pack without its base carries a tenth of the release: nothing is a leftover against it
        assert!(leftovers_in(&mods, &[&public], &shipped).is_empty());
        assert!(leftovers_in(&mods, &[&tools], &shipped).is_empty());
        // a player's own pack, or a set with one in it, is never a release
        let friend = carrying("My machines", "", &["a", "b"]);
        assert!(leftovers_in(&mods, &[&friend], &shipped).is_empty());
        assert!(leftovers_in(&mods, &[&base, &friend], &shipped).is_empty());
        // a full release carrying everything leaves nothing
        let full = carrying("Dirt Town mods (full game), 1.4.1", "signed", &["a", "b", "old_one", "rec_old"]);
        assert!(leftovers_in(&mods, &[&full], &shipped).is_empty());
    }

    #[test]
    fn shipped_ids_hold_old_release_mods_and_no_player_mods() {
        let ids = shipped_ids();
        assert!(ids.len() >= 90, "{}", ids.len());
        for id in ["mixer", "players8", "trainer", "wilson_creek_gorge", "dt_tools", "emberfall_valley"] {
            assert!(ids.contains(id), "{id}");
        }
        for id in ["liebherr_r9400", "my_spawns", "hitachi_zx350", "screening_bucket"] {
            assert!(!ids.contains(id), "{id}");
        }
        assert!(ids.iter().all(|id| valid_id(id)));
    }

    #[test]
    fn update_drops_old_shipped_mods_without_file_lists_but_not_the_players() {
        let root = std::env::temp_dir().join(format!("dtl_left_b_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let g = root.as_path().join("g");
        let mut ids: Vec<String> = (0..20).map(|i| format!("m{i}")).collect();
        ids.extend(["mixer", "players8", "liebherr_r9400"].map(String::from));
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let g2 = game(root.as_path(), "g", &refs);
        assert_eq!(g, g2);
        for id in &refs {
            fs::write(g.join("mods").join(id).join("mod.toml"), format!("id = \"{id}\"
")).unwrap();
        }
        fs::write(g.join("mods").join("liebherr_r9400").join("mod.toml"), "format = 2
id = \"liebherr_r9400\"
").unwrap();
        let carried: Vec<&str> = refs[..20].to_vec();
        let base = carrying("Dirt Town mods (full game), base 1.4.5", "signed", &carried[..15]);
        let public = carrying("Dirt Town 1.5.10 public game update", "", &carried[15..]);
        // mixer and players8 came from 1.3.x and 1.5.1 (in shipped_ids.txt), with no file list
        assert_eq!(dropped_by_set(&g.join("mods"), &[&base, &public]), ["mixer", "players8"]);
        // the quarter limit still stands for the automatic step
        let small = carrying("Dirt Town mods (full game), base 1.4.5", "signed", &carried[..3]);
        let small_pub = carrying("Dirt Town 1.5.10 public game update", "", &carried[3..4]);
        assert!(dropped_by_set(&g.join("mods"), &[&small, &small_pub]).is_empty());
    }

    #[test]
    fn remove_leftovers_takes_folders_lists_and_rows_and_keeps_the_rest() {
        let root = std::env::temp_dir().join(format!("dtl_left_c_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let g = leftover_game(root.as_path());
        let said = remove_leftovers(&g, &["old_one".to_string(), "rec_old".to_string(), "my_spawns".to_string(), "..".to_string()]).unwrap();
        assert!(said.starts_with("Removed old_one, rec_old"), "{said}");
        let mods = g.join("mods");
        assert!(!mods.join("old_one").exists() && !mods.join("rec_old").exists());
        assert!(!mods.join(".installed").join("rec_old.toml").exists());
        for keep in ["a", "b", "liebherr_r9400", "my_spawns"] {
            assert!(mods.join(keep).join("mod.toml").is_file(), "{keep}");
        }
        let lo = loadorder(&g);
        assert!(!lo.contains("old_one") && !lo.contains("rec_old") && lo.contains("liebherr_r9400"), "{lo}");
    }

    fn mod_zip(root: &Path, file: &str, entries: &[(&str, &str)]) -> PathBuf {
        let path = root.join(file);
        let mut z = zip::ZipWriter::new(File::create(&path).unwrap());
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, body) in entries {
            z.start_file(*name, opt).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        path
    }
    fn zip_root(n: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("dtl_zip_{n}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let g = game(&root, "g", &["a", "my_spawns"]);
        (root, g)
    }

    #[test]
    fn zip_with_a_mod_at_the_top_goes_in_on_and_last() {
        let (root, g) = zip_root("top");
        let z = mod_zip(&root, "D11.zip", &[("mod.toml", "name = \"Cat D11\"\nversion = \"1.2\"\nsource = \"FS22 mod by someone\"\n"), ("machines/d11.toml", "x = 1\n")]);
        let found = scan_mod_zip(&g, &z).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id.as_str(), found[0].name.as_str(), found[0].version.as_str(), found[0].files), ("d11", "Cat D11", "1.2", 2));
        assert_eq!(found[0].source, "FS22 mod by someone");
        assert!(found[0].existing.is_none());
        install_mod_zip(&g, &z, &BTreeSet::new()).unwrap();
        assert!(g.join("mods/d11/mod.toml").is_file() && g.join("mods/d11/machines/d11.toml").is_file());
        assert_eq!(order(&g), ["a", "d11", "my_spawns"]);
        assert!(!g.join("mods/.incoming_zip").exists());
    }

    #[test]
    fn zip_with_a_wrapper_folder_and_two_mods() {
        let (root, g) = zip_root("wrap");
        let z = mod_zip(&root, "pack.zip", &[
            ("Shared Mods/D11/mod.toml", "id = \"cat_d11\"\nname = \"Cat D11\"\n"),
            ("Shared Mods/D11/machines/d11.toml", "x = 1\n"),
            ("Shared Mods/R9400/mod.toml", "format = 2\nid = \"liebherr_r9400\"\nname = \"Liebherr R9400\"\n\n[[item]]\nid = \"liebherr_r9400\"\nfile = \"r9400.toml\"\n"),
            ("Shared Mods/R9400/r9400.toml", "y = 2\n"),
            ("Shared Mods/readme.txt", "hi\n"),
        ]);
        let found = scan_mod_zip(&g, &z).unwrap();
        assert_eq!(found.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["cat_d11", "liebherr_r9400"]);
        install_mod_zip(&g, &z, &BTreeSet::new()).unwrap();
        assert!(g.join("mods/cat_d11/mod.toml").is_file() && g.join("mods/cat_d11/machines/d11.toml").is_file());
        assert!(g.join("mods/liebherr_r9400/r9400.toml").is_file());
        assert!(fs::read_to_string(g.join("mods/liebherr_r9400/mod.toml")).unwrap().starts_with("format = 2"));
        assert_eq!(order(&g), ["a", "cat_d11", "liebherr_r9400", "my_spawns"]);
        // one folder down, no wrapper: the same two mods
        let z2 = mod_zip(&root, "two.zip", &[("D11/mod.toml", "id = \"cat_d11\"\nversion = \"2\"\n"), ("R9400/mod.toml", "id = \"liebherr_r9400\"\n")]);
        let found = scan_mod_zip(&g, &z2).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|m| m.existing.is_some()));
        // installed already: kept unless asked to replace
        let said = install_mod_zip(&g, &z2, &["cat_d11".to_string()].into_iter().collect()).unwrap();
        assert!(said.contains("Kept the installed liebherr_r9400"), "{said}");
        assert!(fs::read_to_string(g.join("mods/cat_d11/mod.toml")).unwrap().contains("version = \"2\""));
        assert!(!g.join("mods/cat_d11/machines").exists());
        assert!(g.join("mods/liebherr_r9400/r9400.toml").is_file());
    }

    #[test]
    fn zip_slip_program_files_and_no_mod_are_refused() {
        let (root, g) = zip_root("bad");
        let slip = mod_zip(&root, "slip.zip", &[("mod.toml", "name = \"x\"\n"), ("../../evil.toml", "x\n")]);
        let x = scan_mod_zip(&g, &slip).unwrap_err();
        assert!(x.contains("outside the mods folder") && x.contains("evil.toml"), "{x}");
        assert!(install_mod_zip(&g, &slip, &BTreeSet::new()).is_err());
        assert!(!root.join("evil.toml").exists() && !g.join("evil.toml").exists());
        let abs = mod_zip(&root, "abs.zip", &[("mod.toml", "name = \"x\"\n"), ("/etc/x.toml", "x\n")]);
        assert!(scan_mod_zip(&g, &abs).unwrap_err().contains("outside the mods folder"));
        let dll = mod_zip(&root, "dll.zip", &[("D11/mod.toml", "name = \"x\"\n"), ("D11/version.dll", "MZ"), ("D11/setup.BAT", "x")]);
        let x = scan_mod_zip(&g, &dll).unwrap_err();
        assert!(x.contains("D11/version.dll") && x.contains("D11/setup.BAT") && x.contains("never needs a program or a DLL"), "{x}");
        assert!(install_mod_zip(&g, &dll, &BTreeSet::new()).is_err());
        assert!(!g.join("mods/d11").exists());
        let none = mod_zip(&root, "none.zip", &[("readme.txt", "hi\n"), ("pics/a.jpg", "x")]);
        assert!(scan_mod_zip(&g, &none).unwrap_err().contains("no Dirt Town mod in it"));
        let deep = mod_zip(&root, "deep.zip", &[("a/b/c/mod.toml", "name = \"x\"\n")]);
        assert!(scan_mod_zip(&g, &deep).unwrap_err().contains("no Dirt Town mod in it"));
        assert_eq!(order(&g), ["a", "my_spawns"]);
    }

    #[test]
    fn fix_my_install_plans_then_repairs_only_what_is_wrong() {
        let root = std::env::temp_dir().join(format!("dtl_fix_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let base = pack(&packs, "dirttown_base_2.dtbase", "Dirt Town mods (full game), base 2", 100, &["a", "b", "c"]);
        let tools = pack(&packs, "dirttown_tools_2.dtpack", "Dirt Town mods (full game), tools 2", 200, &["t1"]);
        let pr = Progress::default();
        let g = game(&root, "g", &[]);
        easy_setup(&g, &[base.clone(), tools.clone()], &st(), &pr).unwrap();
        // the release set as the launcher sees it (these test packs carry no salt: marked in memory)
        let set: Vec<(PathBuf, PackManifest)> = [&base, &tools].iter().map(|p| {
            let mut m = read_pack(p).unwrap();
            m.salt = "signed".into();
            (p.to_path_buf(), m)
        }).collect();
        let shipped: BTreeSet<&str> = ["a", "b", "c", "t1", "players8"].into_iter().collect();
        let mods = g.join("mods");
        // what a friend's broken install looks like
        fs::remove_dir_all(mods.join("a")).unwrap();
        fs::write(mods.join("c").join("mod.toml"), "name = \"C\"\n").unwrap();
        fs::write(mods.join("t1").join("dt_radio_radius.txt"), "120").unwrap();
        fs::create_dir_all(mods.join("players8")).unwrap();
        fs::write(mods.join("players8").join("mod.toml"), "id = \"players8\"\n").unwrap();
        fs::create_dir_all(mods.join("mine")).unwrap();
        fs::write(mods.join("mine").join("mod.toml"), "id = \"mine\"\n").unwrap();
        save_order(&g, &[("mine".into(), true), ("t1".into(), true), ("b".into(), false), ("c".into(), true), ("players8".into(), true)]).unwrap();
        let plan = fix_plan_with(&g, &st(), &set, &shipped, &NativeTo::Install, &pr).unwrap();
        assert_eq!(plan.leftovers, ["players8"]);
        assert_eq!(plan.missing, ["a"]);
        assert_eq!(plan.changed, ["c"], "t1's extra settings file is not damage");
        assert_eq!(plan.release, ["a", "b", "c", "t1"]);
        assert_eq!(plan.release_off, ["b"]);
        assert_eq!(plan.own, ["mine"]);
        assert!(!plan.sideloader);
        let c_before = fs::metadata(mods.join("b").join("mod.toml")).unwrap().modified().unwrap();
        fix_install_with(&g, &st(), &set, &plan, false, &[], &pr).unwrap();
        assert!(!mods.join("players8").exists());
        assert!(mods.join("a").join("mod.toml").is_file());
        assert_eq!(fs::read_to_string(mods.join("c").join("mod.toml")).unwrap(), "name = \"c\"\n");
        assert_eq!(fs::read_to_string(mods.join("t1").join("dt_radio_radius.txt")).unwrap(), "120", "a fine mod is not put in again");
        assert_eq!(fs::metadata(mods.join("b").join("mod.toml")).unwrap().modified().unwrap(), c_before);
        assert!(mods.join("mine").join("mod.toml").is_file(), "the player's own mod is kept");
        let rows: Vec<(String, bool)> = list_mods(&g).into_iter().map(|m| (m.id, m.on)).collect();
        assert_eq!(rows, [("a".to_string(), true), ("b".into(), true), ("c".into(), true), ("t1".into(), true), ("mine".into(), false)]);
        // a second check finds nothing to do
        let again = fix_plan_with(&g, &st(), &set, &shipped, &NativeTo::Install, &pr).unwrap();
        assert!(again.leftovers.is_empty() && again.repairs().is_empty() && again.release_off.is_empty(), "{again:?}");
        // a tools pack alone (no base beside it) is refused, not half fixed
        assert!(fix_plan_with(&g, &st(), &set[1..], &shipped, &NativeTo::Install, &pr).unwrap_err().contains("base pack"));
        // a player's own pack is not a release
        let mut friend = set.clone();
        friend[0].1.salt.clear();
        assert!(fix_plan_with(&g, &st(), &friend, &shipped, &NativeTo::Install, &pr).is_err());
    }

    // ---------------------------------------------------------------- game mods in the data home (1.5.18)

    const R9400: &str = "format = 2\nid = \"liebherr_r9400\"\nname = \"Liebherr R9400\"\nversion = \"3\"\n\n[[item]]\nid = \"liebherr_r9400\"\nfile = \"r9400.toml\"\n";

    fn native_root(n: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("dtl_native_{n}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn put_mod(dir: &Path, card: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("mod.toml"), card).unwrap();
    }

    #[test]
    fn data_home_is_the_only_or_the_last_played_account_folder() {
        let root = native_root("home");
        assert_eq!(data_home_in(&root), None);
        fs::create_dir_all(root.join("logs")).unwrap();
        fs::create_dir_all(root.join("123").join("saves")).unwrap();
        assert_eq!(data_home_in(&root), Some(root.join("123")), "the only numeric folder");
        fs::create_dir_all(root.join("456").join("saves")).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let set = |dir: &Path, t: std::time::SystemTime| {
            // a folder's time: set through a handle that may open folders (FILE_FLAG_BACKUP_SEMANTICS on Windows)
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                let f = fs::OpenOptions::new().write(true).custom_flags(0x0200_0000).open(dir).unwrap();
                f.set_modified(t).unwrap();
            }
            #[cfg(not(windows))]
            {
                let f = File::open(dir).unwrap();
                f.set_modified(t).unwrap();
            }
        };
        set(&root.join("456").join("saves"), old);
        set(&root.join("123").join("saves"), std::time::SystemTime::now());
        assert_eq!(data_home_in(&root), Some(root.join("123")), "the one whose saves changed last");
        set(&root.join("456").join("saves"), std::time::SystemTime::now() + std::time::Duration::from_secs(60));
        assert_eq!(data_home_in(&root), Some(root.join("456")));
        // a test copy (steam_appid.txt) keeps its homes in out\home
        let g = game(&root, "g", &[]);
        fs::create_dir_all(g.join("out").join("home").join("789")).unwrap();
        assert_eq!(data_home(&g), Some(g.join("out").join("home").join("789")));
        // only build 27290801 and later sends game mods there
        assert_eq!(native_to_for(&g, Some(27267753)), NativeTo::Install);
        assert_eq!(native_to_for(&g, None), NativeTo::Install);
        assert_eq!(native_to_for(&g, Some(NATIVE_HOME_BUILD)), NativeTo::Home(g.join("out").join("home").join("789")));
        let g2 = game(&root, "g2", &[]);
        assert_eq!(native_to_for(&g2, Some(NATIVE_HOME_BUILD)), NativeTo::NoHome);
    }

    #[test]
    fn zip_game_mods_go_to_the_data_home_on_the_new_build_and_ours_stay() {
        let root = native_root("zip");
        let g = game(&root, "g", &["a", "my_spawns"]);
        let home = root.join("home").join("123");
        fs::create_dir_all(&home).unwrap();
        let to = NativeTo::Home(home.clone());
        let z = mod_zip(&root, "two.zip", &[
            ("D11/mod.toml", "id = \"cat_d11\"\nname = \"Cat D11\"\n"),
            ("R9400/mod.toml", R9400),
            ("R9400/r9400.toml", "y = 2\n"),
        ]);
        let found = scan_mod_zip_to(&g, &z, &to).unwrap();
        assert_eq!(found.iter().map(|m| (m.id.as_str(), m.native, m.to_home)).collect::<Vec<_>>(), [("cat_d11", false, false), ("liebherr_r9400", true, true)]);
        let said = install_mod_zip_to(&g, &z, &BTreeSet::new(), &to).unwrap();
        assert!(said.contains("Added cat_d11") && said.contains("game mod liebherr_r9400 in your game data folder"), "{said}");
        assert!(home.join("mods/liebherr_r9400/r9400.toml").is_file() && !g.join("mods/liebherr_r9400").exists());
        assert!(g.join("mods/cat_d11/mod.toml").is_file() && !home.join("mods/cat_d11").exists());
        assert_eq!(order(&g), ["a", "cat_d11", "my_spawns"], "a game mod gets no load-order row");
        assert!(!g.join("mods/.installed/liebherr_r9400.toml").exists());
        assert!(!home.join("mods/.incoming_zip").exists() && !g.join("mods/.incoming_zip").exists());
        // already in the data home: asked, kept or replaced there
        let z2 = mod_zip(&root, "r2.zip", &[("mod.toml", &R9400.replace("version = \"3\"", "version = \"4\"")), ("new.toml", "z = 1\n")]);
        let found = scan_mod_zip_to(&g, &z2, &to).unwrap();
        assert_eq!(found[0].existing.as_ref().map(|e| e.0.as_str()), Some("3"));
        let kept = install_mod_zip_to(&g, &z2, &BTreeSet::new(), &to).unwrap();
        assert!(kept.contains("Kept the installed liebherr_r9400"), "{kept}");
        install_mod_zip_to(&g, &z2, &["liebherr_r9400".to_string()].into_iter().collect(), &to).unwrap();
        assert!(fs::read_to_string(home.join("mods/liebherr_r9400/mod.toml")).unwrap().contains("version = \"4\""));
        assert!(!home.join("mods/liebherr_r9400/r9400.toml").exists() && home.join("mods/liebherr_r9400/new.toml").is_file());
        // an older build: as before, into the game's mods folder
        let g_old = game(&root, "g_old", &["a"]);
        install_mod_zip_to(&g_old, &z, &BTreeSet::new(), &NativeTo::Install).unwrap();
        assert!(g_old.join("mods/liebherr_r9400/r9400.toml").is_file());
        // the new build with no data home yet: refused, nothing added
        let g_new = game(&root, "g_new", &["a"]);
        let x = install_mod_zip_to(&g_new, &z, &BTreeSet::new(), &NativeTo::NoHome).unwrap_err();
        assert!(x.contains("liebherr_r9400 is a game mod") && x.contains("Start the game once"), "{x}");
        assert!(!g_new.join("mods/cat_d11").exists() && !g_new.join("mods/liebherr_r9400").exists());
        // a zip of our own mods only is fine without a data home
        let ours = mod_zip(&root, "ours.zip", &[("mod.toml", "id = \"d8\"\n")]);
        install_mod_zip_to(&g_new, &ours, &BTreeSet::new(), &NativeTo::NoHome).unwrap();
        assert!(g_new.join("mods/d8/mod.toml").is_file());
    }

    #[test]
    fn fix_my_install_moves_ticked_game_mods_and_never_overwrites() {
        let root = native_root("fix");
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let base = pack(&packs, "dirttown_base_2.dtbase", "Dirt Town mods (full game), base 2", 100, &["a", "b"]);
        let pr = Progress::default();
        let g = game(&root, "g", &[]);
        easy_setup(&g, &[base.clone()], &st(), &pr).unwrap();
        let mut m = read_pack(&base).unwrap();
        m.salt = "signed".into();
        let set = vec![(base.clone(), m)];
        let shipped: BTreeSet<&str> = ["a", "b"].into_iter().collect();
        let mods = g.join("mods");
        put_mod(&mods.join("liebherr_r9400"), R9400);
        fs::write(mods.join("liebherr_r9400").join("r9400.toml"), "y = 2\n").unwrap();
        put_mod(&mods.join("hitachi"), "format = 2\nname = \"Hitachi\"\n");
        put_mod(&mods.join("left_alone"), "[[item]]\nid = \"x\"\n");
        put_mod(&mods.join("mine"), "id = \"mine\"\n");
        save_order(&g, &[("a".into(), true), ("b".into(), true), ("liebherr_r9400".into(), true), ("hitachi".into(), true), ("left_alone".into(), true), ("mine".into(), true)]).unwrap();
        let home = root.join("home").join("123");
        put_mod(&home.join("mods").join("hitachi"), "format = 2\nname = \"Hitachi (the data home's)\"\n");
        // an older build: nothing to move, game mods are the player's own
        let old = fix_plan_with(&g, &st(), &set, &shipped, &NativeTo::Install, &pr).unwrap();
        assert!(old.move_native.is_empty() && old.native_no_home.is_empty());
        assert_eq!(old.own, ["liebherr_r9400", "hitachi", "left_alone", "mine"]);
        // the new build, no data home yet: named only
        let none = fix_plan_with(&g, &st(), &set, &shipped, &NativeTo::NoHome, &pr).unwrap();
        assert_eq!(none.native_no_home, ["hitachi", "left_alone", "liebherr_r9400"]);
        assert!(none.move_native.is_empty());
        let plan = fix_plan_with(&g, &st(), &set, &shipped, &NativeTo::Home(home.clone()), &pr).unwrap();
        assert_eq!(plan.move_native, ["hitachi", "left_alone", "liebherr_r9400"]);
        assert_eq!(plan.own, ["mine"], "our own format stays in the game's mods folder");
        // the player ticked two of them; left_alone stays where it is
        let said = fix_install_with(&g, &st(), &set, &plan, true, &["liebherr_r9400".to_string(), "hitachi".to_string(), "mine".to_string()], &pr).unwrap();
        assert!(said.contains("Moved the game mod liebherr_r9400") && said.contains("Left hitachi"), "{said}");
        assert!(home.join("mods/liebherr_r9400/r9400.toml").is_file() && !mods.join("liebherr_r9400").exists());
        assert!(mods.join("hitachi/mod.toml").is_file(), "a name already in the data home is not moved");
        assert!(fs::read_to_string(home.join("mods/hitachi/mod.toml")).unwrap().contains("data home's"), "and not written over");
        assert!(mods.join("left_alone/mod.toml").is_file(), "unticked");
        assert!(mods.join("mine/mod.toml").is_file() && !home.join("mods/mine").exists(), "never our own, even if asked");
        let rows: Vec<String> = list_mods(&g).into_iter().map(|m| m.id).collect();
        assert!(!rows.contains(&"liebherr_r9400".to_string()) && rows.contains(&"left_alone".to_string()), "{rows:?}");
        // the data home lists both game mods now
        let gm = game_mods_in(&home);
        assert_eq!(gm.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.version.as_str())).collect::<Vec<_>>(), [("hitachi", "Hitachi (the data home's)", ""), ("liebherr_r9400", "Liebherr R9400", "3")]);
        assert_eq!(gm[1].files, 2);
        assert_eq!(native_in_install(&g), ["hitachi", "left_alone"]);
    }

    #[test]
    fn stamp_carries_the_data_homes_game_mods() {
        let root = native_root("stamp");
        let g = game(&root, "g", &["a"]);
        let pr = Progress::default();
        let home = root.join("home").join("123");
        let plain = mod_stamp_with(&g, &st(), Some(&home), &pr);
        assert_eq!(plain, mod_stamp(&g, &st(), &pr), "no game mods: the stamp is as before");
        assert!(!plain.contains(" game "), "{plain}");
        put_mod(&home.join("mods").join("liebherr_r9400"), R9400);
        fs::create_dir_all(home.join("mods").join("empty_folder")).unwrap();
        let with = mod_stamp_with(&g, &st(), Some(&home), &pr);
        assert!(with.contains(" mods a=") && with.contains(" game liebherr_r9400="), "{with}");
        assert!(!with.contains("empty_folder"));
        assert_ne!(plain, with);
        fs::write(home.join("mods/liebherr_r9400/r9400.toml"), "y = 3\n").unwrap();
        let changed = mod_stamp_with(&g, &st(), Some(&home), &pr);
        assert_ne!(with, changed, "a game mod's files");
        let r = crate::report_compare::compare_stamps(&with, &plain).unwrap();
        assert!(r.contains("Game mods only the host has: liebherr_r9400."), "{r}");
        assert!(crate::report_compare::compare_stamps(&with, &changed).unwrap().contains("Different game mod files: liebherr_r9400."));
    }

    #[test]
    fn game_stamps_come_from_the_log_without_anything_else() {
        let mut g = GameStamps::default();
        parse_game_stamps("12:00 data stamp: 0000000011111111 over D:\\x\\Dirt Town/data in 20000 ms\n12:05 net: a joiner's data stamps 43413b68dd6f3f94 and this tree's bd2ac13a94b895fe, turned away\n12:09 data stamp: BD2AC13A94B895FE over D:\\x/data in 24493 ms\n", &mut g);
        assert_eq!(g.hosted.as_deref(), Some("bd2ac13a94b895fe"));
        assert_eq!(g.turned_away, Some(("43413b68dd6f3f94".to_string(), "bd2ac13a94b895fe".to_string())));
        let mut none = GameStamps::default();
        parse_game_stamps("net: joined lobby 76561190000000000\ndata stamp: nothex over x\n", &mut none);
        assert_eq!(none, GameStamps::default());
    }

    #[test]
    fn fix_rows_put_the_release_first_and_own_mods_off_unless_kept() {
        let rows: Vec<(String, bool)> = [("mine", true), ("b", false), ("my_spawns", true), ("a", true), ("other", false)].iter().map(|(i, o)| (i.to_string(), *o)).collect();
        let release = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let off = fix_rows(&rows, &release, false);
        assert_eq!(off, [("a".to_string(), true), ("b".into(), true), ("c".into(), true), ("mine".into(), false), ("other".into(), false), ("my_spawns".into(), true)]);
        let kept = fix_rows(&rows, &release, true);
        assert_eq!(kept[3], ("mine".to_string(), true));
        assert_eq!(kept[4], ("other".to_string(), false), "an own mod that was off stays off");
        assert_eq!(kept.last().unwrap().0, "my_spawns");
    }

    #[test]
    fn stamp_changes_with_files_and_order_but_not_plugin_settings() {
        let root = std::env::temp_dir().join(format!("dtl_stamp_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let g = game(&root, "g", &["a", "b"]);
        let pr = Progress::default();
        fs::create_dir_all(g.join("mods/.installed")).unwrap();
        fs::write(g.join("mods/.installed/a.toml"), "pack = \"p\"\n\n[[file]]\npath = \"mod.toml\"\nsize = 11\nsha256 = \"x\"\n").unwrap();
        let s1 = mod_stamp(&g, &st(), &pr);
        assert!(s1.starts_with("DT-STAMP ") && s1.contains(" mods a=") && s1.contains(",b="), "{s1}");
        assert_eq!(s1, mod_stamp(&g, &st(), &pr));
        fs::write(g.join("mods/a/dt_radio_radius.txt"), "120").unwrap();
        assert_eq!(s1, mod_stamp(&g, &st(), &pr), "a plug-in's settings file beside a release mod");
        fs::write(g.join("mods/b/extra.toml"), "x = 1\n").unwrap();
        let s2 = mod_stamp(&g, &st(), &pr);
        assert_ne!(s1, s2, "an own mod's files");
        save_order(&g, &[("b".into(), true), ("a".into(), true)]).unwrap();
        assert_ne!(s2, mod_stamp(&g, &st(), &pr), "the load order");
        let r = crate::report_compare::compare_stamps(&s1, &s2).unwrap();
        assert!(r.contains("Different files: b."), "{r}");
    }

    #[test]
    fn public3_selects_the_matching_plugin_and_keeps_the_old_base() {
        let mut state = st();
        state.game = Some(&PUBLIC3);
        let manifest = |version: &str, made_unix| PackManifest {
            name: format!("Dirt Town {version} public game update"), made_unix,
            game: PackGame { name: FULL.name.into(), app_id: FULL.app_id, build: 27184849,
                exe_sha256: String::new(), pack_sha256: String::new() },
            mods: vec![PackMod { id: "dt_tools".into(), version: version.into(), ..Default::default() }],
            ..Default::default()
        };
        let base = (PathBuf::from("models.dtbase"), PackManifest {
            name: "Dirt Town mods, base 1.4.5".into(), salt: "locked".into(),
            mods: vec![], ..manifest("1.4.5", 1)
        });
        let old = (PathBuf::from("old.dtpack"), manifest("1.5.36", 10));
        let mut pack = manifest("1.5.37", 9);
        assert!(release_set_from(&[base.clone(), old.clone()], &state).is_empty());
        pack.mods[0].plugins.push(PUBLIC3_DLL.into());
        assert!(pack_fits(&pack, &state).is_err());
        pack.mods[0].files.push(PackFile { path: PUBLIC3_DLL.into(), size: 1, ..Default::default() });
        let new = (PathBuf::from("new.dtpublic36"), pack);
        let set = release_set_from(&[base.clone(), old.clone(), new.clone()], &state);
        assert_eq!(set.iter().map(|(p, _)| p).collect::<Vec<_>>(), [&base.0, &new.0]);
        let tmp = tempfile::tempdir().unwrap();
        let g = game(tmp.path(), "installed", &["dt_tools"]);
        let dir = g.join("mods/dt_tools");
        assert!(public_tools_missing(&g, &state));
        fs::write(dir.join(PUBLIC3_DLL), b"x").unwrap();
        assert!(public_tools_missing(&g, &state));
        fs::write(dir.join("mod.toml"), format!("version = '1.5.38'\nplugins = ['{PUBLIC3_DLL}']\n")).unwrap();
        assert!(!public_tools_missing(&g, &state));
        assert!(check_tools_version(&g, &state, &set).is_err());
        state.game = Some(&PUBLIC2);
        assert!(pack_fits(&old.1, &state).is_ok());
        assert!(!public_tools_missing(tmp.path(), &state));
    }

    #[test]
    fn public_tools_update_uses_the_base_and_wins_over_older_tools() {
        let mut public = st();
        public.game = Some(&STAGING);
        let manifest = |name: &str, made_unix, salt: &str| PackManifest {
            name: name.into(), made_unix, salt: salt.into(),
            game: PackGame { name: FULL.name.into(), app_id: FULL.app_id, build: FULL.build,
                exe_sha256: FULL.exe_sha256.into(), pack_sha256: FULL.pack_sha256.into() },
            ..Default::default()
        };
        let base = (PathBuf::from("dirttown_base_1.4.5.dtbase"), manifest("Dirt Town mods base", 1, "signed"));
        let old = (PathBuf::from("dirttown_tools_1.5.1.dtpack"), manifest("Dirt Town mods tools", 2, "signed"));
        let tools = (PathBuf::from("dirttown_public_1.5.2.dtpublic"), manifest("Dirt Town 1.5.2 public game update", 3, ""));
        assert!(base_needed_in(&release_set_from(&[old.clone(), tools.clone()], &public)));
        let set = release_set_from(&[base.clone(), old, tools.clone()], &public);
        assert_eq!(set.iter().map(|(file, _)| file).collect::<Vec<_>>(), [&base.0, &tools.0]);
        assert!(!base_needed_in(&set));
    }

    #[test]
    fn staging_reuses_only_the_base_its_tools_declare() {
        let mut staging = st();
        staging.game = Some(&STAGING4);
        let digest = "a".repeat(64);
        let base = (PathBuf::from("shared.dtbase"), PackManifest {
            name: "Dirt Town mods base".into(), salt: "signed".into(), manifest_sha256: digest.clone(),
            game: PackGame { app_id: FULL.app_id, build: FULL.build, ..Default::default() },
            ..Default::default()
        });
        let tools = (PathBuf::from("staging.dtpack"), PackManifest {
            name: "Dirt Town mods staging Tools".into(), base_manifest_sha256: digest,
            game: PackGame { app_id: STAGING4.app_id, build: STAGING4.build, ..Default::default() },
            ..Default::default()
        });
        let mut different = base.clone();
        different.1.manifest_sha256 = "b".repeat(64);
        assert!(pack_fits(&base.1, &staging).is_err());
        assert!(release_set_from(&[base.clone()], &staging).is_empty());
        let mismatch = release_set_from(&[different, tools.clone()], &staging);
        assert!(base_needed_in(&mismatch));
        let matched = release_set_from(&[base.clone(), tools.clone()], &staging);
        assert_eq!(matched.iter().map(|(path, _)| path).collect::<Vec<_>>(), [&base.0, &tools.0]);
        assert!(!base_needed_in(&matched));
    }

    #[test]
    fn base_out_of_date_after_an_old_update() {
        let root = std::env::temp_dir().join(format!("dtl_base_test_{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let old = pack(&packs, "dirttown_mods_old.dtpack", "Dirt Town mods (full game), 1", 50, &["a", "b", "t1"]);
        let base = pack(&packs, "dirttown_base_2.dtbase", "Dirt Town mods (full game), base 2", 100, &["a", "b", "c"]);
        let tools = pack(&packs, "dirttown_tools_2.dtpack", "Dirt Town mods (full game), tools 2", 200, &["t1"]);
        let read = |ps: &[&PathBuf]| -> Vec<(PathBuf, PackManifest)> { ps.iter().map(|p| (p.to_path_buf(), read_pack(p).unwrap())).collect() };
        let pr = Progress::default();
        // an old launcher's UPDATE: the old full pack set up, then the new tools pack alone beside the launcher
        let g = game(&root, "g", &[]);
        easy_setup(&g, &[old.clone()], &st(), &pr).unwrap();
        easy_setup(&g, &[tools.clone()], &st(), &pr).unwrap();
        let tools_only = release_set_from(&read(&[&tools]), &st());
        assert!(base_out_of_date(&g, &tools_only), "no base pack beside the launcher");
        // the base downloaded but not set up yet: its mods came from the old pack
        let both = release_set_from(&read(&[&tools, &base]), &st());
        assert!(base_out_of_date(&g, &both), "base beside, mods from the old pack");
        easy_setup(&g, &[base.clone(), tools.clone()], &st(), &pr).unwrap();
        assert!(!base_out_of_date(&g, &both), "set up: nothing to do");
        // a classic full release has no base pack: nothing to do
        assert!(!base_out_of_date(&g, &release_set_from(&read(&[&old]), &st())));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_base_pack_imported_on_the_packs_page_counts_as_there() {
        let root = std::env::temp_dir().join(format!("dtl_base_import_test_{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let base = pack(&packs, "dirttown_base_2.dtbase", "Dirt Town mods (full game), base 2", 100, &["a", "b"]);
        let tools = pack(&packs, "dirttown_tools_2.dtpack", "Dirt Town mods (full game), tools 2", 200, &["t1"]);
        let tools_only: Vec<(PathBuf, PackManifest)> = vec![(tools.clone(), read_pack(&tools).unwrap())];
        let g = game(&root, "g", &[]);
        let pr = Progress::default();
        assert!(base_needed_in(&tools_only));
        assert!(base_missing(&g, &tools_only), "no base beside the launcher and none installed");
        // a player's own mod does not count as the base
        easy_setup(&g, &[tools.clone()], &st(), &pr).unwrap();
        assert!(base_missing(&g, &tools_only), "the tools pack alone is not the base");
        import_pack(&g, &base, None, false, &st(), &pr).unwrap();
        assert!(base_installed(&g.join("mods")));
        assert!(!base_missing(&g, &tools_only), "imported on the Packs page: the tools pack can be set up");
        // the tools pack set up beside an imported base takes none of the base's mods away
        easy_setup(&g, &[tools.clone()], &st(), &pr).unwrap();
        for id in ["a", "b", "t1"] {
            assert!(g.join("mods").join(id).join("mod.toml").is_file(), "{id} still installed");
        }
        // a removed mod folder with its file list left behind does not count
        let g2 = game(&root, "g2", &[]);
        import_pack(&g2, &base, None, false, &st(), &pr).unwrap();
        for id in ["a", "b"] {
            fs::remove_dir_all(g2.join("mods").join(id)).unwrap();
        }
        assert!(!base_installed(&g2.join("mods")));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_base_pack_put_somewhere_else_is_found_by_name_and_size() {
        let root = std::env::temp_dir().join(format!("dtl_base_found_test_{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (game_dir, downloads) = (root.join("game"), root.join("Downloads"));
        fs::create_dir_all(&game_dir).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        let dirs = vec![game_dir.clone(), downloads.clone()];
        let want = Some(("dirttown_base_1.4.5.dtbase", 10u64));
        assert!(found_bases(&dirs, want).is_empty(), "nothing there");
        // a wrong size (a broken download) and a wrong name are never matched
        fs::write(game_dir.join("dirttown_base_1.4.5.dtbase"), b"123456789").unwrap();
        fs::write(game_dir.join("dirttown_base_1.4.4.dtbase"), b"0123456789").unwrap();
        fs::write(downloads.join("other_1.4.5.dtbase"), b"0123456789").unwrap();
        fs::write(downloads.join("dirttown_base_1.4.5.dtbase.part"), b"0123456789").unwrap();
        assert!(found_bases(&dirs, want).is_empty(), "no false match: {:?}", found_bases(&dirs, want));
        // the right name and size, in Downloads, any case
        fs::write(downloads.join("DirtTown_Base_1.4.5.dtbase"), b"0123456789").unwrap();
        assert_eq!(found_bases(&dirs, want), vec![downloads.join("DirtTown_Base_1.4.5.dtbase")]);
        // without the release's name and size, a file that is not a pack is never taken
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        fs::write(game_dir.join("dirttown_base_9.dtbase"), b"not a pack").unwrap();
        assert!(!found_bases(&dirs, None).contains(&game_dir.join("dirttown_base_9.dtbase")));
        let real = pack(&packs, "dirttown_base_2.dtbase", "Dirt Town mods (full game), base 2", 100, &["a"]);
        fs::copy(&real, game_dir.join("dirttown_base_2.dtbase")).unwrap();
        assert_eq!(found_bases(&dirs, None), vec![game_dir.join("dirttown_base_2.dtbase")]);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn release_order_is_the_same_everywhere() {
        let root = std::env::temp_dir().join(format!("dtl_order_test_{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let base = pack(&packs, "dirttown_base.dtbase", "Dirt Town mods base", 100, &["a", "b", "c", "d"]);
        let tools = pack(&packs, "dirttown_tools.dtpack", "Dirt Town mods tools", 200, &["t1", "t2"]);
        let set: Vec<(PathBuf, PackManifest)> = [&tools, &base].iter().map(|p| (p.to_path_buf(), read_pack(p).unwrap())).collect();
        let set = release_set_from(&set, &st());
        assert_eq!(set.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), vec![base.clone(), tools.clone()], "release set: base, then tools");
        let pr = Progress::default();
        let want: Vec<String> = RELEASE.iter().map(|s| s.to_string()).collect();

        // fresh: SET UP MODS on an empty mods folder (my_spawns made on the Maps page first)
        let fresh = game(&root, "fresh", &["my_spawns"]);
        easy_setup(&fresh, &[base.clone(), tools.clone()], &st(), &pr).unwrap();
        // update: an older release left its mods in another order, my_spawns in the middle
        let upd = game(&root, "update", &["t2", "d", "my_spawns", "a", "b", "c", "t1"]);
        easy_setup(&upd, &[base.clone(), tools.clone()], &st(), &pr).unwrap();
        let mut with_spawns = want.clone();
        with_spawns.push("my_spawns".into());
        // by hand: the tools pack, then the base pack (the Packs page passes every mod it ticked), no RESET ORDER
        let hand = game(&root, "hand", &["my_spawns"]);
        import_pack(&hand, &tools, None, true, &st(), &pr).unwrap();
        let all_base: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        import_pack(&hand, &base, Some(&all_base), true, &st(), &pr).unwrap();
        assert_eq!(order(&hand), with_spawns, "tools, then base, by hand");
        // by hand: base, then tools, from the command line
        let hand2 = game(&root, "hand2", &["my_spawns"]);
        import_pack(&hand2, &base, None, true, &st(), &pr).unwrap();
        import_pack(&hand2, &tools, None, true, &st(), &pr).unwrap();
        // an install left as tools-before-base by 1.4.1: importing the tools pack again puts it right
        let old = game(&root, "old", &["my_spawns"]);
        import_pack(&old, &tools, None, true, &st(), &pr).unwrap();
        import_pack(&old, &base, None, true, &st(), &pr).unwrap();
        save_order(&old, &["t1", "t2", "a", "b", "c", "d", "my_spawns"].map(|s| (s.to_string(), true))).unwrap();
        import_pack(&old, &tools, None, true, &st(), &pr).unwrap();
        // RESET ORDER on an install already in order changes nothing
        let reset = game(&root, "reset", &["my_spawns"]);
        import_pack(&reset, &tools, None, true, &st(), &pr).unwrap();
        import_pack(&reset, &base, None, true, &st(), &pr).unwrap();
        reset_order_to(&reset, &set).unwrap();

        // by hand with an own mod first: it stays first
        let hand_own = game(&root, "hand_own", &["u1", "my_spawns"]);
        import_pack(&hand_own, &tools, None, true, &st(), &pr).unwrap();
        import_pack(&hand_own, &base, Some(&all_base), true, &st(), &pr).unwrap();
        assert_eq!(order(&hand_own), ["u1", "a", "b", "c", "d", "t1", "t2", "my_spawns"].map(String::from));

        for g in [&fresh, &upd, &hand, &hand2, &old, &reset] {
            assert_eq!(order(g), with_spawns, "{}", g.display());
            assert_eq!(loadorder(&fresh), loadorder(g), "{}", g.display());
        }

        // the player's own mods keep their places, my_spawns goes last
        let own = game(&root, "own", &["u1", "c", "my_spawns", "u2", "a", "u3"]);
        easy_setup(&own, &[base.clone(), tools.clone()], &st(), &pr).unwrap();
        let after = order(&own);
        println!("own mods after Set up mods: {after:?}");
        assert_eq!(release_only(&after), want);
        assert_eq!(after.last().map(String::as_str), Some("my_spawns"));
        assert_eq!(&after[..5], &["u1", "a", "u2", "b", "u3"].map(String::from), "own mods in the same slots as before");
        let users: Vec<&String> = after.iter().filter(|id| id.starts_with('u')).collect();
        assert_eq!(users, vec!["u1", "u2", "u3"]);

        // the player moves things about; RESET ORDER puts the release back, own mods where they are now
        let moved = ["t2", "u3", "b", "my_spawns", "a", "u1", "d", "c", "t1", "u2"];
        save_order(&own, &moved.iter().map(|s| (s.to_string(), true)).collect::<Vec<_>>()).unwrap();
        reset_order_to(&own, &set).unwrap();
        let reset = order(&own);
        println!("own mods after Reset load order: {reset:?}");
        assert_eq!(release_only(&reset), want);
        assert_eq!(reset.last().map(String::as_str), Some("my_spawns"));
        assert_eq!(reset, ["a", "u3", "b", "c", "u1", "d", "t1", "t2", "u2", "my_spawns"].map(String::from));

        fs::remove_dir_all(&root).ok();
    }

    /// A mod the release carries switched off (the trainer, 1.4.2): installed but off on a fresh setup and on an
    /// update, and once the player ticks or unticks it, an update leaves it so.
    #[test]
    fn default_off_mod_stays_as_the_player_set_it() {
        let root = std::env::temp_dir().join(format!("dtl_off_test_{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        std::env::set_var("DT_LAUNCHER_CONFIG", root.join("launcher_config.toml"));
        let packs = root.join("packs");
        fs::create_dir_all(&packs).unwrap();
        let base = pack(&packs, "dirttown_base.dtbase", "Dirt Town mods base", 100, &["a", "b"]);
        let tools = pack_off(&packs, "dirttown_tools.dtpack", "Dirt Town mods tools", 200, &["t1", "trainer", "t2"], &["trainer"]);
        let set = [base.clone(), tools.clone()];
        let pr = Progress::default();
        let on_ids = ["a", "b", "t1", "t2", "my_spawns"].map(String::from);
        let is_on = |g: &Path| list_mods(g).into_iter().find(|m| m.id == "trainer").map(|m| m.on);

        let fresh = game(&root, "fresh", &["my_spawns"]);
        easy_setup(&fresh, &set, &st(), &pr).unwrap();
        assert_eq!(is_on(&fresh), Some(false), "fresh setup: installed, off");
        assert_eq!(order(&fresh), on_ids);
        easy_setup(&fresh, &set, &st(), &pr).unwrap();
        assert_eq!(is_on(&fresh), Some(false), "update: still off");

        // an update from a release without it
        let upd = game(&root, "update", &["a", "b", "t1", "t2", "my_spawns"]);
        easy_setup(&upd, &set, &st(), &pr).unwrap();
        assert_eq!(is_on(&upd), Some(false), "update that brings it: off");
        assert_eq!(order(&upd), on_ids);

        // ticked: an update keeps it on; unticked again: an update keeps it off
        set_enabled(&fresh, &["trainer".to_string()], true).unwrap();
        easy_setup(&fresh, &set, &st(), &pr).unwrap();
        assert_eq!(is_on(&fresh), Some(true), "ticked, then update: on");
        import_pack(&fresh, &tools, None, true, &st(), &pr).unwrap();
        assert_eq!(is_on(&fresh), Some(true), "ticked, then the tools pack by hand: on");
        set_enabled(&fresh, &["trainer".to_string()], false).unwrap();
        easy_setup(&fresh, &set, &st(), &pr).unwrap();
        assert_eq!(is_on(&fresh), Some(false), "unticked, then update: off");

        // Default-on mods in either pack also stay off when the player disabled them.
        set_enabled(&fresh, &["a".to_string(), "t1".to_string()], false).unwrap();
        easy_setup(&fresh, &set, &st(), &pr).unwrap();
        assert_eq!(order(&fresh), ["b", "t2", "my_spawns"].map(String::from));

        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn duplicate_mod_reset_backs_up_only_inner_copies() {
        let root = std::env::temp_dir().join(format!("dtl_duplicate_test_{}", std::process::id()));
        let game = game(&root, "game", &["cedar_creek", "my_spawns", "ordinary"]);
        set_enabled(&game, &["my_spawns".into()], false).unwrap();
        let before = loadorder(&game);
        let mods = game.join("mods");
        for id in ["cedar_creek", "my_spawns"] {
            let outer = mods.join(id);
            let duplicate = outer.join(id);
            fs::create_dir_all(duplicate.join("sites")).unwrap();
            fs::create_dir_all(outer.join("sites")).unwrap();
            fs::write(outer.join("sites/current.toml"), "current").unwrap();
            fs::write(duplicate.join("sites/current.toml"), "copy").unwrap();
        }
        let ordinary = mods.join("ordinary/ordinary");
        fs::create_dir_all(ordinary.join("textures")).unwrap();
        let save = game.join("unchanged-save.dat");
        fs::write(&save, "unchanged").unwrap();

        let message = reset_duplicate_mod_folders(&game).unwrap();
        assert!(message.contains("cedar_creek, my_spawns"));
        let backup = fs::read_dir(&game).unwrap().flatten()
            .find(|d| d.file_name().to_string_lossy().starts_with("mods-duplicate-backup-")).unwrap().path();
        for id in ["cedar_creek", "my_spawns"] {
            let outer = mods.join(id);
            assert!(!outer.join(id).exists());
            assert_eq!(fs::read_to_string(outer.join("sites/current.toml")).unwrap(), "current");
            assert_eq!(fs::read_to_string(backup.join(id).join("sites/current.toml")).unwrap(), "copy");
        }
        assert!(ordinary.join("textures").is_dir());
        assert_eq!(fs::read_to_string(save).unwrap(), "unchanged");
        assert_eq!(loadorder(&game), before);
        assert_eq!(reset_duplicate_mod_folders(&game).unwrap(), "No duplicate mod folders found.");

        fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn december_13_public_build_uses_public_mods_only() {
    assert!(same_family(PUBLIC3.build, FULL.build));
    assert!(same_family(PUBLIC3.build, PUBLIC2.build));
    assert!(!same_family(PUBLIC3.build, STAGING4.build));
    assert!(!same_family(PUBLIC3.build, 27345208));
}

#[cfg(test)] mod steam_december_13 {
    use super::*;
    #[test] fn latest_game_needs_its_own_tools(){
        let state = GameState {game:Some(&PUBLIC4),sure:true,told_by:"",steam_build:Some(27366926),steam_beta:None,exe:FileState::Stock,pack:FileState::Stock,exe_orig:false,pack_orig:false,sideloader:Sideloader::Current,old_route:Vec::new()};
        assert!(is_public3(&state));
        assert!(same_family(PUBLIC4.build,PUBLIC3.build));
        assert!(!same_family(PUBLIC4.build,27366927));
        assert_eq!(public_dll(&state),PUBLIC4_DLL);
        assert!(GAMES.iter().any(|g| g.build==PUBLIC4.build));
        assert!(SIDELOADER.windows(64).any(|x| x==PUBLIC4.exe_sha256.as_bytes()));
        assert!(SIDELOADER.windows(64).any(|x| x==PUBLIC4.pack_sha256.as_bytes()));
    }
}
