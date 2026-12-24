//! The road to a host, hop by hop, measured again and again (what `ping`,
//! `traceroute` and `mtr` show), and the answer people want from it: where
//! does it get worse? The probes are sent by the app; the arithmetic and
//! the judging are here.

use std::collections::VecDeque;
use std::net::IpAddr;

/// Samples kept for the small charts.
pub const RECENT: usize = 120;
/// Probes before a loss means something.
const ENOUGH: u32 = 10;
/// Answers in a row from another router before the way has really changed;
/// fewer are routers that share the load.
const CHANGED: u8 = 8;
pub const MAX_HOPS: u8 = 30;

/// Round trips of one hop or host, in milliseconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub sent: u32,
    pub received: u32,
    pub last: Option<u32>,
    pub min: u32,
    pub max: u32,
    sum: u64,
    /// Sum of the differences between one answer and the next.
    swing: u64,
    previous: Option<u32>,
    pub recent: VecDeque<Option<u32>>,
}

impl Stats {
    pub fn add(&mut self, ms: Option<u32>) {
        self.sent += 1;
        self.last = ms;
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(ms);
        let Some(ms) = ms else { return };
        self.min = if self.received == 0 {
            ms
        } else {
            self.min.min(ms)
        };
        self.max = self.max.max(ms);
        self.received += 1;
        self.sum += u64::from(ms);
        if let Some(p) = self.previous {
            self.swing += u64::from(p.abs_diff(ms));
        }
        self.previous = Some(ms);
    }

    /// Lost probes in percent.
    pub fn loss(&self) -> f32 {
        if self.sent == 0 {
            return 0.0;
        }
        (self.sent - self.received) as f32 * 100.0 / self.sent as f32
    }

    pub fn avg(&self) -> Option<f32> {
        (self.received > 0).then(|| self.sum as f32 / self.received as f32)
    }

    /// How much the delay changes from one answer to the next.
    pub fn jitter(&self) -> Option<f32> {
        (self.received > 1).then(|| self.swing as f32 / (self.received - 1) as f32)
    }
}

/// "0%", "2.5%", "100%".
pub fn percent(v: f32) -> String {
    if v == 0.0 || v >= 10.0 {
        format!("{v:.0}%")
    } else {
        format!("{v:.1}%")
    }
}

