//! Live site previews for the native title screen on 27366926. Only this
//! screen uses the menu world. No player camera, save file or level edits.
use crate::log;
#[path = "meter.rs"]
mod meter;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::*},
        mpsc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
#[path = "recipes.rs"]
mod recipes;
#[path = "tour_route.rs"]
mod route;
#[path = "tour_scene.rs"]
mod scene;
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static BACK: Mutex<Option<(String, scene::Scene)>> = Mutex::new(None);
static LOADING: AtomicBool = AtomicBool::new(false);
static FILES: Mutex<Option<scene::Scene>> = Mutex::new(None);
pub fn enabled() -> bool {
    ORIGINAL.load(Acquire) != 0
}
pub fn active() -> bool {
    LOADING.load(Acquire) && !crate::prepare::checking()
}
pub fn exists(name: &str) -> bool {
    name.starts_with("ui/")
        && FILES
            .lock()
            .ok()
            .is_some_and(|f| f.as_ref().is_some_and(|s| s.files.contains_key(name)))
}
pub unsafe fn supply(name: &str, out: *mut crate::GStr) -> bool {
    if !name.starts_with("ui/") {
        return false;
    }
    let Ok(f) = FILES.lock() else { return false };
    let Some(b) = f.as_ref().and_then(|s| s.files.get(name)) else {
        return false;
    };
    crate::GStr::assign(out, b);
    true
}
pub unsafe fn init(base: usize) {
    // Fail closed on an unrecognised game update, even with a stale Steam manifest.
    for (addr, expected) in [
        (0x903990, [65, 87, 65, 86, 65, 85]),
        (0x8ff9b0, [65, 87, 184, 40, 38, 0]),
        (0x89f8b0, [87, 86, 83, 76, 139, 137]),
        (0x903b69, [232, 66, 190, 255, 255, 72]),
        (0x903b85, [73, 139, 1, 76, 137, 76]),
    ] {
        if std::slice::from_raw_parts((base + addr) as *const u8, 6) != expected {
            log("tour: different title screen, using standard menu");
            return;
        }
    }
    if crate::STATE
        .get()
        .is_none_or(|s| s.game.join("dt_disable_tour.txt").exists())
    {
        return;
    }
    match crate::detour(base + 0x903990, frame as usize) {
        Ok(t) => {
            ORIGINAL.store(t, Release);
            log("tour: live native menu enabled")
        }
        Err(e) => log(&format!("tour: could not start {e}")),
    }
}
struct Watch {
    idx: Index,
    want: String,
    since: Instant,
    row: usize,
    shown: String,
    tried: String,
    prefetched: bool,
    waiting: Option<mpsc::Receiver<(String, Option<scene::Scene>)>>,
    ready: Option<scene::Scene>,
}
impl Default for Watch {
    fn default() -> Self {
        Self {
            idx: Index::default(),
            want: String::new(),
            since: Instant::now(),
            row: 0,
            shown: String::new(),
            tried: String::new(),
            prefetched: false,
            waiting: None,
            ready: None,
        }
    }
}
static MENU: OnceLock<Mutex<Watch>> = OnceLock::new();
fn menu() -> &'static Mutex<Watch> {
    MENU.get_or_init(|| Mutex::new(Watch::default()))
}
pub fn pause() {
    if let Ok(mut m) = menu().try_lock() {
        m.ready = None;
        m.since = Instant::now();
        m.tried.clear();
    }
}
pub fn action(code: u32) {
    LEAVING.store(true, Release);
    log(&format!("tour: title action {code}"));
    pause();
}
pub fn depart() {
    if let Ok(mut m) = menu().try_lock() {
        *m = Watch::default()
    }
}
unsafe fn filename(rows: usize, i: usize) -> Option<String> {
    if rows < 65536 || rows % 8 != 0 {
        return None;
    }
    let [p, e] = value::<[usize; 2]>(rows);
    if p < 65536 || e < p || (e - p) % 40 != 0 || (e - p) / 40 > 4096 || i >= (e - p) / 40 {
        return None;
    }
    let [s, n] = value::<[usize; 2]>(p + i * 40);
    if s < 65536 || s % 2 != 0 || n == 0 || n > 1024 {
        return None;
    }
    let path = String::from_utf16(std::slice::from_raw_parts(s as *const u16, n)).ok()?;
    let path = path.replace('\\', "/");
    (path.to_ascii_lowercase().ends_with(".toml") && !path.contains('\0')).then_some(path)
}
pub unsafe fn interest(rows: usize, state: usize) {
    let Ok(mut m) = menu().try_lock() else { return };
    let Some(i) = m.idx.which(state) else { return };
    let Some(name) = filename(rows, i) else {
        crate::log_once(
            "tour:nofile",
            &format!("tour: missing path {i}, {:?}", value::<[usize; 2]>(rows)),
        );
        return;
    };
    // Ignore an incidental hover while a Play action is queued.
    let selected = value::<i32>(state + 0x118) == i as i32;
    if COMMAND.lock().is_ok_and(|mut pending| {
        if !selected {
            return pending.is_some();
        }
        if pending
            .as_ref()
            .is_some_and(|v| matches!(v[0] as u32, 1 | 2 | 3 | 4) && m.row != i)
        {
            *pending = None;
        }
        false
    }) {
        return;
    }
    if name != m.want {
        m.want = name.clone();
        m.row = i;
        m.prefetched = false;
        m.since = Instant::now();
        m.ready = None;
        m.tried.clear();
    }
    if !m.prefetched
        && (m.shown == name || m.tried == name)
        && m.since.elapsed() >= Duration::from_millis(480)
    {
        m.prefetched = true;
        let paths = [i.checked_add(1), i.checked_sub(1)]
            .into_iter()
            .flatten()
            .filter_map(|j| filename(rows, j))
            .filter(|n| !n.contains("/data/sites/"))
            .map(PathBuf::from)
            .collect();
        recipes::nearby(paths);
    }
    if let Some(rx) = &m.waiting {
        match rx.try_recv() {
            Ok((tag, result)) => {
                m.waiting = None;
                if tag == name {
                    if result.is_none() {
                        log(&format!("tour: no supported scenery in row {}", i + 1))
                    }
                    m.ready = result;
                }
            }
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                m.waiting = None;
            }
        }
    }
    if name == m.shown || name == m.tried || m.ready.is_some() {
        return;
    }
    let selected = value::<i32>(state + 0x118) == i as i32;
    if m.since.elapsed() < Duration::from_millis(if selected { 45 } else { 285 }) {
        return;
    }
    m.tried = name.clone();
    let path = PathBuf::from(&name);
    let src = if path.is_file() {
        None
    } else {
        if !name.contains("/data/sites/") {
            return;
        }
        let Some(bytes) = packed(&name) else { return };
        Some(bytes)
    };
    let (tx, rx) = mpsc::sync_channel(1);
    if std::thread::Builder::new()
        .name("site-preview".into())
        .spawn(move || {
            let s = recipes::request(&path, src);
            let _ = tx.send((name, s));
        })
        .is_ok()
    {
        m.waiting = Some(rx)
    }
}
static FLIGHT: Mutex<Option<route::Flight>> = Mutex::new(None);
unsafe extern "system" fn progress(_: usize, _: usize) -> usize {
    1
}
// Only the renderer's title world moves to the scene worker. The register,
// input, ImGui frame and the swap chain always belong to the original thread.
struct Loaded {
    scene: usize,
    flight: Option<route::Flight>,
    data: Option<scene::Scene>,
    name: String,
    row: usize,
    start: Instant,
}
type Work = std::thread::JoinHandle<Loaded>;
static JOB: Mutex<Option<Work>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static COMMAND: Mutex<Option<[u64; 3]>> = Mutex::new(None);
struct Transition {
    tex: usize,
    device: usize,
    start: Instant,
    fade: Option<Instant>,
}
static PLATE: Mutex<Option<Transition>> = Mutex::new(None);
unsafe fn recycle() {
    if let Some(t) = PLATE.lock().unwrap().take() {
        if t.tex != 0 && t.device != 0 {
            let base = crate::STATE.get().unwrap().base;
            std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize)>(base + 0x13bff20)(
                t.device, t.tex,
            );
        }
    }
}
unsafe fn hold(scene: usize) {
    recycle();
    let (device, tex) = if scene != 0 {
        let dev = value::<usize>(value(scene));
        let texture = ((scene + 0x28198) as *mut usize).replace(0);
        (dev, texture)
    } else {
        (0, 0)
    };
    *PLATE.lock().unwrap() = Some(Transition {
        tex,
        device,
        start: Instant::now(),
        fade: None,
    });
}
pub fn backdrop() -> (usize, f32, f32, bool) {
    let t = PLATE.lock().unwrap();
    if let Some(p) = t.as_ref() {
        let t = p.start.elapsed().as_secs_f32();
        let k = p
            .fade
            .map_or(0., |f| (f.elapsed().as_secs_f32() / 0.28).min(1.));
        (p.tex, 1. - k * k * (3. - 2. * k), t, p.fade.is_none())
    } else {
        (0, 0., 0., BUSY.load(Acquire))
    }
}
pub fn stats() -> String {
    meter::summary()
}
pub unsafe fn delay(ret: *mut [u64; 3]) {
    let mut state = COMMAND.lock().unwrap();
    // A click can land between selecting a new row and its first scene build.
    // Retain Play/Continue through that gap without delaying an unsupported site.
    let starting = matches!(state.as_ref().unwrap_or(&*ret)[0] as u32, 1 | 2 | 3 | 4);
    let loading = starting
        && menu().lock().is_ok_and(|m| {
            m.want != m.shown
                && (m.ready.is_some() || m.waiting.is_some() || m.since.elapsed().as_millis() < 350)
        });
    // Both Play and Continue take their loading image from the last submitted
    // frame. Do not submit an outgoing site as the new site's loading image.
    let dissolving = starting
        && PLATE
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|p| p.fade)
            .is_some_and(|f| f.elapsed().as_secs_f32() < 0.30);
    if BUSY.load(Acquire) || loading || dissolving {
        if (*ret)[0] as u32 != 0 {
            *state = Some(*ret);
            *ret = [0; 3];
        }
    } else if let Some(v) = state.take() {
        if (*ret)[0] as u32 == 0 {
            *ret = v;
        }
    }
}
unsafe fn build(
    mut old: usize,
    device: usize,
    render: usize,
    data: scene::Scene,
    name: String,
    row: usize,
) -> Loaded {
    let base = crate::STATE.get().unwrap().base;
    let start = Instant::now();
    let plan = data.plan;
    let resume = data.resume;
    let cb = [0usize, 0, progress as usize, progress as usize];
    let load: unsafe extern "system" fn(*mut usize, usize, usize, *const usize) -> usize =
        std::mem::transmute(base + 0x8ff9b0);
    release(&mut old);
    let mut scene = 0;
    *FILES.lock().unwrap() = Some(data);
    LOADING.store(true, Release);
    load(&mut scene, device, render, cb.as_ptr());
    LOADING.store(false, Release);
    let mut data = FILES.lock().unwrap().take();
    let mut flight = None;
    if scene != 0 {
        flight = route::Flight::new(scene, plan, base, &data.as_ref().unwrap().survey);
        if let Some(r) = flight.as_mut() {
            if let Some(t) = resume {
                r.resume(t);
            }
            r.step(scene);
        }
        if menu()
            .lock()
            .is_ok_and(|m| m.want == name || m.ready.is_none())
        {
            warm(base, device, scene);
        }
        if let Some(s) = data.as_mut() {
            let [x, y, z] = value::<[f64; 3]>(scene + 0x36e20);
            let [yaw, tilt, _, _] = value::<[f32; 4]>(scene + 0x36e40);
            if let Some(t) = s.files.get_mut("ui/start.toml") {
                if let Ok(s) = std::str::from_utf8(t) {
                    if let Some((head, tail)) = s.split_once("[camera]") {
                        let hour = tail
                            .lines()
                            .find(|l| l.starts_with("hour"))
                            .unwrap_or("hour = 14");
                        let tx = x + yaw.sin() as f64 * 20.;
                        let ty = y + tilt.tan() as f64 * 20.;
                        let tz = z - yaw.cos() as f64 * 20.;
                        *t=format!("{head}[camera]\nx = {x}\ny = {y}\nz = {z}\nlook_at = [{tx},{ty},{tz}]\n{hour}\n").into_bytes();
                    }
                }
            }
        }
    }
    Loaded {
        scene,
        flight,
        data,
        name,
        row,
        start,
    }
}
unsafe fn publish(slot: *mut usize, force: bool) {
    let mut job = JOB.lock().unwrap();
    if !job.as_ref().is_some_and(|j| force || j.is_finished()) {
        return;
    }
    let Ok(result) = job.take().unwrap().join() else {
        BUSY.store(false, Release);
        return;
    };
    *slot = result.scene;
    let superseded = !force
        && menu()
            .lock()
            .is_ok_and(|m| m.want != result.name && m.ready.is_some());
    if result.scene != 0 {
        if let Some(mut data) = result.data {
            log(&format!(
                "tour: row {} ready, {} bytes, {} ms",
                result.row,
                data.files["ui/start.toml"].len(),
                result.start.elapsed().as_millis()
            ));
            *BACK.lock().unwrap() = Some((result.name.clone(), data));
        }
        *FLIGHT.lock().unwrap() = result.flight;
        if let Ok(mut m) = menu().lock() {
            m.shown = result.name;
        }
    }
    if !superseded {
        if let Some(p) = PLATE.lock().unwrap().as_mut() {
            p.fade = Some(Instant::now());
        }
    }
    BUSY.store(false, Release);
}
// Transfer ownership of the final render target exactly like hold(). Never retain
// two native title worlds. The cache owns textures and the overlay borrows one
// until its fade finishes or the next selection starts.
struct Still {
    name: String,
    sources: Vec<recipes::Stamp>,
    time: f64,
    extent: usize,
    device: usize,
    texture: usize,
}
impl Still {
    unsafe fn free(self) {
        let base = crate::STATE.get().unwrap().base;
        std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize)>(base + 0x13bff20)(
            self.device,
            self.texture,
        );
    }
}
static RECENT: Mutex<std::collections::VecDeque<Still>> =
    Mutex::new(std::collections::VecDeque::new());
