//! Asset-only companion. Preserve existing local installs and explicit disabled entries.
use super::*;
use std::collections::BTreeSet;
const PACK: &str = "Snowcats-High-Pass-27535554.zip";
const DIGEST: &str = "a5b6f00683373d1a165a5e20dd7d3292333a29d8d979d0185d238084b07b2ab7";
const FILES: &str = include_str!("high_pass.tsv");
const SITE: &str = "three_pines_high_pass";
const PARKED: &str = "dozer_snowcat_pb600";

fn plan(game: &Path, text: &str) -> Res<(String, BTreeSet<&'static str>)> {
    let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
    let off = doc
        .get("off")
        .map(|v| v.as_array().ok_or("Invalid off list"))
        .transpose()?;
    let disabled = |id: &str| off.is_some_and(|list| list.iter().any(|v| v.as_str() == Some(id)));
    let on = doc
        .get("order")
        .and_then(|v| v.as_array())
        .ok_or("Invalid load order")?;
    let active = |id: &str| on.iter().any(|v| v.as_str() == Some(id));
    let mut add = BTreeSet::new();
    if !active("dt_tools") || disabled("dt_tools") {
        return Ok((text.into(), add));
    }
    for line in FILES.lines() {
        let rel = line.split('\t').nth(2).unwrap();
        let Some(id) = rel
            .strip_prefix("mods/")
            .and_then(|r| r.strip_suffix("/mod.toml"))
        else {
            continue;
        };
        if disabled(id)
            || active(id)
            || checked(game, rel)?.parent().unwrap().exists()
            || checked(game, &format!("mods/.installed/{id}.toml"))?.exists()
        {
            continue;
        }
        add.insert(id);
    }
    if disabled(PARKED)
        || !(add.contains(PARKED)
            || active(PARKED) && checked(game, &format!("mods/{PARKED}/mod.toml"))?.is_file())
    {
        add.remove(SITE);
    }
    for id in &add {
        doc["order"].as_array_mut().unwrap().push(*id);
    }
    Ok((doc.to_string(), add))
}
pub(super) fn stage(
    game: &Path,
    root: &Path,
    order: &mut String,
    paths: &mut Vec<String>,
    pr: &Progress,
    cancel: &AtomicBool,
) -> Res<String> {
    let (next, add) = plan(game, order)?;
    if add.is_empty() {
        return Ok("Existing snowcat and map choices preserved.".into());
    }
    let path = cached(game, pr, cancel, PACK, "v1.5.75", 105660457, DIGEST)?;
    let mut z = zip::ZipArchive::new(fs::File::open(path).map_err(err)?).map_err(err)?;
    for row in FILES.lines() {
        let mut c = row.split('\t');
        let hash = c.next().unwrap();
        let n = c.next().unwrap().parse::<u64>().map_err(err)?;
        let rel = c.next().unwrap();
        if !add.contains(rel.split('/').nth(1).unwrap()) {
            continue;
        }
        super::super::repair::cancelled(cancel)?;
        if checked(game, rel)?.exists() {
            return Err(format!("File appeared during installation: {rel}"));
        }
        let mut entry = z.by_name(rel).map_err(err)?;
        if entry.size() != n {
            return Err(format!("Wrong size for {rel}"));
        }
        let dst = root.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
        let len = std::io::copy(&mut entry, &mut fs::File::create_new(&dst).map_err(err)?)
            .map_err(err)?;
        if len != n || sha_file(&dst)? != hash {
            return Err(format!("Invalid High Pass file {rel}"));
        }
        paths.push(rel.into());
    }
    *order = next;
    let count = add.iter().filter(|&&id| id != SITE).count();
    Ok(format!(
        "Added {count} snowcat models. {}",
        if add.contains(SITE) {
            "Three Pines High Pass installed."
        } else {
            "Existing map choices preserved."
        }
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_pass_preserves_existing_mods_and_disabled_cats() {
        let t = tempfile::tempdir().unwrap();
        let g = t.path();
        fs::create_dir_all(g.join("mods/dozer_snowcat_husky")).unwrap();
        let (s, a) = plan(
            g,
            "order=['dt_tools','three_pines']\noff=['dozer_snowcat_pb600']",
        )
        .unwrap();
        assert_eq!(a.len(), 6);
        assert!(!a.contains(SITE));
        assert!(!a.contains(PARKED));
        assert!(!a.contains("dozer_snowcat_husky"));
        assert!(plan(g, &s).unwrap().1.is_empty());
    }
    #[test]
    fn high_pass_fresh_install() {
        let t = tempfile::tempdir().unwrap();
        let (s, a) = plan(t.path(), "order=['dt_tools']").unwrap();
        assert_eq!(a.len(), 9);
        assert_eq!(FILES.lines().count(), 59);
        assert!(s.find(PARKED) < s.find(SITE));
        assert!(plan(t.path(), &s).unwrap().1.is_empty());
        assert!(plan(t.path(), "order=[]").unwrap().1.is_empty());
    }
}
