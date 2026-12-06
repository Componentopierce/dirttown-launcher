//! Loose shaders from mods (2026-12-04).
//!
//! The game reads <exe dir>\shaders\<name>.dxil straight from disk, not through the pack file layer (checked on the
//! full game with the trace switch: none of 248 reads was a shader). So a mod's shaders/<name> is served by pointing
//! the exe's own import slots of the file-open functions at the hooks here; each opens the mod's file in place of the
//! stock one when the path lies in <game>\shaders\. Only import slots in memory change, the exe's code does not.
//! Hooked, when the exe imports them by name: api-ms-win-crt-stdio _wfopen and fopen, _wopen, kernel32 CreateFileW and
//! CreateFileA. Off when no loaded mod carries a shaders/ file. The demo's four edited shaders were written into its
//! shaders\ folder instead; on the full game nothing of Steam's is written.

use std::ffi::c_void;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

#[link(name = "kernel32")]
extern "system" {
    fn VirtualProtect(addr: *mut c_void, len: usize, prot: u32, old: *mut u32) -> i32;
}

static DIR: OnceLock<String> = OnceLock::new(); // "<game>\shaders\" in lower case
static mut T_WFOPEN: usize = 0;
static mut T_FOPEN: usize = 0;
static mut T_WOPEN: usize = 0;
static mut T_CREATEW: usize = 0;
static mut T_CREATEA: usize = 0;

/// The mod's file for a path the game opens, if the path is <game>\shaders\<name> and a loaded mod carries it.
fn swap(path: &str, how: &str) -> Option<std::path::PathBuf> {
    let (st, dir) = (crate::STATE.get()?, DIR.get()?);
    let p = path.replace('/', "\\");
    if p.len() <= dir.len() || !p[..dir.len()].eq_ignore_ascii_case(dir) {
        return None;
    }
    let rel = format!("shaders/{}", p[dir.len()..].replace('\\', "/"));
    let file = st.files.get(&rel)?;
    if !file.is_file() {
        crate::log(&format!("override: {rel} is gone from {}; the stock shader is used", file.display()));
        return None;
    }
    crate::SERVED.fetch_add(1, Ordering::Relaxed);
    crate::log_once(&format!("shader:{rel}"), &format!("override: {rel} <- {} (loose shader, {how})", file.strip_prefix(&st.game).unwrap_or(file).display()));
    Some(file.clone())
}

