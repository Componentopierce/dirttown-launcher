//! dt_breaker.dll: the hydraulic hammers of Dirt Town Demo break boulders, with sound and dust. Build 26690600 only.
//! 2026-11-24.
//!
//! Loaded by a small stub that tools/patch_breaker.py writes into dirttown.exe: the call the tick makes to the bore
//! update (0x140BA9B5E) goes to the stub, which calls LoadLibraryA("dt_breaker.dll") and goes on to the bore update.
//! On load this DLL checks that call, writes a jump to `tick` into the thunk beside the stub and points the call at
//! the thunk, so from the next tick on the game calls `tick` and the stub is not run again. If anything is not as
//! expected it changes nothing (the stub then asks for the DLL again every tick, which only costs time).
//!
//! Every tick, for each excavator (deque at [world+0xC778], 0xE80 bytes each: +0xAE0 config, +0xC00 base position,
//! +0xDC0 tool tip, f64[3] both):
//!   - how fast its tool tip moves about its base gives the hydraulic sound's `flow` (boom, stick, bucket and swing
//!     all move the tip; driving does not);
//!   - if its config has a hammer strike_lip z (LIPS): the rock the tip is deepest in gives `pressure` (0 at the
//!     rock's skin, 1 well inside). While there is pressure the hammer sounds, and every 16 to 36 ticks (sooner the
//!     harder it is pressed) the blast of the game is called on that rock with a small radius and little throw, a few
//!     dust puffs are put into the game's puff list, and a rock under GRAVEL_UNDER m3 is laid as gravel, since the
//!     blast leaves nothing of it. The [blast] numbers it changes are put back 12 ticks later.
//! Sound is made here, not by the game: a thread writes 44.1 kHz mono to the default device (winmm waveOut).
//!   hammer: blows at 10 to 14 a second (the user's reference recording has 12.9), each one the sample
//!           dt_breaker.wav (a single blow, beside the DLL) played a little faster and louder the more pressure;
//!   hydraulics: a pump tone that rises with flow (95 to 165 Hz and three overtones) and a band of hiss.
//!   Both are as loud wherever the camera is, and the game's volume sliders do not reach them.
//! Addresses (rva): bore update 0x96AD60, blast 0x9658F0 (world, f64[4], f32 radius), body position 0x805D30
//! (out, world+0x2AE0, id), fines 0x956900 (world, x, z, radius, f64 m3, material, 1e30), material index 0x2260
//! (world+0x15B0, std::string), aligned new 0x145E490 / delete 0x145E3C0. World: tick i32 +0xF804, rocks
//! +0xC5B8/+0xC5C0 (704 bytes), puffs vector +0xF738 (0x60 bytes each, layout in loader/src/smoke.rs), [blast] f32
//! from +0x3AE8.
//! Seen in game 2026-11-24: the DLL loads and the game runs (first version, no sound). The breaking was seen with the
//! Frida agent this copies. NOT seen: this version's sound, dust, gravel, pressure timing.
#![allow(clippy::missing_safety_doc)]
#![allow(static_mut_refs)]
mod autostart;
mod blower;
mod coupler;
mod dynamite;
mod guard;
mod heli;
mod heli_fx;
mod jet;
mod jet_fx;
mod logging;
mod net;
mod rotor;
mod scraper;
mod simple;
mod tank;
mod tank_fx;
mod vditch;
mod water;
mod wings;
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleA(name: *const u8) -> *mut u8;
    fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: isize, addr: *const c_void, size: usize) -> i32;
    fn GetModuleFileNameA(module: *mut c_void, name: *mut u8, size: u32) -> u32;
    fn GetTickCount() -> u32;
    fn Sleep(ms: u32);
}

#[repr(C)]
struct WaveFormat {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_per_sec: u32,
    block: u16,
    bits: u16,
    extra: u16,
}

#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    len: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: usize,
}

