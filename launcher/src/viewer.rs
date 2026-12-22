//! A small live 3D view of a machine's DIGM `.mesh` (2026-12-06): drag to turn it, the wheel to zoom, a double click
//! puts it back. Drawn with eframe's glow backend through an egui paint callback, in the launcher's paper style: the
//! paper and its grid are egui's, the model on top is vertex colour with a soft lambert light and an ink outline (the
//! back faces pushed out along their normals, drawn first).
//!
//! DIGM v2 (tools/digm.py, read from the game's loader at 0x140235100, demo TimeDateStamp 1794786249, 2026-11-23):
//!   "DIGM", u32 version, node_count, part_count, vertex_count, index_count
//!   nodes  0x40: char name[32], i32 parent, f32 pos[3], f32 quat[4] (x y z w)
//!   parts  0x14: u32 node, kind, index_start, index_count, base_vertex
//!   verts  28 bytes: f32 pos[3], f32 normal[3], u8 rgba[4]   (v1: 24 bytes, no colour)
//!   index  u32, relative to the part's base_vertex; v3 adds records after it, not needed here
//! Positions are local to the part's node. Part kind 10 = vertex colour, 0..7 material slots (0 paint, 1 trim,
//! 2 tyre, 3 and 4 metal, 5 cab glass, 6 and 7 lamps), 11 mirror glass. Model space: +x left, +y up, +z forward.

use eframe::egui::{self, Color32, Vec2};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

pub type Res<T> = Result<T, String>;

/// A mesh ready to draw: model-space vertices (pos 3, normal 3, rgba 4 as f32), opaque triangles first, then glass.
pub struct Model {
    pub verts: Vec<f32>,
    pub index: Vec<u32>,
    pub opaque: usize,
    pub center: [f32; 3],
    pub radius: f32,
    pub key: u64,
    pub tris: usize,
    pub size: [f32; 3],
    /// per drawn part: node name, model-space bounds (for `mesh-check`)
    pub parts: Vec<(String, [f32; 3], [f32; 3])>,
}

/// Colours for the material slots: the machine's own paint and trim (from its config's [body]) where known.
#[derive(Clone, Copy)]
pub struct Paint {
    pub paint: [f32; 3],
    pub trim: [f32; 3],
}
impl Default for Paint {
    fn default() -> Self {
        Paint { paint: [0.93, 0.68, 0.10], trim: [0.25, 0.25, 0.27] }
    }
}

fn rd_u32(b: &[u8], o: usize) -> Res<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| "the mesh is cut short".to_string())
}
fn rd_f32(b: &[u8], o: usize) -> Res<f32> {
    rd_u32(b, o).map(f32::from_bits)
}

