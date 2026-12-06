//! Snow blower: a machine takes the lying snow away in front of it and throws it to one side.
//!
//! The game has no blower (its feeder only takes grains that fall into its hopper). Read statically 2026-11-25,
//! build 26690600 (README section "Snow blower: what the exe offers"); RVAs:
//!   World tick 0xba9a70(World*), 60 a second, the sim thread. Terrain field F = world + 0x1d78.
//!   Soil record, 32 bytes: +0 f32 base, +12 u32 materials (5 bits a layer in each byte, layer 0 the bottom),
//!   +16 four f32 thicknesses. key(out, F, cell, f32 height) 0x21e870, record(F, cell) 0x211960,
//!   put(F, key, record) 0x225ee0: what the game's own cuts store a changed record with.
//!   Lying snow is taken to be a layer of the material named "snow" in that record (inferred, not read: the first
//!   run's log line "blower: first cell" shows whether it is).
//!   Snow is baked into a chunk lazily: per chunk u32 events applied at *(F+0x608) and wanted at *(F+0x620);
//!   a chunk that is behind is left alone.
//!   World_DumpMaterial 0x956320(world, f32 x, f32 z, f32 radius, u32 material, f32 m3) spreads a volume over a disc.
//!   Grains_Spawn 0xcf6ea0(pool = world+0x2b38, f32 pos[3], f32 vel[3], u32 material) -> bool; a grain is 0.00125 m3.
//!   Machines: std::vector<Machine*> at world+0xe8c0; +0x4d8 f32 signed forward speed, +0x8bc u8 engine state
//!   (2 = running); virtuals: +0x28 config, +0x88 position(out f64[4], this), +0xa0 forward(out f32[4], this).
//!   Wheel loader (vtable 0x163cf20): the virtuals give the REAR body (transform cached at +0xc60); the front body's
//!   is at +0xc00: f32[4] right, up, forward at +0xc00, +0xc10, +0xc20, f64[4] position at +0xc40; steer angle f32 at +0xd70.
//! Each tick, for every machine whose mesh a [[blower]] row names: the cells in a box ahead of it lose their snow
//! layer; that volume goes out as grains from the chute (a share, capped a tick) and the rest is dumped on a disc at
//! the landing place every few ticks.
//! Settings: blower/blower.toml of a loaded mod. Without that file the module hooks nothing.
//! Written 2026-11-25. Whether it was seen working is in the README, not here.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

// Two builds (2026-12-04): each value starts as the demo's (build 26690600, so the demo runs as before) and init()
// swaps in the full game's (build 27140130, demo value in the comment) after checking the code at each full address.
static mut RVA_TICK: usize = 0xba9a70;      // full 0x10ea520
static mut RVA_KEY: usize = 0x21e870;       // full 0x72f490
static mut RVA_RECORD: usize = 0x211960;    // full 0x71f470
static mut RVA_PUT: usize = 0x225ee0;       // full 0x737520
static mut RVA_DUMP: usize = 0x956320;      // full 0xc9aa30   same code, same arguments
static mut RVA_SPAWN: usize = 0xcf6ea0;     // full 0x12e8be0  code-identical
static mut W_FIELD: usize = 0x1d78;         // full 0x3830
static mut W_NX: usize = 0x1db0;            // full 0x38cc
static mut W_NZ: usize = 0x1db4;            // full 0x38d0
static mut W_CPR: usize = 0x1db8;           // full 0x38d4
static mut W_CELL: usize = 0x1dc0;          // full 0x38dc
static mut W_OX: usize = 0x1dd0;            // full 0x38ec
static mut W_OZ: usize = 0x1dd4;            // full 0x38f0
static mut W_LOCK: usize = 0xee1a;          // full 0x157ea
static mut W_BUSY: usize = 0xeee0;          // full 0x158c8
static mut W_MATERIALS: usize = 0x15b0;     // full 0x3090
static mut W_MACHINES: usize = 0xe8c0;      // full 0x14c60
static mut W_GRAINS: usize = 0x2b38;        // full 0x4900   (the physics system moved 0x2ae0 -> 0x4890 beside it)
static mut F_APPLIED: usize = 0x608;        // full 0x818
static mut F_WANTED: usize = 0x620;         // full 0x830
static mut M_SPEED: usize = 0x4d8;          // full 0x66c
static mut M_STATE: usize = 0x8bc;          // full 0xa54
static mut M_RPM: usize = 0x8b8;            // full 0xa50
static mut VT_LOADER: usize = 0x163cf20;    // full 0x1cfdb20  the wheel loader class's vtable
static mut M_FRONT_FWD: usize = 0xc20;      // full 0xee0    f32[4] forward of the front body (rear: 0xc80, full 0xf40)
static mut M_LIFT: usize = 0xd74;           // full 0x1034   f32 lift angle of the arm, radians (steer +0xd70, tilt +0xd78; full +0x1030, +0x1038)
static mut M_FRONT_POS: usize = 0xc40;      // full 0xf00    f64[4] position of the front body (rear: 0xca0, full 0xf60)
static mut MAT_ROW: usize = 0x128;          // full 0x170
static mut VT_POSITION: usize = 0x88;       // full 0xb0     Machine virtuals: config +0x28 in both
static mut VT_FORWARD: usize = 0xa0;        // full 0xf0
static mut MESH_SCAN: usize = 0xc00;        // full 0x1800 ? the configs grew; how far mesh_stem looks for the ".mesh" string

