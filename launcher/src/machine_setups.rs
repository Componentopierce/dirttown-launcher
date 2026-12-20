//! Read-only setup validation and the record of machine IDs known at launch.
//! Neither saved worlds nor depot rows are edited on a missing dependency.
use crate::{core::*, locked, spawns};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
type Owners = BTreeMap<String, String>;
const LEDGER: &str = "dt_setup_owners.json";

fn setups(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir.join("setups"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|x| x.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
}
fn name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned()
}
fn table(p: &Path) -> Res<toml::Table> {
    if !locked::len(p).is_some_and(|n| n < 4 * 1024 * 1024) {
        return Err(format!("Missing or oversized {}", p.display()));
    }
    let s = locked::read_to_string(p).map_err(|x| x.to_string())?;
    s.parse()
        .map_err(|e| format!("Invalid {} ({e})", p.display()))
}
fn field<'a>(t: &'a toml::Table, k: &str) -> Res<&'a str> {
    t.get(k)
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("Missing {k} in setup"))
}
fn machine_id(id: &str) -> bool {
    valid_id(id)
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}
fn verify(game: &Path, dir: &Path, meta: &Path, on: &BTreeSet<&str>) -> Res<()> {
    let id = name(meta);
    let m = table(meta)?;
    let parent = field(&m, "parent")?;
    let provider = field(&m, "parent_mod")?;
    if !machine_id(&id)
        || !machine_id(parent)
        || !valid_id(provider)
        || !id.starts_with(&format!("{parent}_"))
        || id
            .rsplit('_')
            .next()
            .unwrap()
            .bytes()
            .all(|b| b.is_ascii_digit())
        || field(&m, "name")?.len() > 96
        || !m.get("order").map_or(true, |o| {
            o.as_integer().is_some_and(|x| (1..=65535).contains(&x))
        })
    {
        return Err(format!("Invalid machine setup {id}"));
    }
    for need in [provider, "dt_tools"] {
        if !on.contains(need) {
            return Err(format!(
                "{id} needs {need} enabled for {parent}. Install or enable {need} first."
            ));
        }
    }
    let file = |what: &str| spawns::mod_path(game, provider, &format!("machines/{what}"));
    let path = file(&format!("{parent}.toml"));
    let mut template =
        table(&path).map_err(|_| format!("Install {provider} with its {parent} configuration."))?;
    let root = locked::container_file(dir).unwrap_or_else(|| dir.to_owned());
    let child = table(&root.join(format!("machines/{id}.toml")))?;
    let mesh = template
        .get("mesh")
        .and_then(|v| v.as_table())
        .ok_or("Missing parent mesh")?;
    let rig = field(mesh, "rig")?;
    if !rig.ends_with(".toml")
        || !valid_id(rig.trim_end_matches(".toml"))
        || !locked::is_file(&file(rig))
    {
        return Err(format!("Missing {provider} rig {rig}"));
    }
    for (key, p) in [("base_sha256", path), ("rig_sha256", file(rig))] {
        if let Some(expected) = m.get(key).and_then(|v| v.as_str()) {
            if sha_bytes(&locked::read(&p).map_err(|e| e.to_string())?) != expected {
                return Err(format!("{id} requires a matching version of {provider}. Rebuild the setup from the installed parent."));
            }
        }
    }
    let visual = child
        .get("mesh")
        .and_then(|v| v.get("file"))
        .and_then(|v| v.as_str())
        .ok_or("Missing visual mesh")?;
    if visual != field(mesh, "file")? {
        if visual != format!("{id}.mesh") || !locked::is_file(&root.join("machines").join(visual)) {
            return Err(format!(
                "{id} must carry its own uniquely named visual mesh"
            ));
        }
    } else if !locked::is_file(&file(visual)) {
        return Err(format!("{parent} mesh is missing"));
    }
    // Only a visual filename and finite RGB triples may differ.
    for (section, key) in [
        ("mesh", "file"),
        ("body", "color"),
        ("body", "trim"),
        ("wheels", "color"),
    ] {
        if let Some(value) = child.get(section).and_then(|v| v.get(key)) {
            if key != "file"
                && !value.as_array().is_some_and(|a| {
                    a.len() == 3
                        && a.iter().all(|c| {
                            c.as_float()
                                .or_else(|| c.as_integer().map(|n| n as f64))
                                .is_some_and(|x| (0.0..=1.0).contains(&x))
                        })
                })
            {
                return Err(format!("Invalid color on {id}"));
            }
            if let Some(dest) = template.get_mut(section).and_then(|x| x.as_table_mut()) {
                dest.insert(key.into(), value.clone());
            }
        }
    }
    if template != child {
        return Err(format!(
            "{id} changes mechanical settings or the rig. Rebuild it from {parent}."
        ));
    }
    Ok(())
}
fn referenced(game: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for line in fs::read_to_string(game.join("dt_station_depot.txt"))
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<_> = line.split('\t').collect();
        if f.len() == 6 && matches!(f[0], "spawned" | "depot") {
            ids.insert(format!("{}_{}", f[2], f[5]));
        }
    }
    for s in spawns::read_spawns(game) {
        ids.insert(format!("{}_{}", s.class, s.kind));
    }
    ids
}
// Build 27366926 also saves each machine name followed by its class. Check
// these records independently of the station list, including numbered copies.
// Only visit saves when an identity would be unavailable.
fn saved_id<'a>(game: &Path, absent: &'a Owners) -> Res<Option<&'a String>> {
    use std::io::Read;
    if absent.is_empty() {
        return Ok(None);
    }
    let mut buf = vec![0u8; 65536 + 512];
    for h in spawns::homes_all(game) {
        let dir = h.join("saves");
        let entries = match fs::read_dir(&dir) {
            Ok(x) => x,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("Cannot check saves in {}. {e}", dir.display())),
        };
        for entry in entries {
            let path = entry.map_err(|e| e.to_string())?.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("save"))
            {
                continue;
            }
            let problem = |e| format!("Cannot check saved setups in {}. {e}", path.display());
            let mut f = fs::File::open(&path).map_err(problem)?;
            let mut magic = [0; 8];
            if f.metadata().map_err(problem)?.len() < 8 {
                continue;
            }
            f.read_exact(&mut magic).map_err(problem)?;
            if &magic != b"DIGSAVEG" {
                continue;
            }
            let mut kept = 0;
            loop {
                let n = f.read(&mut buf[kept..]).map_err(problem)?;
                if n == 0 {
                    break;
                }
                let bytes = &buf[..kept + n];
                for (i, &size) in bytes.iter().enumerate() {
                    let len = size as usize;
                    if len < 3 || len > 127 || i + len + 2 >= bytes.len() {
                        continue;
                    }
                    let row = &bytes[i + 1..];
                    let class = row[len] as usize;
                    if class == 0
                        || class >= len
                        || row[class] != b'_'
                        || row.get(len + 1..len + 1 + class) != Some(&row[..class])
                    {
                        continue;
                    }
                    let Ok(raw) = std::str::from_utf8(&row[..len]) else {
                        continue;
                    };
                    let id = raw
                        .rsplit_once('_')
                        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
                        .map(|(s, _)| s)
                        .unwrap_or(raw);
                    if let Some((id, _)) = absent.get_key_value(id) {
                        return Ok(Some(id));
                    }
                }
                let end = kept + n;
                kept = end.min(512);
                buf.copy_within(end - kept..end, 0);
            }
        }
    }
    Ok(None)
}
fn previous(game: &Path) -> Res<Owners> {
    match fs::read(game.join(LEDGER)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| format!("Cannot verify previous machine setup IDs. {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Owners::new()),
        Err(e) => Err(e.to_string()),
    }
}
fn blocked(id: &str, pkg: &str) -> String {
    format!("A placed or stored machine uses {id}. Keep {pkg} enabled, or reinstall that package. Remove that machine from its world and depot before uninstalling. Your saves have been left alone.")
}
pub fn removing(game: &Path, pkg: &str) -> Res<()> {
    let dir = game.join("mods").join(pkg);
    let refs = referenced(game);
    let mut removing = Owners::new();
    for p in setups(&dir) {
        if refs.contains(&name(&p)) {
            return Err(blocked(&name(&p), pkg));
        }
        removing.insert(name(&p), pkg.to_owned());
    }
    if let Some(id) = saved_id(game, &removing)? {
        return Err(blocked(id, pkg));
    }
    for m in list_mods(game)
        .iter()
        .filter(|m| m.on && m.card.depends.iter().any(|d| d == pkg))
    {
        if setups(&game.join("mods").join(&m.id)).next().is_some() {
            return Err(format!("{} needs {pkg}. Disable that setup first.", m.id));
        }
    }
    Ok(())
}
pub fn installing(game: &Path, src: &Path, pkg: &str) -> Res<()> {
    let existing = game.join("mods").join(pkg);
    let incoming: BTreeSet<_> = setups(src).map(|p| name(&p)).collect();
    let old: BTreeSet<_> = setups(&existing).map(|p| name(&p)).collect();
    if incoming.is_empty() && old.is_empty() {
        return Ok(());
    }
    if existing.exists() && (incoming != old || existing.join(".setup-origin.toml").exists()) {
        return Err(format!(
            "Package ID {pkg} already has another owner or machine identity."
        ));
    }
    let mods = list_mods(game);
    let on = mods
        .iter()
        .filter(|m| m.on)
        .map(|m| m.id.as_str())
        .collect();
    for p in setups(src) {
        verify(game, src, &p, &on)?;
        let rel = format!("machines/{}.toml", name(&p));
        if let Some(m) = mods
            .iter()
            .find(|m| m.id != pkg && locked::is_file(&spawns::mod_path(game, &m.id, &rel)))
        {
            return Err(format!("{} is already supplied by {}.", name(&p), m.id));
        }
    }
    Ok(())
}
pub fn validate(game: &Path, mods: &[ModEntry], remember: bool) -> Res<()> {
    let on: BTreeSet<_> = mods
        .iter()
        .filter(|m| m.on)
        .map(|m| m.id.as_str())
        .collect();
    let mut active = Owners::new();
    let mut known = previous(game)?;
    for m in mods {
        let dir = game.join("mods").join(&m.id);
        for p in setups(&dir) {
            let id = name(&p);
            known.entry(id.clone()).or_insert_with(|| m.id.clone());
            if !m.on {
                continue;
            }
            verify(game, &dir, &p, &on)?;
            if active.insert(id.clone(), m.id.clone()).is_some() {
                return Err(format!("Two packages claim {id}. Disable one."));
            }
            let rel = format!("machines/{id}.toml");
            if let Some(other) = on
                .iter()
                .find(|x| **x != m.id && locked::is_file(&spawns::mod_path(game, x, &rel)))
            {
                return Err(format!("{id} collides with {other}. Disable one package."));
            }
        }
    }
    for id in referenced(game) {
        if let Some(pkg) = known.get(&id) {
            if active.get(&id) != Some(pkg) {
                return Err(blocked(&id, pkg));
            }
        }
    }
    let absent: Owners = known
        .iter()
        .filter(|(id, pkg)| active.get(*id) != Some(*pkg))
        .map(|(id, pkg)| (id.clone(), pkg.clone()))
        .collect();
    if let Some(id) = saved_id(game, &absent)? {
        return Err(blocked(id, &absent[id]));
    }
    if remember && !known.is_empty() {
        known.extend(active);
        let mut tmp = tempfile::NamedTempFile::new_in(game).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut tmp, &known).map_err(|e| e.to_string())?;
        tmp.persist(game.join(LEDGER)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub fn refresh(game: &Path) -> Res<()> {
    need_closed(game)?;
    validate(game, &list_mods(game), true)
}
pub fn decorate(game: &Path, machines: &mut [spawns::Machine]) {
    let base: BTreeMap<_, _> = machines
        .iter()
        .map(|m| {
            (
                format!("{}_{}", m.class, m.kind),
                (m.name.clone(), m.extra.clone()),
            )
        })
        .collect();
    for m in machines.iter_mut().filter(|m| !m.from.is_empty()) {
        let id = format!("{}_{}", m.class, m.kind);
        let path = game
            .join("mods")
            .join(&m.from)
            .join(format!("setups/{id}.toml"));
        if let Ok(t) = table(&path) {
            if let (Ok(parent), Ok(label)) = (field(&t, "parent"), field(&t, "name")) {
                if let Some((title, extra)) = base.get(parent) {
                    let card = table(&game.join("mods").join(&m.from).join("mod.toml")).ok();
                    let title = card
                        .as_ref()
                        .and_then(|m| field(m, "name").ok())
                        .and_then(|name| name.split_once(" / "))
                        .map(|(base, _)| base.trim())
                        .filter(|base| !base.is_empty())
                        .unwrap_or(title);
                    m.name = format!("{title} · {label}");
                    if m.extra.is_empty() {
                        m.extra = extra.clone()
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MOD: &str = "dtv_dozer_cat_red";
    const ID: &str = "dozer_cat_red";
    const CONFIG: &str =
        "[body]\nmass=38000\ncolor=[0.8,0.6,0.1]\n[mesh]\nfile='cat.mesh'\nrig='cat_rig.toml'\n";
    fn put(root: &Path, file: &str, bytes: &str) {
        let p = root.join(file);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let g = t.path();
        for pkg in ["cat", "dt_tools", MOD] {
            put(
                g,
                &format!("mods/{pkg}/mod.toml"),
                &format!("id='{pkg}'\nversion='1'\n"),
            )
        }
        put(g, "mods/cat/machines/dozer_cat.toml", CONFIG);
        put(g, "mods/cat/machines/cat.mesh", "fixture");
        put(g, "mods/cat/machines/cat_rig.toml", "fixture");
        put(
            g,
            &format!("mods/{MOD}/machines/{ID}.toml"),
            &CONFIG.replace("0.8,0.6,0.1", "0.1,0.2,0.3"),
        );
        put(
            g,
            &format!("mods/{MOD}/setups/{ID}.toml"),
            "parent='dozer_cat'\nparent_mod='cat'\nname='Red'\norder=10\n",
        );
        t
    }
    #[test]
    fn paint_only_and_missing_parent() {
        let t = fixture();
        let g = t.path();
        validate(g, &list_mods(g), true).unwrap();
        let mut mods = list_mods(g);
        mods.iter_mut().find(|x| x.id == "cat").unwrap().on = false;
        assert!(validate(g, &mods, false).unwrap_err().contains("needs cat"));
    }
    #[test]
    fn duplicate_owner_and_physics_changes_are_rejected() {
        let t = fixture();
        let g = t.path();
        let src = g.join("mods").join(MOD);
        assert!(installing(g, &src, "another")
            .unwrap_err()
            .contains("already supplied"));
        put(
            g,
            &format!("mods/{MOD}/machines/{ID}.toml"),
            &CONFIG.replace("38000", "12000"),
        );
        assert!(validate(g, &list_mods(g), false)
            .unwrap_err()
            .contains("mechanical"));
    }
    #[test]
    fn saved_copy_blocks_without_depot_even_across_read_boundary() {
        let t = fixture();
        let game = t.path();
        put(game, "steam_appid.txt", "5275590");
        let dir = game.join("out/home/123/saves");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mine.save");
        let mut data = b"DIGSAVEG".to_vec();
        data.resize(65536, 0);
        data.extend(b"\x0fdozer_cat_red_2\x05dozer");
        fs::write(&path, &data).unwrap();
        assert!(removing(game, MOD).unwrap_err().contains("dozer_cat_red"));
        data.truncate(65536);
        data.extend(b"\x0fdozer_cat_red_x\x05dozer");
        fs::write(&path, &data).unwrap();
        removing(game, MOD).unwrap();
    }
    #[test]
    fn saved_instance_blocks_removal_and_remembers_manual_deletion() {
        let t = fixture();
        let g = t.path();
        validate(g, &list_mods(g), true).unwrap();
        put(
            g,
            "dt_station_depot.txt",
            "spawned\tYard\tdozer\tdozer_cat_red_2\tmachines/dozer_cat_red.toml\tcat_red\n",
        );
        assert!(removing(g, MOD).is_err());
        fs::rename(g.join("mods").join(MOD), g.join("disabled")).unwrap();
        assert!(validate(g, &list_mods(g), true).unwrap_err().contains(MOD));
        fs::rename(g.join("disabled"), g.join("mods").join(MOD)).unwrap();
        validate(g, &list_mods(g), true).unwrap();
        put(g, "dt_station_depot.txt", "");
        removing(g, MOD).unwrap();
    }
}

pub const TOOLS: &str = "75a6bbfdd065ceec3387370313aac615390f16183575da0dbcce1b2fc6a7236d\t63588352\tdt_tools/dt_breaker_27366926.dll";

pub fn check_kit(game: &Path) -> Res<()> {
    if !which_game(game).is_some_and(|g| matches!(g.build,27366926|27535554)) {
        return Err("Equipment Spawner requires a supported Steam build.".into());
    }
    let mut required = BTreeSet::from(["dt_tools", "machine_pbr", "d8t", "dozer_d8t_live_screen"]);
    for row in include_str!("spawner_studio.tsv").lines() {
        let mut parts = row.split('\t');
        let hash = parts.next().unwrap();
        let size = parts.next().unwrap().parse::<u64>().unwrap();
        let rel = parts.next().unwrap();
        if let Some(rest) = rel.strip_prefix("mods/") {
            required.insert(rest.split('/').next().unwrap());
        }
        let path = game.join(rel);
        if !crate::workshop::regular(&path, false).unwrap_or(false)
            || !fs::metadata(&path).is_ok_and(|m| m.len() == size)
            || sha_file(&path)? != hash
        {
            return Err(format!(
                "Missing or changed Equipment Spawner file {rel}. Run Set Up Mods."
            ));
        }
    }
    let enabled = spawns::on_mods(game);
    if !enabled.iter().any(|m| m.starts_with("dtv_") && required.contains(m.as_str())) {
        return Ok(());
    }
    for id in required {
        if !enabled.iter().any(|m| m == id) {
            return Err(format!("Equipment Spawner requires {id} enabled."));
        }
    }
    let pos = |id: &str| enabled.iter().position(|m| m == id);
    if pos("dozer_d8t_live_screen") < pos("d8t") {
        return Err("Load the D8T live screen after d8t to match the paint masks.".into());
    }
    if pos("dtv_d8t_finish") < pos("machine_pbr") {
        return Err("Load D8T surface materials after machine_pbr.".into());
    }
    Ok(())
}

#[cfg(test)]
mod kit_tests {
    use super::*;
    #[test]
    fn protected_kit_matches_supported_build() {
        let mut paths = BTreeSet::new();
        for line in include_str!("spawner_studio.tsv").lines().chain([TOOLS]) {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 3);
            assert_eq!(fields[0].len(), 64);
            assert!(fields[0].bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(fields[1].parse::<u64>().unwrap() > 0);
            assert!(dtcrypt::safe_rel(fields[2]) && paths.insert(fields[2]));
            assert!(!fields[2].ends_with(".mesh"));
        }
        assert!(paths.contains("dt_tools/dt_breaker_27366926.dll"));
        assert!(paths.contains("dt_custom/mod.dtenc"));
        assert_eq!(paths.iter().filter(|p| p.ends_with("mod.dtenc")).count(), 7);
    }
}
