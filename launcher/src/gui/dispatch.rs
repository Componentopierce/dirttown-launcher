use super::*;
use crate::crew::{self, Book, Profile};
use std::fs;
const MODS: &str = "https://discord.gg/5VGJ7zu8WS";
const CREW: &str = "https://discord.com/channels/1371273090486767707/1582132813656891504";
pub(super) const REPORT: usize = 10;
pub(super) const START: usize = 11;
const TABS: [&str; 11] = [
    "Crew HQ",
    "Crew setups",
    "Equipment",
    "Work orders",
    "Featured maps",
    "Gallery",
    "Support",
    "Mods",
    "Garage",
    "More",
    "Report a bug",
];
const SHOTS: [(&str, &[u8]); 7] = [
    (
        "Kingfisher Reach   /   Paving",
        include_bytes!("../../../docs/gameplay/kingfisher-paver.jpg"),
    ),
    (
        "D8T   /   Fleet lineup",
        include_bytes!("../../../docs/gameplay/d8t-lineup.jpg"),
    ),
    (
        "Spawner   /   Kubota",
        include_bytes!("../../../docs/gameplay/spawner-kubota.jpg"),
    ),
    (
        "Weather and time",
        include_bytes!("../../../docs/gameplay/weather-time.jpg"),
    ),
    (
        "Grading",
        include_bytes!("../../../docs/gameplay/smooth-grading.jpg"),
    ),
    (
        "Spawner   /   D8T",
        include_bytes!("../../../docs/gameplay/spawner-d8t.jpg"),
    ),
    (
        "D8T   /   Weathering",
        include_bytes!("../../../docs/gameplay/d8t-weathering.jpg"),
    ),
];
#[derive(Default)]
pub(super) struct Desk {
    book: Book,
    backup_images: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
    recent_crash: bool,
    blocked: Option<String>,
    pub(super) tab: usize,
    pub(super) setup_details: bool,
    name: String,
    filter: String,
    fleet_name: String,
    preview: Option<Profile>,
    request: feedback::Draft,
    bug: feedback::Draft,
    shot: usize,
    custom: Vec<PathBuf>,
    texture: Option<(usize, egui::TextureHandle)>,
    report: String,
    buttons: u16,
    pub(super) update_error: Option<String>,
    only_favorites: bool,
    confirm: bool,
}
impl Desk {
    pub(super) fn new() -> Self {
        let mut d = Self {
            bug: feedback::Draft::bug(),
            ..Self::default()
        };
        d.recent_crash = std::env::var_os("LOCALAPPDATA").is_some_and(|root| {
            fs::read_dir(PathBuf::from(root).join("CrashDumps"))
                .into_iter()
                .flatten()
                .flatten()
                .any(|file| {
                    let n = file.file_name().to_string_lossy().to_lowercase();
                    n.starts_with("dirttown.exe.")
                        && n.ends_with(".dmp")
                        && file
                            .metadata()
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|age| age.as_secs() < 86400)
                })
        });
        match crew::load() {
            Ok(b) => d.book = b,
            Err(e) => d.blocked = Some(e),
        }
        d
    }
    pub(super) fn reset_game(&mut self) {
        self.preview = None;
        self.report.clear();
        self.confirm = false;
    }
    fn save(&mut self) -> Res<String> {
        if let Some(e) = &self.blocked {
            return Err(e.clone());
        }
        crew::save(&self.book)?;
        Ok("Saved on this PC.".into())
    }
    #[cfg(windows)]
    pub(super) fn controller(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !self.book.pad || !raw.focused {
            return;
        }
        use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        // SAFETY: XInput writes one initialized state to the supplied buffer.
        let mut pad: XINPUT_STATE = unsafe { std::mem::zeroed() };
        if unsafe { XInputGetState(0, &mut pad) } != 0 {
            self.buttons = 0;
            return;
        }
        let now = pad.Gamepad.wButtons;
        for (bit, key) in [
            (1, egui::Key::ArrowUp),
            (2, egui::Key::ArrowDown),
            (4, egui::Key::ArrowLeft),
            (8, egui::Key::ArrowRight),
            (4096, egui::Key::Enter),
            (8192, egui::Key::Escape),
            (512, egui::Key::Tab),
            (256, egui::Key::Tab),
        ] {
            if (now ^ self.buttons) & bit != 0 {
                raw.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: now & bit != 0,
                    repeat: false,
                    modifiers: egui::Modifiers {
                        shift: bit == 256,
                        ..Default::default()
                    },
                })
            }
        }
        self.buttons = now;
    }
    #[cfg(not(windows))]
    pub(super) fn controller(&mut self, _: &egui::Context, _: &mut egui::RawInput) {}
    fn picture(&mut self, ui: &mut egui::Ui, max_h: f32) {
        let i = self.shot;
        if self.texture.as_ref().map(|p| p.0) != Some(i) {
            let data;
            let bytes = if let Some((_, b)) = SHOTS.get(i) {
                *b
            } else {
                let Some(p) = self.custom.get(i - SHOTS.len()) else {
                    return;
                };
                let Ok(b) = fs::read(p) else {
                    ui.label("Image unavailable");
                    return;
                };
                data = b;
                &data
            };
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .unwrap();
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(8192);
            limits.max_image_height = Some(8192);
            limits.max_alloc = Some(128 << 20);
            reader.limits(limits);
            let Ok(img) = reader.decode() else {
                ui.label("Unsupported or oversized image.");
                return;
            };
            let rgb = img.thumbnail(1440, 900).to_rgb8();
            let color = egui::ColorImage::from_rgb(
                [rgb.width() as usize, rgb.height() as usize],
                rgb.as_raw(),
            );
            self.texture = Some((
                i,
                ui.ctx()
                    .load_texture("crew-gallery", color, Default::default()),
            ));
        }
        if let Some((_, t)) = &self.texture {
            let s = t.size_vec2();
            let w = ui.available_width();
            let h = (w * s.y / s.x).min(max_h);
            let fraction = h * s.x / (w * s.y);
            ui.add(
                egui::Image::new((t.id(), Vec2::new(w, h))).uv(egui::Rect::from_min_max(
                    egui::pos2(0., (1. - fraction) / 2.),
                    egui::pos2(1., (1. + fraction) / 2.),
                )),
            );
        }
    }
}
fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(theme::line_edit(value).char_limit(180));
    });
}
fn copy(ui: &mut egui::Ui, s: String) {
    ui.output_mut(|o| o.copied_text = s)
}
impl App {
    pub(super) fn update_warning(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.desk.update_error.clone() else { return };
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(20.), egui::Sense::hover());
            theme::icon(ui.painter(), r.center(), 18., theme::Icon::Warn, AMBER);
            ui.label("Couldn't check for updates. Your mods still work.").on_hover_text(e);
            if ui.button("Try again").clicked() {
                self.check_for_updates()
            }
        });
        ui.add_space(8.);
    }
    pub(super) fn dispatch(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, TABS[self.desk.tab]);
        ui.add_space(10.);
        if let Some(e) = &self.desk.blocked {
            ui.colored_label(
                RED,
                format!("Crew records could not be read. Changes disabled. {e}"),
            );
            return;
        }
        egui::ScrollArea::vertical()
            .id_source(("desk", self.desk.tab))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.desk.tab {
                            0 | 7 | 8 | 9 => self.menu(ui),
                            4 => self.featured(ui),
                            1 => self.profiles(ui),
                            2 => self.garage(ui),
                            3 => self.desk.request.show(ui, None),
                            REPORT => self.desk.bug.show(
                                ui,
                                self.data
                                    .as_ref()
                                    .and_then(|d| d.state.game.map(|g| g.build)),
                            ),
                            5 => self.gallery(ui),
                            _ => self.support(ui),
                        }
                    });
            });
    }
    fn featured(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        for (name, id, tip) in [
            (
                "Tamarack Ridges",
                "3855880753",
                "12 contracts   /   960 × 1,024 m   /   Roads, mining and recovery",
            ),
            (
                "Kingfisher Reach",
                "3855818792",
                "Try a paving crew with a paver and roller",
            ),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to(
                    name,
                    format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"),
                );
                ui.label(tip);
                if ui.button("Suggest upgrade").clicked() {
                    d.request.suggest_map(name);
                    d.tab = 3
                }
            });
        }
    }
    pub(super) fn controller_setting(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        if ui
            .checkbox(
                &mut d.book.pad,
                "Controller navigation   /   Bumpers move focus, A selects, B cancels",
            )
            .changed()
        {
            let r = d.save();
            self.say(r)
        }
    }
    fn gallery(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        ui.horizontal_wrapped(|ui| {
            let n = SHOTS.len() + d.custom.len();
            if ui.button("Previous").clicked() {
                d.shot = (d.shot + n - 1) % n
            }
            ui.label(format!("{} / {n}", d.shot + 1));
            if ui.button("Next").clicked() {
                d.shot = (d.shot + 1) % n
            }
            if ui.button("Browse my screenshots").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    d.custom = fs::read_dir(dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|f| {
                            f.metadata()
                                .is_ok_and(|m| m.is_file() && m.len() < 32 << 20)
                                && matches!(
                                    f.path()
                                        .extension()
                                        .and_then(|v| v.to_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase()
                                        .as_str(),
                                    "jpg" | "png" | "jpeg"
                                )
                        })
                        .take(500)
                        .map(|f| f.path())
                        .collect();
                    d.custom.sort();
                    d.texture = None;
                    d.shot = if d.custom.is_empty() { 0 } else { SHOTS.len() };
                }
            }
        });
        if let Some(p) = d
            .shot
            .checked_sub(SHOTS.len())
            .and_then(|i| d.custom.get(i))
        {
            ui.label(p.file_name().unwrap_or_default().to_string_lossy());
            if ui.button("Copy file location").clicked() {
                copy(ui, p.display().to_string())
            }
        } else {
            ui.label(SHOTS[d.shot].0);
        }
        d.picture(ui, 1200.);
    }

    fn profiles(&mut self, ui: &mut egui::Ui) {
        let (Some(game), Some(data)) = (&self.game, &self.data) else {
            ui.label("Pick your game on Start first");
            return;
        };
        let build = data.state.stock_game().map_or(0, |g| g.build);
        let idle = self.loading.is_none() && self.job.is_none();
        let d = &mut self.desk;
        ui.label("Profiles save launcher mod IDs, versions and order, plus your planned map and fleet. Workshop subscriptions and game files stay separate.");
        field(ui, "Name", &mut d.name);
        field(ui, "Map", &mut d.book.map);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    build != 0 && crew::clean(&d.name),
                    egui::Button::new("Save current setup"),
                )
                .clicked()
            {
                let p = Profile::capture(&d.name, build, &data.mods, &d.book);
                if d.book.profiles.iter().any(|x| x.name == p.name) {
                    self.toast = ("Choose a different profile name.".into(), true)
                } else if let Err(e) = p.validate() {
                    self.toast = (e, true)
                } else {
                    d.book.profiles.push(p);
                    d.name.clear();
                    if let Err(e) = d.save() {
                        self.toast = (e, true)
                    }
                }
            }
            if ui.button("Import crew JSON").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Crew", &["json"])
                    .pick_file()
                {
                    match crew::read::<Profile>(&path).and_then(|p| {
                        p.validate()?;
                        Ok(p)
                    }) {
                        Ok(p) => {
                            d.preview = Some(p);
                            d.confirm = false
                        }
                        Err(e) => self.toast = (e, true),
                    }
                }
            }
            if ui.button("Preview all mods off").clicked() {
                let mut p = Profile::capture("All mods off", build, &data.mods, &d.book);
                p.mods.clear();
                d.preview = Some(p);
                d.confirm = false
            }
        });
        let mut remove = None;
        for (i, p) in d.book.profiles.iter().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Review").clicked() {
                        d.preview = Some(p.clone());
                        d.confirm = false
                    }
                    ui.label(format!(
                        "{}   /   {} mods   /   {}",
                        p.name,
                        p.mods.len(),
                        p.map
                    ));
                    if ui.button("Export").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name("DirtTown-crew.json")
                            .save_file()
                        {
                            if let Err(e) = crew::store(&path, p) {
                                self.toast = (e, true)
                            }
                        }
                    }
                    if ui.button("Remove profile").clicked() {
                        remove = Some(i)
                    }
                })
            });
        }
        if let Some(i) = remove {
            d.book.profiles.remove(i);
            if let Err(e) = d.save() {
                self.toast = (e, true)
            }
        }
        for (label, p) in [
            ("Preview previous setup", &d.book.previous),
            ("Preview known good setup", &d.book.safe),
        ] {
            if let Some(p) = p {
                if ui.button(label).clicked() {
                    d.preview = Some(p.clone());
                    d.confirm = false
                }
            }
        }
        if ui.button("Mark current setup as working").clicked() {
            let p = Profile::capture("Known good", build, &data.mods, &d.book);
            if let Err(e) = p.validate() {
                self.toast = (e, true)
            } else {
                d.book.safe = Some(p);
                if let Err(e) = d.save() {
                    self.toast = (e, true)
                }
            }
        }
        let Some(p) = d.preview.clone() else { return };
        ui.separator();
        ui.label(
            bold(
                format!(
                    "{}   /   Steam {}   /   Loader {}",
                    p.name, p.build, p.loader
                ),
                17.,
            )
            .color(INK),
        );
        ui.label(format!(
            "Map {}     Fleet {}",
            p.map,
            p.fleet.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
        ui.label(format!(
            "Load in order   {}",
            p.mods
                .iter()
                .map(|(id, v)| format!("{id} {v}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        let off = data
            .mods
            .iter()
            .filter(|m| m.on && !p.mods.iter().any(|(id, _)| id == &m.id))
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>();
        if !off.is_empty() {
            ui.colored_label(RED, format!("Will disable   {}", off.join(", ")));
        }
        if let Err(e) = p.plan(build, &data.mods) {
            ui.colored_label(RED, e);
            return;
        }
        if data.state.sideloader != Sideloader::Current {
            ui.colored_label(RED, "Install the current loader on Start first.");
            return;
        }
        ui.label("Versions match. Use Problems to compare file stamps and Workshop content. Only enable installed mods you trust.");
        ui.checkbox(
            &mut d.confirm,
            "I reviewed the load order and trust these mods",
        );
        if ui
            .add_enabled(
                idle && d.confirm,
                egui::Button::new("Apply setup and save rollback"),
            )
            .clicked()
        {
            match crew::apply(game, &p, &mut d.book) {
                Err(e) => self.toast = (e, true),
                Ok(()) => {
                    d.confirm = false;
                    d.preview = None;
                    self.maps = None;
                    self.maps_rx = None;
                    self.refresh();
                    self.toast = (
                        "Profile applied. Check Problems before joining.".into(),
                        false,
                    );
                }
            }
        }
    }
    fn garage(&mut self, ui: &mut egui::Ui) {
        if self.game.is_none() {
            ui.label("Choose a game on Start to load machines.");
            return;
        }
        if let Some(rx) = &self.maps_rx {
            if let Ok(m) = rx.try_recv() {
                self.maps = Some(m);
                self.maps_rx = None
            }
        }
        if self.maps.is_none() && self.maps_rx.is_none() {
            self.load_maps()
        }
        let Some(maps) = &self.maps else {
            ui.label("Reading machines...");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
            return;
        };
        let d = &mut self.desk;
        let mut dirty = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Fleet");
            ui.add(theme::line_edit(&mut d.fleet_name).desired_width(220.));
            if ui.button("Create").clicked() && crew::clean(&d.fleet_name) {
                d.book.fleet = std::mem::take(&mut d.fleet_name);
                d.book.fleets.entry(d.book.fleet.clone()).or_default();
                dirty = true
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (k, v) in &d.book.fleets {
                dirty |= ui
                    .selectable_value(&mut d.book.fleet, k.clone(), format!("{k} ({})", v.len()))
                    .changed()
            }
        });
        field(ui, "Machine, class or mod", &mut d.filter);
        ui.checkbox(&mut d.only_favorites, "Favorites only");
        let fleet = d.book.fleets.get_mut(&d.book.fleet);
        let mut fleet = fleet;
        if let Some(set) = &fleet {
            for k in set
                .iter()
                .filter(|k| !maps.machines.iter().any(|m| &m.key() == *k))
            {
                ui.colored_label(RED, format!("Unavailable   {k}"));
            }
        }
        for m in &maps.machines {
            let key = m.key();
            if d.only_favorites && !d.book.favorites.contains(&key)
                || !format!("{} {} {}", m.name, m.class, m.from)
                    .to_lowercase()
                    .contains(&d.filter.to_lowercase())
            {
                continue;
            }
            ui.push_id(&key, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut fav = d.book.favorites.contains(&key);
                    if ui.checkbox(&mut fav, "Fav").changed() {
                        if fav {
                            d.book.favorites.insert(key.clone());
                        } else {
                            d.book.favorites.remove(&key);
                        }
                        dirty = true
                    }
                    if let Some(set) = fleet.as_deref_mut() {
                        let mut on = set.contains(&key);
                        if ui.checkbox(&mut on, "In fleet").changed() {
                            if on {
                                set.insert(key.clone());
                            } else {
                                set.remove(&key);
                            }
                            dirty = true
                        }
                    }
                    if ui.button("3D / Place").clicked() {
                        self.map_machine = Some(key.clone());
                        self.map_search.clear();
                        self.page = Page::Maps
                    }
                    ui.label(format!("{}   /   {}   {}", m.name, m.class, m.from));
                });
                ui.collapsing("Configuration", |ui| {
                    ui.label(format!("Variant   {}   /   {}", m.kind, m.file));
                    for (k, v) in &m.extra {
                        ui.label(format!("{k}   {v}"));
                    }
                    ui.horizontal(|ui| {
                        ui.label("Preview paint");
                        let mut color = d.book.paint.get(&key).copied().unwrap_or([240, 180, 46]);
                        if ui.color_edit_button_srgb(&mut color).changed() {
                            d.book.paint.insert(key.clone(), color);
                            dirty = true
                        }
                        if ui.button("Factory").clicked() {
                            d.book.paint.remove(&key);
                            dirty = true
                        }
                    });
                    ui.label("Preview only. Game machine files stay unchanged.");
                });
            });
        }
        if dirty {
            if let Err(e) = d.save() {
                self.toast = (e, true)
            }
        }
    }
    fn support(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Stable and beta downloads",|ui|{
            ui.label("Download a separate verified launcher. Both use the same game folder. Save your setup in Crew HQ before testing.");
            for (beta,label) in [(false,"Download stable"),(true,"Download beta")]{
                if ui.add_enabled(self.job.is_none(),egui::Button::new(label)).clicked(){
                    if let Some(dir)=rfd::FileDialog::new().pick_folder(){
                        self.restart.store(false,Ordering::Relaxed);
                        self.cancel.store(false,Ordering::Relaxed);
                        let cancel=self.cancel.clone();
                        self.run_job("Downloading launcher",move|pr|crate::updater::channels::fetch(beta,&dir,pr,&cancel));
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Report a bug").clicked() {
                self.desk.tab = REPORT;
            }
            ui.hyperlink_to(
                "Release downloads",
                "https://github.com/Componentopierce/dirttown-launcher/releases",
            );
            ui.hyperlink_to(
                "Mod submissions",
                "https://github.com/Componentopierce/dirttown-launcher/issues/new",
            );
        });
        if ui.button("Preview support report").clicked() {
            self.desk.report = self.report()
        }
        if !self.desk.report.is_empty() {
            ui.label("Review and edit before sharing. Nothing is sent automatically.");
            ui.add(
                theme::text_box(&mut self.desk.report)
                    .desired_width(f32::INFINITY)
                    .desired_rows(10),
            );
            if ui.button("Copy edited report").clicked() {
                copy(ui, self.desk.report.clone())
            }
        }
        if ui.button("Repair, saves and report comparison").clicked() {
            self.page = Page::Problems
        }
        if let (Some(data), Some(game)) = (&self.data, &self.game) {
            ui.collapsing("Mod changes in the last day", |ui| {
                for entry in &data.mods {
                    let path = game.join("mods").join(&entry.id);
                    if [&path, &path.join("mod.toml")].iter().any(|p| {
                        fs::metadata(p)
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .is_some_and(|a| a.as_secs() < 86400)
                    }) {
                        ui.label(&entry.id);
                    }
                }
                ui.label("Based on folder and mod.toml modification times.");
            });
            for (title, detail) in self.problems() {
                ui.colored_label(RED, title);
                ui.label(detail);
            }
            ui.separator();
            ui.collapsing("Mod dependencies and favorites", |ui| {
                for m in &data.mods {
                    ui.horizontal_wrapped(|ui| {
                        let mut fav = self.desk.book.favorites.contains(&m.id);
                        if ui.checkbox(&mut fav, "Fav").changed() {
                            if fav {
                                self.desk.book.favorites.insert(m.id.clone());
                            } else {
                                self.desk.book.favorites.remove(&m.id);
                            }
                            if let Err(e) = self.desk.save() {
                                self.toast = (e, true)
                            }
                        }
                        if ui.button(&m.id).clicked() {
                            self.picked = Some(m.id.clone());
                            self.page = Page::Library
                        }
                        ui.label(format!(
                            "{}  {}",
                            if m.on { "ON" } else { "OFF" },
                            m.card.version
                        ));
                        if !m.card.depends.is_empty() {
                            ui.label(format!("Needs {}", m.card.depends.join(", ")));
                        }
                        if !m.card.conflicts.is_empty() {
                            ui.colored_label(
                                RED,
                                format!("Conflicts with {}", m.card.conflicts.join(", ")),
                            );
                        }
                    });
                }
            });
        }
    }
}
impl Desk {
    pub(super) fn favourite(&self, id: &str) -> bool {
        self.book.favorites.contains(id)
    }
    pub(super) fn flip_favourite(&mut self, id: &str) -> Res<String> {
        if !self.book.favorites.remove(id) {
            self.book.favorites.insert(id.to_string());
        }
        self.save()
    }
    pub(super) fn preview_color(&self, k: &str) -> Option<[f32; 3]> {
        self.book.paint.get(k).map(|v| v.map(|x| x as f32 / 255.))
    }
}

