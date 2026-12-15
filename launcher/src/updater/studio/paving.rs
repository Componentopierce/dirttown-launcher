//! Separate asphalt finish for the tested Easy Mode material set.
//! Only the official parent's exact material table is compatible.
use super::*;

const ID: &str = "ap655f_finish";
const BASE: &str = "mods/easy_mode/mod.dtenc";
const PARENT: &str = "b4e52e52aa0ca737041ec928b0d29528edafc799b3d5d48ed83fbc2bb3527013";
const PARTS: [(&str, u64, &str); 2] = [
    (
        "mods/ap655f_finish/mod.toml",
        86,
        "dd2599c2be14a29cc22bbd8ed01ff6475ea0b6dea5887586ab23c50952d01aa2",
    ),
    (
        "mods/ap655f_finish/mod.dtenc",
        2214,
        "0cca9437d3f8c1cc8d61d7decbe1eb6a8dda58b50d8786e17fad3ff48543f124",
    ),
];
pub(super) fn asset(rel: &str) -> bool {
    PARTS.iter().any(|(path, _, _)| *path == rel)
}
fn enabled(text: &str) -> Res<Option<String>> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    if doc
        .get("off")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(ID)))
    {
        return Ok(None);
    }
    let order = doc
        .get_mut("order")
        .and_then(|o| o.as_array_mut())
        .ok_or("Invalid load order")?;
    for id in ["cat_ap655f", "dt_tools", "easy_mode"] {
        if !order.iter().any(|v| v.as_str() == Some(id)) {
            return Ok(None);
        }
    }
    if !order.iter().any(|v| v.as_str() == Some(ID)) {
        order.push(ID);
        return Ok(Some(doc.to_string()));
    }
    Ok(Some(text.to_owned()))
}
pub(super) fn plan(
    game: &Path,
    order: &mut String,
    changes: &mut Vec<(String, u64, &'static str)>,
) -> Res<&'static str> {
    let Some(next) = enabled(order)? else {
        return Ok("AP655F finish disabled.");
    };
    let parent = checked(game, BASE)?;
    if !parent.is_file() || sha_file(&parent)? != PARENT {
        return Ok("AP655F finish skipped. Easy Mode differs from the supported pack.");
    }
    let root = game.join("mods").join(ID);
    if root.exists() {
        if !plain_dir(&root)
            || fs::read_dir(&root).map_err(err)?.any(|f| {
                !f.is_ok_and(|f| PARTS.iter().any(|(path, _, _)| game.join(path) == f.path()))
            })
        {
            return Ok("Custom AP655F finish preserved.");
        }
    }
    let mut add = Vec::new();
    for (rel, n, h) in PARTS {
        let path = checked(game, rel)?;
        if !path.exists() {
            add.push((rel.to_owned(), n, h));
        } else if sha_file(&path)? != h {
            return Ok("Custom AP655F finish preserved.");
        }
    }
    *order = next;
    changes.extend(add);
    Ok("AP655F finish enabled.")
}
pub(super) fn pending(game: &Path) -> bool {
    let Ok(mut text) = checked(game, ORDER).and_then(|p| fs::read_to_string(p).map_err(err)) else {
        return false;
    };
    let before = text.clone();
    let mut changes = Vec::new();
    plan(game, &mut text, &mut changes).is_ok() && (!changes.is_empty() || before != text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asphalt_preserves_user_choices() {
        let text = "order=['dt_tools','easy_mode','cat_ap655f']";
        let first = enabled(text).unwrap().unwrap();
        assert_eq!(enabled(&first).unwrap().unwrap(), first);
        assert!(enabled(&format!("{text}\noff=['ap655f_finish']"))
            .unwrap()
            .is_none());
        for parent in ["dt_tools", "easy_mode", "cat_ap655f"] {
            assert!(enabled(&text.replace(parent, "other")).unwrap().is_none());
        }
        assert!(!asset("mods/ap655f_finish/custom.toml"));
    }
}
