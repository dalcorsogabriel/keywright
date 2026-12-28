//! Clipboard history model (module 4): items, de-duplication, pins, search,
//! retention and the sensitive-data filter. Image pixels are not kept here:
//! they live in separate encrypted blobs named by their hash, so the history
//! itself stays small in memory and on disk.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Text(String),
    /// Text with its formatting, as copied from a browser or Office.
    Rich {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        html: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rtf: Option<String>,
    },
    Files(Vec<String>),
    /// A PNG stored in the blob `blob` (its content hash).
    Image {
        blob: String,
        width: u32,
        height: u32,
        bytes: u64,
    },
}

impl Content {
    /// The plain text of a text item.
    pub fn text(&self) -> Option<&str> {
        match self {
            Content::Text(t) | Content::Rich { text: t, .. } => Some(t),
            _ => None,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Content::Text(_) => "text",
            Content::Rich { .. } => "rich",
            Content::Files(_) => "files",
            Content::Image { .. } => "image",
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Content::Text(t) | Content::Rich { text: t, .. } => one_line(t),
            Content::Files(f) => match f.len() {
                1 => f[0].clone(),
                n => format!(
                    "{n} files: {}",
                    f.iter()
                        .map(|p| file_name(p))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            },
            Content::Image { width, height, .. } => format!("Image {width}×{height}"),
        }
    }

    /// Identity used for de-duplication: formatting differences of the same
    /// text count as the same item.
    fn key(&self) -> (u8, u64) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let tag = match self {
            Content::Text(t) | Content::Rich { text: t, .. } => {
                t.hash(&mut h);
                0
            }
            Content::Files(f) => {
                f.hash(&mut h);
                1
            }
            Content::Image { blob, .. } => {
                blob.hash(&mut h);
                2
            }
        };
        (tag, h.finish())
    }
}

pub fn file_name(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().unwrap_or(p)
}

/// The start of a text on one line. Reads only as much as it shows, so a
/// huge copy costs nothing here.
fn one_line(text: &str) -> String {
    let start: String = text.trim_start().chars().take(1000).collect();
    let one = start.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate(&one, 200)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max - 1).collect();
        t.push('…');
        t
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub content: Content,
    /// Unix seconds of the last copy.
    pub time: u64,
    pub pinned: bool,
    /// Exe name of the app it was copied from.
    #[serde(default)]
    pub source: Option<String>,
    /// How many times it was copied or pasted from the history.
    #[serde(default)]
    pub uses: u32,
    /// Text read from an image, so a search finds it. `None`: not read yet;
    /// empty: there was none (or it looked private).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<String>,
}

/// A copied text that is more than words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special<'a> {
    /// A web address on its own.
    Link(&'a str),
    /// A colour as in CSS (`#2dd4bf`), as 0xRRGGBB.
    Colour(u32),
}

/// Reads a text that is only a web address or only a colour.
pub fn special(text: &str) -> Option<Special<'_>> {
    if text.len() > 2100 {
        return None;
    }
    let t = text.trim();
    if t.starts_with('#') {
        return crate::look::parse_hex(t).map(Special::Colour);
    }
    let rest = ["https://", "http://"].iter().find_map(|s| {
        t.get(..s.len())
            .filter(|h| h.eq_ignore_ascii_case(s))
            .map(|_| &t[s.len()..])
    })?;
    let plain = !rest.is_empty()
        && !rest
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"');
    plain.then_some(Special::Link(t))
}

impl Item {
    /// The text of the item: its own, or the one read from the image.
    pub fn any_text(&self) -> Option<&str> {
        self.content
            .text()
            .or(self.seen.as_deref())
            .filter(|t| !t.is_empty())
    }

