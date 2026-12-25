//! What the Controls page draws, and which sheet belongs to which mod or machine. The rows are controls.rs.
use super::category::{self, Cat};
use super::theme;
use super::*;
use crate::controls::Sheet;

type Row = (&'static str, &'static str, &'static str);

/// A sheet's name in the list: short, and without the maker's initials in front.
pub(super) fn sheet_name(s: &Sheet) -> &'static str {
    match s.id {
        "rigging" => "Tow chains",
        "alpine" => "Alpine Snowcats",
        "loader" => "Loaders",
        "tractor" => "Tractors and rollers",
        "truck" => "Small trucks",
        "hauler" => "Haulers",
        "bike" => "Bike and snowmobile",
        "newmachines" => "Mech and trucks",
        "grading" => "Smooth grading",
        _ => s.title,
    }
}

/// The rows of a sheet that hold the search words (all of them when the sheet's own name does).
pub(super) fn matching(s: &'static Sheet, needle: &str) -> Vec<&'static Row> {
    if sheet_name(s).to_lowercase().contains(needle) {
        return s.rows.iter().collect();
    }
    s.rows.iter().filter(|r| [r.0, r.1, r.2].iter().any(|t| t.to_lowercase().contains(needle))).collect()
}

/// A key or button in its box; "-" with no box when there is none.
fn cap(ui: &mut egui::Ui, text: &str, width: f32) {
    ui.allocate_ui_with_layout(Vec2::new(width, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        if text.is_empty() || text == "-" {
            ui.label(type_("-", 13.0).color(MUTED));
        } else {
            egui::Frame::none().fill(TICKET).rounding(Rounding::same(5.0)).inner_margin(egui::Margin::symmetric(8.0, 3.0))
                .show(ui, |ui| { ui.add(egui::Label::new(type_(text, 13.0).color(INK)).wrap()); });
        }
    });
}

pub(super) fn table(ui: &mut egui::Ui, rows: &[&'static Row]) {
    let w = ui.available_width() - 12.0;
    let (cw, ck) = (w * 0.40, w * 0.30);
    let pad_w = (w - cw - ck - 16.0).max(80.0);
    ui.horizontal(|ui| {
        for (t, width) in [("What it does", cw), ("Keys and mouse", ck), ("Controller", pad_w)] {
            ui.allocate_ui_with_layout(Vec2::new(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(width);
                ui.label(type_(t, 13.0).color(MUTED));
            });
        }
    });
    for (what, key, pad) in rows.iter().map(|r| **r) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), egui::Sense::hover());
        ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(1.0_f32, LINE));
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(cw, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(cw);
                ui.add(egui::Label::new(RichText::new(what).size(14.0).color(INK)).wrap());
            });
            cap(ui, key, ck);
            cap(ui, pad, pad_w);
        });
    }
}

/// The sheet for a mod in the Mods list; None for a mod that has no keys of its own.
pub(super) fn sheet_of_mod(id: &str, name: &str) -> Option<&'static str> {
    Some(match id {
        "scrap_mech" | "rocket_truck" | "monster_truck" => "newmachines",
        "crf450r" | "dirtbike_fix" | "mxb_250xf" => "bike",
        "caeg_smooth_grading" => "grading",
        "liftables" => "rigging",
        "roller" => "tractor",
        "cat_637k" | "komatsu_830e_prototype" | "liebherr_ta230" | "kenworth_t800" | "t800_lift_axle" | "peterbilt379" => "hauler",
        "brm_gloth4" | "land_cruiser" | "rally_cars" | "mule_gx12" => "truck",
        "deere_grader" | "grader" | "grader120m" => "dozer",
        "cat_ap655f" | "ap655f_finish" | "canam_atv" | "lowe_boat" | "mx_riderview" => return None,
        _ => match category::of(id, name) {
            Cat::Dozers | Cat::Snow => "dozer",
            Cat::Excavators | Cat::Attachments => "excavator",
            Cat::Loaders => "loader",
            Cat::Trucks => "truck",
            _ => return None,
        },
    })
}

/// The sheet for a machine on the Maps page, by its class and variant.
pub(super) fn sheet_of_machine(class: &str, kind: &str) -> Option<&'static str> {
    if ["mech", "rocket", "monster"].iter().any(|w| kind.contains(w)) {
        return Some("newmachines");
    }
    Some(match class {
        "excavator" => "excavator",
        "dozer" => "dozer",
        "medium_loader" | "large_loader" => "loader",
        "compactor" | "tractor" => "tractor",
        "truck" | "hooklift" | "bandvagn" => "truck",
        "hauler" => "hauler",
        "dirtbike" | "snowmobile" => "bike",
        "flatrack" | "pipe" => "rigging",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::SHEETS;

    #[test]
    fn every_sheet_a_machine_leads_to_exists() {
        let has = |id: &str| SHEETS.iter().any(|s| s.id == id);
        for c in ["excavator", "dozer", "medium_loader", "large_loader", "compactor", "tractor", "truck", "hauler", "dirtbike", "snowmobile", "bandvagn", "hooklift", "flatrack", "pipe"] {
            assert!(has(sheet_of_machine(c, "").unwrap()), "{c}");
        }
        for m in ["d8t", "kubota_kx080", "volvo_l90", "roller", "scrap_mech", "crf450r", "kenworth_t800", "k10", "liftables", "caeg_smooth_grading", "grader"] {
            assert!(has(sheet_of_mod(m, "").unwrap()), "{m}");
        }
        assert_eq!(sheet_of_mod("granite_bend", ""), None);
    }

    #[test]
    fn a_search_finds_rows_by_action_key_or_sheet() {
        let exc = SHEETS.iter().find(|s| s.id == "excavator").unwrap();
        assert!(matching(exc, "boom").iter().any(|r| r.0 == "Boom"));
        assert_eq!(matching(exc, "excavators").len(), exc.rows.len());
        assert!(matching(exc, "zzzz").is_empty());
    }
}
