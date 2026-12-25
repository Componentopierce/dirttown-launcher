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

pub(crate) mod repair;
#[cfg(feature = "spawner-studio")]
pub(crate) mod studio;
mod transfer;
pub(crate) mod channels;
use crate::core::{Progress, Res, BASE_EXT, PACK_EXT, PUBLIC_PACK_EXT, PUBLIC36_PACK_EXT};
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
    /// up to two lines of what is new, from the release notes
    pub news: Vec<String>,
}
impl Release {
    pub fn version_text(&self) -> String {
        format!("{}.{}.{}", self.version.0, self.version.1, self.version.2)
    }
    /// The launcher is newer than this one.
    pub fn newer_launcher(&self) -> bool {
        self.launcher.is_some() && (self.version > own_version()
            || (self.version == own_version() && !env!("CARGO_PKG_VERSION_PRE").is_empty()
                && self.tag.trim_start_matches(['v','V']) == self.version_text()))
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
        .unwrap_or_else(|| LATEST.replace("/releases/latest", &format!("/releases?per_page={RELEASES_PER_PAGE}")))
}
/// One page of the release list (1.5.25): the base pack's release fell past the first 20 releases (two releases a
/// version), so no launcher found it online; the list is now read page by page.
fn releases_page_url(page: u32) -> String {
    let base = releases_url();
    format!("{base}{}page={page}", if base.contains('?') { '&' } else { '?' })
}
const RELEASES_PER_PAGE: usize = 100;
/// At most this many pages (1000 releases) are read.
const RELEASES_MAX_PAGES: u32 = 10;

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
        // All pack variants become local filenames. Accept only plain release names.
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
            continue;
        }
        let url = a.get("browser_download_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
        let sha256 = a.get("digest").and_then(|x| x.as_str()).and_then(|d| d.strip_prefix("sha256:")).map(|h| h.to_ascii_lowercase());
        let shared_staging4 = name.strip_suffix(STAGING4_SHARED_PACK_SUFFIX);
        let asset = Asset { name: name.clone(), url, size, sha256, shared_base: shared_staging4.is_some() };
        // Older launchers can replace dt_tools before swapping their executable.
        // Only preference-aware launchers should select this and later packs.
        let public_pack = name.strip_suffix(".dtpublic36").or_else(|| name.strip_suffix(".dtpublic"));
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
        .any(|name| name.ends_with(".dtpublic36") || name.ends_with(".dtpublic") || name.ends_with(".dtstage") || name.ends_with(STAGING4_PACK_SUFFIX) || name.ends_with(STAGING4_SHARED_PACK_SUFFIX))
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn pack_names_stay_in_the_launcher_directory() {
        for name in ["../other.dtbase", r"folder\tools.dtpack", "D:tools.dtpack"] {
            let release = serde_json::json!({"assets":[{"name": name}]});
            let (_, tools, base) = assets_of(&release, None);
            assert!(tools.is_none() && base.is_none());
        }
    }

    #[test]
    fn only_complete_verified_downloads_replace_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tools.dtpack");
        fs::write(&path, b"previous").unwrap();
        let a = Asset { name: "tools.dtpack".into(), size: 3, url: String::new(), sha256: None, shared_base: false };
        let hash = crate::core::hex(&Sha256::digest(b"new"));
        let pr = Progress::default();
        let run = |bytes: &[u8], cancel| receive(&a, &path, &pr, &AtomicBool::new(cancel), &hash, bytes);
        for (data, cancel) in [(&b"ne"[..], false), (b"new!", false), (b"bad", false), (b"new", true)] {
            assert!(run(data, cancel).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"previous");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
        run(b"new", false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn failed_swap_restores_previous_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let me = dir.path().join(EXE_ASSET);
        let staged = dir.path().join("staged");
        fs::write(&me, b"old").unwrap();
        assert!(replace_launcher(&me, &staged, "exe.old").unwrap_err().contains("old one is back"));
        assert_eq!(fs::read(&me).unwrap(), b"old");
        fs::write(&staged, b"new").unwrap();
        replace_launcher(&me, &staged, "exe.old").unwrap();
        assert_eq!(fs::read(&me).unwrap(), b"new");
        assert_eq!(fs::read(me.with_extension("exe.old")).unwrap(), b"old");
    }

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

    #[test]
    fn manual_public_download_is_the_same_asset_as_the_cached_pack() {
        let public = "dirttown_public_1.5.37.dtpublic36";
        assert!(crate::core::PACK_EXTENSIONS.contains(&"dtpublic36"));
        let alias = cache_alias(Path::new(public));
        assert_eq!(alias, Path::new("dirttown_public_1.5.37.dtpack"));
        let latest = rel_json("v1.5.37", &[("DirtTownLauncher.exe", 5)]);
        let packs = rel_json("v1.5.37-packs", &[(public, 7)]);
        let rel = check_from(&latest, || vec![packs], &[], Some(crate::core::PUBLIC3.build)).unwrap();
        assert_eq!(rel.pack.unwrap().name, alias.to_str().unwrap());
        assert_eq!(cache_alias(Path::new("base.dtbase")), Path::new("base.dtbase"));
    }

    #[test]
    fn preference_aware_pack_routes_to_public_only() {
        let latest = rel_json("v1.5.36",&[("DirtTownLauncher.exe",5)]);
        let recent = rel_json("v1.5.36-packs",&[("dirttown_public_1.5.36.dtpublic36",7)]);
        let old = rel_json("v1.5.35-packs",&[("dirttown_public_1.5.35.dtpublic",9)]);
        assert!(has_scoped_pack(&recent));
        assert!(assets_of(&recent,Some(crate::core::STAGING4.build)).1.is_none());
        let found = check_from(&latest,||vec![recent,old],&[],Some(crate::core::PUBLIC2.build)).unwrap();
        assert_eq!(found.pack.unwrap().name,"dirttown_public_1.5.36.dtpack");
    }

    fn rel_json(tag: &str, assets: &[(&str, u64)]) -> serde_json::Value {
        let assets: Vec<serde_json::Value> = assets.iter().map(|(n, s)| serde_json::json!({
            "name": n, "size": s, "browser_download_url": format!("https://example.invalid/{n}"), "digest": format!("sha256:{}", "ab".repeat(32)),
        })).collect();
        serde_json::json!({"tag_name": tag, "name": tag, "draft": false, "prerelease": false, "assets": assets})
    }

    /// 1.5.25: the base pack's release sits past the first page (a player's fresh install: "the models and maps
    /// pack is missing" after UPDATE); the list is read page by page until it is found.
    #[test]
    fn the_base_pack_is_found_past_the_first_page() {
        let full = Some(crate::core::FULL.build);
        let latest = rel_json("v2.0.0", &[("DirtTownLauncher.exe", 5)]);
        let page = |n: u32| -> Option<Vec<serde_json::Value>> {
            match n {
                // two releases a version, packs in every other one: no base on the first two pages
                1 | 2 => Some((0..RELEASES_PER_PAGE).map(|i| {
                    let minor = if n == 1 { 9 } else { 8 };
                    let v = format!("v1.{minor}.{}", 999 - i);
                    if i % 2 == 0 { rel_json(&format!("{v}-packs"), &[(&format!("dirttown_public_{v}.dtpublic"), 7)]) } else { rel_json(&v, &[("DirtTownLauncher.exe", 5)]) }
                }).collect()),
                3 => Some(vec![
                    rel_json("v1.4.5", &[("DirtTownLauncher.exe", 5), ("dirttown_base_1.4.5.dtbase", 1662404250)]),
                    rel_json("v1.4.4", &[("dirttown_base_1.4.4.dtbase", 1647499973)]),
                ]),
                _ => panic!("page {n} read after a short page"),
            }
        };
        let mut reads = 0;
        let list = || published_from(|n| { reads += 1; page(n) });
        let rel = check_from(&latest, list, &[], full).unwrap();
        assert_eq!(reads, 3, "three pages, then a short one ends it");
        let base = rel.base.expect("the base pack is offered");
        assert_eq!((base.name.as_str(), base.size), ("dirttown_base_1.4.5.dtbase", 1662404250));
        assert_eq!(rel.base_tag, "v1.4.5");
        assert_eq!(rel.pack.expect("the newest mods pack").name, "dirttown_public_v1.9.999.dtpack");
        // beside the launcher already (name and size): not offered again
        let rel = check_from(&latest, || published_from(page), &[("dirttown_base_1.4.5.dtbase".into(), 1662404250)], full).unwrap();
        assert!(rel.base.is_none());
        // the same name at another size (a broken copy) is offered
        let rel = check_from(&latest, || published_from(page), &[("dirttown_base_1.4.5.dtbase".into(), 99)], full).unwrap();
        assert!(rel.base.is_some());
        // a release with both packs reads no list at all
        let both = rel_json("v2.0.0", &[("dirttown_public_2.dtpublic", 7), ("dirttown_base_2.dtbase", 9)]);
        let rel = check_from(&both, || panic!("list read"), &[], full).unwrap();
        assert_eq!(rel.base.unwrap().name, "dirttown_base_2.dtbase");
    }

    #[test]
    fn the_release_list_stops_at_the_page_cap_and_on_repeats() {
        let mut reads = 0;
        let all = published_from(|n| {
            reads += 1;
            Some((0..RELEASES_PER_PAGE).map(|i| rel_json(&format!("v{n}.0.{i}"), &[])).collect())
        });
        assert_eq!(reads, RELEASES_MAX_PAGES);
        assert_eq!(all.len(), RELEASES_PER_PAGE * RELEASES_MAX_PAGES as usize);
        assert_eq!(all[0]["tag_name"], format!("v{RELEASES_MAX_PAGES}.0.99"), "newest first");
        // a server that ignores the page number (a test fixture) gives the same page again: stop
        let mut reads = 0;
        let same = published_from(|_| { reads += 1; Some((0..RELEASES_PER_PAGE).map(|i| rel_json(&format!("v1.0.{i}"), &[])).collect()) });
        assert_eq!((reads, same.len()), (2, RELEASES_PER_PAGE));
        // a page that does not answer ends the list; drafts and pre-releases are left out
        let mut draft = rel_json("v3.0.0", &[]);
        draft["draft"] = true.into();
        let mut pre = rel_json("v3.0.1", &[]);
        pre["prerelease"] = true.into();
        let some = published_from(|n| (n == 1).then(|| vec![draft.clone(), pre.clone(), rel_json("v1.0.0", &[])]));
        assert_eq!(some.len(), 1);
        assert!(releases_page_url(3).ends_with("page=3"));
    }

    #[test]
    fn the_missing_base_message_names_the_file_and_the_folder() {
        let dir = Path::new(r"C:\Games\DirtTownLauncher");
        let m = missing_base_message(Some(dir));
        assert!(m.contains(".dtbase") && m.contains(r"C:\Games\DirtTownLauncher"), "{m}");
        assert!(m.contains("nothing was downloaded"), "{m}");
        assert!(missing_base_message(None).contains("DirtTownLauncher.exe"));
        assert!(m.starts_with(MISSING_BASE_START));
        assert!(m.contains("https://github.com/Componentopierce/dirttown-launcher/releases/download/v1.5.24-packs/dirttown_base_1.4.5.dtbase "), "{m}");
        assert!(!m.contains('\u{2014}'));
    }

    #[test]
    fn the_backup_rule_covers_current_versions() {
        let release = |version| Release { tag: String::new(), version, name: String::new(), launcher: None, pack: None, pack_tag: String::new(), base: None, base_tag: String::new(), news: Vec::new() };
        for version in [(1, 5, 76), (1, 5, 84), (1, 5, 85), (1, 6, 0)] {
            let mut r = release(version);
            backup_packs(&mut r, Some(27535554));
            assert_eq!(r.base.unwrap().name, "dirttown_base_1.4.5.dtbase");
            assert!(r.pack.is_none(), "an old Tools pack is not offered to {version:?}");
        }
        let mut r = release((1, 5, 60));
        backup_packs(&mut r, Some(27535554));
        assert!(r.base.is_some() && r.pack.is_some());
        for (version, build) in [((1, 5, 47), Some(27535554)), ((1, 5, 84), Some(27290801)), ((1, 5, 84), None)] {
            let mut r = release(version);
            backup_packs(&mut r, build);
            assert!(r.base.is_none() && r.pack.is_none());
        }
    }
}

/// The published releases (no draft, no pre-release), newest first; empty when the list does not answer.
fn published() -> Vec<serde_json::Value> {
    published_from(|page| {
        let r = agent().get(&releases_page_url(page)).set("User-Agent", &ua()).set("Accept", "application/vnd.github+json").call().ok()?;
        serde_json::from_reader::<_, serde_json::Value>(r.into_reader()).ok()?.as_array().cloned()
    })
}
/// The release list from `page` (1-based pages; None when a page does not answer): pages are read until one is short,
/// adds nothing new, or RELEASES_MAX_PAGES is reached. Drafts and pre-releases are left out; newest first.
fn published_from(mut page: impl FnMut(u32) -> Option<Vec<serde_json::Value>>) -> Vec<serde_json::Value> {
    let mut all: Vec<serde_json::Value> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for n in 1..=RELEASES_MAX_PAGES {
        let Some(list) = page(n) else { break };
        let full = list.len() >= RELEASES_PER_PAGE;
        let mut added = 0;
        for rel in list {
            let tag = rel.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if seen.insert(tag) {
                all.push(rel);
                added += 1;
            }
        }
        if !full || added == 0 {
            break;
        }
    }
    let mut releases: Vec<_> = all.into_iter()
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
    // This runs on the update worker. Check only assets the release actually names.
    let mut r = check_from(&v, published, &[], build)?;
    // Current public build can recover even if GitHub only returns part of its release history.
    if latest_url()==LATEST && std::env::var_os("DT_LAUNCHER_RELEASES_URL").is_none() {
        backup_packs(&mut r, build);
    }
    let paths = crate::core::bundled_packs();
    for slot in [&mut r.pack, &mut r.base] {
        if let Some(a) = slot {
            if packs_here.iter().any(|(n,sz)| n.eq_ignore_ascii_case(&a.name) && *sz == a.size)
                && paths.iter().any(|path| {
                    let alias = cache_alias(path);
                    alias.file_name().is_some_and(|n| n.eq_ignore_ascii_case(a.name.as_str())) && verified(path, a)
                }) {
                *slot = None;
            }
        }
    }
    Ok(r)
}
/// The backup rule: when the release list did not reach the base pack (it is far down the list), the pinned one is
/// offered, for every version from 1.5.48 on. The pinned Tools pack only stands in up to 1.5.75: newer releases
/// bring their own Tools, and an old one must never replace them.
fn backup_packs(r: &mut Release, build: Option<u64>) {
    if r.base.is_some() || !matches!(build, Some(27345207 | 27366926 | 27535554)) || r.version < (1, 5, 48) {
        return;
    }
    let [base, tools] = repair::public_pair();
    r.base = Some(base);
    r.base_tag = "v1.5.24-packs".into();
    if r.pack.is_none() && r.version <= (1, 5, 75) {
        r.pack = Some(tools);
        r.pack_tag = "v1.5.48-packs".into();
    }
}
/// The direct download of the models and maps pack.
pub fn base_download_url() -> String {
    let [base, _] = repair::public_pair();
    base.url
}
/// `check` over the latest release `v` and the release list `list` (read only when `v` lacks a pack of a kind).
fn check_from(v: &serde_json::Value, list: impl FnOnce() -> Vec<serde_json::Value>, packs_here: &[(String, u64)], build: Option<u64>) -> Res<Release> {
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let version = parse_version(&tag).ok_or_else(|| format!("the latest release's tag \"{tag}\" is not a version"))?;
    let (launcher, own_pack, own_base) = assets_of(v, build);
    // a release without a pack of a kind (1.4.0 on: no 1.6 GB pack each time; 1.4.1: the base pack only when models
    // or maps change) points at the newest release that has one of that kind
    let list = if own_pack.is_none() || own_base.is_none() { list() } else { Vec::new() };
    let own_scoped = has_scoped_pack(v);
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
    Ok(Release { tag, version, name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(), launcher, pack, pack_tag, base, base_tag, news: news_of(v.get("body").and_then(|x| x.as_str()).unwrap_or("")) })
}

/// The first two points of the release notes (notes.rs writes them as "- " lines), without their markdown.
fn news_of(body: &str) -> Vec<String> {
    body.lines().filter_map(|l| l.strip_prefix("- ")).map(|l| l.replace("**", "").replace('`', "").trim().to_string()).filter(|l| !l.is_empty()).take(2).collect()
}

#[test]
fn news_is_the_first_two_points() {
    assert_eq!(news_of("Download it.\n\n### New\n- **A** screener\n  - detail\n- Fixed `cab` view\n- third"), ["A screener", "Fixed cab view"]);
    assert!(news_of("").is_empty());
}

fn verified(path: &Path, a: &Asset) -> bool {
    let Some(hash) = &a.sha256 else { return false };
    let Ok(mut file) = fs::File::open(path) else { return false };
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => { bytes += n as u64; digest.update(&buf[..n]); }
            Err(_) => return false,
        }
    }
    bytes == a.size && crate::core::hex(&digest.finalize()).eq_ignore_ascii_case(hash)
}

