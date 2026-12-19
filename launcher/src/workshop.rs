//! Inventory for Dirt Town's local and Steam Workshop format-2 mods.
//! The game snapshots subscriptions into workshop-mods. remote-mods belongs to a
//! single session and must never contribute to the player's persistent inventory.

pub(crate) mod prepare;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub paused: BTreeSet<String>,
    pub missing: Vec<String>,
    pub safe: bool,
    pub unreadable: bool,
    pub mods: Vec<Mod>,
    pub warnings: Vec<String>,
    /// Steam items still without an identifiable local card or site.
    pub pending: Vec<u64>,
    pub sites: Vec<u64>,
}

#[derive(Clone, Debug, Default)]
pub struct Mod {
    /// The vehicle names in item definitions can differ from the package title.
    pub vehicle_names: Vec<String>,
    pub items: Vec<String>,
    pub shadowed: bool,
    pub id: String,
    pub name: String,
    pub version: String,
    pub workshop_id: Option<u64>,
    pub path: PathBuf,
    /// The game's configured switch. None if unreadable or not yet imported.
    /// An enabled mod can still fail to load, e.g. because a dependency is missing.
    pub enabled: Option<bool>,
    pub pending: bool,
    pub requires: Vec<String>,
    pub minimum: BTreeMap<String, u64>,
    pub issues: Vec<String>,
}

impl Mod {
    pub fn matches(&self, needle: &str) -> bool {
        self.name.to_lowercase().contains(needle)
            || self.id.to_lowercase().contains(needle)
            || self.workshop_id.is_some_and(|id| id.to_string().contains(needle))
            || self.items.iter().chain(&self.vehicle_names).chain(&self.requires)
                .any(|s| s.to_lowercase().contains(needle))
    }
}

const MAX_ENTRIES: usize = 4096;
const MAX_CARD: usize = 256 * 1024;
const MAX_ACF: usize = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 16 * 1024 * 1024;
const MAX_REQUIRES: usize = 128;

pub(crate) fn regular(path: &Path, dir: bool) -> io::Result<bool> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Ok(false);
        } // reparse point
    }
    Ok(if dir { m.is_dir() } else { m.is_file() })
}

struct Scan {
    out: Inventory,
    left: usize,
    labels_left: usize,
}

impl Scan {
    fn warn(&mut self, msg: String) {
        match self.out.warnings.len() {
            0..=30 => self.out.warnings.push(msg),
            31 => self
                .out
                .warnings
                .push("Other inventory warnings were omitted.".into()),
            _ => {}
        }
    }

    fn dirs(&mut self, path: &Path) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if matches!(regular(path, true), Err(e) if e.kind() == io::ErrorKind::NotFound) {
            return dirs;
        }
        if !regular(path, true).unwrap_or(false) {
            self.warn(format!("Cannot scan {}.", path.display()));
            return dirs;
        }
        let Ok(entries) = fs::read_dir(path) else {
            self.warn(format!("Cannot read {}.", path.display()));
            return dirs;
        };
        for (i, entry) in entries.take(MAX_ENTRIES + 1).enumerate() {
            if i == MAX_ENTRIES {
                self.warn(format!(
                    "Only the first {MAX_ENTRIES} entries were scanned in {}.",
                    path.display()
                ));
                break;
            }
            if let Ok(entry) = entry {
                if !entry.file_name().to_string_lossy().starts_with('.')
                    && regular(&entry.path(), true).unwrap_or(false)
                {
                    dirs.push(entry.path());
                }
            }
        }
        dirs.sort();
        dirs
    }

    fn text(&mut self, path: &Path, limit: usize) -> Option<String> {
        let result = (|| -> io::Result<String> {
            if !regular(path, false)? {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let max = limit.min(self.left);
            let file = fs::File::open(path)?;
            if file.metadata()?.len() > max as u64 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut bytes = Vec::new();
            file.take(max as u64 + 1).read_to_end(&mut bytes)?;
            self.left = self.left.saturating_sub(bytes.len());
            if bytes.len() > max {
                return Err(io::ErrorKind::InvalidData.into());
            }
            String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
        })();
        match result {
            Ok(text) => Some(text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => {
                self.warn(format!(
                    "Cannot read {} within the inventory limits.",
                    path.display()
                ));
                None
            }
        }
    }

    fn table(&mut self, path: &Path) -> Option<toml::Table> {
        let text = self.text(path, MAX_CARD)?;
        match text.trim_start_matches('\u{feff}').parse() {
            Ok(t) => Some(t),
            Err(_) => {
                self.warn(format!("Invalid TOML in {}.", path.display()));
                None
            }
        }
    }

    fn disabled(&mut self, home: &Path) -> Option<BTreeSet<String>> {
        let settings = self.table(&home.join("settings.machine.toml"))?;
        let Some(rows) = settings.get("mod_off") else {
            return Some(BTreeSet::new());
        };
        let ids = rows.as_array().and_then(|items| {
            items
                .iter()
                .map(|r| value_text(r.get("id")?))
                .collect::<Option<BTreeSet<_>>>()
        });
        if ids.is_none() {
            self.warn("Could not read the mod switches in settings.machine.toml.".into());
        }
        ids
    }
}

fn value_text(value: &toml::Value) -> Option<String> {
    let s = value.as_str()?.trim();
    (!s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)).then(|| s.to_owned())
}