/// The full game's values (build 27140130), after checking the code at each address this module calls or hooks.
/// crate::pick(public build 27140130, staging build 27184849); staging values found 2026-12-06
/// (D:\dt_port_work\staging\reports\E.md), ported, not run.
unsafe fn full_values(base: usize) -> Result<(), String> {
    for (name, rva, hex) in [
        ("world tick", crate::pick(0x10ea520, 0x1148740), crate::pick("4157415641554154555756534881ec98060000c5f811b424", "4157415641554154555756534881eca8060000c5f811b424")),
        ("key", crate::pick(0x72f490, 0x760210), crate::pick("5756534883ec304989ca4489c04889d131d2f7b19c000000", "5756534883ec304989ca4489c04889d131d2f7b19c000000")),
        ("record", crate::pick(0x71f470, 0x750230), crate::pick("5756534c8b891808000089d04189d031d2f7b19c000000c1", "5756534c8b891808000089d04189d031d2f7b19c000000c1")),
        ("put", crate::pick(0x737520, 0x7683e0), crate::pick("41565756534883ec488b7a04448b0a4889cb85ff0f888601", "41565756534883ec488b7a04448b0a4889cb85ff0f888601")),
        ("dump", crate::pick(0xc9aa30, 0xce66f0), crate::pick("4157415641554154555756534881ec18010000c5f811b424", "4157415641554154555756534881ec18010000c5f811b424")),
        ("grain spawn", crate::pick(0x12e8be0, 0x135bc20), crate::pick("4157415641554154555756534881ec880000000f11742450", "4157415641554154555756534881ec880000000f11742450")),
        ("instance emitter", crate::pick(0x26c300, 0x2888c0), crate::pick("4157415641554154555756534881eca8010000c5f811b424", "4157415641554154555756534881ecb8010000c5f811b424")),
        ("node index", crate::pick(0x752240, 0x783bc0), crate::pick("4154555756534883ec20488b19488b69084989d44829dd74", "4154555756534883ec20488b19488b69084989d44829dd74")),
    ] {
        if !crate::settle::code_is(base, rva, hex) {
            return Err(format!("the code at {rva:#x} ({name}) is not what was read in build {}", crate::build()));
        }
    }
    RVA_TICK = crate::pick(0x10ea520, 0x1148740);
    RVA_KEY = crate::pick(0x72f490, 0x760210);
    RVA_RECORD = crate::pick(0x71f470, 0x750230);
    RVA_PUT = crate::pick(0x737520, 0x7683e0);
    RVA_DUMP = crate::pick(0xc9aa30, 0xce66f0);
    RVA_SPAWN = crate::pick(0x12e8be0, 0x135bc20);
    RVA_EMIT = crate::pick(0x26c300, 0x2888c0);
    RVA_NODE_INDEX = crate::pick(0x752240, 0x783bc0);
    W_FIELD = crate::pick(0x3830, 0x3850);
    W_NX = crate::pick(0x38cc, 0x38ec);
    W_NZ = crate::pick(0x38d0, 0x38f0);
    W_CPR = crate::pick(0x38d4, 0x38f4);
    W_CELL = crate::pick(0x38dc, 0x38fc);
    W_OX = crate::pick(0x38ec, 0x390c);
    W_OZ = crate::pick(0x38f0, 0x3910);
    W_LOCK = crate::pick(0x157ea, 0x15a8a);
    W_BUSY = crate::pick(0x158c8, 0x15b68);
    W_MATERIALS = crate::pick(0x3090, 0x3090);
    W_MACHINES = crate::pick(0x14c60, 0x14ee0);
    W_GRAINS = crate::pick(0x4900, 0x4930);
    F_APPLIED = crate::pick(0x818, 0x818);
    F_WANTED = crate::pick(0x830, 0x830);
    M_SPEED = crate::pick(0x66c, 0x68c);
    M_STATE = crate::pick(0xa54, 0xa80);
    M_RPM = crate::pick(0xa50, 0xa7c);
    VT_LOADER = crate::pick(0x1cfdb20, 0x1d7f020);
    M_FRONT_FWD = crate::pick(0xee0, 0xf00);
    M_LIFT = crate::pick(0x1034, 0x1054);
    M_FRONT_POS = crate::pick(0xf00, 0xf20);
    MAT_ROW = crate::pick(0x170, 0x170);
    VT_POSITION = crate::pick(0xb0, 0xb0);
    VT_FORWARD = crate::pick(0xf0, 0xf0);
    MESH_SCAN = crate::pick(0x1800, 0x1800);
    M_RIG = crate::pick(0x588, 0x588);
    Ok(())
}
const GRAIN_M3: f64 = 0.00125;

#[link(name = "kernel32")]
extern "system" {
    fn ReadProcessMemory(process: isize, addr: *const c_void, buf: *mut c_void, len: usize, read: *mut usize) -> i32;
}
unsafe fn peek_into(addr: usize, buf: &mut [u8]) -> bool {
    let mut n = 0usize;
    addr >= 0x10000 && ReadProcessMemory(-1, addr as *const c_void, buf.as_mut_ptr() as *mut c_void, buf.len(), &mut n) != 0 && n == buf.len()
}
unsafe fn peek<T: Copy>(addr: usize) -> Option<T> {
    let mut v = std::mem::MaybeUninit::<T>::uninit();
    let mut n = 0usize;
    if addr < 0x10000 || ReadProcessMemory(-1, addr as *const c_void, v.as_mut_ptr() as *mut c_void, std::mem::size_of::<T>(), &mut n) == 0 || n != std::mem::size_of::<T>() {
        return None;
    }
    Some(v.assume_init())
}

