//! What kind of thing a mod is, for the Library's shelves (visual overhaul, 2026-12-21). Known ids first; an unknown
//! one (a player's own mod) is guessed from the words in its id and name, else it is a tool.
use super::theme::Icon;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Cat {
    Dozers, Excavators, Loaders, Grading, Trucks, Snow, Attachments, Light, Maps, Look, Operator, Tools,
}
pub const ALL: [Cat; 12] = [Cat::Dozers, Cat::Excavators, Cat::Loaders, Cat::Grading, Cat::Trucks, Cat::Snow, Cat::Attachments, Cat::Light, Cat::Maps, Cat::Look, Cat::Operator, Cat::Tools];

impl Cat {
    pub fn name(self) -> &'static str {
        match self {
            Cat::Dozers => "Dozers",
            Cat::Excavators => "Excavators",
            Cat::Loaders => "Loaders",
            Cat::Grading => "Grading, paving",
            Cat::Trucks => "Trucks",
            Cat::Snow => "Snow",
            Cat::Attachments => "Attachments",
            Cat::Light => "Light vehicles",
            Cat::Maps => "Maps",
            Cat::Look => "Look and sound",
            Cat::Operator => "Operator and cab",
            Cat::Tools => "Tools and fixes",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Cat::Dozers => Icon::Dozer,
            Cat::Excavators => Icon::Excavator,
            Cat::Loaders => Icon::Loader,
            Cat::Grading => Icon::Roller,
            Cat::Trucks => Icon::Truck,
            Cat::Snow => Icon::Snow,
            Cat::Attachments => Icon::Bucket,
            Cat::Light => Icon::Bike,
            Cat::Maps => Icon::Map,
            Cat::Look => Icon::Paint,
            Cat::Operator => Icon::Person,
            Cat::Tools => Icon::Wrench,
        }
    }
}

const KNOWN: &[(Cat, &[&str])] = &[
    (Cat::Snow, &["leitwolf", "mrnice_cab_art", "snow_plow", "groomed_snow"]),
    (Cat::Dozers, &["d8t", "cat_d4", "cat_d7", "cat_d6n", "xl_traction"]),
    (Cat::Excavators, &["kobelco_sk480", "kubota_kx080", "liebherr_r924", "jcb_220x", "cat_m314", "cat6090_fs", "unlock_excavator", "sk480_speed"]),
    (Cat::Loaders, &["bobcat", "bobcat863", "volvo_l90", "liebherr_l580", "skid_steer"]),
    (Cat::Grading, &["deere_grader", "grader", "grader120m", "roller", "cat_ap655f", "ap655f_finish", "cat_637k"]),
    (Cat::Trucks, &["rocket_truck", "monster_truck", "land_cruiser", "kenworth_t800", "peterbilt379", "ford_f350", "ford_eseries", "k10", "mule_gx12", "liebherr_ta230", "komatsu_830e_prototype", "t800_lift_axle"]),
    (Cat::Attachments, &["crusher_bucket", "kx080_rotor", "kx080_tools", "likufix_drill", "likufix_hammer", "rotor_bucket_model", "rotor_buckets_fs", "fs_attachments", "vditch_bucket", "chipper", "screening_bucket", "wheeled_crusher_xl", "screener_xl", "giant_bucket_870"]),
    (Cat::Light, &["scrap_mech", "crf450r", "dirtbike_fix", "mxb_250xf", "mx_riderview", "rally_cars", "canam_atv", "lowe_boat", "hotrod_tractor", "brm_gloth4"]),
    (Cat::Maps, &["amber_creek", "austria_full", "between_pines_mx", "dirtbike_track", "emberfall_valley", "feature_yard", "flower_works", "flower_quarries", "granite_bend", "ironwood_valley", "las_medulas", "pinecrest_rally", "ski_town", "three_pines", "three_pines_high_pass", "my_spawns"]),
    (Cat::Look, &["machine_pbr", "scenery", "water_ripples", "sounds_real", "dtv_d8t_finish", "demo_props", "prop_warehouse", "sign_fixes", "dt_xefg"]),
    (Cat::Operator, &["outfit", "driver_clips", "shift07_operator", "bobblehead", "cab_items", "dt_smooth_stride"]),
    (Cat::Tools, &["machine_buffs", "machine_buffs_looks", "dt_tools", "easy_mode", "ship_classes", "demo_machine_meshes", "machine_shop", "liftables", "caeg_smooth_grading", "dt_site_performance", "responsive_ground", "dt_loose_soil"]),
];

