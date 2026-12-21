//! The launcher's visual system (visual overhaul, 2026-12-21): colours, type helpers, one line-icon family and the
//! shared controls. Every page takes its look from here; docs/STYLE.md says when to use what.
//!
//! The idea: the site office of an equipment yard. Work-order paper on a plain desk, a dark instrument rail and
//! header, one accent (the game's own yellow) for the selected thing and the one primary action.
use super::BOLD;
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, Pos2, Rect, Response, RichText, Rounding, Sense, Stroke, Vec2};

// ---- the desk and the paper
pub const BG: Color32 = Color32::from_rgb(0xd5, 0xd1, 0xc7);
pub const CARD: Color32 = Color32::from_rgb(0xf5, 0xf1, 0xe7);
pub const CARD_HI: Color32 = Color32::from_rgb(0xe7, 0xe1, 0xd2);
pub const TICKET: Color32 = Color32::from_rgb(0xf6, 0xe5, 0xa6);
pub const LINE: Color32 = Color32::from_rgb(0xcf, 0xc8, 0xb7);
pub const FIELD: Color32 = Color32::from_rgb(0xff, 0xfd, 0xf7);
// ---- the dark instrument surfaces
pub const SIDE: Color32 = Color32::from_rgb(0x1b, 0x19, 0x16);
pub const BAR: Color32 = Color32::from_rgb(0x25, 0x22, 0x1e);
pub const SIDE_HI: Color32 = Color32::from_rgb(0x35, 0x31, 0x2a);
pub const SIDE_LINE: Color32 = Color32::from_rgb(0x3f, 0x3a, 0x32);
pub const SIDE_TEXT: Color32 = Color32::from_rgb(0xf1, 0xeb, 0xdc);
pub const SIDE_MUTED: Color32 = Color32::from_rgb(0xae, 0xa5, 0x92);
// ---- text on paper (CREAM is the old name for ink; pages still use it)
pub const INK: Color32 = Color32::from_rgb(0x25, 0x20, 0x19);
pub const CREAM: Color32 = INK;
pub const MUTED: Color32 = Color32::from_rgb(0x61, 0x59, 0x4b);
// ---- meaning
pub const YELLOW: Color32 = Color32::from_rgb(0xf2, 0xc0, 0x24);
pub const YELLOW_HOT: Color32 = Color32::from_rgb(0xff, 0xd4, 0x48);
pub const RED: Color32 = Color32::from_rgb(0xa8, 0x2f, 0x20);
pub const AMBER: Color32 = Color32::from_rgb(0x8f, 0x4c, 0x06);
pub const GREEN: Color32 = Color32::from_rgb(0x2f, 0x69, 0x28);
// the same three on a dark surface
pub const RED_D: Color32 = Color32::from_rgb(0xff, 0x9c, 0x85);
pub const AMBER_D: Color32 = Color32::from_rgb(0xf5, 0xa8, 0x4a);
pub const GREEN_D: Color32 = Color32::from_rgb(0x9c, 0xd0, 0x84);

/// One corner for controls and one for sheets; nothing is a pill.
pub const R_CTL: f32 = 4.0;
pub const R_CARD: f32 = 6.0;

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn font_b(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}
pub fn font_m(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play, Mods, Garage, Crew, More, Search, Star, StarOn, Warn, Up, Down,
    Dozer, Excavator, Loader, Truck, Roller, Snow, Bucket, Bike, Map, Paint, Person, Wrench,
}