fn qrot(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    // v' = v + 2 w (q x v) + 2 q x (q x v)
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let t = [2.0 * (y * v[2] - z * v[1]), 2.0 * (z * v[0] - x * v[2]), 2.0 * (x * v[1] - y * v[0])];
    [v[0] + w * t[0] + (y * t[2] - z * t[1]), v[1] + w * t[1] + (z * t[0] - x * t[2]), v[2] + w * t[2] + (x * t[1] - y * t[0])]
}
fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// Reads a DIGM mesh into a drawable model. `key` tells uploads apart.
pub fn parse(b: &[u8], paint: Paint, key: u64) -> Res<Model> {
    if b.len() < 24 || &b[..4] != b"DIGM" {
        return Err("not a DIGM mesh".into());
    }
    let version = rd_u32(b, 4)?;
    let (nn, np, nv, ni) = (rd_u32(b, 8)? as usize, rd_u32(b, 12)? as usize, rd_u32(b, 16)? as usize, rd_u32(b, 20)? as usize);
    // version 4 (the full game's own meshes) is version 2 with named paint areas after the indices
    if !(1..=4).contains(&version) || nn > 1 << 16 || np > 1 << 16 || nv > 1 << 26 || ni > 1 << 28 {
        return Err(format!("a mesh this viewer does not read (version {version})"));
    }
    let vsize = if version == 1 { 24 } else { 28 };
    let mut o = 24;
    // node world transforms: parents come first (the loader checks that)
    let mut wpos: Vec<[f32; 3]> = Vec::with_capacity(nn);
    let mut wrot: Vec<[f32; 4]> = Vec::with_capacity(nn);
    let mut names: Vec<String> = Vec::with_capacity(nn);
    let mut parents: Vec<i32> = Vec::with_capacity(nn);
    for i in 0..nn {
        let parent = rd_u32(b, o + 32)? as i32;
        names.push(String::from_utf8_lossy(b.get(o..o + 32).unwrap_or(&[]).split(|c| *c == 0).next().unwrap_or(&[])).to_string());
        parents.push(if parent >= 0 && (parent as usize) < i { parent } else { -1 });
        let pos = [rd_f32(b, o + 36)?, rd_f32(b, o + 40)?, rd_f32(b, o + 44)?];
        let mut q = [rd_f32(b, o + 48)?, rd_f32(b, o + 52)?, rd_f32(b, o + 56)?, rd_f32(b, o + 60)?];
        let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        q = if l > 1e-6 && l.is_finite() { [q[0] / l, q[1] / l, q[2] / l, q[3] / l] } else { [0.0, 0.0, 0.0, 1.0] };
        if parent >= 0 && (parent as usize) < i {
            let (pp, pq) = (wpos[parent as usize], wrot[parent as usize]);
            let r = qrot(pq, pos);
            wpos.push([pp[0] + r[0], pp[1] + r[1], pp[2] + r[2]]);
            wrot.push(qmul(pq, q));
        } else {
            wpos.push(pos);
            wrot.push(q);
        }
        o += 64;
    }
    let (hidden, zscale) = pose(&names, &parents, &mut wpos, &mut wrot);
    let mut parts = Vec::with_capacity(np);
    for _ in 0..np {
        parts.push([rd_u32(b, o)? as usize, rd_u32(b, o + 4)? as usize, rd_u32(b, o + 8)? as usize, rd_u32(b, o + 12)? as usize, rd_u32(b, o + 16)? as usize]);
        o += 20;
    }
    let vo = o;
    let io = vo + nv * vsize;
    if b.len() < io + ni * 4 {
        return Err("the mesh is cut short".into());
    }
    let idx = |k: usize| u32::from_le_bytes(b[io + k * 4..io + k * 4 + 4].try_into().unwrap()) as usize;
    let slot = |kind: usize| -> Option<[f32; 4]> {
        Some(match kind {
            0 => [paint.paint[0], paint.paint[1], paint.paint[2], 1.0],
            1 => [paint.trim[0], paint.trim[1], paint.trim[2], 1.0],
            2 => [0.13, 0.13, 0.14, 1.0],
            3 => [0.62, 0.62, 0.60, 1.0],
            4 => [0.38, 0.38, 0.38, 1.0],
            5 => [0.55, 0.72, 0.80, 0.42],
            6 => [1.0, 0.94, 0.72, 1.0],
            7 => [0.85, 0.15, 0.10, 1.0],
            11 => [0.70, 0.78, 0.82, 0.55],
            _ => return None,
        })
    };
    let mut verts: Vec<f32> = Vec::new();
    let mut opaque_ix: Vec<u32> = Vec::new();
    let mut glass_ix: Vec<u32> = Vec::new();
    let mut part_bounds: Vec<(String, [f32; 3], [f32; 3])> = Vec::new();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for &[node, kind, i0, ic, bv] in &parts {
        if ic == 0 || i0 + ic > ni || node >= nn.max(1) || hidden.get(node).copied().unwrap_or(false) {
            continue;
        }
        let (mut mn, mut mx) = (usize::MAX, 0usize);
        for k in i0..i0 + ic {
            let v = idx(k);
            mn = mn.min(v);
            mx = mx.max(v);
        }
        if bv + mx >= nv {
            continue;
        }
        let base = (verts.len() / 10) as u32;
        let (tp, tq) = if nn > 0 { (wpos[node], wrot[node]) } else { ([0.0; 3], [0.0, 0.0, 0.0, 1.0]) };
        let tint = slot(kind);
        for v in bv + mn..=bv + mx {
            let p = vo + v * vsize;
            let lp = [rd_f32(b, p)?, rd_f32(b, p + 4)?, rd_f32(b, p + 8)? * zscale.get(node).copied().unwrap_or(1.0)];
            let ln = [rd_f32(b, p + 12)?, rd_f32(b, p + 16)?, rd_f32(b, p + 20)?];
            let c = if version == 1 { [1.0f32; 4] } else { [b[p + 24] as f32 / 255.0, b[p + 25] as f32 / 255.0, b[p + 26] as f32 / 255.0, 1.0] };
            let r = qrot(tq, lp);
            let wp = [r[0] + tp[0], r[1] + tp[1], r[2] + tp[2]];
            let wn = qrot(tq, ln);
            let col = match tint {
                Some(t) => [t[0] * c[0], t[1] * c[1], t[2] * c[2], t[3]],
                None => c,
            };
            verts.extend_from_slice(&[wp[0], wp[1], wp[2], wn[0], wn[1], wn[2], col[0], col[1], col[2], col[3]]);
        }
        let (mut plo, mut phi) = ([f32::MAX; 3], [f32::MIN; 3]);
        // bounds from the vertices the triangles use: a part's index range may span other parts' vertices
        // (the grader's cab parts do), which are placed with this part's node and would stretch the box
        for k in i0..i0 + ic {
            let v = (base as usize + idx(k) - mn) * 10;
            for a in 0..3 {
                plo[a] = plo[a].min(verts[v + a]);
                phi[a] = phi[a].max(verts[v + a]);
                lo[a] = lo[a].min(verts[v + a]);
                hi[a] = hi[a].max(verts[v + a]);
            }
        }
        part_bounds.push((names.get(node).cloned().unwrap_or_default(), plo, phi));
        let out = if matches!(kind, 5 | 11) { &mut glass_ix } else { &mut opaque_ix };
        for k in i0..i0 + ic {
            out.push(base + (idx(k) - mn) as u32);
        }
    }
    if verts.is_empty() {
        return Err("the mesh has nothing to draw".into());
    }
    // Some imported meshes (the dozer family) are stored z-up, ground at z = 0 and centred across y; the game turns
    // them with the class. Seen on cat_d4 2026-12-06: y -1.50..1.53, z 0..3.07; the Leitwolf's posed rams reach a little under z = 0. Stand those upright for the view.
    let sz = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let z_up = lo[2].abs() < 0.1 * sz[2] && ((lo[1] + hi[1]) * 0.5).abs() < 0.1 * sz[1] && lo[1] < -0.3 * sz[1] && lo[1] < -0.2;
    if z_up {
        // (x, y, z) -> (-y, z, -x): a proper rotation, so the triangles keep their winding
        for v in verts.chunks_exact_mut(10) {
            let (p0, p1, p2, n0, n1, n2) = (v[0], v[1], v[2], v[3], v[4], v[5]);
            v[0] = -p1;
            v[1] = p2;
            v[2] = -p0;
            v[3] = -n1;
            v[4] = n2;
            v[5] = -n0;
        }
        lo = [f32::MAX; 3];
        hi = [f32::MIN; 3];
        for &k in opaque_ix.iter().chain(glass_ix.iter()) {
            let v = k as usize * 10;
            for a in 0..3 {
                lo[a] = lo[a].min(verts[v + a]);
                hi[a] = hi[a].max(verts[v + a]);
            }
        }
    }
    let center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5, (lo[2] + hi[2]) * 0.5];
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let radius = (size[0] * size[0] + size[1] * size[1] + size[2] * size[2]).sqrt() * 0.5;
    let opaque = opaque_ix.len();
    let tris = (opaque_ix.len() + glass_ix.len()) / 3;
    opaque_ix.extend(glass_ix);
    Ok(Model { verts, index: opaque_ix, opaque, center, radius: radius.max(0.1), key, tris, size, parts: part_bounds })
}

