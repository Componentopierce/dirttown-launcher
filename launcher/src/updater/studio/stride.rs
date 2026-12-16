//! Stage the optional movement profile inside the existing Spawner transaction.
use super::*;

const ID: &str = "dt_smooth_stride";
const META: &str = include_str!("../../../assets/stride/mod.toml");
const AVATAR: &str = include_str!("../../../assets/stride/avatar.toml");
const PROFILE: &str = "builds/27366926/avatar.toml";

fn conflicts(game: &Path, id: &str) -> bool {
    // Treat unknown or unsafe layouts conservatively. Never follow links.
    if id.is_empty() || id.contains(['/', '\\', ':']) || id == "." || id == ".." {
        return true;
    }
    [
        PROFILE,
        "avatar.toml",
        "data/avatar.toml",
        "builds/27366926/data/avatar.toml",
    ]
    .iter()
    .any(|rel| match checked(game, &format!("mods/{id}/{rel}")) {
        Ok(p) => p.exists(),
        Err(_) => true,
    })
}

pub(super) fn pending(game: &Path) -> bool {
    if game.join("mods").join(ID).symlink_metadata().is_ok() {
        return false;
    }
    checked(game, ORDER)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .is_some_and(|text| eligible(game, &text).unwrap_or(false))
}

fn eligible(game: &Path, order: &str) -> Res<bool> {
    let mut doc = order.parse::<toml_edit::DocumentMut>().map_err(err)?;
    if let Some(off) = doc.get("off") {
        if off
            .as_array()
            .ok_or("Invalid disabled mod list")?
            .iter()
            .filter_map(|v| v.as_str())
            .any(|id| id == ID || id == "dt_tools")
        {
            return Ok(false);
        }
    }
    let on = doc
        .get_mut("order")
        .and_then(|v| v.as_array_mut())
        .ok_or("Invalid load order")?;
    let ids: Vec<_> = on.iter().filter_map(|v| v.as_str()).collect();
    if ids.contains(&ID) || !ids.contains(&"dt_tools") {
        return Ok(false);
    }
    if game.join("mods").join(ID).symlink_metadata().is_ok()
        || checked(game, "mods/.installed/dt_smooth_stride.toml")?.exists()
        || ids.iter().any(|id| conflicts(game, id))
    {
        return Ok(false);
    }
    Ok(true)
}

pub(super) fn stage(
    game: &Path,
    stage: &Path,
    order: &mut String,
    paths: &mut Vec<String>,
) -> Res<&'static str> {
    if !eligible(game, order)? {
        return Ok("Existing movement settings preserved.");
    }
    let mut doc = order.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let on = doc
        .get_mut("order")
        .and_then(|v| v.as_array_mut())
        .ok_or("Invalid load order")?;
    for (name, content) in [("mod.toml", META), (PROFILE, AVATAR)] {
        let rel = format!("mods/{ID}/{name}");
        checked(game, &rel)?;
        let file = stage.join(&rel);
        fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
        fs::write(file, content.replace("\r\n", "\n")).map_err(err)?;
        paths.push(rel);
    }
    on.push(ID);
    *order = doc.to_string();
    Ok("Smooth Stride enabled.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stride_respects_off_and_custom_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("mods/custom")).unwrap();
        fs::write(root.join("mods/custom/avatar.toml"), "custom").unwrap();
        for text in [
            "order=['dt_tools','custom']",
            "order=['dt_tools','dt_smooth_stride']",
            "order=['dt_tools']\noff=['dt_smooth_stride']",
            "order=[]",
            "order=['../bad','dt_tools']",
        ] {
            assert!(!eligible(root, text).unwrap());
        }
        fs::create_dir(root.join("mods/dt_smooth_stride")).unwrap();
        assert!(!eligible(root, "order=['dt_tools']").unwrap());
    }
    #[test]
    fn stride_is_repeatable() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let mut order = "order=['dt_tools','other']\noff=['mine']".to_string();
        let mut paths = Vec::new();
        fs::create_dir_all(root.join("mods")).unwrap();
        fs::write(root.join(ORDER), &order).unwrap();
        assert!(pending(root));
        for _ in 0..2 {
            stage(root, root, &mut order, &mut paths).unwrap();
        }
        assert!(!pending(root));
        assert_eq!(paths.len(), 2);
        assert_eq!(order.matches(ID).count(), 1);
        assert!(order.contains("off=['mine']"));
        let avatar = AVATAR.parse::<toml::Table>().unwrap();
        assert_eq!(avatar["walk"]["speed"].as_float(), Some(4.65));
        assert_eq!(avatar["walk"]["jump_speed"].as_float(), Some(4.2));
        assert_eq!(
            META.parse::<toml::Table>().unwrap()["id"].as_str(),
            Some(ID)
        );
    }
}