fn number(path: &Path) -> Option<u64> {
    path.file_name()?
        .to_str()?
        .parse()
        .ok()
        .filter(|id| *id > 0)
}

#[derive(Default)]
struct SteamItem {
    owner: Option<u64>,
    bytes: Option<u64>,
    installed: Option<u64>,
    latest: Option<u64>,
    subscribed: bool,
    source: Option<PathBuf>,
    snapshot: Option<PathBuf>,
    site: bool,
}

// Steam writes quoted keys and values with braces delimiting each object. Read
// only the item sections, never interpreting paths or IDs from the file as paths.
fn steam_records(text: &str) -> Option<BTreeMap<u64, SteamItem>> {
    let mut items = BTreeMap::<u64, SteamItem>::new();
    let mut stack = Vec::new();
    let mut key = None;
    let mut app = false;
    let mut s = text.trim_start_matches('\u{feff}');
    loop {
        s = s.trim_start();
        if s.is_empty() {
            break;
        }
        if let Some(comment) = s.strip_prefix("//") {
            s = comment.split_once('\n').map_or("", |(_, tail)| tail);
        } else if let Some(rest) = s.strip_prefix('{') {
            if stack.len() >= 16 {
                return None;
            }
            stack.push(key.take()?);
            s = rest;
        } else if let Some(rest) = s.strip_prefix('}') {
            if key.is_some() {
                return None;
            }
            stack.pop()?;
            s = rest;
        } else {
            let rest = s.strip_prefix('"')?;
            let mut escaped = false;
            let end = rest.bytes().position(|b| {
                if escaped {
                    escaped = false;
                    return false;
                }
                escaped = b == b'\\';
                b == b'"'
            })?;
            let value = &rest[..end];
            s = &rest[end + 1..];
            let Some(k) = key.take() else {
                key = Some(value);
                continue;
            };
            if stack.as_slice() == ["AppWorkshop"] && k == "appid" {
                app = value == "5275590";
            }
            let ["AppWorkshop", section, raw] = stack.as_slice() else {
                continue;
            };
            if !matches!(*section, "WorkshopItemsInstalled" | "WorkshopItemDetails") {
                continue;
            }
            let Ok(id) = raw.parse::<u64>() else {
                continue;
            };
            if id == 0 {
                continue;
            }
            if items.len() >= MAX_ENTRIES && !items.contains_key(&id) {
                return None;
            }
            let item = items.entry(id).or_default();
            let n = value.parse().ok().filter(|v| *v > 0);
            match (*section, k) {
                ("WorkshopItemsInstalled", "manifest") => item.installed = n,
                ("WorkshopItemDetails", "latest_manifest") => item.latest = n.or(item.latest),
                ("WorkshopItemDetails", "manifest") if item.latest.is_none() => item.latest = n,
                ("WorkshopItemDetails", "subscribedby") => {
                    item.subscribed = n.is_some();
                    item.owner = n;
                }
                ("WorkshopItemsInstalled", "size") => item.bytes = n,
                _ => {}
            }
        }
    }
    (app && stack.is_empty() && key.is_none()).then_some(items)
}

