//! Small network tools typed in the palette: `ping example.com`,
//! `dns example.com`, `port 443`, `subnet 192.168.1.10/24`. This module
//! reads the request; the app runs it, and only after Enter.

use std::net::Ipv4Addr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Ping(String),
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
        "ping" => host(rest).map(Tool::Ping),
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

/// A host name or address, also out of a pasted link.
fn host(text: &str) -> Option<String> {
    let t = text
        .trim_start_matches("https://")
        .trim_start_matches("http://");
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
fn subnet(text: &str) -> Option<Subnet> {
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
        ] {
            assert_eq!(parse(q), remote, "{q}");
        }
        assert_eq!(parse("ping ::1"), Some(Tool::Ping("::1".into())));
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
