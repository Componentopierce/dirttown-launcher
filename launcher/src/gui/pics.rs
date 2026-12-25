//! A small picture for each row of the Maps and Machines lists. The pictures are the spawner's own; a machine without
//! one gets the sign of its kind.
use super::library::{cover, newer, picture};
use super::theme::{self, Icon};
use super::*;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::Receiver;

#[derive(Default)]
pub(super) struct Pics {
    /// the machines the pictures were read for
    keys: Vec<String>,
    map: BTreeMap<String, Option<egui::TextureHandle>>,
    rx: Option<Receiver<(String, Option<egui::ColorImage>)>>,
}

/// Where a machine's picture may lie, best first. `alone`: its mod brings no other machine, so the mod's own
/// picture is this machine.
pub(super) fn places(game: &Path, class: &str, kind: &str, from: &str, alone: bool) -> Vec<PathBuf> {
    let name = if kind.is_empty() { format!("{class}.jpg") } else { format!("{class}_{kind}.jpg") };
    let spawner = |id: &str| game.join("mods").join(id).join("ui").join("spawner");
    let mut v = vec![spawner("dt_tools").join(&name)];
    if !from.is_empty() {
        v.push(spawner(from).join(&name));
        v.push(spawner(from).join(format!("{class}.jpg")));
        if alone {
            v.push(game.join("mods").join(from).join("preview.png"));
        }
    }
    v
}

impl Pics {
    pub(super) fn poll(&mut self, ctx: &egui::Context, game: &Path, machines: &[crate::spawns::Machine]) {
        let keys: Vec<String> = machines.iter().map(|m| m.key()).collect();
        if keys != self.keys {
            let jobs: Vec<(String, Vec<PathBuf>)> = machines.iter().map(|m| {
                let alone = machines.iter().filter(|x| x.from == m.from).count() == 1;
                (m.key(), places(game, &m.class, &m.kind, &m.from, alone))
            }).collect();
            self.keys = keys;
            self.map.clear();
            let (tx, rx) = channel();
            let wake = ctx.clone();
            std::thread::spawn(move || {
                for (key, at) in jobs {
                    let img = at.iter().find(|p| p.is_file() || newer(p).is_some()).and_then(|p| picture(p, (192, 108)));
                    if tx.send((key, img)).is_err() {
                        return;
                    }
                    wake.request_repaint();
                }
            });
            self.rx = Some(rx);
        }
        loop {
            match self.rx.as_ref().map(|r| r.try_recv()) {
                Some(Ok((key, img))) => {
                    let t = img.map(|x| ctx.load_texture(format!("machine_{key}"), x, egui::TextureOptions::LINEAR));
                    self.map.insert(key, t);
                }
                Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.rx = None,
                _ => break,
            }
        }
    }

    /// A picture run waits for these.
    pub(super) fn loading(&self) -> bool {
        self.rx.is_some()
    }

    pub(super) fn draw(&self, p: &egui::Painter, rect: egui::Rect, key: &str, class: &str) {
        match self.map.get(key).and_then(|t| t.as_ref()) {
            Some(t) => {
                p.image(t.id(), rect, cover(t.size_vec2(), rect.size()), Color32::WHITE);
            }
            None => {
                p.rect_filled(rect, Rounding::same(4.0), FIELD);
                let icon = match class {
                    "excavator" => Icon::Excavator,
                    "dozer" => Icon::Dozer,
                    "medium_loader" | "large_loader" => Icon::Loader,
                    _ => Icon::Truck,
                };
                theme::icon(p, rect.center(), rect.height() * 0.6, icon, MUTED);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_is_looked_for_in_the_spawner_pictures_first() {
        let g = Path::new("g");
        let v = places(g, "dozer", "d8t", "d8t", true);
        assert_eq!(v[0], g.join("mods/dt_tools/ui/spawner/dozer_d8t.jpg"));
        assert_eq!(v.last().unwrap(), &g.join("mods/d8t/preview.png"));
        assert_eq!(places(g, "tractor", "", "", false), vec![g.join("mods/dt_tools/ui/spawner/tractor.jpg")]);
    }
}
