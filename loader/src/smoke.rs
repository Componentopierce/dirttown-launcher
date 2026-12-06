//! Diesel exhaust smoke, made with the game's own dust puffs.
//!
//! Read statically 2026-11-24, build 26690600 (analysis/exhaust_smoke_re.md); RVAs:
//!   The game keeps one list of camera-facing puffs, `std::vector<Puff>` at world+0xf738 (begin), +0xf740 (end),
//!   +0xf748 (capacity end), 0x60 bytes a puff, 32 byte aligned. Its memory comes from 0x145e490(size, align) and goes
//!   back through 0x145e3c0(ptr, size, align). Wheel dust (off in the stock look.toml) and water splashes both go in it.
//!   0x9cacb0(World*) ages and moves the puffs every world step (dt 1/60, drag 2.5/s) and the renderer draws the list
//!   with dust_vs / dust_fs (lit, shadowed, depth tested). Neither looks at `dust.on`: that switch only stops the
//!   game's own spawning. Colour, alpha, size, life, lift and growth are per puff.
//!     +0x00 f64[4] position      +0x20 f32[4] velocity     +0x30 f32 age      +0x34 f32 life     +0x38 f32 size
//!     +0x3c f32[3] rgb           +0x48 f32 vertical acceleration              +0x4c f32 growth per second
//!     +0x50 f32 alpha multiplier
//!   Machines: `std::vector<Machine*>` at world+0xe8c0 / +0xe8c8. On every class: +0x8b8 f32 rpm, +0x8bc u8 engine
//!   state (2 = running), +0x4e0 f32 signed throttle, +0x4d8 f32 signed forward speed, +0x8d4 f32 extra rpm demand.
//!   Virtuals: slot 5 config (idle rpm +0x60, max rpm +0x5c, top speed +0x6c), slot 6 has_engine, slot 17
//!   position(out, this), slot 20 forward(out, this).
//! So this module hooks 0x9cacb0, lets the game update its puffs, then appends puffs at each running machine's stacks.
//! The game has no engine load figure; `load` in profiles.toml lists the stand-ins used.
//! Settings and per-mesh stacks: exhaust/profiles.toml of the mod `exhaust_smoke` (tools/build_exhaust_profiles.py).
//! Seen in game: see the README. Until then every address above is as read, not as run.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

const RVA_PUFF_UPDATE: usize = 0x9cacb0;
const RVA_ALIGNED_NEW: usize = 0x145e490;
const RVA_ALIGNED_DELETE: usize = 0x145e3c0;
const W_MACHINES: usize = 0xe8c0;
const W_PUFFS: usize = 0xf738;
const PUFF: usize = 0x60;
const M_RPM: usize = 0x8b8;
const M_STATE: usize = 0x8bc;
const M_THROTTLE: usize = 0x4e0;
const M_SPEED: usize = 0x4d8;
const M_DEMAND: usize = 0x8d4;
const DT: f32 = 1.0 / 60.0;

#[link(name = "kernel32")]
extern "system" {
    fn ReadProcessMemory(process: isize, addr: *const c_void, buf: *mut c_void, len: usize, read: *mut usize) -> i32;
}
/// A read that fails instead of faulting (for pointers that were only read out of the game, never checked).
unsafe fn peek<T: Copy>(addr: usize) -> Option<T> {
    let mut v = std::mem::MaybeUninit::<T>::uninit();
    let mut n = 0usize;
    if addr < 0x10000 || ReadProcessMemory(-1, addr as *const c_void, v.as_mut_ptr() as *mut c_void, std::mem::size_of::<T>(), &mut n) == 0 || n != std::mem::size_of::<T>() {
        return None;
    }
    Some(v.assume_init())
}
unsafe fn peek_bytes(addr: usize, len: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; len];
    let mut n = 0usize;
    if addr < 0x10000 || ReadProcessMemory(-1, addr as *const c_void, v.as_mut_ptr() as *mut c_void, len, &mut n) == 0 || n != len {
        return None;
    }
    Some(v)
}

