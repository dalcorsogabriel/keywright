//! Finding a newer release on GitHub. Pure parsing; the download lives in
//! the Windows app. Nothing is sent but a plain request for the release list.

use std::cmp::Ordering;

use serde::Deserialize;

/// Where releases are published.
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

/// Picks the newest release above `current` that has the single exe and the
/// checksum file. Pre-releases count only when `current` is one or when
/// `include_pre` is set (Keywright is in preview, so both are true today).
pub fn newest(json: &str, current: &str, include_pre: bool) -> Result<Option<Release>, String> {
    let list: Vec<ApiRelease> =
        serde_json::from_str(json).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    let current = Version::parse(current).ok_or("bad current version")?;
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
