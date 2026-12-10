//! The launcher's self-updater (2026-12-06, the user: "push an auto updater as well for loader once its downloaded so
//! when I update players don't have to redownload the loader").
//!
//! On start (unless switched off under Settings) it reads GitHub's "latest release" of this repo: one HTTPS GET, no
//! account, nothing sent but the request. A newer launcher can install automatically with the game closed.
//! The mods download when the player presses UPDATE:
//!   - the mods: the release's `.dtpack` asset, when it is not the pack already beside the launcher, is downloaded
//!     beside the launcher, checked against the SHA-256 GitHub gives for it (the asset's `digest`), and set up with
//!     the Start page's own SET UP MODS step. Older packs beside the launcher are removed only after that worked.
//!   - the launcher: the `DirtTownLauncher.exe` asset, checked the same way, is swapped in: the running exe is renamed
//!     to `.old`, the new one put in its place, and started; the `.old` file goes at the next start.
//! A download goes to a `.part` file first; a failure or CANCEL removes it and leaves everything as it was.
//! For tests: DT_LAUNCHER_UPDATE_URL=<url of a releases/latest-shaped JSON> stands in for GitHub (http works too),
//! DT_LAUNCHER_RELEASES_URL=<url of a releases list> for the pack of an earlier release (a release with no pack).

use crate::core::{Progress, Res, BASE_EXT, PACK_EXT, PUBLIC_PACK_EXT};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const LATEST: &str = "https://api.github.com/repos/Componentopierce/dirttown-launcher/releases/latest";
pub const EXE_ASSET: &str = "DirtTownLauncher.exe";

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// lower-case hex SHA-256, from the API's "digest": "sha256:<hex>"
    pub sha256: Option<String>,
    shared_base: bool,
}
#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub version: (u32, u32, u32),
    pub name: String,
    pub launcher: Option<Asset>,
    /// the mods pack, when this release carries one that is not the pack beside the launcher already
    pub pack: Option<Asset>,
    /// the release the pack comes from: this one, or (1.4.0) the newest earlier release that has one when this one
    /// carries the launcher alone
    pub pack_tag: String,
    /// the base pack (.dtbase, 1.4.1 split packs), when one is out that is not beside the launcher already
    pub base: Option<Asset>,
    pub base_tag: String,
}
impl Release {
    pub fn version_text(&self) -> String {
        format!("{}.{}.{}", self.version.0, self.version.1, self.version.2)
    }
    /// The launcher is newer than this one.
    pub fn newer_launcher(&self) -> bool {
        self.launcher.is_some() && self.version > own_version()
    }
    pub fn anything(&self) -> bool {
        self.newer_launcher() || self.pack.is_some() || self.base.is_some()
    }
}

