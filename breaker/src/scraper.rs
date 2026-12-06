//! The Cat 637K (hauler variant `cat637`, mods/cat_637k) cuts soil and loads its own bowl. Build 26690600 only.
//! 2026-11-25. Offsets below were read statically that day (redec dump); NOTHING here has been seen in game.
//!
//! How to use it in game: hold the bed lever while the bowl is fully down and drive forward. The bowl cannot go
//! lower than down, so a held lever with the bed at rest is read as "cutting edge in the ground". Lever let go:
//! it carries. Tip the bowl to dump as before; a bowl that was full cuts again once it has been tipped.
//!
//! Each tick, for every hauler whose config has the scraper's wheel radius (1.111):
//!   - the cut plane is CUT under the line through the ground at the rear axle and at the front axle, taken at the
//!     cutting edge (EDGE_Z ahead of the rear unit's origin), so it grades like the real machine;
//!   - ground cells in a strip under the edge that stand above the plane lose their top layers down to it (hard
//!     materials stop the cut, a cell gives at most MAX_DEPTH a tick, plants on it go);
//!   - the volume goes into the bed with the game's own "fill m3" (0x140C365B0), which lays it in the bed's sheet
//!     up to the rail and books it; what it will not take is left in the ground and the bowl counts as full.
//! Haulers: libstdc++ deque at [world+0xC760], 0xFA0 bytes each. +0xBD0 config (wheel radius f32 at +0x60),
//! +0xB08 bed lever f32, +0xE74 bed angle rad, +0x4D8 speed m/s, front unit forward f32x4 +0xDA0 and position
//! f64x3 +0xDC0, rear unit right +0xDE0, forward +0xE00, position +0xE20.
//! Ground: record(F = world+0x1D78, cell) 0x211960 (32 bytes: base f32, +12 material bytes, +16 four thicknesses),
//! key 0x21E870 (sheet >= 0: a slab or tunnel cell, left alone), store 0x93AC60 (world, cell, record: keeps the
//! volume ledger and marks the mesh), water 0xC1A780 (world, cell), lock byte world+0xEE1A.
//! A line a second goes to dt_scraper.log (the game's working folder) while a scraper moves or its lever is held.
use super::{rd, BASE};
use std::io::Write;

const RADIUS: f32 = 1.111; // [wheels] radius of hauler_cat637.toml: how the variant is known
const EDGE_Z: f64 = 3.8; // cutting edge ahead of the rear unit's origin, m ? (from the side preview)
const REAR_AXLE_Z: f64 = -0.39;
const FRONT_AXLE_Z: f64 = -0.112;
const HALF_TRACK: f64 = 1.335;
const HALF_WIDTH: f64 = 1.55; // bowl floor half width
const HALF_LEN: f64 = 0.30;
const CUT: f32 = 0.15; // m under the wheel line
const MAX_DEPTH: f32 = 0.35; // m a cell may lose in one tick
const HOLD_TICKS: u32 = 8;

type Record = unsafe extern "win64" fn(*mut u8, u32) -> *const [u8; 32];
type Key = unsafe extern "win64" fn(*mut KeyOut, *mut u8, u32, f32) -> usize;
type Store = unsafe extern "win64" fn(*mut u8, u32, *const [u8; 32]);
type Water = unsafe extern "win64" fn(*mut u8, u32);
type Fill = unsafe extern "win64" fn(*mut u8, *const u8, u32, f64) -> f64;

#[repr(C)]
struct KeyOut {
    cell: u32,
    sheet: i32,
    slot: u32,
}

#[derive(Clone, Copy)]
struct State {
    held: u32,
    full: bool,
    loaded: f64,
    cut_ticks: u32,
}

static mut STATE: [State; 8] = [State { held: 0, full: false, loaded: 0.0, cut_ticks: 0 }; 8];

fn f32_at(r: &[u8; 32], o: usize) -> f32 {
    f32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]])
}

fn surface(r: &[u8; 32]) -> f32 {
    f32_at(r, 0) + (0..4).map(|l| f32_at(r, 16 + 4 * l).max(0.0)).sum::<f32>()
}

unsafe fn hard(w: *mut u8, m: u32) -> bool {
    let rows: *const u8 = rd(w, 0x15B0);
    let end: *const u8 = rd(w, 0x15B8);
    if rows.is_null() || (rows as usize) + (m as usize + 1) * 0x128 > end as usize {
        return true; // unknown material: leave it
    }
    rd::<u8>(rows.add(m as usize * 0x128), 0x20) != 0
}

