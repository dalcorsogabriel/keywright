//! Paste in sequence: copy several things, then paste them one by one in
//! the same order (forms, spreadsheets). Lives in memory only.

use crate::clip::Content;

/// An app that writes the clipboard twice for one copy does it within this
/// time; the same value copied again later is a second item.
const SAME_COPY_MS: u64 = 400;

#[derive(Debug, Default)]
pub struct PasteQueue {
    active: bool,
    items: Vec<Content>,
    next: usize,
    last_add_ms: u64,
}

/// What [`PasteQueue::take`] hands out.
#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub content: Content,
    /// 1-based position and total, for "2 of 5".
    pub position: usize,
    pub total: usize,
}

impl PasteQueue {
    /// Starts collecting copies, forgetting any previous queue.
    pub fn start(&mut self) {
        *self = PasteQueue {
            active: true,
            ..PasteQueue::default()
        };
    }

    pub fn clear(&mut self) {
        *self = PasteQueue::default();
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Items not pasted yet.
    pub fn remaining(&self) -> usize {
        self.items.len() - self.next
    }

    /// Adds a copy; returns how many items wait. `None` when the queue is
    /// off or this is the same copy reported twice.
    pub fn push(&mut self, content: Content, now_ms: u64) -> Option<usize> {
        if !self.active {
            return None;
        }
        let repeat = self.next < self.items.len()
            && self.items.last().is_some_and(|l| same(l, &content))
            && now_ms.saturating_sub(self.last_add_ms) < SAME_COPY_MS;
        if repeat {
            return None;
        }
        self.items.push(content);
        self.last_add_ms = now_ms;
        Some(self.remaining())
    }

    /// The next item, oldest copy first. The queue turns itself off after
    /// the last one.
    pub fn take(&mut self) -> Option<Taken> {
        let content = self.items.get(self.next)?.clone();
        self.next += 1;
        let t = Taken {
            content,
            position: self.next,
            total: self.items.len(),
        };
        if self.next == self.items.len() {
            self.clear();
        }
        Some(t)
    }
}

/// The same thing, whatever its formatting.
fn same(a: &Content, b: &Content) -> bool {
    match (a.text(), b.text()) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Content {
        Content::Text(s.into())
    }

    #[test]
    fn pastes_in_copy_order_and_turns_off() {
        let mut q = PasteQueue::default();
        assert_eq!(q.push(t("ignored"), 0), None);
        q.start();
        assert_eq!(q.push(t("name"), 1000), Some(1));
        assert_eq!(q.push(t("street"), 2000), Some(2));
        let a = q.take().unwrap();
        assert_eq!((a.content, a.position, a.total), (t("name"), 1, 2));
        assert!(q.is_active());
        assert_eq!(q.take().unwrap().content, t("street"));
        assert!(!q.is_active());
        assert_eq!(q.take(), None);
    }

    #[test]
    fn one_copy_reported_twice_counts_once() {
        let mut q = PasteQueue::default();
        q.start();
        q.push(t("10"), 1000);
        let rich = Content::Rich {
            text: "10".into(),
            html: Some("<b>10</b>".into()),
            rtf: None,
        };
        assert_eq!(q.push(rich, 1100), None);
        // The same value copied on purpose a moment later is a new item.
        assert_eq!(q.push(t("10"), 2000), Some(2));
    }

    #[test]
    fn copies_during_pasting_join_the_end() {
        let mut q = PasteQueue::default();
        q.start();
        q.push(t("a"), 0);
        q.push(t("b"), 1000);
        q.take();
        assert_eq!(q.push(t("c"), 2000), Some(2));
        assert_eq!(q.take().unwrap().content, t("b"));
        let c = q.take().unwrap();
        assert_eq!((c.content, c.position, c.total), (t("c"), 3, 3));
    }
}
