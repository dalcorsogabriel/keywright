//! Text read from the screen: turns recognised lines into clipboard text.

/// Joins lines. With `keep_lines` each stays on its own line; without, they
/// become one paragraph and words split by a hyphen are put together again.
pub fn join(lines: &[String], keep_lines: bool) -> String {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if keep_lines {
        return lines.join("\r\n");
    }
    let mut out = String::new();
    for l in lines {
        if out.is_empty() {
            out.push_str(l);
            continue;
        }
        let mut tail = out.chars().rev();
        let split_word = tail.next() == Some('-')
            && tail.next().is_some_and(char::is_alphabetic)
            && l.chars().next().is_some_and(char::is_lowercase);
        if split_word {
            out.pop();
        } else {
            out.push(' ');
        }
        out.push_str(l);
    }
    out
}

/// How much to enlarge a selection before reading it: small screen text is
/// read better at two or three times its size, within the engine's limit.
/// Below 1 means it has to shrink to fit.
pub fn scale(w: i32, h: i32, max_side: u32) -> f32 {
    let side = w.max(h).max(1) as f32;
    let fit = max_side as f32 / side;
    if fit < 1.0 {
        return fit;
    }
    // Whole factors keep the letters sharp.
    fit.min(if side < 600.0 { 3.0 } else { 2.0 }).floor()
}

/// "x,y,w,h" in screen pixels, for `screen.copy_text:x,y,w,h` from the
/// command line (no selection on screen).
pub fn parse_area(text: &str) -> Option<crate::zones::Rect> {
    let n: Vec<i32> = text
        .split(',')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<_>>()?;
    match n[..] {
        [x, y, w, h] if w > 0 && h > 0 && w <= 16_384 && h <= 16_384 => {
            Some(crate::zones::Rect::new(x, y, w, h))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lines_are_kept_or_joined() {
        let l = v(&["Total:  ", "", "R$ 10,00"]);
        assert_eq!(join(&l, true), "Total:\r\nR$ 10,00");
        assert_eq!(join(&l, false), "Total: R$ 10,00");
    }

    #[test]
    fn split_words_are_mended_but_dashes_stay() {
        assert_eq!(
            join(&v(&["informa-", "ção nova"]), false),
            "informação nova"
        );
        assert_eq!(join(&v(&["2024 -", "hoje"]), false), "2024 - hoje");
        assert_eq!(join(&v(&["São-", "Paulo"]), false), "São- Paulo");
    }

    #[test]
    fn small_areas_grow_and_big_ones_shrink() {
        assert_eq!(scale(300, 40, 2600), 3.0);
        assert_eq!(scale(1366, 768, 2600), 1.0);
        assert_eq!(scale(1000, 700, 2600), 2.0);
        assert!((scale(5200, 100, 2600) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn areas_from_the_command_line() {
        assert_eq!(
            parse_area("-10, 20,300,40"),
            Some(crate::zones::Rect::new(-10, 20, 300, 40))
        );
        for bad in [
            "",
            "1,2,3",
            "1,2,0,4",
            "1,2,3,4,5",
            "a,b,c,d",
            "0,0,99999,9",
        ] {
            assert_eq!(parse_area(bad), None, "{bad}");
        }
    }
}
