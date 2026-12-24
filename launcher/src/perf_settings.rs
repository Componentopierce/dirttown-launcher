use eframe::egui;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().unwrap()).map_err(|e| e.to_string())?;
    temp.write_all(bytes)
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
#[path = "graphics.rs"]
mod graphics;
#[path = "hardware.rs"]
mod hardware;
#[path = "profile.rs"]
mod profile;

#[derive(Clone)]
struct Setup {
    hardware: hardware::Inventory,
    gpu: usize,
    display: usize,
    choice: hardware::Tier,
    files: Vec<PathBuf>,
    account: Option<usize>,
    message: String,
    mode: hardware::FrameMode,
    fps: u32,
    opt_in: bool,
    automatic: bool,
    scaling_message: String,
}
impl Setup {
    fn clear_frame_choice(&mut self) {
        self.fps = 0;
        self.opt_in = false;
        self.automatic = false;
        self.mode = hardware::FrameMode::Auto;
        self.scaling_message.clear();
    }

    fn detect() -> Self {
        let hardware = hardware::detect();
        let (gpu, display) = hardware.preferred();
        let choice = hardware.recommend(gpu, display).tier;
        let files = graphics::files();
        let account = (files.len() == 1).then_some(0);
        Self {
            hardware,
            gpu,
            display,
            choice,
            files,
            account,
            message: String::new(),
            mode: hardware::FrameMode::Auto,
            fps: 0,
            opt_in: false,
            automatic: false,
            scaling_message: String::new(),
        }
    }
}
fn screen_text(i: usize, s: &hardware::Screen) -> String {
    let hz = if s.hz == 0 {
        String::new()
    } else {
        format!("  ·  {} Hz", s.hz)
    };
    format!(
        "{}  ·  {} × {}{}{}",
        i + 1,
        s.width,
        s.height,
        hz,
        if s.primary { "  ·  Primary" } else { "" }
    )
}
fn gpu_text(g: &hardware::Gpu) -> String {
    let mem = if g.vram_mib == 0 {
        "VRAM unknown".to_owned()
    } else {
        format!("{:.1} GiB dedicated", g.vram_mib as f64 / 1024.)
    };
    format!("{}  ·  {mem}", g.name)
}
fn account_text(path: &Path) -> String {
    format!(
        "Account {}",
        path.parent()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
    )
}

