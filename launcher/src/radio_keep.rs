//! The radio's own files across an update (1.5.14). An update replaces mods\dt_tools whole, which lost the player's
//! favourites, hearing range and pasted stations. They are read before the folder goes and written back after:
//!   dt_radio_favourites.txt, dt_radio_radius.txt   put back as they were
//!   radio_stations.toml                            the new shipped file wins; the player's own [[station]] blocks
//!                                                  (none of their urls was ever shipped) are appended to it
//! Appending keeps the shipped bytes as the file's start, which is how it still counts as the release's file.

use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub const STATIONS: &str = "radio_stations.toml";
const KEPT: [&str; 2] = ["dt_radio_favourites.txt", "dt_radio_radius.txt"];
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

/// Writes the carried files into the new folder. When stations of the player's were appended, returns the new
/// radio_stations.toml's size and SHA-256 (for mods\.installed, so the sideloader does not call it the wrong size).
/// A file that cannot be written is left as the pack has it: it never stops an update.
pub fn carry_in(dir: &Path, carried: Carried) -> Option<(u64, String)> {
    for (name, bytes) in &carried.files {
        let _ = fs::write(dir.join(name), bytes);
    }
    let new = fs::read_to_string(dir.join(STATIONS)).ok()?;
    let merged = merge_stations(&new, carried.stations.as_deref()?)?;
    fs::write(dir.join(STATIONS), &merged).ok()?;
    Some((merged.len() as u64, sha(merged.as_bytes())))
}

/// The new shipped file with the player's own stations after it, or None when there are none to add.
pub fn merge_stations(new: &str, old: &str) -> Option<String> {
    let mut known: BTreeSet<String> = SHIPPED_URLS.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
    known.extend(stations(new).into_iter().flat_map(|s| s.0));
    let nl = if new.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = new.to_string();
    let mut added = false;
    for (urls, lines) in stations(old) {
        // a block with no url is no station; one with a url we know is ours, or already added
        if urls.is_empty() || urls.iter().any(|u| known.contains(u)) {
            continue;
        }
        known.extend(urls);
        if !out.ends_with('\n') {
            out.push_str(nl);
        }
        out.push_str(nl);
        for l in lines {
            out.push_str(&l);
            out.push_str(nl);
        }
        added = true;
    }
    added.then_some(out)
}

/// Each [[station]] block: its urls (read as the plug-in reads them) and its lines, without trailing blank or
/// comment lines.
fn stations(text: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let mut out: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut cur: Option<(Vec<String>, Vec<String>)> = None;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("[[") || (t.starts_with('[') && t.ends_with(']')) {
            out.extend(cur.take());
            if t == "[[station]]" {
                cur = Some((Vec::new(), vec![line.to_string()]));
            }
            continue;
        }
        let Some((urls, lines)) = cur.as_mut() else { continue };
        lines.push(line.to_string());
        if let Some((k, v)) = t.split_once('=') {
            let v = v.trim();
            let v = match v.strip_prefix('"') {
                Some(rest) => rest.split('"').next().unwrap_or(""),
                None => v.split(" #").next().unwrap_or("").trim(),
            };
            if matches!(k.trim(), "url" | "backup") && !v.is_empty() {
                urls.push(v.to_string());
            }
        }
    }
    out.extend(cur.take());
    for (_, lines) in &mut out {
        while lines.last().is_some_and(|l| l.trim().is_empty() || l.trim().starts_with('#')) {
            lines.pop();
        }
    }
    out
}

/// radio_stations.toml still counts as the release's file when the player's stations follow the shipped bytes.
pub fn starts_with_shipped(file: &Path, size: u64, sha256: &str) -> bool {
    fs::read(file).is_ok_and(|b| b.len() as u64 >= size && sha(&b[..size as usize]).eq_ignore_ascii_case(sha256))
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: &str = "# stations\n\n[[station]]\nname = \"Country\"\nurl = \"https://example.org/new-country\"\n";
    /// the old shipped Country station, with its shipped urls
    const OLD_SHIPPED: &str = "[[station]]\nname = \"Country\"\nurl = \"https://listen.181fm.com/181-kickincountry_128k.mp3\"\nbackup = \"http://strm112.1.fm/ccountry_mobile_mp3\"\n";
    const MINE: &str = "[[station]]\nname = \"Pasted (my.host)\"\ndial = \"CH 8\"\nurl = \"http://my.host/live\"\n";

    #[test]
    fn the_new_file_wins_and_only_own_stations_follow_it() {
        let old = format!("{OLD_SHIPPED}\n# a note\n\n{MINE}\n{MINE}");
        let m = merge_stations(NEW, &old).expect("one station of the player's");
        assert!(m.starts_with(NEW), "{m}");
        assert_eq!(m.matches("http://my.host/live").count(), 1, "no duplicates: {m}");
        assert!(!m.contains("181-kickincountry") && !m.contains("ccountry_mobile"), "an old shipped url came back: {m}");
        assert_eq!(stations(&m).len(), 2);
        // a second update finds the same one station, once
        let again = merge_stations(NEW, &m).expect("still theirs");
        assert_eq!(again, m);
    }

    #[test]
    fn nothing_to_add_leaves_the_file_alone() {
        assert!(merge_stations(NEW, OLD_SHIPPED).is_none());
        assert!(merge_stations(NEW, NEW).is_none());
        assert!(merge_stations(NEW, "[[station]]\nname = \"no url\"\n").is_none());
        // already in the new file
        assert!(merge_stations(&format!("{NEW}\n{MINE}"), MINE).is_none());
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let new = NEW.replace('\n', "\r\n");
        let m = merge_stations(&new, MINE).unwrap();
        assert!(m.starts_with(&new) && m.matches('\n').count() == m.matches("\r\n").count(), "{m:?}");
    }

    #[test]
    fn favourites_range_and_stations_survive_a_replaced_folder() {
        let dir = std::env::temp_dir().join(format!("dtl_radio_keep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("dt_radio_favourites.txt"), "a station\thttp://x/y\n").unwrap();
        fs::write(dir.join("dt_radio_radius.txt"), "120\n").unwrap();
        fs::write(dir.join(STATIONS), format!("{OLD_SHIPPED}\n{MINE}")).unwrap();
        let kept = carry_out(&dir);
        fs::remove_dir_all(&dir).unwrap();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(STATIONS), NEW).unwrap();
        let (size, hash) = carry_in(&dir, kept).expect("the file changed");
        let now = fs::read(dir.join(STATIONS)).unwrap();
        assert_eq!((now.len() as u64, sha(&now)), (size, hash));
        assert_eq!(fs::read_to_string(dir.join("dt_radio_favourites.txt")).unwrap(), "a station\thttp://x/y\n");
        assert_eq!(fs::read_to_string(dir.join("dt_radio_radius.txt")).unwrap(), "120\n");
        // still the release's file: the shipped bytes are its start
        assert!(starts_with_shipped(&dir.join(STATIONS), NEW.len() as u64, &sha(NEW.as_bytes())));
        assert!(!starts_with_shipped(&dir.join(STATIONS), NEW.len() as u64, &sha(b"other")));
        let _ = fs::remove_dir_all(&dir);
    }
}