#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct Row {
    /// the machine's mesh file without ".mesh" (a stock machine: its class name, as far as the config still holds one)
    mesh: String,
    /// the intake: this wide, from `ahead_m` to `ahead_m + depth_m` in front of the machine's origin
    width_m: f32,
    ahead_m: f32,
    depth_m: f32,
    /// snow left lying under the intake
    leave_m: f32,
    /// "left" or "right"
    side: String,
    /// how far to the side the snow lands, and how far ahead of the machine's origin
    throw_m: f32,
    throw_ahead_m: f32,
    /// radius of the disc the snow is dumped on
    spread_m: f32,
    /// the chute's mouth in the machine's frame: left, up, forward
    chute: [f32; 3],
    /// seconds a grain flies
    flight_s: f32,
    /// true: chute[1] is the height above the ground under the chute (the machine's origin sits about a metre up)
    chute_from_ground: bool,
    /// how far around the landing place the grains scatter (the dumped rest uses spread_m)
    grain_spread_m: f32,
    /// a wheel loader bends in the middle and the blower rides on its FRONT body: with this above 0 the front body's
    /// pose is used, and this is how far its origin lies ahead of the rear axle (the mesh's `front` node), taken off
    /// every forward distance above, which stay measured from the rear axle
    front_origin_m: f32,
    /// The lift arm (wheel loader, front body's frame). With arm_m above 0 the blower rides on the arm's end: the arm's
    /// pin [up, forward] from the front body's origin, its length, and the lift angle the game keeps (radians at
    /// machine+0xd74, times lift_sign) give the coupler's place. coupler_work_m is the coupler's forward distance the
    /// distances above were written for (blower on the ground); the difference is added to them. mouth_drop_m is how
    /// far the blower's foot hangs under the coupler. Raised more than lift_stop_m off the ground it takes nothing.
    arm_m: f32,
    arm_pin: [f32; 2],
    lift_sign: f32,
    coupler_work_m: f32,
    mouth_drop_m: f32,
    lift_stop_m: f32,
    /// The drum: with spin_rpm not 0 the mesh node `plow_ram_rod_l` (which the blower's builder gives the drum's
    /// geometry, its origin on the drum's axis) turns about its own left-right axis while the blower stands ready.
    spin_rpm: f32,
}
impl Default for Row {
    fn default() -> Self {
        Row { mesh: String::new(), width_m: 3.0, ahead_m: 3.0, depth_m: 0.75, leave_m: 0.02, side: "right".into(), throw_m: 12.0, throw_ahead_m: 2.0,
              spread_m: 2.5, chute: [0.0, 2.6, 2.5], flight_s: 1.3, chute_from_ground: false, grain_spread_m: 1.0, front_origin_m: 0.0,
              arm_m: 0.0, arm_pin: [1.0, 0.0], lift_sign: 1.0, coupler_work_m: 2.0, mouth_drop_m: 0.45, lift_stop_m: 0.35, spin_rpm: 0.0 }
    }
}
#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct Settings {
    enabled: bool,
    /// the blower only works while the machine moves forward at least this fast (m/s)
    min_speed: f32,
    /// and only with its engine running
    need_engine: bool,
    /// share of the snow that flies as grains (the rest is dumped where it would land)
    grain_share: f64,
    /// grains a tick at most, each 1.25 litres
    max_grains_tick: u32,
    /// ticks between two dumps
    dump_every: u64,
    /// seconds between two status lines in the log while a blower works (0 none)
    say_every_s: f64,
    /// two looping WAVs (16 bit mono 44.1 kHz, a mod's files): the machine running, and the snow going through the
    /// tower; either may be empty. volume 0..1 scales both.
    sound_run: String,
    sound_snow: String,
    volume: f32,
    blower: Vec<Row>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: true, min_speed: 0.2, need_engine: true, grain_share: 0.15, max_grains_tick: 12, dump_every: 6, say_every_s: 5.0, sound_run: String::new(), sound_snow: String::new(), volume: 0.25, blower: vec![] }
    }
}

#[derive(Default)]
struct Per {
    row: Option<usize>,
    asked: bool,
    pending_m3: f64,
    land: [f32; 2],
}
struct State {
    cfg: Settings,
    world: usize,
    ticks: u64,
    world_ticks: u64,
    snow: u32,
    per: HashMap<usize, Per>,
    first_said: bool,
    failed: bool,
    taken_m3: f64,
    dumped_m3: f64,
    grains: u64,
    refused: u64,
    cells_cut: u64,
    stale: u64,
    busy: u64,
    said_at: u64,
    seed: u64,
    lift_deg: f32,
    raised_m: f32,
}

static ST: Mutex<Option<State>> = Mutex::new(None);

/// The quick coupler of dt_breaker.dll (breaker/src/coupler.rs, 2026-11-29) says per machine whether it carries the
/// blower now: (machine, true) blows with the row of its mesh, or the first row if no row names its mesh; (machine,
/// false) does not blow. A machine not listed goes by its mesh as before. Nothing in the loader crate sets this.
static COUPLED: Mutex<Vec<(usize, bool)>> = Mutex::new(Vec::new());

/// For the coupler: `on` Some(true) / Some(false) as above, None = back to going by the mesh.
pub fn couple(machine: usize, on: Option<bool>) {
    if let Ok(mut c) = COUPLED.lock() {
        c.retain(|x| x.0 != machine);
        if let Some(v) = on {
            c.push((machine, v));
        }
    }
}

/// For the coupler: (the blower is on: settings read, enabled, at least one row; a row names `mesh`).
pub fn offers(mesh: &str) -> (bool, bool) {
    let Ok(g) = ST.try_lock() else { return (false, false) };
    match g.as_ref() {
        Some(s) if s.cfg.enabled && !s.cfg.blower.is_empty() && !s.failed => (true, s.cfg.blower.iter().any(|r| r.mesh == mesh)),
        _ => (false, false),
    }
}

/// GetTickCount64 of the last tick in which a blower took snow; the sound thread plays while this is fresh
static LAST_WORK_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// GetTickCount64 of the last tick in which a blower stood ready (engine running, foot down), whether or not it took snow
static LAST_ON_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// snow taken since the sound thread last looked, in millilitres
static TOOK_ML: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// the working blower's engine speed, rpm
static RPM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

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
    fn waveOutPrepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutWrite(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}
const WHDR_DONE: u32 = 1;
const SR: f64 = 44100.0;
const BUF: usize = 1764; // 40 ms

/// The samples of a 16 bit mono WAV, as -1..1.
fn wav_samples(w: &[u8]) -> Option<Vec<f32>> {
    if w.len() < 44 || &w[0..4] != b"RIFF" || &w[8..12] != b"WAVE" {
        return None;
    }
    let mut o = 12;
    while o + 8 <= w.len() {
        let n = u32::from_le_bytes([w[o + 4], w[o + 5], w[o + 6], w[o + 7]]) as usize;
        if &w[o..o + 4] == b"data" {
            let d = &w[o + 8..(o + 8 + n).min(w.len())];
            return Some(d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect());
        }
        o += 8 + n + (n & 1);
    }
    None
}

