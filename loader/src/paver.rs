//! Asphalt paver: a machine takes up roadmix lying in front of it and leaves a flat asphalt mat behind its screed.
//!
//! The game has no paver, and asphalt is a `hard` material that nothing in the game digs, tips or packs. Written
//! 2026-11-25 for build 26690600 (PE TimeDateStamp 1794786249). NEVER RUN IN THE GAME: this file was compiled and its
//! arithmetic unit tested, nothing more. Every address is an RVA; each carries how it was found and one of
//!   LIVE   = an earlier README section says it was seen behaving so in a running game,
//!   STATIC = read in the disassembly only,
//!   GUESS  = inferred.
//!
//! Hook
//!   0xa4f990  script step (World*), called once a world tick from 0xba9a70 on the sim thread. LIVE as a hook point
//!             (analysis/autopilot_re.md, 2026-11-24: a Frida hook fired once a tick with rcx = world); never hooked
//!             with retour before. Chosen because the game's own `[[deposit]]` rows call the dump function from inside
//!             it (0x140a51847), so a dump made right after it returns is in the game's own context, and because the
//!             settle and blower modules share the hook on 0xba9a70 and are not to be edited. Its first test is
//!             `cmp byte [world], 0` (STATIC, read 2026-11-25 in redec/disasm): a nonzero byte skips the game's own
//!             deposits, so this module does nothing then either and says so once.
//! Ground (terrain field F = world + 0x1d78)
//!   0x956320  dump(World*, f32 x, f32 z, f32 radius, u32 material, f32 m3). STATIC (analysis/concrete/notes.md
//!             2026-11-23, read again 2026-11-25 in redec/structured/14095): collects the cells whose centre
//!             ((first + i + 0.5) * cell size) lies within the radius, skips a block whose busy byte is set and
//!             everything while world+0xee1a is set, adds m3 / (cells * cell size^2) to each through the layer add
//!             0x12bcd40 and the cell write 0x224180, moves standing water off (0xc1a780) and adds m3 to the ledger.
//!             It has no material test, so it takes asphalt. Called here once a cell: at a cell's centre with a radius
//!             of 0.4 cells it collects exactly that cell, so each cell gets its own thickness and the mat can be
//!             level instead of a copy of the ground. It writes the ground record only, never a sheet.
//!   0x211960  record(F, cell) -> *Cell32. LIVE (settle.rs calls it; README "Resting soil", seen 2026-11-24).
//!   0x21e870  key(out 12 bytes, F, cell, f32 height). LIVE (settle.rs). sheet >= 0: the surface is a slab or a bridge.
//!   0x225ee0  put(F, key, record). The function and its arguments are LIVE as a pass-through (settle.rs hooks it and
//!             hands the game's own calls on); a call with a record built here is STATIC (blower.rs does the same and
//!             has never run). Used only to take roadmix away under the hopper mouth.
//!   Cell32, 32 bytes: +0 f32 base, +8 u16 density, +12 u32 materials (5 bits a layer in each byte, layer 0 the
//!             bottom), +16 four f32 thicknesses. LIVE (settle.rs; the levelling notes read 49 of 49 heights right).
//!   world +0x1db0 cells a row, +0x1db4 rows, +0x1db8 blocks a row, +0x1dc0 f32 cell size, +0x1dd0 / +0x1dd4 first
//!             cell, +0xee1a u8 no edits, +0xeee0 block info (0x40 a block, +44 busy). LIVE (settle.rs reads them).
//!   world +0x15b0 material rows, 0x128 bytes, a std::string name first. LIVE (settle.rs logs the names).
//!   world +0x13160 double* ledger, m3 a material (end at +0x13168). STATIC (notes.md; 0x93ac60 and dump write it).
//!             Written here by hand for the roadmix taken up (the dump adds the asphalt itself). `keep_ledger`.
//! Machines
//!   world +0xe8c0 std::vector<Machine*>. LIVE (autopilot_re.md). machine +0 vtable; the dozer class's is 0x163c6d0,
//!             LIVE (autopilot_re.md "Vtable RVAs seen live").
//!   vtable +0x28 config(this). LIVE as "did not fault" (README "Smoke: first runs in game"); the dozer keeps its
//!             mesh path at config+0x930, LIVE (same section). A variant's path is only kept by the patched class
//!             loaders (README "Variants of any class"); if the string is blank the paver is not recognised.
//!   vtable +0x88 position(out f64[4], this), +0xa0 forward(out f32[4], this). LIVE (autopilot_re.md: checked against
//!             site rows; x east, y up, z north). That the dozer's origin is the middle of its tracks and that the
//!             config's hull boxes are in that frame with +z forward is from tools/swarm_dozer.py. STATIC.
//!   world +0xea88 input records, 0x58 bytes, same index as the machine list, +0x08 f32 lift (positive raises).
//!             Place, size and reset LIVE; the meaning of +0x08 for a dozer blade STATIC (autopilot_re.md, "medium to
//!             high"). The record of the seated machine is filled before the world tick, so it is read as is.
//!   Speed is taken from the change of position, not from machine+0x4d8.
//!
//! What a tick does, for every dozer-class machine whose mesh is `mesh`:
//!   feed   while it moves forward, ground cells in a box at the hopper's front edge whose TOP layer is the mix lose
//!          it down to `leave_m`, at most `pickup_m3_s`, into a hopper counter of `hopper_m3`. Mix that still lies as
//!          grains is not seen; it is taken once the game has settled it into the ground.
//!   lay    while the screed is down and it moves forward, the line `screed_back_m` behind the origin is stepped by
//!          distance (half a cell at the faster end of the line, whatever the tick rate or speed). Each new row is laid
//!          to a level: a plane fitted to the ground as it was before paving, `straightedge_m` along the path and the
//!          strip's width across, plus `mat_m`. Humps get less, hollows more (at most `max_fill_m`), a cell is paved
//!          once a pass, and every cell is paid for out of the hopper: no mix, no mat.
//!   screed "lever": the blade-lower input (lift under -0.5) sets it down, the blade-raise input (over 0.5) lifts it.
//!          "always": down whenever the machine moves forward. Lifting it ends the pass.
//! Settings: paver/paver.toml of a loaded mod (mods/_rc_paver_laying). Without that file the module hooks nothing.
//! Test lever: mods\paver.cmd (status, fill N, down, up).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::Mutex;

// ------------------------------------------------------------------ the arithmetic (no game in it, unit tested)

/// The ground grid, as the game's dump function uses it: cell = floor(x / cs) - first, centre = (first + i + 0.5) * cs.
#[derive(Clone, Copy, Debug)]
pub struct Grid {
    pub cs: f64,
    pub ox: i32,
    pub oz: i32,
    pub nx: u32,
    pub nz: u32,
}
impl Grid {
    pub fn cell_at(&self, x: f64, z: f64) -> Option<u32> {
        let (ix, iz) = ((x / self.cs).floor() as i64 - self.ox as i64, (z / self.cs).floor() as i64 - self.oz as i64);
        (ix >= 0 && iz >= 0 && ix < self.nx as i64 && iz < self.nz as i64).then(|| iz as u32 * self.nx + ix as u32)
    }
    pub fn centre(&self, cell: u32) -> (f64, f64) {
        let (ix, iz) = ((cell % self.nx) as i64 + self.ox as i64, (cell / self.nx) as i64 + self.oz as i64);
        ((ix as f64 + 0.5) * self.cs, (iz as f64 + 0.5) * self.cs)
    }
}

