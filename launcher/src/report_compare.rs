//! Compare the configuration rows of two reports without reading their log contents.

use crate::core::Res;
use std::io::Read;
use std::path::Path;

pub fn read(path: &Path) -> Res<String> {
    const LIMIT: u64 = 256 * 1024;
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open report: {e}"))?;
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes).map_err(|e| format!("Could not read report: {e}"))?;
    if bytes.len() as u64 > LIMIT {
        return Err("This file is larger than a Problems report. Select a saved Copy Report.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Save the host's Copy Report as a UTF-8 text file.".into())
}

struct Config<'a> {
    launcher: &'a str,
    build: &'a str,
    enabled: Vec<&'a str>,
}

fn config(text: &str) -> Res<Config<'_>> {
    let field = |prefix: &str| text.lines()
        .find_map(|line| line.trim_start_matches('\u{feff}').trim().strip_prefix(prefix));
    let launcher = field("Dirt Town launcher ").and_then(|line| line.split_whitespace().next())
        .ok_or("The file is missing the Dirt Town launcher version.")?;
    let build = field("steam build ").and_then(|line| line.split_whitespace().next())
        .ok_or("The file is missing the Steam build.")?;
    let (count, list) = field("mods on (").and_then(|line| line.split_once("):"))
        .ok_or("The file is missing the list of enabled mods.")?;
    let enabled: Vec<_> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    if count.parse::<usize>().ok() != Some(enabled.len()) {
        return Err("The enabled mod list is incomplete. Copy a fresh report.".into());
    }
    Ok(Config { launcher, build, enabled })
}

pub fn compare(host: &str, guest: &str) -> Res<String> {
    let host = config(host).map_err(|error| format!("Host report: {error}"))?;
    let guest = config(guest).map_err(|error| format!("Your report: {error}"))?;
    let mut lines = Vec::new();
    if host.build != guest.build {
        lines.push(format!("Steam build differs. Host {}. Yours {}.", host.build, guest.build));
    } else if host.build == "?" {
        lines.push("Steam build is unknown in both reports.".into());
    }
    if host.launcher != guest.launcher {
        lines.push(format!("Launcher version differs. Host {}. Yours {}.", host.launcher, guest.launcher));
    }

    let host_only: Vec<_> = host.enabled.iter().copied().filter(|m| !guest.enabled.contains(m)).collect();
    let guest_only: Vec<_> = guest.enabled.iter().copied().filter(|m| !host.enabled.contains(m)).collect();
    if !host_only.is_empty() {
        lines.push(format!("Enabled only by host: {}.", host_only.join(", ")));
    }
    if !guest_only.is_empty() {
        lines.push(format!("Enabled only by you: {}.", guest_only.join(", ")));
    }
    let host_shared = host.enabled.iter().filter(|m| guest.enabled.contains(m));
    let guest_shared = guest.enabled.iter().filter(|m| host.enabled.contains(m));
    if !host_shared.eq(guest_shared) {
        lines.push("The common enabled mods are in a different load order.".into());
    } else if host_only.is_empty() && guest_only.is_empty() {
        lines.push(format!("All {} enabled mod IDs and their load order match.", host.enabled.len()));
    }
    lines.push("If joining still fails with a matching configuration, compare the installed mod files.".into());
    Ok(lines.join("\n"))
}

/// A "DT-STAMP" line (core::mod_stamp, FIX MY INSTALL, COPY MY STAMP): the stamp, the build, and each enabled mod
/// with a short hash of its files, in load order.
struct Stamp<'a> {
    stamp: &'a str,
    build: &'a str,
    mods: Vec<(&'a str, &'a str)>,
    /// the game's own mods in the data home (1.5.18; older stamps have none)
    game: Vec<(&'a str, &'a str)>,
}