/// The blower's sound, mixed live on its own thread and played through winmm's waveOut (beside the game's mix: not
/// placed in space). Two loops of different lengths: `run` (the machine: impeller and drum) while a blower stands ready,
/// its pitch following the engine; `snow` (the rush through the tower) as loud and as high as the snow going through
/// it. Both fade in and out, wander a little in level and pitch so no two passes of a loop sound the same, and fall
/// silent 0.3 s after the last tick (a paused game).
fn sound_thread(run: Vec<f32>, snow: Vec<f32>, volume: f32) {
    std::thread::spawn(move || unsafe {
        let fmt = WaveFormat { tag: 1, channels: 1, rate: SR as u32, bytes_per_sec: SR as u32 * 2, block: 2, bits: 16, extra: 0 };
        let mut h: isize = 0;
        if waveOutOpen(&mut h, 0xFFFF_FFFF, &fmt, 0, 0, 0) != 0 {
            crate::log("blower: sound off, waveOutOpen failed");
            return;
        }
        let mut bufs: Vec<Vec<i16>> = (0..4).map(|_| vec![0i16; BUF]).collect();
        let mut hdrs: Vec<WaveHdr> = bufs.iter_mut().map(|b| WaveHdr { data: b.as_mut_ptr() as *mut u8, len: (BUF * 2) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: std::ptr::null_mut(), reserved: 0 }).collect();
        let size = std::mem::size_of::<WaveHdr>() as u32;
        let mut queued = [false; 4];
        let (mut pa, mut pb) = (0f64, 0f64);
        let (mut ga, mut gb, mut ra, mut rb) = (0f32, 0f32, 1f32, 1f32);
        let (mut flow, mut seed) = (0f32, 0x2545F4914F6CDD1Du64);
        let (mut wob_a, mut wob_b, mut wob_r) = (0f32, 0f32, 0f32);
        let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; ((seed >> 40) as f32) / (1u64 << 24) as f32 - 0.5 };
        let sample = |v: &Vec<f32>, p: f64| -> f32 {
            if v.is_empty() { return 0.0; }
            let i = p as usize % v.len();
            let fr = (p - p.floor()) as f32;
            v[i] * (1.0 - fr) + v[(i + 1) % v.len()] * fr
        };
        loop {
            let Some(k) = (0..4).find(|&k| !queued[k] || hdrs[k].flags & WHDR_DONE != 0) else {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            };
            let now = GetTickCount64();
            let on = { let l = LAST_ON_MS.load(std::sync::atomic::Ordering::Relaxed); l != 0 && now.saturating_sub(l) < 300 };
            let work = { let l = LAST_WORK_MS.load(std::sync::atomic::Ordering::Relaxed); l != 0 && now.saturating_sub(l) < 300 };
            // snow through the tower in m3/s, eased
            let ml = TOOK_ML.swap(0, std::sync::atomic::Ordering::Relaxed) as f32;
            let inst = if on { ml / 1.0e6 / (BUF as f32 / SR as f32) } else { 0.0 };
            flow += (inst - flow) * 0.12;
            let rpm = RPM.load(std::sync::atomic::Ordering::Relaxed) as f32;
            let rev = ((rpm - 800.0) / 1400.0).clamp(0.0, 1.0);
            // slow wander, a random walk pulled back to 0
            wob_a = (wob_a + rnd() * 0.02) * 0.985;
            wob_b = (wob_b + rnd() * 0.03) * 0.985;
            wob_r = (wob_r + rnd() * 0.004) * 0.99;
            let load = (flow / 1.6).clamp(0.0, 1.0);
            let ta = if on { volume * (0.22 + 0.16 * rev + 0.10 * load) * (1.0 + wob_a) } else { 0.0 };
            let tb = if work { volume * (0.10 + 0.90 * load.powf(0.7)) * (1.0 + wob_b) } else { 0.0 };
            let tra = 0.78 + 0.40 * rev - 0.06 * load + wob_r;        // the impeller drags down a little under load
            let trb = 0.88 + 0.26 * load + wob_r * 2.0;
            let buf = &mut bufs[k];
            for i in 0..BUF {
                // per sample easing: about 0.15 s for level, 0.3 s for pitch
                ga += (ta - ga) * 0.00015;
                gb += (tb - gb) * 0.00015;
                ra += (tra - ra) * 0.00008;
                rb += (trb - rb) * 0.00008;
                let x = sample(&run, pa) * ga + sample(&snow, pb) * gb;
                pa += ra as f64;
                pb += rb as f64;
                buf[i] = (x.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            if !run.is_empty() { pa %= run.len() as f64; }
            if !snow.is_empty() { pb %= snow.len() as f64; }
            hdrs[k].flags = 0;
            waveOutPrepareHeader(h, &mut hdrs[k], size);
            waveOutWrite(h, &mut hdrs[k], size);
            queued[k] = true;
        }
    });
}
static mut T_TICK: usize = 0;
static mut T_EMIT: usize = 0;
/// Spinning drums, for the draw hook: a machine's rig (machine+0x438) and its drum's angle as f32 bits. Written by the
/// tick, read on whatever thread draws.
static SPIN_RIG: [std::sync::atomic::AtomicUsize; 4] = [const { std::sync::atomic::AtomicUsize::new(0) }; 4];
static SPIN_ANGLE: [std::sync::atomic::AtomicU32; 4] = [const { std::sync::atomic::AtomicU32::new(0) }; 4];
static mut RVA_EMIT: usize = 0x7a4900;       // full 0x26c300: the loader's instance emitter: takes the frame's node transforms (0x60 a node); same 7 arguments
static mut RVA_NODE_INDEX: usize = 0x235040; // full 0x752240: Nodes_IndexOfName(rig, char*) -> index or -1
static mut M_RIG: usize = 0x438;            // full 0x588

/// The game is about to turn a loader's posed nodes into draw instances: (cfg, rig, id, &{begin, end, cap} of the 0x60
/// byte node blocks (f32[4] X, Y, Z axes, 16 unused, f64[4] position), &visible bits, machine or a stand-in, out).
/// For a rig with a spinning drum the block of `plow_ram_rod_l` is replaced by the `plow` node's block, moved to the
/// node's own place in the mesh (rig node table: 0x50 a node, f32[4] position at +0x30) and turned about its X axis.
/// (The game had aimed that node at its ram barrel and stretched it; this build's node carries the drum instead.)
unsafe extern "system" fn h_emit(cfg: usize, rig: usize, id: u32, blocks: *const [usize; 3], bits: usize, machine: usize, out: usize) -> usize {
    use std::sync::atomic::Ordering::Relaxed;
    if rig != 0 {
        if let Some(k) = (0..4).find(|&k| SPIN_RIG[k].load(Relaxed) == rig) {
            let index: unsafe extern "system" fn(usize, *const u8) -> i32 = std::mem::transmute(BASE + RVA_NODE_INDEX);
            let (i, p) = (index(rig, b"plow_ram_rod_l\0".as_ptr()), index(rig, b"plow\0".as_ptr()));
            let (b0, b1) = ((*blocks)[0], (*blocks)[1]);
            let n = if b1 > b0 { (b1 - b0) / 0x60 } else { 0 };
            let nodes = *(rig as *const usize);
            if i >= 0 && p >= 0 && (i as usize) < n && (p as usize) < n && nodes != 0 {
                let a = f32::from_bits(SPIN_ANGLE[k].load(Relaxed));
                let src = (b0 + p as usize * 0x60) as *const f32;
                let (x, y, z) = ([*src, *src.add(1), *src.add(2)], [*src.add(4), *src.add(5), *src.add(6)], [*src.add(8), *src.add(9), *src.add(10)]);
                let pp = (b0 + p as usize * 0x60 + 0x40) as *const f64;
                let o = (nodes + i as usize * 0x50 + 0x30) as *const f32;
                let (ox, oy, oz) = (*o, *o.add(1), *o.add(2));
                if a.is_finite() && ox.is_finite() && oy.is_finite() && oz.is_finite() && x[0].is_finite() {
                    let (c, s) = (a.cos(), a.sin());
                    let dst = (b0 + i as usize * 0x60) as *mut f32;
                    for j in 0..3 {
                        *dst.add(j) = x[j];
                        *dst.add(4 + j) = y[j] * c + z[j] * s;
                        *dst.add(8 + j) = -y[j] * s + z[j] * c;
                    }
                    *dst.add(3) = 0.0; *dst.add(7) = 0.0; *dst.add(11) = 0.0;
                    let dp = (b0 + i as usize * 0x60 + 0x40) as *mut f64;
                    for j in 0..3 {
                        *dp.add(j) = *pp.add(j) + (x[j] * ox + y[j] * oy + z[j] * oz) as f64;
                    }
                }
            }
        }
    }
    let t: unsafe extern "system" fn(usize, usize, u32, *const [usize; 3], usize, usize, usize) -> usize = std::mem::transmute(T_EMIT);
    t(cfg, rig, id, blocks, bits, machine, out)
}
static mut BASE: usize = 0;

pub unsafe fn init(base: usize, tick_is_hooked: bool) -> String {
    let Some(text) = crate::data::game_file("blower/blower.toml") else {
        return "blower: off (no loaded mod carries blower/blower.toml)".to_string();
    };
    let cfg: Settings = match toml::from_str(&String::from_utf8_lossy(&text)) {
        Ok(c) => c,
        Err(e) => return format!("blower: off, blower/blower.toml does not parse ({})", e.to_string().lines().next().unwrap_or("")),
    };
    if !cfg.enabled || cfg.blower.is_empty() {
        return "blower: off (enabled = false or no [[blower]] row in blower/blower.toml)".to_string();
    }
    if crate::is_full(crate::build()) {
        if let Err(e) = full_values(base) {
            return format!("blower: off, {e}");
        }
    }
    BASE = base;
    let names: Vec<String> = cfg.blower.iter().map(|r| r.mesh.clone()).collect();
    let mut sound = "no sound".to_string();
    if !cfg.sound_run.is_empty() || !cfg.sound_snow.is_empty() {
        let load = |n: &str| if n.is_empty() { None } else { crate::data::game_file(n).and_then(|w| wav_samples(&w)) };
        let (run, snow) = (load(&cfg.sound_run), load(&cfg.sound_snow));
        sound = format!("sound: run {} ({:.1} s), snow {} ({:.1} s), volume {}", cfg.sound_run, run.as_ref().map_or(0.0, |v| v.len() as f64 / SR),
                        cfg.sound_snow, snow.as_ref().map_or(0.0, |v| v.len() as f64 / SR), cfg.volume);
        if run.is_some() || snow.is_some() {
            sound_thread(run.unwrap_or_default(), snow.unwrap_or_default(), cfg.volume.clamp(0.0, 1.0));
        }
    }
    if let Ok(mut g) = ST.lock() {
        *g = Some(State { cfg, world: 0, ticks: 0, world_ticks: 0, snow: u32::MAX, per: HashMap::new(), first_said: false, failed: false, taken_m3: 0.0,
                          dumped_m3: 0.0, grains: 0, refused: 0, cells_cut: 0, stale: 0, busy: 0, said_at: 0, seed: 0x9E3779B97F4A7C15, lift_deg: 0.0, raised_m: 0.0 });
    }
    let spins = ST.lock().ok().and_then(|g| g.as_ref().map(|s| s.cfg.blower.iter().any(|r| r.spin_rpm != 0.0))).unwrap_or(false);
    if spins {
        match crate::detour(base + RVA_EMIT, h_emit as usize) {
            Ok(t) => { T_EMIT = t; sound.push_str(&format!("; drum spin on ({:#x} hooked)", { RVA_EMIT })); }
            Err(e) => sound.push_str(&format!("; drum spin off, its hook did not go in ({e})")),
        }
    }
    if tick_is_hooked {
        return format!("blower: on for meshes {names:?}; {sound}; rides on the settle module's world tick hook");
    }
    match crate::detour(base + RVA_TICK, h_tick as usize) {
        Ok(t) => T_TICK = t,
        Err(e) => return format!("blower: off, the tick hook did not go in ({e})"),
    }
    format!("blower: on for meshes {names:?}; {sound}; the world tick {:#x} is hooked", { RVA_TICK })
}

unsafe extern "system" fn h_tick(world: usize, a: usize, b: usize, c: usize) -> usize {
    tick(world);
    let t: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_TICK);
    t(world, a, b, c)
}