/// What the mat code needs of the ground.
pub trait Ground {
    fn grid(&self) -> Grid;
    /// Surface height of a cell, or None where nothing may be paved (off the map, a slab, a busy block).
    fn height(&mut self, cell: u32) -> Option<f64>;
    /// Adds `add_m` of mat to a cell; false if the ground did not take it.
    fn lay(&mut self, cell: u32, add_m: f64) -> bool;
}

pub struct Hopper {
    pub m3: f64,
    pub cap: f64,
}
impl Hopper {
    pub fn room(&self) -> f64 { (self.cap - self.m3).max(0.0) }
    /// Takes in what fits and returns it.
    pub fn take_in(&mut self, v: f64) -> f64 {
        let a = v.max(0.0).min(self.room());
        self.m3 += a;
        a
    }
    /// All or nothing.
    pub fn spend(&mut self, v: f64) -> bool {
        if v < 0.0 || v > self.m3 { return false; }
        self.m3 -= v;
        true
    }
}

/// Share of the mix under the mouth that one tick takes.
pub fn pickup_share(avail_m3: f64, budget_m3: f64) -> f64 {
    if avail_m3 <= 0.0 || budget_m3 <= 0.0 { 0.0 } else { (budget_m3 / avail_m3).min(1.0) }
}

/// The lay line: its middle and the unit vector along it (across the strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub cx: f64,
    pub cz: f64,
    pub lx: f64,
    pub lz: f64,
}
impl Line {
    fn at(&self, u: f64, v: f64) -> (f64, f64) {
        // (-lz, lx) is the line's normal; which way along the path it points does not matter to a centred window
        (self.cx + self.lx * u - self.lz * v, self.cz + self.lz * u + self.lx * v)
    }
    /// A point in the line's frame: (along the line, off it).
    fn uv(&self, p: (f64, f64)) -> (f64, f64) {
        let (dx, dz) = (p.0 - self.cx, p.1 - self.cz);
        (dx * self.lx + dz * self.lz, -dx * self.lz + dz * self.lx)
    }
}

/// Turns the lay line's movement into rows a fixed distance apart, so the strip is the same at any speed or tick rate.
#[derive(Default)]
pub struct Stepper {
    last: Option<Line>,
}
impl Stepper {
    pub fn reset(&mut self) { self.last = None; }
    /// Appends the rows between the last one and `now`, `step` apart measured where the line moved most (its middle
    /// or either end, so the outside of a bend is not stretched). A move over `jump` starts again at `now`.
    pub fn advance(&mut self, now: Line, half_w: f64, step: f64, jump: f64, out: &mut Vec<Line>) {
        let Some(a) = self.last else {
            self.last = Some(now);
            out.push(now);
            return;
        };
        let moved = [-half_w, 0.0, half_w]
            .iter()
            .map(|&u| {
                let ((x0, z0), (x1, z1)) = (a.at(u, 0.0), now.at(u, 0.0));
                ((x1 - x0).powi(2) + (z1 - z0).powi(2)).sqrt()
            })
            .fold(0.0, f64::max);
        if !moved.is_finite() || moved > jump {
            self.last = Some(now);
            out.push(now);
            return;
        }
        let n = (moved / step).floor() as usize;
        for k in 1..=n {
            let t = k as f64 * step / moved;
            let (lx, lz) = (a.lx + (now.lx - a.lx) * t, a.lz + (now.lz - a.lz) * t);
            let len = (lx * lx + lz * lz).sqrt();
            let (lx, lz) = if len > 1e-6 { (lx / len, lz / len) } else { (now.lx, now.lz) };
            out.push(Line { cx: a.cx + (now.cx - a.cx) * t, cz: a.cz + (now.cz - a.cz) * t, lx, lz });
        }
        if n > 0 {
            self.last = out.last().copied();
        }
    }
}

/// Least squares plane h = a + b u + c v through the samples (u across, v along); returns (a, b, c). With `crossfall`
/// false b is held at 0. Too few or degenerate samples: the mean.
pub fn fit(samples: &[(f64, f64, f64)], crossfall: bool) -> Option<(f64, f64, f64)> {
    let n = samples.len() as f64;
    if samples.is_empty() { return None; }
    let h0 = samples.iter().map(|s| s.2).sum::<f64>() / n;
    let (mut su, mut sv, mut suu, mut svv, mut suv, mut sh, mut suh, mut svh) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &(u, v, h) in samples {
        let h = h - h0;
        su += u; sv += v; suu += u * u; svv += v * v; suv += u * v; sh += h; suh += u * h; svh += v * h;
    }
    if crossfall {
        let det = n * (suu * svv - suv * suv) - su * (su * svv - suv * sv) + sv * (su * suv - suu * sv);
        if det.abs() > 1e-9 * n.max(1.0) {
            let a = (sh * (suu * svv - suv * suv) - su * (suh * svv - suv * svh) + sv * (suh * suv - suu * svh)) / det;
            let b = (n * (suh * svv - suv * svh) - sh * (su * svv - suv * sv) + sv * (su * svh - suh * sv)) / det;
            let c = (n * (suu * svh - suh * suv) - su * (su * svh - suh * sv) + sh * (su * suv - suu * sv)) / det;
            return Some((h0 + a, b, c));
        }
    }
    let det = n * svv - sv * sv;
    if det.abs() > 1e-9 * n.max(1.0) {
        return Some((h0 + (sh * svv - sv * svh) / det, 0.0, (n * svh - sv * sh) / det));
    }
    Some((h0 + sh / n, 0.0, 0.0))
}

/// The cells of one row with each cell centre's place in the row's frame (u along the line, v off it). A cell belongs
/// to the strip when its centre is within the half width.
pub fn row_cells(grid: &Grid, row: &Line, half_w: f64) -> Vec<(u32, f64, f64)> {
    let mut out: Vec<(u32, f64, f64)> = vec![];
    let n = (2.0 * half_w / (grid.cs / 2.0)).ceil().max(1.0) as usize;
    for i in 0..=n {
        let (x, z) = row.at(-half_w + 2.0 * half_w * i as f64 / n as f64, 0.0);
        let Some(cell) = grid.cell_at(x, z) else { continue };
        if out.iter().rev().take(4).any(|c| c.0 == cell) { continue; }
        let (u, v) = row.uv(grid.centre(cell));
        if u.abs() <= half_w {
            out.push((cell, u, v));
        }
    }
    out
}

pub struct MatCfg {
    pub half_w: f64,
    pub mat_m: f64,
    pub max_fill_m: f64,
    pub straightedge_m: f64,
    pub crossfall: bool,
}
#[derive(Default, Debug)]
pub struct Laid {
    pub rows: u32,
    pub cells: u32,
    pub m3: f64,
    pub starved: bool,
    pub refused: u32,
}
/// A move of the lay line over this in one tick is a teleport, not paving.
pub const JUMP_M: f64 = 3.0;
/// Under this a cell is left as it is (and counts as paved).
pub const MIN_ADD_M: f64 = 0.002;
const MEMORY: usize = 1 << 16;

