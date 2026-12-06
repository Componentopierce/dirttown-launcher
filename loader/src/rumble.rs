//! Compactor rumble: the port of tools/rumble_agent.js (Frida 17) and of what tools/rumble.py did before loading it.
//! Two jobs:
//!   1. the compactors: per-wheel pressures (hard drum, soft tyres), the mash control with its pounding drum;
//!   2. controller rumble, off by default, either from the game's own work levels or from the whole sound mix.
//! Offsets: dirttown.exe demo, PE TimeDateStamp 1794786249, Steam build 26690600. Found 2026-11-23.
//! Ported 2026-11-24. Builds; NOT yet run in the game.
//!
//! Who touches what:
//!   game threads   the hooks below. They use only the plain statics in this file (atomics, no locks, no allocation),
//!                  apart from the sound tap, which takes one short mutex on the audio thread.
//!   rumble thread  started from init(); every 10 ms it reads the pad and the keys, steers the machines' configs, the
//!                  [soil] run and the material table, and drives the pad motors. Every read and write it makes in the
//!                  game's memory goes through ReadProcessMemory / WriteProcessMemory on this process, which fail
//!                  where Frida's readFloat / writeFloat threw, so a stale pointer costs one skipped step, not a crash.
//! Settings: <game>\mods\rumble.toml, the same keys as tools/rumble.toml, re-read when the file is saved.

use std::cell::Cell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

const RVA_PUT: usize = 0xedd560; // SDL3 PutAudioStreamBuffer(SDL_AudioStream *stream, const void *buf, int len, cb, ud)
// Its prologue, which the agent searched for on another build (not used here: the loader only runs on the stock exe):
//   41 56 55 57 56 53 48 83 ec 50 48 8b bc 24 a0 00 00 00 48 89 cd 48 8b 09 49 89 d6 44 89 c3 4c 89 ce e8
const SPEC_OFF: usize = 0x30; // SDL_AudioStream.src_spec: u32 format, i32 channels, i32 freq
const FMT_F32: u32 = 0x8120;
const FMT_S16: u32 = 0x8010;
const FMT_S32: u32 = 0x8020;

// ---- the compactors ---------------------------------------------------------------------------------------------------
// Machines of a class share one config, held in a slot on the world object: world+0xea10 the tractor's "terror" variant
// (the road roller), world+0xea00 the plain tractor's, which the padfoot variant also uses (tools/patch_exe.py).
// Config layout (parsers 0x1407cfdc0 and 0x14089b720, read back live 2026-11-23):
//   +0x13c rolling_resistance   +0x140 tyre_pressure in Pa   +0x168 compact_depth   +0x348 front_hub_y
// The game reads these every tick. The wheel update 0x1407bb9b0 (this, world+0x2ae0, wheel index, ?) does
// state+0x128 = config+0x140 for the one wheel it is called for, so a native hook at its entry sets the config's
// pressure per call: wheels 0 and 1 are the drum, 2 and 3 the tyres. That gives a hard drum on soft tyres, which the
// file alone cannot (one tyre_pressure for all four), and it is why the rolled lane is not cut up by the tyres.
// front_hub_y moves the drum inside its frame; driving it down and back is the pounding, and swings the drum's load.
// world+0x15f0 is the [soil] run: pack_rate at +0x14, berm_heave at +0x30.
const NMACH: usize = 3;

// ---- the two builds (2026-12-04) ------------------------------------------------------------------------------------------
// Every address and offset this module uses, per build. The demo's are the values above and below (build 26690600,
// unchanged); the full game's (build 27140130) were found 2026-12-04, see D:\dt_port_work\l1\REPORT.md:
//   wheel update 0x7bb9b0 -> 0x28e9b0 (same callers: the three wheeled classes' slot +0x18; rcx = machine, vt+0x28 config,
//     r8d = wheel; it still reads config+tyre_pressure through the default of a virtual, demo slot +0x178, full +0x218)
//   its second argument is the physics system, world+0x2ae0 -> world+0x4890 (95 calls of the body transform getter)
//   pack 0xb400c0: not looked for on the full game (not matched); there the world is found from the wheels alone
//   [soil] world+0x15f0 -> 0x30d0 (the tuning UI's own rows); pack_rate +0x14 in both; berm_heave +0x30 -> +0x3c
//     (three keys were added before it: side_wall, cut_depth, dig_face)
//   machine config: rolling_resistance 0x13c -> 0x16c, tyre_pressure 0x140 -> 0x170, compact_depth 0x168 -> 0x198
//     (generic parser 0x1407cfdc0 -> 0x1402a94f0), front_hub_y 0x348 -> 0x3c8 (Tractor_ParseConfig 0x14089b720 ->
//     0x1403d31a0, the same base: both parse into the tractor's config)
//   material table world+0x15b0 -> 0x3090, row 0x128 -> 0x170, bearing 0x84 -> 0xc4, bearing_gain 0x94 -> 0xd4,
//     swell 0xbc -> 0xfc (material parser 0x140005e10 -> 0x1404b4e50). The full game's table holds only the materials a
//     site uses (default = false ones are left out), so there the rows are matched to materials.toml by name.
struct Lay {
    stamp: u32,
    rva_wheel: usize,
    wheel_code: &'static str, // the first bytes of the wheel update, checked before the hook goes in ("" = not checked)
    rva_pack: usize,          // 0: no pack hook
    world_from_arg1: usize,
    soil_off: usize,
    berm_off: usize,          // berm_heave in the [soil] run
    berm_idx: usize,          // its index in soil_keys
    soil_keys: &'static [&'static str],
    off_rr: usize,
    off_kpa: usize,
    off_depth: usize,
    off_hub: usize,
    mat_ptr: usize,
    mat_size: usize,
    m_bearing: usize,
    m_gain: usize,
    m_swell: usize,
    by_name: bool, // match the material rows to the pack's by name (full) or by position (demo)
    pad: bool,     // gamepad rumble and the sound tap allowed at all (the user: pad rumble OFF on the full game)
}
static DEMO: Lay = Lay {
    stamp: 1794786249, rva_wheel: 0x7bb9b0, wheel_code: "", rva_pack: 0xb400c0, world_from_arg1: 0x2ae0, soil_off: 0x15f0,
    berm_off: 0x30, berm_idx: 12, soil_keys: &SOIL_KEYS, off_rr: 0x13c, off_kpa: 0x140, off_depth: 0x168, off_hub: 0x348,
    mat_ptr: 0x15b0, mat_size: 0x128, m_bearing: 0x84, m_gain: 0x94, m_swell: 0xbc, by_name: false, pad: true,
};
static FULL: Lay = Lay {
    stamp: 1796378348, rva_wheel: 0x28e9b0, wheel_code: "4157415641554154555756534881ec780b0000c5f811b424", rva_pack: 0,
    world_from_arg1: 0x4890, soil_off: 0x30d0, berm_off: 0x3c, berm_idx: 15, soil_keys: &SOIL_KEYS_FULL, off_rr: 0x16c,
    off_kpa: 0x170, off_depth: 0x198, off_hub: 0x3c8, mat_ptr: 0x3090, mat_size: 0x170, m_bearing: 0xc4, m_gain: 0xd4,
    m_swell: 0xfc, by_name: true, pad: false,
};
// The staging build 27184849 (2026-12-06, D:\dt_port_work\staging\reports\E.md): the wheel update 0x28e9b0 -> 0x2ab030
// (same prologue bytes, rcx = machine, vt+0x28 config, rdx = physics, r8d = wheel, as before); physics world+0x4890 ->
// 0x48c0; [soil] world+0x30d0 -> 0x30e8 (the material parser's soil run moved from its struct's +0x40 to +0x58, same
// keys in the same order, berm_heave still +0x3c); front_hub_y 0x3c8 -> 0x3f8 (Tractor_ParseConfig 0x3f4b60);
// rolling_resistance, tyre_pressure, compact_depth unchanged (generic parser 0x2c57b0); material table world+0x3090 and
// row 0x170 unchanged, bearing 0xc4 -> 0xc8, bearing_gain 0xd4 -> 0xd8, swell 0xfc -> 0x100 (a bool `regrow` was added
// after `fertile`, material parser 0x4ded10). Ported, not run.
static STAGING: Lay = Lay {
    stamp: 1796570964, rva_wheel: 0x2ab030, wheel_code: "4157415641554154555756534881ec780b0000c5f811b424", rva_pack: 0,
    world_from_arg1: 0x48c0, soil_off: 0x30e8, berm_off: 0x3c, berm_idx: 15, soil_keys: &SOIL_KEYS_FULL, off_rr: 0x16c,
    off_kpa: 0x170, off_depth: 0x198, off_hub: 0x3f8, mat_ptr: 0x3090, mat_size: 0x170, m_bearing: 0xc8, m_gain: 0xd8,
    m_swell: 0x100, by_name: true, pad: false,
};
fn lay() -> &'static Lay {
    if crate::is_full(crate::build()) {
        crate::pick(&FULL, &STAGING)
    } else {
        &DEMO
    }
}

