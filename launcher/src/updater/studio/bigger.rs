//! The bigger screener and the bigger wheeled crusher (1.5.86): the game's own machines, made larger, a mod each. While
//! one is on it takes the normal machine's place, so both arrive switched off: the player switches them on in Mods.
//! Added once and noted in a receipt, like the new machines: what a player removes or changes afterwards stays that way.
use super::*;
pub(super) struct Bigger {
    id: &'static str,
    pack: &'static str,
    tag: &'static str,
    size: u64,
    digest: &'static str,
    files: &'static str,
    receipt: &'static str,
    /// The card of an older version of the same mod, which this one takes over; "" when there was none. (The first bigger
    /// crusher came out at the normal size since game 0.2.0.)
    was: &'static str,
    said: &'static str,
}
pub(super) const ALL: [Bigger; 2] = [
    Bigger {
        id: "screener_xl",
        pack: "Screener-1.5.86.zip",
        tag: "v1.5.86",
        size: 1338013,
        digest: "385b7b1ef790f122a2c58e43ca2408d6c83e5af94563a03a5c0f9dd59b79edeb",
        files: include_str!("screener.tsv"),
        receipt: "mods/.installed/screener_xl.txt",
        was: "",
        said: "The bigger screener is in Mods, switched off.",
    },
    Bigger {
        id: "wheeled_crusher_xl",
        pack: "Crusher-1.5.86.zip",
        tag: "v1.5.86",
        size: 2420573,
        digest: "68ebe130ed62859f94a51022e82710ba84f26b2818c9ad1b6e23ddff9dcdd900",
        files: include_str!("crusher.tsv"),
        receipt: "mods/.installed/wheeled_crusher_xl.txt",
        was: "f572a7b0a34692d34cc680d263d776c799a17f00ceea563455b095d8ec930b06",
        said: "The bigger crusher is in Mods, switched off.",
    },
];

