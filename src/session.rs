//! Per-user preferences and crash recovery. A locked slot belongs to one running window.
use crate::{document::Document, files};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    thread::JoinHandle,
    time::{Duration, Instant},
};

pub fn directory() -> io::Result<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::home_dir().map(|p| p.join("Library/Application Support"));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/state")));
    let dir = base
        .ok_or_else(|| io::Error::other("No user data directory"))?
        .join("Rensance");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: Theme,
    pub smooth: bool,
    pub interval: u64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            smooth: false,
            interval: 60,
        }
    }
}
impl Preferences {
    pub fn load(dir: &Path) -> files::Result<Self> {
        let file = match File::open(dir.join("preferences.json")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            other => other?,
        };
        let mut prefs: Self = serde_json::from_reader(file)?;
        if !matches!(prefs.interval, 0 | 15 | 60 | 300) {
            prefs.interval = 60;
        }
        Ok(prefs)
    }
    pub fn save(&self, dir: &Path) -> files::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(dir.join("preferences.json"))?;
        Ok(())
    }
}

// Keep user saves outside the set of internally managed recovery names.
pub fn reserved(dir: &Path, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower
        .strip_prefix("recovery-")
        .and_then(|s| s.strip_suffix(".rens"))
        .is_some_and(|n| n.parse::<u32>().is_ok())
        && path.parent().is_some_and(|parent| {
            parent == dir
                || parent
                    .canonicalize()
                    .is_ok_and(|p| dir.canonicalize().is_ok_and(|d| p == d))
        })
}

pub struct Recovery {
    _lock: File,
    pub path: PathBuf,
    last: Instant,
    revision: Option<u64>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl Recovery {
    pub fn acquire(dir: &Path, allow_existing: bool) -> io::Result<Self> {
        // Look for orphaned projects before allocating a fresh slot.
        let mut slots = Vec::new();
        if allow_existing {
            for entry in fs::read_dir(dir)? {
                let name = entry?.file_name();
                if let Some(n) = name
                    .to_str()
                    .and_then(|s| s.strip_prefix("recovery-"))
                    .and_then(|s| s.strip_suffix(".rens"))
                    .and_then(|s| s.parse::<u32>().ok())
                {
                    slots.push(n);
                }
            }
        }
        for n in slots.into_iter().chain(0..) {
            let path = dir.join(format!("recovery-{n}.rens"));
            if !allow_existing && path.exists() {
                continue;
            }
            let lock = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path.with_extension("lock"))?;
            match lock.try_lock() {
                Ok(()) => {}
                Err(fs::TryLockError::WouldBlock) => continue,
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
            if !allow_existing && path.exists() {
                continue;
            }
            return Ok(Self {
                _lock: lock,
                path,
                last: Instant::now(),
                revision: None,
                worker: None,
            });
        }
        unreachable!()
    }

    fn wait(&mut self) -> Result<(), String> {
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "Recovery writer stopped".to_owned())??;
        }
        Ok(())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        // An old write must never reappear after saving or switching documents.
        let _ = self.wait();
        self.revision = None;
        self.last = Instant::now();
        match fs::remove_file(&self.path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn tick(
        &mut self,
        doc: &Document,
        seconds: u64,
        ctx: &eframe::egui::Context,
    ) -> Result<(), String> {
        if self.worker.as_ref().is_some_and(|w| !w.is_finished()) {
            ctx.request_repaint_after(Duration::from_millis(250));
            return Ok(());
        }
        if let Err(err) = self.wait() {
            self.revision = None;
            self.last = Instant::now();
            ctx.request_repaint_after(Duration::from_secs(seconds));
            return Err(err);
        }
        if seconds == 0 || !doc.history.modified() {
            if self.revision.is_some() {
                self.clear().map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
        let revision = doc.history.revision();
        if self.revision == Some(revision) {
            return Ok(());
        }
        let delay = Duration::from_secs(seconds).saturating_sub(self.last.elapsed());
        if !delay.is_zero() {
            ctx.request_repaint_after(delay);
            return Ok(());
        }
        let snapshot = Document::from_layers(doc.width, doc.height, doc.layers.clone(), doc.active);
        let path = self.path.clone();
        self.worker = Some(
            std::thread::Builder::new()
                .name("recovery".into())
                .spawn(move || files::save(&path, &snapshot).map_err(|e| e.to_string()))
                .map_err(|e| e.to_string())?,
        );
        self.last = Instant::now();
        self.revision = Some(revision);
        ctx.request_repaint_after(Duration::from_millis(250));
        Ok(())
    }
}
impl Drop for Recovery {
    fn drop(&mut self) {
        let _ = self.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_slots_survive_interruption_and_clean_up_after_save() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = eframe::egui::Context::default();
        let mut doc = Document::blank(2, 3);
        doc.action(crate::document::layers::Action::Add);
        let mut first = Recovery::acquire(dir.path(), true).unwrap();
        first.last -= Duration::from_secs(61);
        first.tick(&doc, 60, &ctx).unwrap();
        first.wait().unwrap();
        let other = Recovery::acquire(dir.path(), true).unwrap();
        assert_ne!(other.path, first.path);
        let path = first.path.clone();
        drop(first);
        let mut recovered = Recovery::acquire(dir.path(), true).unwrap();
        assert_eq!(recovered.path, path);
        let snapshot = crate::project::open(&path, 8192).unwrap();
        assert_eq!((snapshot.layers.len(), snapshot.active), (2, 1));
        recovered.last -= Duration::from_secs(61);
        recovered.tick(&doc, 60, &ctx).unwrap();
        recovered.clear().unwrap();
        assert!(!path.exists());
    }
    #[test]
    fn preferences_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut prefs = Preferences::load(dir.path()).unwrap();
        prefs.theme = Theme::Dark;
        prefs.interval = 15;
        prefs.save(dir.path()).unwrap();
        let restored = Preferences::load(dir.path()).unwrap();
        assert!(restored.theme == Theme::Dark);
        assert_eq!(restored.interval, 15);
    }
}
