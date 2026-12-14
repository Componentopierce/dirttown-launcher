//! Player-authored messages. No credential or API call. The player sends in Discord.
use super::*;
pub(super) const REQUESTS: &str =
    "https://discord.com/channels/1371273090486767707/1581879201823465492";
pub(super) const BUGS: &str =
    "https://discord.com/channels/1371273090486767707/1582132903712923783";

#[derive(Default, PartialEq, Clone, Copy)]
enum Kind {
    #[default]
    NewMod,
    Upgrade,
    Other,
    Bug,
}
impl Kind {
    fn destination(self) -> (&'static str, &'static str) {
        match self {
            Self::Bug => ("#dt-bug-reports", BUGS),
            _ => ("#dt-work-orders", REQUESTS),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::NewMod => "New mod",
            Self::Upgrade => "Upgrade",
            Self::Other => "Other idea",
            Self::Bug => "Bug report",
        }
    }
}
#[derive(Default)]
pub(super) struct Draft {
    kind: Kind,
    subject: String,
    details: String,
    steps: String,
    expected: String,
    mode: usize,
    copied: bool,
}
const MODES: [&str; 4] = ["Unspecified", "Single player", "Host", "Guest"];
fn clean(s: &str) -> String {
    s.trim()
        .replace('@', "＠")
        .replace("<#", "‹#")
        .replace("<t:", "‹t:")
        .replace('\r', "")
}
impl Draft {
    pub(super) fn bug() -> Self {
        Self {
            kind: Kind::Bug,
            ..Default::default()
        }
    }
    pub(super) fn suggest_map(&mut self, name: &str) {
        if self.subject.trim().is_empty() && self.details.trim().is_empty() {
            self.kind = Kind::Upgrade;
            self.subject = name.into();
            self.copied = false;
        }
    }
    fn message(&self, build: Option<u64>) -> Result<String, &'static str> {
        let title = clean(&self.subject);
        let details = clean(&self.details);
        if title.is_empty() || details.is_empty() {
            return Err("Fill in both required fields.");
        }
        let mut text = format!("**{} • {}**\n{}", self.kind.label(), title, details);
        if self.kind == Kind::Bug {
            for (key, val) in [("Steps", &self.steps), ("Expected", &self.expected)] {
                if !val.trim().is_empty() {
                    text.push_str(&format!("\n**{key}**  {}", clean(val)))
                }
            }
            if self.mode > 0 {
                text.push_str(&format!("\n**Mode**  {}", MODES[self.mode]))
            }
            text.push_str(&format!("\nLauncher {}", env!("CARGO_PKG_VERSION")));
            if let Some(id) = build {
                text.push_str(&format!("  /  Steam build {id}"))
            }
        }
        if text.encode_utf16().count() > 2000 {
            return Err("Shorten your message to fit one Discord post.");
        }
        Ok(text)
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui, build: Option<u64>) {
        let bug = self.kind == Kind::Bug;
        let (channel, url) = self.kind.destination();
        let mut changed = false;
        if !bug {
            ui.horizontal_wrapped(|ui| {
                for k in [Kind::NewMod, Kind::Upgrade, Kind::Other] {
                    changed |= ui.selectable_value(&mut self.kind, k, k.label()).changed();
                }
            });
            ui.add_space(8.);
        }
        let w = ui.available_width();
        ui.label(if bug {
            "What broke?"
        } else {
            "What would you like to see?"
        });
        changed |= ui
            .add(
                egui::TextEdit::singleline(&mut self.subject)
                    .desired_width(w)
                    .char_limit(96)
                    .hint_text(match self.kind {
                        Kind::Bug => "Example — D8T camera zooms in too far",
                        Kind::NewMod => "Example — Lowboy equipment trailer",
                        Kind::Upgrade => "Which mod or map should change?",
                        Kind::Other => "Give your idea a short title",
                    }),
            )
            .changed();
        ui.add_space(6.);
        ui.label(if bug {
            "What happened?"
        } else {
            "Describe your request"
        });
        changed |= ui
            .add(
                egui::TextEdit::multiline(&mut self.details)
                    .desired_width(w)
                    .desired_rows(3)
                    .char_limit(1200)
                    .hint_text(if bug {
                        "Include the mod or map and any error message."
                    } else {
                        "How should it work? What would you use it for?"
                    }),
            )
            .changed();
        if bug {
            ui.collapsing("Steps, expected result and game mode (optional)", |ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::multiline(&mut self.steps)
                            .desired_width(w)
                            .desired_rows(2)
                            .char_limit(500)
                            .hint_text("How can we reproduce it?"),
                    )
                    .changed();
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.expected)
                            .desired_width(w)
                            .char_limit(220)
                            .hint_text("What should happen instead?"),
                    )
                    .changed();
                ui.horizontal_wrapped(|ui| {
                    for (i, label) in MODES.iter().enumerate() {
                        changed |= ui.selectable_value(&mut self.mode, i, *label).changed();
                    }
                });
            });
            ui.label(
                type_(
                    format!(
                        "Includes launcher {}{}",
                        env!("CARGO_PKG_VERSION"),
                        build.map_or(String::new(), |b| format!(" and Steam build {b}"))
                    ),
                    13.,
                )
                .color(MUTED),
            );
        }
        if changed {
            self.copied = false
        }
        let text = self.message(build);
        if let Ok(s) = &text {
            ui.collapsing("Preview message", |ui| {
                ui.label(s);
            });
        } else if let Err(e) = &text {
            if !self.subject.trim().is_empty() && !self.details.trim().is_empty() {
                ui.colored_label(RED, *e);
            }
        }
        ui.add_space(10.);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    text.is_ok(),
                    egui::Button::new(bold("Copy & open Discord", 16.).color(INK))
                        .fill(YELLOW)
                        .min_size(Vec2::new(195., 38.)),
                )
                .clicked()
            {
                if let Ok(s) = text {
                    ui.output_mut(|o| {
                        o.copied_text = s;
                        o.open_url = Some(egui::OpenUrl::new_tab(url));
                    });
                    self.copied = true
                }
            }
            ui.hyperlink_to(format!("Browse {channel}"), url);
        });
        ui.add_space(4.);
        if self.copied {
            ui.colored_label(
                GREEN,
                format!(
                    "Copied. Paste with Ctrl+V in {channel}, attach any pictures and press Send."
                ),
            );
        } else {
            ui.label(type_("Paste in Discord to review and send. Leave out passwords, private links and personal information.",13.).color(MUTED));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_requests_and_reports() {
        for k in [Kind::NewMod, Kind::Upgrade, Kind::Other] {
            let d = Draft {
                kind: k,
                subject: "New tracks".into(),
                details: "Please add rubber tracks".into(),
                ..Default::default()
            };
            assert!(k.destination().1.ends_with("/1581879201823465492"));
            assert!(!d.message(Some(123)).unwrap().contains("Steam build"));
        }
        let d = Draft {
            subject: "Spawner".into(),
            details: "Truck disappears".into(),
            steps: "Spawn".into(),
            mode: 3,
            ..Draft::bug()
        };
        assert!(d.kind.destination().1.ends_with("/1582132903712923783"));
        let msg = d.message(Some(123)).unwrap();
        assert!(msg.contains("Guest") && msg.contains("Steam build 123") && msg.contains("Spawn"));
    }
    #[test]
    fn rejects_blank_or_long_text_and_neutralizes_mentions() {
        let mut d = Draft::default();
        assert!(d.message(None).is_err());
        d.subject = "@everyone".into();
        d.details = "<@123> test".into();
        assert!(!d.message(None).unwrap().contains('@'));
        d.details = "🚜".repeat(1000);
        assert!(d.message(None).is_err());
    }
    #[test]
    fn map_shortcut_preserves_draft() {
        let mut d = Draft::default();
        d.suggest_map("Kingfisher Reach");
        d.suggest_map("Tamarack Ridges");
        assert_eq!(d.subject, "Kingfisher Reach");
        assert!(d.kind == Kind::Upgrade);
    }
}