static LEAVING: AtomicBool = AtomicBool::new(false);
unsafe fn clear_recent() {
    recycle();
    for t in RECENT.lock().unwrap().drain(..) {
        t.free()
    }
}
fn capacity(extent: usize) -> usize {
    let bytes = (extent >> 32)
        .saturating_mul(extent & 0xffffffff)
        .saturating_mul(8);
    if bytes == 0 {
        0
    } else {
        ((224usize << 20) / bytes).min(6)
    }
}
#[test]
fn texture_limit() {
    assert_eq!(capacity(0), 0);
    assert_eq!(capacity((1600 << 32) | 1000), 6);
    assert_eq!(capacity((3840 << 32) | 2160), 3);
    assert_eq!(capacity((8192 << 32) | 8192), 0);
}
unsafe fn change(
    slot: *mut usize,
    dev: usize,
    renderer: usize,
    mut data: scene::Scene,
    tag: String,
    row: usize,
) {
    let old = slot.replace(0);
    menu().lock().unwrap().shown.clear();
    let previous = BACK.lock().unwrap().take();
    let motion = FLIGHT.lock().unwrap().take();
    let hidden = PLATE
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|p| p.fade.is_none());
    let extent = EXTENT.load(Acquire);
    let limit = capacity(extent);
    if old != 0 && !hidden {
        hold(old);
        if data.cache_frame && limit > 0 {
            let mut cache = RECENT.lock().unwrap();
            let mut plate = PLATE.lock().unwrap();
            let p = plate.as_mut().unwrap();
            if let (Some((name, prev)), Some(flight)) = (previous, motion) {
                if p.tex != 0 && p.device != 0 {
                    if let Some(i) = cache.iter().position(|v| v.name == name) {
                        cache.remove(i).unwrap().free();
                    }
                    cache.push_back(Still {
                        name,
                        sources: prev.sources,
                        time: flight.elapsed(),
                        extent,
                        device: p.device,
                        texture: p.tex,
                    });
                    p.device = 0;
                }
            }
            // A hit becomes the only active plate. Keep its entry pinned at
            // the end of the queue until the transition is recycled.
            if let Some(i) = cache.iter().position(|v| {
                v.name == tag
                    && v.sources == data.sources
                    && v.extent == extent
                    && v.device == value::<usize>(dev)
            }) {
                let t = cache.remove(i).unwrap();
                if p.device != 0 && p.tex != 0 {
                    let base = crate::STATE.get().unwrap().base;
                    std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize)>(
                        base + 0x13bff20,
                    )(p.device, p.tex);
                }
                p.tex = t.texture;
                p.device = 0;
                data.resume = Some(t.time);
                cache.push_back(t);
                log(&format!("tour: row {row} cached frame"));
            }
            while cache.len() > limit {
                cache.pop_front().unwrap().free();
            }
        } else {
            for t in RECENT.lock().unwrap().drain(..) {
                t.free()
            }
        }
    }
    BUSY.store(true, Release);
    let handle = std::thread::Builder::new()
        .name("title-world".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || build(old, dev, renderer, data, tag, row));
    match handle {
        Ok(t) => *JOB.lock().unwrap() = Some(t),
        Err(_) => {
            *slot = old;
            recycle();
            BUSY.store(false, Release);
            log("tour: scene worker unavailable");
        }
    }
}