impl Bigger {
    fn rows(&self) -> impl Iterator<Item = (&'static str, u64, &'static str)> {
        self.files.lines().map(|l| {
            let mut c = l.split('\t');
            (c.next().unwrap(), c.next().unwrap().parse().unwrap(), c.next().unwrap())
        })
    }
    /// Not put in yet, or Fix my mods has put the older version back.
    fn pending(&self, game: &Path) -> bool {
        !fs::read_to_string(game.join(self.receipt)).is_ok_and(|t| t.trim() == self.digest)
            || !self.was.is_empty() && fs::read(game.join("mods").join(self.id).join("mod.toml")).is_ok_and(|b| sha_bytes(&b) == self.was)
    }
    /// The new load order, and whether the mod's files are to be put in: not when it is listed or there already, unless
    /// what is there is the older version. It goes into `off`, never into `order`.
    fn plan(&self, game: &Path, text: &str) -> Res<(String, bool)> {
        let mut doc = text.parse::<toml_edit::DocumentMut>().map_err(err)?;
        doc.get("order").and_then(|v| v.as_array()).ok_or("Invalid load order")?;
        let card = checked(game, &format!("mods/{}/mod.toml", self.id))?;
        let older = !self.was.is_empty() && card.is_file() && sha_file(&card)? == self.was;
        let listed = ["order", "off"]
            .iter()
            .any(|k| doc.get(k).and_then(|v| v.as_array()).is_some_and(|l| l.iter().any(|v| v.as_str() == Some(self.id))));
        if !older && (listed || card.parent().unwrap().exists()) {
            return Ok((text.into(), false));
        }
        doc["order"].as_array_mut().unwrap().retain(|v| v.as_str() != Some(self.id));
        if doc.get("off").and_then(|v| v.as_array()).is_none() {
            doc["off"] = toml_edit::value(toml_edit::Array::new());
        }
        let off = doc["off"].as_array_mut().unwrap();
        if !off.iter().any(|v| v.as_str() == Some(self.id)) {
            off.push(self.id);
        }
        Ok((doc.to_string(), true))
    }
    fn stage(&self, game: &Path, root: &Path, order: &mut String, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<&'static str> {
        if !self.pending(game) {
            return Ok("");
        }
        let (next, add) = self.plan(game, order)?;
        if add {
            super::super::transfer::check_space(root, self.rows().map(|r| r.1).sum())?;
            let path = cached(game, pr, cancel, self.pack, self.tag, self.size, self.digest)?;
            let mut z = zip::ZipArchive::new(fs::File::open(path).map_err(err)?).map_err(err)?;
            for (hash, n, rel) in self.rows() {
                super::super::repair::cancelled(cancel)?;
                let mut entry = z.by_name(rel).map_err(err)?;
                let dst = root.join(rel);
                fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
                let len = std::io::copy(&mut entry, &mut fs::File::create_new(&dst).map_err(err)?).map_err(err)?;
                if len != n || sha_file(&dst)? != hash {
                    return Err(format!("{rel} did not arrive whole. Try again."));
                }
                paths.push(rel.into());
            }
            let files: Vec<_> = self.rows().map(|(h, n, r)| (r, n, h)).collect();
            if let Some(text) = renewed::listed(game, self.id, &files)? {
                let rel = format!("mods/.installed/{}.toml", self.id);
                fs::create_dir_all(root.join("mods/.installed")).map_err(err)?;
                fs::write(root.join(&rel), text).map_err(err)?;
                paths.push(rel);
            }
        }
        let dst = root.join(self.receipt);
        fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
        fs::write(&dst, self.digest).map_err(err)?;
        paths.push(self.receipt.into());
        *order = next;
        Ok(if add { self.said } else { "" })
    }
}
/// The card the bigger crusher has now, for the check of the official files.
pub(crate) fn card(path: &str) -> Option<(u64, &'static str)> {
    ALL.iter().filter(|b| !b.was.is_empty()).flat_map(|b| b.rows()).find(|r| r.2.strip_prefix("mods/") == Some(path)).map(|r| (r.1, r.0))
}
pub(super) fn pending(game: &Path) -> bool {
    ALL.iter().any(|b| b.pending(game))
}
pub(super) fn stage(game: &Path, root: &Path, order: &mut String, paths: &mut Vec<String>, pr: &Progress, cancel: &AtomicBool) -> Res<String> {
    let mut said = Vec::new();
    for b in &ALL {
        said.push(b.stage(game, root, order, paths, pr, cancel)?);
    }
    said.retain(|s| !s.is_empty());
    Ok(said.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(s: &str, k: &str) -> Vec<String> {
        s.parse::<toml_edit::DocumentMut>().unwrap()[k].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    }
    const OLD_CARD: &str = "id = \"wheeled_crusher_xl\"\nname = \"Bigger wheeled crusher\"\nversion = \"0.1.0\"\nsource = \"\"\nneeds_patches = [\"variants\"]\ndepends = [\"dt_tools\"]\nembeds = []\nconflicts = []\n";
    #[test]
    fn it_arrives_switched_off() {
        for b in &ALL {
            let t = tempfile::tempdir().unwrap();
            for start in ["order=['dt_tools']\noff=[]", "order=['dt_tools']"] {
                let (s, add) = b.plan(t.path(), start).unwrap();
                assert!(add && list(&s, "off") == [b.id] && list(&s, "order") == ["dt_tools"], "{s}");
                assert!(!b.plan(t.path(), &s).unwrap().1);
            }
        }
    }
    #[test]
    fn one_the_player_has_stays_as_it_is() {
        for b in &ALL {
            let t = tempfile::tempdir().unwrap();
            let on = format!("order=['dt_tools','{}']\noff=[]", b.id);
            assert_eq!(b.plan(t.path(), &on).unwrap(), (on.clone(), false));
            fs::create_dir_all(t.path().join("mods").join(b.id)).unwrap();
            fs::write(t.path().join("mods").join(b.id).join("mod.toml"), "id = 'their own'").unwrap();
            assert_eq!(b.plan(t.path(), &on).unwrap(), (on, false));
            assert!(!b.plan(t.path(), "order=['dt_tools']\noff=[]").unwrap().1);
        }
    }
    #[test]
    fn the_first_bigger_crusher_is_taken_over_and_switched_off() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(sha_bytes(OLD_CARD.as_bytes()), ALL[1].was);
        fs::create_dir_all(t.path().join("mods/wheeled_crusher_xl")).unwrap();
        fs::write(t.path().join("mods/wheeled_crusher_xl/mod.toml"), OLD_CARD).unwrap();
        let (s, add) = ALL[1].plan(t.path(), "order=['dt_tools','wheeled_crusher_xl','k10']\noff=['x']").unwrap();
        assert!(add && list(&s, "order") == ["dt_tools", "k10"] && list(&s, "off") == ["x", "wheeled_crusher_xl"], "{s}");
        // switched off by the player before: the newer files come in, it stays off
        let (s, add) = ALL[1].plan(t.path(), "order=['dt_tools']\noff=['wheeled_crusher_xl']").unwrap();
        assert!(add && list(&s, "off") == ["wheeled_crusher_xl"], "{s}");
        assert!(card("wheeled_crusher_xl/mod.toml").is_some_and(|c| c.1 != ALL[1].was) && card("screener_xl/mod.toml").is_none());
    }
    #[test]
    fn the_lists_are_complete_and_stay_inside_the_mods() {
        for b in &ALL {
            let own = format!("mods/{}/", b.id);
            assert!(b.rows().any(|r| r.2 == format!("{own}mod.toml")) && b.rows().any(|r| r.2.starts_with(&format!("{own}machines/")) && r.2.ends_with(".mesh")));
            for (h, n, rel) in b.rows() {
                assert!(h.len() == 64 && n > 0 && rel.starts_with(&own) && !rel.contains("..") && !rel.contains('\\'), "{rel}");
            }
            assert!(b.pack.ends_with(&format!("-{}.zip", b.tag.trim_start_matches('v'))) && b.digest.len() == 64 && b.size > 0);
        }
    }
    #[test]
    fn the_receipt_ends_it() {
        let t = tempfile::tempdir().unwrap();
        assert!(pending(t.path()));
        fs::create_dir_all(t.path().join("mods/.installed")).unwrap();
        for b in &ALL {
            assert!(b.pending(t.path()));
            fs::write(t.path().join(b.receipt), b.digest).unwrap();
        }
        assert!(!pending(t.path()));
        // after a repair the older crusher is back: it is taken over again
        fs::create_dir_all(t.path().join("mods/wheeled_crusher_xl")).unwrap();
        fs::write(t.path().join("mods/wheeled_crusher_xl/mod.toml"), OLD_CARD).unwrap();
        assert!(pending(t.path()));
    }
}
