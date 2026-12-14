//! Optional, local-only Lossless Scaling 3.2.2 profile. Never used on lobby join.
use super::hardware::FramePlan;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
use xml::reader::{EventReader, XmlEvent};
const TITLE: &str = "Dirt Town - 2x";
fn normalized(s: &str) -> String {
    s.trim().replace('/', "\\").to_lowercase()
}
fn profiles(source: &str) -> Result<Vec<(String, String)>, String> {
    let bad = || "Unexpected Lossless Scaling settings format. No settings changed.".to_string();
    if source.len() > 4 * 1024 * 1024
        || source.contains("<!DOCTYPE")
        || source.contains("<!ENTITY")
        || source.matches("</GameProfiles>").count() != 1
    {
        return Err(bad());
    }
    let mut stack: Vec<String> = Vec::new();
    let mut results = Vec::new();
    for event in EventReader::from_str(source.trim_start_matches('\u{feff}')) {
        match event.map_err(|_| bad())? {
            XmlEvent::StartElement { name, .. } => {
                stack.push(name.local_name);
                if stack.len() == 1 && stack[0] != "Settings" {
                    return Err(bad());
                }
                if stack.len() == 3 && stack[1] == "GameProfiles" {
                    if stack[2] != "Profile" {
                        return Err(bad());
                    }
                    results.push((String::new(), String::new()));
                }
            }
            XmlEvent::Characters(s) | XmlEvent::CData(s)
                if stack.len() == 4 && stack[1] == "GameProfiles" && stack[2] == "Profile" =>
            {
                let p = results.last_mut().ok_or_else(bad)?;
                match stack[3].as_str() {
                    "Title" => p.0.push_str(&s),
                    "Path" => p.1.push_str(&s),
                    _ => (),
                }
            }
            XmlEvent::EndElement { .. } => {
                stack.pop();
            }
            _ => {}
        }
    }
    if results.is_empty() {
        return Err(bad());
    }
    Ok(results)
}
fn add(source: &str, exe: &str, automatic: bool, plan: FramePlan) -> Result<String, String> {
    let old = profiles(source)?;
    if old.iter().any(|(t, p)| {
        t.trim().eq_ignore_ascii_case(TITLE)
            || t.trim().eq_ignore_ascii_case("Dirt Town - 3x")
            || t.trim().eq_ignore_ascii_case("Dirt Town - RTX 3080")
            || normalized(p) == normalized(exe)
            || normalized(p) == "dirttown.exe"
    }) {
        return Err("A Dirt Town profile already exists. Review it in Lossless Scaling.".into());
    }
    let path = xml::escape::escape_str_pcdata(exe);
    let FramePlan {
        multiplier,
        flow,
        hz,
    } = plan;
    if !matches!(multiplier, 2 | 3)
        || !matches!(flow, 50 | 75 | 100)
        || hz < 30
        || (multiplier == 3 && (hz < 144 || flow != 100))
    {
        return Err("Unsupported frame generation settings.".into());
    }
    let entry = format!(
        include_str!("profile.xml"),
        path,
        automatic = automatic,
        multiplier = multiplier,
        flow = flow,
        target = hz.min(240)
    );
    let next = source.replacen("</GameProfiles>", &format!("{entry}  </GameProfiles>"), 1);
    let mut expected = old;
    expected.push((format!("Dirt Town - {multiplier}x"), exe.to_string()));
    if profiles(&next)? != expected {
        return Err("Profile verification failed.".into());
    }
    Ok(next)
}
#[cfg(windows)]
fn busy() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return true;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(handle, &mut entry);
        let mut running = more == 0;
        while more != 0 {
            let n = entry
                .szExeFile
                .iter()
                .position(|&x| x == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..n])
                .eq_ignore_ascii_case("LosslessScaling.exe")
            {
                running = true;
                break;
            }
            more = Process32NextW(handle, &mut entry);
        }
        CloseHandle(handle);
        running
    }
}
#[cfg(not(windows))]
fn busy() -> bool {
    true
}
fn save(
    file: &Path,
    exe: &str,
    automatic: bool,
    plan: FramePlan,
    running: impl Fn() -> bool,
) -> Result<String, String> {
    let close = "Exit Lossless Scaling before adding the profile.";
    if running() {
        return Err(close.into());
    }
    let original = fs::read_to_string(file)
        .map_err(|_| "Open Lossless Scaling once and close it to create its settings.")?;
    let next = add(&original, exe, automatic, plan)?;
    let backup = file.with_file_name("Settings.before-Dirt-Town.xml");
    let mut copy = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&backup)
        .map_err(|_| "Cannot create the backup. Check for Settings.before-Dirt-Town.xml.")?;
    copy.write_all(original.as_bytes())
        .and_then(|_| copy.sync_all())
        .map_err(|e| e.to_string())?;
    if running() || fs::read_to_string(file).ok().as_deref() != Some(&original) {
        return Err("Settings changed during setup. Original backup retained.".into());
    }
    super::atomic(file, next.as_bytes())?;
    if fs::read_to_string(file).ok().as_deref() != Some(&next) {
        return Err("Settings verification failed. Backup retained.".into());
    }
    Ok(if automatic {
        format!(
            "Auto {}× saved. Open Lossless Scaling first, then focus Dirt Town for four seconds.",
            plan.multiplier
        )
    } else {
        format!(
            "Manual {}× saved. Open Lossless Scaling, focus Dirt Town and use the scaling hotkey.",
            plan.multiplier
        )
    })
}
pub fn install(game: Option<&Path>, automatic: bool, plan: FramePlan) -> Result<String, String> {
    let game = super::graphics::game_path(game)
        .ok_or("Select a Dirt Town installation in the launcher.")?;
    let exe = game.join("dirttown.exe");
    if !exe.is_file() || !exe.is_absolute() || game.join("THIS_IS_A_NET_TEST_COPY.txt").exists() {
        return Err("Choose the normal Dirt Town folder.".into());
    }
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("No local application data.")?);
    save(
        &root.join("Lossless Scaling/Settings.xml"),
        exe.to_str().ok_or("Unsupported game path.")?,
        automatic,
        plan,
        busy,
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    const BASE: FramePlan = FramePlan {
        multiplier: 2,
        flow: 100,
        hz: 120,
    };
    #[test]
    fn pc_specific_profiles() {
        for (multiplier, flow, hz) in [(2, 100, 120), (2, 75, 144), (2, 50, 60), (3, 100, 165)] {
            let game = r"C:\Steam\Dirt Town\dirttown.exe";
            let p = FramePlan {
                multiplier,
                flow,
                hz,
            };
            let xml = add(DOC, game, false, p).unwrap();
            for token in [
                format!("<LSFG3Multiplier>{multiplier}</LSFG3Multiplier>"),
                format!("<LSFGFlowScale>{flow}</LSFGFlowScale>"),
                format!("<LSFG3Target>{hz}</LSFG3Target>"),
                format!("<Title>Dirt Town - {multiplier}x</Title>"),
            ] {
                assert!(xml.contains(&token));
            }
            assert!(xml.contains("<AutoScale>false</AutoScale>"));
            assert!(add(&xml, game, true, BASE).is_err());
            assert!(add(&xml, "other.exe", true, BASE).is_err());
        }
        assert!(add(
            DOC,
            "game",
            false,
            FramePlan {
                multiplier: 3,
                ..BASE
            }
        )
        .is_err());
    }
    const DOC:&str="<Settings><GameProfiles><Profile><Title>Default</Title></Profile></GameProfiles></Settings>";
    #[test]
    fn isolated_profile() {
        let x = r"D:\Steam & Games\Dirt Town\dirttown.exe";
        let s = add(DOC, x, false, BASE).unwrap();
        assert!(s.contains("<FrameGeneration>LSFG3</FrameGeneration>"));
        assert!(s.contains("<LSFG3Multiplier>2</LSFG3Multiplier>"));
        assert!(s.contains("<AutoScale>false</AutoScale>"));
        assert!(s.contains("<ScalingType>Off</ScalingType>"));
        assert!(add(&s, x, true, BASE).is_err());
        assert!(add("<unfinished>", x, true, BASE).is_err());
        assert!(add(
            &DOC.replace("Default", "other</Title><Path>DIRTTOWN.EXE</Path><Title>x"),
            x,
            true,
            BASE
        )
        .is_err());
    }
    #[test]
    fn native_auto_is_per_game() {
        let old = DOC.replace("</Title>", "</Title><AutoScale>false</AutoScale>");
        let host = r"D:\Games\Dirt Town\dirttown.exe";
        let xml = add(&old, host, true, BASE).unwrap();
        assert!(xml.starts_with(old.split("</GameProfiles>").next().unwrap()));
        assert!(xml.contains("<AutoScaleDelay>4</AutoScaleDelay>"));
        assert_eq!(xml.matches("<AutoScale>true</AutoScale>").count(), 1);
        for token in [
            "<CaptureApi>WGC</CaptureApi>",
            "<LSFG3Mode1>FIXED</LSFG3Mode1>",
            "<LSFGFlowScale>100</LSFGFlowScale>",
            "<ScalingType>Off</ScalingType>",
            "<ResizeBeforeScaling>false</ResizeBeforeScaling>",
            "<ClipCursor>false</ClipCursor>",
        ] {
            assert!(xml.contains(token));
        }
        assert!(add(&xml, host, false, BASE).is_err());
    }
    #[test]
    fn no_live_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("Settings.xml");
        fs::write(&file, DOC).unwrap();
        assert!(save(&file, "test.exe", false, BASE, || true).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), DOC);
        save(&file, "test.exe", false, BASE, || false).unwrap();
        assert_eq!(
            fs::read_to_string(d.path().join("Settings.before-Dirt-Town.xml")).unwrap(),
            DOC
        );
        assert!(save(&file, "test.exe", false, BASE, || false).is_err());
        assert_eq!(
            profiles(&fs::read_to_string(&file).unwrap()).unwrap().len(),
            2
        );
    }
}