/// The record with `depth` taken off its top layers, and what came off by material.
unsafe fn shave(w: *mut u8, r: &[u8; 32], mut depth: f32, cs2: f64, by: &mut [f64; 32]) -> ([u8; 32], f32) {
    let mut out = *r;
    let mats = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
    let mut took = 0.0f32;
    for l in (0..4).rev() {
        let t = f32_at(&out, 16 + 4 * l);
        if !(t > 0.0) {
            continue;
        }
        let m = (mats >> (8 * l)) & 0x1F;
        if hard(w, m) {
            break;
        }
        let d = t.min(depth);
        out[16 + 4 * l..20 + 4 * l].copy_from_slice(&(t - d).to_le_bytes());
        by[m as usize] += d as f64 * cs2;
        took += d;
        depth -= d;
        if depth <= 1.0e-5 {
            break;
        }
    }
    if took > 0.0 {
        out[12..16].copy_from_slice(&(mats & !0x00E0_E000).to_le_bytes()); // the plant on it goes
    }
    (out, took)
}

unsafe fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("dt_scraper.log") {
        let _ = writeln!(f, "{line}");
    }
}

unsafe fn v3(p: *const u8, o: usize) -> [f64; 3] {
    [rd::<f32>(p, o) as f64, rd::<f32>(p, o + 4) as f64, rd::<f32>(p, o + 8) as f64]
}

