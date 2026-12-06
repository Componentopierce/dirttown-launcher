//! Resting soil packs itself again and bare ground grows plants back.
//!
//! Read statically 2026-11-24, build 26690600 (analysis/settle_regrow_re.md); RVAs. Nothing in the game does either:
//! density only rises under wheels, and plant wear only ever goes up (at level 7 the cell's plant kind is erased).
//!   World tick 0xba9a70(World*), 60 a second. Terrain field F = world + 0x1d78.
//!   Soil record, 32 bytes: +0 f32 base, +4 u32 tyre imprint, +8 u16 density (65535 = undisturbed), +10 u16 water,
//!   +12 u32 materials (5 bits a layer, layer 0 the bottom) with three spare bits a byte: 13..15 plant kind
//!   (0 none, else the row in vegetation.toml), 21..23 plant wear 0..6, 5..7 track mark; +16 four f32 thicknesses.
//!   key(out 12 bytes, F, cell, f32 height) 0x21e870, record(F, cell) 0x211960,
//!   put(F, key, record) 0x225ee0 (also wants the ground mesh rebuilt), put_cover(F, key, record) 0x22a0a0 (the
//!   chunk's plants only; what the game uses when a tyre wears grass).
//!   Material rows at world+0x15b0, 0x128 bytes (hard +0x20, overlay +0x21); plant rows at world+0x15c8, 0x98 bytes.
//! So this module hooks the two stores to learn which cells the game changed and when, keeps that list itself
//! (the game has no "last touched" time), and from the world tick writes density and plant bits back with put_cover.
//! Settings: settle/settle.toml of the mod `soil_rest`. Without that file the module hooks nothing.
//! Test lever: mods\settle.cmd (scale N, status, off, on, now).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;

// Two builds (2026-12-04): each value below starts as the demo's (build 26690600, so the demo runs exactly as before)
// and init() swaps in the full game's (build 27140130) after checking the code at every full address (full_values()).
// Full values found 2026-12-04 by tools/full_port_match.py / full_port_offsets.py and read in both decompiles; the
// demo value is in the comment beside each (see D:\dt_port_work\l1\REPORT.md for how each was found).
static mut RVA_TICK: usize = 0xba9a70;      // full 0x10ea520  World tick, rcx = world only
static mut RVA_KEY: usize = 0x21e870;       // full 0x72f490   key(out, F, cell, height), same code
static mut RVA_RECORD: usize = 0x211960;    // full 0x71f470   record(F, cell)
static mut RVA_PUT: usize = 0x225ee0;       // full 0x737520   put, same code but field offsets
static mut RVA_PUT_COVER: usize = 0x22a0a0; // full 0x73be80   put_cover, same code but field offsets
static mut W_FIELD: usize = 0x1d78;         // full 0x3830     terrain field F
static mut W_NX: usize = 0x1db0;            // full 0x38cc     F+0x38 -> F+0x9c
static mut W_NZ: usize = 0x1db4;            // full 0x38d0     F+0x3c -> F+0xa0
static mut W_CPR: usize = 0x1db8;           // full 0x38d4     F+0x40 -> F+0xa4
static mut W_CELL: usize = 0x1dc0;          // full 0x38dc     F+0x48 -> F+0xac
static mut W_OX: usize = 0x1dd0;            // full 0x38ec     F+0x58 -> F+0xbc
static mut W_OZ: usize = 0x1dd4;            // full 0x38f0     F+0x5c -> F+0xc0
static mut W_FLAT: usize = 0x1df8;          // full 0x3918     F+0x80 -> F+0xe8: the ground records, 32 bytes a cell
static mut W_LOCK: usize = 0xee1a;          // full 0x157ea
static mut W_BUSY: usize = 0xeee0;          // full 0x158c8    (64 bytes a chunk, busy byte +44 in both)
static mut W_MATERIALS: usize = 0x15b0;     // full 0x3090
static mut W_PLANTS: usize = 0x15c8;        // full 0x30a8
static mut W_MACHINES: usize = 0xe8c0;      // full 0x14c60
static mut M_SPEED: usize = 0x4d8;          // full 0x66c
static mut MAT_ROW: usize = 0x128;          // full 0x170
const PLANT_ROW: usize = 0x98;              // full 0x98 (same)
static mut MAT_HARD: usize = 0x20;          // full 0x40   material row: hard (u8)
static mut MAT_OVERLAY: usize = 0x21;       // full 0x48   material row: overlay (u8)
static mut VT_POSITION: usize = 0x88;       // full 0xb0   Machine virtual position(out f64[4], this)
static mut IMGUI_CTX: usize = 0x1e084e8;    // full 0x2723ce8 GImGui pointer (read from GetIO)

/// True when the code at base+rva starts with `hex` (bytes as hex text, no spaces). For the full game's addresses: the
/// loader has already checked the exe's SHA-256, so this only guards against a mistake in the table (2026-12-04).
pub unsafe fn code_is(base: usize, rva: usize, hex: &str) -> bool {
    // An address that passed once stays passed for this run: settle hooks the world tick and the stores, and the
    // blower and the wings check the same addresses afterwards, when their first bytes are already a jump to the hook
    // (seen 2026-12-04: both stood down on their own sideloader's detour).
    static PASSED: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
    if PASSED.lock().map(|p| p.contains(&rva)).unwrap_or(false) {
        return true;
    }
    let want: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
    let mut got = vec![0u8; want.len()];
    let ok = !want.is_empty() && peek_into(base + rva, &mut got) && got == want;
    if ok {
        if let Ok(mut p) = PASSED.lock() {
            p.push(rva);
        }
    }
    ok
}

