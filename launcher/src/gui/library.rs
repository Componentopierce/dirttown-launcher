//! The mod Library (visual overhaul, 2026-12-21): shelves of equipment, a register you can search, filter and sort,
//! and the picked mod beside it. A row's number is its place in the load order, the way a yard numbers its fleet.
use super::category::{self, Cat};
use super::theme::{self, Icon};
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Show {
    #[default]
    All,
    On,
    Off,
    Problems,
    Favourites,
    Pending,
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Sort {
    #[default]
    Load,
    Name,
    Category,
    Size,
}
impl Show {
    const ALL: [Show; 6] = [Show::All, Show::On, Show::Off, Show::Problems, Show::Favourites, Show::Pending];
    fn name(self) -> &'static str {
        match self {
            Show::All => "On and off",
            Show::On => "On",
            Show::Off => "Off",
            Show::Problems => "With problems",
            Show::Favourites => "Favourites",
            Show::Pending => "Changed since last start",
        }
    }
}
impl Sort {
    const ALL: [Sort; 4] = [Sort::Load, Sort::Name, Sort::Category, Sort::Size];
    fn name(self) -> &'static str {
        match self {
            Sort::Load => "Load order",
            Sort::Name => "Name",
            Sort::Category => "Category",
            Sort::Size => "Size on disk",
        }
    }
}

/// What the page remembers while the launcher is open.
#[derive(Default)]
pub(super) struct Shelf {
    pub(super) cat: Option<Cat>,
    pub(super) show: Show,
    pub(super) sort: Sort,
    /// the row the list was last scrolled to, so picking one by code brings it into view once
    seen: Option<String>,
    thumbs: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    thumb_rx: Option<Receiver<(String, Option<egui::ColorImage>)>>,
    thumb_for: Option<PathBuf>,
    /// the position being typed for the picked mod
    place: Option<(String, usize)>,
}

/// Mods with no picture of their own that are about one machine: the spawner's picture of it.
const STAND_IN: &[(&str, &str)] = &[
    ("cat6090_fs", "cat6090_fs"), ("cat_ap655f", "cat_ap655f"), ("ap655f_finish", "cat_ap655f"), ("grader", "dozer_grader"),
    ("lowe_boat", "truck_lowe"), ("mule_gx12", "truck_mule_gx12"), ("sk480_speed", "excavator_sk480"), ("t800_lift_axle", "hauler_t800"),
    ("giant_bucket_870", "rock_bucket_870giant"), ("skid_steer", "medium_loader_compact"), ("dirtbike_fix", "dirtbike_crf450r"),
    ("komatsu_d355a_strong", "dozer_d355a"), ("hotrod_tractor", "tractor"), ("dtv_d8t_finish", "dozer_d8t"), ("dozer_d8t_live_screen", "dozer_d8t"),
    ("unlock_excavator", "excavator_h870"),
];
/// The picture file that shows what a mod is: its own preview, its machine's spawner picture, or a stand-in.
pub(super) fn picture_of(game: &std::path::Path, id: &str) -> Option<PathBuf> {
    let dir = game.join("mods").join(id);
    let own = dir.join("preview.png");
    if own.is_file() {
        return Some(own);
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("ui").join("spawner")).into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jpg"))).collect();
    v.sort();
    if id != "dt_tools" {
        if let Some(p) = v.into_iter().next() {
            return Some(p);
        }
    }
    let (_, pic) = STAND_IN.iter().find(|(m, _)| *m == id)?;
    Some(game.join("mods").join("dt_tools").join("ui").join("spawner").join(format!("{pic}.jpg"))).filter(|p| p.is_file())
}
/// A picture file (PNG or JPEG, at most 32 MB and 8192 pixels a side), no larger than `max`.
pub(super) fn picture(path: &std::path::Path, max: (u32, u32)) -> Option<egui::ColorImage> {
    if std::fs::metadata(path).ok()?.len() > 32 << 20 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(8192);
    lim.max_image_height = Some(8192);
    lim.max_alloc = Some(128 << 20);
    r.limits(lim);
    let img = r.decode().ok()?;
    let img = if img.width() > max.0 || img.height() > max.1 { img.thumbnail(max.0, max.1) } else { img };
    let rgb = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgb.width() as usize, rgb.height() as usize], rgb.as_raw()))
}

/// The mods that hold nothing for this game build: every file but the card, the picture and notes sits under builds/<another build>.
pub(super) fn made_for_another_build(game: &std::path::Path, mods: &[ModEntry], build: u64) -> std::collections::BTreeMap<String, u64> {
    mods.iter().filter_map(|m| {
        let files = crate::locked::walk_all(&game.join("mods").join(&m.id));
        newest_other_build(files.iter().map(|(r, _)| r.as_str()), build).map(|b| (m.id.clone(), b))
    }).collect()
}
fn newest_other_build<'a>(files: impl Iterator<Item = &'a str>, build: u64) -> Option<u64> {
    let mut newest = None;
    for r in files {
        let low = r.replace('\\', "/").to_ascii_lowercase();
        if low == "mod.toml" || low == "preview.png" || low.ends_with(".md") || (!low.contains('/') && low.ends_with(".txt")) {
            continue;
        }
        let b = low.strip_prefix("builds/")?.split('/').next()?.parse::<u64>().ok()?;
        if b == build {
            return None;
        }
        newest = newest.max(Some(b));
    }
    newest
}