static FIRST: AtomicBool = AtomicBool::new(true);
unsafe extern "system" fn frame(a: usize, b: usize, c: usize, d: usize) -> usize {
    let orig: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
        std::mem::transmute(ORIGINAL.load(Acquire));
    crate::prepare::begin(crate::STATE.get().unwrap().base);
    let first = *((a + 8) as *const *mut u8);
    let slot = *((a + 0x38) as *const *mut usize);
    if *first != 0 {
        publish(slot, true);
        clear_recent();
        depart();
        *FLIGHT.lock().unwrap() = None;
        *COMMAND.lock().unwrap() = None;
        let saved = BACK.lock().unwrap().take();
        if let Some((tag, data)) = saved {
            let plan = data.plan;
            *FILES.lock().unwrap() = Some(data);
            LOADING.store(true, Release);
            let rc = orig(a, b, c, d);
            LOADING.store(false, Release);
            let restore = FILES.lock().unwrap().take();
            if *slot != 0 {
                *FLIGHT.lock().unwrap() = route::Flight::new(
                    *slot,
                    plan,
                    crate::STATE.get().unwrap().base,
                    &restore.as_ref().unwrap().survey,
                );
                menu().lock().unwrap().shown = tag.clone();
                *BACK.lock().unwrap() = restore.map(|s| (tag, s));
                log("tour: restored last site on return");
            }
            return rc;
        }
        if FIRST.swap(false, AcqRel) && *slot == 0 {
            *first = 0;
            hold(0);
            let clock: unsafe extern "system" fn() -> u64 =
                std::mem::transmute(crate::STATE.get().unwrap().base + 0x13bf2d0);
            **((a + 0x40) as *const *mut u64) = clock();
            log("tour: opening register directly");
        } else {
            return orig(a, b, c, d);
        }
    }
    publish(slot, false);
    if !BUSY.load(Acquire) {
        let fade = PLATE.lock().unwrap().as_ref().and_then(|p| p.fade);
        if fade.is_some_and(|t| t.elapsed().as_secs_f32() > 0.34) {
            recycle();
        }
        if *slot == 0
            && PLATE
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|p| p.start.elapsed().as_secs() > 5)
            && menu()
                .lock()
                .is_ok_and(|m| m.waiting.is_none() && m.ready.is_none())
        {
            recycle();
            *first = 1;
            log("tour: opening stock backdrop for unavailable site");
            return orig(a, b, c, d);
        }
        let pending = menu().try_lock().ok().and_then(|mut m| {
            let s = m.ready.take()?;
            Some((s, m.want.clone(), m.row + 1))
        });
        if let Some((mut data, tag, row)) = pending {
            if data.finish() {
                let dev = value::<usize>(a + 0x10);
                let r = value::<usize>(value(a + 0x18));
                change(slot, dev, r, data, tag, row);
            } else {
                recycle();
                log("tour: missing menu assets");
            }
        }
    }
    if *slot != 0 {
        if let Some(f) = FLIGHT.lock().unwrap().as_mut() {
            f.step(*slot)
        }
    }
    let rc = orig(a, b, c, d);
    meter::tick(*slot != 0);
    if LEAVING.swap(false, AcqRel) || rc & 255 == 0 {
        publish(slot, true);
        clear_recent();
        recipes::reset();
    }
    rc
}

