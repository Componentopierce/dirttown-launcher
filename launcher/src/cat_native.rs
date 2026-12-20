//! The format-2 root is implicitly the item frame on 0.2.0. The original
//! carrier stays byte-identical for older builds, repairs and imports.
use crate::core::{sha_bytes, Res};
use std::{fs, io::Write, path::Path};

pub struct Definition {
    id: &'static str,
    pub file: &'static str,
    pub original: &'static str,
    pub current: &'static str,
    pub size: u64,
}

static CATS: [Definition; 2] = [
    Definition {
        id: "cat6090_fs",
        file: "cat6090_fs.toml",
        original: "8f129b76f59817c035b6586083eb828ca8739f304abfaa58eb5b6781eb9cb93e",
        current: "9be5ad0fbef3cb6ae0c3944b21178466089ba023d9ed0e19c3afb6ec892ab554",
        size: 6719,
    },
    Definition {
        id: "cat_ap655f",
        file: "cat_ap655f.toml",
        original: "2cd7e6cf441dbeefb45e01d678d0fad7af9a9d4f70bb6f4bb01ddf22fcefb879",
        current: "2d5c52a17d7614fb387911da53d6ccd1074f9a855138af50cc33c7e30118eac2",
        size: 4565,
    },
];

pub fn definition(id: &str, build: Option<u64>) -> Option<&'static Definition> {
    if build != Some(27535554) {
        return None;
    }
    CATS.iter().find(|item| item.id == id)
}

fn without_root_origin(text: &str) -> Option<String> {
    let line = "origin = [0.0, 0.0, 0.0]\n";
    let mut old = text.parse::<toml::Table>().ok()?;
    let root = old
        .get_mut("body")?
        .as_array_mut()?
        .first_mut()?
        .as_table_mut()?;
    if root.get("name")?.as_str()? != "chassis" {
        return None;
    }
    root.remove("origin")?;
    let new = text.replacen(line, "", 1);
    (new.parse::<toml::Table>().ok()? == old).then_some(new)
}

impl Definition {
    pub fn convert(&self, folder: &Path) -> Res<()> {
        let path = folder.join(self.file);
        let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let new = without_root_origin(&text)
            .filter(|s| {
                sha_bytes(text.as_bytes()) == self.original
                    && s.len() as u64 == self.size
                    && sha_bytes(s.as_bytes()) == self.current
            })
            .ok_or_else(|| format!("Unexpected {} definition", self.id))?;
        let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
        tmp.write_all(new.as_bytes()).map_err(|e| e.to_string())?;
        tmp.persist(&path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cat_root_only() {
        let root = "[[body]]\nname='chassis'\n";
        let zero = "origin = [0.0, 0.0, 0.0]\n";
        let child = format!("[[body]]\nname='child'\n{zero}");
        let old = format!("{root}{zero}{child}");
        let new = without_root_origin(&old).unwrap();
        assert_eq!(new, format!("{root}{child}"));
        assert!(without_root_origin(&new).is_none());
        assert!(without_root_origin(&old.replace("0.0", "1.0")).is_none());
        assert!(without_root_origin(&old.replace("chassis", "house")).is_none());
    }
    #[test]
    fn cat_build_scope() {
        for entry in &CATS {
            assert!(definition(entry.id, Some(27535554)).is_some());
            assert!(definition(entry.id, Some(27366926)).is_none());
            assert!(definition(entry.id, None).is_none());
        }
        assert!(definition("custom", Some(27535554)).is_none());
    }
}
