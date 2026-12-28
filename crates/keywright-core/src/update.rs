//! Finding a newer release on GitHub. Pure parsing; the download lives in
//! the Windows app. Nothing is sent but plain requests for public files.

use std::cmp::Ordering;
use std::fmt;

use serde::Deserialize;

use crate::net::FetchError;

/// A small file that names the latest version: the Scoop manifest, written
/// by each release once its files are up. Asked first, because GitHub's API
/// answers only 60 requests an hour for everybody behind one address, which
/// an office or a mobile network uses up without us.
pub const VERSION_FILE: &str =
    "https://raw.githubusercontent.com/dalcorsogabriel/keywright/main/bucket/keywright.json";
/// The list of releases with their notes, asked when there is a new one.
pub const RELEASES_API: &str =
    "https://api.github.com/repos/dalcorsogabriel/keywright/releases?per_page=10";
pub const RELEASES_PAGE: &str = "https://github.com/dalcorsogabriel/keywright/releases";

/// A version like `0.2.0` or `0.2.0-beta.1` (a leading `v` is accepted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// Text after `-`; empty for a final release.
    pub pre: String,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, p.to_string()),
            None => (s, String::new()),
        };
        let mut it = core.split('.');
        let major = it.next()?.parse().ok()?;
        let minor = it.next().unwrap_or("0").parse().ok()?;
        let patch = it.next().unwrap_or("0").parse().ok()?;
        if it.next().is_some() {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre)?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(o.major, o.minor, o.patch))
            .then_with(|| match (self.pre.is_empty(), o.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // 1.0.0-beta < 1.0.0
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => compare_pre(&self.pre, &o.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Dot-separated parts; numbers compare as numbers.
fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut x = a.split('.');
    let mut y = b.split('.');
    loop {
        match (x.next(), y.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(p), Some(q)) => {
                let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    _ => p.cmp(q),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

/// The first points of release notes as plain text, one per line: they are
/// written in Markdown for the web.
pub fn plain_notes(notes: &str, most: usize) -> String {
    let mut points: Vec<String> = Vec::new();
    // The next line goes on with the last point.
    let mut open = false;
    for line in notes.lines() {
        let text = line.trim();
        // Below the line are the instructions to install.
        if text == "---" {
            break;
        }
        if text.is_empty() || text.starts_with('#') {
            open = false;
            continue;
        }
        let item = text.strip_prefix("- ").or(text.strip_prefix("* "));
        let clean = item.unwrap_or(text).replace("**", "").replace('`', "");
        let full = points.len() == most;
        match points.last_mut().filter(|_| open && item.is_none()) {
            Some(last) => {
                last.push(' ');
                last.push_str(&clean);
            }
            None if full => break,
            None if item.is_some() => points.push(format!("• {clean}")),
            None => points.push(clean),
        }
        open = true;
    }
    points.join("\n")
}

/// A release newer than the running one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub tag: String,
    pub page: String,
    pub notes: String,
    /// The single-exe download.
    pub exe_url: String,
    pub exe_name: String,
    pub exe_size: u64,
    /// `SHA256SUMS.txt`, to check the download.
    pub sums_url: String,
}

/// Why there is no update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    Fetch(FetchError),
    /// The answer was not what GitHub sends.
    Answer(String),
    /// A package manager looks after this copy: the command to use.
    Managed(&'static str),
    NoChecksum,
    NotAProgram,
    WrongChecksum,
    /// The file could not be written or replaced.
    Replace(String),
    /// In place, but it did not start.
    Start(String),
}

impl From<FetchError> for UpdateError {
    fn from(e: FetchError) -> Self {
        UpdateError::Fetch(e)
    }
}

impl UpdateError {
    pub fn text(&self, pt: bool) -> String {
        let (en, p) = match self {
            UpdateError::Fetch(e) => return e.text(pt),
            UpdateError::Answer(e) => (
                format!("unexpected answer from GitHub: {e}"),
                format!("resposta inesperada do GitHub: {e}"),
            ),
            UpdateError::Managed(cmd) => (
                format!("this copy is managed by a package manager: run `{cmd}`"),
                format!("esta cópia é cuidada por um gerenciador de pacotes: rode `{cmd}`"),
            ),
            UpdateError::NoChecksum => (
                "the release does not list a checksum for the exe".into(),
                "a versão não traz o checksum do exe".into(),
            ),
            UpdateError::NotAProgram => (
                "the download is not a Windows program".into(),
                "o download não é um programa do Windows".into(),
            ),
            UpdateError::WrongChecksum => (
                "the download does not match its checksum; nothing was changed".into(),
                "o download não confere com o checksum; nada foi mudado".into(),
            ),
            UpdateError::Replace(e) => (
                format!("cannot replace the exe: {e}"),
                format!("não foi possível trocar o exe: {e}"),
            ),
            UpdateError::Start(e) => (
                format!("installed, but could not start it: {e}"),
                format!("instalada, mas não foi possível abrir: {e}"),
            ),
        };
        if pt { p } else { en }
    }
}

/// The release named by [`VERSION_FILE`] when it is above `current`. The
/// names of its files are the ones every release uses.
pub fn published(json: &str, current: &str) -> Result<Option<Release>, UpdateError> {
    #[derive(Deserialize)]
    struct File {
        version: String,
    }
    let bad = |e: &str| UpdateError::Answer(e.into());
    let file: File = serde_json::from_str(json).map_err(|e| bad(&e.to_string()))?;
    let version = Version::parse(&file.version).ok_or_else(|| bad("no version"))?;
    // It becomes part of an address.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    if !version.pre.chars().all(plain) {
        return Err(bad("no version"));
    }
    if version <= Version::parse(current).ok_or_else(|| bad("bad current version"))? {
        return Ok(None);
    }
    let files = format!("{RELEASES_PAGE}/download/v{version}");
    let exe_name = format!("keywright-{version}-x64.exe");
    Ok(Some(Release {
        tag: format!("v{version}"),
        page: format!("{RELEASES_PAGE}/tag/v{version}"),
        notes: String::new(),
        exe_url: format!("{files}/{exe_name}"),
        exe_name,
        exe_size: 0,
        sums_url: format!("{files}/SHA256SUMS.txt"),
        version,
    }))
}

/// Picks the newest release above `current` that has the single exe and the
/// checksum file. Pre-releases count only when `current` is one or when
/// `include_pre` is set (Keywright is in preview, so both are true today).
pub fn newest(
    json: &str,
    current: &str,
    include_pre: bool,
) -> Result<Option<Release>, UpdateError> {
    let list: Vec<ApiRelease> =
        serde_json::from_str(json).map_err(|e| UpdateError::Answer(e.to_string()))?;
    let current =
        Version::parse(current).ok_or_else(|| UpdateError::Answer("bad current version".into()))?;
    let pre_ok = include_pre || !current.pre.is_empty();
    let mut best: Option<Release> = None;
    for r in list {
        if r.draft || (r.prerelease && !pre_ok) {
            continue;
        }
        let Some(v) = Version::parse(&r.tag_name) else {
            continue;
        };
        if v <= current || best.as_ref().is_some_and(|b| v <= b.version) {
            continue;
        }
        let exe = r.assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.starts_with("keywright-") && n.ends_with("-x64.exe")
        });
        let sums = r.assets.iter().find(|a| a.name == "SHA256SUMS.txt");
        let (Some(exe), Some(sums)) = (exe, sums) else {
            continue;
        };
        best = Some(Release {
            version: v,
            tag: r.tag_name,
            page: r.html_url,
            notes: r.body,
            exe_url: exe.browser_download_url.clone(),
            exe_name: exe.name.clone(),
            exe_size: exe.size,
            sums_url: sums.browser_download_url.clone(),
        });
    }
    Ok(best)
}

/// The hash listed for `file` in a `SHA256SUMS.txt` (`<hex>  <name>` lines).
pub fn sum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, name) = l.trim().split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        (name.eq_ignore_ascii_case(file)
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn notes_read_well_without_markdown() {
        let notes = "The last preview\nbefore 1.0.\r\n\n### Added\n- **Home is yours**: \"Customize\" hides\n  and moves `blocks`.\n- Two\n\n### Fixed\n- Three\n\n---\n\nInstall it";
        assert_eq!(
            plain_notes(notes, 9),
            "The last preview before 1.0.\n• Home is yours: \"Customize\" hides and moves blocks.\n• Two\n• Three"
        );
        assert_eq!(plain_notes(notes, 2).lines().count(), 2);
        assert_eq!(plain_notes("", 4), "");
    }

    #[test]
    fn versions_order() {
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("v1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-beta.2") > v("1.0.0-beta.1"));
        assert!(v("1.0.0-beta.10") > v("1.0.0-beta.9"));
        assert!(v("1.0.0-beta") > v("1.0.0-alpha"));
        assert_eq!(v("1.2"), v("1.2.0"));
        assert!(Version::parse("one.two").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
    }

    const JSON: &str = r#"[
      {"tag_name":"v0.3.0","draft":true,"prerelease":false,"assets":[]},
      {"tag_name":"v0.2.1","draft":false,"prerelease":true,"html_url":"https://x/0.2.1","body":"notes",
       "assets":[{"name":"keywright-0.2.1-x64.exe","browser_download_url":"https://x/e","size":5},
                 {"name":"SHA256SUMS.txt","browser_download_url":"https://x/s","size":1}]},
      {"tag_name":"v0.2.0","draft":false,"prerelease":false,
       "assets":[{"name":"keywright-0.2.0-x64.exe","browser_download_url":"https://x/e0","size":5},
                 {"name":"SHA256SUMS.txt","browser_download_url":"https://x/s0","size":1}]},
      {"tag_name":"v0.1.5","draft":false,"prerelease":false,"assets":[]}
    ]"#;

    #[test]
    fn picks_the_newest_usable_release() {
        let r = newest(JSON, "0.1.0", true).unwrap().unwrap();
        assert_eq!(r.tag, "v0.2.1");
        assert_eq!(r.exe_url, "https://x/e");
        assert_eq!(r.sums_url, "https://x/s");
        // Final releases only: the pre-release is skipped.
        let r = newest(JSON, "0.1.0", false).unwrap().unwrap();
        assert_eq!(r.tag, "v0.2.0");
        // Already up to date.
        assert!(newest(JSON, "0.2.1", true).unwrap().is_none());
        assert!(newest("not json", "0.1.0", true).is_err());
    }

    /// The real file: the release workflow writes it.
    const MANIFEST: &str = include_str!("../../../bucket/keywright.json");

    #[test]
    fn the_version_file_is_enough_to_update() {
        let r = published(MANIFEST, "0.1.0").unwrap().unwrap();
        let v = r.version.to_string();
        assert_eq!(r.tag, format!("v{v}"));
        assert_eq!(r.exe_name, format!("keywright-{v}-x64.exe"));
        // The same folder the manifest itself downloads from.
        let folder = r.exe_url.rsplit_once('/').unwrap().0;
        assert!(MANIFEST.contains(&format!("{folder}/")), "{folder}");
        assert_eq!(r.sums_url, format!("{folder}/SHA256SUMS.txt"));
        // Nothing newer.
        assert_eq!(published(MANIFEST, &v), Ok(None));
        assert_eq!(published(MANIFEST, "99.0.0"), Ok(None));
    }

    #[test]
    fn a_strange_version_file_is_refused() {
        for bad in [
            "",
            "[]",
            r#"{"version":"soon"}"#,
            r#"{"version":"9.0.0-../../x"}"#,
        ] {
            assert!(published(bad, "0.1.0").is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_checksums() {
        let h = "a".repeat(64);
        let sums = format!(
            "{h}  keywright-0.2.0-x64.exe\r\n{}  other.zip\n",
            "b".repeat(64)
        );
        assert_eq!(sum_for(&sums, "keywright-0.2.0-x64.exe"), Some(h));
        assert_eq!(sum_for(&sums, "missing.exe"), None);
        assert_eq!(sum_for("xyz  keywright.exe", "keywright.exe"), None);
    }
}
