//! Read-only DXGI inventory. We never create a D3D device or start another app.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Gpu {
    pub name: String,
    pub vram_mib: u64,
    pub vendor: u32,
}
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub primary: bool,
    pub owner: usize,
}
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Inventory {
    pub cards: Vec<Gpu>,
    pub screens: Vec<Screen>,
    pub ram_mib: u64,
    pub threads: usize,
    pub cpu: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum Tier {
    Quality,
    #[default]
    Balanced,
    Performance,
}
impl Tier {
    pub fn options(self) -> (&'static str, i64, bool) {
        match self {
            Self::Quality => ("high", 100, true),
            Self::Balanced => ("medium", 100, false),
            Self::Performance => ("low", 75, false),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Quality => "Quality",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
        }
    }
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct Suggestion {
    pub tier: Tier,
    pub reason: &'static str,
}
impl Inventory {
    pub fn preferred(&self) -> (usize, usize) {
        let display = self.screens.iter().position(|s| s.primary).unwrap_or(0);
        let owner = self.screens.get(display).map(|s| s.owner).unwrap_or(0);
        let card = self
            .cards
            .iter()
            .enumerate()
            .max_by_key(|(i, c)| (c.vram_mib, *i == owner))
            .map(|(i, _)| i)
            .unwrap_or(0);
        (card, display)
    }
    pub fn recommend(&self, g: usize, s: usize) -> Suggestion {
        use Tier::*;
        let pick = |tier, reason| Suggestion { tier, reason };
        let (Some(c), Some(d)) = (self.cards.get(g), self.screens.get(s)) else {
            return pick(
                Performance,
                "Incomplete hardware data. Check the settings before applying.",
            );
        };
        let pixels = u64::from(d.width) * u64::from(d.height);
        if pixels == 0 || c.vram_mib == 0 {
            return pick(
                Performance,
                "Display size or dedicated memory unavailable. Start conservatively.",
            );
        }
        if (self.ram_mib > 0 && self.ram_mib < 11000) || (self.threads > 0 && self.threads < 4) {
            return pick(
                Performance,
                "Limited system memory or CPU resources for busy sites.",
            );
        }
        if c.vram_mib < 3800 {
            return pick(
                Performance,
                "Limited dedicated VRAM. Shared memory is excluded.",
            );
        }
        let (power, mobile) = c.rating();
        if power == 0 {
            return pick(
                Performance,
                "Unrated or entry-level GPU. Test the real game before increasing detail.",
            );
        }
        if (pixels > 5_200_000 && (power < 3 || c.vram_mib < 11000))
            || (pixels > 3_800_000 && (power < 2 || c.vram_mib < 7400))
            || (pixels > 2_500_000 && c.vram_mib < 5500)
        {
            return pick(
                Performance,
                "The selected display has a high pixel count for this GPU.",
            );
        }
        if power >= 3
            && c.vram_mib >= 11000
            && !mobile
            && self.ram_mib >= 15000
            && self.threads >= 6
            && (pixels <= 5_200_000 || (power >= 4 && pixels <= 8_400_000 && c.vram_mib >= 15000))
        {
            return pick(
                Quality,
                "High-end GPU with room for native rendering and mirrors. Validate in rain.",
            );
        }
        if mobile {
            return pick(
                Balanced,
                "Laptop power limits vary. Start at native resolution with mirrors off.",
            );
        }
        pick(
            Balanced,
            "Keep native resolution and leave headroom for heavy digging.",
        )
    }
}
impl Gpu {
    // A conservative starting point, not a benchmark. Match complete model numbers.
    fn rating(&self) -> (u8, bool) {
        let n = self.name.to_ascii_uppercase();
        let mobile = n.contains("LAPTOP") || n.contains("MAX-Q") || n.contains("MOBILE");
        let digits = |prefix: &str| {
            n.split_once(prefix).and_then(|(_, r)| {
                let r = r.trim_start();
                let len = r.bytes().take_while(u8::is_ascii_digit).count();
                if len != 4 {
                    return None;
                }
                let suffix = r[len..].trim_start();
                if !suffix.is_empty()
                    && ![
                        "TI", "SUPER", "LAPTOP", "MAX-Q", "MOBILE", "GPU", "XT", "XTX", "GRE", "M",
                        "S ", "SERIES", "GB", "8GB", "12GB", "16GB", "24GB", "32GB", "6GB",
                    ]
                    .iter()
                    .any(|s| suffix.starts_with(s))
                {
                    return None;
                }
                r[..len].parse::<u16>().ok()
            })
        };
        let score = match self.vendor {
            0x10de if n.contains("GEFORCE") || n.starts_with("RTX ") || n.starts_with("GTX ") => {
                match digits("RTX").or_else(|| digits("GTX")).unwrap_or(0) {
                    5090 | 5080 | 4090 => 4,
                    5070 if n.contains("TI") => 3,
                    4080 | 3090 => 3,
                    5070 | 5060 | 4070 | 4060 | 3080 | 3070 | 3060 | 2080 => 2,
                    5050 | 4050 | 3050 | 2070 | 2060 | 1660 | 1080 | 1070 => 1,
                    _ => 0,
                }
            }
            0x1002 if n.contains("RADEON") => match digits("RX").unwrap_or(0) {
                9070 | 7900 | 6950 | 6900 => 3,
                9060 | 7800 | 7700 | 7600 | 6800 | 6750 | 6700 | 6650 | 6600 => 2,
                5700 | 5600 | 5500 | 6500 => 1,
                _ => 0,
            },
            0x8086
                if n.contains("ARC")
                    && ["A770", "A750", "A580", "B570", "B580"]
                        .iter()
                        .any(|k| n.contains(k)) =>
            {
                2
            }
            _ => 0,
        };
        (score, mobile)
    }
}
#[cfg(not(windows))]
pub fn detect() -> Inventory {
    Inventory::default()
}
#[cfg(windows)]
pub fn detect() -> Inventory {
    use std::{
        mem::{size_of, zeroed},
        ptr::null_mut,
    };
    use winapi::{
        shared::dxgi::*,
        um::{sysinfoapi::*, wingdi::DEVMODEW, winuser::*},
        Interface,
    };
    let mut info = Inventory::default();
    info.threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(0);
    info.cpu = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .and_then(|key| key.get_value::<String, _>("ProcessorNameString"))
        .unwrap_or_default()
        .trim()
        .to_owned();
    // DXGI returns one owned reference per successful enumeration. No pointers escape.
    unsafe {
        let mut mem: MEMORYSTATUSEX = zeroed();
        mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            info.ram_mib = mem.ullTotalPhys >> 20;
        }
        let mut factory: *mut IDXGIFactory1 = null_mut();
        if CreateDXGIFactory1(&IDXGIFactory1::uuidof(), &mut factory as *mut _ as *mut _) < 0
            || factory.is_null()
        {
            return info;
        }
        for i in 0..32 {
            let mut card = null_mut();
            if (*factory).EnumAdapters1(i, &mut card) < 0 || card.is_null() {
                break;
            }
            let mut desc: DXGI_ADAPTER_DESC1 = zeroed();
            if (*card).GetDesc1(&mut desc) >= 0
                && desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE | DXGI_ADAPTER_FLAG_REMOTE) == 0
                && desc.VendorId != 0x1414
            {
                let end = desc
                    .Description
                    .iter()
                    .position(|x| *x == 0)
                    .unwrap_or(desc.Description.len());
                let gpu = Gpu {
                    name: String::from_utf16_lossy(&desc.Description[..end])
                        .trim()
                        .to_owned(),
                    vendor: desc.VendorId,
                    vram_mib: (desc.DedicatedVideoMemory as u64) >> 20,
                };
                let owner = info.cards.len();
                info.cards.push(gpu);
                for j in 0..32 {
                    let mut output = null_mut();
                    if (*card).EnumOutputs(j, &mut output) < 0 || output.is_null() {
                        break;
                    }
                    let mut d: DXGI_OUTPUT_DESC = zeroed();
                    let ok = (*output).GetDesc(&mut d) >= 0;
                    (*output).Release();
                    if !ok || d.AttachedToDesktop == 0 {
                        continue;
                    }
                    let mut mode: DEVMODEW = zeroed();
                    mode.dmSize = size_of::<DEVMODEW>() as u16;
                    if EnumDisplaySettingsW(d.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
                        == 0
                        || mode.dmPelsWidth == 0
                        || mode.dmPelsHeight == 0
                    {
                        continue;
                    }
                    let hz = if mode.dmDisplayFrequency > 1 {
                        mode.dmDisplayFrequency
                    } else {
                        0
                    };
                    info.screens.push(Screen {
                        width: mode.dmPelsWidth,
                        height: mode.dmPelsHeight,
                        hz,
                        primary: d.DesktopCoordinates.left == 0 && d.DesktopCoordinates.top == 0,
                        owner,
                    });
                }
            }
            (*card).Release();
        }
        (*factory).Release();
    }
    info
}
#[cfg(test)]
mod tests {
    use super::*;
    use Tier::*;
    fn pc(name: &str, vendor: u32, gb: u64, w: u32, h: u32) -> Inventory {
        Inventory {
            cards: vec![Gpu {
                name: name.to_owned(),
                vendor,
                vram_mib: gb * 1024,
            }],
            screens: vec![Screen {
                width: w,
                height: h,
                hz: 120,
                owner: 0,
                primary: true,
            }],
            ram_mib: 32 * 1024,
            threads: 12,
            cpu: String::new(),
        }
    }
    #[test]
    fn geforce_50_desktop_and_laptop() {
        for (n, gb, expected) in [
            ("5050", 8, Balanced),
            ("5060", 8, Balanced),
            ("5060 Ti", 16, Balanced),
            ("5070", 12, Balanced),
            ("5070 Ti", 12, Quality),
            ("5080", 16, Quality),
            ("5090", 32, Quality),
        ] {
            let name = format!("NVIDIA GeForce RTX {n}");
            let d = pc(&name, 0x10de, gb, 2560, 1440);
            assert_eq!(d.recommend(0, 0).tier, expected, "{name}");
            let laptop = pc(&format!("{name} Laptop GPU"), 0x10de, gb, 2560, 1440);
            assert_eq!(laptop.recommend(0, 0).tier, Balanced);
        }
        assert_eq!(
            pc("GeForce RTX 5050", 0x10de, 8, 3840, 2160)
                .recommend(0, 0)
                .tier,
            Performance
        );
        assert_eq!(
            pc("GeForce RTX 5090", 0x10de, 32, 3840, 2160)
                .recommend(0, 0)
                .tier,
            Quality
        );
    }
    #[test]
    fn prior_gpus_and_vendors() {
        for (name, vendor, gb, w, h, tier) in [
            ("NVIDIA GeForce RTX 3080", 0x10de, 10, 3440, 1440, Balanced),
            ("NVIDIA GeForce RTX 4090", 0x10de, 24, 3840, 2160, Quality),
            (
                "NVIDIA GeForce GTX 1060",
                0x10de,
                3,
                1920,
                1080,
                Performance,
            ),
            ("NVIDIA GeForce RTX 2060", 0x10de, 6, 1920, 1080, Balanced),
            ("AMD Radeon RX 5700 XT", 0x1002, 8, 1920, 1080, Balanced),
            ("AMD Radeon RX 5700 XT", 0x1002, 8, 3440, 1440, Performance),
            ("AMD Radeon RX 7900 XTX", 0x1002, 24, 2560, 1440, Quality),
            (
                "Intel(R) Arc(TM) B580 Graphics",
                0x8086,
                12,
                2560,
                1440,
                Balanced,
            ),
            ("Intel UHD", 0x8086, 0, 1920, 1080, Performance),
            (
                "NVIDIA RTX 5000 Ada Generation",
                0x10de,
                32,
                2560,
                1440,
                Performance,
            ),
            (
                "NVIDIA RTX PRO 5000 Blackwell",
                0x10de,
                48,
                1440,
                900,
                Performance,
            ),
            ("GeForce RTX 50900", 0x10de, 32, 1920, 1080, Performance),
            ("GeForce RTX 5090", 0x1002, 32, 1920, 1080, Performance),
            ("Unknown adapter", 0x9999, 16, 1920, 1080, Performance),
        ] {
            assert_eq!(
                pc(name, vendor, gb, w, h).recommend(0, 0).tier,
                tier,
                "{name}"
            );
        }
    }
    #[test]
    fn hybrid_and_fallbacks() {
        let mut h = pc("Intel UHD", 0x8086, 0, 1920, 1080);
        h.cards.push(Gpu {
            name: "GeForce RTX 5050 Laptop GPU".into(),
            vendor: 0x10de,
            vram_mib: 8192,
        });
        h.screens.insert(
            0,
            Screen {
                width: 3840,
                height: 2160,
                hz: 60,
                owner: 1,
                primary: false,
            },
        );
        assert_eq!(h.preferred(), (1, 1));
        assert_eq!(h.recommend(1, 1).tier, Balanced);
        assert_eq!(h.recommend(1, 0).tier, Performance);
        h.ram_mib = 7900;
        assert_eq!(h.recommend(1, 1).tier, Performance);
        assert_eq!(Inventory::default().recommend(0, 0).tier, Performance);
        assert_eq!(h.recommend(47, 45).tier, Performance);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FrameMode {
    #[default]
    Auto,
    Full,
    Light,
    Triple,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct FramePlan {
    pub multiplier: u8,
    pub flow: u8,
    pub hz: u32,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct FrameAdvice {
    pub recommended: Option<FramePlan>,
    pub reason: &'static str,
    pub full: Option<FramePlan>,
    pub light: Option<FramePlan>,
    pub triple: Option<FramePlan>,
}
impl FrameAdvice {
    pub fn resolve(&self, mode: FrameMode) -> Option<FramePlan> {
        match mode {
            FrameMode::Auto => self.recommended,
            FrameMode::Full => self.full,
            FrameMode::Light => self.light,
            FrameMode::Triple => self.triple,
        }
    }
}
impl Inventory {
    // FPS is optional user input from a busy scene with frame generation turned off.
    // This is an initial recommendation. We cannot measure spare GPU time from DXGI inventory.
    pub fn frames(&self, g: usize, s: usize, tier: Tier, fps: u32) -> FrameAdvice {
        let mut a = FrameAdvice {
            recommended: None,
            reason: "Check the GPU, display and refresh rate first.",
            full: None,
            light: None,
            triple: None,
        };
        let (Some(c), Some(d)) = (self.cards.get(g), self.screens.get(s)) else {
            return a;
        };
        let hz = d.hz;
        if hz < 30 || d.width == 0 || d.height == 0 || c.vram_mib == 0 {
            return a;
        }
        let (power, mobile) = c.rating();
        if fps > 0 && fps < 30 {
            a.reason="Stabilize the game at 30 FPS or more first. Generated frames cannot fix simulation stalls.";
            return a;
        }
        if fps.saturating_mul(2) > hz {
            a.reason = "Doubling this base rate would exceed the selected display refresh rate.";
            return a;
        }
        if power == 0 || c.vram_mib < 3800 {
            a.reason = "Limited or unrecognized graphics hardware. Test native rendering first.";
            return a;
        }
        let pixels = u64::from(d.width) * u64::from(d.height);
        let plan = |multiplier, flow| FramePlan {
            multiplier,
            flow,
            hz,
        };
        a.full = Some(plan(2, 100));
        a.light = Some(plan(2, if pixels > 5_200_000 { 50 } else { 75 }));
        if tier == Tier::Performance
            || self.recommend(g, s).tier == Tier::Performance
            || c.vram_mib < 5500
            || power < 2
            || self.threads < 4
            || self.ram_mib < 11000
        {
            a.reason =
                "Leave GPU time for the game. Try a manual setting only with spare GPU capacity.";
            return a;
        }
        if hz < 75 && fps == 0 {
            a.reason = "At this refresh rate check your base FPS before choosing 2×.";
            return a;
        }
        let full_ok = !mobile
            && ((pixels <= 2_500_000)
                || (pixels <= 5_200_000 && c.vram_mib >= 9600)
                || (pixels <= 8_400_000 && power >= 4 && c.vram_mib >= 22000));
        a.recommended = if full_ok { a.full } else { a.light };
        a.reason = if fps == 0 {
            "Try only if the game holds at least 30 FPS with spare GPU capacity. Enter your base FPS to refine this."
        } else if fps < 40 {
            "Near the lower limit. Check for artifacts and input lag during digging."
        } else if full_ok {
            "Full motion detail. Check responsiveness on a busy site."
        } else {
            "Reduced motion estimation cost. Check fast movement for artifacts."
        };
        if !mobile
            && power >= 3
            && c.vram_mib >= 11000
            && hz >= 144
            && fps >= 40
            && fps.saturating_mul(3) <= hz
            && pixels <= 5_200_000
        {
            a.triple = Some(plan(3, 100));
        }
        a
    }
}
#[cfg(test)]
mod frame_tests {
    use super::*;
    fn pc(name: &str, gb: u64, w: u32, h: u32, hz: u32) -> Inventory {
        Inventory {
            cards: vec![Gpu {
                name: format!("NVIDIA GeForce RTX {name}"),
                vendor: 0x10de,
                vram_mib: 1024 * gb,
            }],
            screens: vec![Screen {
                width: w,
                height: h,
                hz,
                primary: true,
                owner: 0,
            }],
            threads: 12,
            ram_mib: 32000,
            ..Default::default()
        }
    }
    #[test]
    fn no_unsafe_auto_selection() {
        let p = pc("3080", 10, 3440, 1440, 120);
        let check = |fps| p.frames(0, 0, Tier::Balanced, fps);
        assert_eq!(check(0).recommended.unwrap().flow, 100);
        assert_eq!(check(30).recommended.unwrap().multiplier, 2);
        for fps in [1, 24, 29, 61, 120, u32::MAX] {
            assert!(check(fps).recommended.is_none() && check(fps).full.is_none());
        }
        assert!(p.frames(0, 0, Tier::Performance, 45).recommended.is_none());
        assert!(p.frames(0, 1, Tier::Balanced, 45).recommended.is_none());
        assert!(Inventory::default()
            .frames(0, 0, Tier::Quality, 0)
            .full
            .is_none());
        assert!(pc("5080", 16, 2560, 1440, 60)
            .frames(0, 0, Tier::Quality, 0)
            .recommended
            .is_none());
    }
    #[test]
    fn flow_and_high_refresh_requirements() {
        for (model, gb, w, h, expected) in [
            ("5050", 8, 1920, 1080, None),
            ("5060", 8, 2560, 1440, Some(75)),
            ("5080", 16, 3840, 2160, Some(50)),
            ("5090", 32, 3840, 2160, Some(100)),
            ("5090 Laptop GPU", 24, 2560, 1440, Some(75)),
        ] {
            let a = pc(model, gb, w, h, 165).frames(0, 0, Tier::Balanced, 45);
            assert_eq!(a.recommended.map(|p| p.flow), expected);
            assert!(a.triple.is_none());
        }
        let pc = pc("5080", 16, 2560, 1440, 165);
        for fps in [0, 30, 39, 56, 80] {
            assert!(pc.frames(0, 0, Tier::Quality, fps).triple.is_none());
        }
        let plan = pc.frames(0, 0, Tier::Quality, 55);
        assert_eq!(plan.resolve(FrameMode::Auto).unwrap().multiplier, 2);
        assert_eq!(plan.resolve(FrameMode::Triple).unwrap().multiplier, 3);
    }
}