pub fn own_version() -> (u32, u32, u32) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}
/// "v1.3.1" or "1.3.1" (anything after a '-' or '+' is ignored)
pub fn parse_version(t: &str) -> Option<(u32, u32, u32)> {
    let t = t.trim().trim_start_matches(['v', 'V']);
    let t = t.split(['-', '+']).next()?;
    let mut it = t.split('.').map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(std::time::Duration::from_secs(10)).timeout_read(std::time::Duration::from_secs(60)).build()
}
fn ua() -> String {
    format!("DirtTownLauncher/{}", env!("CARGO_PKG_VERSION"))
}
fn latest_url() -> String {
    std::env::var("DT_LAUNCHER_UPDATE_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| LATEST.to_string())
}
/// The release list (newest first), for a mods pack when the latest release carries none. For tests:
/// DT_LAUNCHER_RELEASES_URL=<url of a releases-shaped JSON list>.
fn releases_url() -> String {
    std::env::var("DT_LAUNCHER_RELEASES_URL").ok().filter(|u| !u.is_empty())
        .unwrap_or_else(|| LATEST.replace("/releases/latest", "/releases?per_page=20"))
}

// Older launchers use .dtstage for 27236198.
const STAGING4_PACK_SUFFIX: &str = ".dtstage-27267753";
const STAGING4_SHARED_PACK_SUFFIX: &str = ".dtstage-shared-27267753";

/// A release's launcher and mods pack assets.
fn assets_of(v: &serde_json::Value, build: Option<u64>) -> (Option<Asset>, Option<Asset>, Option<Asset>) {
    let mut launcher = None;
    let mut pack = None;
    let mut base = None;
    let mut selected = None;
    let mut scoped = false;
    for a in v.get("assets").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
        let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let url = a.get("browser_download_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        let sha256 = a.get("digest").and_then(|x| x.as_str()).and_then(|d| d.strip_prefix("sha256:")).map(|h| h.to_ascii_lowercase());
        let shared_staging4 = name.strip_suffix(STAGING4_SHARED_PACK_SUFFIX);
        let asset = Asset { name: name.clone(), url, size, sha256, shared_base: shared_staging4.is_some() };
        let public_pack = name.strip_suffix(".dtpublic");
        let staging_pack = name.strip_suffix(".dtstage");
        let staging4_pack = shared_staging4.or_else(|| name.strip_suffix(STAGING4_PACK_SUFFIX));
        if public_pack.is_some() || staging_pack.is_some() || staging4_pack.is_some() {
            scoped = true;
            let stem = match build {
                Some(b) if crate::core::same_family(b, crate::core::FULL.build) => public_pack,
                Some(b) if b == crate::core::STAGING3.build => staging_pack,
                Some(b) if b == crate::core::STAGING4.build => staging4_pack,
                _ => None,
            };
            if let Some(stem) = stem {
                if !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
                    selected = Some(Asset { name: format!("{stem}.{PACK_EXT}"), ..asset });
                }
            }
        } else if name.eq_ignore_ascii_case(EXE_ASSET) {
            launcher = Some(asset);
        } else if name.to_ascii_lowercase().ends_with(&format!(".{PACK_EXT}")) {
            pack = Some(asset);
        } else if name.to_ascii_lowercase().ends_with(&format!(".{BASE_EXT}")) {
            base = Some(asset);
        }
    }
    (launcher, if scoped { selected } else { pack }, base)
}

fn has_scoped_pack(release: &serde_json::Value) -> bool {
    release["assets"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str())
        .any(|name| name.ends_with(".dtpublic") || name.ends_with(".dtstage") || name.ends_with(STAGING4_PACK_SUFFIX) || name.ends_with(STAGING4_SHARED_PACK_SUFFIX))
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn staging_shared_asset_selects_only_the_matching_build() {
        let release = serde_json::json!({"assets": [
            {"name": "staging_tools.dtstage-shared-27267753"},
        ]});
        assert!(has_scoped_pack(&release));
        let tools = assets_of(&release, Some(27267753)).1.unwrap();
        assert_eq!(tools.name, "staging_tools.dtpack");
        assert!(tools.shared_base);
        for build in [27184849, 27236198] {
            assert!(assets_of(&release, Some(build)).1.is_none());
        }
    }

    #[test]
    fn routes_public_and_staging_packs() {
        let release = serde_json::json!({"assets": [
            {"name": "DirtTownLauncher.exe"},
            {"name": "staging_27236198.dtstage"},
            {"name": "staging_27267753.dtstage-27267753"},
            {"name": "public.dtpublic"},
        ]});
        for (build, expected) in [
            (27184849, "public.dtpack"),
            (27236198, "staging_27236198.dtpack"),
            (27267753, "staging_27267753.dtpack"),
        ] {
            let (launcher, tools, _) = assets_of(&release, Some(build));
            assert_eq!(launcher.unwrap().name, "DirtTownLauncher.exe");
            assert_eq!(tools.unwrap().name, expected);
        }
        assert!(assets_of(&release, None).1.is_none());
    }
}