// Keep the old files until the entire set has been verified and setup succeeds.
fn activate<T>(stage: tempfile::TempDir, dir: &Path, names: &[&str], install: impl FnOnce() -> Res<T>) -> Res<T> {
    let mut changed = Vec::new();
    let result = (|| {
        for (index, name) in names.iter().enumerate() {
            let target = dir.join(name);
            let saved = stage.path().join(format!("previous-{index}"));
            let old = target.is_file();
            if old {
                fs::rename(&target, &saved).map_err(|e| format!("Cannot set aside {name} ({e})"))?;
            }
            changed.push((target.clone(), old.then_some(saved)));
            fs::rename(stage.path().join(name), &target).map_err(|e| format!("Cannot activate {name} ({e})"))?;
        }
        install()
    })();
    if let Err(reason) = &result {
        let mut failed = Vec::new();
        for (path, backup) in changed.into_iter().rev() {
            let r = match backup {
                Some(saved) => fs::rename(saved, &path),
                None if path.is_file() => fs::remove_file(&path),
                None => Ok(()),
            };
            if let Err(e) = r { failed.push(format!("{} ({e})", path.display())); }
        }
        if !failed.is_empty() {
            return Err(format!("{reason}. Could not restore {}. Recovery folder {}", failed.join(", "), stage.keep().display()));
        }
    }
    result
}

