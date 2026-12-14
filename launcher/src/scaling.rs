//! Local-only Steam shortcuts. No peer addresses, filenames or command strings are accepted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Open,
    Store,
}
impl Action {
    fn uri(self) -> &'static str {
        match self {
            Self::Open => "steam://run/993090",
            Self::Store => "steam://store/993090",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Open => "Opening Lossless Scaling on this PC.",
            Self::Store => "Opening the Lossless Scaling Steam page.",
        }
    }
}
#[cfg(windows)]
fn visit(action: Action) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            cwd: *const u16,
            show: i32,
        ) -> isize;
    }
    let uri: Vec<u16> = action.uri().encode_utf16().chain(Some(0)).collect();
    let null = std::ptr::null();
    unsafe { ShellExecuteW(0, null, uri.as_ptr(), null, null, 1) > 32 }
}
#[cfg(not(windows))]
fn visit(_: Action) -> bool {
    false
}
use std::sync::atomic::{AtomicU8, Ordering};
static STATUS: AtomicU8 = AtomicU8::new(0);
pub fn request(action: Action) {
    let prior = STATUS.swap(1, Ordering::AcqRel);
    if prior == 1 {
        return;
    }
    if std::thread::Builder::new()
        .name("local-display".into())
        .spawn(move || {
            let status = if !visit(action) {
                4
            } else if action == Action::Open {
                2
            } else {
                3
            };
            STATUS.store(status, Ordering::Release);
        })
        .is_err()
    {
        STATUS.store(4, Ordering::Release)
    }
}
pub fn message() -> &'static str {
    match STATUS.load(Ordering::Acquire) {
        1 => "Waiting for Steam...",
        2 => Action::Open.label(),
        3 => Action::Store.label(),
        4 => "Steam could not open. Check Steam on this PC.",
        _ => "",
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_steam_targets_only() {
        assert_eq!(Action::Open.uri(), "steam://run/993090");
        assert_eq!(Action::Store.uri(), "steam://store/993090");
        assert_eq!(message(), "");
    }
}
