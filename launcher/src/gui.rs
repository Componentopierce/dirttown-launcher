//! The launcher's window: a sidebar (Home, Library, Packs, Problems, Settings) and one page beside it.
//! Colours follow the game's own menu (cream paper f0e7d0, ink 2a2318, red b33a2b), turned dark for a launcher.
//! Long jobs (hashing the pack, import, export) run on a worker thread; the window shows their progress.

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
}

const BG: Color32 = Color32::from_rgb(0x1b, 0x17, 0x12);
const SIDE: Color32 = Color32::from_rgb(0x12, 0x0f, 0x0b);
const CARD: Color32 = Color32::from_rgb(0x26, 0x20, 0x19);
const CARD_HI: Color32 = Color32::from_rgb(0x33, 0x2b, 0x21);
const LINE: Color32 = Color32::from_rgb(0x45, 0x3b, 0x2d);
const CREAM: Color32 = Color32::from_rgb(0xf0, 0xe7, 0xd0);
const MUTED: Color32 = Color32::from_rgb(0xa5, 0x97, 0x7c);
const RED: Color32 = Color32::from_rgb(0xd2, 0x4b, 0x3a);
const AMBER: Color32 = Color32::from_rgb(0xf2, 0xb2, 0x33);
const GREEN: Color32 = Color32::from_rgb(0x8f, 0xb8, 0x6a);
const INK: Color32 = Color32::from_rgb(0x2a, 0x23, 0x18);

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Start,
    Home,
    Library,
    Packs,
    Problems,
    Servers,
    Settings,
}

struct Loaded {
    state: GameState,
    mods: Vec<ModEntry>,
    last: Option<LastStart>,
}
struct Job {
    title: String,
    progress: Arc<Progress>,
    rx: Receiver<Res<String>>,
}
#[derive(PartialEq)]
enum Confirm {
    None,
    RemoveMod(String),
    Restore,
}

struct App {
    game: Option<PathBuf>,
    persist: bool,
    cfg: Config,
    page: Page,
    data: Option<Loaded>,
    loading: Option<Receiver<Loaded>>,
    job: Option<Job>,
    toast: (String, bool),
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
}

pub fn run(o: Opts) -> Res<()> {
    let cfg = load_config();
    let persist = o.game.is_none();
    // --game, else the saved folder, else what Steam has (the full game before the demo)
    let game = o.game.clone().or_else(|| default_game(&cfg).ok().flatten().map(|x| x.0));
    let page = match o.page.as_deref() {
        Some("library") => Page::Library,
        Some("packs") => Page::Packs,
        Some("problems") => Page::Problems,
        Some("settings") => Page::Settings,
        Some("servers") => Page::Servers,
        Some("home") => Page::Home,
        _ if o.pack.is_some() => Page::Packs,
        _ => Page::Start,
    };
    let mut app = App {
        game_text: game.as_ref().map(|g| g.display().to_string()).unwrap_or_default(),
        game, persist, cfg, page, data: None, loading: None, job: None, toast: (String::new(), false), picked: o.pick, search: String::new(),
        pack_path: None, pack: None, pack_pick: BTreeSet::new(), allow_plugins: false, export_pick: None, export_name: "My Dirt Town mods".to_string(),
        with_game_files: false, confirm: Confirm::None, purge: false, shot: o.shot, frames: 0, shot_asked: false,
        srv_addr: String::new(), srv_list: Vec::new(), srv_note: String::new(), found: find_games(),
        bundled: bundled_packs().into_iter().map(|p| { let m = read_pack(&p); (p, m) }).collect(),
    };
    if let Some(p) = o.pack {
        app.open_pack(p);
    }
    app.refresh();
    let mut viewport = egui::ViewportBuilder::default().with_title("Dirt Town Launcher").with_inner_size([1180.0, 760.0]).with_min_inner_size([940.0, 600.0]).with_drag_and_drop(true);
    if app.shot.is_some() {
        // a picture run (--shot) is a test: its window stays off the screen, takes no focus and shows no taskbar button
        viewport = viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    }
    let native = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("Dirt Town Launcher", native, Box::new(|cc| {
        style(&cc.egui_ctx);
        Ok(Box::new(app))
    })).map_err(|x| format!("the window could not be opened: {x}"))
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = SIDE;
    v.override_text_color = Some(CREAM);
    v.selection.bg_fill = Color32::from_rgb(0x6b, 0x2a, 0x21);
    v.selection.stroke = Stroke::new(1.0, CREAM);
    v.hyperlink_color = AMBER;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.rounding = Rounding::same(4.0);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.bg_fill = CARD_HI;
    v.widgets.inactive.weak_bg_fill = CARD_HI;
    v.widgets.hovered.bg_fill = Color32::from_rgb(0x4a, 0x3e, 0x2e);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x4a, 0x3e, 0x2e);
    v.widgets.active.bg_fill = Color32::from_rgb(0x5a, 0x4b, 0x37);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x5a, 0x4b, 0x37);
    ctx.set_visuals(v);
    let mut s = (*ctx.style()).clone();
    s.spacing.item_spacing = Vec2::new(8.0, 7.0);
    s.spacing.button_padding = Vec2::new(12.0, 6.0);
    for (ts, f) in s.text_styles.iter_mut() {
        f.size = match ts {
            egui::TextStyle::Heading => 24.0,
            egui::TextStyle::Small => 12.0,
            _ => 15.0,
        };
    }
    ctx.set_style(s);
}