/// The part of a texture that fills `size` without stretching.
pub(super) fn cover(tex: Vec2, size: Vec2) -> egui::Rect {
    let (ta, sa) = (tex.x / tex.y.max(1.0), size.x / size.y.max(1.0));
    let (w, h) = if ta > sa { (sa / ta, 1.0) } else { (1.0, ta / sa) };
    egui::Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::new(w, h))
}

struct Row {
    /// index in the load order
    i: usize,
    cat: Cat,
    title: String,
    trouble: bool,
    old_build: bool,
    pending: bool,
    fav: bool,
}
enum Act {
    Toggle(usize),
    /// from, to
    Move(usize, usize),
    Fav(String),
}

const ROW: f32 = 48.0;

impl App {
    fn poll_thumbs(&mut self, ctx: &egui::Context, game: &std::path::Path, ids: &[String]) {
        if self.shelf.thumb_for.as_deref() != Some(game) {
            self.shelf.thumb_for = Some(game.to_path_buf());
            self.shelf.thumbs.clear();
            self.previews.clear();
            let (tx, rx) = channel();
            let (g, ids, wake) = (game.to_path_buf(), ids.to_vec(), ctx.clone());
            std::thread::spawn(move || {
                for id in ids {
                    let img = picture_of(&g, &id).and_then(|p| picture(&p, (192, 108)));
                    if tx.send((id, img)).is_err() {
                        return;
                    }
                    wake.request_repaint();
                }
            });
            self.shelf.thumb_rx = Some(rx);
        }
        if let Some(rx) = &self.shelf.thumb_rx {
            loop {
                match rx.try_recv() {
                    Ok((id, img)) => {
                        let t = img.map(|x| ctx.load_texture(format!("thumb_{id}"), x, egui::TextureOptions::LINEAR));
                        self.shelf.thumbs.insert(id, t);
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        self.shelf.thumb_rx = None;
                        break;
                    }
                }
            }
        }
    }
    /// A picture run waits for the thumbnails.
    pub(super) fn thumbs_loading(&self) -> bool {
        self.page == Page::Library && self.shelf.thumb_rx.is_some()
    }

    pub(super) fn library(&mut self, ui: &mut egui::Ui) {
        let Some(game) = self.game.clone() else {
            empty(ui, "No game folder yet", "Pick your game on Start and its mods show up here.");
            return;
        };
        let Some(d) = &self.data else {
            empty(ui, "Reading your mods", "Checking the game's files first. This takes a few seconds.");
            return;
        };
        let mods = d.mods.clone();
        let native_here = d.native_here.clone();
        let old_build = d.old_build.clone();
        let home_mods = d.home_mods.clone();
        let workshop: Vec<_> = d.workshop.mods.iter().filter(|m| m.workshop_id.is_some()).cloned().collect();
        let loaded: Option<Vec<String>> = d.last.as_ref().map(|l| l.loaded.clone());
        let probs = self.problems();
        self.poll_thumbs(&ui.ctx().clone(), &game, &mods.iter().map(|m| m.id.clone()).collect::<Vec<_>>());

        let rows: Vec<Row> = mods.iter().enumerate().map(|(i, m)| Row {
            i,
            cat: category::of(&m.id, &m.card.name),
            title: category::title(&m.id, &m.card.name),
            trouble: probs.iter().any(|p| p.0 == m.id) || native_here.contains(&m.id) || matches!(m.locked, Some(Some(_))),
            old_build: old_build.contains_key(&m.id),
            pending: loaded.as_ref().is_some_and(|l| l.contains(&m.id) != m.on),
            fav: self.desk.favourite(&m.id),
        }).collect();
        let n_on = mods.iter().filter(|m| m.on).count();
        let n_wait = rows.iter().filter(|r| r.pending).count();
        let mut act: Option<Act> = None;

        // ---- the heading line: how many, what waits for a restart, and the whole-library actions
        ui.horizontal(|ui| {
            banner_title(ui, "Mod library");
            ui.add_space(4.0);
            ui.label(RichText::new(if mods.is_empty() && !workshop.is_empty() { format!("{} from Workshop", workshop.len()) } else { format!("{n_on} of {} on", mods.len()) }).size(15.0).color(MUTED));
            if n_wait > 0 && chip(ui, &format!("{n_wait} changed, restart the game to apply"), AMBER).interact(egui::Sense::click()).on_hover_text("Show the changed mods").clicked() {
                self.shelf.show = Show::Pending;
                self.shelf.cat = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("Manage", |ui| {
                    ui.set_min_width(220.0);
                    let mut set_all = None;
                    if ui.button("Switch all on").clicked() {
                        set_all = Some(true);
                    }
                    if ui.button("Switch all off").clicked() {
                        set_all = Some(false);
                    }
                    if let Some(on) = set_all {
                        self.save_rows(mods.iter().map(|m| (m.id.clone(), on)).collect());
                        ui.close_menu();
                    }
                    ui.separator();
                    // 1.4.1: friends online need the release's mods in one order ("game data differs")
                    if ui.button("Reset load order").on_hover_text("Puts the release's mods back in the release's own order (your own mods stay where they are). Friends playing together need the same order.").clicked() {
                        if let Some(r) = self.data.as_ref().map(|d| reset_release_order(&game, &d.state)) {
                            self.say(r);
                            self.reload_mods();
                        }
                        ui.close_menu();
                    }
                    if ui.button("Open mods folder").clicked() {
                        open_in_explorer(&game.join("mods"));
                        ui.close_menu();
                    }
                });
            });
        });
        ui.add_space(8.0);
        if mods.is_empty() && workshop.is_empty() && !home_mods.as_ref().is_some_and(|h| !h.1.is_empty()) {
            empty(ui, "No mods yet", "Use Set up mods on Start, or add your own there.");
            return;
        }