/// One pass of the screed: remembers what the ground was under every cell it paved, so a later row neither paves the
/// cell again nor takes the fresh mat for the ground it levels to.
#[derive(Default)]
pub struct Mat {
    pub stepper: Stepper,
    base: HashMap<u32, f64>,
    order: VecDeque<u32>,
}
impl Mat {
    /// Screed lifted: the pass is over.
    pub fn lift(&mut self) {
        self.stepper.reset();
        self.base.clear();
        self.order.clear();
    }
    fn remember(&mut self, cell: u32, h: f64) {
        if self.base.insert(cell, h).is_none() {
            self.order.push_back(cell);
            while self.order.len() > MEMORY {
                if let Some(c) = self.order.pop_front() { self.base.remove(&c); }
            }
        }
    }
    fn reference(&self, row: &Line, cfg: &MatCfg, grid: &Grid, g: &mut dyn Ground) -> Option<(f64, f64, f64)> {
        let nu = (2.0 * cfg.half_w / grid.cs).ceil().max(1.0) as i32;
        let nv = ((cfg.straightedge_m / 2.0) / grid.cs).floor().max(0.0) as i32;
        let mut s = Vec::with_capacity(((nu + 1) * (2 * nv + 1)) as usize);
        for j in -nv..=nv {
            for i in 0..=nu {
                let (u, v) = (-cfg.half_w + 2.0 * cfg.half_w * i as f64 / nu as f64, j as f64 * grid.cs);
                let (x, z) = row.at(u, v);
                let Some(cell) = grid.cell_at(x, z) else { continue };
                let h = match self.base.get(&cell) {
                    Some(&h) => h,
                    None => match g.height(cell) { Some(h) => h, None => continue },
                };
                // the height is the cell's, so it is entered at the cell's centre, not at the sample point
                let (u, v) = row.uv(grid.centre(cell));
                s.push((u, v, h));
            }
        }
        if s.len() < 3 { return None; }
        fit(&s, cfg.crossfall)
    }
    /// The lay line is at `now`: lays every row that has come due.
    pub fn run(&mut self, now: Line, cfg: &MatCfg, hopper: &mut Hopper, g: &mut dyn Ground) -> Laid {
        let grid = g.grid();
        let mut rows = vec![];
        self.stepper.advance(now, cfg.half_w, grid.cs / 2.0, JUMP_M, &mut rows);
        let mut out = Laid::default();
        let area = grid.cs * grid.cs;
        for row in rows {
            out.rows += 1;
            if hopper.m3 <= 0.0 {
                out.starved = true;
                continue;
            }
            let Some((a, b, c)) = self.reference(&row, cfg, &grid, g) else { continue };
            for (cell, u, v) in row_cells(&grid, &row, cfg.half_w) {
                if self.base.contains_key(&cell) { continue; }
                let Some(h) = g.height(cell) else { continue };
                let add = (a + b * u + c * v + cfg.mat_m - h).min(cfg.max_fill_m.max(0.0)).max(0.0);
                if add < MIN_ADD_M {
                    self.remember(cell, h);
                    continue;
                }
                if hopper.m3 < add * area {
                    out.starved = true;
                    break;
                }
                if g.lay(cell, add) {
                    hopper.spend(add * area);
                    self.remember(cell, h);
                    out.cells += 1;
                    out.m3 += add * area;
                } else {
                    out.refused += 1;
                }
            }
        }
        out
    }
}

// ------------------------------------------------------------------ the game side

const RVA_SCRIPT_STEP: usize = 0xa4f990;
const RVA_KEY: usize = 0x21e870;
const RVA_RECORD: usize = 0x211960;
const RVA_PUT: usize = 0x225ee0;
const RVA_DUMP: usize = 0x956320;
const RVA_DOZER_VTABLE: usize = 0x163c6d0;
const W_FIELD: usize = 0x1d78;
const W_NX: usize = 0x1db0;
const W_NZ: usize = 0x1db4;
const W_CPR: usize = 0x1db8;
const W_CELL: usize = 0x1dc0;
const W_OX: usize = 0x1dd0;
const W_OZ: usize = 0x1dd4;
const W_LOCK: usize = 0xee1a;
const W_BUSY: usize = 0xeee0;
const W_MATERIALS: usize = 0x15b0;
const W_MACHINES: usize = 0xe8c0;
const W_INPUTS: usize = 0xea88;
const W_LEDGER: usize = 0x13160;
const INPUT_ROW: usize = 0x58;
const INPUT_LIFT: usize = 0x08;
const MAT_ROW: usize = 0x128;
const DT: f64 = 1.0 / 60.0;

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
struct Settings {
    enabled: bool,
    /// the paver's mesh file without ".mesh"; only a dozer-class machine drawn with it paves
    mesh: String,
    /// what the hopper takes up, and what the screed lays (names in materials.toml)
    mix: String,
    mat: String,
    /// thickness of the mat on level ground, metres
    mat_m: f64,
    /// width of the mat, metres
    width_m: f64,
    /// the lay line is this far behind the machine's origin (the middle of its tracks)
    screed_back_m: f64,
    /// the mat's level is a plane through the old ground over this length along the path (0: the row alone)
    straightedge_m: f64,
    /// keep the ground's slope across the strip (false: every row is level side to side)
    keep_crossfall: bool,
    /// a hollow is filled no deeper than this
    max_fill_m: f64,
    /// hopper size, m3, and what it holds when a machine is first seen
    hopper_m3: f64,
    start_m3: f64,
    /// most the hopper takes up in a second, m3
    pickup_m3_s: f64,
    /// the mouth: a box from `mouth_ahead_m` to `mouth_ahead_m + mouth_depth_m` in front of the origin, this wide
    mouth_ahead_m: f64,
    mouth_depth_m: f64,
    mouth_width_m: f64,
    /// mix left lying under the mouth (never 0: a layer is not emptied by this module)
    leave_m: f64,
    /// only mix at most this packed is taken (0 to 1; 1: any). A rolled roadmix base is denser than a tipped heap.
    pickup_max_density: f64,
    /// forward speed (m/s) under which nothing is taken up or laid
    min_speed: f64,
    /// "lever": blade-lower sets the screed down, blade-raise lifts it. "always": down while moving forward
    screed: String,
    /// with "lever": the screed is down when a machine is first seen
    start_down: bool,
    /// take the mix that was picked up off the game's per-material volume ledger
    keep_ledger: bool,
    /// seconds between two status lines in the log while a paver works (0 none)
    say_every_s: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true, mesh: "rc_ds135".into(), mix: "roadmix".into(), mat: "asphalt".into(), mat_m: 0.08, width_m: 2.86, screed_back_m: 3.75,
            straightedge_m: 3.0, keep_crossfall: true, max_fill_m: 0.25, hopper_m3: 6.0, start_m3: 0.0, pickup_m3_s: 2.0, mouth_ahead_m: 1.9,
            mouth_depth_m: 1.0, mouth_width_m: 2.5, leave_m: 0.01, pickup_max_density: 1.0, min_speed: 0.1, screed: "lever".into(),
            start_down: false, keep_ledger: true, say_every_s: 5.0,
        }
    }
}

