//! The radio's own files across an update (1.5.14). An update replaces mods\dt_tools whole, which lost the player's
//! favourites, hearing range and pasted stations. They are read before the folder goes and written back after:
//!   dt_radio_favourites.txt, dt_radio_radius.txt   put back as they were
//!   radio_stations.toml                            left exactly as the new pack has it. The player's own [[station]]
//!                                                  blocks (none of their urls was ever shipped) become favourites
//! A station added to radio_stations.toml changes the game's online data stamp, so that player is turned away from
//! every join; the favourites file is no part of the stamp (measured 2026-12-10).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub const STATIONS: &str = "radio_stations.toml";
const FAVOURITES: &str = "dt_radio_favourites.txt";
// Local opt-out beside the tools DLL. Leave the online data stamp alone.
const DISABLED: &str = "dt_radio_disabled.txt";

pub fn enabled(dir: &Path) -> bool {
    !dir.join(DISABLED).is_file()
}

pub fn set_enabled(dir: &Path, on: bool) -> std::io::Result<()> {
    let file = dir.join(DISABLED);
    if on {
        match fs::remove_file(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    } else {
        fs::write(file, "Portable radio disabled on this PC. Enable it in launcher Settings.\n")
    }
}

const KEPT: [&str; 8] = [
    DISABLED,
    FAVOURITES, "dt_radio_radius.txt", "dt_radio_card.txt", "dt_radio_sound.txt",
    "dt_radio_recent.txt", "dt_radio_host.txt", "dt_spawner_library.txt",
];
/// Every stream url any release has shipped in radio_stations.toml: a station with one of these is ours, not theirs.
const SHIPPED_URLS: &str = include_str!("../radio_shipped_urls.txt");

/// What was read out of the old dt_tools folder.
#[derive(Default)]
pub struct Carried {
    files: Vec<(&'static str, Vec<u8>)>,
    stations: Option<String>,
}

pub fn carry_out(dir: &Path) -> Carried {
    Carried {
        files: KEPT.iter().filter_map(|n| fs::read(dir.join(n)).ok().map(|b| (*n, b))).collect(),
        stations: fs::read(dir.join(STATIONS)).ok().map(|b| String::from_utf8_lossy(&b).into_owned()),
    }
}

/// Writes the carried files into the new folder, and the player's own stations into the favourites file.
/// A file that cannot be written is left as the pack has it: it never stops an update.
pub fn carry_in(dir: &Path, carried: Carried) {
    for (name, bytes) in &carried.files {
        let _ = fs::write(dir.join(name), bytes);
    }
    let (Some(old), Ok(new)) = (carried.stations, fs::read_to_string(dir.join(STATIONS))) else { return };
    let file = dir.join(FAVOURITES);
    let have = fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    if let Some(all) = favourites_with(&have, &new, &old) {
        let _ = fs::write(file, all);
    }
}

/// The favourites text (the plug-in's lines: name, a tab, url) with the player's own stations from `old` added, or
/// None when there are none to add. `new` is the shipped station file of this release.
pub fn favourites_with(have: &str, new: &str, old: &str) -> Option<String> {
    let mut known: BTreeSet<String> = SHIPPED_URLS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
    known.extend(stations(new).into_iter().flat_map(|s| s.1));
    let favourite: BTreeSet<&str> = have.lines().filter_map(|l| l.split_once('\t').map(|x| x.1.trim())).collect();
    let mut out = have.to_string();
    let mut added = false;
    for (name, urls) in stations(old) {
        // a block with a url we know is ours, or already moved; one with no playable url is no station
        if urls.iter().any(|u| known.contains(u)) {
            continue;
        }
        let Some(url) = urls.iter().find(|u| u.starts_with("http://") || u.starts_with("https://")) else { continue };
        known.extend(urls.iter().cloned());
        if favourite.contains(url.as_str()) {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        let name = name.replace(['\t', '\r', '\n'], " ");
        out.push_str(&format!("{}\t{url}\n", if name.is_empty() { "Pasted station" } else { &name }));
        added = true;
    }
    added.then_some(out)
}

/// Each [[station]] block: its name and its urls, read as the plug-in reads them.
fn stations(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let mut cur: Option<(String, Vec<String>)> = None;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("[[") || (t.starts_with('[') && t.ends_with(']')) {
            out.extend(cur.take());
            if t == "[[station]]" {
                cur = Some((String::new(), Vec::new()));
            }
            continue;
        }
        let Some((name, urls)) = cur.as_mut() else { continue };
        if let Some((k, v)) = t.split_once('=') {
            let v = v.trim();
            let v = match v.strip_prefix('"') {
                Some(rest) => rest.split('"').next().unwrap_or(""),
                None => v.split(" #").next().unwrap_or("").trim(),
            };
            match k.trim() {
                "name" => *name = v.to_string(),
                "url" | "backup" if !v.is_empty() => urls.push(v.to_string()),
                _ => {}
            }
        }
    }
    out.extend(cur.take());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "# stations\n\n[[station]]\nname = \"Country\"\nurl = \"https://example.org/new-country\"\n";
    /// the old shipped Country station, with its shipped urls
    const OLD_SHIPPED: &str = "[[station]]\nname = \"Country\"\nurl = \"https://listen.181fm.com/181-kickincountry_128k.mp3\"\nbackup = \"http://strm112.1.fm/ccountry_mobile_mp3\"\n";
    const MINE: &str = "[[station]]\nname = \"Pasted (my.host)\"\ndial = \"CH 8\"\nurl = \"http://my.host/live\"\n";
    const LINE: &str = "Pasted (my.host)\thttp://my.host/live\n";

    #[test]
    fn only_own_stations_become_favourites_once() {
        let old = format!("{OLD_SHIPPED}\n# a note\n\n{MINE}\n{MINE}");
        let fav = favourites_with("", NEW, &old).expect("one station of the player's");
        assert_eq!(fav, LINE);
        // a second update finds it among the favourites already
        assert!(favourites_with(&fav, NEW, &old).is_none());
        // after what was there, on its own line
        assert_eq!(favourites_with("A\thttp://a/x", NEW, &old).unwrap(), format!("A\thttp://a/x\n{LINE}"));
    }

    #[test]
    fn nothing_of_the_players_adds_nothing() {
        assert!(favourites_with("", NEW, OLD_SHIPPED).is_none());
        assert!(favourites_with("", NEW, NEW).is_none());
        assert!(favourites_with("", NEW, "[[station]]\nname = \"no url\"\n").is_none());
        assert!(favourites_with("", NEW, "[[station]]\nname = \"x\"\nurl = \"file:///c\"\n").is_none());
        // it ships in the new file now
        assert!(favourites_with("", &format!("{NEW}\n{MINE}"), MINE).is_none());
    }

    #[test]
    fn a_replaced_folder_keeps_favourites_and_range_and_the_shipped_station_file() {
        let dir = std::env::temp_dir().join(format!("dtl_radio_keep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FAVOURITES), "a station\thttp://x/y\n").unwrap();
        fs::write(dir.join("dt_radio_radius.txt"), "120\n").unwrap();
        fs::write(dir.join("dt_radio_card.txt"), "shown = false\nkey_hide = \"scrolllock\"\n").unwrap();
        fs::write(dir.join("dt_radio_sound.txt"), "preset = heavy\n").unwrap();
        fs::write(dir.join(STATIONS), format!("{OLD_SHIPPED}\n{MINE}")).unwrap();
        let kept = carry_out(&dir);
        fs::remove_dir_all(&dir).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(STATIONS), NEW).unwrap();
        carry_in(&dir, kept);
        assert_eq!(fs::read_to_string(dir.join(STATIONS)).unwrap(), NEW, "the shipped file, to the byte");
        assert_eq!(fs::read_to_string(dir.join(FAVOURITES)).unwrap(), format!("a station\thttp://x/y\n{LINE}"));
        assert_eq!(fs::read_to_string(dir.join("dt_radio_radius.txt")).unwrap(), "120\n");
        assert_eq!(fs::read_to_string(dir.join("dt_radio_card.txt")).unwrap(), "shown = false\nkey_hide = \"scrolllock\"\n");
        assert_eq!(fs::read_to_string(dir.join("dt_radio_sound.txt")).unwrap(), "preset = heavy\n");
        let _ = fs::remove_dir_all(&dir);
    }
    #[test]
    fn replacing_tools_preserves_personal_menus_but_keeps_shipped_bindings() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        let new = tmp.path().join("new");
        fs::create_dir(&old).unwrap();
        fs::create_dir(&new).unwrap();
        assert!(enabled(&old));
        set_enabled(&old, false).unwrap();
        assert!(!enabled(&old));
        let personal = [
            ("dt_spawner_library.txt", "F\tdozer_d8t\nR\texcavator_kx080\n"),
            ("dt_radio_recent.txt", "Radio One\thttps://example.invalid/stream\n"),
            ("dt_radio_host.txt", "relay = auto\n"),
        ];
        for (name, text) in personal { fs::write(old.join(name), text).unwrap(); }
        for name in ["dt_spawner.toml", "dt_radio.toml", "dt_pad.toml"] {
            fs::write(old.join(name), "old").unwrap();
            fs::write(new.join(name), "release").unwrap();
        }
        fs::write(old.join("dt_radio_view.txt"), "old").unwrap();
        carry_in(&new, carry_out(&old));
        let missing: Vec<_> = personal.iter()
            .filter(|(name, text)| fs::read(new.join(name)).ok().as_deref() != Some(text.as_bytes()))
            .map(|(name, _)| *name).collect();
        assert!(missing.is_empty(), "settings not carried: {missing:?}");
        for name in ["dt_spawner.toml", "dt_radio.toml", "dt_pad.toml"] {
            assert_eq!(fs::read_to_string(new.join(name)).unwrap(), "release");
        }
        assert!(!new.join("dt_radio_view.txt").exists());
        assert!(!enabled(&new));
        set_enabled(&new, true).unwrap();
        assert!(enabled(&new));
        assert_eq!(fs::read_to_string(new.join("dt_radio.toml")).unwrap(), "release");
    }

}