fn subtree(parents: &[i32], root: usize) -> Vec<bool> {
    // parents come before children, so one pass finds the whole subtree
    let mut v = vec![false; parents.len()];
    v[root] = true;
    for i in root + 1..parents.len() {
        if parents[i] >= 0 && v[parents[i] as usize] {
            v[i] = true;
        }
    }
    v
}
/// A rotation (as a quaternion) whose local +z is `z`; local +y kept square to it, along the world axis most square
/// to the aim (the ram's pin boss stays roughly sideways).
fn aim_quat(z: [f32; 3]) -> [f32; 4] {
    let l = (z[0] * z[0] + z[1] * z[1] + z[2] * z[2]).sqrt().max(1e-9);
    let z = [z[0] / l, z[1] / l, z[2] / l];
    let axes = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let pin = *axes.iter().min_by(|a, b| {
        let da = (a[0] * z[0] + a[1] * z[1] + a[2] * z[2]).abs();
        let db = (b[0] * z[0] + b[1] * z[1] + b[2] * z[2]).abs();
        da.partial_cmp(&db).unwrap()
    }).unwrap();
    let d = pin[0] * z[0] + pin[1] * z[1] + pin[2] * z[2];
    let mut y = [pin[0] - d * z[0], pin[1] - d * z[1], pin[2] - d * z[2]];
    let ly = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt().max(1e-9);
    y = [y[0] / ly, y[1] / ly, y[2] / ly];
    let x = [y[1] * z[2] - y[2] * z[1], y[2] * z[0] - y[0] * z[2], y[0] * z[1] - y[1] * z[0]];
    // columns x, y, z -> quaternion
    let (m00, m11, m22) = (x[0], y[1], z[2]);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(y[2] - z[1]) / s, (z[0] - x[2]) / s, (x[1] - y[0]) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (y[0] + x[1]) / s, (z[0] + x[2]) / s, (y[2] - z[1]) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(y[0] + x[1]) / s, 0.25 * s, (z[1] + y[2]) / s, (z[0] - x[2]) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(z[0] + x[2]) / s, (z[1] + y[2]) / s, 0.25 * s, (x[1] - y[0]) / s]
    };
    q
}
fn qconj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// The rest pose made to look as the game draws it (2026-12-06, the user: the L90's preview was wrong):
/// - hydraulic rams: a ram's barrel and rod are authored on local +z (the rod 1 m long), and the game aims them every
///   frame ([[cylinder]] rows of the rig, or the class's own names). Here every `*barrel*` node with a `*rod*` or
///   `*shaft*` partner (all 222 mod meshes have one, 2026-12-06) is turned so its +z points at the partner, and the
///   partner back at the barrel, each with everything under it. Where `*base*` / `*end*` nodes exist they are the
///   two ends instead. As tools/rig_pose.py does it, offline; not the game's code (?).
/// - attachments: the loader meshes carry bucket, flipper, forks, plow and plow_mount under `coupler` at once; the game
///   shows one (the row's `attachment`, bucket by default). Only the bucket is drawn.
/// - the T800's flip tarp (dt_tarp_*, drawn by the dt_rigid plug-in) is not drawn.
/// - `hose_segment`, the template the game bends along [[hose]] rows (a 2 m disc at rest), is not drawn.
/// Returns which nodes are hidden.
fn pose(names: &[String], parents: &[i32], wpos: &mut [[f32; 3]], wrot: &mut [[f32; 4]]) -> (Vec<bool>, Vec<f32>) {
    let n = names.len();
    let mut hidden = vec![false; n];
    // a rod is 1 m on its local z; where the ends are closer it would poke out behind its barrel (the compact loader's
    // tilt ram), so its geometry (the node and its `<rod>_geo` children) is shortened to the gap
    let mut zscale = vec![1.0f32; n];
    let find = |s: &str| names.iter().position(|x| x == s);
    for (i, nm) in names.iter().enumerate() {
        // by name, not only under `coupler`: the L580 hangs its flipper's edges and flaps off other nodes
        let alt = ["flipper", "forks", "plow"].iter().any(|a| nm == a || nm.starts_with(&format!("{a}_")));
        let loader = find("coupler").is_some() && find("bucket").is_some();
        // dt_tarp_*: the T800's flip tarp, posed by the dt_rigid plug-in; at rest it floats 5 m over the bed
        if (alt && loader) || nm == "hose_segment" || nm.starts_with("dt_tarp") {
            for (k, on) in subtree(parents, i).into_iter().enumerate() {
                hidden[k] |= on;
            }
        }
    }
    let mut pairs = Vec::new();
    for (i, nm) in names.iter().enumerate() {
        if !nm.contains("barrel") || nm.ends_with("_geo") {
            continue;
        }
        let Some(r) = ["rod", "shaft"].iter().find_map(|w| find(&nm.replacen("barrel", w, 1))) else { continue };
        let a = find(&nm.replacen("barrel", "base", 1)).unwrap_or(i);
        // the far end: an `*end*` node (dozers), else the rod node itself (loaders: on the L90 it sits on the
        // bellcrank's tilt eye, on the compact loader on the coupler's tilt target, as those machines are built)
        let e = find(&nm.replacen("barrel", "end", 1)).unwrap_or(r);
        pairs.push((i, r, a, e));
    }
    for (barrel, rod, a, e) in pairs {
        // the rod (with what hangs on it) moves to the far end first
        if e != rod {
            let d = [wpos[e][0] - wpos[rod][0], wpos[e][1] - wpos[rod][1], wpos[e][2] - wpos[rod][2]];
            for (k, on) in subtree(parents, rod).into_iter().enumerate() {
                if on {
                    wpos[k] = [wpos[k][0] + d[0], wpos[k][1] + d[1], wpos[k][2] + d[2]];
                }
            }
        }
        let gap = {
            let d = [wpos[a][0] - wpos[e][0], wpos[a][1] - wpos[e][1], wpos[a][2] - wpos[e][2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        if gap > 0.05 && gap < 1.0 {
            for (k, on) in subtree(parents, rod).into_iter().enumerate() {
                if on && names[k].starts_with(&names[rod]) {
                    zscale[k] = gap;
                }
            }
        }
        for (node, from, to) in [(barrel, a, e), (rod, e, a)] {
            let (p0, p1) = (wpos[from], wpos[to]);
            let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 1e-6 {
                continue;
            }
            let want = aim_quat(d);
            let delta = qmul(want, qconj(wrot[node]));
            let pivot = wpos[node];
            for (k, on) in subtree(parents, node).into_iter().enumerate() {
                if !on {
                    continue;
                }
                let rel = [wpos[k][0] - pivot[0], wpos[k][1] - pivot[1], wpos[k][2] - pivot[2]];
                let r = qrot(delta, rel);
                wpos[k] = [pivot[0] + r[0], pivot[1] + r[1], pivot[2] + r[2]];
                wrot[k] = qmul(delta, wrot[k]);
            }
        }
    }
    (hidden, zscale)
}

// ------------------------------------------------------------------ the camera
#[derive(Clone, Copy)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub spin: bool,
}
impl Default for Orbit {
    fn default() -> Self {
        // three quarters from the front left, a little above, slowly turning until it is touched
        Orbit { yaw: 0.75, pitch: 0.38, zoom: 1.0, spin: true }
    }
}

type M4 = [f32; 16]; // column major

fn mul(a: &M4, b: &M4) -> M4 {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for rr in 0..4 {
            r[c * 4 + rr] = (0..4).map(|k| a[k * 4 + rr] * b[c * 4 + k]).sum();
        }
    }
    r
}
fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fovy * 0.5).tan();
    let mut m = [0.0; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = (far + near) / (near - far);
    m[11] = -1.0;
    m[14] = 2.0 * far * near / (near - far);
    m
}
fn look_at(eye: [f32; 3], at: [f32; 3]) -> M4 {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let norm = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let f = norm(sub(at, eye));
    let s = norm(cross(f, [0.0, 1.0, 0.0]));
    let u = cross(s, f);
    [s[0], u[0], -f[0], 0.0, s[1], u[1], -f[1], 0.0, s[2], u[2], -f[2], 0.0, -dot(s, eye), -dot(u, eye), dot(f, eye), 1.0]
}

