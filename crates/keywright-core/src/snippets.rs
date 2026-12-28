//! Text expansion (module 5): `snippets.toml`, the trigger matcher, variable
//! rendering and an importer for Espanso match files (behaviour-compatible
//! subset; Espanso's code is GPL and was not read, D-016).

use serde::{Deserialize, Serialize};

pub const FILE: &str = "snippets.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub trigger: String,
    pub replace: String,
    /// Only expand when the trigger starts a word (the character before it
    /// is not a letter or digit).
    #[serde(default)]
    pub word: bool,
    /// Optional label shown in the settings window and palette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Match the trigger in any case and copy its case to the result:
    /// `:br` → "best regards", `:Br` → "Best regards", `:BR` → "BEST REGARDS".
    #[serde(default, skip_serializing_if = "is_false")]
    pub case: bool,
    /// Only expand in these apps (exe names); empty = everywhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<String>,
    /// Folder shown in the editor ("Work", "Italiano"...).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}
fn is_true(b: &bool) -> bool {
    *b
}
fn yes() -> bool {
    true
}

impl Snippet {
    pub fn new(trigger: &str, replace: &str) -> Snippet {
        Snippet {
            trigger: trigger.into(),
            replace: replace.into(),
            word: false,
            label: None,
            case: false,
            apps: Vec::new(),
            group: String::new(),
            enabled: true,
        }
    }
}

/// How the typed trigger was capitalized (for `case = true` snippets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    AsIs,
    Capitalized,
    Upper,
}

impl Case {
    pub fn apply(self, text: &str) -> String {
        match self {
            Case::AsIs => text.to_string(),
            Case::Upper => text.to_uppercase(),
            Case::Capitalized => {
                let mut c = text.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().chain(c).collect(),
                    None => String::new(),
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetFile {
    #[serde(default = "one")]
    pub schema_version: u32,
    #[serde(default, rename = "snippet")]
    pub snippets: Vec<Snippet>,
}

fn one() -> u32 {
    1
}

pub const DEFAULT_SNIPPETS_TOML: &str = r#"# Keywright snippets. Type the trigger anywhere and it is replaced.
# Variables: {{date}} {{time}} {{clipboard}}; {{cursor}} marks where the caret ends.
# `word = true` only expands at the start of a word.
schema_version = 1

[[snippet]]
trigger = ":date"
replace = "{{date}}"

[[snippet]]
trigger = ":time"
replace = "{{time}}"

[[snippet]]
trigger = ":shrug"
replace = "¯\\_(ツ)_/¯"
"#;

impl SnippetFile {
    pub fn from_toml(text: &str) -> Result<SnippetFile, String> {
        let f: SnippetFile = toml::from_str(text).map_err(|e| e.to_string())?;
        for (i, s) in f.snippets.iter().enumerate() {
            if s.trigger.chars().count() < 2 {
                return Err(format!(
                    "snippet {}: trigger must have at least 2 characters",
                    i + 1
                ));
            }
            if s.trigger.chars().count() > MAX_TRIGGER {
                return Err(format!(
                    "snippet {}: trigger longer than {MAX_TRIGGER} characters",
                    i + 1
                ));
            }
        }
        Ok(f)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
}

/// Longest trigger supported; also the size of the typing buffer.
pub const MAX_TRIGGER: usize = 48;

/// Whether a trigger has a length the file accepts.
pub fn usable(trigger: &str) -> bool {
    (2..=MAX_TRIGGER).contains(&trigger.chars().count())
}

/// Finds the snippet whose trigger ends `typed` (the most recent characters
/// typed in the focused field). The longest match wins.
pub fn find<'a>(snippets: &'a [Snippet], typed: &str) -> Option<&'a Snippet> {
    find_in(snippets, typed, None).map(|(s, _)| s)
}

/// Like [`find`], for the focused app (`apps` filter) and with the case the
/// trigger was typed in.
pub fn find_in<'a>(
    snippets: &'a [Snippet],
    typed: &str,
    app: Option<&str>,
) -> Option<(&'a Snippet, Case)> {
    let typed_chars: Vec<char> = typed.chars().collect();
    snippets
        .iter()
        .filter(|s| s.enabled)
        .filter(|s| s.apps.is_empty() || app.is_some_and(|a| s.apps.iter().any(|x| x == a)))
        .filter_map(|s| {
            let n = s.trigger.chars().count();
            if n > typed_chars.len() {
                return None;
            }
            let tail: String = typed_chars[typed_chars.len() - n..].iter().collect();
            let case = if tail == s.trigger {
                Case::AsIs
            } else if s.case && tail.to_lowercase() == s.trigger.to_lowercase() {
                let letters: Vec<char> = tail.chars().filter(|c| c.is_alphabetic()).collect();
                if letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase()) {
                    Case::Upper
                } else if letters.first().is_some_and(|c| c.is_uppercase()) {
                    Case::Capitalized
                } else {
                    Case::AsIs
                }
            } else {
                return None;
            };
            if s.word {
                let before = typed_chars.len() - n;
                if before > 0 && typed_chars[before - 1].is_alphanumeric() {
                    return None;
                }
            }
            Some((s, case))
        })
        .max_by_key(|(s, _)| s.trigger.chars().count())
}

/// Values for the built-in variables, supplied by the platform.
#[derive(Debug, Clone, Default)]
pub struct Vars {
    pub date: String,
    pub time: String,
    pub clipboard: String,
}

/// Text to type and how many characters the caret then moves left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub text: String,
    pub caret_left: usize,
}