// ---- making the ground yield -------------------------------------------------------------------------------------------
// A 2 m wide drum carrying 6 to 7 t on soil that bears hundreds of kPa only indents it about a millimetre: the wheel
// sinks until min(pressure, bearing) x contact area carries its load, and that takes very little area. So the ground
// is made weaker under the drum alone (the wheel hook scales every packable material's bearing and bearing_gain for
// the length of a drum's wheel update), and while mashing its swell, the volume it loses as it firms, is raised so the
// lane drops as it packs. Material table: ptr world+0x15b0 (end +0x15b8), 0x128 a material, read back live
// 2026-11-23: +0x84 bearing, +0x94 bearing_gain, +0xbc swell, +0xe0 compact_pressure. Hard materials (swell 0) are
// left alone, and the table is only touched if its figures match the pack's as the game will read it.

// ---- work levels --------------------------------------------------------------------------------------------------
// The game keeps, per machine, how hard its dirt, scrape and hydraulic sounds should play, as plain floats in the audio
// object, apart from the engine (traced statically 2026-11-23, update function 0x1404d6460, not yet seen live).
//   mixer 0x1404c7400 (rcx = audio object A, once per audio block): hooked to get A from its first call.
//   u8  A+0x5F6C  1 while the player is seated;  i32 A+0x5F70  the seated machine's voice index
//   ptr A+0xFD8   voice array (end at A+0xFE0), 0x2DE0 bytes a voice. Per voice M, all f32, 0..1:
//   M+0x8E4 granular material (cut + pour)   M+0x29B8 material body   M+0x8AC dirt-moved envelope   M+0x74 dirt noise
//   M+0x4F0, M+0x4FC blade scrape on soil / asphalt     M+0xBC hydraulic demand, M+0xC8 relief (excavator only)
const RVA_MIX: usize = 0x4c7400;
const VOICE_SIZE: usize = 0x2DE0;

// ------------------------------------------------------------------ Windows
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: usize, flags: u32) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
    fn GetCurrentProcess() -> isize;
    fn GetCurrentProcessId() -> u32;
    fn ReadProcessMemory(process: isize, addr: *const c_void, buf: *mut c_void, len: usize, done: *mut usize) -> i32;
    fn WriteProcessMemory(process: isize, addr: *mut c_void, buf: *const c_void, len: usize, done: *mut usize) -> i32;
    fn VirtualQuery(addr: *const c_void, info: *mut Mbi, len: usize) -> usize;
}
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800; // Windows' own copy, never a DLL lying in the game folder
#[repr(C)]
struct Mbi {
    base: usize,
    alloc_base: usize,
    alloc_protect: u32,
    partition: u16,
    _pad: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    kind: u32,
    _pad2: u32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads `T` from the game's memory; None where the JS read would have thrown (unmapped or unreadable).
fn rd<T: Copy>(addr: usize) -> Option<T> {
    if addr < 0x10000 {
        return None;
    }
    let mut v = std::mem::MaybeUninit::<T>::uninit();
    let mut done = 0usize;
    let n = std::mem::size_of::<T>();
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), addr as *const c_void, v.as_mut_ptr() as *mut c_void, n, &mut done) };
    if ok != 0 && done == n {
        Some(unsafe { v.assume_init() })
    } else {
        None
    }
}
/// Writes one float into the game's memory, only into a committed read-write page (WriteProcessMemory alone would
/// also write through a read-only one); None where the JS write would have thrown.
fn wr_f32(addr: usize, v: f32) -> Option<()> {
    if addr < 0x10000 {
        return None;
    }
    let mut mbi = std::mem::MaybeUninit::<Mbi>::uninit();
    let got = unsafe { VirtualQuery(addr as *const c_void, mbi.as_mut_ptr(), std::mem::size_of::<Mbi>()) };
    if got < std::mem::size_of::<Mbi>() {
        return None;
    }
    let mbi = unsafe { mbi.assume_init() };
    let writable = mbi.state == 0x1000 && mbi.protect & 0x100 == 0 && mbi.protect & (0x04 | 0x08 | 0x40 | 0x80) != 0; // MEM_COMMIT, not PAGE_GUARD, a writable kind
    if !writable || addr + 4 > mbi.base + mbi.region_size {
        return None;
    }
    let mut done = 0usize;
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), addr as *mut c_void, (&raw const v) as *const c_void, 4, &mut done) };
    (ok != 0 && done == 4).then_some(())
}
fn near(addr: usize, want: f64) -> bool {
    match rd::<f32>(addr) {
        Some(v) => (v as f64 - want).abs() <= want.abs() * 1e-4 + 1e-6,
        None => false,
    }
}

/// Milliseconds on a steady clock, started well above zero so that "never" (0) is long ago, as with Date.now().
fn now_ms() -> f64 {
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0 + 1.0e7
}

// ------------------------------------------------------------------ what the hooks share with the rumble thread
// Plain statics, read and written without locks: the wheel update runs on a game thread many times a tick and must not
// wait on, or call into, anything. (In the agent this was memory from Memory.alloc handed to a CModule.)
// Per machine k: the config last steered, the drum and tyre pressures in Pa, a count of wheel updates, how far the
// ground is weakened under the drum (1 = not at all), and how many of the wheels are drums.
static S_CFG: [AtomicUsize; NMACH] = [const { AtomicUsize::new(0) }; NMACH];
static S_FRONT: [AtomicU32; NMACH] = [const { AtomicU32::new(0) }; NMACH];
static S_REAR: [AtomicU32; NMACH] = [const { AtomicU32::new(0) }; NMACH];
static S_CALLS: [AtomicU32; NMACH] = [const { AtomicU32::new(0) }; NMACH];
static S_SOFTEN: [AtomicU32; NMACH] = [const { AtomicU32::new(0x3f80_0000) }; NMACH];
static S_DRUMS: [AtomicI32; NMACH] = [const { AtomicI32::new(2) }; NMACH];
static RRS: [AtomicU32; NMACH] = [const { AtomicU32::new(0) }; NMACH]; // each machine's rolling_resistance: how its config is told from the others
static SEEN: [AtomicUsize; NMACH] = [const { AtomicUsize::new(0) }; NMACH]; // the config last seen for it (every variant machine now has a config of its own)
static LAST_ARG1: AtomicUsize = AtomicUsize::new(0);
static MAT_BASE: AtomicUsize = AtomicUsize::new(0);
static MAT_COUNT: AtomicI32 = AtomicI32::new(0);
static STOCK: [AtomicU32; 64] = [const { AtomicU32::new(0) }; 64]; // per material: stock bearing (0 = leave alone), stock bearing_gain
static SOFT_ON: AtomicI32 = AtomicI32::new(0);
static WORLD: AtomicUsize = AtomicUsize::new(0);
static PACK_SEEN: AtomicBool = AtomicBool::new(false);
static AUDIO_OBJ: AtomicUsize = AtomicUsize::new(0);
static STOP: AtomicBool = AtomicBool::new(false);
static X_SET: AtomicUsize = AtomicUsize::new(0);

static mut T_WHEEL: usize = 0;
static mut T_PACK: usize = 0;
static mut T_MIX: usize = 0;
static mut T_PUT: usize = 0;

fn f32_of(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Relaxed))
}
fn set_f32(a: &AtomicU32, v: f32) {
    a.store(v.to_bits(), Relaxed)
}

// ------------------------------------------------------------------ the hooks
// Frida's Interceptor runs onEnter, the original, then onLeave, whatever the function's arguments are. The same here:
// a naked stub keeps the four argument registers and xmm0..3, calls the enter work, puts them back and jumps to the
// trampoline with the stack as it found it, so arguments on the stack and float arguments pass through untouched
// (the wheel update's fourth argument is not known). Where there is leave work the stub swaps the return address for
// the leave stub, as Frida does, and the leave stub keeps rax and xmm0, calls the leave work and returns to the caller.
macro_rules! enter_hook {
    ($name:ident, $enter:ident, $tramp:ident) => {
        #[unsafe(naked)]
        unsafe extern "system" fn $name() {
            core::arch::naked_asm!(
                "push rcx", "push rdx", "push r8", "push r9",
                "sub rsp, 0x68",
                "movdqu [rsp + 0x20], xmm0", "movdqu [rsp + 0x30], xmm1", "movdqu [rsp + 0x40], xmm2", "movdqu [rsp + 0x50], xmm3",
                "call {enter}",
                "movdqu xmm0, [rsp + 0x20]", "movdqu xmm1, [rsp + 0x30]", "movdqu xmm2, [rsp + 0x40]", "movdqu xmm3, [rsp + 0x50]",
                "add rsp, 0x68",
                "pop r9", "pop r8", "pop rdx", "pop rcx",
                "jmp qword ptr [rip + {t}]",
                enter = sym $enter, t = sym $tramp)
        }
    };
}
enter_hook!(pack_hook, pack_enter, T_PACK);
enter_hook!(mix_hook, mix_enter, T_MIX);
enter_hook!(put_hook, put_enter, T_PUT);