// ------------------------------------------------------------------ GL
struct Gpu {
    prog: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    key: u64,
    n_opaque: i32,
    n_all: i32,
    /// the floor shadow's quad
    floor: glow::VertexArray,
}

/// GL objects shared by every view; made on the first draw.
#[derive(Clone, Default)]
pub struct Renderer(Arc<Mutex<Option<Gpu>>>);

const VS: &str = r#"
in vec3 a_pos;
in vec3 a_nrm;
in vec4 a_col;
uniform mat4 u_mvp;
out vec3 v_pos;
out vec3 v_nrm;
out vec4 v_col;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_pos = a_pos;
    v_nrm = a_nrm;
    v_col = a_col;
}
"#;
// A studio light (visual overhaul, 2026-12-21): sky and floor bounce, one key, a cool rim, a tight highlight, worked in
// linear light. No outline and no stepped shading: the picture should look like the machine does in the game.
const FS: &str = r#"
in vec3 v_pos;
in vec3 v_nrm;
in vec4 v_col;
uniform vec3 u_light;
uniform vec3 u_eye;
uniform float u_floor;
out vec4 o_col;
void main() {
    if (u_floor > 0.5) {
        // the contact shadow: v_nrm carries the quad's own -1..1 place
        float d = length(v_nrm.xy);
        o_col = vec4(0.0, 0.0, 0.0, 0.62 * (1.0 - smoothstep(0.25, 1.0, d)));
        return;
    }
    vec3 v = normalize(u_eye - v_pos);
    vec3 n = normalize(v_nrm);
    if (dot(n, v) < 0.0) n = -n;
    vec3 base = pow(clamp(v_col.rgb, 0.0, 1.0), vec3(2.2));
    vec3 amb = mix(vec3(0.17, 0.155, 0.14), vec3(0.42, 0.45, 0.50), n.y * 0.5 + 0.5);
    float key = max(dot(n, u_light), 0.0);
    float rim = max(dot(n, normalize(vec3(-u_light.x, 0.35, -u_light.z))), 0.0);
    vec3 c = base * (amb + vec3(1.45, 1.38, 1.26) * key + vec3(0.26, 0.31, 0.38) * rim);
    vec3 h = normalize(u_light + v);
    float fres = 0.04 + 0.30 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    c += vec3(1.0, 0.97, 0.92) * pow(max(dot(n, h), 0.0), 48.0) * key * 0.38;
    c += vec3(0.42, 0.45, 0.50) * fres * (n.y * 0.5 + 0.5);
    c = c / (1.0 + 0.28 * c);
    o_col = vec4(pow(c, vec3(1.0 / 2.2)), v_col.a);
}
"#;

