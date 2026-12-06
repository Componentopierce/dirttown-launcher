//! Test copies keep their game log to themselves (2026-12-05).
//!
//! The exe writes its console log to %APPDATA%\Dirt Town\dirttown.log whatever folder it runs from: at start it renames
//! the last one to dirttown.prev.log (std::filesystem::rename, kernel32 MoveFileExW) and reopens stderr on the path
//! (CRT freopen, mode "w"). Full build 27140130: the rename in 0x140614610, the freopen at 0x1406146a0. A test copy
//! started while the user plays therefore truncates the log the user's own game is writing (seen 2026-12-05 19:59;
//! the user's per-run log in <data home>\log\ is a separate file and was not touched).
//! A copy is a game folder that holds steam_appid.txt (Steam's own install has none). In a copy only, the exe's import
//! slots of freopen and MoveFileExW are pointed here, and a path to dirttown.log or dirttown.prev.log in a folder named
//! "Dirt Town..." outside the game folder is turned into <game>\out\dirttown.log (or .prev.log). Nothing else changes.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static OUT: OnceLock<PathBuf> = OnceLock::new(); // <game>\out
static GAME: OnceLock<String> = OnceLock::new(); // <game>\ in lower case, back slashes
static mut T_FREOPEN: usize = 0;
static mut T_MOVEW: usize = 0;

/// The copy's own file for a path the exe uses for its shared log, if it is one.
fn swap(path: &str) -> Option<PathBuf> {
    let (out, game) = (OUT.get()?, GAME.get()?);
    let p = path.replace('/', "\\").to_ascii_lowercase();
    if p.starts_with(game.as_str()) {
        return None;
    }
    let (dir, name) = p.rsplit_once('\\')?;
    let folder = dir.rsplit('\\').next().unwrap_or("");
    if !folder.starts_with("dirt town") || !(name == "dirttown.log" || name == "dirttown.prev.log") {
        return None;
    }
    let _ = std::fs::create_dir_all(out);
    Some(out.join(name))
}

unsafe fn wstr(p: *const u16) -> String {
    let mut n = 0usize;
    while n < 4096 && *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}
fn wide(p: &Path) -> Vec<u16> {
    p.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "C" fn h_freopen(name: *const i8, mode: *const i8, stream: usize) -> usize {
    let orig: unsafe extern "C" fn(*const i8, *const i8, usize) -> usize = std::mem::transmute(T_FREOPEN);
    if !name.is_null() {
        let path = std::ffi::CStr::from_ptr(name).to_string_lossy().to_string();
        if let Some(f) = swap(&path) {
            if let Ok(c) = std::ffi::CString::new(f.to_string_lossy().as_bytes()) {
                crate::log(&format!("copy log: the game's log {path} is written to {} (a test copy)", f.display()));
                return orig(c.as_ptr(), mode, stream);
            }
        }
    }
    orig(name, mode, stream)
}

unsafe extern "system" fn h_move_w(from: *const u16, to: *const u16, flags: u32) -> i32 {
    let orig: unsafe extern "system" fn(*const u16, *const u16, u32) -> i32 = std::mem::transmute(T_MOVEW);
    if !from.is_null() && !to.is_null() {
        let (a, b) = (wstr(from), wstr(to));
        if let (Some(fa), Some(fb)) = (swap(&a), swap(&b)) {
            let (wa, wb) = (wide(&fa), wide(&fb));
            return orig(wa.as_ptr(), wb.as_ptr(), flags);
        }
    }
    orig(from, to, flags)
}

/// Called first thing at start-up. Returns the line for the loader's log, or None on Steam's own install.
pub unsafe fn init(base: usize, game: &Path) -> Option<String> {
    if !game.join("steam_appid.txt").is_file() {
        return None;
    }
    let _ = OUT.set(game.join("out"));
    let _ = GAME.set(format!("{}\\", game.display()).replace('/', "\\").to_ascii_lowercase());
    let crt = ["api-ms-win-crt-stdio", "ucrtbase", "msvcrt"];
    let a = crate::shaders::point(base, &crt, "freopen", h_freopen as *const () as usize, &raw mut T_FREOPEN);
    let b = crate::shaders::point(base, &["kernel32"], "MoveFileExW", h_move_w as *const () as usize, &raw mut T_MOVEW);
    Some(format!("copy log: this folder holds steam_appid.txt (a test copy): the game's shared dirttown.log goes to {}\\out instead (freopen {}, MoveFileExW {})",
                 game.display(), if a { "hooked" } else { "not imported" }, if b { "hooked" } else { "not imported" }))
}