impl App {
    /// Crew HQ's overview: what the crew can do for you, and where to find them.
    fn menu(&mut self, ui: &mut egui::Ui) {
        self.desk.shot = 1;
        self.desk.picture(ui, (ui.ctx().screen_rect().height() * 0.3).min(240.));
        ui.add_space(12.);
        for (label, hint, target) in [
            ("Work orders", "Request a new mod or suggest an upgrade", 3),
            ("Report a bug", "Tell us what broke and how to reproduce it", REPORT),
            ("Crew setups", "Save your mods as a profile, or match a friend's", 1),
        ] {
            let (r, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
            let p = ui.painter();
            if response.hovered() || response.has_focus() {
                p.rect_filled(r, theme::R_CTL, TICKET);
            }
            p.text(r.left_top() + Vec2::new(12., 9.), egui::Align2::LEFT_TOP, label, theme::font_b(16.), INK);
            p.text(r.left_top() + Vec2::new(12., 31.), egui::Align2::LEFT_TOP, hint, theme::font(13.5), MUTED);
            let c = r.right_center() - Vec2::new(18., 0.);
            p.add(egui::Shape::line(vec![c + Vec2::new(-3., -5.), c + Vec2::new(2., 0.), c + Vec2::new(-3., 5.)], Stroke::new(1.7_f32, INK)));
            p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, LINE));
            if response.has_focus() {
                theme::focus_ring(ui, r.shrink(3.));
            }
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.desk.tab = target
            }
        }
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            ui.hyperlink_to("Join the crew on Discord", MODS)
                .on_hover_text("Pick Beta Tester or Mod Update Notifications in Channels & Roles.");
            ui.add_space(8.);
            ui.hyperlink_to("Crew chat", CREW);
        });
    }
    /// Start, once everything is in place: the game, one button, and what it will start with.
    pub(super) fn quick_play(&mut self, ui: &mut egui::Ui, game: PathBuf) {
        self.crash_warning(ui);
        self.stuck_card(ui);
        self.base_card(ui);
        self.update_banner(ui);
        self.update_warning(ui);
        let Some(data) = &self.data else { return };
        let on = data.mods.iter().filter(|m| m.on).count();
        let all = data.mods.len();
        let waiting = data.last.as_ref().map_or(0, |l| data.mods.iter().filter(|m| m.on != l.loaded.contains(&m.id)).count());
        let last = data.last.clone();
        let workshop = data.workshop.mods.iter().filter(|m| m.workshop_id.is_some()).count();
        self.desk.shot = 0;
        self.desk.picture(ui, (ui.available_height() - 196.).clamp(150., 720.));
        ui.add_space(12.);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if big_button(ui, "Play", AMBER, INK, self.job.is_none() && self.loading.is_none()) {
                    self.run_job("Verifying official mods", move |pr| {
                        pr.say("checking loader, overlays and mods");
                        play(&game)
                    });
                }
                ui.add_space(12.);
                ui.vertical(|ui| {
                    ui.add_space(3.);
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(bold(format!("{on} mods ready"), 18.).color(INK));
                    let note = if ui.available_width() > 640. { "Checks the loader and official files, then starts the game" } else { "Checks your files first" };
                    ui.label(type_(note, 13.5).color(MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Setup and news").clicked() {
                        self.desk.setup_details = true
                    }
                    if ui.button("Open library").clicked() {
                        self.page = Page::Library
                    }
                });
            });
            ui.add_space(10.);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
            ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
            ui.add_space(4.);
            fact(ui, "Mods", &if waiting > 0 { format!("{on} of {all} on, {waiting} changed since the last start") } else { format!("{on} of {all} on") }, INK);
            if workshop > 0 {
                fact(ui, "Workshop", &format!("{workshop} subscribed"), INK);
            }
            match last {
                Some(l) => {
                    let mut s = format!("{}, {} mods loaded", ago(l.unix_time), l.loaded.len());
                    if !l.build_ok {
                        s.push_str(", build check failed");
                    }
                    if !l.issue.is_empty() {
                        s.push_str(&format!(", {} to check in Problems", l.issue.len()));
                    }
                    fact(ui, "Last start", &s, if l.build_ok && l.issue.is_empty() { INK } else { RED });
                }
                None => fact(ui, "Last start", "Not started with the loader yet", INK),
            }
        });
    }
}