fn fetch_set(game: &Path, dir: &Path, assets: &[&Asset], pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    crate::core::need_closed(game)?;
    transfer::check_space(dir,assets.iter().fold(0u64,|n,a|n.saturating_add(a.size)))?;
    let stage = tempfile::Builder::new().prefix("dt-update-").tempdir_in(dir).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    let mut set = Vec::new();
    for a in assets {
        let path = stage.path().join(&a.name);
        download(a, &path, pr, cancel)?;
        let manifest = crate::core::read_pack(&path)?;
        names.push(a.name.as_str());
        set.push((path, manifest));
    }
    let st = crate::core::game_state(game);
    let mut all = crate::core::release_set(&st);
    all.extend(set.iter().cloned());
    for (path, m) in &set { crate::core::validate_setup_pack(path, m, &st, &all)?; }
    if cancel.load(Ordering::Relaxed) { return Err("Update cancelled.".into()); }
    crate::core::need_closed(game)?;
    pr.say("setting up the new mods");
    activate(stage, dir, &names, || set_up(game, &st, pr))
}

#[test]
fn cache_rejects_same_length_damage() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("tools.dtpack");
    let a = Asset { name: "tools.dtpack".into(), size: 3, url: String::new(),
        sha256: Some(crate::core::hex(&Sha256::digest(b"yes"))), shared_base: false };
    fs::write(&path, b"yes").unwrap();
    assert!(verified(&path, &a));
    fs::write(&path, b"bad").unwrap();
    assert!(!verified(&path, &a));
}

