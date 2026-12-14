//! Deleting old temporary files.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// What a cleanup removed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cleaned {
    pub items: u64,
    pub bytes: u64,
    /// Items left alone because they were in use or protected.
    pub skipped: u64,
}

/// Deletes the entries of `dir` not modified for `older_than`. Folders are
/// removed only when everything inside them could be removed; whatever is
/// in use stays. Never follows links out of `dir`.
pub fn clean_old(dir: &Path, older_than: Duration) -> Cleaned {
    let cutoff = SystemTime::now()
        .checked_sub(older_than)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut out = Cleaned::default();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let Ok(meta) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        let recent = meta.modified().map(|m| m > cutoff).unwrap_or(true);
        if recent {
            continue;
        }
        if meta.is_dir() {
            let inner = clean_tree(&e.path());
            out.items += inner.items;
            out.bytes += inner.bytes;
            out.skipped += inner.skipped;
            if inner.skipped == 0 && fs::remove_dir(e.path()).is_ok() {
                out.items += 1;
            }
        } else if fs::remove_file(e.path()).is_ok() {
            out.items += 1;
            out.bytes += meta.len();
        } else {
            out.skipped += 1;
        }
    }
    out
}

/// Removes everything inside `dir`, keeping what cannot be removed.
fn clean_tree(dir: &Path) -> Cleaned {
    let mut out = Cleaned::default();
    let Ok(entries) = fs::read_dir(dir) else {
        out.skipped += 1;
        return out;
    };
    for e in entries.flatten() {
        let Ok(meta) = fs::symlink_metadata(e.path()) else {
            out.skipped += 1;
            continue;
        };
        if meta.is_dir() {
            let inner = clean_tree(&e.path());
            out.items += inner.items;
            out.bytes += inner.bytes;
            out.skipped += inner.skipped;
            if inner.skipped == 0 && fs::remove_dir(e.path()).is_ok() {
                out.items += 1;
            } else if inner.skipped == 0 {
                out.skipped += 1;
            }
        } else if fs::remove_file(e.path()).is_ok() {
            out.items += 1;
            out.bytes += meta.len();
        } else {
            out.skipped += 1;
        }
    }
    out
}

/// "12.3 MB", "512 KB", "0 KB".
pub fn human_size(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= 1024.0 * MB {
        format!("{:.1} GB", b / (1024.0 * MB))
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn age(path: &Path, days: u64) {
        let t = SystemTime::now() - Duration::from_secs(days * 86_400);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn keeps_recent_and_removes_old() {
        let root = std::env::temp_dir().join(format!("kw-clean-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("olddir/sub")).unwrap();
        fs::write(root.join("old.txt"), b"12345").unwrap();
        fs::write(root.join("new.txt"), b"abc").unwrap();
        fs::write(root.join("olddir/sub/a.bin"), vec![0u8; 2048]).unwrap();
        age(&root.join("old.txt"), 3);
        age(&root.join("olddir/sub/a.bin"), 3);
        // `olddir` itself was just created, so it stays with its content.
        let c = clean_old(&root, Duration::from_secs(86_400));
        assert!(!root.join("old.txt").exists());
        assert!(root.join("new.txt").exists());
        assert!(root.join("olddir/sub/a.bin").exists());
        assert_eq!(c.items, 1);
        assert_eq!(c.bytes, 5);
        assert_eq!(c.skipped, 0);
        // Nothing left is older than a year.
        let again = clean_old(&root, Duration::from_secs(3600 * 24 * 365));
        assert_eq!(again.items, 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(0), "0 KB");
        assert_eq!(human_size(1500), "2 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