struct Per {
    index: usize,
    hopper: Hopper,
    mat: Mat,
    down: bool,
    last: Option<(f64, f64)>,
    speed: f64,
    lever: f32,
}
#[derive(Default)]
struct Count {
    picked_m3: f64,
    laid_m3: f64,
    cells: u64,
    rows: u64,
    starved: u64,
    refused: u64,
    dump_missed: u64,
    put_missed: u64,
}
struct WorldSt {
    ticks: u64,
    mix: u32,
    mat: u32,
    list: (usize, usize),
    per: HashMap<usize, Per>,
    said_at: u64,
    held_said: bool,
    none_said: bool,
    n: Count,
}
struct State {
    cfg: Settings,
    ticks: u64,
    worlds: HashMap<usize, WorldSt>,
}

static ST: Mutex<Option<State>> = Mutex::new(None);
static mut T_STEP: usize = 0;
static mut BASE: usize = 0;

pub unsafe fn init(base: usize) -> String {
    let Some(text) = crate::data::game_file("paver/paver.toml") else {
        return "paver: off (no loaded mod carries paver/paver.toml)".to_string();
    };
    let cfg: Settings = match toml::from_str(&String::from_utf8_lossy(&text)) {
        Ok(c) => c,
        Err(e) => return format!("paver: off, paver/paver.toml does not parse ({})", e.to_string().lines().next().unwrap_or("")),
    };
    if !cfg.enabled {
        return "paver: off (enabled = false in paver/paver.toml)".to_string();
    }
    if !(cfg.mat_m > 0.0 && cfg.mat_m <= 0.5 && cfg.width_m >= 0.5 && cfg.width_m <= 12.0 && cfg.hopper_m3 > 0.0) {
        return "paver: off, paver/paver.toml has a mat_m, width_m or hopper_m3 out of range".to_string();
    }
    BASE = base;
    let line = format!(
        "paver: on for mesh {:?}: {} -> {}, mat {} m x {} m, hopper {} m3, screed {:?}; the script step 0xa4f990 is hooked",
        cfg.mesh, cfg.mix, cfg.mat, cfg.mat_m, cfg.width_m, cfg.hopper_m3, cfg.screed
    );
    if let Ok(mut g) = ST.lock() {
        *g = Some(State { cfg, ticks: 0, worlds: HashMap::new() });
    }
    match crate::detour(base + RVA_SCRIPT_STEP, h_step as *const () as usize) {
        Ok(t) => T_STEP = t,
        Err(e) => return format!("paver: off, the hook did not go in ({e})"),
    }
    line
}

unsafe extern "system" fn h_step(world: usize, a: usize, b: usize, c: usize) -> usize {
    let t: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_STEP);
    let r = t(world, a, b, c);
    if let Ok(mut g) = ST.try_lock() {
        if let Some(s) = g.as_mut() {
            step(world, s);
        }
    }
    r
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
/// (index of the top layer or -1, surface height)
fn top_of(r: &Rec) -> (i32, f32) {
    let (mut li, mut h) = (-1, f32_at(r, 0));
    for l in 0..4 {
        let t = f32_at(r, 16 + 4 * l);
        if t > 0.0 { li = l as i32; h += t; }
    }
    (li, h)
}

