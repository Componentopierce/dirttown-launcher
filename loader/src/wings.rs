//! Blade wings on keys of their own (the Prinoth Leitwolf, mods/_leitwolf; a mod's `wings/wings.toml` switches it on).
//!
//! Written 2026-11-25 for build 26690600. UNTESTED IN GAME when written: see the README's Leitwolf section.
//!
//! What it hooks: `Rig_PosePlainNodes`, VA 0x1406f3210 (RVA 0x6f3210), which the dozer's pose function 0x1406f40a0
//! calls twice a frame. Read in redec/pseudo/1406f/1406f3210_Rig_PosePlainNodes.c and its disassembly:
//!   rcx            the only argument used (rdx, r8, r9 and xmm0..3 are written before they are read)
//!   [rcx]          -> the mesh's node vector { begin, end }, 0x50 bytes a node
//!   [rcx+8]        -> a bit set of nodes that are already posed this frame (skipped)
//!   [rcx+0x10]     -> the matrices of this frame, 0x40 bytes a node
//!   node +0x00     name: pointer, +0x08 length (the game's string)
//!   node +0x20     parent index, i32, negative for none
//!   node +0x30     stored position, 3 x f32
//!   node +0x40     stored quaternion, x y z w, 4 x f32
//! A plain node's matrix is its parent's matrix of this frame times its stored position and quaternion, and both are
//! read from the node vector on every call. So a node turns if its stored quaternion is rewritten, and its children
//! and its drawn parts follow; no matrix is written here.
//!
//! What it does: before the game's own code runs, if the mesh being posed carries the marker (the node named
//! `mark_node` has `mark` as its stored position, within 1e-5), the two wing nodes get a quaternion about the mesh's
//! up axis (+z; the mesh is x forward, y left, z up): left wing -(angle - mesh_deg), right wing +(angle - mesh_deg),
//! so a positive angle folds both forward. `angle` is one number for the whole game, moved by two keys at `rate_deg_s`
//! while this process owns the front window, kept between `min_deg` and `max_deg`. Every mesh without the marker is
//! left alone, and nothing is written outside the two nodes' 16 quaternion bytes.
//!
//! One wing at a time: each wing has its own angle. `fold_key` / `open_key` (and `fold_pad` / `open_pad`) move the
//! SELECTED wings: both (the start), the left one or the right one; `select_key` / `select_pad` steps that choice
//! both -> left -> right -> both on each press and writes the choice to the loader log (nothing is drawn on
//! screen). `left_fold_key`, `left_open_key`, `right_fold_key`, `right_open_key` and their `_pad` twins move one wing
//! whatever is selected. While the select chord is held the fold and open inputs are ignored, so a chord made of the
//! same buttons (the default: both stick clicks) does not also move the wings, bar the instant before the second
//! button lands.
//!
//! The cab display's needles (2026-11-25, later): `Dozer_PoseRig`, VA 0x1406f40a0, is hooked too, only to remember
//! its second argument (rdx; rcx, rdx and r8 are the three it reads) while it runs. The function reads rdx+0x438,
//! +0xAE0, +0xD60 and +0xDA0 itself, and rdx is taken to be the machine object, where the other modules read
//! +0x4d8 (f32, forward speed in m/s) and +0x8b8 (f32, engine rpm). `speed_node` and `rpm_node` are plain nodes
//! holding one needle each; their stored quaternion becomes a turn about `gauge_axis` by `gauge_sweep_deg` times
//! reading / full. A reading that is not a finite number in a sane range leaves the needles alone. The first
//! readings go to the loader log once, which is the check that rdx is the machine.
//!
//! The hydraulic sound (`hydraulic_volume` > 0): a small synth on winmm waveOut in a thread of its own, a pump
//! whine and an oil hiss while something moves, a relief hiss with the whine pulled down while a wing is held
//! against its stop and for 0.3 s after any motion ends. "Moves" is: a wing key acting, or the matrices of
//! `d5_frame` / `d5_blade` (the lift arm and the blade, body-relative) differing from the call before. What the
//! game's own blade controls ask for is not read, so the blade against ITS stops gives no relief sound from here.
//! (2026-11-25, after the user heard "only hydraulics" with the tiller down: the whine no longer starts on the hair's
//! breadth a floating blade moves every frame, only on a stroke of more than 0.004 a frame, and the tiller's own
//! whir is a fifth of what it was.)
//! `tiller_volume` > 0 adds the tiller at work while it is down: a motor whir, a low rumble beating at the pace of
//! the drum's teeth, and a snow hiss that grows with the machine's speed (full at 2 m/s). Engine state is not read:
//! it runs whenever the tiller is down and the machine is being drawn.
//!
//! The rear tiller (2026-11-25, later still). `tiller_node` is a plain node at the rear hitch carrying the whole
//! tiller, `drum_node` its child carrying the toothed drum. Their stored quaternions are written like the wings':
//! the tiller lifts about the mesh's left axis (+y) between `tiller_down_deg` (below level, so it can be dropped onto
//! the snow whatever height the machine rides at) and `tiller_up_deg`, 0 being level as modelled, on `tiller_raise_key` /
//! `tiller_lower_key`, and in FOLLOW mode swings about the up axis by -(the machine's turn rate x `follow_lag_s`),
//! at most `follow_max_deg`; `tiller_mode_key` steps FOLLOW and STATIC (locked straight). Each of raise and lower has
//! a second key (`tiller_raise_key2`, `tiller_lower_key2`), and `tiller_toggle_key` sends it all the way to level or
//! to the top on one press: Page Down (0x22) was never seen by GetAsyncKeyState on the user's machine (loader log,
//! 2026-11-25) while Page Up and Home were. The drum turns at
//! `drum_rpm` while the tiller is down.
//! Levelling the snow needs the sim thread, so the bore update 0x14096AD60 (rcx = world, called once a world tick;
//! tools/patch_breaker.py hooks its call site in the live exe, this hooks the function in the stock one) is hooked
//! and, when the tiller is down and the machine moves, the cells in a box behind the machine are levelled with the
//! recipe loader/src/blower.rs uses to take snow (record 0x211960, key 0x21e870, put 0x225ee0, the same guards):
//! each cell whose top layer is snow gets the box's mean surface less `tiller_press_m`, at most 8 cm a tick, and a
//! cell whose snow is gone (a rut pressed through to the layer below) gets a new snow layer up to that level.
//! `snow_dust` > 0 throws the game's own dust puffs, white, up and back from the tiller's rear edge while it levels
//! (0.9 x speed x snow_dust a tick, at most 4).
//! `corduroy_m` > 0 leaves ridges: alternate lines of cells along the heading stand that much above and below the
//! level. A cell is 0.25 m, so the ridges are half a metre apart, not the 3 cm of real corduroy.
//! `groom = true` (2026-12-06) marks every cell the tiller levels (and every rut it fills) as groomed, for the fine
//! corduroy of mods/_groomed_snow (rebuilt terrain_fs, terrain_fs_sheet, terrain_culvert_fs: tools/build_groom_shader_full.py,
//! tools/shaders/groom_snow_full.hlsli). The mark is the soil record's word at +4, the one the game's track stamps write
//! and its ground shader reads per cell: bit 31 set, tread kind 0 (bits 20, 21, 30 clear: "no mark" to the stock
//! shader and to every CPU reader of the word found, so without the rebuilt shaders the snow just looks smooth), the
//! heading in bits 0..5 (n x pi / 64, the stock convention, along = (cos a, sin a) in x, z), the snow's material row
//! in 14..18, the pass parity in 19 and the snow's thickness in 2 cm steps in 22..29 (the shader fades the corduroy
//! under fresh snow and where the snow is cut away). A machine driving over groomed snow stamps its own track over the
//! whole word, so the corduroy is gone in its tracks. Overrides the +4 word `tiller_erase_marks` copies (+8 and the
//! layer flag bits are still copied). Written 2026-12-06 for build 27140130. NOT RUN IN GAME.
//! The machine is the one the pose hook last saw drawing the marked mesh; its position and heading come from its
//! virtuals +0x88 and +0xa0. NOT RUN IN GAME when written.
//!
//! Controller: `fold_pad` and `open_pad` name XInput buttons, one or several joined by "+" that must all be held
//! (A B X Y LB RB LT RT BACK START LS RS UP DOWN LEFT RIGHT; LS and RS are the stick clicks, LT and RT count as held
//! past a third of their travel). All four XInput pads are read. The game reads its pad through SDL and knows
//! nothing of this: a button named here still does whatever the game has bound to it.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

// Two builds (2026-12-04): each address and offset starts as the demo's (build 26690600, so the demo runs as before)
// and init() swaps in the full game's (build 27140130) after checking the code there (full_values below).
static mut RVA_PLAIN: usize = 0x6f3210; // full 0x18d060: Rig_PosePlainNodes, the same code (only the machine's config field moved)
const NODE: usize = 0x50;
static mut T_PLAIN: usize = 0;

#[link(name = "user32")]
extern "system" {
    fn GetForegroundWindow() -> usize;
    fn GetWindowThreadProcessId(hwnd: usize, pid: *mut u32) -> u32;
    fn GetAsyncKeyState(vk: i32) -> i16;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
    fn GetTickCount64() -> u64;
    fn LoadLibraryA(name: *const u8) -> usize;
    fn GetProcAddress(module: usize, name: *const u8) -> usize;
}

/// XINPUT_STATE: u32 packet, u16 buttons, u8 LT, u8 RT, four i16 stick axes
type XGet = unsafe extern "system" fn(u32, *mut [u8; 16]) -> u32;
static mut XGET: usize = 0;
const LT_BIT: u32 = 0x1_0000;
const RT_BIT: u32 = 0x2_0000;

/// "LB + X" -> the XInput button bits that must all be down; None when a name is not known, Some(0) when empty.
fn chord(text: &str) -> Option<u32> {
    let mut m = 0u32;
    for name in text.split('+').map(|t| t.trim().to_ascii_uppercase()).filter(|t| !t.is_empty()) {
        m |= match name.as_str() {
            "A" => 0x1000, "B" => 0x2000, "X" => 0x4000, "Y" => 0x8000, "LB" => 0x100, "RB" => 0x200, "BACK" => 0x20, "START" => 0x10,
            "LS" => 0x40, "RS" => 0x80, "UP" => 1, "DOWN" => 2, "LEFT" => 4, "RIGHT" => 8, "LT" => LT_BIT, "RT" => RT_BIT,
            _ => return None,
        };
    }
    Some(m)
}

/// The buttons held on any of the four XInput pads, triggers as LT_BIT / RT_BIT.
unsafe fn pad_buttons() -> u32 {
    if XGET == 0 {
        return 0;
    }
    let get: XGet = std::mem::transmute(XGET);
    let mut all = 0u32;
    for user in 0..4u32 {
        let mut st = [0u8; 16];
        if get(user, &mut st) == 0 {
            all |= u16::from_le_bytes([st[4], st[5]]) as u32;
            if st[6] > 85 {
                all |= LT_BIT;
            }
            if st[7] > 85 {
                all |= RT_BIT;
            }
        }
    }
    all
}

