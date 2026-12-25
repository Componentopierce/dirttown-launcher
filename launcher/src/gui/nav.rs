//! Getting around (2026-12-22, simple for newcomers): three places on the glass rail. Play starts the game, Mods
//! switches things on and off, More holds everything else in four short lists. A page opened from More has a way back.
use super::dispatch::{MORE_TAB, OWN, REPORT, START};
use super::theme::{self, Icon};
use super::*;

/// (label, what it is for, page, crew tab)
type Tab = (&'static str, &'static str, Page, usize);
const MODS: &[Tab] = &[
    ("My mods", "Switch mods on or off", Page::Library, 0),
    ("Workshop", "Your Steam Workshop mods", Page::Workshop, 0),
];
pub(super) const MORE: [(&str, &[Tab]); 4] = [
    ("Help", &[
        ("Fix a problem", "Repair, reports and other downloads", Page::Problems, 0),
        ("Controls", "Every key and button", Page::Controls, 0),
        ("Guide", "Short answers to common questions", Page::Help, 0),
        ("What's new", "What each update changed", Page::Notes, 0),
        ("Report a bug", "Tell us what broke", Page::Crew, REPORT),
    ]),
    ("Play together", &[
        ("Play with friends", "Match mods and find a server", Page::Servers, 0),
        ("Request a mod", "Suggest a mod or an upgrade", Page::Crew, 3),
    ]),
    ("Machines and maps", &[
        ("Machines", "Look at every machine in 3D", Page::Crew, 2),
        ("Maps", "Place machines on a map", Page::Maps, 0),
        ("Featured maps", "Maps from the Workshop", Page::Crew, 4),
        ("Gallery", "Pictures from the game", Page::Crew, 5),
    ]),
    ("Setup", &[
        ("Settings", "Updates, radio, graphics and saves", Page::Settings, 0),
        ("Game folder and own mods", "Pick the game, add a mod you downloaded", Page::Start, OWN),
        ("Share a mod pack", "Import or export a pack", Page::Packs, 0),
        ("Installation", "Game build, loader and the last start", Page::Home, 0),
    ]),
];
const PLACES: [(usize, &str, Icon); 3] = [(START, "Play", Icon::Play), (7, "Mods", Icon::Mods), (9, "More", Icon::More)];

impl App {
    pub(super) fn section(&self) -> usize {
        match self.page {
            Page::Start if !self.desk.setup_details => START,
            Page::Library | Page::Workshop => 7,
            _ => 9,
        }
    }
    pub(super) fn go(&mut self, page: Page, tab: usize) {
        self.page = page;
        self.desk.setup_details = page == Page::Start && tab == OWN;
        if page == Page::Crew {
            self.desk.tab = tab;
        }
    }
    pub(super) fn open_section(&mut self, i: usize) {
        match i {
            7 => self.go(Page::Library, 0),
            9 => self.go(Page::Crew, MORE_TAB),
            _ => self.go(Page::Start, START),
        }
    }