unsafe fn wstr(p: *const u16) -> String {
    let mut n = 0usize;
    while n < 2048 && *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "C" fn h_wfopen(name: *const u16, mode: *const u16) -> usize {
    let orig: unsafe extern "C" fn(*const u16, *const u16) -> usize = std::mem::transmute(T_WFOPEN);
    if !name.is_null() {
        if let Some(f) = swap(&wstr(name), "_wfopen") {
            let w = wide(&f.to_string_lossy());
            let r = orig(w.as_ptr(), mode);
            if r != 0 {
                return r;
            }
        }
    }
    orig(name, mode)
}
unsafe extern "C" fn h_fopen(name: *const i8, mode: *const i8) -> usize {
    let orig: unsafe extern "C" fn(*const i8, *const i8) -> usize = std::mem::transmute(T_FOPEN);
    if !name.is_null() {
        if let Some(f) = swap(&std::ffi::CStr::from_ptr(name).to_string_lossy(), "fopen") {
            if let Ok(c) = std::ffi::CString::new(f.to_string_lossy().as_bytes()) {
                let r = orig(c.as_ptr(), mode);
                if r != 0 {
                    return r;
                }
            }
        }
    }
    orig(name, mode)
}
unsafe extern "C" fn h_wopen(name: *const u16, oflag: i32, pmode: i32) -> i32 {
    let orig: unsafe extern "C" fn(*const u16, i32, i32) -> i32 = std::mem::transmute(T_WOPEN);
    if !name.is_null() {
        if let Some(f) = swap(&wstr(name), "_wopen") {
            let w = wide(&f.to_string_lossy());
            let r = orig(w.as_ptr(), oflag, pmode);
            if r != -1 {
                return r;
            }
        }
    }
    orig(name, oflag, pmode)
}
unsafe extern "system" fn h_create_w(name: *const u16, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, tmpl: isize) -> isize {
    let orig: unsafe extern "system" fn(*const u16, u32, u32, *mut c_void, u32, u32, isize) -> isize = std::mem::transmute(T_CREATEW);
    if !name.is_null() {
        if let Some(f) = swap(&wstr(name), "CreateFileW") {
            let w = wide(&f.to_string_lossy());
            let r = orig(w.as_ptr(), access, share, sa, disp, flags, tmpl);
            if r != -1 {
                return r;
            }
        }
    }
    orig(name, access, share, sa, disp, flags, tmpl)
}
unsafe extern "system" fn h_create_a(name: *const i8, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, tmpl: isize) -> isize {
    let orig: unsafe extern "system" fn(*const i8, u32, u32, *mut c_void, u32, u32, isize) -> isize = std::mem::transmute(T_CREATEA);
    if !name.is_null() {
        if let Some(f) = swap(&std::ffi::CStr::from_ptr(name).to_string_lossy(), "CreateFileA") {
            if let Ok(c) = std::ffi::CString::new(f.to_string_lossy().as_bytes()) {
                let r = orig(c.as_ptr(), access, share, sa, disp, flags, tmpl);
                if r != -1 {
                    return r;
                }
            }
        }
    }
    orig(name, access, share, sa, disp, flags, tmpl)
}

/// The exe's import slot for `name` (any DLL whose name starts with one of `dlls`, lower case): its address.
unsafe fn import_slot(base: usize, dlls: &[&str], name: &str) -> Option<*mut usize> {
    let pe = base + *((base + 0x3c) as *const u32) as usize;
    let imp = *((pe + 0x18 + 0x78) as *const u32) as usize; // DataDirectory[1], the import directory
    if imp == 0 {
        return None;
    }
    let mut d = base + imp;
    while *((d + 12) as *const u32) != 0 {
        let dll = std::ffi::CStr::from_ptr((base + *((d + 12) as *const u32) as usize) as *const i8).to_string_lossy().to_ascii_lowercase();
        if dlls.iter().any(|x| dll.starts_with(x)) {
            let (names, slots) = (*(d as *const u32) as usize, *((d + 16) as *const u32) as usize);
            let mut i = 0usize;
            loop {
                let ent = *((base + names + i * 8) as *const u64);
                if ent == 0 {
                    break;
                }
                if ent >> 63 == 0 && std::ffi::CStr::from_ptr((base + ent as usize + 2) as *const i8).to_bytes() == name.as_bytes() {
                    return Some((base + slots + i * 8) as *mut usize);
                }
                i += 1;
            }
        }
        d += 20;
    }
    None
}

pub(crate) unsafe fn point(base: usize, dlls: &[&str], name: &str, hook: usize, saved: *mut usize) -> bool {
    let Some(slot) = import_slot(base, dlls, name) else { return false };
    let mut old = 0u32;
    if VirtualProtect(slot as *mut c_void, 8, 0x04, &mut old) == 0 {
        return false;
    }
    *saved = *slot;
    *slot = hook;
    VirtualProtect(slot as *mut c_void, 8, old, &mut old);
    true
}

/// Called once at start-up, after the mods' file table is made. Returns the line for the log.
pub unsafe fn init(base: usize) -> String {
    let Some(st) = crate::STATE.get() else { return "shaders: no file table".into() };
    let n = st.files.keys().filter(|k| k.starts_with("shaders/")).count();
    if n == 0 {
        return "shaders: no loaded mod carries a shaders/ file; the game's own shaders are used".into();
    }
    let _ = DIR.set(format!("{}\\shaders\\", st.game.display()));
    let crt = ["api-ms-win-crt-stdio", "ucrtbase", "msvcrt"];
    let mut on = Vec::new();
    if point(base, &crt, "_wfopen", h_wfopen as *const () as usize, &raw mut T_WFOPEN) {
        on.push("_wfopen");
    }
    if point(base, &crt, "fopen", h_fopen as *const () as usize, &raw mut T_FOPEN) {
        on.push("fopen");
    }
    if point(base, &crt, "_wopen", h_wopen as *const () as usize, &raw mut T_WOPEN) {
        on.push("_wopen");
    }
    if point(base, &["kernel32"], "CreateFileW", h_create_w as *const () as usize, &raw mut T_CREATEW) {
        on.push("CreateFileW");
    }
    if point(base, &["kernel32"], "CreateFileA", h_create_a as *const () as usize, &raw mut T_CREATEA) {
        on.push("CreateFileA");
    }
    if on.is_empty() {
        return format!("shaders: {n} loose shader file(s) in mods, but none of the exe's file-open imports was found; not served");
    }
    format!("shaders: on; {n} loose shader file(s) from mods are served in place of <game>\\shaders\\ (the exe's imports of {} go through the loader)", on.join(", "))
}