#[unsafe(naked)]
unsafe extern "system" fn wheel_hook() {
    core::arch::naked_asm!(
        "push rcx", "push rdx", "push r8", "push r9",
        "sub rsp, 0x68",
        "movdqu [rsp + 0x20], xmm0", "movdqu [rsp + 0x30], xmm1", "movdqu [rsp + 0x40], xmm2", "movdqu [rsp + 0x50], xmm3",
        "mov r9, [rsp + 0x88]",          // the caller's return address, for wheel_enter to keep
        "call {enter}",
        "movdqu xmm0, [rsp + 0x20]", "movdqu xmm1, [rsp + 0x30]", "movdqu xmm2, [rsp + 0x40]", "movdqu xmm3, [rsp + 0x50]",
        "add rsp, 0x68",
        "pop r9", "pop r8", "pop rdx", "pop rcx",
        "test rax, rax",                 // non-zero: there is leave work, so come back through the leave stub
        "jz 2f",
        "lea rax, [rip + {leave}]",
        "mov [rsp], rax",
        "2:",
        "jmp qword ptr [rip + {t}]",
        enter = sym wheel_enter, leave = sym wheel_leave_stub, t = sym T_WHEEL)
}
#[unsafe(naked)]
unsafe extern "system" fn wheel_leave_stub() {
    core::arch::naked_asm!(
        "sub rsp, 0x40",
        "mov [rsp + 0x20], rax",
        "movdqu [rsp + 0x28], xmm0",
        "call {leave}",                  // returns the caller's return address
        "mov r11, rax",
        "mov rax, [rsp + 0x20]",
        "movdqu xmm0, [rsp + 0x28]",
        "add rsp, 0x40",
        "jmp r11",
        leave = sym wheel_leave)
}

// The return addresses taken over by wheel_hook, per thread (the wheel update may run on more than one).
thread_local! {
    static RET: Cell<(usize, [usize; 8])> = const { Cell::new((0, [0; 8])) };
}
fn ret_push(addr: usize) -> bool {
    RET.try_with(|c| {
        let (n, mut s) = c.get();
        if n >= s.len() {
            return false;
        }
        s[n] = addr;
        c.set((n + 1, s));
        true
    })
    .unwrap_or(false)
}
fn ret_pop() -> usize {
    RET.try_with(|c| {
        let (n, s) = c.get();
        if n == 0 {
            return 0;
        }
        c.set((n - 1, s));
        s[n - 1]
    })
    .unwrap_or(0)
}

/// Scales every packable material's bearing and bearing_gain by `s` (1 = the stock figures back).
unsafe fn ground(s: f32) {
    let b = MAT_BASE.load(Relaxed);
    let n = MAT_COUNT.load(Relaxed);
    if b == 0 {
        return;
    }
    let mut i = 0usize;
    while (i as i32) < n && i < 32 {
        let stock = f32_of(&STOCK[2 * i]);
        if stock > 0.0 {
            let l = lay();
            *((b + i * l.mat_size + l.m_bearing) as *mut f32) = stock * s;
            *((b + i * l.mat_size + l.m_gain) as *mut f32) = f32_of(&STOCK[2 * i + 1]) * s;
        }
        i += 1;
    }
}

// Per wheel-update call (one wheel each): count it, set that wheel's pressure, and for a drum weaken the ground for
// the length of the call only. The wheel's sinkage is worked out inside this call, so the drum sinks into soft
// ground while the tyres, and every other machine, stand on the stock figures. The soil pass that ruts and packs
// runs later, on stock ground, where the drum's high pressure is what makes it press.
unsafe extern "system" fn wheel_enter(this: usize, arg1: usize, idx: usize, ret: usize) -> usize {
    LAST_ARG1.store(arg1, Relaxed);
    let rrs = [f32_of(&RRS[0]), f32_of(&RRS[1]), f32_of(&RRS[2])];
    if this == 0 || (rrs[0] <= 0.0 && rrs[1] <= 0.0 && rrs[2] <= 0.0) {
        return 0;
    }
    let vtable = *(this as *const *const usize);
    let getter: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(*vtable.add(5));
    let cfg = getter(this);
    if cfg == 0 {
        return 0;
    }
    let idx = idx as i32;
    let mut leave = 0usize;
    for k in 0..NMACH {
        let d = *((cfg + lay().off_rr) as *const f32) - rrs[k];
        if rrs[k] <= 0.0 || d > 2e-5 || d < -2e-5 {
            continue;
        }
        SEEN[k].store(cfg, Relaxed);
        S_CALLS[k].fetch_add(1, Relaxed);
        let drum = idx < S_DRUMS[k].load(Relaxed);
        let p = if idx < 2 { f32_of(&S_FRONT[k]) } else { f32_of(&S_REAR[k]) };
        if p > 0.0 {
            *((cfg + lay().off_kpa) as *mut f32) = p;
        }
        let soften = f32_of(&S_SOFTEN[k]);
        if drum && soften > 0.01 && soften < 0.999 {
            // only soften when the way back through wheel_leave is certain
            if leave == 0 && !ret_push(ret) {
                continue;
            }
            leave = 1;
            ground(soften);
            SOFT_ON.store(1, Relaxed);
        }
    }
    leave
}
unsafe extern "system" fn wheel_leave() -> usize {
    if SOFT_ON.load(Relaxed) != 0 {
        ground(1.0);
        SOFT_ON.store(0, Relaxed);
    }
    ret_pop()
}

// The pack function is handed the world; the wheel update's second argument sits inside it. The agent unhooked after
// the first call; a detour cannot be taken out safely under a running game, so this one stays and only its first call counts.
unsafe extern "system" fn pack_enter(world: usize) {
    if !PACK_SEEN.swap(true, Relaxed) {
        let _ = WORLD.compare_exchange(0, world, Relaxed, Relaxed);
    }
}
// The same for the mixer: its first call gives the audio object.
unsafe extern "system" fn mix_enter(audio: usize) {
    if AUDIO_OBJ.load(Relaxed) == 0 {
        let _ = AUDIO_OBJ.compare_exchange(0, audio, Relaxed, Relaxed);
    }
}

// ------------------------------------------------------------------ pad and sound mix
struct Stream {
    key: usize,
    fs: i32,
    low_hz: f64,
    mid_hz: f64,
    mid_q: f64,
    lp: [f64; 5],
    bp: [f64; 5],
    l1: f64,
    l2: f64,
    m1: f64,
    m2: f64,
    low: f64,
    mid: f64,
    t: f64,
}
struct Audio {
    low_hz: f64,
    mid_hz: f64,
    mid_q: f64,
    streams: Vec<Stream>,
    last_put: f64,
    puts: u32,
    bytes: u64,
    last_fmt: u32,
    last_ch: i32,
    last_fs: i32,
    last_len: i32,
}
static AUDIO: Mutex<Audio> = Mutex::new(Audio { low_hz: 95.0, mid_hz: 190.0, mid_q: 0.9, streams: Vec::new(), last_put: 0.0, puts: 0, bytes: 0, last_fmt: 0, last_ch: 0, last_fs: 0, last_len: 0 });

/// b0 b1 b2 a1 a2 of a low-pass or band-pass biquad.
fn biquad(low_pass: bool, fs: f64, hz: f64, q: f64) -> [f64; 5] {
    let w = 2.0 * std::f64::consts::PI * hz / fs;
    let (c, a) = (w.cos(), w.sin() / (2.0 * q));
    let a0 = 1.0 + a;
    let b = if low_pass { [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0] } else { [a, 0.0, -a] };
    [b[0] / a0, b[1] / a0, b[2] / a0, -2.0 * c / a0, (1.0 - a) / a0]
}