#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct Settings {
    enabled: bool,
    fold_key: i32,
    open_key: i32,
    fold_pad: String,
    open_pad: String,
    select_key: i32,
    select_pad: String,
    left_fold_key: i32,
    left_open_key: i32,
    right_fold_key: i32,
    right_open_key: i32,
    left_fold_pad: String,
    left_open_pad: String,
    right_fold_pad: String,
    right_open_pad: String,
    rate_deg_s: f32,
    min_deg: f32,
    max_deg: f32,
    mesh_deg: f32,
    start_deg: f32,
    left_node: String,
    right_node: String,
    mark_node: String,
    mark: [f32; 3],
    speed_node: String,
    rpm_node: String,
    gauge_axis: [f32; 3],
    gauge_sweep_deg: f32,
    speed_full_kmh: f32,
    rpm_full: f32,
    hydraulic_volume: f32,
    tiller_volume: f32,
    tiller_node: String,
    drum_node: String,
    tiller_raise_key: i32,
    tiller_lower_key: i32,
    tiller_mode_key: i32,
    tiller_raise_key2: i32,
    tiller_lower_key2: i32,
    tiller_toggle_key: i32,
    tiller_raise_pad: String,
    tiller_lower_pad: String,
    tiller_mode_pad: String,
    tiller_up_deg: f32,
    tiller_down_deg: f32,
    tiller_rate_deg_s: f32,
    drum_rpm: f32,
    follow_max_deg: f32,
    follow_lag_s: f32,
    follow_sign: f32,
    tiller_start: String,
    flatten: bool,
    tiller_erase_marks: bool,
    corduroy_m: f32,
    groom: bool,
    snow_dust: f32,
    wing_plow: bool,
    wing_hinge_fwd_m: f32,
    wing_hinge_side_m: f32,
    wing_len_m: f32,
    blade_node_z: f32,
    blade_dust: f32,
    roller_dust: f32,
    roller_meshes: String,
    roller_skip: String,
    roller_width_m: f32,
    roller_near_m: f32,
    roller_far_m: f32,
    roller_press_m: f32,
    roller_min_speed: f32,
    roller_erase_marks: bool,
    tiller_behind_m: f32,
    tiller_depth_m: f32,
    tiller_width_m: f32,
    tiller_press_m: f32,
    tiller_min_speed: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            fold_key: 0xDB,
            open_key: 0xDD,
            fold_pad: "RS".into(),
            open_pad: "LS".into(),
            select_key: 0xDC,
            select_pad: "LS + RS".into(),
            left_fold_key: 0xBA,
            left_open_key: 0xDE,
            right_fold_key: 0xBD,
            right_open_key: 0xBB,
            left_fold_pad: String::new(),
            left_open_pad: String::new(),
            right_fold_pad: String::new(),
            right_open_pad: String::new(),
            rate_deg_s: 30.0,
            min_deg: -30.0,
            max_deg: 75.0,
            mesh_deg: 10.0,
            start_deg: 10.0,
            left_node: "angle_left_end_geo".into(),
            right_node: "angle_right_end_geo".into(),
            mark_node: "d5_yaw_geo".into(),
            mark: [0.0077148438, 0.0017700195, 0.0071716309],
            speed_node: String::new(),
            rpm_node: String::new(),
            gauge_axis: [1.0, 0.0, 0.0],
            gauge_sweep_deg: 240.0,
            speed_full_kmh: 25.0,
            rpm_full: 2400.0,
            hydraulic_volume: 0.0,
            tiller_volume: 0.0,
            tiller_node: String::new(),
            drum_node: String::new(),
            tiller_raise_key: 0x21,
            tiller_lower_key: 0x22,
            tiller_mode_key: 0x24,
            tiller_raise_key2: 0x2D,
            tiller_lower_key2: 0x2E,
            tiller_toggle_key: 0x30,
            tiller_raise_pad: String::new(),
            tiller_lower_pad: String::new(),
            tiller_mode_pad: String::new(),
            tiller_up_deg: 28.0,
            tiller_down_deg: -10.0,
            tiller_rate_deg_s: 20.0,
            drum_rpm: 240.0,
            follow_max_deg: 14.0,
            follow_lag_s: 0.5,
            follow_sign: 1.0,
            tiller_start: "down".into(),
            flatten: true,
            tiller_erase_marks: false,
            corduroy_m: 0.0,
            groom: false,
            snow_dust: 0.0,
            wing_plow: false,
            wing_hinge_fwd_m: 3.71,
            wing_hinge_side_m: 1.34,
            wing_len_m: 1.3,
            blade_node_z: 0.486,
            blade_dust: 0.0,
            roller_dust: 0.0,
            roller_meshes: String::new(),
            roller_skip: "asphalt, concrete, rock, ice".into(),
            roller_width_m: 2.2,
            roller_near_m: 1.0,
            roller_far_m: 2.6,
            roller_press_m: 0.0,
            roller_min_speed: 0.1,
            roller_erase_marks: true,
            tiller_behind_m: -4.3,
            tiller_depth_m: 0.9,
            tiller_width_m: 3.4,
            tiller_press_m: 0.02,
            tiller_min_speed: 0.15,
        }
    }
}

struct State {
    cfg: Settings,
    /// degrees forward of the board: [left, right]
    angle: [f32; 2],
    /// 0 both wings, 1 the left one, 2 the right one
    sel: u8,
    sel_down: bool,
    /// pad chords: fold, open, select, left fold, left open, right fold, right open
    masks: [u32; 7],
    last_ms: u64,
    /// the node vector last looked at (begin, end) and what was found in it: (mark, left, right) node indices
    seen: (usize, usize),
    found: Option<(usize, usize, usize)>,
    /// speed needle, rpm needle, d5_frame, d5_blade: node indices in the marked mesh, when it has them
    extra: [Option<usize>; 6],
    tmasks: [u32; 3],
    tiller_deg: f32,
    follow: bool,
    mode_down: bool,
    drum_phase: f32,
    swing: f32,
    tiller_goal: Option<f32>,
    toggle_down: bool,
    said_gauge: bool,
    posed_marked: bool,
    last_mats: [[f32; 12]; 2],
    move_until: u64,
    sigh_until: u64,
    was_moving: bool,
    wing_flow: bool,
    wing_relief: bool,
    relief_start: u64,
    said: bool,
    moved: bool,
}

static ST: Mutex<Option<State>> = Mutex::new(None);

pub unsafe fn init(base: usize) -> String {
    let Some(text) = crate::data::game_file("wings/wings.toml") else {
        return "wings: off (no loaded mod carries wings/wings.toml)".to_string();
    };
    let cfg: Settings = match toml::from_str(&String::from_utf8_lossy(&text)) {
        Ok(c) => c,
        Err(e) => return format!("wings: off, wings/wings.toml does not parse ({})", e.to_string().lines().next().unwrap_or("")),
    };
    if !cfg.enabled {
        return "wings: off (enabled = false in wings/wings.toml)".to_string();
    }
    if !(cfg.min_deg < cfg.max_deg) || !(cfg.rate_deg_s > 0.0) || cfg.left_node.is_empty() || cfg.right_node.is_empty() || cfg.mark_node.is_empty() {
        return "wings: off (wings/wings.toml: need min_deg < max_deg, rate_deg_s > 0 and the three node names)".to_string();
    }
    let mut masks = [0u32; 7];
    for (k, text) in [&cfg.fold_pad, &cfg.open_pad, &cfg.select_pad, &cfg.left_fold_pad, &cfg.left_open_pad, &cfg.right_fold_pad, &cfg.right_open_pad].iter().enumerate() {
        match chord(text) {
            Some(m) => masks[k] = m,
            None => return format!("wings: off (wings/wings.toml: the pad entry {text:?} names a button this does not know)"),
        }
    }
    let mut tmasks = [0u32; 3];
    for (k, text) in [&cfg.tiller_raise_pad, &cfg.tiller_lower_pad, &cfg.tiller_mode_pad].iter().enumerate() {
        match chord(text) {
            Some(m) => tmasks[k] = m,
            None => return format!("wings: off (wings/wings.toml: the pad entry {text:?} names a button this does not know)"),
        }
    }
    let tiller_deg = if cfg.tiller_start == "up" { cfg.tiller_up_deg } else { 0.0 };
    CFG_TILLER.store(!cfg.tiller_node.is_empty() && cfg.flatten, Ordering::Relaxed);
    ERASE_MARKS.store(cfg.tiller_erase_marks, Ordering::Relaxed);
    GROOM.store(cfg.groom, Ordering::Relaxed);
    CFG_ROLLERS.store(!cfg.roller_meshes.trim().is_empty(), Ordering::Relaxed);
    CFG_DUST.store(cfg.blade_dust > 0.0, Ordering::Relaxed);
    if crate::is_full(crate::build()) {
        if let Err(e) = full_values(base) {
            return format!("wings: off, {e}");
        }
    }
    BASE.store(base, Ordering::Relaxed);
    let mut pad = "no pad buttons set";
    if masks.iter().any(|m| *m != 0) || tmasks.iter().any(|m| *m != 0) {
        pad = "no XInput DLL, so keys only";
        for name in [&b"xinput1_4.dll\0"[..], &b"xinput9_1_0.dll\0"[..]] {
            let m = LoadLibraryA(name.as_ptr());
            if m != 0 {
                XGET = GetProcAddress(m, b"XInputGetState\0".as_ptr());
                if XGET != 0 {
                    pad = "XInput pad read";
                    break;
                }
            }
        }
    }
    let line = format!(
        "wings: on; keys {:#x} (fold forward) and {:#x} (open, sweep back), pad {:?} and {:?} ({pad}); select {:#x} / pad {:?}; left wing {:#x} {:#x}, right wing {:#x} {:#x}; {} deg/s, {} .. {} deg, nodes {} / {}, marker on {}; plain-node pose {:#x} hooked{}",
        cfg.fold_key, cfg.open_key, cfg.fold_pad, cfg.open_pad, cfg.select_key, cfg.select_pad, cfg.left_fold_key, cfg.left_open_key, cfg.right_fold_key, cfg.right_open_key, cfg.rate_deg_s, cfg.min_deg, cfg.max_deg, cfg.left_node, cfg.right_node, cfg.mark_node, { RVA_PLAIN },
        if cfg.groom { "; groom on (the tiller marks the snow it levels for mods/groomed_snow's corduroy)" } else { "" }
    );
    let start = cfg.start_deg.clamp(cfg.min_deg, cfg.max_deg);
    if let Ok(mut g) = ST.lock() {
        *g = Some(State { cfg, angle: [start, start], sel: 0, sel_down: false, masks, last_ms: 0, seen: (0, 0), found: None, said: false, moved: false, extra: [None; 6], tmasks, tiller_deg, follow: true, mode_down: false, drum_phase: 0.0, swing: 0.0, tiller_goal: None, toggle_down: false, said_gauge: false, posed_marked: false, last_mats: [[0.0; 12]; 2], move_until: 0, sigh_until: 0, was_moving: false, wing_flow: false, wing_relief: false, relief_start: 0 });
    }
    match crate::detour(base + RVA_PLAIN, h_plain as usize) {
        Ok(t) => {
            T_PLAIN = t;
            if CFG_TILLER.load(Ordering::Relaxed) || CFG_ROLLERS.load(Ordering::Relaxed) || CFG_DUST.load(Ordering::Relaxed) {
                match crate::detour(base + RVA_BORE, h_bore as *const () as usize) {
                    Ok(t) => T_BORE = t,
                    Err(e) => crate::log(&format!("wings: the bore update {:#x} was not hooked ({e}): the tiller will not level snow", { RVA_BORE })),
                }
            }
            match crate::detour(base + RVA_RIG, h_rig as *const () as usize) {
                Ok(t) => T_RIG = t,
                Err(e) => crate::log(&format!("wings: the dozer pose {:#x} was not hooked ({e}): no live needles", { RVA_RIG })),
            }
            let (vol, tvol) = ST.lock().ok().and_then(|g| g.as_ref().map(|s| (s.cfg.hydraulic_volume, s.cfg.tiller_volume))).unwrap_or((0.0, 0.0));
            if vol > 0.0 || tvol > 0.0 {
                VOLUME.store((vol.clamp(0.0, 2.0) * 1000.0) as u32, Ordering::Relaxed);
                TILLER_VOLUME.store((tvol.clamp(0.0, 2.0) * 1000.0) as u32, Ordering::Relaxed);
                std::thread::spawn(|| sound());
            }
        }
        Err(e) => {
            if let Ok(mut g) = ST.lock() {
                *g = None;
            }
            return format!("wings: off, the hook did not go in ({e})");
        }
    }
    line
}

unsafe fn name_is(node: usize, want: &str) -> bool {
    let (p, n) = (*(node as *const usize), *((node + 8) as *const usize));
    p != 0 && n == want.len() && std::slice::from_raw_parts(p as *const u8, n) == want.as_bytes()
}

unsafe fn marked(node: usize, mark: &[f32; 3]) -> bool {
    let p = (node + 0x30) as *const f32;
    (0..3).all(|k| (*p.add(k) - mark[k]).abs() < 1e-5)
}

