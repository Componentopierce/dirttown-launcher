//! Bounded, session-only cache. Never deserialize native worlds or Workshop code.
//! Compressed image files remain compressed. Only this thread pool's callers do IO.
use super::{scene::Scene, *};
use std::{collections::VecDeque, sync::Arc, time::SystemTime};

#[derive(Clone, Debug, PartialEq)]
pub struct Stamp(PathBuf, u64, SystemTime);
impl Stamp {
    pub fn get(p: &Path) -> Option<Self> {
        let m = p.metadata().ok()?;
        Some(Self(p.to_owned(), m.len(), m.modified().ok()?))
    }
    fn current(&self) -> bool {
        Self::get(&self.0).as_ref() == Some(self)
    }
}
struct Recipe {
    path: PathBuf,
    scene: Arc<Scene>,
    size: usize,
}
static BANK: Mutex<VecDeque<Recipe>> = Mutex::new(VecDeque::new());
const CAP: usize = 96 << 20;
static PREFETCH: AtomicBool = AtomicBool::new(false);
static EPOCH: AtomicUsize = AtomicUsize::new(0);
pub fn reset() {
    EPOCH.fetch_add(1, AcqRel);
    BANK.lock().unwrap().clear();
}
fn prepare(path: &Path, src: Option<Vec<u8>>, epoch: usize) -> Option<Arc<Scene>> {
    let cached = {
        let b = BANK.lock().unwrap();
        b.iter().find(|x| x.path == path).map(|x| x.scene.clone())
    };
    if let Some(item) = cached {
        if item.sources.iter().all(Stamp::current) && (item.sources.is_empty() == src.is_some()) {
            return Some(item);
        }
    }
    let item = Arc::new(scene::read(path, src)?);
    let n = item.files.values().map(Vec::len).sum::<usize>()
        + item.survey.trees.len() * 24
        + item.survey.water.len() * 32;
    if n <= CAP / 2 && item.sources.iter().all(Stamp::current) {
        let mut b = BANK.lock().unwrap();
        if epoch == EPOCH.load(Acquire) {
            b.retain(|x| x.path != path);
            while b.len() >= 8 || n + b.iter().map(|x| x.size).sum::<usize>() > CAP {
                b.pop_front();
            }
            b.push_back(Recipe {
                path: path.into(),
                scene: item.clone(),
                size: n,
            });
        }
    }
    Some(item)
}
pub fn request(path: &Path, src: Option<Vec<u8>>) -> Option<Scene> {
    let begin = Instant::now();
    let mut data = (*prepare(path, src, EPOCH.load(Acquire))?).clone();
    data.cache_frame = crate::budget::headroom();
    if cfg!(feature = "tour_test") {
        log(&format!(
            "quick: recipe {} ms, cache {}",
            begin.elapsed().as_millis(),
            data.cache_frame
        ));
    }
    Some(data)
}
// Only adjacent filesystem sites. Reading packed assets requires the original
// game thread, so the speculative worker never calls into the engine.
pub fn nearby(list: Vec<PathBuf>) {
    if list.is_empty() || PREFETCH.swap(true, AcqRel) {
        return;
    }
    let epoch = EPOCH.load(Acquire);
    if std::thread::Builder::new()
        .name("nearby-sites".into())
        .spawn(move || {
            for path in list {
                if epoch != EPOCH.load(Acquire) {
                    break;
                }
                if path.is_file() {
                    let _ = prepare(&path, None, epoch);
                }
            }
            PREFETCH.store(false, Release);
        })
        .is_err()
    {
        PREFETCH.store(false, Release);
    }
}

#[test]
fn modified_site_invalidates_recipe() {
    let p = std::env::temp_dir().join(format!("flight-{}-cache.toml", std::process::id()));
    std::fs::write(&p, "recipe = []\n[site]\ncells = 512\n").unwrap();
    let first = prepare(&p, None, 0).unwrap();
    assert!(Arc::ptr_eq(&first, &prepare(&p, None, 0).unwrap()));
    std::fs::write(&p, "recipe = []\n[site]\ncells = 1024\n").unwrap();
    assert!(!Arc::ptr_eq(&first, &prepare(&p, None, 0).unwrap()));
    std::fs::remove_file(&p).unwrap();
    assert!(prepare(&p, None, 0).is_none());
    reset();
}