/// Called once a world tick on the sim thread, from this module's own hook or from settle's.
pub unsafe fn tick(world: usize) {
    if let Ok(mut g) = ST.try_lock() {
        if let Some(s) = g.as_mut() {
            step(world, s);
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Key {
    cell: u32,
    sheet: i32,
    slot: u32,
}
type Rec = [u8; 32];
fn f32_at(r: &Rec, o: usize) -> f32 { f32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]) }
fn u32_at(r: &Rec, o: usize) -> u32 { u32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]]) }

/// The mesh a machine is drawn with, as a file stem (the same search as smoke.rs).
unsafe fn mesh_stem(cfg: usize) -> Option<String> {
    for off in (0..MESH_SCAN).step_by(8) {
        let Some(ptr) = peek::<usize>(cfg + off) else { break };
        let Some(len) = peek::<usize>(cfg + off + 8) else { break };
        if !(6..260).contains(&len) || ptr < 0x10000 {
            continue;
        }
        let mut b = vec![0u8; len];
        if !peek_into(ptr, &mut b) {
            continue;
        }
        if b.ends_with(b".mesh") && b.iter().all(|c| (0x20..0x7f).contains(c)) {
            let s = String::from_utf8_lossy(&b).replace('\\', "/");
            let name = s.rsplit('/').next().unwrap_or(&s);
            return Some(name[..name.len() - 5].to_string());
        }
    }
    None
}

