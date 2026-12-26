//! When a measurement nobody looks at stops: its window has been minimized
//! for longer than the user allows.

use std::time::{Duration, Instant};

/// Follows whether a window can be seen.
#[derive(Debug, Default)]
pub struct Rest {
    hidden_since: Option<Instant>,
}

impl Rest {
    /// Called now and then while something runs. True once it is time to
    /// stop; `minutes` = 0 never is.
    pub fn due(&mut self, hidden: bool, minutes: u32, now: Instant) -> bool {
        if !hidden {
            self.hidden_since = None;
            return false;
        }
        let since = *self.hidden_since.get_or_insert(now);
        minutes > 0
            && now.saturating_duration_since(since) >= Duration::from_secs(u64::from(minutes) * 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_only_after_the_time_out_of_sight() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut r = Rest::default();
        assert!(!r.due(false, 5, at(0)));
        assert!(!r.due(true, 5, at(1000)));
        assert!(!r.due(true, 5, at(1299)));
        assert!(r.due(true, 5, at(1300)));
    }

    #[test]
    fn a_look_at_it_starts_the_time_again() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut r = Rest::default();
        assert!(!r.due(true, 1, at(0)));
        assert!(!r.due(false, 1, at(50)));
        assert!(!r.due(true, 1, at(55)));
        assert!(!r.due(true, 1, at(110)));
        assert!(r.due(true, 1, at(115)));
    }

    #[test]
    fn zero_never_stops() {
        let t = Instant::now();
        let mut r = Rest::default();
        assert!(!r.due(true, 0, t));
        assert!(!r.due(true, 0, t + Duration::from_secs(1_000_000)));
    }
}