#[test]
fn restore_both_packs_on_failed_activation_or_setup() {
    let d = tempfile::tempdir().unwrap();
    let names = ["a.dtbase", "b.dtpack"];
    for name in names { fs::write(d.path().join(name), b"old").unwrap(); }
    for count in [1,2] {
        let stage = tempfile::tempdir_in(d.path()).unwrap();
        for name in &names[..count] { fs::write(stage.path().join(name), b"new").unwrap(); }
        let result: Res<()> = activate(stage, d.path(), &names, || Err("simulated failure".into()));
        assert!(result.is_err());
        for name in names { assert_eq!(fs::read(d.path().join(name)).unwrap(), b"old"); }
    }
}

/// Downloads `a` to `to` through a private temporary file, checking its size and SHA-256 (refused when GitHub gave no digest).
/// A failure or `cancel` removes the part file and leaves `to` untouched.
pub fn download(a: &Asset, to: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<()> {
    let want = a.sha256.clone().ok_or_else(|| format!("{}: GitHub gave no SHA-256 for it, so it is not downloaded", a.name))?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled.".into());
    }
    transfer::check_space(to.parent().unwrap_or(Path::new(".")),a.size)?;
    receive(a, to, pr, cancel, &want, transfer::Stream::new(a,cancel,pr))
}

