//! Prepare first-time vehicle subscriptions before the game indexes its mods.
//! Dirt Town owns existing snapshots, updates and all activation switches.
use super::*;

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

fn copy_tree(
    from: &Path,
    into: &Path,
    bytes: &mut u64,
    entries: &mut usize,
    depth: usize,
) -> io::Result<()> {
    if depth > 16 || !regular(from, true)? {
        return Err(invalid());
    }
    for e in fs::read_dir(from)? {
        *entries = entries.checked_sub(1).ok_or_else(invalid)?;
        let e = e?;
        let src = e.path();
        let name = e.file_name();
        let label = name.to_str().ok_or_else(invalid)?;
        if label.contains(':') || label.ends_with(['.', ' ']) {
            return Err(invalid());
        }
        let dst = into.join(name);
        if regular(&src, true)? {
            fs::create_dir(&dst)?;
            copy_tree(&src, &dst, bytes, entries, depth + 1)?;
        } else {
            if !regular(&src, false)? {
                return Err(invalid());
            }
            let ext = src
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(
                ext.as_str(),
                "toml"
                    | "mesh"
                    | "luau"
                    | "wav"
                    | "ogg"
                    | "mp3"
                    | "flac"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "dds"
                    | "mips"
                    | "txt"
                    | "md"
                    | "json"
                    | "webp"
                    | "skin"
                    | "anim"
            ) {
                return Err(invalid());
            }
            let f = fs::File::open(&src)?;
            let len = f.metadata()?.len();
            *bytes = bytes.checked_sub(len).ok_or_else(invalid)?;
            let mut out = fs::File::create_new(&dst)?;
            if io::copy(&mut f.take(len + 1), &mut out)? != len {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn vehicle_card(dir: &Path, id: &str) -> Option<()> {
    let mut scanner = Scan {
        out: Inventory::default(),
        left: MAX_TOTAL,
        labels_left: 0,
    };
    let card = scanner.table(&dir.join("mod.toml"))?;
    if card.get("id")?.as_str()? != id || card.get("format")?.as_integer()? != 2 {
        return None;
    }
    for row in card.get("item")?.as_array()? {
        let rel = row.get("file")?.as_str()?.replace('\\', "/");
        if rel.contains(':') || rel.split('/').any(|s| matches!(s, "" | "." | "..")) {
            return None;
        }
        let path = dir.join(rel);
        scanner.table(&path)?.get("model")?.as_table()?;
    }
    Some(())
}

fn import(home: &Path, root: &Path, inv: &Inventory) -> io::Result<usize> {
    if inv.safe || inv.unreadable || !inv.missing.is_empty() || !regular(home, true)? {
        return Ok(0);
    }
    let account = home
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|a| *a > 0)
        .ok_or_else(invalid)?;
    let content = root.join("content");
    let source = content.join("5275590");
    let manifest = root.join("appworkshop_5275590.acf");
    for dir in [root, &content, &source] {
        if !regular(dir, true)? {
            return Ok(0);
        }
    }
    if !regular(&manifest, false)? || manifest.metadata()?.len() > MAX_ACF as u64 {
        return Ok(0);
    }
    let raw = fs::read_to_string(&manifest)?;
    let items = steam_records(&raw).ok_or_else(invalid)?;
    let base = home.join("workshop-mods");
    let mut count = 0;
    let mut left = 2_u64 << 30;
    let mut entries = 16384;
    for m in &inv.mods {
        let Some(id) = m.workshop_id else { continue };
        let Some(item) = items.get(&id) else { continue };
        let Some(mut bytes) = item.bytes.filter(|n| *n > 0 && *n <= left) else {
            continue;
        };
        if item.owner != Some(account)
            || item.installed.is_none()
            || item.latest != item.installed
            || m.enabled.is_some()
            || !m.pending
            || m.shadowed
            || inv.paused.contains(&m.id)
            || m.items.is_empty()
            || m.issues
                .iter()
                .any(|s| !s.starts_with("Steam has the files."))
            || m.path != source.join(id.to_string())
            || !regular(&m.path, true).unwrap_or(false)
        {
            continue;
        }
        let dest = base.join(id.to_string());
        if dest.symlink_metadata().is_ok() {
            continue;
        }
        left -= bytes;
        let tmp = tempfile::Builder::new()
            .prefix(".vehicle-")
            .tempdir_in(home)?;
        if copy_tree(&m.path, tmp.path(), &mut bytes, &mut entries, 0).is_err()
            || bytes != 0
            || vehicle_card(tmp.path(), &m.id).is_none()
        {
            continue;
        }
        if fs::read_to_string(&manifest)? != raw {
            break;
        }
        if !base.exists() {
            fs::create_dir(&base)?;
        }
        if !regular(&base, true)? || dest.symlink_metadata().is_ok() {
            continue;
        }
        // Rename on the same volume. Never merge with an existing item.
        if fs::rename(tmp.path(), dest).is_ok() {
            count += 1;
        }
    }
    Ok(count)
}

pub(crate) fn on_play(game: &Path, inv: &Inventory) -> usize {
    let Some(home) = crate::core::data_home(game) else {
        return 0;
    };
    let Some(apps) = game.parent().and_then(Path::parent).filter(|p| {
        p.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"))
    }) else {
        return 0;
    };
    import(&home, &apps.join("workshop"), inv).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn play_imports_only_finished_subscriptions_and_never_overwrites() {
        let t = tempfile::tempdir().unwrap();
        let h = t.path().join("1000");
        let w = t.path().join("workshop");
        fs::create_dir(&h).unwrap();
        fs::write(h.join("settings.machine.toml"), "[[mod_off]]\nid='truck3'").unwrap();
        let mut installed = String::new();
        let mut details = String::new();
        for n in 1..=7 {
            let d = w.join("content/5275590").join(n.to_string());
            fs::create_dir_all(d.join("models")).unwrap();
            let card=format!("format=2\nid='truck{n}'\nversion=1\n[[item]]\nid='veh{n}'\nfile='models/item.toml'");
            let spec = "name='Demo'\n[model]\nfile='body.mesh'";
            fs::write(d.join("mod.toml"), &card).unwrap();
            fs::write(d.join("models/item.toml"), spec).unwrap();
            fs::write(d.join("models/body.mesh"), "ok").unwrap();
            let mut size = card.len() + spec.len() + 2;
            if n == 5 {
                size += 1;
            }
            if n == 6 {
                fs::write(d.join("extra.dll"), "no").unwrap();
                size += 2;
            }
            installed += &format!("\"{n}\" {{ \"manifest\" \"1\" \"size\" \"{size}\" }} ");
            let owner = match n {
                2 => 1001,
                7 => 0,
                _ => 1000,
            };
            let latest = if n == 4 { 2 } else { 1 };
            details += &format!(
                "\"{n}\" {{ \"latest_manifest\" \"{latest}\" \"subscribedby\" \"{owner}\" }} "
            );
        }
        let acf=format!("\"AppWorkshop\" {{ \"appid\" \"5275590\" \"WorkshopItemsInstalled\" {{ {installed} }} \"WorkshopItemDetails\" {{ {details} }} }}");
        fs::write(w.join("appworkshop_5275590.acf"), acf).unwrap();
        let mut inv = inventory(Some(&h), Some(&w));
        inv.safe = true;
        assert_eq!(import(&h, &w, &inv).unwrap(), 0);
        inv.safe = false;
        assert_eq!(import(&h, &w, &inv).unwrap(), 1);
        let copy = h.join("workshop-mods/1/models/body.mesh");
        assert_eq!(fs::read(&copy).unwrap(), b"ok");
        fs::write(&copy, "preserve").unwrap();
        assert_eq!(import(&h, &w, &inv).unwrap(), 0);
        assert_eq!(fs::read(copy).unwrap(), b"preserve");
        assert_eq!(
            inventory(Some(&h), Some(&w))
                .mods
                .iter()
                .filter(|m| m.enabled == Some(true))
                .count(),
            1
        );
    }
}