/// The sound tap: the level of each stream's low and mid band, from every buffer the game queues. Audio thread.
unsafe extern "system" fn put_enter(stream: usize, buf: usize, len: usize) {
    let len = len as u32 as i32;
    if stream == 0 || buf == 0 {
        return;
    }
    let fmt = std::ptr::read_unaligned((stream + SPEC_OFF) as *const u32);
    let ch = std::ptr::read_unaligned((stream + SPEC_OFF + 4) as *const i32);
    let fs = std::ptr::read_unaligned((stream + SPEC_OFF + 8) as *const i32);
    if !(1..=8).contains(&ch) || !(8000..=192000).contains(&fs) || len <= 0 || len > (1 << 20) {
        return;
    }
    let (count, scale) = match fmt {
        FMT_F32 => ((len & !3) as usize / 4, 1.0),
        FMT_S16 => ((len & !1) as usize / 2, 1.0 / 32768.0),
        FMT_S32 => ((len & !3) as usize / 4, 1.0 / 2147483648.0),
        _ => return,
    };
    let ch = ch as usize;
    let frames = count / ch;
    if frames == 0 {
        return;
    }
    let now = now_ms();
    let Ok(mut a) = AUDIO.lock() else { return };
    let (low_hz, mid_hz, mid_q) = (a.low_hz, a.mid_hz, a.mid_q);
    let at = match a.streams.iter().position(|s| s.key == stream) {
        Some(i) => i,
        None => {
            if a.streams.len() >= 64 {
                return;
            }
            a.streams.push(Stream { key: stream, fs: 0, low_hz: 0.0, mid_hz: 0.0, mid_q: 0.0, lp: [0.0; 5], bp: [0.0; 5], l1: 0.0, l2: 0.0, m1: 0.0, m2: 0.0, low: 0.0, mid: 0.0, t: 0.0 });
            a.streams.len() - 1
        }
    };
    let s = &mut a.streams[at];
    if s.fs != fs || s.low_hz != low_hz || s.mid_hz != mid_hz || s.mid_q != mid_q {
        *s = Stream { key: stream, fs, low_hz, mid_hz, mid_q, lp: biquad(true, fs as f64, low_hz, 0.707), bp: biquad(false, fs as f64, mid_hz, mid_q),
                      l1: 0.0, l2: 0.0, m1: 0.0, m2: 0.0, low: 0.0, mid: 0.0, t: 0.0 };
    }
    let (lp, bp, norm) = (s.lp, s.bp, scale / ch as f64);
    let (mut l1, mut l2, mut m1, mut m2, mut sum_l, mut sum_m) = (s.l1, s.l2, s.m1, s.m2, 0.0f64, 0.0f64);
    let mut k = 0usize;
    for _ in 0..frames {
        let mut v = 0.0f64;
        for _ in 0..ch {
            v += match fmt {
                FMT_F32 => std::ptr::read_unaligned((buf + 4 * k) as *const f32) as f64,
                FMT_S16 => std::ptr::read_unaligned((buf + 2 * k) as *const i16) as f64,
                _ => std::ptr::read_unaligned((buf + 4 * k) as *const i32) as f64,
            };
            k += 1;
        }
        v *= norm;
        let yl = lp[0] * v + l1;
        l1 = lp[1] * v - lp[3] * yl + l2;
        l2 = lp[2] * v - lp[4] * yl;
        let ym = bp[0] * v + m1;
        m1 = bp[1] * v - bp[3] * ym + m2;
        m2 = bp[2] * v - bp[4] * ym;
        sum_l += yl * yl;
        sum_m += ym * ym;
    }
    if !l1.is_finite() || !m1.is_finite() {
        (l1, l2, m1, m2, sum_l, sum_m) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }
    (s.l1, s.l2, s.m1, s.m2) = (l1, l2, m1, m2);
    s.low = (sum_l / frames as f64).sqrt();
    s.mid = (sum_m / frames as f64).sqrt();
    s.t = now;
    a.last_put = now;
    a.puts = a.puts.wrapping_add(1);
    a.bytes = a.bytes.wrapping_add(len as u64);
    (a.last_fmt, a.last_ch, a.last_fs, a.last_len) = (fmt, ch as i32, fs, len);
}

// ------------------------------------------------------------------ settings
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Off,  // the pad never vibrates
    Work, // only blade and dirt work
    All,  // the whole sound mix
}
#[derive(Clone)]
struct MachCfg {
    name: &'static str,
    file: &'static str,
    #[allow(dead_code)]
    slot: u32, // the world slot its config is cached in (tools/patch_exe.py); kept for reference, the wheel hook finds configs by rr
    rr: f64,
    drums: i32,
    static_depth: f64,
    drum_kpa: f64,
    rear_kpa: f64,
    vib_kpa: f64,
    vib_depth: f64,
    vib_stroke: f64,
    vib_hz: f64,
    drum_soften_roll: f64,
    drum_soften_vib: f64,
    vib_swell: f64,
}
// slots: the tractor's variant, and for the 7- and 8-letter kinds the dirtbike's and the snowmobile's (tools/patch_exe.py).
// rr and static_depth here are only what the agent carried; init() takes both from the mod's own machine file.
fn default_machines() -> [MachCfg; NMACH] {
    [
        MachCfg { name: "roller", file: "tractor_terror.toml", slot: 0xea10, rr: 0.0401, drums: 4, static_depth: 0.35, drum_kpa: 2500.0, rear_kpa: 2500.0, vib_kpa: 2500.0,
                  vib_depth: 1.0, vib_stroke: 0.03, vib_hz: 14.0, drum_soften_roll: 1.0, drum_soften_vib: 0.35, vib_swell: 1.6 },
        MachCfg { name: "padfoot", file: "tractor_padfoot.toml", slot: 0xea20, rr: 0.0452, drums: 2, static_depth: 0.5, drum_kpa: 4000.0, rear_kpa: 220.0, vib_kpa: 4000.0,
                  vib_depth: 1.2, vib_stroke: 0.04, vib_hz: 12.0, drum_soften_roll: 0.7, drum_soften_vib: 0.25, vib_swell: 2.2 },
        MachCfg { name: "monodrum", file: "tractor_monodrum.toml", slot: 0xea30, rr: 0.0427, drums: 2, static_depth: 0.35, drum_kpa: 2500.0, rear_kpa: 220.0, vib_kpa: 2500.0,
                  vib_depth: 1.0, vib_stroke: 0.03, vib_hz: 14.0, drum_soften_roll: 1.0, drum_soften_vib: 0.3, vib_swell: 1.6 },
    ]
}
#[derive(Clone)]
struct Cfg {
    low_hz: f64,
    mid_hz: f64,
    mid_q: f64,
    gate_low: f64,
    gain_low: f64,
    max_low: f64,
    gate_high: f64,
    gain_high: f64,
    max_high: f64,
    gamma: f64,
    attack_ms: f64,
    release_ms: f64,
    pad: i32,
    debug: bool,
    mode: Mode,
    work_dirt: f64,
    work_scrape: f64,
    work_hyd: f64,
    work_blade: f64,
    work_gate: f64,
    work_max: f64,
    // the mash control, shared by the compactors
    vib_pad: String,
    vib_key: String,
    vib_hold_pad: String,
    vib_hold_key: String,
    vib_pack_rate: f64,
    vib_berm: f64,
    vib_buzz: f64,
    machines: [MachCfg; NMACH],
}
impl Cfg {
    fn defaults() -> Cfg {
        Cfg {
            low_hz: 95.0, mid_hz: 190.0, mid_q: 0.9,
            gate_low: 0.004, gain_low: 9.0, max_low: 1.0,
            gate_high: 0.004, gain_high: 6.0, max_high: 0.6,
            gamma: 0.7, attack_ms: 12.0, release_ms: 140.0, pad: -1, debug: false,
            mode: Mode::Off,
            work_dirt: 1.0, work_scrape: 0.8, work_hyd: 0.5, work_blade: 0.22, work_gate: 0.04, work_max: 0.8,
            vib_pad: "B".into(), vib_key: "F6".into(), vib_hold_pad: "RT".into(), vib_hold_key: "DOWN".into(),
            vib_pack_rate: 0.95, vib_berm: 0.0, vib_buzz: 0.3,
            machines: default_machines(),
        }
    }
}
fn num(t: &toml::Table, k: &str) -> Option<f64> {
    match t.get(k)? {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}
macro_rules! take {
    ($to:expr, $t:expr; $($k:ident),*) => { $( if let Some(v) = num($t, stringify!($k)) { $to.$k = v; } )* };
}
/// Lays rumble.toml's keys over `c`. A key the file does not have keeps the value `c` came with.
fn apply(c: &mut Cfg, t: &toml::Table) {
    take!(c, t; low_hz, mid_hz, mid_q, gate_low, gain_low, max_low, gate_high, gain_high, max_high, gamma, attack_ms, release_ms,
          work_dirt, work_scrape, work_hyd, work_blade, work_gate, work_max, vib_pack_rate, vib_berm, vib_buzz);
    if let Some(v) = num(t, "pad") {
        c.pad = v as i32;
    }
    if let Some(toml::Value::Boolean(b)) = t.get("debug") {
        c.debug = *b;
    }
    if let Some(v) = t.get("rumble") {
        c.mode = match v {
            toml::Value::Boolean(true) => Mode::All,
            toml::Value::String(s) if s == "all" => Mode::All,
            toml::Value::String(s) if s == "work" => Mode::Work,
            _ => Mode::Off,
        };
    }
    for (k, to) in [("vib_pad", &mut c.vib_pad), ("vib_key", &mut c.vib_key), ("vib_hold_pad", &mut c.vib_hold_pad), ("vib_hold_key", &mut c.vib_hold_key)] {
        if let Some(toml::Value::String(s)) = t.get(k) {
            *to = s.to_uppercase();
        }
    }
    for m in c.machines.iter_mut() {
        let Some(toml::Value::Table(mt)) = t.get(m.name) else { continue };
        take!(m, mt; rr, static_depth, drum_kpa, rear_kpa, vib_kpa, vib_depth, vib_stroke, vib_hz, drum_soften_roll, drum_soften_vib, vib_swell);
        if let Some(v) = num(mt, "drums") {
            m.drums = v as i32;
        }
    }
}
enum Conf {
    Missing,
    Bad(String),
    Good(toml::Table),
}
fn read_conf(path: &Path) -> Conf {
    match std::fs::read_to_string(path) {
        Err(_) => Conf::Missing,
        Ok(text) => match text.parse::<toml::Table>() {
            Ok(t) => Conf::Good(t),
            Err(e) => Conf::Bad(e.to_string().lines().next().unwrap_or("").to_string()),
        },
    }
}

/// The two figures that tell a compactor's config from any other, from its machine file as the game will read it.
/// The file must come from a loaded mod: the stock pack has a tractor_terror.toml of its own, which is not a roller.
fn machine_figures(file: &str) -> Result<(f64, f64), String> {
    let rel = format!("machines/{file}");
    let st = crate::STATE.get().ok_or("the loader has no mod list")?;
    if !st.files.contains_key(&rel) {
        return Err("no loaded mod carries it".into());
    }
    let bytes = crate::data::game_file(&rel).ok_or("unreadable")?;
    let t = String::from_utf8_lossy(&bytes).parse::<toml::Table>().map_err(|e| e.to_string().lines().next().unwrap_or("").to_string())?;
    let Some(toml::Value::Table(soil)) = t.get("soil") else { return Err("no [soil] table".into()) };
    let rr = num(soil, "rolling_resistance").ok_or("no soil.rolling_resistance")?;
    let depth = num(soil, "compact_depth").ok_or("no soil.compact_depth")?;
    Ok((rr, depth))
}

const SOIL_KEYS: [&str; 13] = ["slip_gate", "crust_wet_from", "crust_wet_to", "wet_pack", "pack_firm_from", "pack_rate", "rut_drag", "grip_depth", "hold",
                               "eject_settle_speed", "berm_pack", "berm_over", "berm_heave"];
/// The full game's [soil] run (build 27140130, 2026-12-04): side_wall, cut_depth and dig_face were added, so berm_heave is
/// the 16th float (+0x3c). The first six (to pack_rate, +0x14) are where they were.
const SOIL_KEYS_FULL: [&str; 16] = ["slip_gate", "crust_wet_from", "crust_wet_to", "wet_pack", "pack_firm_from", "pack_rate", "rut_drag", "side_wall",
                                    "grip_depth", "cut_depth", "hold", "dig_face", "eject_settle_speed", "berm_pack", "berm_over", "berm_heave"];
/// The names of materials.toml's [[material]] rows, in the file's order (the full game's table is matched by name).
fn pack_names() -> Vec<String> {
    let Some(bytes) = crate::data::game_file("materials/materials.toml") else { return vec![] };
    let Ok(t) = String::from_utf8_lossy(&bytes).parse::<toml::Table>() else { return vec![] };
    let Some(toml::Value::Array(list)) = t.get("material") else { return vec![] };
    list.iter().map(|m| m.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string()).collect()
}
/// A std::string of the game's (pointer, length) at `addr`, up to 64 bytes.
fn rd_str(addr: usize) -> Option<String> {
    let (p, n) = (rd::<usize>(addr)?, rd::<usize>(addr + 8)?);
    if n == 0 || n > 64 {
        return None;
    }
    let mut b = vec![0u8; n];
    let mut done = 0usize;
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), p as *const c_void, b.as_mut_ptr() as *mut c_void, n, &mut done) };
    (ok != 0 && done == n && p >= 0x10000).then(|| String::from_utf8_lossy(&b).into_owned())
}
/// The material table ((bearing, swell) in the pack's order) and the [soil] run, from materials/materials.toml as the
/// game will read it: the check that the table found in memory is the right one.
fn pack_figures() -> Result<(Vec<(f64, f64)>, Option<Vec<f64>>), String> {
    let bytes = crate::data::game_file("materials/materials.toml").ok_or("materials/materials.toml was not read")?;
    let t = String::from_utf8_lossy(&bytes).parse::<toml::Table>().map_err(|e| e.to_string().lines().next().unwrap_or("").to_string())?;
    let Some(toml::Value::Table(soil)) = t.get("soil") else { return Err("no [soil] table".into()) };
    let Some(toml::Value::Array(list)) = t.get("material") else { return Err("no [[material]] list".into()) };
    let mut mats = Vec::new();
    for m in list {
        let toml::Value::Table(m) = m else { return Err("a material is not a table".into()) };
        mats.push((num(m, "bearing").unwrap_or(0.0), num(m, "swell").unwrap_or(0.0)));
    }
    let soil: Option<Vec<f64>> = lay().soil_keys.iter().map(|k| num(soil, k)).collect();
    Ok((mats, soil))
}

