use super::*;
use crate::crew::{self, Book, Order, Profile};
use std::fs;
const MODS: &str = "https://discord.gg/5VGJ7zu8WS";
const CREW: &str = "https://discord.com/channels/1371273090486767707/1582132813656891504";
const BUGS: &str = "https://discord.com/channels/1371273090486767707/1582132903712923783";
const TABS: [&str; 11] = [
    "Crew HQ",
    "Crew setups",
    "Equipment",
    "Work orders",
    "World Radio",
    "Gallery",
    "Support",
    "Mods",
    "Garage",
    "More",
    "Featured maps",
];
const SHOTS: [(&str, &[u8]); 8] = [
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
        "World Radio",
        include_bytes!("../../../docs/gameplay/world-radio.jpg"),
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
    tab: usize,
    pub(super) setup_details: bool,
    name: String,
    filter: String,
    fleet_name: String,
    preview: Option<Profile>,
    order: Order,
    new_job: bool,
    shot: usize,
    custom: Vec<PathBuf>,
    texture: Option<(usize, egui::TextureHandle)>,
    radio: Option<Vec<crew::Station>>,
    card: crew::CardSettings,
    radio_page: usize,
    radio_fav: bool,
    favorites: String,
    url: String,
    station: String,
    search: String,
    report: String,
    buttons: u16,
    pub(super) update_error: Option<String>,
    only_favorites: bool,
    confirm: bool,
    radio_result: Option<Receiver<String>>,
    radio_status: String,
}
impl Desk {
    pub(super) fn new() -> Self {
        let mut d = Self::default();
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
        self.radio = None;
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
        ui.add(egui::TextEdit::singleline(value).char_limit(180));
    });
}
fn copy(ui: &mut egui::Ui, s: String) {
    ui.output_mut(|o| o.copied_text = s)
}
impl App {
    pub(super) fn update_warning(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = &self.desk.update_error {
            ui.colored_label(RED, e);
            if ui.button("Retry update check").clicked() {
                self.check_for_updates()
            }
        }
        ui.add_space(8.);
    }
    pub(super) fn dispatch(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, &TABS[self.desk.tab].to_uppercase());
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
                egui::Frame::none()
                    .fill(CARD)
                    .rounding(6.)
                    .inner_margin(egui::Margin::same(20.))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.desk.tab {
                            0 | 7 | 8 | 9 => self.menu(ui),
                            10 => self.featured(ui),
                            1 => self.profiles(ui),
                            2 => self.garage(ui),
                            3 => self.orders(ui),
                            4 => self.radio(ui),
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
                if ui.button("Plan job").clicked() {
                    d.new_job = true;
                    d.order.map = name.into();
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
            ui.label("Pick your game on Start first.");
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
            ui.text_edit_singleline(&mut d.fleet_name);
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
    fn orders(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        let mut dirty = false;
        ui.collapsing("Company and statistics", |ui| {
            field(ui, "Company", &mut d.book.company);
            if ui.button("Save company").clicked() {
                dirty = true
            }
            let complete: Vec<_> = d.book.orders.iter().filter(|o| o.stage == 3).collect();
            ui.label(
                bold(
                    format!(
                        "{} completed   /   {:.1} logged hours   /   {} fleets",
                        complete.len(),
                        complete.iter().map(|o| o.hours).sum::<f32>(),
                        d.book.fleets.len()
                    ),
                    17.,
                )
                .color(INK),
            );
        });
        ui.label(
            "Local job board. Copy a listing and paste it in #dt-work-orders to recruit a crew.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.hyperlink_to("Open crew chat", CREW);
            if ui.button("Import job").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Work order", &["json"])
                    .pick_file()
                {
                    match crew::read::<Order>(&path) {
                        Ok(o)
                            if crew::clean(&o.title)
                                && crew::clean(&o.map)
                                && o.stage < 4
                                && (0.0..=10000.).contains(&o.hours) =>
                        {
                            d.order = o;
                            d.new_job = true
                        }
                        _ => self.toast = ("Invalid work order".into(), true),
                    }
                }
            }
        });
        egui::CollapsingHeader::new("New work order")
            .open(d.new_job.then_some(true))
            .show(ui, |ui| {
                d.new_job = false;
                let o = &mut d.order;
                field(ui, "Job", &mut o.title);
                field(ui, "Map", &mut o.map);
                field(ui, "Equipment", &mut o.equipment);
                field(ui, "Crew size", &mut o.crew);
                field(ui, "Brief / difficulty", &mut o.notes);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Setup");
                    ui.selectable_value(&mut o.profile, String::new(), "None");
                    for p in &d.book.profiles {
                        ui.selectable_value(&mut o.profile, p.name.clone(), &p.name);
                    }
                });
                if ui
                    .add_enabled(
                        crew::clean(&o.title) && crew::clean(&o.map),
                        egui::Button::new("Add to board"),
                    )
                    .clicked()
                {
                    d.book.orders.push(std::mem::take(o));
                    dirty = true
                }
            });
        let mut remove = None;
        for (i, o) in d.book.orders.iter_mut().enumerate().rev() {
            ui.push_id(i, |ui| {
                ui.separator();
                ui.label(bold(format!("{}   /   {}", o.title, o.map), 17.).color(INK));
                ui.label(format!(
                    "{}   /   Crew {}   /   {}",
                    o.equipment, o.crew, o.notes
                ));
                let states = ["Open", "Recruiting", "In progress", "Completed"];
                ui.horizontal_wrapped(|ui| {
                    for (i, t) in states.iter().enumerate() {
                        dirty |= ui.selectable_value(&mut o.stage, i, *t).changed()
                    }
                    ui.label("Hours");
                    dirty |= ui
                        .add(
                            egui::DragValue::new(&mut o.hours)
                                .speed(0.25)
                                .range(0.0..=10000.),
                        )
                        .changed()
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy Discord listing").clicked() {
                        copy(
                            ui,
                            format!(
                                "**{} | {}**\n{} • {} • Crew {}\nEquipment: {}\n{}\nSetup: {}",
                                d.book.company,
                                o.title,
                                o.map,
                                states.get(o.stage).unwrap_or(&"Open"),
                                o.crew,
                                o.equipment,
                                o.notes,
                                o.profile
                            )
                            .replace('@', "＠"),
                        )
                    }
                    if let Some(p) = d.book.profiles.iter().find(|p| p.name == o.profile) {
                        if ui.button("Prepare mods").clicked() {
                            d.preview = Some(p.clone());
                            d.confirm = false;
                            d.tab = 1
                        }
                    }
                    ui.menu_button("Manage", |ui| {
                        if ui.button("Export job").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("Work-order.json")
                                .save_file()
                            {
                                if let Err(e) = crew::store(&path, o) {
                                    self.toast = (e, true)
                                }
                            }
                            ui.close_menu();
                        }
                        if ui.button("Delete this local job").clicked() {
                            remove = Some(i);
                            ui.close_menu()
                        }
                    });
                });
            });
        }
        if let Some(i) = remove {
            d.book.orders.remove(i);
            dirty = true
        }
        if dirty {
            if let Err(e) = d.save() {
                self.toast = (e, true)
            }
        }
    }

    fn radio(&mut self, ui: &mut egui::Ui) {
        let Some(game) = &self.game else {
            ui.label("Choose your game on Start first.");
            return;
        };
        let dir = game.join("mods/dt_tools");
        let d = &mut self.desk;
        ui.horizontal_wrapped(|ui| {
            if !d.book.last_station.is_empty() {
                ui.label(format!("Last preview  {}", d.book.last_station));
            }
            if ui.button("Reload").clicked() {
                d.radio = None
            }
            if ui.button("Radio controls").clicked() {
                self.sheet = crate::controls::SHEETS
                    .iter()
                    .position(|x| x.id == "radio")
                    .unwrap_or(0);
                self.page = Page::Controls
            }
            if dir.join("radio_music").is_dir() && ui.button("Tape folder").clicked() {
                open_in_explorer(&dir.join("radio_music"))
            }
        });
        if d.radio.is_none() {
            let Ok(text) = fs::read_to_string(dir.join("radio_stations.toml")) else {
                ui.label("World Radio needs the installed dt_tools station catalog.");
                return;
            };
            d.favorites =
                fs::read_to_string(dir.join("dt_radio_favourites.txt")).unwrap_or_default();
            d.card = crew::CardSettings::load(&dir);
            let mut stations: Vec<_> = crate::radio_keep::stations(&text)
                .into_iter()
                .filter_map(|(n, u)| {
                    Some(crew::Station::new(
                        &n,
                        &u.into_iter().find(|v| crew::stream(v))?,
                        "",
                        "Dial",
                    ))
                })
                .collect();
            let world = fs::read_to_string(dir.join("radio_world.txt")).unwrap_or_default();
            stations.extend(crew::world(&world));
            for (n, u) in d.favorites.lines().filter_map(|s| s.split_once('\t')) {
                if crew::stream(u) && !stations.iter().any(|s| s.url == u) {
                    stations.push(crew::Station::new(n, u, "", "Custom"))
                }
            }
            d.radio = Some(stations);
        }
        let mut change = None;
        let idle = self.job.is_none() && self.loading.is_none();
        ui.collapsing("Radio overlay and range", |ui| {
            ui.checkbox(&mut d.card.hidden, "Hide radio overlay");
            ui.checkbox(&mut d.card.expanded, "Show key guide");
            field(ui, "Toggle key", &mut d.card.key);
            ui.horizontal_wrapped(|ui| {
                for m in [10, 20, 30, 50, 90, 99999] {
                    ui.selectable_value(
                        &mut d.card.radius,
                        m,
                        if m == 99999 {
                            "Whole map".into()
                        } else {
                            format!("{m} m")
                        },
                    );
                }
            });
            if ui
                .add_enabled(idle, egui::Button::new("Save radio settings"))
                .clicked()
            {
                self.toast = match d.card.save(game) {
                    Ok(m) => (m, false),
                    Err(e) => (e, true),
                }
            }
        });
        ui.collapsing("Custom stream", |ui| {
            field(ui, "Station", &mut d.station);
            field(ui, "Stream URL", &mut d.url);

            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(idle, egui::Button::new("Add favorite"))
                    .clicked()
                {
                    change = Some((d.station.clone(), d.url.clone(), true))
                }
                if ui
                    .add_enabled(
                        crew::stream(&d.url) && d.radio_result.is_none(),
                        egui::Button::new("Test stream"),
                    )
                    .clicked()
                {
                    let url = d.url.clone();
                    let (tx, rx) = channel();
                    d.radio_result = Some(rx);
                    d.radio_status = "Connecting...".into();
                    std::thread::spawn(move || {
                        let result = ureq::AgentBuilder::new()
                            .timeout(std::time::Duration::from_secs(8))
                            .build()
                            .get(&url)
                            .call();
                        let _ = tx.send(match result {
                            Ok(r) => format!("Responded   {}", r.content_type()),
                            Err(_) => "Station did not respond successfully".into(),
                        });
                    });
                }
                if crew::stream(&d.url) {
                    ui.hyperlink_to("Preview in browser", &d.url);
                }
            });
        });
        if let Some(rx) = &d.radio_result {
            if let Ok(t) = rx.try_recv() {
                d.radio_status = t;
                d.radio_result = None
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150))
            }
        }
        if !d.radio_status.is_empty() {
            ui.label(&d.radio_status);
        }
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::TextEdit::singleline(&mut d.search)
                        .hint_text("Station, country or genre")
                        .desired_width(290.),
                )
                .changed()
            {
                d.radio_page = 0;
            }
            if ui.checkbox(&mut d.radio_fav, "Favorites").changed() {
                d.radio_page = 0;
            }
        });
        let fav: BTreeSet<_> = d
            .favorites
            .lines()
            .filter_map(|s| s.split_once('\t').map(|(_, u)| u))
            .collect();
        let query = d.search.to_lowercase();
        let found: Vec<_> = d
            .radio
            .iter()
            .flatten()
            .filter(|s| (!d.radio_fav || fav.contains(s.url.as_str())) && s.index.contains(&query))
            .collect();
        d.radio_page = d.radio_page.min(found.len().saturating_sub(1) / 20);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{} stations    /    Page {} of {}",
                found.len(),
                d.radio_page + 1,
                found.len().div_ceil(20).max(1)
            ));
            if ui
                .add_enabled(d.radio_page > 0, egui::Button::new("Previous"))
                .clicked()
            {
                d.radio_page -= 1
            }
            if ui
                .add_enabled(
                    found.len() > (d.radio_page + 1) * 20,
                    egui::Button::new("Next"),
                )
                .clicked()
            {
                d.radio_page += 1
            }
        });
        for st in found.iter().skip(d.radio_page * 20).take(20) {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let on = fav.contains(st.url.as_str());
                if ui
                    .add_enabled(idle, egui::Button::new(if on { "Remove" } else { "+ Fav" }))
                    .clicked()
                {
                    change = Some((st.name.clone(), st.url.clone(), !on))
                }
                if ui
                    .link(&st.name)
                    .on_hover_text("Preview in your browser")
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&st.url));
                    d.book.last_station = st.name.clone();
                    if let Err(e) = crew::save(&d.book) {
                        self.toast = (e, true)
                    }
                }
                ui.label(type_(format!("{}   {}", st.genre, st.place), 13.).color(MUTED));
            });
        }
        if let Some((n, u, a)) = change {
            match crew::favorite(game, &n, &u, a) {
                Ok(_) => {
                    d.radio = None;
                    self.toast = ("Updated World Radio favorites".into(), false)
                }
                Err(e) => self.toast = (e, true),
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
            ui.hyperlink_to("Bug reports", BUGS);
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
                egui::TextEdit::multiline(&mut self.desk.report)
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
    pub(super) fn preview_color(&self, k: &str) -> Option<[f32; 3]> {
        self.book.paint.get(k).map(|v| v.map(|x| x as f32 / 255.))
    }
}

// One navigation level stays visible. The selected section always takes you back to its index.
impl App {
    fn section(&self) -> usize {
        match self.page {
            Page::Start => 11,
            Page::Home | Page::Library | Page::Packs | Page::Workshop => 7,
            Page::Maps => 8,
            Page::Servers => 0,
            Page::Crew => match self.desk.tab {
                1 | 3 => 0,
                2 | 10 => 8,
                5 | 6 => 9,
                t => t,
            },
            _ => 9,
        }
    }
    fn open_section(&mut self, i: usize) {
        if i == 11 {
            self.page = Page::Start;
            self.desk.setup_details = false
        } else {
            self.page = Page::Crew;
            self.desk.tab = i
        }
    }
    pub(super) fn navigation(&mut self, ui: &mut egui::Ui, n: usize) {
        ui.add_space(12.);
        let parent = self.section();
        let child = if self.page == Page::Crew {
            self.desk.tab != parent
        } else {
            self.page != Page::Start
        };
        let h = ((ui.available_height() - 132.) / 7.).clamp(28., 46.);
        for (index, title) in [
            (11, "Start"),
            (7, "Mods"),
            (8, "Garage"),
            (0, "Crew HQ"),
            (4, "World Radio"),
            (9, "More"),
        ] {
            let active = parent == index;
            let color = if active { INK } else { SIDE_TEXT };
            let (r, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::click());
            if active || response.hovered() {
                ui.painter().rect_filled(
                    r,
                    4.,
                    if active {
                        YELLOW
                    } else {
                        Color32::from_rgb(61, 51, 37)
                    },
                );
            }
            ui.painter().text(
                r.left_center() + Vec2::new(15., 0.),
                egui::Align2::LEFT_CENTER,
                title,
                egui::FontId::new(17., egui::FontFamily::Name(BOLD.into())),
                color,
            );
            if response.has_focus() {
                ui.painter()
                    .rect_stroke(r, 4., Stroke::new(2.0_f32, SIDE_TEXT));
            }
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.open_section(index)
            }
        }
        if child {
            let title = if self.page == Page::Crew {
                TABS[self.desk.tab]
            } else {
                match self.page {
                    Page::Home => "Install details",
                    Page::Library => "Library",
                    Page::Packs => "Packs",
                    Page::Workshop => "Workshop",
                    Page::Maps => "Maps",
                    Page::Servers => "Servers",
                    Page::Controls => "Controls",
                    Page::Settings => "Settings",
                    Page::Help => "Help",
                    Page::Problems => "Problems",
                    Page::Notes => "Release notes",
                    _ => "Start",
                }
            };
            ui.add_space(4.);
            ui.label(type_(format!("  /  {title}"), 14.).color(SIDE_MUTED));
            if ui.button("Back").clicked() {
                self.open_section(parent)
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            let version = format!("v{}", env!("CARGO_PKG_VERSION"));
            if ui.available_height() > 20. {
                ui.label(type_(version, 12.).color(SIDE_MUTED))
                    .on_hover_text(format!(
                        "{}\n{}\n{}\n{}\nLoader {SIDELOADER_VERSION}",
                        ABOUT_BUILD, MADE_BY, ABOUT_SHORT, ABOUT_LICENCE
                    ));
            }
            if ui.available_height() > 28. {
                ui.horizontal(|ui| sidebar_links(ui, &self.sidebar_icons));
            }
            if n > 0
                && ui.available_height() > 40.
                && ui
                    .add(
                        egui::Button::new(bold("Check installation", 14.).color(YELLOW))
                            .frame(false),
                    )
                    .clicked()
            {
                self.page = Page::Problems
            }
        });
    }
    fn menu(&mut self, ui: &mut egui::Ui) {
        let tab = self.desk.tab;
        let items: &[(&str, &str, Page, usize)] = match tab {
            0 => &[
                (
                    "Work orders",
                    "Plan a job or update your crew’s progress",
                    Page::Crew,
                    3,
                ),
                (
                    "Crew setups",
                    "Save mods or match a friend’s setup",
                    Page::Crew,
                    1,
                ),
                (
                    "Servers",
                    "Browse local and dedicated servers",
                    Page::Servers,
                    0,
                ),
            ],
            7 => &[
                (
                    "Library",
                    "Switch mods on or off and change their order",
                    Page::Library,
                    0,
                ),
                (
                    "Steam Workshop",
                    "Review subscriptions and compatibility",
                    Page::Workshop,
                    0,
                ),
                ("Mod packs", "Import or export a pack", Page::Packs, 0),
                (
                    "Installation",
                    "Manage the loader and game files",
                    Page::Home,
                    0,
                ),
            ],
            8 => &[
                (
                    "Equipment",
                    "Browse machines and build a fleet",
                    Page::Crew,
                    2,
                ),
                ("Maps", "Preview and place equipment", Page::Maps, 0),
                (
                    "Featured maps",
                    "Explore Workshop maps and plan a job",
                    Page::Crew,
                    10,
                ),
            ],
            _ => &[
                (
                    "Settings",
                    "Updates, saves and preferences",
                    Page::Settings,
                    0,
                ),
                (
                    "Controls",
                    "Keyboard and controller guides",
                    Page::Controls,
                    0,
                ),
                ("Gallery", "Gameplay and your screenshots", Page::Crew, 5),
                (
                    "Problems",
                    "Repair and compare installations",
                    Page::Problems,
                    0,
                ),
                (
                    "Support",
                    "Reports, downloads and dependencies",
                    Page::Crew,
                    6,
                ),
                ("Help", "Read the launcher guide", Page::Help, 0),
                ("Release notes", "See what changed", Page::Notes, 0),
            ],
        };
        if tab == 0 {
            self.desk.shot = 1;
            self.desk.picture(
                ui,
                ui.ctx().screen_rect().height().mul_add(0.26, 0.).min(210.),
            );
            ui.add_space(10.);
        }
        for (label, hint, page, target) in items {
            let (r, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.), egui::Sense::click());
            let p = ui.painter();
            if response.hovered() || response.has_focus() {
                p.rect_filled(r, 4., YELLOW);
            }
            p.text(
                r.left_top() + Vec2::new(13., 8.),
                egui::Align2::LEFT_TOP,
                *label,
                egui::FontId::new(19., egui::FontFamily::Name(BOLD.into())),
                INK,
            );
            p.text(
                r.left_top() + Vec2::new(13., 34.),
                egui::Align2::LEFT_TOP,
                *hint,
                egui::FontId::proportional(14.),
                MUTED,
            );
            p.text(
                r.right_center() - Vec2::new(16., 0.),
                egui::Align2::RIGHT_CENTER,
                ">",
                egui::FontId::proportional(21.),
                INK,
            );
            p.line_segment(
                [r.left_bottom(), r.right_bottom()],
                Stroke::new(1.0_f32, Color32::from_rgb(207, 197, 176)),
            );
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.page = *page;
                self.desk.tab = *target
            }
        }
        if tab == 0 {
            ui.add_space(14.);
            ui.hyperlink_to("Join the crew on Discord", MODS)
                .on_hover_text("Pick Beta Tester or Mod Update Notifications in Channels & Roles.");
        }
    }
    pub(super) fn quick_play(&mut self, ui: &mut egui::Ui, game: PathBuf) {
        self.crash_warning(ui);
        self.stuck_card(ui);
        self.base_card(ui);
        self.update_banner(ui);
        self.update_warning(ui);
        egui::Frame::none()
            .fill(CARD)
            .rounding(6.)
            .inner_margin(18.)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.desk.shot = 0;
                self.desk
                    .picture(ui, (ui.available_height() * 0.55).clamp(140., 350.));
                ui.add_space(18.);
                ui.horizontal_wrapped(|ui| {
                    if big_button(
                        ui,
                        "PLAY",
                        AMBER,
                        INK,
                        self.job.is_none() && self.loading.is_none(),
                    ) {
                        self.run_job("Verifying official mods", move |pr| {
                            pr.say("checking loader, overlays and mods");
                            play(&game)
                        });
                    }
                    ui.add_space(12.);
                    ui.label(
                        bold(
                            format!(
                                "{} mods ready",
                                self.data.as_ref().map_or(0, |d| d
                                    .mods
                                    .iter()
                                    .filter(|m| m.on)
                                    .count())
                            ),
                            18.,
                        )
                        .color(GREEN),
                    );
                });
                ui.add_space(16.);
                if ui.button("Setup and news").clicked() {
                    self.desk.setup_details = true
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
