use super::*;
use crate::crew::{self, Book, Profile};
use std::fs;
pub(super) const REPORT: usize = 10;
pub(super) const START: usize = 11;
pub(super) const MORE_TAB: usize = 9;
/// Start's page for the game folder and mods of your own
pub(super) const OWN: usize = 12;
const TABS: [&str; 11] = [
    "More", "Match a friend's mods", "Machines", "Request a mod", "Featured maps", "Gallery", "Support", "More", "More", "More",
    "Report a bug",
];
/// The pages of More that share this file, by the name --page takes.
pub(super) fn tab_named(p: &str) -> Option<usize> {
    let names = [("more", MORE_TAB), ("crew", MORE_TAB), ("setups", 1), ("machines", 2), ("request", 3), ("featured", 4), ("gallery", 5), ("support", 6), ("bug", REPORT)];
    names.iter().find(|n| n.0 == p).map(|n| n.1)
}
const SHOTS: [(&str, &[u8]); 7] = [
    (
        "Kingfisher Reach: Paving",
        include_bytes!("../../../docs/gameplay/kingfisher-paver.jpg"),
    ),
    (
        "D8T: Fleet lineup",
        include_bytes!("../../../docs/gameplay/d8t-lineup.jpg"),
    ),
    (
        "Spawner: Kubota",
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
        "Spawner: D8T",
        include_bytes!("../../../docs/gameplay/spawner-d8t.jpg"),
    ),
    (
        "D8T: Weathering",
        include_bytes!("../../../docs/gameplay/d8t-weathering.jpg"),
    ),
];
/// The featured map without a shot in the gallery.
const TAMARACK: &[u8] = include_bytes!("../../../docs/gameplay/tamarack-start.jpg");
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
    covers: Vec<Option<egui::TextureHandle>>,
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
            tab: MORE_TAB,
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
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(20.), egui::Sense::hover());
                theme::icon(ui.painter(), r.center(), 18., theme::Icon::Warn, AMBER);
                ui.label("No connection to check for updates.").on_hover_text(e);
                if ui.button("Try again").clicked() {
                    self.check_for_updates()
                }
            });
        });
        ui.add_space(12.);
    }
    pub(super) fn dispatch(&mut self, ui: &mut egui::Ui) {
        if matches!(self.desk.tab, 0 | 7..=MORE_TAB) {
            self.more(ui);
            return;
        }
        banner_title(ui, TABS[self.desk.tab]);
        ui.add_space(12.);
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
                            4 => self.featured(ui),
                            2 => self.garage(ui),
                            3 => self.desk.request.show(ui, None),
                            REPORT => self.desk.bug.show(
                                ui,
                                self.data
                                    .as_ref()
                                    .and_then(|d| d.state.game.map(|g| g.build)),
                            ),
                            5 => self.gallery(ui),
                            _ => {}
                        }
                    });
            });
    }
    fn featured(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        if d.covers.is_empty() {
            for (name, bytes) in [("featured_tamarack", TAMARACK), ("featured_kingfisher", SHOTS[0].1)] {
                d.covers.push(image::load_from_memory(bytes).ok().map(|i| {
                    let rgb = i.thumbnail(440, 248).to_rgb8();
                    ui.ctx().load_texture(name, egui::ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw()), egui::TextureOptions::LINEAR)
                }));
            }
        }
        let covers = d.covers.clone();
        for (i, (name, id, tip)) in [
            ("Tamarack Ridges", "3855880753", "Roads, mining and recovery, 12 contracts"),
            ("Kingfisher Reach", "3855818792", "A paving crew with a paver and a roller"),
        ].into_iter().enumerate() {
            if i > 0 {
                ui.add_space(10.);
            }
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(176., 99.), egui::Sense::hover());
                match covers.get(i).and_then(|c| c.as_ref()) {
                    Some(t) => {
                        ui.painter().image(t.id(), r, super::library::cover(t.size_vec2(), r.size()), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(r, Rounding::same(4.0), FIELD);
                        theme::icon(ui.painter(), r.center(), 40., theme::Icon::Map, MUTED);
                    }
                }
                ui.add_space(6.);
                ui.vertical(|ui| {
                    ui.label(bold(name, 17.).color(INK));
                    ui.add(egui::Label::new(type_(tip, 14.).color(MUTED)).wrap());
                    ui.horizontal(|ui| {
                        if ui.button("Open on Steam").clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}")));
                        }
                        if ui.button("Suggest a change").clicked() {
                            d.request.suggest_map(name);
                            d.tab = 3
                        }
                    });
                });
            });
        }
    }
    pub(super) fn controller_setting(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        if theme::toggle(ui, &mut d.book.pad, "Use this launcher with a controller").on_hover_text("Bumpers move, A selects, B goes back").changed() {
            let r = d.save();
            self.say(r)
        }
    }
    fn gallery(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.desk;
        ui.horizontal(|ui| {
            let n = SHOTS.len() + d.custom.len();
            if ui.button("Previous").clicked() {
                d.shot = (d.shot + n - 1) % n
            }
            if ui.button("Next").clicked() {
                d.shot = (d.shot + 1) % n
            }
            ui.label(type_(format!("{} of {n}", d.shot + 1), 14.).color(MUTED));
            if ui.button("Show my own...").clicked() {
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

    pub(super) fn profiles(&mut self, ui: &mut egui::Ui) {
        let (Some(game), Some(data)) = (&self.game, &self.data) else {
            ui.label("Pick your game on Play first.");
            return;
        };
        let build = data.state.stock_game().map_or(0, |g| g.build);
        let idle = self.loading.is_none() && self.job.is_none();
        let d = &mut self.desk;
        ui.label("Save which mods you use, or load a friend's file so you both have the same ones.");
        ui.add_space(6.);
        field(ui, "Name", &mut d.name);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    build != 0 && crew::clean(&d.name),
                    egui::Button::new("Save my mods"),
                )
                .clicked()
            {
                let p = Profile::capture(&d.name, build, &data.mods, &d.book);
                if d.book.profiles.iter().any(|x| x.name == p.name) {
                    self.toast = ("Choose another name.".into(), true)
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
            if ui.button("Load a friend's file...").clicked() {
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
            if ui.button("Try with all mods off").clicked() {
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
                    if ui.button("Remove").clicked() {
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
            ("Go back to the one before", &d.book.previous),
            ("Go back to the working one", &d.book.safe),
        ] {
            if let Some(p) = p {
                if ui.button(label).clicked() {
                    d.preview = Some(p.clone());
                    d.confirm = false
                }
            }
        }
        if ui.button("Remember this as working").clicked() {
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
            ui.colored_label(RED, "Press Set up mods on Play first.");
            return;
        }
        ui.label("The versions match.");
        theme::toggle(ui, 
            &mut d.confirm,
            "I trust these mods",
        );
        if ui
            .add_enabled(
                idle && d.confirm,
                egui::Button::new("Use this setup"),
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
                        "Done. Your mods now match this setup.".into(),
                        false,
                    );
                }
            }
        }
    }
    fn garage(&mut self, ui: &mut egui::Ui) {
        if self.game.is_none() {
            ui.label("Pick your game on Play first.");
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
        if let (Some(maps), Some(game)) = (&self.maps, &self.game) {
            self.pics.poll(ui.ctx(), game, &maps.machines);
        }
        let Some(maps) = &self.maps else {
            ui.label("Reading machines...");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(80));
            return;
        };
        let d = &mut self.desk;
        let mut dirty = false;
        ui.horizontal(|ui| {
            let r = ui.add(theme::line_edit(&mut d.filter).hint_text("Search machines").desired_width(300.).margin(egui::Margin { left: 34., right: 8., top: 9., bottom: 9. }));
            theme::icon(ui.painter(), egui::pos2(r.rect.left() - 16., r.rect.center().y), 16., theme::Icon::Search, MUTED);
            theme::toggle(ui, &mut d.only_favorites, "Favourites only");
        });
        // a list of machines for a job, for yourself or a crew file: closed unless someone plans one
        let plan = egui::CollapsingHeader::new("Plan a fleet").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(theme::line_edit(&mut d.fleet_name).hint_text("Name of the new fleet").desired_width(200.));
                if ui.add_enabled(crew::clean(&d.fleet_name), egui::Button::new("Create")).clicked() {
                    d.book.fleet = std::mem::take(&mut d.fleet_name);
                    d.book.fleets.entry(d.book.fleet.clone()).or_default();
                    dirty = true
                }
                for (k, v) in &d.book.fleets {
                    dirty |= ui.selectable_value(&mut d.book.fleet, k.clone(), format!("{k} ({})", v.len())).changed()
                }
            });
            if let Some(set) = d.book.fleets.get(&d.book.fleet) {
                ui.label(type_("Switch on the machines that belong to it.", 13.5).color(MUTED));
                for k in set.iter().filter(|k| !maps.machines.iter().any(|m| &m.key() == *k)) {
                    ui.colored_label(RED, format!("Not installed: {k}"));
                }
            }
        }).fully_open();
        ui.add_space(8.);
        let find = d.filter.to_lowercase();
        let mut place = None;
        for m in &maps.machines {
            let key = m.key();
            let fav = d.book.favorites.contains(&key);
            if d.only_favorites && !fav || !format!("{} {} {}", m.name, m.class, m.from).to_lowercase().contains(&find) {
                continue;
            }
            let (row, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.), egui::Sense::click());
            if !ui.is_rect_visible(row) {
                continue;
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &m.name));
            let p = ui.painter();
            if resp.hovered() || resp.has_focus() {
                p.rect_filled(row, Rounding::same(theme::R_CTL), CARD_HI);
            }
            let star = egui::Rect::from_center_size(row.left_center() + Vec2::new(22., 0.), Vec2::splat(28.));
            self.pics.draw(p, egui::Rect::from_min_size(row.left_top() + Vec2::new(44., 5.), Vec2::new(68., 42.)), &key, &m.class);
            theme::text_cut(p, row.left_center() + Vec2::new(124., -9.), egui::Align2::LEFT_CENTER, &m.name, theme::font_b(15.), INK, row.width() - 256.);
            theme::text_cut(p, row.left_center() + Vec2::new(124., 11.), egui::Align2::LEFT_CENTER, &sentence(&m.class.replace('_', " ")), theme::font(13.5), MUTED, row.width() - 256.);
            p.text(row.right_center() - Vec2::new(36., 0.), egui::Align2::RIGHT_CENTER, "See it in 3D", theme::font(14.), if resp.hovered() { INK } else { MUTED });
            theme::icon(p, row.right_center() - Vec2::new(18., 0.), 16., theme::Icon::Next, if resp.hovered() { INK } else { MUTED });
            if let Some(set) = d.book.fleets.get_mut(&d.book.fleet).filter(|_| plan) {
                let on = set.contains(&key);
                let at = egui::Rect::from_center_size(row.right_center() - Vec2::new(160., 0.), Vec2::new(36., 20.));
                if theme::switch(ui, at, resp.id.with("fleet"), on, &format!("{} in the fleet", m.name)).clicked() {
                    if !set.remove(&key) {
                        set.insert(key.clone());
                    }
                    dirty = true;
                }
            }
            let s = ui.interact(star, resp.id.with("star"), egui::Sense::click());
            s.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, fav, "Favourite"));
            theme::icon(ui.painter(), star.center(), 18., if fav { theme::Icon::StarOn } else { theme::Icon::Star }, if fav { YELLOW } else { MUTED });
            if s.has_focus() {
                theme::focus_ring(ui, star);
            }
            if s.on_hover_text(if fav { "Remove from favourites" } else { "Add to favourites" }).clicked() {
                if !d.book.favorites.remove(&key) {
                    d.book.favorites.insert(key.clone());
                }
                dirty = true;
            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                place = Some(key);
            }
        }
        if let Some(key) = place {
            self.map_machine = Some(key);
            self.map_search.clear();
            self.page = Page::Maps;
        }
        let d = &mut self.desk;
        if dirty {
            if let Err(e) = d.save() {
                self.toast = (e, true)
            }
        }
    }
    pub(super) fn support(&mut self, ui: &mut egui::Ui) {
        ui.label(type_("Still broken? Tell us.", 14.5).color(INK));
        ui.add_space(4.);
        ui.horizontal(|ui| {
            if ui.button("Report a bug").clicked() {
                self.page = Page::Crew;
                self.desk.tab = REPORT;
            }
            if ui.button("All downloads").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab("https://github.com/Componentopierce/dirttown-launcher/releases"));
            }
        });
        ui.add_space(8.);
        ui.collapsing("See what a report holds", |ui| {
            if self.desk.report.is_empty() {
                self.desk.report = self.report()
            }
            ui.label(type_("You can change it before you copy it. Nothing is sent by itself.", 14.).color(MUTED));
            ui.add(theme::text_box(&mut self.desk.report).desired_width(f32::INFINITY).desired_rows(10));
            if ui.button("Copy").clicked() {
                copy(ui, self.desk.report.clone())
            }
        });
        ui.collapsing("Try the beta launcher",|ui|{
            ui.label("It downloads next to this one and uses the same game and mods.");
            for (beta,label) in [(true,"Download beta..."),(false,"Download normal...")]{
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
        if let (Some(data), Some(game)) = (&self.data, &self.game) {
            ui.collapsing("Mods changed today", |ui| {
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
            });
            for (title, detail) in self.problems() {
                ui.colored_label(RED, title);
                ui.label(detail);
            }
            ui.collapsing("What each mod needs", |ui| {
                for m in &data.mods {
                    ui.horizontal_wrapped(|ui| {
                        let mut fav = self.desk.book.favorites.contains(&m.id);
                        if theme::toggle(ui, &mut fav, "").on_hover_text("Favourite").changed() {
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
    /// Try a paint colour on the 3D model. The game's files stay as they are.
    pub(super) fn paint_row(&mut self, ui: &mut egui::Ui, key: &str) -> Option<String> {
        let mut dirty = false;
        ui.horizontal(|ui| {
            ui.label(type_("Try a colour", 14.).color(MUTED)).on_hover_text("Only in this picture. The machine in the game stays as it is.");
            let mut color = self.book.paint.get(key).copied().unwrap_or([240, 180, 46]);
            if ui.color_edit_button_srgb(&mut color).changed() {
                self.book.paint.insert(key.to_string(), color);
                dirty = true;
            }
            if self.book.paint.contains_key(key) && ui.button("Original").clicked() {
                self.book.paint.remove(key);
                dirty = true;
            }
        });
        if dirty { self.save().err() } else { None }
    }
    pub(super) fn preview_color(&self, k: &str) -> Option<[f32; 3]> {
        self.book.paint.get(k).map(|v| v.map(|x| x as f32 / 255.))
    }
}

impl App {
    /// Play, once everything is in place: the site, one button, and what it starts with.
    pub(super) fn quick_play(&mut self, ui: &mut egui::Ui, game: PathBuf) {
        let full = ui.available_rect_before_wrap();
        let bar = egui::Rect::from_min_max(egui::pos2(full.left(), full.bottom() - 104.), full.max);
        // what needs a word first, top left over the picture; nothing there on an ordinary day
        let notes = egui::Rect::from_min_max(full.min, egui::pos2(full.right().min(full.left() + 600.), bar.top() - 16.));
        ui.allocate_ui_at_rect(notes, |ui| {
            egui::ScrollArea::vertical().id_source("play_notes").auto_shrink([false, true]).show(ui, |ui| {
                self.crash_warning(ui);
                self.stuck_card(ui);
                self.base_card(ui);
                self.update_banner(ui);
                self.update_warning(ui);
                self.new_here(ui);
            });
        });
        let waits = self.update_waits();
        let Some(data) = &self.data else { return };
        let on = data.mods.iter().filter(|m| m.on).count();
        let last = data.last.clone();
        theme::pane(ui, bar);
        let mut inner = ui.child_ui(bar.shrink2(Vec2::new(24., 24.)), egui::Layout::left_to_right(egui::Align::Center), None);
        let ui = &mut inner;
        let can = self.job.is_none() && self.loading.is_none();
        // one yellow button: while an update waits it is the Update on its card
        let play_now = if waits { ui.add_enabled(can, egui::Button::new(bold("Play", 18.)).min_size(Vec2::new(150., 48.))).clicked() } else { big_button(ui, "Play", AMBER, INK, can) };
        if play_now {
            self.run_job("Starting Dirt Town", move |pr| {
                pr.say("checking your mods");
                play(&game)
            });
        }
        ui.add_space(14.);
        ui.vertical(|ui| {
            ui.add_space(6.);
            ui.spacing_mut().item_spacing.y = 4.;
            ui.label(bold(if on == 1 { "1 mod ready".into() } else { format!("{on} mods ready") }, 18.).color(INK));
            let line = match &last {
                Some(l) if !l.build_ok => "The last start had a problem. Open Fix a problem in More".to_string(),
                Some(l) => format!("Last played {}", ago(l.unix_time)),
                None => "Checks your files, then starts the game".to_string(),
            };
            ui.label(type_(line, 14.).color(MUTED));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.available_width() > 230. && ui.button("Choose mods").clicked() {
                self.go(Page::Library, 0);
            }
            if ui.available_width() > 130. && ui.button("What's new").clicked() {
                self.go(Page::Notes, 0);
            }
        });
    }
    /// After an update: its first few lines. On the very first start: the two things to know.
    fn new_here(&mut self, ui: &mut egui::Ui) {
        let me = env!("CARGO_PKG_VERSION");
        let first = !self.cfg.tip_seen && self.shot.is_none() || std::env::var_os("DT_LAUNCHER_SHOW_TIP").is_some();
        if !self.whats_new && !first {
            return;
        }
        let notes = if self.whats_new { crate::notes::bundled(me) } else { None };
        let mut close = false;
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            step_head(ui, "", &if self.whats_new { format!("New in {me}") } else { "New here?".to_string() }, false);
            ui.add_space(4.);
            let lines: Vec<String> = match &notes {
                Some(v) => v.groups.iter().flat_map(|g| &g.bullets).map(|b| plain_text(&b.text)).take(4).collect(),
                None => vec!["Press Play. Your mods load with the game.".into(), "In the game, press the spawner key to bring in a machine. Controls in More lists every key.".into(),
                    "Playing with friends? Everyone needs the same version. One hosts, the others join.".into()],
            };
            for l in lines {
                ui.add(egui::Label::new(type_(l, 14.5).color(INK)).wrap());
            }
            ui.add_space(8.);
            ui.horizontal(|ui| {
                close = ui.button("Got it").clicked();
                if ui.button(if notes.is_some() { "All changes" } else { "Controls" }).clicked() {
                    self.go(if notes.is_some() { Page::Notes } else { Page::Controls }, 0);
                    close = true;
                }
            });
        });
        ui.add_space(12.);
        if close {
            if self.whats_new {
                self.whats_new = false;
                self.cfg.seen_version = me.to_string();
            }
            self.cfg.tip_seen = true;
            if self.persist {
                if let Err(e) = save_config_checked(&self.cfg) {
                    self.toast = (e, true);
                }
            }
        }
    }
    pub(super) fn has_header(&self) -> bool {
        !(self.section() == START || self.page == Page::Crew && self.desk.tab == MORE_TAB)
    }
}

impl App {
    pub(super) fn crash_warning(&mut self, ui: &mut egui::Ui) {
        if !self.desk.recent_crash {
            return;
        }
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label("Dirt Town crashed in the last day.");
                if ui.button("Fix a problem").clicked() {
                    self.go(Page::Problems, 0);
                }
                if ui.button("Dismiss").clicked() {
                    self.desk.recent_crash = false
                }
            });
        });
        ui.add_space(12.);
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