impl Scan {
    // Display metadata only. A missing optional name must not invalidate a
    // subscription or affect the multiplayer stamp. Reject linked directories.
    fn vehicle_name(&mut self, root: &Path, relative: &str) -> Option<String> {
        let mut path = root.to_owned();
        for segment in relative.split(['/', '\\']) {
            if segment.is_empty() || segment.ends_with(['.', ' ']) || segment.contains(':') {
                return None;
            }
            if !regular(&path, true).ok()? { return None; }
            path.push(segment);
        }
        if !regular(&path, false).ok()? { return None; }
        // Optional labels must never crowd out another mod's card.
        let file = fs::File::open(&path).ok()?;
        let max = self.labels_left.min(MAX_CARD);
        if max == 0 || file.metadata().ok()?.len() > max as u64 { return None; }
        let mut bytes = Vec::new();
        file.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
        self.labels_left = self.labels_left.saturating_sub(bytes.len());
        if bytes.len() > max { return None; }
        let text = std::str::from_utf8(&bytes).ok()?;
        let table: toml::Table = text.trim_start_matches('\u{feff}').parse().ok()?;
        table.get("name").and_then(value_text)
    }

    fn card(
        &mut self,
        dir: &Path,
        workshop_id: Option<u64>,
        disabled: Option<&BTreeSet<String>>,
        pending: bool,
    ) -> Option<Mod> {
        let path = dir.join("mod.toml");
        let card = self.table(&path)?;
        if !crate::core::native_card(&card) {
            return None;
        }
        let Some(id) = card.get("id").and_then(value_text) else {
            self.warn(format!("Missing or invalid mod ID in {}.", path.display()));
            return None;
        };
        let mut entry = Mod {
            name: card
                .get("name")
                .and_then(value_text)
                .unwrap_or_else(|| id.clone()),
            version: card
                .get("version")
                .and_then(|v| {
                    v.as_integer()
                        .map(|i| i.to_string())
                        .or_else(|| value_text(v))
                })
                .unwrap_or_default(),
            workshop_id,
            path: dir.to_owned(),
            enabled: disabled.map(|off| !off.contains(&id)),
            pending,
            id,
            ..Mod::default()
        };
        if card.get("format").and_then(toml::Value::as_integer) != Some(2) {
            entry.issues.push("The game expects mod format 2.".into());
        }
        if !card
            .get("item")
            .and_then(toml::Value::as_array)
            .is_some_and(|v| !v.is_empty())
        {
            entry.issues.push("No items declared in mod.toml.".into());
        }
        if workshop_id.is_some()
            && ["plugins", "plugin", "home_mod", "files_root"]
                .iter()
                .any(|key| card.contains_key(*key))
        {
            entry
                .issues
                .push("Workshop card declares launcher-only settings.".into());
        }
        if let Some(items) = card.get("item").and_then(|x| x.as_array()) {
            if items.len() > 256 {
                entry.issues.push("Too many items to verify.".into());
            }
            for item in items.iter().take(256) {
                let Some(item_id) = item.get("id").and_then(value_text) else {
                    entry.issues.push("Missing item ID.".into());
                    continue;
                };
                if entry.items.iter().any(|v| v.eq_ignore_ascii_case(&item_id)) {
                    entry.issues.push(format!("Repeated item {item_id}."));
                    continue;
                }
                entry.items.push(item_id);
                if workshop_id.is_some() {
                    let valid = item.get("file").and_then(value_text).is_some_and(|file| {
                        let s = file.replace('\\', "/");
                        s.to_ascii_lowercase().ends_with(".toml")
                            && !s.contains(':')
                            && s.split('/').all(|part| !matches!(part, "" | "." | ".."))
                    });
                    if !valid {
                        entry.issues.push("Unsafe or invalid item path.".into());
                    } else if let Some(name) = item.get("file").and_then(value_text)
                        .and_then(|file| self.vehicle_name(dir, &file))
                    {
                        if name != entry.name && !entry.vehicle_names.contains(&name) {
                            entry.vehicle_names.push(name);
                        }
                    }
                }
            }
        }
        if let Some(requires) = card.get("requires") {
            let Some(rows) = requires.as_array() else {
                entry.issues.push("Invalid [[requires]] list.".into());
                return Some(entry);
            };
            if rows.len() > MAX_REQUIRES {
                entry.issues.push(format!(
                    "Only the first {MAX_REQUIRES} dependencies were checked."
                ));
            }
            for row in rows.iter().take(MAX_REQUIRES) {
                let Some(id) = row.get("id").and_then(value_text) else {
                    entry.issues.push("A dependency has no valid ID.".into());
                    continue;
                };
                if id == entry.id {
                    entry.issues.push("This mod requires itself.".into());
                } else if entry.requires.contains(&id) {
                    entry.issues.push(format!("Repeated requirement {id}."));
                } else {
                    if let Some(min) = row.get("min_version") {
                        match min.as_integer().and_then(|i| u64::try_from(i).ok()) {
                            Some(v) => {
                                entry.minimum.insert(id.clone(), v);
                            }
                            None => entry
                                .issues
                                .push(format!("Invalid minimum version for {id}.")),
                        }
                    }
                    entry.requires.push(id);
                }
            }
        }
        Some(entry)
    }

