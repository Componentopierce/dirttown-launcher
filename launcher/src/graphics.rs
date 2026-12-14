//! Only these three game options are owned by graphics presets.
use super::hardware::Tier;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, Value};
const KEYS: [&str; 3] = ["graphics", "render_scale", "mirrors"];
const BACKUP: &str = "settings.machine.before-performance.toml";

pub fn game_path(game: Option<&Path>) -> Option<PathBuf> {
    game.map(PathBuf::from)
        .or_else(|| {
            let mut paths = crate::core::find_games()
                .into_iter()
                .filter(|g| g.manifest && g.path.join("dirttown.exe").is_file());
            let first = paths.next()?;
            paths.next().is_none().then_some(first.path)
        })
        .filter(|p| {
            p.is_absolute()
                && p.join("dirttown.exe").is_file()
                && !p.join("THIS_IS_A_NET_TEST_COPY.txt").exists()
        })
}
pub fn files() -> Vec<PathBuf> {
    let Some(app) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    accounts(&PathBuf::from(app).join("Dirt Town"))
}
fn accounts(root: &Path) -> Vec<PathBuf> {
    let mut list = Vec::new();
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if !entry.file_type().is_ok_and(|t| t.is_dir())
            || !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let p = entry.path().join("settings.machine.toml");
        if fs::symlink_metadata(&p).is_ok_and(|t| t.is_file()) {
            list.push(p)
        }
    }
    list.sort();
    list
}
pub fn backup(file: &Path) -> PathBuf {
    file.with_file_name(BACKUP)
}
fn parse(s: &str) -> Result<DocumentMut, String> {
    let bad = "Could not verify the graphics settings. No changes made.";
    let d = s.parse::<DocumentMut>().map_err(|_| bad)?;
    if !d.get("graphics").is_some_and(|x| x.is_str())
        || !d.get("render_scale").is_some_and(|x| x.is_integer())
        || !d.get("mirrors").is_some_and(|x| x.is_bool())
    {
        return Err(bad.into());
    }
    Ok(d)
}
fn edit(src: &str, values: [Value; 3]) -> Result<String, String> {
    let mut d = parse(src)?;
    for (key, mut v) in KEYS.into_iter().zip(values) {
        let prev = d[key].as_value_mut().unwrap();
        *v.decor_mut() = prev.decor().clone();
        *prev = v;
    }
    let next = d.to_string();
    let mut old: toml::Table = toml::from_str(src).map_err(|e| e.to_string())?;
    let mut new: toml::Table = toml::from_str(&next).map_err(|e| e.to_string())?;
    for k in KEYS {
        old.remove(k);
        new.remove(k);
    }
    if old != new {
        return Err("Other game settings changed during validation.".into());
    }
    Ok(next)
}
fn update(file: &Path, tier: Option<Tier>, running: impl Fn() -> bool) -> Result<String, String> {
    let close = "Close Dirt Town before changing graphics.";
    if running() {
        return Err(close.into());
    }
    let read = |p: &Path| -> Result<String, String> {
        if !fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() < 4 * 1024 * 1024) {
            return Err("Settings file unavailable.".into());
        }
        fs::read_to_string(p).map_err(|e| e.to_string())
    };
    let original = read(file)?;
    let copy = backup(file);
    let values = match tier {
        Some(t) => {
            let (detail, scale, mirrors) = t.options();
            [
                Value::from(detail),
                Value::from(scale),
                Value::from(mirrors),
            ]
        }
        None => {
            let d = parse(&read(&copy)?)?;
            KEYS.map(|k| d[k].as_value().unwrap().clone())
        }
    };
    let next = edit(&original, values)?;
    if original == next {
        return Ok("These graphics settings are already active.".into());
    }
    if tier.is_some() {
        if copy.try_exists().map_err(|e| e.to_string())? {
            parse(&read(&copy)?)?;
        } else {
            let mut tmp = tempfile::NamedTempFile::new_in(file.parent().unwrap())
                .map_err(|e| e.to_string())?;
            tmp.write_all(original.as_bytes())
                .and_then(|_| tmp.as_file().sync_all())
                .map_err(|e| e.to_string())?;
            tmp.persist_noclobber(&copy).map_err(|e| e.to_string())?;
            if read(&copy)? != original {
                return Err("Backup verification failed.".into());
            }
        }
    }
    if running() {
        return Err(close.into());
    }
    if read(file)? != original {
        return Err("The game settings changed. Try again.".into());
    }
    super::atomic(file, next.as_bytes())?;
    if read(file)? != next {
        return Err("Check the settings file. Your backup is available.".into());
    }
    Ok(if tier.is_some() {
        "Graphics saved for next launch. Original graphics backed up."
    } else {
        "Original graphics restored for next launch."
    }
    .into())
}
pub fn apply(game: Option<&Path>, file: &Path, tier: Option<Tier>) -> Result<String, String> {
    let game = game_path(game).ok_or("Select your Steam Dirt Town folder in the launcher.")?;
    if !files().iter().any(|f| f == file) {
        return Err("Select a current Dirt Town account.".into());
    }
    update(file, tier, || crate::core::game_running(&game))
}
#[cfg(test)]
mod tests {
    use super::*;
    const S:&str="graphics = \"low\" # old\nrender_scale = 75\nmirrors = true\nfullscreen = true\nvolume = 0.5\nkeep_speed = true\n[[mod_off]]\nid = 'other'\n[controls]\nkey = 32\n";
    #[test]
    fn roundtrip_preserves_settings_and_first_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.machine.toml");
        fs::write(&f, S).unwrap();
        for tier in [Tier::Balanced, Tier::Performance, Tier::Quality] {
            update(&f, Some(tier), || false).unwrap();
            let src = fs::read_to_string(&f).unwrap();
            let d = parse(&src).unwrap();
            let (a, b, c) = tier.options();
            assert_eq!(d["graphics"].as_str(), Some(a));
            assert_eq!(d["render_scale"].as_integer(), Some(b));
            assert_eq!(d["mirrors"].as_bool(), Some(c));
            assert!(
                src.contains("# old")
                    && src.contains("keep_speed = true")
                    && src.contains("key = 32")
            );
            assert_eq!(fs::read_to_string(backup(&f)).unwrap(), S);
        }
        fs::write(&f, fs::read_to_string(&f).unwrap().replace("0.5", "0.7")).unwrap();
        update(&f, None, || false).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), S.replace("0.5", "0.7"));
    }
    #[test]
    fn refuses_busy_changed_missing_or_invalid() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("settings.machine.toml");
        for s in ["bad [", "", "graphics = 4", S] {
            fs::write(&f, s).unwrap();
            assert!(update(&f, Some(Tier::Balanced), || s == S).is_err());
            assert!(update(&f, None, || false).is_err());
            assert!(!backup(&f).exists());
            assert_eq!(fs::read_to_string(&f).unwrap(), s);
        }
        let once = std::cell::Cell::new(false);
        assert!(update(&f, Some(Tier::Quality), || {
            if once.replace(true) {
                fs::write(&f, "changed").unwrap()
            }
            false
        })
        .is_err());
        assert_eq!(fs::read_to_string(f).unwrap(), "changed");
    }
    #[test]
    fn account_isolation() {
        let temp = tempfile::tempdir().unwrap();
        for id in ["0001", "0002", "other"] {
            let p = temp.path().join(id);
            fs::create_dir(&p).unwrap();
            fs::write(p.join("settings.machine.toml"), S).unwrap();
        }
        let list = accounts(temp.path());
        assert_eq!(list.len(), 2);
        update(&list[0], Some(Tier::Quality), || false).unwrap();
        assert_eq!(fs::read_to_string(&list[1]).unwrap(), S);
    }
    #[test]
    fn actual_format_in_temp_copy() {
        let files = files();
        for f in files {
            let temp = tempfile::tempdir().unwrap();
            let p = temp.path().join("settings.machine.toml");
            fs::copy(&f, &p).unwrap();
            update(&p, Some(Tier::Balanced), || false).unwrap();
            if backup(&p).exists() {
                update(&p, None, || false).unwrap();
            }
            let doc = |path: &Path| {
                fs::read_to_string(path)
                    .unwrap()
                    .parse::<toml::Table>()
                    .unwrap()
            };
            assert_eq!(doc(&f), doc(&p));
        }
    }
}