#[derive(serde::Deserialize, Clone, Copy)]
#[serde(default)]
struct Look {
    rate: f32,
    size: f32,
    grow: f32,
    speed: f32,
    rise: f32,
    life: f32,
    grey: f32,
    alpha: f32,
    count: f32,
}
impl Default for Look {
    fn default() -> Self {
        Look { rate: 8.0, size: 0.08, grow: 0.2, speed: 1.5, rise: 1.0, life: 1.5, grey: 0.5, alpha: 0.4, count: 24.0 }
    }
}
fn mix(a: &Look, b: &Look, t: f32) -> Look {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Look { rate: l(a.rate, b.rate), size: l(a.size, b.size), grow: l(a.grow, b.grow), speed: l(a.speed, b.speed), rise: l(a.rise, b.rise),
           life: l(a.life, b.life), grey: l(a.grey, b.grey), alpha: l(a.alpha, b.alpha), count: b.count }
}
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct States {
    idle: Look,
    drive: Look,
    operate: Look,
    start: Look,
}
#[derive(serde::Deserialize)]
#[serde(default)]
struct Settings {
    enabled: bool,
    max_puffs: usize,
    forward_sign: f32,
    light: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: true, max_puffs: 9000, forward_sign: 1.0, light: 1.0 }
    }
}
#[derive(serde::Deserialize)]
#[serde(default)]
struct Load {
    throttle_over_revs: f32,
    step: f32,
    step_size: f32,
    step_fade: f32,
    lugging: f32,
    revs_standing: f32,
    work_demand: f32,
}
impl Default for Load {
    fn default() -> Self {
        Load { throttle_over_revs: 1.4, step: 1.0, step_size: 0.25, step_fade: 0.7, lugging: 0.6, revs_standing: 1.0, work_demand: 0.7 }
    }
}
#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct MeshProfile {
    scale: f32,
    dir: [f32; 3],
    stacks: Vec<[f32; 3]>,
}
impl Default for MeshProfile {
    fn default() -> Self {
        MeshProfile { scale: 1.0, dir: [0.0, 1.0, 0.0], stacks: vec![[0.0, 2.0, 0.0]] }
    }
}
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Profiles {
    settings: Settings,
    state: States,
    load: Load,
    mesh: HashMap<String, MeshProfile>,
}

struct Per {
    acc: f32,
    prev_throttle: f32,
    burst: f32,
    prev_state: u8,
    profile: Option<MeshProfile>,
    seen: u32,
}
struct Smoke {
    p: Profiles,
    per: HashMap<usize, Per>,
    rng: u64,
    tick: u32,
    emitted: u64,
    said: bool,
    /// test mode from mods\smoke.cmd: every engine counts as running with this throttle and load
    force: Option<(f32, f32)>,
    start_all: bool,
    paused: bool,
    axes: bool,
}
static SMOKE: Mutex<Option<Smoke>> = Mutex::new(None);
static mut T_UPDATE: usize = 0;
static mut BASE: usize = 0;

pub unsafe fn init(base: usize) -> String {
    let Some(text) = crate::data::game_file("exhaust/profiles.toml") else {
        return "smoke: off (the mod exhaust_smoke is not loaded: no exhaust/profiles.toml)".to_string();
    };
    let p: Profiles = match toml::from_str(&String::from_utf8_lossy(&text)) {
        Ok(p) => p,
        Err(e) => return format!("smoke: off, exhaust/profiles.toml does not parse ({})", e.to_string().lines().next().unwrap_or("")),
    };
    if !p.settings.enabled {
        return "smoke: off (enabled = false in exhaust/profiles.toml)".to_string();
    }
    BASE = base;
    let n = p.mesh.len();
    if let Ok(mut g) = SMOKE.lock() {
        *g = Some(Smoke { p, per: HashMap::new(), rng: 0x9E37_79B9_7F4A_7C15, tick: 0, emitted: 0, said: false, force: None, start_all: false, paused: false, axes: false });
    }
    match crate::detour(base + RVA_PUFF_UPDATE, h_update as usize) {
        Ok(t) => {
            T_UPDATE = t;
            format!("smoke: on, {n} mesh profiles; the puff update 0x9cacb0 is hooked. Not yet tuned by eye.")
        }
        Err(e) => format!("smoke: off, the puff update could not be hooked ({e})"),
    }
}

fn rnd(s: &mut u64) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    ((*s >> 40) as f32) / 16_777_216.0
}

/// The mesh a machine is drawn with, as a file stem: the config holds its path as a std::string at an offset that
/// differs by class, so the first string in the config that ends in ".mesh" is taken.
unsafe fn mesh_stem(cfg: usize) -> Option<String> {
    for off in (0..0xc00).step_by(8) {      // the dozer class keeps it at +0x930 (seen 2026-11-24)
        let Some(ptr) = peek::<usize>(cfg + off) else { break };
        let Some(len) = peek::<usize>(cfg + off + 8) else { break };
        if !(6..260).contains(&len) || (ptr != cfg + off + 16 && len < 16) && ptr < 0x10000 {
            continue;
        }
        let Some(b) = peek_bytes(ptr, len) else { continue };
        if b.ends_with(b".mesh") && b.iter().all(|c| (0x20..0x7f).contains(c)) {
            let s = String::from_utf8_lossy(&b).replace('\\', "/");
            let name = s.rsplit('/').next().unwrap_or(&s);
            return Some(name[..name.len() - 5].to_string());
        }
    }
    None
}