/// The full game's values, after checking the code at each address it calls or hooks. Err: which one.
/// crate::pick(public build 27140130, staging build 27184849). Staging values found 2026-12-06
/// (D:\dt_port_work\staging\reports\E.md); ported, not run.
unsafe fn full_values(base: usize) -> Result<(), String> {
    for (name, rva, hex) in [
        ("world tick", crate::pick(0x10ea520, 0x1148740), crate::pick("4157415641554154555756534881ec98060000c5f811b424", "4157415641554154555756534881eca8060000c5f811b424")),
        ("key", crate::pick(0x72f490, 0x760210), crate::pick("5756534883ec304989ca4489c04889d131d2f7b19c000000", "5756534883ec304989ca4489c04889d131d2f7b19c000000")),
        ("record", crate::pick(0x71f470, 0x750230), crate::pick("5756534c8b891808000089d04189d031d2f7b19c000000c1", "5756534c8b891808000089d04189d031d2f7b19c000000c1")),
        ("put", crate::pick(0x737520, 0x7683e0), crate::pick("41565756534883ec488b7a04448b0a4889cb85ff0f888601", "41565756534883ec488b7a04448b0a4889cb85ff0f888601")),
        ("put_cover", crate::pick(0x73be80, 0x76cd80), crate::pick("41565756534883ec48448b124989c98b4a044889d385c90f", "41565756534883ec48448b124989c98b4a044889d385c90f")),
    ] {
        if !code_is(base, rva, hex) {
            return Err(format!("the code at {rva:#x} ({name}) is not what was read in build {}", crate::build()));
        }
    }
    RVA_TICK = crate::pick(0x10ea520, 0x1148740);
    RVA_KEY = crate::pick(0x72f490, 0x760210);
    RVA_RECORD = crate::pick(0x71f470, 0x750230);
    RVA_PUT = crate::pick(0x737520, 0x7683e0);
    RVA_PUT_COVER = crate::pick(0x73be80, 0x76cd80);
    W_FIELD = crate::pick(0x3830, 0x3850);
    W_NX = crate::pick(0x38cc, 0x38ec);
    W_NZ = crate::pick(0x38d0, 0x38f0);
    W_CPR = crate::pick(0x38d4, 0x38f4);
    W_CELL = crate::pick(0x38dc, 0x38fc);
    W_OX = crate::pick(0x38ec, 0x390c);
    W_OZ = crate::pick(0x38f0, 0x3910);
    W_FLAT = crate::pick(0x3918, 0x3938);
    W_LOCK = crate::pick(0x157ea, 0x15a8a);
    W_BUSY = crate::pick(0x158c8, 0x15b68);
    W_MATERIALS = crate::pick(0x3090, 0x3090);
    W_PLANTS = crate::pick(0x30a8, 0x30a8);
    W_MACHINES = crate::pick(0x14c60, 0x14ee0);
    M_SPEED = crate::pick(0x66c, 0x68c);
    MAT_ROW = crate::pick(0x170, 0x170);
    MAT_HARD = crate::pick(0x40, 0x40);
    MAT_OVERLAY = crate::pick(0x48, 0x48);
    VT_POSITION = crate::pick(0xb0, 0xb0);
    IMGUI_CTX = crate::pick(0x2723ce8, 0x27af508);
    Ok(())
}