/// The mesh a machine is drawn with, as a file stem (the same search as smoke.rs and blower.rs).
unsafe fn mesh_stem(cfg: usize) -> Option<String> {
    for off in (0..0xc00).step_by(8) {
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

unsafe fn material_rows(world: usize) -> Vec<String> {
    let (Some(b), Some(e)) = (peek::<usize>(world + W_MATERIALS), peek::<usize>(world + W_MATERIALS + 8)) else { return vec![] };
    if b == 0 || e < b || (e - b) / MAT_ROW > 31 {
        return vec![];
    }
    (0..(e - b) / MAT_ROW)
        .map(|i| {
            let r = b + i * MAT_ROW;
            let (p, l) = (peek::<usize>(r).unwrap_or(0), peek::<usize>(r + 8).unwrap_or(0));
            let mut s = vec![0u8; l.min(40)];
            if l == 0 || l > 40 || !peek_into(p, &mut s) { String::new() } else { String::from_utf8_lossy(&s).to_string() }
        })
        .collect()
}

/// The ground of one world for one tick.
struct GameGround {
    w: usize,
    grid: Grid,
    cpr: u32,
    busy: usize,
    mat: u32,
    dump_missed: u64,
}
impl GameGround {
    unsafe fn open(w: usize, mat: u32) -> Option<GameGround> {
        let (nx, nz, cpr) = (peek::<u32>(w + W_NX)?, peek::<u32>(w + W_NZ)?, peek::<u32>(w + W_CPR)?);
        let cs = peek::<f32>(w + W_CELL)?;
        let (ox, oz) = (peek::<i32>(w + W_OX)?, peek::<i32>(w + W_OZ)?);
        let busy = peek::<usize>(w + W_BUSY)?;
        if nx == 0 || nz == 0 || cpr == 0 || nx > 1 << 15 || nz > 1 << 15 || !(cs > 0.05 && cs < 2.0) || busy == 0 || peek::<u8>(w + W_LOCK)? != 0 {
            return None;
        }
        Some(GameGround { w, grid: Grid { cs: cs as f64, ox, oz, nx, nz }, cpr, busy, mat, dump_missed: 0 })
    }
    unsafe fn is_busy(&self, cell: u32) -> bool {
        let chunk = ((cell / self.grid.nx) >> 5) * self.cpr + ((cell % self.grid.nx) >> 5);
        peek::<u8>(self.busy + chunk as usize * 64 + 44).map_or(true, |b| b != 0)
    }
    /// The ground record of a cell with its key, unless the surface there is a sheet or the block is busy.
    unsafe fn cell(&self, cell: u32) -> Option<(Key, Rec, i32, f32)> {
        if cell >= self.grid.nx * self.grid.nz || self.is_busy(cell) {
            return None;
        }
        let f = self.w + W_FIELD;
        let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(BASE + RVA_KEY);
        let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
        let p = record(f, cell);
        if p.is_null() {
            return None;
        }
        let r: Rec = *p;
        let (li, h) = top_of(&r);
        if !h.is_finite() {
            return None;
        }
        let mut k = Key { cell, sheet: -1, slot: 0 };
        key(&mut k, f, cell, h);
        (k.sheet < 0).then_some((k, r, li, h))
    }
}
impl Ground for GameGround {
    fn grid(&self) -> Grid { self.grid }
    fn height(&mut self, cell: u32) -> Option<f64> {
        unsafe { self.cell(cell).map(|c| c.3 as f64) }
    }
    fn lay(&mut self, cell: u32, add_m: f64) -> bool {
        unsafe {
            let Some((_, _, _, h0)) = self.cell(cell) else { return false };
            let (x, z) = self.grid.centre(cell);
            let dump: unsafe extern "system" fn(usize, f32, f32, f32, u32, f32) -> usize = std::mem::transmute(BASE + RVA_DUMP);
            dump(self.w, x as f32, z as f32, (self.grid.cs * 0.4) as f32, self.mat, (add_m * self.grid.cs * self.grid.cs) as f32);
            // the dump returns nothing: the record says whether the cell took it
            let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
            let p = record(self.w + W_FIELD, cell);
            let rose = if p.is_null() { 0.0 } else { (top_of(&*p).1 - h0) as f64 };
            if rose < add_m * 0.5 {
                self.dump_missed += 1;
                return false;
            }
            true
        }
    }
}

unsafe fn learn(world: usize, ws: &mut WorldSt, cfg: &Settings, say: bool) {
    let names = material_rows(world);
    let find = |n: &str| names.iter().position(|x| x == n).map_or(u32::MAX, |i| i as u32);
    let (mix, mat) = (find(&cfg.mix), find(&cfg.mat));
    if say || mix != ws.mix || mat != ws.mat {
        crate::log(&format!(
            "paver: world {world:#x}; mix {:?} is material row {}, mat {:?} is row {} of {:?}",
            cfg.mix, if mix == u32::MAX { -1 } else { mix as i64 }, cfg.mat, if mat == u32::MAX { -1 } else { mat as i64 }, names
        ));
    }
    ws.mix = mix;
    ws.mat = mat;
}

/// Finds the pavers in the machine list: dozer class by vtable, then the mesh the config names.
unsafe fn find_pavers(world: usize, ws: &mut WorldSt, cfg: &Settings, mb: usize, me: usize) {
    let mut seen: Vec<usize> = vec![];
    let mut others: Vec<String> = vec![];
    for i in 0..(me - mb) / 8 {
        let Some(m) = peek::<usize>(mb + i * 8) else { break };
        if peek::<usize>(m) != Some(BASE + RVA_DOZER_VTABLE) {
            continue;
        }
        if let Some(p) = ws.per.get_mut(&m) {
            p.index = i;
            seen.push(m);
            continue;
        }
        let Some(fp) = peek::<usize>(BASE + RVA_DOZER_VTABLE + 0x28) else { continue };
        if fp < BASE || fp > BASE + 0x2000000 {
            continue;
        }
        let config: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(fp);
        let c = config(m);
        let stem = if c != 0 { mesh_stem(c) } else { None };
        if stem.as_deref() == Some(cfg.mesh.as_str()) {
            crate::log(&format!("paver: machine {i} at {m:#x} is a dozer drawn with {} -> paver, hopper {:.2} of {} m3", cfg.mesh, cfg.start_m3.min(cfg.hopper_m3), cfg.hopper_m3));
            ws.per.insert(m, Per {
                index: i, hopper: Hopper { m3: cfg.start_m3.clamp(0.0, cfg.hopper_m3), cap: cfg.hopper_m3 }, mat: Mat::default(),
                down: cfg.start_down, last: None, speed: 0.0, lever: 0.0,
            });
            seen.push(m);
        } else {
            others.push(stem.unwrap_or_else(|| "(no mesh name)".into()));
        }
    }
    if ws.per.len() != seen.len() {
        ws.per.retain(|m, _| seen.contains(m));
    }
    let _ = world;
    if ws.ticks < 400 && !others.is_empty() && ws.per.is_empty() && !ws.none_said {
        ws.none_said = true;
        crate::log(&format!("paver: no dozer here is drawn with {:?}; the dozers' meshes are {:?}", cfg.mesh, others));
    }
}

unsafe fn step(world: usize, s: &mut State) {
    if world < 0x10000 {
        return;
    }
    s.ticks += 1;
    if s.worlds.len() >= 4 && !s.worlds.contains_key(&world) {
        s.worlds.clear();
    }
    let cfg = s.cfg.clone();
    let ws = s.worlds.entry(world).or_insert_with(|| WorldSt {
        ticks: 0, mix: u32::MAX, mat: u32::MAX, list: (0, 0), per: HashMap::new(), said_at: 0, held_said: false, none_said: false, n: Count::default(),
    });
    ws.ticks += 1;
    if ws.ticks < 120 {
        return;
    }
    if ws.ticks % 600 == 120 {
        learn(world, ws, &cfg, ws.ticks == 120);
    }
    let w = world;
    let (Some(mb), Some(me)) = (peek::<usize>(w + W_MACHINES), peek::<usize>(w + W_MACHINES + 8)) else { return };
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    if ws.list != (mb, me) || ws.ticks % 120 == 0 {
        ws.list = (mb, me);
        find_pavers(w, ws, &cfg, mb, me);
    }
    if s.ticks % 30 == 0 {
        command(ws, &cfg);
    }
    if ws.per.is_empty() || ws.mix == u32::MAX || ws.mat == u32::MAX {
        return;
    }
    // the game's own deposits are skipped while this byte is set (client or paused ?), so nothing is done either
    if peek::<u8>(w) != Some(0) {
        if !ws.held_said {
            ws.held_said = true;
            crate::log(&format!("paver: the byte at world+0 is {:?}; the game skips its own deposits then, and so does the paver", peek::<u8>(w)));
        }
        return;
    }
    let Some(mut g) = GameGround::open(w, ws.mat) else { return };
    let grid = g.grid;
    let f = w + W_FIELD;
    let put: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(BASE + RVA_PUT);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(BASE + RVA_RECORD);
    let position_fp = peek::<usize>(BASE + RVA_DOZER_VTABLE + 0x88).unwrap_or(0);
    let forward_fp = peek::<usize>(BASE + RVA_DOZER_VTABLE + 0xa0).unwrap_or(0);
    if position_fp < BASE || forward_fp < BASE || position_fp > BASE + 0x2000000 || forward_fp > BASE + 0x2000000 {
        return;
    }
    let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(position_fp);
    let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(forward_fp);
    let mcfg = MatCfg { half_w: cfg.width_m / 2.0, mat_m: cfg.mat_m, max_fill_m: cfg.max_fill_m, straightedge_m: cfg.straightedge_m, crossfall: cfg.keep_crossfall };
    let (mix, always) = (ws.mix, cfg.screed == "always");
    let mut working = false;

    for (&m, per) in ws.per.iter_mut() {
        if peek::<usize>(m) != Some(BASE + RVA_DOZER_VTABLE) {
            continue;       // gone; find_pavers drops it at its next look
        }
        let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
        position(&mut pos, m);
        forward(&mut fwd, m);
        let fl = ((fwd[0] * fwd[0] + fwd[2] * fwd[2]) as f64).sqrt();
        if !(fl > 0.3 && fl < 1.5) || !pos[0].is_finite() || !pos[2].is_finite() {
            per.last = None;
            per.mat.stepper.reset();
            continue;
        }
        let (fx, fz) = (fwd[0] as f64 / fl, fwd[2] as f64 / fl);       // heading on the ground
        let (lx, lz) = (fz, -fx);                                       // across the machine
        let (px, pz) = (pos[0], pos[2]);
        // forward speed from the change of place, smoothed over a few ticks
        let v = match per.last {
            Some((x0, z0)) if (px - x0).abs() < JUMP_M && (pz - z0).abs() < JUMP_M => ((px - x0) * fx + (pz - z0) * fz) / DT,
            _ => 0.0,
        };
        per.last = Some((px, pz));
        per.speed += 0.3 * (v - per.speed);
        let moving = per.speed >= cfg.min_speed;

        // the screed: the blade lever of this machine's input record
        if !always {
            if let (Some(ib), Some(ie)) = (peek::<usize>(w + W_INPUTS), peek::<usize>(w + W_INPUTS + 8)) {
                let at = ib + per.index * INPUT_ROW;
                if ib != 0 && at + INPUT_ROW <= ie {
                    per.lever = peek::<f32>(at + INPUT_LIFT).unwrap_or(0.0);
                    let want = if per.lever < -0.5 { Some(true) } else if per.lever > 0.5 { Some(false) } else { None };
                    if let Some(d) = want {
                        if d != per.down {
                            per.down = d;
                            crate::log(&format!("paver: machine {} screed {} (lift input {:.2}), hopper {:.2} m3", per.index, if d { "DOWN" } else { "up" }, per.lever, per.hopper.m3));
                            if !d { per.mat.lift(); }
                        }
                    }
                }
            }
        }

        // feed: mix lying on the ground under the hopper's mouth
        if moving && per.hopper.room() > 1e-4 {
            let (a0, a1, hw) = (cfg.mouth_ahead_m, cfg.mouth_ahead_m + cfg.mouth_depth_m, cfg.mouth_width_m / 2.0);
            let cs = grid.cs;
            let reach = (a1 * a1 + hw * hw).sqrt() + cs;
            let (cx, cz, rc) = ((px / cs).floor() as i64 - grid.ox as i64, (pz / cs).floor() as i64 - grid.oz as i64, (reach / cs).ceil() as i64);
            let leave = cfg.leave_m.max(0.002) as f32;
            let dense = (cfg.pickup_max_density.clamp(0.0, 1.0) * 65535.0) as u32;
            let mut found: Vec<(Key, Rec, usize, f32)> = vec![];
            let mut avail = 0f64;
            for iz in (cz - rc).max(0)..=(cz + rc).min(grid.nz as i64 - 1) {
                for ix in (cx - rc).max(0)..=(cx + rc).min(grid.nx as i64 - 1) {
                    let cell = iz as u32 * grid.nx + ix as u32;
                    let (wx, wz) = grid.centre(cell);
                    let (along, across) = ((wx - px) * fx + (wz - pz) * fz, (wx - px) * lx + (wz - pz) * lz);
                    if along < a0 || along > a1 || across.abs() > hw {
                        continue;
                    }
                    let Some((k, r, li, _)) = g.cell(cell) else { continue };
                    if li < 0 || (u32_at(&r, 12) >> (8 * li)) & 31 != mix || u16_at(&r, 8) as u32 > dense {
                        continue;
                    }
                    let t = f32_at(&r, 16 + 4 * li as usize);
                    if t - leave > 0.001 {
                        avail += (t - leave) as f64 * cs * cs;
                        found.push((k, r, li as usize, t));
                    }
                }
            }
            let share = pickup_share(avail, (cfg.pickup_m3_s * DT).min(per.hopper.room()));
            if share > 0.0 {
                let mut took = 0f64;
                for (k, mut r, li, t) in found {
                    let cut = ((t - leave) as f64 * share) as f32;
                    if cut < 0.0005 {
                        continue;
                    }
                    r[16 + 4 * li..20 + 4 * li].copy_from_slice(&(t - cut).to_le_bytes());
                    put(f, &k, &r);
                    // the record says whether the store went in
                    let p = record(f, k.cell);
                    let now = if p.is_null() { t } else { f32_at(&*p, 16 + 4 * li) };
                    if (now - (t - cut)).abs() > 0.001 {
                        ws.n.put_missed += 1;
                        continue;
                    }
                    took += cut as f64 * cs * cs;
                }
                let took = per.hopper.take_in(took);
                if took > 0.0 {
                    working = true;
                    ws.n.picked_m3 += took;
                    if cfg.keep_ledger {
                        if let (Some(lb), Some(le)) = (peek::<usize>(w + W_LEDGER), peek::<usize>(w + W_LEDGER + 8)) {
                            let at = lb + 8 * mix as usize;
                            if lb != 0 && at + 8 <= le && peek::<f64>(at).is_some() {
                                *(at as *mut f64) -= took;
                            }
                        }
                    }
                }
            }
        }

        // lay: behind the screed
        if moving && (always || per.down) {
            let line = Line { cx: px - fx * cfg.screed_back_m, cz: pz - fz * cfg.screed_back_m, lx, lz };
            let laid = per.mat.run(line, &mcfg, &mut per.hopper, &mut g);
            ws.n.rows += laid.rows as u64;
            ws.n.cells += laid.cells as u64;
            ws.n.laid_m3 += laid.m3;
            ws.n.refused += laid.refused as u64;
            ws.n.starved += laid.starved as u64;
            working |= laid.cells > 0;
        } else {
            per.mat.stepper.reset();
            if always && !moving && per.speed < -cfg.min_speed {
                per.mat.lift();       // backing up ends the pass when there is no lever
            }
        }
    }
    ws.n.dump_missed += g.dump_missed;
    let every = (cfg.say_every_s * 60.0) as u64;
    if every > 0 && working && ws.ticks - ws.said_at >= every {
        ws.said_at = ws.ticks;
        status(ws, "working");
    }
}

fn status(ws: &WorldSt, why: &str) {
    let n = &ws.n;
    let pavers: Vec<String> = ws.per.values()
        .map(|p| format!("machine {}: hopper {:.2}/{:.1} m3, screed {}, {:.2} m/s, lift input {:.2}", p.index, p.hopper.m3, p.hopper.cap, if p.down { "down" } else { "up" }, p.speed, p.lever))
        .collect();
    crate::log(&format!(
        "paver: {why}; taken up {:.2} m3, laid {:.2} m3 on {} cells in {} rows; {} rows without mix, {} cells refused, {} dumps and {} stores that did not show in the record; {:?}",
        n.picked_m3, n.laid_m3, n.cells, n.rows, n.starved, n.refused, n.dump_missed, n.put_missed, pavers
    ));
}

/// mods\paver.cmd, read twice a second and deleted: `status`, `fill [m3]` (every paver's hopper, default full),
/// `down`, `up` (the screed of every paver, for a test without the lever).
unsafe fn command(ws: &mut WorldSt, cfg: &Settings) {
    let Some(st) = crate::STATE.get() else { return };
    let p = st.game.join("mods").join("paver.cmd");
    let Ok(text) = std::fs::read_to_string(&p) else { return };
    let _ = std::fs::remove_file(&p);
    let mut it = text.split_whitespace();
    match (it.next().unwrap_or(""), it.next()) {
        ("status", _) => {}
        ("fill", v) => {
            let v = v.and_then(|x| x.parse::<f64>().ok()).unwrap_or(cfg.hopper_m3);
            for p in ws.per.values_mut() { p.hopper.take_in(v); }
        }
        ("down", _) => {
            for p in ws.per.values_mut() { p.down = true; }
        }
        ("up", _) => {
            for p in ws.per.values_mut() { p.down = false; p.mat.lift(); }
        }
        (other, _) => crate::log(&format!("paver: paver.cmd word not understood: {other}")),
    }
    status(ws, &format!("`{}`", text.trim()));
}

// ------------------------------------------------------------------ tests of the arithmetic (no game)

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        grid: Grid,
        h: Vec<f64>,
        added: Vec<f64>,
        lays: u32,
    }
    impl Fake {
        fn new(height: impl Fn(f64, f64) -> f64) -> Fake {
            let grid = Grid { cs: 0.25, ox: -8, oz: 12, nx: 400, nz: 400 };
            let h = (0..grid.nx * grid.nz).map(|c| { let (x, z) = grid.centre(c); height(x, z) }).collect();
            Fake { grid, h, added: vec![0.0; (grid.nx * grid.nz) as usize], lays: 0 }
        }
    }
    impl Ground for Fake {
        fn grid(&self) -> Grid { self.grid }
        fn height(&mut self, cell: u32) -> Option<f64> { Some(self.h[cell as usize] + self.added[cell as usize]) }
        fn lay(&mut self, cell: u32, add_m: f64) -> bool {
            self.added[cell as usize] += add_m;
            self.lays += 1;
            true
        }
    }
    fn cfg() -> MatCfg { MatCfg { half_w: 1.43, mat_m: 0.08, max_fill_m: 0.25, straightedge_m: 3.0, crossfall: true } }

    /// Drives the lay line `dist` metres from (x0, z0) along `heading` (radians from +z) in ticks of `per_tick` metres.
    fn drive(g: &mut Fake, hopper: &mut Hopper, c: &MatCfg, x0: f64, z0: f64, heading: f64, dist: f64, per_tick: f64) -> (Mat, Laid) {
        let (fx, fz) = (heading.sin(), heading.cos());
        let mut mat = Mat::default();
        let mut sum = Laid::default();
        let mut d = 0.0;
        loop {
            let l = mat.run(Line { cx: x0 + fx * d, cz: z0 + fz * d, lx: fz, lz: -fx }, c, hopper, g);
            sum.rows += l.rows; sum.cells += l.cells; sum.m3 += l.m3; sum.starved |= l.starved; sum.refused += l.refused;
            if d >= dist { break; }
            d = (d + per_tick).min(dist);
        }
        (mat, sum)
    }

    #[test]
    fn grid_matches_the_dump_functions_cells() {
        let g = Grid { cs: 0.25, ox: -8, oz: 12, nx: 400, nz: 400 };
        for cell in [0u32, 1, 399, 400, 12345, 159_999] {
            let (x, z) = g.centre(cell);
            assert_eq!(g.cell_at(x, z), Some(cell));
            // a disc of 0.4 cells at the centre holds no other cell's centre
            assert_eq!(g.cell_at(x + 0.4 * g.cs, z), Some(cell));
        }
        assert_eq!(g.cell_at(-2.01, 3.0), None);
        assert_eq!(g.cell_at(-2.0, 3.0), Some(0));
    }

    #[test]
    fn hopper_keeps_its_books() {
        let mut h = Hopper { m3: 0.0, cap: 6.0 };
        assert_eq!(h.take_in(4.0), 4.0);
        assert_eq!(h.take_in(4.0), 2.0);
        assert_eq!(h.take_in(1.0), 0.0);
        assert!(!h.spend(6.5));
        assert!(h.spend(1.5));
        assert!((h.m3 - 4.5).abs() < 1e-12 && (h.room() - 1.5).abs() < 1e-12);
        assert_eq!(pickup_share(0.0, 1.0), 0.0);
        assert_eq!(pickup_share(2.0, 0.5), 0.25);
        assert_eq!(pickup_share(0.2, 0.5), 1.0);
    }

    #[test]
    fn rows_are_the_same_distance_apart_at_any_speed() {
        for per_tick in [0.3 / 60.0, 2.6 / 60.0, 0.9] {
            let (mut s, mut out, mut d) = (Stepper::default(), vec![], 0.0f64);
            loop {
                s.advance(Line { cx: 5.0, cz: 10.0 + d, lx: 1.0, lz: 0.0 }, 1.43, 0.125, JUMP_M, &mut out);
                if d >= 20.0 { break; }
                d = (d + per_tick).min(20.0);
            }
            assert!(out.len() == 160 || out.len() == 161, "{} rows at {per_tick} m a tick", out.len());
            for (k, r) in out.iter().enumerate() {
                assert!((r.cz - (10.0 + 0.125 * k as f64)).abs() < 1e-6, "row {k} at {}", r.cz);
            }
        }
    }

    #[test]
    fn flat_ground_gets_the_same_flat_mat_at_walking_and_top_speed() {
        let mut surfaces: Vec<Vec<f64>> = vec![];
        for per_tick in [0.5 / 60.0, 2.6 / 60.0, 0.7] {
            let mut g = Fake::new(|_, _| 14.3);
            let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
            let (_, laid) = drive(&mut g, &mut hopper, &cfg(), 20.07, 30.03, 0.0, 30.0, per_tick);
            assert!(!laid.starved);
            // every cell whose centre is in the strip is paved, to exactly the mat thickness, once
            let (mut inside, mut paved) = (0, 0);
            for cell in 0..g.grid.nx * g.grid.nz {
                let (x, z) = g.grid.centre(cell);
                let a = g.added[cell as usize];
                if (x - 20.07).abs() <= 1.43 && z > 30.03 + 0.13 && z < 60.03 - 0.13 {
                    inside += 1;
                    assert!((a - 0.08).abs() < 1e-9, "cell at {x} {z} has {a}");
                }
                if a > 0.0 {
                    paved += 1;
                    assert!((x - 20.07).abs() <= 1.43 && z > 30.03 - 0.26 && z < 60.03 + 0.26, "mat outside the strip at {x} {z}");
                }
            }
            assert!(inside > 1300 && paved >= inside && paved as u32 == g.lays);
            // the hopper paid for exactly what lies on the ground
            let on_ground: f64 = g.added.iter().sum::<f64>() * 0.0625;
            assert!((100.0 - hopper.m3 - on_ground).abs() < 1e-9 && (laid.m3 - on_ground).abs() < 1e-9);
            surfaces.push(g.added.clone());
        }
        assert!(surfaces[0] == surfaces[1] && surfaces[1] == surfaces[2], "the strip differs with speed");
    }

    #[test]
    fn a_grade_and_a_crossfall_keep_the_thickness() {
        // 5 % up along the path, 2 % across: the mat follows both and stays 8 cm thick
        let mut g = Fake::new(|x, z| 10.0 + 0.05 * z + 0.02 * x);
        let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
        drive(&mut g, &mut hopper, &cfg(), 20.07, 30.03, 0.0, 20.0, 2.6 / 60.0);
        let laid: Vec<f64> = g.added.iter().copied().filter(|a| *a > 0.0).collect();
        assert!(laid.len() > 800);
        for a in laid {
            assert!((a - 0.08).abs() < 1e-6, "thickness {a} on a plain slope");
        }
    }

    #[test]
    fn rough_ground_comes_out_flat() {
        // bumps of +-3 cm every 0.9 m by 1.3 m on a 3 % grade
        let ground = |x: f64, z: f64| 12.0 + 0.03 * z + 0.03 * (x * 7.0).sin() * (z * 4.8).cos();
        let mut g = Fake::new(ground);
        let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
        drive(&mut g, &mut hopper, &cfg(), 20.07, 30.03, 0.0, 25.0, 2.6 / 60.0);
        let (mut before, mut after, mut thick, mut n) = (0f64, 0f64, 0f64, 0f64);
        for cell in 0..g.grid.nx * g.grid.nz {
            let (x, z) = g.grid.centre(cell);
            if (x - 20.07).abs() > 1.2 || z < 33.0 || z > 52.0 { continue; }
            let plane = 12.0 + 0.03 * z;
            before += (g.h[cell as usize] - plane).powi(2);
            after += (g.h[cell as usize] + g.added[cell as usize] - plane - 0.08).powi(2);
            thick += g.added[cell as usize];
            n += 1.0;
        }
        let (before, after, thick) = ((before / n).sqrt(), (after / n).sqrt(), thick / n);
        assert!(before > 0.012, "the test ground is not rough ({before})");
        assert!(after < 0.004, "roughness {after} m after paving, {before} before");
        assert!((thick - 0.08).abs() < 0.01, "mean thickness {thick}");
    }

    #[test]
    fn no_mix_no_mat() {
        let mut g = Fake::new(|_, _| 14.3);
        let mut hopper = Hopper { m3: 0.0, cap: 6.0 };
        let (_, laid) = drive(&mut g, &mut hopper, &cfg(), 20.07, 30.03, 0.0, 10.0, 0.04);
        assert!(laid.starved && laid.cells == 0 && g.lays == 0);
        // one cubic metre is 12.5 m2 of 8 cm mat: the strip stops there and the hopper never goes under zero
        let mut hopper = Hopper { m3: 1.0, cap: 6.0 };
        let (_, laid) = drive(&mut g, &mut hopper, &cfg(), 20.07, 30.03, 0.0, 10.0, 0.04);
        let on_ground: f64 = g.added.iter().sum::<f64>() * 0.0625;
        assert!(laid.starved && hopper.m3 >= 0.0 && hopper.m3 < 0.0051);
        assert!((on_ground + hopper.m3 - 1.0).abs() < 1e-9, "{on_ground} on the ground, {} left", hopper.m3);
        assert!(laid.cells == 199 || laid.cells == 200, "{} cells from 1 m3", laid.cells);
    }

    #[test]
    fn a_second_look_at_a_paved_cell_adds_nothing() {
        let mut g = Fake::new(|_, _| 14.3);
        let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
        let c = cfg();
        let (mut mat, first) = drive(&mut g, &mut hopper, &c, 20.07, 30.03, 0.0, 10.0, 0.04);
        // stop, start again, and back over the same ground without lifting the screed
        mat.stepper.reset();
        let mut again = 0;
        for k in 0..200 {
            again += mat.run(Line { cx: 20.07, cz: 40.03 - 0.05 * k as f64, lx: 1.0, lz: 0.0 }, &c, &mut hopper, &mut g).cells;
        }
        assert_eq!(again, 0);
        assert!(first.cells > 400 && g.added.iter().all(|a| *a < 0.0801));
        // lifted and set down again, a new pass lays a second course
        mat.lift();
        let l = mat.run(Line { cx: 20.07, cz: 35.03, lx: 1.0, lz: 0.0 }, &c, &mut hopper, &mut g);
        assert!(l.cells > 0);
    }

    #[test]
    fn a_diagonal_and_a_bend_leave_no_holes() {
        // 30 degrees off the grid
        let mut g = Fake::new(|_, _| 14.3);
        let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
        let (a, c) = (30f64.to_radians(), cfg());
        drive(&mut g, &mut hopper, &c, 20.07, 30.03, a, 20.0, 2.6 / 60.0);
        for cell in 0..g.grid.nx * g.grid.nz {
            let (x, z) = g.grid.centre(cell);
            let (dx, dz) = (x - 20.07, z - 30.03);
            let (along, across) = (dx * a.sin() + dz * a.cos(), dx * a.cos() - dz * a.sin());
            if across.abs() < 1.43 - 0.01 && along > 0.2 && along < 19.8 {
                assert!((g.added[cell as usize] - 0.08).abs() < 1e-6, "hole or double at {x} {z}: {}", g.added[cell as usize]);
            }
        }
        // a bend of 8 m radius, 90 degrees, at top speed: the lay line swings about the bend's centre
        let mut g = Fake::new(|_, _| 14.3);
        let (ox, oz, r) = (30.0, 40.0, 8.0);
        let mut mat = Mat::default();
        let n = (std::f64::consts::FRAC_PI_2 * r / (2.6 / 60.0)).ceil() as usize;
        for k in 0..=n {
            let t = std::f64::consts::FRAC_PI_2 * k as f64 / n as f64;
            // the line points from the centre outward
            mat.run(Line { cx: ox + r * t.cos(), cz: oz + r * t.sin(), lx: t.cos(), lz: t.sin() }, &c, &mut hopper, &mut g);
        }
        let mut inside = 0;
        for cell in 0..g.grid.nx * g.grid.nz {
            let (x, z) = g.grid.centre(cell);
            let (d, t) = (((x - ox).powi(2) + (z - oz).powi(2)).sqrt(), (z - oz).atan2(x - ox));
            if (d - r).abs() < 1.43 - 0.13 && t > 0.05 && t < std::f64::consts::FRAC_PI_2 - 0.05 {
                inside += 1;
                assert!((g.added[cell as usize] - 0.08).abs() < 1e-6, "hole or double in the bend at {x} {z}: {}", g.added[cell as usize]);
            }
        }
        assert!(inside > 400);
    }

    #[test]
    fn a_teleport_is_not_paved_across() {
        let mut g = Fake::new(|_, _| 14.3);
        let mut hopper = Hopper { m3: 100.0, cap: 100.0 };
        let (c, mut mat) = (cfg(), Mat::default());
        mat.run(Line { cx: 20.07, cz: 30.03, lx: 1.0, lz: 0.0 }, &c, &mut hopper, &mut g);
        let l = mat.run(Line { cx: 20.07, cz: 50.03, lx: 1.0, lz: 0.0 }, &c, &mut hopper, &mut g);
        assert_eq!(l.rows, 1);
        let between = (0..g.grid.nx * g.grid.nz).filter(|&cell| { let (_, z) = g.grid.centre(cell); z > 31.0 && z < 49.0 && g.added[cell as usize] > 0.0 }).count();
        assert_eq!(between, 0);
    }

    #[test]
    fn the_fit_finds_a_plane_and_falls_back() {
        let s: Vec<(f64, f64, f64)> = (0..50).map(|i| { let (u, v) = ((i % 7) as f64 - 3.0, (i / 7) as f64 - 3.0); (u, v, 5.0 + 0.1 * u - 0.2 * v) }).collect();
        let (a, b, c) = fit(&s, true).unwrap();
        assert!((a - 5.0).abs() < 1e-9 && (b - 0.1).abs() < 1e-9 && (c + 0.2).abs() < 1e-9);
        let (a, b, c) = fit(&s, false).unwrap();
        assert!(b == 0.0 && (a - 5.0).abs() < 0.1 && (c + 0.2).abs() < 0.05);
        assert_eq!(fit(&[(0.0, 0.0, 3.0), (0.0, 0.0, 5.0)], true), Some((4.0, 0.0, 0.0)));
        assert_eq!(fit(&[], true), None);
    }
}