    fn collect(mut self, home: Option<&Path>, workshop: Option<&Path>) -> Inventory {
        let mut items = BTreeMap::<u64, SteamItem>::new();
        if let Some(root) = workshop {
            let path = root.join("appworkshop_5275590.acf");
            if let Some(text) = self.text(&path, MAX_ACF) {
                match steam_records(&text) {
                    Some(records) => items = records,
                    None => self.warn("Could not read Steam's Workshop update status.".into()),
                }
            }
            for dir in self.dirs(&root.join("content/5275590")) {
                let Some(id) = number(&dir) else {
                    continue;
                };
                let item = items.entry(id).or_default();
                if dir.join("mod.toml").is_file() {
                    item.source = Some(dir);
                } else if dir.join("workshop.toml").is_file() {
                    item.site = true;
                }
            }
        }
        let disabled = home.and_then(|h| self.disabled(h));
        if let Some(h) = home {
            if disabled.is_none() && h.join("settings.machine.toml").exists() {
                self.out.unreadable = true;
            }
        }
        if let Some(home) = home {
            for dir in self.dirs(&home.join("mods")) {
                if let Some(m) = self.card(&dir, None, disabled.as_ref(), false) {
                    self.out.mods.push(m);
                }
            }
            for dir in self.dirs(&home.join("workshop")) {
                if let Some(id) = number(&dir) {
                    if dir.join("workshop.toml").is_file() {
                        items.entry(id).or_default().site = true;
                    }
                }
            }
            for dir in self.dirs(&home.join("workshop-mods")) {
                if let Some(id) = number(&dir) {
                    if dir.join("mod.toml").is_file() {
                        items.entry(id).or_default().snapshot = Some(dir);
                    }
                }
            }
        }
        for (id, item) in items {
            let waiting = item.latest.is_some() && item.installed != item.latest;
            // A source card and a game snapshot represent one subscription.
            // Prefer the snapshot because it is the copy currently visible to the game.
            let snapshot = item
                .snapshot
                .as_deref()
                .and_then(|dir| self.card(dir, Some(id), disabled.as_ref(), waiting));
            let source = item
                .source
                .as_deref()
                .and_then(|dir| self.card(dir, Some(id), None, true));
            if let Some(mut m) = snapshot {
                if let Some(s) = source {
                    // A renamed update needs a separate switch, even before the game imports it.
                    if s.id != m.id {
                        let mut next = s;
                        if disabled.as_ref().is_some_and(|off| off.contains(&next.id)) {
                            next.enabled = Some(false);
                        }
                        next.issues
                            .push("Steam has the files. This update changes the mod ID.".into());
                        self.out.mods.push(next);
                        m.pending = true;
                    } else {
                        // Protect against an update introducing new items under an existing ID.
                        for item in s.items {
                            if !m.items.contains(&item) {
                                m.items.push(item);
                                m.pending = true;
                            }
                        }
                        for issue in s.issues {
                            if !m.issues.contains(&issue) {
                                m.issues.push(issue);
                            }
                        }
                        for req in s.requires {
                            if !m.requires.contains(&req) {
                                m.requires.push(req);
                            }
                        }
                        for (req, min) in s.minimum {
                            let v = m.minimum.entry(req).or_default();
                            *v = (*v).max(min);
                        }
                        if s.version != m.version {
                            m.pending = true;
                        }
                    }
                    if m.pending {
                        m.pending = true;
                        m.issues.push(
                            "Steam's copy differs from the installed version. Let Steam finish updating, then restart Dirt Town."
                                .into(),
                        );
                    }
                }
                self.out.mods.push(m);
            } else if let Some(mut m) = source {
                if disabled.as_ref().is_some_and(|off| off.contains(&m.id)) {
                    m.enabled = Some(false);
                }
                m.issues
                    .push("Steam has the files. Play imports completed vehicle subscriptions for this account.".into());
                self.out.mods.push(m);
            } else if item.site {
                self.out.sites.push(id);
            } else if item.subscribed || item.installed.is_some() || waiting {
                self.out.pending.push(id);
            }
        }
        self.out
            .mods
            .sort_by(|a, b| (&a.id, a.workshop_id).cmp(&(&b.id, b.workshop_id)));
        diagnose(&mut self.out.mods);
        crate::guard::inspect(&mut self.out);
        if let Some(h) = home {
            crate::switches::annotate(h, &mut self.out);
        }
        self.out
    }
}