// ------------------------------------------------------------------ pad and keys
type XGet = unsafe extern "system" fn(u32, *mut [u8; 16]) -> u32; // XINPUT_STATE: u32 packet, u16 buttons, u8 LT, u8 RT, sticks
type XSet = unsafe extern "system" fn(u32, *const [u16; 2]) -> u32; // XINPUT_VIBRATION: left (heavy) motor, right (light) motor
type GetKey = unsafe extern "system" fn(i32) -> i16;
type GetFg = unsafe extern "system" fn() -> usize;
type GetWinPid = unsafe extern "system" fn(usize, *mut u32) -> u32;

fn pad_bit(name: &str) -> Option<u16> {
    Some(match name {
        "A" => 0x1000, "B" => 0x2000, "X" => 0x4000, "Y" => 0x8000, "LB" => 0x100, "RB" => 0x200, "BACK" => 0x20, "START" => 0x10,
        "LS" => 0x40, "RS" => 0x80, "UP" => 1, "DOWN" => 2, "LEFT" => 4, "RIGHT" => 8,
        _ => return None,
    })
}
fn vkey(name: &str) -> Option<i32> {
    Some(match name {
        "F2" => 0x71, "F3" => 0x72, "F4" => 0x73, "F5" => 0x74, "F6" => 0x75, "F10" => 0x79, "F11" => 0x7a, "F12" => 0x7b,
        "INSERT" => 0x2d, "HOME" => 0x24, "END" => 0x23, "PAGEUP" => 0x21, "PAGEDOWN" => 0x22, "UP" => 0x26, "DOWN" => 0x28, "LEFT" => 0x25, "RIGHT" => 0x27,
        _ => return None,
    })
}
unsafe fn proc_of(module: usize, name: &[u8]) -> usize {
    if module == 0 {
        0
    } else {
        GetProcAddress(module, name.as_ptr())
    }
}

// ------------------------------------------------------------------ the rumble thread's own state
struct Mach {
    c: MachCfg,
    active: bool, // its machine file was read, so its rr is known
    cfg: usize,   // the live config, 0 when not loaded
    hub_rest: f32,
    on: bool,
    seen: f64,
    calls: u32,
}
#[derive(Default)]
struct Work {
    seated: bool,
    dirt: f64,
    scrape: f64,
    hyd: f64,
    blade: f64,
}
struct Rt {
    cfg: Cfg,
    conf_path: PathBuf,
    conf_time: Option<SystemTime>,
    audio_hooks: bool,
    mats: Option<Vec<(f64, f64)>>,
    mat_names: Vec<String>,       // the pack's material names, in its order (only read on the full game)
    ground_rows: Vec<(f64, f64)>, // (bearing, swell) of each row of the table in memory, in its order
    soil: Option<Vec<f64>>,
    mach: Vec<Mach>,
    soil_on: bool,
    vib_prev: bool,
    vib_pulse: f64,
    vib_latched: bool,
    vib_held: f64,
    last_use: f64,
    ground_base: usize,
    ground_swell: f64,
    ground_refused: bool,
    x_get: Option<XGet>,
    x_set: Option<XSet>,
    get_key: Option<GetKey>,
    get_fg: Option<GetFg>,
    get_win_pid: Option<GetWinPid>,
    pads: Vec<u32>,
    work: Work,
    cur_low: f64,
    cur_mid: f64,
    env_low: f64,
    env_mid: f64,
    out_l: f64,
    out_r: f64,
    sent_l: i32,
    sent_r: i32,
    last_tick: f64,
    last_scan: f64,
    last_conf: f64,
    last_stat: f64,
    last_fail: f64,
}

impl Rt {
    fn soil_ok(&self, a: usize) -> bool {
        let Some(soil) = &self.soil else { return false };
        for i in 0..5 {
            if !near(a + 4 * i, soil[i]) {
                return false;
            }
        }
        near(a + 20, soil[5]) || near(a + 20, self.cfg.vib_pack_rate)
    }
    fn soil_addr(&self) -> Option<usize> {
        let world = WORLD.load(Relaxed);
        if world == 0 || self.soil.is_none() {
            return None;
        }
        let a = world + lay().soil_off;
        self.soil_ok(a).then_some(a)
    }
    /// The menu backdrop runs in a world of its own, so follow whichever one is live.
    fn world_from_wheels(&mut self) {
        let a = LAST_ARG1.load(Relaxed);
        if a == 0 {
            return;
        }
        let w = a.wrapping_sub(lay().world_from_arg1);
        if w == WORLD.load(Relaxed) {
            return;
        }
        if self.soil_ok(w.wrapping_add(lay().soil_off)) {
            WORLD.store(w, Relaxed);
            self.ground_base = 0;
            MAT_BASE.store(0, Relaxed);
        }
    }

