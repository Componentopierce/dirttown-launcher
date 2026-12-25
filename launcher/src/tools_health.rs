//! Diagnose one missing build-specific plug-in without hiding unrelated DLL failures.
use crate::core::{sha_file, LastStart, StartIssue};
use std::{fs, path::Path};
const DLL: &str = "dt_breaker_27345207.dll";
const OLD: [&str; 4] = [
    "dt_breaker.dll",
    "dt_breaker_27184849.dll",
    "dt_breaker_27212622.dll",
    "dt_breaker_27290801.dll",
];
const RELEASE_37: &str = "a2645025a9b726c65ca32cce4a87bed7229b539d47fb4dfb878e1830e20fa133";

fn old_issue(i: &StartIssue,build:&str) -> bool {
    if i.mod_id != "dt_tools" {
        return false;
    }
    let Some(p) = i.text.strip_prefix("the plug-in ").and_then(|s| {
        s.strip_suffix(&format!(" was not made for build {build} (no dt_build_{build} in the file); not loaded")[..])
    }) else {
        return false;
    };
    (build=="27535554" && (p.ends_with(DLL) || p.ends_with("dt_breaker_27366926.dll"))) || (build=="27366926" && p.ends_with(DLL)) || OLD.contains(&p.rsplit(['\\', '/']).next().unwrap_or(""))
}
#[cfg(test)]
fn check(game:&Path)->Result<(),String>{check_build(game,DLL,"27345207")}
fn check_build(game:&Path,dll:&str,build:&str)->Result<(),String>{
    let marker=format!("dt_build_{build}");
    let dir = game.join("mods/dt_tools");
    let card = fs::read_to_string(dir.join("mod.toml"))
        .ok()
        .and_then(|s| s.parse::<toml::Table>().ok())
        .ok_or("The dt_tools mod card is missing or unreadable.")?;
    if !card
        .get("plugins")
        .and_then(|x| x.as_array())
        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(dll)))
    {
        return Err(format!("The installed Tools pack does not list {dll}."));
    }
    let p = dir.join(dll);
    if !p.is_file() {
        return Err(format!("The installed Tools pack is missing {dll}."));
    }
    let digest = sha_file(&p).map_err(|_| format!("Windows could not read {dll}."))?;
    if build!="27345207" || digest != RELEASE_37 {
        let list = fs::read_to_string(game.join("mods/.installed/dt_tools.toml"))
            .ok()
            .and_then(|s| s.parse::<toml::Table>().ok());
        let expected = list.as_ref().and_then(|l| {
            l.get("file")?
                .as_array()?
                .iter()
                .find(|f| f.get("path").and_then(|x| x.as_str()) == Some(dll))?
                .get("sha256")?
                .as_str()
        });
        if expected != Some(&digest)
            || !fs::read(&p).is_ok_and(|v| {
                v.windows(marker.as_bytes().len())
                    .any(|w| w == marker.as_bytes())
            })
        {
            return Err(format!("Could not verify {dll} against the tools pack."));
        }
    }
    Ok(())
}
pub fn explain(game: &Path, last: &mut LastStart) {
    let (build,dll)=match last.build_note.as_str(){
        "stock build 27535554"=>("27535554","dt_breaker_27535554.dll"),
        "stock build 27366926"=>("27366926","dt_breaker_27366926.dll"),
        "stock build 27345207"=>("27345207",DLL),
        _=>return,
    };
    if !last.build_ok
        || !last.issue.iter().any(|i|old_issue(i,build))
    {
        return;
    }
    let running = last
        .features
        .iter()
        .any(|f| f == &format!("plugin:{dll}"));
    last.issue.retain(|i| !old_issue(i,build));
    if running {
        return;
    }
    let text=match check_build(game,dll,build){
        Err(reason)=>crate::said::with_details("The mod tools did not run at the last start. Close Dirt Town and press Fix my mods.", &reason),
        Ok(())=>crate::said::with_details("The mod tools did not run at the last start. They are in order now: start Dirt Town once, then look here again. If it still fails, use Copy report.", &format!("{dll} is installed and checked.")),
    };
    last.issue.push(StartIssue {
        mod_id: "dt_tools".into(),
        text,
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn friend_build_explains_four_rejections_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = LastStart {
            build_ok: true,
            build_note: "stock build 27345207".into(),
            ..Default::default()
        };
        for dll in OLD {
            l.issue.push(StartIssue{mod_id:"dt_tools".into(),text:format!(r"the plug-in D:\Dirt Town\mods\dt_tools\{dll} was not made for build 27345207 (no dt_build_27345207 in the file); not loaded")});
        }
        l.issue.push(StartIssue {
            mod_id: "dt_tools".into(),
            text: "another failure".into(),
        });
        let mut old = l.clone();
        explain(dir.path(), &mut old);
        assert_eq!(old.issue.len(), 2);
        assert_eq!(old.issue[0].text, "another failure");
        assert!(old.issue[1].text.contains("Fix my mods"));
        let tools = dir.path().join("mods/dt_tools");
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join("mod.toml"), format!("plugins = ['{DLL}']")).unwrap();
        assert!(check(dir.path()).unwrap_err().contains("missing"));
        fs::create_dir_all(dir.path().join("mods/.installed")).unwrap();
        let file = tools.join(DLL);
        fs::write(&file, "dt_build_27345207").unwrap();
        fs::write(
            dir.path().join("mods/.installed/dt_tools.toml"),
            format!(
                "[[file]]\npath='{DLL}'\nsha256='{}'",
                sha_file(&file).unwrap()
            ),
        )
        .unwrap();
        explain(dir.path(), &mut l);
        assert!(l.issue[1].text.contains("start Dirt Town once"));
        fs::write(file, "damaged").unwrap();
        assert!(check(dir.path()).is_err());
    }
}