unsafe fn push_puff(world: usize, puff: &[u8; PUFF]) -> bool {
    let v = world + W_PUFFS;
    let (begin, end, cap) = (*(v as *const usize), *((v + 8) as *const usize), *((v + 16) as *const usize));
    if end + PUFF > cap {
        // grow as a std::vector does, with the game's own aligned allocator
        let n = (end - begin) / PUFF;
        let new_n = (n * 2).max(256);
        let alloc: unsafe extern "system" fn(usize, usize) -> usize = std::mem::transmute(BASE + RVA_ALIGNED_NEW);
        let free: unsafe extern "system" fn(usize, usize, usize) = std::mem::transmute(BASE + RVA_ALIGNED_DELETE);
        let nb = alloc(new_n * PUFF, 0x20);
        if nb == 0 {
            return false;
        }
        if n > 0 {
            std::ptr::copy_nonoverlapping(begin as *const u8, nb as *mut u8, n * PUFF);
        }
        if begin != 0 {
            free(begin, cap - begin, 0x20);
        }
        *(v as *mut usize) = nb;
        *((v + 8) as *mut usize) = nb + n * PUFF;
        *((v + 16) as *mut usize) = nb + new_n * PUFF;
    }
    let end = *((v + 8) as *const usize);
    std::ptr::copy_nonoverlapping(puff.as_ptr(), end as *mut u8, PUFF);
    *((v + 8) as *mut usize) = end + PUFF;
    true
}

