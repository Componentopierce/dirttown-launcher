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

#[cfg(test)]
mod tests {
    use super::compare;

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