/// One icon, drawn on a 24-unit grid with one stroke weight at every size.
pub fn icon(p: &egui::Painter, center: Pos2, size: f32, ic: Icon, col: Color32) {
    let k = size / 24.0;
    let o = center - Vec2::splat(size / 2.0);
    let st = Stroke::new((1.7 * k).max(1.25), col);
    let at = |x: f32, y: f32| o + Vec2::new(x * k, y * k);
    let l = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), st));
    };
    let shut = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::closed_line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), st));
    };
    let c = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r * k, st);
    };
    let track = |x0: f32, x1: f32, y: f32| {
        p.rect_stroke(Rect::from_min_max(at(x0, y - 2.6), at(x1, y + 2.6)), Rounding::same(2.6 * k), st);
    };
    let star = |fill: bool| {
        let pts: Vec<Pos2> = (0..10).map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i % 2 == 0 { 9.0 } else { 4.0 };
            at(12.0 + r * a.cos(), 12.6 + r * a.sin())
        }).collect();
        if fill {
            // a star is not convex: five kites from the middle
            for i in 0..5 {
                let (a, b, d) = (pts[(i * 2 + 9) % 10], pts[i * 2], pts[i * 2 + 1]);
                p.add(egui::Shape::convex_polygon(vec![at(12.0, 12.6), a, b, d], col, Stroke::NONE));
            }
        }
        p.add(egui::Shape::closed_line(pts, st));
    };
    match ic {
        Icon::Play => shut(&[(7.0, 4.5), (19.0, 12.0), (7.0, 19.5)]),
        Icon::Mods => {
            shut(&[(12.0, 3.5), (21.0, 8.0), (12.0, 12.5), (3.0, 8.0)]);
            l(&[(3.0, 12.2), (12.0, 16.7), (21.0, 12.2)]);
            l(&[(3.0, 16.4), (12.0, 20.9), (21.0, 16.4)]);
        }
        Icon::Garage => {
            l(&[(3.0, 20.5), (3.0, 9.0), (12.0, 4.0), (21.0, 9.0), (21.0, 20.5)]);
            l(&[(7.0, 20.5), (7.0, 12.0), (17.0, 12.0), (17.0, 20.5)]);
            l(&[(7.0, 16.2), (17.0, 16.2)]);
        }
        Icon::Crew => {
            // a hard hat
            let dome: Vec<(f32, f32)> = (0..=14).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 14.0); (12.0 + 8.0 * a.cos(), 16.0 + 9.5 * a.sin()) }).collect();
            l(&dome);
            shut(&[(2.5, 16.0), (21.5, 16.0), (21.5, 19.0), (2.5, 19.0)]);
            l(&[(9.6, 7.0), (9.6, 12.5)]);
            l(&[(14.4, 7.0), (14.4, 12.5)]);
        }
        Icon::More => {
            for (y, x) in [(6.0, 15.5), (12.0, 8.0), (18.0, 13.0)] {
                l(&[(3.0, y), (x - 2.4, y)]);
                l(&[(x + 2.4, y), (21.0, y)]);
                c(x, y, 2.4);
            }
        }
        Icon::Search => {
            c(10.5, 10.5, 6.2);
            l(&[(15.2, 15.2), (20.5, 20.5)]);
        }
        Icon::Star => star(false),
        Icon::StarOn => star(true),
        Icon::Warn => {
            shut(&[(12.0, 3.5), (21.5, 20.0), (2.5, 20.0)]);
            l(&[(12.0, 9.5), (12.0, 14.2)]);
            p.circle_filled(at(12.0, 17.0), (1.2 * k).max(1.0), col);
        }
        Icon::Up => l(&[(5.5, 15.0), (12.0, 8.5), (18.5, 15.0)]),
        Icon::Down => l(&[(5.5, 9.0), (12.0, 15.5), (18.5, 9.0)]),
        Icon::Dozer => {
            track(6.5, 21.5, 17.6);
            shut(&[(12.0, 14.5), (12.0, 6.5), (18.0, 6.5), (19.5, 14.5)]);
            l(&[(12.0, 10.5), (7.5, 10.5), (7.5, 14.5)]);
            l(&[(4.2, 9.5), (2.8, 13.5), (3.4, 20.0)]);
            l(&[(3.0, 15.6), (6.5, 17.0)]);
        }
        Icon::Excavator => {
            track(9.0, 22.0, 18.6);
            shut(&[(13.0, 15.5), (13.0, 8.5), (17.0, 8.5), (17.5, 11.5), (21.5, 11.5), (21.5, 15.5)]);
            l(&[(13.0, 13.0), (8.5, 4.0), (3.6, 9.5), (4.2, 13.6)]);
            shut(&[(2.2, 13.6), (6.6, 13.6), (5.4, 17.6), (2.6, 17.0)]);
        }
        Icon::Loader => {
            c(9.8, 17.6, 3.1);
            c(18.6, 17.6, 3.1);
            shut(&[(11.5, 13.6), (11.5, 6.5), (16.2, 6.5), (16.8, 10.2), (21.6, 10.2), (21.6, 13.6)]);
            l(&[(11.5, 11.0), (5.8, 14.6)]);
            shut(&[(5.8, 11.6), (5.8, 17.6), (1.8, 17.6)]);
        }
        Icon::Truck => {
            shut(&[(2.0, 6.5), (13.6, 6.5), (12.6, 14.6), (3.6, 14.6)]);
            l(&[(14.6, 14.6), (14.6, 9.0), (18.6, 9.0), (21.6, 12.6), (21.6, 16.6)]);
            l(&[(2.6, 16.6), (21.6, 16.6)]);
            c(7.0, 18.6, 2.2);
            c(17.6, 18.6, 2.2);
        }
        Icon::Roller => {
            c(6.4, 16.4, 4.4);
            c(18.4, 17.4, 3.4);
            l(&[(6.4, 16.4), (6.4, 10.6), (21.4, 10.6), (21.4, 14.2)]);
            l(&[(12.0, 10.6), (12.0, 4.6), (18.6, 4.6), (18.6, 10.6)]);
        }
        Icon::Snow => {
            for i in 0..3 {
                let a = i as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_2;
                let (s, co) = a.sin_cos();
                l(&[(12.0 - 9.0 * co, 12.0 - 9.0 * s), (12.0 + 9.0 * co, 12.0 + 9.0 * s)]);
                for d in [-1.0f32, 1.0] {
                    let (tx, ty) = (12.0 + 5.4 * co * d, 12.0 + 5.4 * s * d);
                    for t in [-0.8f32, 0.8] {
                        let (s2, c2) = (a + t + if d < 0.0 { std::f32::consts::PI } else { 0.0 }).sin_cos();
                        l(&[(tx, ty), (tx + 3.0 * c2, ty + 3.0 * s2)]);
                    }
                }
            }
        }
        Icon::Bucket => {
            shut(&[(5.0, 7.0), (19.0, 7.0), (20.0, 13.0), (15.0, 18.6), (4.0, 18.6)]);
            l(&[(9.0, 7.0), (9.0, 3.6), (15.0, 3.6), (15.0, 7.0)]);
            for x in [4.6f32, 8.2, 11.8] {
                l(&[(x, 18.6), (x - 0.8, 21.4)]);
            }
        }
        Icon::Bike => {
            c(5.6, 16.4, 3.8);
            c(18.4, 16.4, 3.8);
            l(&[(5.6, 16.4), (9.6, 10.4), (15.6, 10.4), (12.0, 16.4), (5.6, 16.4)]);
            l(&[(18.4, 16.4), (14.6, 6.0), (17.4, 5.4)]);
            l(&[(6.6, 9.4), (10.6, 9.6)]);
        }
        Icon::Map => {
            shut(&[(3.0, 6.4), (9.0, 4.0), (15.0, 6.4), (21.0, 4.0), (21.0, 17.6), (15.0, 20.0), (9.0, 17.6), (3.0, 20.0)]);
            l(&[(9.0, 4.0), (9.0, 17.6)]);
            l(&[(15.0, 6.4), (15.0, 20.0)]);
        }
        Icon::Paint => {
            shut(&[(4.0, 4.0), (18.0, 4.0), (18.0, 9.4), (4.0, 9.4)]);
            l(&[(18.0, 6.6), (21.0, 6.6), (21.0, 12.4), (12.0, 12.4), (12.0, 15.0)]);
            shut(&[(10.4, 15.0), (13.6, 15.0), (13.6, 21.0), (10.4, 21.0)]);
        }
        Icon::Person => {
            c(12.0, 8.0, 3.8);
            let sh: Vec<(f32, f32)> = (0..=12).map(|i| { let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0); (12.0 + 7.4 * a.cos(), 20.4 + 6.0 * a.sin()) }).collect();
            l(&sh);
        }
        Icon::Wrench => {
            l(&[(4.4, 19.6), (12.6, 11.4)]);
            let jaw: Vec<(f32, f32)> = (0..=14).map(|i| { let a = -0.35 + i as f32 / 14.0 * 5.0; (16.0 + 4.6 * a.cos(), 8.0 + 4.6 * a.sin()) }).collect();
            l(&jaw);
        }
    }
}

