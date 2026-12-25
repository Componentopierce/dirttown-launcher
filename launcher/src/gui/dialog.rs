//! The one dialog every question uses: the page behind is dimmed and takes no clicks, the title says what will
//! happen, the yellow button does it (red only when something is removed), Cancel beside it, Esc cancels.
use super::theme;
use super::*;

/// What the first button does: the usual thing, or removing something.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Go,
    Remove,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Answer {
    Yes,
    No,
}

/// Room left for a list inside the dialog, so the title and the buttons stay on a short window.
pub(super) fn list_height(ctx: &egui::Context, want: f32) -> f32 {
    want.min(ctx.screen_rect().height() - 300.0).max(120.0)
}

/// Draws the dimmed page and the dialog over it. True when Esc was pressed.
pub(super) fn modal(ctx: &egui::Context, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) -> bool {
    let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("dialog_dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
        ui.painter().rect_filled(r, Rounding::ZERO, Color32::from_black_alpha(170));
    });
    let width = width.min(screen.width() - 48.0);
    egui::Area::new(egui::Id::new("dialog")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        egui::Frame::none().fill(CARD).stroke(Stroke::new(1.0_f32, Color32::from_white_alpha(36))).rounding(Rounding::same(theme::R_CARD))
            .shadow(ctx.style().visuals.window_shadow).inner_margin(egui::Margin::same(20.0)).show(ui, |ui| {
                ui.set_width(width - 40.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.add(egui::Label::new(bold(title, 18.0).color(INK)).wrap());
                ui.add_space(4.0);
                add(ui);
            });
    });
    esc
}

/// The yellow button (or the red one, for removing), sized like every dialog button.
pub(super) fn main_button(ui: &mut egui::Ui, text: &str, tone: Tone, enabled: bool) -> bool {
    let button = match tone {
        Tone::Go => egui::Button::new(bold(text, 15.0).color(ON_YELLOW)).fill(YELLOW).stroke(Stroke::NONE),
        Tone::Remove => egui::Button::new(bold(text, 15.0).color(RED)).stroke(Stroke::new(1.0_f32, RED)),
    };
    let r = ui.add_enabled(enabled, button.min_size(Vec2::new(120.0, 38.0)));
    if r.has_focus() {
        theme::focus_ring(ui, r.rect);
    }
    r.clicked()
}

pub(super) fn button(ui: &mut egui::Ui, text: &str) -> bool {
    let r = ui.add(egui::Button::new(bold(text, 15.0)).min_size(Vec2::new(100.0, 38.0)));
    r.clicked()
}

/// The bottom row of a yes or no question.
pub(super) fn buttons(ui: &mut egui::Ui, yes: &str, tone: Tone, enabled: bool) -> Option<Answer> {
    let mut answer = None;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if main_button(ui, yes, tone, enabled) {
            answer = Some(Answer::Yes);
        }
        if button(ui, "Cancel") {
            answer = Some(Answer::No);
        }
    });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, open: bool, under: &mut bool) -> bool {
        let mut esc = false;
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(940.0, 600.0))), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if open {
                    ui.disable();
                }
                if ui.put(egui::Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(80.0, 30.0)), egui::Button::new("under")).clicked() {
                    *under = true;
                }
            });
            if open {
                esc = modal(ctx, "Question?", 420.0, |ui| {
                    ui.label("Text");
                });
            }
        });
        esc
    }
    /// The launcher's context has a "bold" family; a bare test context gets the same name.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let body = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts.families.insert(egui::FontFamily::Name("bold".into()), body);
        ctx.set_fonts(fonts);
        ctx
    }
    fn click(at: egui::Pos2, down: bool) -> Vec<egui::Event> {
        vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() }]
    }

    #[test]
    fn the_page_behind_takes_no_click_and_esc_closes() {
        let at = egui::pos2(40.0, 24.0);
        for open in [false, true] {
            let ctx = context();
            let mut under = false;
            frame(&ctx, Vec::new(), open, &mut under);
            frame(&ctx, click(at, true), open, &mut under);
            frame(&ctx, click(at, false), open, &mut under);
            assert_eq!(under, !open);
        }
        let ctx = context();
        let mut under = false;
        let esc = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        assert!(!frame(&ctx, Vec::new(), true, &mut under));
        assert!(frame(&ctx, vec![esc], true, &mut under));
    }
}
