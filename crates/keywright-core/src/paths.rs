//! Where Keywright keeps its files (D-009, D-010, D-013).
//!
//! * Installed: config in `%APPDATA%\Keywright`, data and log in
//!   `%LOCALAPPDATA%\Keywright`. The program itself lives in
//!   `%LOCALAPPDATA%\Programs\Keywright` (D-044), so uninstalling never
//!   touches user data.
//! * Portable: if a file named [`PORTABLE_MARKER`] sits next to the exe,
//!   everything lives beside it in `config\` and `data\`.

use std::path::{Path, PathBuf};

/// File whose presence next to the exe turns on portable mode.
pub const PORTABLE_MARKER: &str = "keywright.portable";
/// Keyboard configuration file name inside the config folder.
pub const KEYS_FILE: &str = "keys.toml";
/// Log file name inside the data folder.
pub const LOG_FILE: &str = "keywright.log";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    pub config: PathBuf,
    pub data: PathBuf,
    pub portable: bool,
}

impl Dirs {
    /// Resolves the folders. Inputs are passed in so this stays testable:
    /// `exe_dir` is the folder of the running exe, `marker_exists` whether
    /// [`PORTABLE_MARKER`] is there, and the two `%APPDATA%` variables.
    pub fn resolve(
        exe_dir: Option<&Path>,
        marker_exists: bool,
        appdata: Option<PathBuf>,
        local_appdata: Option<PathBuf>,
    ) -> Option<Dirs> {
        if let (Some(dir), true) = (exe_dir, marker_exists) {
            return Some(Dirs {
                config: dir.join("config"),
                data: dir.join("data"),
                portable: true,
            });
        }
        let config = appdata?.join("Keywright");
        let data = local_appdata.map_or_else(|| config.clone(), |d| d.join("Keywright"));
        Some(Dirs {
            config,
            data,
            portable: false,
        })
    }

    /// Resolves from the real environment.
    pub fn from_env() -> Option<Dirs> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let marker = exe_dir
            .as_deref()
            .is_some_and(|d| d.join(PORTABLE_MARKER).is_file());
        let var = |k| std::env::var_os(k).map(PathBuf::from);
        Dirs::resolve(
            exe_dir.as_deref(),
            marker,
            var("APPDATA"),
            var("LOCALAPPDATA"),
        )
    }

    pub fn keys_file(&self) -> PathBuf {
        self.config.join(KEYS_FILE)
    }

    pub fn log_file(&self) -> PathBuf {
        self.data.join(LOG_FILE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_layout_splits_roaming_config_and_local_data() {
        let d = Dirs::resolve(
            Some(Path::new(r"C:\Users\a\AppData\Local\Programs\Keywright")),
            false,
            Some(PathBuf::from(r"C:\Users\a\AppData\Roaming")),
            Some(PathBuf::from(r"C:\Users\a\AppData\Local")),
        )
        .unwrap();
        assert!(!d.portable);
        assert_eq!(
            d.config,
            Path::new(r"C:\Users\a\AppData\Roaming").join("Keywright")
        );
        assert_eq!(
            d.data,
            Path::new(r"C:\Users\a\AppData\Local").join("Keywright")
        );
        // The data folder must never be the install folder (uninstall deletes it).
        assert_ne!(
            d.data,
            Path::new(r"C:\Users\a\AppData\Local")
                .join("Programs")
                .join("Keywright")
        );
    }

    #[test]
    fn portable_marker_keeps_everything_beside_the_exe() {
        let d = Dirs::resolve(Some(Path::new("E:/tools/keywright")), true, None, None).unwrap();
        assert!(d.portable);
        assert_eq!(
            d.keys_file(),
            Path::new("E:/tools/keywright/config/keys.toml")
        );
        assert_eq!(
            d.log_file(),
            Path::new("E:/tools/keywright/data/keywright.log")
        );
    }

    #[test]
    fn without_appdata_there_is_nowhere_to_write() {
        assert_eq!(Dirs::resolve(None, false, None, None), None);
    }
}
