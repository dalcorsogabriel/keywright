//! Watching servers: what to test, and when a change is worth a message.
//! The app sends the tests; the rules are here.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::net::Fault;
use crate::tools;

/// Something the user wants to keep an eye on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub name: String,
    /// `host` (ping), `host:port` (a connection) or `https://…` (a page).
    pub target: String,
}

impl Item {
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            &self.target
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Ping(String),
    Port(String, u16),
    Web(String),
}

/// Reads a target; `None` when it is not one.
pub fn target(text: &str) -> Option<Target> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let clean = !text.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"');
        return (clean && tools::web(text).is_some()).then(|| Target::Web(text.to_string()));
    }
    let (host, port) = tools::host_port(text)?;
    Some(match port {
        Some(p) => Target::Port(host, p),
        None => Target::Ping(host),
    })
}

/// What Windows knows about this PC's own connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Online {
    No,
    /// A network, but no internet.
    Local,
    Yes,
}

/// Whether a failure says something about the server, rather than about this
/// PC being offline. `ip` is the address that was tried, if there was one.
pub fn counts(online: Online, ip: Option<std::net::IpAddr>) -> bool {
    match online {
        Online::Yes => true,
        Online::No => false,
        Online::Local => {
            ip.is_some_and(|ip| crate::route::place(&ip) == crate::route::Place::Inside)
        }
    }
}

/// Failures in a row before something counts as down: one lost packet is
/// not an outage.
pub const FAILURES: u8 = 2;
pub const RECENT: usize = 40;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// `None` until the first answer.
    pub up: Option<bool>,
    /// Unix time of the last change.
    pub since: u64,
    pub last: Option<Result<u32, Fault>>,
    pub checks: u32,
    pub good: u32,
    failures: u8,
    pub recent: VecDeque<Option<u32>>,
}

/// Worth telling the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Down(Fault),
    /// Back, after this many seconds.
    Up(u64),
}

impl State {
    pub fn add(&mut self, now: u64, r: Result<u32, Fault>) -> Option<Change> {
        self.checks += 1;
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(r.as_ref().ok().copied());
        self.last = Some(r.clone());
        match r {
            Ok(_) => {
                self.good += 1;
                self.failures = 0;
                let was = self.up.replace(true);
                if was == Some(true) {
                    return None;
                }
                let away = now.saturating_sub(self.since);
                self.since = now;
                (was == Some(false)).then_some(Change::Up(away))
            }
            Err(why) => {
                self.failures = self.failures.saturating_add(1);
                if self.failures < FAILURES || self.up == Some(false) {
                    return None;
                }
                self.up = Some(false);
                self.since = now;
                Some(Change::Down(why))
            }
        }
    }

    /// Answered tests in percent.
    pub fn uptime(&self) -> f32 {
        if self.checks == 0 {
            return 100.0;
        }
        self.good as f32 * 100.0 / self.checks as f32
    }
}

/// "45 s", "12 min", "3 h 05".
pub fn duration(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        3600..86_400 if (secs / 60).is_multiple_of(60) => format!("{} h", secs / 3600),
        3600..86_400 => format!("{} h {:02}", secs / 3600, secs / 60 % 60),
        _ if (secs / 3600).is_multiple_of(24) => format!("{} d", secs / 86_400),
        _ => format!("{} d {} h", secs / 86_400, secs / 3600 % 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_read() {
        assert_eq!(
            target(" NAS.local "),
            Some(Target::Ping("nas.local".into()))
        );
        assert_eq!(
            target("10.0.0.2:22"),
            Some(Target::Port("10.0.0.2".into(), 22))
        );
        assert_eq!(
            target("[2001:db8::1]:443"),
            Some(Target::Port("2001:db8::1".into(), 443))
        );
        assert_eq!(
            target("https://Example.com/Status?x=1"),
            Some(Target::Web("https://Example.com/Status?x=1".into()))
        );
        for bad in [
            "",
            "two words",
            "host:0",
            "host:99999",
            "https://",
            "https://a b",
            "https://user:pw@host/",
            "ftp://x/y z",
        ] {
            assert_eq!(target(bad), None, "{bad}");
        }
    }

    #[test]
    fn one_lost_packet_is_not_an_outage() {
        let mut s = State::default();
        assert_eq!(s.add(100, Ok(5)), None);
        assert_eq!(s.add(160, Err(Fault::TimedOut)), None);
        assert_eq!(s.add(170, Ok(5)), None);
        s.add(200, Err(Fault::TimedOut));
        assert_eq!(
            s.add(210, Err(Fault::TimedOut)),
            Some(Change::Down(Fault::TimedOut))
        );
        assert_eq!(s.add(270, Err(Fault::TimedOut)), None, "said once");
        assert_eq!(s.add(330, Ok(7)), Some(Change::Up(120)));
        assert_eq!((s.checks, s.good, s.since), (7, 3, 330));
    }

    #[test]
    fn a_wrong_address_is_reported_too() {
        let mut s = State::default();
        assert_eq!(s.add(1, Err(Fault::NoName)), None);
        assert_eq!(
            s.add(2, Err(Fault::NoName)),
            Some(Change::Down(Fault::NoName))
        );
        assert_eq!(s.uptime(), 0.0);
        assert_eq!(State::default().uptime(), 100.0);
    }

    #[test]
    fn an_offline_pc_blames_nobody() {
        let ip = |s: &str| Some(s.parse().unwrap());
        assert!(counts(Online::Yes, None));
        assert!(!counts(Online::No, ip("10.0.0.2")));
        // A network without internet: what is inside it still counts.
        assert!(counts(Online::Local, ip("10.0.0.2")));
        assert!(!counts(Online::Local, ip("198.51.100.7")));
        assert!(!counts(Online::Local, None));
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(45), "45 s");
        assert_eq!(duration(720), "12 min");
        assert_eq!(duration(3600), "1 h");
        assert_eq!(duration(3900), "1 h 05");
        assert_eq!(duration(172_800), "2 d");
        assert_eq!(duration(90_000), "1 d 1 h");
    }
}
