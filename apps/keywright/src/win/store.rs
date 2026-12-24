//! Encrypted files in the data folder: clipboard history, macros, shelf,
//! saved desks and the usage summary.
//! Each is one vault file (D-010), written atomically.

use std::path::{Path, PathBuf};

use keywright_core::vault::Vault;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub struct Store {
    vault: Option<Vault>,
    dir: PathBuf,
    pub error: Option<String>,
}

pub const HISTORY: &str = "clipboard.vault";
pub const MACROS: &str = "macros.vault";
pub const SHELF: &str = "shelf.vault";
pub const DESKS: &str = "desks.vault";
pub const USAGE: &str = "usage.vault";
pub const KEY: &str = "vault.key";

impl Store {
    pub fn open(data_dir: &Path) -> Store {
        let _ = std::fs::create_dir_all(data_dir);
        match super::dpapi::load_or_create(&data_dir.join(KEY)) {
            Ok(k) => Store {
                vault: Some(Vault::new(&k)),
                dir: data_dir.to_path_buf(),
                error: None,
            },
            Err(e) => Store {
                vault: None,
                dir: data_dir.to_path_buf(),
                error: Some(e),
            },
        }
    }

    /// Reads a file; missing or unreadable gives the default (the error is
    /// kept for the log; the damaged file is set aside, not overwritten).
    pub fn load<T: DeserializeOwned + Default>(&mut self, name: &str) -> T {
        let Some(v) = &self.vault else {
            return T::default();
        };
        let path = self.dir.join(name);
        match v.load(&path) {
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(t) => t,
                Err(e) => {
                    self.set_aside(&path, &e.to_string());
                    T::default()
                }
            },
            Ok(None) => T::default(),
            Err(e) => {
                self.set_aside(&path, &e);
                T::default()
            }
        }
    }

    fn set_aside(&mut self, path: &Path, why: &str) {
        let bad = path.with_extension("damaged");
        let _ = std::fs::rename(path, &bad);
        self.error = Some(format!(
            "{}: {why} (kept as {})",
            path.display(),
            bad.display()
        ));
    }

    fn blob_path(&self, id: &str) -> Option<PathBuf> {
        // Ids are hex hashes we made; anything else is refused.
        (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| self.dir.join("blobs").join(format!("{id}.vault")))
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
        if !path.exists() {
            if let Some(d) = path.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            v.save(&path, bytes).map_err(|e| e.to_string())?;
        }
        Ok(id)
    }

    pub fn load_blob(&self, id: &str) -> Option<Vec<u8>> {
        let v = self.vault.as_ref()?;
        v.load(&self.blob_path(id)?).ok().flatten()
    }

    pub fn delete_blob(&self, id: &str) {
        if let Some(p) = self.blob_path(id) {
            let _ = std::fs::remove_file(p);
        }
    }

    /// Deletes blob files no item refers to (after a crash mid-save).
    pub fn sweep_blobs(&self, keep: &[&str]) {
        let Ok(rd) = std::fs::read_dir(self.dir.join("blobs")) else {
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

    pub fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let Some(v) = &self.vault else {
            return Err("encryption is not available; nothing is written".into());
        };
        let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        v.save(&self.dir.join(name), &bytes)
            .map_err(|e| e.to_string())
    }
}