unsafe fn make_gpu(gl: &glow::Context) -> Res<Gpu> {
    let header = if gl.version().is_embedded { "#version 300 es\nprecision mediump float;\n" } else { "#version 330\n" };
    let prog = gl.create_program()?;
    let mut shaders = Vec::new();
    for (kind, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("{header}{src}"));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(format!("3D view shader: {}", gl.get_shader_info_log(s)));
        }
        gl.attach_shader(prog, s);
        shaders.push(s);
    }
    gl.bind_attrib_location(prog, 0, "a_pos");
    gl.bind_attrib_location(prog, 1, "a_nrm");
    gl.bind_attrib_location(prog, 2, "a_col");
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) {
        return Err(format!("3D view shader: {}", gl.get_program_info_log(prog)));
    }
    for s in shaders {
        gl.detach_shader(prog, s);
        gl.delete_shader(s);
    }
    let vao = gl.create_vertex_array()?;
    let vbo = gl.create_buffer()?;
    let ebo = gl.create_buffer()?;
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
    let stride = 40;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 24);
    let floor = gl.create_vertex_array()?;
    let fvbo = gl.create_buffer()?;
    gl.bind_vertex_array(Some(floor));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(fvbo));
    let mut quad: Vec<f32> = Vec::new();
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        quad.extend([x, 0.0, z, x, z, 0.0, 0.0, 0.0, 0.0, 1.0]);
    }
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&quad), glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 24);
    gl.bind_vertex_array(None);
    Ok(Gpu { prog, vao, vbo, ebo, key: 0, n_opaque: 0, n_all: 0, floor })
}