fn hash(seed: u32, bytes: &[u8]) -> u32 {
    let mut c = !seed;
    for b in bytes {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0x82f63b78 & (0u32.wrapping_sub(c & 1)))
        }
    }
    !c
}
fn row_id(seed: u32, row: usize, title: &[u8]) -> u32 {
    let base = hash(seed, &(row as u32).to_le_bytes());
    let name = title
        .windows(3)
        .rposition(|s| s == b"###")
        .map(|p| &title[p..])
        .unwrap_or(title);
    hash(hash(base, name), b"##row")
}
unsafe fn value<T: Copy>(ptr: usize) -> T {
    (ptr as *const T).read_unaligned()
}
unsafe fn field(p: usize) -> Option<String> {
    let n: usize = value(p + 8);
    if n == 0 {
        return Some(String::new());
    }
    let b: usize = value(p);
    if n > 1024 || !(0x10000..0x7fff_ffff_f000).contains(&b) {
        return None;
    }
    Some(
        std::str::from_utf8(std::slice::from_raw_parts(b as *const u8, n))
            .ok()?
            .chars()
            .filter(|c| !c.is_control())
            .collect(),
    )
}
#[derive(Default)]
struct Index {
    seed: u32,
    first: usize,
    end: usize,
    ids: Vec<u32>,
    last: Option<Instant>,
}
impl Index {
    unsafe fn which(&mut self, state: usize) -> Option<usize> {
        if !(0x10000..0x7fff_ffff_e000).contains(&state) || state % 8 != 0 {
            return None;
        }
        let (first, end) = (value::<usize>(state), value::<usize>(state + 8));
        if first < 65536 || end <= first || end > 0x7fff_ffff_f000 || (end - first) % 208 != 0 {
            return None;
        }
        let n = (end - first) / 208;
        if n > 4096 {
            return None;
        }
        let selected = value::<i32>(state + 0x118) as usize;
        if selected >= n {
            return None;
        }
        let mut preview = selected;
        let io = core::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(
            crate::STATE.get()?.base + 0x17c7160,
        )();
        if io < 65536 {
            return Some(preview);
        }
        let ctx = io - 0x30;
        #[cfg(feature = "tour_test")]
        qa(state, ctx, n);
        let win = value::<usize>(ctx + 0x1628);
        let id = value::<u32>(ctx + 0x1680);
        if id != 0 && (0x10000..0x7fff_ffff_f000).contains(&win) {
            let seed = value::<u32>(win + 16);
            if self.seed != seed
                || self.first != first
                || self.end != end
                || self
                    .last
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
            {
                self.ids = (0..n)
                    .map(|i| {
                        field(first + i * 208)
                            .map(|t| row_id(seed, i, t.as_bytes()))
                            .unwrap_or(0)
                    })
                    .collect();
                self.seed = seed;
                self.first = first;
                self.end = end;
                self.last = Some(Instant::now());
            }
            if let Some(i) = self.ids.iter().position(|v| *v == id) {
                if field(first + i * 208)
                    .is_some_and(|title| row_id(seed, i, title.as_bytes()) == id)
                {
                    preview = i;
                }
            }
        }
        Some(preview)
    }
}
#[cfg(feature = "tour_test")]
unsafe fn qa(state: usize, ctx: usize, n: usize) {
    // Used only in the copy marked as an offline test game.
    static WORD: Mutex<Option<String>> = Mutex::new(None);
    let Ok(mut cache) = WORD.try_lock() else {
        return;
    };
    if !Path::new("THIS_IS_A_NET_TEST_COPY.txt").exists() {
        return;
    }
    if let Some(s) = std::fs::read_to_string("register-test.txt").ok() {
        *cache = Some(s);
        let _ = std::fs::remove_file("register-test.txt");
    }
    let Some(cmd) = cache.as_deref() else { return };
    let nums = cmd
        .split_whitespace()
        .filter_map(|p| p.parse::<f32>().ok())
        .collect::<Vec<_>>();
    if nums.len() == 1 && (nums[0] as usize) < n {
        *((state + 0x118) as *mut i32) = nums[0] as i32;
        *cache = None;
    } else if nums.len() >= 2 {
        *((ctx + 0x128) as *mut [f32; 2]) = [nums[0], nums[1]];
        if nums.len() > 2 {
            *((ctx + 0x138) as *mut f32) = nums[2];
            *cache = Some(format!("{} {}", nums[0], nums[1]));
        }
    }
}