pub fn render(template: &str, vars: &Vars) -> Rendered {
    let mut out = template
        .replace("{{date}}", &vars.date)
        .replace("{{time}}", &vars.time)
        .replace("{{clipboard}}", &vars.clipboard)
        .replace("\r\n", "\n");
    let mut caret_left = 0;
    if let Some(pos) = out.find("{{cursor}}") {
        let after = &out[pos + "{{cursor}}".len()..];
        caret_left = after.chars().count();
        out = format!("{}{}", &out[..pos], after);
        out = out.replacen("{{cursor}}", "", usize::MAX);
    }
    Rendered {
        text: out,
        caret_left,
    }
}

/// Formats a date per `ExpansionCfg::date_format`.
pub fn format_date(format: &str, y: u16, m: u16, d: u16) -> String {
    match format {
        "yyyy-mm-dd" => format!("{y:04}-{m:02}-{d:02}"),
        "mm/dd/yyyy" => format!("{m:02}/{d:02}/{y:04}"),
        "dd.mm.yyyy" => format!("{d:02}.{m:02}.{y:04}"),
        _ => format!("{d:02}/{m:02}/{y:04}"),
    }
}

/// Imports the common subset of an Espanso match file (YAML):
/// `matches:` entries with `trigger:` (or `triggers:` list), `replace:`,
/// optional `word: true`. Multi-line `|` blocks are supported. Entries with
/// forms, scripts or regexes are skipped and counted.
pub fn import_espanso(yaml: &str) -> (Vec<Snippet>, usize) {
    let mut out = Vec::new();
    let mut skipped = 0;
    let mut cur: Option<Entry> = None;
    let mut block: Option<(usize, Vec<String>)> = None; // (indent, lines) of a `replace: |`

    #[derive(Default)]
    struct Entry {
        triggers: Vec<String>,
        replace: Option<String>,
        word: bool,
        unsupported: bool,
    }
    let finish = |e: Entry, out: &mut Vec<Snippet>, skipped: &mut usize| match e.replace {
        Some(r) if !e.unsupported && e.triggers.iter().any(|t| usable(t)) => {
            for t in e.triggers {
                // One the file cannot hold would make all of it unreadable.
                if usable(&t) {
                    out.push(Snippet {
                        word: e.word,
                        group: "Espanso".into(),
                        ..Snippet::new(&t, &r.replace("$|$", "{{cursor}}"))
                    });
                }
            }
        }
        _ => *skipped += 1,
    };

    let lines: Vec<&str> = yaml.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        let indent = raw.len() - raw.trim_start().len();
        let line = raw.trim();
        if let Some((block_indent, buf)) = &mut block {
            if line.is_empty() || indent >= *block_indent {
                let content = if raw.len() > *block_indent {
                    &raw[*block_indent..]
                } else {
                    ""
                };
                buf.push(content.to_string());
                i += 1;
                continue;
            }
            let text = buf.join("\n").trim_end_matches('\n').to_string();
            if let Some(e) = cur.as_mut() {
                e.replace = Some(text);
            }
            block = None;
        }
        if line.starts_with('#') || line.is_empty() {
            i += 1;
            continue;
        }
        let item = line.strip_prefix("- ");
        let kv = item.unwrap_or(line);
        if item.is_some()
            && (kv.starts_with("trigger") || kv.starts_with("triggers") || kv.starts_with("regex"))
        {
            if let Some(e) = cur.take() {
                finish(e, &mut out, &mut skipped);
            }
            cur = Some(Entry::default());
        }
        if let Some(e) = cur.as_mut()
            && let Some((key, value)) = kv.split_once(':')
        {
            let key = key.trim();
            let value = value.trim();
            match key {
                "trigger" => e.triggers.push(unquote(value)),
                "triggers" => {
                    let inner = value.trim_start_matches('[').trim_end_matches(']');
                    e.triggers.extend(
                        inner
                            .split(',')
                            .map(|t| unquote(t.trim()))
                            .filter(|t| !t.is_empty()),
                    );
                }
                "replace" if value == "|" || value == "|-" || value == ">" => {
                    let next_indent = lines
                        .get(i + 1)
                        .map(|l| l.len() - l.trim_start().len())
                        .unwrap_or(indent + 2);
                    block = Some((next_indent.max(indent + 1), Vec::new()));
                }
                "replace" => e.replace = Some(unquote(value)),
                "word" => e.word = value == "true",
                "regex" | "form" | "vars" | "image_path" | "html" | "markdown" => {
                    e.unsupported = true
                }
                _ => {}
            }
        }
        i += 1;
    }
    if let Some((_, buf)) = block
        && let Some(e) = cur.as_mut()
    {
        e.replace = Some(buf.join("\n").trim_end_matches('\n').to_string());
    }
    if let Some(e) = cur.take() {
        finish(e, &mut out, &mut skipped);
    }
    (out, skipped)
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        let inner = &s[1..s.len() - 1];
        if s.starts_with('"') {
            inner
                .replace("\\n", "\n")
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else {
            inner.replace("''", "'")
        }
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sn(t: &str, r: &str, word: bool) -> Snippet {
        Snippet {
            word,
            ..Snippet::new(t, r)
        }
    }

    #[test]
    fn what_is_imported_can_be_saved_and_read_again() {
        let long = ":".repeat(MAX_TRIGGER + 1);
        let yaml = format!(
            "matches:\n  - trigger: \"{long}\"\n    replace: \"a\"\n  - trigger: \":ok\"\n    replace: \"b\"\n"
        );
        let (list, skipped) = import_espanso(&yaml);
        assert_eq!((list.len(), skipped), (1, 1));
        let file = SnippetFile {
            schema_version: 1,
            snippets: list,
        };
        assert_eq!(SnippetFile::from_toml(&file.to_toml()), Ok(file));
    }

    #[test]
    fn case_propagation_and_app_filter() {
        let mut s = vec![Snippet {
            case: true,
            ..Snippet::new(":br", "best regards")
        }];
        let (m, c) = find_in(&s, "x :Br", None).unwrap();
        assert_eq!(c.apply(&m.replace), "Best regards");
        let (m, c) = find_in(&s, ":BR", None).unwrap();
        assert_eq!(c.apply(&m.replace), "BEST REGARDS");
        assert!(find_in(&s, ":bR", None).is_some());
        s[0].case = false;
        assert!(find_in(&s, ":Br", None).is_none());
        s[0].apps = vec!["outlook.exe".into()];
        assert!(find_in(&s, ":br", Some("notepad.exe")).is_none());
        assert!(find_in(&s, ":br", Some("outlook.exe")).is_some());
        s[0].enabled = false;
        assert!(find_in(&s, ":br", Some("outlook.exe")).is_none());
    }

    #[test]
    fn default_file_parses() {
        let f = SnippetFile::from_toml(DEFAULT_SNIPPETS_TOML).unwrap();
        assert_eq!(f.snippets.len(), 3);
        assert_eq!(f.snippets[2].replace, "¯\\_(ツ)_/¯");
    }

    #[test]
    fn longest_trigger_wins_and_word_rule_holds() {
        let s = vec![
            sn(":a", "A", false),
            sn(":ab", "AB", false),
            sn("btw", "by the way", true),
        ];
        assert_eq!(find(&s, "x:ab").unwrap().replace, "AB");
        assert_eq!(find(&s, "x:a").unwrap().replace, "A");
        assert_eq!(find(&s, "hey btw").unwrap().replace, "by the way");
        assert!(find(&s, "abtw").is_none());
        assert_eq!(find(&s, "btw").unwrap().replace, "by the way");
    }

    #[test]
    fn variables_and_cursor() {
        let v = Vars {
            date: "13/12/2026".into(),
            time: "10:30".into(),
            clipboard: "X".into(),
        };
        let r = render("Hi {{cursor}}, {{date}} {{clipboard}}", &v);
        assert_eq!(r.text, "Hi , 13/12/2026 X");
        assert_eq!(r.caret_left, ", 13/12/2026 X".chars().count());
        assert_eq!(format_date("yyyy-mm-dd", 2026, 1, 5), "2026-01-05");
        assert_eq!(format_date("dd/mm/yyyy", 2026, 1, 5), "05/01/2026");
    }

    #[test]
    fn short_or_long_triggers_are_refused() {
        assert!(SnippetFile::from_toml("[[snippet]]\ntrigger = 'a'\nreplace = 'b'").is_err());
        let long = "x".repeat(MAX_TRIGGER + 1);
        assert!(
            SnippetFile::from_toml(&format!("[[snippet]]\ntrigger = '{long}'\nreplace = 'b'"))
                .is_err()
        );
    }

    #[test]
    fn espanso_subset_imports() {
        let yaml = r#"
matches:
  # simple
  - trigger: ":espanso"
    replace: "Hi there!"
  - triggers: [":hello", ":hi"]
    replace: 'It''s me'
    word: true
  - trigger: ":sig"
    replace: |
      Best,
      Alex
  - trigger: ":cur"
    replace: "a$|$b"
  - regex: "(?P<x>.*)x"
    replace: "nope"
  - trigger: ":form"
    form: "Hey [[name]]"
"#;
        let (s, skipped) = import_espanso(yaml);
        let pairs: Vec<(&str, &str)> = s
            .iter()
            .map(|x| (x.trigger.as_str(), x.replace.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (":espanso", "Hi there!"),
                (":hello", "It's me"),
                (":hi", "It's me"),
                (":sig", "Best,\nAlex"),
                (":cur", "a{{cursor}}b"),
            ]
        );
        assert!(s[1].word);
        assert_eq!(skipped, 2);
    }
}
