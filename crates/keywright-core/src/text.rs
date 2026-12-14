//! Text tools: case changes and clean-ups applied to the selection or to a
//! clipboard item when pasting. Unicode-aware (PT, ES, IT accents).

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