#[link(name = "winmm")]
extern "system" {
    fn waveOutOpen(out: *mut isize, device: u32, format: *const WaveFormat, callback: usize, instance: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(out: isize, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutWrite(out: isize, hdr: *mut WaveHdr, size: u32) -> u32;
}

const HOOK: usize = 0xBA9B5E; // e8 rel32: the call to the bore update
const BORE: usize = 0x96AD60;
const STUB: usize = 0x146D2B0; // the stub in the exe; its thunk is THUNK bytes in
const THUNK: usize = 0x40;
const LIPS: [f32; 2] = [2.716, 1.499]; // strike_lip z of sk480_hammer and kx080_hammer
const GRAVEL_UNDER: f64 = 0.03;
const RATE: f32 = 44100.0;
const HAMMER_GAIN: f32 = 0.30; // the user asked for the hit to be quieter (the first version played the clip at full level)
const HYDRAULIC_GAIN: f32 = 0.10;
const RELIEF_GAIN: f32 = 0.06;
const FLOW_FULL: f32 = 1.6; // m/s of tool tip about the base that counts as full flow

type Bore = unsafe extern "win64" fn(*mut u8);
type Blast = unsafe extern "win64" fn(*mut u8, *const f64, f32);
type BodyPos = unsafe extern "win64" fn(*mut f64, *mut u8, u32) -> *mut f64;
type Fines = unsafe extern "win64" fn(*mut u8, f32, f32, f32, f64, i32, f32);
type MatIndex = unsafe extern "win64" fn(*mut u8, *const StdString) -> i32;

#[repr(C)]
struct StdString {
    ptr: *const u8,
    len: usize,
    buf: [u8; 16],
}

static mut BASE: usize = 0;
static mut WAV: [u8; 300] = [0; 300]; // the DLL's own path with .wav for .dll
static mut SAVED: [f32; 4] = [0.0; 4];
static mut SAVED_AT: i32 = i32::MIN;
static mut LAST_HIT: i32 = i32::MIN / 2;
static mut PREV: [[f64; 3]; 32] = [[0.0; 3]; 32]; // tool tip about the base, last tick, by place in the deque
static mut SEED: u32 = 0x2545_F491;
static mut AUDIO_UP: bool = false;
// tick -> sound thread
static PRESSURE: AtomicU32 = AtomicU32::new(0); // f32 bits, 0..1
static FLOW: AtomicU32 = AtomicU32::new(0); // f32 bits, 0..1
static STAMP: AtomicU32 = AtomicU32::new(0); // GetTickCount of the last tick
static RELIEF: AtomicU32 = AtomicU32::new(0); // f32 bits, 0..1: the relief valve open
static BREAKS: AtomicU32 = AtomicU32::new(0); // rocks split so far
static BREAK_SIZE: AtomicU32 = AtomicU32::new(0); // f32 bits: half extent of the last one
// coupler -> sound thread (breaker/src/coupler.rs, 2026-11-29): clunks to play one after another, a release hiss, gain
pub(crate) static COUPLE_CLUNKS: AtomicU32 = AtomicU32::new(0);
pub(crate) static COUPLE_HISS: AtomicU32 = AtomicU32::new(0); // bumped once per release
pub(crate) static COUPLE_GAIN: AtomicU32 = AtomicU32::new(0); // f32 bits
static mut DAMAGE: [(u32, f32, i32); 48] = [(0, 0.0, i32::MIN / 2); 48]; // body id, seconds of work, last tick
static mut FLOW_WAS: [f32; 3] = [0.0; 3];
static mut RELIEF_UNTIL: i32 = i32::MIN / 2;
const TOUGH: f32 = 6.0; // seconds of full pressure a 1 m3 rock stands
const MIN_PRESS: f32 = 0.25;

unsafe fn rd<T: Copy>(p: *const u8, off: usize) -> T {
    core::ptr::read_unaligned(p.add(off) as *const T)
}

unsafe fn wr<T>(p: *mut u8, off: usize, v: T) {
    core::ptr::write_unaligned(p.add(off) as *mut T, v)
}

unsafe fn rnd() -> f32 {
    SEED ^= SEED << 13;
    SEED ^= SEED >> 17;
    SEED ^= SEED << 5;
    (SEED >> 8) as f32 / 16_777_216.0
}

/// One dust puff into the list the game draws (loader/src/smoke.rs has the layout and the same growing).
unsafe fn push_puff(w: *mut u8, puff: &[u8; 0x60]) {
    let v = w.add(0xF738);
    let (begin, end, cap): (usize, usize, usize) = (rd(v, 0), rd(v, 8), rd(v, 16));
    if end + 0x60 > cap {
        let n = (end - begin) / 0x60;
        if n > 12000 {
            return;
        }
        let new_n = (n * 2).max(256);
        let alloc: unsafe extern "win64" fn(usize, usize) -> usize = core::mem::transmute(BASE + 0x145E490);
        let free: unsafe extern "win64" fn(usize, usize, usize) = core::mem::transmute(BASE + 0x145E3C0);
        let nb = alloc(new_n * 0x60, 0x20);
        if nb == 0 {
            return;
        }
        if n > 0 {
            core::ptr::copy_nonoverlapping(begin as *const u8, nb as *mut u8, n * 0x60);
        }
        if begin != 0 {
            free(begin, cap - begin, 0x20);
        }
        wr(v, 0, nb);
        wr(v, 8, nb + n * 0x60);
        wr(v, 16, nb + new_n * 0x60);
    }
    let end: usize = rd(v, 8);
    core::ptr::copy_nonoverlapping(puff.as_ptr(), end as *mut u8, 0x60);
    wr(v, 8, end + 0x60);
}

/// Work done on a rock so far, by body id; adds `gain` (seconds of full pressure). A rock left alone for 30 s heals.
unsafe fn damage(id: u32, gain: f32, t: i32) -> f32 {
    let mut slot = 0usize;
    for (k, d) in DAMAGE.iter().enumerate() {
        if d.0 == id && t.wrapping_sub(d.2) < 1800 {
            slot = k;
            break;
        }
        if d.2 < DAMAGE[slot].2 {
            slot = k; // the one longest untouched
        }
    }
    if DAMAGE[slot].0 != id || t.wrapping_sub(DAMAGE[slot].2) >= 1800 {
        DAMAGE[slot] = (id, 0.0, t);
    }
    DAMAGE[slot].1 = (DAMAGE[slot].1 + gain).max(0.0);
    DAMAGE[slot].2 = t;
    DAMAGE[slot].1
}

unsafe fn dust(w: *mut u8, at: [f64; 3], h: f32, count: usize) {
    for _ in 0..count {
        let mut p = [0u8; 0x60];
        let b = p.as_mut_ptr();
        let a = rnd() * 6.283;
        let s = 0.5 + rnd() * 1.1;
        wr(b, 0x00, [at[0] + (rnd() as f64 - 0.5) * 0.2, at[1] + 0.1, at[2] + (rnd() as f64 - 0.5) * 0.2, 0.0f64]);
        wr(b, 0x20, [a.cos() * s, 0.5 + rnd() * 0.8, a.sin() * s, 0.0f32]);
        wr(b, 0x30, 0.0f32); // age
        wr(b, 0x34, 1.1 + rnd() * 0.9); // life, s
        wr(b, 0x38, 0.18 + 0.25 * h.min(1.2)); // size, m
        wr(b, 0x3C, [0.62f32, 0.58, 0.52]); // stone dust
        wr(b, 0x48, 0.25f32); // lift
        wr(b, 0x4C, 0.7f32); // growth a second
        wr(b, 0x50, 0.45f32); // alpha
        push_puff(w, &p);
    }
}

/// The rock the tip is deepest in: (record, live position, largest half extent, pressure 0..1].
unsafe fn deepest(w: *mut u8, tip: [f64; 3]) -> Option<(*mut u8, [f64; 4], f32, f32)> {
    let body_pos: BodyPos = core::mem::transmute(BASE + 0x805D30);
    let mut r: *mut u8 = rd(w, 0xC5B8);
    let end: *mut u8 = rd(w, 0xC5C0);
    let mut best: Option<(*mut u8, [f64; 4], f32, f32)> = None;
    let mut p = [0.0f64; 4];
    while (r as usize) < (end as usize) {
        body_pos(p.as_mut_ptr(), w.add(0x2AE0), rd::<u32>(r, 0));
        let h = rd::<f32>(r, 0x10).max(rd::<f32>(r, 0x14)).max(rd::<f32>(r, 0x18));
        let reach = h * 0.9 + 0.12;
        let d = (((p[0] - tip[0]).powi(2) + (p[1] - tip[1]).powi(2) + (p[2] - tip[2]).powi(2)).sqrt()) as f32;
        if d <= reach {
            let press = ((reach - d) / reach * 2.5).clamp(0.12, 1.0);
            if best.as_ref().map_or(true, |b| press > b.3) {
                best = Some((r, p, h, press));
            }
        }
        r = r.add(704);
    }
    best
}

unsafe fn strike(w: *mut u8, r: *mut u8, mut p: [f64; 4], h: f32) {
    let vol: f64 = rd(r, 0x20);
    if SAVED_AT == i32::MIN {
        SAVED = [rd(w, 0x3AEC), rd(w, 0x3AF0), rd(w, 0x3AF4), rd(w, 0x3AF8)];
    }
    SAVED_AT = rd(w, 0xF804);
    wr(w, 0x3AEC, 0.6f32); // throw_speed
    wr(w, 0x3AF4, 0.003f32); // min_volume
    wr(w, 0x3AF8, ((vol * 0.5) as f32).max(0.004)); // piece_volume: a rock splits in two or three
    p[3] = 0.0;
    let blast: Blast = core::mem::transmute(BASE + 0x9658F0);
    blast(w, p.as_ptr(), (h * 0.6).max(0.15)); // the record at `r` may be gone after this
    dust(w, [p[0], p[1], p[2]], h, 10);
    if vol < GRAVEL_UNDER {
        let mut s = StdString { ptr: core::ptr::null(), len: 6, buf: *b"gravel\0\0\0\0\0\0\0\0\0\0" };
        s.ptr = s.buf.as_ptr();
        let mat_index: MatIndex = core::mem::transmute(BASE + 0x2260);
        let m = mat_index(w.add(0x15B0), &s);
        if m >= 0 {
            let fines: Fines = core::mem::transmute(BASE + 0x956900);
            fines(w, p[0] as f32, p[2] as f32, h.max(0.3), vol, m, 1.0e30);
        }
    }
}

unsafe fn work(w: *mut u8) {
    let t: i32 = rd(w, 0xF804);
    if SAVED_AT != i32::MIN && t.wrapping_sub(SAVED_AT) >= 12 {
        wr(w, 0x3AEC, SAVED[0]);
        wr(w, 0x3AF0, SAVED[1]);
        wr(w, 0x3AF4, SAVED[2]);
        wr(w, 0x3AF8, SAVED[3]);
        SAVED_AT = i32::MIN;
    }
    let (mut flow, mut pressure) = (0.0f32, 0.0f32);
    let d: *const u8 = rd(w, 0xC778);
    if !d.is_null() {
        // libstdc++ deque, one 0xE80 byte excavator a node
        let mut node: *const u8 = rd(d, 0x28);
        let last: *const u8 = rd(d, 0x48);
        let fin: *const u8 = rd(d, 0x30);
        let mut i = 0usize;
        while !node.is_null() && (node as usize) <= (last as usize) && i < 32 {
            let ex: *const u8 = rd(node, 0);
            node = node.add(8);
            if ex.is_null() || ex == fin {
                break;
            }
            let tip: [f64; 3] = [rd(ex, 0xDC0), rd(ex, 0xDC8), rd(ex, 0xDD0)];
            let rel = [tip[0] - rd::<f64>(ex, 0xC00), tip[1] - rd::<f64>(ex, 0xC08), tip[2] - rd::<f64>(ex, 0xC10)];
            let sp = (((rel[0] - PREV[i][0]).powi(2) + (rel[1] - PREV[i][1]).powi(2) + (rel[2] - PREV[i][2]).powi(2)).sqrt() * 60.0) as f32;
            PREV[i] = rel;
            i += 1;
            if sp < 30.0 {
                flow = flow.max((sp / FLOW_FULL).min(1.0)); // 30 m/s in a tick is a machine being placed, not moved
            }
            let cfg: *const u8 = rd(ex, 0xAE0);
            if cfg.is_null() {
                continue;
            }
            let lip: f32 = rd(cfg, 0x520);
            let marked = LIPS.iter().any(|v| (v - lip).abs() < 0.002);
            // the hammer: by the config's lip, or by the quick coupler (breaker/src/coupler.rs) when that is on
            let hammer = match coupler::tool(ex as usize) {
                Some(tool) => tool == coupler::HAMMER,
                None => marked,
            };
            if !hammer {
                continue;
            }
            if let Some((r, p, h, press)) = deepest(w, tip) {
                pressure = pressure.max(press);
                // A rock takes work to break (the user: "its too easy to break them"). Seconds of full pressure it
                // stands: TOUGH * m3^0.45 (0.03 m3 1.2 s, 0.2 m3 2.9 s, 1 m3 6 s, 4 m3 11 s). Light pressure does
                // little (the square of it) and under MIN_PRESS nothing: the hammer only rattles on the rock.
                let vol = rd::<f64>(r, 0x20) as f32;
                let need = TOUGH * vol.max(0.004).powf(0.45);
                let gain = if press < MIN_PRESS { 0.0 } else { press * press / 60.0 };
                let done = damage(rd::<u32>(r, 0), gain, t);
                if t % 14 == 0 && press >= MIN_PRESS {
                    dust(w, [p[0], p[1], p[2]], h * 0.5, 2); // chips while it works
                }
                if done >= need && t.wrapping_sub(LAST_HIT) >= 10 {
                    LAST_HIT = t;
                    damage(rd::<u32>(r, 0), -1.0e9, t);
                    strike(w, r, p, h);
                    if net::up() {
                        let k = net::index_of(w, ex as usize);
                        net::send(format!("{{\"t\":\"hammer\",\"m\":{k},\"x\":{:.2},\"y\":{:.2},\"z\":{:.2},\"h\":{:.2}}}", p[0], p[1], p[2], h));
                    }
                    BREAK_SIZE.store(h.to_bits(), Relaxed);
                    BREAKS.fetch_add(1, Relaxed);
                }
            }
        }
    }
    // relief valve: the hammer pushed hard against rock, or an arm that was moving stopped dead (end of a ram's
    // stroke or something in the way). ? There is no lever input read here, so a ram held against its stop in
    // silence is not heard.
    let mut relief = if pressure > 0.75 { (pressure - 0.75) * 4.0 } else { 0.0 };
    if FLOW_WAS[0] > 0.35 && flow < 0.04 {
        RELIEF_UNTIL = t.wrapping_add(22);
    }
    FLOW_WAS = [FLOW_WAS[1], FLOW_WAS[2], flow];
    if RELIEF_UNTIL.wrapping_sub(t) > 0 && RELIEF_UNTIL.wrapping_sub(t) <= 22 {
        relief = relief.max(0.8);
    }
    RELIEF.store(relief.to_bits(), Relaxed);
    PRESSURE.store(pressure.to_bits(), Relaxed);
    FLOW.store(flow.to_bits(), Relaxed);
    STAMP.store(GetTickCount(), Relaxed);
    if !AUDIO_UP {
        AUDIO_UP = true;
        std::thread::spawn(|| unsafe { sound() });
    }
}

/// 16 bit mono samples of the wav file beside the DLL as -1..1, or nothing.
unsafe fn load_wav() -> Vec<f32> {
    let n = WAV.iter().position(|&c| c == 0).unwrap_or(0);
    let path = match core::str::from_utf8(&WAV[..n]) {
        Ok(s) if n > 0 => s,
        _ => return Vec::new(),
    };
    let b = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return Vec::new(),
    };
    let mut o = 12;
    while o + 8 <= b.len() {
        let len = u32::from_le_bytes([b[o + 4], b[o + 5], b[o + 6], b[o + 7]]) as usize;
        if &b[o..o + 4] == b"data" {
            let end = (o + 8 + len).min(b.len());
            return b[o + 8..end].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
        }
        o += 8 + len + (len & 1);
    }
    Vec::new()
}

unsafe fn sound() {
    let hit = load_wav();
    let fmt = WaveFormat { tag: 1, channels: 1, rate: RATE as u32, bytes_per_sec: RATE as u32 * 2, block: 2, bits: 16, extra: 0 };
    let mut out = 0isize;
    if waveOutOpen(&mut out, 0xFFFF_FFFF, &fmt, 0, 0, 0) != 0 {
        return;
    }
    const N: usize = 1024; // 23 ms a buffer
    let mut bufs = [[0i16; N]; 4];
    let mut hdrs: [WaveHdr; 4] = core::mem::zeroed();
    for k in 0..4 {
        hdrs[k].data = bufs[k].as_mut_ptr() as *mut u8;
        hdrs[k].len = (N * 2) as u32;
        waveOutPrepareHeader(out, &mut hdrs[k], core::mem::size_of::<WaveHdr>() as u32);
        hdrs[k].flags |= 1; // WHDR_DONE: free to fill
    }
    let mut seed = 0x9E37_79B9u32;
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) as f32 / 8_388_608.0 - 1.0
    };
    let mut voices = [(0.0f32, 0.0f32, 0.0f32); 4]; // position in the sample, step, gain; gain 0 = free
    let (mut until_blow, mut flow_s, mut press_s) = (0.0f32, 0.0f32, 0.0f32);
    let (mut ph, mut lp1, mut lp2) = ([0.0f32; 4], 0.0f32, 0.0f32);
    // per blow: a low thump and a steel ring under the sample; per split rock: a crack and a boom; the relief valve
    let (mut thump, mut thump_ph, mut ring, mut r1, mut r2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut crack, mut crack_lp, mut boom, mut boom_ph, mut boom_f, mut breaks_seen) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 50.0f32, BREAKS.load(Relaxed));
    let (mut relief_s, mut rel_ph, mut rel_hp, mut vib) = (0.0f32, [0.0f32; 2], 0.0f32, 0.0f32);
    // the quick coupler: a pin pulled (hiss and a heavy clunk), then one short clunk per place of the new tool
    let (mut clunks_left, mut clunk_gap, mut clunk, mut clunk_ph, mut hiss, mut hiss_seen, mut hiss_lp) = (0u32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, COUPLE_HISS.load(Relaxed), 0.0f32);
    let ring_a = 2.0 * 0.9965 * (6.283_185f32 * 2350.0 / RATE).cos();
    let ring_b = 0.9965f32 * 0.9965;
    loop {
        let mut wrote = false;
        for k in 0..4 {
            if core::ptr::read_volatile(&hdrs[k].flags) & 1 == 0 {
                continue;
            }
            let fresh = GetTickCount().wrapping_sub(STAMP.load(Relaxed)) < 150; // the game is ticking
            let press = if fresh { f32::from_bits(PRESSURE.load(Relaxed)) } else { 0.0 };
            let flow = if fresh { f32::from_bits(FLOW.load(Relaxed)) } else { 0.0 };
            let relief = if fresh { f32::from_bits(RELIEF.load(Relaxed)) } else { 0.0 };
            let b = BREAKS.load(Relaxed);
            if b != breaks_seen {
                breaks_seen = b;
                let size = f32::from_bits(BREAK_SIZE.load(Relaxed)).clamp(0.1, 2.0);
                crack = 0.5 + 0.25 * size;
                boom = 0.35 + 0.3 * size;
                boom_f = 70.0 - 18.0 * size; // a bigger rock booms lower
            }
            clunks_left += COUPLE_CLUNKS.swap(0, Relaxed);
            let couple_gain = f32::from_bits(COUPLE_GAIN.load(Relaxed));
            let hb = COUPLE_HISS.load(Relaxed);
            if hb != hiss_seen {
                hiss_seen = hb;
                hiss = 1.0;
            }
            for s in bufs[k].iter_mut() {
                press_s += (press - press_s) * 0.002;
                flow_s += (flow - flow_s) * if flow > flow_s { 0.0006 } else { 0.00015 };
                let mut v = 0.0f32;
                // hammer
                if press > 0.0 && !hit.is_empty() {
                    until_blow -= 1.0;
                    if until_blow <= 0.0 {
                        until_blow = RATE / (10.0 + 4.0 * press_s) * (1.0 + 0.08 * noise());
                        if let Some(vc) = voices.iter_mut().find(|vc| vc.2 == 0.0) {
                            *vc = (0.0, (0.88 + 0.22 * press_s) * (1.0 + 0.04 * noise()), HAMMER_GAIN * (0.35 + 0.65 * press_s) * (1.0 + 0.15 * noise()));
                        }
                        thump = 0.55 + 0.45 * press_s;
                        thump_ph = 0.0;
                        ring = 0.3 + 0.7 * press_s;
                    }
                } else {
                    until_blow = 0.0;
                }
                if thump > 0.001 {
                    thump_ph += (48.0 + 40.0 * thump) / RATE; // drops from about 88 to 48 Hz as it dies
                    v += (thump_ph * 6.283_185).sin() * thump * thump * HAMMER_GAIN * 1.5;
                    thump *= 0.99945; // about 40 ms to half
                }
                if ring > 0.001 || r1.abs() > 1.0e-5 {
                    let y = ring_a * r1 - ring_b * r2 + noise() * ring * 0.012; // steel on rock: a ring near 2.3 kHz
                    r2 = r1;
                    r1 = y;
                    v += y * HAMMER_GAIN * 0.5;
                    ring *= 0.9985;
                }
                if crack > 0.001 {
                    let n = noise();
                    crack_lp += (n - crack_lp) * (0.04 + 0.5 * crack).min(0.9); // bright at first, then duller
                    v += crack_lp * crack * 0.5;
                    crack *= 0.99975; // about 60 ms to half, a tail of rubble
                }
                if boom > 0.001 {
                    boom_ph += boom_f / RATE;
                    if boom_ph >= 1.0 {
                        boom_ph -= 1.0;
                    }
                    v += (boom_ph * 6.283_185).sin() * boom * 0.6;
                    boom *= 0.99990;
                }
                relief_s += (relief - relief_s) * if relief > relief_s { 0.004 } else { 0.0008 };
                if relief_s > 0.004 {
                    vib += 23.0 / RATE;
                    if vib >= 1.0 {
                        vib -= 1.0;
                    }
                    let f = 1250.0 + 60.0 * (vib * 6.283_185).sin() - 250.0 * relief_s; // a squeal that sags as it opens
                    rel_ph[0] += f / RATE;
                    rel_ph[1] += f * 2.02 / RATE;
                    for q in rel_ph.iter_mut() {
                        if *q >= 1.0 {
                            *q -= 1.0;
                        }
                    }
                    let n = noise();
                    rel_hp += (n - rel_hp) * 0.45;
                    v += ((rel_ph[0] * 6.283_185).sin() * 0.5 + (rel_ph[1] * 6.283_185).sin() * 0.2 + (n - rel_hp) * 0.9) * RELIEF_GAIN * relief_s;
                }
                for vc in voices.iter_mut() {
                    if vc.2 != 0.0 {
                        let i = vc.0 as usize;
                        if i + 1 >= hit.len() {
                            vc.2 = 0.0;
                        } else {
                            let f = vc.0 - i as f32;
                            v += (hit[i] * (1.0 - f) + hit[i + 1] * f) * vc.2;
                            vc.0 += vc.1;
                        }
                    }
                }
                // coupler
                clunk_gap -= 1.0;
                if clunks_left > 0 && clunk_gap <= 0.0 {
                    clunks_left -= 1;
                    clunk = 1.0;
                    clunk_ph = 0.0;
                    clunk_gap = RATE * 0.16;
                }
                if clunk > 0.001 {
                    clunk_ph += (55.0 + 60.0 * clunk) / RATE;
                    v += ((clunk_ph * 6.283_185).sin() * clunk * clunk + noise() * clunk.powi(6) * 0.5) * couple_gain;
                    clunk *= 0.9993; // about 22 ms to half
                }
                if hiss > 0.001 {
                    let n = noise();
                    hiss_lp += (n - hiss_lp) * 0.35;
                    v += (n - hiss_lp) * hiss * couple_gain * 0.25;
                    hiss *= 0.99988; // about 0.13 s to half
                }
                // hydraulics
                if flow_s > 0.003 {
                    let f0 = 95.0 + 70.0 * flow_s;
                    let mut tone = 0.0f32;
                    for (j, (mult, amp)) in [(1.0f32, 0.50f32), (2.0, 0.28), (3.0, 0.16), (5.0, 0.08)].iter().enumerate() {
                        ph[j] += f0 * mult / RATE;
                        if ph[j] >= 1.0 {
                            ph[j] -= 1.0;
                        }
                        tone += (ph[j] * 6.283_185).sin() * amp;
                    }
                    let n = noise();
                    lp1 += (n - lp1) * 0.30; // about 2.5 kHz
                    lp2 += (n - lp2) * 0.05; // about 360 Hz
                    v += (tone * 0.7 + (lp1 - lp2) * 0.6) * HYDRAULIC_GAIN * flow_s.powf(0.7);
                }
                *s = (v / (1.0 + v.abs()) * 1.6 * 32767.0).clamp(-32767.0, 32767.0) as i16; // soft limit
            }
            hdrs[k].flags &= !1;
            waveOutWrite(out, &mut hdrs[k], core::mem::size_of::<WaveHdr>() as u32);
            wrote = true;
        }
        if !wrote {
            Sleep(4);
        }
    }
}