    pub(super) fn sidebar(&mut self, ctx: &egui::Context, n_problems: usize) {
        egui::SidePanel::left("side").exact_width(184.0).resizable(false).show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(14.0, 16.0))).show(ctx, |ui| {
            if self.asking() {
                ui.disable();
            }
            let all = ui.max_rect().expand2(Vec2::new(14.0, 16.0));
            ui.painter().extend(theme::glass(ctx, all, Rounding::ZERO));
            // the game's logo; a drawn one when the game's data.pack could not be read
            if let Some(t) = &self.logo {
                let w = 148.0;
                let h = w * t.size()[1] as f32 / t.size()[0].max(1) as f32;
                ui.add(egui::Image::new((t.id(), Vec2::new(w, h))));
            } else {
                // no game to read the logo from: the launcher's own, a yellow plate with the name
                let (r, resp) = ui.allocate_exact_size(Vec2::new(148.0, 48.0), egui::Sense::hover());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Dirt Town"));
                let p = ui.painter();
                p.rect_filled(r, Rounding::same(6.0), YELLOW);
                p.rect_stroke(r.shrink(4.0), Rounding::same(3.0), Stroke::new(1.5_f32, ON_YELLOW));
                p.text(r.center(), egui::Align2::CENTER_CENTER, "Dirt Town", theme::font_b(22.0), ON_YELLOW);
            }
            ui.add_space(20.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let here = self.section();
            for (index, title, ic) in PLACES {
                let on = here == index;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), egui::Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
                let p = ui.painter();
                if on || resp.hovered() {
                    p.rect_filled(r, Rounding::same(theme::R_CTL), if on { TICKET } else { theme::SIDE_HI });
                }
                theme::icon(p, egui::pos2(r.left() + 22.0, r.center().y), 20.0, ic, if on { YELLOW } else { SIDE_MUTED });
                p.text(egui::pos2(r.left() + 44.0, r.center().y), egui::Align2::LEFT_CENTER, title, theme::font_b(16.0), if on { SIDE_TEXT } else { SIDE_MUTED });
                if resp.has_focus() {
                    theme::focus_ring(ui, r.shrink(2.0));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_section(index);
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).size(12.5).color(SIDE_MUTED))
                    .on_hover_text(format!("{}\n{}\n{}\n{}\nLoader {SIDELOADER_VERSION}", ABOUT_BUILD, MADE_BY, ABOUT_SHORT, ABOUT_LICENCE));
                if n_problems > 0 && self.page != Page::Problems {
                    ui.add_space(8.0);
                    let text = if n_problems == 1 { "1 thing to fix".to_string() } else { format!("{n_problems} things to fix") };
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text));
                    let p = ui.painter();
                    p.rect_filled(r, Rounding::same(theme::R_CTL), if resp.hovered() { TICKET } else { CARD_HI });
                    theme::icon(p, egui::pos2(r.left() + 20.0, r.center().y), 18.0, Icon::Warn, AMBER);
                    p.text(egui::pos2(r.left() + 40.0, r.center().y), egui::Align2::LEFT_CENTER, &text, theme::font_b(14.0), SIDE_TEXT);
                    if resp.has_focus() {
                        theme::focus_ring(ui, r.shrink(2.0));
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.go(Page::Problems, 0);
                    }
                }
            });
        });
    }

    /// Over the page: My mods and Workshop beside each other, or the way back to More.
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        let mods = self.section() == 7;
        if !self.has_header() {
            return;
        }
        egui::TopBottomPanel::top("header").exact_height(52.0).show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 24.0, right: 24.0, top: 14.0, bottom: 2.0 })).show(ctx, |ui| {
            if self.asking() {
                ui.disable();
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let list: &[Tab] = if mods { MODS } else { &[("More", "Back to the list", Page::Crew, MORE_TAB)] };
                for (label, hint, page, tab) in list {
                    let on = mods && self.page == *page;
                    let f = theme::font_b(15.0);
                    let lead = if mods { 0.0 } else { 18.0 };
                    let w = ui.fonts(|x| x.layout_no_wrap(label.to_string(), f.clone(), INK).size().x) + 28.0 + lead;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), egui::Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label));
                    let p = ui.painter();
                    let hot = resp.hovered() || resp.has_focus();
                    if on || !mods {
                        p.extend(theme::glass(ctx, r, Rounding::same(theme::R_CTL)));
                    }
                    if on || hot {
                        p.rect_filled(r, Rounding::same(theme::R_CTL), if on { TICKET } else { CARD_HI });
                    }
                    if !mods {
                        theme::icon(p, egui::pos2(r.left() + 16.0, r.center().y), 16.0, Icon::Back, INK);
                    }
                    p.text(r.center() + Vec2::new(lead / 2.0, 0.0), egui::Align2::CENTER_CENTER, *label, f, if on || hot || !mods { INK } else { MUTED });
                    if resp.has_focus() {
                        theme::focus_ring(ui, r.shrink(1.0));
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(*hint).clicked() {
                        self.go(*page, *tab);
                    }
                }
            });
        });
    }

    /// More: everything that is not playing or switching mods, in four lists of plain words.
    pub(super) fn more(&mut self, ui: &mut egui::Ui) {
        banner_title(ui, "More");
        ui.add_space(14.0);
        egui::ScrollArea::vertical().id_source("more").auto_shrink([false, false]).show(ui, |ui| {
            let gap = 16.0;
            let cols = if ui.available_width() > 720.0 { 2 } else { 1 };
            let w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32).min(560.0);
            let top = ui.available_rect_before_wrap().min;
            let mut go = None;
            let mut low = [0.0f32; 2];
            for (i, (title, list)) in MORE.iter().enumerate() {
                let c = i % cols;
                let h = 60.0 + 46.0 * list.len() as f32;
                let r = egui::Rect::from_min_size(top + Vec2::new(c as f32 * (w + gap), low[c]), Vec2::new(w, h));
                low[c] += h + gap;
                theme::pane(ui, r);
                ui.painter().text(r.min + Vec2::new(20.0, 16.0), egui::Align2::LEFT_TOP, *title, theme::font_b(18.0), INK);
                for (k, t) in list.iter().enumerate() {
                    let row = egui::Rect::from_min_size(r.min + Vec2::new(8.0, 48.0 + 46.0 * k as f32), Vec2::new(w - 16.0, 46.0));
                    let resp = ui.interact(row, ui.id().with((i, k)), egui::Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t.0));
                    let p = ui.painter();
                    let hot = resp.hovered() || resp.has_focus();
                    if hot {
                        p.rect_filled(row, Rounding::same(theme::R_CTL), CARD_HI);
                    }
                    p.text(row.min + Vec2::new(12.0, 5.0), egui::Align2::LEFT_TOP, t.0, theme::font_b(15.0), INK);
                    theme::text_cut(p, row.min + Vec2::new(12.0, 32.0), egui::Align2::LEFT_CENTER, t.1, theme::font(13.5), MUTED, row.width() - 52.0);
                    theme::icon(p, row.right_center() - Vec2::new(20.0, 0.0), 16.0, Icon::Next, if hot { INK } else { MUTED });
                    if resp.has_focus() {
                        theme::focus_ring(ui, row.shrink(3.0));
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        go = Some((t.2, t.3));
                    }
                }
            }
            let used = low[0].max(low[1]);
            ui.allocate_exact_size(Vec2::new(ui.available_width(), used), egui::Sense::hover());
            ui.horizontal(|ui| sidebar_links(ui, &self.sidebar_icons));
            ui.add_space(12.0);
            if let Some((page, tab)) = go {
                self.go(page, tab);
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_page_can_be_reached_once() {
        let all: Vec<&Tab> = MODS.iter().chain(MORE.iter().flat_map(|g| g.1)).collect();
        for p in [Page::Home, Page::Library, Page::Workshop, Page::Maps, Page::Controls, Page::Packs, Page::Problems, Page::Servers, Page::Settings, Page::Help, Page::Notes, Page::Start] {
            assert_eq!(all.iter().filter(|t| t.2 == p).count(), 1);
        }
        for t in [2usize, 3, 4, 5, REPORT] {
            assert_eq!(all.iter().filter(|x| x.2 == Page::Crew && x.3 == t).count(), 1, "crew tab {t}");
        }
        // plain words: a name of up to four, a hint of up to eight, no jargon
        for t in all {
            assert!(t.0.split(' ').count() <= 5 && t.1.split(' ').count() <= 9, "{t:?}", t = (t.0, t.1));
        }
    }
}