pub fn of(id: &str, name: &str) -> Cat {
    if let Some((c, _)) = KNOWN.iter().find(|(_, ids)| ids.contains(&id)) {
        return *c;
    }
    let t = format!("{id} {name}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| t.contains(x));
    if has(&["snow", "tiller", "groom"]) {
        Cat::Snow
    } else if has(&["bucket", "attachment", "hammer", "rotor", "thumb", "grapple", "coupler"]) {
        Cat::Attachments
    } else if has(&["dozer", "komatsu_d", "d8t", "d11"]) {
        Cat::Dozers
    } else if has(&["excavator", "hitachi_zx", "zx"]) {
        Cat::Excavators
    } else if has(&["loader", "skid"]) {
        Cat::Loaders
    } else if has(&["grader", "paver", "roller", "scraper"]) {
        Cat::Grading
    } else if has(&["truck", "hauler", "trailer", "peterbilt", "kenworth"]) {
        Cat::Trucks
    } else if has(&["bike", "atv", "car", "boat", "buggy"]) {
        Cat::Light
    } else if has(&["map", "valley", "creek", "quarry", "track", "ridge", "pass"]) {
        Cat::Maps
    } else if has(&["sound", "texture", "shader", "finish", "skin"]) {
        Cat::Look
    } else {
        Cat::Tools
    }
}

/// The name of one of a mod's 3D models, without the words every one of them shares: "lowe_trailer_boat.mesh" beside
/// "lowe_boat.mesh" is "Trailer and boat", not "lowe trailer boat". `whole` stands for a model that is the mod itself.
pub fn model_name(mesh: &str, all: &[&str], whole: &str) -> String {
    let stem = |n: &str| n.trim_end_matches(".mesh").split('_').map(str::to_string).collect::<Vec<_>>();
    let words = stem(mesh);
    let shared = if all.len() < 2 { 0 } else {
        (0..words.len()).take_while(|&i| all.iter().all(|n| stem(n).get(i) == Some(&words[i]))).count()
    };
    let rest = &words[shared..];
    if rest.is_empty() {
        return whole.to_string();
    }
    if rest == ["trailer", "boat"] {
        return "Trailer and boat".to_string();
    }
    let text = rest.join(" ");
    let mut c = text.chars();
    let first = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    first.split(' ').map(|w| if w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic()) { w.to_uppercase() } else { w.to_string() }).collect::<Vec<_>>().join(" ")
}

/// Where a mod's models came from, in a few words, from its card's `source` note (the whole note is on hover).
pub fn origin(source: &str) -> String {
    let s = source.to_lowercase();
    for (word, from) in [("farming simulator 25", "From Farming Simulator 25"), ("farming simulator 22", "From Farming Simulator 22"),
                         ("farming simulator 19", "From Farming Simulator 19"), ("farming simulator", "From Farming Simulator"), ("fs25", "From Farming Simulator 25"),
                         ("fs22", "From Farming Simulator 22"), ("fs miner", "From Farming Simulator"), ("beamng", "From BeamNG.drive"), ("roadcraft", "From RoadCraft"),
                         ("mudrunner", "From MudRunner"), ("demo", "From the game's demo"), ("shared with permission", "Shared by its author")] {
        if s.contains(word) {
            return from.to_string();
        }
    }
    if s.contains("original") || s.contains("built in code") || s.contains("this mod") {
        "Made for these mods".to_string()
    } else if s.contains("private") || s.contains("local") {
        "Private import".to_string()
    } else {
        "Someone else's work".to_string()
    }
}

