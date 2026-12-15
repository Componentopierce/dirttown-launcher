//! Keep the canonical spawner ID, mesh and rig. Apply only the tested physics
//! delta to the pinned official XL, in a separate, reversible override.
use super::*;
const BASE: &str = "mods/dozer_xl/machines/dozer_xl.toml";
const ID: &str = "xl_traction";
const MOD: &str = "mods/xl_traction/mod.toml";
const MACHINE: &str = "mods/xl_traction/machines/dozer_xl.toml";
const STOCK: &str = "51e22c2e7ec8a671a49c3ba893fef529fe4f42d031a82972754ceae2233647ab";
const TUNED: &str = "a4eb849e31d2679a40001e31af5433c0f9eb05903fe0f35efe5dcde5f6f1f43c";
const MOD_1551: &str = "dfd3d473a13c6b504b59eaa90c7f090a0efca5537ca3116de602d0075d50a093";
const TUNE_1551: &str = "1bb307eba3f0ccfaa860c4276564331f3573423962d224d3960d57f3b1e2c216";
const PREVIOUS_MOD: &str = "2004c919863676f9af40b98e0c7286181662e5d57d6f1d4e86cc5f35b72977c8";
const PREVIOUS_TUNE: &str = "c1f47d82c4e8cf788d366c6c9a4e8f88f29956d8be16eb70713b0facaa8d77ea";

fn tune(base: &str) -> String {
    let mut section = "";
    let mut output =
        String::from("# Dozer XL six-speed tuning. Only the XL configuration is overridden.\r\n");
    for line in base.lines().skip_while(|l| *l != "[body]") {
        if line.starts_with('[') {
            section = line.trim_matches(['[', ']']);
        }
        let key = line.split('=').next().unwrap().trim();
        output.push_str(match (section, key) {
            ("body", "com_y") => "com_y = -0.91",
            ("wheels", "width") => "width = 1.65",
            ("wheels", "seat") => "seat = 0.0",
            ("wheels", "wear") => "wear = 0",
            ("wheels", "flat_length") => "flat_length = 1.05",
            ("wheels", "shear_gain") => "shear_gain = 0.0",
            ("tracks", "longitudinal_friction") => "longitudinal_friction = 5.25",
            ("tracks", "lateral_friction") => "lateral_friction = 1.25",
            ("drive", "rimpull") => "rimpull = 3850000",
            ("drive", "stroke_s") => "stroke_s = 1.0",
            ("drive", "brake_rise_s") => "brake_rise_s = 0.23",
            ("drive", "power") => "power = 4450000",
            ("drive", "top_speed") => "top_speed = 8.0",
            ("drive", "ranges") => "ranges = [0.2, 0.38, 0.55, 0.7, 0.85, 1.0]",
            ("drive", "range_rpm") => "range_rpm = [1350, 1550, 1750, 1900, 2050, 2200]",
            ("drive", "load_push") => "load_push = 1.0",
            ("arm", "lift_start_deg") => "lift_start_deg = 2.0",
            ("soil", "compact_depth") => "compact_depth = 0.01",
            _ => line,
        });
        output.push_str("\r\n");
    }
    output
}

fn enabled(text: &str) -> Res<Option<String>> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    if doc.get("off").and_then(|a| a.as_array()).is_some_and(|a| {
        a.iter()
            .any(|v| matches!(v.as_str(), Some(ID | "dozer_xl")))
    }) {
        return Ok(None);
    }
    let on = doc
        .get_mut("order")
        .and_then(|v| v.as_array_mut())
        .ok_or("Invalid load order")?;
    let Some(parent) = on.iter().position(|s| s.as_str() == Some("dozer_xl")) else {
        return Ok(None);
    };
    if on
        .iter()
        .position(|s| s.as_str() == Some(ID))
        .is_none_or(|i| i < parent)
    {
        on.retain(|v| v.as_str() != Some(ID));
        on.push(ID);
        return Ok(Some(doc.to_string()));
    }
    Ok(Some(text.to_owned()))
}
// Upgrade only published versions, including standalone copies. Personal
// changes to either file leave the entire package untouched.
fn previous(rel: &str, hash: &str) -> bool {
    matches!(
        (rel, hash),
        (MOD, PREVIOUS_MOD | MOD_1551) | (MACHINE, PREVIOUS_TUNE | TUNE_1551)
    )
}

pub(super) fn pending(game: &Path) -> bool {
    let Ok(path) = checked(game, BASE) else {
        return false;
    };
    if !path.is_file() || sha_file(&path).as_deref() != Ok(STOCK) {
        return false;
    }
    let Ok(text) = checked(game, ORDER).and_then(|p| fs::read_to_string(p).map_err(err)) else {
        return false;
    };
    let Ok(Some(next)) = enabled(&text) else {
        return false;
    };
    plan(game, &path).is_ok_and(|updates| updates.is_some_and(|v| !v.is_empty() || next != text))
}