fn receive(a: &Asset, to: &Path, pr: &Progress, cancel: &AtomicBool, want: &str, mut rd: impl Read) -> Res<()> {
    let mut f = tempfile::Builder::new().suffix(".part").tempfile_in(to.parent().unwrap_or(Path::new(".")))
        .map_err(|x| format!("{}: {x}", to.display()))?;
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
        if a.size != 0 && k as u64 > a.size - n {
            return Err(format!("{} exceeded the announced size of {} bytes", a.name, a.size));
        }
        f.write_all(&buf[..k]).map_err(|x| format!("{}: {x}", to.display()))?;
        h.update(&buf[..k]);
        n += k as u64;
        pr.done.store(n, Ordering::Relaxed);
    }
    f.flush().map_err(|x| format!("{}: {x}", to.display()))?;
    if a.size != 0 && n != a.size {
        return Err(format!("{}: {n} bytes came, GitHub says {}; nothing was changed", a.name, a.size));
    }
    let got = crate::core::hex(&h.finalize());
    if got != want {
        return Err(format!("{}: its SHA-256 is not the one GitHub gives ({got} against {want}); nothing was changed", a.name));
    }
    f.as_file().sync_all().map_err(|x| format!("{}: {x}", to.display()))?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled.".into());
    }
    f.persist(to).map_err(|x| format!("{}: {x}", to.display()))?;
    Ok(())
}