unsafe fn learn_world(world: usize, s: &mut State) {
    s.world = world;
    s.world_ticks = 0;
    s.per.clear();
    s.first_said = false;
    s.snow = u32::MAX;
    for k in 0..4 {
        SPIN_RIG[k].store(0, std::sync::atomic::Ordering::Relaxed);
    }
    let (Some(b), Some(e)) = (peek::<usize>(world + W_MATERIALS), peek::<usize>(world + W_MATERIALS + 8)) else { return };
    if b == 0 || e < b || (e - b) / MAT_ROW > 64 {
        return;
    }
    let mut names = vec![];
    for i in 0..(e - b) / MAT_ROW {
        let r = b + i * MAT_ROW;
        let (p, l) = (peek::<usize>(r).unwrap_or(0), peek::<usize>(r + 8).unwrap_or(0));
        let mut n = vec![0u8; l.min(40)];
        let name = if l == 0 || l > 40 || !peek_into(p, &mut n) { String::new() } else { String::from_utf8_lossy(&n).to_string() };
        if name == "snow" {
            s.snow = i as u32;
        }
        names.push(name);
    }
    crate::log(&format!("blower: world {world:#x}; snow is material row {} of {:?}", if s.snow == u32::MAX { -1 } else { s.snow as i64 }, names));
}

fn rnd(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    ((*seed >> 40) as f32) / (1u64 << 24) as f32
}

