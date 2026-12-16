//! Route planner for the independent title world. All sampling happens once.
//! The live frame uses cubic interpolation and a distance-based clock.
use std::{
    f64::consts::{PI, TAU},
    time::Instant,
};
const N: usize = 384;
const M: usize = 81;
#[derive(Clone, Copy)]
pub struct Plan {
    pub cx: f64,
    pub cz: f64,
    pub side: f64,
    pub turn: f64,
}
#[derive(Clone, Default)]
pub struct Survey {
    // World metres, radius and authored water surface.
    pub water: Vec<[f64; 4]>,
    pub trees: Vec<[f64; 3]>,
    pub brush: bool,
    pub opening: usize,
}
type V = [f64; 2];
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1]]
}
fn scale(a: V, b: f64) -> V {
    [a[0] * b, a[1] * b]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn norm(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> V {
    scale(a, 1. / norm(a).max(1e-6))
}
fn smooth(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn blend(p: [f64; 4], t: f64) -> f64 {
    let [a, b, c, d] = p;
    b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
}
fn id(i: usize, d: i32) -> usize {
    (i as i32 + d).rem_euclid(N as i32) as usize
}
fn blur(h: &[f64; N], r: i32) -> [f64; N] {
    std::array::from_fn(|i| {
        (-r..=r)
            .map(|k| h[id(i, k)] * (r + 1 - k.abs()) as f64)
            .sum::<f64>()
            / ((r + 1) * (r + 1)) as f64
    })
}
// Recover the direction of the dominant reach, then follow the nearest coherent
// line through the author's brush points. Flood fills are treated as shores.
fn channel(p: Plan, s: &Survey) -> (V, [f64; M], bool) {
    let c = [p.cx, p.cz];
    let size = p.side;
    let mut xx = 0.;
    let mut yy = 0.;
    let mut xy = 0.;
    let mut total = 0.;
    for &[x, z, r, _] in &s.water {
        let [a, b] = sub([x, z], c);
        let d = (a * a + b * b).sqrt() / size;
        if d > 0.39 {
            continue;
        }
        let w = (1. - smooth((d - 0.2) / 0.2)) / (r.max(3.)).sqrt();
        xx += a * a * w;
        yy += b * b * w;
        xy += a * b * w;
        total += w;
    }
    let wet = total > 0.65;
    let angle = if wet {
        (2. * xy).atan2(xx - yy) * 0.5
    } else {
        p.turn - PI * 0.5
    };
    let mut f = [angle.cos(), angle.sin()];
    let mut grade = 0.;
    let mut h = 0.;
    let mut a = 0.;
    let mut n = 0.;
    for &[x, z, _, y] in &s.water {
        let v = sub([x, z], c);
        if norm(v) > size * 0.37 {
            continue;
        }
        grade += dot(f, v) * y;
        h += y;
        a += dot(f, v);
        n += 1.;
    }
    if n > 1. && grade > a * h / n + 5. {
        f = scale(f, -1.);
    }
    let right = [-f[1], f[0]];
    let mut line = [0.; M];
    // Start at the selected feature and trace toward each end separately.
    for sign in [-1, 1] {
        let mut v = 0.;
        for j in 0..=40 {
            let u = j as f64 * sign as f64 * size * 0.009;
            let mut sum = 0.;
            let mut w = 0.;
            for &[x, z, r, _] in &s.water {
                let vec = sub([x, z], c);
                let du = (dot(f, vec) - u).abs();
                let dv = dot(right, vec);
                let sigma = (r * 0.7 + 3.).clamp(4., 14.);
                if du > sigma * 2.5 || (dv - v).abs() > size * 0.13 {
                    continue;
                }
                let q = (-0.5 * ((du / sigma).powi(2) + ((dv - v) / (sigma + 5.)).powi(2))).exp();
                sum += q * dv;
                w += q;
            }
            let next = if w > 0.008 {
                sum / w
            } else if wet {
                v * 0.98
            } else {
                (u * 0.028 + p.turn).sin() * size * 0.046
            };
            v = next
                .clamp(v - size * 0.013, v + size * 0.013)
                .clamp(-size * 0.15, size * 0.15);
            line[(40 + j * sign) as usize] = v;
        }
    }
    for _ in 0..3 {
        let before = line;
        for i in 2..M - 2 {
            line[i] = (before[i - 2]
                + 2. * before[i - 1]
                + 3. * before[i]
                + 2. * before[i + 1]
                + before[i + 2])
                / 9.;
        }
    }
    (f, line, wet)
}
fn path(p: Plan, s: &Survey) -> ([V; N], bool) {
    let (f, line, wet) = channel(p, s);
    let right = [-f[1], f[0]];
    let c = [p.cx, p.cz];
    let mut pts = [[0.; 2]; N];
    let side = p.side;
    for (i, point) in pts.iter_mut().enumerate() {
        let t = TAU * i as f64 / N as f64;
        let (sn, cs) = t.sin_cos();
        let u = -cs * 0.318;
        let l = u / 0.009 + 40.;
        let v = blend(std::array::from_fn(|j| line[l as usize + j - 1]), l.fract());
        let edge = 1. - smooth((cs.abs() - 0.72) / 0.28) * 0.62;
        let bank = if sn > 0. {
            -0.124 * (1. - sn).powi(3)
        } else {
            -0.124 + sn * 0.104
        };
        let offset = v * edge * (0.42 + 0.58 * smooth(sn * 2. + 0.35)) + bank * side;
        let mut pos = add(scale(f, u * side), scale(right, offset));
        let limit = pos[0].abs().max(pos[1].abs());
        if limit > side * 0.33 {
            pos = scale(pos, side * 0.33 / limit)
        }
        *point = add(c, pos);
    }
    for _ in 0..4 {
        let q = pts;
        for i in 0..N {
            pts[i] = scale(
                (-6..=6).fold([0., 0.], |a, k| add(a, q[id(i, k)])),
                1. / 13.,
            );
        }
    }
    (pts, wet)
}
#[derive(Clone, Copy, Default)]
struct Key {
    eye: [f64; 3],
    yaw: f64,
    tilt: f64,
}
pub struct Flight {
    scene: usize,
    now: Instant,
    time: f64,
    keys: Vec<Key>,
    clock: Vec<f64>,
    period: f64,
}
fn unwrap(from: f64, to: f64) -> f64 {
    from + (to - from + PI).rem_euclid(TAU) - PI
}
impl Flight {
    pub unsafe fn new(scene: usize, mut p: Plan, base: usize, s: &Survey) -> Option<Self> {
        let w = scene + 0x2420;
        let read = |k: usize| *((w + k) as *const i32);
        let nx = read(0x3a44);
        let nz = read(0x3a48);
        let cs = *((w + 0x3a54) as *const f32) as f64;
        let ox = read(0x3a64);
        let oz = read(0x3a68);
        if !(64..=4096).contains(&nx) || !(64..=4096).contains(&nz) || !(0.05..1.5).contains(&cs) {
            return None;
        }
        p.cx = (ox as f64 + nx as f64 * 0.5) * cs;
        p.cz = (oz as f64 + nz as f64 * 0.5) * cs;
        p.side = nx.min(nz) as f64 * cs;
        let record: unsafe extern "system" fn(usize, u32) -> *const f32 =
            std::mem::transmute(base + 0x89f8b0);
        let y = |[x, z]: V| {
            let a = ((x / cs).floor() as i32 - ox).clamp(0, nx - 1);
            let b = ((z / cs).floor() as i32 - oz).clamp(0, nz - 1);
            let ptr = record(w + 0x3990, (b * nx + a) as u32);
            if ptr.is_null() {
                return 0.0;
            }
            let height = *ptr + (4..8).map(|i| (*ptr.add(i)).max(0.)).sum::<f32>();
            if height.is_finite() {
                height as f64
            } else {
                0.
            }
        };
        Some(Self::plan(scene, p, s, &y))
    }
    fn plan(scene: usize, p: Plan, s: &Survey, ground: &impl Fn(V) -> f64) -> Self {
        let c = [p.cx, p.cz];
        let (pts, river) = path(p, s);
        let mut floor = [0.; N];
        let mut lift = [0.; N];
        let mut yaw = [0.; N];
        let mut pitch = [0.; N];
        for i in 0..N {
            let pos = pts[i];
            let sn = (TAU * i as f64 / N as f64).sin();
            let low = smooth((sn - 0.2) / 0.54);
            let y = ground(pos);
            let mut floor_y = y;
            let mut tree = 0f64;
            for &[x, z, r, top] in &s.water {
                let d = sub([x, z], pos);
                if dot(d, d) < (r + 5.).powi(2) && top < y + 40. {
                    floor_y = floor_y.max(top);
                }
            }
            for &[x, z, h] in &s.trees {
                let d = sub([x, z], pos);
                let sep = dot(d, d);
                if sep > 144. {
                    continue;
                }
                let reach = 1. - smooth((sep.sqrt() - 3.8) / 7.);
                tree = tree.max(reach * (ground([x, z]) - floor_y + h + 4.5));
            }
            let mut near = floor_y;
            for a in -2..=2 {
                for b in -2..=2 {
                    near = near.max(ground(add(pos, [a as f64 * 1.65, b as f64 * 1.65])));
                }
            }
            let target = if river {
                9.6
            } else if s.brush {
                24.
            } else {
                14.2
            };
            let height = target * low
                + (if s.brush || s.trees.len() > 1200 {
                    37.
                } else {
                    32.
                }) * (1. - low);
            lift[i] = (floor_y + height.max(tree)).max(near + 6.5);
            floor[i] = floor_y;

            let channel = unit(sub(pts[id(i, 27)], pos));
            let to_inner = unit(sub(c, pos));

            let pull = 0.74 * (1. - smooth((sn - 0.08) / 0.62));
            let along = channel[0].atan2(-channel[1]);
            let bank = to_inner[0].atan2(-to_inner[1]);
            let diff = unwrap(along, bank) - along;
            yaw[i] = along + diff * pull + 0.077;
        }
        let env: [f64; N] = std::array::from_fn(|i| {
            (-38..=38)
                .map(|j| lift[id(i, j)] - norm(sub(pts[i], pts[id(i, j)])) * 0.47)
                .fold(lift[i], f64::max)
        });
        let height = blur(&blur(&env, 7), 6);
        let yaw: [f64; N] = std::array::from_fn(|i| {
            let sum = (-15..=15).fold([0., 0.], |v, k| {
                let y = yaw[id(i, k)];
                add(v, scale([y.sin(), -y.cos()], (16 - k.abs()) as f64))
            });
            sum[0].atan2(-sum[1])
        });
        for i in 0..N {
            let [x, z] = pts[i];
            let (sy, cy) = yaw[i].sin_cos();
            let h = height[i];
            let range = (h - floor[i]).mul_add(1.55, 23.).min(p.side * 0.2);
            let focus = ground([x + sy * range, z - cy * range]);
            let mut tilt = ((h - focus - 1.5) / range).atan().clamp(0.314, 0.76);
            // Keep the top of the picture over the playable ground, including turns.
            while tilt < 1.14 {
                let (s, c) = tilt.sin_cos();
                let forward = c + 0.345 * s;
                let drop = s - 0.345 * c;
                let mut sky = false;
                for k in -4..=4 {
                    let side = k as f64 * 0.155;
                    let dx = forward * sy + side * cy;
                    let dz = -forward * cy + side * sy;
                    let edge = |pos: f64, v: f64| (v.signum() * p.side * 0.469 - pos) / v;
                    let reach = edge(x - p.cx, dx).min(edge(z - p.cz, dz));
                    if !(0..7).any(|j| {
                        let d = reach * (1. - j as f64 * 0.10);
                        h - drop * d < ground([x + dx * d, z + dz * d]) - 1.
                    }) {
                        sky = true;
                        break;
                    }
                }
                if !sky {
                    break;
                }
                tilt += 0.024;
            }
            pitch[i] = tilt;
        }
        let need: [f64; N] = std::array::from_fn(|i| {
            (-24i32..=24)
                .map(|j| pitch[id(i, j)] - 0.010 * j.abs() as f64)
                .fold(pitch[i], f64::max)
        });
        let tilt = blur(&blur(&need, 9), 5);
        let mut keys = Vec::with_capacity(N);
        let mut clock = vec![0.];
        let mut distance = 0.;
        let mut min = 1e7f64;
        for i in 0..N {
            let [x, z] = pts[i];
            let j = id(i, 1);
            let d = norm(sub(pts[j], pts[i])).hypot(height[j] - height[i]);
            distance += d;
            min = min.min(height[i] - floor[i]);
            let yaw_rate = unwrap(yaw[i], yaw[j]) - yaw[i];
            let dt = (d / 3.9)
                .hypot(yaw_rate / 0.245)
                .hypot((tilt[j] - tilt[i]) / 0.14)
                .max(0.045);
            clock.push(clock[i] + dt);
            keys.push(Key {
                eye: [x, height[i] + 1.75, z],
                yaw: yaw[i],
                tilt: tilt[i] + 0.035,
            });
        }
        let period = clock[N];
        let time = clock[if s.opening > 0 { s.opening % N } else { 34 }];
        crate::log(&format!("tour: {:.0}m tile at {:.0},{:.0}, {:.1}m route, {:.1}s loop, min clearance {:.1}m, river {river}, {} trees",p.side,p.cx,p.cz,distance,period,min+1.75,s.trees.len()));
        Self {
            scene,
            now: Instant::now(),
            time,
            keys,
            clock,
            period,
        }
    }
    pub fn elapsed(&self) -> f64 {
        self.time
    }
    pub fn resume(&mut self, t: f64) {
        self.time = t.rem_euclid(self.period);
        self.now = Instant::now();
    }
    pub unsafe fn step(&mut self, scene: usize) {
        if scene != self.scene {
            return;
        }
        let now = Instant::now();
        self.time = (self.time
            + now
                .saturating_duration_since(self.now)
                .as_secs_f64()
                .min(0.085))
            % self.period;
        self.now = now;
        let i = self
            .clock
            .partition_point(|k| *k <= self.time)
            .saturating_sub(1)
            .min(N - 1);
        let t = (self.time - self.clock[i]) / (self.clock[i + 1] - self.clock[i]);
        let v: [Key; 4] = std::array::from_fn(|j| self.keys[id(i, j as i32 - 1)]);
        let pos = std::array::from_fn(|j| blend(v.map(|k| k.eye[j]), t));
        let yaw = blend(v.map(|k| unwrap(v[1].yaw, k.yaw)), t);
        let tilt = blend(v.map(|k| k.tilt), t);
        let cam = scene + 0x36e20;
        *(cam as *mut [f64; 3]) = pos;
        *((cam + 32) as *mut [f32; 4]) = [yaw as f32, -tilt as f32, 38., 0.];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn site() -> Plan {
        Plan {
            cx: 24.,
            cz: -20.,
            side: 256.,
            turn: 0.5,
        }
    }
    fn river() -> Survey {
        let mut s = Survey::default();
        for i in -60..61 {
            let x = i as f64 * 2.;
            s.water
                .push([x + 24., (x * 0.04).sin() * 12. - 20., 4., 2. - x * 0.01]);
        }
        s
    }
    #[test]
    fn bending_channel_gets_a_low_pass() {
        let p = site();
        let s = river();
        let f = Flight::plan(0, p, &s, &|_| 0.);
        for i in 70..121 {
            let [x, y, z] = f.keys[i].eye;
            assert!(
                ((x - 24.) * 0.04).sin().mul_add(12., -20. - z).abs() < 4.5,
                "key {i}"
            );
            assert!(y > 9. && y < 16., "key {i} elevation {y}");
        }
        assert!(f.keys[96].eye[0] > f.keys[66].eye[0]);
        assert!(f.keys.iter().any(|k| k.eye[1] > 27.));
    }
    #[test]
    fn trees_and_slopes_raise_the_path() {
        let p = site();
        let mut s = river();
        let [x, z] = path(p, &s).0[96];
        s.trees.push([x, z, 28.]);
        let terrain = |[x, z]: V| 8. + (x / 9.).sin() * 3. + (z / 3.).cos() * 2.;
        let f = Flight::plan(0, p, &s, &terrain);
        assert!(f.keys[96].eye[1] > terrain([x, z]) + 28.);
        for key in f.keys {
            let [x, y, z] = key.eye;
            assert!(y > terrain([x, z]) + 4.);
        }
    }
    #[test]
    fn wet_dry_and_tiny_routes_are_bounded_and_loop_smoothly() {
        for (side, s) in [
            (64., Survey::default()),
            (224., Survey::default()),
            (256., river()),
        ] {
            let p = Plan { side, ..site() };
            let f = Flight::plan(0, p, &s, &|_| 0.);
            assert!(f.period.is_finite() && f.period > 20.);
            let mut travel = 0.;
            for i in 0..N {
                let a = f.keys[i];
                let b = f.keys[id(i, 1)];
                let dt = f.clock[i + 1] - f.clock[i];
                let d = (a.eye[0] - b.eye[0]).hypot(a.eye[2] - b.eye[2]);
                travel += d;
                assert!(dt >= 0.044 && d / dt <= 3.90001);
                assert!((unwrap(a.yaw, b.yaw) - a.yaw).abs() / dt <= 0.24501);
                assert!((a.tilt - b.tilt).abs() / dt <= 0.14001);
                assert!(
                    (a.eye[0] - p.cx).abs() <= p.side * 0.34
                        && (a.eye[2] - p.cz).abs() <= p.side * 0.34
                );
            }
            assert!(travel > 1.2 * p.side);
        }
    }
}