/// The published releases (no draft, no pre-release), newest first; empty when the list does not answer.
fn published() -> Vec<serde_json::Value> {
    let Ok(r) = agent().get(&releases_url()).set("User-Agent", &ua()).set("Accept", "application/vnd.github+json").call() else { return Vec::new() };
    let Ok(v) = serde_json::from_reader::<_, serde_json::Value>(r.into_reader()) else { return Vec::new() };
    let mut releases: Vec<_> = v.as_array().cloned().unwrap_or_default().into_iter()
        .filter(|rel| !rel.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) && !rel.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false))
        .collect();
    releases.sort_by_key(|rel| std::cmp::Reverse(rel["tag_name"].as_str().and_then(parse_version)));
    releases
}
/// The newest of `list` with a pack of the kind `pick` takes: (its tag, the pack).
fn newest_of(list: &[serde_json::Value], build: Option<u64>, pick: impl Fn((Option<Asset>, Option<Asset>, Option<Asset>)) -> Option<Asset>) -> Option<(String, Asset)> {
    list.iter().find_map(|rel| pick(assets_of(rel, build)).map(|p| (rel.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string(), p)))
}

/// The folder the launcher runs from (where the pack and the exe are swapped).
pub fn exe_dir() -> Res<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).ok_or_else(|| "the launcher's own folder is not known".to_string())
}

/// Reads the latest release. `packs_here`: (file name, size) of the packs already beside the launcher, so a pack
/// asset of the same name and size is not offered again.
pub fn check(packs_here: &[(String, u64)], build: Option<u64>) -> Res<Release> {
    let r = agent().get(&latest_url()).set("User-Agent", &ua()).set("Accept", "application/vnd.github+json").call()
        .map_err(|x| format!("the update check did not reach GitHub ({x})"))?;
    let v: serde_json::Value = serde_json::from_reader(r.into_reader()).map_err(|x| format!("GitHub's answer did not read ({x})"))?;
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let version = parse_version(&tag).ok_or_else(|| format!("the latest release's tag \"{tag}\" is not a version"))?;
    let (launcher, own_pack, own_base) = assets_of(&v, build);
    // a release without a pack of a kind (1.4.0 on: no 1.6 GB pack each time; 1.4.1: the base pack only when models
    // or maps change) points at the newest release that has one of that kind
    let list = if own_pack.is_none() || own_base.is_none() { published() } else { Vec::new() };
    let own_scoped = has_scoped_pack(&v);
    let scoped = own_scoped || list.iter().any(has_scoped_pack);
    let (pack_tag, pack) = match own_pack {
        Some(p) => (tag.clone(), Some(p)),
        None if own_scoped => (String::new(), None),
        None => list.iter().filter(|release| !scoped || has_scoped_pack(release))
            .find_map(|release| assets_of(release, build).1.map(|asset| {
                (release["tag_name"].as_str().unwrap_or("").to_string(), asset)
            })).map_or((String::new(), None), |(tag, pack)| (tag, Some(pack))),
    };
    let base_supported = !scoped
        || build.is_some_and(|b| crate::core::same_family(b, crate::core::FULL.build))
        || pack.as_ref().is_some_and(|asset| asset.shared_base);
    let (base_tag, base) = match own_base {
        Some(p) if base_supported => (tag.clone(), Some(p)),
        _ if !base_supported => (String::new(), None),
        _ => newest_of(&list, build, |a| a.2).map_or((String::new(), None), |(t, p)| (t, Some(p))),
    };
    let beside = |p: &Asset| packs_here.iter().any(|(n, s)| n.eq_ignore_ascii_case(&p.name) && *s == p.size);
    let pack = pack.filter(|p| !beside(p));
    let base = base.filter(|p| !beside(p));
    Ok(Release { tag, version, name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(), launcher, pack, pack_tag, base, base_tag })
}