fn diagnose(mods: &mut [Mod]) {
    let mut first = BTreeMap::new();
    let mut duplicate = BTreeSet::new();
    // Sorting places the local copy first, matching the game's precedence rule.
    for (i, m) in mods.iter().enumerate() {
        if *first.entry(m.id.clone()).or_insert(i) != i {
            duplicate.insert(m.id.clone());
        }
    }
    for i in 0..mods.len() {
        let m = &mods[i];
        let mut issues = Vec::new();
        if duplicate.contains(&m.id) {
            let local = mods[first[&m.id]].workshop_id.is_none();
            issues.push(if local && m.workshop_id.is_some() {
                "Duplicate ID. The local copy takes priority over this Workshop item.".into()
            } else {
                "Duplicate ID. Only one copy can load.".into()
            });
        }
        for req in &m.requires {
            let Some(&index) = first.get(req) else {
                issues.push(format!("Missing dependency {req}."));
                continue;
            };
            let dep = &mods[index];
            if dep.enabled == Some(false) {
                issues.push(format!("Dependency {req} is disabled."));
            } else if dep.pending && dep.enabled.is_none() {
                issues.push(format!("Dependency {req} is pending."));
            }
            if let Some(&min) = m.minimum.get(req) {
                match dep.version.parse::<u64>() {
                    Ok(v) if v < min => {
                        issues.push(format!("{req} needs version {min} or later. Found {v}."))
                    }
                    Err(_) => issues.push(format!("Cannot verify {req} meets version {min}.")),
                    _ => {}
                }
            }
        }
        mods[i].issues.extend(issues);
    }
}

/// Read one game's own Steam library and selected data home. No downloads, writes
/// or changes to the account, Steam subscriptions or game settings.
pub fn scan(game: &Path) -> Inventory {
    let workshop = game
        .parent()
        .and_then(Path::parent)
        .filter(|p| {
            p.file_name()
                .is_some_and(|s| s.eq_ignore_ascii_case("steamapps"))
        })
        .map(|p| p.join("workshop"));
    let home = crate::core::data_home(game);
    inventory(home.as_deref(), workshop.as_deref())
}

