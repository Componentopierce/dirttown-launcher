//! A Dirt Town that runs with no window, or stops answering, in the background (crash 1882, 2026-12-12).
//!
//! A friend's game crashed at 19:37 while it unwound a C++ exception over a corrupt heap; at 20:44 the launcher said
//! "Dirt Town is already running." while no game was to be seen: a dirttown.exe of the Steam install was still alive
//! with no window. The launcher saw it right (core::game_pids), but gave the player no way out short of Task Manager.
//! Now the Start page says the game is stuck in the background and offers to end it, after a click, and only a
//! dirttown.exe started from the selected game's own folder (its image path checked on the very handle it ends).
//!
//! Stuck means one of:
//!   - no visible top-level window, NO_WINDOW_AFTER after the process started (the game opens its window in its first
//!     seconds: line 26 of a run log, before the audio loads);
//!   - a window Windows calls not responding (IsHungAppWindow: about 5 s without reading its messages), seen that way
//!     in every look for HUNG_FOR (a big site's load can hold the game's thread for half a minute).

use crate::core::Res;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

pub const NO_WINDOW_AFTER: Duration = Duration::from_secs(45);
pub const HUNG_FOR: Duration = Duration::from_secs(90);
/// How often the Start page looks (a ToolHelp snapshot and a window walk: well under a millisecond).
pub const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NoWindow,
    NotResponding,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stuck {
    pub pid: u32,
    pub why: Why,
    /// how long the process has run
    pub age: Duration,
}

impl Stuck {
    pub fn headline(&self) -> &'static str {
        "DIRT TOWN IS STUCK IN THE BACKGROUND"
    }
    pub fn words(&self) -> String {
        let mins = self.age.as_secs() / 60;
        let ran = if mins >= 2 { format!("{mins} minutes") } else { format!("{} seconds", self.age.as_secs()) };
        match self.why {
            Why::NoWindow => format!("A copy of Dirt Town (process {}) has run for {ran} with no window, so PLAY can't start a new one. It is usually left over from a crash.", self.pid),
            Why::NotResponding => format!("A copy of Dirt Town (process {}) has not responded for {} seconds or more, so PLAY can't start a new one.", self.pid, HUNG_FOR.as_secs()),
        }
    }
}

/// One look at a running copy.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub pid: u32,
    pub age: Duration,
    pub visible_window: bool,
    pub hung: bool,
}

/// The rule, apart for the tests. `hung_for`: how long this copy has been seen not responding, look after look.
pub fn judge(look: &Look, hung_for: Duration) -> Option<Why> {
    if !look.visible_window {
        return (look.age >= NO_WINDOW_AFTER).then_some(Why::NoWindow);
    }
    (look.hung && hung_for >= HUNG_FOR).then_some(Why::NotResponding)
}

/// Keeps, per process, since when it has been seen not responding; `stuck` is the latest answer.
#[derive(Default)]
pub struct Watch {
    hung_since: HashMap<u32, Instant>,
    last: Option<Instant>,
    pub stuck: Option<Stuck>,
}

impl Watch {
    /// Looks again when LOOK_EVERY has passed (or `now_please`); returns the latest answer.
    pub fn poll(&mut self, game: &Path, now_please: bool) -> Option<&Stuck> {
        let now = Instant::now();
        if !now_please && self.last.is_some_and(|t| now.duration_since(t) < LOOK_EVERY) {
            return self.stuck.as_ref();
        }
        self.last = Some(now);
        let looks = look(game);
        self.stuck = self.judge_all(&looks, now);
        self.stuck.as_ref()
    }
    fn judge_all(&mut self, looks: &[Look], now: Instant) -> Option<Stuck> {
        self.hung_since.retain(|pid, _| looks.iter().any(|l| l.pid == *pid && l.hung));
        let mut out = None;
        for l in looks {
            let hung_for = if l.hung { now.duration_since(*self.hung_since.entry(l.pid).or_insert(now)) } else { Duration::ZERO };
            if let (None, Some(why)) = (&out, judge(l, hung_for)) {
                out = Some(Stuck { pid: l.pid, why, age: l.age });
            }
        }
        out
    }
    /// Forget the answer (after the copy was ended), so the page does not show it again before the next look.
    pub fn clear(&mut self) {
        self.stuck = None;
        self.last = None;
        self.hung_since.clear();
    }
}

