//! Reading and writing the files people care about: nothing the user wrote
//! is ever lost to a typo, a power cut or an antivirus that holds a file for
//! a moment.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tries again this often while another program holds the file.
const TRIES: u32 = 4;
const PAUSE: Duration = Duration::from_millis(40);

fn patient<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut n = 1;
    loop {
        match f() {
            Err(e) if n < TRIES && e.kind() != ErrorKind::NotFound => {
                n += 1;
                std::thread::sleep(PAUSE);
            }
            r => return r,
        }
    }
}

/// Reads a file; `None` when there is none.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match patient(|| fs::read(path)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Text of a file as editors save it: UTF-8, or UTF-16 with its mark.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |big: bool| {
        let read = if big {
            u16::from_be_bytes
        } else {
            u16::from_le_bytes
        };
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| read(*c))
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFF, 0xFE, ..] => wide(false),
        [0xFE, 0xFF, ..] => wide(true),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Reads a text file; `None` when there is none.
pub fn read_text(path: &Path) -> Result<Option<String>, String> {
    match read(path) {
        Ok(None) => Ok(None),
        Ok(Some(b)) => decode(&b)
            .map(Some)
            .ok_or_else(|| format!("{}: not readable as text; save it as UTF-8", path.display())),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes through a temporary file that is on the disk before it takes the
/// place of the old one: after a crash or a power cut there is either the
/// old file or the new one, whole.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    patient(|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })?;
    patient(|| fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// `settings.toml` → `settings.<what>.toml`.
pub fn beside(path: &Path, what: &str) -> PathBuf {
    match path.extension() {
        Some(e) => path.with_extension(format!("{what}.{}", e.to_string_lossy())),
        None => path.with_extension(what),
    }
}

/// The copy of a file as it last made sense.
pub fn good(path: &Path) -> PathBuf {
    beside(path, "good")
}

/// The file with the mistake in it, kept for the user to mend.
pub fn broken(path: &Path) -> PathBuf {
    beside(path, "broken")
}

/// Renames a damaged file out of the way, next to the earlier ones.
pub fn set_aside(path: &Path) -> Option<PathBuf> {
    let to = (1..100)
        .map(|n| match n {
            1 => path.with_extension("damaged"),
            n => path.with_extension(format!("damaged{n}")),
        })
        .find(|p| !p.exists())?;
    patient(|| fs::rename(path, &to)).ok()?;
    Some(to)
}

/// What came out of a file the user may edit.
#[derive(Debug, PartialEq)]
pub struct Checked<T> {
    /// The file, or when it has a mistake the last copy without one.
    pub value: Option<T>,
    /// What is wrong with the file.
    pub problem: Option<String>,
}

/// What a power cut leaves of a file: nothing, or only zeros.
fn empty(text: &str) -> bool {
    text.chars().all(|c| c == '\0' || c.is_whitespace())
}

/// Puts the good copy back in place of a file with nothing in it. Only for
/// the start of the program: later, an editor may just be about to write.
pub fn mend(path: &Path) -> bool {
    let nothing = matches!(read_text(path), Ok(Some(t)) if empty(&t));
    if !nothing {
        return false;
    }
    match read_text(&good(path)) {
        Ok(Some(t)) if !empty(&t) => write(path, t.as_bytes()).is_ok(),
        _ => false,
    }
}

/// Reads a file the user may edit. A file with a mistake is copied
/// to `….broken.…` before anything can write over it, and `….good.…` (the
/// file as it last made sense) is used in its place.
pub fn read_checked<T>(path: &Path, parse: impl Fn(&str) -> Result<T, String>) -> Checked<T> {
    let text = match read_text(path) {
        Ok(None) => {
            return Checked {
                value: None,
                problem: None,
            };
        }
        Ok(Some(t)) => Ok(t),
        Err(e) => Err(e),
    };
    let good = good(path);
    let parsed = text.and_then(|t| {
        if empty(&t) && good.exists() {
            return Err(format!("{}: the file is empty", path.display()));
        }
        match parse(&t) {
            Ok(v) => Ok((v, t)),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    });
    match parsed {
        Ok((v, t)) => {
            keep_good(path, &t);
            Checked {
                value: Some(v),
                problem: None,
            }
        }
        Err(e) => {
            keep_broken(path);
            let value = read_text(&good).ok().flatten().and_then(|t| parse(&t).ok());
            Checked {
                value,
                problem: Some(e),
            }
        }
    }
}

/// Remembers a text that made sense as the good copy.
pub fn keep_good(path: &Path, text: &str) {
    let good = good(path);
    if fs::read(&good).is_ok_and(|b| b == text.as_bytes()) {
        return;
    }
    let _ = write(&good, text.as_bytes());
}

/// Copies a file with a mistake next to it, before it is written over.
pub fn keep_broken(path: &Path) {
    let _ = patient(|| fs::copy(path, broken(path)));
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d =
                std::env::temp_dir().join(format!("keywright-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
        fn at(&self, f: &str) -> PathBuf {
            self.0.join(f)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn number(t: &str) -> Result<i32, String> {
        t.trim().parse().map_err(|_| "not a number".to_string())
    }

    #[test]
    fn text_as_editors_save_it() {
        assert_eq!(decode("ação".as_bytes()).as_deref(), Some("ação"));
        assert_eq!(decode(b"\xEF\xBB\xBFx = 1").as_deref(), Some("x = 1"));
        let wide: Vec<u8> = [0xFFu8, 0xFE]
            .into_iter()
            .chain("ação".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(&wide).as_deref(), Some("ação"));
        let wide: Vec<u8> = [0xFEu8, 0xFF]
            .into_iter()
            .chain("ação".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(decode(&wide).as_deref(), Some("ação"));
        assert_eq!(decode(b"a\xE7\xE3o"), None); // Windows-1252
    }

    #[test]
    fn a_mistake_never_costs_the_file() {
        let d = Dir::new("mistake");
        let p = d.at("settings.toml");
        assert_eq!(
            read_checked(&p, number),
            Checked {
                value: None,
                problem: None
            }
        );
        fs::write(&p, "41").unwrap();
        assert_eq!(read_checked(&p, number).value, Some(41));
        // A typo, and a restart.
        fs::write(&p, "4x2").unwrap();
        let c = read_checked(&p, number);
        assert_eq!(c.value, Some(41));
        assert!(c.problem.unwrap().contains("not a number"));
        assert_eq!(
            fs::read_to_string(d.at("settings.broken.toml")).unwrap(),
            "4x2"
        );
        // The user's file is still there to be mended.
        assert_eq!(fs::read_to_string(&p).unwrap(), "4x2");
        fs::write(&p, "42").unwrap();
        let c = read_checked(&p, number);
        assert_eq!((c.value, c.problem), (Some(42), None));
    }

    #[test]
    fn what_a_power_cut_leaves_is_not_taken_for_an_empty_file() {
        let d = Dir::new("power");
        let p = d.at("settings.toml");
        let any = |t: &str| Ok::<_, String>(t.len());
        // An empty file is fine as long as nothing better is known.
        fs::write(&p, "").unwrap();
        assert_eq!(read_checked(&p, any).value, Some(0));
        assert!(!mend(&p));
        fs::write(&p, "good").unwrap();
        assert_eq!(read_checked(&p, any).value, Some(4));
        fs::write(&p, "4x2").unwrap();
        assert!(!mend(&p), "a mistake is the user's to mend");
        for left in [&b""[..], &[0u8; 300][..]] {
            fs::write(&p, left).unwrap();
            let c = read_checked(&p, any);
            assert_eq!(c.value, Some(4));
            assert!(c.problem.is_some());
            assert!(mend(&p));
            assert_eq!(fs::read_to_string(&p).unwrap(), "good");
        }
    }

    #[test]
    fn writes_whole_files_and_sets_damaged_ones_aside() {
        let d = Dir::new("write");
        let p = d.at("deep/er/clipboard.vault");
        write(&p, b"one").unwrap();
        write(&p, b"two").unwrap();
        assert_eq!(read(&p).unwrap().as_deref(), Some(&b"two"[..]));
        assert!(!p.with_extension("tmp").exists());
        let first = set_aside(&p).unwrap();
        write(&p, b"three").unwrap();
        let second = set_aside(&p).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(first).unwrap(), b"two");
        assert_eq!(fs::read(second).unwrap(), b"three");
        assert_eq!(read(&p).unwrap(), None);
    }

    #[test]
    fn names_beside_a_file() {
        assert_eq!(
            good(Path::new("a/settings.toml")),
            Path::new("a/settings.good.toml")
        );
        assert_eq!(broken(Path::new("a/keys")), Path::new("a/keys.broken"));
    }
}