    /// Finds and checks the material table once per world, and hands its stock figures to the wheel hook. 0 = none.
    /// Demo: the table must be the pack's list, row for row. Full game: the table holds only the materials the site
    /// uses, so each row is found in the pack's list by its name (2026-12-04); every row must be there and agree.
    fn ground_table(&mut self) -> usize {
        let world = WORLD.load(Relaxed);
        let Some(mats) = &self.mats else { return self.ground_base };
        if self.ground_base != 0 || world == 0 {
            return self.ground_base;
        }
        let l = lay();
        let (Some(base), Some(end)) = (rd::<usize>(world + l.mat_ptr), rd::<usize>(world + l.mat_ptr + 8)) else { return 0 };
        let span = end.wrapping_sub(base) as i32;
        let mut rows: Vec<(f64, f64)> = Vec::new();
        let mut ok;
        if l.by_name {
            let n = if span > 0 && span as usize % l.mat_size == 0 { span as usize / l.mat_size } else { 0 };
            ok = n > 0 && n <= 32 && self.mat_names.len() == mats.len();
            for i in 0..n {
                if !ok {
                    break;
                }
                let name = rd_str(base + i * l.mat_size).unwrap_or_default();
                match self.mat_names.iter().position(|x| *x == name) {
                    Some(j) => rows.push(mats[j]),
                    None => ok = false,
                }
            }
        } else {
            let n = mats.len();
            ok = span >= 0 && span as usize == n * l.mat_size && n <= 32;
            rows = mats.clone();
        }
        for (i, m) in rows.iter().enumerate() {
            if !ok {
                break;
            }
            ok = near(base + i * l.mat_size + l.m_bearing, m.0) && near(base + i * l.mat_size + l.m_swell, m.1);
        }
        if !ok {
            if !self.ground_refused {
                self.ground_refused = true;
                crate::log("rumble: the material table does not match the pack, so the ground is left as it is");
            }
            return 0;
        }
        let n = rows.len();
        let mut gains = Vec::with_capacity(n);
        for i in 0..n {
            let Some(g) = rd::<f32>(base + i * l.mat_size + l.m_gain) else { return 0 };
            gains.push(g);
        }
        for (i, m) in rows.iter().enumerate() {
            let packable = m.1 > 0.0;
            set_f32(&STOCK[2 * i], if packable { m.0 as f32 } else { 0.0 });
            set_f32(&STOCK[2 * i + 1], gains[i]);
        }
        MAT_COUNT.store(n as i32, Relaxed);
        MAT_BASE.store(base, Relaxed);
        self.ground_rows = rows;
        self.ground_base = base;
        self.ground_swell = 1.0;
        self.ground_refused = false;
        base
    }
    fn set_ground(&mut self, swell: f64) -> Option<()> {
        let base = self.ground_table();
        if base == 0 || swell == self.ground_swell {
            return Some(());
        }
        let l = lay();
        for (i, m) in self.ground_rows.iter().enumerate() {
            if m.1 > 0.0 {
                wr_f32(base + i * l.mat_size + l.m_swell, (m.1 * swell).min(0.6) as f32)?;
            }
        }
        self.ground_swell = swell;
        if self.cfg.debug {
            crate::log(&if swell == 1.0 { "rumble: soil volume loss: stock".to_string() } else { format!("rumble: soil volume loss x{swell}") });
        }
        Some(())
    }
    fn set_mash(&mut self, k: usize, on: bool) -> Option<()> {
        let say = self.vib_latched || self.cfg.debug;
        let m = &mut self.mach[k];
        if m.cfg == 0 {
            m.on = false;
            return Some(());
        }
        if !on {
            wr_f32(m.cfg + lay().off_hub, m.hub_rest)?;
        }
        wr_f32(m.cfg + lay().off_depth, (if on { m.c.vib_depth } else { m.c.static_depth }) as f32)?;
        if m.on != on && say {
            crate::log(&format!("rumble: {}: {}", m.c.name, if on { "mashing" } else { "static" }));
        }
        m.on = on;
        Some(())
    }
    fn set_soil(&mut self, on: bool) -> Option<()> {
        let Some(s) = self.soil_addr() else { return Some(()) };
        let Some(soil) = &self.soil else { return Some(()) };
        wr_f32(s + 20, (if on { self.cfg.vib_pack_rate } else { soil[5] }) as f32)?;
        let (bo, bi) = (lay().berm_off, lay().berm_idx); // demo +0x30, soil[12]; full +0x3c, soil[15]
        if soil.len() > bi {
            wr_f32(s + bo, (if on { self.cfg.vib_berm } else { soil[bi] }) as f32)?;
        }
        self.soil_on = on;
        Some(())
    }

    fn in_front(&self) -> bool {
        let (Some(fg), Some(pid_of)) = (self.get_fg, self.get_win_pid) else { return false };
        let mut pid = 0u32;
        unsafe {
            pid_of(fg(), &mut pid);
            pid == GetCurrentProcessId()
        }
    }
    /// 0..1: a trigger gives its travel, a button 0 or 1.
    fn pad_down(&self, name: &str) -> f64 {
        let Some(get) = self.x_get else { return 0.0 };
        if name.is_empty() {
            return 0.0;
        }
        let mut v = 0.0f64;
        for &i in &self.pads {
            let mut st = [0u8; 16];
            if unsafe { get(i, &mut st) } != 0 {
                continue;
            }
            match name {
                "LT" => v = v.max(st[6] as f64 / 255.0),
                "RT" => v = v.max(st[7] as f64 / 255.0),
                _ => {
                    if let Some(bit) = pad_bit(name) {
                        if u16::from_le_bytes([st[4], st[5]]) & bit != 0 {
                            v = 1.0;
                        }
                    }
                }
            }
        }
        v
    }
    fn key_down(&self, name: &str) -> bool {
        let (Some(vk), Some(get)) = (vkey(name), self.get_key) else { return false };
        (unsafe { get(vk) } as u16) & 0x8000 != 0 && self.in_front()
    }
    fn set_pads(&self, l: f64, r: f64) {
        let Some(set) = self.x_set else { return };
        let v = [(l * 65535.0).round() as u16, (r * 65535.0).round() as u16];
        for &i in &self.pads {
            unsafe { set(i, &v) };
        }
    }
    fn scan_pads(&mut self) {
        self.pads.clear();
        let Some(get) = self.x_get else { return };
        for i in 0..4u32 {
            let mut st = [0u8; 16];
            if (self.cfg.pad < 0 || self.cfg.pad == i as i32) && unsafe { get(i, &mut st) } == 0 {
                self.pads.push(i);
            }
        }
    }

    /// Every 10 ms; gives the drum's stroke phase 0..1 for the pad, or -1 when nothing mashes. None: a read or write
    /// in the game's memory failed and the step was cut short, as an exception cut the agent's short.
    fn compactors(&mut self, now: f64) -> Option<f64> {
        self.world_from_wheels();
        // the latch (B / F6) and the hold (RT / Down arrow, the game's own "lower" control)
        let down = self.pad_down(&self.cfg.vib_pad) > 0.5 || self.key_down(&self.cfg.vib_key);
        if down && !self.vib_prev {
            self.vib_latched = !self.vib_latched;
            self.vib_pulse = now;
            crate::log(if self.vib_latched { "rumble: mash latch ON (acts while a compactor is being driven)" } else { "rumble: mash latch off" });
        }
        self.vib_prev = down;
        let held = self.pad_down(&self.cfg.vib_hold_pad).max(if self.key_down(&self.cfg.vib_hold_key) { 1.0 } else { 0.0 });
        self.vib_held = if held > 0.2 { held } else { 0.0 };
        let amt = if self.vib_latched { 1.0 } else { 0.4 + 0.6 * self.vib_held };
        let (mut phase, mut any, mut swell) = (-1.0f64, false, 1.0f64);
        for k in 0..self.mach.len().min(NMACH) {
            if !self.mach[k].active {
                continue;
            }
            let p = SEEN[k].load(Relaxed);
            let c = if p != 0 && near(p + lay().off_rr, self.mach[k].c.rr) { p } else { 0 };
            if c == 0 {
                self.mach[k].cfg = 0;
                self.mach[k].on = false;
                S_CFG[k].store(0, Relaxed);
                set_f32(&S_SOFTEN[k], 1.0);
                continue;
            }
            if self.mach[k].cfg != c {
                // first sight of this config (a new site loads a fresh one)
                let rest = rd::<f32>(c + lay().off_hub)?;
                let m = &mut self.mach[k];
                m.cfg = c;
                m.on = false;
                m.hub_rest = rest;
            }
            let n = S_CALLS[k].load(Relaxed);
            if n != self.mach[k].calls {
                self.mach[k].calls = n;
                self.mach[k].seen = now;
            }
            let in_use = now - self.mach[k].seen < 700.0; // a parked machine sleeps: no wheel updates, so not in use
            if in_use {
                self.last_use = now;
            }
            let want = (self.vib_latched || self.vib_held > 0.0) && in_use;
            if want != self.mach[k].on {
                self.set_mash(k, want)?;
            }
            let m = &self.mach[k];
            set_f32(&S_FRONT[k], ((if m.on { m.c.vib_kpa } else { m.c.drum_kpa }) * 1000.0) as f32);
            set_f32(&S_REAR[k], (m.c.rear_kpa * 1000.0) as f32);
            S_CFG[k].store(c, Relaxed);
            set_f32(&S_SOFTEN[k], if in_use { (if m.on { m.c.drum_soften_vib } else { m.c.drum_soften_roll }) as f32 } else { 1.0 });
            S_DRUMS[k].store(m.c.drums, Relaxed);
            if m.on {
                // the pounding: drum driven down from rest and let back up
                swell = swell.max(m.c.vib_swell);
                let ph = 0.5 - 0.5 * (now * 2.0 * std::f64::consts::PI * m.c.vib_hz / 1000.0).cos();
                wr_f32(c + lay().off_hub, (m.hub_rest as f64 - m.c.vib_stroke * amt * ph) as f32)?;
                phase = ph;
                any = true;
            }
        }
        if any != self.soil_on {
            self.set_soil(any)?;
        }
        self.set_ground(swell)?;
        if self.vib_latched && now - self.last_use > 3000.0 && now - self.vib_pulse > 3000.0 {
            self.vib_latched = false;
            crate::log("rumble: mash latch off");
        }
        Some(phase)
    }

