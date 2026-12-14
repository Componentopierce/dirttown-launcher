//! Opt-in downloads are kept separate from the stable self-updater.
use super::*;
fn choose(list: &[serde_json::Value], beta: bool) -> Option<(String, Asset)> {
    list.iter()
        .filter_map(|v| {
            if v["draft"] == true || v["prerelease"].as_bool() != Some(beta) {
                return None;
            }
            let tag = v["tag_name"].as_str()?;
            if tag.ends_with("-packs") || parse_version(tag).is_none() {
                return None;
            }
            let asset = assets_of(v, None).0?;
            if !asset.url.starts_with(
                "https://github.com/Componentopierce/dirttown-launcher/releases/download/",
            ) || asset.sha256.is_none()
                || asset.size == 0
            {
                return None;
            }
            Some((tag.into(), asset))
        })
        .next()
}
pub(crate) fn fetch(beta: bool, folder: &Path, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    let url = LATEST.replace("/releases/latest", "/releases?per_page=100");
    let resp = agent()
        .get(&url)
        .set("User-Agent", &ua())
        .call()
        .map_err(|e| e.to_string())?;
    let releases: Vec<serde_json::Value> =
        serde_json::from_reader(resp.into_reader()).map_err(|e| e.to_string())?;
    let (tag, a) = choose(&releases, beta)
        .ok_or("No verified launcher download on this channel in the latest 100 releases.")?;
    let dest = folder.join(if beta {
        "DirtTown-Beta"
    } else {
        "DirtTown-Stable"
    });
    fs::create_dir(&dest).map_err(|e| format!("Pick a fresh download folder. {e}"))?;
    let result = download(&a, &dest.join(EXE_ASSET), pr, cancel);
    if result.is_err() {
        let _ = fs::remove_dir(&dest);
    }
    result?;
    Ok(format!(
        "{tag} verified and saved to {}. Your current launcher is unchanged.",
        dest.display()
    ))
}
#[test]
fn beta_never_falls_back_to_stable() {
    let stable = serde_json::json!({"tag_name":"v1.5.45","prerelease":false,"assets":[{"name":EXE_ASSET,"size":123,"digest":"sha256:abc","browser_download_url":"https://github.com/Componentopierce/dirttown-launcher/releases/download/v1.5.45/DirtTownLauncher.exe"}]});
    assert!(choose(&[stable.clone()], true).is_none());
    assert!(choose(&[stable], false).is_some());
}
