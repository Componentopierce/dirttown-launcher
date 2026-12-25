//! The launcher's window: a sidebar (Home, Library, Packs, Problems, Settings) and one page beside it.
//! 2026-12-21, visual overhaul: gui/theme.rs holds the look, gui/nav.rs the rail and header, gui/library.rs the Library.
//! 2026-12-06: it looked like the game's own start menu: cream paper cards and yellow job tickets on a dark ground, ink
//! text, ink-outlined buttons, red pen marks, and the game's fonts (Roboto, Courier Prime) and logo, read at start from
//! the player's own data.pack (the launcher carries none of the game's files; without them it falls back to
//! Bahnschrift, then egui's own font, and a drawn logo).
//! Long jobs (hashing the pack, import, export) run on a worker thread; the window shows their progress.

pub(crate) mod category;
mod dialog;
mod dispatch;
mod feedback;
mod keys;
mod pics;
mod library;
mod nav;
pub(crate) mod theme;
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

// Colours, icons and shared controls: gui/theme.rs.
use theme::{AMBER, BAR, CARD, CARD_HI, CREAM, FIELD, GREEN, INK, LINE, MUTED, ON_YELLOW, RED, SIDE_MUTED, SIDE_TEXT, TICKET, YELLOW};
const BOLD: &str = "bold"; // Roboto Bold: headings, buttons, the site-register look

struct SidebarLink {
    label: &'static str,
    tooltip: &'static str,
    url: &'static str,
    icon: &'static [u8],
}

const SIDEBAR_LINKS: [SidebarLink; 3] = [
    SidebarLink {
        label: "Mods Discord",
        tooltip: "MrNiceGuy Mods Discord",
        url: "https://discord.gg/5VGJ7zu8WS",
        icon: include_bytes!("icons/discord.png"),
    },
    SidebarLink {
        label: "Game Discord",
        tooltip: "Join the Dirt Town Discord",
        url: "https://discord.gg/dirttown",
        icon: include_bytes!("icons/discord.png"),
    },
    SidebarLink {
        label: "Steam",
        tooltip: "Buy Dirt Town on Steam",
        url: "https://store.steampowered.com/app/5275590/Dirt_Town/",
        icon: include_bytes!("icons/steam.png"),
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
    /// mods whose every working file is for another game build, and the newest build they were made for (2026-12-21)
    old_build: std::collections::BTreeMap<String, u64>,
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
#[derive(PartialEq, Clone)]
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
    /// Mods, Manage: switch every mod off
    AllOff,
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
    shelf: library::Shelf,
    // packs
    pack_path: Option<PathBuf>,
    pack: Option<Res<PackManifest>>,
    pack_pick: BTreeSet<String>,
    allow_plugins: bool,
    export_pick: Option<BTreeSet<String>>,
    export_name: String,
    with_game_files: bool,
    confirm: Confirm,
    /// the status line with an Undo button, and the mods as they were before it (switch all on or off)
    undo: Option<(String, Vec<(String, bool)>)>,
    picture_asked: bool,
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
    keys_search: String,
    pics: pics::Pics,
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
        // "setups" and "support" were pages of their own until 1.5.86; they are part of these now
        Some("servers" | "setups") => Page::Servers,
        Some("support") => Page::Problems,
        Some("home") => Page::Home,
        Some(p) if dispatch::tab_named(p).is_some() => Page::Crew,
        _ if o.pack.is_some() => Page::Packs,
        _ => Page::Start,
    };
    let view = o.view.clone();
    let sheet = if page == Page::Controls { o.pick.as_deref().and_then(|p| crate::controls::SHEETS.iter().position(|s| s.id == p)).unwrap_or(0) } else { 0 };
    let map_machine = if page == Page::Maps { o.pick.clone() } else { None };
    let mut app = App {
        game_text: game.as_ref().map(|g| g.display().to_string()).unwrap_or_default(),
        desk: { let mut d = dispatch::Desk::new(); d.tab = o.page.as_deref().and_then(dispatch::tab_named).unwrap_or(d.tab); d.setup_details = o.page.as_deref() == Some("own"); d }, game, persist, cfg, page, data: None, loading: None, job: None, toast: (String::new(), false), stuck: Default::default(), running_toast_look: None, picked: o.pick, search: String::new(), shelf: Default::default(),
        pack_path: None, pack: None, pack_pick: BTreeSet::new(), allow_plugins: false, export_pick: None, export_name: "My Dirt Town mods".to_string(),
        with_game_files: false, confirm: Confirm::None, undo: None, picture_asked: false, purge: false, shot: o.shot, frames: 0, shot_asked: false,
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
        keys_search: String::new(),
        pics: Default::default(),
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
    // the game's own Roboto; the launcher's own copy (assets/fonts, SIL OFL) when there is no game to read
    let body = from_game("fonts/Roboto-Medium.ttf").or_else(|| Some(include_bytes!("../assets/fonts/Roboto-Medium.ttf").to_vec())).or_else(bahn);
    let bold = from_game("fonts/Roboto-Bold.ttf").or_else(|| Some(include_bytes!("../assets/fonts/Roboto3-Bold.ttf").to_vec())).or_else(bahn);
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

    theme::load_scene(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT; // the picture and the glass lie behind every page
    v.window_fill = CARD;
    v.faint_bg_color = CARD_HI;
    v.extreme_bg_color = FIELD;
    v.code_bg_color = CARD_HI;
    // no override: hints and links keep their own colours; the widgets below carry the ink
    v.selection.bg_fill = Color32::from_rgb(0x50, 0x56, 0x5a);
    v.selection.stroke = Stroke::new(1.5_f32, INK);
    v.hyperlink_color = Color32::from_rgb(0xb4, 0xd0, 0xe6);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.rounding = Rounding::same(theme::R_CTL);
        w.fg_stroke = Stroke::new(1.5_f32, INK);
        w.expansion = 0.0;
    }
    let line = Stroke::new(1.0_f32, LINE);
    v.widgets.noninteractive.bg_stroke = line;
    v.widgets.noninteractive.bg_fill = CARD;
    // buttons: a lighter pane of the same glass
    v.widgets.inactive.bg_fill = Color32::from_rgb(0x4a, 0x50, 0x54);
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.inactive.bg_stroke = line;
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x41, 0x46, 0x49);
    v.widgets.hovered.weak_bg_fill = TICKET;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(56));
    v.widgets.active.bg_fill = Color32::from_rgb(0x50, 0x55, 0x59);
    v.widgets.active.weak_bg_fill = Color32::from_white_alpha(56);
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(80));
    v.widgets.open.weak_bg_fill = TICKET;
    v.widgets.open.bg_fill = theme::BAR;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(56));
    v.menu_rounding = Rounding::same(10.0);
    v.popup_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 6.0), blur: 20.0, spread: 0.0, color: Color32::from_black_alpha(110) };
    v.window_rounding = Rounding::same(theme::R_CARD);
    v.window_stroke = Stroke::new(1.0_f32, Color32::from_white_alpha(36));
    v.window_shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 10.0), blur: 36.0, spread: 0.0, color: Color32::from_black_alpha(140) };
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    s.spacing.button_padding = Vec2::new(14.0, 7.0);
    s.spacing.interact_size = Vec2::new(40.0, 32.0);
    s.spacing.icon_width = 18.0;
    s.spacing.menu_margin = egui::Margin::same(8.0);
    s.animation_time = 0.09;
    for (ts, f) in s.text_styles.iter_mut() {
        *f = match ts {
            egui::TextStyle::Heading => egui::FontId::new(26.0, egui::FontFamily::Name(BOLD.into())),
            egui::TextStyle::Button => egui::FontId::new(14.5, egui::FontFamily::Name(BOLD.into())),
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
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.spacing_mut().icon_spacing = 8.0;
    for (link, icon) in SIDEBAR_LINKS.iter().zip(icons) {
        let label = bold(link.label, 14.0).color(INK);
        let button = match icon {
            Some(icon) => egui::Button::image_and_text((icon.id(), Vec2::splat(16.0)), label),
            None => egui::Button::new(label),
        };
        let response = ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(link.tooltip);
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
        t.push_str(&format!("  {}: {}
", if who.is_empty() { "game" } else { &who }, crate::said::flat(&p)));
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
        return Err("Set up the mods on Play first. Until then, start the game and pick the map in its site list.".into());
    }
    let custom = site.starts_with(crate::spawns::CUSTOM);
    let has_rows = spawns.iter().any(|s| s.site == site);
    // the row the game lists: a custom map with added machines is our copy; without, the player's own
    let row = if custom && has_rows { crate::spawns::custom_out_id(site) } else { site.rsplit('/').next().unwrap_or(site).to_string() };
    let save_names = if custom && !has_rows { vec![format!("player-{row}.save"), format!("{row}.save")] } else { vec![format!("{row}.save")] };
    let saved = crate::spawns::homes(game).iter().any(|h| save_names.iter().any(|n| h.join("saves").join(n).is_file()));
    let action = if saved { 3 } else { 1 };
    std::fs::write(game.join("dt_autostart.toml"), format!("# Play this map (the launcher's Maps page): read once by the sideloader at the start screen\nsite = \"{row}\"\nwait_frames = 60\naction = {action}\n"))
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
/// A failed connection in words anyone understands; the full text stays on hover for a bug report.
fn plain_error(text: &str) -> Option<&'static str> {
    let l = text.to_ascii_lowercase();
    let net = ["connection failed", "connect error", "dns failed", "network error", "timed out reading", "failed to lookup address"];
    net.iter().any(|w| l.contains(w)).then_some("Can't reach the internet. Check your connection and try again.")
}
fn is_running_message(text: &str) -> bool {
    text.starts_with("Dirt Town is already running") || text.starts_with("Dirt Town is running.")
}
fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(BOLD.into())).size(size)
}
/// Helper copy under a heading or beside a button.
fn type_(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).size(size.max(12.5))
}

/// How long ago a time in Unix seconds was, in words.
fn ago(unix: u64) -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).saturating_sub(unix);
    if s < 90 { "Just now".to_string() } else if s < 5400 { format!("{} minutes ago", s / 60) } else if s < 172_800 { format!("{} hours ago", s / 3600) } else { format!("{} days ago", s / 86_400) }
}

fn workshop_status(m: &crate::workshop::Mod) -> (&'static str, Color32) {
    match (m.pending, m.enabled) {
        (_, Some(false)) => ("Off", MUTED),
        (true, _) => ("Pending", MUTED),
        _ if m.shadowed => ("Local", MUTED),
        (_, None) => ("Check", MUTED),
        _ if !m.issues.is_empty() => ("Check", RED),
        _ => ("On", GREEN),
    }
}