static mut RVA_RIG: usize = 0x6f40a0; // full 0x18e2a0: Dozer_PoseRig, rcx rdx r8 as before, rdx = the machine
static mut T_RIG: usize = 0;
/// the machine whose rig is being posed right now (Dozer_PoseRig's rdx), 0 outside it
static MACHINE: AtomicUsize = AtomicUsize::new(0);
static FLOW: AtomicU32 = AtomicU32::new(0);
static RELIEF: AtomicU32 = AtomicU32::new(0);
static VOLUME: AtomicU32 = AtomicU32::new(0);
static TILLER_VOLUME: AtomicU32 = AtomicU32::new(0);
/// 1000 while the tiller is down and its drum turns; and how fast the machine moves, 0..1000 at 2 m/s
static TILLER_RUN: AtomicU32 = AtomicU32::new(0);
static TILLER_CHURN: AtomicU32 = AtomicU32::new(0);
static TILLER_AT: AtomicU64 = AtomicU64::new(0); // when TILLER_RUN was last set (the loudest of the last 0.1 s)
static TILLER_WAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TILLER_SAID: AtomicU32 = AtomicU32::new(0);
static HEARD_MS: AtomicU64 = AtomicU64::new(0);

unsafe extern "system" fn h_rig(a: usize, machine: usize, c: usize, d: usize) -> usize {
    MACHINE.store(machine, Ordering::Relaxed);
    if machine > 0x10000 && DOZER_VT.load(Ordering::Relaxed) == 0 {
        DOZER_VT.store(*(machine as *const usize), Ordering::Relaxed);
    }
    let f: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_RIG);
    let r = f(a, machine, c, d);
    MACHINE.store(0, Ordering::Relaxed);
    r
}