impl App {
    pub(super) fn crash_warning(&mut self, ui: &mut egui::Ui) {
        if !self.desk.recent_crash {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Windows recorded a Dirt Town crash in the last day.");
            if ui.button("Review recovery options").clicked() {
                self.page = Page::Crew;
                self.desk.tab = 1;
            }
            if ui.button("Dismiss").clicked() {
                self.desk.recent_crash = false
            }
        });
    }
}
impl Desk {
    pub(super) fn backup_photo(&mut self, ui: &mut egui::Ui, b: &crate::spawns::Backup) {
        use sha2::{Digest, Sha256};
        let Some(root) = config_path().and_then(|p| p.parent().map(|d| d.join("save-photos")))
        else {
            return;
        };
        let id = format!("{:x}", Sha256::digest(b.file.to_string_lossy().as_bytes()));
        let file = root.join(format!("{id}.png"));
        let cached = self.backup_images.entry(file.clone()).or_insert_with(|| {
            let bytes = fs::read(&file).ok()?;
            let rgb = image::load_from_memory(&bytes)
                .ok()?
                .thumbnail(128, 72)
                .to_rgb8();
            Some(ui.ctx().load_texture(
                id,
                egui::ColorImage::from_rgb(
                    [rgb.width() as usize, rgb.height() as usize],
                    rgb.as_raw(),
                ),
                Default::default(),
            ))
        });
        let clicked = if let Some(t) = cached {
            ui.add(egui::ImageButton::new((t.id(), t.size_vec2() * 0.5)))
                .on_hover_text("Replace photo")
                .clicked()
        } else {
            ui.small_button("+ Photo").clicked()
        };
        if clicked {
            if let Some(source) = rfd::FileDialog::new()
                .add_filter("Picture", &["png", "jpg", "jpeg"])
                .pick_file()
            {
                let result = (|| -> Res<()> {
                    let mut reader = image::ImageReader::open(source).map_err(|e| e.to_string())?;
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(8192);
                    limits.max_image_height = Some(8192);
                    limits.max_alloc = Some(128 << 20);
                    reader.limits(limits);
                    let pic = reader.decode().map_err(|e| e.to_string())?;
                    let mut buf = std::io::Cursor::new(Vec::new());
                    pic.thumbnail(128, 72)
                        .write_to(&mut buf, image::ImageFormat::Png)
                        .map_err(|e| e.to_string())?;
                    crew::write(&file, buf.get_ref())?;
                    Ok(())
                })();
                if let Err(e) = result {
                    ui.colored_label(RED, e);
                }
                self.backup_images.remove(&file);
            }
        }
    }
}