unsafe fn emit(world: usize, s: &mut Smoke) {
    let puffs = (*((world + W_PUFFS + 8) as *const usize)).wrapping_sub(*((world + W_PUFFS) as *const usize)) / PUFF;
    let (mb, me) = (*((world + W_MACHINES) as *const usize), *((world + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    s.tick = s.tick.wrapping_add(1);
    let tick = s.tick;
    if tick % 30 == 0 {
        // A test lever, read twice a second: a text file mods\smoke.cmd holding one word. `idle`, `drive` or `operate`
        // make every engine count as running in that state (to see stacks and looks without driving); `start` gives every
        // machine one starting burst; `off` stops all smoke; `auto` goes back to the real engine state. The file is deleted.
        if let Some(st) = crate::STATE.get() {
            let p = st.game.join("mods").join("smoke.cmd");
            if let Ok(text) = std::fs::read_to_string(&p) {
                let _ = std::fs::remove_file(&p);
                match text.trim() {
                    "idle" => { s.force = Some((0.0, 0.0)); s.paused = false; }
                    "drive" => { s.force = Some((0.75, 0.15)); s.paused = false; }
                    "operate" => { s.force = Some((1.0, 1.0)); s.paused = false; }
                    "start" => s.start_all = true,
                    "off" => s.paused = true,
                    "auto" => { s.force = None; s.paused = false; s.axes = false; }
                    // three still markers on every machine, to read its frame off a picture: white 2.5 m over the origin,
                    // red 3 m toward model +z (forward), blue 2 m toward model +x (left)
                    "axes" => { s.axes = true; s.paused = false; }
                    other => crate::log(&format!("smoke: smoke.cmd word not understood: {other}")),
                }
                crate::log(&format!("smoke: test command `{}`; {} puffs in the game's list, {} appended so far", text.trim(), puffs, s.emitted));
            }
        }
    }
    if s.paused {
        return;
    }
    let (force, start_all, axes) = (s.force, s.start_all, s.axes);
    s.start_all = false;
    for i in 0..(me - mb) / 8 {
        let m = *((mb + i * 8) as *const usize);
        let Some(vt) = peek::<usize>(m) else { continue };
        if vt < BASE || vt > BASE + 0x2000000 {
            continue;
        }
        let has_engine: unsafe extern "system" fn(usize) -> u8 = std::mem::transmute(*((vt + 0x30) as *const usize));
        if has_engine(m) == 0 {
            continue;
        }
        let state = *((m + M_STATE) as *const u8);
        let per = s.per.entry(m).or_insert(Per { acc: 0.0, prev_throttle: 0.0, burst: 0.0, prev_state: state, profile: None, seen: tick });
        per.seen = tick;
        let started = (state == 2 && per.prev_state != 2) || start_all;
        per.prev_state = state;
        if state != 2 && force.is_none() && !start_all && !axes {
            continue;
        }
        let config: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(*((vt + 0x28) as *const usize));
        let cfg = config(m);
        if cfg == 0 {
            continue;
        }
        if per.profile.is_none() {
            let stem = mesh_stem(cfg);
            // no mesh name in the config (a stock machine's is blanked once loaded): the class name names the stock mesh
            let class = peek::<usize>(m + 8).and_then(|p| peek_bytes(p, 24)).map(|b| {
                let s0 = String::from_utf8_lossy(&b).split(' ').next().unwrap_or("").to_string();
                s0.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_').to_string()
            });
            let stem = stem.or_else(|| class.filter(|c| s.p.mesh.contains_key(c)));
            let prof = stem.as_ref().and_then(|k| s.p.mesh.get(k)).or_else(|| s.p.mesh.get("default")).cloned().unwrap_or_default();
            crate::log(&format!("smoke: machine {i} draws {} -> {} stack(s){}", stem.as_deref().unwrap_or("(no mesh name found)"), prof.stacks.len(),
                                if stem.as_ref().map_or(true, |k| !s.p.mesh.contains_key(k)) { ", default profile" } else { "" }));
            if stem.is_none() {
                // say what strings the config does hold, so the mesh name's place can be found for this class
                let mut found = Vec::new();
                for off in (0..0xc00).step_by(8) {
                    let (Some(ptr), Some(len)) = (peek::<usize>(cfg + off), peek::<usize>(cfg + off + 8)) else { break };
                    if (3..260).contains(&len) {
                        if let Some(b) = peek_bytes(ptr, len) {
                            if b.iter().all(|c| (0x20..0x7f).contains(c)) {
                                found.push(format!("+{off:#x} {}", String::from_utf8_lossy(&b)));
                            }
                        }
                    }
                    if found.len() >= 14 { break; }
                }
                let name = peek::<usize>(m + 8).and_then(|p| peek_bytes(p, 24)).map(|b| String::from_utf8_lossy(&b).split(' ').next().unwrap_or("").to_string());
                crate::log(&format!("smoke:   class name at machine+8: {:?}; strings in its config: {}", name, found.join(" | ")));
            }
            per.profile = Some(prof);
        }
        let prof = per.profile.clone().unwrap_or_default();
        let (rpm, thr, speed, demand) = (*((m + M_RPM) as *const f32), *((m + M_THROTTLE) as *const f32), *((m + M_SPEED) as *const f32), *((m + M_DEMAND) as *const f32));
        let (idle, max, top) = (*((cfg + 0x60) as *const f32), *((cfg + 0x5c) as *const f32), *((cfg + 0x6c) as *const f32));
        if !(rpm.is_finite() && thr.is_finite() && speed.is_finite()) {
            continue;
        }
        let revs = if max > idle + 1.0 { ((rpm - idle) / (max - idle)).clamp(0.0, 1.0) } else { 0.0 };
        let t = force.map_or(thr.abs().min(1.0), |f| f.0);
        let revs = if force.is_some() { t * 0.8 } else { revs };
        // load, from the stand-ins in [load]
        let l = &s.p.load;
        if t - per.prev_throttle > l.step_size {
            per.burst = 1.0;
        }
        per.prev_throttle += (t - per.prev_throttle) * 0.2;
        per.burst = (per.burst - DT / l.step_fade.max(0.05)).max(0.0);
        let mut load = (t - revs).max(0.0) * l.throttle_over_revs + per.burst * l.step;
        if t > 0.6 && top > 0.5 && speed.abs() < 0.25 * top {
            load += l.lugging;
        }
        if t < 0.1 {
            load += (revs - 0.2).max(0.0) * l.revs_standing;
        }
        if demand.is_finite() && demand > 0.0 {
            load += demand.min(1.0) * l.work_demand;
        }
        let load = force.map_or(load.clamp(0.0, 1.0), |f| f.1);
        let look = mix(&mix(&s.p.state.idle, &s.p.state.drive, (t * 1.5).min(1.0).max(revs * 0.6)), &s.p.state.operate, load);

        // where the machine is: position and forward from its virtuals, up taken as the world's
        let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
        let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(*((vt + 0x88) as *const usize));
        let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(*((vt + 0xa0) as *const usize));
        position(&mut pos, m);
        forward(&mut fwd, m);
        let fs = s.p.settings.forward_sign;
        let f = [fwd[0] * fs, fwd[1] * fs, fwd[2] * fs];
        let fl = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        if !(fl > 0.5 && fl < 1.5) || !pos[0].is_finite() {
            continue;
        }
        let left = [f[2] / fl, 0.0, -f[0] / fl]; // up x forward, +x of the model is its left
        let up = [f[1] * left[2] - f[2] * left[1], f[2] * left[0] - f[0] * left[2], f[0] * left[1] - f[1] * left[0]];
        let at = |v: [f32; 3]| [left[0] * v[0] + up[0] * v[1] + f[0] * v[2], left[1] * v[0] + up[1] * v[1] + f[1] * v[2], left[2] * v[0] + up[2] * v[1] + f[2] * v[2]];

        if axes {
            if tick % 4 == 0 {
                for (v, rgb) in [([0.0f32, 2.5, 0.0], [1.0f32, 1.0, 1.0]), ([0.0, 2.5, 3.0], [1.0, 0.1, 0.1]), ([2.0, 2.5, 0.0], [0.1, 0.2, 1.0])] {
                    let o = at(v);
                    let mut b = [0u8; PUFF];
                    let p = b.as_mut_ptr();
                    *(p as *mut [f64; 4]) = [pos[0] + o[0] as f64, pos[1] + o[1] as f64, pos[2] + o[2] as f64, pos[3]];
                    *(p.add(0x34) as *mut f32) = 0.35;
                    *(p.add(0x38) as *mut f32) = 0.22;
                    *(p.add(0x3c) as *mut [f32; 3]) = rgb;
                    *(p.add(0x50) as *mut f32) = 1.0;
                    push_puff(world, &b);
                }
            }
            continue;
        }
        let mut count = 0usize;
        per.acc += look.rate * prof.scale.sqrt() * DT;
        while per.acc >= 1.0 {
            per.acc -= 1.0;
            count += 1;
        }
        let jobs: [(usize, Look); 2] = [(count, look), (if started { s.p.state.start.count as usize } else { 0 }, s.p.state.start)];
        for (n, lk) in jobs {
            for _ in 0..n {
                if puffs + (s.emitted as usize % 64) > s.p.settings.max_puffs {
                    break;
                }
                for st in &prof.stacks {
                    let o = at(*st);
                    let d = at(prof.dir);
                    let j = |r: &mut u64, k: f32| (rnd(r) - 0.5) * k;
                    let sp = lk.speed * (0.8 + 0.4 * rnd(&mut s.rng));
                    let mut b = [0u8; PUFF];
                    let p = b.as_mut_ptr();
                    *(p as *mut [f64; 4]) = [pos[0] + o[0] as f64, pos[1] + o[1] as f64, pos[2] + o[2] as f64, pos[3]];
                    *(p.add(0x20) as *mut [f32; 4]) = [d[0] * sp + f[0] * speed * 0.5 + j(&mut s.rng, 0.5), d[1] * sp + j(&mut s.rng, 0.4), d[2] * sp + f[2] * speed * 0.5 + j(&mut s.rng, 0.5), 0.0];
                    *(p.add(0x30) as *mut f32) = 0.0;
                    *(p.add(0x34) as *mut f32) = lk.life * (0.75 + 0.5 * rnd(&mut s.rng));
                    *(p.add(0x38) as *mut f32) = lk.size * prof.scale * (0.8 + 0.4 * rnd(&mut s.rng));
                    let g = (lk.grey * s.p.settings.light * (0.9 + 0.2 * rnd(&mut s.rng))).clamp(0.0, 1.0);
                    *(p.add(0x3c) as *mut [f32; 3]) = [g, g, g * 1.02];
                    *(p.add(0x48) as *mut f32) = lk.rise;
                    *(p.add(0x4c) as *mut f32) = lk.grow * prof.scale;
                    *(p.add(0x50) as *mut f32) = lk.alpha.clamp(0.0, 1.0);
                    if push_puff(world, &b) {
                        s.emitted += 1;
                    }
                }
            }
        }
    }
    if tick % 600 == 0 {
        s.per.retain(|_, p| tick.wrapping_sub(p.seen) < 600); // machines that are gone
    }
    if !s.said && s.emitted > 0 {
        s.said = true;
        crate::log("smoke: first puffs appended to the game's list");
    }
}

unsafe extern "system" fn h_update(world: usize, b: usize, c: usize, d: usize) -> usize {
    // only the first argument was read as used; the other register arguments are handed on untouched all the same
    let orig: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_UPDATE);
    let r = orig(world, b, c, d);
    if world != 0 {
        if let Ok(mut g) = SMOKE.try_lock() {
            if let Some(s) = g.as_mut() {
                emit(world, s);
            }
        }
    }
    r
}