    /// One line for the list. An image is named by the text in it.
    pub fn title(&self) -> String {
        match (&self.content, self.any_text()) {
            (Content::Image { .. }, Some(t)) => one_line(t),
            _ => self.content.summary(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub items: Vec<Item>, // newest first
    pub next_id: u64,
}

impl History {
    /// Adds an item (or moves an identical one to the top). Returns the id and
    /// the image blobs that fell off the end and can be deleted.
    pub fn push(
        &mut self,
        content: Content,
        time: u64,
        source: Option<String>,
        max: usize,
    ) -> (u64, Vec<String>) {
        let key = content.key();
        if let Some(pos) = self.items.iter().position(|i| i.content.key() == key) {
            let mut item = self.items.remove(pos);
            item.time = time;
            item.uses = item.uses.saturating_add(1);
            // A richer copy of the same text replaces the plain one.
            if matches!(content, Content::Rich { .. }) {
                item.content = content;
            }
            let id = item.id;
            self.items.insert(0, item);
            return (id, Vec::new());
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.insert(
            0,
            Item {
                id,
                content,
                time,
                pinned: false,
                source,
                uses: 1,
                seen: None,
            },
        );
        (id, self.trim(max))
    }

    /// Keeps at most `max` items (pinned ones are never dropped). Returns the
    /// image blobs no longer referenced.
    pub fn trim(&mut self, max: usize) -> Vec<String> {
        let mut dropped = Vec::new();
        while self.items.len() > max {
            match self.items.iter().rposition(|i| !i.pinned) {
                Some(pos) => dropped.push(self.items.remove(pos)),
                None => break,
            }
        }
        self.orphans(dropped)
    }

    /// Drops unpinned items older than `max_days` (0 keeps everything).
    pub fn expire(&mut self, now: u64, max_days: u32) -> Vec<String> {
        if max_days == 0 {
            return Vec::new();
        }
        let limit = now.saturating_sub(u64::from(max_days) * 86_400);
        let (old, keep): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| !i.pinned && i.time < limit);
        self.items = keep;
        self.orphans(old)
    }

    fn orphans(&self, dropped: Vec<Item>) -> Vec<String> {
        dropped
            .into_iter()
            .filter_map(|i| match i.content {
                Content::Image { blob, .. } => Some(blob),
                _ => None,
            })
            .filter(|b| {
                !self
                    .items
                    .iter()
                    .any(|i| matches!(&i.content, Content::Image { blob, .. } if blob == b))
            })
            .collect()
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            i.pinned = !i.pinned;
        }
    }

    /// Replaces the text of a text item (edited in the history).
    pub fn edit_text(&mut self, id: u64, text: String) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id)
            && i.content.text().is_some()
        {
            i.content = Content::Text(text);
        }
    }

