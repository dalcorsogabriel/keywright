//! Encrypted files in the data folder: clipboard history, macros, shelf,
//! saved desks and the usage summary.
//! Each is one vault file (D-010), written atomically by a thread of its
//! own, so a slow disk never holds the interface.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use keywright_core::files;
use keywright_core::vault::{LoadError, Vault};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub struct Store {
    vault: Option<Vault>,
    dir: PathBuf,
    pub error: Option<String>,
    /// Files that are there but gave nothing when they were read: they are
    /// set aside before anything is written in their place.
    unread: Vec<&'static str>,
    queue: Arc<Queue>,
}

pub const HISTORY: &str = "clipboard.vault";
pub const MACROS: &str = "macros.vault";
pub const SHELF: &str = "shelf.vault";
pub const DESKS: &str = "desks.vault";
pub const USAGE: &str = "usage.vault";
pub const KEY: &str = "vault.key";
const BLOBS: &str = "blobs";

/// Sealed files on their way to the disk.
#[derive(Default)]
struct Queue {
    todo: Mutex<Todo>,
    empty: Condvar,
}

#[derive(Default)]
struct Todo {
    files: Vec<(PathBuf, Arc<Vec<u8>>)>,
    writing: bool,
    errors: Vec<String>,
}

impl Queue {
    fn lock(&self) -> MutexGuard<'_, Todo> {
        self.todo.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Hands a file over. A newer version replaces one that still waits.
    fn put(self: &Arc<Self>, path: PathBuf, data: Vec<u8>) {
        let mut t = self.lock();
        t.files.retain(|(p, _)| *p != path);
        t.files.push((path, Arc::new(data)));
        if t.writing {
            return;
        }
        t.writing = true;
        drop(t);
        let q = self.clone();
        let started = std::thread::Builder::new()
            .name("keywright-save".into())
            .spawn(move || q.work());
        if started.is_err() {
            self.work();
        }
    }

    /// Writes until nothing is left, then ends.
    fn work(&self) {
        loop {
            let next = {
                let mut t = self.lock();
                match t.files.first() {
                    Some(f) => f.clone(),
                    None => {
                        t.writing = false;
                        self.empty.notify_all();
                        return;
                    }
                }
            };
            let done = files::write(&next.0, &next.1);
            let mut t = self.lock();
            // Not when a newer version came in meanwhile.
            t.files.retain(|(_, d)| !Arc::ptr_eq(d, &next.1));
            if let Err(e) = done {
                let name = next.0.file_name().unwrap_or_default().to_string_lossy();
                t.errors.push(format!("could not save {name}: {e}"));
            }
        }
    }

    fn waiting(&self, path: &Path) -> Option<Arc<Vec<u8>>> {
        let t = self.lock();
        t.files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, d)| d.clone())
    }
}

impl Store {
    pub fn open(data_dir: &Path) -> Store {
        let _ = std::fs::create_dir_all(data_dir);
        let (vault, error) = match super::dpapi::load_or_create(&data_dir.join(KEY)) {
            Ok(k) => (Some(Vault::new(&k)), None),
            Err(e) => (None, Some(e)),
        };
        Store {
            vault,
            dir: data_dir.to_path_buf(),
            error,
            unread: Vec::new(),
            queue: Arc::default(),
        }
    }

    /// Without the key nothing is read and nothing is written.
    pub fn locked(&self) -> bool {
        self.vault.is_none()
    }

    /// Puts the files that cannot be opened aside and begins with a new key.
    pub fn start_over(&mut self) -> Result<(), String> {
        for f in [KEY, HISTORY, MACROS, SHELF, DESKS, USAGE, BLOBS] {
            let p = self.dir.join(f);
            if p.exists() && files::set_aside(&p).is_none() {
                return Err(format!("{}: could not be renamed", p.display()));
            }
        }
        let key = super::dpapi::load_or_create(&self.dir.join(KEY))?;
        self.vault = Some(Vault::new(&key));
        self.error = None;
        self.unread.clear();
        Ok(())
    }