/// A rock broken by another player's hammer (dtserver event): this copy draws the dust and plays the break; the rock
/// itself breaks on the copy that owns the machine and reaches here by the game's own sync (?).
unsafe fn net_hammer(w: *mut u8, m: &str) {
    let at = [net::num(m, "x").unwrap_or(0.0), net::num(m, "y").unwrap_or(0.0), net::num(m, "z").unwrap_or(0.0)];
    let h = net::num(m, "h").unwrap_or(0.5) as f32;
    dust(w, at, h * 0.5, 6);
    BREAK_SIZE.store(h.to_bits(), Relaxed);
    BREAKS.fetch_add(1, Relaxed);
}

unsafe extern "win64" fn tick(w: *mut u8) {
    net::tick(w); // dtserver's event channel, breaker/src/net.rs (2026-11-29; off unless started with +host or +connect)
    guard::tick(w); // lost bodies (NaN, under the map) put back before the physics step, breaker/src/guard.rs (2026-12-01; off without dt_guard.toml)
    coupler::tick(w); // quick coupler: which tool each machine carries, breaker/src/coupler.rs (2026-11-29, not run in game; off without dt_coupler.toml)
    work(w);
    blower::tick(w as usize); // the snow blower, breaker/src/blower.rs (generated from loader/src/blower.rs; off without dt_blower.toml)
    wings::tick(w as usize); // the Leitwolf: wings, needles, hydraulic sound, tiller; breaker/src/wings.rs (generated; off without dt_wings.toml)
    scraper::tick(w); // the Cat 637K cuts and loads, breaker/src/scraper.rs (2026-11-25, not seen in game)
    dynamite::tick(w); // charges on F5, fuse, crater, shove; breaker/src/dynamite.rs (2026-11-29, not run in game; off without dt_dynamite.toml)
    jet::tick(w); // the F-16: F10 air spawn and seat, flight model, sonic boom; breaker/src/jet.rs (2026-12-01, not run in game; off without dt_jet.toml)
    heli::tick(w); // the Squad Huey flies; breaker/src/heli.rs (2026-12-01, not run in game; off without dt_heli.toml)
    tank::tick(w); // War Thunder's Abrams drives, turns its turret and fires; breaker/src/tank.rs (2026-12-01, not run in game; off without dt_tank.toml)
    logging::tick(w); // grapple saw heads and chippers, breaker/src/logging.rs (2026-12-01, not run in game; off without dt_logging.toml)
    simple::tick(w); // simple excavator controls (before rotor: it hands the tiltrotator its input), breaker/src/simple.rs (2026-12-02, not run in game; off without dt_simple.toml)
    rotor::tick(w); // tiltrotator on marked excavators, breaker/src/rotor.rs (2026-11-27, not seen in game; off without dt_rotor.toml)
    water::tick(w); // river foam that shows the current, water gauges, culvert pump; breaker/src/water.rs (2026-12-01; off without dt_water.toml)
    vditch::tick(w); // the V-ditch bucket's test pass, breaker/src/vditch.rs (2026-12-02, not run in game; off without dt_vditch.toml)
    let bore: Bore = core::mem::transmute(BASE + BORE);
    bore(w)
}

