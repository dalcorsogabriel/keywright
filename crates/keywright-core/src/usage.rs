//! Usage summary: how often each command ran, and whether from its
//! shortcut or from a menu. Counts of command names only: no keys, no text,
//! no window or file names. Stays on this PC.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Days kept.
pub const KEEP_DAYS: u32 = 90;
/// A shortcut counts as forgotten only after this many days of counting.
pub const FORGOTTEN_AFTER: u32 = 14;
/// Menu runs that make "it has a shortcut" worth saying.
const TIP_RUNS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Shortcut,
    Menu,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    #[serde(default)]
    pub shortcut: u32,
    #[serde(default)]
    pub menu: u32,
}

impl Count {
    pub fn total(self) -> u32 {
        self.shortcut.saturating_add(self.menu)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    /// Day number (Unix time / 86 400) → command id → count.
    pub days: BTreeMap<u32, BTreeMap<String, Count>>,
    /// First day counted.
    pub since: Option<u32>,
}

/// The id as counted, or `None` for things not worth counting. Names the
/// user typed (snippets, files, addresses) are left out.
pub fn counted_id(id: &str) -> Option<String> {
    match crate::actions::split(id) {
        ("settings.page" | "app.open" | "popup.close" | "shelf.close" | "core.quit", _) => None,
        (
            a @ ("snippet.insert" | "desk.restore" | "dns.set" | "look.style" | "settings.find"),
            Some(_),
        ) => Some(a.into()),
        ("audio.volume_up" | "audio.volume_down", _) => Some("audio.volume_up".into()),
        _ => Some(id.to_string()),
    }
}

impl Usage {
    pub fn record(&mut self, id: &str, via: Via, day: u32) {
        let Some(id) = counted_id(id) else { return };
        self.since.get_or_insert(day);
        let c = self.days.entry(day).or_default().entry(id).or_default();
        match via {
            Via::Shortcut => c.shortcut = c.shortcut.saturating_add(1),
            Via::Menu => c.menu = c.menu.saturating_add(1),
        }
        self.days.retain(|d, _| *d + KEEP_DAYS > day);
    }

    /// Totals over the last `days` days, most used first.
    pub fn totals(&self, today: u32, days: u32) -> Vec<(String, Count)> {
        let mut sum: BTreeMap<&str, Count> = BTreeMap::new();
        for (_, m) in self.days.iter().filter(|(d, _)| **d + days > today) {
            for (id, c) in m {
                let s = sum.entry(id).or_default();
                s.shortcut = s.shortcut.saturating_add(c.shortcut);
                s.menu = s.menu.saturating_add(c.menu);
            }
        }
        let mut v: Vec<(String, Count)> =
            sum.into_iter().map(|(k, c)| (k.to_string(), c)).collect();
        v.sort_by_key(|(id, c)| (std::cmp::Reverse(c.total()), id.clone()));
        v
    }

    /// How many days have been counted so far.
    pub fn days_counted(&self, today: u32) -> u32 {
        self.since.map_or(0, |s| today.saturating_sub(s) + 1)
    }

    /// Actions with a shortcut that was not pressed in the last 30 days.
    /// Empty until enough days were counted to say so.
    pub fn forgotten<'a>(&self, today: u32, bound: &[&'a str]) -> Vec<&'a str> {
        if self.days_counted(today) < FORGOTTEN_AFTER {
            return Vec::new();
        }
        let used = self.totals(today, 30);
        let mut out: Vec<&str> = Vec::new();
        for id in bound {
            let Some(key) = counted_id(id) else { continue };
            let pressed = used.iter().any(|(u, c)| *u == key && c.shortcut > 0);
            if !pressed && !out.contains(id) {
                out.push(id);
            }
        }
        out
    }

    /// Commands often run from a menu although they have a shortcut.
    pub fn could_use_keys<'a>(&self, today: u32, bound: &[&'a str]) -> Vec<(&'a str, u32)> {
        let mut out: Vec<(&str, u32)> = Vec::new();
        for (id, c) in self.totals(today, 30) {
            if c.menu >= TIP_RUNS
                && c.menu > c.shortcut
                && let Some(b) = bound.iter().find(|b| **b == id)
            {
                out.push((b, c.menu));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_by_source_and_forgets_old_days() {
        let mut u = Usage::default();
        u.record("clipboard.open", Via::Shortcut, 100);
        u.record("clipboard.open", Via::Menu, 100);
        u.record("palette.open", Via::Shortcut, 105);
        assert_eq!(
            u.totals(105, 30)[0],
            (
                "clipboard.open".into(),
                Count {
                    shortcut: 1,
                    menu: 1
                }
            )
        );
        assert_eq!(u.totals(105, 5).len(), 1, "day 100 is outside 5 days");
        u.record("palette.open", Via::Shortcut, 100 + KEEP_DAYS);
        assert!(!u.days.contains_key(&100));
        assert_eq!(u.since, Some(100));
    }

    #[test]
    fn typed_names_are_not_kept() {
        assert_eq!(
            counted_id("snippet.insert::iban").as_deref(),
            Some("snippet.insert")
        );
        assert_eq!(counted_id("app.open:C:\\secret.exe"), None);
        assert_eq!(counted_id("launch:app1").as_deref(), Some("launch:app1"));
    }

    #[test]
    fn forgotten_needs_two_weeks_of_counting() {
        let bound = ["clipboard.open", "window.ghost", "audio.volume_down"];
        let mut u = Usage::default();
        u.record("clipboard.open", Via::Shortcut, 100);
        assert!(u.forgotten(105, &bound).is_empty());
        u.record("clipboard.open", Via::Shortcut, 113);
        u.record("audio.volume_up", Via::Shortcut, 113);
        assert_eq!(u.forgotten(113, &bound), ["window.ghost"]);
        // Used only from a menu still counts as a forgotten shortcut.
        for _ in 0..3 {
            u.record("window.ghost", Via::Menu, 113);
        }
        assert_eq!(u.forgotten(113, &bound), ["window.ghost"]);
        assert_eq!(u.could_use_keys(113, &bound), [("window.ghost", 3)]);
    }
}