unsafe fn one(w: *mut u8, h: *const u8, st: &mut State, t: i32) {
    let angle: f32 = rd(h, 0xE74);
    let lever: f32 = rd(h, 0xB08);
    let speed: f32 = rd(h, 0x4D8);
    if !(angle.is_finite() && lever.is_finite() && speed.is_finite()) {
        return;
    }
    if angle.abs() > 0.17 {
        st.full = false; // tipped: it is being emptied
        st.loaded = 0.0;
    }
    st.held = if lever.abs() > 0.3 && angle.abs() < 0.01 { st.held + 1 } else { 0 };
    if (speed.abs() > 0.3 || lever.abs() > 0.05) && t % 60 == 0 {
        log(&format!(
            "tick {t} lever {lever:.2} bed {:.1} deg speed {speed:.2} held {} loaded {:.2} m3 full {} cut ticks {}",
            angle.to_degrees(),
            st.held,
            st.loaded,
            st.full,
            st.cut_ticks
        ));
    }
    if st.held < HOLD_TICKS || st.full || speed < 0.3 || rd::<u8>(w, 0xEE1A) != 0 {
        return;
    }
    let (nx, nz): (u32, u32) = (rd(w, 0x1DB0), rd(w, 0x1DB4));
    let cs: f32 = rd(w, 0x1DC0);
    let (ox, oz): (i32, i32) = (rd(w, 0x1DD0), rd(w, 0x1DD4));
    if nx == 0 || nz == 0 || !(cs > 0.05 && cs < 2.0) {
        return;
    }
    let cs = cs as f64;
    let pr: [f64; 3] = [rd(h, 0xE20), rd(h, 0xE28), rd(h, 0xE30)];
    let pf: [f64; 3] = [rd(h, 0xDC0), rd(h, 0xDC8), rd(h, 0xDD0)];
    let (rr, fr, ff) = (v3(h, 0xDE0), v3(h, 0xE00), v3(h, 0xDA0));
    if !(pr[0].is_finite() && pr[2].is_finite() && pf[0].is_finite() && pf[2].is_finite()) {
        return;
    }
    let f = w.add(0x1D78);
    let record: Record = core::mem::transmute(BASE + 0x211960);
    let key: Key = core::mem::transmute(BASE + 0x21E870);
    let cell_at = |x: f64, z: f64| -> Option<u32> {
        let (ix, iz) = ((x / cs).floor() as i64 - ox as i64, (z / cs).floor() as i64 - oz as i64);
        if ix < 0 || iz < 0 || ix >= nx as i64 || iz >= nz as i64 {
            None
        } else {
            Some(iz as u32 * nx + ix as u32)
        }
    };
    let ground = |x: f64, z: f64| -> Option<f32> {
        let p = record(f, cell_at(x, z)?);
        if p.is_null() {
            None
        } else {
            Some(surface(&*p))
        }
    };
    // the wheel line: mean ground under the two rear wheels and under the two front wheels
    let axle = |p: &[f64; 3], fw: &[f64; 3], rt: &[f64; 3], z: f64| -> Option<(f64, f64, f32)> {
        let (cx, cz) = (p[0] + fw[0] * z, p[2] + fw[2] * z);
        let a = ground(cx + rt[0] * HALF_TRACK, cz + rt[2] * HALF_TRACK)?;
        let b = ground(cx - rt[0] * HALF_TRACK, cz - rt[2] * HALF_TRACK)?;
        Some((cx, cz, (a + b) * 0.5))
    };
    let Some((ax, az, ha)) = axle(&pr, &fr, &rr, REAR_AXLE_Z) else { return };
    let Some((bx, bz, hb)) = axle(&pf, &ff, &rr, FRONT_AXLE_Z) else { return };
    let span = ((bx - ax).powi(2) + (bz - az).powi(2)).sqrt();
    if !(span > 4.0 && span < 20.0) {
        return;
    }
    let target = ha + (hb - ha) * ((EDGE_Z - REAR_AXLE_Z) / span) as f32 - CUT;
    let (ex, ez) = (pr[0] + fr[0] * EDGE_Z, pr[2] + fr[2] * EDGE_Z);
    // cells under the edge
    let mut cells: Vec<u32> = Vec::with_capacity(96);
    let step = cs * 0.5;
    let mut a = -HALF_WIDTH;
    while a <= HALF_WIDTH {
        let mut b = -HALF_LEN;
        while b <= HALF_LEN {
            if let Some(c) = cell_at(ex + rr[0] * a + fr[0] * b, ez + rr[2] * a + fr[2] * b) {
                if !cells.contains(&c) {
                    cells.push(c);
                }
            }
            b += step;
        }
        a += step;
    }
    let cs2 = cs * cs;
    let mut by = [0.0f64; 32];
    let mut plan: Vec<(u32, [u8; 32], f32)> = Vec::with_capacity(cells.len());
    for c in cells {
        let p = record(f, c);
        if p.is_null() {
            continue;
        }
        let r = *p;
        let hs = surface(&r);
        if !(hs > target + 0.01) {
            continue;
        }
        let mut k = KeyOut { cell: c, sheet: -1, slot: 0 };
        key(&mut k, f, c, hs);
        if k.sheet >= 0 {
            continue;
        }
        let (_, took) = shave(w, &r, (hs - target).min(MAX_DEPTH), cs2, &mut by);
        if took > 0.0 {
            plan.push((c, r, took));
        }
    }
    let want: f64 = by.iter().sum();
    if !(want > 1.0e-6) {
        return;
    }
    let fill: Fill = core::mem::transmute(BASE + 0xC365B0);
    let mut laid = 0.0f64;
    for (m, v) in by.iter().enumerate() {
        if *v > 0.0 {
            let got = fill(w, h, m as u32, *v);
            if got.is_finite() && got > 0.0 {
                laid += got.min(*v);
            }
        }
    }
    let share = (laid / want).clamp(0.0, 1.0) as f32;
    if share < 0.9 {
        st.full = true;
        log(&format!("tick {t} the bowl took {laid:.4} of {want:.4} m3: full at {:.2} m3", st.loaded + laid));
    }
    if share <= 0.0 {
        return;
    }
    let store: Store = core::mem::transmute(BASE + 0x93AC60);
    let water: Water = core::mem::transmute(BASE + 0xC1A780);
    let mut scrap = [0.0f64; 32];
    for (c, r, took) in plan {
        let (out, _) = shave(w, &r, took * share, cs2, &mut scrap);
        store(w, c, &out);
        water(w, c);
    }
    st.loaded += laid;
    st.cut_ticks += 1;
}

pub unsafe fn tick(w: *mut u8) {
    let d: *const u8 = rd(w, 0xC760);
    if d.is_null() {
        return;
    }
    let t: i32 = rd(w, 0xF804);
    let mut node: *const u8 = rd(d, 0x28);
    let last: *const u8 = rd(d, 0x48);
    let fin: *const u8 = rd(d, 0x30);
    let mut i = 0usize;
    while !node.is_null() && (node as usize) <= (last as usize) && i < 8 {
        let h: *const u8 = rd(node, 0);
        node = node.add(8);
        if h.is_null() || h == fin {
            break;
        }
        let cfg: *const u8 = rd(h, 0xBD0);
        if !cfg.is_null() && (rd::<f32>(cfg, 0x60) - RADIUS).abs() < 0.002 {
            let mut st = STATE[i];
            one(w, h, &mut st, t);
            STATE[i] = st;
        }
        i += 1;
    }
}
