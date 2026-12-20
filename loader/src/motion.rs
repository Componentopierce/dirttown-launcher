use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
struct V {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    col: u32,
}
unsafe fn verts(name: &[u8]) -> Option<&'static mut [V]> {
    let find = std::mem::transmute::<usize, unsafe extern "system" fn(*const u8) -> usize>(
        BASE + if crate::build() == crate::BUILD_PUBLIC5 { 0x1841f50 } else { 0x17c8cd0 },
    );
    let win = find(name.as_ptr());
    if win < 65536 || win % 8 != 0 {
        return None;
    }
    let dl = *((win + 0x320) as *const usize);
    from_list(dl)
}
unsafe fn from_list(dl: usize) -> Option<&'static mut [V]> {
    if dl < 65536 || dl % 8 != 0 {
        return None;
    }
    let n = *((dl + 32) as *const i32);
    let cap = *((dl + 36) as *const i32);
    let data = *((dl + 40) as *const usize);
    if n < 4 || n > cap || cap > 500000 || data < 65536 || data % 4 != 0 {
        return None;
    }
    Some(std::slice::from_raw_parts_mut(data as *mut V, n as usize))
}

use std::time::Instant;
struct Animation {
    start: Instant,
    last: Instant,
    hover: [f32; 32],
    stamp: u64,
}
static ANIM: Mutex<Option<Animation>> = Mutex::new(None);
fn ease(t: f32) -> f32 {
    let q = t.clamp(0., 1.) - 1.;
    1. + q * q * (2.45 * q + 1.45)
}
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let mut out = 0xff000000;
    for s in [0, 8, 16] {
        out |= ((((a >> s) & 255) as f32 * (1. - t) + ((b >> s) & 255) as f32 * t) as u32) << s
    }
    out
}
// Recognise a four-corner ink stroke immediately followed by the game's text.
// Keep its native label, action, focus and hit rectangle.
fn buttons(
    v: &mut [V],
    w: f32,
    h: f32,
    mx: f32,
    my: f32,
    down: bool,
    t: f32,
    dt: f32,
    a: &mut Animation,
) {
    let mut i = 0;
    let mut count = 0;
    while i + 20 <= v.len() && count < 16 {
        let q = v[i];
        let b = v[i + 4];
        let c = v[i + 8];
        let d = v[i + 12];
        let (width, height) = (b.x - q.x, d.y - q.y);
        if q.col >> 24 != 0
            || v[i + 1].col >> 24 != 255
            || v[i + 2].col >> 24 != 255
            || v[i + 3].col >> 24 != 0
            || !(width > 30.
                && width < w * 0.25
                && height > 15.
                && height < 90.
                && (b.y - q.y).abs() < 10.
                && (c.y - d.y).abs() < 10.
                && (d.x - q.x).abs() < 6.
                && (c.x - b.x).abs() < 6.
                && q.y > h * 0.57
                && v[i + 16].x > q.x
                && v[i + 16].x < b.x
                && v[i + 16].y > q.y
                && v[i + 16].y < d.y)
        {
            i += 1;
            continue;
        }
        let mut end = i + 16;
        while end + 4 <= v.len()
            && v[end].col >> 24 != 0
            && v[end].x >= q.x - 2.
            && v[end].x <= b.x + 1.
            && v[end].y >= q.y - 3.
            && v[end].y < d.y
            && v[end].u != q.u
        {
            end += 4
        }
        if end == i + 16 {
            i += 1;
            continue;
        }
        let (x, y) = ((q.x + c.x) * 0.5, (q.y + c.y) * 0.5);
        let hot = (mx - x).abs() < width * 0.5 && (my - y).abs() < height * 0.5;
        let k = &mut a.hover[count];
        *k += ((hot as i32 as f32) - *k) * (1. - (-dt * 18.).exp());
        let active = *k;
        let push = if hot && down { 1. } else { 0. };
        let intro = if hot {
            1.
        } else {
            ease((t - 0.23 - count as f32 * 0.065) / 0.44)
        };
        let scale = 0.94 + 0.06 * intro + 0.025 * active - 0.035 * push;
        let first = if i >= 4
            && (v[i - 4].x - q.x).abs() < 5.
            && (v[i - 4].y - q.y).abs() < 5.
            && v[i - 4].u == q.u
        {
            i - 4
        } else {
            i
        };
        for j in first..end {
            let p = &mut v[j];
            p.x = x + (p.x - x) * scale;
            p.y = y + (p.y - y) * scale + height * 0.16 * (1. - intro) - active * 1.4 + push * 2.;
            if intro < 1. {
                p.col = (p.col & 0xffffff) | ((((p.col >> 24) as f32 * intro) as u32) << 24)
            }
        }
        count += 1;
        i = end;
    }
}
unsafe fn title(w: f32, h: f32, t: f32) {
    let dl = std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(
        BASE + KIT.fg_drawlist,
    )(0);
    if dl == 0 {
        return;
    }
    let rect: unsafe extern "system" fn(usize, *const [f32; 2], *const [f32; 2], u32, f32, i32) =
        std::mem::transmute(BASE + KIT.add_rect_filled);
    let scale = (w * 0.397 / 664.).min(h * 0.65 / 664.);
    let k = ease(t / 0.56);
    let lift = (t * 1.65).sin() * 6.;
    let ox = (28. - 730. * (1. - k)) * scale;
    let oy = (12. + lift) * scale;
    let colors = [0xff081627, 0xff08caff, 0xffe8faff, 0xff166498];
    let drop = [
        0.,
        -200. * (1. - ease((t - 0.25) / 0.45)),
        -200. * (1. - ease((t - 0.37) / 0.45)),
    ];
    for run in include_bytes!("title.bin").chunks_exact(7) {
        let x = u16::from_le_bytes([run[0], run[1]]) as f32;
        let r = u16::from_le_bytes([run[2], run[3]]) as f32;
        let y = run[4] as f32 + drop[run[6] as usize];
        let top = (oy + y * scale).round();
        let bottom = (oy + (y + 1.) * scale).round();
        if bottom <= 0. || bottom <= top {
            continue;
        }
        rect(
            dl,
            &[(ox + x * scale).round(), top],
            &[(ox + r * scale).round(), bottom],
            colors[run[5] as usize],
            0.,
            0,
        );
    }

    // A second die-cut ribbon, with cream outlined lettering like the logo.
    if t > 0.5 {
        let f = ease((t - 0.5) / 0.46);
        let scale2 = scale * 0.78;
        let x = ox + (65. - 525. * (1. - f)) * scale;
        let y = oy + 171. * scale;
        for run in include_bytes!("credit.bin").chunks_exact(6) {
            let l = u16::from_le_bytes([run[0], run[1]]) as f32;
            let r = u16::from_le_bytes([run[2], run[3]]) as f32;
            let top = (y + run[4] as f32 * scale2).round();
            let bottom = (y + (run[4] as f32 + 1.) * scale2).round();
            if top < bottom {
                rect(
                    dl,
                    &[(x + l * scale2).round(), top],
                    &[(x + r * scale2).round(), bottom],
                    colors[run[5] as usize],
                    0.,
                    0,
                );
            }
        }
    }
    for (x, y, delay) in [(628., 42., 1.05), (26., 154., 1.54)] {
        let f = ((t - delay).rem_euclid(4.) / 0.53).min(1.);
        let size = (f * std::f32::consts::PI).sin() * 36. * scale;
        if size > 1. {
            for j in -32i32..=32 {
                let z = j as f32 / 32.;
                let r = size * (1. - z.abs()).powi(4);
                rect(
                    dl,
                    &[ox + x * scale - r, oy + y * scale + z * size],
                    &[
                        ox + x * scale + r,
                        oy + y * scale + z * size + size / 32. + 0.5,
                    ],
                    0xffeaffff,
                    0.,
                    0,
                )
            }
        }
    }
}
fn rows(v: &mut [V], mx: f32, my: f32, down: bool, t: f32, dt: f32, a: &mut Animation, chit: bool) {
    let mut i = 0;
    let mut slot = 0;
    while i + 4 <= v.len() {
        let p = v[i];
        if p.col & 0xffffff != 0x18232a || p.col >> 24 != 255 || p.u == v[i + 1].u || p.y < 65. {
            i += 1;
            continue;
        }
        let mut end = i;
        while end + 4 <= v.len()
            && v[end].col == p.col
            && (v[end].y - p.y).abs() < 14.
            && v[end].u != v[end + 1].u
        {
            end += 4
        }
        if end - i >= 12 && slot < 16 {
            let width = if chit { 255. } else { 395. };
            let hot = mx > p.x - 9. && mx < p.x + width && my > p.y - 8. && my < p.y + 20.;
            let k = &mut a.hover[16 + slot];
            if chit {
                *k += ((hot as i32 as f32) - *k) * (1. - (-dt * 16.).exp())
            }
            let shift = if chit {
                *k
            } else {
                if hot {
                    1.
                } else {
                    0.
                }
            };
            let intro = if hot {
                1.
            } else {
                ease((t - 0.14 - slot as f32 * 0.026) / 0.39)
            };
            for q in &mut v[i..end] {
                q.x += shift * (if down { 2. } else { 3. }) + 20. * (1. - intro);
                q.col = mix(p.col, 0xff2139ac, shift);
                if intro < 1. {
                    q.col = (q.col & 0xffffff) | (((intro * 255.) as u32) << 24)
                }
            }
            slot += 1;
        }
        i = end.max(i + 1)
    }
}
// Paper cards are drawn as a paper quad followed by four-vertex ruled lines.
// Use existing quads so the stock draw order, scissors and button IDs survive.
// Locate the native tray's paper and grid. Keep the game's own colors and shadows.
fn tray(v: &[V]) -> Option<[f32; 4]> {
    const RULE: u32 = 0x0c3c6478;
    for i in 4..v.len().saturating_sub(20) {
        if v[i].col != RULE || v[i - 1].col == RULE || v[i..i + 20].iter().any(|p| p.col != RULE) {
            continue;
        }
        let q = &v[i - 4..i];
        if q[0].col >> 24 != 255 || q.iter().any(|p| p.u != q[0].u || p.v != q[0].v) {
            continue;
        }
        let w = q[1].x - q[0].x;
        let h = q[3].y - q[0].y;
        if h > 16.
            && h < 0.28 * w
            && w < 360. * (h / 42.)
            && h < 120.
            && q[0].x < 520.
            && q[0].y > 380.
        {
            return Some([q[0].x, q[0].y, q[0].x + w, q[0].y + h]);
        }
    }
    None
}
pub(super) static TRAY: Mutex<Option<[f32; 4]>> = Mutex::new(None);
pub(super) unsafe fn paint() -> bool {
    if !matches!((crate::build(), KIT.get_io), (crate::BUILD_PUBLIC4, 0x17c7160) | (crate::BUILD_PUBLIC5, 0x18403e0)) {
        return false;
    }
    let Some(v) = verts(b"start screen\0") else {
        return false;
    };
    if v.len() < 200 {
        return false;
    }
    let io =
        std::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(BASE + KIT.get_io)();
    let [w, h] = *((io + 8) as *const [f32; 2]);
    // Only the register has the upper-right full-size clipboard shadow.
    if v[0].y > h * 0.18 || v[1].x < w * 0.85 || v[2].y < h * 0.40 || v[0].col != 0x08000000 {
        return false;
    }
    let Ok(mut guard) = ANIM.try_lock() else {
        return false;
    };
    let now = Instant::now();
    let a = guard.get_or_insert_with(|| Animation {
        start: now,
        last: now,
        hover: [0.; 32],
        stamp: 0,
    });
    let dt = now.duration_since(a.last).as_secs_f32();
    if dt > 1.5 {
        a.start = now;
    }
    a.last = now;
    let mut down = false;
    let (mx, my, _) = mouse(w, h, &mut down);
    let unit = (w * 0.397 / 664.).min(h * 0.65 / 664.);
    let key = down && mx > 42. * unit && mx < 665. * unit && my > 32. * unit && my < 180. * unit;
    if key && a.stamp == 0 {
        a.start = now;
    }
    a.stamp = key as u64;
    let t = (now.duration_since(a.start).as_secs_f32() - 0.15).max(0.);
    let bounds = tray(v);
    if let Ok(mut cache) = TRAY.try_lock() {
        *cache = bounds
    }
    buttons(v, w, h, mx, my, down, t, dt, a);
    if let Some(r) = verts(b"start screen/register_7329DD08\0") {
        rows(r, mx, my, down, t, dt, a, false);
    }
    if let Some(r) = verts(b"start screen/chit_3E57AC41\0") {
        rows(r, mx, my, down, t, dt, a, true);
    }
    title(w, h, t);
    true
}