fn plan(game: &Path, parent: &Path) -> Res<Option<Vec<(&'static str, String)>>> {
    let tuned = tune(&fs::read_to_string(parent).map_err(err)?);
    if sha_bytes(tuned.as_bytes()) != TUNED {
        return Err(err("Unexpected Dozer XL tuning output"));
    }
    let metadata = include_str!("xl.toml")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    let files = [(MOD, metadata), (MACHINE, tuned)];
    let mut updates = Vec::new();
    for (rel, data) in files {
        let path = checked(game, rel)?;
        if path.exists() {
            let hash = sha_file(&path)?;
            if hash == sha_bytes(data.as_bytes()) {
                continue;
            }
            if !previous(rel, &hash) {
                return Ok(None);
            }
        }
        updates.push((rel, data));
    }
    Ok(Some(updates))
}
pub(super) fn stage(
    game: &Path,
    stage: &Path,
    order: &mut String,
    paths: &mut Vec<String>,
) -> Res<&'static str> {
    let Some(next) = enabled(order)? else {
        return Ok("Dozer XL tuning disabled.");
    };
    let parent = checked(game, BASE)?;
    if !parent.is_file() || sha_file(&parent)? != STOCK {
        return Ok("Six Speed skipped. Install the official Dozer XL first.");
    }
    let Some(updates) = plan(game, &parent)? else {
        return Ok("Six Speed skipped. Your existing xl_traction files differ and were kept.");
    };
    for (rel, data) in updates {
        let file = stage.join(rel);
        fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
        fs::write(file, data).map_err(err)?;
        paths.push(rel.to_string());
    }
    *order = next;
    Ok("Dozer XL Six Speed enabled.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xl_order_and_opt_out() {
        assert!(enabled("off=[]").is_err());
        for text in [
            "order=[]",
            "order=['dozer_xl']\noff=['xl_traction']",
            "order=[]\noff=['dozer_xl']",
        ] {
            assert!(enabled(text).unwrap().is_none());
        }
        for text in [
            "order=['dozer_xl','mine']",
            "order=['xl_traction','dozer_xl','mine']",
        ] {
            let once = enabled(text).unwrap().unwrap();
            assert_eq!(enabled(&once).unwrap().unwrap(), once);
            assert_eq!(once.matches(ID).count(), 1);
            assert!(once.find("dozer_xl").unwrap() < once.find(ID).unwrap());
            assert!(once.contains("mine"));
        }
    }
    #[test]
    fn xl_preserves_factory_arm_travel_and_hydraulics() {
        let stock="[body]\ncom_y = -0.72\n[arm]\nlift_start_deg = 0.0\nlift_min_deg = -16\nlift_max_deg = 25\nlift_rate = 0.4\nhold_gain = 16\nlift_force = 1488000\nfloat_force = 33500\n";
        let t = tune(stock).parse::<toml::Table>().unwrap();
        let mut expected = stock.parse::<toml::Table>().unwrap();
        expected["arm"]["lift_start_deg"] = toml::Value::Float(2.0);
        assert_eq!(t["arm"], expected["arm"]);
        assert!(previous(MACHINE, TUNE_1551));
        assert!(previous(MOD, MOD_1551));
        assert!(previous(MACHINE, PREVIOUS_TUNE));
        assert!(previous(MOD, PREVIOUS_MOD));
        assert!(!previous(MOD, PREVIOUS_TUNE));
        assert!(!previous(MACHINE, "custom"));
    }
    #[test]
    fn xl_clean_grade_contact() {
        let t = tune(
            "[body]\n[wheels]\nseat = 0.002\nflat_length = 0.71\n[soil]\ncompact_depth = 0.6\n",
        )
        .parse::<toml::Table>()
        .unwrap();
        assert_eq!(t["wheels"]["seat"].as_float(), Some(0.0));
        assert_eq!(t["wheels"]["flat_length"].as_float(), Some(1.05));
        assert_eq!(t["soil"]["compact_depth"].as_float(), Some(0.01));
    }
    #[test]
    fn xl_keeps_other_sections() {
        let s=tune("[body]\ncom_y = 0\n[wheels]\nwidth = 1\n[blade]\nwidth = 6.12\n[drive]\ntop_speed = 4.2\n");
        let t = s.parse::<toml::Table>().unwrap();
        assert_eq!(t["blade"]["width"].as_float(), Some(6.12));
        assert_eq!(t["wheels"]["width"].as_float(), Some(1.65));
        assert_eq!(t["drive"]["top_speed"].as_float(), Some(8.0));
    }
}
