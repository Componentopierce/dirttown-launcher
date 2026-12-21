//! Getting around (visual overhaul, 2026-12-21): five places on the dark rail, and the pages of the chosen one as
//! tabs across the header, so every page is two clicks away and says where it is.
use super::dispatch::{REPORT, START};
use super::theme::{self, Icon};
use super::*;

/// (label, what it is for, page, crew tab)
type Tab = (&'static str, &'static str, Page, usize);
const MODS: &[Tab] = &[
    ("Library", "Switch mods on or off and change their order", Page::Library, 0),
    ("Workshop", "Review subscriptions and compatibility", Page::Workshop, 0),
    ("Packs", "Import or export a pack", Page::Packs, 0),
    ("Installation", "The loader, game files and the last start", Page::Home, 0),
];
const GARAGE: &[Tab] = &[
    ("Equipment", "Browse machines and build a fleet", Page::Crew, 2),
    ("Maps", "Preview and place equipment", Page::Maps, 0),
    ("Featured maps", "Explore Workshop maps and suggest improvements", Page::Crew, 4),
];
const CREW: &[Tab] = &[
    ("Overview", "The crew and what you can ask of it", Page::Crew, 0),
    ("Work orders", "Request a new mod or suggest an upgrade", Page::Crew, 3),
    ("Report a bug", "Tell us what broke and how to reproduce it", Page::Crew, REPORT),
    ("Crew setups", "Save mods or match a friend's setup", Page::Crew, 1),
];
const MORE: &[Tab] = &[
    ("Settings", "Updates, saves and preferences", Page::Settings, 0),
    ("Controls", "Keyboard and controller guides", Page::Controls, 0),
    ("Servers", "Browse local and dedicated servers", Page::Servers, 0),
    ("Problems", "Repair and compare installations", Page::Problems, 0),
    ("Gallery", "Gameplay and your screenshots", Page::Crew, 5),
    ("Support", "Reports, downloads and dependencies", Page::Crew, 6),
    ("Help", "Read the launcher guide", Page::Help, 0),
    ("Release notes", "See what changed", Page::Notes, 0),
];
fn tabs(section: usize) -> &'static [Tab] {
    match section {
        7 => MODS,
        8 => GARAGE,
        0 => CREW,
        9 => MORE,
        _ => &[],
    }
}

impl App {
    pub(super) fn section(&self) -> usize {
        match self.page {
            Page::Start => START,
            Page::Home | Page::Library | Page::Packs | Page::Workshop => 7,
            Page::Maps => 8,
            Page::Crew => match self.desk.tab {
                2 | 4 | 8 => 8,
                5 | 6 | 9 => 9,
                7 => 7,
                _ => 0,
            },
            _ => 9,
        }
    }
    pub(super) fn open_section(&mut self, i: usize) {
        match tabs(i).first() {
            Some((_, _, page, tab)) => {
                self.page = *page;
                self.desk.tab = *tab;
            }
            None => {
                self.page = Page::Start;
                self.desk.setup_details = false;
            }
        }
    }