/// Puts a downloaded launcher in place of the running one: the running exe becomes `<name>.old` (Windows lets a
/// running exe be renamed, not overwritten), the new one takes its name. If the second step fails the first is undone.
const LAUNCHER_ONLY_BACKUP: &str = "exe.previous";

fn swap_exe(new_exe: &Path, backup_extension: &str) -> Res<()> {
    let me = std::env::current_exe().map_err(|x| format!("the launcher's own path is not known ({x})"))?;
    replace_launcher(&me, new_exe, backup_extension)
}

fn replace_launcher(me: &Path, new_exe: &Path, backup_extension: &str) -> Res<()> {
    let old = me.with_extension(backup_extension);
    fs::rename(me, &old).map_err(|x| format!("the running launcher could not be set aside ({x}); nothing was changed"))?;
    if let Err(x) = fs::rename(new_exe, me) {
        if let Err(restore) = fs::rename(&old, me) {
            return Err(format!("Launcher update failed ({x}). Restore failed ({restore}). Rename {} back to {} before restarting.", old.display(), me.display()));
        }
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
    if crate::core::base_missing(game, &set) {
        return Err(missing_base_message(exe_dir().ok().as_deref()));
    }
    if st.stock_game().is_some_and(|g| g.build == crate::core::STAGING3.build || g.build == crate::core::STAGING4.build) && !set.is_empty() {
        let installed = crate::core::list_mods(game);
        let mods = game.join("mods");
        let outside: Vec<_> = installed.iter().filter(|m| m.on
            && crate::core::installed_from(&mods, &m.id).is_some_and(|s| s.starts_with(crate::core::RELEASE_NAME))
            && !set.iter().any(|(_, pack)|
            pack.mods.iter().any(|entry| entry.id == m.id))).map(|m| m.id.as_str()).collect();
        if !outside.is_empty() {
            return Err(format!("This staging pack supports a smaller mod list. Switch off these mods in Mods, then press Set up mods again: {}", outside.join(", ")));
        }
    }
    let paths: Vec<PathBuf> = set.iter().map(|x| x.0.clone()).collect();
    let r = crate::core::easy_setup(game, &paths, st, pr)?;
    if set.iter().any(|(_, m)| crate::core::official(m) && m.mods.iter().any(|md| md.id == "dt_tools"))
        && crate::core::public_tools_missing(game, st) {
        return Err("Tools setup did not install and register the plug-in for this Steam build. Close the game and run Set up mods again.".into());
    }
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
    let set = crate::core::release_set(st);
    // An older launcher can leave the complete models pack and every mod folder in
    // place while only updating its executable. An incompatible Tools pack is
    // excluded from the release set, so fetch Tools even if the base is installed.
    let need_tools = crate::core::is_public3(st) && set.is_empty();
    let need_base = crate::core::base_missing(game, &set)
        || (need_tools && !base_beside_launcher() && !crate::core::base_installed(&game.join("mods")));
    if need_base || need_tools {
        crate::core::need_closed(game)?;
        pr.say(if need_tools { "looking for Tools for this Steam build" } else { "looking for the models and maps pack" });
        let rel = check(&packs_here(), st.stock_game().map(|g| g.build))?;
        if need_tools && rel.pack.is_none() {
            return Err("No compatible Tools pack was found for this Steam build. Press UPDATE to try again. Your installed mods have been kept.".into());
        }
        let dir = exe_dir()?;
        let mut assets = Vec::new();
        if need_base {
            assets.push(rel.base.as_ref().ok_or_else(|| missing_base_message(Some(&dir)))?);
        }
        assets.extend(rel.pack.iter());
        return fetch_set(game, &dir, &assets, pr, cancel);
    }
    set_up(game, &crate::core::game_state(game), pr)
}

/// What a player is told when the models and maps pack is nowhere (1.5.25): which file, and the folder it goes in.
pub fn missing_base_message(launcher_dir: Option<&Path>) -> String {
    let at = launcher_dir.map_or_else(|| "the folder that holds DirtTownLauncher.exe".to_string(), |d| d.display().to_string());
    format!("{MISSING_BASE_START} (dirttown_base_1.4.5.dtbase, about 1.7 GB) is missing, so nothing was downloaded. \
        Download it here: {} Put it in this folder: {at}. Then open the launcher again and press UPDATE.", base_download_url())
}
/// How `missing_base_message` begins: the Start page shows its download button for an error that starts so.
pub const MISSING_BASE_START: &str = "The models and maps pack";
/// A base pack file is beside the launcher (or in its packs folder).
pub fn base_beside_launcher() -> bool {
    crate::core::bundled_packs().iter().any(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(BASE_EXT)))
}
/// UPDATE would bring a mods pack that needs the base pack, the release offers no base pack, and none is beside the
/// launcher or installed: said before anything downloads.
pub fn base_missing_before_update(rel: &Release, game: &Path, st: &crate::core::GameState) -> bool {
    let needs_base = rel.pack.as_ref().is_some_and(|p| p.shared_base || st.stock_game().is_some_and(|g| crate::core::same_family(g.build, crate::core::FULL.build)));
    needs_base && rel.base.is_none() && !base_beside_launcher() && !crate::core::base_installed(&game.join("mods"))
}
/// Where players put a base pack they downloaded by hand (1.5.25): the game folder and their Downloads folder.
pub fn base_search_dirs(game: &Path) -> Vec<PathBuf> {
    let mut v = vec![game.to_path_buf()];
    if let Some(home) = std::env::var_os("USERPROFILE") {
        v.push(PathBuf::from(home).join("Downloads"));
    }
    v
}
/// The base pack a player downloaded by hand, when the launcher needs one: matched by the release's base asset name
/// and size when the release offers one, else by its pack.toml. None when a base is beside the launcher or installed.
pub fn found_base(rel: Option<&Release>, game: &Path) -> Option<PathBuf> {
    if base_beside_launcher() || crate::core::base_installed(&game.join("mods")) {
        return None;
    }
    let want = rel.and_then(|r| r.base.as_ref()).map(|a| (a.name.as_str(), a.size));
    crate::core::found_bases(&base_search_dirs(game), want).into_iter().next()
}
/// USE IT (1.5.25): the base pack found at `found` goes beside the launcher (moved; copied when it is on another
/// drive), then the mods are set up: with the release's mods pack and launcher when `rel` brings them. Returns what
/// was done and whether the launcher must restart.
pub fn use_found_base(found: &Path, rel: Option<&Release>, game: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<(String, bool)> {
    crate::core::need_closed(game)?;
    if let Some(asset) = rel.and_then(|r| r.base.as_ref()).filter(|a| a.sha256.is_some()) {
        if !verified(found, asset) { return Err("The base pack did not match its release checksum.".into()); }
    }
    let to = exe_dir()?.join(found.file_name().ok_or("the found file has no name")?);
    let how = place_file(found, &to, pr)?;
    let st = crate::core::game_state(game);
    match rel {
        Some(r) if r.pack.is_some() || r.newer_launcher() => {
            let mut r = r.clone();
            r.base = None;
            let (said, restart) = if r.pack.is_some() {
                run(&r, Some(game), pr, cancel)?
            } else {
                let s = set_up(game, &st, pr)?;
                let (l, restart) = install_launcher(&r, Some(game), pr, cancel, "exe.old")?;
                (format!("{s} {l}"), restart)
            };
            Ok((format!("{how} {said}"), restart))
        }
        _ => Ok((format!("{how} {}", set_up(game, &st, pr)?), false)),
    }
}
/// Moves `from` to `to` (a copy, through a .part file, when the rename fails across drives).
fn place_file(from: &Path, to: &Path, pr: &Progress) -> Res<String> {
    let name = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if from == to {
        return Ok(format!("{name} is beside the launcher."));
    }
    pr.say(&format!("moving {name} beside the launcher"));
    if fs::rename(from, to).is_ok() {
        return Ok(format!("{name} moved beside the launcher."));
    }
    let mut part = tempfile::NamedTempFile::new_in(to.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let mut source = fs::File::open(from).map_err(|e| e.to_string())?;
    std::io::copy(&mut source, &mut part).map_err(|e| format!("{name} could not be copied ({e})"))?;
    part.as_file().sync_all().map_err(|e| e.to_string())?;
    part.persist(to).map_err(|e| format!("{name} could not be put beside the launcher ({e})"))?;
    Ok(format!("{name} copied beside the launcher (the original stays where it was)."))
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
        Err(x) => Err(format!("Launcher updated, but the new base mods pack could not be fetched or set up: {x} Your mods are as they were; press Set up mods to try again.")),
    }
}

// A manual public download and the updater's .dtpack have identical contents.
fn cache_alias(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(PUBLIC_PACK_EXT) || e.eq_ignore_ascii_case(PUBLIC36_PACK_EXT)) {
        path.with_extension(PACK_EXT)
    } else { path.to_path_buf() }
}