// End a title scene in the same order as the title screen. A single GPU device
// owns the transfer pools. End the previous scene BEFORE building another one.
unsafe fn release(slot: *mut usize) {
    let p = slot.replace(0);
    if p == 0 {
        return;
    }
    let base = crate::STATE.get().unwrap().base;
    let call = |addr: usize, x: usize| {
        std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(base + addr)(x)
    };
    let device = *(p as *const usize);
    if device != 0 {
        call(0x13c0f80, *(device as *const usize));
        call(0xc1d2d0, p + 0x28060);
        call(0xcbb610, p + 0x2420);
    }
    call(0x1a9e950, p + 0x28060);
    call(0xf7cd00, p + 0x2420);
    call(0x1aa8c50, p + 8);
    std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize, usize)>(base + 0x1c0e7b0)(
        p, 0x36e80, 32,
    );
}
unsafe fn packed(path: &str) -> Option<Vec<u8>> {
    use crate::GStr;
    let mut name = std::mem::MaybeUninit::<GStr>::uninit();
    let mut out = std::mem::MaybeUninit::<GStr>::uninit();
    GStr::init(name.as_mut_ptr(), path.replace('\\', "/").as_bytes());
    GStr::init(out.as_mut_ptr(), b"");
    let ok = crate::h_read(name.as_ptr(), out.as_mut_ptr()) & 255 != 0;
    let bytes = (*out.as_ptr()).bytes();
    let result = (ok && bytes.len() <= 84 * 1024 * 1024).then(|| bytes.to_vec());
    GStr::drop_in_place(name.as_mut_ptr());
    GStr::drop_in_place(out.as_mut_ptr());
    result
}