    pub(super) fn sidebar(&mut self, ctx: &egui::Context, n_problems: usize) {
        egui::SidePanel::left("side").exact_width(196.0).resizable(false).show_separator_line(false)
            .frame(egui::Frame::none().fill(SIDE).inner_margin(egui::Margin::symmetric(12.0, 14.0))).show(ctx, |ui| {
            // the game's logo; a drawn yellow banner when the game's data.pack could not be read
            if let Some(t) = &self.logo {
                let w = 172.0;
                let h = w * t.size()[1] as f32 / t.size()[0].max(1) as f32;
                ui.add(egui::Image::new((t.id(), Vec2::new(w, h))));
            } else {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(172.0, 44.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, Rounding::same(theme::R_CTL), YELLOW);
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Dirt Town", theme::font_b(26.0), INK);
            }
            ui.add_space(16.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            let here = self.section();
            for (index, title, ic) in [(START, "Start", Icon::Play), (7, "Mods", Icon::Mods), (8, "Garage", Icon::Garage), (0, "Crew HQ", Icon::Crew), (9, "More", Icon::More)] {
                let on = here == index;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), egui::Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, title));
                let p = ui.painter();
                if on {
                    p.rect_filled(r, Rounding::same(theme::R_CTL), YELLOW);
                } else if resp.hovered() {
                    p.rect_filled(r, Rounding::same(theme::R_CTL), theme::SIDE_HI);
                }
                let col = if on { INK } else { SIDE_TEXT };
                theme::icon(p, egui::pos2(r.left() + 22.0, r.center().y), 20.0, ic, if on { INK } else { SIDE_MUTED });
                p.text(egui::pos2(r.left() + 42.0, r.center().y), egui::Align2::LEFT_CENTER, title, theme::font_b(16.0), col);
                if resp.has_focus() {
                    p.rect_stroke(r.shrink(1.0), Rounding::same(theme::R_CTL), Stroke::new(2.0_f32, SIDE_TEXT));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_section(index);
                }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(RichText::new(format!("Launcher {}", env!("CARGO_PKG_VERSION"))).size(12.5).color(SIDE_MUTED))
                    .on_hover_text(format!("{}\n{}\n{}\n{}\nLoader {SIDELOADER_VERSION}", ABOUT_BUILD, MADE_BY, ABOUT_SHORT, ABOUT_LICENCE));
                ui.add_space(4.0);
                if ui.available_height() > 28.0 {
                    ui.horizontal(|ui| sidebar_links(ui, &self.sidebar_icons));
                }
                if n_problems > 0 && ui.available_height() > 44.0 {
                    ui.add_space(8.0);
                    let text = if n_problems == 1 { "1 thing to check".to_string() } else { format!("{n_problems} things to check") };
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), egui::Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text));
                    let p = ui.painter();
                    p.rect(r, Rounding::same(theme::R_CTL), if resp.hovered() { theme::SIDE_HI } else { BAR }, Stroke::new(1.0_f32, if resp.has_focus() { SIDE_TEXT } else { theme::SIDE_LINE }));
                    theme::icon(p, egui::pos2(r.left() + 20.0, r.center().y), 18.0, Icon::Warn, theme::AMBER_D);
                    p.text(egui::pos2(r.left() + 38.0, r.center().y), egui::Align2::LEFT_CENTER, &text, theme::font_b(13.5), SIDE_TEXT);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Open Problems").clicked() {
                        self.page = Page::Problems;
                    }
                }
            });
        });
    }

    /// The header: the pages of this section as tabs, or on Start what the game is.
    pub(super) fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("header").exact_height(48.0).show_separator_line(false)
            .frame(egui::Frame::none().fill(BAR).inner_margin(egui::Margin::symmetric(18.0, 0.0))).show(ctx, |ui| {
            let list = tabs(self.section());
            if list.is_empty() {
                let rect = ui.max_rect();
                let p = ui.painter().clone();
                let title = match (&self.data, &self.game) {
                    (Some(d), _) => d.state.title(),
                    (None, Some(g)) => guess_game(g).map_or("Dirt Town", |x| x.0.name),
                    _ => "No game folder yet",
                };
                let t = p.text(rect.left_center(), egui::Align2::LEFT_CENTER, title, theme::font_b(16.0), SIDE_TEXT);
                if let Some(d) = &self.data {
                    let mut x = t.right() + 18.0;
                    let (sl, bad) = match &d.state.sideloader {
                        Sideloader::Current => (format!("Loader {SIDELOADER_VERSION}"), false),
                        Sideloader::Missing => ("Loader not installed".into(), true),
                        Sideloader::Other(_) => ("Another version.dll".into(), true),
                    };
                    let build = d.state.stock_game().map(|g| (format!("Build {}", g.build), false)).unwrap_or(("Build not known".into(), true));
                    for (s, bad) in [build, (sl, bad)] {
                        p.circle_filled(egui::pos2(x + 4.0, rect.center().y), 3.5, if bad { theme::AMBER_D } else { theme::GREEN_D });
                        x = p.text(egui::pos2(x + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, s, theme::font(14.0), if bad { theme::AMBER_D } else { SIDE_MUTED }).right() + 18.0;
                    }
                }
                return;
            }
            egui::ScrollArea::horizontal().id_source("tabs").auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (label, hint, page, tab) in list {
                        let on = self.page == *page && (*page != Page::Crew || self.desk.tab == *tab);
                        let f = theme::font_b(14.5);
                        let w = ui.fonts(|x| x.layout_no_wrap(label.to_string(), f.clone(), INK).size().x) + 24.0;
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 48.0), egui::Sense::click());
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, *label));
                        let p = ui.painter();
                        p.text(r.center(), egui::Align2::CENTER_CENTER, *label, f, if on || resp.hovered() { SIDE_TEXT } else { SIDE_MUTED });
                        if on {
                            p.rect_filled(egui::Rect::from_min_max(egui::pos2(r.left() + 12.0, r.bottom() - 3.0), egui::pos2(r.right() - 12.0, r.bottom())), Rounding::ZERO, YELLOW);
                        }
                        if resp.has_focus() {
                            p.rect_stroke(r.shrink(6.0), Rounding::same(theme::R_CTL), Stroke::new(2.0_f32, SIDE_TEXT));
                            resp.scroll_to_me(None);
                        }
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(*hint).clicked() {
                            self.page = *page;
                            if *page == Page::Crew {
                                self.desk.tab = *tab;
                            }
                        }
                    }
                });
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_page_has_a_tab() {
        let all: Vec<&Tab> = [7, 8, 0, 9].iter().flat_map(|s| tabs(*s)).collect();
        for p in [Page::Home, Page::Library, Page::Workshop, Page::Maps, Page::Controls, Page::Packs, Page::Problems, Page::Servers, Page::Settings, Page::Help, Page::Notes] {
            assert_eq!(all.iter().filter(|t| t.2 == p).count(), 1);
        }
        for t in [0usize, 1, 2, 3, 4, 5, 6, REPORT] {
            assert_eq!(all.iter().filter(|x| x.2 == Page::Crew && x.3 == t).count(), 1, "crew tab {t}");
        }
    }
}