fn workshop_link(ui:&mut egui::Ui,id:u64){
    ui.hyperlink_to(format!("Steam #{id}"),format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"));
}

/// "large_loader" as "Large loader".
fn sentence(s: &str) -> String {
    let t = s.replace('_', " ");
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}
/// A small tag: what state something is in, in words, edged in its colour.
fn chip(ui: &mut egui::Ui, text: &str, fg: Color32) -> egui::Response {
    let gal = ui.painter().layout_no_wrap(text.to_string(), theme::font(12.5), fg);
    let (r, resp) = ui.allocate_exact_size(gal.size() + Vec2::new(14.0, 6.0), egui::Sense::hover());
    ui.painter().rect_filled(r, Rounding::same(6.0), FIELD);
    ui.painter().galley(r.center() - gal.size() / 2.0, gal, fg);
    resp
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
            ui.label(bold("News", 18.0).color(INK));
            ui.add_space(4.0);
            chip(ui, "From GitHub", RED);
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
            if ui.button(if *more { "Less" } else { "More" }).clicked() {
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
        let d = p.text(egui::pos2(right, cy + 1.0), egui::Align2::LEFT_CENTER, &v.date, egui::FontId::new(12.5, egui::FontFamily::Monospace), MUTED);
        right = d.right() + 12.0;
    }
    if mine {
        p.text(egui::pos2(right, cy + 1.0), egui::Align2::LEFT_CENTER, "You have this version", theme::font(13.5), GREEN);
    }
    match open {
        None => {
            let n = v.bullet_count();
            p.text(egui::pos2(rect.right(), cy), egui::Align2::RIGHT_CENTER, format!("{n} change{}", if n == 1 { "" } else { "s" }), theme::font(13.5), MUTED);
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
            p.text(egui::pos2(rect.right(), cy), egui::Align2::RIGHT_CENTER, format!("{n} change{}", if n == 1 { "" } else { "s" }), theme::font(13.5), MUTED);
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
            ui.label(bold(&g.title, 14.0).color(AMBER));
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
/// The sheet itself: a pane of glass, drawn under the content.
fn sheet<R>(ui: &mut egui::Ui, _fill: Color32, _mark: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let under = ui.painter().add(egui::Shape::Noop);
    let r = egui::Frame::none().inner_margin(egui::Margin { left: 20.0, right: 20.0, top: 18.0, bottom: 20.0 }).show(ui, add);
    ui.painter().set(under, egui::Shape::Vec(theme::glass(ui.ctx(), r.response.rect, Rounding::same(theme::R_CARD))));
    r.inner
}

/// A sheet that starts closed: what most players never need, one click away.
fn fold(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::CollapsingHeader::new(bold(title, 15.0)).id_source(title).show(ui, |ui| {
            ui.add_space(6.0);
            add(ui)
        });
    });
}

/// A page title.
fn banner_title(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(bold(text, 28.0).color(INK)).selectable(false));
}

/// A heading on a sheet: its number, or a tick once it is done, then the title.
fn step_head(ui: &mut egui::Ui, n: &str, title: &str, done: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::hover());
    let p = ui.painter();
    let cy = rect.top() + 13.0;
    let mut x = rect.left();
    if !n.is_empty() || done {
        let c = egui::pos2(x + 13.0, cy);
        p.circle_filled(c, 13.0, if done { theme::ON } else { TICKET });
        if done {
            p.add(egui::Shape::line(vec![c + Vec2::new(-5.5, 0.5), c + Vec2::new(-1.5, 4.5), c + Vec2::new(6.0, -4.0)], Stroke::new(2.4_f32, INK)));
        } else {
            p.text(c, egui::Align2::CENTER_CENTER, n, theme::font_b(14.0), INK);
        }
        x += 38.0;
    }
    p.text(egui::pos2(x, cy), egui::Align2::LEFT_CENTER, title, theme::font_b(19.0), INK);
}
/// One game to pick: its name, and whether it is the one in use.
fn game_tile(ui: &mut egui::Ui, name: &str, sub: &str, selected: bool, enabled: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(280.0, 56.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, enabled, selected, name));
    let hot = enabled && resp.hovered();
    let p = ui.painter();
    p.rect(rect, Rounding::same(theme::R_CTL), if selected || hot { TICKET } else { CARD_HI }, Stroke::new(1.0_f32, if selected { MUTED } else { LINE }));
    let dot = egui::pos2(rect.left() + 22.0, rect.center().y);
    p.circle_stroke(dot, 7.0, Stroke::new(1.5_f32, INK));
    if selected {
        p.circle_filled(dot, 3.8, INK);
    }
    p.text(egui::pos2(rect.left() + 42.0, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, name, theme::font_b(16.5), INK);
    p.text(egui::pos2(rect.left() + 42.0, rect.center().y + 11.0), egui::Align2::LEFT_CENTER, sub, theme::font(13.0), MUTED);
    if resp.has_focus() {
        theme::focus_ring(ui, rect);
    }
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}
fn fact(ui: &mut egui::Ui, label: &str, value: &str, col: Color32) {
    if value.is_empty() {
        return;
    }
    ui.horizontal_top(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(96.0, 18.0), egui::Sense::hover());
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, label, theme::font(13.0), MUTED);
        ui.add(egui::Label::new(RichText::new(value).size(14.0).color(col)).wrap());
    });
}
/// The one primary action of a page, in the accent. `fill` and `fg` are kept for the callers.
fn big_button(ui: &mut egui::Ui, text: &str, _fill: Color32, _fg: Color32, enabled: bool) -> bool {
    let id = ui.next_auto_id();
    let hot = enabled && ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let fill = if hot { theme::YELLOW_HOT } else { YELLOW };
let r = ui.add_enabled(enabled, egui::Button::new(bold(text, 20.0).color(ON_YELLOW)).fill(fill).stroke(Stroke::NONE).min_size(Vec2::new(200.0, 54.0)).rounding(Rounding::same(10.0)));
    if r.has_focus() {
        theme::focus_ring(ui, r.rect);
    }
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
    fn start_fix(&mut self, game: &PathBuf) {
        let (g, slot) = (game.clone(), self.fix_slot.clone());
        let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(game));
        self.keep_own_on = false;
        self.cancel.store(false, Ordering::Relaxed);
        let cancel = self.cancel.clone();
        self.run_job("Checking your install", move |pr| {
            *slot.lock().unwrap() = Some(fix_plan(&g, &st, pr, &cancel));
            Ok("Checked. Nothing changes until you press Fix my mods in the list.".into())
        });
    }
    /// Files that differ from the official ones, or something in the Workshop mods to look at.
    fn needs_review(&self) -> bool {
        self.data.as_ref().is_some_and(|d| !d.health.changed.is_empty() || !crate::guard::conflicts(&d.workshop).is_empty() ||
            d.workshop.unreadable || crate::switches::missed(&d.workshop) || !d.workshop.missing.is_empty())
    }
    /// Everything is in place: the Play page shows its one button.
    fn ready_to_play(&self) -> bool {
        !self.needs_review() && self.data.as_ref().map_or(false, |d| {
            let installed: BTreeSet<String> = d.mods.iter().map(|m| m.id.clone()).collect();
            let sl_ok = d.state.sideloader == Sideloader::Current && d.state.stock_game().map_or(false, sideloader_knows);
            let set = release_set_from(&self.bundled_ok(), &d.state);
            let missing = (d.tools_missing && installed.contains("dt_tools")) || (base_needed_in(&set) && !d.base_installed) || missing_pack_entry(&set, &installed, d.hidden_grader);
            d.state.stock() && sl_ok && !missing && d.mods.iter().any(|m| m.on)
        })
    }
    /// FIX MY INSTALL and the stamp, on the Start page and the Problems page (1.5.13).
    fn fix_card(&mut self, ui: &mut egui::Ui, game: &PathBuf) {
        let busy = self.job.is_some();
        if self.game_stamps.as_ref().map_or(true, |g| &g.0 != game) {
            self.game_stamps = Some((game.clone(), game_stamps(game)));
        }
        let logged = self.game_stamps.as_ref().map(|g| g.1.clone()).unwrap_or_default();
        if let Some((theirs, ours)) = &logged.turned_away {
            ui.label(bold("A friend was turned away", 14.0).color(RED));
            ui.add(egui::Label::new(type_(format!("The game turned a friend away because your game data differs: their code {theirs}, yours {ours}. Both of you press Fix my mods, then compare codes below."), 13.0).color(INK)).wrap());
            ui.add_space(4.0);
        }
        step_head(ui, "", "Repair my mods", false);
        ui.label(type_("Checks every file, downloads what is missing, and shows you what it would change first. Your saves stay as they are.", 14.0).color(MUTED));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if big_button(ui, "Fix my mods", AMBER, INK, !busy) {
                self.start_fix(game);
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
                ui.label(bold("Your mod code", 14.0).color(INK));
                ui.label(type_(summary, 13.5).color(INK));
                let short = stamp.split_whitespace().nth(1).unwrap_or("");
                ui.label(RichText::new(format!("Your code: {short}")).monospace().size(14.0).color(INK));
                if let Some(h) = &logged.hosted {
                    ui.label(RichText::new(format!("Game code from your last hosted session: {h}")).monospace().size(13.0).color(MUTED))
                        .on_hover_text("What the game itself worked out when you last made a lobby. It can be older than a fix: host again to see the new one.");
                }
            }
            None if self.page==Page::Workshop=>{},
            None => {
                if let Some(h) = &logged.hosted {
                    ui.label(RichText::new(format!("Game code from your last hosted session: {h}")).monospace().size(13.0).color(MUTED));
                }
                step_head(ui, "", "Compare with a friend", false);
                ui.label(type_("Can't join each other? Both press Make my code. The host copies theirs, the other pastes it here.", 14.0).color(MUTED));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some((_, _, stamp)) = &ready {
                if ui.button("Save code").clicked(){
                    if let Some(path)=rfd::FileDialog::new().set_file_name("Dirt-Town-code.txt").add_filter("Code",&["txt"]).save_file(){
                        self.toast=match std::fs::write(path,stamp){Ok(())=>("Code saved.".into(),false),Err(e)=>(e.to_string(),true)};
                    }
                }
                if ui.button("Copy my code").on_hover_text("One line: the code, the game version and each mod on with a short hash of its files. No user name or Steam id.").clicked() {
                    ui.output_mut(|o| o.copied_text = stamp.clone());
                    self.toast = ("Code copied. Share the entire line or save it as a file.".to_string(), false);
                }
            }
            if ui.add_enabled(!busy, egui::Button::new(if ready.is_some() { "Make my code again" } else { "Make my code" })).clicked() {
                let (g, slot) = (game.clone(), self.ready_slot.clone());
                let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(game));
                self.run_job("Making your code", move |pr| {
                    let set = release_set(&st);
                    let name = set.last().map_or("No release pack beside the launcher".to_string(), |(_, m)| m.name.clone());
                    *slot.lock().unwrap() = Some((g.clone(),ready_summary(&g, &name, &set_order(&set), pr)));
                    Ok("Code made.".into())
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open the host's code").clicked(){
                if let Some(path)=rfd::FileDialog::new().add_filter("Code",&["txt"]).pick_file(){
                    self.stamp_result=None;
                    self.host_stamp.clear();
                    match crate::report_compare::read(&path){Ok(s)=>self.host_stamp=s.trim().to_owned(),Err(e)=>self.toast=(e,true)}
                }
            }
            if ui.add(theme::line_edit(&mut self.host_stamp).hint_text("Paste the host's code here").char_limit(crate::preflight::LIMIT).desired_width(245.0)).changed(){self.stamp_result=None;}
            if ui.add_enabled(!busy && !self.host_stamp.trim().is_empty(), egui::Button::new("Compare")).clicked() {
                self.stamp_result = Some(match &ready {
                    Some((_, _, mine)) => crate::report_compare::compare_stamps(&self.host_stamp, mine).unwrap_or_else(|x| x),
                    None => "Make your own code first (Make my code), then compare.".to_string(),
                });
            }
        });
        if let Some(r) = &self.stamp_result {
            ui.add(egui::Label::new(type_(r, 13.0).color(if r.starts_with("Same code") { GREEN } else { RED })).wrap());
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
            let tidied = (!said.is_empty()).then(|| crate::said::join(said));
            let mods = list_mods(&game);
            let deps = crate::deps::needs(&game, &mods);
            let native_here = if native_to_for(&game, state_build(&state)) == NativeTo::Install { Vec::new() } else { native_in_install(&game) };
            let old_build = state_build(&state).map(|b| library::made_for_another_build(&game, &mods, b)).unwrap_or_default();
            let home_mods = data_home(&game).map(|h| { let m = game_mods_in(&h); (h, m) });
            let hidden_grader = crate::equipment_020::empty_grader(&game.join("mods"));
            let base_installed = crate::core::base_installed(&game.join("mods"));
            let _ = tx.send(Loaded { #[cfg(feature = "spawner-studio")] studio_pending: crate::updater::studio::pending(&game), health: crate::guard::audit(&game,false,&Progress::default()), tools_missing: public_tools_missing(&game,&state), workshop: crate::workshop::scan(&game), state, mods, last: last_start(&game), deps, tidied, native_here, old_build, home_mods, base_installed, hidden_grader });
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
            if big_button(ui, "End the stuck Dirt Town", AMBER, INK, !busy) {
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
            v.push(("Mod tools".into(), crate::said::with_details("A part of the mod tools is missing or changed. Press Fix my mods.", path)));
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
            let names: Vec<String> = prov.iter().map(|p| self.mod_title(p)).collect();
            let on = names.first().cloned().unwrap_or_default();
            v.push((id, crate::said::with_details(&format!("Its machines need {}, which is off: they would be invisible. Switch {on} on in Mods.", names.join(" or ")), &files.join(", "))));
        }
        v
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
        let review = self.needs_review();
        let ready = self.ready_to_play();
        // 2026-12-06, a player's v1.3.0 screenshot: no pack beside the exe (the .exe downloaded alone) and no mods in
        // the game said "YOU'RE ALL SET ... 0 MODS READY". Now it asks for the mods first.
        let no_mods = self.data.as_ref().is_some_and(|d| d.state.stock() && !d.mods.iter().any(|m| m.on)
            && release_set_from(&self.bundled_ok(), &d.state).is_empty());
        if ready && !self.desk.setup_details {
            if let Some(game) = self.game.clone() {
                self.quick_play(ui, game);
                return;
            }
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // one readable column: a newcomer sees one step at a time
            ui.set_max_width(ui.available_width().min(720.0));
            let lost = self.game.is_none();
            let title = if self.desk.setup_details { "Game folder and own mods" } else if lost { "Find your game" } else if review { "One thing before you play" } else if no_mods { "Welcome to Dirt Town mods" } else { "Almost ready" };
            let sub = if self.desk.setup_details { "Pick your game and add mods you downloaded." }
                else if review { "Some mods don't match the official files, or a Workshop mod needs a look." }
                else if lost { "Show the launcher where Dirt Town is." }
                else if !picked { "Checking your game's files..." }
                else if self.data.as_ref().is_some_and(|d| !d.state.stock()) { "One thing to do in Steam first." }
                else { "Press the yellow button. It does the rest." };
            if self.desk.setup_details {
                banner_title(ui, title);
                ui.add_space(2.0);
                ui.label(type_(sub, 15.0).color(MUTED));
            } else {
                // the picture is behind this page: words stand on glass
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    banner_title(ui, title);
                    ui.add_space(2.0);
                    ui.label(type_(sub, 15.0).color(MUTED));
                });
            }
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
                step_head(ui, "", if self.game.is_some() { "Your game" } else { "Your game folder" }, picked && !self.desk.setup_details);
                ui.add_space(6.0);
                if let Some(g) = self.game.as_ref().filter(|g| !self.found.iter().any(|f| &f.path == *g)) {
                    ui.add(egui::Label::new(type_(format!("In use: {}", g.display()), 14.5).color(INK)).wrap());
                } else if self.found.is_empty() {
                    ui.label(RichText::new("Dirt Town was not found. Install it from Steam, or show the launcher where it is.").color(RED));
                }
                ui.horizontal_wrapped(|ui| {
                    for f in self.found.clone() {
                        let on = self.game.as_ref().map_or(false, |g| g == &f.path);
                        let sub = if on { "In use".to_string() } else { "Click to use this one".to_string() };
                        if game_tile(ui, f.game.name, &sub, on, !busy).on_hover_text(f.path.display().to_string()).clicked() && !on {
                            self.use_game(f.path.clone());
                        }
                    }
                    // with no game yet this is the one thing to do
                    let choose = if self.game.is_none() {
                        big_button(ui, "Choose a folder...", AMBER, INK, !busy)
                    } else {
                        ui.add_enabled(!busy, egui::Button::new("Choose a folder...")).clicked()
                    };
                    if choose {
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
                    ui.label(RichText::new("Checking the game's files...").color(MUTED));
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
            // ---------------- 2. set up, then play
            if !(ready && self.desk.setup_details) {
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, if review || ready || picked { "" } else { "2" }, if ready { "Play" } else if review { "Fix your mods" } else if !st.stock() { "The mods don't fit this version of the game" } else { "Get the mods" }, false);
                if review && st.stock() && sl_ok && !pack_missing {
                    ui.label(type_("The launcher checks every file, shows you what it would change, and repairs it. Your saves stay as they are.", 14.5).color(INK));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        // one yellow button: while an update waits it is the Update on its card
                        let fix = if self.update_waits() { ui.add_enabled(!busy, egui::Button::new(bold("Fix my mods", 18.0)).min_size(Vec2::new(200.0, 54.0))).clicked() } else { big_button(ui, "Fix my mods", AMBER, INK, !busy) };
                        if fix {
                            self.start_fix(&game);
                        }
                        ui.add_space(8.0);
                        if ui.add_enabled(!busy, egui::Button::new(bold("Play anyway", 15.0)).min_size(Vec2::new(130.0, 54.0)).rounding(Rounding::same(10.0))).clicked() {
                            let g = game.clone();
                            self.run_job("Starting Dirt Town", move |pr| {
                                pr.say("checking your mods");
                                play(&g)
                            });
                        }
                    });
                    return;
                }
                ui.add_space(6.0);
                if !st.stock() {
                    // the short way out first; the branch and build numbers for a bug report on hover
                    ui.add(egui::Label::new(type_(st.wrong_build_short(), 15.0).color(INK)).wrap()).on_hover_text(st.wrong_build_help());
                    ui.add_space(6.0);
                    if big_button(ui, "Play without mods", AMBER, INK, !busy) {
                        let g=game.clone();
                        self.run_job("Starting Dirt Town",move |pr| {pr.say("checking your mods");play(&g)});
                    }
                    return;
                }
                if no_mods {
                    ui.add(egui::Label::new(RichText::new("Downloads the mods and puts them in the game. Your saves stay as they are.").size(15.0).color(INK)).wrap());
                    ui.add_space(6.0);
                    let pack = self.update.as_ref().filter(|u| u.pack.is_some() || u.base.is_some())
                        .map(|u| (u.clone(), u.pack.as_ref().map_or(0, |p| p.size) + u.base.as_ref().map_or(0, |p| p.size)));
                    match pack {
                        Some((rel, size)) => {
                            if big_button(ui, &format!("Set up mods ({})", mb(size)), AMBER, INK, !busy) {
                                self.start_setup(Some(rel));
                            }
                            ui.label(type_("Close Dirt Town first.", 12.5).color(MUTED));
                        }
                        None => {
                            if self.update_rx.is_none() && crate::core::is_public3(&st) && !installed.contains("dt_tools") {
                                if big_button(ui,"Get the mods",AMBER,INK,!busy){
                                    self.start_setup(Some(crate::updater::recovery_release(&game)));
                                }
                                ui.label(type_("Up to 2.4 GB to download. Close Dirt Town first.", 13.5).color(MUTED));
                            }else{
                                ui.label(type_(if self.update_rx.is_some() { "Looking for the mods..." } else { "No mods found for this game version yet. Try again later." }, 13.0).color(MUTED));
                            }
                        }
                    }
                    return;
                }
                if tools_gap {
                    ui.label(bold("The tools need an update",16.0).color(RED));
                    ui.label(type_("Your game got an update from Steam. Press Set up mods to get the tools that fit it.",14.0).color(INK));
                } else if fitting.is_none() && (!sl_ok || pack_missing) {
                    let name = st.game.map_or("this game", |g| g.name);
                    ui.label(RichText::new(if self.bundled.is_empty() {
                        "No mods found to set up. Check your connection and open the launcher again. Your own mods work without them.".to_string()
                    } else {
                        format!("The mods that came with this launcher are not for {name}. Pick your other game, or add your own mods.")
                    }).color(MUTED));
                    ui.add_space(6.0);
                }
                let need_setup = !sl_ok || pack_missing;
                ui.horizontal(|ui| {
                    if need_setup {
                        if big_button(ui, "Set up mods", AMBER, INK, !busy) {
                            self.start_setup(self.update.clone().filter(|r| r.pack.is_some()));
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            ui.label(bold("Close Dirt Town first", 16.0).color(INK));
                            ui.label(type_(if base_missing { "Downloads the machines and maps, then sets them up." } else { "Puts the mods in the game. Your saves stay as they are." }, 13.5).color(MUTED))
                                .on_hover_text("Windows may ask about the launcher: it isn't signed.");
                        });
                    } else {
                        if big_button(ui, "Play", AMBER, INK, !busy) {
                            let g=game.clone();
                            self.run_job("Starting Dirt Town",move |pr| {pr.say("checking your mods");play(&g)});
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.add_space(4.0);
                            ui.label(bold(format!("{n_on} mods ready"), 19.0).color(GREEN));
                            ui.label(type_("Playing with friends? Everyone needs the same mods.", 13.5).color(MUTED));
                            ui.label(type_("One of you presses Host in the game, the others Join.", 13.5).color(MUTED));
                        });
                    }
                });
            });
            ui.add_space(16.0);
            }
            if !self.desk.setup_details {
                if ui.add(egui::Button::new("Other game folder, or a mod you downloaded").fill(BAR)).clicked(){self.desk.setup_details=true;}
                return;
            }
            // the News box sits under the PLAY ticket, so it never pushes the main buttons down
            news_card(ui, &self.news, &mut self.news_more);
            // ---------------- 3. your own mods
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", "Add a mod you downloaded", false);
                ui.label(type_("Pick its folder or .zip, or drag it onto this window. It is switched on right away.", 13.5).color(MUTED));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let ok = !busy && sl_ok;
                    if ui.add_enabled(ok, egui::Button::new("Mod folder...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("The mod's folder (the one with mod.toml)").pick_folder() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("Mod .zip...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("zip", &["zip"]).pick_file() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("Mod pack...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Dirt Town pack", &PACK_EXTENSIONS).pick_file() {
                            self.open_pack(p);
                        }
                    }
                });
                if ui.button("Open the mods folder").clicked() {
                    open_in_explorer(&game.join("mods"));
                }
                if !sl_ok {
                    ui.label(bold("Set up the mods on Play first", 13.5).color(RED));
                }
                ui.add_space(2.0);
                ui.label(type_("Only add mods from people you trust: a mod can run code inside your game.", 12.5).color(MUTED));
                ui.hyperlink_to("How to make a mod", "https://github.com/Componentopierce/dirttown-launcher/blob/main/MODDING.md");
            });
            ui.add_space(16.0);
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
            ui.label(bold(title, 25.0));
            let Some(game) = self.game.clone() else {
                ui.label(RichText::new("Neither Dirt Town nor Dirt Town Demo was found through Steam. Set the game's folder under Settings.").color(RED));
                return;
            };
            ui.label(RichText::new(game.display().to_string()).size(13.0).color(MUTED));
            ui.add_space(10.0);
            let Some(d) = &self.data else {
                ui.label(RichText::new("Checking the game's files...").color(MUTED));
                return;
            };
            let (stock, sl) = (d.state.stock(), d.state.sideloader.clone());
            let updated = d.state.updated_to();
            let files_chip = match (d.state.stock_game(), d.state.updated_to()) {
                (Some(_), _) => "Game files are original",
                (None, Some(_)) => "Steam updated the game",
                _ => "Game files were changed",
            };
            let knows = d.state.stock_game().map_or(true, sideloader_knows);
            let (n_on, n_all) = (d.mods.iter().filter(|m| m.on).count(), d.mods.len());
            ui.horizontal_wrapped(|ui| {
                chip(ui, files_chip, if stock { GREEN } else { RED });
                match &sl {
                    Sideloader::Current if !knows => chip(ui, "Mod loader does not fit this game version", RED),
                    Sideloader::Current => chip(ui, "Mod loader installed", GREEN),
                    Sideloader::Missing => chip(ui, "Mod loader not installed", AMBER),
                    Sideloader::Other(_) => chip(ui, "Another mod loader is there", RED),
                };
                chip(ui, &format!("{n_on} of {n_all} mods on"), CREAM);
            });
            ui.add_space(18.0);
            let ready = stock && sl == Sideloader::Current && knows;
            let busy = self.job.is_some();
            ui.horizontal(|ui| {
                if big_button(ui, if ready { "Play" } else { "Play without mods" }, AMBER, INK, !busy) {
                    let g=game.clone();
                    self.run_job("Starting Dirt Town",move |pr| {pr.say("checking your mods");play(&g)});
                }
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    if stock && sl != Sideloader::Current {
                        if ui.button("Install the mod loader").clicked() {
                            let r = install_sideloader(&game);
                            self.say(r);
                            self.refresh();
                        }
                        ui.label(RichText::new("One file beside the game. No game file is changed.").size(13.0).color(MUTED));
                    } else if let (false, Some(b)) = (stock, updated) {
                        ui.label(RichText::new("Mods will not load: Steam updated the game, and no release of these mods supports it yet.").color(RED)).on_hover_text(format!("Game build {b}"));
                        ui.label(RichText::new("Updating the launcher does not help until a release for this build is out. You can still play without mods.").size(13.0).color(MUTED));
                    } else if !stock {
                        ui.label(RichText::new("Mods will not load: the game's files are not ones this launcher knows.").color(RED));
                        ui.label(RichText::new("Open More, Fix a problem.").size(13.0).color(MUTED));
                    } else {
                        ui.label(RichText::new("Mods load as the game starts. Restart the game after you switch one.").size(13.0).color(MUTED));
                    }
                });
            });
        });
        ui.add_space(12.0);
        let last = self.data.as_ref().and_then(|d| d.last.clone());
        let d_build = self.data.as_ref().and_then(|d| d.state.stock_game().map(|g| g.build));
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::label_small(ui, "Last start");
            match last {
                None => {
                    ui.label("No record yet: the game has not been started with the sideloader.");
                }
                Some(l) => {
                    let when = ago(l.unix_time);
                    ui.label(format!("{when}: {} mod{} loaded{}", l.loaded.len(), if l.loaded.len() == 1 { "" } else { "s" }, if l.build_ok { "." } else { ", and the game version did not fit." }));
                    if !l.issue.is_empty() {
                        ui.label(RichText::new(format!("{} to fix: open More, Fix a problem", l.issue.len())).color(RED));
                    }
                    let build = d_build.map_or(String::new(), |b| format!("game build {b}, "));
                    egui::CollapsingHeader::new("For a bug report").id_source("last_start_details").show(ui, |ui| {
                        ui.add(egui::Label::new(type_(format!("{build}build check {}, {} exe patches in memory, {} skipped", if l.build_ok { "passed" } else { "failed" }, l.patches_applied, l.patches_skipped), 13.0).color(MUTED)).wrap());
                        ui.add(egui::Label::new(type_(format!("code running: {}", if l.features.is_empty() { "none".to_string() } else { l.features.join(", ") }), 13.0).color(MUTED)).wrap());
                    });
                }
            }
        });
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
                ui.add(egui::Label::new(type_(format!("{name} ({}) is in {at}. The launcher needs it in its own folder. Use it moves it there and sets up the mods, with no download.", mb(size)), 13.5).color(INK)).wrap());
                ui.add_space(6.0);
                if big_button(ui, "Use it", AMBER, INK, !busy) {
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
        } else if self.base_gone || (self.toast.1 && self.toast.0.starts_with(crate::updater::MISSING_BASE_START)) {
            let dir = crate::updater::exe_dir().ok();
            paper(ui, TICKET, |ui| {
                ui.set_width(ui.available_width());
                step_head(ui, "", "Models and maps pack missing", false);
                ui.add(egui::Label::new(type_(crate::updater::missing_base_message(dir.as_deref()), 13.5).color(RED)).wrap());
                ui.add_space(6.0);
                ui.hyperlink_to("Download the pack (1.7 GB)", crate::updater::base_download_url());
                if ui.add_enabled(!busy,egui::Button::new("Retry detection")).clicked(){self.check_for_updates()}
                if let Some(dir) = dir {
                    if ui.add_enabled(!busy, egui::Button::new("Open folder")).clicked() {
                        open_in_explorer(&dir);
                    }
                }
            });
            ui.add_space(16.0);
        }
    }

    /// The update ticket on the Start page: what the new release brings, UPDATE and LATER. Nothing downloads before
    /// UPDATE (updater.rs).
    /// Is the update card up? Update is the yellow button then, and Play a plain one.
    fn update_waits(&self) -> bool {
        // the base pack is nowhere (1.5.25): the mods pack alone cannot be set up, so only a new launcher is offered
        self.update.as_ref().is_some_and(|u| !self.update_later && !(self.base_gone && !u.newer_launcher()))
    }

    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let Some(u) = self.update.clone().filter(|_| self.update_waits()) else { return };
        let launcher_only = self.base_gone || (u.newer_launcher() && self.data.as_ref().is_some_and(|d|d.state.stock_game().is_none()));
        let busy = self.job.is_some();
        paper(ui, TICKET, |ui| {
            ui.set_width(ui.available_width());
            let head = if u.newer_launcher() { format!("Update {} ready", u.version_text()) } else { "New mods ready".to_string() };
            step_head(ui, "", &head, false);
            let mut bytes = u.base.as_ref().map_or(0, |a| a.size);
            if let Some(p) = u.pack.as_ref().filter(|_| !launcher_only) {
                bytes += p.size;
            }
            if u.newer_launcher() {
                bytes += u.launcher.as_ref().map_or(0, |a| a.size);
            }
            for line in &u.news {
                ui.add(egui::Label::new(type_(line, 13.5).color(INK)).truncate());
            }
            if launcher_only && self.cfg.auto_setup_mods!=Some(false) {
                ui.label("After restart the launcher will check for compatible mods and finish setup.");
            }
            let restart = if u.newer_launcher() { " The launcher restarts itself." } else { "" };
            ui.label(type_(format!("About {} to download.{restart} Close the game first.", mb(bytes)), 13.5).color(MUTED));
            ui.add_space(6.0);
            // test switch: DT_LAUNCHER_PRESS_UPDATE=<file> presses UPDATE once if that file is there (and deletes it)
            let test_press = !busy && std::env::var_os("DT_LAUNCHER_PRESS_UPDATE").map(PathBuf::from).map_or(false, |f| f.is_file() && std::fs::remove_file(&f).is_ok());
            ui.horizontal(|ui| {
                if big_button(ui, "Update", AMBER, INK, !busy) || test_press {
                    self.start_update(u.clone(), launcher_only);
                }
                ui.add_space(10.0);
                if ui.add_enabled(!busy, egui::Button::new("Later")).clicked() {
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
                if ui.button("All release notes").clicked() {
                    self.page = Page::Notes;
                }
                if ui.button("Got it").clicked() {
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
                ui.label(bold("New here?", 18.0).color(INK));
                ui.add(egui::Label::new(RichText::new("Set up the mods below, then press Play. To put a machine on a map, open More, Maps.").size(14.0).color(INK)).wrap());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Open help").clicked() {
                        self.page = Page::Help;
                        self.cfg.tip_seen = true;
                        if self.persist {
                            if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                        }
                    }
                    if ui.button("Got it").clicked() {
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
        banner_title(ui, "What's new");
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
                ui.painter().text(row.left_center(), egui::Align2::LEFT_CENTER, "Earlier versions", egui::FontId::new(18.0, egui::FontFamily::Name(BOLD.into())), INK);
                let any_open = rest.iter().any(|v| open.contains(&v.version));
                let b = egui::Rect::from_min_max(egui::pos2(row.right() - 112.0, row.top()), row.right_bottom());
                if ui.put(b, egui::Button::new(if any_open { "Close all" } else { "Open all" })).clicked() {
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
        banner_title(ui, "Guide");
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
            section(ui, "Get a machine", &[
                "In the game, press ` (the key left of 1). On a controller, click both sticks at once.",
                "Pick a machine and press Bring to me. It costs nothing.",
                "To put one away, stand next to it, open the same panel and press Delete (controller: X).",
                "Online, the host spawns machines. The host can let the others do it too: Guests in that panel.",
            ]);
            section(ui, "Machines that are always on a map", &[
                "Open More, Maps. Pick a machine and a map, then press Add to map.",
                "Doesn't it show? A saved game keeps the machines it had. Start that map as a new game.",
            ]);
            section(ui, "Play with friends", &[
                "One of you presses Host on the start screen, the others Join a game.",
                "Everyone needs the same mods and the same machines added to maps.",
                "Can't join? Open More, Fix a problem, and use Compare with a friend.",
            ]);
            section(ui, "When Steam updates the game", &[
                "The mods wait until they fit the new version. The launcher tells you when they do.",
                "On a beta version? In Steam: right-click Dirt Town, Properties, Betas, choose None.",
            ]);
            section(ui, "Something broken?", &[
                "Open More, Fix a problem, and press Fix my mods. It fixes most things.",
                "Still broken? Open More, Report a bug. The report has no name or Steam id in it.",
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
            theme::label_small(ui, "Restore a save");
            ui.label(type_("The game keeps an older copy when a save no longer fits its map. Close the game, then pick one to put it back.", 14.0).color(MUTED))
                .on_hover_text("When the game refuses a save because its map changed, and now and then when it saves over an older one, it keeps the old save in its backup folder. (A new game on a map does not: it starts a second save slot and keeps the first.) Pick one to put it back. Close the game first. Play it on the same Steam branch and with the same mods it was made with, or the game sets it aside again. If Steam asks about a Cloud conflict, pick the local files.");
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
                        if ui.button("Restore").clicked() {
                            pick = Some(i);
                        }
                        ui.label(bold(b.save_name.trim_end_matches(".save").replace('_', " "), 14.0).color(INK));
                        ui.label(type_(format!("set aside {}  ({})", b.when, mb(b.bytes)), 12.5).color(MUTED));
                    });
                }
            });
            if let Some(i) = pick {
                let r = crate::spawns::restore_save(&game, &list[i]);
                self.say(r);
            }
            if ui.button("Open the backup folder").clicked() {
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
                ui.vertical(|ui| {
                    if theme::toggle_if(ui, self.job.is_none(), &mut on, "Your own outfit").changed() {
                        self.say(crate::wardrobe::set(&game, on));
                    }
                    ui.label(type_("Ctrl+U in the game. Off shows the original outfits on this PC and keeps your look.", 12.5).color(MUTED));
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
            theme::label_small(ui, "Radio");
            if theme::toggle_if(ui, self.job.is_none(), &mut on, "Radio in the game").changed() {
                result = Some(crate::radio_keep::set_enabled(&dir, on)
                    .map(|_| "Radio setting saved. Restart Dirt Town to apply it.".to_string())
                    .map_err(|e| format!("Could not save the radio setting. {e}")));
            }
            ui.label(type_("Off turns off its sound, menus and keys on this PC. Restart the game after changing it.", 12.5).color(MUTED));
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
            theme::label_small(ui, "Backup beepers");
            let mut on = !muted;
            let a = theme::toggle(ui, &mut on, "Play the reverse beepers").changed();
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
            theme::label_small(ui, "Old excavator keys");
            let mut on = was;
            if theme::toggle(ui, &mut on, "Use the excavator keys from before December 10").changed() {
                let mut r = Ok(String::new());
                for h in &homes {
                    r = crate::classic_keys::set(h, on);
                    if r.is_err() {
                        break;
                    }
                }
                said = Some(r);
            }
            ui.label(type_("Works from the next start. F2 in the game flips between old and new.", 13.5).color(MUTED))
                .on_hover_text("Shift + W A S D drives, the arrows lift and curl, Shift + arrows work the thumb or rotator, Alt + arrows the gripper; W A S D still slew and work the stick. You can still change any key on the game's Controls page. Only on this PC: friends can have theirs different.");
            if own > 0 {
                ui.add_space(4.0);
                ui.label(type_(format!("You changed {own} excavator key(s) yourself in the game. Your own keys always win over the defaults."), 12.5).color(INK));
                if ui.button("Clear my excavator keys (the file is backed up)").clicked() {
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
    /// The 3D view: the model on the studio's dark floor.
    fn view_box(&mut self, ui: &mut egui::Ui, size: Vec2) {
        self.poll_model();
        let (inner, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let paper = Color32::from_rgb(0x2b, 0x2f, 0x32);
        let grid = Color32::from_rgb(0x44, 0x49, 0x4d);
        let small = theme::font(12.0);
        match &self.model {
            Some(Ok(m)) => {
                let m = m.clone();
                let mut orbit = self.orbit;
                let spin = ui.allocate_ui_at_rect(inner, |ui| crate::viewer::show(ui, &self.renderer, &m, &mut orbit, inner.size(), Color32::from_rgb(0x55, 0x5b, 0x5f), paper, grid)).inner;
                self.orbit = orbit;
                if spin {
                    ui.ctx().request_repaint();
                }
                ui.painter().text(inner.left_bottom() + Vec2::new(8.0, -6.0), egui::Align2::LEFT_BOTTOM,
                    format!("{:.1} x {:.1} x {:.1} m", m.size[0], m.size[1], m.size[2]), small.clone(), SIDE_MUTED);
                ui.painter().text(inner.right_top() + Vec2::new(-8.0, 6.0), egui::Align2::RIGHT_TOP, "Drag to turn, scroll to zoom", small, SIDE_MUTED);
            }
            Some(Err(x)) => {
                ui.painter().rect_filled(inner, Rounding::same(theme::R_CTL), paper);
                ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, format!("No model to show: {x}"), small, SIDE_MUTED);
            }
            None => {
                ui.painter().rect_filled(inner, Rounding::same(theme::R_CTL), paper);
                ui.painter().text(inner.center(), egui::Align2::CENTER_CENTER, "Reading the model...", small, SIDE_MUTED);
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
        if let Some(d) = &self.maps {
            self.pics.poll(ui.ctx(), &game, &d.machines);
        }
        let sheet_h = ui.available_height() - 4.0;
        let Some(d) = &self.maps else {
            sheet(ui, CARD, false, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold("Maps", 26.0).color(INK));
                ui.label(type_("Reading the machines and the maps...", 14.0).color(MUTED));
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
        let mut keys_of: Option<&str> = None;
        let needle = self.map_search.to_lowercase();
        sheet(ui, CARD, false, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(sheet_h - 40.0);
            ui.horizontal(|ui| {
                ui.label(bold("Maps", 26.0).color(INK));
                ui.label(type_(format!("{} machines, {} maps", machines.len(), sites.len()), 14.0).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Open folder").clicked() {
                        let p = game.join("mods").join(crate::spawns::SPAWN_MOD);
                        open_in_explorer(if p.is_dir() { &p } else { &game });
                    }
                    // 1.5.21: the box takes what is left on a narrow window instead of being cut
                    let w = (ui.available_width() - 8.0).clamp(90.0, 170.0);
                    ui.add(theme::line_edit(&mut self.map_search).hint_text(if w < 150.0 { "Search" } else { "Search machines" }).desired_width(w));
                });
            });
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
            ui.label(type_("Pick a machine and a map, then press Add to map. Playing online? Your friends need the same machines on the same maps.", 14.0).color(MUTED))
                .on_hover_text("They go into a mod of their own, mods\\my_spawns. No other mod's files are touched. The game turns away a friend whose mods differ: remove yours before you host or join.");
            ui.add_space(4.0);
            let h = ui.available_height();
            ui.horizontal_top(|ui| {
                // the machines, as the site register
                let list_w = if ui.available_width() < 760.0 { 260.0 } else { 300.0 };
                ui.allocate_ui_with_layout(Vec2::new(list_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    egui::ScrollArea::vertical().id_source("map_machines").auto_shrink([false, false]).show(ui, |ui| {
                        let mut last_class = String::new();
                        for m in &machines {
                            if !needle.is_empty() && !m.name.to_lowercase().contains(&needle) && !m.kind.contains(&needle) && !m.class.contains(&needle) {
                                continue;
                            }
                            if m.class != last_class {
                                last_class = m.class.clone();
                                ui.add_space(6.0);
                                ui.label(bold(sentence(&last_class), 13.0).color(MUTED));
                            }
                            let on_it = Some(m.key()) == self.map_machine;
                            let fr = egui::Frame::none().fill(if on_it { TICKET } else { Color32::TRANSPARENT }).inner_margin(egui::Margin::symmetric(6.0, 2.0));
                            let resp = fr.show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (pic, _) = ui.allocate_exact_size(Vec2::new(48.0, 30.0), egui::Sense::hover());
                                    self.pics.draw(ui.painter(), pic, &m.key(), &m.class);
                                    ui.add(egui::Label::new(bold(&m.name, 14.0).color(INK)).truncate()).on_hover_text(&m.name);
                                });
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
                    // Add to map and Play this map stay in sight; the rest of the column scrolls above them
                    let foot = if picked.is_some() { 62.0 } else { 0.0 };
                    let body = (ui.available_height() - foot).max(80.0);
                    egui::ScrollArea::vertical().id_source("map_right").auto_shrink([false, false]).max_height(body).show(ui, |ui| {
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
                            // a short window gives the 3D view less, so the map and the spot stay in sight above the buttons
                            self.view_box(ui, Vec2::new(w - 12.0, (body - 215.0).clamp(100.0, 190.0)));
                            ui.add_space(4.0);
                            ui.label(bold(&m.name, 20.0).color(INK));
                            ui.horizontal(|ui| {
                                ui.label(type_(sentence(&m.class.replace('_', " ")), 13.5).color(MUTED));
                                if let Some(id) = keys::sheet_of_machine(&m.class, &m.kind) {
                                    if ui.button("Keys").on_hover_text("The keys and buttons of this machine").clicked() {
                                        keys_of = Some(id);
                                    }
                                }
                            });
                            if let Some(e) = self.desk.paint_row(ui, &m.key()) {
                                self.toast = (e, true);
                            }
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(bold("Map", 15.0).color(INK));
                                let cur = sites.iter().find(|s| s.id == site_id).map(|s| s.name.clone()).unwrap_or_default();
                                egui::ComboBox::from_id_source("map_site").selected_text(cur).width(250.0).show_ui(ui, |ui| {
                                    for s in &sites {
                                        let from = match s.from.as_str() {
                                            "" => "the game".to_string(),
                                            "custom" => "your own map".to_string(),
                                            id => self.mod_title(id),
                                        };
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
                                ui.label(type_("Facing", 13.0).color(MUTED));
                                ui.add(egui::DragValue::new(&mut self.map_spot.2).speed(1.0).range(-360.0..=360.0).suffix(" deg"));
                            });
                            ui.label(type_("Where it stands on the map, in metres. It starts next to you.", 11.5).color(MUTED));
                            if site_id.starts_with(crate::spawns::CUSTOM) {
                                let cur = sites.iter().find(|s| s.id == site_id).map(|s| s.name.clone()).unwrap_or_default();
                                ui.add(egui::Label::new(RichText::new(format!("Your own map: it shows in the game as \"{cur} + my machines\", a copy with its own saves. Your map stays as it is.")).size(13.0).color(AMBER)).wrap());
                            }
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
                                ui.label(bold(&s.name, 14.0).color(INK));
                                ui.label(type_(format!("on {site_name} at {:.0}, {:.0}", s.x, s.z), 12.5).color(MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button(RichText::new("Remove").color(RED)).clicked() {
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
                    if let Some(m) = &picked {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if big_button(ui, "Add to map", INK, CARD, !site_id.is_empty()) {
                                add = Some(crate::spawns::Spawn { site: site_id.clone(), class: m.class.clone(), kind: m.kind.clone(), file: m.file.clone(),
                                    x: self.map_spot.0, z: self.map_spot.1, yaw_deg: self.map_spot.2, name: m.name.clone(), extra: m.extra.clone() });
                            }
                            ui.add_space(8.0);
                            if ui.add_enabled(!site_id.is_empty() && self.job.is_none(), egui::Button::new(bold("Play this map", 16.0).color(INK)).min_size(Vec2::new(160.0, 52.0)))
                                .on_hover_text("Starts the game straight on this map. It continues your save there if you have one.").clicked() {
                                let (g,id,entries)=(game.clone(),site_id.to_string(),spawns.to_vec());
                                self.run_job("Starting Dirt Town",move |_|play_map(&g,&id,&entries));
                            }
                        });
                    }
                });
            });
        });
        if let Some(id) = keys_of {
            self.open_keys(id);
        }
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

    /// One sheet per kind of machine, keyboard and controller side by side (controls.rs): the sheets in a column on
    /// the left, a search over every sheet's rows above the keys.
    fn controls_page(&mut self, ui: &mut egui::Ui) {
        let sheets = crate::controls::SHEETS;
        let sheet_h = ui.available_height() - 4.0;
        sheet(ui, CARD, false, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(sheet_h - 40.0);
            ui.horizontal(|ui| {
                ui.label(bold("Controls", 26.0).color(INK));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !self.keys_search.is_empty() && ui.button("Clear").clicked() {
                        self.keys_search.clear();
                    }
                    let w = (ui.available_width() - 8.0).clamp(160.0, 260.0);
                    ui.add(theme::line_edit(&mut self.keys_search).hint_text("Search keys and actions").desired_width(w));
                });
            });
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
            ui.add_space(4.0);
            let h = ui.available_height();
            let needle = self.keys_search.trim().to_lowercase();
            ui.horizontal_top(|ui| {
                let list_w = if ui.available_width() < 800.0 { 160.0 } else { 200.0 };
                ui.allocate_ui_with_layout(Vec2::new(list_w, h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    egui::ScrollArea::vertical().id_source("control_sheets").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (i, s) in sheets.iter().enumerate() {
                            let name = keys::sheet_name(s);
                            let on = needle.is_empty() && i == self.sheet;
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(list_w - 10.0, 28.0), egui::Sense::click());
                            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
                            if on || resp.hovered() || resp.has_focus() {
                                ui.painter().rect_filled(r, Rounding::same(theme::R_CTL), if on { TICKET } else { CARD_HI });
                            }
                            theme::text_cut(ui.painter(), egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, name, theme::font_b(13.5), if on { INK } else { MUTED }, r.width() - 14.0);
                            if resp.has_focus() {
                                theme::focus_ring(ui, r.shrink(2.0));
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(s.covers).clicked() {
                                self.sheet = i;
                                self.keys_search.clear();
                            }
                        }
                    });
                });
                let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, h), egui::Sense::hover());
                ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0_f32, LINE));
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), h), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    egui::ScrollArea::vertical().id_source(("controls", self.sheet, needle.is_empty())).auto_shrink([false, false]).show(ui, |ui| {
                        if !needle.is_empty() {
                            let mut any = false;
                            for s in sheets {
                                let rows = keys::matching(s, &needle);
                                if !rows.is_empty() {
                                    any = true;
                                    ui.label(bold(keys::sheet_name(s), 17.0).color(INK));
                                    keys::table(ui, &rows);
                                    ui.add_space(14.0);
                                }
                            }
                            if !any {
                                ui.label(bold("Nothing matches", 17.0).color(INK));
                                ui.label(type_("Try another word or key.", 13.5).color(MUTED));
                            }
                            return;
                        }
                        let sh = &sheets[self.sheet.min(sheets.len() - 1)];
                        ui.label(bold(keys::sheet_name(sh), 21.0).color(INK));
                        ui.add(egui::Label::new(type_(sh.covers, 12.5).color(MUTED)).wrap());
                        ui.add_space(6.0);
                        if sh.id == "excavator" {
                            self.classic_keys_card(ui); // also on Settings; here so players find it where the keys are
                            ui.add_space(6.0);
                        }
                        keys::table(ui, &sh.rows.iter().collect::<Vec<_>>());
                        if !sh.notes.is_empty() {
                            ui.add_space(12.0);
                            ui.label(bold("Good to know", 14.0).color(MUTED));
                            for n in sh.notes {
                                ui.add(egui::Label::new(RichText::new(*n).size(13.0).color(CREAM)).wrap());
                                ui.add_space(6.0);
                            }
                        }
                    });
                });
            });
        });
    }

    /// Controls on the sheet of a machine (the Keys button in Mods and Maps).
    fn open_keys(&mut self, id: &str) {
        if let Some(i) = crate::controls::SHEETS.iter().position(|s| s.id == id) {
            self.sheet = i;
            self.keys_search.clear();
            self.go(Page::Controls, 0);
        }
    }

    fn packs(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let Some(d) = &self.data else {
            ui.label("Reading the mods...");
            return;
        };
        let (state, mods) = (d.state.clone(), d.mods.clone());
        let busy = self.job.is_some();
        banner_title(ui, "Share a mod pack");
        ui.label(RichText::new("One file with your mods in it, to give to a friend. It never holds the game.").size(13.0).color(INK));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let page_w = ui.available_width() - 44.0;
            // ---------------- import
            card(ui, |ui| {
                ui.set_width(page_w);
                ui.set_max_width(page_w);
                theme::label_small(ui, "Import a pack");
                ui.horizontal(|ui| {
                    if ui.button("Choose a pack file...").clicked() {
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
                    ui.label(RichText::new("or drop a pack file or a mod .zip on this window").size(13.0).color(MUTED));
                });
                let (Some(path), Some(pack)) = (self.pack_path.clone(), self.pack.clone()) else { return };
                ui.label(RichText::new(path.display().to_string()).size(13.0).color(MUTED));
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
                            if theme::toggle(ui, &mut on, "").changed() {
                                if on { self.pack_pick.insert(md.id.clone()); } else { self.pack_pick.remove(&md.id); }
                            }
                            ui.label(category::title(&md.id, &if md.name.is_empty() { pretty(&md.id) } else { md.name.clone() }));
                            ui.label(RichText::new(format!("{}  {}", md.version, mb(md.bytes))).size(13.0).color(MUTED));
                            if installed.contains(md.id.as_str()) {
                                chip(ui, "Replaces yours", AMBER);
                            }
                            if !md.plugins.is_empty() {
                                chip(ui, "Runs code", RED);
                            } else if !md.code.is_empty() {
                                chip(ui, "Changes the game", AMBER);
                            }
                            if md.third_party {
                                ui.add(egui::Label::new(RichText::new(category::origin(&md.source)).size(13.0).color(MUTED)).truncate()).on_hover_text(&md.source);
                            }
                        });
                    }
                });
                let has_dll = m.mods.iter().any(|x| self.pack_pick.contains(&x.id) && !x.plugins.is_empty());
                if has_dll {
                    theme::toggle(ui, &mut self.allow_plugins, RichText::new("This pack carries program code that runs inside the game. I trust who made it.").color(RED));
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
                theme::label_small(ui, "Export a pack");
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
                    ui.add(theme::line_edit(&mut self.export_name).desired_width(240.0));
                    ui.label("Your name (optional)");
                    if ui.add(theme::line_edit(&mut self.cfg.author).desired_width(160.0)).lost_focus() && self.persist {
                        if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
                    }
                });
                theme::toggle(ui, &mut self.with_game_files, "Include mods made from another game's own files. Keep those to yourself.");
                ui.horizontal(|ui| {
                    if ui.button("All that are on").clicked() {
                        pick = mods.iter().filter(|m| m.on && (!m.game_files || self.with_game_files)).map(|m| m.id.clone()).collect();
                    }
                    if ui.button("None").clicked() {
                        pick.clear();
                    }
                    if ui.button("Only my own work").clicked() {
                        pick = mods.iter().filter(|m| m.on && !m.game_files && !m.third_party()).map(|m| m.id.clone()).collect();
                    }
                });
                let chosen: Vec<&ModEntry> = mods.iter().filter(|m| pick.contains(&m.id)).collect();
                let third = chosen.iter().filter(|m| m.third_party()).count();
                ui.label(format!("{} mods, {}", chosen.len(), mb(chosen.iter().map(|m| m.bytes).sum())));
                if third > 0 {
                    ui.label(type_(format!("{third} of them hold other people's models or sounds, marked with where they came from. You are sending their work too."), 13.5).color(MUTED));
                }
                let ids: Vec<String> = chosen.iter().map(|m| m.id.clone()).collect();
                let plan = export_plan(&mods, &ids, self.with_game_files);
                ui.label(RichText::new(if crate::core::export_locks() {
                    "The pack is protected: it only opens in this launcher."
                } else if chosen.iter().any(|m| m.locked.is_some()) {
                    "Protected mods can only be shared by the official launcher."
                } else {
                    "The pack is a plain one: anyone can open it."
                }).size(13.0).color(MUTED));
                if let Err(x) = &plan {
                    ui.label(RichText::new(x).color(RED));
                }
                if ui.add_enabled(plan.is_ok() && !ids.is_empty() && !busy, egui::Button::new(bold("Export pack...", 15.0).color(ON_YELLOW)).fill(YELLOW)).clicked() {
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
                ui.add_space(6.0);
                ui.separator();
                egui::ScrollArea::vertical().id_source("exportmods").max_height(ui.available_height().max(260.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for m in &mods {
                        let locked = m.game_files && !self.with_game_files;
                        if locked {
                            pick.remove(&m.id);
                        }
                        ui.horizontal(|ui| {
                            let mut on = pick.contains(&m.id);
                            if theme::toggle_if(ui, !locked, &mut on, "").changed() {
                                if on { pick.insert(m.id.clone()); } else { pick.remove(&m.id); }
                            }
                            ui.label(RichText::new(category::title(&m.id, &m.card.name)).color(if locked { MUTED } else { CREAM }));
                            ui.label(RichText::new(mb(m.bytes)).size(13.0).color(MUTED));
                            if m.game_files {
                                chip(ui, "Another game's files, left out", AMBER);
                            }
                            if !m.card.plugins.is_empty() {
                                chip(ui, "Runs code", RED);
                            }
                            if m.third_party() {
                                ui.add(egui::Label::new(RichText::new(category::origin(&m.source_note())).size(13.0).color(MUTED)).truncate()).on_hover_text(m.source_note());
                            }
                        });
                    }
                });
                self.export_pick = Some(pick);
            });
        });
    }

    fn workshop_page(&mut self,ui:&mut egui::Ui){
        let Some(game)=self.game.clone() else {ui.label("Pick your game on Play first.");return;};
        banner_title(ui,"Workshop");
        ui.horizontal(|ui|{
            if ui.add_enabled(self.loading.is_none() && self.job.is_none() && self.workshop_rx.is_none(),egui::Button::new("Look again")).clicked(){
                self.ready=None;
                self.stamp_result=None;
                let (tx,rx)=channel();
                let g=game.clone();
                std::thread::spawn(move||{let _=tx.send((crate::workshop::scan(&g),crate::guard::audit(&g,false,&Progress::default())));});
                self.workshop_rx=Some(rx);
            }
            if self.workshop_rx.is_some(){ui.spinner();}
        });
        ui.add_space(6.0);
        use crate::switches::Action;
        let idle=self.loading.is_none() && self.job.is_none() && self.workshop_rx.is_none();
        egui::ScrollArea::vertical().id_source("workshop-list").show(ui,|ui|{
            let Some(data)=&self.data else {ui.label("Reading game and Workshop files");return;};
            let inv=&data.workshop;
            let steam=inv.mods.iter().filter(|m|m.workshop_id.is_some()).count();
            card(ui,|ui|{
                ui.set_width(ui.available_width());
                ui.label(bold(if steam==0 {"No Workshop mods yet".to_string()}else{format!("{steam} from the Workshop")},17.0).color(INK));
                ui.label(type_("Subscribe on Steam, wait for the download, then press Play.",13.0).color(MUTED));
                const PAGE:&str="https://steamcommunity.com/app/5275590/workshop/";
                if steam==0 {
                    ui.add_space(6.0);
                    if big_button(ui,"Open the Steam Workshop",AMBER,INK,true){ui.ctx().open_url(egui::OpenUrl::new_tab(PAGE));}
                } else {
                    ui.hyperlink_to("Open the Steam Workshop",PAGE);
                }
                for w in &inv.warnings{ui.label(type_(w,13.0).color(RED));}
                if !inv.pending.is_empty(){
                    ui.label(type_("Waiting for Steam to finish downloading or identify these items.",13.0).color(RED));
                    ui.horizontal_wrapped(|ui|{for id in &inv.pending{workshop_link(ui,*id);}});
                }
                if !inv.sites.is_empty(){
                    ui.collapsing("Workshop sites",|ui|{ui.horizontal_wrapped(|ui|{for id in &inv.sites{workshop_link(ui,*id);}});});
                }
                // a search box only for a list long enough to need one
                if inv.mods.len()>6 || !self.workshop_filter.is_empty() || self.workshop_issues {
                    ui.horizontal_wrapped(|ui|{
                        ui.add(theme::line_edit(&mut self.workshop_filter).hint_text("Search").desired_width(260.0));
                        theme::toggle(ui, &mut self.workshop_issues,"Needs attention");
                    });
                }
                let needle=self.workshop_filter.trim().to_lowercase();
                let mut shown=0;
                // Steam's items first, then the copies that lie in a folder on this PC, under their own heading
                let mut list:Vec<&crate::workshop::Mod>=inv.mods.iter().collect();
                list.sort_by_key(|m|m.workshop_id.is_none());
                let mut local_head=false;
                for m in list{
                    let warn=!m.issues.is_empty() || m.enabled.is_none() || m.pending;
                    if self.workshop_issues && !warn {continue;}
                    if !m.matches(&needle) {continue;}
                    shown+=1;
                    if m.workshop_id.is_none() && !local_head {
                        local_head=true;
                        ui.add_space(10.0);
                        theme::label_small(ui,"Copies on this PC");
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui|{
                        let (status,col)=workshop_status(m);
                        chip(ui,status,col);
                        ui.label(bold(&m.name,15.0).color(INK));
                        ui.label(type_(format!("v{}",m.version),13.0).color(MUTED)).on_hover_text(&m.id);
                        if let Some(id)=m.workshop_id{
                            workshop_link(ui,id);
                            if idle && !m.shadowed && m.enabled!=Some(false) && ui.small_button("Isolate").clicked(){
                                self.confirm=Confirm::Workshop(Action::Isolate(m.id.clone()));
                            }
                        }
                        if ui.small_button("Open folder").on_hover_text(m.path.display().to_string()).clicked(){open_in_explorer(&m.path);}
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
                if shown==0 && !inv.mods.is_empty(){ui.label(type_("No mods match this search.",13.0).color(MUTED));}
            });
            ui.add_space(12.0);
            let mut verify=false;
            if let Some(d)=&self.data {
                let inv=&d.workshop;
                let h=&d.health;
                let calm=h.changed.is_empty() && crate::guard::conflicts(inv).is_empty() && !crate::switches::missed(inv) && inv.missing.is_empty() && !inv.safe && inv.paused.is_empty();
                card(ui,|ui|{
                    ui.set_width(ui.available_width());
                    egui::CollapsingHeader::new(bold(if calm {"File check: all good"}else{"File check: needs a look"},15.0)).id_source("ws_check").default_open(!calm).show(ui,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        if inv.safe {chip(ui,"Safe mode",INK);}
                        if !inv.paused.is_empty(){chip(ui,&format!("{} paused",inv.paused.len()),MUTED);}
                    });
                    if h.applicable {
                        ui.horizontal(|ui|{
                            chip(ui,if h.loader{"Loader checked"}else{"Check loader"},if h.loader{INK}else{RED});
                            chip(ui,if h.plugin{"Tools checked"}else{"Check tools"},if h.plugin{INK}else{RED});
                            ui.label(type_(format!("{} / {} mods passed the quick check",h.checked,h.total),13.0).color(INK));
                        });
                        if let Some(path)=h.changed.first(){
                            ui.label(type_("A part of the mod tools is missing or changed. Open More, Fix a problem, and press Fix my mods.",13.0).color(RED)).on_hover_text(path);
                        }
                    } else {ui.label(type_("The file check needs the official mods for your version of the game.",13.0).color(MUTED));}
                    ui.label(type_("Play checks official files and Workshop conflicts. Safe mode pauses Workshop mods and keeps local mods and subscriptions in place.",13.0).color(MUTED));
                    if let Some(issue)=crate::guard::conflicts(inv).first(){ui.label(type_(issue,13.0).color(RED));}
                    if crate::switches::missed(inv){ui.label(type_("Workshop switches changed. Reapply safe mode or restore.",13.0).color(RED));}
                    if !inv.missing.is_empty(){ui.label(type_(format!("Missing or disabled: {}. Restore required mods and rescan before loading older saves. If removal was intentional, choose Accept current mods to back up saves and continue.",inv.missing.join(", ")),13.0).color(RED));}
                    ui.add_enabled_ui(idle,|ui|ui.horizontal_wrapped(|ui|{
                        verify=ui.add_enabled(h.applicable,egui::Button::new("Verify all files")).clicked();
                        if ui.button(if inv.safe {"Reapply safe mode"}else{"Workshop safe mode"}).clicked(){self.confirm=Confirm::Workshop(Action::Safe);}
                        if (inv.safe || !inv.paused.is_empty()) && ui.button("Restore paused").clicked(){self.confirm=Confirm::Workshop(Action::Restore);}
                        if !inv.missing.is_empty() && ui.button("Accept current mods").clicked(){self.confirm=Confirm::Workshop(Action::Accept);}
                    }));
                    });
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
                egui::CollapsingHeader::new(bold("Compare with a friend",15.0)).id_source("ws_stamp").show(ui,|ui|{
                    ui.label(type_("Both make a code. The host shares theirs, the other compares.",14.0).color(MUTED));
                    self.stamp_card(ui,&game);
                });
            });
            ui.add_space(8.0);
        });
    }

    /// The address box for the demo's servers.
    fn servers_find(&mut self, ui: &mut egui::Ui) {
        use crate::servers;
        let busy = self.job.is_some();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Address").size(13.0).color(MUTED));
            ui.add(theme::line_edit(&mut self.srv_addr).hint_text("192.168.1.20 or name:47102").desired_width(300.0));
            if ui.add_enabled(!busy && !self.srv_addr.trim().is_empty(), egui::Button::new("Find")).clicked() {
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
            if ui.add_enabled(!busy, egui::Button::new("Search my network")).clicked() {
                let found = servers::discover(std::time::Duration::from_millis(900));
                self.srv_note = match found.len() { 0 => "No servers on your network.".to_string(), n => format!("{n} found on your network") };
                for (a, i) in found {
                    self.srv_list.retain(|x| x.0 != a);
                    self.srv_list.push((a, i));
                }
            }
        });
        if !self.srv_note.is_empty() {
            ui.label(RichText::new(&self.srv_note).color(MUTED));
        }
    }

    fn servers_page(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "Play with friends");
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_source("friends").auto_shrink([false, false]).show(ui, |ui| self.friends(ui));
    }

    fn friends(&mut self, ui: &mut egui::Ui) {
        use crate::servers;
        let steam_host = self.data.as_ref().and_then(|d| d.state.game).is_some_and(|g| !g.dtserver_join);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::label_small(ui, "How to join");
            ui.label(type_("One of you presses Host on the game's start screen. The others press Join a game.", 14.5).color(INK));
            ui.label(type_("Everyone needs the same mods.", 14.0).color(MUTED));
            ui.add_space(4.0);
            if ui.button("Turned away? Compare mods").clicked() { self.page = Page::Problems; }
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::label_small(ui, "Match a friend's mods");
            self.profiles(ui);
        });
        if steam_host && self.srv_list.is_empty() {
            fold(ui, "Demo servers", |ui| self.servers_find(ui));
            return;
        }
        ui.add_space(6.0);
        let busy = self.job.is_some();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            self.servers_find(ui);
        });
        let Some(game) = self.game.clone() else {
            ui.label(RichText::new("Pick the game folder in Settings first.").color(RED));
            return;
        };
        // which game the folder holds decides what can be joined (2026-12-04)
        let folder_game = self.data.as_ref().and_then(|d| d.state.game);
        if let Some(g) = folder_game.filter(|g| !g.dtserver_join) {
            ui.add(egui::Label::new(RichText::new(format!("This game folder holds {} build {}. The full game hosts and joins by itself: Host and \"Join a game\" (a Steam lobby link) on its start screen. dtserver servers are the demo's; they can be looked up here, not joined from this game.", g.name, g.build)).size(12.5).color(AMBER)).wrap());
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
                ui.label(RichText::new(format!("needs: {}   exe patches: {}", if packs.is_empty() { "no pack".to_string() } else { packs.join(", ") }, i.required_patches.join(" "))).size(13.0).color(MUTED));
                let prof = servers::profile_dir(&game, a, i);
                ui.label(RichText::new(format!("profile: {}{}", prof.display(), if prof.join("mods").is_dir() { "  (here already)" } else { "" })).size(13.0).color(MUTED));
                let can = if self.data.is_some() { servers::joinable(folder_game, i) } else { Err("checking the game's files...".to_string()) };
                if ui.add_enabled(!busy && (i.has_host || i.game_up) && can.is_ok(), egui::Button::new(RichText::new("Join").color(INK).strong()).fill(AMBER)).clicked() {
                    go = Some((a.clone(), i.clone()));
                }
                if let Err(why) = &can {
                    ui.add(egui::Label::new(RichText::new(format!("server build {}: {why}", i.build)).size(13.0).color(MUTED)).wrap());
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
        banner_title(ui, "Fix a problem");
        ui.add_space(2.0);
        ui.label(type_("Something not working? Press the yellow button first. It fixes most things.", 15.0).color(MUTED));
        let probs = self.problems();
        let Some(d) = &self.data else { return };
        let (state, last) = (d.state.clone(), d.last.clone());
        let d_mods = d.mods.clone();
        ui.add_space(14.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                self.fix_card(ui, &game);
            });
            ui.add_space(12.0);
            if let Some((_, result)) = self.report_comparison.as_ref().filter(|(folder, _)| folder == &game) {
                let mut dismiss = false;
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::label_small(ui, "Host report comparison");
                    ui.add(egui::Label::new(result).wrap());
                    dismiss = ui.button("Dismiss").clicked();
                });
                if dismiss {
                    self.report_comparison = None;
                }
            }
            if probs.is_empty() {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(bold("No problems found", 17.0).color(GREEN));
                    ui.label(RichText::new("Your mods are complete, and the last start went well.").color(MUTED));
                });
            }
            for (who, text) in &probs {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let who = if who.is_empty() { "The game".to_string() } else if d_mods.iter().any(|m| m.id == *who) { self.mod_title(who) } else { who.clone() };
                    ui.label(bold(who, 15.0).color(RED));
                    let (words, details) = crate::said::split(text);
                    ui.add(egui::Label::new(words).wrap());
                    if !details.is_empty() {
                        egui::CollapsingHeader::new("Details").id_source(("problem", words)).show(ui, |ui| {
                            ui.add(egui::Label::new(type_(details, 13.0).color(MUTED)).wrap());
                        });
                    }
                });
            }
            if !state.stock() && (state.exe_orig || state.pack_orig) && state.game.map_or(true, |g| g.installer_route) {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::label_small(ui, "What to do");
                    ui.add(egui::Label::new("This game was modded the older way, by patching dirttown.exe and rebuilding data.pack on disk. The sideloader replaces that: Settings, Restore stock puts the .orig backups back (it checks that they are the stock build first), then Install the sideloader and import your mods as a pack.").wrap());
                });
            }
            ui.add_space(12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::CollapsingHeader::new(bold("For a bug report", 15.0)).id_source("report_tools").show(ui, |ui| {
                ui.label(type_("Copy report and paste it in Discord. It holds no user name and no Steam id.", 14.0).color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy report").on_hover_text("A short report for Discord: versions, build, mods, problems and the last log lines. No user name or Steam id.").clicked() {
                        let r = self.report();
                        ui.output_mut(|o| o.copied_text = r);
                        self.toast = ("Report copied. Paste it in Discord (Ctrl+V).".to_string(), false);
                    }
                    if ui.button("Compare host report").on_hover_text("Compare a saved host report with this game's build and enabled mods.").clicked() {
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
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(self.loading.is_none() && self.job.is_none(), egui::Button::new("Check again")).clicked() { self.refresh(); }
                    if self.data.as_ref().is_some_and(|d| d.tools_missing && d.mods.iter().any(|m|m.id=="dt_tools"))
                        && ui.add_enabled(self.loading.is_none() && self.job.is_none(), egui::Button::new("Set up matching tools")).clicked() {
                        self.start_setup(None);
                    }
                });
                match &last {
                    None => {
                        ui.label("The game has not been started from here yet.");
                    }
                    Some(l) => {
                        ui.label(format!("sideloader {}, build check {} ({}), {} mods loaded, {} exe patches applied in memory, {} skipped", l.sideloader, if l.build_ok { "passed" } else { "failed" }, l.build_note, l.loaded.len(), l.patches_applied, l.patches_skipped));
                        ui.label(RichText::new(format!("code running: {}", if l.features.is_empty() { "none".to_string() } else { l.features.join(", ") })).color(MUTED));
                    }
                }
                if ui.button("Open the loader's log").clicked() {
                    let _ = std::process::Command::new("notepad").arg(game.join("dirttown_loader.log")).spawn();
                }
                });
            });
            ui.add_space(12.0);
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                theme::label_small(ui, "Clean up");
                ui.horizontal_wrapped(|ui| {
                    let reset = ui.add_enabled(self.job.is_none(), egui::Button::new("Remove duplicate folders"))
                        .on_hover_text("Moves extra nested copies into a backup outside the mods folder. Your load order and saves stay as they are.");
                    if reset.clicked() {
                        self.say(reset_duplicate_mod_folders(&game));
                        self.reload_mods();
                    }
                    let left = ui.add_enabled(self.job.is_none(), egui::Button::new("Remove mods from old versions"))
                        .on_hover_text("Lists the mods older releases put in that this release no longer has, then asks before removing them. Your own mods are never on the list.");
                    if left.clicked() {
                        let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(&game));
                        match leftover_mods(&game, &st) {
                            Ok(ids) if ids.is_empty() => self.toast = ("No leftover mods from old versions: the mods folder matches this release.".to_string(), false),
                            Ok(ids) => self.confirm = Confirm::Leftovers(ids),
                            Err(x) => self.toast = (x, true),
                        }
                    }
                });
            });
            ui.add_space(12.0);
            fold(ui, "Reports and other downloads", |ui| self.support(ui));
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "Settings");
        ui.add_space(4.0);
        // Reserve a gutter so the thumb never covers a full-width card.
        ui.spacing_mut().scroll = egui::style::ScrollStyle {
            bar_width: 12.0,
            bar_inner_margin: 8.0,
            foreground_color: false,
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
        let busy = self.job.is_some();
        ui.spacing_mut().item_spacing.y = 8.0;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::label_small(ui, "Updates");
            let mut on = self.cfg.update_check != Some(false);
            if theme::toggle(ui, &mut on, "Look for updates when the launcher starts").changed() {
                self.cfg.update_check = Some(on);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
            let mut auto = self.cfg.auto_update_launcher != Some(false);
            if theme::toggle_if(ui, on, &mut auto, "Install them by themselves while the game is closed").changed() {
                self.cfg.auto_update_launcher = Some(auto);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
            let mut setup = self.cfg.auto_setup_mods != Some(false);
            if theme::toggle_if(ui, on, &mut setup, "Set up missing mods by themselves").changed() {
                self.cfg.auto_setup_mods = Some(setup);
                if let Err(e) = save_config_checked(&self.cfg) { self.toast = (e, true); }
            }
        });
        self.radio_card(ui);
        self.beeper_card(ui);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::label_small(ui, "Your outfit");
            self.wardrobe_switch(ui);
        });
        self.classic_keys_card(ui);
        self.saves_card(ui);
        let game_dir = self.game.clone();
        fold(ui, "Graphics and performance", |ui| crate::perf_settings::performance_settings(ui, game_dir.as_deref(), busy));
        fold(ui, "Controller", |ui| self.controller_setting(ui));
        fold(ui, "Game folder", |ui| {
            ui.add(theme::line_edit(&mut self.game_text).desired_width(ui.available_width()));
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
                if ui.button("Browse...").clicked() {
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
                    ui.label(RichText::new(format!("{}{}: {}", f.game.name, f.steam_build.map_or(String::new(), |b| format!(", Steam build {b}")), f.path.display())).size(13.0).color(MUTED));
                });
            }
            if let Some(d) = &self.data {
                ui.label(RichText::new(d.state.summary()).color(if d.state.stock() { GREEN } else { RED }));
            }
        });
        let Some(game) = self.game.clone() else { return };
        fold(ui, "Loader, and back to the original game", |ui| {
            theme::label_small(ui, "Loader");
            ui.add(egui::Label::new(RichText::new("One file, version.dll, beside dirttown.exe. It loads the mods into memory each time the game starts and changes no game file. Remove it and the game is stock.").size(13.0).color(MUTED)).wrap());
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
            ui.add_space(12.0);
            theme::label_small(ui, "Back to the original game");
            let full_rules = self.data.as_ref().and_then(|d| d.state.game).map_or(false, |g| !g.installer_route);
            ui.add(egui::Label::new(RichText::new(if full_rules {
                "Removes the sideloader. On the full game this launcher never writes dirttown.exe or data.pack: if one of them is not stock, Steam's \"Verify integrity of game files\" puts it back."
            } else {
                "Removes the sideloader. If dirttown.exe or data.pack were patched on disk by the older installer, the .orig backups are put back after a check that they are the stock build; that route's own files (dt_breaker.dll and its settings) are moved into a folder modded_backup, not deleted."
            }).size(13.0).color(MUTED)).wrap());
            if ui.add_enabled(!busy, egui::Button::new(RichText::new("Remove the loader...").color(RED))).clicked() {
                self.confirm = Confirm::Restore;
            }
        });
    }

    /// A mod's name as the Mods page shows it, also for one that is not installed.
    fn mod_title(&self, id: &str) -> String {
        match self.data.as_ref().and_then(|d| d.mods.iter().find(|m| m.id == id)) {
            Some(m) => category::title(id, &m.card.name),
            None => category::title(id, &pretty(id)),
        }
    }

    /// Switch every mod on or off; the mix from before can be had back with Undo in the status line.
    fn set_all(&mut self, on: bool) {
        let Some(before) = self.data.as_ref().map(|d| d.mods.iter().map(|m| (m.id.clone(), m.on)).collect::<Vec<_>>()) else { return };
        let n = before.iter().filter(|r| r.1 != on).count();
        if n == 0 {
            return;
        }
        self.toast = (String::new(), false);
        self.save_rows(before.iter().map(|r| (r.0.clone(), on)).collect());
        if self.toast.0.is_empty() {
            let said = format!("Switched {} {n} mod{}.", if on { "on" } else { "off" }, if n == 1 { "" } else { "s" });
            self.toast = (said.clone(), false);
            self.undo = Some((said, before));
        }
    }

    /// Is a question open over the page? The page behind it takes no input then.
    fn asking(&self) -> bool {
        self.game.is_some() && !matches!(self.confirm, Confirm::None)
    }

    /// DT_LAUNCHER_DIALOG=name opens that question for a picture run (--shot only; nothing is changed by it).
    fn picture_dialog(&mut self) {
        if self.shot.is_none() || self.data.is_none() || self.picture_asked {
            return;
        }
        let Ok(name) = std::env::var("DT_LAUNCHER_DIALOG") else { return };
        self.picture_asked = true;
        let ids: Vec<String> = self.data.as_ref().map(|d| d.mods.iter().take(3).map(|m| m.id.clone()).collect()).unwrap_or_default();
        let first = ids.first().cloned().unwrap_or_default();
        self.confirm = match name.as_str() {
            "safe" => Confirm::Workshop(crate::switches::Action::Safe),
            "remove" => Confirm::RemoveMod(first),
            "leftovers" => Confirm::Leftovers(ids),
            "turnoff" => Confirm::TurnOff(first, ids.iter().skip(1).map(|i| (i.clone(), Vec::new())).collect()),
            "alloff" => Confirm::AllOff,
            "restore" => Confirm::Restore,
            "zip" => {
                let m = |id: &str, existing: Option<(String, u64)>| ZipMod { prefix: String::new(), id: id.into(), name: self.mod_title(id), version: "1.2".into(), source: "Farming Simulator 22 mod".into(), files: 24, bytes: 48 << 20, existing, native: false, to_home: false };
                let found = vec![m("d8t", Some(("1.0".into(), 40 << 20))), m("kx080_tools", None)];
                Confirm::ZipMods(PathBuf::from("Dozer pack.zip"), found, vec![false; 2])
            }
            "fix" => {
                let mut p = FixPlan::default();
                p.leftovers = vec!["old_grader".into()];
                p.changed = ids.clone();
                p.release = ids.clone();
                p.own = vec!["my_own_mod".into()];
                p.sideloader = true;
                Confirm::Fix(p, Vec::new())
            }
            _ => Confirm::None,
        };
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        use dialog::{Answer, Tone};
        let Some(game) = self.game.clone() else { return };
        if matches!(self.confirm, Confirm::None) {
            return;
        }
        let mut close = false;
        let mut answer = None;
        let idle = self.job.is_none();
        let esc = match self.confirm.clone() {
            Confirm::None => false,
            Confirm::Workshop(action) => {
                use crate::switches::Action;
                let (title, yes, what) = match &action {
                    Action::Safe => ("Turn on Workshop safe mode?", "Turn on safe mode", "Workshop mods are paused until you switch them back on. A copy of the same mod on this PC still loads."),
                    Action::Restore => ("Switch paused Workshop mods back on?", "Switch them on", "Only the mods the launcher paused come back. Mods you had switched off yourself stay off."),
                    Action::Isolate(_) => ("Pause this Workshop mod?", "Pause it", "Every Workshop copy of it is paused. Mods that need it may stop working."),
                    Action::Accept => ("Accept the mods you have on now?", "Accept them", "Saves are checked against these from now on. Machines that are missing may be lost if you save an older world again."),
                };
                let esc = dialog::modal(ctx, title, 460.0, |ui| {
                    ui.label(what);
                    ui.label(type_("Close Dirt Town first. Your saves and sites are backed up before anything changes, and your Steam subscriptions stay.", 13.5).color(MUTED));
                    answer = dialog::buttons(ui, yes, Tone::Go, idle);
                });
                if answer == Some(Answer::Yes) {
                    let g = game.clone();
                    self.run_job("Backing up your saves", move |_| crate::switches::apply(&g, action));
                }
                esc
            }
            Confirm::RemoveMod(id) => {
                let name = self.mod_title(&id);
                let esc = dialog::modal(ctx, &format!("Remove {name}?"), 440.0, |ui| {
                    ui.label("The mod is deleted from your game folder. This cannot be undone here.").on_hover_text(format!("mods\\{id}"));
                    answer = dialog::buttons(ui, "Remove", Tone::Remove, idle);
                });
                if answer == Some(Answer::Yes) {
                    let r = remove_mod(&game, &id).map(|_| format!("{name} removed."));
                    self.say(r);
                    self.picked = None;
                    self.reload_mods();
                }
                esc
            }
            Confirm::AllOff => {
                let n = self.data.as_ref().map_or(0, |d| d.mods.iter().filter(|m| m.on).count());
                let esc = dialog::modal(ctx, &format!("Switch off {n} mod{}?", if n == 1 { "" } else { "s" }), 440.0, |ui| {
                    ui.label("The game starts without them. Nothing is deleted, and Undo brings back the mix you have now.");
                    answer = dialog::buttons(ui, "Switch all off", Tone::Go, true);
                });
                if answer == Some(Answer::Yes) {
                    self.set_all(false);
                }
                esc
            }
            Confirm::TurnOff(id, left) => {
                let who: Vec<String> = left.iter().map(|(m, _)| self.mod_title(m)).collect();
                let off_name = self.mod_title(&id);
                let mut off: Option<bool> = None;
                let esc = dialog::modal(ctx, &format!("Keep {off_name} on?"), 500.0, |ui| {
                    let all = match who.split_last() {
                        Some((last, head)) if !head.is_empty() => format!("{} and {last}", head.join(", ")),
                        _ => who.join(""),
                    };
                    ui.label(format!("{all} {} it. Without {off_name} their machines would be invisible.", if who.len() == 1 { "needs" } else { "need" }));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if dialog::main_button(ui, "Keep it on", Tone::Go, true) {
                            close = true;
                        }
                        if dialog::button(ui, "Switch off both") {
                            off = Some(true);
                        }
                        if dialog::main_button(ui, "Switch off anyway", Tone::Remove, true) {
                            off = Some(false);
                        }
                    });
                });
                if let Some(both) = off {
                    let mut rows: Vec<(String, bool)> = self.data.as_ref().map(|d| d.mods.iter().map(|m| (m.id.clone(), m.on)).collect()).unwrap_or_default();
                    for r in rows.iter_mut() {
                        if r.0 == id || both && left.iter().any(|(m, _)| *m == r.0) {
                            r.1 = false;
                        }
                    }
                    self.save_rows(rows);
                    close = true;
                }
                esc
            }
            Confirm::Leftovers(ids) => {
                let names: Vec<String> = ids.iter().map(|i| self.mod_title(i)).collect();
                let n = ids.len();
                let esc = dialog::modal(ctx, &format!("Remove {n} old mod{}?", if n == 1 { "" } else { "s" }), 480.0, |ui| {
                    ui.label("Older releases put these in, and this one no longer has them:");
                    egui::ScrollArea::vertical().max_height(dialog::list_height(ctx, 220.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for name in &names {
                            ui.label(bold(name, 14.0));
                        }
                    });
                    ui.label(type_("They are deleted, and machines you put on maps from them are taken off. Your own mods stay. This cannot be undone here.", 13.5).color(MUTED));
                    answer = dialog::buttons(ui, &format!("Remove {n}"), Tone::Remove, idle);
                });
                if answer == Some(Answer::Yes) {
                    let r = remove_leftovers(&game, &ids);
                    self.say(r);
                    self.picked = None;
                    self.reload_mods();
                }
                esc
            }
            Confirm::Fix(plan, mut moves) => {
                let names = |ids: &[String]| ids.iter().map(|i| self.mod_title(i)).collect::<Vec<_>>().join(", ");
                let (leftovers, missing, changed, release_off, own, no_home) = (names(&plan.leftovers), names(&plan.missing), names(&plan.changed), names(&plan.release_off), names(&plan.own), names(&plan.native_no_home));
                let movers: Vec<String> = plan.move_native.iter().map(|i| self.mod_title(i)).collect();
                let mut keep = self.keep_own_on;
                let esc = dialog::modal(ctx, "Fix my mods?", 540.0, |ui| {
                    ui.label("This is what changes. Your saves are not touched. Close Dirt Town first.");
                    egui::ScrollArea::vertical().max_height(dialog::list_height(ctx, 340.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let row = |ui: &mut egui::Ui, title: &str, n: usize, list: &str| {
                            if n > 0 {
                                ui.label(bold(format!("{title} ({n})"), 14.0));
                                ui.add(egui::Label::new(type_(list, 13.0).color(MUTED)).wrap());
                                ui.add_space(4.0);
                            }
                        };
                        row(ui, "Removed: old mods this release no longer has", plan.leftovers.len(), &leftovers);
                        row(ui, "Put back: missing", plan.missing.len(), &missing);
                        row(ui, "Put back: changed", plan.changed.len(), &changed);
                        row(ui, "Switched on", plan.release_off.len(), &release_off);
                        if plan.sideloader {
                            ui.label(bold("The mod loader is replaced with the launcher's own", 14.0));
                            ui.add_space(4.0);
                        }
                        ui.label(bold(format!("All {} release mods on, in the release's order", plan.release.len()), 14.0));
                        ui.add_space(4.0);
                        if !plan.own.is_empty() {
                            row(ui, if keep { "Your own mods: kept as they are" } else { "Your own mods: kept, switched off" }, plan.own.len(), &own);
                            theme::toggle(ui, &mut keep, "Keep my own mods on (your friends need them too)");
                        }
                        if !movers.is_empty() {
                            ui.add_space(4.0);
                            ui.label(bold(format!("Moved to where the game loads them ({})", movers.len()), 14.0))
                                .on_hover_text("This game version loads these only from your game data folder. A ticked one is moved there, not deleted. One whose name is already there stays where it is.");
                            for (name, on) in movers.iter().zip(moves.iter_mut()) {
                                theme::toggle(ui, on, format!("Move {name}"));
                            }
                        }
                        if !plan.native_no_home.is_empty() {
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(type_(format!("Not moved yet: {no_home}. Start the game once, close it, then press Fix my mods again."), 13.0).color(AMBER)).wrap());
                        }
                    });
                    answer = dialog::buttons(ui, "Fix my mods", Tone::Go, idle);
                });
                self.keep_own_on = keep;
                if answer == Some(Answer::Yes) {
                    let (g, slot) = (game.clone(), self.ready_slot.clone());
                    let st = self.data.as_ref().map(|d| d.state.clone()).unwrap_or_else(|| game_state(&game));
                    let move_ids: Vec<String> = plan.move_native.iter().zip(&moves).filter(|(_, m)| **m).map(|(id, _)| id.clone()).collect();
                    self.run_job("Fixing your mods", move |pr| {
                        let said = fix_install(&g, &st, &plan, keep, &move_ids, pr)?;
                        let name = plan.packs.last().map_or(String::new(), |p| p.1.clone());
                        *slot.lock().unwrap() = Some((g.clone(), ready_summary(&g, &name, &plan.release, pr)));
                        Ok(if said.is_empty() { "Your mods already matched the release.".to_string() } else { said })
                    });
                    self.picked = None;
                } else {
                    self.confirm = Confirm::Fix(plan, moves);
                }
                esc
            }
            Confirm::ZipMods(src, found, mut replace) => {
                let file = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let n = found.len();
                let esc = dialog::modal(ctx, &format!("Add {n} mod{}?", if n == 1 { "" } else { "s" }), 520.0, |ui| {
                    ui.add(egui::Label::new(type_(format!("From {file}"), 13.5).color(MUTED)).wrap());
                    egui::ScrollArea::vertical().max_height(dialog::list_height(ctx, 320.0)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, m) in found.iter().enumerate() {
                            let version = |v: &str| if v.is_empty() { String::new() } else { format!("version {v}, ") };
                            let place = if m.to_home { "your game data folder" } else { "the mods folder" };
                            ui.label(bold(&m.name, 15.0)).on_hover_text(format!("{}: {} files, goes to {place}", m.id, m.files));
                            ui.label(type_(format!("{}{}", version(&m.version), mb(m.bytes)), 13.0).color(MUTED));
                            if let Some((v, b)) = &m.existing {
                                ui.label(type_(format!("You have it already: {}{}.", version(v), mb(*b)), 13.0).color(AMBER));
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut replace[i], false, "Keep mine");
                                    ui.radio_value(&mut replace[i], true, "Replace it");
                                });
                            }
                            ui.add_space(4.0);
                        }
                    });
                    ui.label(type_("Added mods are switched on. Nothing in the zip is run.", 13.5).color(MUTED));
                    answer = dialog::buttons(ui, "Add", Tone::Go, idle);
                });
                if answer == Some(Answer::Yes) {
                    let ids: BTreeSet<String> = found.iter().zip(&replace).filter(|(_, r)| **r).map(|(m, _)| m.id.clone()).collect();
                    let r = install_mod_zip(&game, &src, &ids);
                    self.say(r);
                    self.picked = None;
                    self.reload_mods();
                } else {
                    self.confirm = Confirm::ZipMods(src, found, replace);
                }
                esc
            }
            Confirm::Restore => {
                let full_rules = self.data.as_ref().and_then(|d| d.state.game).map_or(false, |g| !g.installer_route);
                let mut purge = self.purge;
                let esc = dialog::modal(ctx, "Go back to the original game?", 480.0, |ui| {
                    ui.label(if full_rules { "The mod loader is removed. No game file was ever changed." } else { "The mod loader is removed and changed game files are put back from their backups." });
                    theme::toggle(ui, &mut purge, "Also delete the mods and the loader's logs");
                    answer = dialog::buttons(ui, "Restore stock", Tone::Remove, idle);
                });
                self.purge = purge;
                if answer == Some(Answer::Yes) {
                    let r = restore_stock(&game, purge).and_then(|r| match r.refused {
                        Some(x) => Err(format!("{}{x}", if r.done.is_empty() { String::new() } else { format!("{}; ", r.done.join("; ")) })),
                        None => Ok(r.done.join("; ")),
                    });
                    self.say(r);
                    self.refresh();
                }
                esc
            }
        };
        if close || esc || answer.is_some() {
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
        let asking = self.asking();
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter(|_| !asking).filter_map(|f| f.path.clone()).collect());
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
        theme::backdrop(ctx, self.page == Page::Start && !self.desk.setup_details);
        self.sidebar(ctx, n_problems);
        self.header(ctx);
        let quiet = self.job.is_none() && !(self.loading.is_some() && self.data.is_none()) && self.toast.0.is_empty();
        if !quiet {
        egui::TopBottomPanel::bottom("status").show_separator_line(false).frame(egui::Frame::none().inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 10.0, bottom: 12.0 })).show(ctx, |ui| {
            if asking {
                ui.disable();
            }
            let strip = ui.max_rect().expand2(Vec2::new(24.0, 14.0));
            ui.painter().extend(theme::glass(ctx, strip, Rounding::ZERO));
            if let Some(j) = &self.job {
                let (done, total) = (j.progress.done.load(Ordering::Relaxed), j.progress.total.load(Ordering::Relaxed).max(1));
                let what = j.progress.what.lock().map(|s| s.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(type_(format!("{}: {what}", j.title), 14.0).color(SIDE_TEXT));
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).fill(Color32::from_rgb(0x9a, 0x7c, 0x22)).desired_width(260.0).text(format!("{} of {}", mb(done), mb(total))));
                    let cancel_available = matches!(j.title.as_str(), "Updating" | "Updating launcher" | "Checking your install")
                        || matches!(j.title.as_str(), "Setting up" | "Installing Equipment Spawner") && (what.starts_with("downloading") || what.starts_with("looking"));
                    if cancel_available && ui.button(RichText::new("Cancel").color(RED)).clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else if self.loading.is_some() && self.data.is_none() {
                ui.label(RichText::new("Checking the game's files").color(SIDE_MUTED));
            } else if !self.toast.0.is_empty() {
                if self.toast.1 && self.toast.0.contains("Save check.") && self.page != Page::Workshop
                    && ui.button("Review missing mods").clicked() {
                    self.page = Page::Workshop;
                    self.toast = (String::new(), false);
                    self.refresh();
                }
                ui.horizontal(|ui| {
                    let mut gone = false;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        gone = ui.button("OK").clicked();
                        if self.undo.as_ref().is_some_and(|u| u.0 == self.toast.0) && ui.button("Undo").clicked() {
                            if let Some((_, rows)) = self.undo.take() {
                                self.save_rows(rows);
                                gone = true;
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let (words, details) = crate::said::split(&self.toast.0);
                            let plain = plain_error(words);
                            let r = ui.add(egui::Label::new(RichText::new(plain.unwrap_or(words)).color(if self.toast.1 { RED } else { INK })).wrap());
                            if plain.is_some() || !details.is_empty() {
                                r.on_hover_text(crate::said::flat(&self.toast.0));
                            }
                        });
                    });
                    if gone {
                        self.toast = (String::new(), false);
                    }
                });
            }
        });
        }
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 24.0, right: 24.0, top: if self.has_header() { 10.0 } else { 24.0 }, bottom: 20.0 })).show(ctx, |ui| {
            if asking {
                ui.disable();
            }
            match self.page {
            Page::Start => self.start(ui),
            // a line of text stays readable on a wide screen
            Page::Home => { let r = ui.max_rect(); ui.allocate_ui_at_rect(r.with_max_x(r.right().min(r.left() + 1200.0)), |ui| self.home(ui)); }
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
            }
        });
        self.picture_dialog();
        self.dialogs(ctx);
        if self.job.is_some() || self.loading.is_some() || self.update_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // a picture of the window, for the README: once the data is in and a few frames have been drawn
        if let Some(out) = self.shot.clone() {
            ctx.request_repaint();
            let waiting = self.thumbs_loading() || self.model_rx.is_some() || self.maps_rx.is_some() || self.update_rx.is_some() || self.job.is_some() || (self.page == Page::Maps && self.maps.is_none() && self.game.is_some());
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
        assert!(super::plain_error("the update check did not reach GitHub (https://x: Connection Failed: Connect error: refused)").is_some());
        assert_eq!(super::plain_error("That folder does not hold dirttown.exe and data.pack."), None);
        assert!(is_running_message("Dirt Town is already running, stuck in the background with no window. Use End the stuck Dirt Town on the Play page, then press Play again."));
        assert!(is_running_message("Dirt Town is running. Close the game and try again."));
        assert!(!is_running_message("asked Steam to start Dirt Town (app 5275590)"));
        assert!(!is_running_message(""));
    }
}