pub fn scaling_card(ui: &mut egui::Ui, game: Option<&Path>) {
    use crate::scaling::{message, request, Action};
    use hardware::Tier::*;
    let id = egui::Id::new("local-performance-setup").with(game);
    let mut state = ui
        .data(|d| d.get_temp::<Setup>(id))
        .unwrap_or_else(Setup::detect);
    ui.horizontal(|ui| {
        ui.strong("Graphics on this PC");
        if ui.button("Check my PC").clicked() {
            state = Setup::detect();
        }
    });
    let inventory = state.hardware.clone();
    let h = &inventory;
    let before = (state.gpu, state.display);
    if h.cards.len() > 1 {
        egui::ComboBox::from_id_source("performance-gpu")
            .selected_text(gpu_text(&h.cards[state.gpu]))
            .show_ui(ui, |ui| {
                for (i, c) in h.cards.iter().enumerate() {
                    ui.selectable_value(&mut state.gpu, i, gpu_text(c));
                }
            });
    } else if let Some(c) = h.cards.first() {
        ui.label(gpu_text(c));
    } else {
        ui.label("No hardware GPU detected. Select a profile manually.");
    }
    if !h.cpu.is_empty() {
        ui.small(format!(
            "{}  ·  {} threads  ·  {:.0} GiB RAM",
            h.cpu,
            h.threads,
            h.ram_mib as f64 / 1024.
        ));
    }
    if h.screens.len() > 1 {
        egui::ComboBox::from_id_source("performance-screen")
            .selected_text(screen_text(state.display, &h.screens[state.display]))
            .show_ui(ui, |ui| {
                for (i, s) in h.screens.iter().enumerate() {
                    ui.selectable_value(&mut state.display, i, screen_text(i, s));
                }
            });
    } else if let Some(d) = h.screens.first() {
        ui.label(screen_text(0, d));
    } else {
        ui.small("Display mode unavailable.");
    }
    if h.screens.len() > 1 || h.cards.len() > 1 {
        ui.small(
            "Selections guide the recommendation only. Choose the game display and GPU in Windows.",
        );
    }
    let advice = h.recommend(state.gpu, state.display);
    if before != (state.gpu, state.display) {
        state.choice = advice.tier;
        state.message.clear();
        state.clear_frame_choice();
    }
    ui.add_space(5.);
    ui.label(egui::RichText::new(format!("Recommended   ·   {}", advice.tier.label())).strong());
    ui.small(advice.reason);
    ui.horizontal_wrapped(|ui| {
        for tier in [Quality, Balanced, Performance] {
            if ui
                .selectable_value(&mut state.choice, tier, tier.label())
                .changed()
            {
                state.message.clear();
                state.clear_frame_choice();
            }
        }
    });
    let (detail, scale, mirrors) = state.choice.options();
    ui.label(format!(
        "{detail} detail  ·  {scale}% render scale  ·  Mirrors {}",
        if mirrors { "on" } else { "off" }
    ));
    ui.small("Applies only these three settings. For native resolution, use fullscreen and 100% render scale. Close Dirt Town before saving.");
    if state.files.len() > 1 {
        let label = state
            .account
            .map(|i| account_text(&state.files[i]))
            .unwrap_or("Select a Dirt Town account".into());
        egui::ComboBox::from_id_source("graphics-account")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for (i, p) in state.files.iter().enumerate() {
                    if ui
                        .selectable_value(&mut state.account, Some(i), account_text(p))
                        .changed()
                    {
                        state.message.clear();
                    }
                }
            });
    }
    if let Some(file) = state.account.and_then(|i| state.files.get(i)) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("Apply {}", state.choice.label()))
                .clicked()
            {
                state.message =
                    graphics::apply(game, file, Some(state.choice)).unwrap_or_else(|e| e);
            }
            if ui
                .button("Restore original graphics")
                .on_hover_text("Restore the three settings saved before the first change.")
                .clicked()
            {
                state.message = graphics::apply(game, file, None).unwrap_or_else(|e| e);
            }
        });
    } else if state.files.is_empty() {
        ui.small("Run Dirt Town once, close it and select Check my PC to enable Apply.");
    }
    if !state.message.is_empty() {
        ui.label(&state.message);
    }
    ui.separator();
    ui.strong("Frame generation (optional)");
    ui.small("Each player needs their own Lossless Scaling installation. Checking this PC never starts frame generation.");
    ui.horizontal_wrapped(|ui| {
        ui.label("Base FPS");
        if ui
            .add(
                egui::DragValue::new(&mut state.fps)
                    .range(0..=999)
                    .speed(0.25),
            )
            .changed()
        {
            state.mode = hardware::FrameMode::Auto;
            state.scaling_message.clear();
            state.automatic = false;
        }
        ui.small("Optional  ·  0 = unknown  ·  Use FPS during digging with generation off.");
    });
    let frames = h.frames(state.gpu, state.display, state.choice, state.fps);
    let summary = |p: hardware::FramePlan| format!("{}×  ·  {}% flow", p.multiplier, p.flow);
    ui.strong(format!(
        "Suggested   ·   {}",
        frames
            .recommended
            .map(summary)
            .unwrap_or_else(|| "Off".into())
    ));
    ui.small(frames.reason);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Open Lossless Scaling").clicked() {
            request(Action::Open);
        }
        if ui.button("View on Steam").clicked() {
            request(Action::Store);
        }
    });
    if crate::gui::theme::toggle(ui, &mut state.opt_in, "Set up frame generation for Dirt Town")
        .changed()
    {
        state.mode = hardware::FrameMode::Auto;
        state.automatic = false;
        state.scaling_message.clear();
    }
    if state.opt_in {
        use hardware::FrameMode::*;
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (Auto, "Auto"),
                (Full, "2× Full"),
                (Light, "2× Light"),
                (Triple, "3× Advanced"),
            ] {
                if mode != Auto && frames.resolve(mode).is_none() {
                    continue;
                }
                if ui.selectable_value(&mut state.mode, mode, label).changed() {
                    state.automatic = false;
                    state.scaling_message.clear();
                }
            }
        });
        if let Some(p) = frames.resolve(state.mode) {
            ui.label(format!(
                "{}  ·  {} Hz  ·  Image scaling off",
                summary(p),
                p.hz
            ));
            if state.fps > 0 {
                ui.small(format!("Up to {} displayed FPS before overhead. Game simulation still runs at the base rate.",state.fps*u32::from(p.multiplier)));
            }
            if p.flow < 100 {
                ui.small("Light reduces motion analysis resolution. Fast movement can look less accurate.");
            }
            if p.multiplier == 3 {
                ui.small(
                    "Experimental. More generated frames can increase artifacts and input delay.",
                );
            }
            if frames.recommended.is_none() {
                ui.small("Manual override. Start with automatic activation disabled.");
            }
            crate::gui::theme::toggle(ui, 
                &mut state.automatic,
                "Start automatically when Dirt Town is focused",
            );
            ui.small(if state.automatic{"Open Lossless Scaling before starting Dirt Town. Allow four seconds after focusing the game."}else{"Use your Lossless Scaling hotkey while focused on Dirt Town. The default is Ctrl + Alt + S."});
            ui.small("Exit Lossless Scaling before saving. This creates a profile and a backup. Change existing profiles directly in Lossless Scaling.");
            if ui
                .button(format!("Save {}× profile", p.multiplier))
                .clicked()
            {
                state.scaling_message =
                    profile::install(game, state.automatic, p).unwrap_or_else(|e| e);
            }
        } else {
            ui.small("No profile will be saved while the selection is Off.");
        }
        if !state.scaling_message.is_empty() {
            ui.label(&state.scaling_message);
        }
    }

    if !message().is_empty() {
        ui.label(message());
    }
    ui.data_mut(|d| d.insert_temp(id, state));
}