// Build one off-screen frame on the same worker that owns the unpublished
// world. Native avatar textures and tile buffers are lazy on this build.
// These are private off-screen command buffers, never the menu swap chain.
static EXTENT: AtomicUsize = AtomicUsize::new(0);
pub fn size(w: f32, h: f32) {
    if (320.0..=8192.).contains(&w) && (200.0..=8192.).contains(&h) {
        EXTENT.store(((w.round() as usize) << 32) | h.round() as usize, Release);
    }
}
unsafe fn warm(base: usize, dev: usize, scene: usize) {
    let size = EXTENT.load(Acquire);
    let (w, h) = ((size >> 32) as u32, size as u32);
    if w == 0 || h == 0 {
        return;
    }
    let start = Instant::now();
    let gpu = value::<usize>(dev);
    let acquire: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(base + 0x13bd260);
    let submit: unsafe extern "system" fn(usize) -> u8 = std::mem::transmute(base + 0x13c0c20);
    let draw: unsafe extern "system" fn(
        *const *const usize,
        *const usize,
        *const usize,
        *const u32,
        *const u32,
        *mut u32,
        *mut u32,
    ) -> usize = std::mem::transmute(base + 0x8e7bb0);
    let cmd = acquire(gpu);
    let aux = acquire(gpu);
    if cmd == 0 || aux == 0 {
        if cmd != 0 {
            submit(cmd);
        }
        if aux != 0 {
            submit(aux);
        }
        return;
    }
    let (mut a, mut b) = (0, 0);
    let ptr = &scene as *const usize;
    let _ = draw(&ptr, &cmd, &aux, &w, &h, &mut a, &mut b);
    submit(cmd);
    submit(aux);
    if cfg!(feature = "tour_test") {
        log(&format!(
            "timing: offscreen {a}x{b}, {}ms",
            start.elapsed().as_millis()
        ));
    }
}