#[link(name = "kernel32")]
extern "system" {
    fn ReadProcessMemory(process: isize, addr: *const c_void, buf: *mut c_void, len: usize, read: *mut usize) -> i32;
    fn GetCurrentThreadId() -> u32;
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
/// The names of a table of rows that each start with a std::string (pointer, length).
unsafe fn row_names(world: usize, off: usize, row: usize) -> Vec<String> {
    let (Some(b), Some(e)) = (peek::<usize>(world + off), peek::<usize>(world + off + 8)) else { return vec![] };
    if b == 0 || e < b || (e - b) / row > 64 {
        return vec![];
    }
    (0..(e - b) / row)
        .map(|i| {
            let r = b + i * row;
            let (p, l) = (peek::<usize>(r).unwrap_or(0), peek::<usize>(r + 8).unwrap_or(0));
            let mut s = vec![0u8; l.min(40)];
            if l == 0 || l > 40 || !peek_into(p, &mut s) { String::new() } else { String::from_utf8_lossy(&s).to_string() }
        })
        .collect()
}

#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct Settings {
    enabled: bool,
    /// game seconds per real second of play; raise it to watch a test
    time_scale: f64,
    /// seconds a cell must lie untouched before it starts to pack
    settle_delay_s: f64,
    /// seconds from fully loose to fully packed after that
    settle_s: f64,
    /// seconds untouched before the first grass shows
    grass_delay_s: f64,
    /// seconds for each of the six steps from first shoots to full grass
    grass_step_s: f64,
    /// grass only comes once the soil is at least this packed (0 to 1)
    grass_min_density: f64,
    /// seconds untouched before shrubs may replace grass
    shrub_delay_s: f64,
    /// share of grown-over cells that become a shrub clump
    shrub_share: f64,
    /// give the regrown cell a thin top layer of topsoil (or duff where duff lay before)
    topsoil: bool,
    topsoil_m: f32,
    /// grass may come up on ground that had no plants before it was disturbed (spoil heaps, graded pads)
    bare_regrows: bool,
    /// top materials that bare ground may grow grass on; a cell that had plants before grows them back on anything soft
    grow_on: Vec<String>,
    grass: String,
    shrub: String,
    /// a moving machine counts as driving over every listed cell this close to its middle
    machine_radius_m: f64,
    /// seconds between two looks at the same 8 m chunk (real time)
    chunk_every_s: f64,
    /// soil packs back to the density it had before it was disturbed, or to this if that was looser (0 to 1)
    settle_to: f64,
    /// the search lists a cell only if it is looser than this; natural ground is not always 1 (the start screen's is 0.5)
    scan_below: f64,
    /// ground cells read a tick while looking for loose soil nobody was seen making (0 = no search)
    scan_cells: usize,
    max_cells: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true, time_scale: 1.0, settle_delay_s: 90.0, settle_s: 300.0, grass_delay_s: 600.0, grass_step_s: 60.0,
            grass_min_density: 0.6, shrub_delay_s: 1800.0, shrub_share: 0.03, topsoil: true, topsoil_m: 0.08, bare_regrows: true,
            grow_on: ["dirt", "topsoil", "duff", "clay", "moraine"].iter().map(|x| x.to_string()).collect(), grass: "grass".into(), shrub: "scrub".into(), machine_radius_m: 2.5, chunk_every_s: 3.0, settle_to: 0.8, scan_below: 0.3, scan_cells: 4096, max_cells: 1_500_000,
        }
    }
}

#[derive(Clone, Copy)]
struct Entry {
    /// game seconds at the last change the game made to the cell
    last: f64,
    /// density the game left it with
    d0: u16,
    /// density it had before the first change seen (0 = not known)
    rest: u16,
    /// plant kind the cell had before it was worn off (0 = none seen)
    kind0: u8,
    /// top material it had when first seen
    mat0: u8,
}
struct Chunk {
    cells: HashMap<u32, Entry>,
    due: u64,
}
#[derive(Default)]
struct Count {
    seen: u64,
    packed: u64,
    grown: u64,
    shrubs: u64,
    soiled: u64,
    done: u64,
    stores: u64,
    visits: u64,
    found: u64,
    spent_us: u64,
    worst_us: u64,
}
struct State {
    cfg: Settings,
    world: usize,
    ticks: u64,
    world_ticks: u64,
    now: f64,
    chunks: HashMap<u32, Chunk>,
    queue: VecDeque<u32>,
    cells: usize,
    scan_at: usize,
    mats: Vec<String>,
    hard: Vec<bool>,
    grows: Vec<bool>,
    plants: Vec<String>,
    grass: u8,
    shrub: u8,
    topsoil: u8,
    duff: u8,
    paused: bool,
    full_said: bool,
    failed: bool,
    n: Count,
}

static ST: Mutex<Option<State>> = Mutex::new(None);
static IN_MOD: AtomicBool = AtomicBool::new(false);
static SIM_THREAD: AtomicU32 = AtomicU32::new(0);
static OTHER_THREAD: AtomicU64 = AtomicU64::new(0);
static mut DT_SUM: f64 = 0.0;
static mut DT_N: u64 = 0;
static mut T_TICK: usize = 0;
static mut T_PUT: usize = 0;
static mut T_PUT_COVER: usize = 0;
static mut BASE: usize = 0;

