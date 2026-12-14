//! Fuzzy matching for the command palette, clipboard search and Everything
//! results: characters in order, bonuses for word starts and runs.

/// Score of `query` against `text` (higher is better), or `None` if not all
/// query characters appear in order. Case-insensitive; an empty query
/// matches everything with score 0.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.chars().collect();
    let lower: Vec<char> = t
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let mut qi = 0;
    let mut total = 0;
    let mut run = 0;
    let mut first = None;
    for (i, &c) in lower.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            first.get_or_insert(i);
            let word_start = i == 0
                || !t[i - 1].is_alphanumeric()
                || (t[i].is_uppercase() && t[i - 1].is_lowercase());
            run += 1;
            total += 1 + if word_start { 8 } else { 0 } + (run - 1) * 4;
            qi += 1;
        } else {
            run = 0;
        }
    }
    if qi < q.len() {
        return None;
    }
    let start_penalty = first.unwrap_or(0) as i32;
    let length_penalty = (t.len() as i32 - q.len() as i32).max(0) / 8;
    Some(total * 10 - start_penalty - length_penalty)
}

/// Indexes of `items` matching `query`, best first; ties keep input order.
pub fn rank<T>(query: &str, items: &[T], text: impl Fn(&T) -> &str) -> Vec<usize> {
    let mut scored: Vec<(usize, i32)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| score(query, text(it)).map(|s| (i, s)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_in_order_only() {
        assert!(score("clp", "Clipboard: open").is_some());
        assert!(score("plc", "Clipboard").is_none());
        assert_eq!(score("", "anything"), Some(0));
    }

    #[test]
    fn word_starts_and_runs_rank_higher() {
        let items = [
            "Window: toggle topmost",
            "Open settings",
            "Tile windows to zone",
        ];
        let r = rank("ot", &items, |s| s);
        assert_eq!(items[r[0]], "Open settings");
        let r = rank("win", &items, |s| s);
        assert_eq!(items[r[0]], "Window: toggle topmost");
    }

    #[test]
    fn accents_and_case_are_handled() {
        assert!(score("área", "Área de transferência").is_some());
        assert!(score("AREA", "área").is_none()); // accents are not folded
        assert!(score("CLIP", "clipboard").is_some());
    }
}