fn chip(ui: &mut egui::Ui, text: &str, fg: Color32) {
    egui::Frame::none().fill(CARD_HI).stroke(Stroke::new(1.0, fg.gamma_multiply(0.6))).rounding(Rounding::same(3.0)).inner_margin(egui::Margin::symmetric(6.0, 1.0))
        .show(ui, |ui| ui.label(RichText::new(text).size(11.5).color(fg)));
}
fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none().fill(CARD).stroke(Stroke::new(1.0, LINE)).rounding(Rounding::same(6.0)).inner_margin(egui::Margin::same(14.0)).show(ui, add).inner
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
fn big_button(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).size(22.0).strong().color(fg)).fill(fill).min_size(Vec2::new(210.0, 56.0)).rounding(Rounding::same(6.0))).clicked()
}

impl App {
    fn refresh(&mut self) {
        let Some(game) = self.game.clone() else { return };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let state = game_state(&game);
            let _ = tx.send(Loaded { state, mods: list_mods(&game), last: last_start(&game) });
        });
        self.loading = Some(rx);
    }
    /// The cheap part of a refresh (no hashing): after a toggle or a move.
    fn reload_mods(&mut self) {
        if let (Some(g), Some(d)) = (&self.game, self.data.as_mut()) {
            d.mods = list_mods(g);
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
    fn say(&mut self, r: Res<String>) {
        self.toast = match r {
            Ok(s) => (s, false),
            Err(s) => (s, true),
        };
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
        if let Some(l) = &d.last {
            for i in &l.issue {
                v.push((i.mod_id.clone(), format!("at the last start: {}", i.text)));
            }
        }
        v
    }

    fn sidebar(&mut self, ctx: &egui::Context, n_problems: usize) {
        egui::SidePanel::left("side").exact_width(214.0).resizable(false).frame(egui::Frame::none().fill(SIDE).inner_margin(egui::Margin::same(14.0))).show(ctx, |ui| {
            ui.add_space(6.0);
            ui.label(RichText::new("DIRT TOWN").size(26.0).strong().color(CREAM));
            ui.label(RichText::new("MOD LAUNCHER").size(12.5).color(AMBER));
            ui.add_space(18.0);
            let n_on = self.data.as_ref().map(|d| d.mods.iter().filter(|m| m.on).count()).unwrap_or(0);
            let items = [
                (Page::Start, "Start".to_string()),
                (Page::Home, "Home".to_string()),
                (Page::Library, format!("Library   {n_on}")),
                (Page::Packs, "Packs".to_string()),
                (Page::Problems, if n_problems > 0 { format!("Problems   {n_problems}") } else { "Problems".to_string() }),
                (Page::Servers, format!("Servers   {}", self.srv_list.len())),
                (Page::Settings, "Settings".to_string()),
            ];
            for (p, label) in items {
                let on = self.page == p;
                let col = if p == Page::Problems && n_problems > 0 { RED } else if on { CREAM } else { MUTED };
                let b = egui::Button::new(RichText::new(label).size(16.0).color(col)).fill(if on { CARD_HI } else { SIDE }).min_size(Vec2::new(186.0, 36.0)).rounding(Rounding::same(5.0));
                if ui.add(b).clicked() {
                    self.page = p;
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(RichText::new("Network: only the Servers page, to the address you give or the LAN.").size(11.0).color(MUTED));
                let build = match self.data.as_ref().and_then(|d| d.state.game.map(|g| (g.build, d.state.stock()))) {
                    Some((b, true)) => format!("game build {b}"),
                    Some((b, false)) => format!("game not stock (knows build {b})"),
                    None => format!("knows builds {}", known_builds()),
                };
                ui.label(RichText::new(format!("launcher {} / sideloader {SIDELOADER_VERSION} / {build}", env!("CARGO_PKG_VERSION"))).size(11.0).color(MUTED));
            });
        });
    }

    /// Switches to another game folder from the start page and remembers it.
    fn use_game(&mut self, p: PathBuf) {
        if self.persist {
            self.cfg.game = p.display().to_string();
            save_config(&self.cfg);
        }
        self.game_text = p.display().to_string();
        self.game = Some(p);
        self.data = None;
        self.refresh();
    }

    /// Adds a mod someone downloaded (a folder or a .zip) and says how it went.
    fn add_own(&mut self, src: PathBuf) {
        let Some(game) = self.game.clone() else { return };
        let r = if src.is_dir() { add_own_folder(&game, &src) } else { add_own_zip(&game, &src) };
        self.say(r.map(|id| format!("Added the mod \"{id}\" and switched it on. It loads the next time the game starts.")));
        self.refresh();
    }

    /// The easy page (2026-12-06): pick the game, one button that installs the sideloader and the pack that came with
    /// the launcher, PLAY, and adding your own mods. Everything else stays on the other pages.
    fn start(&mut self, ui: &mut egui::Ui) {
        let busy = self.job.is_some();
        let step = |ui: &mut egui::Ui, n: &str, t: &str| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(n).size(22.0).strong().color(AMBER));
                ui.label(RichText::new(t).size(20.0).strong());
            });
        };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Welcome! Three steps and you're playing.").size(15.0).color(MUTED));
            ui.add_space(8.0);
            // ---------------- 1. the game
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step(ui, "1", "Pick your game");
                if self.found.is_empty() {
                    ui.label(RichText::new("Steam's folders hold neither Dirt Town nor Dirt Town Demo. Install it from Steam, or show us where it is:").color(RED));
                }
                ui.horizontal_wrapped(|ui| {
                    for f in self.found.clone() {
                        let on = self.game.as_ref().map_or(false, |g| g == &f.path);
                        let text = RichText::new(format!("{}\n{}", f.game.name, if on { "selected" } else { "click to use" })).size(17.0).color(if on { INK } else { CREAM });
                        let b = egui::Button::new(text).fill(if on { AMBER } else { CARD_HI }).min_size(Vec2::new(230.0, 64.0)).rounding(Rounding::same(6.0));
                        if ui.add_enabled(!busy, b).on_hover_text(f.path.display().to_string()).clicked() && !on {
                            self.use_game(f.path.clone());
                        }
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Somewhere else ...")).clicked() {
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
            ui.add_space(10.0);
            let Some(game) = self.game.clone() else { return };
            let Some(d) = &self.data else {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Checking the game's files ...").color(MUTED));
                });
                return;
            };
            let st = d.state.clone();
            let installed: BTreeSet<String> = d.mods.iter().map(|m| m.id.clone()).collect();
            let n_on = d.mods.iter().filter(|m| m.on).count();
            let knows = st.stock_game().map_or(false, sideloader_knows);
            let sl_ok = st.sideloader == Sideloader::Current && knows;
            // the pack that came with the launcher and fits this game
            let fitting = self.bundled.iter().find_map(|(p, m)| m.as_ref().ok().filter(|m| pack_fits(m, &st).is_ok()).map(|m| (p.clone(), m.clone())));
            let pack_missing = fitting.as_ref().map_or(false, |(_, m)| m.mods.iter().any(|x| !installed.contains(&x.id)));
            // ---------------- 2. set up, then play
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step(ui, "2", "Get the mods ready, then play");
                if !st.stock() {
                    ui.label(RichText::new(match st.updated_to() {
                        Some(b) => format!("Steam updated the game (build {b}). These mods were made for an older build, so the game runs without them until a new launcher comes. You can still play."),
                        None => "The game's files are not the ones these mods were made for. In Steam: right-click the game, Properties, Installed Files, \"Verify integrity of game files\", then come back.".to_string(),
                    }).color(RED));
                    ui.add_space(6.0);
                    if big_button(ui, "PLAY WITHOUT MODS", AMBER, INK, !busy) {
                        let r = play(&game);
                        self.say(r);
                    }
                    return;
                }
                if fitting.is_none() {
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
                            let g2 = game.clone();
                            let st2 = st.clone();
                            let pack = fitting.as_ref().map(|(p, _)| p.clone());
                            self.run_job("Setting up", move |pr| easy_setup(&g2, pack.as_deref(), &st2, pr));
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Close the game first. This puts one small file (version.dll) beside the game and the mods in its mods folder. No game file is changed.").size(13.0).color(MUTED));
                            ui.label(RichText::new("Windows or your antivirus may ask about it: it is not signed.").size(12.0).color(MUTED));
                        });
                    } else {
                        if big_button(ui, "PLAY", AMBER, INK, !busy) {
                            let r = play(&game);
                            self.say(r);
                        }
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("Ready: {n_on} mods on. Starting from Steam works too.")).color(GREEN));
                            ui.label(RichText::new("Playing together: everyone needs the same mods. One of you presses HOST in the game, the others Join.").size(12.5).color(MUTED));
                        });
                    }
                });
            });
            ui.add_space(10.0);
            // ---------------- 3. your own mods
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                step(ui, "3", "Your own mods (optional)");
                ui.label(RichText::new("Downloaded a mod? Add its folder or its .zip here, or drop it on this window. It goes into the game's mods folder and is switched on.").size(13.0).color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    let ok = !busy && sl_ok;
                    if ui.add_enabled(ok, egui::Button::new("Add a mod folder ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_title("The mod's folder (the one with mod.toml)").pick_folder() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("Add a mod .zip ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("zip", &["zip"]).pick_file() {
                            self.add_own(p);
                        }
                    }
                    if ui.add_enabled(ok, egui::Button::new("Add a pack (.dtpack) ...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Dirt Town pack", &[PACK_EXT]).pick_file() {
                            self.open_pack(p);
                        }
                    }
                    if ui.button("Switch mods on or off").clicked() {
                        self.page = Page::Library;
                    }
                    if ui.button("Open the mods folder").clicked() {
                        open_in_explorer(&game.join("mods"));
                    }
                });
                if !sl_ok {
                    ui.label(RichText::new("Do step 2 first.").size(12.5).color(AMBER));
                }
                ui.label(RichText::new("A mod someone else made runs inside your game: only add mods from people you trust. Making your own: see the README.").size(12.0).color(MUTED));
            });
        });
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        egui::Frame::none().fill(CARD).stroke(Stroke::new(1.0, LINE)).rounding(Rounding::same(8.0)).inner_margin(egui::Margin::same(26.0)).show(ui, |ui| {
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
                }
                chip(ui, &format!("{n_on} OF {n_all} MODS ON"), CREAM);
            });
            ui.add_space(18.0);
            let ready = stock && sl == Sideloader::Current && knows;
            let busy = self.job.is_some();
            ui.horizontal(|ui| {
                if big_button(ui, if ready { "PLAY" } else { "PLAY WITHOUT MODS" }, AMBER, INK, !busy) {
                    let r = play(&game);
                    self.say(r);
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
        let loaded: Option<Vec<String>> = d.last.as_ref().map(|l| l.loaded.clone());
        let probs = self.problems();
        ui.horizontal(|ui| {
            ui.heading("Library");
            ui.add_space(12.0);
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("search").desired_width(180.0));
            if ui.button("All on").clicked() {
                self.save_rows(mods.iter().map(|m| (m.id.clone(), true)).collect());
            }
            if ui.button("All off").clicked() {
                self.save_rows(mods.iter().map(|m| (m.id.clone(), false)).collect());
            }
            if ui.button("Open mods folder").clicked() {
                open_in_explorer(&game.join("mods"));
            }
        });
        ui.label(RichText::new("Top to bottom is the load order: when two mods carry the same file, the lower one wins. A change takes effect the next time the game starts.").size(12.5).color(MUTED));
        ui.add_space(4.0);
        if mods.is_empty() {
            card(ui, |ui| ui.label("No mods yet. Import a pack a friend sent (Packs), or put a mod's folder into the game's mods folder."));
            return;
        }
        let needle = self.search.to_lowercase();
        let mut act: Option<(usize, u8)> = None;
        let detail_w = 400.0;
        ui.horizontal_top(|ui| {
            let list_w = (ui.available_width() - detail_w - 12.0).max(300.0);
            ui.allocate_ui_with_layout(Vec2::new(list_w, ui.available_height()), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                egui::ScrollArea::vertical().id_source("mods").auto_shrink([false, false]).show(ui, |ui| {
                    for (i, m) in mods.iter().enumerate() {
                        if !needle.is_empty() && !m.card.name.to_lowercase().contains(&needle) && !m.id.contains(&needle) {
                            continue;
                        }
                        let picked = self.picked.as_deref() == Some(m.id.as_str());
                        let trouble = probs.iter().any(|p| p.0 == m.id);
                        let fr = egui::Frame::none().fill(if picked { CARD_HI } else { CARD }).rounding(Rounding::same(4.0)).inner_margin(egui::Margin::symmetric(8.0, 5.0));
                        let resp = fr.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let mut on = m.on;
                                if ui.checkbox(&mut on, "").changed() {
                                    act = Some((i, 0));
                                }
                                ui.label(RichText::new(&m.card.name).color(if m.on { CREAM } else { MUTED }));
                                ui.label(RichText::new(&m.card.version).size(11.5).color(MUTED));
                                if trouble {
                                    chip(ui, "PROBLEM", RED);
                                }
                                if !m.card.code.is_empty() {
                                    chip(ui, "CODE", AMBER);
                                }
                                if !m.card.plugins.is_empty() {
                                    chip(ui, "PLUG-IN DLL", RED);
                                }
                                if m.game_files {
                                    chip(ui, "GAME FILES", RED);
                                } else if m.third_party() {
                                    chip(ui, "3RD PARTY", MUTED);
                                }
                                if let Some(l) = &loaded {
                                    let was = l.contains(&m.id);
                                    if m.on && !was {
                                        chip(ui, "ON AFTER RESTART", AMBER);
                                    } else if !m.on && was {
                                        chip(ui, "OFF AFTER RESTART", AMBER);
                                    }
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add_enabled(i + 1 < mods.len(), egui::Button::new("down").small()).clicked() {
                                        act = Some((i, 2));
                                    }
                                    if ui.add_enabled(i > 0, egui::Button::new("up").small()).clicked() {
                                        act = Some((i, 1));
                                    }
                                });
                            });
                        }).response.interact(egui::Sense::click());
                        if resp.clicked() {
                            self.picked = Some(m.id.clone());
                        }
                    }
                });
            });
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(Vec2::new(detail_w, ui.available_height()), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                let shown = self.picked.as_ref().and_then(|p| mods.iter().find(|m| &m.id == p)).or(mods.first());
                if let Some(m) = shown {
                    card(ui, |ui| {
                        ui.set_width(detail_w - 30.0);
                        egui::ScrollArea::vertical().id_source("detail").show(ui, |ui| {
                            ui.label(RichText::new(&m.card.name).size(22.0).strong());
                            let by = if m.card.author.is_empty() { String::new() } else { format!("by {}   ", m.card.author) };
                            ui.label(RichText::new(format!("{by}version {}", if m.card.version.is_empty() { "?" } else { &m.card.version })).size(12.5).color(MUTED));
                            ui.add_space(6.0);
                            if !m.card.description.is_empty() {
                                ui.add(egui::Label::new(&m.card.description).wrap());
                                ui.add_space(8.0);
                            }
                            fact(ui, "FOLDER", &format!("mods\\{}  ({} files, {})", m.id, m.files, mb(m.bytes)), CREAM);
                            fact(ui, "CODE", &m.card.code.join(", "), AMBER);
                            fact(ui, "PLUG-IN DLL", &m.card.plugins.join(", "), RED);
                            fact(ui, "EXE PATCHES", &m.card.needs_patches.join(", "), CREAM);
                            fact(ui, "NEEDS", &m.card.depends.join(", "), CREAM);
                            fact(ui, "CARRIES", &m.card.embeds.join(", "), MUTED);
                            fact(ui, "3RD PARTY", &m.source_note(), MUTED);
                            if m.game_files {
                                fact(ui, "SHARING", "Built from another game's own files: left out of share packs.", RED);
                            }
                            fact(ui, "CAME FROM", if m.from_pack { "a share pack (its file list is checked at every start)" } else { "" }, MUTED);
                            for p in probs.iter().filter(|p| p.0 == m.id) {
                                fact(ui, "PROBLEM", &p.1, RED);
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if ui.button("Open folder").clicked() {
                                    open_in_explorer(&game.join("mods").join(&m.id));
                                }
                                if ui.button(RichText::new("Remove ...").color(RED)).clicked() {
                                    self.confirm = Confirm::RemoveMod(m.id.clone());
                                }
                            });
                        });
                    });
                }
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
            self.save_rows(rows);
        }
    }

    fn packs(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else { return };
        let Some(d) = &self.data else {
            ui.label("Reading the mods ...");
            return;
        };
        let (state, mods) = (d.state.clone(), d.mods.clone());
        let busy = self.job.is_some();
        ui.heading("Packs");
        ui.label(RichText::new("A pack is one .dtpack file holding mods and a list of every file's SHA-256. It never holds the game. Send it any way you like; this program sends nothing.").size(12.5).color(MUTED));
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
                        if let Some(p) = rfd::FileDialog::new().add_filter("Dirt Town share pack", &[PACK_EXT]).pick_file() {
                            self.open_pack(p);
                        }
                    }
                    ui.label(RichText::new("or drop a .dtpack file on this window").size(12.5).color(MUTED));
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
                        Ok(format!("Imported {} files ({}), every one matched the pack's SHA-256 list. Added {}, replaced {}.", r.files, mb(r.bytes), r.added.len(), r.replaced.len()))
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
                        save_config(&self.cfg);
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
                if let Err(x) = &plan {
                    ui.label(RichText::new(x).color(RED));
                }
                if ui.add_enabled(plan.is_ok() && !ids.is_empty() && !busy, egui::Button::new(RichText::new("Export pack ...").color(INK).strong()).fill(AMBER)).clicked() {
                    let file: String = self.export_name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
                    if let Some(out) = rfd::FileDialog::new().add_filter("Dirt Town share pack", &[PACK_EXT]).set_file_name(format!("{file}.{PACK_EXT}")).save_file() {
                        let (g, name, author, wgf) = (game.clone(), self.export_name.clone(), self.cfg.author.clone(), self.with_game_files);
                        self.run_job("Exporting the pack", move |pr| {
                            let r = export_pack(&g, &ids, wgf, &out, &name, &author, pr)?;
                            Ok(format!("Pack written: {} ({}), {} mods, {} files. Third party work in it: {}.", out.display(), mb(r.pack_bytes), r.mods.len(), r.files,
                                       if r.third_party.is_empty() { "none".to_string() } else { r.third_party.join(", ") }))
                        });
                    }
                }
                self.export_pick = Some(pick);
            });
        });
    }

    fn servers_page(&mut self, ui: &mut egui::Ui) {
        use crate::servers;
        ui.heading("Servers");
        ui.add(egui::Label::new(RichText::new("Join a Dirt Town server (dtserver). The server's mods are downloaded, checked against the hashes it names and kept in a profile of their own beside the game (the profiles folder, one folder a server): your own mods folder is not touched. Then the game starts with +connect.").size(12.5).color(MUTED)).wrap());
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
        ui.heading("Problems");
        let probs = self.problems();
        let Some(d) = &self.data else { return };
        let (state, last) = (d.state.clone(), d.last.clone());
        ui.label(RichText::new("What the launcher sees in the game folder, and what the sideloader found the last time the game started.").size(12.5).color(MUTED));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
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
        ui.heading("Settings");
        ui.add_space(4.0);
        let busy = self.job.is_some();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("GAME FOLDER").size(12.0).color(MUTED));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.game_text).desired_width(520.0));
                if ui.button("Use this folder").clicked() {
                    let p = PathBuf::from(self.game_text.trim().trim_matches('"'));
                    if is_game_folder(&p) {
                        self.game = Some(p.clone());
                        if self.persist {
                            self.cfg.game = p.display().to_string();
                            save_config(&self.cfg);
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
                ui.horizontal(|ui| {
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // results from the worker threads
        if let Some(rx) = &self.loading {
            if let Ok(l) = rx.try_recv() {
                self.data = Some(l);
                self.loading = None;
            }
        }
        if let Some(j) = &self.job {
            if let Ok(r) = j.rx.try_recv() {
                self.job = None;
                self.say(r);
                self.export_pick = None;
                self.refresh();
            }
        }
        // a pack dropped on the window
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = dropped.iter().find(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case(PACK_EXT))) {
            self.open_pack(p.clone());
        } else if let Some(p) = dropped.iter().find(|p| p.is_dir() || p.extension().map_or(false, |x| x.eq_ignore_ascii_case("zip"))) {
            // a mod someone downloaded, dropped on the window (2026-12-06)
            if self.job.is_none() {
                self.add_own(p.clone());
            }
        }
        let n_problems = self.problems().len();
        self.sidebar(ctx, n_problems);
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::none().fill(SIDE).inner_margin(egui::Margin::symmetric(14.0, 8.0))).show(ctx, |ui| {
            if let Some(j) = &self.job {
                let (done, total) = (j.progress.done.load(Ordering::Relaxed), j.progress.total.load(Ordering::Relaxed).max(1));
                let what = j.progress.what.lock().map(|s| s.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{}: {what}", j.title)).color(AMBER));
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).desired_width(260.0).text(format!("{} of {}", mb(done), mb(total))));
                });
            } else if self.loading.is_some() && self.data.is_none() {
                ui.label(RichText::new("Checking the game's files (hashing data.pack) ...").color(MUTED));
            } else if !self.toast.0.is_empty() {
                ui.add(egui::Label::new(RichText::new(&self.toast.0).color(if self.toast.1 { RED } else { GREEN })).wrap());
            } else {
                ui.label(RichText::new("Ready.").color(MUTED));
            }
        });
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(18.0))).show(ctx, |ui| match self.page {
            Page::Start => self.start(ui),
            Page::Home => self.home(ui),
            Page::Library => self.library(ui),
            Page::Packs => self.packs(ui),
            Page::Problems => self.problems_page(ui),
            Page::Servers => self.servers_page(ui),
            Page::Settings => self.settings(ui),
        });
        self.dialogs(ctx);
        if self.job.is_some() || self.loading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        // a picture of the window, for the README: once the data is in and a few frames have been drawn
        if let Some(out) = self.shot.clone() {
            ctx.request_repaint();
            if self.data.is_some() || self.game.is_none() {
                self.frames += 1;
            }
            if self.frames == 12 && !self.shot_asked {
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