/// The packs beside the launcher, as (file name, size).
pub fn packs_here() -> Vec<(String, u64)> {
    crate::core::bundled_packs().into_iter()
        .filter_map(|p| {
            let size = fs::metadata(&p).ok()?.len();
            let name = cache_alias(&p).file_name()?.to_string_lossy().into_owned();
            Some((name, size))
        })
        .collect()
}

/// Use the separate backup name for launcher-only updates so startup does not run legacy pack setup.
pub fn run_launcher(rel: &Release, game: Option<&Path>, pr: &Progress, cancel: &AtomicBool) -> Res<(String, bool)> {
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
    if let Some(game) = game {
        crate::core::need_closed(game)?;
    }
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
        let game = game.ok_or("pick your game on Play first")?;
        if crate::core::game_running(game) {
            return Err("Close the game first, then press UPDATE: the mods are set up with the game closed.".into());
        }
        // said before anything downloads (1.5.25): the mods pack alone cannot be set up without the base pack
        if base_missing_before_update(rel, game, &crate::core::game_state(game)) {
            return Err(missing_base_message(Some(&dir)));
        }
        let result = fetch_set(game, &dir, &packs, pr, cancel)?;
        said.push(format!("mods updated ({result})"));
    }
    let (launcher_status, restart) = install_launcher(rel, game, pr, cancel, "exe.old")?;
    if restart {
        said.push(launcher_status);
    }
    if said.is_empty() {
        return Ok(("Nothing to update.".into(), false));
    }
    Ok((format!("Updated to {}: {}.", rel.tag, said.join("; ")), restart))
}

pub(crate) fn recovery_release(game: &Path) -> Release {
    let [base, tools] = repair::public_pair();
    Release {
        tag: "v1.5.48".into(), version: (1,5,48), name: "Public recovery".into(),
        launcher: None, pack: Some(tools), pack_tag: "v1.5.48-packs".into(),
        base: (!crate::core::base_installed(&game.join("mods")) && !base_beside_launcher()).then_some(base),
        base_tag: "v1.5.24-packs".into(),
        news: Vec::new(),
    }
}