/// A section label inside a sheet.
pub fn label_small(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).font(font_b(15.0)).color(INK));
}

/// An on / off switch at `rect` (36 x 20 looks right). Added after the row it sits on, so it takes its own clicks.
pub fn switch(ui: &mut egui::Ui, rect: Rect, id: egui::Id, on: bool, what: &str) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, what));
    let t = ui.ctx().animate_bool_with_time(id, on, 0.09);
    let p = ui.painter();
    let mix = |a: Color32, b: Color32| {
        let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
        Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
    };
    p.rect(rect, Rounding::same(R_CTL), mix(Color32::from_rgb(0xc3, 0xbb, 0xa9), GREEN), Stroke::new(1.0_f32, mix(Color32::from_rgb(0x8f, 0x86, 0x74), Color32::from_rgb(0x21, 0x4d, 0x1c))));
    let w = rect.height() - 6.0;
    let x = rect.left() + 3.0 + (rect.width() - 6.0 - w) * t;
    p.rect_filled(Rect::from_min_size(egui::pos2(x, rect.top() + 3.0), Vec2::splat(w)), Rounding::same(2.0), FIELD);
    if r.has_focus() {
        focus_ring(ui, rect);
    } else if r.hovered() {
        p.rect_stroke(rect.expand(1.5), Rounding::same(R_CTL + 1.0), Stroke::new(1.0_f32, INK));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The keyboard / controller focus mark, the same on every hand-drawn control.
pub fn focus_ring(ui: &egui::Ui, rect: Rect) {
    ui.painter().rect_stroke(rect.expand(2.0), Rounding::same(R_CTL + 1.0), Stroke::new(2.0_f32, Color32::from_rgb(0x1f, 0x6f, 0xb5)));
}

/// One line of text cut with an ellipsis at `w`.
pub fn text_cut(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, f: FontId, col: Color32, w: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), f, col);
    job.wrap = egui::text::TextWrapping { max_width: w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
    let g = p.layout_job(job);
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, col);
    r
}

/// A small square icon button. `hint` is also its name for a screen reader.
pub fn icon_button(ui: &mut egui::Ui, ic: Icon, hint: &str, enabled: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(30.0), if enabled { Sense::click() } else { Sense::hover() });
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    let hot = enabled && (r.hovered() || r.has_focus());
    ui.painter().rect(rect, Rounding::same(R_CTL), if hot { TICKET } else { CARD }, Stroke::new(1.0_f32, if enabled { INK } else { LINE }));
    icon(ui.painter(), rect.center(), 16.0, ic, if enabled { INK } else { LINE });
    if r.has_focus() {
        focus_ring(ui, rect);
    }
    r.on_hover_text(hint)
}

/// A one-line field with room round its text.
pub fn line_edit(s: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(s).margin(egui::Margin::symmetric(9.0, 6.0))
}
/// A field of several lines.
pub fn text_box(s: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::multiline(s).margin(egui::Margin::symmetric(9.0, 7.0))
}