#[repr(C)]
struct WaveFormat {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes_per_s: u32,
    align: u16,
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

/// The hydraulic synth: 22050 Hz mono, four 20 ms buffers kept queued. FLOW and RELIEF are 0..1000, set from the
/// pose hook; both fall to nothing when the marked mesh has not been posed for 0.3 s (the machine is gone).
fn sound() {
    unsafe {
        const RATE: f32 = 22050.0;
        const N: usize = 441;
        // 2026-12-07: the output opens only when there is something to play (a wing or the blade moving, the tiller at
        // work), not at start-up: an idle synth holds no audio device, and a test harness that takes waveOut over at the
        // game's first frame (tools/sdl_shim) records it instead of it reaching the speakers.
        while FLOW.load(Ordering::Relaxed) == 0 && RELIEF.load(Ordering::Relaxed) == 0 && TILLER_RUN.load(Ordering::Relaxed) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let fmt = WaveFormat { tag: 1, channels: 1, rate: RATE as u32, bytes_per_s: RATE as u32 * 2, align: 2, bits: 16, extra: 0 };
        let mut out = 0isize;
        if waveOutOpen(&mut out, 0xFFFF_FFFF, &fmt, 0, 0, 0) != 0 {
            crate::log("wings: no sound device for the hydraulic sound");
            return;
        }
        let mut bufs = vec![[0i16; N]; 4];
        let mut hdrs: Vec<WaveHdr> = (0..4).map(|k| WaveHdr { data: bufs[k].as_mut_ptr() as *mut u8, len: (N * 2) as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: std::ptr::null_mut(), reserved: 0 }).collect();
        for h in hdrs.iter_mut() {
            waveOutPrepareHeader(out, h, std::mem::size_of::<WaveHdr>() as u32);
        }
        let (mut flow, mut relief, mut ph, mut lp, mut lp2) = (0f32, 0f32, 0f32, 0f32, 0f32);
        // the tiller at work: a motor whir, the drum's rumble beating at the teeth's pace, snow hiss with speed
        let (mut run, mut churn, mut ph_whir, mut ph_teeth, mut lp3) = (0f32, 0f32, 0f32, 0f32, 0f32);
        let mut seed = 0x2545F491u32;
        loop {
            let mut wrote = false;
            for k in 0..4 {
                if hdrs[k].flags & 0x10 != 0 {
                    continue; // still queued
                }
                let alive = GetTickCount64().saturating_sub(HEARD_MS.load(Ordering::Relaxed)) < 300;
                let (tf, tr) = if alive { (FLOW.load(Ordering::Relaxed) as f32 / 1000.0, RELIEF.load(Ordering::Relaxed) as f32 / 1000.0) } else { (0.0, 0.0) };
                let vol = VOLUME.load(Ordering::Relaxed) as f32 / 1000.0;
                let tvol = TILLER_VOLUME.load(Ordering::Relaxed) as f32 / 1000.0;
                let (trun, tchurn) = if alive { (TILLER_RUN.load(Ordering::Relaxed) as f32 / 1000.0, TILLER_CHURN.load(Ordering::Relaxed) as f32 / 1000.0) } else { (0.0, 0.0) };
                for smp in bufs[k].iter_mut() {
                    flow += (tf - flow) * 0.0015;
                    relief += (tr - relief) * 0.0025;
                    let hz = 190.0 + 60.0 * flow - 48.0 * relief;
                    ph += std::f32::consts::TAU * hz / RATE;
                    if ph > std::f32::consts::TAU {
                        ph -= std::f32::consts::TAU;
                    }
                    let tone = ph.sin() + 0.45 * (2.0 * ph).sin() + 0.22 * (3.0 * ph).sin();
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let white = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
                    lp += (white - lp) * 0.35; // below about 1.5 kHz
                    lp2 += (white - lp2) * 0.06; // below about 200 Hz
                    let hiss = lp - lp2; // the band between
                    let air = white - lp; // the top
                    run += (trun - run) * 0.0006; // about a tenth of a second to spin up or down
                    churn += (tchurn - churn) * 0.0006;
                    ph_whir = (ph_whir + std::f32::consts::TAU * (250.0 + 70.0 * run) / RATE) % std::f32::consts::TAU;
                    ph_teeth = (ph_teeth + std::f32::consts::TAU * 38.0 * run.max(0.2) / RATE) % std::f32::consts::TAU;
                    lp3 += (white - lp3) * 0.03; // below about 100 Hz: the drum's rumble
                    let beat = 0.55 + 0.45 * ph_teeth.sin();
                    let work = run * (0.012 * ph_whir.sin() + 0.006 * (2.0 * ph_whir).sin() + 1.1 * lp3 * beat + 0.03 * hiss * beat + churn * (0.14 * air + 0.06 * hiss));
                    let v = vol * ((0.10 * tone + 0.07 * hiss) * flow.max(relief * 0.8) + (0.10 * air + 0.07 * hiss) * relief) + tvol * work;
                    *smp = (v / (1.0 + v.abs()) * 30000.0) as i16;
                }
                hdrs[k].flags &= !1;
                waveOutWrite(out, &mut hdrs[k], std::mem::size_of::<WaveHdr>() as u32);
                wrote = true;
            }
            if !wrote {
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        }
    }
}

/// a * b for quaternions x y z w (b is applied first)
fn qmul(a: &[f32; 4], b: &[f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

// ---- the tiller's work on the snow: on the sim thread, from the bore update --------------------------------------
static mut RVA_BORE: usize = 0x96AD60;     // full 0xcc7c40  (only caller: the world tick, rcx = world)
static mut RVA_KEY: usize = 0x21e870;      // full 0x72f490
static mut RVA_RECORD: usize = 0x211960;   // full 0x71f470
static mut RVA_PUT: usize = 0x225ee0;      // full 0x737520
static mut W_FIELD: usize = 0x1d78;        // full 0x3830
static mut W_NX: usize = 0x1db0;           // full 0x38cc
static mut W_NZ: usize = 0x1db4;           // full 0x38d0
static mut W_CPR: usize = 0x1db8;          // full 0x38d4
static mut W_CELL: usize = 0x1dc0;         // full 0x38dc
static mut W_OX: usize = 0x1dd0;           // full 0x38ec
static mut W_OZ: usize = 0x1dd4;           // full 0x38f0
static mut W_LOCK: usize = 0xee1a;         // full 0x157ea
static mut W_BUSY: usize = 0xeee0;         // full 0x158c8
static mut W_MATERIALS: usize = 0x15b0;    // full 0x3090
static mut W_MACHINES: usize = 0xe8c0;     // full 0x14c60
static mut F_APPLIED: usize = 0x608;       // full 0x818
static mut F_WANTED: usize = 0x620;        // full 0x830
static mut MAT_ROW: usize = 0x128;         // full 0x170
static mut M_SPEED: usize = 0x4d8;         // full 0x66c   f32 signed forward speed
static mut M_RPM: usize = 0x8b8;           // full 0xa50   f32 engine rpm
static mut M_BLADE: usize = 0xDC0;         // full 0x12e0  the dozer's +0xDC0 (a GUESS in the demo too; aligned in Dozer_PoseRig)
static mut VT_POSITION: usize = 0x88;      // full 0xb0    Machine virtuals (config +0x28 in both)
static mut VT_FORWARD: usize = 0xa0;       // full 0xf0
static mut MESH_SCAN: usize = 0xc00;       // full 0x1800 ? how far mesh_stem looks for the ".mesh" string

/// The full game's values (build 27140130, 2026-12-04), after checking the code at each address this module calls or hooks.
/// crate::pick(public build 27140130, staging build 27184849); staging values found 2026-12-06
/// (D:\dt_port_work\staging\reports\E.md), ported, not run.
unsafe fn full_values(base: usize) -> Result<(), String> {
    for (name, rva, hex) in [
        ("plain-node pose", crate::pick(0x18d060, 0x1a83a0), crate::pick("4157415641554154555756534881ecf8000000c5f811b424", "4157415641554154555756534881ecf8000000c5f811b424")),
        ("dozer pose", crate::pick(0x18e2a0, 0x1a95e0), crate::pick("4157415641554154555756534881ece80a0000c5f811b424", "4157415641554154555756534881ec780b0000c5f811b424")),
        ("bore update", crate::pick(0xcc7c40, 0xd14da0), crate::pick("4157415641554154555756534881ec88040000c5f811b424", "4157415641554154555756534881ec68040000c5f811b424")),
        ("key", crate::pick(0x72f490, 0x760210), crate::pick("5756534883ec304989ca4489c04889d131d2f7b19c000000", "5756534883ec304989ca4489c04889d131d2f7b19c000000")),
        ("record", crate::pick(0x71f470, 0x750230), crate::pick("5756534c8b891808000089d04189d031d2f7b19c000000c1", "5756534c8b891808000089d04189d031d2f7b19c000000c1")),
        ("put", crate::pick(0x737520, 0x7683e0), crate::pick("41565756534883ec488b7a04448b0a4889cb85ff0f888601", "41565756534883ec488b7a04448b0a4889cb85ff0f888601")),
        ("aligned new", crate::pick(0x1acc650, 0x1b43cd0), crate::pick("5756534883ec20488d42ff4889d34831c24839d0733b4885", "5756534883ec20488d42ff4889d34831c24839d0733b4885")),
        ("aligned delete", crate::pick(0x1acc570, 0x1b43bf0), crate::pick("4c89c2e9d8ffffff", "4c89c2e9d8ffffff")),
    ] {
        if !crate::settle::code_is(base, rva, hex) {
            return Err(format!("the code at {rva:#x} ({name}) is not what was read in build {}", crate::build()));
        }
    }
    RVA_PLAIN = crate::pick(0x18d060, 0x1a83a0);
    RVA_RIG = crate::pick(0x18e2a0, 0x1a95e0);
    RVA_BORE = crate::pick(0xcc7c40, 0xd14da0);
    RVA_KEY = crate::pick(0x72f490, 0x760210);
    RVA_RECORD = crate::pick(0x71f470, 0x750230);
    RVA_PUT = crate::pick(0x737520, 0x7683e0);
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
    F_APPLIED = crate::pick(0x818, 0x818);
    F_WANTED = crate::pick(0x830, 0x830);
    MAT_ROW = crate::pick(0x170, 0x170);
    M_SPEED = crate::pick(0x66c, 0x68c);
    M_RPM = crate::pick(0xa50, 0xa7c);
    M_BLADE = crate::pick(0x12e0, 0x1300);
    VT_POSITION = crate::pick(0xb0, 0xb0);
    VT_FORWARD = crate::pick(0xf0, 0xf0);
    MESH_SCAN = crate::pick(0x1800, 0x1800);
    W_PUFFS = crate::pick(0x163d0, 0x16950);
    RVA_ALIGNED_NEW = crate::pick(0x1acc650, 0x1b43cd0);
    RVA_ALIGNED_DELETE = crate::pick(0x1acc570, 0x1b43bf0);
    Ok(())
}
static mut T_BORE: usize = 0;
static BASE: AtomicUsize = AtomicUsize::new(0);
static SAID_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SAID_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ERASE_MARKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static GROOM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The groom word for the soil record's +4 (see the module text, `groom`): travel along (tx, tz) in x, z, the top
/// layer's material row and thickness (m). Bits 6..13 stay 0: the shader anchors the ridges to the grid.
fn groom_word(tx: f32, tz: f32, mat: u32, thick: f32) -> u32 {
    let k = ((tz.atan2(tx) / (std::f32::consts::PI / 64.0)).round() as i32).rem_euclid(128) as u32;
    let q = if thick >= 5.08 { 255 } else { ((thick / 0.02).round().max(0.0) as u32).min(254) };
    (1 << 31) | (k % 64) | ((mat & 31) << 14) | (((k >= 64) as u32) << 19) | (q << 22)
}
/// both wings' angles (f32 bits, degrees forward of the board), and the blade node's height in the body's frame
static WING_DEG: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
static BLADE_Z: AtomicU32 = AtomicU32::new(0);
/// the dozer class's vtable, learnt from the first machine Dozer_PoseRig is called for
static DOZER_VT: AtomicUsize = AtomicUsize::new(0);
static CFG_DUST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CFG_ROLLERS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CFG_TILLER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TILLER_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LEIT_MACHINE: AtomicUsize = AtomicUsize::new(0);
/// the swing the tiller should have now, radians as f32 bits
static SWING: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
struct Key {
    cell: u32,
    sheet: i32,
    slot: u32,
}
type Rec = [u8; 32];
fn f32_at(r: &Rec, o: usize) -> f32 {
    f32::from_le_bytes([r[o], r[o + 1], r[o + 2], r[o + 3]])
}

struct Till {
    world: usize,
    world_ticks: u64,
    snow: u32,
    heading: f32,
    have_heading: bool,
    said: bool,
    cells: u64,
    last_said_ms: u64,
    params: Option<[f32; 10]>,
    plow: Option<[f32; 4]>,
    dust_cfg: [f32; 2],
    plow_said: bool,
    plow_moved: f64,
    dust_said: bool,
    seed: u32,
    idle_said: bool,
    rut_said: bool,
    marks_said: bool,
    fill_said: bool,
    groom_said: bool,
    /// machines already asked: (machine, is a roller)
    rollers: Vec<(usize, bool)>,
    roll_cfg: Option<(Vec<String>, Vec<String>, [f32; 5], bool)>,
    mat_names: Vec<String>,
    roll_cells: u64,
    roll_said_ms: u64,
}
static TILL: Mutex<Till> = Mutex::new(Till { world: 0, world_ticks: 0, snow: u32::MAX, heading: 0.0, have_heading: false, said: false, cells: 0, last_said_ms: 0, params: None, plow: None, dust_cfg: [0.0; 2], plow_said: false, plow_moved: 0.0, dust_said: false, seed: 0x9E3779B9, idle_said: false, rut_said: false, marks_said: false, fill_said: false, groom_said: false, rollers: Vec::new(), roll_cfg: None, mat_names: Vec::new(), roll_cells: 0, roll_said_ms: 0 });

unsafe extern "system" fn h_bore(world: usize, a: usize, b: usize, c: usize) -> usize {
    till(world);
    let f: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_BORE);
    f(world, a, b, c)
}

#[link(name = "kernel32")]
extern "system" {
    fn ReadProcessMemory(process: isize, addr: *const core::ffi::c_void, buf: *mut core::ffi::c_void, len: usize, read: *mut usize) -> i32;
}

/// Memory that may not be there (a config's fields, a name): read through the system, so a bad address is a no.
unsafe fn peek_into(addr: usize, buf: &mut [u8]) -> bool {
    let mut n = 0usize;
    addr >= 0x10000 && ReadProcessMemory(-1, addr as *const core::ffi::c_void, buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len(), &mut n) != 0 && n == buf.len()
}

/// The stem of the mesh a machine's config names ("tandem" for .../tandem.mesh): the first string in the config that
/// ends in .mesh (as loader/src/blower.rs finds it).
unsafe fn mesh_stem(cfg: usize) -> Option<String> {
    for off in (0..MESH_SCAN).step_by(8) {
        let mut pl = [0u8; 16];
        if !peek_into(cfg + off, &mut pl) {
            break;
        }
        let (ptr, len) = (usize::from_le_bytes(pl[..8].try_into().unwrap()), usize::from_le_bytes(pl[8..].try_into().unwrap()));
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

fn rnd_f(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / 16_777_216.0
}

/// A dust colour for a material, by its name in the world's table (linear-ish, as the puff list takes it).
fn mat_rgb(names: &[String], row: u32) -> [f32; 3] {
    match names.get(row as usize).map(|s| s.as_str()).unwrap_or("") {
        "snow" | "ice" => [0.96, 0.97, 1.0],
        "sand" => [0.78, 0.70, 0.52],
        "clay" => [0.62, 0.42, 0.30],
        "gravel" | "rock" | "moraine" => [0.55, 0.54, 0.52],
        "asphalt" | "roadmix" => [0.30, 0.30, 0.31],
        "concrete" => [0.66, 0.66, 0.64],
        "topsoil" | "duff" => [0.32, 0.25, 0.18],
        _ => [0.50, 0.40, 0.30], // dirt and anything else
    }
}

/// One puff at `at` (world x, y, z) with a little scatter added to `vel`.
unsafe fn puff_at(w: usize, base: usize, seed: &mut u32, at: [f32; 3], vel: [f32; 3], rgb: [f32; 3], size: f32, alpha: f32) {
    let mut puff = [0u8; PUFF];
    let pos = [at[0] as f64, at[1] as f64, at[2] as f64, 0.0f64];
    let v = [vel[0] + (rnd_f(seed) - 0.5) * 0.6, vel[1] + rnd_f(seed) * 0.6, vel[2] + (rnd_f(seed) - 0.5) * 0.6, 0.0f32];
    for k in 0..4 {
        puff[k * 8..k * 8 + 8].copy_from_slice(&pos[k].to_le_bytes());
        puff[0x20 + k * 4..0x24 + k * 4].copy_from_slice(&v[k].to_le_bytes());
    }
    let mut f = |o: usize, x: f32| puff[o..o + 4].copy_from_slice(&x.to_le_bytes());
    f(0x30, 0.0);
    f(0x34, 1.0 + rnd_f(seed) * 1.0);
    f(0x38, size * (0.7 + rnd_f(seed) * 0.6));
    f(0x3c, rgb[0]);
    f(0x40, rgb[1]);
    f(0x44, rgb[2]);
    f(0x48, -0.4);
    f(0x4c, 0.8);
    f(0x50, alpha);
    push_puff(w, base, &puff);
}

/// Dust from every dozer-class blade (2026-11-25, the user: "all blades should output dust depending on material").
/// A dozer is a machine with the vtable Dozer_PoseRig was first called for. Its blade is taken to be the last of the
/// bodies the pose function reads from the machine: position f64[3] at +0xDC0 (a GUESS from the offsets that function
/// reads, logged once with the ground under it so a run shows whether it is the blade). While the machine moves and
/// that point is less than 0.9 m over the ground, puffs in the colour of the ground's top material rise there.
unsafe fn blade_dust(w: usize, base: usize, t: &mut Till) {
    let dvt = DOZER_VT.load(Ordering::Relaxed);
    if dvt == 0 {
        return;
    }
    let (nx, nz) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    if nx == 0 || nz == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 {
        return;
    }
    let (mb, me) = (*((w + W_MACHINES) as *const usize), *((w + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(base + RVA_RECORD);
    for i in 0..(me - mb) / 8 {
        let m = *((mb + i * 8) as *const usize);
        if m < 0x10000 || *(m as *const usize) != dvt {
            continue;
        }
        let speed = *((m + M_SPEED) as *const f32);
        if !speed.is_finite() || speed.abs() < 0.3 {
            continue;
        }
        let mut b = [0u8; 24];
        if !peek_into(m + M_BLADE, &mut b) {
            continue;
        }
        let bp = [f64::from_le_bytes(b[0..8].try_into().unwrap()), f64::from_le_bytes(b[8..16].try_into().unwrap()), f64::from_le_bytes(b[16..24].try_into().unwrap())];
        let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
        let vt = dvt;
        let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(*((vt + VT_POSITION) as *const usize));
        let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(*((vt + VT_FORWARD) as *const usize));
        position(&mut pos, m);
        forward(&mut fwd, m);
        if !bp.iter().all(|v| v.is_finite()) || (bp[0] - pos[0]).abs() > 12.0 || (bp[2] - pos[2]).abs() > 12.0 || (bp[1] - pos[1]).abs() > 8.0 {
            if !t.dust_said {
                t.dust_said = true;
                crate::log(&format!("wings: blade dust: machine {i}: +0xDC0 is not a place near the machine ({bp:?} against {:?}): no blade dust", &pos[..3]));
            }
            continue;
        }
        let (gx, gz) = ((bp[0] as f32 / cs).floor() as i32 - ox, (bp[2] as f32 / cs).floor() as i32 - oz);
        if gx < 0 || gz < 0 || gx as u32 >= nx || gz as u32 >= nz {
            continue;
        }
        let p = record(w + W_FIELD, gz as u32 * nx + gx as u32);
        if p.is_null() {
            continue;
        }
        let r: Rec = *p;
        let Some(li) = (0..4usize).rev().find(|&l| f32_at(&r, 16 + 4 * l) > 0.0) else { continue };
        let h = f32_at(&r, 0) + (0..4).map(|l| f32_at(&r, 16 + 4 * l)).sum::<f32>();
        let mat = (u32::from_le_bytes([r[12], r[13], r[14], r[15]]) >> (8 * li)) & 31;
        if !t.dust_said {
            t.dust_said = true;
            crate::log(&format!("wings: blade dust: machine {i}: +0xDC0 = ({:.2}, {:.2}, {:.2}), machine at ({:.2}, {:.2}, {:.2}), ground {h:.2} m, top material {}", bp[0], bp[1], bp[2], pos[0], pos[1], pos[2], t.mat_names.get(mat as usize).map(|s| s.as_str()).unwrap_or("?")));
        }
        if bp[1] as f32 - h > 0.9 {
            continue; // carried clear of the ground
        }
        let fl = (fwd[0] * fwd[0] + fwd[2] * fwd[2]).sqrt().max(0.01);
        let (fx, fz) = (fwd[0] / fl, fwd[2] / fl);
        let want = (speed.abs() * 0.6 * t.dust_cfg[0]).min(2.0);
        let n = want.floor() as u32 + if rnd_f(&mut t.seed) < want.fract() { 1 } else { 0 };
        for _ in 0..n {
            let u = (rnd_f(&mut t.seed) * 2.0 - 1.0) * 1.6;
            puff_at(w, base, &mut t.seed, [bp[0] as f32 + fz * u + fx * 0.4, h + 0.15, bp[2] as f32 - fx * u + fz * 0.4], [fx * 0.5 * speed.signum(), 0.5, fz * 0.5 * speed.signum()], mat_rgb(&t.mat_names, mat), 0.5, 0.25);
        }
    }
}

/// The snow follows the wings (2026-11-25, the user: "if wings are open it should come out to that side"). The
/// game's own blade is one straight board ([blade] width, now the middle board only); the wings are this. Each wing
/// is a wall from its hinge to its tip at its own angle. While the machine drives forward with the blade near the
/// ground, the snow lying up to 0.45 m ahead of a wing (above 3 cm) is taken, 60 % a tick, and put half a metre
/// further on along the wing's face, shifted along the wing towards its trailing end by how much the wing is
/// angled: off the tip of a wing swept back, in towards the board from a wing folded forward. Where the heap ahead
/// is already over 0.7 m it goes sideways past the trailing end instead, so it rolls off that side. Snow is moved,
/// not made or lost. The hinge is `wing_hinge_fwd_m` ahead of the machine's position and `wing_hinge_side_m` out,
/// which assumes the position is the middle of the tracks and the blade is not swung.
unsafe fn plow_wings(w: usize, base: usize, t: &mut Till, p: [f32; 2], fw: [f32; 2], speed: f32) {
    let Some([hinge_fwd, hinge_side, len, node_z]) = t.plow else { return };
    let bz = f32::from_bits(BLADE_Z.load(Ordering::Relaxed));
    if !speed.is_finite() || speed < 0.2 || t.snow == u32::MAX || !(bz > node_z - 0.30 && bz < node_z + 0.22) {
        return;
    }
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    let busy = *((w + W_BUSY) as *const usize);
    if nx == 0 || nz == 0 || cpr == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 || busy == 0 {
        return;
    }
    let f = w + W_FIELD;
    let (applied, wanted) = (*((f + F_APPLIED) as *const usize), *((f + F_WANTED) as *const usize));
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(base + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(base + RVA_RECORD);
    let put: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(base + RVA_PUT);
    let snow = t.snow;
    let ok_chunk = |ix: i32, iz: i32| -> bool {
        let chunk = (((iz as u32) >> 5) * cpr + ((ix as u32) >> 5)) as usize;
        *((busy + chunk * 64 + 44) as *const u8) == 0 && !(applied != 0 && wanted != 0 && *((applied + chunk * 4) as *const u32) < *((wanted + chunk * 4) as *const u32))
    };
    let (fx, fz) = (fw[0], fw[1]);
    let (lx, lz) = (fz, -fx);
    let mut moved = 0f64;
    for (side, sgn) in [(0usize, 1.0f32), (1, -1.0)] {
        let a = f32::from_bits(WING_DEG[side].load(Ordering::Relaxed)).to_radians();
        let (sa, ca) = (a.sin(), a.cos());
        let d = [lx * sgn * ca + fx * sa, lz * sgn * ca + fz * sa]; // hinge to tip
        let n = [fx * ca - lx * sgn * sa, fz * ca - lz * sgn * sa]; // the face, forward-ish
        let h0 = [p[0] + fx * hinge_fwd + lx * sgn * hinge_side, p[1] + fz * hinge_fwd + lz * sgn * hinge_side];
        let slide = if a < 0.0 { 1.0 } else { -1.0 } * sa.abs(); // along d: to the tip when swept back, to the hinge when folded
        let reach = len + 1.0;
        let (cx, cz, rc) = ((h0[0] / cs).floor() as i32 - ox, (h0[1] / cs).floor() as i32 - oz, (reach / cs).ceil() as i32);
        for iz in (cz - rc).max(0)..=(cz + rc).min(nz as i32 - 1) {
            for ix in (cx - rc).max(0)..=(cx + rc).min(nx as i32 - 1) {
                let c = [(ix + ox) as f32 * cs + cs / 2.0, (iz + oz) as f32 * cs + cs / 2.0];
                let rel = [c[0] - h0[0], c[1] - h0[1]];
                let (along, ahead) = (rel[0] * d[0] + rel[1] * d[1], rel[0] * n[0] + rel[1] * n[1]);
                if along < 0.0 || along > len || ahead < -0.05 || ahead > 0.45 || !ok_chunk(ix, iz) {
                    continue;
                }
                let cell = iz as u32 * nx + ix as u32;
                let ps = record(f, cell);
                if ps.is_null() {
                    continue;
                }
                let mut r: Rec = *ps;
                let mats = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
                let Some(li) = (0..4usize).rev().find(|&l| f32_at(&r, 16 + 4 * l) > 0.0) else { continue };
                if (mats >> (8 * li)) & 31 != snow {
                    continue;
                }
                let th = f32_at(&r, 16 + 4 * li);
                let take = ((th - 0.03) * 0.6).min(0.15);
                if take < 0.004 {
                    continue;
                }
                // where it goes: on along the face and along the wing; past the trailing end if the heap is high
                let mut dest = None;
                for (push, along_shift) in [(0.55f32, slide * 0.6), (0.30, if slide.abs() > 0.05 { slide.signum() * 0.9 } else { 0.9 })] {
                    let q = [c[0] + n[0] * push + d[0] * along_shift, c[1] + n[1] * push + d[1] * along_shift];
                    let (jx, jz) = ((q[0] / cs).floor() as i32 - ox, (q[1] / cs).floor() as i32 - oz);
                    if jx < 0 || jz < 0 || jx as u32 >= nx || jz as u32 >= nz || (jx == ix && jz == iz) || !ok_chunk(jx, jz) {
                        continue;
                    }
                    let dc = jz as u32 * nx + jx as u32;
                    let pd = record(f, dc);
                    if pd.is_null() {
                        continue;
                    }
                    let rd: Rec = *pd;
                    let dm = u32::from_le_bytes([rd[12], rd[13], rd[14], rd[15]]);
                    let Some(dl) = (0..4usize).rev().find(|&l| f32_at(&rd, 16 + 4 * l) > 0.0) else { continue };
                    let top_snow = (dm >> (8 * dl)) & 31 == snow;
                    if !top_snow && dl >= 3 {
                        continue;
                    }
                    if top_snow && f32_at(&rd, 16 + 4 * dl) > 0.7 && push > 0.5 {
                        continue; // the heap ahead is full: try the way off the end
                    }
                    dest = Some((dc, rd, dl, top_snow));
                    break;
                }
                let Some((dc, mut rd, dl, top_snow)) = dest else { continue };
                let hs = f32_at(&r, 0) + (0..4).map(|l| f32_at(&r, 16 + 4 * l)).sum::<f32>();
                let hd = f32_at(&rd, 0) + (0..4).map(|l| f32_at(&rd, 16 + 4 * l)).sum::<f32>();
                let (mut ks, mut kd) = (Key { cell, sheet: -1, slot: 0 }, Key { cell: dc, sheet: -1, slot: 0 });
                key(&mut ks, f, cell, hs);
                key(&mut kd, f, dc, hd);
                if ks.sheet >= 0 || kd.sheet >= 0 {
                    continue;
                }
                r[16 + 4 * li..20 + 4 * li].copy_from_slice(&(th - take).to_le_bytes());
                put(f, &ks, &r);
                if top_snow {
                    let nt = f32_at(&rd, 16 + 4 * dl) + take;
                    rd[16 + 4 * dl..20 + 4 * dl].copy_from_slice(&nt.to_le_bytes());
                } else {
                    let l = dl + 1;
                    let dm = u32::from_le_bytes([rd[12], rd[13], rd[14], rd[15]]);
                    rd[12..16].copy_from_slice(&((dm & !(31u32 << (8 * l))) | (snow << (8 * l))).to_le_bytes());
                    rd[16 + 4 * l..20 + 4 * l].copy_from_slice(&take.to_le_bytes());
                }
                put(f, &kd, &rd);
                moved += take as f64 * cs as f64 * cs as f64;
            }
        }
    }
    t.plow_moved += moved;
    if moved > 0.0 && !t.plow_said {
        t.plow_said = true;
        crate::log(&format!("wings: the wings are moving snow ({moved:.4} m3 this tick; left {:.0} deg, right {:.0} deg; blade node z {bz:.2})", f32::from_bits(WING_DEG[0].load(Ordering::Relaxed)), f32::from_bits(WING_DEG[1].load(Ordering::Relaxed))));
    }
}

/// The rollers (2026-11-25, the user: "make all our rollers do that too, not corduroy though"): every machine whose
/// mesh `roller_meshes` names leaves a level, unmarked strip. While it moves, the cells in a box `roller_width_m`
/// wide from `roller_near_m` to `roller_far_m` behind it (behind in the direction it is travelling, so the box
/// changes ends when it reverses) go to the box's mean surface less `roller_press_m`, at most 5 cm a tick, by their
/// top layer whatever it is, except the materials `roller_skip` names. With `roller_erase_marks` the record's word
/// at +4 is zeroed and the top three bits of its first material byte cleared, which is where a track's mark was
/// found (the word at +8 is left: it may be the compaction the roller is there to make). No ridges.
unsafe fn roll(w: usize, base: usize, t: &mut Till) {
    if t.roll_cfg.is_none() {
        let Ok(g) = ST.try_lock() else { return };
        let Some(st) = g.as_ref() else { return };
        let c = &st.cfg;
        let list = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
        t.roll_cfg = Some((list(&c.roller_meshes), list(&c.roller_skip), [c.roller_width_m, c.roller_near_m, c.roller_far_m, c.roller_press_m, c.roller_min_speed], c.roller_erase_marks));
    }
    let (meshes, skip, [width, near, far, press, min_speed], erase) = t.roll_cfg.clone().unwrap();
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    let busy = *((w + W_BUSY) as *const usize);
    if nx == 0 || nz == 0 || cpr == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 || busy == 0 {
        return;
    }
    let (mb, me) = (*((w + W_MACHINES) as *const usize), *((w + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 {
        return;
    }
    let skip_mask: u32 = t.mat_names.iter().enumerate().filter(|(i, n)| *i < 32 && skip.iter().any(|s| s == *n)).fold(0, |m, (i, _)| m | 1 << i);
    let f = w + W_FIELD;
    let (applied, wanted) = (*((f + F_APPLIED) as *const usize), *((f + F_WANTED) as *const usize));
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(base + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(base + RVA_RECORD);
    let put: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(base + RVA_PUT);
    for i in 0..(me - mb) / 8 {
        let m = *((mb + i * 8) as *const usize);
        if m < 0x10000 {
            continue;
        }
        let vt = *(m as *const usize);
        if vt < base || vt > base + 0x2000000 {
            continue;
        }
        let is_roller = match t.rollers.iter().find(|r| r.0 == m) {
            Some(r) => r.1,
            None => {
                let config: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(*((vt + 0x28) as *const usize));
                let cfg = config(m);
                let stem = if cfg != 0 { mesh_stem(cfg) } else { None };
                let yes = stem.as_ref().map_or(false, |k| meshes.iter().any(|x| x == k));
                if yes {
                    crate::log(&format!("wings: machine {i} draws {} -> a roller: it levels and unmarks the ground behind it", stem.as_deref().unwrap_or("?")));
                }
                t.rollers.push((m, yes));
                yes
            }
        };
        if !is_roller {
            continue;
        }
        let speed = *((m + M_SPEED) as *const f32);
        if !speed.is_finite() || speed.abs() < min_speed {
            continue;
        }
        let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
        let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(*((vt + VT_POSITION) as *const usize));
        let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(*((vt + VT_FORWARD) as *const usize));
        position(&mut pos, m);
        forward(&mut fwd, m);
        let fl = (fwd[0] * fwd[0] + fwd[2] * fwd[2]).sqrt();
        if !(fl > 0.3 && fl < 1.5) || !pos[0].is_finite() || !pos[2].is_finite() {
            continue;
        }
        let (fx, fz) = (fwd[0] / fl, fwd[2] / fl);
        let (lx, lz) = (fz, -fx);
        let (px, pz) = (pos[0] as f32, pos[2] as f32);
        let (a0, a1) = if speed > 0.0 { (-far, -near) } else { (near, far) };
        let hw = width / 2.0;
        let reach = (far * far + hw * hw).sqrt() + cs;
        let (cx, cz, rc) = ((px / cs).floor() as i32 - ox, (pz / cs).floor() as i32 - oz, (reach / cs).ceil() as i32);
        let mut found: Vec<(u32, Rec, usize, f32, f32)> = Vec::with_capacity(128);
        for iz in (cz - rc).max(0)..=(cz + rc).min(nz as i32 - 1) {
            for ix in (cx - rc).max(0)..=(cx + rc).min(nx as i32 - 1) {
                let (wx, wz) = ((ix + ox) as f32 * cs + cs / 2.0 - px, (iz + oz) as f32 * cs + cs / 2.0 - pz);
                let (v, u) = (wx * fx + wz * fz, wx * lx + wz * lz);
                if v < a0 || v > a1 || u.abs() > hw {
                    continue;
                }
                let cell = iz as u32 * nx + ix as u32;
                let chunk = (((iz as u32) >> 5) * cpr + ((ix as u32) >> 5)) as usize;
                if *((busy + chunk * 64 + 44) as *const u8) != 0 {
                    continue;
                }
                if applied != 0 && wanted != 0 && *((applied + chunk * 4) as *const u32) < *((wanted + chunk * 4) as *const u32) {
                    continue;
                }
                let p = record(f, cell);
                if p.is_null() {
                    continue;
                }
                let r: Rec = *p;
                let mats = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
                let Some(li) = (0..4usize).rev().find(|&l| f32_at(&r, 16 + 4 * l) > 0.0) else { continue };
                if skip_mask >> ((mats >> (8 * li)) & 31) & 1 != 0 {
                    continue;
                }
                let h = f32_at(&r, 0) + (0..4).map(|l| f32_at(&r, 16 + 4 * l)).sum::<f32>();
                found.push((cell, r, li, f32_at(&r, 16 + 4 * li), h));
            }
        }
        if found.len() < 4 {
            continue;
        }
        let target = found.iter().map(|c| c.4).sum::<f32>() / found.len() as f32 - press;
        let top_mat = found.first().map_or(0, |c| (u32::from_le_bytes([c.1[12], c.1[13], c.1[14], c.1[15]]) >> (8 * c.2)) & 31);
        let mut changed = 0u64;
        for (cell, mut r, li, th, h) in found {
            let nt = (th + (target - h).clamp(-0.05, 0.05)).max(0.01);
            let marked = erase && (r[4..8] != [0u8; 4] || r[12] & 0xE0 != 0);
            if (nt - th).abs() < 0.003 && !marked {
                continue;
            }
            let mut k = Key { cell, sheet: -1, slot: 0 };
            key(&mut k, f, cell, h);
            if k.sheet >= 0 {
                continue;
            }
            if (nt - th).abs() >= 0.003 {
                r[16 + 4 * li..20 + 4 * li].copy_from_slice(&nt.to_le_bytes());
            }
            if marked {
                r[4..8].copy_from_slice(&[0u8; 4]);
                r[12] &= 0x1F;
            }
            put(f, &k, &r);
            changed += 1;
        }
        if t.dust_cfg[1] > 0.0 && rnd_f(&mut t.seed) < (speed.abs() * 0.5 * t.dust_cfg[1]).min(1.0) {
            let (u, v) = ((rnd_f(&mut t.seed) * 2.0 - 1.0) * hw, (a0 + a1) / 2.0);
            puff_at(w, base, &mut t.seed, [px + fx * v + lx * u, target + 0.1, pz + fz * v + lz * u], [0.0, 0.5, 0.0], mat_rgb(&t.mat_names, top_mat), 0.45, 0.22);
        }
        t.roll_cells += changed;
        let now = GetTickCount64();
        if changed > 0 && now.saturating_sub(t.roll_said_ms) > 15_000 {
            t.roll_said_ms = now;
            crate::log(&format!("wings: roller levelling: {changed} cell(s) this tick, {} in all; target surface {target:.3} m", t.roll_cells));
        }
    }
}

static mut W_PUFFS: usize = 0xf738;          // full 0x163d0 (still 0x60 a puff, same 20000 cap check)
const PUFF: usize = 0x60;
static mut RVA_ALIGNED_NEW: usize = 0x145e490;   // full 0x1acc650
static mut RVA_ALIGNED_DELETE: usize = 0x145e3c0; // full 0x1acc570

/// One more puff on the game's list (as loader/src/smoke.rs does it: the vector grows with the game's own aligned
/// allocator). Called from the world tick only.
unsafe fn push_puff(world: usize, base: usize, puff: &[u8; PUFF]) -> bool {
    let v = world + W_PUFFS;
    let (begin, end, cap) = (*(v as *const usize), *((v + 8) as *const usize), *((v + 16) as *const usize));
    if end < begin || cap < end || (end - begin) % PUFF != 0 || (end - begin) / PUFF > 20_000 {
        return false; // not the list it was read as, or far too many puffs already
    }
    if end + PUFF > cap {
        let n = (end - begin) / PUFF;
        let new_n = (n * 2).max(256);
        let alloc: unsafe extern "system" fn(usize, usize) -> usize = std::mem::transmute(base + RVA_ALIGNED_NEW);
        let free: unsafe extern "system" fn(usize, usize, usize) = std::mem::transmute(base + RVA_ALIGNED_DELETE);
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

unsafe fn till(w: usize) {
    if w < 0x10000 {
        return;
    }
    let Ok(mut guard) = TILL.try_lock() else { return };
    let t = &mut *guard;
    if t.params.is_none() {
        // follow_max (rad), follow_lag, follow_sign, behind, depth, width, press, min speed
        let Ok(g) = ST.try_lock() else { return };
        let Some(st) = g.as_ref() else { return };
        let c = &st.cfg;
        t.params = Some([c.follow_max_deg.to_radians(), c.follow_lag_s, c.follow_sign, c.tiller_behind_m, c.tiller_depth_m, c.tiller_width_m, c.tiller_press_m, c.tiller_min_speed, c.corduroy_m, c.snow_dust]);
        t.plow = if c.wing_plow { Some([c.wing_hinge_fwd_m, c.wing_hinge_side_m, c.wing_len_m, c.blade_node_z]) } else { None };
        t.dust_cfg = [c.blade_dust, c.roller_dust];
    }
    let [fmax, lag, fsign, behind, depth, width, press, min_speed, corduroy, dust] = t.params.unwrap();
    let base = BASE.load(Ordering::Relaxed);
    if w != t.world {
        t.world = w;
        t.world_ticks = 0;
        t.have_heading = false;
        t.snow = u32::MAX;
        t.rollers.clear();
        t.mat_names.clear();
        let (b, e) = (*((w + W_MATERIALS) as *const usize), *((w + W_MATERIALS + 8) as *const usize));
        if b != 0 && e > b && (e - b) / MAT_ROW <= 64 {
            for i in 0..(e - b) / MAT_ROW {
                let r = b + i * MAT_ROW;
                let (p, l) = (*(r as *const usize), *((r + 8) as *const usize));
                let mut name = vec![0u8; l.min(40)];
                let name = if l == 0 || l > 40 || !peek_into(p, &mut name) { String::new() } else { String::from_utf8_lossy(&name).to_string() };
                if name == "snow" {
                    t.snow = i as u32;
                }
                t.mat_names.push(name);
            }
        }
    }
    t.world_ticks += 1;
    if CFG_ROLLERS.load(Ordering::Relaxed) && t.world_ticks >= 120 {
        roll(w, base, t);
    }
    if t.dust_cfg[0] > 0.0 && t.world_ticks >= 120 {
        blade_dust(w, base, t);
    }
    // the machine: the one last posed with the marked mesh, if the world still lists it
    let m = LEIT_MACHINE.load(Ordering::Relaxed);
    if m == 0 || GetTickCount64().saturating_sub(HEARD_MS.load(Ordering::Relaxed)) > 500 {
        SWING.store(0f32.to_bits(), Ordering::Relaxed);
        return;
    }
    let (mb, me) = (*((w + W_MACHINES) as *const usize), *((w + W_MACHINES + 8) as *const usize));
    if mb == 0 || me < mb || (me - mb) / 8 > 4096 || !(0..(me - mb) / 8).any(|i| *((mb + i * 8) as *const usize) == m) {
        return;
    }
    let vt = *(m as *const usize);
    if vt < base || vt > base + 0x2000000 {
        return;
    }
    let (mut pos, mut fwd) = ([0f64; 4], [0f32; 4]);
    let position: unsafe extern "system" fn(*mut [f64; 4], usize) -> usize = std::mem::transmute(*((vt + VT_POSITION) as *const usize));
    let forward: unsafe extern "system" fn(*mut [f32; 4], usize) -> usize = std::mem::transmute(*((vt + VT_FORWARD) as *const usize));
    position(&mut pos, m);
    forward(&mut fwd, m);
    let fl = (fwd[0] * fwd[0] + fwd[2] * fwd[2]).sqrt();
    if !(fl > 0.3 && fl < 1.5) || !pos[0].is_finite() || !pos[2].is_finite() {
        return;
    }
    let (fx, fz) = (fwd[0] / fl, fwd[2] / fl);
    // follow: the turn rate (60 ticks a second) times the lag, against the turn
    let heading = fx.atan2(fz);
    if t.have_heading {
        let mut d = heading - t.heading;
        if d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        } else if d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        let want = (-d * 60.0 * lag * fsign).clamp(-fmax, fmax);
        SWING.store(want.to_bits(), Ordering::Relaxed);
    }
    t.heading = heading;
    t.have_heading = true;
    if t.plow.is_some() && t.world_ticks >= 120 {
        plow_wings(w, base, t, [pos[0] as f32, pos[2] as f32], [fx, fz], *((m + M_SPEED) as *const f32));
    }
    let speed = *((m + M_SPEED) as *const f32);
    if !TILLER_DOWN.load(Ordering::Relaxed) || !speed.is_finite() || speed.abs() < min_speed || t.snow == u32::MAX || t.world_ticks < 120 {
        return;
    }
    let (nx, nz, cpr) = (*((w + W_NX) as *const u32), *((w + W_NZ) as *const u32), *((w + W_CPR) as *const u32));
    let cs = *((w + W_CELL) as *const f32);
    let busy = *((w + W_BUSY) as *const usize);
    if nx == 0 || nz == 0 || cpr == 0 || !(cs > 0.05 && cs < 2.0) || *((w + W_LOCK) as *const u8) != 0 || busy == 0 {
        return;
    }
    let f = w + W_FIELD;
    let (applied, wanted) = (*((f + F_APPLIED) as *const usize), *((f + F_WANTED) as *const usize));
    let (ox, oz) = (*((w + W_OX) as *const i32), *((w + W_OZ) as *const i32));
    let key: unsafe extern "system" fn(*mut Key, usize, u32, f32) -> usize = std::mem::transmute(base + RVA_KEY);
    let record: unsafe extern "system" fn(usize, u32) -> *const Rec = std::mem::transmute(base + RVA_RECORD);
    let put: unsafe extern "system" fn(usize, *const Key, *const Rec) -> usize = std::mem::transmute(base + RVA_PUT);
    let (lx, lz) = (fz, -fx);
    let (px, pz) = (pos[0] as f32, pos[2] as f32);
    let (a0, a1, hw) = (behind, behind + depth, width / 2.0);
    let reach = (a0.abs().max(a1.abs()).powi(2) + hw * hw).sqrt() + cs;
    let (cx, cz, rc) = ((px / cs).floor() as i32 - ox, (pz / cs).floor() as i32 - oz, (reach / cs).ceil() as i32);
    // (cell, record, layer, thickness, surface, sideways offset); bare: cells in the box whose top layer is not snow
    let mut found: Vec<(u32, Rec, usize, f32, f32, f32)> = Vec::with_capacity(256);
    let mut bare: Vec<(u32, Rec, usize, f32)> = Vec::new();
    for iz in (cz - rc).max(0)..=(cz + rc).min(nz as i32 - 1) {
        for ix in (cx - rc).max(0)..=(cx + rc).min(nx as i32 - 1) {
            let (wx, wz) = ((ix + ox) as f32 * cs + cs / 2.0 - px, (iz + oz) as f32 * cs + cs / 2.0 - pz);
            let (v, u) = (wx * fx + wz * fz, wx * lx + wz * lz);
            if v < a0 || v > a1 || u.abs() > hw {
                continue;
            }
            let cell = iz as u32 * nx + ix as u32;
            let chunk = (((iz as u32) >> 5) * cpr + ((ix as u32) >> 5)) as usize;
            if *((busy + chunk * 64 + 44) as *const u8) != 0 {
                continue;
            }
            if applied != 0 && wanted != 0 && *((applied + chunk * 4) as *const u32) < *((wanted + chunk * 4) as *const u32) {
                continue;
            }
            let p = record(f, cell);
            if p.is_null() {
                continue;
            }
            let r: Rec = *p;
            let mats = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
            let Some(li) = (0..4usize).rev().find(|&l| f32_at(&r, 16 + 4 * l) > 0.0) else { continue };
            let h = f32_at(&r, 0) + (0..4).map(|l| f32_at(&r, 16 + 4 * l)).sum::<f32>();
            if (mats >> (8 * li)) & 31 != t.snow {
                if li < 3 {
                    bare.push((cell, r, li, h));
                }
                continue;
            }
            found.push((cell, r, li, f32_at(&r, 16 + 4 * li), h, u));
        }
    }
    if found.len() < 4 {
        if !t.idle_said {
            t.idle_said = true;
            crate::log(&format!("wings: tiller down and moving at {speed:.2} m/s, but only {} snow cell(s) in its box behind ({px:.1}, {pz:.1}); cell {cs} m, snow row {}: nothing levelled yet", found.len(), t.snow));
        }
        return;
    }
    let target = found.iter().map(|c| c.4).sum::<f32>() / found.len() as f32 - press;
    if dust > 0.0 {
        // snow dust: the game's own camera-facing puffs (world+0xf738, 0x60 bytes each; loader/src/smoke.rs), white,
        // thrown up and back along the tiller's rear edge, more of them the faster the machine goes
        let mut rnd = || {
            t.seed ^= t.seed << 13;
            t.seed ^= t.seed >> 17;
            t.seed ^= t.seed << 5;
            (t.seed >> 8) as f32 / 16_777_216.0
        };
        let want = (speed.abs() * 0.9 * dust).min(4.0);
        let n = want.floor() as u32 + if rnd() < want.fract() { 1 } else { 0 };
        let back = if speed >= 0.0 { -1.0f32 } else { 1.0 };
        for _ in 0..n {
            let (u, v) = ((rnd() * 2.0 - 1.0) * hw, a0 + rnd() * 0.25);
            let mut puff = [0u8; PUFF];
            let pos = [(px + fx * v + lx * u) as f64, (target + 0.10 + rnd() * 0.15) as f64, (pz + fz * v + lz * u) as f64, 0.0f64];
            let kick = 0.25 * speed.abs() + 0.3;
            let vel = [fx * back * kick + lx * (rnd() - 0.5) * 0.8, 0.5 + rnd() * 0.9, fz * back * kick + lz * (rnd() - 0.5) * 0.8, 0.0f32];
            for k in 0..4 {
                puff[k * 8..k * 8 + 8].copy_from_slice(&pos[k].to_le_bytes());
                puff[0x20 + k * 4..0x24 + k * 4].copy_from_slice(&vel[k].to_le_bytes());
            }
            let f = |o: usize, x: f32, b: &mut [u8; PUFF]| b[o..o + 4].copy_from_slice(&x.to_le_bytes());
            f(0x30, 0.0, &mut puff); // age
            f(0x34, 1.1 + rnd() * 0.9, &mut puff); // life, seconds
            f(0x38, 0.30 + rnd() * 0.30, &mut puff); // size, metres
            f(0x3c, 0.96, &mut puff);
            f(0x40, 0.97, &mut puff);
            f(0x44, 1.0, &mut puff);
            f(0x48, -0.5, &mut puff); // it settles
            f(0x4c, 0.8, &mut puff); // growth a second
            f(0x50, 0.30, &mut puff); // alpha
            push_puff(w, base, &puff);
        }
    }
    if !t.rut_said && t.cells > 3000 {
        // once: what the snow looks like in the middle and under the tracks' lanes, to see what a rut is made of
        t.rut_said = true;
        let stat = |lo: f32, hi: f32| {
            let v: Vec<&(u32, Rec, usize, f32, f32, f32)> = found.iter().filter(|c| c.5.abs() >= lo && c.5.abs() < hi).collect();
            let n = v.len().max(1) as f32;
            (v.len(), v.iter().map(|c| c.3).sum::<f32>() / n, v.iter().map(|c| c.4).sum::<f32>() / n, v.iter().map(|c| f32_at(&c.1, 4)).sum::<f32>() / n, v.iter().map(|c| f32_at(&c.1, 8)).sum::<f32>() / n)
        };
        crate::log(&format!("wings: tiller box, (cells, mean snow m, mean surface m, mean record +4, mean record +8): middle {:?}, track lanes {:?}; {} cell(s) without snow on top", stat(0.0, 0.6), stat(0.75, 1.45), bare.len()));
        let raw = |lo: f32, hi: f32| found.iter().find(|c| c.5.abs() >= lo && c.5.abs() < hi).map(|c| c.1.iter().map(|b| format!("{b:02x}")).collect::<String>()).unwrap_or_default();
        crate::log(&format!("wings: tiller box, one whole record: middle {}, track lane {}", raw(0.0, 0.4), raw(0.9, 1.25)));
    }
    let mut changed = 0u64;
    // `tiller_erase_marks`: the record's 8 bytes at +4 that this module does not understand are made the same as in a
    // cell from the middle of the box, between the tracks, in case a track's mark is kept there
    // Seen in the live game's log 2026-11-25 (snow 0.08 m on clay on gravel): a cell between the tracks had +4 = 0,
    // +8 = 0x3108 and material bytes 01 22 05 00; a cell in a track lane had +4 = 0x1869e620, +8 = 0x8985 and
    // 61 22 05 00, the same snow depth. So a track is those two words and the top three bits of a layer's byte.
    let mid: Option<[u8; 12]> = if ERASE_MARKS.load(Ordering::Relaxed) {
        found.iter().filter(|c| c.5.abs() < 0.5).min_by(|a, b| a.5.abs().partial_cmp(&b.5.abs()).unwrap()).map(|c| { let mut m = [0u8; 12]; m.copy_from_slice(&c.1[4..16]); m })
    } else {
        None
    };
    let mut marks = 0u64;
    // `groom`: the way the machine is travelling (its heading, turned round when it reverses) for the groom word
    let groom = GROOM.load(Ordering::Relaxed);
    let (tx, tz) = if speed >= 0.0 { (fx, fz) } else { (-fx, -fz) };
    let mut groomed = 0u64;
    let mut groom_sample = 0u32;
    // Corduroy: every other line of cells along the way the machine is heading stands `corduroy_m` above the level
    // and the lines between as far below. The lines follow the grid: along x, along z or along a diagonal, whichever
    // is nearest the heading, so they are a cell wide (half that on a diagonal) and up to 22 degrees off the heading.
    let sector = ((fz.atan2(fx) / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(4);
    for (cell, mut r, li, th, h, _u) in found {
        let (ix, iz) = ((cell % nx) as i32, (cell / nx) as i32);
        let line = match sector {
            0 => iz,
            1 => ix - iz,
            2 => ix,
            _ => ix + iz,
        };
        let ridge = if corduroy > 0.0 { if line.rem_euclid(2) == 0 { corduroy } else { -corduroy } } else { 0.0 };
        let nt = (th + (target + ridge - h).clamp(-0.08, 0.08)).max(0.03);
        let mut differs = false;
        if let Some(m) = mid {
            if r[4..12] != m[..8] {
                r[4..12].copy_from_slice(&m[..8]);
                differs = true;
            }
            for l in 0..4 {
                // the same material in this layer: take the middle cell's top three bits with it
                if r[12 + l] != m[8 + l] && r[12 + l] & 31 == m[8 + l] & 31 {
                    r[12 + l] = m[8 + l];
                    differs = true;
                }
            }
            if differs {
                marks += 1;
            }
        }
        if groom {
            // the groom word over the +4 word (after tiller_erase_marks copied the middle cell's, which it replaces)
            let gw = groom_word(tx, tz, t.snow, nt);
            if r[4..8] != gw.to_le_bytes() {
                r[4..8].copy_from_slice(&gw.to_le_bytes());
                differs = true;
                groomed += 1;
                groom_sample = gw;
            }
        }
        if (nt - th).abs() < 0.004 && !differs {
            continue;
        }
        let mut k = Key { cell, sheet: -1, slot: 0 };
        key(&mut k, f, cell, h);
        if k.sheet >= 0 {
            continue;
        }
        r[16 + 4 * li..20 + 4 * li].copy_from_slice(&nt.to_le_bytes());
        put(f, &k, &r);
        changed += 1;
    }
    // ruts pressed down to the layer under the snow: a new snow layer on top, up to the level
    let mut filled = 0u64;
    for (cell, mut r, li, h) in bare {
        let add = (target - h).min(0.08);
        if add < 0.01 {
            continue;
        }
        let mut k = Key { cell, sheet: -1, slot: 0 };
        key(&mut k, f, cell, h);
        if k.sheet >= 0 {
            continue;
        }
        let l = li + 1;
        let mats = u32::from_le_bytes([r[12], r[13], r[14], r[15]]);
        let mats = (mats & !(31u32 << (8 * l))) | (t.snow << (8 * l));
        r[12..16].copy_from_slice(&mats.to_le_bytes());
        r[16 + 4 * l..20 + 4 * l].copy_from_slice(&add.to_le_bytes());
        if groom {
            let gw = groom_word(tx, tz, t.snow, add);
            r[4..8].copy_from_slice(&gw.to_le_bytes());
            groomed += 1;
            groom_sample = gw;
        }
        put(f, &k, &r);
        filled += 1;
    }
    if groomed > 0 && !t.groom_said {
        t.groom_said = true;
        crate::log(&format!("wings: tiller grooming: {groomed} cell(s) marked this tick, e.g. word {groom_sample:#010x} (heading step {}, parity {}, material row {}, {} cm of snow)",
            groom_sample & 63, (groom_sample >> 19) & 1, (groom_sample >> 14) & 31, 2 * ((groom_sample >> 22) & 255)));
    }
    if marks > 0 && !t.marks_said {
        t.marks_said = true;
        crate::log(&format!("wings: tiller rewrote the words at +4 and +8 and the layer flag bits of {marks} cell(s) from a middle cell (tiller_erase_marks)"));
    }
    if filled > 0 && !t.fill_said {
        t.fill_said = true;
        crate::log(&format!("wings: tiller filled {filled} bare cell(s) in its box with snow (ruts pressed through to the layer below)"));
    }
    let changed = changed + filled;
    t.cells += changed;
    let now = GetTickCount64();
    if changed > 0 && (!t.said || now.saturating_sub(t.last_said_ms) > 10_000) {
        t.said = true;
        t.last_said_ms = now;
        crate::log(&format!("wings: tiller levelling snow: {changed} cell(s) this tick, {} in all; snow is material row {}, target surface {target:.3} m", t.cells, t.snow));
    }
}

fn axis_quat(axis: &[f32; 3], rad: f32) -> [f32; 4] {
    let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt().max(1e-6);
    let (s, c) = ((rad / 2.0).sin(), (rad / 2.0).cos());
    [axis[0] / n * s, axis[1] / n * s, axis[2] / n * s, c]
}

/// After the game's own pass: has the arm or the blade moved since the call before, and what the synth should play.
unsafe fn after(ctx: usize) {
    let Ok(mut guard) = ST.try_lock() else { return };
    let Some(st) = guard.as_mut() else { return };
    if !st.posed_marked {
        return;
    }
    st.posed_marked = false;
    let now = GetTickCount64();
    HEARD_MS.store(now, Ordering::Relaxed);
    let holder = *((ctx + 0x10) as *const usize);
    if holder != 0 {
        let mats = *(holder as *const usize);
        if mats != 0 {
            for (slot, k) in [(0usize, 2usize), (1, 3)] {
                if let Some(i) = st.extra[k] {
                    let m = std::slice::from_raw_parts((mats + i * 0x40) as *const f32, 12);
                    if k == 3 {
                        // the blade node's place in the body's frame: the fourth vector of its matrix, z up
                        BLADE_Z.store((*((mats + i * 0x40 + 56) as *const f32)).to_bits(), Ordering::Relaxed);
                    }
                    let jump = m.iter().zip(st.last_mats[slot].iter()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                    // a blade lying on the ground follows it by a hair every frame: only a real stroke counts
                    if jump > 1e-5 {
                        if jump > 0.004 && st.last_mats[slot].iter().any(|v| *v != 0.0) {
                            st.move_until = now + 150;
                        }
                        st.last_mats[slot].copy_from_slice(m);
                    }
                }
            }
        }
    }
    let moving = now < st.move_until;
    if st.was_moving && !moving {
        st.sigh_until = now + 300;
    }
    st.was_moving = moving;
    FLOW.store(if moving || st.wing_flow { 1000 } else { 0 }, Ordering::Relaxed);
    // held against a stop: a short hiss, then only a murmur for as long as the key stays down
    if !st.wing_relief {
        st.relief_start = 0;
    } else if st.relief_start == 0 {
        st.relief_start = now;
    }
    let held = if st.wing_relief { if now - st.relief_start < 350 { 800 } else { 120 } } else { 0 };
    RELIEF.store(held.max(if now < st.sigh_until { 500 } else { 0 }), Ordering::Relaxed);
}

unsafe fn pose(ctx: usize) {
    if ctx == 0 {
        return;
    }
    let vec = *(ctx as *const usize);
    if vec == 0 {
        return;
    }
    let (begin, end) = (*(vec as *const usize), *((vec + 8) as *const usize));
    if begin == 0 || end <= begin || (end - begin) % NODE != 0 {
        return;
    }
    let count = (end - begin) / NODE;
    if count > 4096 {
        return;
    }
    let Ok(mut guard) = ST.try_lock() else { return };
    let Some(st) = guard.as_mut() else { return };
    // which nodes, looked up once for each node vector; the marker and both names are checked again on every call
    if st.seen != (begin, end) {
        st.seen = (begin, end);
        st.found = None;
        let (mut m, mut l, mut r) = (None, None, None);
        for i in 0..count {
            let node = begin + i * NODE;
            if name_is(node, &st.cfg.mark_node) {
                m = Some(i);
            } else if name_is(node, &st.cfg.left_node) {
                l = Some(i);
            } else if name_is(node, &st.cfg.right_node) {
                r = Some(i);
            }
        }
        if let (Some(m), Some(l), Some(r)) = (m, l, r) {
            if marked(begin + m * NODE, &st.cfg.mark) {
                st.found = Some((m, l, r));
                let names = [st.cfg.speed_node.clone(), st.cfg.rpm_node.clone(), "d5_frame".to_string(), "d5_blade".to_string(), st.cfg.tiller_node.clone(), st.cfg.drum_node.clone()];
                st.extra = [None; 6];
                for i in 0..count {
                    for (k, nm) in names.iter().enumerate() {
                        if !nm.is_empty() && name_is(begin + i * NODE, nm) {
                            st.extra[k] = Some(i);
                        }
                    }
                }
            }
        }
    }
    let Some((m, l, r)) = st.found else { return };
    if m >= count || l >= count || r >= count {
        st.found = None;
        return;
    }
    if !marked(begin + m * NODE, &st.cfg.mark) || !name_is(begin + l * NODE, &st.cfg.left_node) || !name_is(begin + r * NODE, &st.cfg.right_node) {
        st.found = None;
        st.seen = (0, 0);
        return;
    }
    // the keys, while this process owns the front window
    let now = GetTickCount64();
    let dt = if st.last_ms == 0 { 0.0 } else { ((now.saturating_sub(st.last_ms)) as f32 / 1000.0).min(0.1) };
    st.last_ms = now;
    let mut pid = 0u32;
    let fg = GetForegroundWindow();
    if fg != 0 {
        GetWindowThreadProcessId(fg, &mut pid);
    }
    if pid != GetCurrentProcessId() {
        st.wing_flow = false;
        st.wing_relief = false;
    }
    if pid == GetCurrentProcessId() && dt > 0.0 {
        let held = pad_buttons();
        let key = |vk: i32| vk != 0 && GetAsyncKeyState(vk) as u16 & 0x8000 != 0;
        let padc = |m: u32| m != 0 && held & m == m;
        let c = &st.cfg;
        let select = key(c.select_key) || padc(st.masks[2]);
        if select && !st.sel_down {
            st.sel = (st.sel + 1) % 3;
            crate::log(&format!("wings: the fold and open keys now move {}", ["both wings", "the LEFT wing", "the RIGHT wing"][st.sel as usize]));
        }
        st.sel_down = select;
        let fold = !select && (key(c.fold_key) || padc(st.masks[0]));
        let open = !select && (key(c.open_key) || padc(st.masks[1]));
        // [left, right]: +1 folds forward, -1 opens
        let want = [
            (fold && st.sel != 2 || key(c.left_fold_key) || padc(st.masks[3])) as i32 - (open && st.sel != 2 || key(c.left_open_key) || padc(st.masks[4])) as i32,
            (fold && st.sel != 1 || key(c.right_fold_key) || padc(st.masks[5])) as i32 - (open && st.sel != 1 || key(c.right_open_key) || padc(st.masks[6])) as i32,
        ];
        let step = c.rate_deg_s * dt;
        for side in 0..2 {
            st.angle[side] = (st.angle[side] + want[side] as f32 * step).clamp(c.min_deg, c.max_deg);
        }
        let (lo, hi) = (c.min_deg + 0.01, c.max_deg - 0.01);
        let stop = [0usize, 1].map(|side| (want[side] > 0 && st.angle[side] >= hi) || (want[side] < 0 && st.angle[side] <= lo));
        let (relief, flow) = (stop[0] || stop[1], (want[0] != 0 && !stop[0]) || (want[1] != 0 && !stop[1]));
        st.wing_relief = relief;
        st.wing_flow = flow;
        if st.extra[4].is_some() {
            // the tiller: raise, lower, and the follow / static step
            let mut up = key(c.tiller_raise_key) || key(c.tiller_raise_key2) || padc(st.tmasks[0]);
            let mut down = key(c.tiller_lower_key) || key(c.tiller_lower_key2) || padc(st.tmasks[1]);
            // the toggle: one press sends it all the way to the working position (0, level) or to the top
            let toggle = key(c.tiller_toggle_key);
            if toggle && !st.toggle_down {
                let goal = if st.tiller_deg > 1.0 { 0.0 } else { c.tiller_up_deg };
                st.tiller_goal = Some(goal);
                crate::log(&format!("wings: tiller toggle seen, at {:.1} deg, going to {goal:.0}", st.tiller_deg));
            }
            st.toggle_down = toggle;
            if up || down {
                st.tiller_goal = None;
            } else if let Some(goal) = st.tiller_goal {
                if (st.tiller_deg - goal).abs() < 0.05 {
                    st.tiller_deg = goal;
                    st.tiller_goal = None;
                } else if goal > st.tiller_deg {
                    up = true;
                } else {
                    down = true;
                }
            }
            let was = st.tiller_deg;
            if up && !down {
                st.tiller_deg = (st.tiller_deg + c.tiller_rate_deg_s * dt).min(st.tiller_goal.unwrap_or(c.tiller_up_deg));
            } else if down && !up {
                st.tiller_deg = (st.tiller_deg - c.tiller_rate_deg_s * dt).max(st.tiller_goal.unwrap_or(c.tiller_down_deg.min(0.0)));
            }
            if up && !SAID_UP.swap(true, Ordering::Relaxed) {
                crate::log(&format!("wings: tiller raise seen, at {:.1} deg (0 = level, {} = top, {} = bottom)", st.tiller_deg, c.tiller_up_deg, c.tiller_down_deg));
            }
            if down && !SAID_DOWN.swap(true, Ordering::Relaxed) {
                crate::log(&format!("wings: tiller lower seen, at {:.1} deg (0 = level, {} = top, {} = bottom)", st.tiller_deg, c.tiller_up_deg, c.tiller_down_deg));
            }
            if up != down {
                if st.tiller_deg != was {
                    st.wing_flow = true;
                } else {
                    st.wing_relief = true;
                }
            }
            let mode = key(c.tiller_mode_key) || padc(st.tmasks[2]);
            if mode && !st.mode_down {
                st.follow = !st.follow;
                crate::log(if st.follow { "wings: tiller FOLLOW (swings out behind in a turn)" } else { "wings: tiller STATIC (locked straight)" });
            }
            st.mode_down = mode;
        }
        if (want[0] != 0 || want[1] != 0) && !st.moved {
            st.moved = true;
            crate::log(&format!("wings: first key or pad button seen, left {:.1} deg, right {:.1} deg", st.angle[0], st.angle[1]));
        }
    }
    WING_DEG[0].store(st.angle[0].to_bits(), Ordering::Relaxed);
    WING_DEG[1].store(st.angle[1].to_bits(), Ordering::Relaxed);
    let ql = (begin + l * NODE + 0x40) as *mut f32;
    let qr = (begin + r * NODE + 0x40) as *mut f32;
    for (q, deg, sign) in [(ql, st.angle[0], -1.0f32), (qr, st.angle[1], 1.0f32)] {
        let half = (deg - st.cfg.mesh_deg).to_radians() / 2.0;
        *q = 0.0;
        *q.add(1) = 0.0;
        *q.add(2) = sign * half.sin();
        *q.add(3) = half.cos();
    }
    st.posed_marked = true;
    if let Some(it) = st.extra[4] {
        if it < count {
            let down = st.tiller_deg < 3.0;
            TILLER_DOWN.store(down, Ordering::Relaxed);
            let m = MACHINE.load(Ordering::Relaxed);
            let sp = if m != 0 { (*((m + M_SPEED) as *const f32)).abs() } else { 0.0 };
            // 2026-12-07 (v1.4.0; players: "a weird whirring sound" on the mod maps, the user: the snowcat's tiller): the
            // tiller is heard only while it is down AND the machine moves (0.3 m/s, full at 1.5 m/s); a parked or idle
            // Leitwolf is silent. With several in view the loudest of the last 0.1 s plays (a parked one drawn after the
            // one at work does not cut it off).
            let moving = if sp.is_finite() { ((sp - 0.3) / 1.2).clamp(0.0, 1.0) } else { 0.0 };
            let run = if down { (moving * 1000.0) as u32 } else { 0 };
            let churn = if down && sp.is_finite() { ((sp / 2.0).clamp(0.0, 1.0) * 1000.0) as u32 } else { 0 };
            let now_ms = GetTickCount64();
            // the tiller sound turning on or off, in the log (the first 20 times): a headless test reads it there
            let on = run > 0;
            if on != TILLER_WAS.swap(on, Ordering::Relaxed) && TILLER_SAID.fetch_add(1, Ordering::Relaxed) < 20 {
                crate::log(&format!("wings: tiller sound {} (tiller {}, {sp:.2} m/s)", if on { "on" } else { "off" }, if down { "down" } else { "up" }));
            }
            if run >= TILLER_RUN.load(Ordering::Relaxed) || now_ms.saturating_sub(TILLER_AT.load(Ordering::Relaxed)) > 100 {
                TILLER_RUN.store(run, Ordering::Relaxed);
                TILLER_CHURN.store(churn, Ordering::Relaxed);
                TILLER_AT.store(now_ms, Ordering::Relaxed);
            }
            LEIT_MACHINE.store(MACHINE.load(Ordering::Relaxed), Ordering::Relaxed);
            let want = if st.follow { f32::from_bits(SWING.load(Ordering::Relaxed)) } else { 0.0 };
            st.swing += (want - st.swing) * (dt * 4.0).min(1.0);
            let q = qmul(&axis_quat(&[0.0, 0.0, 1.0], st.swing), &axis_quat(&[0.0, 1.0, 0.0], st.tiller_deg.to_radians()));
            std::ptr::copy_nonoverlapping(q.as_ptr(), (begin + it * NODE + 0x40) as *mut f32, 4);
            if let Some(id) = st.extra[5] {
                if id < count {
                    if down {
                        st.drum_phase = (st.drum_phase + st.cfg.drum_rpm / 60.0 * std::f32::consts::TAU * dt) % std::f32::consts::TAU;
                    }
                    let q = axis_quat(&[0.0, 1.0, 0.0], st.drum_phase);
                    std::ptr::copy_nonoverlapping(q.as_ptr(), (begin + id * NODE + 0x40) as *mut f32, 4);
                }
            }
        }
    }
    // the display's needles, from the machine being posed
    let machine = MACHINE.load(Ordering::Relaxed);
    if machine != 0 && (st.extra[0].is_some() || st.extra[1].is_some()) {
        let speed = (*((machine + M_SPEED) as *const f32)).abs() * 3.6;
        let rpm = *((machine + M_RPM) as *const f32);
        if speed.is_finite() && rpm.is_finite() && speed < 400.0 && (0.0..20000.0).contains(&rpm) {
            let sweep = st.cfg.gauge_sweep_deg.to_radians();
            for (slot, value, full) in [(0usize, speed, st.cfg.speed_full_kmh), (1, rpm, st.cfg.rpm_full)] {
                if let Some(i) = st.extra[slot] {
                    if i < count && full > 0.0 {
                        let q = axis_quat(&st.cfg.gauge_axis, sweep * (value / full).clamp(0.0, 1.0));
                        std::ptr::copy_nonoverlapping(q.as_ptr(), (begin + i * NODE + 0x40) as *mut f32, 4);
                    }
                }
            }
            if !st.said_gauge {
                st.said_gauge = true;
                crate::log(&format!("wings: display needles live; first readings {speed:.1} km/h, {rpm:.0} rpm (machine {machine:#x})"));
            }
        } else if !st.said_gauge {
            st.said_gauge = true;
            crate::log(&format!("wings: the readings at machine {machine:#x} are not sane ({speed}, {rpm}): needles left alone"));
        }
    }
    if !st.said {
        st.said = true;
        crate::log(&format!("wings: marked mesh being posed ({count} nodes; marker node {m}, wing nodes {l} and {r}); left {:.1} deg, right {:.1} deg", st.angle[0], st.angle[1]));
    }
}

unsafe extern "system" fn h_plain(ctx: usize, a: usize, b: usize, c: usize) -> usize {
    pose(ctx);
    let f: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_PLAIN);
    let r = f(ctx, a, b, c);
    after(ctx);
    return r;
    #[allow(unreachable_code)]
    let f: unsafe extern "system" fn(usize, usize, usize, usize) -> usize = std::mem::transmute(T_PLAIN);
    f(ctx, a, b, c)
}
