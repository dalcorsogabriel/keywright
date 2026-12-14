//! Named profiles: saved copies of the settings (shortcuts, Hyper key,
//! modules) to switch between, e.g. "Work" and "Home". Snippets, macros and
//! the clipboard history are shared by every profile. Each profile is one
//! `profiles/<name>.toml` next to `settings.toml`.

/// Longest profile name, in characters.
pub const MAX_NAME: usize = 40;

/// The file name for a profile name, or why the name can't be used.
pub fn file_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("type a name".into());
    }
    if n.chars().count() > MAX_NAME {
        return Err(format!("use at most {MAX_NAME} characters"));
    }
    if n.chars().any(|c| {
        c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err("a name can't contain < > : \" / \\ | ? *".into());
    }
    if n.ends_with('.') {
        return Err("a name can't end with a dot".into());
    }
    let stem = n.split('.').next().unwrap_or(n).to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Err("Windows reserves that name".into());
    }
    Ok(format!("{n}.toml"))
}

/// Profile names from the file names in the profiles folder, sorted.
pub fn names<I: IntoIterator<Item = String>>(files: I) -> Vec<String> {
    let mut out: Vec<String> = files
        .into_iter()
        .filter_map(|f| {
            let stem = f.strip_suffix(".toml")?;
            file_name(stem).ok().map(|_| stem.to_string())
        })
        .collect();
    out.sort_by_key(|n| n.to_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_safe_file_names() {
        assert_eq!(file_name("  Work ").unwrap(), "Work.toml");
        assert_eq!(
            file_name("Casa / Home").unwrap_err(),
            "a name can't contain < > : \" / \\ | ? *"
        );
        assert!(file_name("").is_err());
        assert!(file_name("con").is_err());
        assert!(file_name("COM1").is_err());
        assert!(file_name("Comfy").is_ok());
        assert!(file_name("a.").is_err());
        assert!(file_name(&"x".repeat(41)).is_err());
        assert!(file_name("Lavoro più tardi").is_ok());
    }

    #[test]
    fn lists_only_profile_files() {
        let files = ["b.toml", "A.toml", "notes.txt", "a.toml", "nul.toml"].map(String::from);
        assert_eq!(names(files), vec!["A".to_string(), "b".to_string()]);
    }
}
