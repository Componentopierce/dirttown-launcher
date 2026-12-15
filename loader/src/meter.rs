//! Time the title loop itself. No per-frame disk writes or GPU readbacks.
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> usize;
    fn GetProcessTimes(p: usize, c: *mut u64, e: *mut u64, k: *mut u64, u: *mut u64) -> i32;
    fn GetSystemTimeAsFileTime(t: *mut u64);
}
fn age() -> f64 {
    unsafe {
        let mut v = [0u64; 4];
        let mut now = 0u64;
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut v[0],
            &mut v[1],
            &mut v[2],
            &mut v[3],
        ) == 0
        {
            return 0.;
        }
        GetSystemTimeAsFileTime(&mut now);
        now.saturating_sub(v[0]) as f64 / 1e7
    }
}
struct Clock {
    boot: f64,
    fly: f64,
    window: Instant,
    prev: Instant,
    last_report: Instant,
    deltas: Vec<f64>,
    fps: f64,
    peak: f64,
}
static METER: OnceLock<Mutex<Clock>> = OnceLock::new();
pub fn tick(air: bool) {
    let now = Instant::now();
    let mut c = METER
        .get_or_init(|| {
            let boot = age();
            crate::log(&format!("timing: first menu frame {boot:.3} s"));
            Mutex::new(Clock {
                boot,
                fly: 0.,
                window: now,
                prev: now,
                last_report: now,
                deltas: Vec::with_capacity(1024),
                fps: 0.,
                peak: 0.,
            })
        })
        .lock()
        .unwrap();
    if c.fly == 0. && air {
        c.fly = age();
        crate::log(&format!("timing: first flight {:.3} s", c.fly));
    }
    let dt = now.duration_since(c.prev).as_secs_f64();
    c.prev = now;
    if dt > 15. {
        c.window = now;
        c.deltas.clear();
        return;
    }
    if dt > 0. {
        c.deltas.push(dt * 1000.);
    }
    let span = now.duration_since(c.window).as_secs_f64();
    if span >= 1. && !c.deltas.is_empty() {
        c.fps = (c.deltas.len() as f64) / span;
        c.deltas.sort_unstable_by(f64::total_cmp);
        let n = c.deltas.len();
        let p95 = c.deltas[n * 95 / 100];
        c.peak = c.deltas[n - 1];
        if cfg!(feature = "tour_test") || c.last_report.elapsed() >= Duration::from_secs(12) {
            crate::log(&format!(
                "timing: {:.2} s {:.1} fps p95 {:.2} ms max {:.2} ms frames {n}",
                age(),
                c.fps,
                p95,
                c.peak
            ));
            c.last_report = now;
        }
        c.deltas.clear();
        c.window = now;
    }
}
pub fn summary() -> String {
    let Some(c) = METER.get().and_then(|m| m.try_lock().ok()) else {
        return String::new();
    };
    format!(
        "{:.0} FPS   /   MENU {:.1}s   /   FLIGHT {:.1}s",
        c.fps, c.boot, c.fly
    )
}