pub unsafe fn init(base: usize) -> String {
    let Some(text) = crate::data::game_file("settle/settle.toml") else {
        return "settle: off (the mod soil_rest is not loaded: no settle/settle.toml)".to_string();
    };
    let cfg: Settings = match toml::from_str(&String::from_utf8_lossy(&text)) {
        Ok(c) => c,
        Err(e) => return format!("settle: off, settle/settle.toml does not parse ({})", e.to_string().lines().next().unwrap_or("")),
    };
    if !cfg.enabled {
        return "settle: off (enabled = false in settle/settle.toml)".to_string();
    }
    if crate::is_full(crate::build()) {
        if let Err(e) = full_values(base) {
            return format!("settle: off, {e}");
        }
    }
    BASE = base;
    let scale = cfg.time_scale;
    if let Ok(mut g) = ST.lock() {
        *g = Some(State {
            cfg, world: 0, ticks: 0, world_ticks: 0, now: 0.0, chunks: HashMap::new(), queue: VecDeque::new(), cells: 0, scan_at: 0,
            mats: vec![], hard: vec![], grows: vec![], plants: vec![], grass: 0, shrub: 0, topsoil: 255, duff: 255, paused: false, full_said: false,
            failed: false, n: Count::default(),
        });
    }
    let hooks = [(RVA_PUT, h_put as usize), (RVA_PUT_COVER, h_put_cover as usize), (RVA_TICK, h_tick as usize)];
    let mut t = [0usize; 3];
    for (i, (rva, hook)) in hooks.iter().enumerate() {
        match crate::detour(base + rva, *hook) {
            Ok(x) => t[i] = x,
            Err(e) => return format!("settle: off, a hook did not go in ({e})"),
        }
        match i { 0 => T_PUT = t[0], 1 => T_PUT_COVER = t[1], _ => T_TICK = t[2] }
    }
    format!("settle: on, time scale {scale}; the world tick {:#x} and the stores {:#x}, {:#x} are hooked", { RVA_TICK }, { RVA_PUT }, { RVA_PUT_COVER })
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
fn u16_at(r: &Rec, o: usize) -> u16 { u16::from_le_bytes([r[o], r[o + 1]]) }
/// (index of the top layer, surface height)
fn top_of(r: &Rec) -> (i32, f32) {
    let (mut li, mut h) = (-1, f32_at(r, 0));
    for l in 0..4 {
        let t = f32_at(r, 16 + 4 * l);
        if t > 0.0 { li = l as i32; h += t; }
    }
    (li, h)
}
fn same_but_wet(a: &Rec, b: &Rec) -> bool {
    a[0..4] == b[0..4] && a[8..10] == b[8..10] && a[12..32] == b[12..32]
}

unsafe extern "system" fn h_put(f: usize, key: *const Key, rec: *const Rec) -> usize {
    note(f, key, rec);
    let t: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(T_PUT);
    t(f, key, rec)
}
unsafe extern "system" fn h_put_cover(f: usize, key: *const Key, rec: *const Rec) -> usize {
    note(f, key, rec);
    let t: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(T_PUT_COVER);
    t(f, key, rec)
}

/// The game is about to store a record: if anything but its water or tyre imprint differs, the cell was touched now.
unsafe fn note(f: usize, key: *const Key, rec: *const Rec) {
    if IN_MOD.load(Ordering::Relaxed) || key.is_null() || rec.is_null() {
        return;
    }
    if GetCurrentThreadId() != SIM_THREAD.load(Ordering::Relaxed) {
        OTHER_THREAD.fetch_add(1, Ordering::Relaxed);
        return;
    }
    let Ok(mut g) = ST.try_lock() else { return };
    let Some(s) = g.as_mut() else { return };
    if s.failed || s.world == 0 || f != s.world + W_FIELD || s.world_ticks < 120 || (*key).sheet >= 0 {
        return;
    }
    let (w, cell) = (s.world, (*key).cell);
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    if nx == 0 || cell >= nx.saturating_mul(nz) {
        return;
    }
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
    let old = record(f, cell);
    if old.is_null() {
        return;
    }
    let (old, new) = (&*old, &*rec);
    if same_but_wet(old, new) {
        return;
    }
    s.n.stores += 1;
    let chunk = ((cell / nx) >> 5) * cpr + ((cell % nx) >> 5);
    let (now, due) = (s.now, s.ticks);
    let m_old = u32_at(old, 12);
    let kind_old = ((m_old >> 13) & 7) as u8;
    if let Some(e) = s.chunks.get_mut(&chunk).and_then(|c| c.cells.get_mut(&cell)) {
        e.last = now;
        e.d0 = u16_at(new, 8);
        if e.kind0 == 0 { e.kind0 = kind_old; }
        return;
    }
    if s.cells >= s.cfg.max_cells {
        return;
    }
    let (li, _) = top_of(old);
    let mat0 = if li >= 0 { ((m_old >> (8 * li)) & 31) as u8 } else { 255 };
    add(s, chunk, cell, Entry { last: now, d0: u16_at(new, 8), rest: u16_at(old, 8), kind0: kind_old, mat0 }, due);
    s.n.seen += 1;
}

fn add(s: &mut State, chunk: u32, cell: u32, e: Entry, due: u64) {
    let c = s.chunks.entry(chunk).or_insert_with(|| {
        s.queue.push_back(chunk);
        Chunk { cells: HashMap::new(), due }
    });
    if c.cells.insert(cell, e).is_none() {
        s.cells += 1;
    }
}

unsafe extern "system" fn h_tick(world: usize, a: usize, b: usize, c: usize) -> usize {
    SIM_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
    crate::blower::tick(world);       // the snow blower has no hook of its own while this one is in
    if let Ok(mut g) = ST.try_lock() {
        if let Some(s) = g.as_mut() {
            let t0 = std::time::Instant::now();
            step(world, s);
            let us = t0.elapsed().as_micros() as u64;
            s.n.spent_us += us;
            s.n.worst_us = s.n.worst_us.max(us);
        }
    }
    let t: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_TICK);
    t(world, a, b, c)
}