fn current_mode(file: &Path) -> &'static str {
    match fs::read_to_string(file) {
        Ok(text) => match text.trim() {
            "host" | "multiplayer" => "multiplayer",
            "measure" => "measure",
            _ => "off",
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "multiplayer",
        Err(_) => "off",
    }
}

fn set_mode(game: &Path, mode: &str) -> Result<(), String> {
    if !matches!(mode, "off" | "measure" | "multiplayer")
        || graphics::game_path(Some(game)).is_none()
        || !(game.join("mods/dt_tools/dt_breaker_27366926.dll").is_file() || game.join("mods/dt_tools/dt_breaker_27535554.dll").is_file())
    {
        return Err("Select a supported game folder and install the latest mods first.".into());
    }
    if crate::core::game_running(game) {
        return Err("Close Dirt Town before changing multiplayer performance.".into());
    }
    atomic(&game.join("dt_performance.txt"), mode.as_bytes())
}

pub fn performance_settings(ui: &mut egui::Ui, game: Option<&Path>, busy: bool) {
    ui.add_enabled_ui(!busy, |ui| {
        ui.strong("Multiplayer performance");
        ui.label("Adaptive reuses equipment and terrain data and reduces distant detail under load. This setting only affects this PC.");
        if let Some(game) = game {
            let id = ui.id().with(("performance-mode", game));
            let (mut mode, mut msg) = ui.data(|d| d.get_temp::<(&'static str, String)>(id))
                .unwrap_or_else(|| (current_mode(&game.join("dt_performance.txt")),String::new()));
            ui.horizontal_wrapped(|ui| {
                for (value,label) in [("multiplayer","Adaptive"),("off","Off"),("measure","Diagnostics")] {
                    if ui.selectable_label(mode == value, label).clicked() {
                        msg = match set_mode(game,value) {
                            Ok(()) => { mode=value; "Saved for the next game start.".into() }
                            Err(e) => e,
                        };
                    }
                }
            });
            ui.small("Diagnostics turns off Adaptive and writes timing samples to dt_performance.csv in the game folder.");
            if !msg.is_empty() { ui.label(&msg); }
            ui.data_mut(|d| d.insert_temp(id,(mode,msg)));
        } else {
            ui.small("Choose a game folder to change the multiplayer setting.");
        }
        ui.separator();
        scaling_card(ui,game);
    });
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    #[test]
    fn local_modes_respect_missing_invalid_and_uninstalled() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        let file = p.join("dt_performance.txt");
        assert_eq!(current_mode(&file), "multiplayer");
        assert!(set_mode(p, "measure").is_err());
        assert!(!file.exists());
        fs::create_dir_all(p.join("mods/dt_tools")).unwrap();
        for f in ["dirttown.exe", "mods/dt_tools/dt_breaker_27366926.dll"] {
            fs::write(p.join(f), b"").unwrap();
        }
        for v in ["measure", "off", "multiplayer"] {
            set_mode(p, v).unwrap();
            assert_eq!(current_mode(&file), v);
        }
        assert!(set_mode(p, "garbage").is_err());
        assert_eq!(current_mode(&file), "multiplayer");
        fs::write(&file, b"unknown").unwrap();
        assert_eq!(current_mode(&file), "off");
    }
}
