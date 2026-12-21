//! The launcher's window: a sidebar (Home, Library, Packs, Problems, Settings) and one page beside it.
//! 2026-12-06: it looks like the game's own start menu: cream paper cards and yellow job tickets on a dark ground, ink
//! text, ink-outlined buttons, red pen marks, and the game's fonts (Roboto, Courier Prime) and logo, read at start from
//! the player's own data.pack (the launcher carries none of the game's files; without them it falls back to
//! Bahnschrift, then egui's own font, and a drawn logo).
//! Long jobs (hashing the pack, import, export) run on a worker thread; the window shows their progress.

mod dispatch;
mod feedback;
use crate::core::*;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

pub struct Opts {
    pub game: Option<PathBuf>,
    pub page: Option<String>,
    pub pick: Option<String>,
    pub pack: Option<PathBuf>,
    pub shot: Option<PathBuf>,
    /// --view yaw,pitch,zoom: the 3D view held still at that angle (degrees), for pictures
    pub view: Option<Vec<f32>>,
    /// the first start after a self-update: fetch and set up the release's base pack when it is not installed (1.4.2)
    pub after_update: bool,
}

// The game's start menu, as colours. The old names stay so every page takes them: CARD is paper, CREAM the ink text
// on it, AMBER the accent text (a dark mustard that reads on paper), YELLOW the logo and ticket yellow.
const BG: Color32 = Color32::from_rgb(0x26, 0x2e, 0x22); // dark grass behind the paper, as the game's menu scene
const SIDE: Color32 = Color32::from_rgb(0x1e, 0x1a, 0x14); // ink-brown board for the sidebar
const SIDE_TEXT: Color32 = Color32::from_rgb(0xf0, 0xe7, 0xd0);
const SIDE_MUTED: Color32 = Color32::from_rgb(0xa8, 0x9c, 0x82);
const CARD: Color32 = Color32::from_rgb(0xf0, 0xe7, 0xd0); // cream paper
const CARD_HI: Color32 = Color32::from_rgb(0xe4, 0xd8, 0xbb); // a field on the paper
const TICKET: Color32 = Color32::from_rgb(0xf4, 0xe4, 0xa2); // the yellow job ticket
const LINE: Color32 = Color32::from_rgb(0xc7, 0xb9, 0x97); // the paper's ruled lines
const CREAM: Color32 = Color32::from_rgb(0x2a, 0x23, 0x18); // ink: the text on paper
const MUTED: Color32 = Color32::from_rgb(0x74, 0x68, 0x52);
const RED: Color32 = Color32::from_rgb(0xb3, 0x3a, 0x2b); // red pen
const AMBER: Color32 = Color32::from_rgb(0x9a, 0x62, 0x08);
const YELLOW: Color32 = Color32::from_rgb(0xf2, 0xc0, 0x24);
const GREEN: Color32 = Color32::from_rgb(0x3d, 0x76, 0x2c);
const INK: Color32 = Color32::from_rgb(0x2a, 0x23, 0x18);
const BOLD: &str = "bold"; // Roboto Bold: headings, buttons, the site-register look

struct SidebarLink {
    label: &'static str,
    tooltip: &'static str,
    url: &'static str,
    icon: &'static [u8],
    width: f32,
}

const SIDEBAR_LINKS: [SidebarLink; 3] = [
    SidebarLink {
        label: "Crew",
        tooltip: "MrNiceGuy Mods Discord",
        url: "https://discord.gg/5VGJ7zu8WS",
        icon: include_bytes!("icons/discord.png"),
        width: 54.0,
    },
    SidebarLink {
        label: "Game",
        tooltip: "Join the Dirt Town Discord",
        url: "https://discord.gg/dirttown",
        icon: include_bytes!("icons/discord.png"),
        width: 55.0,
    },
    SidebarLink {
        label: "Steam",
        tooltip: "Buy Dirt Town on Steam",
        url: "https://store.steampowered.com/app/5275590/Dirt_Town/",
        icon: include_bytes!("icons/steam.png"),
        width: 56.0,
    },
];

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Crew,
    Start,
    Home,
    Library,
    Workshop,
    Maps,
    Controls,
    Packs,
    Problems,
    Servers,
    Settings,
    Help,
    Notes,
}

struct Loaded {
    health: crate::guard::Health,
    workshop: crate::workshop::Inventory,
    tools_missing: bool,
    #[cfg(feature = "spawner-studio")]
    studio_pending: bool,
    state: GameState,
    mods: Vec<ModEntry>,
    last: Option<LastStart>,
    /// what each mod needs from other mods (deps.rs), worked out with the list
    deps: std::collections::BTreeMap<String, Vec<crate::deps::Need>>,
    /// what the start's tidy-up did (core::tidy_dropped: mods the new release dropped, after an UPDATE)
    tidied: Option<String>,
    /// build 27290801 and later (1.5.18): game mods (format 2) still in <game>\mods, which the game no longer loads
    native_here: Vec<String>,
    /// the data home and the game mods in its mods folder
    home_mods: Option<(PathBuf, Vec<GameMod>)>,
    /// a release base pack's mods are installed (1.5.25: Packs > IMPORT A PACK counts, not only a file beside the launcher)
    base_installed: bool,
    hidden_grader: bool,
}
struct Job {
    title: String,
    progress: Arc<Progress>,
    rx: Receiver<Res<String>>,
}
#[derive(PartialEq)]
enum Confirm {
    Workshop(crate::switches::Action),
    None,
    RemoveMod(String),
    /// Problems, REMOVE LEFTOVER MODS: mods from older releases that the one beside the launcher no longer has
    Leftovers(Vec<String>),
    /// FIX MY INSTALL: what it will change, shown before anything happens, and for each game mod to move (1.5.18)
    /// whether the player ticked it
    Fix(FixPlan, Vec<bool>),
    /// a mod .zip (1.5.12): its file, the mods it holds, and for each one already installed whether to replace it
    ZipMods(PathBuf, Vec<ZipMod>, Vec<bool>),
    Restore,
    /// switching this mod off leaves these on without files they need: (mod, files)
    TurnOff(String, Vec<(String, Vec<String>)>),
}

struct App {
    desk: dispatch::Desk,
    game: Option<PathBuf>,
    persist: bool,
    cfg: Config,
    page: Page,
    data: Option<Loaded>,
    loading: Option<Receiver<Loaded>>,
    job: Option<Job>,
    toast: (String, bool),
    /// a dirttown.exe of this game with no window, or not responding (crash 1882): the Start page offers to end it
    stuck: crate::stuck::Watch,
    /// when the status line's "running" message was last checked against the live processes
    running_toast_look: Option<std::time::Instant>,
    picked: Option<String>,
    search: String,
    // packs
    pack_path: Option<PathBuf>,
    pack: Option<Res<PackManifest>>,
    pack_pick: BTreeSet<String>,
    allow_plugins: bool,
    export_pick: Option<BTreeSet<String>>,
    export_name: String,
    with_game_files: bool,
    confirm: Confirm,
    purge: bool,
    game_text: String,
    // pictures for the README
    shot: Option<PathBuf>,
    frames: u32,
    shot_asked: bool,
    // servers (2026-11-29)
    srv_addr: String,
    srv_list: Vec<(String, crate::servers::ServerInfo)>,
    srv_note: String,
    // what "Find through Steam" found (2026-12-04: the demo and the full game may both be there)
    found: Vec<Found>,
    // the easy start page (2026-12-06): packs that came with the launcher, read once
    bundled: Vec<(PathBuf, Res<PackManifest>)>,
    // the game's logo, read from its data.pack at start (None: a drawn banner stands in)
    logo: Option<egui::TextureHandle>,
    sidebar_icons: [Option<egui::TextureHandle>; SIDEBAR_LINKS.len()],
    // each mod's preview.png, read once when its row is first shown (None: it has none)
    previews: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    // the live 3D view (2026-12-06): one model at a time, read on a worker thread
    renderer: crate::viewer::Renderer,
    orbit: crate::viewer::Orbit,
    view_fixed: bool,
    model_key: String,
    model: Option<Res<Arc<crate::viewer::Model>>>,
    model_rx: Option<Receiver<(String, Res<crate::viewer::Model>)>>,
    meshes: std::collections::HashMap<String, Vec<(String, PathBuf, Option<([f32; 3], [f32; 3])>)>>,
    mesh_pick: (String, usize),
    photo: bool,
    // the Maps page (2026-12-06)
    maps: Option<MapsData>,
    maps_rx: Option<Receiver<MapsData>>,
    map_machine: Option<String>,
    map_site: Option<String>,
    map_spot: (f64, f64, f64),
    map_spot_for: String,
    map_search: String,
    // the Controls page
    sheet: usize,
    // the self-updater (2026-12-06): the latest release when it offers something, LATER pressed, a running update
    update: Option<crate::updater::Release>,
    update_rx: Option<Receiver<Res<crate::updater::Release>>>,
    update_later: bool,
    /// 1.5.25: a base pack the player downloaded by hand (game folder, Downloads), and the base pack is nowhere
    found_base: Option<PathBuf>,
    base_gone: bool,
    auto_update_checked: bool,
    auto_update_retry_at: Option<std::time::Instant>,
    /// the News box (1.5.21): the last news read, a read running, when to read again, MORE pressed
    news: Option<Vec<crate::news::Line>>,
    news_rx: Option<Receiver<Option<String>>>,
    news_at: Option<std::time::Instant>,
    news_more: bool,
    /// the Release notes page (1.5.22): the versions shown open; None until the page first shows (then the newest)
    notes_open: Option<BTreeSet<String>>,
    auto_setup_attempted: bool,
    auto_setup_retry_at: Option<std::time::Instant>,
    launcher_path: Option<PathBuf>,
    report_comparison: Option<(PathBuf, String)>,
    /// FIX MY INSTALL (1.5.13): the check's plan, filled by its job; the "Ready for online" summary and stamp, filled
    /// by the fix or by MAKE MY STAMP
    fix_slot: Arc<std::sync::Mutex<Option<Res<FixPlan>>>>,
    ready_slot: Arc<std::sync::Mutex<Option<(PathBuf, (String, String))>>>,
    ready: Option<(PathBuf, String, String)>,
    keep_own_on: bool,
    host_stamp: String,
    stamp_result: Option<String>,
    workshop_filter: String,
    workshop_issues: bool,
    workshop_rx: Option<Receiver<(crate::workshop::Inventory,crate::guard::Health)>>,
    /// what dirttown.log said about the game's own data stamp, read when the card first shows after a refresh
    game_stamps: Option<(PathBuf, GameStamps)>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    restart: Arc<std::sync::atomic::AtomicBool>,
    /// show this version's notes once on the Start page (an update happened since the last start)
    whats_new: bool,
    /// frames counted for the DT_LAUNCHER_CLICKS test switch
    click_frame: u32,
    /// the exe's icon frames put on the window (1.5.22), once
    icon_set: bool,
    /// the after-update step waits for the first refresh (the sideloader put right first), then runs once
    continue_update: bool,
    after_update: bool,
}

struct MapsData {
    on: Vec<String>,
    machines: Vec<crate::spawns::Machine>,
    sites: Vec<crate::spawns::Site>,
    spawns: Vec<crate::spawns::Spawn>,
}

/// DT_LAUNCHER_SHOT_ZOOM for a picture run, 1 without it.
fn shot_zoom() -> f32 {
    std::env::var("DT_LAUNCHER_SHOT_ZOOM").ok().and_then(|z| z.parse::<f32>().ok()).filter(|z| (0.5..=3.0).contains(z)).unwrap_or(1.0)
}
pub fn run(o: Opts) -> Res<()> {
    let cfg = load_config();
    let persist = o.game.is_none();
    // --game, else the saved folder, else what Steam has (the full game before the demo)
    let game = o.game.clone().or_else(|| default_game(&cfg).ok().flatten().map(|x| x.0));
    let game_for_resume=game.clone().filter(|_|o.shot.is_none());
    let page = match o.page.as_deref() {
        Some("library") => Page::Library,
        Some("workshop") => Page::Workshop,
        Some("maps") => Page::Maps,
        Some("controls") => Page::Controls,
        Some("packs") => Page::Packs,
        Some("problems") => Page::Problems,
        Some("settings") => Page::Settings,
        Some("help") => Page::Help,
        Some("notes") => Page::Notes,
        Some("servers") => Page::Servers,
        Some("home") => Page::Home,
        Some("crew") => Page::Crew,
        _ if o.pack.is_some() => Page::Packs,
        _ => Page::Start,
    };
    let view = o.view.clone();
    let sheet = if page == Page::Controls { o.pick.as_deref().and_then(|p| crate::controls::SHEETS.iter().position(|s| s.id == p)).unwrap_or(0) } else { 0 };
    let map_machine = if page == Page::Maps { o.pick.clone() } else { None };
    let mut app = App {
        game_text: game.as_ref().map(|g| g.display().to_string()).unwrap_or_default(),
        desk: dispatch::Desk::new(), game, persist, cfg, page, data: None, loading: None, job: None, toast: (String::new(), false), stuck: Default::default(), running_toast_look: None, picked: o.pick, search: String::new(),
        pack_path: None, pack: None, pack_pick: BTreeSet::new(), allow_plugins: false, export_pick: None, export_name: "My Dirt Town mods".to_string(),
        with_game_files: false, confirm: Confirm::None, purge: false, shot: o.shot, frames: 0, shot_asked: false,
        srv_addr: String::new(), srv_list: Vec::new(), srv_note: String::new(), found: find_games(),
        bundled: bundled_packs().into_iter().map(|p| { let m = read_pack(&p); (p, m) }).collect(),
        logo: None,
        sidebar_icons: Default::default(),
        previews: std::collections::HashMap::new(),
        renderer: Default::default(),
        orbit: match &view {
            Some(v) => crate::viewer::Orbit { yaw: v.first().copied().unwrap_or(45.0).to_radians(), pitch: v.get(1).copied().unwrap_or(22.0).to_radians(), zoom: v.get(2).copied().unwrap_or(1.0), spin: false },
            None => Default::default(),
        },
        view_fixed: view.is_some(),
        model_key: String::new(),
        model: None,
        model_rx: None,
        meshes: std::collections::HashMap::new(),
        mesh_pick: (String::new(), 0),
        photo: false,
        maps: None,
        maps_rx: None,
        map_machine,
        map_site: None,
        map_spot: (0.0, 0.0, 0.0),
        map_spot_for: String::new(),
        map_search: String::new(),
        sheet,
        update: None,
        update_rx: None,
        update_later: false,
        found_base: None,
        base_gone: false,
        auto_update_checked: false,
        auto_update_retry_at: None,
        news: None,
        news_rx: None,
        news_at: None,
        news_more: false,
        notes_open: None,
        auto_setup_attempted: false,
        auto_setup_retry_at: None,
        launcher_path: std::env::current_exe().ok(),
        report_comparison: None,
        fix_slot: Arc::default(),
        ready_slot: Arc::default(),
        ready: None,
        keep_own_on: false,
        host_stamp: String::new(),
        stamp_result: None, workshop_filter: String::new(), workshop_issues: false, workshop_rx: None,
        game_stamps: None,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        restart: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        whats_new: false,
        click_frame: 0,
        icon_set: false,
        continue_update: std::env::var_os("DT_FINISH_MOD_UPDATE").is_some_and(|v| game_for_resume.as_ref().is_some_and(|p|p.as_os_str()==v)),
        after_update: o.after_update,
    };
    // what's new: shown once after an update; a first install only remembers the version
    let me = env!("CARGO_PKG_VERSION");
    if app.cfg.seen_version != me && app.shot.is_none() {
        // an update from a launcher before 1.3.6 has no seen_version yet, but has saved its game folder
        app.whats_new = !app.cfg.seen_version.is_empty() || !app.cfg.game.is_empty();
        if !app.whats_new && app.persist {
            app.cfg.seen_version = me.to_string();
            if let Err(e) = save_config_checked(&app.cfg) { app.toast = (e, true); }
        }
    }
    if std::env::var_os("DT_LAUNCHER_SHOW_NEW").is_some() {
        app.whats_new = true; // test switch for pictures
    }
    app.check_for_updates();
    app.refresh();
    if let Some(p) = o.pack {
        // a mod .zip opened with the launcher (or dropped on its exe) shows what it adds, 1.5.12
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            app.open_zip(p);
        } else {
            app.open_pack(p);
        }
    }
    let mut viewport = egui::ViewportBuilder::default().with_title("Dirt Town Launcher").with_inner_size([1180.0, 760.0]).with_min_inner_size([940.0, 600.0]).with_drag_and_drop(true);
    // the window's title-bar and taskbar icon, the same badge as the exe's (1.5.8)
    if let Some(img) = png_image(include_bytes!("../icons/launcher_256.png")) {
        viewport = viewport.with_icon(egui::IconData { rgba: img.as_raw().to_vec(), width: img.width() as u32, height: img.height() as u32 });
    }
    if app.shot.is_some() {
        // a picture run (--shot) is a test: its window stays off the screen, takes no focus and shows no taskbar button
        viewport = viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
        // test switches for pictures (1.5.21): DT_LAUNCHER_SHOT_SIZE=940x600 is the window in the launcher's points, and
        // DT_LAUNCHER_SHOT_ZOOM=1.5 draws it as at 150% display scaling (the same points, 1.5 times the pixels)
        let zoom = shot_zoom();
        if let Some((w, h)) = std::env::var("DT_LAUNCHER_SHOT_SIZE").ok().and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?)))) {
            viewport = viewport.with_inner_size([w * zoom, h * zoom]).with_min_inner_size([w * zoom, h * zoom]);
        }
    }
    // a depth buffer for the 3D view; 4x multisampling smooths its edges
    let native = eframe::NativeOptions { viewport, depth_buffer: 24, multisampling: 4, ..Default::default() };
    let font_game = app.game.clone().or_else(|| app.found.first().map(|f| f.path.clone()));
    eframe::run_native("Dirt Town Launcher", native, Box::new(move |cc| {
        let mut app = app;
        app.logo = style(&cc.egui_ctx, font_game.as_deref());
        if app.shot.is_some() {
            cc.egui_ctx.set_zoom_factor(shot_zoom());
        }
        app.sidebar_icons = SIDEBAR_LINKS.map(|link| {
            png_image(link.icon).map(|image| cc.egui_ctx.load_texture(link.label, image, egui::TextureOptions::LINEAR))
        });
        Ok(Box::new(app))
    })).map_err(|x| format!("the window could not be opened: {x}"))
}

/// The window's title-bar and taskbar icons from the exe's own icon (1.5.22): Windows picks the frame drawn for each
/// size (the hand-made 16 px one in the title bar) instead of shrinking the 256 px badge. The badge set with
/// `with_icon` stays as the fallback when this fails.
#[cfg(windows)]
fn exe_icon_on_window(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON, SM_CXSMICON, WM_SETICON,
    };
    let Ok(h) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(w) = h.as_raw() else { return };
    let hwnd = w.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let px = GetSystemMetrics(metric);
            // the icon winresource puts in the exe has the id 1
            let icon = LoadImageW(module, 1 as _, IMAGE_ICON, px, px, LR_DEFAULTCOLOR);
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, which as usize, icon as isize);
            }
        }
    }
}
#[cfg(not(windows))]
fn exe_icon_on_window(_frame: &eframe::Frame) {}

/// The game's look. Fonts and the logo come out of the player's own data.pack (`game`); without it, Bahnschrift
/// (every Windows 10/11 has it) stands in, then egui's own font. Returns the logo as a texture, if the game had one.
fn style(ctx: &egui::Context, game: Option<&std::path::Path>) -> Option<egui::TextureHandle> {
    let from_game = |name: &str| game.and_then(|g| read_game_file(g, name).ok());
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let bahn = || std::fs::read(windir.join("Fonts").join("bahnschrift.ttf")).ok();
    let mut fonts = egui::FontDefinitions::default();
    let mut put = |key: &str, bytes: Option<Vec<u8>>, family: egui::FontFamily| {
        if let Some(b) = bytes {
            fonts.font_data.insert(key.into(), egui::FontData::from_owned(b));
            fonts.families.entry(family).or_default().insert(0, key.into());
        }
    };
    let body = from_game("fonts/Roboto-Medium.ttf").or_else(bahn);
    let bold = from_game("fonts/Roboto-Bold.ttf").or_else(bahn);
    put("body", body, egui::FontFamily::Proportional);
    put("mono", from_game("fonts/CourierPrime-Bold.ttf"), egui::FontFamily::Monospace);
    // the bold family falls back to the body fonts, so a missing Roboto Bold never leaves it empty
    let mut bold_chain: Vec<String> = Vec::new();
    if let Some(b) = bold {
        fonts.font_data.insert("bold".into(), egui::FontData::from_owned(b));
        bold_chain.push("bold".into());
    }
    bold_chain.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(egui::FontFamily::Name(BOLD.into()), bold_chain);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.faint_bg_color = CARD_HI;
    v.extreme_bg_color = Color32::from_rgb(0xfb, 0xf6, 0xe8); // a text box: whiter paper
    v.code_bg_color = CARD_HI;
    v.override_text_color = Some(CREAM);
    v.selection.bg_fill = TICKET;
    v.selection.stroke = Stroke::new(1.5_f32, INK);
    v.hyperlink_color = RED;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.rounding = Rounding::same(2.0); // the game's boxes are square-cornered
        w.fg_stroke = Stroke::new(1.5_f32, INK);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.noninteractive.bg_fill = CARD;
    // buttons: paper with an ink outline, as the game's CLOSE / SETTINGS / QUIT
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.6_f32, INK);
    v.widgets.hovered.bg_fill = TICKET;
    v.widgets.hovered.weak_bg_fill = TICKET;
    v.widgets.hovered.bg_stroke = Stroke::new(2.0_f32, INK);
    v.widgets.hovered.expansion = 0.0;
    v.widgets.active.bg_fill = Color32::from_rgb(0xe8, 0xd2, 0x7c);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0xe8, 0xd2, 0x7c);
    v.widgets.active.bg_stroke = Stroke::new(2.0_f32, INK);
    v.window_rounding = Rounding::same(3.0);
    v.window_stroke = Stroke::new(1.5_f32, INK);
    v.window_shadow = egui::epaint::Shadow { offset: Vec2::new(4.0, 6.0), blur: 14.0, spread: 0.0, color: Color32::from_black_alpha(110) };
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(10.0, 8.0);
    s.spacing.button_padding = Vec2::new(14.0, 7.0);
    for (ts, f) in s.text_styles.iter_mut() {
        *f = match ts {
            egui::TextStyle::Heading => egui::FontId::new(26.0, egui::FontFamily::Name(BOLD.into())),
            egui::TextStyle::Button => egui::FontId::new(15.0, egui::FontFamily::Name(BOLD.into())),
            egui::TextStyle::Small => egui::FontId::new(12.5, egui::FontFamily::Proportional),
            egui::TextStyle::Monospace => egui::FontId::new(14.0, egui::FontFamily::Monospace),
            _ => egui::FontId::new(15.0, egui::FontFamily::Proportional),
        };
    }
    ctx.set_style(s);

    // the game's own logo (the yellow banner), when its data.pack has it
    let png = from_game("ui/logo.png")?;
    let dec = png::Decoder::new(std::io::Cursor::new(png));
    let mut dec = dec;
    dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        png::ColorType::GrayscaleAlpha => buf[..w * h * 2].chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => return None,
    };
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    Some(ctx.load_texture("logo", img, egui::TextureOptions::LINEAR))
}

/// A PNG file as an egui image (RGB, RGBA, grey or palette; 8 or 16 bit). None if it is not a PNG it can read or is
/// larger than 4096 px a side.
fn png_image(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0u8; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0 || h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        png::ColorType::GrayscaleAlpha => buf[..w * h * 2].chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        _ => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

fn sidebar_links(ui: &mut egui::Ui, icons: &[Option<egui::TextureHandle>; SIDEBAR_LINKS.len()]) {
    let spacing = ui.spacing_mut();
    spacing.item_spacing.x = 5.0;
    spacing.icon_spacing = 4.0;
    spacing.button_padding = Vec2::new(3.0, 0.0);
    for (link, icon) in SIDEBAR_LINKS.iter().zip(icons) {
        let label = bold(link.label, 10.0).color(SIDE_TEXT);
        let button = match icon {
            Some(icon) => egui::Button::image_and_text((icon.id(), Vec2::splat(12.0)), label),
            None => egui::Button::new(label),
        };
        let response = ui.add_sized(
            Vec2::new(link.width, 20.0),
            button.small().fill(Color32::from_rgb(0x2d, 0x26, 0x1a))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x66, 0x59, 0x47)))
                .rounding(Rounding::same(2.0)),
        ).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(link.tooltip);
        if response.hovered() || response.has_focus() {
            ui.painter().rect_stroke(response.rect, Rounding::same(2.0), Stroke::new(1.0_f32, YELLOW));
        }
        if response.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link.url));
        }
    }
}