    pub fn remove(&mut self, id: u64) -> Vec<String> {
        let (gone, keep): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| i.id == id);
        self.items = keep;
        self.orphans(gone)
    }

    /// Removes unpinned items. Returns blobs to delete.
    pub fn clear(&mut self) -> Vec<String> {
        let (gone, keep): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| !i.pinned);
        self.items = keep;
        self.orphans(gone)
    }

    /// Items matching `query` (fuzzy), pinned first when not searching.
    /// `kind` filters by [`Content::kind`] ("text" also matches "rich").
    pub fn view(&self, query: &str, kind: Option<&str>) -> Vec<&Item> {
        let pool: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| match kind {
                None => true,
                Some("text") => i.content.text().is_some(),
                Some("pinned") => i.pinned,
                Some(k) => i.content.kind() == k,
            })
            .collect();
        let summaries: Vec<String> = pool
            .iter()
            .map(|i| {
                let mut s = match &i.content {
                    Content::Text(t) | Content::Rich { text: t, .. } => {
                        t.chars().take(2000).collect()
                    }
                    other => other.summary(),
                };
                if let Some(t) = i.seen.as_deref() {
                    s.push(' ');
                    s.extend(t.chars().take(2000));
                }
                if let Some(src) = &i.source {
                    s.push(' ');
                    s.push_str(src);
                }
                s
            })
            .collect();
        let mut order: Vec<usize> = if query.trim().is_empty() {
            (0..pool.len()).collect()
        } else {
            crate::fuzzy::rank(query, &summaries, |s| s.as_str())
        };
        if query.trim().is_empty() {
            order.sort_by_key(|&i| !pool[i].pinned);
        }
        order.into_iter().map(|i| pool[i]).collect()
    }

    /// Keeps the text read from an image.
    pub fn set_seen(&mut self, id: u64, text: String) {
        if let Some(i) = self.items.iter_mut().find(|i| i.id == id) {
            i.seen = Some(text);
        }
    }

    /// The newest image whose text was not read yet, as (id, blob).
    pub fn unread_image(&self) -> Option<(u64, String)> {
        self.items.iter().find_map(|i| match (&i.content, &i.seen) {
            (Content::Image { blob, .. }, None) => Some((i.id, blob.clone())),
            _ => None,
        })
    }

    /// Every image blob referenced by the history.
    pub fn blobs(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter_map(|i| match &i.content {
                Content::Image { blob, .. } => Some(blob.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// [`sensitive`] for a text made of many parts, such as a page read from an
/// image: looks at every line and every word on its own.
pub fn sensitive_inside(text: &str) -> Option<&'static str> {
    sensitive(text).or_else(|| {
        text.lines()
            .find_map(|l| sensitive(l).or_else(|| digits(l)).or_else(|| words(l)))
    })
}

fn words(line: &str) -> Option<&'static str> {
    line.split_whitespace().find_map(sensitive)
}

/// A card number in the middle of a line ("Card: 4111 1111 1111 1111").
fn digits(line: &str) -> Option<&'static str> {
    line.split(|c: char| !(c.is_ascii_digit() || c == ' ' || c == '-'))
        .find_map(sensitive)
}

/// Why a copy did not go into the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The app marked it with one of the formats for that.
    Private,
    /// Copied from an app on the ignore list.
    Ignored(String),
    Busy,
    TooLong,
    /// See [`sensitive`].
    Sensitive(&'static str),
    /// A picture over the limit, in MB.
    TooBig(usize),
    NotSaved(String),
}

impl Why {
    pub fn text(&self, pt: bool) -> String {
        let tr = |en: &str, p: &str| if pt { p } else { en }.to_string();
        match self {
            Why::Private => tr("the app marked it as private", "o app marcou como privado"),
            Why::Ignored(exe) if pt => format!("veio de {exe}, que é ignorado"),
            Why::Ignored(exe) => format!("copied from {exe}, which is ignored"),
            Why::Busy => tr(
                "another app kept the clipboard busy",
                "outro app ocupou a área de transferência",
            ),
            Why::TooLong => tr("the text is too long", "o texto é longo demais"),
            Why::Sensitive(kind) => match (*kind, pt) {
                ("card number", true) => "parece um número de cartão".into(),
                ("private key", true) => "parece uma chave privada".into(),
                ("access token", true) => "parece um código de acesso".into(),
                (k, true) => format!("parece um segredo ({k})"),
                (k, false) => format!("looks like a secret ({k})"),
            },
            Why::TooBig(mb) if pt => format!("imagem de {mb} MB passa do limite"),
            Why::TooBig(mb) => format!("a picture of {mb} MB is over the limit"),
            Why::NotSaved(e) if pt => format!("a imagem não foi salva: {e}"),
            Why::NotSaved(e) => format!("the picture was not saved: {e}"),
        }
    }
}

/// Why a piece of text should not be stored, if it looks sensitive.
/// Conservative on purpose: only patterns with a checksum or a well-known
/// prefix, so normal text is not lost.
pub fn sensitive(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() || t.len() > 4096 {
        return None;
    }
    if t.contains("-----BEGIN") && t.contains("PRIVATE KEY") {
        return Some("private key");
    }
    // Single token checks (no spaces inside).
    if !t.contains(char::is_whitespace) {
        const PREFIXES: &[(&str, &str)] = &[
            ("sk-", "API key"),
            ("sk_live_", "API key"),
            ("rk_live_", "API key"),
            ("ghp_", "GitHub token"),
            ("gho_", "GitHub token"),
            ("ghs_", "GitHub token"),
            ("github_pat_", "GitHub token"),
            ("glpat-", "GitLab token"),
            ("xoxb-", "Slack token"),
            ("xoxp-", "Slack token"),
            ("AKIA", "AWS key"),
            ("AIza", "Google API key"),
            ("npm_", "npm token"),
        ];
        for (p, what) in PREFIXES {
            if t.starts_with(p) && t.len() >= p.len() + 16 {
                return Some(what);
            }
        }
        // JSON Web Token: three base64url parts.
        let parts: Vec<&str> = t.split('.').collect();
        if t.starts_with("eyJ")
            && parts.len() == 3
            && parts.iter().all(|p| {
                p.len() >= 8
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
        {
            return Some("access token");
        }
    }
    let compact: String = t.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    if (13..=19).contains(&compact.len())
        && compact.chars().all(|c| c.is_ascii_digit())
        && luhn(&compact)
    {
        return Some("card number");
    }
    if iban(&compact) {
        return Some("IBAN");
    }
    None
}

fn luhn(digits: &str) -> bool {
    let mut sum = 0;
    for (i, c) in digits.chars().rev().enumerate() {
        let mut d = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
    }
    sum % 10 == 0
}

fn iban(s: &str) -> bool {
    let s = s.to_ascii_uppercase();
    if !(15..=34).contains(&s.len())
        || !s.chars().all(|c| c.is_ascii_alphanumeric())
        || !s[..2].chars().all(|c| c.is_ascii_alphabetic())
        || !s[2..4].chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    let rearranged = format!("{}{}", &s[4..], &s[..4]);
    let mut rem: u32 = 0;
    for c in rearranged.chars() {
        let v = if c.is_ascii_digit() {
            c.to_digit(10).unwrap_or(0)
        } else {
            c as u32 - 'A' as u32 + 10
        };
        for d in v.to_string().chars() {
            rem = (rem * 10 + d.to_digit(10).unwrap_or(0)) % 97;
        }
    }
    rem == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Content {
        Content::Text(s.into())
    }

    #[test]
    fn repeats_move_to_top_instead_of_duplicating() {
        let mut h = History::default();
        let (a, _) = h.push(t("a"), 1, None, 10);
        h.push(t("b"), 2, None, 10);
        let (again, _) = h.push(t("a"), 3, None, 10);
        assert_eq!(a, again);
        assert_eq!(h.items.len(), 2);
        assert_eq!(h.items[0].id, a);
        assert_eq!(h.items[0].uses, 2);
    }

    #[test]
    fn rich_copy_of_the_same_text_upgrades_the_item() {
        let mut h = History::default();
        h.push(t("hello"), 1, None, 10);
        h.push(
            Content::Rich {
                text: "hello".into(),
                html: Some("<b>hello</b>".into()),
                rtf: None,
            },
            2,
            None,
            10,
        );
        assert_eq!(h.items.len(), 1);
        assert_eq!(h.items[0].content.kind(), "rich");
    }

    #[test]
    fn trimming_keeps_pins_and_reports_orphan_blobs() {
        let mut h = History::default();
        let img = |b: &str| Content::Image {
            blob: b.into(),
            width: 1,
            height: 1,
            bytes: 1,
        };
        let (first, _) = h.push(img("x"), 1, None, 10);
        h.toggle_pin(first);
        h.push(img("y"), 2, None, 10);
        let (_, gone) = h.push(t("c"), 3, None, 2);
        assert_eq!(gone, vec!["y".to_string()]);
        assert!(h.get(first).is_some());
    }

    #[test]
    fn expiry_drops_only_old_unpinned_items() {
        let mut h = History::default();
        h.push(t("old"), 0, None, 10);
        let (pin, _) = h.push(t("pinned"), 0, None, 10);
        h.toggle_pin(pin);
        h.push(t("new"), 10 * 86_400, None, 10);
        h.expire(10 * 86_400, 5);
        let texts: Vec<_> = h.items.iter().map(|i| i.content.summary()).collect();
        assert_eq!(texts, vec!["new", "pinned"]);
    }

    #[test]
    fn search_and_kind_filter() {
        let mut h = History::default();
        h.push(t("meeting notes"), 1, Some("notepad.exe".into()), 10);
        h.push(Content::Files(vec!["C:\\a.txt".into()]), 2, None, 10);
        assert_eq!(h.view("meet", None).len(), 1);
        assert_eq!(h.view("notepad", None).len(), 1);
        assert_eq!(h.view("", Some("files")).len(), 1);
        assert_eq!(h.view("", Some("text")).len(), 1);
    }

    #[test]
    fn text_in_images_is_searchable() {
        let mut h = History::default();
        let img = |b: &str| Content::Image {
            blob: b.into(),
            width: 10,
            height: 10,
            bytes: 1,
        };
        let (a, _) = h.push(img("a"), 1, None, 10);
        let (b, _) = h.push(img("b"), 2, None, 10);
        assert_eq!(h.unread_image(), Some((b, "b".into())));
        h.set_seen(b, String::new());
        assert_eq!(h.unread_image(), Some((a, "a".into())));
        h.set_seen(a, "Invoice 2041\r\nTotal 90".into());
        assert_eq!(h.unread_image(), None);
        let found = h.view("invoice", None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title(), "Invoice 2041 Total 90");
        assert_eq!(h.get(b).unwrap().title(), "Image 10×10");
        assert_eq!(h.get(b).unwrap().any_text(), None);
        // The same picture copied again keeps what was read.
        h.push(img("a"), 3, None, 10);
        assert_eq!(h.unread_image(), None);
        // Histories saved before this field existed still load.
        let old = r#"{"id":1,"content":{"Text":"x"},"time":1,"pinned":false}"#;
        assert_eq!(serde_json::from_str::<Item>(old).unwrap().seen, None);
    }

    #[test]
    fn private_data_inside_a_page_is_found() {
        assert_eq!(
            sensitive_inside("Order 12\r\nCard: 4111 1111 1111 1111 ok"),
            Some("card number")
        );
        assert_eq!(
            sensitive_inside("token\nuse ghp_abcdefghijklmnopqrstuvwxyz0123 now"),
            Some("GitHub token")
        );
        assert_eq!(sensitive_inside("Meeting at 10\nRoom 4"), None);
    }

    #[test]
    fn sensitive_patterns() {
        assert_eq!(sensitive("4111 1111 1111 1111"), Some("card number"));
        assert_eq!(sensitive("4111 1111 1111 1112"), None);
        assert_eq!(sensitive("IT60 X054 2811 1010 0000 0123 456"), Some("IBAN"));
        assert_eq!(
            sensitive("ghp_abcdefghijklmnopqrstuvwxyz0123456789"),
            Some("GitHub token")
        );
        assert_eq!(
            sensitive("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.abcdefghijklmnop"),
            Some("access token")
        );
        assert_eq!(sensitive("call me at 3 pm"), None);
        assert_eq!(sensitive("1234567890123"), None);
        assert_eq!(sensitive("https://example.com/sk-not-a-key"), None);
    }

    #[test]
    fn links_and_colours_are_told_apart_from_words() {
        assert_eq!(
            special(" https://example.com/a?b=1 \n"),
            Some(Special::Link("https://example.com/a?b=1"))
        );
        assert_eq!(
            special("HTTP://example.com"),
            Some(Special::Link("HTTP://example.com"))
        );
        assert_eq!(special("#2F66EE"), Some(Special::Colour(0x2F66EE)));
        for t in [
            "",
            "https://",
            "see https://example.com",
            "https://a.com\nhttps://b.com",
            "file:///c:/windows",
            "#notacolour",
            "# title",
            "2F66EE",
            "água",
        ] {
            assert_eq!(special(t), None, "{t:?}");
        }
    }
}
