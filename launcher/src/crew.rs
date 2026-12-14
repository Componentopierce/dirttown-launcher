//! Local crew records. Imported manifests contain IDs, never executable content or paths.
use crate::core::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::Path,
};

#[derive(Default, Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub build: u64,
    pub loader: String,
    pub mods: Vec<(String, String)>,
    #[serde(default)]
    pub map: String,
    #[serde(default)]
    pub fleet: BTreeSet<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Order {
    pub title: String,
    pub map: String,
    pub equipment: String,
    pub crew: String,
    pub hours: f32,
    pub profile: String,
    pub stage: usize,
    #[serde(default)]
    pub notes: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub company: String,
    pub profiles: Vec<Profile>,
    pub previous: Option<Profile>,
    pub favorites: BTreeSet<String>,
    pub fleets: BTreeMap<String, BTreeSet<String>>,
    pub fleet: String,
    pub orders: Vec<Order>,
    pub pad: bool,
    pub paint: BTreeMap<String, [u8; 3]>,

    pub map: String,
    pub safe: Option<Profile>,
}
pub fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Res<T> {
    let mut bytes = Vec::new();
    fs::File::open(p)
        .and_then(|f| f.take(2_000_001).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("File larger than 2 MB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
pub fn write(p: &Path, bytes: &[u8]) -> Res<()> {
    let dir = p.parent().ok_or("Missing destination")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist(p).map_err(|e| e.to_string())?;
    Ok(())
}
pub fn store(p: &Path, data: &impl Serialize) -> Res<()> {
    let bytes = serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("Record exceeds 2 MB".into());
    }
    write(p, &bytes)
}
pub fn save(book: &Book) -> Res<()> {
    store(
        &config_path()
            .ok_or("No settings directory")?
            .with_file_name("crew.json"),
        book,
    )
}
pub fn load() -> Res<Book> {
    let p = config_path()
        .ok_or("No settings directory")?
        .with_file_name("crew.json");
    if p.try_exists().map_err(|e| e.to_string())? {
        read(&p)
    } else {
        Ok(Book::default())
    }
}
pub fn clean(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}
impl Profile {
    pub fn capture(name: &str, build: u64, mods: &[ModEntry], book: &Book) -> Self {
        Self {
            name: name.trim().into(),
            build,
            loader: SIDELOADER_VERSION.into(),
            mods: mods
                .iter()
                .filter(|m| m.on)
                .map(|m| (m.id.clone(), m.card.version.clone()))
                .collect(),
            map: book.map.clone(),
            fleet: book.fleets.get(&book.fleet).cloned().unwrap_or_default(),
        }
    }
    pub fn validate(&self) -> Res<()> {
        let mut ids = BTreeSet::new();
        if !clean(&self.name)
            || self.build == 0
            || !clean(&self.loader)
            || self.mods.len() > 2048
            || self.fleet.len() > 512
            || self.map.len() > 256
            || self.fleet.iter().any(|m| !clean(m))
            || self
                .mods
                .iter()
                .any(|(id, v)| !valid_id(id) || !ids.insert(id.to_lowercase()) || v.len() > 128)
        {
            return Err("Invalid or duplicate crew data".into());
        }
        Ok(())
    }
    pub fn plan(&self, build: u64, local: &[ModEntry]) -> Res<Vec<(String, bool)>> {
        self.validate()?;
        let mut problems = vec![];
        if self.build != build {
            problems.push(format!(
                "Steam build {} required, found {build}",
                self.build
            ))
        }
        if self.loader != SIDELOADER_VERSION {
            problems.push(format!("Loader {} required", self.loader))
        }
        let mut rows = vec![];
        let enabled = |id: &str| self.mods.iter().any(|(i, _)| i == id);
        for (id, v) in &self.mods {
            let Some(m) = local.iter().find(|m| &m.id == id) else {
                problems.push(format!("Missing {id}"));
                continue;
            };
            if &m.card.version != v {
                problems.push(format!("{id} requires {v}, installed {}", m.card.version))
            }
            if matches!(m.locked, Some(Some(_))) {
                problems.push(format!("{id} is locked"))
            }
            for dep in &m.card.depends {
                if !enabled(dep) {
                    problems.push(format!("{id} needs {dep}"))
                }
            }
            for other in &m.card.conflicts {
                if enabled(other) {
                    problems.push(format!("{id} conflicts with {other}"))
                }
            }
            rows.push((id.clone(), true));
        }
        rows.extend(
            local
                .iter()
                .filter(|m| !enabled(&m.id))
                .map(|m| (m.id.clone(), false)),
        );
        if problems.is_empty() {
            Ok(rows)
        } else {
            Err(problems.join("\n"))
        }
    }
}
pub fn apply(game: &Path, profile: &Profile, book: &mut Book) -> Res<()> {
    need_closed(game)?;
    let build = game_state(game)
        .stock_game()
        .ok_or("Unsupported game build")?
        .build;
    let mods = list_mods(game);
    let rows = profile.plan(build, &mods)?;
    let deps = crate::deps::needs(game, &mods);
    if let Some((id, providers, _)) = crate::deps::unmet(&rows, &deps).first() {
        return Err(format!(
            "{id} needs machine files from {}. Change the setup before applying.",
            providers.join(" or ")
        ));
    }
    let old = Profile::capture("Before last switch", build, &mods, book);
    old.validate()?;
    let mut next = book.clone();
    next.previous = Some(old);
    next.map = profile.map.clone();
    if !profile.fleet.is_empty() {
        let mut key = profile.name.clone();
        while next.fleets.get(&key).is_some_and(|f| f != &profile.fleet) {
            key.push('+')
        }
        next.fleet = key.clone();
        next.fleets.insert(key, profile.fleet.clone());
    } else {
        next.fleet.clear()
    }
    save(&next)?;
    need_closed(game)
        .and_then(|_| save_order(game, &rows))
        .map_err(|e| {
            let _ = save(book);
            e
        })?;
    *book = next;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn p() -> Profile {
        Profile {
            name: "Crew".into(),
            build: 1,
            loader: SIDELOADER_VERSION.into(),
            mods: vec![("d8".into(), "1".into())],
            ..Default::default()
        }
    }
    #[test]
    fn rejects_untrusted_manifest() {
        let mut a = p();
        a.mods.push(("D8".into(), "2".into()));
        assert!(a.validate().is_err());
        a.mods[1].0 = "../evil".into();
        assert!(a.validate().is_err())
    }
    #[test]
    fn checks_build_and_missing() {
        let e = p().plan(2, &[]).unwrap_err();
        assert!(e.contains("Steam build") && e.contains("Missing d8"))
    }
    #[test]
    fn profile_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("crew.json");
        store(&f, &p()).unwrap();
        assert_eq!(read::<Profile>(&f).unwrap(), p())
    }
}

#[cfg(test)]
mod acceptance {
    use super::*;
    #[test]
    fn preview_applies_only_selected_mods_and_preserves_order() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        for id in ["base", "roads", "extra"] {
            let path = game.join("mods").join(id);
            fs::create_dir_all(&path).unwrap();
            fs::write(
                path.join("mod.toml"),
                format!("id = \"{id}\"\nversion = \"2\"\n"),
            )
            .unwrap();
        }
        let mods = list_mods(game);
        let mut profile = Profile::capture("Road crew", 123, &mods, &Book::default());
        profile.mods = vec![("roads".into(), "2".into()), ("base".into(), "2".into())];
        let expected = vec![
            ("roads".into(), true),
            ("base".into(), true),
            ("extra".into(), false),
        ];
        assert_eq!(profile.plan(123, &mods).unwrap(), expected);
        assert!(!game.join("mods/loadorder.toml").exists());
        profile.mods[1].1 = "1".into();
        assert!(profile.plan(123, &mods).is_err());
        profile.mods[1].1 = "2".into();
        profile.loader = "older".into();
        assert!(profile.plan(123, &mods).is_err());
    }
}