unsafe fn learn_world(world: usize, s: &mut State) {
    s.world = world;
    s.world_ticks = 0;
    s.chunks.clear();
    s.queue.clear();
    s.cells = 0;
    s.scan_at = 0;
    s.full_said = false;
    s.mats = row_names(world, W_MATERIALS, MAT_ROW);
    s.plants = row_names(world, W_PLANTS, PLANT_ROW);
    let mb = peek::<usize>(world + W_MATERIALS).unwrap_or(0);
    s.hard = (0..s.mats.len()).map(|i| match (peek::<u8>(mb + i * MAT_ROW + MAT_HARD), peek::<u8>(mb + i * MAT_ROW + MAT_OVERLAY)) { (Some(h), Some(o)) => h != 0 || o != 0, _ => true }).collect();
    s.grows = s.mats.iter().map(|m| s.cfg.grow_on.iter().any(|g| g == m)).collect();
    let find = |v: &Vec<String>, n: &str| v.iter().position(|x| x == n).map_or(255u8, |i| i as u8);
    s.topsoil = find(&s.mats, "topsoil");
    s.duff = find(&s.mats, "duff");
    s.grass = match find(&s.plants, &s.cfg.grass) { 255 => 0, k => k };
    s.shrub = match find(&s.plants, &s.cfg.shrub) { 255 => 0, k => k };
    let (nx, nz) = (peek::<u32>(world + W_NX).unwrap_or(0), peek::<u32>(world + W_NZ).unwrap_or(0));
    crate::log(&format!(
        "settle: world {world:#x}, {nx} x {nz} cells; materials {:?}; plants {:?}; grass row {}, shrub row {}, topsoil {}, duff {}",
        s.mats, s.plants, s.grass, s.shrub, s.topsoil, s.duff
    ));
    if s.grass == 0 || s.grass > 7 {
        crate::log("settle: no plant row for grass was found, so nothing will be grown (packing still runs)");
    }
}

unsafe fn step(world: usize, s: &mut State) {
    if s.failed || world < 0x10000 {
        return;
    }
    s.ticks += 1;
    // the game's Dear ImGui frame time (context pointer 0x1e084e8, full 0x2723ce8; IO at +0x30, DeltaTime at IO+0x10 ?), for a frame rate inside a site
    if let Some(dt) = peek::<usize>(BASE + IMGUI_CTX).and_then(|c| peek::<f32>(c + 0x40)) {
        if dt > 0.0005 && dt < 1.0 { DT_SUM += dt as f64; DT_N += 1; }
    }
    if world != s.world {
        learn_world(world, s);
    }
    s.world_ticks += 1;
    if s.ticks % 30 == 0 {
        command(s);
    }
    if s.paused {
        return;
    }
    s.now += s.cfg.time_scale / 60.0;
    let w = world;
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    if nx == 0 || nz == 0 || cpr == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 || s.world_ticks < 120 {
        return;
    }
    if s.ticks % 15 == 0 && s.cells > 0 {
        machines(w, s, nx, nz, cpr, cs);
    }
    scan(w, s, nx, nz, cpr);
    // one chunk a tick at most, each no more often than chunk_every_s
    let every = (s.cfg.chunk_every_s * 60.0).max(1.0) as u64;
    for _ in 0..s.queue.len().min(64) {
        let Some(chunk) = s.queue.pop_front() else { break };
        let Some(c) = s.chunks.get(&chunk) else { continue };
        if c.cells.is_empty() {
            s.chunks.remove(&chunk);
            continue;
        }
        s.queue.push_back(chunk);
        if c.due > s.ticks {
            continue;
        }
        let busy = *((w + W_BUSY) as *const usize);
        if busy == 0 || *((busy + chunk as usize * 64 + 44) as *const u8) != 0 {
            continue;
        }
        visit(w, s, chunk);
        if let Some(c) = s.chunks.get_mut(&chunk) {
            c.due = s.ticks + every;
        }
        break;
    }
}

