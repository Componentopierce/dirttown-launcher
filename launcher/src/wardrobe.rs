//! Per-install Crew Locker preference. Keep it outside the verified mods.
use std::{fs, io::{self, Write}, path::Path};

fn read(game: &Path) -> io::Result<String> {
    match fs::read_to_string(game.join("dt_wardrobe.txt")) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn value(line: &str) -> Option<&str> {
    let (key, v) = line.trim_start_matches('\u{feff}').split('#').next()?.split_once('=')?;
    key.trim().eq_ignore_ascii_case("enabled").then(|| v.trim())
}

pub fn enabled(game: &Path) -> io::Result<bool> {
    Ok(!read(game)?.lines().filter_map(value).any(|v| v.eq_ignore_ascii_case("false")))
}

fn write(game: &Path, on: bool) -> io::Result<()> {
    let old = read(game)?;
    let mut out = tempfile::NamedTempFile::new_in(game)?;
    for line in old.lines() {
        if value(line).is_some() {
            if let Some((_, comment)) = line.split_once('#') {
                writeln!(out, "#{comment}")?;
            }
        } else {
            writeln!(out, "{line}")?;
        }
    }
    writeln!(out, "enabled = {on}")?;
    out.as_file().sync_all()?;
    out.persist(game.join("dt_wardrobe.txt")).map_err(|e| e.error)?;
    Ok(())
}

pub fn set(game: &Path, on: bool) -> Result<String, String> {
    if crate::core::game_running(game) {
        return Err("Close Dirt Town before changing player customization.".into());
    }
    write(game, on).map_err(|e| format!("Could not save Crew Locker settings ({e})."))?;
    Ok(if on {
        "Crew Locker enabled. Press Ctrl+U in game."
    } else {
        "Crew Locker disabled on this PC. Your saved outfit is preserved."
    }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wardrobe_toggle_keeps_garments_and_unknown_settings() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        let file = game.join("dt_wardrobe.txt");
        assert!(enabled(game).unwrap());
        fs::write(&file, "\u{feff}Enabled\t= FALSE # player\nenabled = true\ngarments = 1,2,0,3,4\nseason = auto\n").unwrap();
        assert!(!enabled(game).unwrap());
        for on in [true, false, true] {
            write(game, on).unwrap();
            assert_eq!(enabled(game).unwrap(), on);
            let text = read(game).unwrap();
            assert_eq!(text.lines().filter_map(value).count(), 1);
            assert!(text.contains("# player\ngarments = 1,2,0,3,4\nseason = auto\n"));
        }
        assert_eq!(fs::read_dir(game).unwrap().count(), 1);
    }

    #[test]
    fn wardrobe_errors_do_not_replace_existing_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("dt_wardrobe.txt");
        fs::write(&file, [0xff, 1]).unwrap();
        assert!(write(dir.path(), false).is_err());
        assert_eq!(fs::read(file).unwrap(), [0xff, 1]);
    }

    #[test]
    fn grading_reference_has_a_dedicated_sheet_and_locker_uses_ctrl_u() {
        let notes = crate::controls::markdown();
        for text in ["## C.A.E.G. Smooth Grading", "F7 on foot", "Ctrl+Shift+G", "F at stick, then G", "Ctrl+U", "ErrandBoy"] {
            assert!(notes.contains(text), "{text}");
        }
        assert!(!notes.lines().any(|l| l.contains("Crew Locker") && l.contains("| I |")));
    }
}