fn as_bytes<T>(v: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

unsafe fn draw(gl: &glow::Context, slot: &Mutex<Option<Gpu>>, model: &Model, mvp: &M4, light: [f32; 3], eye: [f32; 3]) {
    let Ok(mut g) = slot.lock() else { return };
    if g.is_none() {
        match make_gpu(gl) {
            Ok(x) => *g = Some(x),
            Err(_) => return,
        }
    }
    let Some(gpu) = g.as_mut() else { return };
    gl.bind_vertex_array(Some(gpu.vao));
    if gpu.key != model.key {
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(gpu.vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, as_bytes(&model.verts), glow::STATIC_DRAW);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(gpu.ebo));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, as_bytes(&model.index), glow::STATIC_DRAW);
        gpu.key = model.key;
        gpu.n_opaque = model.opaque as i32;
        gpu.n_all = model.index.len() as i32;
    }
    gl.use_program(Some(gpu.prog));
    gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(gpu.prog, "u_mvp").as_ref(), false, mvp);
    gl.uniform_3_f32(gl.get_uniform_location(gpu.prog, "u_light").as_ref(), light[0], light[1], light[2]);
    gl.uniform_3_f32(gl.get_uniform_location(gpu.prog, "u_eye").as_ref(), eye[0], eye[1], eye[2]);
    let u_floor = gl.get_uniform_location(gpu.prog, "u_floor");
    // the depth buffer is cleared inside the view only (egui has set the scissor to it)
    gl.depth_mask(true);
    gl.clear_depth_f32(1.0);
    gl.clear(glow::DEPTH_BUFFER_BIT);
    gl.enable(glow::DEPTH_TEST);
    gl.depth_func(glow::LEQUAL);
    gl.disable(glow::BLEND);
    gl.disable(glow::CULL_FACE);
    // 1: the shadow on the floor, under everything
    let (c, h) = (model.center, model.size);
    let floor = [h[0] * 0.72, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, h[2] * 0.72, 0.0, c[0], c[1] - h[1] * 0.5, c[2], 1.0];
    let u_mvp = gl.get_uniform_location(gpu.prog, "u_mvp");
    gl.uniform_1_f32(u_floor.as_ref(), 1.0);
    gl.uniform_matrix_4_f32_slice(u_mvp.as_ref(), false, &mul(mvp, &floor));
    gl.enable(glow::BLEND);
    gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
    gl.depth_mask(false);
    gl.bind_vertex_array(Some(gpu.floor));
    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
    gl.depth_mask(true);
    gl.disable(glow::BLEND);
    gl.bind_vertex_array(Some(gpu.vao));
    gl.uniform_matrix_4_f32_slice(u_mvp.as_ref(), false, mvp);
    gl.uniform_1_f32(u_floor.as_ref(), 0.0);
    // 2: the model, both sides (some imported parts are single planes)
    gl.draw_elements(glow::TRIANGLES, gpu.n_opaque, glow::UNSIGNED_INT, 0);
    // 3: glass, blended, not writing depth
    if gpu.n_all > gpu.n_opaque {
        gl.enable(glow::BLEND);
        gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
        gl.depth_mask(false);
        gl.draw_elements(glow::TRIANGLES, gpu.n_all - gpu.n_opaque, glow::UNSIGNED_INT, gpu.n_opaque * 4);
        gl.depth_mask(true);
    }
    gl.disable(glow::DEPTH_TEST);
    gl.bind_vertex_array(None);
    gl.use_program(None);
}