        // ---- find: search, state, sort
        let wide = ui.available_width() >= 900.0;
        ui.horizontal(|ui| {
            let w = if wide { 280.0 } else { 200.0 };
            let id = egui::Id::new("library_search");
            let r = ui.add(theme::line_edit(&mut self.search).id(id).hint_text("Search name, maker or folder").desired_width(w)
                .margin(egui::Margin { left: 30.0, right: 8.0, top: 7.0, bottom: 7.0 }));
            theme::icon(ui.painter(), egui::pos2(r.rect.left() - 14.0, r.rect.center().y), 16.0, Icon::Search, MUTED);
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                ui.memory_mut(|m| m.request_focus(id));
            }
            if !wide {
                let count = |c: Option<Cat>| rows.iter().filter(|r| c.is_none() || Some(r.cat) == c).count();
                egui::ComboBox::from_id_source("lib_cat").width(150.0).selected_text(self.shelf.cat.map_or("All categories", |c| c.name())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.shelf.cat, None, format!("All categories  {}", count(None)));
                    for c in category::ALL {
                        ui.selectable_value(&mut self.shelf.cat, Some(c), format!("{}  {}", c.name(), count(Some(c))));
                    }
                });
            }
            egui::ComboBox::from_id_source("lib_show").width(if wide { 170.0 } else { 110.0 }).selected_text(self.shelf.show.name()).show_ui(ui, |ui| {
                for s in Show::ALL {
                    ui.selectable_value(&mut self.shelf.show, s, s.name());
                }
            });
            egui::ComboBox::from_id_source("lib_sort").width(if wide { 130.0 } else { 100.0 }).selected_text(self.shelf.sort.name()).show_ui(ui, |ui| {
                for s in Sort::ALL {
                    ui.selectable_value(&mut self.shelf.sort, s, s.name());
                }
            }).response.on_hover_text("The order of this list only. The number on each row is its place in the load order.");
            let filtered = !self.search.is_empty() || self.shelf.show != Show::All || self.shelf.cat.is_some();
            if filtered && ui.button("Clear").clicked() {
                self.search.clear();
                self.shelf.show = Show::All;
                self.shelf.cat = None;
            }
        });
        ui.add_space(10.0);

        let needle = self.search.trim().to_lowercase();
        let hit = |r: &Row| {
            let m = &mods[r.i];
            needle.is_empty() || r.title.to_lowercase().contains(&needle) || m.id.contains(&needle) || m.card.name.to_lowercase().contains(&needle) || m.card.author.to_lowercase().contains(&needle)
        };
        let state_ok = |r: &Row, s: Show| match s {
            Show::All => true,
            Show::On => mods[r.i].on,
            Show::Off => !mods[r.i].on,
            Show::Problems => r.trouble || r.old_build,
            Show::Favourites => r.fav,
            Show::Pending => r.pending,
        };
        let mut list: Vec<&Row> = rows.iter().filter(|r| hit(r) && state_ok(r, self.shelf.show) && (self.shelf.cat.is_none() || Some(r.cat) == self.shelf.cat)).collect();
        match self.shelf.sort {
            Sort::Load => {}
            Sort::Name => list.sort_by_key(|r| r.title.to_lowercase()),
            Sort::Category => list.sort_by_key(|r| (r.cat, r.title.to_lowercase())),
            Sort::Size => list.sort_by_key(|r| std::cmp::Reverse(mods[r.i].bytes)),
        }
        // the picked one, or the first shown
        let shown = self.picked.as_ref().and_then(|p| mods.iter().position(|m| &m.id == p)).or(list.first().map(|r| r.i)).or(if mods.is_empty() { None } else { Some(0) });

        let full = ui.available_rect_before_wrap();
        let gap = 12.0;
        let shelf_w = if wide { 176.0 } else { 0.0 };
        let detail_w = (full.width() * 0.34).clamp(264.0, 420.0).max((full.width() * 0.24).min(620.0));
        let list_x = full.left() + if wide { shelf_w + gap } else { 0.0 };
        let detail = egui::Rect::from_min_max(egui::pos2(full.right() - detail_w, full.top()), full.max);
        let middle = egui::Rect::from_min_max(egui::pos2(list_x, full.top()), egui::pos2(detail.left() - gap, full.bottom()));

        // ---- the shelves
        if wide {
            let r = egui::Rect::from_min_size(full.min, Vec2::new(shelf_w, full.height()));
            ui.allocate_ui_at_rect(r, |ui| {
                egui::ScrollArea::vertical().id_source("shelves").auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let count = |c: Option<Cat>| rows.iter().filter(|r| hit(r) && state_ok(r, self.shelf.show) && (c.is_none() || Some(r.cat) == c)).count();
                    let all = std::iter::once(None).chain(category::ALL.into_iter().map(Some));
                    for c in all.collect::<Vec<_>>() {
                        if shelf_row(ui, c, count(c), self.shelf.cat == c).clicked() {
                            self.shelf.cat = c;
                        }
                    }
                });
            });
        }

        // ---- the register
        ui.painter().rect(middle, Rounding::same(theme::R_CARD), CARD, Stroke::new(1.0_f32, LINE));
        ui.allocate_ui_at_rect(middle.shrink(1.0), |ui| {
            ui.set_clip_rect(middle.shrink(1.0).intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().id_source("mods").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let w = ui.available_width();
                self.library_workshop(ui, &workshop, &needle, w, !mods.is_empty());
                if list.is_empty() && !mods.is_empty() {
                    ui.add_space(28.0);
                    ui.vertical_centered(|ui| {
                        ui.label(bold("Nothing matches", 17.0));
                        ui.label(RichText::new("Clear the search or pick another category.").color(MUTED));
                    });
                }
                let mut head: Option<Cat> = None;
                for r in &list {
                    if self.shelf.sort == Sort::Category && head != Some(r.cat) {
                        head = Some(r.cat);
                        let (h, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), egui::Sense::hover());
                        ui.painter().rect_filled(h, Rounding::ZERO, CARD_HI);
                        ui.painter().text(h.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, r.cat.name(), theme::font_b(14.0), INK);
                    }
                    let m = &mods[r.i];
                    let picked = shown == Some(r.i);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, ROW), egui::Sense::click());
                    if picked && self.shelf.seen.as_deref() != Some(m.id.as_str()) {
                        self.shelf.seen = Some(m.id.clone());
                        if !ui.clip_rect().contains_rect(rect) {
                            ui.scroll_to_rect(rect, Some(egui::Align::Center));
                        }
                    }
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    if resp.clicked() {
                        self.picked = Some(m.id.clone());
                        self.shelf.seen = Some(m.id.clone());
                    }
                    let thumb = self.shelf.thumbs.get(&m.id).cloned().flatten();
                    if let Some(a) = self.library_row(ui, rect, &resp, r, m, picked, thumb) {
                        act = Some(a);
                    }
                }
                self.library_home_mods(ui, home_mods.as_ref(), &needle, w);
                ui.add_space(8.0);
            });
        });

        // ---- the picked mod
        ui.painter().rect(detail, Rounding::same(theme::R_CARD), CARD, Stroke::new(1.0_f32, LINE));
        let mut inner = ui.child_ui(detail.shrink2(Vec2::new(16.0, 14.0)), egui::Layout::top_down(egui::Align::LEFT), None);
        inner.set_clip_rect(detail.shrink(1.0).intersect(ui.clip_rect()));
        if let Some(i) = shown {
            if let Some(a) = self.library_detail(&mut inner, &game, &mods, &rows[i], &probs, &native_here, old_build.get(&mods[i].id).copied()) {
                act = Some(a);
            }
        } else {
            let ui = &mut inner;
            ui.label(bold("Workshop vehicles", 19.0));
            ui.add(egui::Label::new("Dirt Town manages these. The load order here only applies to launcher mods.").wrap());
            ui.add_space(8.0);
            ui.add(egui::Label::new("Subscribe on Steam and wait for the download, then press Play. Use the game's Mods menu to switch them off or back on.").wrap());
            ui.add_space(8.0);
            if ui.button("Open Workshop").clicked() {
                self.workshop_filter.clear();
                self.workshop_issues = false;
                self.page = Page::Workshop;
            }
        }
        ui.allocate_rect(full, egui::Sense::hover());
        if let Some(a) = act {
            self.library_act(a, &mods);
        }
    }

    fn library_row(&mut self, ui: &mut egui::Ui, rect: egui::Rect, resp: &egui::Response, r: &Row, m: &ModEntry, picked: bool, thumb: Option<egui::TextureHandle>) -> Option<Act> {
        let mut act = None;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, picked, &r.title));
        let p = ui.painter();
        if picked {
            p.rect_filled(rect, Rounding::ZERO, TICKET);
            p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())), Rounding::ZERO, YELLOW);
        } else if resp.hovered() {
            p.rect_filled(rect, Rounding::ZERO, CARD_HI);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        p.line_segment([egui::pos2(rect.left(), rect.bottom()), egui::pos2(rect.right(), rect.bottom())], Stroke::new(1.0_f32, LINE));
        if resp.has_focus() {
            p.rect_stroke(rect.shrink(2.0), Rounding::same(2.0), Stroke::new(2.0_f32, Color32::from_rgb(0x1f, 0x6f, 0xb5)));
        }
        let cy = rect.center().y;
        // the unit number: its place in the load order
        p.text(egui::pos2(rect.left() + 38.0, cy), egui::Align2::RIGHT_CENTER, format!("{}", r.i + 1), theme::font_m(13.0), MUTED);
        // the picture, or the category's mark
        let t = egui::Rect::from_min_size(egui::pos2(rect.left() + 48.0, cy - 18.0), Vec2::new(64.0, 36.0));
        let tint = if m.on { Color32::WHITE } else { Color32::from_white_alpha(120) };
        match &thumb {
            Some(tex) => {
                p.image(tex.id(), t, cover(tex.size_vec2(), t.size()), tint);
                p.rect_stroke(t, Rounding::same(2.0), Stroke::new(1.0_f32, Color32::from_black_alpha(60)));
            }
            None => {
                p.rect_filled(t, Rounding::same(2.0), if m.on { BAR } else { Color32::from_rgb(0x8d, 0x86, 0x79) });
                theme::icon(p, t.center(), 22.0, r.cat.icon(), SIDE_TEXT);
            }
        }
        let x = t.right() + 12.0;
        // right to left: the switch, the star, what needs saying
        let sw = egui::Rect::from_center_size(egui::pos2(rect.right() - 32.0, cy), Vec2::new(36.0, 20.0));
        let star = egui::Rect::from_center_size(egui::pos2(sw.left() - 22.0, cy), Vec2::splat(26.0));
        let mut right = star.left() - 6.0;
        let p = ui.painter().clone();
        let mut note = |text: &str, col: Color32| {
            let g = p.layout_no_wrap(text.to_string(), theme::font(12.0), col);
            if right - g.size().x - 14.0 - x < 130.0 {
                // no room for words: a mark still says there is something, the detail says what
                let c = egui::pos2(right - 6.0, cy);
                p.circle_filled(c, 4.0, col);
                right -= 16.0;
                return;
            }
            let b = egui::Rect::from_min_size(egui::pos2(right - g.size().x - 12.0, cy - 10.0), Vec2::new(g.size().x + 12.0, 20.0));
            p.rect(b, Rounding::same(3.0), FIELD, Stroke::new(1.0_f32, col));
            p.galley(b.center() - g.size() / 2.0, g, col);
            right = b.left() - 6.0;
        };
        if r.trouble {
            note("Problem", RED);
        }
        if r.old_build {
            note("Old build", AMBER);
        }
        if r.pending {
            note(if m.on { "On after restart" } else { "Off after restart" }, AMBER);
        }
        let w = right - x - 6.0;
        theme::text_cut(&p, egui::pos2(x, cy - 9.0), egui::Align2::LEFT_CENTER, &r.title, theme::font_b(15.0), if m.on { INK } else { MUTED }, w);
        let mut meta = r.cat.name().to_string();
        if !m.card.version.is_empty() {
            meta.push_str(&format!("  \u{00b7}  {}", m.card.version));
        }
        meta.push_str(&format!("  \u{00b7}  {}", mb(m.bytes)));
        theme::text_cut(&p, egui::pos2(x, cy + 10.0), egui::Align2::LEFT_CENTER, &meta, theme::font(12.5), MUTED, w);

        // the star shows once set, or while the row is in hand
        let sr = ui.interact(star, resp.id.with("star"), egui::Sense::click());
        sr.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, r.fav, "Favourite"));
        if r.fav || picked || resp.hovered() || sr.hovered() || sr.has_focus() {
            theme::icon(ui.painter(), star.center(), 18.0, if r.fav { Icon::StarOn } else { Icon::Star }, if r.fav || sr.hovered() { INK } else { MUTED });
        }
        if sr.has_focus() {
            theme::focus_ring(ui, star);
        }
        if sr.on_hover_text(if r.fav { "Remove from favourites" } else { "Add to favourites" }).clicked() {
            act = Some(Act::Fav(m.id.clone()));
        }
        if theme::switch(ui, sw, resp.id.with("on"), m.on, &format!("{} on", r.title)).clicked() {
            act = Some(Act::Toggle(r.i));
        }
        act
    }

    fn library_detail(&mut self, ui: &mut egui::Ui, game: &PathBuf, mods: &[ModEntry], r: &Row, probs: &[(String, String)], native_here: &[String], old_build: Option<u64>) -> Option<Act> {
        let m = &mods[r.i];
        let mut act = None;
        let ctx = ui.ctx().clone();
        let tex = self.previews.entry(m.id.clone()).or_insert_with(|| {
            picture_of(game, &m.id).and_then(|p| picture(&p, (1280, 720))).map(|img| ctx.load_texture(format!("preview_{}", m.id), img, egui::TextureOptions::LINEAR))
        }).clone();
        let meshes = self.meshes.entry(m.id.clone()).or_insert_with(|| crate::spawns::mod_meshes(game, &m.id)).clone();
        if self.mesh_pick.0 != m.id {
            self.mesh_pick = (m.id.clone(), 0);
            self.photo = false;
        }
        egui::ScrollArea::vertical().id_source(("detail", &m.id)).auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width() - 4.0;
            // a mesh the viewer cannot read (a newer format) falls back to the photo when there is one
            let unreadable = tex.is_some() && self.model_key.starts_with(&format!("mod:{}:", m.id)) && matches!(self.model, Some(Err(_)));
            let show_3d = !meshes.is_empty() && !(self.photo && tex.is_some()) && !unreadable;
            let h = (w * 0.68).clamp(170.0, 360.0);
            if show_3d {
                let i = self.mesh_pick.1.min(meshes.len() - 1);
                let (name, path, look) = meshes[i].clone();
                let key = format!("mod:{}:{name}", m.id);
                self.want_model(key, move |k| {
                    let b = crate::locked::read(&path).map_err(|x| format!("{name}: {x}"))?;
                    crate::viewer::parse(&b, paint_of(look), k)
                });
                self.view_box(ui, Vec2::new(w, h));
            } else {
                let size = if let Some(t) = &tex { Vec2::new(w, (w * t.size()[1] as f32 / t.size()[0].max(1) as f32).min(h)) } else { Vec2::new(w, 96.0) };
                let (b, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                match &tex {
                    Some(t) => {
                        ui.painter().image(t.id(), b, cover(t.size_vec2(), b.size()), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(b, Rounding::same(theme::R_CTL), BAR);
                        theme::icon(ui.painter(), b.center(), 44.0, r.cat.icon(), SIDE_MUTED);
                    }
                }
            }
            if !meshes.is_empty() && (tex.is_some() || meshes.len() > 1) && !unreadable {
                ui.horizontal_wrapped(|ui| {
                    if tex.is_some() {
                        if ui.selectable_label(show_3d, "3D view").clicked() {
                            self.photo = false;
                        }
                        if ui.selectable_label(!show_3d, "Photo").clicked() {
                            self.photo = true;
                        }
                    }
                    if show_3d && meshes.len() > 1 {
                        let label = |n: &str| n.trim_end_matches(".mesh").replace('_', " ");
                        let i = self.mesh_pick.1.min(meshes.len() - 1);
                        egui::ComboBox::from_id_source("mesh").width((ui.available_width() - 12.0).clamp(90.0, 170.0)).selected_text(label(&meshes[i].0)).show_ui(ui, |ui| {
                            for (k, (n, _, _)) in meshes.iter().enumerate() {
                                if ui.selectable_label(k == i, label(n)).clicked() {
                                    self.mesh_pick.1 = k;
                                }
                            }
                        });
                    }
                });
            }
            ui.add_space(8.0);
            ui.add(egui::Label::new(bold(&r.title, 21.0)).wrap());
            let mut by = r.cat.name().to_string();
            if !m.card.author.is_empty() {
                by.push_str(&format!("  \u{00b7}  {}", m.card.author));
            }
            if !m.card.version.is_empty() {
                by.push_str(&format!("  \u{00b7}  version {}", m.card.version));
            }
            ui.add(egui::Label::new(RichText::new(by).size(13.5).color(MUTED)).wrap());
            ui.add_space(8.0);
            // no build notes (2026-12-06, the user: "get rid of all this"); a real description stays
            let note = { let l = m.card.description.to_ascii_lowercase(); l.contains("tools/") || l.contains(".py") || l.starts_with("full port") || l.contains("2026-") };
            if !m.card.description.is_empty() && !note {
                ui.add(egui::Label::new(RichText::new(&m.card.description).size(14.5)).wrap());
                ui.add_space(8.0);
            }
            for p in probs.iter().filter(|p| p.0 == m.id) {
                notice(ui, RED, &p.1);
            }
            if let Some(b) = old_build {
                notice(ui, AMBER, &format!("Made for game build {b}. It changes nothing on the build you have now, on or off."));
            }
            if native_here.contains(&m.id) {
                notice(ui, AMBER, "A game mod (format 2). This build loads those only from your game data folder. Fix my install moves it there after asking.");
            }
            if let Some(Some(why)) = &m.locked {
                notice(ui, RED, &format!("Needs the official launcher. {why}"));
            }
            if r.pending {
                notice(ui, AMBER, if m.on { "On from the game's next start." } else { "Off from the game's next start." });
            }
            // ---- the load order: the lower mod wins a file two of them carry
            ui.horizontal(|ui| {
                let (lr, _) = ui.allocate_exact_size(Vec2::new(if ui.available_width() < 290.0 { 70.0 } else { 96.0 }, 30.0), egui::Sense::hover());
                ui.painter().text(lr.left_center(), egui::Align2::LEFT_CENTER, "Load order", theme::font(13.0), MUTED);
                let mut at = match &self.shelf.place { Some((id, n)) if *id == m.id => *n, _ => r.i + 1 };
                let dv = ui.add(egui::DragValue::new(&mut at).range(1..=mods.len()).speed(0.25)).on_hover_text("Drag, or click and type a position. When two mods carry the same file, the higher number wins.");
                if dv.changed() {
                    self.shelf.place = Some((m.id.clone(), at));
                }
                if (dv.lost_focus() || dv.drag_stopped()) && at != r.i + 1 {
                    act = Some(Act::Move(r.i, at - 1));
                }
                if dv.lost_focus() || dv.drag_stopped() {
                    self.shelf.place = None;
                }
                if ui.available_width() > 120.0 {
                    ui.label(RichText::new(format!("of {}", mods.len())).size(13.0).color(MUTED));
                }
                if theme::icon_button(ui, Icon::Up, "Load earlier", r.i > 0).clicked() {
                    act = Some(Act::Move(r.i, r.i - 1));
                }
                if theme::icon_button(ui, Icon::Down, "Load later", r.i + 1 < mods.len()).clicked() {
                    act = Some(Act::Move(r.i, r.i + 1));
                }
            });
            ui.add_space(2.0);
            fact(ui, "Folder", &format!("mods\\{}", m.id), INK);
            fact(ui, "Size", &format!("{} in {} files", mb(m.bytes), m.files), INK);
            if !m.card.depends.is_empty() {
                fact(ui, "Needs", &m.card.depends.join(", "), INK);
            }
            if !m.card.conflicts.is_empty() {
                fact(ui, "Conflicts with", &m.card.conflicts.join(", "), INK);
            }
            if matches!(m.locked, Some(None)) {
                fact(ui, "Protection", "Encrypted so it can't be re-uploaded. Works normally.", INK);
            }
            // where a mod's models came from is credited in CREDITS.md on GitHub, not shown here
            if m.game_files {
                fact(ui, "Sharing", "Built from another game's own files: left out of share packs.", RED);
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("Open folder").clicked() {
                    open_in_explorer(&game.join("mods").join(&m.id));
                }
                if ui.button(RichText::new("Remove...").color(RED)).clicked() {
                    self.confirm = Confirm::RemoveMod(m.id.clone());
                }
            });
            if m.id == "outfit" || m.id == "dt_tools" {
                ui.add_space(8.0);
                self.wardrobe_switch(ui);
            }
        });
        act
    }

    /// Subscriptions are game-managed. Keep them out of the loader's ordering, enable-all and uninstall actions.
    fn library_workshop(&mut self, ui: &mut egui::Ui, workshop: &[crate::workshop::Mod], needle: &str, w: f32, mods_follow: bool) {
        if self.shelf.cat.is_some() || self.shelf.show != Show::All || !workshop.iter().any(|m| m.matches(needle)) {
            return;
        }
        egui::Frame::none().inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                theme::label_small(ui, "Steam Workshop");
                if ui.small_button("Details").clicked() {
                    self.workshop_filter = self.search.clone();
                    self.workshop_issues = false;
                    self.page = Page::Workshop;
                }
            });
            for m in workshop.iter().filter(|m| m.matches(needle)) {
                ui.horizontal_wrapped(|ui| {
                    let (status, col) = workshop_status(m);
                    chip(ui, status, col);
                    let title = m.vehicle_names.first().unwrap_or(&m.name);
                    if ui.link(RichText::new(title).color(INK)).on_hover_text(&m.name).clicked() {
                        self.workshop_filter = m.workshop_id.map(|id| id.to_string()).unwrap_or_default();
                        self.workshop_issues = false;
                        self.page = Page::Workshop;
                    }
                });
            }
        });
        if mods_follow {
            let (h, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), egui::Sense::hover());
            ui.painter().rect_filled(h, Rounding::ZERO, CARD_HI);
            ui.painter().text(h.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, "Launcher mods", theme::font_b(14.0), INK);
        }
    }

    /// The game's own mods in the data home (1.5.18): the game loads them itself, so they are shown read only, with no
    /// switch and no place in the load order.
    fn library_home_mods(&mut self, ui: &mut egui::Ui, home_mods: Option<&(PathBuf, Vec<GameMod>)>, needle: &str, w: f32) {
        let Some((home, gm)) = home_mods.filter(|h| !h.1.is_empty()) else { return };
        if self.shelf.cat.is_some() || self.shelf.show != Show::All {
            return;
        }
        egui::Frame::none().inner_margin(egui::Margin::symmetric(12.0, 12.0)).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                theme::label_small(ui, "Game mods in your game data folder");
                if ui.small_button("Open folder").clicked() {
                    open_in_explorer(&home.join("mods"));
                }
            });
            ui.add(egui::Label::new(RichText::new("The game loads these itself. On supported Workshop builds, joining downloads the host's game mods for that session. All players still need matching launcher tools.").size(13.0).color(MUTED)).wrap());
            for g in gm.iter().filter(|g| needle.is_empty() || g.name.to_lowercase().contains(needle) || g.id.contains(needle)) {
                let (rect, r) = ui.allocate_exact_size(Vec2::new(w - 24.0, 28.0), egui::Sense::hover());
                let p = ui.painter();
                p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0_f32, LINE));
                theme::text_cut(p, rect.left_center(), egui::Align2::LEFT_CENTER, &g.name, theme::font_b(14.5), INK, rect.width() - 110.0);
                p.text(rect.right_center(), egui::Align2::RIGHT_CENTER, format!("{}  \u{00b7}  {}", g.version, mb(g.bytes)), theme::font(12.5), MUTED);
                r.on_hover_text(format!("<your number>\\mods\\{}, {} files, {}", g.id, g.files, mb(g.bytes)));
            }
        });
    }

    fn library_act(&mut self, a: Act, mods: &[ModEntry]) {
        let mut rows: Vec<(String, bool)> = mods.iter().map(|m| (m.id.clone(), m.on)).collect();
        let i = match a {
            Act::Fav(id) => {
                let r = self.desk.flip_favourite(&id);
                if r.is_err() {
                    self.say(r);
                }
                return;
            }
            Act::Move(from, to) => {
                let to = to.min(rows.len() - 1);
                let r = rows.remove(from);
                self.picked = Some(r.0.clone());
                self.shelf.seen = None;
                rows.insert(to, r);
                self.save_rows(rows);
                return;
            }
            Act::Toggle(i) => i,
        };
        rows[i].1 = !rows[i].1;
        let id = rows[i].0.clone();
        self.picked = Some(id.clone());
        self.shelf.seen = Some(id.clone());
        // a mod's needs (1.3.7, deps.rs): switching one on switches on what its machines draw from; switching off
        // what an enabled mod needs asks first
        let deps = self.data.as_ref().map(|d| d.deps.clone()).unwrap_or_default();
        if !rows[i].1 {
            let left = crate::deps::needing(&id, &rows, &deps);
            if !left.is_empty() {
                self.confirm = Confirm::TurnOff(id, left);
                return;
            }
        }
        let added = crate::deps::turn_on_needs(&mut rows, &deps, mods, &id);
        self.save_rows(rows);
        if !added.is_empty() {
            let names: Vec<String> = added.iter().map(|a| mods.iter().find(|m| &m.id == a).map(|m| m.card.name.clone()).unwrap_or_else(|| a.clone())).collect();
            self.toast = (format!("Also switched on: {} (the machines of a mod you switched on draw their models from it).", names.join(", ")), false);
        }
    }
}