/// The report COPY REPORT puts on the clipboard (1.3.6; also `DirtTownLauncher report`): versions, build and branch,
/// the mods, the problems and the sideloader log's last 40 lines, with the Windows user's folder and the Steam account
/// ids taken out.
pub fn report_for(game: &std::path::Path) -> String {
    let st = game_state(game);
    let mods = list_mods(game);
    let mut t = String::new();
    t.push_str(&format!("Dirt Town launcher {} / sideloader {SIDELOADER_VERSION}
", env!("CARGO_PKG_VERSION")));
    t.push_str(&format!("game: {}
", st.files_line()));
    t.push_str(&format!("steam build {} branch {}
", st.steam_build.map_or("?".to_string(), |b| b.to_string()), st.steam_beta.clone().unwrap_or_else(|| "public".to_string())));
    t.push_str(&format!("{}
", st.summary()));
    let on: Vec<&str> = mods.iter().filter(|m| m.on).map(|m| m.id.as_str()).collect();
    let off: Vec<&str> = mods.iter().filter(|m| !m.on).map(|m| m.id.as_str()).collect();
    t.push_str(&format!("mods on ({}): {}
", on.len(), on.join(", ")));
    t.push_str(&format!("mods off ({}): {}
", off.len(), off.join(", ")));
    let mut probs = preflight(game, &st, &mods);
    if let Some(l) = last_start(game) {
        for i in &l.issue {
            probs.push((i.mod_id.clone(), format!("at the last start: {}", i.text)));
        }
    }
    t.push_str(&format!("problems ({}):
", probs.len()));
    for (who, p) in probs {
        t.push_str(&format!("  {}: {p}
", if who.is_empty() { "game" } else { &who }));
    }
    if let Ok(log) = std::fs::read_to_string(game.join("dirttown_loader.log")) {
        let lines: Vec<&str> = log.lines().collect();
        t.push_str("sideloader log, last lines:
");
        for l in &lines[lines.len().saturating_sub(40)..] {
            t.push_str(&format!("  {l}
"));
        }
    }
    for h in crate::spawns::homes(game) {
        if let Some(acct) = h.file_name().map(|x| x.to_string_lossy().to_string()).filter(|a| a.len() > 4) {
            t = t.replace(&acct, "<account>");
        }
    }
    // the full game's real account folder, also when this is a test copy
    if let Some(a) = std::env::var_os("APPDATA") {
        for d in std::fs::read_dir(std::path::PathBuf::from(a).join("Dirt Town")).into_iter().flatten().flatten() {
            let n = d.file_name().to_string_lossy().to_string();
            if n.len() > 4 && n.chars().all(|c| c.is_ascii_digit()) {
                t = t.replace(&n, "<account>");
            }
        }
    }
    scrub(&t)
}

/// The data home the beeper file goes in: the one with the newest settings.machine.toml.
fn beeper_home(game: &std::path::Path) -> Option<std::path::PathBuf> {
    crate::spawns::homes_all(game).into_iter()
        .max_by_key(|h| std::fs::metadata(h.join("settings.machine.toml")).and_then(|m| m.modified()).ok())
}

// The base pack still ships the empty grader card. The library hides it, but
// setup must account for it only when the matching card is actually on disk.
fn missing_pack_entry(
    set: &[(PathBuf, PackManifest)],
    installed: &BTreeSet<String>,
    hidden_grader: bool,
) -> bool {
    set.iter().flat_map(|(_, pack)| &pack.mods).any(|entry| {
        if installed.contains(&entry.id) {
            return false;
        }
        let placeholder = hidden_grader
            && entry.id == "grader120m"
            && matches!(entry.files.as_slice(), [card] if card.path == "mod.toml"
                && card.size == 267 && card.sha256 == crate::equipment_020::EMPTY_GRADER_CARD);
        !placeholder
    })
}

/// Whether the start page sets mods up by itself: a fresh install, a public Tools-only install (1.5.4), or (1.5.7) an
/// install of the official mods when a newer official pack is out, so one exe keeps everything current. A game with
/// only someone's own mods is left alone.
fn auto_setup_applies(installed: &[&str], tools_only: bool, release_pack: bool) -> bool {
    installed.is_empty() || tools_only || (release_pack && installed.contains(&"dt_tools"))
}

/// The release a pack comes from ("v1.5.7-packs") is newer than the installed Tools version.
fn pack_is_newer(pack_tag: &str, installed: Option<(u32, u32, u32)>) -> bool {
    match (crate::updater::parse_version(pack_tag), installed) {
        (Some(p), Some(i)) => p > i,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(test)]
#[test]
fn only_newer_packs_go_in_by_themselves() {
    assert!(pack_is_newer("v1.5.7-packs", Some((1, 5, 4))));
    assert!(!pack_is_newer("v1.5.4-packs", Some((1, 5, 7))));
    assert!(!pack_is_newer("v1.5.7-packs", Some((1, 5, 7))));
    assert!(pack_is_newer("v1.5.7-packs", None));
}

#[cfg(test)]
#[test]
fn auto_setup_follows_official_releases_only() {
    assert!(auto_setup_applies(&[], false, false));
    assert!(auto_setup_applies(&["dt_tools", "responsive_ground"], true, false));
    assert!(auto_setup_applies(&["bobblehead", "dt_tools", "granite_bend"], false, true));
    assert!(!auto_setup_applies(&["bobblehead", "dt_tools", "granite_bend"], false, false));
    assert!(!auto_setup_applies(&["my_own_mod"], false, true));
}

#[cfg(test)]
#[test]
fn bundled_notes_cover_the_current_version() {
    let version = env!("CARGO_PKG_VERSION");
    assert!(crate::notes::bundled(version).is_some_and(|v| v.bullet_count() > 0));
    let me = crate::updater::parse_version(version).unwrap();
    assert_eq!(crate::notes::bundled_upto(me).first().map(|v| v.version.as_str()), Some(version));
}

/// Personal bits out of a report: the Windows user's folder becomes %USERPROFILE%, the user name <user>, a 17-digit
/// Steam id <steamid>.
fn scrub(t: &str) -> String {
    let mut t = t.to_string();
    if let Some(home) = std::env::var_os("USERPROFILE").map(|h| h.to_string_lossy().to_string()).filter(|h| h.len() > 3) {
        for v in [home.clone(), home.replace('\\', "/")] {
            let low = t.to_lowercase();
            let mut out = String::new();
            let mut i = 0;
            let lv = v.to_lowercase();
            while let Some(k) = low[i..].find(&lv) {
                out.push_str(&t[i..i + k]);
                out.push_str("%USERPROFILE%");
                i += k + lv.len();
            }
            out.push_str(&t[i..]);
            t = out;
        }
    }
    if let Some(u) = std::env::var_os("USERNAME").map(|u| u.to_string_lossy().to_string()).filter(|u| u.len() > 2) {
        t = t.replace(&u, "<user>");
    }
    // 17-digit Steam ids (7656...)
    let b = t.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_digit()) {
            let mut j = i;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            if j - i == 17 && t[i..].starts_with("7656") {
                out.push_str("<steamid>");
                i = j;
                continue;
            }
            out.push_str(&t[i..j]);
            i = j;
            continue;
        }
        let ch = t[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// PLAY THIS MAP (1.3.6): the sideloader's start switch (`dt_autostart.toml` beside the exe, read once at the start
/// screen, then renamed .used) picks the map's row as if clicked: continue (action 3) when the map has a save, else
/// a new game (action 1). Then the game is started as PLAY does.
pub fn play_map(game: &std::path::Path, site: &str, spawns: &[crate::spawns::Spawn]) -> Res<String> {
    play_map_with(game, site, spawns, true)
}
/// `start`: false only for tests (`map-play --dry`): the start file is written, the game is not started.
pub fn play_map_with(game: &std::path::Path, site: &str, spawns: &[crate::spawns::Spawn], start: bool) -> Res<String> {
    let st = game_state(game);
    // any sideloader since 2026-12-04 reads the start switch, an older release's too
    if matches!(st.sideloader, Sideloader::Missing) || !st.stock() {
        return Err("PLAY THIS MAP needs the mods set up (Start page). Until then, start the game and pick the map in its site list.".into());
    }
    let custom = site.starts_with(crate::spawns::CUSTOM);
    let has_rows = spawns.iter().any(|s| s.site == site);
    // the row the game lists: a custom map with added machines is our copy; without, the player's own
    let row = if custom && has_rows { crate::spawns::custom_out_id(site) } else { site.rsplit('/').next().unwrap_or(site).to_string() };
    let save_names = if custom && !has_rows { vec![format!("player-{row}.save"), format!("{row}.save")] } else { vec![format!("{row}.save")] };
    let saved = crate::spawns::homes(game).iter().any(|h| save_names.iter().any(|n| h.join("saves").join(n).is_file()));
    let action = if saved { 3 } else { 1 };
    std::fs::write(game.join("dt_autostart.toml"), format!("# PLAY THIS MAP (the launcher's Maps page): read once by the sideloader at the start screen\nsite = \"{row}\"\nwait_frames = 60\naction = {action}\n"))
        .map_err(|x| format!("writing dt_autostart.toml: {x}"))?;
    if !start {
        return Ok(format!("dt_autostart.toml written: site {row}, action {action}"));
    }
    let r = play(game);
    if r.is_err() {
        let _ = std::fs::remove_file(game.join("dt_autostart.toml"));
    }
    r.map(|s| format!("{s}; it opens on the map ({})", if saved { "continuing your save" } else { "a new game" }))
}

/// The 3D view's paint: the machine's own colours where its config gives them.
fn paint_of(look: Option<([f32; 3], [f32; 3])>) -> crate::viewer::Paint {
    match look {
        Some((paint, trim)) => crate::viewer::Paint { paint, trim },
        None => Default::default(),
    }
}

/// Bold text, the game's headings and buttons.
/// The messages that say the game is running: they hold only while it does (App::expire_running_toast).
fn is_running_message(text: &str) -> bool {
    text.starts_with("Dirt Town is already running") || text.starts_with("Dirt Town is running.")
}
fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(BOLD.into())).size(size)
}
/// Typewriter text, the game's small print (Courier Prime).
fn type_(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(egui::FontFamily::Monospace).size(size)
}

fn workshop_status(m: &crate::workshop::Mod) -> (&'static str, Color32) {
    match (m.pending, m.enabled) {
        (_, Some(false)) => ("OFF", MUTED),
        (true, _) => ("PENDING", MUTED),
        _ if m.shadowed => ("LOCAL", MUTED),
        (_, None) => ("CHECK", MUTED),
        _ if !m.issues.is_empty() => ("CHECK", RED),
        _ => ("ON", GREEN),
    }
}

fn workshop_link(ui:&mut egui::Ui,id:u64){
    ui.hyperlink_to(format!("Steam #{id}"),format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"));
}

fn chip_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_string(), egui::FontId::new(12.0, egui::FontFamily::Monospace), INK).size().x) + 14.0 + ui.spacing().item_spacing.x
}
fn chip(ui: &mut egui::Ui, text: &str, fg: Color32) -> egui::Response {
    egui::Frame::none().stroke(Stroke::new(1.3_f32, fg)).rounding(Rounding::same(1.0)).inner_margin(egui::Margin::symmetric(6.0, 1.0))
        .show(ui, |ui| ui.label(type_(text, 12.0).color(fg))).response.interact(egui::Sense::hover())
}
/// The News box (1.5.21): news.md as a note on the paper, text only (nothing in it is opened or followed). Long news
/// shows its first lines and MORE.
fn news_card(ui: &mut egui::Ui, news: &Option<Vec<crate::news::Line>>, more: &mut bool) {
    use crate::news::Line;
    let Some(lines) = news else { return };
    const FIRST: usize = 6;
    let long = lines.iter().filter(|l| **l != Line::Gap).count() > FIRST + 1;
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(bold("NEWS", 18.0).color(INK));
            ui.add_space(4.0);
            chip(ui, "FROM GITHUB", RED);
        });
        ui.add_space(4.0);
        let mut shown = 0;
        for l in lines {
            if long && !*more && shown >= FIRST {
                break;
            }
            match l {
                Line::Head(t) => {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(bold(t, 17.0).color(INK)).wrap().selectable(false));
                }
                Line::Date(t) => {
                    ui.add(egui::Label::new(type_(t, 12.5).color(MUTED)).wrap().selectable(false));
                }
                Line::Bullet(t) => {
                    ui.add(egui::Label::new(RichText::new(format!("\u{2022}  {t}")).size(14.0).color(INK)).wrap().selectable(false));
                }
                Line::Text(t) => {
                    ui.add(egui::Label::new(RichText::new(t).size(14.0).color(INK)).wrap().selectable(false));
                }
                Line::Gap => {
                    ui.add_space(6.0);
                    continue;
                }
            }
            shown += 1;
        }
        if long {
            ui.add_space(6.0);
            if ui.button(if *more { "LESS" } else { "MORE" }).clicked() {
                *more = !*more;
            }
        }
    });
    ui.add_space(16.0);
}
/// A version's heading on the Release notes page (1.5.22): the number in bold, its date in typewriter, THIS LAUNCHER
/// in red pen. `open` None: the heading of the open card, over a ruled ink line. Some: a line of the earlier versions'
/// register, clickable, with a + or - and, while closed, a one-line taste of what is in it.
fn notes_head(ui: &mut egui::Ui, v: &crate::notes::Version, mine: bool, open: Option<bool>) -> egui::Response {
    let w = ui.available_width();
    let big = open.is_none();
    let h = if big { 32.0 } else if open == Some(false) { 42.0 } else { 28.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), if big { egui::Sense::hover() } else { egui::Sense::click() });
    let resp = if big { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) };
    let p = ui.painter();
    if !big {
        if resp.hovered() {
            p.rect_filled(rect.expand2(Vec2::new(6.0, 0.0)), Rounding::same(2.0), CARD_HI);
        }
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, LINE));
    }
    let cy = rect.top() + 13.0;
    let x = rect.left() + if big { 0.0 } else { 22.0 };
    let num = p.text(egui::pos2(x, cy), egui::Align2::LEFT_CENTER, &v.version, egui::FontId::new(if big { 22.0 } else { 17.0 }, egui::FontFamily::Name(BOLD.into())), INK);
    let mut right = num.right() + 12.0;
    if !v.date.is_empty() {
        let d = p.text(egui::pos2(right, cy + 1.0), egui::Align2::LEFT_CENTER, v.date.to_uppercase(), egui::FontId::new(12.5, egui::FontFamily::Monospace), MUTED);
        right = d.right() + 12.0;
    }
    if mine {
        let g = p.layout_no_wrap("THIS LAUNCHER".into(), egui::FontId::new(12.0, egui::FontFamily::Monospace), RED);
        let r = egui::Rect::from_min_size(egui::pos2(right, cy - g.size().y / 2.0 - 1.0), g.size() + Vec2::new(12.0, 2.0));
        p.rect_stroke(r, Rounding::same(1.0), Stroke::new(1.3_f32, RED));
        p.galley(r.min + Vec2::new(6.0, 1.0), g, RED);
    }
    match open {
        None => {
            let n = v.bullet_count();
            p.text(egui::pos2(rect.right(), cy), egui::Align2::RIGHT_CENTER, format!("{n} CHANGE{}", if n == 1 { "" } else { "S" }), egui::FontId::new(12.5, egui::FontFamily::Monospace), MUTED);
            p.line_segment([egui::pos2(rect.left(), rect.bottom() - 4.0), egui::pos2(rect.right(), rect.bottom() - 4.0)], Stroke::new(2.0_f32, INK));
        }
        Some(o) => {
            // a + or - box at the left, in ink
            let b = egui::Rect::from_center_size(egui::pos2(rect.left() + 7.0, cy), Vec2::splat(12.0));
            p.rect_stroke(b, Rounding::same(1.0), Stroke::new(1.3_f32, INK));
            p.line_segment([b.center() - Vec2::new(3.5, 0.0), b.center() + Vec2::new(3.5, 0.0)], Stroke::new(1.5_f32, INK));
            if !o {
                p.line_segment([b.center() - Vec2::new(0.0, 3.5), b.center() + Vec2::new(0.0, 3.5)], Stroke::new(1.5_f32, INK));
                // what is in it: the bold leads, or the first bullets
                let mut taste: Vec<String> = Vec::new();
                for g in &v.groups {
                    for bl in &g.bullets {
                        let lead = crate::notes::spans(&bl.text).into_iter().find_map(|s| match s { crate::notes::Span::Bold(b) => Some(b), _ => None });
                        let t = lead.unwrap_or_else(|| plain_text(&bl.text));
                        taste.push(t.trim().trim_end_matches([':', ',']).to_string());
                    }
                }
                let mut job = egui::text::LayoutJob::single_section(taste.join("  \u{00b7}  "), egui::TextFormat::simple(egui::FontId::proportional(13.0), MUTED));
                job.wrap = egui::text::TextWrapping { max_width: (rect.right() - x).max(40.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
                let g = p.layout_job(job);
                p.galley(egui::pos2(x, cy + 11.0), g, MUTED);
            }
            let n = v.bullet_count();
            p.text(egui::pos2(rect.right(), cy), egui::Align2::RIGHT_CENTER, format!("{n} CHANGE{}", if n == 1 { "" } else { "S" }), egui::FontId::new(12.0, egui::FontFamily::Monospace), MUTED);
        }
    }
    resp
}

/// A bullet's text with the markers taken out.
fn plain_text(t: &str) -> String {
    crate::notes::spans(t).into_iter().map(|s| match s {
        crate::notes::Span::Plain(x) | crate::notes::Span::Bold(x) | crate::notes::Span::Key(x) => x,
    }).collect()
}

/// A version's notes (1.5.22, compact): each group under a small amber heading, one line per bullet with a hanging
/// indent, and a bullet's details run together on one muted line under it.
fn notes_body(ui: &mut egui::Ui, v: &crate::notes::Version) {
    for (i, g) in v.groups.iter().enumerate() {
        if !g.title.is_empty() {
            ui.add_space(if i == 0 { 2.0 } else { 8.0 });
            ui.label(type_(g.title.to_uppercase(), 12.0).color(AMBER));
        }
        for b in &g.bullets {
            note_line(ui, false, &b.text);
            if !b.sub.is_empty() {
                note_line(ui, true, &b.sub.join("  \u{00b7}  "));
            }
        }
    }
}

/// One bullet (or a bullet's details): a small ink dot, then the text with a hanging indent, **bold** leads in bold,
/// `keys` as flat key caps. Details have no dot, a smaller muted text, and sit under the bullet's text.
fn note_line(ui: &mut egui::Ui, sub: bool, text: &str) {
    use crate::notes::Span;
    let w = ui.available_width();
    let gap = 14.0;
    let size = if sub { 12.5 } else { 14.0 };
    let colour = if sub { MUTED } else { INK };
    let mut job = egui::text::LayoutJob::default();
    let mut keys: Vec<u32> = Vec::new();
    for s in crate::notes::spans(text) {
        match s {
            Span::Plain(t) => job.append(&t, 0.0, egui::TextFormat::simple(egui::FontId::proportional(size), colour)),
            Span::Bold(t) => job.append(&t, 0.0, egui::TextFormat::simple(egui::FontId::new(size, egui::FontFamily::Name(BOLD.into())), colour)),
            Span::Key(t) => {
                keys.push(job.sections.len() as u32);
                // no-break spaces, so a key cap is never split over two lines
                job.append(&format!("\u{a0}{}\u{a0}", t.replace(' ', "\u{a0}")), 0.0, egui::TextFormat::simple(egui::FontId::monospace(size - 1.5), INK));
            }
        }
    }
    job.wrap.max_width = (w - gap).max(80.0);
    let galley = ui.fonts(|f| f.layout_job(job));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, galley.size().y + 1.0), egui::Sense::hover());
    let p = ui.painter();
    if !sub {
        let first = galley.rows.first().map(|r| r.rect.height()).unwrap_or(size);
        p.circle_filled(egui::pos2(rect.left() + 4.0, rect.top() + first / 2.0), 2.2, INK);
    }
    let origin = egui::pos2(rect.left() + gap, rect.top());
    for row in &galley.rows {
        let mut run: Option<(u32, f32, f32)> = None;
        let mut caps: Vec<(f32, f32)> = Vec::new();
        for gl in &row.glyphs {
            let k = keys.contains(&gl.section_index).then_some(gl.section_index);
            match (run, k) {
                (Some((s, a, _)), Some(k)) if s == k => run = Some((s, a, gl.pos.x + gl.size.x)),
                _ => {
                    if let Some((_, a, b)) = run.take() {
                        caps.push((a, b));
                    }
                    if let Some(k) = k {
                        run = Some((k, gl.pos.x, gl.pos.x + gl.size.x));
                    }
                }
            }
        }
        if let Some((_, a, b)) = run {
            caps.push((a, b));
        }
        for (a, b) in caps {
            let r = egui::Rect::from_min_max(egui::pos2(origin.x + a, origin.y + row.rect.top() + 1.0), egui::pos2(origin.x + b, origin.y + row.rect.bottom() - 1.0));
            p.rect(r, Rounding::same(2.0), CARD_HI, Stroke::new(1.0_f32, LINE));
        }
    }
    p.galley(origin, galley, INK);
}

/// A sheet of paper with a soft shadow, as the game's register and tickets.
fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    paper(ui, CARD, add)
}
fn paper<R>(ui: &mut egui::Ui, fill: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    sheet(ui, fill, fill == TICKET, add)
}
/// The sheet itself (2026-12-06, "like the game, buffed up"): the shadow, the paper, a faint graph-paper grid, two
/// strips of tape at the top corners, and on a ticket a steel binder clip, all drawn under the content.
fn sheet<R>(ui: &mut egui::Ui, fill: Color32, clip: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let under = ui.painter().add(egui::Shape::Noop);
    let r = egui::Frame::none().inner_margin(egui::Margin { left: 22.0, right: 22.0, top: if clip { 26.0 } else { 20.0 }, bottom: 20.0 }).show(ui, add);
    let rect = r.response.rect;
    let mut shapes = vec![
        egui::epaint::Shadow { offset: Vec2::new(4.0, 7.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(110) }.as_shape(rect, Rounding::same(2.0)).into(),
        egui::Shape::rect_filled(rect, Rounding::same(2.0), fill),
    ];
    // the grid: a light line every 14 px, a slightly stronger one every 5th, as the game's notes
    let strong_grid = if fill == TICKET { Color32::from_rgba_premultiplied(29,22,4,36) } else { Color32::from_rgba_premultiplied(11,18,25,40) };
    let grid = if fill == TICKET { Color32::from_rgba_premultiplied(0x10, 0x0c, 0x02, 14) } else { Color32::from_rgba_premultiplied(0x06, 0x10, 0x14, 16) };
    let mut k = 0;
    let mut y = rect.top() + 14.0;
    while y < rect.bottom() - 2.0 {
        let s = if k % 5 == 4 { Stroke::new(1.0_f32, strong_grid) } else { Stroke::new(1.0_f32, grid) };
        shapes.push(egui::Shape::line_segment([egui::pos2(rect.left() + 1.0, y), egui::pos2(rect.right() - 1.0, y)], s));
        y += 14.0;
        k += 1;
    }
    let mut x = rect.left() + 14.0;
    k = 0;
    while x < rect.right() - 2.0 {
        let s = if k % 5 == 4 { Stroke::new(1.0_f32, strong_grid) } else { Stroke::new(1.0_f32, grid) };
        shapes.push(egui::Shape::line_segment([egui::pos2(x, rect.top() + 1.0), egui::pos2(x, rect.bottom() - 1.0)], s));
        x += 14.0;
        k += 1;
    }
    // a thin darker edge, as cut paper
    shapes.push(egui::Shape::rect_stroke(rect, Rounding::same(2.0), Stroke::new(1.0_f32, Color32::from_black_alpha(40))));
    ui.painter().set(under, egui::Shape::Vec(shapes));
    // on top of the paper, outside the content: tape strips or the clip
    let p = ui.painter();
    if clip {
        let c = egui::pos2(rect.center().x, rect.top() + 2.0);
        p.rect(egui::Rect::from_center_size(c, Vec2::new(150.0, 22.0)), Rounding::same(5.0), Color32::from_rgb(0x8f, 0x96, 0x9c), Stroke::new(1.0_f32, Color32::from_rgb(0x4e, 0x55, 0x5b)));
        p.rect_filled(egui::Rect::from_center_size(c + Vec2::new(0.0, -3.0), Vec2::new(120.0, 5.0)), Rounding::same(2.0), Color32::from_rgb(0x5e, 0x65, 0x6b));
    } else {
        let tape = Color32::from_rgba_unmultiplied(0xe8, 0xdc, 0xb0, 200);
        for (corner, tilt) in [(rect.left_top() + Vec2::new(10.0, 2.0), -1.0f32), (rect.right_top() + Vec2::new(-10.0, 2.0), 1.0)] {
            let (w, h) = (64.0, 18.0);
            let a = tilt * 0.55; // radians, the strip lies across the corner
            let (s, co) = a.sin_cos();
            let pts: Vec<egui::Pos2> = [(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)].iter()
                .map(|(x, y)| corner + Vec2::new(x * co - y * s, x * s + y * co)).collect();
            p.add(egui::Shape::convex_polygon(pts, tape, Stroke::new(1.0_f32, Color32::from_black_alpha(25))));
        }
    }
    r.inner
}

/// A page title on a yellow banner, as the game's logo: a slanted strip, ink letters with a cream shadow.
fn banner_title(ui: &mut egui::Ui, text: &str) {
    let font = egui::FontId::new(30.0, egui::FontFamily::Name(BOLD.into()));
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), INK);
    let size = Vec2::new(galley.size().x + 48.0, 50.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    let pts = vec![rect.left_top() + Vec2::new(10.0, 4.0), rect.right_top() + Vec2::new(-4.0, 0.0), rect.right_bottom() + Vec2::new(-12.0, -2.0), rect.left_bottom() + Vec2::new(0.0, -6.0)];
    p.add(egui::Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::new(4.0, 5.0)).collect(), Color32::from_black_alpha(90), Stroke::NONE));
    p.add(egui::Shape::convex_polygon(pts, YELLOW, Stroke::new(2.0_f32, INK)));
    let at = egui::pos2(rect.left() + 24.0, rect.center().y - 2.0);
    p.text(at + Vec2::new(2.0, 2.0), egui::Align2::LEFT_CENTER, text, font.clone(), CARD);
    p.text(at, egui::Align2::LEFT_CENTER, text, font, INK);
}

/// The scene behind the paper: sky over a grass field with a line of low-poly trees, as the game's menu.
fn scene(ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter();
    let horizon = rect.top() + rect.height() * 0.34;
    let mut mesh = egui::Mesh::default();
    let mut quad = |a: egui::Pos2, b: egui::Pos2, top: Color32, bottom: Color32| {
        let i = mesh.vertices.len() as u32;
        for (pos, c) in [(a, top), (egui::pos2(b.x, a.y), top), (b, bottom), (egui::pos2(a.x, b.y), bottom)] {
            mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: c });
        }
        mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    };
    quad(rect.left_top(), egui::pos2(rect.right(), horizon), Color32::from_rgb(0x6f, 0xa8, 0xd8), Color32::from_rgb(0xc9, 0xe0, 0xea));
    quad(egui::pos2(rect.left(), horizon), rect.right_bottom(), Color32::from_rgb(0x8f, 0xb8, 0x4c), Color32::from_rgb(0x3b, 0x5e, 0x26));
    p.add(egui::Shape::mesh(mesh));
    // trees: dark green triangles of a few sizes along the horizon, the same every frame
    let mut x = rect.left() - 10.0;
    let mut seed = 7u32;
    while x < rect.right() + 20.0 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let h = 50.0 + (seed >> 16) as f32 % 70.0;
        let w = h * 0.55;
        let shade = if (seed >> 8) % 2 == 0 { Color32::from_rgb(0x2f, 0x5a, 0x24) } else { Color32::from_rgb(0x3d, 0x6e, 0x2c) };
        let base = horizon + 6.0;
        p.add(egui::Shape::convex_polygon(vec![egui::pos2(x, base - h), egui::pos2(x + w / 2.0, base), egui::pos2(x - w / 2.0, base)], shade, Stroke::NONE));
        x += 18.0 + (seed >> 20) as f32 % 34.0;
    }
    // a dirt road across the field
    p.add(egui::Shape::convex_polygon(vec![egui::pos2(rect.left(), rect.bottom() - 40.0), egui::pos2(rect.right(), horizon + 60.0), egui::pos2(rect.right(), horizon + 90.0), egui::pos2(rect.left(), rect.bottom() + 30.0)],
        Color32::from_rgba_unmultiplied(0xa8, 0x6a, 0x3c, 150), Stroke::NONE));
}

/// The same, under a button: the words below and to the right, the arrow curving up to `target`.
fn start_here_below(ui: &egui::Ui, target: egui::Pos2) {
    let p = ui.painter();
    let from = target + Vec2::new(-46.0, 32.0);
    let ctrl = target + Vec2::new(-4.0, 30.0);
    let pts: Vec<egui::Pos2> = (0..=20).map(|i| {
        let t = i as f32 / 20.0;
        from.lerp(ctrl, t).lerp(ctrl.lerp(target, t), t)
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.2_f32, RED)));
    p.line_segment([target, target + Vec2::new(-7.0, 11.0)], Stroke::new(2.2_f32, RED));
    p.line_segment([target, target + Vec2::new(7.0, 10.0)], Stroke::new(2.2_f32, RED));
    p.text(from + Vec2::new(-6.0, 0.0), egui::Align2::RIGHT_CENTER, "START HERE", egui::FontId::new(15.0, egui::FontFamily::Name(BOLD.into())), RED);
}
/// The game's red pen "START HERE" with a curved arrow, pointing left at `target`.
fn start_here(ui: &egui::Ui, target: egui::Pos2) {
    let p = ui.painter();
    let from = target + Vec2::new(150.0, -34.0);
    let pts: Vec<egui::Pos2> = (0..=20).map(|i| {
        let t = i as f32 / 20.0;
        let ctrl = target + Vec2::new(90.0, -50.0);
        let a = from.lerp(ctrl, t);
        let b = ctrl.lerp(target, t);
        a.lerp(b, t)
    }).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.2_f32, RED)));
    p.line_segment([target, target + Vec2::new(12.0, -9.0)], Stroke::new(2.2_f32, RED));
    p.line_segment([target, target + Vec2::new(14.0, 5.0)], Stroke::new(2.2_f32, RED));
    p.text(from + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, "START HERE", egui::FontId::new(15.0, egui::FontFamily::Name(BOLD.into())), RED);
}
/// A step heading on a sheet: the title in bold capitals over a ruled ink line, the step's number at the right in
/// typewriter (as the game's "NO. 01"), or a red pen tick once it is done.
fn step_head(ui: &mut egui::Ui, n: &str, title: &str, done: bool) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), egui::Sense::hover());
    let p = ui.painter();
    p.text(egui::pos2(rect.left(), rect.top() + 14.0), egui::Align2::LEFT_CENTER, title.to_uppercase(), egui::FontId::new(23.0, egui::FontFamily::Name(BOLD.into())), INK);
    if done {
        // a red pen tick, a little crooked
        let c = egui::pos2(rect.right() - 16.0, rect.top() + 13.0);
        p.line_segment([c + Vec2::new(-10.0, 0.0), c + Vec2::new(-3.0, 8.0)], Stroke::new(3.0_f32, RED));
        p.line_segment([c + Vec2::new(-3.0, 8.0), c + Vec2::new(11.0, -11.0)], Stroke::new(3.0_f32, RED));
    } else if !n.is_empty() {
        p.text(egui::pos2(rect.right(), rect.top() + 14.0), egui::Align2::RIGHT_CENTER, format!("STEP {n}"), egui::FontId::new(13.0, egui::FontFamily::Monospace), MUTED);
    }
    p.line_segment([egui::pos2(rect.left(), rect.bottom() - 4.0), egui::pos2(rect.right(), rect.bottom() - 4.0)], Stroke::new(2.0_f32, INK));
    ui.add_space(4.0);
}
/// One game as a line of the game's site register: its name in bold capitals on a ruled line; the one in use is
/// circled in red pen, as the game circles the chosen site.
fn game_tile(ui: &mut egui::Ui, name: &str, sub: &str, selected: bool, enabled: bool) -> egui::Response {
    let size = Vec2::new(300.0, 52.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hovered = resp.hovered() && enabled;
    let p = ui.painter();
    if hovered && !selected {
        p.rect_filled(rect.shrink2(Vec2::new(0.0, 4.0)), Rounding::same(2.0), CARD_HI);
    }
    let x = rect.left() + 18.0;
    p.text(egui::pos2(x, rect.center().y - 7.0), egui::Align2::LEFT_CENTER, name.to_uppercase(), egui::FontId::new(21.0, egui::FontFamily::Name(BOLD.into())), if selected { RED } else { INK });
    p.text(egui::pos2(x, rect.center().y + 13.0), egui::Align2::LEFT_CENTER, sub, egui::FontId::new(12.5, egui::FontFamily::Monospace), if selected { RED } else { MUTED });
    if selected {
        // the red pen ring: an ellipse drawn twice, a little off, like a hand did it
        for (dx, dy, k) in [(0.0f32, 0.0f32, 1.0f32), (2.0, -1.5, 0.97)] {
            let c = rect.center() + Vec2::new(dx, dy);
            let (a, b) = (rect.width() * 0.5 * k, rect.height() * 0.5 * k);
            let pts: Vec<egui::Pos2> = (0..=48).map(|i| {
                let t = i as f32 / 48.0 * std::f32::consts::TAU;
                c + Vec2::new(a * t.cos(), b * t.sin())
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.8_f32, RED)));
        }
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}
fn fact(ui: &mut egui::Ui, label: &str, value: &str, col: Color32) {
    if value.is_empty() {
        return;
    }
    ui.horizontal_top(|ui| {
        ui.add_sized([96.0, 16.0], egui::Label::new(RichText::new(label).size(11.5).color(MUTED)));
        ui.add(egui::Label::new(RichText::new(value).color(col)).wrap());
    });
}
/// The big button: ink filled with paper letters, as the game's PLAY on a job ticket. `fill`/`fg` are kept for the
/// callers; the look is the game's either way.
fn big_button(ui: &mut egui::Ui, text: &str, _fill: Color32, _fg: Color32, enabled: bool) -> bool {
    let id = ui.next_auto_id();
    let hot = ui.ctx().read_response(id).map_or(false, |r| r.hovered()) && enabled;
    let fill = if hot { Color32::from_rgb(0x45, 0x3a, 0x29) } else { INK };
    let r = ui.add_enabled(enabled, egui::Button::new(bold(text, 24.0).color(CARD)).fill(fill).stroke(Stroke::new(2.0_f32, INK)).min_size(Vec2::new(240.0, 60.0)).rounding(Rounding::same(2.0)));
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    r.clicked()
}

/// "Ready for online" (FIX MY INSTALL, MAKE MY STAMP): the release, how many of its mods and of the player's own are
/// on, and the stamp friends compare. Hashes the enabled mods' files, so it runs in a job.
fn ready_summary(game: &std::path::Path, release_name: &str, release: &[String], pr: &Progress) -> (String, String) {
    let st = game_state(game);
    let mods = list_mods(game);
    let rel_on = mods.iter().filter(|m| m.on && release.contains(&m.id)).count();
    let own: Vec<&ModEntry> = mods.iter().filter(|m| !release.contains(&m.id) && m.id != crate::spawns::SPAWN_MOD).collect();
    let own_on = own.iter().filter(|m| m.on).count();
    let mut s = format!("{release_name}: {rel_on} release mods on");
    if own_on > 0 {
        s.push_str(&format!(", {own_on} of your own on"));
    }
    if own.len() > own_on {
        s.push_str(&format!(", {} of your own off", own.len() - own_on));
    }
    // the game's own mods in the data home (1.5.18): the game's join check compares them too
    let gm = game_mods(game);
    if !gm.is_empty() {
        s.push_str(&format!(", {} game {} ({})", gm.len(), if gm.len() == 1 { "mod" } else { "mods" }, gm.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let inv=crate::workshop::scan(game);
    let count=inv.mods.iter().filter(|m|m.workshop_id.is_some()).count();
    if count>0 {s.push_str(&format!(", {count} Workshop mods"));}
    (s, crate::preflight::make(game,&st,pr,&mods,&inv))
}

impl App {
    /// FIX MY INSTALL's results, from its jobs: the plan to confirm, then the "Ready for online" summary.
    fn poll_fix(&mut self) {
        if self.job.is_some() {
            return;
        }
        let plan = self.fix_slot.lock().ok().and_then(|mut s| s.take());
        match plan {
            Some(Ok(p)) => {
                let n = p.move_native.len();
                self.confirm = Confirm::Fix(p, vec![true; n]);
            }
            Some(Err(x)) => self.toast = (x, true),
            None => {}
        }
        let ready = self.ready_slot.lock().ok().and_then(|mut s| s.take());
        if let Some((game,(summary,stamp))) = ready.filter(|(g,_)|Some(g)==self.game.as_ref()) {
            self.reload_mods();
            self.ready = Some((game, summary, stamp));
        }
    }
    /// FIX MY INSTALL and the stamp, on the Start page and the Problems page (1.5.13).
    fn fix_card(&mut self, ui: &mut egui::Ui, game: &PathBuf) {
        let busy = self.job.is_some();
        if self.game_stamps.as_ref().map_or(true, |g| &g.0 != game) {
            self.game_stamps = Some((game.clone(), game_stamps(game)));
        }
        let logged = self.game_stamps.as_ref().map(|g| g.1.clone()).unwrap_or_default();
        if let Some((theirs, ours)) = &logged.turned_away {
            ui.label(bold("A FRIEND WAS TURNED AWAY", 14.0).color(RED));
            ui.add(egui::Label::new(type_(format!("The game turned a friend away because your game data differs: their stamp {theirs}, yours {ours}. Both of you press FIX MY INSTALL, then compare stamps below."), 13.0).color(INK)).wrap());
            ui.add_space(4.0);
        }
        ui.label(type_("Fix My Install finds and verifies repair packs. Missing or damaged packs download automatically (up to 2.1 GB). Review the changes before fixing mods or load order. Your saves stay in place.", 13.0).color(MUTED));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if big_button(ui, "FIX MY INSTALL", AMBER, INK, !busy) {
                let (g, slot) = (game.clone(), self.fix_slot.clone());
                let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(game));
                self.keep_own_on = false;
                self.cancel.store(false, Ordering::Relaxed);
                let cancel = self.cancel.clone();
                self.run_job("Checking your install", move |pr| {
                    *slot.lock().unwrap() = Some(fix_plan(&g, &st, pr, &cancel));
                    Ok("Checked. Nothing changes until you press FIX MY INSTALL in the list.".into())
                });
            }
        });
        ui.add_space(6.0);
        self.stamp_card(ui,game);
    }

    fn stamp_card(&mut self,ui:&mut egui::Ui,game:&PathBuf){
        let busy = self.job.is_some() || self.loading.is_some() || self.workshop_rx.is_some();
        let logged=self.game_stamps.as_ref().filter(|g| &g.0==game).map(|g|g.1.clone()).unwrap_or_default();
        let ready = self.ready.clone().filter(|r| &r.0 == game);
        match &ready {
            Some((_, summary, stamp)) => {
                ui.label(bold("YOUR MOD STAMP", 14.0).color(INK));
                ui.label(type_(summary, 13.5).color(INK));
                let short = stamp.split_whitespace().nth(1).unwrap_or("");
                ui.label(RichText::new(format!("Your stamp: {short}")).monospace().size(14.0).color(INK));
                if let Some(h) = &logged.hosted {
                    ui.label(RichText::new(format!("Game stamp from your last hosted session: {h}")).monospace().size(12.5).color(MUTED))
                        .on_hover_text("What the game itself worked out when you last made a lobby. It can be older than a fix: host again to see the new one.");
                }
            }
            None if self.page==Page::Workshop=>{},
            None => {
                if let Some(h) = &logged.hosted {
                    ui.label(RichText::new(format!("Game stamp from your last hosted session: {h}")).monospace().size(12.5).color(MUTED));
                }
                ui.label(type_("Compare with a friend: both press MAKE MY STAMP (or FIX MY INSTALL), the host copies theirs, the other pastes it below.", 12.5).color(MUTED));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some((_, _, stamp)) = &ready {
                if ui.button("SAVE STAMP").clicked(){
                    if let Some(path)=rfd::FileDialog::new().set_file_name("Dirt-Town-stamp.txt").add_filter("Stamp",&["txt"]).save_file(){
                        self.toast=match std::fs::write(path,stamp){Ok(())=>("Stamp saved.".into(),false),Err(e)=>(e.to_string(),true)};
                    }
                }
                if ui.button("COPY MY STAMP").on_hover_text("One line: the stamp, the Steam build and each mod on with a short hash of its files. No user name or Steam id.").clicked() {
                    ui.output_mut(|o| o.copied_text = stamp.clone());
                    self.toast = ("Stamp copied. Share the entire line or save it as a file.".to_string(), false);
                }
            }
            if ui.add_enabled(!busy, egui::Button::new(if ready.is_some() { "MAKE MY STAMP AGAIN" } else { "MAKE MY STAMP" })).clicked() {
                let (g, slot) = (game.clone(), self.ready_slot.clone());
                let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(game));
                self.run_job("Making your stamp", move |pr| {
                    let set = release_set(&st);
                    let name = set.last().map_or("No release pack beside the launcher".to_string(), |(_, m)| m.name.clone());
                    *slot.lock().unwrap() = Some((g.clone(),ready_summary(&g, &name, &set_order(&set), pr)));
                    Ok("Stamp made.".into())
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("OPEN HOST STAMP").clicked(){
                if let Some(path)=rfd::FileDialog::new().add_filter("Stamp",&["txt"]).pick_file(){
                    self.stamp_result=None;
                    self.host_stamp.clear();
                    match crate::report_compare::read(&path){Ok(s)=>self.host_stamp=s.trim().to_owned(),Err(e)=>self.toast=(e,true)}
                }
            }
            if ui.add(egui::TextEdit::singleline(&mut self.host_stamp).hint_text("Paste the host's stamp here").char_limit(crate::preflight::LIMIT).desired_width(245.0)).changed(){self.stamp_result=None;}
            if ui.add_enabled(!busy && !self.host_stamp.trim().is_empty(), egui::Button::new("COMPARE")).clicked() {
                self.stamp_result = Some(match &ready {
                    Some((_, _, mine)) => crate::report_compare::compare_stamps(&self.host_stamp, mine).unwrap_or_else(|x| x),
                    None => "Make your own stamp first (MAKE MY STAMP), then compare.".to_string(),
                });
            }
        });
        if let Some(r) = &self.stamp_result {
            ui.add(egui::Label::new(type_(r, 13.0).color(if r.starts_with("Same stamp") { GREEN } else { RED })).wrap());
        }
    }

    /// The News box (1.5.21): news.md is read at start and every few minutes while the launcher is open, off the UI
    /// thread. With update checks off in Settings there is no news either. A picture run reads only the test file
    /// (DT_LAUNCHER_NEWS_FILE) or test address (DT_LAUNCHER_NEWS_URL).
    fn poll_news(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.news_rx {
            match rx.try_recv() {
                Ok(text) => {
                    self.news = text.as_deref().and_then(crate::news::parse);
                    self.news_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.news = None;
                    self.news_rx = None;
                }
                Err(_) => {}
            }
        }
        let test = std::env::var_os("DT_LAUNCHER_NEWS_FILE").is_some() || std::env::var_os("DT_LAUNCHER_NEWS_URL").is_some();
        if !test && (self.cfg.update_check == Some(false) || self.shot.is_some()) {
            self.news = None;
            return;
        }
        let now = std::time::Instant::now();
        if self.news_rx.is_none() && self.news_at.map_or(true, |t| now >= t) {
            let (tx, rx) = channel();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::news::fetch());
                c.request_repaint();
            });
            self.news_rx = Some(rx);
            self.news_at = Some(now + crate::news::EVERY);
        }
        if let Some(t) = self.news_at {
            ctx.request_repaint_after(t.saturating_duration_since(now));
        }
    }
    fn check_for_updates(&mut self) {
        self.update = None;
        self.update_rx = None;
        if self.cfg.update_check == Some(false) || (self.shot.is_some() && std::env::var_os("DT_LAUNCHER_UPDATE_URL").is_none()) {
            return;
        }
        let game = self.game.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let build = game.as_deref().and_then(|p| game_state(p).stock_game()).map(|g| g.build);
            let _ = tx.send(crate::updater::check(&crate::updater::packs_here(), build));
        });
        self.update_rx = Some(rx);
    }
    fn maybe_auto_update_launcher(&mut self, ctx: &egui::Context) {
        if self.continue_update {return;}
        if self.auto_update_checked || self.cfg.update_check == Some(false)
            || self.cfg.auto_update_launcher == Some(false) || self.shot.is_some()
            || self.update_later || self.loading.is_some() || self.job.is_some()
        {
            return;
        }
        let Some(release) = self.update.as_ref().filter(|r| r.newer_launcher()) else { return };
        let now = std::time::Instant::now();
        if let Some(next) = self.auto_update_retry_at.filter(|next| *next > now) {
            ctx.request_repaint_after(next - now);
            return;
        }
        if self.game.as_deref().is_some_and(game_running) {
            let delay = std::time::Duration::from_secs(2);
            self.auto_update_retry_at = Some(now + delay);
            ctx.request_repaint_after(delay);
            return;
        }
        let release = release.clone();
        self.auto_update_checked = true;
        self.start_update(release, true);
    }
    fn start_update(&mut self, release: crate::updater::Release, launcher_only: bool) {
        self.auto_update_checked = true;
        self.auto_setup_attempted |= !launcher_only;
        self.cancel.store(false, Ordering::Relaxed);
        self.restart.store(false, Ordering::Relaxed);
        let (cancel, restart, game) = (self.cancel.clone(), self.restart.clone(), self.game.clone());
        self.run_job(if launcher_only { "Updating launcher" } else { "Updating" }, move |pr| {
            let update = if launcher_only { crate::updater::run_launcher } else { crate::updater::run };
            let (said, again) = update(&release, game.as_deref(), pr, &cancel)?;
            restart.store(again, Ordering::Relaxed);
            Ok(said)
        });
    }
    fn maybe_auto_setup(&mut self, ctx: &egui::Context) {
        if self.auto_setup_attempted || self.cfg.auto_setup_mods == Some(false)
            || self.cfg.update_check == Some(false) || self.shot.is_some() || self.update_later
            || self.loading.is_some() || self.update_rx.is_some() || self.job.is_some()
            || self.pack_path.is_some() || (!self.continue_update && self.page != Page::Start)
        {
            return;
        }
        let (Some(game), Some(d)) = (&self.game, &self.data) else { return };
        let Some(build) = d.state.stock_game() else { return };
        #[cfg(feature = "spawner-studio")]
        if d.studio_pending && d.base_installed && (!d.tools_missing || build.build==27535554) && matches!(build.build,27366926|27535554) {
            if game_running(game) {ctx.request_repaint_after(std::time::Duration::from_secs(3));return;}
            let target=game.clone();
            self.auto_setup_attempted=true;
            self.cancel.store(false,Ordering::Relaxed);
            let cancel=self.cancel.clone();
            self.run_job("Installing Equipment Spawner",move |pr|crate::updater::studio::install(&target,pr,&cancel));
            return;
        }
        let tools_only = same_family(build.build, FULL.build)
            && d.mods.iter().any(|m| m.id == "dt_tools")
            && d.mods.iter().all(|m| matches!(m.id.as_str(), "dt_tools" | "responsive_ground"));
        // a newer official pack than the installed Tools (never an older one: a local test's packs can be newer than GitHub's)
        let tools_v = d.mods.iter().find(|m| m.id == "dt_tools").and_then(|m| crate::updater::parse_version(&m.card.version));
        let release_pack = self.update.as_ref().is_some_and(|r| r.pack.is_some() && pack_is_newer(&r.pack_tag, tools_v));
        let ids: Vec<&str> = d.mods.iter().map(|m| m.id.as_str()).collect();
        if !auto_setup_applies(&ids, tools_only, release_pack || d.tools_missing) {
            return;
        }
        let set = release_set_from(&self.bundled_ok(), &d.state);
        if !set.iter().all(|(_, m)| is_release(m) || public_tools_update(m) || crate::core::staging_tools_needs_base(m)) {
            return;
        }
        let installed = d.mods.iter().map(|m| m.id.clone()).collect();
        let missing = d.tools_missing || (base_needed_in(&set) && !d.base_installed)
            || missing_pack_entry(&set, &installed, d.hidden_grader);
        let release = self.update.clone().filter(|r| r.pack.is_some());
        if !missing && release.is_none() {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(next) = self.auto_setup_retry_at.filter(|next| *next > now) {
            ctx.request_repaint_after(next - now);
            return;
        }
        if game_running(game) {
            let delay = std::time::Duration::from_secs(2);
            self.auto_setup_retry_at = Some(now + delay);
            ctx.request_repaint_after(delay);
            return;
        }
        self.start_setup(release);
    }

    fn start_setup(&mut self, release: Option<crate::updater::Release>) {
        let (Some(game), Some(d)) = (self.game.clone(), &self.data) else { return };
        let state = d.state.clone();
        self.auto_setup_attempted = true;
        self.cancel.store(false, Ordering::Relaxed);
        self.restart.store(false, Ordering::Relaxed);
        let cancel = self.cancel.clone();
        self.run_job("Setting up", move |pr| {
            if let Some(mut release) = release {
                release.launcher = None;
                crate::updater::run(&release, Some(&game), pr, &cancel).map(|(said, _)| said)
            } else {
                crate::updater::setup(&game, &state, pr, &cancel)
            }
        });
    }
    fn refresh(&mut self) {
        let Some(game) = self.game.clone() else { return };
        self.game_stamps = None;
        self.ready = None;
        self.stamp_result = None;
        self.workshop_rx = None;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // an older sideloader an UPDATE's old launcher put in is replaced before the state is read
            let side = refresh_sideloader(&game);
            let state = game_state(&game);
            let said: Vec<String> = [side, tidy_dropped(&game, &state), crate::spawns::refresh_versions(&game), crate::home_mods::sync(&game)].into_iter().flatten().collect();
            let tidied = (!said.is_empty()).then(|| said.join(" "));
            let mods = list_mods(&game);
            let deps = crate::deps::needs(&game, &mods);
            let native_here = if native_to_for(&game, state_build(&state)) == NativeTo::Install { Vec::new() } else { native_in_install(&game) };
            let home_mods = data_home(&game).map(|h| { let m = game_mods_in(&h); (h, m) });
            let hidden_grader = crate::equipment_020::empty_grader(&game.join("mods"));
            let base_installed = crate::core::base_installed(&game.join("mods"));
            let _ = tx.send(Loaded { #[cfg(feature = "spawner-studio")] studio_pending: crate::updater::studio::pending(&game), health: crate::guard::audit(&game,false,&Progress::default()), tools_missing: public_tools_missing(&game,&state), workshop: crate::workshop::scan(&game), state, mods, last: last_start(&game), deps, tidied, native_here, home_mods, base_installed, hidden_grader });
        });
        self.loading = Some(rx);
    }
    /// The cheap part of a refresh (no hashing): after a toggle or a move.
    fn reload_mods(&mut self) {
        self.maps=None; self.maps_rx=None;
        self.ready=None;
        self.stamp_result=None;
        if let (Some(g), Some(d)) = (&self.game, self.data.as_mut()) {
            d.mods = list_mods(g);
            d.hidden_grader = crate::equipment_020::empty_grader(&g.join("mods"));
        }
    }
    fn run_job(&mut self, title: &str, f: impl FnOnce(&Progress) -> Res<String> + Send + 'static) {
        let progress = Arc::new(Progress::default());
        let (tx, rx) = channel();
        let p2 = progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f(&p2));
        });
        self.job = Some(Job { title: title.to_string(), progress, rx });
    }
    /// A dirttown.exe of the selected game that has no window, or has not responded for a while (crash 1882,
    /// 2026-12-12: "Dirt Town is already running." with no game to be seen). Looks every 2 s while the Start page is
    /// up; the copy is ended only on the click, and only when it is still this game's exe (stuck::end).
    fn stuck_card(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        ui.ctx().request_repaint_after(crate::stuck::LOOK_EVERY);
        let Some(s) = self.stuck.poll(&game, false).cloned() else { return };
        let busy = self.job.is_some();
        paper(ui, TICKET, |ui| {
            ui.set_width(ui.available_width());
            ui.label(bold(s.headline(), 19.0).color(RED));
            ui.add_space(4.0);
            ui.add(egui::Label::new(type_(s.words(), 14.0).color(INK)).wrap());
            ui.add(egui::Label::new(type_("Ending it closes only that copy. A save it was writing may be lost; your other saves stay.", 13.0).color(MUTED)).wrap());
            ui.add_space(6.0);
            if big_button(ui, "END THE STUCK DIRT TOWN", AMBER, INK, !busy) {
                let r = crate::stuck::end(&game, s.pid, true);
                self.stuck.clear();
                self.say(r);
            }
        });
        ui.add_space(12.0);
    }
    /// Crash 1882 (2026-12-12): a friend's launcher still said "Dirt Town is already running." with no dirttown.exe
    /// in Task Manager. The check itself is exact (core::game_pids: a live process of this install's exe), but its
    /// answer stayed in the status line until another message replaced it, so a PLAY pressed while the game was up
    /// read, long after the game had crashed, as if it were still running. A "running" message now goes away as soon
    /// as no dirttown.exe of this game is left (looked at every 2 s while one is shown).
    fn expire_running_toast(&mut self, ctx: &egui::Context) {
        if !is_running_message(&self.toast.0) {
            return;
        }
        let now = std::time::Instant::now();
        if self.running_toast_look.is_some_and(|t| now.duration_since(t) < crate::stuck::LOOK_EVERY) {
            return;
        }
        self.running_toast_look = Some(now);
        ctx.request_repaint_after(crate::stuck::LOOK_EVERY);
        if !self.game.as_deref().is_some_and(game_running) {
            self.toast = (String::new(), false);
            self.running_toast_look = None;
        }
    }
    fn say(&mut self, r: Res<String>) {
        self.toast = match r {
            Ok(s) => (s, false),
            Err(s) => (s, true),
        };
    }
    /// The packs beside the launcher that read (read once at start).
    fn bundled_ok(&self) -> Vec<(PathBuf, PackManifest)> {
        self.bundled.iter().filter_map(|(p, m)| m.as_ref().ok().map(|m| (p.clone(), m.clone()))).collect()
    }
    fn open_pack(&mut self, p: PathBuf) {
        let m = read_pack(&p);
        self.pack_pick = m.as_ref().map(|m| m.mods.iter().map(|x| x.id.clone()).collect()).unwrap_or_default();
        self.allow_plugins = false;
        self.pack = Some(m);
        self.pack_path = Some(p);
        self.page = Page::Packs;
    }
    fn save_rows(&mut self, rows: Vec<(String, bool)>) {
        if let Some(g) = self.game.clone() {
            if let Err(x) = save_order(&g, &rows) {
                self.toast = (x, true);
            }
            self.reload_mods();
        }
    }
    fn problems(&self) -> Vec<(String, String)> {
        let (Some(g), Some(d)) = (&self.game, &self.data) else { return Vec::new() };
        let mut v = preflight(g, &d.state, &d.mods);
        if let Some(path)=d.health.changed.first(){
            v.push(("Official files".into(),format!("Changed or missing file {path}. Use Fix My Install.")));
        }
        for issue in crate::guard::conflicts(&d.workshop){
            v.push(("Workshop".into(),format!("{issue} Open Workshop to isolate this mod.")));
        }
        if let Some(l) = &d.last {
            for i in &l.issue {
                v.push((i.mod_id.clone(), format!("at the last start: {}", i.text)));
            }
        }
        // an enabled mod whose machines draw from a mod that is off: they would be invisible (1.3.7)
        let rows: Vec<(String, bool)> = d.mods.iter().map(|m| (m.id.clone(), m.on)).collect();
        for (id, prov, files) in crate::deps::unmet(&rows, &d.deps) {
            v.push((id, format!("its machines need {} from {}, which is off: they would be invisible. Switch {} on (Library).",
                files.join(", "), prov.join(" or "), prov.first().cloned().unwrap_or_default())));
        }
        v
    }

    fn sidebar(&mut self, ctx: &egui::Context, n_problems: usize) {
        egui::SidePanel::left("side").exact_width(214.0).resizable(false).frame(egui::Frame::none().fill(SIDE).inner_margin(egui::Margin::same(14.0))).show(ctx, |ui| {
            ui.add_space(6.0);
            // the game's logo; a drawn yellow banner when the game's data.pack could not be read
            if let Some(t) = &self.logo {
                let w = 186.0;
                let h = w * t.size()[1] as f32 / t.size()[0].max(1) as f32;
                ui.add(egui::Image::new((t.id(), Vec2::new(w, h))));
            } else {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(186.0, 58.0), egui::Sense::hover());
                let p = ui.painter();
                let pts = vec![rect.left_top() + Vec2::new(6.0, 6.0), rect.right_top(), rect.right_bottom() - Vec2::new(6.0, 4.0), rect.left_bottom() + Vec2::new(0.0, -2.0)];
                p.add(egui::Shape::convex_polygon(pts, YELLOW, Stroke::NONE));
                p.text(rect.center() + Vec2::new(2.0, 2.0), egui::Align2::CENTER_CENTER, "DIRT TOWN", egui::FontId::new(30.0, egui::FontFamily::Name(BOLD.into())), INK);
                p.text(rect.center(), egui::Align2::CENTER_CENTER, "DIRT TOWN", egui::FontId::new(30.0, egui::FontFamily::Name(BOLD.into())), CARD);
            }
            ui.add_space(4.0);
            self.navigation(ui,n_problems);
        });
    }

    /// Switches to another game folder from the start page and remembers it.
    fn use_game(&mut self, p: PathBuf) {
        if self.persist {
            self.cfg.game = p.display().to_string();
            if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
        }
        self.game_text = p.display().to_string();
        self.desk.reset_game();
        self.continue_update=false;
        self.maps=None; self.maps_rx=None;
        self.game = Some(p);
        self.check_for_updates();
        self.data = None;
        self.refresh();
    }

    /// Adds a mod someone downloaded (a folder or a .zip) and says how it went.
    fn add_own(&mut self, src: PathBuf) {
        let Some(game) = self.game.clone() else { return };
        if !src.is_dir() {
            return self.open_zip(src);
        }
        let r = add_own_folder(&game, &src);
        self.say(r.map(|id| format!("Added the mod \"{id}\" and switched it on. It loads the next time the game starts.")));
        self.refresh();
    }
    /// A mod .zip (1.5.12): read its file list, then show what it adds before anything is unpacked.
    fn open_zip(&mut self, src: PathBuf) {
        let Some(game) = self.game.clone() else { return };
        match scan_mod_zip(&game, &src) {
            Ok(found) => {
                let n = found.len();
                self.confirm = Confirm::ZipMods(src, found, vec![false; n]);
            }
            Err(x) => self.toast = (x, true),
        }
    }

    /// The easy page (2026-12-06): pick the game, one button that installs the sideloader and the pack that came with
    /// the launcher, PLAY, and adding your own mods. Everything else stays on the other pages.
    fn start(&mut self, ui: &mut egui::Ui) {
        let busy = self.job.is_some();
        // what steps 1 and 2 show as done
        let picked = self.game.is_some() && self.data.is_some();
        let review=self.data.as_ref().is_some_and(|d|!d.health.changed.is_empty() || !crate::guard::conflicts(&d.workshop).is_empty() ||
            d.workshop.unreadable || crate::switches::missed(&d.workshop) || !d.workshop.missing.is_empty());
        let ready = !review && self.data.as_ref().map_or(false, |d| {
            let installed: BTreeSet<String> = d.mods.iter().map(|m| m.id.clone()).collect();
            let sl_ok = d.state.sideloader == Sideloader::Current && d.state.stock_game().map_or(false, sideloader_knows);
            let set = release_set_from(&self.bundled_ok(), &d.state);
            let missing = (d.tools_missing && installed.contains("dt_tools")) || (base_needed_in(&set) && !d.base_installed) || missing_pack_entry(&set, &installed, d.hidden_grader);
            d.state.stock() && sl_ok && !missing && d.mods.iter().any(|m| m.on)
        });
        // 2026-12-06, a player's v1.3.0 screenshot: no pack beside the exe (the .exe downloaded alone) and no mods in
        // the game said "YOU'RE ALL SET ... 0 MODS READY". Now it asks for the mods first.
        let no_mods = self.data.as_ref().is_some_and(|d| d.state.stock() && !d.mods.iter().any(|m| m.on)
            && release_set_from(&self.bundled_ok(), &d.state).is_empty());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(4.0);
            if ready && !self.desk.setup_details {
                if let Some(game)=self.game.clone(){
                    self.quick_play(ui,game);
                    return;
                }
            }
            if self.desk.setup_details && ui.button(if ready {"Back to Play"}else{"Back to Start"}).clicked(){self.desk.setup_details=false}
            banner_title(ui, if review {"CHECK YOUR MODS"} else if ready { "YOU'RE ALL SET" } else if no_mods { "GET THE MODS FIRST" } else { "LET'S GET YOU DIGGING" });
            ui.label(type_(if review {"Review Workshop protection before playing. Use Problems to repair official files."} else if ready { "Press PLAY to verify official files and check Workshop mods before starting Dirt Town." } else { "Choose your game and follow the setup prompt." }, 14.5).color(INK));
            ui.add_space(16.0);
            self.crash_warning(ui);
            self.update_warning(ui);
            self.stuck_card(ui);
            // with no mods at all, step 2 offers the pack itself; the ticket shows only for a new launcher
            self.base_card(ui);
            if !no_mods || self.update.as_ref().map_or(false, |u| u.newer_launcher()) {
                self.update_banner(ui);
            }
            if self.desk.setup_details { self.start_notes(ui); }
            if !picked || self.desk.setup_details {
            // ---------------- 1. the game
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "1", "Pick your game", picked);
                ui.add_space(6.0);
                if self.found.is_empty() {
                    ui.label(RichText::new("Steam's folders hold neither Dirt Town nor Dirt Town Demo. Install it from Steam, or show us where it is:").color(RED));
                }
                ui.horizontal_wrapped(|ui| {
                    for f in self.found.clone() {
                        let on = self.game.as_ref().map_or(false, |g| g == &f.path);
                        let sub = if on { "In use".to_string() } else { "Click to use".to_string() };
                        if game_tile(ui, f.game.name, &sub, on, !busy).on_hover_text(f.path.display().to_string()).clicked() && !on {
                            self.use_game(f.path.clone());
                        }
                    }
                    if ui.add_enabled(!busy, egui::Button::new("SOMEWHERE ELSE ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("The folder that holds dirttown.exe").pick_folder() {
                            if is_game_folder(&p) {
                                self.use_game(p);
                            } else {
                                self.toast = ("That folder does not hold dirttown.exe and data.pack.".to_string(), true);
                            }
                        }
                    }
                });
            });
            ui.add_space(16.0);
            }
            let Some(game) = self.game.clone() else {
                news_card(ui, &self.news, &mut self.news_more);
                return;
            };
            let Some(d) = &self.data else {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Checking the game's files ...").color(MUTED));
                });
                ui.add_space(16.0);
                news_card(ui, &self.news, &mut self.news_more);
                return;
            };
            let st = d.state.clone();
            let installed: BTreeSet<String> = d.mods.iter().map(|m| m.id.clone()).collect();
            let n_on = d.mods.iter().filter(|m| m.on).count();
            let knows = st.stock_game().map_or(false, sideloader_knows);
            let sl_ok = st.sideloader == Sideloader::Current && knows;
            // the pack that came with the launcher and fits this game
            // (1.4.1: the release set, a base pack and a tools pack, or one full pack)
            let set = release_set_from(&self.bundled_ok(), &st);
            let fitting = set.last().cloned();
            let base_missing = base_needed_in(&set) && !d.base_installed;
            let tools_gap = d.tools_missing && installed.contains("dt_tools");
            let pack_missing = tools_gap || base_missing || missing_pack_entry(&set, &installed, d.hidden_grader);
            // ---------------- 2. set up, then play: the yellow job ticket
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "2", if ready { "Play" } else { "Get the mods ready" }, ready);
                ui.add_space(6.0);
                if !st.stock() {
                    // plain words, with the branch and the build Steam reports (2026-12-06: staging-branch players)
                    ui.add(egui::Label::new(RichText::new(st.wrong_build_help()).size(15.0).color(RED)).wrap());
                    ui.add_space(6.0);
                    if big_button(ui, "PLAY WITHOUT MODS", AMBER, INK, !busy) {
                        let g=game.clone();
                        self.run_job("Verifying official mods",move |pr| {pr.say("checking loader, overlays and mods");play(&g)});
                    }
                    return;
                }
                if no_mods {
                    ui.add(egui::Label::new(RichText::new("Set up downloads and installs the mod packs for your Steam build.").size(15.0).color(INK)).wrap());
                    ui.add_space(6.0);
                    let pack = self.update.as_ref().filter(|u| u.pack.is_some() || u.base.is_some())
                        .map(|u| (u.clone(), u.pack.as_ref().map_or(0, |p| p.size) + u.base.as_ref().map_or(0, |p| p.size)));
                    match pack {
                        Some((rel, size)) => {
                            if big_button(ui, &format!("SET UP MODS ({})", mb(size)), AMBER, INK, !busy) {
                                self.start_setup(Some(rel));
                            }
                            ui.label(type_("Close the game first. It downloads beside the launcher, is checked, then set up.", 12.5).color(MUTED));
                        }
                        None => {
                            if self.update_rx.is_none() && crate::core::is_public3(&st) && !installed.contains("dt_tools") {
                                if big_button(ui,"RECOVER MODS",AMBER,INK,!busy){
                                    self.start_setup(Some(crate::updater::recovery_release(&game)));
                                }
                                ui.label("Install verified base packs and Equipment Spawner. Up to 2.4 GB.");
                            }else{
                                ui.label(type_(if self.update_rx.is_some() { "Looking for compatible packs ..." } else { "No matching packs found. Check More > Settings." }, 13.0).color(MUTED));
                            }
                        }
                    }
                    return;
                }
                if tools_gap {
                    ui.label(bold("TOOLS UPDATE REQUIRED",16.0).color(RED));
                    ui.label(type_("Tools must include the DLL for your Steam build. Set up the matching Tools pack, then start the game once and refresh Problems.",14.0).color(INK));
                } else if fitting.is_none() {
                    let name = st.game.map_or("this game", |g| g.name);
                    ui.label(RichText::new(if self.bundled.is_empty() {
                        format!("No mod pack came with this launcher. Put the .dtpack file next to DirtTownLauncher.exe (or in a folder named packs beside it) and open the launcher again. Your own mods (step 3) work without one.")
                    } else {
                        format!("The mod pack that came with this launcher is not for {name}. Pick the other game in step 1, or add your own mods in step 3.")
                    }).color(MUTED));
                    ui.add_space(6.0);
                }
                let need_setup = !sl_ok || pack_missing;
                ui.horizontal(|ui| {
                    if need_setup {
                        if big_button(ui, "SET UP MODS", AMBER, INK, !busy) {
                            self.start_setup(self.update.clone().filter(|r| r.pack.is_some()));
                        }
                        // the game's red pen "START HERE", pointing up at the button from below
                        let b = ui.min_rect();
                        if !busy {
                            start_here_below(ui, egui::pos2(b.center().x + 60.0, b.bottom() + 4.0));
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            ui.label(bold("Close Dirt Town first.", 16.0).color(INK));
                            ui.label(type_(if base_missing { "Downloads the models and maps and installs the matching packs." } else { "Installs the matching packs and sideloader." }, 13.5).color(MUTED));
                            ui.label(type_("Your game files aren't changed. Windows may ask about it:", 13.5).color(MUTED));
                            ui.label(type_("it isn't signed.", 13.5).color(MUTED));
                        });
                    } else {
                        if big_button(ui, "PLAY", AMBER, INK, !busy) {
                            let g=game.clone();
                            self.run_job("Verifying official mods",move |pr| {pr.say("checking loader, overlays and mods");play(&g)});
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            ui.label(bold(format!("{n_on} MODS READY"), 19.0).color(GREEN));
                            ui.label(type_("Playing with friends? Everyone needs the same mods.", 13.5).color(MUTED));
                            ui.label(type_("One of you presses HOST in the game, the others Join.", 13.5).color(MUTED));
                        });
                    }
                });
            });
            ui.add_space(16.0);
            if !self.desk.setup_details {
                if ui.button("Game folder, custom mods and news").clicked(){self.desk.setup_details=true;}
                return;
            }
            // the News box sits under the PLAY ticket, so it never pushes the main buttons down
            news_card(ui, &self.news, &mut self.news_more);
            // ---------------- 3. your own mods
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "3", "Your own mods", false);
                ui.label(type_("Optional. Downloaded a mod? Add its folder or .zip, or drag it onto this window. It's switched on right away.", 13.5).color(MUTED));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let ok = !busy && sl_ok;
                    if ui.add_enabled(ok, egui::Button::new("ADD A MOD FOLDER ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("The mod's folder (the one with mod.toml)").pick_folder() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("ADD A MOD .ZIP ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("zip", &["zip"]).pick_file() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("ADD A PACK ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Dirt Town pack", &PACK_EXTENSIONS).pick_file() {
                            self.open_pack(p);
                        }
                    }
                });
                // the quieter actions: plain text buttons under the three adds
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(type_("Switch mods on or off", 14.0).color(RED).underline()).frame(false)).clicked() {
                        self.page = Page::Library;
                    }
                    ui.label(type_("|", 14.0).color(LINE));
                    if ui.add(egui::Button::new(type_("Open the mods folder", 14.0).color(RED).underline()).frame(false)).clicked() {
                        open_in_explorer(&game.join("mods"));
                    }
                });
                if !sl_ok {
                    ui.label(bold("FINISH STEP 2 FIRST", 13.5).color(RED));
                }
                ui.add_space(2.0);
                ui.label(type_("Only add mods from people you trust: a mod can run code inside your game. Want to make one? See MODDING.md.", 12.5).color(MUTED));
            });
            ui.add_space(16.0);
            // ---------------- playing with friends: FIX MY INSTALL and the stamp (1.5.13)
            if picked && sl_ok {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    step_head(ui, "4", "Playing with friends", false);
                    self.fix_card(ui, &game);
                });
            }
            ui.add_space(12.0);
            ui.label(type_(crate::core::MADE_BY, 11.0).color(MUTED));
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            // the name of the game in the folder: from the checked files once they are in, the quick look before
            let title = match (&self.data, &self.game) {
                (Some(d), _) => d.state.title(),
                (None, Some(g)) => guess_game(g).map_or("Dirt Town", |x| x.0.name),
                _ => "Dirt Town",
            };
            ui.label(RichText::new(title.to_uppercase()).size(40.0).strong());
            let Some(game) = self.game.clone() else {
                ui.label(RichText::new("Neither Dirt Town nor Dirt Town Demo was found through Steam. Set the game's folder under Settings.").color(RED));
                return;
            };
            ui.label(RichText::new(game.display().to_string()).size(12.5).color(MUTED));
            ui.add_space(10.0);
            let Some(d) = &self.data else {
                ui.label(RichText::new("Checking the game's files ...").color(MUTED));
                return;
            };
            let (stock, sl) = (d.state.stock(), d.state.sideloader.clone());
            let updated = d.state.updated_to();
            let files_chip = match (d.state.stock_game(), d.state.updated_to()) {
                (Some(g), _) => format!("GAME FILES STOCK, BUILD {}", g.build),
                (None, Some(b)) => format!("GAME UPDATED TO BUILD {b}, NOT KNOWN"),
                _ => "GAME FILES NOT STOCK".to_string(),
            };
            let knows = d.state.stock_game().map_or(true, sideloader_knows);
            let (n_on, n_all) = (d.mods.iter().filter(|m| m.on).count(), d.mods.len());
            ui.horizontal_wrapped(|ui| {
                chip(ui, &files_chip, if stock { GREEN } else { RED });
                match &sl {
                    Sideloader::Current if !knows => chip(ui, "SIDELOADER DOES NOT KNOW THIS BUILD", RED),
                    Sideloader::Current => chip(ui, "SIDELOADER INSTALLED", GREEN),
                    Sideloader::Missing => chip(ui, "SIDELOADER NOT INSTALLED", AMBER),
                    Sideloader::Other(_) => chip(ui, "ANOTHER VERSION.DLL", RED),
                };
                chip(ui, &format!("{n_on} OF {n_all} MODS ON"), CREAM);
            });
            ui.add_space(18.0);
            let ready = stock && sl == Sideloader::Current && knows;
            let busy = self.job.is_some();
            ui.horizontal(|ui| {
                if big_button(ui, if ready { "PLAY" } else { "PLAY WITHOUT MODS" }, AMBER, INK, !busy) {
                    let g=game.clone();
                    self.run_job("Verifying official mods",move |pr| {pr.say("checking loader, overlays and mods");play(&g)});
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    if stock && sl != Sideloader::Current {
                        if ui.button("Install the sideloader").clicked() {
                            let r = install_sideloader(&game);
                            self.say(r);
                            self.refresh();
                        }
                        ui.label(RichText::new("One file, version.dll, beside the game. No game file is changed.").size(12.0).color(MUTED));
                    } else if let (false, Some(b)) = (stock, updated) {
                        ui.label(RichText::new(format!("Mods will not load: Steam updated the game to build {b}, and no release of these mods supports it yet.")).color(RED));
                        ui.label(RichText::new("Updating the launcher does not help until a release for this build is out. You can still play without mods.").size(12.0).color(MUTED));
                    } else if !stock {
                        ui.label(RichText::new("Mods will not load: the game's files are not a stock build this launcher knows.").color(RED));
                        ui.label(RichText::new("See Problems for what to do.").size(12.0).color(MUTED));
                    } else {
                        ui.label(RichText::new("Mods load as the game starts. Switch them under Library; a change needs a restart of the game.").size(12.5).color(MUTED));
                    }
                });
            });
        });
        ui.add_space(12.0);
        let last = self.data.as_ref().and_then(|d| d.last.clone());
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("LAST START").size(12.0).color(MUTED));
            match last {
                None => {
                    ui.label("No record yet: the game has not been started with the sideloader.");
                }
                Some(l) => {
                    let ago = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).saturating_sub(l.unix_time);
                    let when = if ago < 90 { "just now".to_string() } else if ago < 5400 { format!("{} minutes ago", ago / 60) } else if ago < 172_800 { format!("{} hours ago", ago / 3600) } else { format!("{} days ago", ago / 86_400) };
                    ui.label(format!("{when}: build check {}, {} mods loaded, {} exe patches in memory{}", if l.build_ok { "passed" } else { "FAILED" }, l.loaded.len(), l.patches_applied,
                                     if l.patches_skipped > 0 { format!(", {} SKIPPED", l.patches_skipped) } else { String::new() }));
                    ui.label(RichText::new(format!("code running: {}", if l.features.is_empty() { "none".to_string() } else { l.features.join(", ") })).color(MUTED));
                    if !l.issue.is_empty() {
                        ui.label(RichText::new(format!("{} problem(s), see Problems", l.issue.len())).color(RED));
                    }
                }
            }
        });
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let Some(d) = &self.data else {
            ui.label("Reading the mods ...");
            return;
        };
        let mods = d.mods.clone();
        let native_here = d.native_here.clone();
        let home_mods = d.home_mods.clone();
        let workshop: Vec<_> = d.workshop.mods.iter()
            .filter(|m| m.workshop_id.is_some()).cloned().collect();
        let loaded: Option<Vec<String>> = d.last.as_ref().map(|l| l.loaded.clone());
        let probs = self.problems();
        // 2026-12-06: the whole library is one sheet of paper, like the game's site register: a ruled list on the
        // left, the chosen mod on the right. Tags that only matter for sharing stay in the detail, not in the list.
        let needle = self.search.to_lowercase();
        let mut act: Option<(usize, u8)> = None;
        let n_on = mods.iter().filter(|m| m.on).count();
        let sheet_h = ui.available_height() - 4.0;
        sheet(ui, CARD, false, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(sheet_h - 40.0);
            // the title and the tools on one row when they fit (about 900 points), else the tools on a row under it
            let one_row = ui.available_width() >= 900.0;
            let tools = |this: &mut Self, ui: &mut egui::Ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("OPEN FOLDER").clicked() {
                        open_in_explorer(&game.join("mods"));
                    }
                    // 1.4.1: friends online need the release's mods in one order ("game data differs")
                    if ui.button("RESET ORDER").on_hover_text("Puts the release's mods back in the release's own order (your own mods stay where they are). Friends playing together need the same order.").clicked() {
                        if let Some(r) = this.data.as_ref().map(|d| reset_release_order(&game, &d.state)) {
                            this.say(r);
                            this.reload_mods();
                        }
                    }
                    if ui.button("ALL OFF").clicked() {
                        this.save_rows(mods.iter().map(|m| (m.id.clone(), false)).collect());
                    }
                    if ui.button("ALL ON").clicked() {
                        this.save_rows(mods.iter().map(|m| (m.id.clone(), true)).collect());
                    }
                    // the search box takes what is left, between 120 and 170 points
                    let w = (ui.available_width() - 8.0).clamp(120.0, 170.0);
                    ui.add(egui::TextEdit::singleline(&mut this.search).hint_text("search").desired_width(w));
                });
            };
            ui.horizontal(|ui| {
                ui.label(bold("MOD LIBRARY", 26.0).color(INK));
                if mods.is_empty() && !workshop.is_empty() {
                    ui.label(type_(format!("{} Workshop", workshop.len()), 14.0).color(MUTED));
                } else {
                    ui.label(type_(format!("{n_on} of {} on", mods.len()), 14.0).color(MUTED));
                }
                if one_row {
                    tools(self, ui);
                }
            });
            if !one_row {
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| tools(self, ui));
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0_f32, INK));
            ui.add(egui::Label::new(type_("Top to bottom is the load order: the lower mod wins when two carry the same file. Changes apply when the game next starts.", 12.5).color(MUTED)).wrap());
            ui.add_space(8.0);
            if mods.is_empty() && workshop.is_empty() && !home_mods.as_ref().is_some_and(|h| !h.1.is_empty()) {
                ui.label("No mods yet. Use SET UP MODS on the Start page, or add your own there.");
                return;
            }
            self.wardrobe_switch(ui);
            ui.add_space(5.0);
            // the detail column: 360 points, narrower on a narrow window so the list keeps at least half
            let detail_w = (ui.available_width() * 0.42).clamp(250.0, 360.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                // laid out from the right: the detail column first at the sheet's right edge, then the rule, then the
                // list takes what is left, so nothing can push past the sheet
                let list_h = ui.available_height();
                ui.allocate_ui_with_layout(Vec2::new(detail_w, list_h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    if mods.is_empty() && !workshop.is_empty() {
                        ui.set_width(detail_w);
                        ui.label(bold("WORKSHOP VEHICLES", 18.0).color(INK));
                        ui.label("Dirt Town manages these vehicles. The launcher’s load order only applies to launcher mods.");
                        ui.add_space(8.0);
                        ui.label("Subscribe on Steam and wait for the download to finish. Press Play to load new vehicles. Use the game’s Mods menu to turn them off or back on.");
                        if ui.button("OPEN WORKSHOP").clicked() {
                            self.workshop_filter.clear();
                            self.workshop_issues = false;
                            self.page = Page::Workshop;
                        }
                        return;
                    }
                    let shown = self.picked.as_ref().and_then(|p| mods.iter().find(|m| &m.id == p)).or(mods.first());
                    if let Some(m) = shown {
                        ui.set_width(detail_w);
                        // the mod's own picture, mods\<id>\preview.png, read once
                        let ctx = ui.ctx().clone();
                        let tex = self.previews.entry(m.id.clone()).or_insert_with(|| {
                            std::fs::read(game.join("mods").join(&m.id).join("preview.png")).ok().and_then(|b| png_image(&b))
                                .map(|img| ctx.load_texture(format!("preview_{}", m.id), img, egui::TextureOptions::LINEAR))
                        }).clone();
                        let meshes = self.meshes.entry(m.id.clone()).or_insert_with(|| crate::spawns::mod_meshes(&game, &m.id)).clone();
                        if self.mesh_pick.0 != m.id {
                            self.mesh_pick = (m.id.clone(), 0);
                            self.photo = false;
                        }
                        egui::ScrollArea::vertical().id_source("detail").show(ui, |ui| {
                            // a mesh the viewer cannot read (a newer format) falls back to the photo when there is one
                            let unreadable = tex.is_some() && self.model_key.starts_with(&format!("mod:{}:", m.id)) && matches!(self.model, Some(Err(_)));
                            if !meshes.is_empty() && !(self.photo && tex.is_some()) && !unreadable {
                                let i = self.mesh_pick.1.min(meshes.len() - 1);
                                let (name, path, look) = meshes[i].clone();
                                let key = format!("mod:{}:{name}", m.id);
                                self.want_model(key, move |k| {
                                    let b = crate::locked::read(&path).map_err(|x| format!("{name}: {x}"))?;
                                    crate::viewer::parse(&b, paint_of(look), k)
                                });
                                self.view_box(ui, Vec2::new(detail_w - 12.0, 250.0));
                                ui.horizontal_wrapped(|ui| {
                                    if meshes.len() > 1 {
                                        for (k, (n, _, _)) in meshes.iter().enumerate().take(8) {
                                            let label = n.trim_end_matches(".mesh").replace('_', " ").to_uppercase();
                                            if ui.selectable_label(k == i, type_(label, 11.5)).clicked() {
                                                self.mesh_pick.1 = k;
                                            }
                                        }
                                    }
                                    if tex.is_some() && ui.small_button(type_("PHOTO", 11.5)).clicked() {
                                        self.photo = true;
                                    }
                                });
                                ui.add_space(6.0);
                            } else if let Some(t) = &tex {
                                // a photo taped to the sheet: a white border, a slight shadow
                                let w = detail_w - 24.0;
                                let h = (w * t.size()[1] as f32 / t.size()[0].max(1) as f32).min(240.0);
                                let (r, _) = ui.allocate_exact_size(Vec2::new(w + 12.0, h + 12.0), egui::Sense::hover());
                                let p = ui.painter();
                                p.add(egui::epaint::Shadow { offset: Vec2::new(2.0, 3.0), blur: 6.0, spread: 0.0, color: Color32::from_black_alpha(70) }.as_shape(r, Rounding::same(1.0)));
                                p.rect_filled(r, Rounding::same(1.0), Color32::from_rgb(0xfb, 0xf8, 0xf0));
                                p.image(t.id(), r.shrink(6.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                if !meshes.is_empty() && !unreadable && ui.small_button(type_("3D VIEW", 11.5)).clicked() {
                                    self.photo = false;
                                }
                                ui.add_space(8.0);
                            }
                            ui.add(egui::Label::new(bold(m.card.name.to_uppercase(), 22.0).color(INK)).wrap());
                            let by = if m.card.author.is_empty() { String::new() } else { format!("by {}  ", m.card.author) };
                            ui.label(type_(format!("{by}version {}", if m.card.version.is_empty() { "?" } else { &m.card.version }), 12.5).color(MUTED));
                            ui.add_space(6.0);
                            // no build notes (2026-12-06, the user: "get rid of all this"); a real description stays
                            let note = { let l = m.card.description.to_ascii_lowercase(); l.contains("tools/") || l.contains(".py") || l.starts_with("full port") || l.contains("2026-") };
                            if !m.card.description.is_empty() && !note {
                                ui.add(egui::Label::new(RichText::new(&m.card.description).size(14.0)).wrap());
                                ui.add_space(8.0);
                            }
                            // only what a player needs: where it is, and what is wrong (2026-12-06, the user)
                            fact(ui, "FOLDER", &format!("mods\\{}  ({})", m.id, mb(m.bytes)), CREAM);
                            // where a mod's models came from is credited in CREDITS.md on GitHub, not shown here
                            if m.game_files {
                                fact(ui, "SHARING", "Built from another game's own files: left out of share packs.", RED);
                            }
                            for p in probs.iter().filter(|p| p.0 == m.id) {
                                fact(ui, "PROBLEM", &p.1, RED);
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui.button("OPEN FOLDER").clicked() {
                                    open_in_explorer(&game.join("mods").join(&m.id));
                                }
                                if ui.button(RichText::new("REMOVE ...").color(RED)).clicked() {
                                    self.confirm = Confirm::RemoveMod(m.id.clone());
                                }
                            });
                        });
                    }
                });
                // a rule between the list and the detail
                let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, list_h), egui::Sense::hover());
                ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0_f32, LINE));
                let list_w = ui.available_width();
                ui.allocate_ui_with_layout(Vec2::new(list_w, list_h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    // nothing in the list draws past its column, under the detail (1.5.21)
                    let col = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(list_w, list_h));
                    ui.set_clip_rect(col.intersect(ui.clip_rect()));
                    ui.set_max_width(list_w);
                    egui::ScrollArea::vertical().id_source("mods").auto_shrink([false, false]).max_width(list_w).show(ui, |ui| {
                        // the rows' width, inside the scroll bar
                        let row_w = ui.available_width().min(list_w - 14.0);
                        // Subscriptions are game-managed. Keep them out of the
                        // loader's ordering, enable-all and uninstall actions.
                        if workshop.iter().any(|m| m.matches(&needle)) {
                            ui.set_max_width(row_w);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(bold("STEAM WORKSHOP", 14.0).color(INK));
                                if ui.small_button("DETAILS").clicked() {
                                    self.workshop_filter = self.search.clone();
                                    self.workshop_issues = false;
                                    self.page = Page::Workshop;
                                }
                            });
                            ui.add(egui::Label::new(type_("Subscribe on Steam, then press Play. Find vehicles in Machines when you load a site.", 12.0).color(MUTED)).wrap());
                            for m in workshop.iter().filter(|m| m.matches(&needle)) {
                                ui.horizontal_wrapped(|ui| {
                                    let (status, col) = workshop_status(m);
                                    chip(ui, status, col);
                                    let title = m.vehicle_names.first().unwrap_or(&m.name);
                                    if ui.link(type_(title, 14.0).color(INK)).on_hover_text(&m.name).clicked() {
                                        self.workshop_filter = m.workshop_id.map(|id| id.to_string()).unwrap_or_default();
                                        self.workshop_issues = false;
                                        self.page = Page::Workshop;
                                    }
                                });
                            }
                            if !mods.is_empty() {
                                ui.separator();
                                ui.label(bold("LAUNCHER MODS", 14.0).color(INK));
                            }
                        }
                        for (i, m) in mods.iter().enumerate() {
                            if !needle.is_empty() && !m.card.name.to_lowercase().contains(&needle) && !m.id.contains(&needle) {
                                continue;
                            }
                            let picked = self.picked.as_deref() == Some(m.id.as_str()) || (self.picked.is_none() && i == 0);
                            let trouble = probs.iter().any(|p| p.0 == m.id);
                            let mut pick_this = false;
                            let fr = egui::Frame::none().fill(if picked { TICKET } else { Color32::TRANSPARENT }).inner_margin(egui::Margin::symmetric(6.0, 3.0));
                            let resp = fr.show(ui, |ui| {
                                ui.set_width(row_w - 12.0);
                                ui.horizontal(|ui| {
                                    let mut on = m.on;
                                    if ui.checkbox(&mut on, "").changed() {
                                        act = Some((i, 0));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if picked {
                                            // move it in the load order: only on the chosen row, so the list stays quiet
                                            if ui.add_enabled(i + 1 < mods.len(), egui::Button::new(type_("DOWN", 12.0)).small()).clicked() {
                                                act = Some((i, 2));
                                            }
                                            if ui.add_enabled(i > 0, egui::Button::new(type_("UP", 12.0)).small()).clicked() {
                                                act = Some((i, 1));
                                            }
                                        } else {
                                            ui.add(egui::Label::new(type_(&m.card.version, 11.5).color(MUTED)).truncate());
                                        }
                                        ui.add_space(6.0);
                                        // the tags, right to left; a long one is shortened when the row is narrow, and the name
                                        // always keeps 120 points
                                        let mut tags: Vec<(&str, &str, Color32, Option<String>)> = Vec::new();
                                        if trouble {
                                            tags.push(("PROBLEM", "PROBLEM", RED, None));
                                        }
                                        if native_here.contains(&m.id) {
                                            tags.push(("GAME MOD: MOVE WITH FIX MY INSTALL", "GAME MOD: MOVE", AMBER, Some("This game build loads game mods (format 2) only from your game data folder. FIX MY INSTALL moves it there after asking.".to_string())));
                                        }
                                        if let Some(x) = &m.locked {
                                            // a locked mod (official pack); a public build cannot read it
                                            match x {
                                                None => tags.push(("PROTECTED", "PROTECTED", MUTED, Some("Encrypted so it can't be re-uploaded. Works normally.".to_string()))),
                                                Some(why) => tags.push(("PROTECTED: NEEDS THE OFFICIAL LAUNCHER", "NEEDS OFFICIAL", RED, Some(why.clone()))),
                                            }
                                        }
                                        if let Some(l) = &loaded {
                                            let was = l.contains(&m.id);
                                            if m.on != was {
                                                tags.push(if m.on { ("ON AFTER RESTART", "ON AFTER RESTART", AMBER, None) } else { ("OFF AFTER RESTART", "OFF AFTER RESTART", AMBER, None) });
                                            }
                                        }
                                        for (long, short, col, tip) in tags.into_iter().rev() {
                                            let room = ui.available_width() - 120.0;
                                            let text = if chip_width(ui, long) <= room { long } else if chip_width(ui, short) <= room { short } else { continue };
                                            let r = chip(ui, text, col);
                                            match tip {
                                                Some(t) => { r.on_hover_text(if text == long { t } else { format!("{long}. {t}") }); }
                                                None if text != long => { r.on_hover_text(long); }
                                                None => {}
                                            }
                                        }
                                        // the name picks the row; the tick box and UP / DOWN take their own clicks (2026-12-07: a click
                                        // area over the whole row, added after them, took every click, so one mod could not be ticked)
                                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            let nr = ui.add(egui::Label::new(bold(m.card.name.to_uppercase(), 15.0).color(if m.on { INK } else { MUTED })).truncate().sense(egui::Sense::click()));
                                            if nr.clicked() {
                                                pick_this = true;
                                            }
                                            if nr.hovered() && !picked {
                                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                        });
                                    });
                                });
                            }).response;
                            // the register's ruled line under each row
                            let y = resp.rect.bottom();
                            ui.painter().line_segment([egui::pos2(resp.rect.left(), y), egui::pos2(resp.rect.right(), y)], Stroke::new(1.0_f32, LINE));
                            if pick_this {
                                self.picked = Some(m.id.clone());
                            }
                        }
                        // the game's own mods in the data home (1.5.18): the game loads them itself, so they are shown
                        // here read only, with no tick box and no place in the load order
                        if let Some((home, gm)) = home_mods.as_ref().filter(|h| !h.1.is_empty()) {
                            ui.add_space(10.0);
                            ui.set_max_width(row_w);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(bold("GAME MODS IN YOUR GAME DATA FOLDER", 14.0).color(INK));
                                if ui.small_button("OPEN FOLDER").clicked() {
                                    open_in_explorer(&home.join("mods"));
                                }
                            });
                            ui.add(egui::Label::new(type_("These are local mods. On supported Workshop builds, joining downloads the host's game mods for that session. All players still need matching launcher tools.", 12.0).color(MUTED)).wrap());
                            for g in gm {
                                if !needle.is_empty() && !g.name.to_lowercase().contains(&needle) && !g.id.contains(&needle) {
                                    continue;
                                }
                                let resp = egui::Frame::none().inner_margin(egui::Margin::symmetric(6.0, 3.0)).show(ui, |ui| {
                                    ui.set_width(row_w - 12.0);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.add(egui::Label::new(type_(&g.version, 11.5).color(MUTED)).truncate());
                                        ui.add_space(6.0);
                                        chip(ui, "GAME MOD", MUTED).on_hover_text(format!("<your number>\\mods\\{}, {} files, {}", g.id, g.files, mb(g.bytes)));
                                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                            ui.add(egui::Label::new(bold(g.name.to_uppercase(), 15.0).color(INK)).truncate());
                                        });
                                    });
                                }).response;
                                let y = resp.rect.bottom();
                                ui.painter().line_segment([egui::pos2(resp.rect.left(), y), egui::pos2(resp.rect.right(), y)], Stroke::new(1.0_f32, LINE));
                            }
                        }
                    });
                });
            });
        });
        if let Some((i, what)) = act {
            let mut rows: Vec<(String, bool)> = mods.iter().map(|m| (m.id.clone(), m.on)).collect();
            match what {
                0 => rows[i].1 = !rows[i].1,
                1 => rows.swap(i, i - 1),
                _ => rows.swap(i, i + 1),
            }
            self.picked = Some(rows[match what { 1 => i - 1, 2 => i + 1, _ => i }].0.clone());
            // a mod's needs (1.3.7, deps.rs): switching one on switches on what its machines draw from; switching
            // off what an enabled mod needs asks first
            let deps = self.data.as_ref().map(|d| d.deps.clone()).unwrap_or_default();
            let id = rows.iter().find(|r| Some(&r.0) == self.picked.as_ref()).map(|r| r.0.clone()).unwrap_or_default();
            if what == 0 && rows.iter().any(|r| r.0 == id && !r.1) {
                let left = crate::deps::needing(&id, &rows, &deps);
                if !left.is_empty() {
                    self.confirm = Confirm::TurnOff(id, left);
                    return;
                }
            }
            let added = if what == 0 { crate::deps::turn_on_needs(&mut rows, &deps, &mods, &id) } else { Vec::new() };
            self.save_rows(rows);
            if !added.is_empty() {
                let names: Vec<String> = added.iter().map(|a| mods.iter().find(|m| &m.id == a).map(|m| m.card.name.clone()).unwrap_or_else(|| a.clone())).collect();
                self.toast = (format!("Also switched on: {} (the machines of a mod you switched on draw their models from it).", names.join(", ")), false);
            }
        }
    }

    /// 1.5.25: looks again for a base pack downloaded by hand, and whether the base pack is nowhere (after the mods
    /// load and after the update check answers: a few directory reads).
    fn look_for_base(&mut self) {
        let (Some(game), Some(d)) = (self.game.clone(), &self.data) else { return };
        // only when a base pack is wanted: the release offers one, or its mods pack needs one that is nowhere
        let gone = self.update.as_ref().is_some_and(|u| crate::updater::base_missing_before_update(u, &game, &d.state));
        let wanted = gone || self.update.as_ref().is_some_and(|u| u.base.is_some());
        self.found_base = if wanted { crate::updater::found_base(self.update.as_ref(), &game) } else { None };
        self.base_gone = gone && self.found_base.is_none();
    }
    /// 1.5.25 (a player's screenshot: the base pack dropped in the game folder, UPDATE said "missing" after a
    /// 273 MB download): a base pack found somewhere else, with USE IT; or, when it is nowhere, what to get and where.
    fn base_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.job.is_some();
        if let Some(found) = self.found_base.clone() {
            let name = found.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let size = std::fs::metadata(&found).map_or(0, |m| m.len());
            let at = found.parent().map(|p| p.display().to_string()).unwrap_or_default();
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", "Found the models and maps pack", false);
                ui.add(egui::Label::new(type_(format!("{name} ({}) is in {at}. The launcher needs it in its own folder. USE IT moves it there and sets up the mods, with no download.", mb(size)), 13.5).color(INK)).wrap());
                ui.add_space(6.0);
                if big_button(ui, "USE IT", AMBER, INK, !busy) {
                    let (Some(game), rel) = (self.game.clone(), self.update.clone()) else { return };
                    self.auto_setup_attempted = true;
                    self.cancel.store(false, Ordering::Relaxed);
                    self.restart.store(false, Ordering::Relaxed);
                    let (cancel, restart) = (self.cancel.clone(), self.restart.clone());
                    self.run_job("Setting up", move |pr| {
                        let (said, again) = crate::updater::use_found_base(&found, rel.as_ref(), &game, pr, &cancel)?;
                        restart.store(again, Ordering::Relaxed);
                        Ok(said)
                    });
                }
            });
            ui.add_space(16.0);
        } else if self.base_gone {
            let dir = crate::updater::exe_dir().ok();
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", "Models and maps pack missing", false);
                ui.add(egui::Label::new(type_(crate::updater::missing_base_message(dir.as_deref()), 13.5).color(RED)).wrap());
                ui.add_space(6.0);
                ui.hyperlink_to("Get the verified base pack from GitHub", "https://github.com/Componentopierce/dirttown-launcher/releases/tag/v1.5.24-packs");
                if ui.add_enabled(!busy,egui::Button::new("Retry detection")).clicked(){self.check_for_updates()}
                if let Some(dir) = dir {
                    if ui.add_enabled(!busy, egui::Button::new("OPEN FOLDER")).clicked() {
                        open_in_explorer(&dir);
                    }
                }
            });
            ui.add_space(16.0);
        }
    }

    /// The update ticket on the Start page: what the new release brings, UPDATE and LATER. Nothing downloads before
    /// UPDATE (updater.rs).
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let Some(u) = self.update.clone() else { return };
        // the base pack is nowhere (1.5.25): the mods pack alone cannot be set up, so only a new launcher is offered
        if self.update_later || (self.base_gone && !u.newer_launcher()) {
            return;
        }
        let launcher_only = self.base_gone || (u.newer_launcher() && self.data.as_ref().is_some_and(|d|d.state.stock_game().is_none()));
        let busy = self.job.is_some();
        paper(ui, TICKET, |ui| {
            ui.set_width(ui.available_width());
            let head = if u.newer_launcher() { format!("Update {} ready", u.version_text()) } else { "New mods ready".to_string() };
            step_head(ui, "", &head, false);
            let mut what = Vec::new();
            if let Some(p) = &u.base {
                what.push(format!("the models and maps pack ({})", mb(p.size)));
            }
            if launcher_only && self.cfg.auto_setup_mods!=Some(false) {
                ui.label("After restart the launcher will check for compatible mods and finish setup.");
            }
            if let Some(p) = u.pack.as_ref().filter(|_| !launcher_only) {
                what.push(format!("the mods pack ({})", mb(p.size)));
            }
            if u.newer_launcher() {
                what.push(format!("launcher {} ({}; it restarts itself)", u.version_text(), mb(u.launcher.as_ref().map_or(0, |a| a.size))));
            }
            ui.label(type_(format!("{} brings {}. Close the game first.", if u.name.is_empty() { &u.tag } else { &u.name }, what.join(" and ")), 13.5).color(INK));
            ui.add_space(6.0);
            // test switch: DT_LAUNCHER_PRESS_UPDATE=<file> presses UPDATE once if that file is there (and deletes it)
            let test_press = !busy && std::env::var_os("DT_LAUNCHER_PRESS_UPDATE").map(PathBuf::from).map_or(false, |f| f.is_file() && std::fs::remove_file(&f).is_ok());
            ui.horizontal(|ui| {
                if big_button(ui, "UPDATE", AMBER, INK, !busy) || test_press {
                    self.start_update(u.clone(), launcher_only);
                }
                ui.add_space(10.0);
                if ui.add_enabled(!busy, egui::Button::new("LATER")).clicked() {
                    self.update_later = true;
                }
            });
        });
        ui.add_space(16.0);
    }

    /// The Start page's once-only notes (1.3.6): what's new after an update, and a first-run tip pointing at Help.
    fn start_notes(&mut self, ui: &mut egui::Ui) {
        let me = env!("CARGO_PKG_VERSION");
        if self.whats_new {
            let notes = crate::notes::bundled(me);
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", &format!("What's new in {me}"), false);
                if let Some(v) = &notes {
                    notes_body(ui, v);
                }
                ui.add_space(10.0);
                if ui.button("ALL RELEASE NOTES").clicked() {
                    self.page = Page::Notes;
                }
                if ui.button("GOT IT").clicked() {
                    self.whats_new = false;
                    self.cfg.seen_version = me.to_string();
                    if self.persist {
                        if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                    }
                }
            });
            ui.add_space(16.0);
        } else if !self.cfg.tip_seen && self.shot.is_none() || std::env::var_os("DT_LAUNCHER_SHOW_TIP").is_some() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("NEW HERE?", 18.0).color(INK));
                ui.add(egui::Label::new(RichText::new("Set up the mods below, then press PLAY. To put a mod machine on a map, use the Maps page. Everything else: the Help page.").size(14.0).color(INK)).wrap());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("OPEN HELP").clicked() {
                        self.page = Page::Help;
                        self.cfg.tip_seen = true;
                        if self.persist {
                            if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                        }
                    }
                    if ui.button("GOT IT").clicked() {
                        self.cfg.tip_seen = true;
                        if self.persist {
                            if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                        }
                    }
                });
            });
            ui.add_space(16.0);
        }
    }

    /// The Help page (1.3.6): what players asked most, short, in the launcher's look.
    /// Every version's notes, newest first, from the CHANGES.md built into this launcher (1.5.22: grouped short
    /// bullets; this launcher's version open on its own card, every earlier one a line of the register below it that
    /// opens in place).
    fn notes_page(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "RELEASE NOTES");
        ui.add_space(6.0);
        let me = env!("CARGO_PKG_VERSION");
        let all = crate::notes::bundled_upto(crate::updater::own_version());
        let open = self.notes_open.get_or_insert_with(|| all.first().map(|v| v.version.clone()).into_iter().collect());
        if std::env::var_os("DT_LAUNCHER_NOTES_OPEN").is_some_and(|v| v == "all") {
            open.extend(all.iter().map(|v| v.version.clone()));
        }
        let mut area = egui::ScrollArea::vertical().id_source("notes").auto_shrink([false, false]);
        if let Some(y) = std::env::var("DT_LAUNCHER_NOTES_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
            area = area.vertical_scroll_offset(y); // a test switch, for shots of the earlier versions
        }
        area.show(ui, |ui| {
            let Some((first, rest)) = all.split_first() else { return };
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                notes_head(ui, first, first.version == me, None);
                ui.add_space(2.0);
                notes_body(ui, first);
            });
            ui.add_space(16.0);
            if rest.is_empty() {
                return;
            }
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                // the title and OPEN ALL / CLOSE ALL on one row of the sheet's own width
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::hover());
                ui.painter().text(row.left_center(), egui::Align2::LEFT_CENTER, "EARLIER VERSIONS", egui::FontId::new(18.0, egui::FontFamily::Name(BOLD.into())), INK);
                let any_open = rest.iter().any(|v| open.contains(&v.version));
                let b = egui::Rect::from_min_max(egui::pos2(row.right() - 112.0, row.top()), row.right_bottom());
                if ui.put(b, egui::Button::new(if any_open { "CLOSE ALL" } else { "OPEN ALL" })).clicked() {
                    for v in rest {
                        if any_open { open.remove(&v.version); } else { open.insert(v.version.clone()); }
                    }
                }
                ui.add_space(4.0);
                for v in rest {
                    let is_open = open.contains(&v.version);
                    if notes_head(ui, v, v.version == me, Some(is_open)).clicked() {
                        if is_open { open.remove(&v.version); } else { open.insert(v.version.clone()); }
                    }
                    if is_open {
                        notes_body(ui, v);
                        ui.add_space(10.0);
                    }
                }
            });
            ui.add_space(12.0);
        });
    }

    fn help_page(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "HELP");
        ui.add_space(6.0);
        let section = |ui: &mut egui::Ui, title: &str, lines: &[&str]| {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", title, false);
                for l in lines {
                    ui.add(egui::Label::new(RichText::new(*l).size(14.5).color(INK)).wrap());
                    ui.add_space(3.0);
                }
            });
            ui.add_space(12.0);
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            section(ui, "Getting machines into the game", &[
                "On a mod map they are already there: Feature Yard, Flower Hill Quarries and the others have the mod machines parked near the start.",
                "On any other map: the Maps page. Pick a machine, pick the map, press ADD TO MAP, then PLAY THIS MAP (or start the game and pick that map).",
                "A saved game keeps the machines it had. If an added machine doesn't show, start that map fresh (a new game on it).",
                "In the game you can also buy machines at the Forward Station shop on a site.",
                "Machines added on the Maps page can be put away and brought back at the Forward Station like the map's own. To take one off the map for good, press REMOVE on the Maps page.",
            ]);
            section(ui, "Spawning machines in game", &[
                "Press ` (the key left of 1), or on the pad left stick click and right stick click together, to open the spawner. Pick a machine and press BRING TO ME, or AT THE STATION on a map with a Forward Station. It costs nothing.",
                "To put a machine away, stand by it and open the spawner: the NEAR YOU row names it (Page Up / Page Down, or LB / RB, steps to another) and Delete (pad: X) puts it away after a confirm. A machine put away can be fetched back from the Forward Station board.",
                "In the panel: arrow keys move and change tab (MACHINES, ATTACHMENTS, TRAILERS), Enter picks, Tab switches BRING TO ME and AT THE STATION, Backspace or Esc closes. On the pad: d-pad, A picks, Y switches BRING TO ME and AT THE STATION, B closes. The mouse works too.",
                "To change the key, open dt_spawner_user.toml in the game's data home (%APPDATA%\\Dirt Town\\<number>, where dt_beeper_user.toml is; the game writes it on its first start) and set key = \"f6\", say: `, insert, home, end, pageup, pagedown, pause, scrolllock, backslash, f1 to f12 or a letter. pad = false turns off the two-stick-click shortcut.",
                "Online, only the host can spawn machines for now.",
            ]);
            section(ui, "Playing with friends", &[
                "Everyone needs exactly the same mods: the same launcher and pack version, ALL ON, nothing extra added, and the same Steam branch.",
                "The game turns away a friend whose mod files differ in any way, even a changed Tools setting.",
                "Machines added on the Maps page count too: everyone needs the same ones on the same maps, or none.",
                "Join from the game's start screen (Join a game) rather than a Steam invite link: a slow start can time out.",
                "Someone turned away? Both of you open Problems, press COPY REPORT and compare the mods lines.",
            ]);
            section(ui, "PROTECTED mods", &[
                "The mods in the pack are encrypted so they can't be re-uploaded elsewhere. They work normally: a ticked mod loads. There is nothing to unlock.",
                "They only open with the official launcher from the releases page.",
            ]);
            section(ui, "Steam branches and game updates", &[
                "The mods support Steam build 27535554 and earlier compatible builds. Mods stay off if Steam installs an unknown build. Press UPDATE to check for a compatible release.",
                "To go back to the normal branch: in Steam, right-click Dirt Town, Properties, Betas, choose None, let it update.",
            ]);
            section(ui, "Help and bugs", &[
                "Ask in the Dirt Town Discord, where you found the launcher.",
                "Something broken? Open the Problems page and press COPY REPORT, then paste it in Discord. It has no user name or Steam id in it.",
            ]);
        });
    }

    fn report(&self) -> String {
        match &self.game {
            Some(g) => report_for(g),
            None => scrub(&format!("Dirt Town launcher {} / sideloader {SIDELOADER_VERSION}
no game folder picked
", env!("CARGO_PKG_VERSION"))),
        }
    }

    /// RESTORE A SAVE (1.3.7): the saves the game set aside in its backup folder, newest first, each with RESTORE.
    fn saves_card(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("RESTORE A SAVE").size(12.0).color(MUTED));
            ui.add(egui::Label::new(RichText::new("When the game refuses a save because its map changed, and now and then when it saves over an older one, it keeps the old save in its backup folder. (A new game on a map does not: it starts a second save slot and keeps the first.) Pick one to put it back. Close the game first. Play it on the same Steam branch and with the same mods it was made with, or the game sets it aside again. If Steam asks about a Cloud conflict, pick the local files.").size(13.0).color(INK)).wrap());
            ui.add_space(4.0);
            let list = crate::spawns::backups(&game);
            if list.is_empty() {
                ui.label(type_("No saves in the game's backup folder.", 12.5).color(MUTED));
            }
            let mut pick: Option<usize> = None;
            egui::ScrollArea::vertical().id_source("backups").max_height(220.0).show(ui, |ui| {
                for (i, b) in list.iter().enumerate().take(60) {
                    ui.horizontal(|ui| {
                        self.desk.backup_photo(ui,b);
                        if ui.button("RESTORE").clicked() {
                            pick = Some(i);
                        }
                        ui.label(bold(b.save_name.trim_end_matches(".save").replace('_', " ").to_uppercase(), 14.0).color(INK));
                        ui.label(type_(format!("set aside {}  ({})", b.when, mb(b.bytes)), 12.5).color(MUTED));
                    });
                }
            });
            if let Some(i) = pick {
                let r = crate::spawns::restore_save(&game, &list[i]);
                self.say(r);
            }
            if ui.button("OPEN THE BACKUP FOLDER").clicked() {
                if let Some(h) = crate::spawns::homes_all(&game).first() {
                    open_in_explorer(&h.join("backup"));
                }
            }
        });
    }

    fn wardrobe_switch(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        match crate::wardrobe::enabled(&game) {
            Ok(mut on) => {
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(self.job.is_none(), egui::Checkbox::new(&mut on,
                        "Player customization (Crew Locker)")).changed() {
                        self.say(crate::wardrobe::set(&game, on));
                    }
                    ui.label(type_("Ctrl+U in game. Off shows stock outfits on this PC and keeps your saved look.", 12.5).color(MUTED));
                });
            }
            Err(e) => { ui.label(type_(format!("Unable to read dt_wardrobe.txt ({e})"), 12.5).color(RED)); }
        }
    }

    fn radio_card(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.as_ref() else { return };
        let dir = game.join("mods/dt_tools");
        if !dir.is_dir() { return; }
        let mut on = crate::radio_keep::enabled(&dir);
        let mut result = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("PORTABLE RADIO").size(12.0).color(MUTED));
            if ui.add_enabled(self.job.is_none(), egui::Checkbox::new(&mut on, "Enable portable radio")).changed() {
                result = Some(crate::radio_keep::set_enabled(&dir, on)
                    .map(|_| "Radio setting saved. Restart Dirt Town to apply it.".to_string())
                    .map_err(|e| format!("Could not save the radio setting. {e}")));
            }
            ui.label(type_("Turn this off to disable radio sound, menus and shortcuts on this PC. Restart the game after changing it.", 12.5).color(MUTED));
        });
        ui.add_space(8.0);
        if let Some(r) = result { self.say(r); }
    }

    /// Backup beepers (1.3.7, the plug-in's beeper.rs): on or off and their volume, in dt_beeper_user.toml in the data
    /// home (outside the data stamp, so friends may differ). The plug-in rereads it every 2 s; F5 or pad Y + Back flips it.
    fn beeper_card(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let Some(home) = beeper_home(&game) else { return };
        let f = home.join("dt_beeper_user.toml");
        let t: toml::Table = std::fs::read_to_string(&f).ok().and_then(|t| t.parse().ok()).unwrap_or_default();
        let mut muted = t.get("muted").and_then(|v| v.as_bool()).unwrap_or(false);
        let mut vol = t.get("volume").and_then(|v| v.as_float().or_else(|| v.as_integer().map(|n| n as f64))).unwrap_or(1.0) as f32;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("BACKUP BEEPERS").size(12.0).color(MUTED));
            let mut on = !muted;
            let a = ui.checkbox(&mut on, "Play the reverse beepers").changed();
            let b = ui.add_enabled(on, egui::Slider::new(&mut vol, 0.0..=1.0).text("volume")).changed();
            ui.label(type_("In the game: F5, or hold Y and press Back. Only on this PC: friends can have theirs different.", 12.5).color(MUTED));
            if a || b {
                muted = !on;
                let _ = std::fs::write(&f, format!("# backup beepers, written by the launcher's Settings page (F5 / pad Y + Back in the game flips muted)\nmuted = {muted}\nvolume = {:.2}\n", vol.clamp(0.0, 1.0)));
            }
        });
    }

    /// Classic excavator keys (1.5.19, classic_keys.rs + the plug-in's classic_keys.rs on build 27290801): the
    /// excavator keyboard from before the December 10 update as the game's default keys, per player (a switch file in
    /// every account's data home, outside the data stamp, so friends may differ).
    fn classic_keys_card(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let homes = crate::spawns::homes_all(&game);
        if homes.is_empty() {
            return;
        }
        let was = homes.iter().all(|h| crate::classic_keys::is_on(h));
        let own: usize = homes.iter().map(|h| crate::classic_keys::own_excavator_keys(h).len()).sum();
        let mut said = None;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("OLD EXCAVATOR KEYS").size(12.0).color(MUTED));
            let mut on = was;
            if ui.checkbox(&mut on, "Old excavator keys (before the Dec 10 update)").changed() {
                let mut r = Ok(String::new());
                for h in &homes {
                    r = crate::classic_keys::set(h, on);
                    if r.is_err() {
                        break;
                    }
                }
                said = Some(r);
            }
            ui.label(type_("On: the game's Controls page shows these as the excavator's default keys. Shift + W A S D drives, the arrows lift and curl, Shift + arrows work the thumb or rotator, Alt + arrows the gripper; W A S D still slew and work the stick. You can still change any key there. Works from the next start of the game, with the launcher's mods set up; in the game, F2 flips old / new at once. Only on this PC: friends can have theirs different.", 12.5).color(MUTED));
            if own > 0 {
                ui.add_space(4.0);
                ui.label(type_(format!("You changed {own} excavator key(s) yourself in the game. Your own keys always win over the defaults."), 12.5).color(INK));
                if ui.button("CLEAR MY EXCAVATOR KEYS (the file is backed up)").clicked() {
                    let mut r = Ok(String::new());
                    let running = crate::core::game_running(&game);
                    if running {
                        r = Err("Close the game first: it writes its keys back while it runs.".to_string());
                    }
                    for h in homes.iter().filter(|_| !running) {
                        if !crate::classic_keys::own_excavator_keys(h).is_empty() {
                            r = crate::classic_keys::clear_own_excavator_keys(h);
                            if r.is_err() {
                                break;
                            }
                        }
                    }
                    said = Some(r);
                }
            }
        });
        if let Some(r) = said {
            self.say(r);
        }
    }

    /// Asks for a model; read on a worker thread unless it is the one already shown or coming.
    fn want_model(&mut self, key: String, f: impl FnOnce(u64) -> Res<crate::viewer::Model> + Send + 'static) {
        if self.model_key == key {
            return;
        }
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        let k64 = h.finish() | 1;
        self.model_key = key.clone();
        self.model = None;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send((key, f(k64)));
        });
        self.model_rx = Some(rx);
        if !self.view_fixed {
            self.orbit = Default::default();
        }
    }
    fn poll_model(&mut self) {
        if let Some(rx) = &self.model_rx {
            if let Ok((k, r)) = rx.try_recv() {
                if k == self.model_key {
                    self.model = Some(r.map(Arc::new));
                }
                self.model_rx = None;
            }
        }
    }
    /// The 3D view as a photo taped to the sheet: a white border, a slight shadow, the model turning on graph paper.
    fn view_box(&mut self, ui: &mut egui::Ui, size: Vec2) {
        self.poll_model();
        let (outer, _) = ui.allocate_exact_size(size + Vec2::splat(12.0), egui::Sense::hover());
        let p = ui.painter();
        p.add(egui::epaint::Shadow { offset: Vec2::new(2.0, 3.0), blur: 6.0, spread: 0.0, color: Color32::from_black_alpha(70) }.as_shape(outer, Rounding::same(1.0)));
        p.rect_filled(outer, Rounding::same(1.0), Color32::from_rgb(0xfb, 0xf8, 0xf0));
        let inner = outer.shrink(6.0);
        let paper = Color32::from_rgb(0xf3, 0xec, 0xda);
        let grid = Color32::from_rgba_unmultiplied(0x55, 0x70, 0x80, 22);
        match &self.model {
            Some(Ok(m)) => {
                let m = m.clone();
                let mut orbit = self.orbit;
                let spin = ui.allocate_ui_at_rect(inner, |ui| crate::viewer::show(ui, &self.renderer, &m, &mut orbit, inner.size(), INK, paper, grid)).inner;
                self.orbit = orbit;
                if spin {
                    ui.ctx().request_repaint();
                }
                let tris = if m.tris >= 1000 { format!("{}k", m.tris / 1000) } else { m.tris.to_string() };
                ui.painter().text(inner.left_bottom() + Vec2::new(8.0, -6.0), egui::Align2::LEFT_BOTTOM,
                    format!("{:.1} x {:.1} x {:.1} m   {tris} triangles", m.size[0], m.size[1], m.size[2]), egui::FontId::new(11.0, egui::FontFamily::Monospace), MUTED);
                ui.painter().text(inner.right_top() + Vec2::new(-8.0, 6.0), egui::Align2::RIGHT_TOP, "DRAG TO TURN  /  WHEEL TO ZOOM", egui::FontId::new(10.5, egui::FontFamily::Monospace), MUTED);
            }
            Some(Err(x)) => {
                ui.painter().rect_filled(inner, Rounding::same(1.0), paper);
                ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, format!("No model to show: {x}"), egui::FontId::new(12.0, egui::FontFamily::Monospace), MUTED);
            }
            None => {
                ui.painter().rect_filled(inner, Rounding::same(1.0), paper);
                ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, "Reading the model ...", egui::FontId::new(13.0, egui::FontFamily::Monospace), MUTED);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
    }

    fn load_maps(&mut self) {
        let Some(game) = self.game.clone() else { return };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let on = crate::spawns::on_mods(&game);
            let sites = crate::spawns::sites(&game, &on);
            let machines = crate::spawns::machines(&game, &on);
            let spawns = crate::spawns::read_spawns(&game);
            let _ = tx.send(MapsData { on, machines, sites, spawns });
        });
        self.maps_rx = Some(rx);
    }

    /// Put machines on any map (2026-12-06): pick a machine (seen live in 3D) and a map, add it; the list of what was
    /// added, each with a remove button. Everything goes into the launcher's own mod, mods\my_spawns.
    fn maps_page(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        if let Some(rx) = &self.maps_rx {
            if let Ok(d) = rx.try_recv() {
                self.maps = Some(d);
                self.maps_rx = None;
            }
        }
        if self.maps.is_none() && self.maps_rx.is_none() {
            self.load_maps();
        }
        let sheet_h = ui.available_height() - 4.0;
        let Some(d) = &self.maps else {
            sheet(ui, CARD, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("MACHINES ON MAPS", 26.0).color(INK));
                ui.label(type_("Reading the machines and the maps ...", 14.0).color(MUTED));
            });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
            return;
        };
        let machines = d.machines.clone();
        let sites = d.sites.clone();
        let spawns = d.spawns.clone();
        let on = d.on.clone();
        if self.map_machine.as_ref().map_or(true, |k| !machines.iter().any(|m| &m.key() == k)) {
            self.map_machine = machines.iter().find(|m| !m.from.is_empty()).or(machines.first()).map(|m| m.key());
        }
        if self.map_site.as_ref().map_or(true, |k| !sites.iter().any(|s| &s.id == k)) {
            self.map_site = sites.first().map(|s| s.id.clone());
        }
        let picked = self.map_machine.as_ref().and_then(|k| machines.iter().find(|m| &m.key() == k)).cloned();
        let site_id = self.map_site.clone().unwrap_or_default();
        if self.map_spot_for != site_id && !site_id.is_empty() {
            let text = crate::spawns::site_text(&game, &on, &site_id).map(|x| x.0).unwrap_or_default();
            let (x, z, yaw) = crate::spawns::start_spot(&text);
            let n = spawns.iter().filter(|s| s.site == site_id).count() as f64;
            // beside the start, a little apart from each other
            self.map_spot = (x + 10.0 + 9.0 * n, z + 8.0, yaw);
            self.map_spot_for = site_id.clone();
        }
        let mut add: Option<crate::spawns::Spawn> = None;
        let mut remove: Option<usize> = None;
        let needle = self.map_search.to_lowercase();
        sheet(ui, CARD, false, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(sheet_h - 40.0);
            ui.horizontal(|ui| {
                ui.label(bold("MACHINES ON MAPS", 26.0).color(INK));
                ui.label(type_(format!("{} machines, {} maps", machines.len(), sites.len()), 14.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("OPEN FOLDER").clicked() {
                        let p = game.join("mods").join(crate::spawns::SPAWN_MOD);
                        open_in_explorer(if p.is_dir() { &p } else { &game });
                    }
                    // 1.5.21: the box takes what is left on a narrow window instead of being cut
                    let w = (ui.available_width() - 8.0).clamp(90.0, 170.0);
                    ui.add(egui::TextEdit::singleline(&mut self.map_search).hint_text(if w < 150.0 { "search" } else { "search machines" }).desired_width(w));
                });
            });
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0_f32, INK));
            ui.label(type_("Pick a machine and a map, then ADD TO MAP. It goes into the launcher's own mod (mods\\my_spawns), loaded last; no other mod's files are touched.", 12.5).color(MUTED));
            // 1.4.1: the game compares every mod file when a friend joins, my_spawns included
            ui.add(egui::Label::new(RichText::new("Playing online? Machines you add here change your mod files, and the game turns away a friend whose mods differ. Friends who join you need the same machines on the same maps, or remove yours before you host or join.").size(13.0).color(AMBER)).wrap());
            ui.add_space(4.0);
            let h = ui.available_height();
            ui.horizontal_top(|ui| {
                // the machines, as the site register
                ui.allocate_ui_with_layout(Vec2::new(300.0, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    egui::ScrollArea::vertical().id_source("map_machines").auto_shrink([false, false]).show(ui, |ui| {
                        let mut last_class = String::new();
                        for m in &machines {
                            if !needle.is_empty() && !m.name.to_lowercase().contains(&needle) && !m.kind.contains(&needle) && !m.class.contains(&needle) {
                                continue;
                            }
                            if m.class != last_class {
                                last_class = m.class.clone();
                                ui.add_space(6.0);
                                ui.label(type_(last_class.replace('_', " ").to_uppercase(), 12.0).color(AMBER));
                            }
                            let on_it = Some(m.key()) == self.map_machine;
                            let fr = egui::Frame::none().fill(if on_it { TICKET } else { Color32::TRANSPARENT }).inner_margin(egui::Margin::symmetric(6.0, 2.0));
                            let resp = fr.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(bold(m.name.to_uppercase(), 14.0).color(INK));
                            }).response.interact(egui::Sense::click());
                            let y = resp.rect.bottom();
                            ui.painter().line_segment([egui::pos2(resp.rect.left(), y), egui::pos2(resp.rect.right(), y)], Stroke::new(1.0_f32, LINE));
                            if resp.clicked() {
                                self.map_machine = Some(m.key());
                            }
                            if resp.hovered() && !on_it {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                        }
                    });
                });
                let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, h), egui::Sense::hover());
                ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0_f32, LINE));
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    egui::ScrollArea::vertical().id_source("map_right").auto_shrink([false, false]).show(ui, |ui| {
                        let w = ui.available_width().min(560.0);
                        if let Some(m) = &picked {
                            let mut paint=paint_of(m.paint);
                            if let Some(color)=self.desk.preview_color(&m.key()){paint.paint=color}
                            let key = format!("machine:{}:{:?}", m.key(),paint.paint);
                            let (g2, on2, m2) = (game.clone(), on.clone(), m.clone());
                            self.want_model(key, move |k| {
                                let b = crate::spawns::machine_mesh(&g2, &on2, &m2).ok_or_else(|| format!("{} is not in the mods or the game", m2.mesh))?;
                                crate::viewer::parse(&b, paint, k)
                            });
                            self.view_box(ui, Vec2::new(w - 12.0, 190.0));
                            ui.add_space(4.0);
                            ui.label(bold(m.name.to_uppercase(), 20.0).color(INK));
                            let from = if m.from.is_empty() { "the game".to_string() } else { format!("mod {}", m.from) };
                            ui.label(type_(format!("{}{}  from {from}", m.class.replace('_', " "), if m.kind.is_empty() { String::new() } else { format!(" \"{}\"", m.kind) }), 12.5).color(MUTED));
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(bold("MAP", 15.0).color(INK));
                                let cur = sites.iter().find(|s| s.id == site_id).map(|s| s.name.clone()).unwrap_or_default();
                                egui::ComboBox::from_id_source("map_site").selected_text(cur).width(250.0).show_ui(ui, |ui| {
                                    for s in &sites {
                                        let from = if s.from.is_empty() { "the game".to_string() } else { s.from.clone() };
                                        if ui.selectable_label(s.id == site_id, format!("{}   ({from})", s.name)).clicked() {
                                            self.map_site = Some(s.id.clone());
                                        }
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                ui.label(type_("X", 13.0).color(MUTED));
                                ui.add(egui::DragValue::new(&mut self.map_spot.0).speed(0.5).fixed_decimals(1));
                                ui.label(type_("Z", 13.0).color(MUTED));
                                ui.add(egui::DragValue::new(&mut self.map_spot.1).speed(0.5).fixed_decimals(1));
                                ui.label(type_("FACING", 13.0).color(MUTED));
                                ui.add(egui::DragValue::new(&mut self.map_spot.2).speed(1.0).range(-360.0..=360.0).suffix(" deg"));
                            });
                            ui.label(type_("Metres on the map; it starts beside where you start. Move it if it lands in a tree.", 11.5).color(MUTED));
                            if site_id.starts_with(crate::spawns::CUSTOM) {
                                let cur = sites.iter().find(|s| s.id == site_id).map(|s| s.name.clone()).unwrap_or_default();
                                ui.add(egui::Label::new(RichText::new(format!("Your own map: it shows in the game as \"{cur} + my machines\", a copy with its own saves. Your map stays as it is.")).size(13.0).color(AMBER)).wrap());
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if big_button(ui, "ADD TO MAP", INK, CARD, !site_id.is_empty()) {
                                    add = Some(crate::spawns::Spawn { site: site_id.clone(), class: m.class.clone(), kind: m.kind.clone(), file: m.file.clone(),
                                        x: self.map_spot.0, z: self.map_spot.1, yaw_deg: self.map_spot.2, name: m.name.clone(), extra: m.extra.clone() });
                                }
                                ui.add_space(8.0);
                                if ui.add_enabled(!site_id.is_empty() && self.job.is_none(), egui::Button::new(bold("PLAY THIS MAP", 16.0).color(INK)).min_size(Vec2::new(180.0, 60.0)))
                                    .on_hover_text("Starts the game straight on this map. It continues your save there if you have one.").clicked() {
                                    let (g,id,entries)=(game.clone(),site_id.to_string(),spawns.to_vec());
                                    self.run_job("Verifying official mods",move |_|play_map(&g,&id,&entries));
                                }
                            });
                        }
                        ui.add_space(14.0);
                        step_head(ui, "", "Added to maps", false);
                        if spawns.is_empty() {
                            ui.label(type_("Nothing yet. Every map is as its own mod made it.", 13.0).color(MUTED));
                        }
                        let mut by_site: Vec<&str> = spawns.iter().map(|s| s.site.as_str()).collect();
                        by_site.dedup();
                        for (i, s) in spawns.iter().enumerate() {
                            let site_name = sites.iter().find(|x| x.id == s.site).map(|x| x.name.clone()).unwrap_or_else(|| s.site.clone());
                            ui.horizontal(|ui| {
                                ui.label(bold(s.name.to_uppercase(), 14.0).color(INK));
                                ui.label(type_(format!("on {site_name} at {:.0}, {:.0}", s.x, s.z), 12.5).color(MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button(RichText::new("REMOVE").color(RED)).clicked() {
                                        remove = Some(i);
                                    }
                                });
                            });
                            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
                            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
                        }
                        if !spawns.is_empty() {
                            ui.add_space(6.0);
                            ui.label(type_("They stand near where you start on that map, from the next time the game starts. A saved game keeps them too: the map builds every machine, then puts back the saved ones. Machines added here can be put away and brought back at the Forward Station like the map's own.", 11.5).color(MUTED));
                        }
                    });
                });
            });
        });
        // one dirt bike and one snowmobile per map: the game removes a second at the start, so it is refused here
        if let Some(s) = &add {
            if let Some(why) = crate::spawns::mount_clash(&game, &crate::spawns::on_mods(&game), &s.site, &s.class, &spawns) {
                self.say(Err(why));
                add = None;
            }
        }
        if add.is_some() || remove.is_some() {
            let mut list = spawns.clone();
            if let Some(s) = add {
                list.push(s);
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            let r = crate::spawns::save_spawns(&game, &list, &machines);
            if r.is_ok() {
                self.map_spot_for.clear();
                self.maps = None;
                self.load_maps();
            }
            self.say(r);
            self.reload_mods();
        }
    }

    /// One sheet per kind of machine, keyboard and controller side by side (controls.rs).
    fn controls_page(&mut self, ui: &mut egui::Ui) {
        let sheets = crate::controls::SHEETS;
        let sheet_h = ui.available_height() - 4.0;
        sheet(ui, CARD, false, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(sheet_h - 40.0);
            ui.horizontal(|ui| {
                ui.label(bold("CONTROLS", 26.0).color(INK));
                ui.label(type_("keyboard and controller, with the mods' own keys", 14.0).color(MUTED));
            });
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(2.0_f32, INK));
            ui.add_space(4.0);
            self.classic_keys_card(ui); // also on Settings; here so players find it where the keys are
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (i, s) in sheets.iter().enumerate() {
                    let on = i == self.sheet;
                    let b = egui::Button::new(bold(s.title.to_uppercase(), 13.5).color(if on { INK } else { MUTED })).fill(if on { TICKET } else { CARD_HI })
                        .stroke(Stroke::new(if on { 1.6_f32 } else { 1.0_f32 }, if on { INK } else { LINE })).rounding(Rounding::same(2.0));
                    if ui.add(b).clicked() {
                        self.sheet = i;
                    }
                }
            });
            ui.add_space(8.0);
            let sh = &sheets[self.sheet.min(sheets.len() - 1)];
            egui::ScrollArea::vertical().id_source("controls").auto_shrink([false, false]).show(ui, |ui| {
                paper(ui, TICKET, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(bold(sh.title.to_uppercase(), 24.0).color(INK));
                    ui.label(type_(sh.covers, 12.5).color(MUTED));
                    ui.add_space(8.0);
                    let w = ui.available_width();
                    let (cw, ck) = (w * 0.42, w * 0.27);
                    let cap = |ui: &mut egui::Ui, t: &str, width: f32| {
                        ui.allocate_ui_with_layout(Vec2::new(width, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_width(width);
                            if t == "-" {
                                ui.label(type_("-", 13.0).color(MUTED));
                            } else {
                                egui::Frame::none().fill(CARD).stroke(Stroke::new(1.0_f32, INK)).rounding(Rounding::same(3.0)).inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                    .show(ui, |ui| { ui.add(egui::Label::new(type_(t, 13.0).color(INK)).wrap()); });
                            }
                        });
                    };
                    ui.horizontal(|ui| {
                        for (t, cwid) in [("WHAT IT DOES", cw), ("KEYS / MOUSE", ck), ("CONTROLLER", 120.0)] {
                            ui.allocate_ui_with_layout(Vec2::new(cwid, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_width(cwid);
                                ui.label(type_(t, 12.0).color(AMBER));
                            });
                        }
                    });
                    for (what, key, pad) in sh.rows {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
                        ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(Vec2::new(cw, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_width(cw);
                                ui.add(egui::Label::new(RichText::new(*what).size(14.0).color(INK)).wrap());
                            });
                            cap(ui, key, ck);
                            cap(ui, pad, (w - cw - ck - 16.0).max(80.0));
                        });
                    }
                    if !sh.notes.is_empty() {
                        ui.add_space(10.0);
                        for n in sh.notes {
                            ui.horizontal_top(|ui| {
                                ui.label(bold("NOTE", 12.5).color(RED));
                                ui.add(egui::Label::new(RichText::new(*n).size(13.0).color(CREAM)).wrap());
                            });
                            ui.add_space(4.0);
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(type_("Controller: the operator layout (the launcher's pad set-up). The same sheets are on GitHub as docs/CONTROLS.md.", 11.5).color(MUTED));
            });
        });
    }

    fn packs(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let Some(d) = &self.data else {
            ui.label("Reading the mods ...");
            return;
        };
        let (state, mods) = (d.state.clone(), d.mods.clone());
        let busy = self.job.is_some();
        banner_title(ui, "PACKS");
        ui.label(RichText::new("A pack is one .dtpack file holding mods and a list of every file's SHA-256. It never holds the game. Send it any way you like; this program sends nothing.").size(13.0).color(INK));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let page_w = ui.available_width() - 44.0;
            // ---------------- import
            card(ui, |ui| {
                ui.set_width(page_w);
                ui.set_max_width(page_w);
                ui.label(RichText::new("IMPORT A PACK").size(12.0).color(MUTED));
                ui.horizontal(|ui| {
                    if ui.button("Choose a pack file ...").clicked() {
                        let mut kinds: Vec<&str> = PACK_EXTENSIONS.to_vec();
                        kinds.push("zip");
                        if let Some(p) = rfd::FileDialog::new().add_filter("Dirt Town pack or mod .zip", &kinds).pick_file() {
                            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
                                self.open_zip(p);
                            } else {
                                self.open_pack(p);
                            }
                        }
                    }
                    ui.label(RichText::new("or drop a pack file or a mod .zip on this window").size(12.5).color(MUTED));
                });
                let (Some(path), Some(pack)) = (self.pack_path.clone(), self.pack.clone()) else { return };
                ui.label(RichText::new(path.display().to_string()).size(12.0).color(MUTED));
                let m = match pack {
                    Err(x) => {
                        ui.label(RichText::new(x).color(RED));
                        return;
                    }
                    Ok(m) => m,
                };
                ui.label(RichText::new(format!("{}{}", m.name, if m.author.is_empty() { String::new() } else { format!("  by {}", m.author) })).size(19.0).strong());
                ui.label(RichText::new(format!("{} mods, {}, for {} build {}", m.mods.len(), mb(m.mods.iter().map(|x| x.bytes).sum()), m.game.name, m.game.build)).color(MUTED));
                let fits = pack_fits(&m, &state);
                if let Err(x) = &fits {
                    ui.label(RichText::new(x).color(RED));
                }
                let installed: BTreeSet<&str> = mods.iter().map(|x| x.id.as_str()).collect();
                egui::ScrollArea::vertical().id_source("packmods").max_height(230.0).show(ui, |ui| {
                    for md in &m.mods {
                        ui.horizontal(|ui| {
                            let mut on = self.pack_pick.contains(&md.id);
                            if ui.checkbox(&mut on, "").changed() {
                                if on { self.pack_pick.insert(md.id.clone()); } else { self.pack_pick.remove(&md.id); }
                            }
                            ui.label(if md.name.is_empty() { &md.id } else { &md.name });
                            ui.label(RichText::new(format!("{}  {}", md.version, mb(md.bytes))).size(11.5).color(MUTED));
                            if installed.contains(md.id.as_str()) {
                                chip(ui, "REPLACES YOURS", AMBER);
                            }
                            if !md.plugins.is_empty() {
                                chip(ui, "PLUG-IN DLL", RED);
                            }
                            if !md.code.is_empty() {
                                chip(ui, "CODE", AMBER);
                            }
                            if md.third_party {
                                chip(ui, "3RD PARTY", MUTED);
                                ui.add(egui::Label::new(RichText::new(&md.source).size(11.0).color(MUTED)).truncate());
                            }
                        });
                    }
                });
                let has_dll = m.mods.iter().any(|x| self.pack_pick.contains(&x.id) && !x.plugins.is_empty());
                if has_dll {
                    ui.checkbox(&mut self.allow_plugins, RichText::new("This pack carries plug-in DLLs: program code that runs inside the game. I trust who made it.").color(RED));
                }
                let n = self.pack_pick.len();
                if ui.add_enabled(fits.is_ok() && n > 0 && !busy && (!has_dll || self.allow_plugins), egui::Button::new(RichText::new(format!("Import {n} mod(s)")).color(INK).strong()).fill(AMBER)).clicked() {
                    let (g, p, only, allow) = (game.clone(), path.clone(), self.pack_pick.iter().cloned().collect::<Vec<_>>(), self.allow_plugins);
                    self.run_job("Importing the pack", move |pr| {
                        let st = game_state(&g);
                        let r = import_pack(&g, &p, Some(&only), allow, &st, pr)?;
                        Ok(format!("Imported {} files ({}), every one matched the pack's SHA-256 list. Added {}, replaced {}{}.{}", r.files, mb(r.bytes), r.added.len(), r.replaced.len(), if r.removed.is_empty() { String::new() } else { format!(", removed {} (this pack no longer has {})", r.removed.join(", "), if r.removed.len() == 1 { "it" } else { "them" }) }, r.note.as_ref().map(|n| format!(" ({n})")).unwrap_or_default()))
                    });
                }
            });
            ui.add_space(10.0);
            // ---------------- export
            card(ui, |ui| {
                ui.set_width(page_w);
                ui.set_max_width(page_w);
                ui.label(RichText::new("EXPORT A PACK").size(12.0).color(MUTED));
                if mods.is_empty() {
                    ui.label("No mods installed.");
                    return;
                }
                if self.export_pick.is_none() {
                    self.export_pick = Some(mods.iter().filter(|m| m.on && !m.game_files).map(|m| m.id.clone()).collect());
                }
                let mut pick = self.export_pick.clone().unwrap();
                ui.horizontal(|ui| {
                    ui.label("Pack name");
                    ui.add(egui::TextEdit::singleline(&mut self.export_name).desired_width(240.0));
                    ui.label("Your name (optional)");
                    if ui.add(egui::TextEdit::singleline(&mut self.cfg.author).desired_width(160.0)).lost_focus() && self.persist {
                        if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                    }
                });
                ui.checkbox(&mut self.with_game_files, RichText::new("Also allow mods built from another game's own files (RoadCraft). Those are that game's assets: do not send them to anyone.").size(12.5));
                ui.horizontal(|ui| {
                    if ui.small_button("all that are on").clicked() {
                        pick = mods.iter().filter(|m| m.on && (!m.game_files || self.with_game_files)).map(|m| m.id.clone()).collect();
                    }
                    if ui.small_button("none").clicked() {
                        pick.clear();
                    }
                    if ui.small_button("only my own work").clicked() {
                        pick = mods.iter().filter(|m| m.on && !m.game_files && !m.third_party()).map(|m| m.id.clone()).collect();
                    }
                });
                egui::ScrollArea::vertical().id_source("exportmods").max_height(250.0).show(ui, |ui| {
                    for m in &mods {
                        let locked = m.game_files && !self.with_game_files;
                        if locked {
                            pick.remove(&m.id);
                        }
                        ui.horizontal(|ui| {
                            let mut on = pick.contains(&m.id);
                            if ui.add_enabled(!locked, egui::Checkbox::new(&mut on, "")).changed() {
                                if on { pick.insert(m.id.clone()); } else { pick.remove(&m.id); }
                            }
                            ui.label(RichText::new(&m.card.name).color(if locked { MUTED } else { CREAM }));
                            ui.label(RichText::new(mb(m.bytes)).size(11.5).color(MUTED));
                            if m.game_files {
                                chip(ui, "GAME FILES, LEFT OUT", RED);
                            } else if m.third_party() {
                                chip(ui, "3RD PARTY", AMBER);
                                ui.add(egui::Label::new(RichText::new(m.source_note()).size(11.0).color(MUTED)).truncate());
                            }
                            if !m.card.plugins.is_empty() {
                                chip(ui, "PLUG-IN DLL", RED);
                            }
                        });
                    }
                });
                let chosen: Vec<&ModEntry> = mods.iter().filter(|m| pick.contains(&m.id)).collect();
                let third = chosen.iter().filter(|m| m.third_party()).count();
                ui.label(format!("{} mods, {} unpacked; {} of them carry third party work (converted models and sounds from other games' mods): you are sending that work too.",
                                 chosen.len(), mb(chosen.iter().map(|m| m.bytes).sum()), third));
                let ids: Vec<String> = chosen.iter().map(|m| m.id.clone()).collect();
                let plan = export_plan(&mods, &ids, self.with_game_files);
                ui.label(RichText::new(if crate::core::export_locks() {
                    "This official launcher writes a protected pack: each mod's files are encrypted (so they can't be re-uploaded) and only open in the official launcher."
                } else if chosen.iter().any(|m| m.locked.is_some()) {
                    "Protected mods (from an official pack) can only go into a protected pack, which only the official launcher makes."
                } else {
                    "This launcher writes a plain pack (it has no key for protected packs)."
                }).size(11.5).color(MUTED));
                if let Err(x) = &plan {
                    ui.label(RichText::new(x).color(RED));
                }
                if ui.add_enabled(plan.is_ok() && !ids.is_empty() && !busy, egui::Button::new(RichText::new("Export pack ...").color(INK).strong()).fill(AMBER)).clicked() {
                    let file: String = self.export_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
                    if let Some(out) = rfd::FileDialog::new().add_filter("Dirt Town share pack", &[PACK_EXT]).set_file_name(format!("{file}.{PACK_EXT}")).save_file() {
                        let (g, name, author, wgf) = (game.clone(), self.export_name.clone(), self.cfg.author.clone(), self.with_game_files);
                        self.run_job("Exporting the pack", move |pr| {
                            let r = export_pack(&g, &ids, &[], wgf, &out, &name, &author, pr)?;
                            Ok(format!("Pack written: {} ({}), {} mods, {} files. Third party work in it: {}.", out.display(), mb(r.pack_bytes), r.mods.len(), r.files,
                                       if r.third_party.is_empty() { "none".to_string() } else { r.third_party.join(", ") }))
                        });
                    }
                }
                self.export_pick = Some(pick);
            });
        });
    }

    fn workshop_page(&mut self,ui:&mut egui::Ui){
        let Some(game)=self.game.clone() else {ui.label("Choose your game folder on Start.");return;};
        banner_title(ui,"WORKSHOP");
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(self.loading.is_none() && self.job.is_none() && self.workshop_rx.is_none(),egui::Button::new("RESCAN")).clicked(){
                self.ready=None;
                self.stamp_result=None;
                let (tx,rx)=channel();
                let g=game.clone();
                std::thread::spawn(move||{let _=tx.send((crate::workshop::scan(&g),crate::guard::audit(&g,false,&Progress::default())));});
                self.workshop_rx=Some(rx);
            }
            ui.hyperlink_to("Browse Steam Workshop","https://steamcommunity.com/app/5275590/workshop/");
            if self.workshop_rx.is_some(){ui.spinner();}
        });
        ui.add_space(6.0);
        use crate::switches::Action;
        let idle=self.loading.is_none() && self.job.is_none() && self.workshop_rx.is_none();
        egui::ScrollArea::vertical().id_source("workshop-list").show(ui,|ui|{
            let mut verify=false;
            if let Some(d)=&self.data {
                let inv=&d.workshop;
                let h=&d.health;
                card(ui,|ui|{
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui|{
                        ui.label(bold("WORKSHOP PROTECTION",16.0).color(INK));
                        if inv.safe {chip(ui,"SAFE MODE",INK);}
                        if !inv.paused.is_empty(){chip(ui,&format!("{} PAUSED",inv.paused.len()),MUTED);}
                    });
                    if h.applicable {
                        ui.horizontal_wrapped(|ui|{
                            chip(ui,if h.loader{"LOADER VERIFIED"}else{"CHECK LOADER"},if h.loader{INK}else{RED});
                            chip(ui,if h.plugin{"OVERLAYS VERIFIED"}else{"CHECK TOOLS"},if h.plugin{INK}else{RED});
                            ui.label(type_(format!("{} / {} mods passed the quick check",h.checked,h.total),13.0).color(INK));
                        });
                        if let Some(path)=h.changed.first(){
                            ui.label(type_(format!("Check {path}. Open Problems and choose Fix My Install."),13.0).color(RED));
                        }
                    } else {ui.label(type_("Official file checks require the matching packs on build 27345207, 27366926 or 27535554.",13.0).color(MUTED));}
                    ui.label(type_("Play checks official files and Workshop conflicts. Safe Mode pauses Workshop mods and keeps local mods and subscriptions in place.",13.0).color(MUTED));
                    if let Some(issue)=crate::guard::conflicts(inv).first(){ui.label(type_(issue,13.0).color(RED));}
                    if crate::switches::missed(inv){ui.label(type_("Workshop switches changed. Reapply Safe Mode or restore.",13.0).color(RED));}
                    if !inv.missing.is_empty(){ui.label(type_(format!("Missing or disabled: {}. Restore required mods and rescan before loading older saves. If removal was intentional, choose Accept current mods to back up saves and continue.",inv.missing.join(", ")),13.0).color(RED));}
                    ui.add_enabled_ui(idle,|ui|ui.horizontal_wrapped(|ui|{
                        verify=ui.add_enabled(h.applicable,egui::Button::new("Verify all files")).clicked();
                        if ui.button(if inv.safe {"Reapply Safe Mode"}else{"Workshop Safe Mode"}).clicked(){self.confirm=Confirm::Workshop(Action::Safe);}
                        if (inv.safe || !inv.paused.is_empty()) && ui.button("Restore paused").clicked(){self.confirm=Confirm::Workshop(Action::Restore);}
                        if !inv.missing.is_empty() && ui.button("Accept current mods").clicked(){self.confirm=Confirm::Workshop(Action::Accept);}
                    }));
                });
                ui.add_space(8.0);
            }
            if verify{
                let g=game.clone();
                self.run_job("Verifying all official files",move |pr|{
                    let h=crate::guard::check(&g,pr,false)?;
                    if !h.applicable{return Err("No managed installation found.".into());}
                    Ok(format!("Verified the loader and {} official mods. {} customized settings retained.",h.checked,h.custom.len()))
                });
            }
            card(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.label(bold("MULTIPLAYER CHECK",16.0).color(INK));
                ui.label(type_("Both players make a fresh stamp. The host shares it and the guest compares. For long stamps, share the saved text file.",13.0).color(MUTED));
                self.stamp_card(ui,&game);
            });
            ui.add_space(8.0);
            let Some(data)=&self.data else {ui.label("Reading game and Workshop filesâ€¦");return;};
            let inv=&data.workshop;
            let steam=inv.mods.iter().filter(|m|m.workshop_id.is_some()).count();
            card(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.label(bold(format!("{} WORKSHOP MODS     {} LOCAL MODS     {} SITES",steam,inv.mods.len()-steam,inv.sites.len()),16.0).color(INK));
                ui.label(type_("Play imports new vehicle subscriptions after Steam finishes downloading. Disabled mods stay off. Players still need matching launcher tools.",13.0).color(MUTED));
                for w in &inv.warnings{ui.label(type_(w,13.0).color(RED));}
                if !inv.pending.is_empty(){
                    ui.label(type_("Waiting for Steam to finish downloading or identify these items.",13.0).color(RED));
                    ui.horizontal_wrapped(|ui|{for id in &inv.pending{workshop_link(ui,*id);}});
                }
                if !inv.sites.is_empty(){
                    ui.collapsing("Workshop sites",|ui|{ui.horizontal_wrapped(|ui|{for id in &inv.sites{workshop_link(ui,*id);}});});
                }
                ui.horizontal_wrapped(|ui|{
                    ui.add(egui::TextEdit::singleline(&mut self.workshop_filter).hint_text("Find a mod, ID or dependency").desired_width(260.0));
                    ui.checkbox(&mut self.workshop_issues,"Needs attention");
                });
                let needle=self.workshop_filter.trim().to_lowercase();
                let mut shown=0;
                for m in &inv.mods{
                    let warn=!m.issues.is_empty() || m.enabled.is_none() || m.pending;
                    if self.workshop_issues && !warn {continue;}
                    if !m.matches(&needle) {continue;}
                    shown+=1;
                    ui.separator();
                    ui.horizontal_wrapped(|ui|{
                        let (status,col)=workshop_status(m);
                        chip(ui,status,col);
                        ui.label(bold(&m.name,15.0).color(INK));
                        ui.label(type_(format!("v{}   {}",m.version,m.id),12.5).color(MUTED));
                        if let Some(id)=m.workshop_id{
                            workshop_link(ui,id);
                            if idle && !m.shadowed && m.enabled!=Some(false) && ui.small_button("Isolate").clicked(){
                                self.confirm=Confirm::Workshop(Action::Isolate(m.id.clone()));
                            }
                        }else{chip(ui,"LOCAL",MUTED);}
                        if ui.small_button("Folder").on_hover_text(m.path.display().to_string()).clicked(){open_in_explorer(&m.path);}
                    });
                    for name in &m.vehicle_names {
                        ui.label(type_(format!("Vehicle  {name}"), 13.0).color(INK));
                    }
                    if !m.requires.is_empty(){
                        let list=m.requires.iter().map(|id|m.minimum.get(id).map_or_else(||id.clone(),|v|format!("{id} v{v}+"))).collect::<Vec<_>>().join(", ");
                        ui.label(type_(format!("Requires {list}"),13.0).color(INK));
                    }
                    for issue in &m.issues {ui.label(type_(issue,13.0).color(RED));}
                }
                if shown==0{ui.label(type_(if inv.mods.is_empty(){"No native mods found. Open the game's Mods page after Steam finishes downloading, then rescan."}else{"No mods match this filter."},13.0).color(MUTED));}
            });
        });
    }

    fn servers_page(&mut self, ui: &mut egui::Ui) {
        use crate::servers;
        banner_title(ui, "SERVERS");
        ui.collapsing("Graphics and frame generation on this PC", |ui| {
            crate::perf_settings::performance_settings(ui, self.game.as_deref(), self.job.is_some());
        });
        if ui.button("CHECK MODS WITH A FRIEND").clicked(){self.page=Page::Workshop;}
        ui.add(egui::Label::new(RichText::new("Join a Dirt Town server (dtserver). The server's mods are downloaded, checked against the hashes it names and kept in a profile of their own beside the game (the profiles folder, one folder a server): your own mods folder is not touched. Then the game starts with +connect.").size(13.0).color(INK)).wrap());
        ui.add_space(6.0);
        let busy = self.job.is_some();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("ADDRESS").size(12.0).color(MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.srv_addr).hint_text("192.168.1.20  or  host:47102").desired_width(300.0));
                if ui.add_enabled(!busy && !self.srv_addr.trim().is_empty(), egui::Button::new("Look up")).clicked() {
                    let a = self.srv_addr.trim().to_string();
                    match servers::fetch_info(&a) {
                        Ok(i) => {
                            self.srv_list.retain(|x| x.0 != a);
                            self.srv_list.insert(0, (a, i));
                            self.srv_note.clear();
                        }
                        Err(x) => self.srv_note = x,
                    }
                }
                if ui.add_enabled(!busy, egui::Button::new("Find on LAN")).clicked() {
                    let found = servers::discover(std::time::Duration::from_millis(900));
                    self.srv_note = format!("{} server(s) answered on this network", found.len());
                    for (a, i) in found {
                        self.srv_list.retain(|x| x.0 != a);
                        self.srv_list.push((a, i));
                    }
                }
            });
            if !self.srv_note.is_empty() {
                ui.label(RichText::new(&self.srv_note).color(MUTED));
            }
        });
        let Some(game) = self.game.clone() else {
            ui.label(RichText::new("Pick the game folder in Settings first.").color(RED));
            return;
        };
        // which game the folder holds decides what can be joined (2026-12-04)
        let folder_game = self.data.as_ref().and_then(|d| d.state.game);
        if let Some(g) = folder_game.filter(|g| !g.dtserver_join) {
            ui.add(egui::Label::new(RichText::new(format!("This game folder holds {} build {}. The full game hosts and joins by itself: HOST and \"Join a game\" (a Steam lobby link) on its start screen. dtserver servers are the demo's; they can be looked up here, not joined from this game.", g.name, g.build)).size(12.5).color(AMBER)).wrap());
        }
        let mut go: Option<(String, servers::ServerInfo)> = None;
        for (a, i) in &self.srv_list {
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&i.name).size(17.0).strong().color(CREAM));
                    ui.label(RichText::new(format!("  {a}   site {}   {} / {} players   {}", i.site, i.players, i.max_players, if i.has_host || i.game_up { "running" } else { "starting" })).color(MUTED));
                });
                let packs: Vec<String> = i.packs.iter().map(|p| format!("{} ({})", p.name, mb(p.size))).collect();
                ui.label(RichText::new(format!("needs: {}   exe patches: {}", if packs.is_empty() { "no pack".to_string() } else { packs.join(", ") }, i.required_patches.join(" "))).size(12.5).color(MUTED));
                let prof = servers::profile_dir(&game, a, i);
                ui.label(RichText::new(format!("profile: {}{}", prof.display(), if prof.join("mods").is_dir() { "  (here already)" } else { "" })).size(12.0).color(MUTED));
                let can = if self.data.is_some() { servers::joinable(folder_game, i) } else { Err("checking the game's files ...".to_string()) };
                if ui.add_enabled(!busy && (i.has_host || i.game_up) && can.is_ok(), egui::Button::new(RichText::new("JOIN").color(INK).strong()).fill(AMBER)).clicked() {
                    go = Some((a.clone(), i.clone()));
                }
                if let Err(why) = &can {
                    ui.add(egui::Label::new(RichText::new(format!("server build {}: {why}", i.build)).size(12.0).color(MUTED)).wrap());
                }
            });
        }
        if let Some((a, i)) = go {
            let allow = self.allow_plugins;
            self.run_job(&format!("Joining {}", i.name), move |pr| {
                let r = servers::prepare(&game, &a, &i, allow, pr)?;
                let started = servers::join(&game, &a, &i, &r.profile)?;
                Ok(format!("{} mods in the profile ({} downloaded). {}{}", r.mods.len(), r.downloaded.len(), started,
                           if r.warnings.is_empty() { String::new() } else { format!(" Warnings: {}", r.warnings.join("; ")) }))
            });
        }
    }

    fn problems_page(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        banner_title(ui, "PROBLEMS");
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(self.loading.is_none() && self.job.is_none(),egui::Button::new("REFRESH")).clicked(){self.refresh();}
            if self.data.as_ref().is_some_and(|d| d.tools_missing && d.mods.iter().any(|m|m.id=="dt_tools"))
                && ui.add_enabled(self.loading.is_none() && self.job.is_none(), egui::Button::new("SET UP MATCHING TOOLS")).clicked() {
                self.start_setup(None);
            }
            if ui.button("COPY REPORT").on_hover_text("A short report for Discord: versions, build, mods, problems and the last log lines. No user name or Steam id.").clicked() {
                let r = self.report();
                ui.output_mut(|o| o.copied_text = r);
                self.toast = ("Report copied. Paste it in Discord (Ctrl+V).".to_string(), false);
            }
            if ui.button("COMPARE HOST REPORT").on_hover_text("Compare a saved host report with this game's build and enabled mods.").clicked() {
                if let Some(path) = rfd::FileDialog::new().set_title("Open the host's report").add_filter("Text report", &["txt"]).pick_file() {
                    let result = crate::report_compare::read(&path)
                        .and_then(|host| crate::report_compare::compare(&host, &self.report()));
                    match result {
                        Ok(result) => self.report_comparison = Some((game.clone(), result)),
                        Err(error) => {
                            self.report_comparison = None;
                            self.toast = (error, true);
                        }
                    }
                }
            }
        });
        let reset = ui.add_enabled(self.job.is_none(), egui::Button::new("RESET DUPLICATE MOD FOLDERS"))
            .on_hover_text("Moves extra nested copies into a backup outside the mods folder. Your load order and saves stay as they are.");
        if reset.clicked() {
            self.say(reset_duplicate_mod_folders(&game));
            self.reload_mods();
        }
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            self.fix_card(ui, &game);
        });
        ui.add_space(4.0);
        let left = ui.add_enabled(self.job.is_none(), egui::Button::new("REMOVE LEFTOVER MODS FROM OLD VERSIONS"))
            .on_hover_text("Lists the mods older releases put in that this release no longer has, then asks before removing them. Your own mods are never on the list.");
        if left.clicked() {
            let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(&game));
            match leftover_mods(&game, &st) {
                Ok(ids) if ids.is_empty() => self.toast = ("No leftover mods from old versions: the mods folder matches this release.".to_string(), false),
                Ok(ids) => self.confirm = Confirm::Leftovers(ids),
                Err(x) => self.toast = (x, true),
            }
        }
        ui.add_space(4.0);
        let probs = self.problems();
        let Some(d) = &self.data else { return };
        let (state, last) = (d.state.clone(), d.last.clone());
        ui.label(RichText::new("What the launcher sees in the game folder, and what the sideloader found the last time the game started.").size(12.5).color(MUTED));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some((_, result)) = self.report_comparison.as_ref().filter(|(folder, _)| folder == &game) {
                let mut dismiss = false;
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("HOST REPORT COMPARISON").size(12.0).color(MUTED));
                    ui.add(egui::Label::new(result).wrap());
                    dismiss = ui.button("DISMISS").clicked();
                });
                if dismiss {
                    self.report_comparison = None;
                }
            }
            if probs.is_empty() {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Nothing wrong.").color(GREEN));
                    ui.label(RichText::new(format!("{}. The sideloader is in, every mod that is on has what it needs, and the last start reported no problem.", state.files_line())).color(MUTED));
                });
            }
            for (who, text) in &probs {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(if who.is_empty() { "GAME AND SIDELOADER".to_string() } else { who.to_uppercase() }).size(12.0).color(RED));
                    ui.add(egui::Label::new(text).wrap());
                });
            }
            if !state.stock() && (state.exe_orig || state.pack_orig) && state.game.map_or(true, |g| g.installer_route) {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("WHAT TO DO").size(12.0).color(AMBER));
                    ui.add(egui::Label::new("This game was modded the older way, by patching dirttown.exe and rebuilding data.pack on disk. The sideloader replaces that: Settings, Restore stock puts the .orig backups back (it checks that they are the stock build first), then Install the sideloader and import your mods as a pack.").wrap());
                });
            }
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("LAST START").size(12.0).color(MUTED));
                match &last {
                    None => {
                        ui.label("No record: the game has not been started with the sideloader.");
                    }
                    Some(l) => {
                        ui.label(format!("sideloader {}, build check {} ({}), {} mods loaded, {} exe patches applied in memory, {} skipped", l.sideloader, if l.build_ok { "passed" } else { "FAILED" }, l.build_note, l.loaded.len(), l.patches_applied, l.patches_skipped));
                        ui.label(RichText::new(format!("code running: {}", if l.features.is_empty() { "none".to_string() } else { l.features.join(", ") })).color(MUTED));
                    }
                }
                if ui.button("Open the sideloader's log").clicked() {
                    let _ = std::process::Command::new("notepad").arg(game.join("dirttown_loader.log")).spawn();
                }
            });
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "SETTINGS");
        ui.add_space(4.0);
        // Reserve a gutter so the thumb never covers a full-width card.
        ui.spacing_mut().scroll = egui::style::ScrollStyle {
            bar_width: 12.0,
            bar_inner_margin: 8.0,
            foreground_color: true,
            ..egui::style::ScrollStyle::solid()
        };
        egui::ScrollArea::vertical()
            .id_source("settings")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.settings_cards(ui);
                ui.add_space(12.0);
            });
    }

    fn settings_cards(&mut self, ui: &mut egui::Ui) {
        self.radio_card(ui);
        let busy = self.job.is_some();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            crate::perf_settings::performance_settings(ui, self.game.as_deref(), busy);
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("UPDATES").size(12.0).color(MUTED));
            // (the saves and beepers cards follow this one)
            self.controller_setting(ui);
            let mut on = self.cfg.update_check != Some(false);
            if ui.checkbox(&mut on, "Look for a new launcher, mods and news on GitHub when the launcher starts").changed() {
                self.cfg.update_check = Some(on);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
            let mut auto = self.cfg.auto_update_launcher != Some(false);
            if ui.add_enabled(on, egui::Checkbox::new(&mut auto, "Install launcher updates automatically when the game is closed")).changed() {
                self.cfg.auto_update_launcher = Some(auto);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
            let mut setup = self.cfg.auto_setup_mods != Some(false);
            if ui.add_enabled(on, egui::Checkbox::new(&mut setup, "Set up missing official mods automatically")).changed() {
                self.cfg.auto_setup_mods = Some(setup);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("WARDROBE").size(12.0).color(MUTED));
            self.wardrobe_switch(ui);
        });
        ui.add_space(8.0);
        self.saves_card(ui);
        ui.add_space(8.0);
        self.beeper_card(ui);
        ui.add_space(8.0);
        self.classic_keys_card(ui);
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("GAME FOLDER").size(12.0).color(MUTED));
            ui.add(egui::TextEdit::singleline(&mut self.game_text).desired_width(ui.available_width()));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Use this folder").clicked() {
                    let p = PathBuf::from(self.game_text.trim().trim_matches('"'));
                    if is_game_folder(&p) {
                        self.game = Some(p.clone());
                        self.check_for_updates();
                        if self.persist {
                            self.cfg.game = p.display().to_string();
                            if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                        }
                        self.data = None;
                        self.refresh();
                    } else {
                        self.toast = ("That folder does not hold dirttown.exe and data.pack.".to_string(), true);
                    }
                }
                if ui.button("Browse ...").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.game_text = p.display().to_string();
                    }
                }
                if ui.button("Find through Steam").clicked() {
                    self.found = find_games();
                    match self.found.first() {
                        Some(f) => self.game_text = f.path.display().to_string(),
                        None => self.toast = ("Steam's library folders hold neither Dirt Town nor Dirt Town Demo.".to_string(), true),
                    }
                }
            });
            // both games may be installed: the full game is put in the box, each can be picked
            for f in self.found.clone() {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("put in the box").clicked() {
                        self.game_text = f.path.display().to_string();
                    }
                    ui.label(RichText::new(format!("{}{}: {}", f.game.name, f.steam_build.map_or(String::new(), |b| format!(", Steam build {b}")), f.path.display())).size(12.5).color(MUTED));
                });
            }
            if let Some(d) = &self.data {
                ui.label(RichText::new(d.state.summary()).color(if d.state.stock() { GREEN } else { RED }));
            }
        });
        let Some(game) = self.game.clone() else { return };
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("SIDELOADER").size(12.0).color(MUTED));
            ui.add(egui::Label::new(RichText::new("One file, version.dll, beside dirttown.exe. It loads the mods into memory each time the game starts and changes no game file. Remove it and the game is stock.").size(12.5).color(MUTED)).wrap());
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new("Install or update")).clicked() {
                    let r = install_sideloader(&game);
                    self.say(r);
                    self.refresh();
                }
                if ui.add_enabled(!busy, egui::Button::new("Remove")).clicked() {
                    let r = remove_sideloader(&game);
                    self.say(r);
                    self.refresh();
                }
            });
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("RESTORE STOCK").size(12.0).color(MUTED));
            let full_rules = self.data.as_ref().and_then(|d| d.state.game).map_or(false, |g| !g.installer_route);
            ui.add(egui::Label::new(RichText::new(if full_rules {
                "Removes the sideloader. On the full game this launcher never writes dirttown.exe or data.pack: if one of them is not stock, Steam's \"Verify integrity of game files\" puts it back."
            } else {
                "Removes the sideloader. If dirttown.exe or data.pack were patched on disk by the older installer, the .orig backups are put back after a check that they are the stock build; that route's own files (dt_breaker.dll and its settings) are moved into a folder modded_backup, not deleted."
            }).size(12.5).color(MUTED)).wrap());
            if ui.add_enabled(!busy, egui::Button::new(RichText::new("Restore stock ...").color(RED))).clicked() {
                self.confirm = Confirm::Restore;
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(game) = self.game.clone() else { return };
        let mut close = false;
        match &self.confirm {
            Confirm::None => {}
            Confirm::Workshop(action) => {
                use crate::switches::Action;
                let action=action.clone();
                let description=match &action{
                    Action::Safe=>"Pause Workshop mods until restored. Local copies that share an ID keep priority.".to_owned(),
                    Action::Restore=>"Remove the switches this launcher added. Keep mods you had already switched off disabled.".to_owned(),
                    Action::Isolate(id)=>format!("Pause all Workshop copies of {id}. Mods requiring it may stop working."),
                    Action::Accept=>"Use the currently enabled mods as your new save check. Missing machines may be lost if you resave an older world.".to_owned(),
                };
                egui::Window::new("Back up saves and continue?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).show(ctx,|ui|{
                    ui.set_width(390.0);
                    ui.label(description);
                    ui.add_space(6.0);
                    ui.label("Close Dirt Town first. Saves and sites will be backed up. Steam subscriptions stay in place. Avoid resaving worlds that need paused mods.");
                    ui.horizontal(|ui|{
                        if ui.add_enabled(self.job.is_none(),egui::Button::new("Back up and continue")).clicked(){
                            self.run_job("Protecting saves", move |_| crate::switches::apply(&game,action));
                            close=true;
                        }
                        if ui.button("Cancel").clicked(){close=true;}
                    });
                });
            }
            Confirm::RemoveMod(id) => {
                let id = id.clone();
                egui::Window::new("Remove this mod?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label(format!("The folder mods\\{id} is deleted from the game folder. This cannot be undone here."));
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Remove").color(RED)).clicked() {
                            let r = remove_mod(&game, &id).map(|_| format!("{id} removed"));
                            self.say(r);
                            self.picked = None;
                            self.reload_mods();
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            }
            Confirm::TurnOff(id, left) => {
                let (id, left) = (id.clone(), left.clone());
                let name = |i: &str| self.data.as_ref().and_then(|d| d.mods.iter().find(|m| m.id == i).map(|m| m.card.name.clone())).unwrap_or_else(|| i.to_string());
                let who: Vec<String> = left.iter().map(|(m, _)| name(m)).collect();
                let off_name = name(&id);
                egui::Window::new("Keep it on?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label(format!("{} needs {}: its machines draw their models from it, and would be invisible without it.", who.join(", "), off_name));
                    ui.horizontal(|ui| {
                        if ui.button("KEEP IT ON").clicked() {
                            close = true;
                        }
                        let rows_now: Vec<(String, bool)> = self.data.as_ref().map(|d| d.mods.iter().map(|m| (m.id.clone(), m.on)).collect()).unwrap_or_default();
                        if ui.button(format!("SWITCH OFF BOTH")).clicked() {
                            let mut rows = rows_now.clone();
                            for r in rows.iter_mut() {
                                if r.0 == id || left.iter().any(|(m, _)| *m == r.0) {
                                    r.1 = false;
                                }
                            }
                            self.save_rows(rows);
                            close = true;
                        }
                        if ui.button(RichText::new("SWITCH OFF ANYWAY").color(RED)).clicked() {
                            let mut rows = rows_now;
                            for r in rows.iter_mut().filter(|r| r.0 == id) {
                                r.1 = false;
                            }
                            self.save_rows(rows);
                            close = true;
                        }
                    });
                });
            }
            Confirm::Leftovers(ids) => {
                let ids = ids.clone();
                egui::Window::new("Remove leftover mods?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label(format!("{} {} from older releases of these mods, and this release no longer has {}:", ids.len(), if ids.len() == 1 { "mod is" } else { "mods are" }, if ids.len() == 1 { "it" } else { "them" }));
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for id in &ids {
                            ui.label(format!("mods\\{id}"));
                        }
                    });
                    ui.label(RichText::new("Their folders are deleted, and machines you put on maps from them are taken off. Your own mods stay. This cannot be undone here.").color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(format!("Remove {}", ids.len())).color(RED)).clicked() {
                            let r = remove_leftovers(&game, &ids);
                            self.say(r);
                            self.picked = None;
                            self.reload_mods();
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            }
            Confirm::Fix(plan, moves) => {
                let (plan, mut moves) = (plan.clone(), moves.clone());
                let mut go = false;
                egui::Window::new("Fix my install?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label(format!("Sets this game to the release ({}). What changes:", plan.packs.last().map_or("", |p| p.1.as_str())));
                    egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                        ui.set_min_width(480.0);
                        let row = |ui: &mut egui::Ui, title: &str, ids: &[String]| {
                            if !ids.is_empty() {
                                ui.label(RichText::new(format!("{title} ({})", ids.len())).strong());
                                ui.add(egui::Label::new(RichText::new(ids.join(", ")).size(12.5).color(MUTED)).wrap());
                                ui.add_space(4.0);
                            }
                        };
                        row(ui, "Removed: mods from older releases this one no longer has", &plan.leftovers);
                        row(ui, "Put back from the release packs: missing", &plan.missing);
                        row(ui, "Put back from the release packs: files changed", &plan.changed);
                        if plan.sideloader {
                            ui.label(RichText::new("version.dll: replaced with the launcher's own (the one there now is another).").strong());
                            ui.add_space(4.0);
                        }
                        row(ui, "Switched on: release mods that are off", &plan.release_off);
                        ui.label(RichText::new(format!("All {} release mods on, in the release's load order.", plan.release.len())).strong());
                        ui.add_space(4.0);
                        if !plan.own.is_empty() {
                            row(ui, if self.keep_own_on { "Your own mods: kept as they are" } else { "Your own mods: kept, switched off" }, &plan.own);
                            ui.checkbox(&mut self.keep_own_on, "Keep my own mods on (your friends need them too)");
                        }
                        if !plan.move_native.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("Game mods in the game's mods folder ({})", plan.move_native.len())).strong());
                            ui.add(egui::Label::new(RichText::new("This game build loads game mods (format 2) only from your game data folder (%APPDATA%\\Dirt Town\\<your number>\\mods). Ticked ones are moved there, not deleted. A mod whose name is already there stays where it is.").size(12.5).color(MUTED)).wrap());
                            for (i, id) in plan.move_native.iter().enumerate() {
                                ui.checkbox(&mut moves[i], format!("Move {id}"));
                            }
                            ui.add_space(4.0);
                        }
                        if !plan.native_no_home.is_empty() {
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(RichText::new(format!("Game mods the game no longer loads from its mods folder: {}. Your game data folder does not exist yet: start the game once and close it, then FIX MY INSTALL again to move them.", plan.native_no_home.join(", "))).size(12.5).color(AMBER)).wrap());
                        }
                    });
                    ui.label(RichText::new("Your saves are not touched. Nothing is deleted but the leftover mods listed above. The game must be closed.").size(12.0).color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("FIX MY INSTALL").color(RED)).clicked() {
                            go = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
                if !go && !close {
                    self.confirm = Confirm::Fix(plan.clone(), moves.clone());
                }
                if go {
                    let (g, keep, slot) = (game.clone(), self.keep_own_on, self.ready_slot.clone());
                    let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(&game));
                    let move_ids: Vec<String> = plan.move_native.iter().zip(&moves).filter(|(_, m)| **m).map(|(id, _)| id.clone()).collect();
                    self.run_job("Fixing your install", move |pr| {
                        let said = fix_install(&g, &st, &plan, keep, &move_ids, pr)?;
                        let name = plan.packs.last().map_or(String::new(), |p| p.1.clone());
                        *slot.lock().unwrap() = Some((g.clone(),ready_summary(&g, &name, &plan.release, pr)));
                        Ok(if said.is_empty() { "Your install already matched the release; the load order is the release's.".to_string() } else { said })
                    });
                    self.picked = None;
                    close = true;
                }
            }
            Confirm::ZipMods(src, found, replace) => {
                let (src, found, mut replace) = (src.clone(), found.clone(), replace.clone());
                let file = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let mut install = false;
                egui::Window::new("Add the mods in this zip?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    ui.label(format!("{file} holds {} {}:", found.len(), if found.len() == 1 { "mod" } else { "mods" }));
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (i, m) in found.iter().enumerate() {
                            card(ui, |ui| {
                                ui.set_min_width(440.0);
                                ui.label(RichText::new(format!("{}  {}", m.name, m.version)).strong());
                                let place = if m.to_home { format!("game mod, goes to your game data folder: <your number>\\mods\\{}", m.id) } else { format!("mods\\{}", m.id) };
                                ui.label(RichText::new(format!("{place}, {} files, {}", m.files, mb(m.bytes))).size(12.0).color(MUTED));
                                if !m.source.is_empty() {
                                    ui.add(egui::Label::new(RichText::new(format!("Source: {}", m.source)).size(12.0).color(MUTED)).wrap());
                                }
                                if let Some((v, b)) = &m.existing {
                                    ui.label(RichText::new(format!("Already installed: version {}, {}. This zip: version {}, {}.", if v.is_empty() { "unknown" } else { v.as_str() }, mb(*b), if m.version.is_empty() { "unknown" } else { m.version.as_str() }, mb(m.bytes))).size(12.0).color(AMBER));
                                    ui.horizontal(|ui| {
                                        ui.radio_value(&mut replace[i], false, "Keep the installed one");
                                        ui.radio_value(&mut replace[i], true, "Replace it");
                                    });
                                }
                            });
                        }
                    });
                    ui.label(RichText::new("Added mods are switched on, at the end of the load order. Nothing in the zip is run.").size(12.0).color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Add").color(RED)).clicked() {
                            install = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
                if install {
                    let ids: BTreeSet<String> = found.iter().zip(&replace).filter(|(_, r)| **r).map(|(m, _)| m.id.clone()).collect();
                    let r = install_mod_zip(&game, &src, &ids);
                    self.say(r);
                    self.picked = None;
                    self.reload_mods();
                    close = true;
                } else if !close {
                    self.confirm = Confirm::ZipMods(src, found, replace);
                }
            }
            Confirm::Restore => {
                egui::Window::new("Restore the stock game?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                    let full_rules = self.data.as_ref().and_then(|d| d.state.game).map_or(false, |g| !g.installer_route);
                    ui.label(if full_rules { "The sideloader is removed. No game file is written on the full game." } else { "The sideloader is removed and patched game files are put back from their .orig backups." });
                    ui.checkbox(&mut self.purge, "Also delete the mods folder and the sideloader's logs");
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Restore stock").color(RED)).clicked() {
                            let purge = self.purge;
                            let r = restore_stock(&game, purge).and_then(|r| match r.refused {
                                Some(x) => Err(format!("{}{x}", if r.done.is_empty() { String::new() } else { format!("{}; ", r.done.join("; ")) })),
                                None => Ok(r.done.join("; ")),
                            });
                            self.say(r);
                            self.refresh();
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            }
        }
        if close {
            self.confirm = Confirm::None;
        }
    }
}