/// Every dirttown.exe of this game's own folder: its age, whether it has a visible top-level window, and whether
/// Windows calls one of its windows not responding.
#[cfg(windows)]
pub fn look(game: &Path) -> Vec<Look> {
    let pids = crate::core::game_pids(game);
    if pids.is_empty() {
        return Vec::new();
    }
    let windows = windows_of(&pids);
    pids.iter()
        .filter_map(|&pid| {
            let age = process_age(pid)?;
            let (visible_window, hung) = windows.get(&pid).copied().unwrap_or((false, false));
            Some(Look { pid, age, visible_window, hung })
        })
        .collect()
}
#[cfg(not(windows))]
pub fn look(_game: &Path) -> Vec<Look> {
    Vec::new()
}

/// pid -> (has a visible top-level window, one of its visible windows is not responding)
#[cfg(windows)]
fn windows_of(pids: &[u32]) -> HashMap<u32, (bool, bool)> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible};

    struct Walk<'a> {
        pids: &'a [u32],
        out: HashMap<u32, (bool, bool)>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let walk = &mut *(lparam as *mut Walk);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if walk.pids.contains(&pid) && IsWindowVisible(hwnd) != 0 {
            let e = walk.out.entry(pid).or_insert((false, false));
            e.0 = true;
            e.1 |= IsHungAppWindow(hwnd) != 0;
        }
        1
    }
    let mut walk = Walk { pids, out: HashMap::new() };
    unsafe {
        EnumWindows(Some(each), &mut walk as *mut Walk as LPARAM);
    }
    walk.out
}