    fn read_work(&mut self) {
        self.work = Work::default();
        let a = AUDIO_OBJ.load(Relaxed);
        if a == 0 {
            return;
        }
        let lvl = |p: usize| -> Option<f64> {
            let v = rd::<f32>(p)? as f64;
            Some(if v > 0.0 && v < 8.0 { v.min(1.0) } else { 0.0 }) // junk or NaN reads as nothing
        };
        let mut w = Work::default();
        let blade = self.pad_down("LT").max(self.pad_down("RT")).max(self.pad_down("LB")).max(self.pad_down("RB"));
        let _ = (|| -> Option<()> {
            if rd::<u8>(a + 0x5F6C)? != 1 {
                return None;
            }
            let (i, base, end) = (rd::<i32>(a + 0x5F70)?, rd::<usize>(a + 0xFD8)?, rd::<usize>(a + 0xFE0)?);
            if base == 0 || i < 0 {
                return None;
            }
            let m = base + i as usize * VOICE_SIZE;
            if m + VOICE_SIZE > end {
                return None;
            }
            w.seated = true;
            w.dirt = lvl(m + 0x8E4)?.max(lvl(m + 0x29B8)?).max(lvl(m + 0x8AC)?).max(lvl(m + 0x74)?);
            w.scrape = lvl(m + 0x4F0)?.max(lvl(m + 0x4FC)?);
            w.hyd = lvl(m + 0xBC)?.max(lvl(m + 0xC8)?);
            // the game gives only the excavator a hydraulic level, so for the rest the implement controls stand in for it
            w.blade = blade;
            Some(())
        })();
        self.work = w;
    }
    fn work_out(&self) -> (f64, f64) {
        let (c, w) = (&self.cfg, &self.work);
        let g = c.work_gate;
        let cut = |v: f64| if v > g { (v - g) / (1.0 - g) } else { 0.0 };
        let (dirt, scrape, hyd) = (cut(w.dirt), cut(w.scrape), cut(w.hyd));
        let blade = if w.blade > 0.15 { w.blade } else { 0.0 };
        let l = (c.work_dirt * dirt + 0.5 * c.work_scrape * scrape).min(1.0).powf(c.gamma);
        let r = (c.work_scrape * scrape + c.work_hyd * hyd + c.work_blade * blade).min(1.0);
        (l.min(c.work_max), r.min(c.work_max))
    }
    fn shape(&self, env: f64, gate: f64, gain: f64, top: f64) -> f64 {
        let v = (env - gate).max(0.0) * gain;
        top.min(v.min(1.0).powf(self.cfg.gamma))
    }

    /// rumble.toml was saved: take the new figures without losing what is known about each machine.
    fn reload(&mut self) {
        let time = std::fs::metadata(&self.conf_path).and_then(|m| m.modified()).ok();
        if time == self.conf_time {
            return;
        }
        self.conf_time = time;
        let mut c = Cfg::defaults();
        match read_conf(&self.conf_path) {
            Conf::Bad(e) => {
                crate::log(&format!("rumble: rumble.toml: {e}; the settings stay as they were"));
                return;
            }
            Conf::Good(t) => apply(&mut c, &t),
            Conf::Missing => {}
        }
        if !lay().pad {
            c.mode = Mode::Off; // the full game: pad rumble stays off (2026-12-04)
        }
        for (k, m) in self.mach.iter_mut().enumerate() {
            // rr and static_depth come from the machine file, read once at start-up, unless rumble.toml names its own
            let (rr, depth) = (m.c.rr, m.c.static_depth);
            let named = Cfg::defaults().machines[k].static_depth != c.machines[k].static_depth;
            m.c = c.machines[k].clone();
            m.c.rr = rr;
            if !named {
                m.c.static_depth = depth;
            }
        }
        if c.mode != Mode::Off && !self.audio_hooks {
            crate::log("rumble: pad rumble was off when the game started, so the sound tap and the work levels are not hooked: the pad will only follow the mash until the game is restarted");
        }
        if let Ok(mut a) = AUDIO.lock() {
            (a.low_hz, a.mid_hz, a.mid_q) = (c.low_hz, c.mid_hz, c.mid_q);
        }
        self.cfg = c;
        self.last_scan = 0.0;
        crate::log("rumble: rumble.toml reloaded");
    }

    fn tick(&mut self) {
        let now = now_ms();
        let dt = (now - if self.last_tick != 0.0 { self.last_tick } else { now }).min(100.0);
        self.last_tick = now;
        if now - self.last_conf > 500.0 {
            self.last_conf = now;
            self.reload();
        }
        if now - self.last_scan > 2000.0 {
            self.last_scan = now;
            self.scan_pads();
        }
        let (mut low, mut mid, mut streams) = (0.0f64, 0.0f64, 0usize);
        if let Ok(mut a) = AUDIO.lock() {
            a.streams.retain(|s| now - s.t <= 5000.0);
            for s in &a.streams {
                if now - s.t < 90.0 {
                    low = low.hypot(s.low);
                    mid = mid.hypot(s.mid);
                }
            }
            streams = a.streams.len();
        }
        self.cur_low = low;
        self.cur_mid = mid;
        let up = 1.0 - (-dt / self.cfg.attack_ms).exp();
        let down = 1.0 - (-dt / self.cfg.release_ms).exp();
        self.env_low += (low - self.env_low) * if low > self.env_low { up } else { down };
        self.env_mid += (mid - self.env_mid) * if mid > self.env_mid { up } else { down };
        if !self.env_low.is_finite() {
            self.env_low = 0.0;
        }
        if !self.env_mid.is_finite() {
            self.env_mid = 0.0;
        }
        let mode = self.cfg.mode;
        self.read_work();
        let (mut out_l, mut out_r) = match mode {
            Mode::All => (self.shape(self.env_low, self.cfg.gate_low, self.cfg.gain_low, self.cfg.max_low),
                          self.shape(self.env_mid, self.cfg.gate_high, self.cfg.gain_high, self.cfg.max_high)),
            Mode::Work => self.work_out(),
            Mode::Off => (0.0, 0.0),
        };
        let stroke = match self.compactors(now) {
            Some(s) => s,
            None => {
                if self.cfg.debug && now - self.last_fail > 1000.0 {
                    self.last_fail = now;
                    crate::log("rumble: compactor step failed (a read or write in the game's memory was refused)");
                }
                -1.0
            }
        };
        if stroke >= 0.0 {
            // the pad kicks in step with the drum
            let amt = self.cfg.vib_buzz * (if self.vib_latched { 1.0 } else { 0.4 + 0.6 * self.vib_held }) * (0.55 + 0.45 * stroke);
            out_l = (out_l + amt).min(1.0);
            out_r = (out_r + amt * 0.6).min(1.0);
        }
        let since = now - self.vib_pulse; // confirmation kick when the latch is pressed: two for on, one for off
        if since < 420.0 && (since < 140.0 || (self.vib_latched && since > 280.0)) {
            out_l = 1.0;
            out_r = 0.7;
        }
        if mode == Mode::Off || !out_l.is_finite() || !out_r.is_finite() {
            out_l = 0.0;
            out_r = 0.0;
        }
        (self.out_l, self.out_r) = (out_l, out_r);
        let (ql, qr) = ((out_l * 64.0).round() as i32, (out_r * 64.0).round() as i32); // only talk to the pad when the level moves
        if ql != self.sent_l || qr != self.sent_r {
            self.sent_l = ql;
            self.sent_r = qr;
            self.set_pads(out_l, out_r);
        }
        if now - self.last_stat > 250.0 {
            self.last_stat = now;
            let mut puts = 0;
            if let Ok(mut a) = AUDIO.lock() {
                puts = a.puts;
                a.puts = 0;
                a.bytes = 0;
            }
            if self.cfg.debug {
                let w = &self.work;
                crate::log(&format!("rumble: mix low {:.4} mid {:.4} ({puts} puts, {streams} streams) | work{}: {} dirt {:.2} scrape {:.2} hyd {:.2} blade {:.2} -> L {:.2} R {:.2} | pads {:?}",
                                    self.cur_low, self.cur_mid, if AUDIO_OBJ.load(Relaxed) != 0 { "" } else { " (no audio object yet)" },
                                    if w.seated { "seated" } else { "on foot" }, w.dirt, w.scrape, w.hyd, w.blade, self.out_l, self.out_r, self.pads));
            }
        }
    }
}