/// "<1", "12", "12.4" milliseconds, without the unit.
pub fn millis(v: Option<f32>) -> String {
    match v {
        None => "–".into(),
        Some(v) if v < 1.0 => "<1".into(),
        Some(v) if v < 100.0 && v.fract() > 0.05 && v.fract() < 0.95 => format!("{v:.1}"),
        Some(v) => format!("{v:.0}"),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hop {
    pub ttl: u8,
    pub addr: Option<IpAddr>,
    /// Other routers that answered at the same distance (shared load).
    pub others: Vec<IpAddr>,
    /// Name of the address, when it has one.
    pub name: Option<String>,
    /// Network it belongs to, "AS64500 Example", when asked for.
    pub owner: Option<String>,
    pub stats: Stats,
    /// Who answers instead of `addr` lately, and how many times in a row.
    instead: Option<(IpAddr, u8)>,
}

/// Whose equipment an address is likely to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Private address: the house, the office, a VPN.
    Inside,
    /// Shared address space of providers (carrier-grade NAT).
    Provider,
    Internet,
}

pub fn place(ip: &IpAddr) -> Place {
    match ip {
        IpAddr::V4(a) if a.is_private() || a.is_loopback() || a.is_link_local() => Place::Inside,
        IpAddr::V4(a) if a.octets()[0] == 100 && a.octets()[1] & 0xC0 == 64 => Place::Provider,
        IpAddr::V6(a)
            if a.is_loopback()
                || a.segments()[0] & 0xFFC0 == 0xFE80
                || a.segments()[0] & 0xFE00 == 0xFC00 =>
        {
            Place::Inside
        }
        _ => Place::Internet,
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Route {
    pub hops: Vec<Hop>,
    /// The host itself answered at this distance.
    pub reached: Option<u8>,
}

impl Route {
    /// Adds the result of one probe sent with `ttl`. `from` is who answered.
    pub fn add(&mut self, ttl: u8, from: Option<IpAddr>, ms: Option<u32>, is_host: bool) {
        if ttl == 0 || self.reached.is_some_and(|r| ttl > r) {
            return;
        }
        let before = self.reached;
        if is_host {
            self.reached = Some(ttl);
            // Farther probes only reached the host again.
            self.hops.truncate(usize::from(ttl));
        }
        while self.hops.len() < usize::from(ttl) {
            self.hops.push(Hop {
                ttl: self.hops.len() as u8 + 1,
                ..Hop::default()
            });
        }
        let hop = &mut self.hops[usize::from(ttl) - 1];
        // The host answers where a router was: a shorter way.
        let nearer = is_host
            && before != Some(ttl)
            && (before.is_some() || hop.addr.is_some_and(|a| Some(a) != from));
        if nearer {
            hop.stats = Stats::default(); // those were of the router
        }
        hop.stats.add(ms);
        let Some(ip) = from else { return };
        let Some(old) = hop.addr.filter(|a| *a != ip) else {
            hop.addr = Some(ip);
            hop.instead = None;
            return;
        };
        if !hop.others.contains(&ip) {
            hop.others.push(ip);
        }
        let times = match hop.instead {
            _ if nearer => CHANGED,
            Some((who, n)) if who == ip => n + 1,
            _ => 1,
        };
        hop.instead = Some((ip, times));
        if times < CHANGED {
            return;
        }
        // The way goes through another router now.
        let mut others = std::mem::take(&mut hop.others);
        others.retain(|o| *o != ip);
        let mut stats = std::mem::take(&mut hop.stats);
        if self.reached == Some(ttl) && !is_host {
            // A longer way: the host is farther now, and what was measured
            // here was the host.
            self.reached = None;
            stats = Stats::default();
            stats.add(ms);
        } else if !nearer {
            others.push(old);
        }
        *hop = Hop {
            ttl,
            addr: Some(ip),
            others,
            stats,
            ..Hop::default()
        };
    }

    /// Distances worth probing in the next round: up to the host, or one step
    /// past the last router known, in case the way goes on.
    pub fn next_round(&self) -> u8 {
        self.reached
            .unwrap_or((self.hops.len() as u8 + 1).min(MAX_HOPS))
    }

    /// Like [`Route::add`], for the rounds after the first: silence past the
    /// last known hop is not a new hop.
    pub fn add_live(&mut self, ttl: u8, from: Option<IpAddr>, ms: Option<u32>, is_host: bool) {
        if from.is_some() || usize::from(ttl) <= self.hops.len() {
            self.add(ttl, from, ms, is_host);
        }
    }

    /// Drops the silent hops after the last one that answered, when the host
    /// itself never does.
    pub fn trim(&mut self) {
        if self.reached.is_none() {
            let last = self.hops.iter().rposition(|h| h.addr.is_some());
            self.hops.truncate(last.map_or(0, |i| i + 1));
        }
    }

    /// Whose address still has no name.
    pub fn unnamed(&self) -> Vec<IpAddr> {
        self.hops
            .iter()
            .filter(|h| h.name.is_none())
            .filter_map(|h| h.addr)
            .collect()
    }

    pub fn set_name(&mut self, ip: IpAddr, name: &str) {
        for h in self.hops.iter_mut().filter(|h| h.addr == Some(ip)) {
            h.name = Some(name.to_string());
        }
    }

    pub fn set_owner(&mut self, ip: IpAddr, owner: &str) {
        for h in self.hops.iter_mut().filter(|h| h.addr == Some(ip)) {
            h.owner = Some(owner.to_string());
        }
    }

    /// As text, for a ticket or a chat.
    pub fn text(&self, target: &str) -> String {
        let mut out = format!(
            "{target}\r\n{:>3}  {:<40} {:>6} {:>5} {:>6} {:>6} {:>6} {:>6} {:>6}\r\n",
            "#", "Host", "Loss", "Sent", "Last", "Avg", "Best", "Worst", "Jitter"
        );
        for h in &self.hops {
            let who = match (h.addr, &h.name) {
                (None, _) => "*".to_string(),
                (Some(a), Some(n)) if !n.is_empty() => format!("{n} ({a})"),
                (Some(a), _) => a.to_string(),
            };
            let s = &h.stats;
            let some = |v: u32| (s.received > 0).then_some(v as f32);
            out.push_str(&format!(
                "{:>3}  {who:<40} {:>6} {:>5} {:>6} {:>6} {:>6} {:>6} {:>6}{}\r\n",
                h.ttl,
                percent(s.loss()),
                s.sent,
                millis(s.last.map(|v| v as f32)),
                millis(s.avg()),
                millis(some(s.min)),
                millis(some(s.max)),
                millis(s.jitter()),
                h.owner
                    .as_ref()
                    .filter(|o| !o.is_empty())
                    .map(|o| format!("  {o}"))
                    .unwrap_or_default(),
            ));
        }
        out
    }
}

/// The name that a hop's owner is looked up under at Team Cymru's free IP
/// to ASN service (`origin.asn.cymru.com`). Only for public addresses.
pub fn owner_query(ip: &IpAddr) -> Option<String> {
    if place(ip) != Place::Internet {
        return None;
    }
    let r = crate::dnsq::reverse(ip);
    Some(match ip {
        IpAddr::V4(_) => r.replace("in-addr.arpa", "origin.asn.cymru.com"),
        IpAddr::V6(_) => r.replace("ip6.arpa", "origin6.asn.cymru.com"),
    })
}

/// The first AS number in "64500 | 198.51.100.0/24 | IT | ripencc | …".
pub fn owner_number(answer: &str) -> Option<u32> {
    answer
        .split('|')
        .next()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// The name in "64500 | IT | ripencc | 2002-01-04 | EXAMPLE - Example, IT".
pub fn owner_name(answer: &str) -> Option<String> {
    let n = answer.rsplit('|').next()?.trim();
    (answer.contains('|') && !n.is_empty()).then(|| n.to_string())
}

/// What the measurements say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Finding {
    /// Too early to tell.
    Measuring,
    Good,
    /// Packets get lost from this hop on (index into `hops`), in percent.
    Loss(usize, f32),
    /// The delay grows here and stays, in milliseconds.
    Slow(usize, f32),
    /// The host never answered; the last hop that did, if any.
    Silent(Option<usize>),
}

/// Finds where it gets worse. Routers answer probes when they have nothing
/// better to do, so a loss or a delay in the middle counts only when every
/// hop behind it shows it too.
pub fn judge(r: &Route) -> Finding {
    let sent = r.hops.iter().map(|h| h.stats.sent).max().unwrap_or(0);
    if sent < ENOUGH {
        return Finding::Measuring;
    }
    if r.reached.is_none() {
        return Finding::Silent(r.hops.iter().rposition(|h| h.addr.is_some()));
    }
    let seen: Vec<(usize, &Stats)> = r
        .hops
        .iter()
        .enumerate()
        .filter(|(_, h)| h.stats.received > 0)
        .map(|(i, h)| (i, &h.stats))
        .collect();
    let Some((_, host)) = seen.last() else {
        return Finding::Silent(None);
    };
    if host.sent < ENOUGH {
        return Finding::Measuring; // The way just changed.
    }
    let loss = host.loss();
    if loss >= 2.0 {
        let first = seen
            .iter()
            .rposition(|(_, s)| s.loss() < loss / 2.0)
            .map_or(0, |i| i + 1);
        return Finding::Loss(seen[first.min(seen.len() - 1)].0, loss);
    }
    // The delay up to each hop that no later hop beats.
    let mut floor: Vec<f32> = seen.iter().filter_map(|(_, s)| s.avg()).collect();
    for i in (1..floor.len()).rev() {
        floor[i - 1] = floor[i - 1].min(floor[i]);
    }
    let total = floor.last().copied().unwrap_or(0.0);
    let steps = floor.windows(2).map(|w| w[1] - w[0]);
    let worst = std::iter::once(floor.first().copied().unwrap_or(0.0))
        .chain(steps)
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1));
    match worst {
        Some((i, step)) if step >= 30.0 && step >= total * 0.4 => Finding::Slow(seen[i].0, step),
        _ => Finding::Good,
    }
}

impl Finding {
    /// The answer in one line, and one more about what it means.
    pub fn text(self, r: &Route, pt: bool) -> (String, &'static str) {
        let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
        let who = |i: usize| -> String {
            let h = &r.hops[i];
            let name = h.name.as_deref().filter(|n| !n.is_empty());
            let addr = h.addr.map(|a| a.to_string()).unwrap_or_default();
            let label = name.map_or(addr, str::to_string);
            if pt {
                format!("salto {} ({label})", h.ttl)
            } else {
                format!("hop {} ({label})", h.ttl)
            }
        };
        let side = |i: usize| -> &'static str {
            let last = i + 1 == r.hops.len();
            match r.hops[i].addr.map(|a| place(&a)) {
                Some(Place::Inside) => tr(
                    "That is inside your own network: Wi-Fi, cable or router.",
                    "Isso é dentro da sua rede: Wi-Fi, cabo ou roteador.",
                ),
                _ if last && r.hops.len() > 1 => tr(
                    "The way there is fine; it is the host itself or its last link.",
                    "O caminho está bem; é o próprio destino ou o último trecho.",
                ),
                Some(Place::Provider) => tr(
                    "That is your provider's equipment.",
                    "Isso é equipamento do seu provedor.",
                ),
                _ => tr("That is outside your network.", "Isso é fora da sua rede."),
            }
        };
        match self {
            Finding::Measuring => (tr("Measuring…", "Medindo…").into(), ""),
            Finding::Good => (
                tr("Good all the way", "Bom até o destino").into(),
                tr(
                    "A loss only in the middle is a router that answers late, not lost traffic.",
                    "Perda só no meio é um roteador que demora a responder, não tráfego perdido.",
                ),
            ),
            Finding::Loss(i, loss) => (
                if i + 1 == r.hops.len() {
                    if pt {
                        format!("Perda de {} só no {}", percent(loss), who(i))
                    } else {
                        format!("{} loss only at {}", percent(loss), who(i))
                    }
                } else if pt {
                    format!("Perda de {} a partir do {}", percent(loss), who(i))
                } else {
                    format!("{} loss from {} on", percent(loss), who(i))
                },
                side(i),
            ),
            Finding::Slow(i, ms) => (
                if pt {
                    format!("+{ms:.0} ms no {}", who(i))
                } else {
                    format!("+{ms:.0} ms at {}", who(i))
                },
                match r.hops[i].addr.map(|a| place(&a)) {
                    Some(Place::Inside) => side(i),
                    _ => tr(
                        "Often just distance, such as a link to another country.",
                        "Muitas vezes é só distância, como um enlace para outro país.",
                    ),
                },
            ),
            Finding::Silent(None) => (
                tr("Nobody answers on the way", "Ninguém responde no caminho").into(),
                tr(
                    "This network may block ping.",
                    "Esta rede pode bloquear ping.",
                ),
            ),
            Finding::Silent(Some(i)) => (
                if pt {
                    format!("O destino não responde; último: {}", who(i))
                } else {
                    format!("The host does not answer; last: {}", who(i))
                },
                tr(
                    "Many hosts ignore ping. Try its port in Ping, as host:443.",
                    "Muitos servidores ignoram ping. Teste a porta em Ping, como host:443.",
                ),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    /// Hops as (address, delay, lost out of 20); the last one is the host.
    fn route(hops: &[(&str, u32, u32)]) -> Route {
        let mut r = Route::default();
        for round in 0..20 {
            for (i, (a, ms, lost)) in hops.iter().enumerate() {
                let ttl = i as u8 + 1;
                let ok = !a.is_empty() && round >= *lost;
                r.add(
                    ttl,
                    ok.then(|| ip(a)),
                    ok.then_some(*ms),
                    ok && i + 1 == hops.len(),
                );
            }
        }
        r
    }

    #[test]
    fn numbers_of_one_host() {
        let mut s = Stats::default();
        assert_eq!((s.loss(), s.avg(), s.jitter()), (0.0, None, None));
        for v in [Some(10), None, Some(20), Some(14)] {
            s.add(v);
        }
        assert_eq!((s.sent, s.received, s.min, s.max), (4, 3, 10, 20));
        assert_eq!(s.loss(), 25.0);
        assert!((s.avg().unwrap() - 14.667).abs() < 0.01);
        assert_eq!(s.jitter(), Some(8.0));
        for _ in 0..500 {
            s.add(None);
        }
        assert_eq!(s.recent.len(), RECENT);
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(2.5), "2.5%");
        assert_eq!(percent(12.4), "12%");
        assert_eq!(millis(None), "–");
        assert_eq!(millis(Some(0.0)), "<1");
        assert_eq!(millis(Some(12.0)), "12");
        assert_eq!(millis(Some(12.44)), "12.4");
        assert_eq!(millis(Some(212.44)), "212");
    }

    #[test]
    fn hops_past_the_host_are_dropped() {
        let mut r = Route::default();
        for ttl in 1..=8 {
            r.add(ttl, Some(ip("192.0.2.9")), Some(5), ttl >= 3);
        }
        assert_eq!((r.hops.len(), r.reached), (3, Some(3)));
        // Answers can arrive in any order.
        let mut r = Route::default();
        r.add(8, Some(ip("192.0.2.9")), Some(5), true);
        r.add(3, Some(ip("192.0.2.9")), Some(5), true);
        r.add(1, Some(ip("192.168.1.1")), Some(1), false);
        assert_eq!((r.hops.len(), r.reached), (3, Some(3)));
        assert_eq!(r.hops[1].addr, None);
        // Two routers sharing the load.
        r.add(1, Some(ip("192.168.1.2")), Some(1), false);
        r.add(1, Some(ip("192.168.1.2")), Some(1), false);
        assert_eq!(r.hops[0].others, vec![ip("192.168.1.2")]);
    }

    #[test]
    fn the_way_can_change_while_it_is_measured() {
        let (a, b, c, host) = (
            ip("192.168.1.1"),
            ip("203.0.113.1"),
            ip("203.0.113.2"),
            ip("198.51.100.7"),
        );
        let start = || {
            route(&[
                ("192.168.1.1", 1, 0),
                ("203.0.113.1", 9, 0),
                ("198.51.100.7", 20, 5),
            ])
        };

        // Another router takes over at the same distance.
        let mut r = start();
        r.set_name(b, "old.example");
        for n in 0..CHANGED {
            assert_eq!(r.hops[1].addr, Some(b), "{n}");
            r.add_live(2, Some(c), Some(9), false);
        }
        assert_eq!((r.hops[1].addr, &r.hops[1].others), (Some(c), &vec![b]));
        assert_eq!((r.hops[1].stats.sent, r.unnamed().contains(&c)), (28, true));
        // Two that take turns are not a change.
        let mut r = start();
        for n in 0..50 {
            r.add_live(2, Some(if n % 2 == 0 { c } else { b }), Some(9), false);
        }
        assert_eq!((r.hops[1].addr, &r.hops[1].others), (Some(b), &vec![c]));

        // A longer way: the host is found again one step farther.
        let mut r = start();
        for _ in 0..CHANGED {
            assert_eq!(r.next_round(), 3);
            r.add_live(3, Some(c), Some(12), false);
        }
        assert_eq!((r.reached, r.hops[2].addr), (None, Some(c)));
        assert_eq!((r.hops[2].stats.sent, r.hops[2].stats.loss()), (1, 0.0));
        assert_eq!(r.next_round(), 4);
        r.add_live(4, Some(host), Some(25), true);
        assert_eq!((r.reached, r.hops.len()), (Some(4), 4));
        assert_eq!(judge(&r), Finding::Measuring);

        // A shorter one: at once, without the losses of the router.
        let mut r = route(&[
            ("192.168.1.1", 1, 0),
            ("203.0.113.1", 9, 10),
            ("198.51.100.7", 20, 0),
        ]);
        r.add_live(2, Some(host), Some(15), true);
        assert_eq!((r.reached, r.hops.len()), (Some(2), 2));
        assert_eq!((r.hops[0].addr, r.hops[1].addr), (Some(a), Some(host)));
        assert_eq!((r.hops[1].stats.sent, r.hops[1].others.len()), (1, 0));
    }

    #[test]
    fn loss_counts_only_when_it_stays() {
        let calm = route(&[
            ("192.168.1.1", 1, 0),
            ("203.0.113.1", 8, 14), // a router that hardly answers
            ("", 0, 20),
            ("198.51.100.7", 20, 0),
        ]);
        assert_eq!(judge(&calm), Finding::Good);
        let bad = route(&[
            ("192.168.1.1", 1, 0),
            ("203.0.113.1", 8, 0),
            ("203.0.113.9", 9, 4),
            ("198.51.100.7", 20, 5),
        ]);
        assert_eq!(judge(&bad), Finding::Loss(2, 25.0));
        let (title, why) = judge(&bad).text(&bad, false);
        assert_eq!(title, "25% loss from hop 3 (203.0.113.9) on");
        assert_eq!(why, "That is outside your network.");
        let home = route(&[("192.168.1.1", 1, 5), ("198.51.100.7", 20, 5)]);
        assert_eq!(judge(&home), Finding::Loss(0, 25.0));
        assert!(judge(&home).text(&home, true).1.contains("sua rede"));
        let host = route(&[("192.168.1.1", 1, 0), ("198.51.100.7", 20, 5)]);
        assert_eq!(judge(&host), Finding::Loss(1, 25.0));
        let (title, why) = judge(&host).text(&host, false);
        assert_eq!(title, "25% loss only at hop 2 (198.51.100.7)");
        assert!(why.contains("host itself"));
    }

    #[test]
    fn delay_is_found_where_it_starts() {
        let far = route(&[
            ("192.168.1.1", 1, 0),
            ("203.0.113.1", 90, 0), // slow to answer, but not slow to pass
            ("203.0.113.9", 12, 0),
            ("203.0.113.17", 130, 0),
            ("198.51.100.7", 134, 0),
        ]);
        let Finding::Slow(3, ms) = judge(&far) else {
            panic!("{:?}", judge(&far));
        };
        assert!((ms - 118.0).abs() < 0.1);
        let near = route(&[("192.168.1.1", 1, 0), ("198.51.100.7", 14, 0)]);
        assert_eq!(judge(&near), Finding::Good);
        // Slow from the first step: the own network.
        let wifi = route(&[("192.168.1.1", 60, 0), ("198.51.100.7", 70, 0)]);
        assert!(matches!(judge(&wifi), Finding::Slow(0, _)));
    }

    #[test]
    fn silent_hosts_and_short_measurements() {
        let mut r = Route::default();
        r.add(1, Some(ip("192.168.1.1")), Some(1), false);
        assert_eq!(judge(&r), Finding::Measuring);
        for _ in 0..20 {
            r.add(1, Some(ip("192.168.1.1")), Some(1), false);
            r.add(2, None, None, false);
            r.add(3, None, None, false);
        }
        r.trim();
        assert_eq!((r.hops.len(), r.next_round()), (1, 2));
        r.add_live(2, None, None, false);
        assert_eq!(r.hops.len(), 1);
        assert_eq!(judge(&r), Finding::Silent(Some(0)));
        assert!(r.text("example.com").contains("192.168.1.1"));
        assert_eq!(judge(&Route::default()), Finding::Measuring);
    }

    #[test]
    fn owners() {
        assert_eq!(
            owner_query(&ip("198.51.100.7")).unwrap(),
            "7.100.51.198.origin.asn.cymru.com"
        );
        assert!(
            owner_query(&ip("2001:db8::1"))
                .unwrap()
                .ends_with(".8.b.d.0.1.0.0.2.origin6.asn.cymru.com")
        );
        assert_eq!(owner_query(&ip("192.168.1.1")), None, "nobody's business");
        assert_eq!(
            owner_number("64500 64501 | 198.51.100.0/24 | IT | x |"),
            Some(64500)
        );
        assert_eq!(owner_number("NA | "), None);
        assert_eq!(
            owner_name("64500 | IT | x | 2002-01-04 | EXAMPLE - Example, IT").as_deref(),
            Some("EXAMPLE - Example, IT")
        );
        assert_eq!(owner_name("nothing"), None);
    }

    #[test]
    fn places() {
        assert_eq!(place(&ip("10.1.1.1")), Place::Inside);
        assert_eq!(place(&ip("fe80::1")), Place::Inside);
        assert_eq!(place(&ip("100.64.3.1")), Place::Provider);
        assert_eq!(place(&ip("100.128.3.1")), Place::Internet);
        assert_eq!(place(&ip("2001:db8::1")), Place::Internet);
    }
}
