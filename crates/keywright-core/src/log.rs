//! Local log file (D-017: nothing leaves the machine). Records start-up,
//! errors and hook latency, never key contents. Rotated at [`MAX_BYTES`].

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_BYTES: u64 = 1024 * 1024;

pub struct Log {
    path: PathBuf,
    file: Option<File>,
    size: u64,
}

impl Log {
    /// Opens (or creates) the log. If it is over [`MAX_BYTES`], the old one
    /// becomes `<name>.old` first. Failure to open is not fatal: logging
    /// becomes a no-op.
    pub fn open(path: &Path) -> Log {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        if size(path) > MAX_BYTES {
            let _ = std::fs::rename(path, path.with_extension("log.old"));
        }
        Log {
            path: path.to_path_buf(),
            size: size(path),
            file: OpenOptions::new().create(true).append(true).open(path).ok(),
        }
    }

    /// A log that writes nowhere.
    pub fn none() -> Log {
        Log {
            path: PathBuf::new(),
            file: None,
            size: 0,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn line(&mut self, text: &str) {
        if let Some(f) = &mut self.file {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let line = format!("{} {}\n", utc_timestamp(secs), text.replace('\n', " | "));
            let _ = f.write_all(line.as_bytes());
            self.size += line.len() as u64;
            // The PC may stay on for months.
            if self.size > MAX_BYTES {
                self.file = None;
                let path = std::mem::take(&mut self.path);
                *self = Log::open(&path);
            }
        }
    }
}

/// `YYYY-MM-DD HH:MM:SSZ` from Unix seconds (proleptic Gregorian, UTC).
pub fn utc_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil-from-days (H. Hinnant's public-domain algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_correct_utc() {
        assert_eq!(utc_timestamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc_timestamp(951_782_400), "2000-02-29 00:00:00Z");
        assert_eq!(utc_timestamp(1_797_179_969), "2026-12-13 16:39:29Z");
    }

    #[test]
    fn writes_one_line_per_entry_and_rotates_when_big() {
        let dir = std::env::temp_dir().join(format!("keywright-log-test-{}", std::process::id()));
        let path = dir.join("t.log");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let mut log = Log::open(&path);
            log.line("started");
            log.line("two\nlines");
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("two | lines"));

        std::fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        let mut log = Log::open(&path);
        log.line("fresh");
        assert!(path.with_extension("log.old").exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
        // Also while it runs.
        log.line(&"y".repeat(MAX_BYTES as usize));
        log.line("after");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.ends_with(" after\n") && text.lines().count() == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