impl eframe::App for App {
    /// Test switch (2026-12-07, for the "can't tick one mod" and "add adds everything" reports): DT_LAUNCHER_CLICKS =
    /// "frame:x,y;frame:x,y" presses the left button at (x, y) (window points) on that frame and lets go on the next,
    /// counted from the first frame with the data in; "frame:@text" types text instead. A picture run then waits
    /// DT_LAUNCHER_SHOT_FRAME frames.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.desk.controller(_ctx,raw);
        let Ok(spec) = std::env::var("DT_LAUNCHER_CLICKS") else { return };
        if self.data.is_none() {
            return;
        }
        self.click_frame += 1;
        for c in spec.split(';') {
            let Some((f, xy)) = c.split_once(':') else { continue };
            // "frame:@text" types the text into the focused field (the Library's search box, say)
            if let (Some(t), Ok(f)) = (xy.strip_prefix('@'), f.trim().parse::<u32>()) {
                if self.click_frame == f {
                    raw.events.push(egui::Event::Text(t.to_string()));
                }
                continue;
            }
            let (Ok(f), Some((x, y))) = (f.trim().parse::<u32>(), xy.split_once(',')) else { continue };
            let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) else { continue };
            let pos = egui::pos2(x, y);
            if self.click_frame == f {
                raw.events.push(egui::Event::PointerMoved(pos));
                raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
            } else if self.click_frame == f + 1 {
                raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.icon_set {
            self.icon_set = true;
            exe_icon_on_window(frame);
        }
        self.expire_running_toast(ctx);
        // results from the worker threads
        if let Some(rx)=&self.workshop_rx {
            match rx.try_recv() {
                Ok((inv,health))=>{if let Some(d)=self.data.as_mut(){d.workshop=inv;d.health=health;} self.workshop_rx=None;}
                Err(std::sync::mpsc::TryRecvError::Empty)=>ctx.request_repaint_after(std::time::Duration::from_millis(100)),
                Err(_)=>{self.toast=("Workshop scan failed. Try again.".into(),true);self.workshop_rx=None;}
            }
        }
        self.poll_fix();
        self.poll_news(ctx);
        if let Some(rx) = &self.loading {
            if let Ok(mut l) = rx.try_recv() {
                if let Some(t) = l.tidied.take() {
                    self.toast = (t, false);
                }
                self.data = Some(l);
                self.loading = None;
                self.look_for_base();
                if std::mem::take(&mut self.after_update) && self.job.is_none() {
                    if let (Some(game), Some(d)) = (self.game.clone(), &self.data) {
                        if crate::updater::after_update_needed(&game, &d.state) {
                            self.cancel.store(false, Ordering::Relaxed);
                            let cancel = self.cancel.clone();
                            self.run_job("Updating", move |pr| {
                                pr.say("the launcher was updated: fetching the new base mods pack");
                                crate::updater::after_update(&game, pr, &cancel)
                            });
                        }
                    }
                }
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(r) = rx.try_recv() {
                if let Err(e)=&r { self.desk.update_error=Some(e.clone()); } else { self.desk.update_error=None; }
                self.update = r.ok().filter(|u| u.anything());
                self.update_rx = None;
                self.look_for_base();
            }
        }
        if let Some(j) = &self.job {
            if let Ok(mut r) = j.rx.try_recv() {
                self.job = None;
                if r.is_ok() && self.restart.load(Ordering::Relaxed) {
                    // the new launcher is in place: start it and close this one
                    // with the arguments it was started with (a .dtpack to open, or a test's --shot)
                    if self.launcher_path.as_ref().is_some_and(|path| {
                        let mut next=std::process::Command::new(path);
                        next.env_remove("DT_FINISH_MOD_UPDATE");
                        if let Some(game)=self.game.as_ref().filter(|_| self.cfg.auto_setup_mods!=Some(false)){
                            next.env("DT_FINISH_MOD_UPDATE",game);
                        }
                        next.args(std::env::args_os().skip(1)).spawn().is_ok()
                    }) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                    r = Err("The update installed. Close and reopen the launcher to use it.".into());
                    self.update = None;
                }
                if r.is_ok() {
                    self.update = None;
                }
                // a job may have downloaded or removed packs beside the launcher (SET UP MODS fetching the base pack)
                self.bundled = bundled_packs().into_iter().map(|p| { let m = read_pack(&p); (p, m) }).collect();
                self.say(r);
                self.export_pick = None;
                self.refresh();
            }
        }
        self.maybe_auto_update_launcher(ctx);
        self.maybe_auto_setup(ctx);
        // a pack dropped on the window
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = dropped.iter().find(|p| p.extension().is_some_and(|ext| PACK_EXTENSIONS.iter().any(|kind| ext.eq_ignore_ascii_case(kind)))) {
            self.open_pack(p.clone());
        } else if let Some(p) = dropped.iter().find(|p| p.is_dir() || p.extension().map_or(false, |x| x.eq_ignore_ascii_case("zip"))) {
            // a folder, or a mod .zip (its mods are listed first, 1.5.12)
            // a mod someone downloaded, dropped on the window (2026-12-06)
            if self.job.is_none() {
                self.add_own(p.clone());
            }
        }
        let n_problems = self.problems().len();
        self.sidebar(ctx, n_problems);
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::none().fill(CARD_HI).stroke(Stroke::new(1.5_f32, INK)).inner_margin(egui::Margin::symmetric(14.0, 8.0))).show(ctx, |ui| {
            if let Some(j) = &self.job {
                let (done, total) = (j.progress.done.load(Ordering::Relaxed), j.progress.total.load(Ordering::Relaxed).max(1));
                let what = j.progress.what.lock().map(|s| s.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(type_(format!("{}: {what}", j.title), 14.0).color(AMBER));
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).desired_width(260.0).text(format!("{} of {}", mb(done), mb(total))));
                    let cancel_available = matches!(j.title.as_str(), "Updating" | "Updating launcher" | "Checking your install")
                        || matches!(j.title.as_str(), "Setting up" | "Installing Equipment Spawner") && (what.starts_with("downloading") || what.starts_with("looking"));
                    if cancel_available && ui.button(RichText::new("CANCEL").color(RED)).clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else if self.loading.is_some() && self.data.is_none() {
                ui.label(RichText::new("Checking the game's files (hashing data.pack) ...").color(MUTED));
            } else if !self.toast.0.is_empty() {
                if self.toast.1 && self.toast.0.contains("Save check.") && self.page != Page::Workshop
                    && ui.button("Review missing mods").clicked() {
                    self.page = Page::Workshop;
                    self.toast = (String::new(), false);
                    self.refresh();
                }
                ui.add(egui::Label::new(RichText::new(&self.toast.0).color(if self.toast.1 { RED } else { GREEN })).wrap());
            } else {
                ui.label(type_("Ready.", 14.0).color(MUTED));
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(18.0))).show(ctx, |ui| { scene(ui, ui.clip_rect()); match self.page {
            Page::Start => self.start(ui),
            Page::Home => self.home(ui),
            Page::Crew => self.dispatch(ui),
            Page::Library => self.library(ui),
            Page::Workshop => self.workshop_page(ui),
            Page::Maps => self.maps_page(ui),
            Page::Controls => self.controls_page(ui),
            Page::Packs => self.packs(ui),
            Page::Problems => self.problems_page(ui),
            Page::Servers => self.servers_page(ui),
            Page::Settings => self.settings(ui),
            Page::Help => self.help_page(ui),
            Page::Notes => self.notes_page(ui),
        } });
        self.dialogs(ctx);
        if self.job.is_some() || self.loading.is_some() || self.update_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // a picture of the window, for the README: once the data is in and a few frames have been drawn
        if let Some(out) = self.shot.clone() {
            ctx.request_repaint();
            let waiting = self.model_rx.is_some() || self.maps_rx.is_some() || self.update_rx.is_some() || self.job.is_some() || (self.page == Page::Maps && self.maps.is_none() && self.game.is_some());
            if (self.data.is_some() || self.game.is_none()) && !waiting {
                self.frames += 1;
            }
            let at: u32 = std::env::var("DT_LAUNCHER_SHOT_FRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(12);
            if self.frames == at && !self.shot_asked {
                self.shot_asked = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            let image = ctx.input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(img) = image {
                if let Ok(f) = std::fs::File::create(&out) {
                    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), img.width() as u32, img.height() as u32);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Eight);
                    if let Ok(mut w) = enc.write_header() {
                        let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                        let _ = w.write_image_data(&bytes);
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod setup_tests {
    use super::*;

    fn grader() -> PackMod {
        PackMod {
            id: "grader120m".into(),
            files: vec![PackFile {
                path: "mod.toml".into(),
                size: 267,
                sha256: crate::equipment_020::EMPTY_GRADER_CARD.into(),
            }],
            ..Default::default()
        }
    }

    fn missing(mods: Vec<PackMod>, hidden: bool, ids: &[&str]) -> bool {
        let installed = ids.iter().map(|s| s.to_string()).collect();
        let mut pack = PackManifest::default();
        pack.mods = mods;
        missing_pack_entry(&[(PathBuf::new(), pack)], &installed, hidden)
    }

    #[test]
    fn setup_counts_only_the_installed_hidden_card() {
        assert!(!missing(vec![grader()], true, &[]));
        assert!(missing(vec![grader()], false, &[]));
        let tools = PackMod { id: "dt_tools".into(), ..Default::default() };
        assert!(missing(vec![grader(), tools.clone()], true, &[]));
        assert!(!missing(vec![grader(), tools], true, &["dt_tools"]));
    }

    #[test]
    fn setup_still_requires_changed_or_populated_grader_packs() {
        let mut updated = grader();
        updated.files[0].sha256 = "0".repeat(64);
        assert!(missing(vec![updated], true, &[]));
        let mut full = grader();
        full.files.push(PackFile { path: "model.mesh".into(), size: 1, sha256: "0".repeat(64) });
        assert!(missing(vec![full.clone()], true, &[]));
        assert!(!missing(vec![full], false, &["grader120m"]));
    }
}

#[cfg(test)]
mod running_message_tests {
    use super::is_running_message;

    #[test]
    fn the_running_messages_are_told_from_the_others() {
        assert!(is_running_message("Dirt Town is already running."));
        assert!(is_running_message("Dirt Town is already running, stuck in the background with no window. Use END THE STUCK DIRT TOWN on the Start page, then press PLAY again."));
        assert!(is_running_message("Dirt Town is running. Close the game and try again."));
        assert!(!is_running_message("asked Steam to start Dirt Town (app 5275590)"));
        assert!(!is_running_message(""));
    }
}