/// A moving machine resets the clock of every listed cell near it (packed ground under a wheel gives no store).
unsafe fn machines(w: usize, s: &mut State, nx: u32, nz: u32, cpr: u32, cs: f32) {
    let (mb, me) = (*((w + W_MACHINES) as *const usize), *((w + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let r = s.cfg.machine_radius_m;
    let rc = (r / cs as f64).ceil() as i32;
    let now = s.now;
    for i in 0..(me - mb) / 8 {
        let Some(m) = peek::<usize>(mb + i * 8) else { break };
        let (Some(vt), Some(speed)) = (peek::<usize>(m), peek::<f32>(m + M_SPEED)) else { continue };
        if !(speed.abs() > 0.3) || vt < BASE {
            continue;
        }
        let Some(fp) = peek::<usize>(vt + VT_POSITION) else { continue };
        let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(fp);
        let mut pos = [0f64; 4];
        position(&mut pos, m);
        if !(pos[0].is_finite() && pos[2].is_finite()) {
            continue;
        }
        let (cx, cz) = ((pos[0] / cs as f64).floor() as i32 - ox, (pos[2] / cs as f64).floor() as i32 - oz);   // x, up, z ?
        for kz in ((cz - rc).max(0) >> 5)..=((cz + rc).min(nz as i32 - 1) >> 5) {
            for kx in ((cx - rc).max(0) >> 5)..=((cx + rc).min(nx as i32 - 1) >> 5) {
                let Some(c) = s.chunks.get_mut(&(kz as u32 * cpr + kx as u32)) else { continue };
                for (cell, e) in c.cells.iter_mut() {
                    let (dx, dz) = ((cell % nx) as i32 - cx, (cell / nx) as i32 - cz);
                    if dx * dx + dz * dz <= rc * rc {
                        e.last = now;
                    }
                }
            }
        }
    }
}

/// Walks the ground records a slice a tick and lists loose cells nobody was seen making (a loaded save, a map's heaps).
unsafe fn scan(w: usize, s: &mut State, nx: u32, nz: u32, cpr: u32) {
    let n = s.cfg.scan_cells;
    let total = nx as usize * nz as usize;
    if n == 0 || s.cells >= s.cfg.max_cells {
        return;
    }
    let Some(flat) = peek::<usize>(w + W_FLAT) else { return };
    if s.scan_at >= total {
        s.scan_at = 0;
    }
    let count = n.min(total - s.scan_at);
    let mut buf = vec![0u8; count * 32];
    if !peek_into(flat + s.scan_at * 32, &mut buf) {
        s.scan_at = 0;
        return;
    }
    let (now, due, below) = (s.now, s.ticks, s.cfg.scan_below * 65535.0);
    for i in 0..count {
        let r: &Rec = &*(buf.as_ptr().add(i * 32) as *const Rec);
        if u16_at(r, 8) as f64 >= below {
            continue;
        }
        let cell = (s.scan_at + i) as u32;
        let chunk = ((cell / nx) >> 5) * cpr + ((cell % nx) >> 5);
        if s.chunks.get(&chunk).map_or(false, |c| c.cells.contains_key(&cell)) {
            continue;
        }
        let (li, _) = top_of(r);
        if li < 0 {
            continue;
        }
        let m = u32_at(r, 12);
        let mat = ((m >> (8 * li)) & 31) as usize;
        if s.hard.get(mat).copied().unwrap_or(true) {
            continue;
        }
        add(s, chunk, cell, Entry { last: now, d0: u16_at(r, 8), rest: 0, kind0: ((m >> 13) & 7) as u8, mat0: mat as u8 }, due);
        s.n.found += 1;
        if s.cells >= s.cfg.max_cells {
            break;
        }
    }
    s.scan_at += count;
    if s.cells >= s.cfg.max_cells && !s.full_said {
        s.full_said = true;
        crate::log(&format!("settle: the list is full at {} cells; further disturbed cells are not followed until some finish", s.cells));
    }
}

fn hash01(cell: u32) -> f64 {
    let mut x = cell.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f64 / 65536.0
}

/// Brings every listed cell of one chunk to where its rest time says it should be.
unsafe fn visit(w: usize, s: &mut State, chunk: u32) {
    let f = w + W_FIELD;
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(BASE + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
    let put_cover: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(T_PUT_COVER);
    let cfg = s.cfg.clone();
    let (now, grass, shrub, topsoil, duff) = (s.now, s.grass, s.shrub, s.topsoil, s.duff);
    let Some(c) = s.chunks.get_mut(&chunk) else { return };
    let mut done: Vec<u32> = vec![];
    let (mut packed, mut grown, mut shrubs, mut soiled) = (0u64, 0u64, 0u64, 0u64);
    IN_MOD.store(true, Ordering::Relaxed);
    for (&cell, e) in c.cells.iter() {
        let p = record(f, cell);
        if p.is_null() {
            done.push(cell);
            continue;
        }
        let mut r: Rec = *p;
        let (li, h) = top_of(&r);
        if li < 0 {
            done.push(cell);
            continue;
        }
        let mut k = Key { cell, sheet: -1, slot: 0 };
        key(&mut k, f, cell, h);
        if k.sheet >= 0 {
            continue;       // the surface here is a sheet, not the ground record: left alone
        }
        let mut m = u32_at(&r, 12);
        let mat = ((m >> (8 * li)) & 31) as usize;
        if s.hard.get(mat).copied().unwrap_or(true) {
            done.push(cell);
            continue;
        }
        let rest = now - e.last;
        let d = u16_at(&r, 8);
        let mut nd = d;
        let mut write = false;
        // packing: a straight line from the density it was left with to full, in sixteenths so as not to write every look
        let goal = (e.rest as f64).max(cfg.settle_to.clamp(0.0, 1.0) * 65535.0).min(65535.0);
        if rest > cfg.settle_delay_s && (d as f64) < goal {
            // settle_s is the time for the whole range 0 to 1, so a cell that was only a little loose is back sooner
            let want = (e.d0 as f64 + 65535.0 * (rest - cfg.settle_delay_s) / cfg.settle_s.max(1.0)).min(goal);
            let want = if want >= goal { goal as u16 } else { ((want / 4096.0).floor() * 4096.0) as u16 };
            if want > d {
                nd = want;
                write = true;
                packed += 1;
            }
        }
        // plants
        let kind = ((m >> 13) & 7) as u8;
        let worn = ((m >> 21) & 7) as u8;
        let may_grow = grass != 0 && grass <= 7 && (e.kind0 != 0 || kind != 0 || (cfg.bare_regrows && s.grows.get(mat).copied().unwrap_or(false)));
        let t_grass = rest - cfg.grass_delay_s;
        let mut full = kind != 0 && worn == 0;
        if may_grow && t_grass >= 0.0 && nd as f64 >= cfg.grass_min_density * 65535.0 {
            let target = (6 - (t_grass / cfg.grass_step_s.max(0.1)).floor() as i64).clamp(0, 6) as u8;
            if kind == 0 {
                let k0 = if e.kind0 != 0 { e.kind0 } else { grass };
                m = (m & !0x00E0_E000) | ((k0 as u32) << 13) | ((target as u32) << 21);
                // a thin layer of topsoil (duff where duff lay) for it to stand in, split off the top layer
                let soil = if e.mat0 == duff && duff < 32 { duff } else { topsoil };
                if cfg.topsoil && soil < 32 && mat != soil as usize && mat != topsoil as usize && mat != duff as usize {
                    let th = f32_at(&r, 16 + 4 * li as usize);
                    if li < 3 && th > cfg.topsoil_m * 2.0 {
                        r[16 + 4 * li as usize..20 + 4 * li as usize].copy_from_slice(&(th - cfg.topsoil_m).to_le_bytes());
                        let up = li as usize + 1;
                        r[16 + 4 * up..20 + 4 * up].copy_from_slice(&cfg.topsoil_m.to_le_bytes());
                        m = (m & !(31 << (8 * up))) | ((soil as u32) << (8 * up));
                        soiled += 1;
                    } else if th <= cfg.topsoil_m * 4.0 {
                        m = (m & !(31 << (8 * li))) | ((soil as u32) << (8 * li));
                        soiled += 1;
                    }
                }
                write = true;
                grown += 1;
                full = target == 0;
            } else if worn > target {
                m = (m & !0x00E0_0000) | ((target as u32) << 21);
                write = true;
                full = target == 0;
            }
        }
        // shrubs, on a fixed share of cells, where grass (or nothing) stood before
        let kind_now = ((m >> 13) & 7) as u8;
        let shrub_ok = shrub != 0 && shrub <= 7 && cfg.shrub_share > 0.0 && (e.kind0 == 0 || e.kind0 == grass || e.kind0 == shrub);
        let shrub_due = shrub_ok && hash01(cell) < cfg.shrub_share;
        if full && shrub_due && kind_now == grass && rest >= cfg.shrub_delay_s {
            m = (m & !0x0000_E000) | ((shrub as u32) << 13);
            write = true;
            shrubs += 1;
        }
        if write {
            r[8..10].copy_from_slice(&nd.to_le_bytes());
            r[12..16].copy_from_slice(&m.to_le_bytes());
            put_cover(f, &k, &r);
        }
        let kind_end = ((m >> 13) & 7) as u8;
        let plants_done = !may_grow || (full && (!shrub_due || kind_end != grass));
        if nd as f64 >= goal - 1.0 && plants_done {
            done.push(cell);
        }
    }
    IN_MOD.store(false, Ordering::Relaxed);
    for cell in &done {
        c.cells.remove(cell);
    }
    s.cells -= done.len().min(s.cells);
    s.n.done += done.len() as u64;
    s.n.packed += packed;
    s.n.grown += grown;
    s.n.shrubs += shrubs;
    s.n.soiled += soiled;
    s.n.visits += 1;
}

/// mods\settle.cmd, read twice a second and deleted: `scale N`, `status`, `off`, `on`, `now` (every chunk is due at once),
/// `rough R [X Z]` (test: bare loose soil in a disc).
unsafe fn command(s: &mut State) {
    let Some(st) = crate::STATE.get() else { return };
    let p = st.game.join("mods").join("settle.cmd");
    let Ok(text) = std::fs::read_to_string(&p) else { return };
    let _ = std::fs::remove_file(&p);
    let mut it = text.split_whitespace();
    match (it.next().unwrap_or(""), it.next()) {
        ("scale", Some(v)) => match v.parse::<f64>() {
            Ok(x) if x >= 0.0 => s.cfg.time_scale = x,
            _ => crate::log("settle: scale wants a number"),
        },
        ("off", _) => s.paused = true,
        ("on", _) => s.paused = false,
        ("now", _) => {
            for c in s.chunks.values_mut() { c.due = 0; }
        }
        ("status", _) => {}
        ("rough", r) => {
            // test only: strips the plants and loosens the soil in a disc, through the game's own store (so the hook sees it
            // as the game doing it). `rough R` at the first machine or the middle of the map, `rough R X Z` at a place.
            let r_m = r.and_then(|v| v.parse::<f64>().ok()).unwrap_or(4.0);
            let at = (it.next().and_then(|v| v.parse::<f64>().ok()), it.next().and_then(|v| v.parse::<f64>().ok()));
            rough(s, r_m, at);
        }
        (other, _) => crate::log(&format!("settle: settle.cmd word not understood: {other}")),
    }
    {
        // frame rate on the start screen since the last command (the menu hook counts its draws)
        static mut LAST: Option<(std::time::Instant, u64, u64)> = None;
        let (t, fr) = (std::time::Instant::now(), crate::menu::FRAMES.load(Ordering::Relaxed));
        if let Some((t0, f0, k0)) = LAST {
            let dt = t.duration_since(t0).as_secs_f64().max(0.001);
            let fps = if DT_SUM > 0.0 { DT_N as f64 / DT_SUM } else { 0.0 };
            crate::log(&format!("settle: since the last command {:.1} s: {:.1} frames a second by ImGui frame time ({} samples), {:.1} start screen frames a second counted, {:.1} world ticks a second", dt, fps, DT_N, (fr - f0) as f64 / dt, (s.ticks - k0) as f64 / dt));
        }
        LAST = Some((t, fr, s.ticks));
        DT_SUM = 0.0;
        DT_N = 0;
    }
    let n = &s.n;
    crate::log(&format!(
        "settle: `{}`; {} ticks, game time {:.0} s at scale {}, {}; {} cells in {} chunks listed ({} from stores, {} from the search, {} finished); \
         {} game stores seen, {} from another thread skipped; {} chunk visits wrote {} density steps, {} first shoots, {} shrubs, {} topsoil layers; \
         own time {:.1} us a tick, worst {} us",
        text.trim(), s.ticks, s.now, s.cfg.time_scale, if s.paused { "paused" } else { "running" }, s.cells, s.chunks.len(), n.seen, n.found, n.done,
        n.stores, OTHER_THREAD.load(Ordering::Relaxed), n.visits, n.packed, n.grown, n.shrubs, n.soiled,
        n.spent_us as f64 / s.ticks.max(1) as f64, n.worst_us
    ));
}

unsafe fn rough(s: &mut State, r_m: f64, at: (Option<f64>, Option<f64>)) {
    let w = s.world;
    if w == 0 { return; }
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32) as f64;
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let (mut x, mut z) = ((nx as f64 / 2.0 + ox as f64) * cs, (nz as f64 / 2.0 + oz as f64) * cs);
    let mut from = "the middle of the map";
    if let (Some(ax), Some(az)) = at {
        x = ax; z = az; from = "the place given";
    } else if let (Some(mb), Some(me)) = (peek::<usize>(w + W_MACHINES), peek::<usize>(w + W_MACHINES + 8)) {
        if mb != 0 && me >= mb + 8 {
            if let Some(m) = peek::<usize>(mb) {
                if let Some(fp) = peek::<usize>(m).and_then(|vt| peek::<usize>(vt + VT_POSITION)) {
                    let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(fp);
                    let mut pos = [0f64; 4];
                    position(&mut pos, m);
                    if pos[0].is_finite() && pos[2].is_finite() { x = pos[0] + r_m + 3.0; z = pos[2]; from = "beside the first machine"; }
                }
            }
        }
    }
    let f = w + W_FIELD;
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(BASE + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
    let (cx, cz, rc) = ((x / cs).floor() as i32 - ox, (z / cs).floor() as i32 - oz, (r_m / cs).ceil() as i32);
    let mut list: Vec<(Key, Rec)> = vec![];
    let (mut kinds, mut dens) = ([0u32; 8], 0f64);
    for iz in (cz - rc).max(0)..=(cz + rc).min(nz as i32 - 1) {
        for ix in (cx - rc).max(0)..=(cx + rc).min(nx as i32 - 1) {
            if (ix - cx).pow(2) + (iz - cz).pow(2) > rc * rc { continue; }
            let cell = iz as u32 * nx + ix as u32;
            let p = record(f, cell);
            if p.is_null() { continue; }
            let mut r: Rec = *p;
            let (li, h) = top_of(&r);
            if li < 0 { continue; }
            let mut k = Key { cell, sheet: -1, slot: 0 };
            key(&mut k, f, cell, h);
            if k.sheet >= 0 { continue; }
            let m = u32_at(&r, 12);
            kinds[((m >> 13) & 7) as usize] += 1;
            dens += u16_at(&r, 8) as f64 / 65535.0;
            r[8..10].copy_from_slice(&0u16.to_le_bytes());
            r[12..16].copy_from_slice(&(m & !0x00E0_E000).to_le_bytes());
            list.push((k, r));
        }
    }
    let _ = cpr;
    let n = list.len();
    // the lock is held by the caller (step), so the hook's try_lock would fail: list the cells here the way note() does
    let (now, due) = (s.now, s.ticks);
    for (k, r) in &list {
        let old = &*record(f, k.cell);
        let m_old = u32_at(old, 12);
        let (li, _) = top_of(old);
        let chunk = ((k.cell / nx) >> 5) * cpr + ((k.cell % nx) >> 5);
        add(s, chunk, k.cell, Entry { last: now, d0: 0, rest: u16_at(old, 8), kind0: ((m_old >> 13) & 7) as u8, mat0: ((m_old >> (8 * li.max(0))) & 31) as u8 }, due);
        s.n.seen += 1;
        IN_MOD.store(true, Ordering::Relaxed);
        let put_cover: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(T_PUT_COVER);
        put_cover(f, k, r);
        IN_MOD.store(false, Ordering::Relaxed);
    }
    crate::log(&format!("settle: rough: {n} cells within {r_m} m of x {x:.1} z {z:.1} ({from}) made bare and loose; before: mean density {:.2}, cells by plant kind {:?}", dens / n.max(1) as f64, kinds));
}