/// The view: a paper card with the model on it. Returns true while it wants repainting (turning by itself).
pub fn show(ui: &mut egui::Ui, r: &Renderer, model: &Arc<Model>, orbit: &mut Orbit, size: Vec2, ink: Color32, paper: Color32, grid: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 1.0, paper);
    // a studio backdrop: a little lighter behind the machine than at the floor
    let mut back = egui::Mesh::default();
    let mid = rect.top() + rect.height() * 0.62;
    for (y, col) in [(rect.top(), paper), (mid, grid), (rect.bottom(), paper)] {
        back.colored_vertex(egui::pos2(rect.left(), y), col);
        back.colored_vertex(egui::pos2(rect.right(), y), col);
    }
    for k in [0u32, 2] {
        back.add_triangle(k, k + 1, k + 2);
        back.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(egui::Shape::mesh(back));
    if resp.dragged() {
        let d = resp.drag_delta();
        orbit.yaw -= d.x * 0.011;
        orbit.pitch = (orbit.pitch + d.y * 0.009).clamp(-0.15, 1.45);
        orbit.spin = false;
    }
    if resp.hovered() {
        let s = ui.input(|i| i.smooth_scroll_delta.y);
        if s != 0.0 {
            orbit.zoom = (orbit.zoom * (-s * 0.0025).exp()).clamp(0.35, 3.0);
            orbit.spin = false;
        }
        ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    if resp.double_clicked() {
        *orbit = Orbit { spin: false, ..Orbit::default() };
    }
    if orbit.spin {
        orbit.yaw += ui.input(|i| i.stable_dt).min(0.1) * 0.35;
    }
    let m = model.clone();
    let rad = m.radius;
    let dist = rad * 2.8 * orbit.zoom;
    let c = m.center;
    let eye = [c[0] + dist * orbit.pitch.cos() * orbit.yaw.sin(), c[1] + dist * orbit.pitch.sin(), c[2] + dist * orbit.pitch.cos() * orbit.yaw.cos()];
    let aspect = rect.width() / rect.height().max(1.0);
    let proj = perspective(0.62, aspect, (dist - rad * 1.5).max(rad * 0.02), dist + rad * 2.0);
    let mvp = mul(&proj, &look_at(eye, c));
    // the light comes from the camera's upper left, so the side you look at is lit
    let (sy, cy) = (orbit.yaw + 0.7).sin_cos();
    let l = [sy * 0.75, 0.62, cy * 0.75];
    let ln = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    let light = [l[0] / ln, l[1] / ln, l[2] / ln];
    let slot = r.0.clone();
    let cb = egui_glow::CallbackFn::new(move |_info, painter| unsafe {
        draw(painter.gl(), &slot, &m, &mvp, light, eye);
    });
    ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(cb) });
    // a ground shadow under it would need the model's footprint; a thin frame marks the view's edge
    ui.painter().rect_stroke(rect, 1.0, egui::Stroke::new(1.5_f32, ink));
    orbit.spin
}
