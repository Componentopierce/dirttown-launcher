//! Stage the optional settling profile inside the existing Spawner transaction.
use super::*;

const ID: &str = "dt_loose_soil";
const META: &str = include_str!("../../../assets/loose-soil/mod.toml");
const GRAINS: &str = include_str!("../../../assets/loose-soil/grains.toml");
const PROFILE: &str = "builds/27366926/grains.toml";

fn conflicts(game: &Path, id: &str) -> bool {
    if matches!(id, "dt_site_performance" | "valley_soil") {
        return true;
    }
    // Treat unknown or unsafe layouts conservatively. Never follow links.
    if id.is_empty() || id.contains(['/', '\\', ':']) || id == "." || id == ".." {
        return true;
    }
    [
        PROFILE,
        "grains.toml",
        "data/grains.toml",
        "builds/27366926/data/grains.toml",
    ]
    .iter()
    .any(|rel| match checked(game, &format!("mods/{id}/{rel}")) {
        Ok(p) => p.exists(),
        Err(_) => true,
    })
}

pub(super) fn stage(
    game: &Path,
    stage: &Path,
    order: &mut String,
    paths: &mut Vec<String>,
) -> Res<&'static str> {
    let mut doc = order.parse::<toml_edit::DocumentMut>().map_err(err)?;
    if let Some(off) = doc.get("off") {
        if off
            .as_array()
            .ok_or("Invalid disabled mod list")?
            .iter()
            .filter_map(|v| v.as_str())
            .any(|id| id == ID || id == "dt_tools")
        {
            return Ok("Loose Soil left off.");
        }
    }
    let on = doc
        .get_mut("order")
        .and_then(|v| v.as_array_mut())
        .ok_or("Invalid load order")?;
    let ids: Vec<_> = on.iter().filter_map(|v| v.as_str()).collect();
    if ids.contains(&ID) || !ids.contains(&"dt_tools") {
        return Ok("Existing soil settings preserved.");
    }
    if game.join("mods").join(ID).symlink_metadata().is_ok()
        || checked(game, "mods/.installed/dt_loose_soil.toml")?.exists()
        || ids.iter().any(|id| conflicts(game, id))
    {
        return Ok("Existing soil settings preserved.");
    }
    for (name, content) in [("mod.toml", META), (PROFILE, GRAINS)] {
        let rel = format!("mods/{ID}/{name}");
        checked(game, &rel)?;
        let file = stage.join(&rel);
        fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
        fs::write(file, content.replace("\r\n", "\n")).map_err(err)?;
        paths.push(rel);
    }
    on.push(ID);
    *order = doc.to_string();
    Ok("Loose Soil enabled.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn soil_preserves_existing_mods_and_disables() {
        let root = tempfile::tempdir().unwrap();
        let existing = root.path().join("mods/own").join(PROFILE);
        fs::create_dir_all(existing.parent().unwrap()).unwrap();
        fs::write(existing, "sleep_ticks = 7").unwrap();
        for text in [
            "order=['dt_tools','own']",
            "order=['dt_tools','dt_site_performance']",
            "order=['dt_tools','valley_soil']",
            "order=['dt_tools']\noff=['dt_loose_soil']",
            "order=['dt_tools','dt_loose_soil']",
            "order=[]",
            "order=['dt_tools','../escape']",
        ] {
            let mut order = text.to_string();
            let mut changes = vec![];
            stage(root.path(), root.path(), &mut order, &mut changes).unwrap();
            assert!(changes.is_empty());
            assert_eq!(order, text);
        }
    }
    #[test]
    fn soil_install_is_repeatable_and_matches_valley_settings() {
        let root = tempfile::tempdir().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let mut order = "order=['dt_tools','other']\noff=['dt_site_performance']".to_string();
        let mut changes = vec![];
        for _ in 0..2 {
            stage(root.path(), staging.path(), &mut order, &mut changes).unwrap();
        }
        assert_eq!(changes.len(), 2);
        let cfg: toml::Table = GRAINS.parse().unwrap();
        assert_eq!(cfg["sleep_ticks"].as_integer(), Some(2));
        assert_eq!(cfg["deposit"]["still_s"].as_float(), Some(0.05));
        assert_eq!(cfg["deposit"]["max_per_cell"].as_integer(), Some(8));
        assert_eq!(cfg["substeps"].as_integer(), Some(8));
        assert_eq!(
            META.parse::<toml::Table>().unwrap()["id"].as_str(),
            Some(ID)
        );
        assert_eq!(order.matches(ID).count(), 1);
        assert!(order.contains("off=['dt_site_performance']"));
    }
}