    /// Reads a file; missing or unreadable gives the default. The error is
    /// kept for the log. A damaged file is set aside, one that could not be
    /// read just now stays where it is.
    pub fn load<T: DeserializeOwned + Default>(&mut self, name: &'static str) -> T {
        let Some(v) = &self.vault else {
            return T::default();
        };
        let path = self.dir.join(name);
        let why = match v.load(&path) {
            Ok(None) => return T::default(),
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(t) => return t,
                Err(e) => e.to_string(),
            },
            Err(LoadError::Damaged(e)) => e.to_string(),
            Err(LoadError::Busy(e)) => {
                self.unread.push(name);
                self.error = Some(format!("{name}: {e}"));
                return T::default();
            }
        };
        self.unread.push(name);
        self.error = Some(match files::set_aside(&path) {
            Some(to) => format!("{name}: {why} (kept as {})", to.display()),
            None => format!("{name}: {why}"),
        });
        T::default()
    }

    /// Whether a file was there but could not be read.
    pub fn is_unread(&self, name: &str) -> bool {
        self.unread.contains(&name)
    }

    fn blob_path(&self, id: &str) -> Option<PathBuf> {
        // Ids are hex hashes we made; anything else is refused.
        (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| self.dir.join(BLOBS).join(format!("{id}.vault")))
    }

    /// Stores an image (encrypted) and returns its id.
    pub fn save_blob(&self, bytes: &[u8]) -> Result<String, String> {
        use std::hash::{Hash, Hasher};
        let Some(v) = &self.vault else {
            return Err("encryption is not available; nothing is written".into());
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        let id = format!("{:016x}{:08x}", h.finish(), bytes.len() as u32);
        let path = self.blob_path(&id).ok_or("bad blob id")?;
        if self.queue.waiting(&path).is_none() && !path.exists() {
            let sealed = v.seal(bytes).map_err(|e| e.to_string())?;
            self.queue.put(path, sealed);
        }
        Ok(id)
    }

    pub fn load_blob(&self, id: &str) -> Option<Vec<u8>> {
        let v = self.vault.as_ref()?;
        let path = self.blob_path(id)?;
        match self.queue.waiting(&path) {
            Some(sealed) => v.open(&sealed).ok(),
            None => v.load(&path).ok().flatten(),
        }
    }

    pub fn delete_blob(&self, id: &str) {
        if let Some(p) = self.blob_path(id) {
            self.queue.lock().files.retain(|(f, _)| *f != p);
            let _ = std::fs::remove_file(p);
        }
    }

    /// Deletes blob files no item refers to (after a crash mid-save). Not
    /// when the history could not be read: it may still refer to them.
    pub fn sweep_blobs(&self, keep: &[&str]) {
        if self.locked() || self.is_unread(HISTORY) {
            return;
        }
        let Ok(rd) = std::fs::read_dir(self.dir.join(BLOBS)) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let id = name.trim_end_matches(".vault");
            if !keep.contains(&id) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    pub fn save<T: Serialize>(&mut self, name: &'static str, value: &T) -> Result<(), String> {
        let Some(v) = &self.vault else {
            return Err("encryption is not available; nothing is written".into());
        };
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        let sealed = v.seal(&bytes).map_err(|e| e.to_string())?;
        let path = self.dir.join(name);
        if let Some(i) = self.unread.iter().position(|n| *n == name) {
            if path.exists() && files::set_aside(&path).is_none() {
                return Err("the old file cannot be read nor renamed".into());
            }
            self.unread.remove(i);
        }
        self.queue.put(path, sealed);
        Ok(())
    }

    /// What went wrong on the disk since the last call.
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut self.queue.lock().errors)
    }

    /// Waits until everything is on the disk, but not for ever: Windows
    /// ends a program that takes too long at sign-out.
    pub fn flush(&self) {
        let t = self.queue.lock();
        let _ = self
            .queue
            .empty
            .wait_timeout_while(t, Duration::from_secs(4), |t| t.writing);
    }
}