/// Downloads `a` to `to` through `to.part`, checking its size and SHA-256 (refused when GitHub gave no digest).
/// A failure or `cancel` removes the part file and leaves `to` untouched.
pub fn download(a: &Asset, to: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<()> {
    let want = a.sha256.clone().ok_or_else(|| format!("{}: GitHub gave no SHA-256 for it, so it is not downloaded", a.name))?;
    let part = to.with_extension(format!("{}.part", to.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    let r = (|| -> Res<()> {
        let resp = agent().get(&a.url).set("User-Agent", &ua()).set("Accept", "application/octet-stream").call()
            .map_err(|x| format!("{}: the download did not start ({x})", a.name))?;
        let mut rd = resp.into_reader();
        let mut f = fs::File::create(&part).map_err(|x| format!("{}: {x}", part.display()))?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut n: u64 = 0;
        pr.total.store(a.size.max(1), Ordering::Relaxed);
        pr.done.store(0, Ordering::Relaxed);
        pr.say(&format!("downloading {}", a.name));
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Update cancelled: nothing was changed.".into());
            }
            let k = rd.read(&mut buf).map_err(|x| format!("{}: the download broke off ({x})", a.name))?;
            if k == 0 {
                break;
            }
            f.write_all(&buf[..k]).map_err(|x| format!("{}: {x}", part.display()))?;
            h.update(&buf[..k]);
            n += k as u64;
            pr.done.store(n, Ordering::Relaxed);
        }
        f.flush().map_err(|x| format!("{}: {x}", part.display()))?;
        drop(f);
        if a.size != 0 && n != a.size {
            return Err(format!("{}: {n} bytes came, GitHub says {}; nothing was changed", a.name, a.size));
        }
        let got = crate::core::hex(&h.finalize());
        if got != want {
            return Err(format!("{}: its SHA-256 is not the one GitHub gives ({got} against {want}); nothing was changed", a.name));
        }
        fs::rename(&part, to).map_err(|x| format!("{}: {x}", to.display()))
    })();
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r
}

/// Puts a downloaded launcher in place of the running one: the running exe becomes `<name>.old` (Windows lets a
/// running exe be renamed, not overwritten), the new one takes its name. If the second step fails the first is undone.
const LAUNCHER_ONLY_BACKUP: &str = "exe.previous";

fn swap_exe(new_exe: &Path, backup_extension: &str) -> Res<()> {
    let me = std::env::current_exe().map_err(|x| format!("the launcher's own path is not known ({x})"))?;
    let old = me.with_extension(backup_extension);
    let _ = fs::remove_file(&old);
    fs::rename(&me, &old).map_err(|x| format!("the running launcher could not be set aside ({x}); nothing was changed"))?;
    if let Err(x) = fs::rename(new_exe, &me) {
        let _ = fs::rename(&old, &me);
        return Err(format!("the new launcher could not be put in place ({x}); the old one is back"));
    }
    Ok(())
}

/// At start: removes the `.old` launcher a finished update left (it may still be held for a moment by the old one).
pub fn tidy_old() {
    if let Ok(me) = std::env::current_exe() {
        for extension in ["exe.old", LAUNCHER_ONLY_BACKUP] {
            let old = me.with_extension(extension);
            for _ in 0..20 {
                if !old.exists() || fs::remove_file(&old).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
}

/// SET UP MODS over the packs beside the launcher (the release set: base then tools, or one full pack), then the
/// release packs beside it that the set no longer needs are removed (a player's own packs stay).
fn set_up(game: &Path, st: &crate::core::GameState, pr: &Progress) -> Res<String> {
    crate::core::need_closed(game)?;
    let set = crate::core::release_set(st);
    let bundled = crate::core::bundled_packs();
    if set.is_empty() && !bundled.is_empty() {
        return Err("No bundled mod pack matches this game build. The existing packs and installed mods have been kept.".into());
    }
    if crate::core::base_needed_in(&set) {
        return Err("The models and maps pack is missing. Use Set Up Mods on the Start page to download it.".into());
    }
    if st.stock_game().is_some_and(|g| g.build == crate::core::STAGING3.build || g.build == crate::core::STAGING4.build) && !set.is_empty() {
        let installed = crate::core::list_mods(game);
        let mods = game.join("mods");
        let outside: Vec<_> = installed.iter().filter(|m| m.on
            && crate::core::installed_from(&mods, &m.id).is_some_and(|s| s.starts_with(crate::core::RELEASE_NAME))
            && !set.iter().any(|(_, pack)|
            pack.mods.iter().any(|entry| entry.id == m.id))).map(|m| m.id.as_str()).collect();
        if !outside.is_empty() {
            return Err(format!("This staging pack supports a smaller mod list. In Library, turn off these mods and run Set Up Mods again: {}", outside.join(", ")));
        }
    }
    let paths: Vec<PathBuf> = set.iter().map(|x| x.0.clone()).collect();
    let r = crate::core::easy_setup(game, &paths, st, pr)?;
    if let Ok(dir) = exe_dir() {
        for old in bundled {
            if old.parent() != Some(dir.as_path()) || paths.contains(&old) {
                continue;
            }
            let Ok(manifest) = crate::core::read_pack(&old) else { continue };
            let kind = crate::core::pack_kind(&old, &manifest);
            let superseded = set.iter().any(|(p, m)| crate::core::is_release(m)
                && crate::core::pack_kind(p, m) == kind && m.made_unix >= manifest.made_unix);
            if superseded && crate::core::is_release(&manifest) && crate::core::pack_fits(&manifest, st).is_ok() {
                let _ = fs::remove_file(&old);
            }
        }
    }
    Ok(r)
}

/// SET UP MODS downloads the missing models and maps pack and any newer matching Tools before installing the set.
pub fn setup(game: &Path, st: &crate::core::GameState, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    if crate::core::base_needed_in(&crate::core::release_set(st)) {
        crate::core::need_closed(game)?;
        pr.say("looking for the models and maps pack");
        let rel = check(&packs_here(), st.stock_game().map(|g| g.build))?;
        let base = rel.base.ok_or("The models and maps pack could not be found online. Get the .dtbase file from the release page and put it beside DirtTownLauncher.exe.")?;
        let dir = exe_dir()?;
        for asset in [Some(base), rel.pack].into_iter().flatten() {
            let path = dir.join(&asset.name);
            download(&asset, &path, pr, cancel)?;
        }
        if crate::core::base_needed_in(&crate::core::release_set(st)) {
            return Err("The downloaded base pack does not match the Tools pack for this Steam build.".into());
        }
    }
    set_up(game, &crate::core::game_state(game), pr)
}

/// Whether this start is the first one after a self-update (1.4.2): the `.old` launcher the swap left is still there
/// (call before tidy_old), and this version's after-update step has not run yet.
pub fn first_start_after_update() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    me.with_extension("exe.old").exists() && crate::core::load_config().after_update_for != env!("CARGO_PKG_VERSION")
}
/// Marks this version's after-update step as taken, so later starts never run it again.
pub fn mark_after_update() {
    let mut c = crate::core::load_config();
    c.after_update_for = env!("CARGO_PKG_VERSION").to_string();
    crate::core::save_config(&c);
}
/// Whether the after-update step has work: the release's base pack is not installed at the release's version.
pub fn after_update_needed(game: &Path, st: &crate::core::GameState) -> bool {
    st.stock() && crate::core::base_out_of_date(game, &crate::core::release_set(st))
}
/// The after-update step (1.4.2): a launcher up to 1.4.1 updates only the .dtpack (the tools pack), so the new
/// launcher's first start downloads the base pack and sets everything up, as SET UP MODS does. On a failure nothing
/// more is changed and SET UP MODS stays on the Start page.
pub fn after_update(game: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    let st = crate::core::game_state(game);
    match setup(game, &st, pr, cancel) {
        Ok(s) => Ok(format!("Launcher updated: the new base mods pack is downloaded and set up. {s}")),
        Err(x) => Err(format!("Launcher updated, but the new base mods pack could not be fetched or set up: {x} Your mods are as they were; press SET UP MODS to try again.")),
    }
}

/// The packs beside the launcher, as (file name, size).
pub fn packs_here() -> Vec<(String, u64)> {
    crate::core::bundled_packs().into_iter()
        .filter_map(|p| {
            let size = fs::metadata(&p).ok()?.len();
            let name = if p.extension()?.eq_ignore_ascii_case(PUBLIC_PACK_EXT) {
                p.with_extension(PACK_EXT).file_name()?.to_string_lossy().into_owned()
            } else {
                p.file_name()?.to_string_lossy().into_owned()
            };
            Some((name, size))
        })
        .collect()
}

/// Use the separate backup name for launcher-only updates so startup does not run legacy pack setup.
pub fn run_launcher(rel: &Release, game: Option<&Path>, pr: &Progress, cancel: &AtomicBool) -> Res<(String, bool)> {
    if let Some(game) = game {
        crate::core::need_closed(game)?;
    }
    install_launcher(rel, game, pr, cancel, LAUNCHER_ONLY_BACKUP)
}

fn install_launcher(
    rel: &Release,
    game: Option<&Path>,
    pr: &Progress,
    cancel: &AtomicBool,
    backup_extension: &str,
) -> Res<(String, bool)> {
    let Some(asset) = rel.launcher.as_ref().filter(|_| rel.newer_launcher()) else {
        return Ok(("The launcher is up to date.".into(), false));
    };
    let tmp = exe_dir()?.join(format!("{EXE_ASSET}.{}.new", std::process::id()));
    download(asset, &tmp, pr, cancel)?;
    let result = (|| -> Res<()> {
        if cancel.load(Ordering::Relaxed) {
            return Err("Update cancelled: nothing was changed.".into());
        }
        if let Some(game) = game {
            crate::core::need_closed(game)?;
        }
        swap_exe(&tmp, backup_extension)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    Ok((format!("launcher {} is in place", rel.version_text()), true))
}

/// The whole update the UPDATE button runs (also `DirtTownLauncher update` for tests): the pack first (downloaded,
/// checked, set up with SET UP MODS' own step; older packs beside the launcher removed after), then the launcher
/// (downloaded, checked, swapped in). Returns what was done and whether the launcher must restart.
pub fn run(rel: &Release, game: Option<&Path>, pr: &Progress, cancel: &AtomicBool) -> Res<(String, bool)> {
    let dir = exe_dir()?;
    let mut said = Vec::new();
    let packs: Vec<&Asset> = [rel.base.as_ref(), rel.pack.as_ref()].into_iter().flatten().collect();
    if !packs.is_empty() {
        let game = game.ok_or("pick your game on the Start page first, then press UPDATE")?;
        if crate::core::game_running(game) {
            return Err("Close the game first, then press UPDATE: the mods are set up with the game closed.".into());
        }
        for p in &packs {
            download(p, &dir.join(&p.name), pr, cancel)?;
        }
        let st = crate::core::game_state(game);
        let set = crate::core::release_set(&st);
        for p in &packs {
            let path = dir.join(&p.name);
            let manifest = crate::core::read_pack(&path)?;
            crate::core::validate_setup_pack(&path, &manifest, &st, &set)
                .map_err(|why| format!("{} was downloaded for a different or unsupported game installation: {why}", p.name))?;
        }
        pr.say("setting up the new mods");
        match set_up(game, &st, pr) {
            Ok(s) => said.push(format!("mods updated ({s})")),
            // the new packs stay beside the launcher; the mods are as SET UP MODS left them (it checks first)
            Err(x) => return Err(format!("The new mods downloaded but could not be set up: {x}")),
        }
    }
    let (launcher_status, restart) = install_launcher(rel, None, pr, cancel, "exe.old")?;
    if restart {
        said.push(launcher_status);
    }
    if said.is_empty() {
        return Ok(("Nothing to update.".into(), false));
    }
    Ok((format!("Updated to {}: {}.", rel.tag, said.join("; ")), restart))
}
