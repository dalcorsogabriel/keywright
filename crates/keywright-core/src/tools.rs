//! Small network tools typed in the palette: `ping example.com`,
//! `dns example.com`, `port 443`, `subnet 192.168.1.10/24`. This module
//! reads the request; the app runs it, and only after Enter.

use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Ping(String),
    /// The live route, in the network window.
    Route(String),
    Dns(String),
    /// Who listens on this PC (no host), or whether a host answers there.
    Port {
        host: Option<String>,
        port: u16,
    },
    Subnet(Subnet),
}

impl Tool {
    /// What Enter does, for the palette row.
    pub fn title(&self, pt: bool) -> String {
        match (self, pt) {
            (Tool::Ping(h), _) => format!("Ping {h}"),
            (Tool::Route(h), true) => format!("Rota até {h}, ao vivo"),
            (Tool::Route(h), false) => format!("Live route to {h}"),
            (Tool::Dns(h), true) => format!("Endereços de {h}"),
            (Tool::Dns(h), false) => format!("Addresses of {h}"),
            (Tool::Port { host: None, port }, true) => {
                format!("Quem usa a porta {port} neste PC")
            }
            (Tool::Port { host: None, port }, false) => {
                format!("What uses port {port} on this PC")
            }
            (
                Tool::Port {
                    host: Some(h),
                    port,
                },
                true,
            ) => format!("Testar a porta {port} de {h}"),
            (
                Tool::Port {
                    host: Some(h),
                    port,
                },
                false,
            ) => format!("Test port {port} of {h}"),
            (Tool::Subnet(s), _) => format!("{}/{}", s.ip, s.prefix),
        }
    }
}

/// Reads a request; `None` when the text is something else (or not
/// finished).
pub fn parse(text: &str) -> Option<Tool> {
    let text = text.trim();
    let (verb, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let rest = rest.trim();
    match verb.to_lowercase().as_str() {
        // With a port, for servers that ignore ping: does it answer there?
        "ping" => host_port(rest).map(|(h, p)| match p {
            Some(port) => Tool::Port {
                host: Some(h),
                port,
            },
            None => Tool::Ping(h),
        }),
        "route" | "rota" | "trace" | "tracert" | "traceroute" | "mtr" => {
            host(rest).map(Tool::Route)
        }
        "dns" | "nslookup" => host(rest).map(Tool::Dns),
        "port" | "porta" => port(rest),
        "subnet" | "subrede" | "sub-rede" | "cidr" => subnet(rest).map(Tool::Subnet),
        _ => {
            // A bare "192.168.1.10/24" is clear enough on its own.
            (verb.contains('/') && rest.is_empty())
                .then(|| subnet(verb))
                .flatten()
                .map(Tool::Subnet)
        }
    }
}

/// `host`, `host:port` or `[address]:port`.
pub fn host_port(text: &str) -> Option<(String, Option<u16>)> {
    let t = text.trim();
    let split = match t.strip_prefix('[') {
        Some(v6) => Some(v6.split_once(']').map(|(h, p)| (h, p.strip_prefix(':')))?),
        // One colon is a port; more are an IPv6 address.
        None if t.matches(':').count() == 1 && !t.contains("://") => {
            t.split_once(':').map(|(h, p)| (h, Some(p)))
        }
        None => None,
    };
    let (h, p) = split.unwrap_or((t, None));
    // What follows a host in a link is not a port.
    let p = p.map(|p| p.split('/').next().unwrap_or(p));
    let port = match p {
        Some(p) => Some(p.parse::<u16>().ok().filter(|p| *p > 0)?),
        None => None,
    };
    Some((host(h)?, port))
}

/// The parts of a web address a request needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Web {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// With the query, without the fragment.
    pub path: String,
}

pub fn web(url: &str) -> Option<Web> {
    let (scheme, rest) = url.split_once("://")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let (host, port) = host_port(authority)?;
    let tail = tail.split('#').next().unwrap_or_default();
    Some(Web {
        secure,
        host,
        port: port.unwrap_or(if secure { 443 } else { 80 }),
        path: if tail.starts_with('/') {
            tail.to_string()
        } else {
            format!("/{tail}")
        },
    })
}

/// Ports typed as "22, 80 443" or "8000-8010". At most `max`, in order.
pub fn ports(text: &str, max: usize) -> Option<Vec<u16>> {
    let mut out = Vec::new();
    for part in text.split([',', ';', ' ']).filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (u16, u16) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        if a == 0 || b < a || usize::from(b - a) >= max {
            return None;
        }
        out.extend(a..=b);
    }
    out.sort_unstable();
    out.dedup();
    (!out.is_empty() && out.len() <= max).then_some(out)
}

/// A host name or address, also out of a pasted link.
pub fn host(text: &str) -> Option<String> {
    let t = text
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if t.contains("://") {
        return None;
    }
    let t = t.split('/').next().unwrap_or(t).trim();
    // "example.com:8080" → "example.com"; an IPv6 address keeps its colons.
    let t = match t.split_once(':') {
        Some((h, p)) if !p.contains(':') => h,
        _ => t,
    }
    .trim_matches(['[', ']']);
    let ok = !t.is_empty()
        && t.len() <= 253
        && t.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
        && !t.starts_with(['-', '.']);
    ok.then(|| t.to_lowercase())
}

