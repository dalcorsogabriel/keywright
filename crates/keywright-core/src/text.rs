//! Text tools: case changes and clean-ups applied to the selection or to a
//! clipboard item when pasting. Unicode-aware (PT, ES, IT accents).

/// "1 line", "2 lines": a number with its word.
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The transformations offered in the palette and the clipboard history.
pub const TRANSFORMS: &[&str] = &[
    "plain",
    "upper",
    "lower",
    "title",
    "sentence",
    "trim",
    "one_line",
    "sort_lines",
    "dedupe_lines",
    "snake",
    "kebab",
    "camel",
];

/// Applies a named transformation. Unknown names return the text unchanged.
pub fn transform(name: &str, text: &str) -> String {
    match name {
        "upper" => text.to_uppercase(),
        "lower" => text.to_lowercase(),
        "title" => title_case(text),
        "sentence" => sentence_case(text),
        "trim" => trim_lines(text),
        "one_line" => text.split_whitespace().collect::<Vec<_>>().join(" "),
        "sort_lines" => {
            let mut lines: Vec<&str> = text.lines().collect();
            lines.sort_by_key(|l| l.to_lowercase());
            lines.join("\n")
        }
        "dedupe_lines" => {
            let mut seen = std::collections::HashSet::new();
            text.lines()
                .filter(|l| seen.insert(*l))
                .collect::<Vec<_>>()
                .join("\n")
        }
        "snake" => words(text).join("_"),
        "kebab" => words(text).join("-"),
        "camel" => {
            let w = words(text);
            let mut out = String::new();
            for (i, word) in w.iter().enumerate() {
                if i == 0 {
                    out.push_str(word);
                } else {
                    out.push_str(&capitalize(word));
                }
            }
            out
        }
        _ => text.to_string(),
    }
}

fn capitalize(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c.flat_map(char::to_lowercase))
            .collect(),
        None => String::new(),
    }
}

/// Small words kept lower-case inside a title (EN, PT, ES, IT).
const SMALL: &[&str] = &[
    "a", "an", "the", "and", "or", "of", "in", "on", "to", "for", "at", "by", "e", "o", "os", "as",
    "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "um", "uma", "y", "el", "la",
    "los", "las", "del", "il", "lo", "gli", "le", "di", "della", "con", "per",
];

pub fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut first = true;
    for (i, part) in text.split_inclusive(char::is_whitespace).enumerate() {
        let word = part.trim_end();
        let tail = &part[word.len()..];
        let lower = word.to_lowercase();
        if i > 0 && !first && SMALL.contains(&lower.as_str()) {
            out.push_str(&lower);
        } else {
            out.push_str(&capitalize(word));
        }
        out.push_str(tail);
        if !word.is_empty() {
            first = false;
        }
    }
    out
}

pub fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.extend(c.to_lowercase());
        }
        if matches!(c, '.' | '!' | '?' | '\n') {
            start = true;
        }
    }
    out
}

fn trim_lines(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim().to_string()
}

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if c.is_uppercase() && prev_lower && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.extend(c.to_lowercase());
            prev_lower = c.is_lowercase() || c.is_numeric();
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Counts shown in the clipboard preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub chars: usize,
    pub words: usize,
    pub lines: usize,
}

pub fn stats(text: &str) -> Stats {
    Stats {
        chars: text.chars().count(),
        words: text.split_whitespace().count(),
        lines: text.lines().count().max(1),
    }
}

/// "Paste as" formats, offered only when asked (right-click → Paste as).
/// [`paste_as_options`] says which fit a given text.
pub const PASTE_AS: &[&str] = &[
    "table_markdown",
    "table_csv",
    "table_csv_semicolon",
    "bullets",
    "numbered",
    "one_line",
];

/// The [`PASTE_AS`] formats that make sense for `text`: the table ones only
/// for tab-separated rows (what Excel, Sheets and browsers copy), the list
/// ones only for two lines or more.
pub fn paste_as_options(text: &str) -> Vec<&'static str> {
    let table = parse_table(text).is_some();
    let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
    PASTE_AS
        .iter()
        .copied()
        .filter(|f| match *f {
            "table_markdown" | "table_csv" | "table_csv_semicolon" => table,
            "bullets" | "numbered" | "one_line" => lines >= 2,
            _ => false,
        })
        .collect()
}

/// Applies a [`PASTE_AS`] format; text it does not fit comes back unchanged.
pub fn paste_as(format: &str, text: &str) -> String {
    match format {
        "table_markdown" => {
            parse_table(text).map_or_else(|| text.to_string(), |t| markdown_table(&t))
        }
        "table_csv" => parse_table(text).map_or_else(|| text.to_string(), |t| csv(&t, ',')),
        "table_csv_semicolon" => {
            parse_table(text).map_or_else(|| text.to_string(), |t| csv(&t, ';'))
        }
        "bullets" => list(text, |_| "• ".to_string()),
        "numbered" => list(text, |i| format!("{}. ", i + 1)),
        "one_line" => transform("one_line", text),
        _ => text.to_string(),
    }
}