/// One shelf: icon, name, how many.
fn shelf_row(ui: &mut egui::Ui, c: Option<Cat>, n: usize, on: bool) -> egui::Response {
    let name = c.map_or("All mods", |c| c.name());
    let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 2.0, 34.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
    let p = ui.painter();
    let (bg, fg, dim) = if on { (BAR, SIDE_TEXT, SIDE_MUTED) } else if r.hovered() { (CARD, INK, MUTED) } else { (Color32::TRANSPARENT, if n == 0 { MUTED } else { INK }, MUTED) };
    p.rect_filled(rect, Rounding::same(theme::R_CTL), bg);
    theme::icon(p, egui::pos2(rect.left() + 20.0, rect.center().y), 20.0, c.map_or(Icon::Mods, |c| c.icon()), if on { YELLOW } else { fg });
    p.text(egui::pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, name, theme::font_b(14.0), fg);
    p.text(egui::pos2(rect.right() - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, n.to_string(), theme::font_m(13.0), dim);
    if r.has_focus() {
        p.rect_stroke(rect.shrink(1.0), Rounding::same(theme::R_CTL), Stroke::new(2.0_f32, Color32::from_rgb(0x1f, 0x6f, 0xb5)));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Something to know about, in its colour's edge.
pub(super) fn notice(ui: &mut egui::Ui, col: Color32, text: &str) {
    let r = egui::Frame::none().fill(FIELD).inner_margin(egui::Margin { left: 12.0, right: 10.0, top: 7.0, bottom: 7.0 }).rounding(Rounding::same(3.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(egui::Label::new(RichText::new(text).size(13.5).color(INK)).wrap());
    }).response.rect;
    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), Rounding::ZERO, col);
    ui.add_space(6.0);
}

fn empty(ui: &mut egui::Ui, head: &str, text: &str) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(bold(head, 20.0));
        ui.add(egui::Label::new(RichText::new(text).color(MUTED)).wrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wide_picture_is_cut_at_the_sides_only() {
        let r = cover(Vec2::new(1600.0, 900.0), Vec2::new(64.0, 48.0));
        assert!((r.height() - 1.0).abs() < 1e-5 && r.width() < 1.0);
        let r = cover(Vec2::new(300.0, 900.0), Vec2::new(64.0, 48.0));
        assert!((r.width() - 1.0).abs() < 1e-5 && r.height() < 1.0);
    }
    #[test]
    fn a_mod_for_another_build_is_told_apart() {
        let f = |v: &[&str]| newest_other_build(v.iter().copied(), 27535554);
        assert_eq!(f(&["mod.toml", "preview.png", "LICENSE.txt", "builds/27366926/avatar/hair.png", "builds/27212622/a.toml"]), Some(27366926));
        assert_eq!(f(&["mod.toml", "builds/27366926/a.toml", "builds/27535554/a.toml"]), None);
        assert_eq!(f(&["mod.toml", "builds/27366926/a.toml", "machines/a.mesh"]), None);
        assert_eq!(f(&["mod.toml", "clips.txt"]), None);
    }
    #[test]
    fn a_missing_or_broken_picture_is_no_picture() {
        let d = tempfile::tempdir().unwrap();
        assert!(picture_of(d.path(), "x").is_none());
        let p = d.path().join("mods/x");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("preview.png"), b"not a picture").unwrap();
        assert!(picture(&picture_of(d.path(), "x").unwrap(), (64, 64)).is_none());
    }
}