fn inventory(home: Option<&Path>, workshop: Option<&Path>) -> Inventory {
    Scan {
        out: Inventory::default(),
        left: MAX_TOTAL,
        labels_left: MAX_TOTAL,
    }
    .collect(home, workshop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, path: &str, text: &str) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn native(id: &str, version: u64) -> String {
        format!("format = 2\nid = \"{id}\"\nversion = {version}\n[[item]]\nid = \"machine\"\nfile = \"machine.toml\"\n")
    }

    #[test]
    fn workshop_vehicle_search_finds_both_names_and_keeps_import_status() {
        let tmp = tempfile::tempdir().unwrap();
        let steam = tmp.path().join("steam");
        let home = tmp.path().join("home");
        let card = "format=2\nid='truck_pack'\nname='Truck 2GEN'\nversion=1\n[[item]]\nid='my_vehicle'\nfile='truck.toml'";
        put(&home, "settings.machine.toml", "");
        put(&steam, "content/5275590/42/mod.toml", card);
        put(&steam, "content/5275590/42/truck.toml", "name='Truck 4x4'");
        let inv = inventory(Some(&home), Some(&steam));
        assert!(inv.mods[0].pending && inv.mods[0].matches("4x4"));
        put(&home, "workshop-mods/42/mod.toml", card);
        put(&home, "workshop-mods/42/truck.toml", "name='Truck 4x4'");
        let inv = inventory(Some(&home), Some(&steam));
        assert_eq!(inv.mods.len(), 1);
        let m = &inv.mods[0];
        assert!(!m.pending && m.matches("2gen") && m.matches("4x4"));
        assert!(m.matches("my_vehicle") && m.matches("42"));
        assert_eq!(m.enabled, Some(true));
    }

    #[test]
    fn reserved_and_overlapping_items_and_transitive_requirements() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        put(h, "settings.machine.toml", "volume=0.2");
        for (i, card) in [
            native("dt_tools", 1),
            native("truck", 1).replace("machine", "cat_ap655f"),
            native("front", 1).replace("machine", "fork_one") + "[[requires]]\nid='truck'\n",
            native("small", 1).replace("machine", "fork_two") + "[[requires]]\nid='front'\n",
            native("other", 1).replace("machine", "CAT_AP655F"),
            native("bad", 1).replace("machine.toml", "../bad.toml"),
        ]
        .iter()
        .enumerate()
        {
            put(h, &format!("workshop-mods/{}/mod.toml", i + 1), card);
        }
        let inv = inventory(Some(h), None);
        let msg = crate::guard::conflicts(&inv).join(" ");
        for term in [
            "reserved",
            "official catalog",
            "Dependency truck",
            "Dependency front",
            "Unsafe",
        ] {
            assert!(msg.contains(term), "{msg}");
        }
        assert!(inv
            .mods
            .iter()
            .any(|m| m.issues.iter().any(|i| i.contains("also appears"))));
    }

    #[test]
    fn staged_steam_update_cannot_hide_a_catalog_collision() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        put(h, "settings.machine.toml", "volume=0.2");
        put(h, "workshop-mods/70/mod.toml", &native("kit", 1));
        put(
            h,
            "content/5275590/70/mod.toml",
            &native("kit", 2).replace("machine", "dozer_d8t"),
        );
        let inv = inventory(Some(h), Some(h));
        assert_eq!(inv.mods.len(), 1);
        assert!(crate::guard::conflicts(&inv)[0].contains("official catalog"));
        put(h, "settings.machine.toml", "[[mod_off]]\nid='kit'");
        assert!(crate::guard::conflicts(&inventory(Some(h), Some(h))).is_empty());
    }

    #[test]
    fn local_shared_switch_keeps_local_dependency_available() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        put(h, "settings.machine.toml", "volume=0.2");
        put(h, "mods/truck/mod.toml", &native("truck", 2));
        put(h, "workshop-mods/70/mod.toml", &native("truck", 1));
        put(
            h,
            "workshop-mods/80/mod.toml",
            &(native("addon", 1).replace("machine", "wheelkit") + "[[requires]]\nid='truck'"),
        );
        let inv = inventory(Some(h), None);
        assert!(inv.mods.iter().any(|m| m.shadowed));
        assert!(crate::guard::conflicts(&inv).is_empty());
    }

    #[test]
    fn sites_and_session_downloads_do_not_become_mods() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path().join("home");
        let w = root.path().join("workshop");
        let a = native("truck", 3);
        put(&h, "mods/truck-on-disk/mod.toml", &a);
        put(&h, "mods/.incoming_launcher/mod.toml", &a);
        put(
            &h,
            "mods/legacy/mod.toml",
            "id = 'sideloader'\nplugins = []",
        );
        put(&h, "remote-mods/1/mod.toml", &a);
        put(&h, "mods_backup/saved/mod.toml", &a);
        put(&h, "settings.machine.toml", "volume = 0.2");
        put(&h, "workshop/3851263065/workshop.toml", "author = 'site'");
        put(
            &w,
            "content/5275590/3851263065/workshop.toml",
            "author = 'site'",
        );
        put(
            &w,
            "content/5275590/3999999999/workshop.toml",
            "author = 'site'",
        );
        put(&w, "content/9999/88/mod.toml", &a);
        let got = inventory(Some(&h), Some(&w));
        assert_eq!(got.sites, [3851263065, 3999999999]);
        assert!(got.pending.is_empty() && got.warnings.is_empty());
        assert_eq!(got.mods.len(), 1);
        assert_eq!(got.mods[0].id, "truck");
        assert_eq!(got.mods[0].enabled, Some(true));
        assert_eq!(got.mods[0].workshop_id, None);
    }

    #[test]
    fn snapshots_are_counted_once_and_steam_updates_are_distinct_from_missing_files() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path().join("home");
        let w = root.path().join("workshop");
        let a = native("loader", 5);
        put(&h, "settings.machine.toml", "[[mod_off]]\nid = 'loader'\n");
        put(&h, "workshop-mods/11/mod.toml", &a);
        put(&h, "workshop-mods/11.part/mod.toml", &a);
        put(&w, "content/5275590/11/mod.toml", &a);
        put(&w, "content/5275590/13/mod.toml", &native("truck", 2));
        put(&w, "content/5275590/14/workshop.toml", "author = 'site'");
        put(
            &w,
            "appworkshop_5275590.acf",
            r#"
            "AppWorkshop"
            {
              "appid" "5275590"
              "WorkshopItemsInstalled" { "11" { "manifest" "100" } "14" { "manifest" "200" } }
              "WorkshopItemDetails" {
                "11" { "latest_manifest" "101" "manifest" "100" }
                "12" { "latest_manifest" "9204567890123456789" "subscribedby" "1" }
                "14" { "latest_manifest" "201" }
              }
            }
        "#,
        );
        let got = inventory(Some(&h), Some(&w));
        assert!(got.warnings.is_empty());
        assert_eq!(got.pending, [12]);
        assert_eq!(got.sites, [14]);
        assert_eq!(got.mods.len(), 2);
        assert_eq!(got.mods[0].path, h.join("workshop-mods/11"));
        assert_eq!(got.mods[0].workshop_id, Some(11));
        assert_eq!(got.mods[0].enabled, Some(false));
        assert!(got.mods[0].pending);
        assert_eq!(got.mods[1].enabled, None);
        assert!(got.mods[1].pending);
    }

    #[test]
    fn local_precedence_dependency_switches_and_min_versions() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        put(h, "settings.machine.toml", "[[mod_off]]\nid = 'loader'\n");
        put(h, "mods/local/mod.toml", &native("loader", 1));
        put(h, "workshop-mods/22/mod.toml", &native("loader", 9));
        let card = native("bucket", 2)
            + "[[requires]]\nid = 'loader'\nmin_version = 3\n[[requires]]\nid = 'forks'\n";
        put(h, "mods/addon/mod.toml", &card);
        let got = inventory(Some(h), None);
        assert_eq!(got.mods.len(), 3);
        let addon = &got.mods[0];
        assert_eq!(addon.requires, ["loader", "forks"]);
        assert_eq!(addon.minimum["loader"], 3);
        let issues = addon.issues.join(" ");
        assert!(
            issues.contains("disabled")
                && issues.contains("version 3")
                && issues.contains("Missing dependency forks")
        );
        assert_eq!(got.mods[1].workshop_id, None);
        assert!(got.mods[2].issues.join(" ").contains("local copy"));
    }

    #[test]
    fn unreadable_settings_and_bad_cards_keep_the_rest_visible() {
        let root = tempfile::tempdir().unwrap();
        let h = root.path();
        put(h, "settings.machine.toml", "mod_off = [");
        put(h, "mods/sound/mod.toml", &native("sound", 1));
        put(h, "mods/large/mod.toml", &"x".repeat(MAX_CARD + 1));
        put(h, "mods/invalid/mod.toml", "id = ");
        put(
            h,
            "appworkshop_5275590.acf",
            "\"AppWorkshop\" { \"appid\" \"5275590\"",
        );
        let got = inventory(Some(h), Some(h));
        assert_eq!(got.mods.len(), 1);
        assert_eq!(got.mods[0].enabled, None);
        assert_eq!(got.warnings.len(), 4);
        assert!(steam_records("\"AppWorkshop\" { \"appid\" \"42\" }").is_none());
        assert!(steam_records(&"\"a\" {".repeat(20)).is_none());
    }
}