fn stamp(text: &str) -> Res<Stamp<'_>> {
    let line = text.lines().map(|l| l.trim_start_matches('\u{feff}').trim()).find(|l| l.starts_with("DT-STAMP "))
        .ok_or("That is not a stamp. Ask your friend for COPY MY STAMP (a line starting with DT-STAMP).")?;
    let mut w = line.split_whitespace();
    let (Some("DT-STAMP"), Some(stamp), Some("build"), Some(build), Some("mods")) = (w.next(), w.next(), w.next(), w.next(), w.next()) else {
        return Err("The stamp is cut short. Copy it again.".into());
    };
    let (list, game) = match w.next() {
        Some("game") => ("", w.next().unwrap_or("")),
        Some(list) => (list, if w.next() == Some("game") { w.next().unwrap_or("") } else { "" }),
        None => ("", ""),
    };
    Ok(Stamp { stamp, build, mods: pairs(list)?, game: pairs(game)? })
}
fn pairs(list: &str) -> Res<Vec<(&str, &str)>> {
    Ok(list.split(',').filter(|m| !m.is_empty()).map(|m| m.split_once('=').ok_or("The stamp is cut short. Copy it again.")).collect::<Result<Vec<_>, _>>()?)
}

/// Host's stamp against yours: the same stamp, or which mods differ (on for one of you only, other files, order).
pub fn compare_stamps(host: &str, mine: &str) -> Res<String> {
    let h = stamp(host).map_err(|e| format!("Host's stamp: {e}"))?;
    let m = stamp(mine).map_err(|e| format!("Your stamp: {e}"))?;
    if h.stamp == m.stamp {
        let g = if m.game.is_empty() { String::new() } else { format!(" and {} game mods", m.game.len()) };
        return Ok(format!("Same stamp ({}): the same {} mods{g}, files and load order. You are ready to play together.", m.stamp, m.mods.len()));
    }
    let mut lines = vec![format!("Stamps differ. Host {}. Yours {}.", h.stamp, m.stamp)];
    if h.build != m.build {
        lines.push(format!("Steam build differs. Host {}. Yours {}. Both of you need the same Steam branch.", h.build, m.build));
    }
    let find = |v: &[(&str, &str)], id: &str| v.iter().find(|x| x.0 == id).map(|x| x.1.to_string());
    let host_only: Vec<&str> = h.mods.iter().map(|x| x.0).filter(|id| find(&m.mods, id).is_none()).collect();
    let mine_only: Vec<&str> = m.mods.iter().map(|x| x.0).filter(|id| find(&h.mods, id).is_none()).collect();
    let other: Vec<&str> = m.mods.iter().filter(|x| find(&h.mods, x.0).is_some_and(|hh| hh != x.1)).map(|x| x.0).collect();
    if !host_only.is_empty() {
        lines.push(format!("On only for the host: {}.", host_only.join(", ")));
    }
    if !mine_only.is_empty() {
        lines.push(format!("On only for you: {}.", mine_only.join(", ")));
    }
    if !other.is_empty() {
        lines.push(format!("Different files: {}. One of you has another version; FIX MY INSTALL on both puts the release's back.", other.join(", ")));
    }
    let g_host: Vec<&str> = h.game.iter().map(|x| x.0).filter(|id| find(&m.game, id).is_none()).collect();
    let g_mine: Vec<&str> = m.game.iter().map(|x| x.0).filter(|id| find(&h.game, id).is_none()).collect();
    let g_other: Vec<&str> = m.game.iter().filter(|x| find(&h.game, x.0).is_some_and(|hh| hh != x.1)).map(|x| x.0).collect();
    if !g_host.is_empty() {
        lines.push(format!("Game mods only the host has: {}. They go in the game data folder (%APPDATA%\\Dirt Town\\<your number>\\mods).", g_host.join(", ")));
    }
    if !g_mine.is_empty() {
        lines.push(format!("Game mods only you have: {}.", g_mine.join(", ")));
    }
    if !g_other.is_empty() {
        lines.push(format!("Different game mod files: {}. One of you has another version.", g_other.join(", ")));
    }
    let hs: Vec<&str> = h.mods.iter().map(|x| x.0).filter(|id| find(&m.mods, id).is_some()).collect();
    let ms: Vec<&str> = m.mods.iter().map(|x| x.0).filter(|id| find(&h.mods, id).is_some()).collect();
    if hs != ms {
        lines.push("The mods you share are in a different load order.".into());
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::{compare, compare_stamps};

    #[test]
    fn stamps_name_the_mods_that_differ() {
        let host = "DT-STAMP aaaaaaaaaaaa build 27184849 mods dt_tools=11111111,roller=22222222,d11=33333333";
        let same = compare_stamps(host, host).unwrap();
        assert!(same.starts_with("Same stamp (aaaaaaaaaaaa)"), "{same}");
        let mine = "DT-STAMP bbbbbbbbbbbb build 27184849 mods roller=22222222,dt_tools=11111112,r9400=44444444";
        let r = compare_stamps(host, mine).unwrap();
        assert!(r.contains("On only for the host: d11.") && r.contains("On only for you: r9400."), "{r}");
        assert!(r.contains("Different files: dt_tools.") && r.contains("different load order") && !r.contains("Steam build"), "{r}");
        assert!(compare_stamps(host, "mods on (2): a, b").unwrap_err().contains("not a stamp"));
        assert!(compare_stamps("DT-STAMP x build 1", host).unwrap_err().contains("cut short"));
        // game mods in the data home (1.5.18)
        let gh = "DT-STAMP cccccccccccc build 27290801 mods dt_tools=11111111 game liebherr_r9400=55555555,cat_797=66666666";
        let gm = "DT-STAMP dddddddddddd build 27290801 mods dt_tools=11111111 game cat_797=66666667,hitachi=77777777";
        let r = compare_stamps(gh, gm).unwrap();
        assert!(r.contains("Game mods only the host has: liebherr_r9400.") && r.contains("Game mods only you have: hitachi.") && r.contains("Different game mod files: cat_797."), "{r}");
        assert!(!r.contains("On only") && !r.contains("load order"), "{r}");
        assert!(compare_stamps(gh, gh).unwrap().contains("the same 1 mods and 2 game mods"));
        let only_game = "DT-STAMP eeeeeeeeeeee build 27290801 mods  game cat_797=66666666";
        assert!(compare_stamps(only_game, gh).unwrap().contains("On only for you: dt_tools."));
        let other_build = mine.replace("27184849", "27267753");
        assert!(compare_stamps(host, &other_build).unwrap().contains("Host 27184849. Yours 27267753."));
    }

    #[test]
    fn finds_one_extra_mod_without_misreporting_order() {
        let host = "Dirt Town launcher 1.4.6 / sideloader 2.2.1\nsteam build 27184849 branch public\nmods on (2): dt_tools, roller\n";
        let guest = "Dirt Town launcher 1.4.6 / sideloader 2.2.1\nsteam build 27184849 branch public\nmods on (3): dt_tools, roller, rally_forest\n";
        let result = compare(host, guest).unwrap();
        assert!(result.contains("Enabled only by you: rally_forest."));
        assert!(!result.contains("different load order"));
    }

    #[test]
    fn reports_build_and_order_and_rejects_truncated_reports() {
        let host = "Dirt Town launcher 1.4.6\nsteam build 27184849 branch public\nmods on (2): dt_tools, roller\n";
        let guest = "\u{feff}Dirt Town launcher 1.4.6\r\nsteam build 27212622 branch staging\r\nmods on (2): roller, dt_tools\r\n";
        let result = compare(host, guest).unwrap();
        assert!(result.contains("Host 27184849. Yours 27212622."));
        assert!(result.contains("different load order"));
        assert!(compare(host, &guest.replace("(2)", "(3)")).is_err());
    }
}