/// The folder this DLL was loaded from (set in DllMain). As a sideloader mod plug-in (mods\<id>\dt_breaker.dll) its
/// settings files lie there; on the exe-stub route they lie beside the exe, which is also the working folder.
static mut DLL_DIR: Option<std::path::PathBuf> = None;
/// A settings file: the one beside the DLL if it is there, else the one in the game's folder (2026-11-29).
pub fn cfg_path(name: &str) -> std::path::PathBuf {
    unsafe {
        if let Some(d) = DLL_DIR.as_ref() {
            let p = d.join(name);
            if p.is_file() {
                return p;
            }
        }
    }
    std::path::PathBuf::from(name)
}

unsafe fn install() {
    BASE = GetModuleHandleA(core::ptr::null()) as usize;
    let hook = (BASE + HOOK) as *mut u8;
    if *hook != 0xE8 {
        return;
    }
    let target = (BASE + HOOK + 5).wrapping_add(rd::<i32>(hook, 1) as isize as usize);
    if target != BASE + STUB && target != BASE + STUB + THUNK && target != BASE + BORE {
        // not the stub (the exe route), the sideloader's thunk, nor the stock call to the bore update (a sideloaded
        // game with no hammer mod leaves the call stock, 2026-11-29): another build or another patch
        return;
    }
    let thunk = (BASE + STUB + THUNK) as *mut u8;
    let mut old = 0u32;
    if VirtualProtect(thunk as *mut c_void, 16, 0x40, &mut old) == 0 {
        return;
    }
    wr(thunk, 0, [0xFFu8, 0x25, 0, 0, 0, 0]); // jmp [rip+0]
    wr(thunk, 6, tick as *const () as usize as u64);
    VirtualProtect(thunk as *mut c_void, 16, old, &mut old);
    if VirtualProtect(hook as *mut c_void, 5, 0x40, &mut old) == 0 {
        return;
    }
    wr(hook, 1, (STUB + THUNK) as i32 - (HOOK + 5) as i32);
    VirtualProtect(hook as *mut c_void, 5, old, &mut old);
    FlushInstructionCache(-1, core::ptr::null(), 0);
    blower::install(BASE); // the snow blower's settings, sounds and drum hook (off without dt_blower.toml)
    wings::install(BASE); // the Leitwolf's blade wings on their own keys, breaker/src/wings.rs (off without dt_wings.toml)
    autostart::install(BASE); // test switch: PLAY a named site from the main menu, one launch (off without dt_autostart.toml)
    vditch::install(BASE); // the V-ditch bucket's shape made a V, breaker/src/vditch.rs (2026-12-02, not run in game; off without dt_vditch.toml)
    simple::install(BASE); // simple excavator controls, breaker/src/simple.rs (2026-12-02, not run in game; off without dt_simple.toml)
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(module: *mut c_void, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == 1 {
        let n = GetModuleFileNameA(module, WAV.as_mut_ptr(), 290) as usize;
        if n > 0 && n < 290 {
            let full = std::path::PathBuf::from(String::from_utf8_lossy(&WAV[..n]).to_string());
            DLL_DIR = full.parent().map(|d| d.to_path_buf());
        }
        if n > 4 && n < 290 {
            WAV[n - 3] = b'w';
            WAV[n - 2] = b'a';
            WAV[n - 1] = b'v';
        } else {
            WAV[0] = 0;
        }
        install();
    }
    1
}