/// How long process `pid` has run (None: it is gone, or cannot be asked).
#[cfg(windows)]
fn process_age(pid: u32) -> Option<Duration> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let h = unsafe { OwnedHandle::from_raw_handle(h) };
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (z, z, z, z);
    if unsafe { GetProcessTimes(h.as_raw_handle(), &mut created, &mut exited, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let created_100ns = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    Some(age_from(created_100ns, std::time::SystemTime::now()))
}

/// FILETIME (100 ns since 1601) to an age against `now` (0 for a time in the future: a clock set back).
fn age_from(created_100ns: u64, now: std::time::SystemTime) -> Duration {
    const EPOCH_DIFF_S: u64 = 11_644_473_600; // 1601-01-01 to 1970-01-01
    let created = Duration::from_nanos(created_100ns.saturating_mul(100)).saturating_sub(Duration::from_secs(EPOCH_DIFF_S));
    let now = now.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    now.saturating_sub(created)
}

/// Ends process `pid`, only when it is a dirttown.exe of this game's own folder: the image path is read on the same
/// handle that is then terminated, so another program that took the number in between is never touched. With
/// `still_stuck`, the copy must still be stuck by the rule above (no window, or not responding) at the click.
#[cfg(windows)]
pub fn end(game: &Path, pid: u32, still_stuck: bool) -> Res<String> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    if still_stuck {
        let now = look(game);
        let Some(l) = now.iter().find(|l| l.pid == pid) else {
            return Ok("That copy of Dirt Town has already closed.".into());
        };
        // a window came up since the page looked: it is no longer stuck by "no window"; a hung one is left to the user's click
        if l.visible_window && !l.hung {
            return Err("That copy of Dirt Town has a window now, so it was not ended. Close it from its own window, or wait a moment.".into());
        }
    }
    let exe = std::path::absolute(game.join(crate::core::EXE)).map_err(|x| format!("the game's path: {x}"))?;
    let expected: Vec<u16> = exe.as_os_str().encode_wide().collect();
    let canonical: Option<Vec<u16>> = exe.canonicalize().ok().map(|p| p.as_os_str().encode_wide().collect());
    let h = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid) };
    if h.is_null() {
        return Err(format!("Windows did not let the launcher end process {pid}: {}. End dirttown.exe in Task Manager (Details tab).", std::io::Error::last_os_error()));
    }
    let h = unsafe { OwnedHandle::from_raw_handle(h) };
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(h.as_raw_handle(), 0, buf.as_mut_ptr(), &mut len) } == 0 {
        return Err(format!("process {pid}'s program could not be read, so it was not ended"));
    }
    let image = &buf[..len as usize];
    if !crate::core::same_image(image, &expected, canonical.as_deref()) {
        return Err(format!("process {pid} is not {}, so it was not ended", exe.display()));
    }
    if unsafe { TerminateProcess(h.as_raw_handle(), 1) } == 0 {
        return Err(format!("Windows refused to end process {pid}: {}. End dirttown.exe in Task Manager (Details tab).", std::io::Error::last_os_error()));
    }
    unsafe { WaitForSingleObject(h.as_raw_handle(), 5_000) };
    Ok(format!("Ended the stuck Dirt Town (process {pid}). Press PLAY to start it again."))
}
#[cfg(not(windows))]
pub fn end(_game: &Path, _pid: u32, _still_stuck: bool) -> Res<String> {
    Err("ending a stuck game is for Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(age: u64, visible_window: bool, hung: bool) -> Look {
        Look { pid: 7, age: Duration::from_secs(age), visible_window, hung }
    }

    #[test]
    fn a_new_copy_without_a_window_is_not_stuck_yet() {
        assert_eq!(judge(&l(5, false, false), Duration::ZERO), None);
        assert_eq!(judge(&l(44, false, false), Duration::ZERO), None);
        assert_eq!(judge(&l(45, false, false), Duration::ZERO), Some(Why::NoWindow));
        assert_eq!(judge(&l(3600, false, false), Duration::ZERO), Some(Why::NoWindow));
    }

    #[test]
    fn a_window_is_stuck_only_when_not_responding_long_enough() {
        assert_eq!(judge(&l(600, true, false), Duration::from_secs(600)), None);
        assert_eq!(judge(&l(600, true, true), Duration::from_secs(30)), None); // a big site's load
        assert_eq!(judge(&l(600, true, true), HUNG_FOR), Some(Why::NotResponding));
    }

    #[test]
    fn the_watch_counts_not_responding_look_after_look() {
        let mut w = Watch::default();
        let t0 = Instant::now();
        let hung = Look { pid: 9, age: Duration::from_secs(900), visible_window: true, hung: true };
        assert_eq!(w.judge_all(&[hung], t0), None);
        assert_eq!(w.judge_all(&[hung], t0 + Duration::from_secs(60)), None);
        let s = w.judge_all(&[hung], t0 + HUNG_FOR).unwrap();
        assert_eq!((s.pid, s.why), (9, Why::NotResponding));
        // it answered once: the count starts again
        let fine = Look { hung: false, ..hung };
        assert_eq!(w.judge_all(&[fine], t0 + HUNG_FOR + Duration::from_secs(2)), None);
        assert_eq!(w.judge_all(&[hung], t0 + HUNG_FOR + Duration::from_secs(4)), None);
    }

    #[test]
    fn ages_from_filetimes() {
        let now = std::time::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let created = (1_800_000_000u64 - 90 + 11_644_473_600) * 10_000_000;
        assert_eq!(age_from(created, now), Duration::from_secs(90));
        assert_eq!(age_from(created + 10_000_000 * 1000, now), Duration::ZERO); // a clock set back
    }

    /// A windowless copy of cmd.exe named dirttown.exe in two folders: the look sees the selected one without a window,
    /// end() refuses the other folder's process and ends the selected one.
    #[cfg(windows)]
    #[test]
    fn ends_only_the_selected_games_windowless_copy() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let root = std::env::temp_dir().join(format!("dtl_stuck_test_{}", std::process::id()));
        let (selected, other) = (root.join("Selected"), root.join("Other"));
        std::fs::create_dir_all(&selected).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let cmd = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
        for d in [&selected, &other] {
            std::fs::copy(&cmd, d.join(crate::core::EXE)).unwrap();
        }
        let start = |d: &Path| Command::new(d.join(crate::core::EXE)).args(["/d", "/q", "/k"]).creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let (mut a, mut b) = (start(&selected), start(&other));
        std::thread::sleep(Duration::from_millis(300));
        let looks = look(&selected);
        assert_eq!(looks.len(), 1);
        assert_eq!(looks[0].pid, a.id());
        assert!(!looks[0].visible_window);
        assert!(end(&selected, b.id(), false).is_err(), "another folder's dirttown.exe must not be ended");
        assert!(b.try_wait().unwrap().is_none());
        let said = end(&selected, a.id(), true).unwrap();
        assert!(said.contains("Ended"), "{said}");
        assert!(a.wait().is_ok());
        assert!(look(&selected).is_empty());
        let _ = b.kill();
        let _ = b.wait();
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_words_say_what_and_why() {
        let s = Stuck { pid: 5956, why: Why::NoWindow, age: Duration::from_secs(3540) };
        assert!(s.words().contains("59 minutes") && s.words().contains("5956") && s.words().contains("no window"));
        assert!(!s.words().contains('\u{2014}'));
    }
}