/// Rows of tab-separated cells, when the text looks like a table: two rows
/// or more, the first with two cells or more. Short rows are padded.
pub fn parse_table(text: &str) -> Option<Vec<Vec<String>>> {
    let rows: Vec<Vec<String>> = text
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(|c| c.trim().to_string()).collect())
        .collect();
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.len() < 2 || rows[0].len() < 2 {
        return None;
    }
    Some(
        rows.into_iter()
            .map(|mut r| {
                r.resize(cols, String::new());
                r
            })
            .collect(),
    )
}

fn markdown_table(rows: &[Vec<String>]) -> String {
    let cell = |c: &str| c.replace('|', "\\|");
    let line = |r: &Vec<String>| {
        format!(
            "| {} |",
            r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(" | ")
        )
    };
    let mut out = vec![line(&rows[0])];
    out.push(format!("|{}|", vec!["---"; rows[0].len()].join("|")));
    out.extend(rows[1..].iter().map(line));
    out.join("\n")
}

fn csv(rows: &[Vec<String>], sep: char) -> String {
    let field = |c: &str| {
        if c.contains(sep) || c.contains('"') || c.contains('\n') {
            format!("\"{}\"", c.replace('"', "\"\""))
        } else {
            c.to_string()
        }
    };
    rows.iter()
        .map(|r| {
            r.iter()
                .map(|c| field(c))
                .collect::<Vec<_>>()
                .join(&sep.to_string())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One item per non-empty line, replacing any bullet or number it had.
fn list(text: &str, prefix: impl Fn(usize) -> String) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(strip_marker)
        .enumerate()
        .map(|(i, l)| format!("{}{l}", prefix(i)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_marker(line: &str) -> &str {
    for m in ["- ", "* ", "• ", "· ", "– "] {
        if let Some(rest) = line.strip_prefix(m) {
            return rest.trim_start();
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && digits <= 3 {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return r.trim_start();
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_agree_with_their_word() {
        assert_eq!(count(1, "line", "lines"), "1 line");
        assert_eq!(count(0, "line", "lines"), "0 lines");
    }

    #[test]
    fn case_changes_handle_accents() {
        assert_eq!(transform("upper", "ação é já"), "AÇÃO É JÁ");
        assert_eq!(transform("lower", "ÀNGELO"), "àngelo");
        assert_eq!(
            title_case("o senhor dos anéis e a sociedade do anel"),
            "O Senhor dos Anéis e a Sociedade do Anel"
        );
        assert_eq!(
            sentence_case("OLÁ MUNDO. TUDO BEM? sim"),
            "Olá mundo. Tudo bem? Sim"
        );
    }

    #[test]
    fn cleanups() {
        assert_eq!(transform("one_line", "a\n  b\tc "), "a b c");
        assert_eq!(transform("trim", "  a  \n b  \n\n"), "a\n b");
        assert_eq!(transform("sort_lines", "b\nA\nc"), "A\nb\nc");
        assert_eq!(transform("dedupe_lines", "a\nb\na"), "a\nb");
    }

    #[test]
    fn identifiers() {
        assert_eq!(transform("snake", "Hello World-again"), "hello_world_again");
        assert_eq!(transform("kebab", "helloWorld"), "hello-world");
        assert_eq!(transform("camel", "hello big world"), "helloBigWorld");
    }

    #[test]
    fn stats_count_words_chars_lines() {
        assert_eq!(
            stats("olá mundo\nok"),
            Stats {
                chars: 12,
                words: 3,
                lines: 2
            }
        );
    }

    #[test]
    fn paste_as_table() {
        let t = "Name\tCity\nAna\tMilano\nLuís\tSão Paulo, SP\n";
        assert_eq!(
            paste_as("table_markdown", t),
            "| Name | City |\n|---|---|\n| Ana | Milano |\n| Luís | São Paulo, SP |"
        );
        assert_eq!(
            paste_as("table_csv", t),
            "Name,City\nAna,Milano\nLuís,\"São Paulo, SP\""
        );
        assert_eq!(
            paste_as("table_csv_semicolon", t),
            "Name;City\nAna;Milano\nLuís;São Paulo, SP"
        );
        assert_eq!(
            paste_as("table_markdown", "a|b\tc\n1"),
            "| a\\|b | c |\n|---|---|\n| 1 |  |"
        );
    }

    #[test]
    fn paste_as_lists() {
        let t = "- pão\n\n2) leite\n• café\n";
        assert_eq!(paste_as("bullets", t), "• pão\n• leite\n• café");
        assert_eq!(paste_as("numbered", t), "1. pão\n2. leite\n3. café");
        assert_eq!(
            paste_as("numbered", "2024 was good\nok"),
            "1. 2024 was good\n2. ok"
        );
    }

    #[test]
    fn paste_as_offers_only_what_fits() {
        assert!(paste_as_options("just one line").is_empty());
        assert_eq!(
            paste_as_options("a\nb"),
            vec!["bullets", "numbered", "one_line"]
        );
        assert_eq!(paste_as_options("a\tb\nc\td").len(), 6);
        assert_eq!(paste_as("table_csv", "no table"), "no table");
    }
}