fn port(text: &str) -> Option<Tool> {
    let number = |s: &str| s.parse::<u16>().ok().filter(|p| *p > 0);
    if let Some(p) = number(text) {
        return Some(Tool::Port {
            host: None,
            port: p,
        });
    }
    let (h, p) = text
        .split_once(char::is_whitespace)
        .or_else(|| text.rsplit_once(':'))?;
    // Both orders read naturally: "port example.com 443", "port 443 example.com".
    let (h, p) = match (number(p.trim()), number(h.trim())) {
        (Some(p), _) => (h, p),
        (None, Some(p2)) => (p, p2),
        _ => return None,
    };
    Some(Tool::Port {
        host: Some(host(h.trim())?),
        port: p,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subnet {
    pub ip: Ipv4Addr,
    pub prefix: u8,
}

/// `192.168.1.10/24` or `192.168.1.10 255.255.255.0`.
pub fn subnet(text: &str) -> Option<Subnet> {
    let (ip, mask) = text
        .split_once('/')
        .or_else(|| text.split_once(char::is_whitespace))?;
    let ip: Ipv4Addr = ip.trim().parse().ok()?;
    let mask = mask.trim();
    let prefix = match mask.parse::<u8>() {
        Ok(p) if p <= 32 => p,
        Ok(_) => return None,
        Err(_) => {
            let m = u32::from(mask.parse::<Ipv4Addr>().ok()?);
            let p = m.leading_ones();
            // 255.0.255.0 is not a mask.
            if m.checked_shl(p).unwrap_or(0) != 0 {
                return None;
            }
            p as u8
        }
    };
    Some(Subnet { ip, prefix })
}

impl Subnet {
    fn mask_bits(&self) -> u32 {
        u32::MAX
            .checked_shl(32 - u32::from(self.prefix))
            .unwrap_or(0)
    }

    pub fn mask(&self) -> Ipv4Addr {
        self.mask_bits().into()
    }

    pub fn network(&self) -> Ipv4Addr {
        (u32::from(self.ip) & self.mask_bits()).into()
    }

    pub fn broadcast(&self) -> Ipv4Addr {
        (u32::from(self.ip) | !self.mask_bits()).into()
    }

    /// First and last address a device can have.
    pub fn hosts(&self) -> (Ipv4Addr, Ipv4Addr) {
        let (n, b) = (u32::from(self.network()), u32::from(self.broadcast()));
        if self.prefix >= 31 {
            // Point-to-point links and single addresses use all of them.
            (n.into(), b.into())
        } else {
            ((n + 1).into(), (b - 1).into())
        }
    }

    pub fn host_count(&self) -> u64 {
        let all = 1u64 << (32 - u32::from(self.prefix));
        if self.prefix >= 31 { all } else { all - 2 }
    }

    /// Splits into networks of `prefix` bits: how many there are, and the
    /// first `max` of them.
    pub fn split(&self, prefix: u8, max: usize) -> Option<(u64, Vec<Subnet>)> {
        if prefix < self.prefix || prefix > 32 {
            return None;
        }
        let count = 1u64 << (prefix - self.prefix);
        let size = 1u64 << (32 - u32::from(prefix));
        let first = u64::from(u32::from(self.network()));
        let list = (0..count.min(max as u64))
            .map(|i| Subnet {
                ip: ((first + i * size) as u32).into(),
                prefix,
            })
            .collect();
        Some((count, list))
    }

    /// The mask the way routers write it in access lists.
    pub fn wildcard(&self) -> Ipv4Addr {
        (!self.mask_bits()).into()
    }

    /// (label, value) pairs for display.
    pub fn lines(&self, pt: bool) -> Vec<(&'static str, String)> {
        let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
        let (first, last) = self.hosts();
        vec![
            (
                tr("Network", "Rede"),
                format!("{}/{}", self.network(), self.prefix),
            ),
            (tr("Mask", "Máscara"), self.mask().to_string()),
            ("Wildcard", self.wildcard().to_string()),
            (tr("Devices", "Aparelhos"), format!("{first} – {last}")),
            ("Broadcast", self.broadcast().to_string()),
            (tr("How many", "Quantos"), self.host_count().to_string()),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read_in_both_languages() {
        assert_eq!(
            parse(" ping Example.com "),
            Some(Tool::Ping("example.com".into()))
        );
        assert_eq!(
            parse("dns https://example.com/a/b"),
            Some(Tool::Dns("example.com".into()))
        );
        let local = Some(Tool::Port {
            host: None,
            port: 443,
        });
        assert_eq!(parse("porta 443"), local);
        assert_eq!(parse("port 443"), local);
        let remote = Some(Tool::Port {
            host: Some("example.com".into()),
            port: 443,
        });
        for q in [
            "port example.com 443",
            "porta 443 example.com",
            "port example.com:443",
            "ping example.com:443",
        ] {
            assert_eq!(parse(q), remote, "{q}");
        }
        assert_eq!(parse("ping ::1"), Some(Tool::Ping("::1".into())));
        assert_eq!(
            parse("ping https://example.com/a"),
            Some(Tool::Ping("example.com".into()))
        );
    }

    #[test]
    fn other_text_is_left_alone() {
        for q in [
            "ping",
            "port",
            "port 0",
            "port 70000",
            "portable",
            "dns ",
            "12/4",
            "ping a b",
            "ping -t",
            "ping x&calc",
            "",
        ] {
            assert_eq!(parse(q), None, "{q}");
        }
    }

    #[test]
    fn subnet_numbers() {
        let s = subnet("192.168.1.130/26").unwrap();
        assert_eq!(s.network().to_string(), "192.168.1.128");
        assert_eq!(s.broadcast().to_string(), "192.168.1.191");
        assert_eq!(s.mask().to_string(), "255.255.255.192");
        assert_eq!(s.host_count(), 62);
        assert_eq!(s.hosts().0.to_string(), "192.168.1.129");
        assert_eq!(subnet("10.0.0.5 255.255.255.0").unwrap().prefix, 24);
        assert_eq!(subnet("10.0.0.5 255.0.255.0"), None);
        assert_eq!(subnet("10.0.0.5/33"), None);
    }

    #[test]
    fn hosts_ports_and_routes() {
        let hp = |s: &str| host_port(s);
        assert_eq!(
            hp("Example.com:443"),
            Some(("example.com".into(), Some(443)))
        );
        assert_eq!(hp("example.com"), Some(("example.com".into(), None)));
        assert_eq!(hp("2001:db8::1"), Some(("2001:db8::1".into(), None)));
        assert_eq!(hp("[::1]:80"), Some(("::1".into(), Some(80))));
        assert_eq!(hp("[::1]"), Some(("::1".into(), None)));
        assert_eq!(
            hp("https://example.com/a"),
            Some(("example.com".into(), None))
        );
        for bad in ["host:", "host:0", "host:x", "[::1", "a b", ""] {
            assert_eq!(hp(bad), None, "{bad}");
        }
        let w = web("https://Example.com:8443/a/b?q=1#top").unwrap();
        assert_eq!(
            (w.secure, w.host.as_str(), w.port),
            (true, "example.com", 8443)
        );
        assert_eq!(w.path, "/a/b?q=1");
        let w = web("http://10.0.0.2?x").unwrap();
        assert_eq!((w.port, w.path.as_str()), (80, "/?x"));
        assert_eq!(web("ftp://x/"), None);
        assert_eq!(web("https://a:b@host/"), None);
        assert_eq!(ports("443, 22 80", 50), Some(vec![22, 80, 443]));
        assert_eq!(ports("8000-8003,8001", 50).unwrap().len(), 4);
        for bad in ["", "0", "x", "10-5", "1-60000", "70000"] {
            assert_eq!(ports(bad, 50), None, "{bad}");
        }
        assert_eq!(
            parse("mtr example.com"),
            Some(Tool::Route("example.com".into()))
        );
        assert_eq!(parse("route"), None);
    }

    #[test]
    fn a_network_splits_into_smaller_ones() {
        let s = subnet("10.1.2.3/22").unwrap();
        let (n, list) = s.split(24, 100).unwrap();
        assert_eq!(n, 4);
        let nets: Vec<String> = list.iter().map(|s| s.network().to_string()).collect();
        assert_eq!(nets, ["10.1.0.0", "10.1.1.0", "10.1.2.0", "10.1.3.0"]);
        assert_eq!(s.split(21, 10), None);
        assert_eq!(s.split(33, 10), None);
        assert_eq!(s.wildcard().to_string(), "0.0.3.255");
        // The last networks of the whole address space do not overflow.
        let all = subnet("0.0.0.0/0").unwrap();
        assert_eq!(all.split(32, 3).unwrap().0, 1 << 32);
        let end = subnet("255.255.255.0/24").unwrap().split(25, 9).unwrap().1;
        assert_eq!(end[1].network().to_string(), "255.255.255.128");
    }

    #[test]
    fn edge_prefixes_do_not_overflow() {
        let all = subnet("10.0.0.1/0").unwrap();
        assert_eq!(all.host_count(), 4_294_967_294);
        assert_eq!(all.mask().to_string(), "0.0.0.0");
        let one = subnet("10.0.0.1/32").unwrap();
        assert_eq!(one.host_count(), 1);
        assert_eq!(one.hosts().0, one.hosts().1);
        assert_eq!(subnet("10.0.0.0/31").unwrap().host_count(), 2);
        assert_eq!(subnet("1.2.3.4 0.0.0.0").unwrap().prefix, 0);
        assert_eq!(subnet("1.2.3.4 255.255.255.255").unwrap().prefix, 32);
    }
}
