//! Saved desks: which apps were open and where their windows were, to put
//! everything back with one command. Kept in the encrypted vault, because
//! window titles can say a lot.

use serde::{Deserialize, Serialize};

use crate::zones::Rect;

/// Name used by "Save the desk" without a name.
pub const QUICK: &str = "Quick";

/// The name as shown.
pub fn label(name: &str, pt: bool) -> &str {
    if name == QUICK && pt { "Rápida" } else { name }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum State {
    #[default]
    Normal,
    Maximized,
    Minimized,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    /// Lower-case exe name.
    pub exe: String,
    /// Full path, to start the program again.
    pub path: String,
    /// Application id of Store apps (they cannot be started by path).
    pub app_id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub state: State,
}

impl Spot {
    pub fn rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.w, self.h)
    }

    /// What to open when no window of the app is there. `None` when it is
    /// not known.
    pub fn launch_target(&self) -> Option<String> {
        if !self.app_id.is_empty() {
            Some(format!("shell:AppsFolder\\{}", self.app_id))
        } else if !self.path.is_empty() {
            Some(self.path.clone())
        } else {
            None
        }
    }

    /// Identity of the program: Store apps share one host exe, so their id
    /// comes first.
    pub fn app(&self) -> &str {
        if self.app_id.is_empty() {
            &self.exe
        } else {
            &self.app_id
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Desk {
    pub name: String,
    /// Unix seconds.
    pub saved: u64,
    /// Front-most first.
    pub windows: Vec<Spot>,
}

impl Desk {
    /// "brave, code, explorer" for lists.
    pub fn summary(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for w in &self.windows {
            let n = w.exe.strip_suffix(".exe").unwrap_or(&w.exe);
            if !names.contains(&n) {
                names.push(n);
            }
        }
        names.join(", ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Desks {
    pub desks: Vec<Desk>,
}

impl Desks {
    pub fn get(&self, name: &str) -> Option<&Desk> {
        self.desks
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name))
    }

    /// Adds a desk, or replaces the one with that name in its place.
    pub fn put(&mut self, d: Desk) {
        match self
            .desks
            .iter_mut()
            .find(|x| x.name.eq_ignore_ascii_case(&d.name))
        {
            Some(x) => *x = d,
            None => self.desks.push(d),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.desks.retain(|d| !d.name.eq_ignore_ascii_case(name));
    }

    /// The desk saved last.
    pub fn latest(&self) -> Option<&Desk> {
        self.desks.iter().max_by_key(|d| d.saved)
    }
}

/// Which open window goes to which saved spot: the same program, and among
/// its windows the one with the closest title. Every window is used once.
pub fn assign(spots: &[Spot], open: &[Spot]) -> Vec<Option<usize>> {
    let mut pairs: Vec<(u32, usize, usize)> = Vec::new();
    for (i, s) in spots.iter().enumerate() {
        for (j, o) in open.iter().enumerate() {
            if s.app() == o.app() {
                pairs.push((likeness(&s.title, &o.title), i, j));
            }
        }
    }
    // Best titles first; ties keep the saved and the current order.
    pairs.sort_by_key(|(score, i, j)| (std::cmp::Reverse(*score), *i, *j));
    let mut out = vec![None; spots.len()];
    let mut used = vec![false; open.len()];
    for (_, i, j) in pairs {
        if out[i].is_none() && !used[j] {
            out[i] = Some(j);
            used[j] = true;
        }
    }
    out
}

/// Keeps a saved position usable on the screens connected now: a window that
/// would be out of reach moves to the first screen.
pub fn fit(r: Rect, screens: &[Rect]) -> Rect {
    let visible = |s: &Rect| -> i64 {
        let w = r.right().min(s.right()) - r.x.max(s.x);
        let h = r.bottom().min(s.bottom()) - r.y.max(s.y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    };
    let area = i64::from(r.w.max(1)) * i64::from(r.h.max(1));
    if screens.is_empty() || screens.iter().map(visible).sum::<i64>() * 2 >= area {
        return r;
    }
    let s = screens
        .iter()
        .max_by_key(|s| visible(s))
        .filter(|s| visible(s) > 0)
        .unwrap_or(&screens[0]);
    let (w, h) = (r.w.min(s.w), r.h.min(s.h));
    Rect::new(
        r.x.clamp(s.x, s.right() - w),
        r.y.clamp(s.y, s.bottom() - h),
        w,
        h,
    )
}

/// 0 (nothing in common) to 100 (the same title).
fn likeness(a: &str, b: &str) -> u32 {
    if a == b {
        return 100;
    }
    let words = |s: &str| -> std::collections::HashSet<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (a, b) = (words(a), words(b));
    let all = a.union(&b).count();
    if all == 0 {
        return 0;
    }
    (a.intersection(&b).count() * 99 / all) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(exe: &str, title: &str) -> Spot {
        Spot {
            exe: exe.into(),
            title: title.into(),
            ..Spot::default()
        }
    }

    #[test]
    fn windows_go_back_by_program_and_title() {
        let saved = [
            spot("brave.exe", "Mail - Brave"),
            spot("brave.exe", "Docs - Brave"),
            spot("code.exe", "main.rs - Code"),
        ];
        let open = [
            spot("brave.exe", "Docs (2) - Brave"),
            spot("notepad.exe", "Untitled"),
            spot("brave.exe", "Mail - Brave"),
        ];
        assert_eq!(assign(&saved, &open), [Some(2), Some(0), None]);
    }

    #[test]
    fn a_window_is_used_once_even_with_a_new_title() {
        let saved = [spot("a.exe", "One"), spot("a.exe", "Two")];
        assert_eq!(
            assign(&saved, &[spot("a.exe", "Else")]),
            [Some(0), None],
            "the first saved spot wins a tie"
        );
    }

    #[test]
    fn windows_of_an_unplugged_screen_come_back_in_reach() {
        let laptop = Rect::new(0, 0, 1366, 728);
        let there = Rect::new(100, 50, 800, 600);
        assert_eq!(fit(there, &[laptop]), there);
        let gone = Rect::new(1500, 100, 1800, 900);
        assert_eq!(fit(gone, &[laptop]), Rect::new(0, 0, 1366, 728));
        // Half out on purpose is respected.
        let edge = Rect::new(1000, 0, 700, 500);
        assert_eq!(fit(edge, &[laptop]), edge);
    }

    #[test]
    fn store_apps_are_told_apart_by_id() {
        let mut calc = spot("applicationframehost.exe", "Calculator");
        calc.app_id = "Calc!App".into();
        let mut clock = spot("applicationframehost.exe", "Clock");
        clock.app_id = "Clock!App".into();
        assert_eq!(assign(&[calc.clone()], &[clock]), [None]);
        assert_eq!(
            calc.launch_target().as_deref(),
            Some("shell:AppsFolder\\Calc!App")
        );
    }

    #[test]
    fn saving_again_replaces_and_latest_wins() {
        let desk = |name: &str, saved: u64| Desk {
            name: name.into(),
            saved,
            windows: vec![spot("a.exe", ""), spot("a.exe", ""), spot("b.exe", "")],
        };
        let mut d = Desks::default();
        d.put(desk("Work", 10));
        d.put(desk("Home", 20));
        d.put(desk("work", 30));
        assert_eq!(d.desks.len(), 2);
        assert_eq!(d.latest().unwrap().name, "work");
        assert_eq!(d.desks[0].summary(), "a, b");
        d.remove("WORK");
        assert!(d.get("work").is_none());
    }
}
