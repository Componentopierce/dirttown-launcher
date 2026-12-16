//! A read-only crop of the author's terrain recipe in original world coordinates.
//! Actual tree/rock placement, vegetation, surface masks and water are built by
//! the vanilla site loader. Do not import machines, scripts, tasks or save data.
use super::route::Plan;
use std::{collections::HashMap, path::Path};
#[derive(Clone)]
pub struct Scene {
    pub sources: Vec<super::recipes::Stamp>,
    pub cache_frame: bool,
    pub resume: Option<f64>,
    pub files: HashMap<String, Vec<u8>>,
    packed: Vec<(String, String)>,
    pub plan: Plan,
    pub survey: super::route::Survey,
}
impl Scene {
    pub unsafe fn finish(&mut self) -> bool {
        for (key, name) in self.packed.drain(..) {
            let Some(v) = super::packed(&name) else {
                return false;
            };
            self.files.insert(key, v);
        }
        true
    }
}
fn file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let f = std::fs::File::open(path).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > limit || m.len() == 0 {
        return None;
    }
    let mut v = Vec::with_capacity(m.len() as usize);
    f.take(limit + 1).read_to_end(&mut v).ok()?;
    (v.len() as u64 <= limit).then_some(v)
}
fn section<'a>(s: &'a str, name: &str) -> &'a str {
    let Some((_, b)) = s.split_once(&format!("\n[{name}]")) else {
        return "";
    };
    b.split("\n[").next().unwrap_or_default().trim()
}
fn field(s: &str, k: &str) -> Option<f32> {
    s.lines().find_map(|l| {
        if l.trim_start().starts_with(k) {
            number(l.trim(), k)
        } else {
            None
        }
    })
}
fn xy(s: &str) -> Option<[f32; 2]> {
    Some([number(s, "x")?, number(s, "z")?])
}
fn near(x: f32, z: f32, cx: f32, cz: f32, r: f32) -> bool {
    (x - cx).abs() <= r && (z - cz).abs() <= r
}
fn touches(line: &str, cx: f32, cz: f32, r: f32) -> bool {
    let hd = &line[..line.floor_char_boundary(780)];
    let radius = r + number(hd, "radius").unwrap_or(0.).abs().min(1500.);
    if let Some([x, z]) = xy(hd) {
        if near(x, z, cx, cz, radius) {
            return true;
        }
        if let Some(p) = array(line, "points") {
            let mut v = numbers(p);
            while let (Some(x), Some(z), Some(_)) = (v.next(), v.next(), v.next()) {
                if near(x, z, cx, cz, radius) {
                    return true;
                }
            }
        }
        return false;
    }
    true
}
fn location(water: &[[f32; 2]], c: [f32; 2], sx: f32, sz: f32) -> [f32; 2] {
    // Pick a bank well inside the map rather than the middle of an empty lake.
    let mut best = (f32::MAX, c);
    for &[x, z] in water.iter().step_by((water.len() / 160).max(1)) {
        let distance = ((x - c[0]) / sx).hypot((z - c[1]) / sz);
        let density = water.iter().filter(|p| near(p[0], p[1], x, z, 42.)).count();
        let cost = distance + 0.0015 * (density as f32 - 12.).abs().min(100.);
        if cost < best.0 {
            best = (cost, [x, z]);
        }
    }
    best.1
}
fn table_copy(source: &str, keys: &[&str]) -> String {
    let mut result = String::new();
    let mut balance = 0i32;
    for line in source.lines() {
        if balance == 0
            && !line
                .split_once('=')
                .is_some_and(|(k, _)| keys.contains(&k.trim()))
        {
            continue;
        }
        balance += line.matches('[').count() as i32 - line.matches(']').count() as i32;
        result.push_str(line);
        result.push('\n');
    }
    result
}
pub fn read(path: &Path, src: Option<Vec<u8>>) -> Option<Scene> {
    let virtual_site = src.is_some();
    let mut sources = Vec::new();
    if !virtual_site {
        sources.push(super::recipes::Stamp::get(path)?);
    }
    let data = match src {
        Some(v) => v,
        None => file(path, 84 * 1024 * 1024)?,
    };
    let data = std::str::from_utf8(&data)
        .ok()?
        .trim_start_matches('\u{feff}');
    let site = section(data, "site");
    let cs = field(site, "cell_size").unwrap_or(0.25);
    let n = field(site, "cells")?;
    if !(0.1..=1.).contains(&cs) || !(64.0..=16384.).contains(&n) {
        return None;
    }
    let mut rect = [0., 0., cs * n, cs * n];
    let mut water = Vec::new();
    let mut survey = super::route::Survey::default();
    let mut has_map = false;
    let mut rows = Vec::new();
    let mut hour = 14.;
    for line in data.lines() {
        let l = line.trim().trim_end_matches(',').trim_end();
        if !l.starts_with('{') || !l.ends_with('}') || l.len() > 1_100_000 {
            continue;
        }
        let hd = &l[..l.floor_char_boundary(450)];
        let Some(tool) = quoted(hd, "tool") else {
            continue;
        };
        match tool {
            "site_rect" => {
                if let Ok(v) = numbers(array(l, "rect")?)
                    .take(4)
                    .collect::<Vec<_>>()
                    .try_into()
                {
                    rect = v
                }
                continue;
            }
            "site_set" => {
                if quoted(hd, "kind") == Some("weather") {
                    hour = number(hd, "hour").unwrap_or(14.).clamp(9., 16.5)
                }
            }
            "water_level" | "spring" | "water_pour" => {
                if water.len() < 6000 {
                    if let Some(pos) = xy(hd) {
                        water.push(pos);
                        if tool == "water_level" {
                            survey.water.push([
                                pos[0] as f64,
                                pos[1] as f64,
                                number(hd, "radius").unwrap_or(5.) as f64,
                                number(hd, "height").unwrap_or(-500.) as f64,
                            ]);
                        }
                    }
                }
            }
            "heightmap" => has_map = true,
            "field_move" | "field_sharpen" | "field_smooth" | "noise" | "vegetation"
            | "vegetation_thin" | "tree" | "trees" | "tree_brush" | "tree_thin" | "rock"
            | "rock_brush" | "paint" | "cover" | "vegetation_cover" | "raise" | "lower"
            | "smooth" | "lift" | "flatten" | "peak" | "patch" | "swamp" | "forest_floor"
            | "road" | "block" | "prop" | "terrace" | "spread" | "pile" | "ramp" | "profile"
            | "race_track" => {}
            _ => continue,
        }
        if rows.len() >= 150000 {
            return None;
        }
        rows.push((tool, l));
    }
    let [x0, z0, x1, z1] = rect;
    let (sx, sz) = (x1 - x0, z1 - z0);
    if !(64.0..=8192.).contains(&sx) || !(64.0..=8192.).contains(&sz) {
        return None;
    }
    let c = [(x0 + x1) * 0.5, (z0 + z1) * 0.5];
    let mut spot = location(&water, c, sx, sz);
    let stem = path.file_stem()?.to_str()?;
    // A few hand-framed valleys, to put a bend in the stream left of the register.
    survey.opening = match stem {
        "amber_creek" => 225,
        "horseshoe_basin" => 24,
        "tamarack_ridges_04" => 23,
        "catawba_falls" => 38,
        "phantomridge" => 46,
        "blackwater_wilds" => 26,
        _ => 0,
    };
    let (hero, turn) = match stem {
        "horseshoe_basin" => ([112., -144.], 0.),
        "blackwater_narrows" => ([-304., 144.], std::f64::consts::PI),
        "blackwater_wilds" => ([80., -16.], -std::f64::consts::FRAC_PI_2),
        "tamarack_ridges_04" => ([-144., -376.], std::f64::consts::PI),
        "phantomridge" => ([-528., 416.], 0.18),
        "catawba_falls" => ([368., 224.], std::f64::consts::FRAC_PI_2),
        "deadfall_canyon_falls" => ([-304., 112.], -std::f64::consts::FRAC_PI_2),
        "crossroads" => ([96., -144.], 0.3),
        "huon_river_woodland_v13" => ([576., 144.], 0.15),
        "hillyhauls2" => ([528., 144.], -0.1),
        "demo2" | "flower_hill" => ([80., 128.], 0.),
        "flower_quarries" => ([96., 160.], -1.57),
        "flower_works" => ([64., 144.], 1.4),
        "valley" | "emberfall" => ([336., 144.], 0.),
        "ironwood_valley" => ([256., 112.], 0.24),
        "pinecrest_rally" => ([96., 96.], 1.5),
        _ => (spot, 0.),
    };
    if hero[0] >= x0 && hero[0] <= x1 && hero[1] >= z0 && hero[1] <= z1 {
        spot = hero
    }
    let cell = cs.clamp(0.25, 0.5);
    let block = cell * 32.;
    let max_side = if matches!(
        stem,
        "blackwater_wilds"
            | "blackwater_narrows"
            | "catawba_falls"
            | "horseshoe_basin"
            | "phantomridge"
            | "tamarack_ridges_04"
            | "deadfall_canyon_falls"
    ) {
        256.
    } else {
        224.
    };
    let side = (sx.min(sz).min(max_side) / (2. * block)).floor() * (2. * block);
    let half = side * 0.5;
    // Origins must be aligned with a 32-cell native block in both directions.
    let align = |p: f32, x: f32, end: f32| {
        let lo = ((x + half) / block).ceil();
        let hi = ((end - half) / block).floor();
        (p / block).round().max(lo).min(hi) * block
    };
    let cx = align(spot[0], x0, x1);
    let cz = align(spot[1], z0, z1);
    survey
        .water
        .retain(|p| near(p[0] as f32, p[1] as f32, cx, cz, half + 2.));
    let mut scene = Scene {
        sources,
        cache_frame: false,
        resume: None,
        survey,
        files: HashMap::new(),
        packed: Vec::new(),
        plan: Plan {
            cx: cx as f64,
            cz: cz as f64,
            side: side as f64,
            turn,
        },
    };
    let mut text = format!(
        "name = \"start\"\nrecipe = [\n{{ tool = \"site_rect\", rect = [{},{},{},{}] }},\n",
        cx - half,
        cz - half,
        cx + half,
        cz + half
    );
    let dir = path.parent()?;
    let mut aliases = HashMap::<String, String>::new();
    let mut total = 0;
    let mut count = 0;
    let mut budget = [0usize; 4];
    for (tool, l) in rows {
        let hd = &l[..l.floor_char_boundary(400)];
        if tool == "site_set"
            && !matches!(
                quoted(hd, "kind"),
                Some("weather" | "layers" | "bedding" | "open_edge")
            )
        {
            continue;
        }
        if tool == "field_move" || tool == "field_sharpen" {
            let mut v = numbers(array(l, "at").unwrap_or(""));
            let mut any = false;
            while let (Some(x), Some(z)) = (v.next(), v.next()) {
                if near(x, z, cx, cz, half + 32.) {
                    any = true;
                    break;
                }
            }
            if !any {
                continue;
            }
        } else if !matches!(
            tool,
            "heightmap" | "site_set" | "noise" | "cover" | "vegetation_cover"
        ) && !touches(l, cx, cz, half + 1.)
        {
            continue;
        }
        if matches!(tool, "water_pour" | "profile" | "pile" | "spread" | "patch") {
            continue;
        }
        // Long editor brush trails can contain thousands of sub-metre samples.
        // Preserve the original stroke shapes but cull distant samples and coalesce
        // points closer than one rendered ground cell in a preview.
        let clipped;
        let l = if matches!(
            tool,
            "vegetation"
                | "paint"
                | "rock_brush"
                | "smooth"
                | "lower"
                | "lift"
                | "tree_brush"
                | "raise"
                | "tree_thin"
                | "vegetation_thin"
        ) && l.len() > 300
        {
            let Some(v) = array(l, "points") else {
                continue;
            };
            let mut coords = numbers(v);
            let mut prev = (-1e7f32, -1e7f32);
            let mut pts = String::new();
            let r = number(hd, "radius").unwrap_or(0.);
            let step = (r * 0.09).clamp(cell, 1.0);
            while let (Some(x), Some(z), Some(w)) = (coords.next(), coords.next(), coords.next()) {
                if !near(x, z, cx, cz, half + r + 1.) || (prev.0 - x).hypot(prev.1 - z) < step {
                    continue;
                }
                prev = (x, z);
                if !pts.is_empty() {
                    pts.push(',')
                }
                pts.push_str(&format!("[{x},{z},{w}]"));
            }
            if pts.is_empty() {
                continue;
            }
            clipped = l.replacen(v, &pts, 1);
            &clipped
        } else {
            l
        };
        let idx = match tool {
            "vegetation" | "vegetation_thin" => 0,
            "paint" | "smooth" | "lower" | "raise" | "lift" => 1,
            "rock_brush" | "rock" => 2,
            _ => 3,
        };
        budget[idx] += l.len();
        if budget[idx] > [500_000, 480_000, 240_000, 12_000_000][idx] {
            continue;
        }

        if tool == "tree" || tool == "rock" || tool == "prop" || tool == "block" {
            if let Some([x, z]) = xy(hd) {
                if !near(x, z, cx, cz, half - 0.5) {
                    continue;
                }
            }
        }
        if tool == "tree" {
            if let Some([x, z]) = xy(hd) {
                let k = number(hd, "scale").unwrap_or(1.).clamp(0.4, 2.);
                scene
                    .survey
                    .trees
                    .push([x as f64, z as f64, 22. * k as f64]);
            }
        } else if matches!(tool, "tree_brush" | "trees") {
            scene.survey.brush = true;
        }
        if l.contains("file =") || l.contains("file=") {
            if !matches!(tool, "heightmap" | "cover" | "vegetation_cover") {
                continue;
            }
            let name = quoted(l, "file")?;
            if name.starts_with('.')
                || name.len() > 160
                || name.contains(['\\', '/', ':', '\0'])
                || !name.to_lowercase().ends_with(".png")
            {
                return None;
            }
            if !aliases.contains_key(name) {
                if aliases.len() >= 12 {
                    return None;
                }
                let alias = format!("fly{}.png", aliases.len());
                let k = format!("ui/{alias}");
                let f = dir.join(name);
                if virtual_site {
                    scene.packed.push((k, f.to_str()?.replace('\\', "/")))
                } else {
                    let p = f.canonicalize().ok()?;
                    if p.parent()? != dir.canonicalize().ok()? {
                        return None;
                    }
                    scene.sources.push(super::recipes::Stamp::get(&f)?);
                    let v = file(&p, 36 * 1024 * 1024)?;
                    if v.len() < 24 || !v.starts_with(b"\x89PNG\r\n\x1a\n") {
                        return None;
                    }
                    let dim = |i| u32::from_be_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
                    if dim(16) > 8192 || dim(20) > 8192 {
                        return None;
                    }
                    total += v.len();
                    if total > 80 * 1024 * 1024 {
                        return None;
                    }
                    scene.files.insert(k, v);
                }
                aliases.insert(name.into(), alias);
            }
            let mut row = l.replace(name, &aliases[name]);
            if number(hd, "sx") == Some(0.) && number(hd, "sz") == Some(0.) {
                if let Some(at) = array(l, "at") {
                    row = row.replacen(&format!("[{at}]"), &format!("[{},{}]", c[0], c[1]), 1);
                }
                row = row
                    .replace("sx = 0,", &format!("sx = {sx},"))
                    .replace("sz = 0,", &format!("sz = {sz},"));
            }
            text.push_str(&row);
        } else {
            text.push_str(l)
        }
        text.push_str(",\n");
        count += 1;
        if text.len() > 14 * 1024 * 1024 || count > 18000 {
            return None;
        }
    }
    let tree_list = section(data, "tree_list");
    if let Some(name) = quoted(tree_list, "file") {
        if !name.contains(['\\', '/', ':', '\0'])
            && !name.starts_with('.')
            && name.ends_with(".csv")
            && !virtual_site
        {
            let p = dir.join(name).canonicalize().ok()?;
            if p.parent()? != dir.canonicalize().ok()? {
                return None;
            }
            scene
                .sources
                .push(super::recipes::Stamp::get(&dir.join(name))?);
            let csv = file(&p, 12 * 1024 * 1024)?;
            for l in std::str::from_utf8(&csv).ok()?.lines().skip(1).take(120000) {
                let mut fields = l.split(',');
                let Some(k @ ("pine" | "birch" | "oak" | "spruce" | "aspen")) = fields.next()
                else {
                    continue;
                };
                let (Some(x), Some(z)) = (
                    fields.next().and_then(numeric),
                    fields.next().and_then(numeric),
                ) else {
                    continue;
                };
                if !near(x, z, cx, cz, half - 0.5) {
                    continue;
                }
                let ht = fields.next().and_then(numeric).unwrap_or(20.);
                scene.survey.trees.push([x as f64, z as f64, ht as f64]);
                let scale = (ht / 22.).clamp(0.45, 1.55);
                text.push_str(&format!("{{ tool = \"tree\", x = {x}, z = {z}, species = \"{k}\", scale = {scale} }},\n"));
                count += 1;
                if count >= 18000 {
                    break;
                }
            }
        }
    }
    text.push_str(&format!(
        "]\n[site]\ncells = {}\ncell_size = {cell}\nticks = 1\n",
        (side / cell) as u32
    ));
    text.push_str(&table_copy(
        site,
        &[
            "base",
            "layers",
            "materials",
            "seed",
            "season",
            "wetness",
            "weather",
            "grade_limit",
        ],
    ));
    let field_data = section(data, "field");
    if !field_data.is_empty() {
        text.push_str("[field]\n");
        text.push_str(&table_copy(field_data, &["spacing", "height", "seed"]));
    }
    for item in data.split("\n[[feature]]").skip(1).take(80) {
        let f = item.split("\n[").next()?.trim();
        if f.len() > 12000 || f.contains("file") || !touches(f, cx, cz, half) {
            continue;
        }
        text.push_str("[[feature]]\n");
        text.push_str(f);
        text.push('\n');
    }
    let x = cx + half * 0.84;
    let z = cz + half * 0.82;
    text.push_str(&format!("[dozer]\nx = {x}\nz = {z}\nyaw_deg = 35\n[camera]\nx = {cx}\ny = 70\nz = {}\nlook_at = [{cx},20,{cz}]\nhour = {hour}\n",cz+0.24*side));
    // Validate the generated document before giving any bytes to the engine.
    let parsed = text.parse::<toml::Table>().ok()?;
    if parsed.keys().any(|k| {
        !matches!(
            k.as_str(),
            "name" | "recipe" | "site" | "feature" | "dozer" | "camera" | "field"
        )
    }) {
        return None;
    }
    if has_map && aliases.is_empty() {
        return None;
    }
    scene
        .files
        .insert("ui/start.toml".into(), text.into_bytes());
    Some(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_crop_has_no_missions_or_spawn() {
        let t = br#"name = "abc"
recipe = [
{ tool = "site_rect", rect = [-512, -512, 512, 512] },
{ tool = "mission_set", title = "test" },
{ tool = "spawn", machine="test" },
{ tool = "tree", x=2, z=10, species="pine" },
{ tool = "tree", x=405, z=502, species="pine" },
]
[site]
cells = 1024
cell_size = 0.25
base = 0
"#;
        let scene = read(Path::new("sites/example.toml"), Some(t.to_vec())).unwrap();
        let s = std::str::from_utf8(&scene.files["ui/start.toml"]).unwrap();
        assert!(!s.contains("mission_set") && !s.contains("spawn"));
        assert_eq!(s.matches("pine").count(), 1);
        assert!(s.contains("[-112,-112,112,112]"));
    }
    #[test]
    fn local_parent_and_invalid_grid_ignored() {
        for t in [
            r#"{ tool = "heightmap", file = "../other.png" }"#,
            r#"{ tool = "site_rect", rect = [0,0,-1,-1] }"#,
        ] {
            let site = format!("recipe = [\n{t}\n]\n[site]\ncells = 512\n");
            assert!(read(Path::new("sites/test.toml"), Some(site.into_bytes())).is_none());
        }
    }
}

fn key<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(i) = s.get(at..)?.find(k) {
        let p = at + i;
        at = p + k.len();
        if p > 0 && !b" \t,{".contains(&s.as_bytes()[p - 1]) {
            continue;
        }
        if let Some(after) = s.get(at..)?.trim_start().strip_prefix('=') {
            return Some(after.trim_start());
        }
    }
    None
}
fn quoted<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let s = key(s, k)?;
    let q = s.chars().next()?;
    if !matches!(q, '"' | '\'') {
        return None;
    }
    s[1..].split(q).next()
}
fn numeric(v: &str) -> Option<f32> {
    let f = v.trim().parse::<f32>().ok()?;
    (f.is_finite() && f.abs() < 50000.).then_some(f)
}
fn number(s: &str, k: &str) -> Option<f32> {
    numeric(key(s, k)?.split([',', ']', '}', ' ', '\r', '\n']).next()?)
}
fn numbers(s: &str) -> impl Iterator<Item = f32> + '_ {
    s.split([',', '[', ']', ' ', '\t']).filter_map(numeric)
}
fn array<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    let t = key(s, k)?.strip_prefix('[')?;
    let mut d = 1;
    for (i, b) in t.bytes().enumerate() {
        if b == b'[' {
            d += 1
        }
        if b == b']' {
            d -= 1;
            if d == 0 {
                return Some(&t[..i]);
            }
        }
    }
    None
}
