//! Build 27366926 already computes and retains one data stamp per process.
//! Ask its own synchronized initializer to run while the title is drawing.
//! We never supply, serialize, compare or modify any multiplayer stamp.
use std::{
    cell::Cell,
    sync::{Mutex, OnceLock},
    thread::JoinHandle,
    time::Instant,
};
thread_local! {static CHECKING:Cell<bool>=const{Cell::new(false)};}
pub fn checking() -> bool {
    CHECKING.get()
}
static WORK: OnceLock<Mutex<Option<JoinHandle<()>>>> = OnceLock::new();
const INITIALIZER: usize = 0x89e0b0;
pub unsafe fn begin(base: usize) {
    WORK.get_or_init(|| {
        let current = crate::build() == crate::BUILD_PUBLIC5;
        let address = base + if current { 0x8f8630 } else { INITIALIZER };
        // Refuse another executable, even if its manifest was left in place.
        let prefix = if current { [86, 83, 72, 131, 236, 56, 15, 182, 5, 35, 210, 121, 1] } else { [
            0x56u8, 0x53, 0x48, 0x83, 0xec, 0x38, 0x0f, 0xb6, 0x05, 0x23, 0xea, 0x6e, 0x01,
        ] };
        if std::slice::from_raw_parts(address as *const u8, prefix.len()) != prefix {
            crate::log("studio: native preparation unavailable, keeping normal hosting");
            return Mutex::new(None);
        }
        let job = std::thread::Builder::new()
            .name("site-data".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let t = Instant::now();
                CHECKING.set(true);
                crate::log("studio: preparing local game data");
                let init: unsafe extern "system" fn() -> u64 = std::mem::transmute(address);
                let _ = init();
                CHECKING.set(false);
                crate::log(&format!(
                    "studio: local game data ready after {} ms",
                    t.elapsed().as_millis()
                ));
            });
        if job.is_err() {
            crate::log("studio: could not schedule data preparation")
        }
        Mutex::new(job.ok())
    });
}
pub fn loading() -> bool {
    let Some(worker) = WORK.get() else {
        return false;
    };
    let mut slot = worker.lock().unwrap();
    if slot.as_ref().is_some_and(|w| !w.is_finished()) {
        return true;
    }
    if let Some(done) = slot.take() {
        let _ = done.join();
    }
    false
}