unsafe fn step(world: usize, s: &mut State) {
    if s.failed || world < 0x10000 {
        return;
    }
    s.ticks += 1;
    if world != s.world {
        learn_world(world, s);
    }
    s.world_ticks += 1;
    let w = world;
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    if s.snow == u32::MAX || nx == 0 || nz == 0 || cpr == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 || s.world_ticks < 120 {
        return;
    }
    let (mb, me) = (*((w + W_MACHINES) as *const usize), *((w + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    let busy = *((w + W_BUSY) as *const usize);
    if busy == 0 {
        return;
    }
    let f = w + W_FIELD;
    let (applied, wanted) = (peek::<usize>(f + F_APPLIED).unwrap_or(0), peek::<usize>(f + F_WANTED).unwrap_or(0));
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(BASE + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
    let put: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(BASE + RVA_PUT);
    let dump: unsafe extern "system" fn(usize, f32, f32, f32, u32, f32) -> usize = std::mem::transmute(BASE + RVA_DUMP);
    let spawn: unsafe extern "system" fn(usize, *const [f32; 3], *const [f32; 3], u32) -> u8 = std::mem::transmute(BASE + RVA_SPAWN);
    let snow = s.snow;
    let mut working = false;

    for i in 0..(me - mb) / 8 {
        let Some(m) = peek::<usize>(mb + i * 8) else { break };
        let Some(vt) = peek::<usize>(m) else { continue };
        if vt < BASE || vt > BASE + 0x2000000 {
            continue;
        }
        let per = s.per.entry(m).or_default();
        if !per.asked {
            per.asked = true;
            let config: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(*((vt + 0x28) as *const usize));
            let cfg = config(m);
            let stem = if cfg != 0 { mesh_stem(cfg) } else { None };
            per.row = stem.as_ref().and_then(|k| s.cfg.blower.iter().position(|r| &r.mesh == k));
            if let Some(r) = per.row {
                crate::log(&format!("blower: machine {i} draws {} -> blower row {r}", stem.as_deref().unwrap_or("?")));
            }
        }
        let coupled = COUPLED.try_lock().ok().and_then(|c| c.iter().find(|x| x.0 == m).map(|x| x.1));
        let row_now = match coupled { Some(true) => per.row.or(Some(0)), Some(false) => None, None => per.row };
        let Some(ri) = row_now else { continue };
        let row = s.cfg.blower[ri].clone();
        let speed = peek::<f32>(m + M_SPEED).unwrap_or(0.0);
        let state = peek::<u8>(m + M_STATE).unwrap_or(0);
        let on = speed >= s.cfg.min_speed && (!s.cfg.need_engine || state == 2);
        if row.spin_rpm != 0.0 {
            // the drum's node is posed by the draw hook from the first tick on, turning or not (without this the game
            // aims that node at a ram barrel while the engine is off)
            use std::sync::atomic::Ordering::Relaxed;
            let rig = peek::<usize>(m + M_RIG).unwrap_or(0);
            if rig != 0 && !(0..4).any(|k| SPIN_RIG[k].load(Relaxed) == rig) {
                if let Some(k) = (0..4).find(|&k| SPIN_RIG[k].load(Relaxed) == 0) {
                    SPIN_ANGLE[k].store(0f32.to_bits(), Relaxed);
                    SPIN_RIG[k].store(rig, Relaxed);
                }
            }
        }

        let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
        let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(*((vt + VT_POSITION) as *const usize));
        let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(*((vt + VT_FORWARD) as *const usize));
        position(&mut pos, m);
        forward(&mut fwd, m);
        let mut row = row;
        if row.front_origin_m > 0.0 && vt == BASE + VT_LOADER {
            // the front body's cached transform (filled by the class's update 0x799620 beside the rear one the virtuals read)
            if let (Some(p), Some(fw)) = (peek::<[f64; 3]>(m + M_FRONT_POS), peek::<[f32; 3]>(m + M_FRONT_FWD)) {
                if p[0].is_finite() && p[2].is_finite() && fw[0].is_finite() {
                    pos = [p[0], p[1], p[2], 0.0];
                    fwd = [fw[0], fw[1], fw[2], 0.0];
                    row.ahead_m -= row.front_origin_m;
                    row.throw_ahead_m -= row.front_origin_m;
                    row.chute[2] -= row.front_origin_m;
                }
            }
        }
        // the lift arm: where the coupler is now against where the numbers assume it, and the foot's height in the world
        let mut foot_y: Option<f32> = None;
        if row.arm_m > 0.0 && vt == BASE + VT_LOADER {
            if let Some(th) = peek::<f32>(m + M_LIFT) {
                let th = th * row.lift_sign;
                if th.is_finite() && th.abs() < 2.0 {
                    let shift = row.arm_pin[1] + row.arm_m * th.cos() - row.coupler_work_m;
                    row.ahead_m += shift;
                    row.throw_ahead_m += shift;
                    row.chute[2] += shift;
                    foot_y = Some(pos[1] as f32 + row.arm_pin[0] + row.arm_m * th.sin() - row.mouth_drop_m);
                    s.lift_deg = th.to_degrees();
                }
            }
        }
        let fl = (fwd[0] * fwd[0] + fwd[2] * fwd[2]).sqrt();
        if !(fl > 0.3 && fl < 1.5) || !pos[0].is_finite() || !pos[2].is_finite() {
            continue;
        }
        let (fx, fz) = (fwd[0] / fl, fwd[2] / fl);       // heading on the ground
        let (lx, lz) = (fz, -fx);                         // the machine's left (up x forward)
        let sgn = if row.side == "left" { 1.0 } else { -1.0 };
        let (px, pz) = (pos[0] as f32, pos[2] as f32);
        let per = s.per.get_mut(&m).unwrap();
        per.land = [px + fx * row.throw_ahead_m + lx * sgn * row.throw_m, pz + fz * row.throw_ahead_m + lz * sgn * row.throw_m];

        // how far the blower's foot is off the ground under the middle of its mouth
        let mut raised = 0f32;
        if let Some(fy) = foot_y {
            let mid = row.ahead_m + row.depth_m / 2.0;
            let (gx, gz) = (((px + fx * mid) / cs).floor() as i32 - ox, ((pz + fz * mid) / cs).floor() as i32 - oz);
            if gx >= 0 && gz >= 0 && (gx as u32) < nx && (gz as u32) < nz {
                let g = record(f, gz as u32 * nx + gx as u32);
                if !g.is_null() {
                    raised = fy - (f32_at(&*g, 0) + (0..4).map(|l| f32_at(&*g, 16 + 4 * l)).sum::<f32>());
                }
            }
            s.raised_m = raised;
        }
        let on = on && raised <= row.lift_stop_m;
        if state == 2 && raised <= row.lift_stop_m {
            // ready: the machine's sound runs, its pitch on the engine's speed (+0x8b8, full +0xa50)
            LAST_ON_MS.store(GetTickCount64(), std::sync::atomic::Ordering::Relaxed);
            let rpm = peek::<f32>(m + M_RPM).unwrap_or(0.0).clamp(0.0, 6000.0);
            RPM.store(rpm as u32, std::sync::atomic::Ordering::Relaxed);
            if row.spin_rpm != 0.0 {
                // the drum turns with the engine: spin_rpm at 1500 engine rpm
                use std::sync::atomic::Ordering::Relaxed;
                let rig = peek::<usize>(m + M_RIG).unwrap_or(0);
                if rig != 0 {
                    let k = (0..4).find(|&k| SPIN_RIG[k].load(Relaxed) == rig).or_else(|| (0..4).find(|&k| SPIN_RIG[k].load(Relaxed) == 0));
                    if let Some(k) = k {
                        let a = f32::from_bits(SPIN_ANGLE[k].load(Relaxed));
                        let step = row.spin_rpm * (rpm / 1500.0).clamp(0.4, 1.6) * std::f32::consts::TAU / 3600.0;
                        SPIN_ANGLE[k].store(((a + step) % std::f32::consts::TAU).to_bits(), Relaxed);
                        SPIN_RIG[k].store(rig, Relaxed);
                    }
                }
            }
        }
        if on {
            working = true;
            // the intake box: its corners give the cell range, each cell is then tested in the machine's frame
            let (a0, a1, hw) = (row.ahead_m, row.ahead_m + row.depth_m, row.width_m / 2.0);
            let reach = (a1 * a1 + hw * hw).sqrt() + cs;
            let (cx, cz, rc) = ((px / cs).floor() as i32 - ox, (pz / cs).floor() as i32 - oz, (reach / cs).ceil() as i32);
            let mut took = 0f64;
            for iz in (cz - rc).max(0)..=(cz + rc).min(nz as i32 - 1) {
                for ix in (cx - rc).max(0)..=(cx + rc).min(nx as i32 - 1) {
                    let (wx, wz) = ((ix + ox) as f32 * cs + cs / 2.0 - px, (iz + oz) as f32 * cs + cs / 2.0 - pz);
                    let (v, u) = (wx * fx + wz * fz, wx * lx + wz * lz);
                    if v < a0 || v > a1 || u.abs() > hw {
                        continue;
                    }
                    let cell = iz as u32 * nx + ix as u32;
                    let chunk = ((iz as u32) >> 5) * cpr + ((ix as u32) >> 5);
                    if *((busy + chunk as usize * 64 + 44) as *const u8) != 0 {
                        s.busy += 1;
                        continue;
                    }
                    if applied != 0 && wanted != 0 {
                        if let (Some(a), Some(wn)) = (peek::<u32>(applied + chunk as usize * 4), peek::<u32>(wanted + chunk as usize * 4)) {
                            if a < wn {
                                s.stale += 1;
                                continue;
                            }
                        }
                    }
                    let p = record(f, cell);
                    if p.is_null() {
                        continue;
                    }
                    let mut r: Rec = *p;
                    let mats = u32_at(&r, 12);
                    if !s.first_said {
                        s.first_said = true;
                        crate::log(&format!(
                            "blower: first cell {cell} under the intake: base {:.3}, layers (material, m) {:?}; snow row {snow}",
                            f32_at(&r, 0), (0..4).map(|l| ((mats >> (8 * l)) & 31, f32_at(&r, 16 + 4 * l))).collect::<Vec<_>>()
                        ));
                    }
                    // the topmost layer with any thickness must be the snow
                    let Some(li) = (0..4usize).rev().find(|&l| f32_at(&r, 16 + 4 * l) > 0.0) else { continue };
                    if (mats >> (8 * li)) & 31 != snow {
                        continue;
                    }
                    let t = f32_at(&r, 16 + 4 * li);
                    let cut = t - row.leave_m.max(0.0);
                    if cut <= 0.001 {
                        continue;
                    }
                    let h = f32_at(&r, 0) + (0..4).map(|l| f32_at(&r, 16 + 4 * l)).sum::<f32>();
                    let mut k = Key { cell, sheet: -1, slot: 0 };
                    key(&mut k, f, cell, h);
                    if k.sheet >= 0 {
                        continue;       // the surface here is a sheet (a bridge, a slab), not the ground record
                    }
                    let left = t - cut;
                    r[16 + 4 * li..20 + 4 * li].copy_from_slice(&left.to_le_bytes());
                    if left <= 0.0 {
                        r[12..16].copy_from_slice(&(mats & !(31u32 << (8 * li))).to_le_bytes());
                    }
                    put(f, &k, &r);
                    took += cut as f64 * cs as f64 * cs as f64;
                    s.cells_cut += 1;
                }
            }
            if took > 0.0 {
                s.taken_m3 += took;
                LAST_WORK_MS.store(GetTickCount64(), std::sync::atomic::Ordering::Relaxed);
                TOOK_ML.fetch_add((took * 1.0e6) as u64, std::sync::atomic::Ordering::Relaxed);
                let per = s.per.get_mut(&m).unwrap();
                per.pending_m3 += took;
                // a share flies: from the chute's mouth on an arc that comes down at the landing place
                let want = ((took * s.cfg.grain_share / GRAIN_M3).round() as u32).min(s.cfg.max_grains_tick);
                let c = row.chute;
                let mut from = [px + lx * c[0] + fx * c[2], pos[1] as f32 + c[1], pz + lz * c[0] + fz * c[2]];
                if row.chute_from_ground {
                    let (gx, gz) = ((from[0] / cs).floor() as i32 - ox, (from[2] / cs).floor() as i32 - oz);
                    if gx >= 0 && gz >= 0 && (gx as u32) < nx && (gz as u32) < nz {
                        let g = record(f, gz as u32 * nx + gx as u32);
                        if !g.is_null() {
                            from[1] = f32_at(&*g, 0) + (0..4).map(|l| f32_at(&*g, 16 + 4 * l)).sum::<f32>() + c[1] + raised.max(0.0);
                        }
                    }
                }
                let t = row.flight_s.max(0.3);
                for k in 0..want {
                    let (jx, jz) = ((rnd(&mut s.seed) - 0.5) * 2.0 * row.grain_spread_m, (rnd(&mut s.seed) - 0.5) * 2.0 * row.grain_spread_m);
                    let to = [per.land[0] + jx, per.land[1] + jz];
                    // up so that it is back at the chute's height after t; the drop from there to the ground is extra flight
                    let v3 = [(to[0] - from[0]) / t, 9.81 * t / 2.0, (to[1] - from[2]) / t];
                    // this tick's grains leave as a string along the stream, 0.13 m apart (the spawner refuses two within
                    // 0.1 m of each other in one tick), each a little off the line
                    let vl = (v3[0] * v3[0] + v3[1] * v3[1] + v3[2] * v3[2]).sqrt().max(0.1);
                    let d = k as f32 * 0.13;
                    let p3 = [from[0] + v3[0] / vl * d + (rnd(&mut s.seed) - 0.5) * 0.16, from[1] + v3[1] / vl * d + (rnd(&mut s.seed) - 0.5) * 0.16,
                              from[2] + v3[2] / vl * d + (rnd(&mut s.seed) - 0.5) * 0.16];
                    if spawn(w + W_GRAINS, &p3, &v3, snow) != 0 {
                        s.grains += 1;
                        per.pending_m3 -= GRAIN_M3;
                    } else {
                        s.refused += 1;
                    }
                }
            }
        }
        // the rest lands as ground, a disc at a time
        let per = s.per.get_mut(&m).unwrap();
        if per.pending_m3 > 0.002 && s.ticks % s.cfg.dump_every.max(1) == 0 {
            let v = per.pending_m3;
            dump(w, per.land[0], per.land[1], row.spread_m.max(cs), snow, v as f32);
            s.dumped_m3 += v;
            per.pending_m3 = 0.0;
        }
    }
    let every = (s.cfg.say_every_s * 60.0) as u64;
    if every > 0 && working && s.ticks - s.said_at >= every {
        s.said_at = s.ticks;
        crate::log(&format!(
            "blower: taken {:.2} m3 from {} cells, dumped {:.2} m3, {} grains flown ({} refused); skipped: {} stale, {} busy; lift {:+.1} deg, foot {:+.2} m off the ground",
            s.taken_m3, s.cells_cut, s.dumped_m3, s.grains, s.refused, s.stale, s.busy, s.lift_deg, s.raised_m
        ));
    }
}