/// A name to read: a card whose name is only its id with capitals ("Kx080 Tools") gets model numbers and makers written
/// as their makers write them. A name the author gave stays as it is.
pub fn title(id: &str, name: &str) -> String {
    let known = match id {
        "d8t" => "Cat D8T",
        "crf450r" => "Honda CRF450R",
        "ford_eseries" => "Ford E-Series",
        "ford_f350" => "Ford F-350",
        "peterbilt379" => "Peterbilt 379",
        "bobcat863" => "Bobcat 863",
        "brm_gloth4" => "BRM Gloth 4",
        "demo_machine_meshes" => "Demo machines",
        _ => "",
    };
    // the D11's card names it without its maker
    if id == "dozer_rmc_d11" && name == "D11" {
        return "Cat D11".to_string();
    }
    if name != crate::core::pretty(id) {
        return name.to_string();
    }
    if !known.is_empty() {
        return known.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for w in name.split(' ') {
        let low = w.to_lowercase();
        out.push(if low.chars().any(|c| c.is_ascii_digit()) && low.chars().any(|c| c.is_ascii_alphabetic()) || matches!(low.as_str(), "jcb" | "brm" | "fs" | "pbr" | "dt" | "mx" | "xl") {
            low.to_uppercase()
        } else if out.is_empty() || w.len() > 3 && matches!(low.as_str(), "leitwolf" | "komatsu" | "kobelco" | "liebherr" | "kubota" | "volvo" | "kenworth" | "likufix" | "wolf") {
            w.to_string()
        } else {
            low
        });
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_known_id_is_on_one_shelf_only() {
        let mut seen = std::collections::BTreeSet::new();
        for (_, ids) in KNOWN {
            for id in *ids {
                assert!(seen.insert(*id), "{id} is on two shelves");
            }
        }
    }
    #[test]
    fn families_are_found_by_their_words() {
        for (id, want) in [("dozer_snowcat_pb800", Cat::Snow), ("dozer_xl", Cat::Dozers), ("komatsu_d375a", Cat::Dozers), ("dtv_dozer_d8t_black", Cat::Dozers),
                           ("hitachi_zx870lc", Cat::Excavators), ("screening_bucket", Cat::Attachments), ("someones_thing", Cat::Tools)] {
            assert_eq!(of(id, ""), want, "{id}");
        }
    }
    #[test]
    fn models_and_origins_are_said_in_words() {
        let all = ["lowe_trailer_boat.mesh", "lowe_boat.mesh", "lowe_trailer.mesh"];
        assert_eq!(all.map(|m| model_name(m, &all, "Lowe")), ["Trailer and boat", "Boat", "Trailer"]);
        assert_eq!(origin("Farming Simulator 22 mod: Cat 637K (model converted)"), "From Farming Simulator 22");
        assert_eq!(origin("demo data.pack 26690600, machines/*.mesh"), "From the game's demo");
        assert_eq!(title("brm_gloth4", "Brm Gloth4"), "BRM Gloth 4");
        assert_eq!(title("dozer_rmc_d11", "D11"), "Cat D11");
    }
    #[test]
    fn a_given_name_is_kept_and_a_made_one_is_tidied() {
        assert_eq!(title("sk480_speed", "Kobelco SK480 hydraulic speed"), "Kobelco SK480 hydraulic speed");
        assert_eq!(title("kx080_tools", "Kx080 Tools"), "KX080 tools");
        assert_eq!(title("jcb_220x", "Jcb 220x"), "JCB 220X");
        assert_eq!(title("cat_d7", "Cat D7"), "Cat D7");
    }
}