// ------------------------------------------------------------------ start-up
/// Called once from the loader's start-up, on the game's main thread, before the game's own entry point runs.
/// `base` is dirttown.exe's load address. Returns a one-line status for the log.
pub unsafe fn init(base: usize, game: &Path) -> String {
    let pe = base + *((base + 0x3c) as *const u32) as usize;
    let stamp = *((pe + 8) as *const u32);
    let l = lay();
    if stamp != l.stamp {
        return format!("rumble: off, other game build (TimeDateStamp {stamp}, built for {})", l.stamp);
    }
    if !l.wheel_code.is_empty() && !crate::settle::code_is(base, l.rva_wheel, l.wheel_code) {
        return format!("rumble: off, the code at {:#x} (the wheel update) is not what was read in build {}", l.rva_wheel, crate::build());
    }

    // settings: the agent's defaults, then mods\rumble.toml over them
    let conf_path = game.join("mods").join("rumble.toml");
    let mut cfg = Cfg::defaults();
    let conf_from = match read_conf(&conf_path) {
        Conf::Missing => "no mods\\rumble.toml, defaults",
        Conf::Bad(e) => {
            crate::log(&format!("rumble: rumble.toml: {e}; the defaults are used"));
            "mods\\rumble.toml unreadable, defaults"
        }
        Conf::Good(t) => {
            apply(&mut cfg, &t);
            "mods\\rumble.toml"
        }
    };
    let conf_time = std::fs::metadata(&conf_path).and_then(|m| m.modified()).ok();
    if !l.pad {
        // the full game (2026-12-04, the user: pad rumble OFF): no pad vibration, no sound tap, whatever rumble.toml says
        cfg.mode = Mode::Off;
    }

    // what rumble.py worked out: each machine's rr and static_depth, the material table, the [soil] run
    let defaults = default_machines();
    let mut mach = Vec::with_capacity(NMACH);
    let mut names = Vec::new();
    for (k, m) in cfg.machines.iter().enumerate() {
        let mut c = m.clone();
        let active = match machine_figures(m.file) {
            Ok((rr, depth)) => {
                // a figure rumble.toml names for the machine stands, as it did in rumble.py
                if c.rr == defaults[k].rr {
                    c.rr = rr;
                }
                if c.static_depth == defaults[k].static_depth {
                    c.static_depth = depth;
                }
                c.rr > 0.0
            }
            Err(e) => {
                crate::log(&format!("rumble: {}: its config machines/{} was not read ({e}); it will not be touched", m.name, m.file));
                false
            }
        };
        set_f32(&RRS[k], if active { c.rr as f32 } else { 0.0 });
        if active {
            names.push(m.name);
        }
        mach.push(Mach { c, active, cfg: 0, hub_rest: 0.0, on: false, seen: 0.0, calls: 0 });
    }
    let (mats, soil) = match pack_figures() {
        Ok((m, s)) => {
            if s.is_none() {
                crate::log("rumble: [soil] is short of a figure in materials.toml, so packing rate and berms stay as they are while mashing");
            }
            (Some(m), s)
        }
        Err(e) => {
            crate::log(&format!("rumble: [soil] and the materials were not read, so the ground, packing rate and berms stay as they are while mashing: {e}"));
            (None, None)
        }
    };
    let audio_hooks = l.pad && (cfg.mode != Mode::Off || cfg.debug);
    if names.is_empty() && !audio_hooks {
        return format!("rumble: nothing to do (no compactor mod loaded, pad rumble off; {conf_from})");
    }

    // XInput and the three user32 calls, from Windows' own folder; the game imports neither XInput nor needs to
    let mut xname = "no XInput DLL, so no pad";
    let mut xmod = 0;
    for name in ["xinput1_4.dll", "xinput9_1_0.dll"] {
        xmod = LoadLibraryExW(wide(name).as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32);
        if xmod != 0 {
            xname = name;
            break;
        }
    }
    let (g, s) = (proc_of(xmod, b"XInputGetState\0"), proc_of(xmod, b"XInputSetState\0"));
    let (x_get, x_set): (Option<XGet>, Option<XSet>) = if g != 0 && s != 0 { (Some(std::mem::transmute(g)), Some(std::mem::transmute(s))) } else { (None, None) };
    // the full game: the pad is only read (the mash buttons); XInputSetState is never called
    let x_set = if l.pad { x_set } else { None };
    if xmod != 0 && x_get.is_none() {
        xname = "XInput without its two functions, so no pad";
    }
    X_SET.store(if x_set.is_some() { s } else { 0 }, Relaxed);
    let u32m = LoadLibraryExW(wide("user32.dll").as_ptr(), 0, LOAD_LIBRARY_SEARCH_SYSTEM32);
    let (k, f, p) = (proc_of(u32m, b"GetAsyncKeyState\0"), proc_of(u32m, b"GetForegroundWindow\0"), proc_of(u32m, b"GetWindowThreadProcessId\0"));
    let (get_key, get_fg, get_win_pid): (Option<GetKey>, Option<GetFg>, Option<GetWinPid>) =
        if k != 0 && f != 0 && p != 0 { (Some(std::mem::transmute(k)), Some(std::mem::transmute(f)), Some(std::mem::transmute(p))) } else { (None, None, None) };
    if get_key.is_none() {
        crate::log("rumble: user32's key functions were not found, so the mash keys are off (the pad still works)");
    }

    // the hooks, set now while nothing of the game runs
    let mut hooked = Vec::new();
    if !names.is_empty() {
        match crate::detour(base + l.rva_wheel, wheel_hook as *const () as usize) {
            Ok(t) => {
                *(&raw mut T_WHEEL) = t;
                hooked.push(match l.rva_wheel { 0x7bb9b0 => "wheel update 0x7bb9b0", 0x28e9b0 => "wheel update 0x28e9b0", _ => "wheel update 0x2ab030" });
                if l.rva_pack == 0 {
                    crate::log("rumble: no pack hook on this build; the world is found from the wheels alone");
                } else {
                    match crate::detour(base + l.rva_pack, pack_hook as *const () as usize) {
                        Ok(t) => {
                            *(&raw mut T_PACK) = t;
                            hooked.push("pack 0xb400c0");
                        }
                        Err(e) => crate::log(&format!("rumble: pack hook not installed ({e}); the world is found from the wheels alone")),
                    }
                }
            }
            Err(e) => crate::log(&format!("rumble: wheel hook not installed ({e}); the compactors are left as their files have them")),
        }
    }
    if audio_hooks {
        match crate::detour(base + RVA_PUT, put_hook as *const () as usize) {
            Ok(t) => {
                *(&raw mut T_PUT) = t;
                hooked.push("sound tap 0xedd560");
            }
            Err(e) => crate::log(&format!("rumble: sound tap not installed ({e}); rumble = \"all\" will stay still")),
        }
        match crate::detour(base + RVA_MIX, mix_hook as *const () as usize) {
            Ok(t) => {
                *(&raw mut T_MIX) = t;
                hooked.push("mixer 0x4c7400");
            }
            Err(e) => crate::log(&format!("rumble: mixer hook not installed ({e}); rumble = \"work\" will only follow the implement controls")),
        }
    }
    if let Ok(mut a) = AUDIO.lock() {
        (a.low_hz, a.mid_hz, a.mid_q) = (cfg.low_hz, cfg.mid_hz, cfg.mid_q);
    }

    let mode = match cfg.mode {
        Mode::Off => "off",
        Mode::Work => "work",
        Mode::All => "all",
    };
    let mode = if l.pad { mode } else { "off (always off on this build)" };
    let status = format!("rumble: compactors {}; hooks: {}; materials {}, [soil] {}; {xname}; pad rumble {mode}; {conf_from}. Not yet tested in the game.",
                         if names.is_empty() { "none".to_string() } else { names.join(", ") },
                         if hooked.is_empty() { "none".to_string() } else { hooked.join(", ") },
                         mats.as_ref().map_or("not read".to_string(), |m| m.len().to_string()), if soil.is_some() { "read" } else { "not read" });
    let mut rt = Rt {
        cfg, conf_path, conf_time, audio_hooks, mats, mat_names: if lay().by_name { pack_names() } else { Vec::new() }, ground_rows: Vec::new(), soil, mach,
        soil_on: false, vib_prev: false, vib_pulse: 0.0, vib_latched: false, vib_held: 0.0, last_use: 0.0,
        ground_base: 0, ground_swell: 1.0, ground_refused: false,
        x_get, x_set, get_key, get_fg, get_win_pid, pads: Vec::new(), work: Work::default(),
        cur_low: 0.0, cur_mid: 0.0, env_low: 0.0, env_mid: 0.0, out_l: 0.0, out_r: 0.0, sent_l: -1, sent_r: -1,
        last_tick: 0.0, last_scan: 0.0, last_conf: now_ms(), last_stat: 0.0, last_fail: 0.0,
    };
    let spawned = std::thread::Builder::new().name("dirttown rumble".into()).spawn(move || {
        while !STOP.load(Relaxed) {
            rt.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    if let Err(e) = spawned {
        return format!("{status} BUT the rumble thread did not start ({e}): drum pressures, mash and pad are all off");
    }
    status
}

/// Stills every pad and ends the rumble thread's loop. Nothing calls it yet: lib.rs would, from DllMain's detach.
#[allow(dead_code)]
pub unsafe fn stop() {
    STOP.store(true, Relaxed);
    let s = X_SET.load(Relaxed);
    if s != 0 {
        let set: XSet = std::mem::transmute(s);
        let still = [0u16; 2];
        for i in 0..4 {
            set(i, &still);
        }
    }
}
