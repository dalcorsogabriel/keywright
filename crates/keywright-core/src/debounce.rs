//! Hot-reload debounce (D-009): editors save in bursts (truncate, write,
//! rename), so a reload runs once, `delay` after the last change.

#[derive(Debug, Clone)]
pub struct Debouncer {
    delay_ms: u64,
    due: Option<u64>,
}

impl Debouncer {
    pub fn new(delay_ms: u64) -> Self {
        Debouncer {
            delay_ms,
            due: None,
        }
    }

    /// A change happened at `now_ms`; (re)start the wait.
    pub fn poke(&mut self, now_ms: u64) {
        self.due = Some(now_ms + self.delay_ms);
    }

    /// When the next reload is due, if any.
    pub fn due(&self) -> Option<u64> {
        self.due
    }

    /// True once per burst, when `now_ms` has reached the deadline.
    pub fn fire(&mut self, now_ms: u64) -> bool {
        match self.due {
            Some(d) if now_ms >= d => {
                self.due = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_of_writes_reloads_once_after_the_last_one() {
        let mut d = Debouncer::new(150);
        d.poke(0);
        d.poke(40);
        d.poke(90);
        assert!(!d.fire(200));
        assert_eq!(d.due(), Some(240));
        assert!(d.fire(240));
        assert!(!d.fire(500));
        assert_eq!(d.due(), None);
    }

    #[test]
    fn nothing_fires_without_a_change() {
        let mut d = Debouncer::new(150);
        assert!(!d.fire(10_000));
    }
}
