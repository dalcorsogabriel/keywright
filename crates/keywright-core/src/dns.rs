//! DNS servers to choose from, and the exact command that sets them.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

/// Goes back to what the router hands out.
pub const AUTO: &str = "auto";

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub servers: [&'static str; 4],
    pub en: &'static str,
    pub pt: &'static str,
}

/// Public resolvers, with the addresses their operators publish.
pub const PRESETS: &[Preset] = &[
    Preset {
        id: "cloudflare",
        name: "Cloudflare",
        servers: [
            "1.1.1.1",
            "1.0.0.1",
            "2606:4700:4700::1111",
            "2606:4700:4700::1001",
        ],
        en: "Fast, no filtering.",
        pt: "Rápido, sem filtro.",
    },
    Preset {
        id: "google",
        name: "Google",
        servers: [
            "8.8.8.8",
            "8.8.4.4",
            "2001:4860:4860::8888",
            "2001:4860:4860::8844",
        ],
        en: "Fast, no filtering.",
        pt: "Rápido, sem filtro.",
    },
    Preset {
        id: "quad9",
        name: "Quad9",
        servers: ["9.9.9.9", "149.112.112.112", "2620:fe::fe", "2620:fe::9"],
        en: "Blocks known malicious sites.",
        pt: "Bloqueia sites maliciosos conhecidos.",
    },
    Preset {
        id: "adguard",
        name: "AdGuard",
        servers: [
            "94.140.14.14",
            "94.140.15.15",
            "2a10:50c0::ad1:ff",
            "2a10:50c0::ad2:ff",
        ],
        en: "Blocks ads and trackers.",
        pt: "Bloqueia anúncios e rastreadores.",
    },
];

/// Servers the user added.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Custom {
    pub name: String,
    /// Addresses separated by commas or spaces.
    pub servers: String,
}

/// Reads "1.1.1.1, 2606:4700::1111". Every part must be an address.
pub fn parse_servers(text: &str) -> Result<Vec<IpAddr>, String> {
    let mut out = Vec::new();
    for part in text.split([',', ';', ' ']).filter(|p| !p.is_empty()) {
        let ip: IpAddr = part
            .parse()
            .map_err(|_| format!("\"{part}\" is not an IP address"))?;
        if ip.is_unspecified() || ip.is_multicast() {
            return Err(format!("\"{part}\" cannot be a DNS server"));
        }
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    if out.is_empty() {
        return Err("no address".into());
    }
    Ok(out)
}

/// The servers behind an id: a preset or a custom name. `auto` is an empty
/// list.
pub fn servers(id: &str, custom: &[Custom]) -> Result<Vec<IpAddr>, String> {
    if id.eq_ignore_ascii_case(AUTO) {
        return Ok(Vec::new());
    }
    if let Some(p) = PRESETS.iter().find(|p| p.id.eq_ignore_ascii_case(id)) {
        return parse_servers(&p.servers.join(","));
    }
    match custom.iter().find(|c| c.name.eq_ignore_ascii_case(id)) {
        Some(c) => parse_servers(&c.servers),
        None => Err(format!("no DNS choice named \"{id}\"")),
    }
}

/// Readable name of an id.
pub fn label(id: &str, pt: bool) -> String {
    if id.eq_ignore_ascii_case(AUTO) {
        return if pt { "Automático" } else { "Automatic" }.into();
    }
    PRESETS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .map_or_else(|| id.to_string(), |p| p.name.to_string())
}

/// Which choice matches the servers in use. `manual` is false when Windows
/// took them from the router.
pub fn current(in_use: &[IpAddr], manual: bool, custom: &[Custom]) -> Option<String> {
    if !manual {
        return Some(AUTO.into());
    }
    let v4 = |l: &[IpAddr]| -> Vec<IpAddr> { l.iter().filter(|i| i.is_ipv4()).copied().collect() };
    let mine = v4(in_use);
    let hit = |id: &str| {
        servers(id, custom).is_ok_and(|s| {
            let s = v4(&s);
            !s.is_empty() && s == mine
        })
    };
    PRESETS
        .iter()
        .map(|p| p.id.to_string())
        .chain(custom.iter().map(|c| c.name.clone()))
        .find(|id| hit(id))
}

/// Arguments for `cmd.exe` that set the servers of one adapter with
/// Windows' own `netsh`. Built only from a number and parsed addresses, so
/// nothing typed by the user or named by a driver reaches the command line.
pub fn command(system32: &str, interface: u32, servers: &[IpAddr]) -> String {
    let netsh = format!("{system32}\\netsh.exe");
    let mut parts = Vec::new();
    for (family, v6) in [("ipv4", false), ("ipv6", true)] {
        let mine: Vec<&IpAddr> = servers.iter().filter(|s| s.is_ipv6() == v6).collect();
        if mine.is_empty() {
            // Also when only the other family was chosen: a leftover server
            // here would answer instead of the chosen ones.
            parts.push(format!(
                "{netsh} interface {family} set dnsservers name={interface} source=dhcp"
            ));
        }
        for (i, s) in mine.iter().enumerate() {
            parts.push(if i == 0 {
                format!(
                    "{netsh} interface {family} set dnsservers name={interface} source=static address={s} register=primary validate=no"
                )
            } else {
                format!(
                    "{netsh} interface {family} add dnsservers name={interface} address={s} index={} validate=no",
                    i + 1
                )
            });
        }
    }
    parts.push(format!("{system32}\\ipconfig.exe /flushdns"));
    format!("/d /c \"{}\"", parts.join(" & "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_two_servers_per_family() {
        for p in PRESETS {
            let s = servers(p.id, &[]).unwrap();
            assert_eq!(s.iter().filter(|i| i.is_ipv4()).count(), 2, "{}", p.id);
            assert_eq!(s.iter().filter(|i| i.is_ipv6()).count(), 2, "{}", p.id);
        }
        assert!(servers("AUTO", &[]).unwrap().is_empty());
        assert!(servers("nope", &[]).is_err());
    }

    #[test]
    fn only_addresses_are_accepted() {
        assert_eq!(parse_servers("1.1.1.1, 1.1.1.1 ::1").unwrap().len(), 2);
        assert!(parse_servers("1.1.1.1 & calc.exe").is_err());
        assert!(parse_servers("dns.example").is_err());
        assert!(parse_servers("0.0.0.0").is_err());
        assert!(parse_servers(" ").is_err());
    }

    #[test]
    fn the_choice_in_use_is_recognised() {
        let custom = [Custom {
            name: "Home".into(),
            servers: "192.168.1.53".into(),
        }];
        let ip = |s: &str| vec![s.parse::<IpAddr>().unwrap()];
        assert_eq!(
            current(&ip("192.168.1.1"), false, &custom).as_deref(),
            Some("auto")
        );
        assert_eq!(
            current(&ip("192.168.1.53"), true, &custom).as_deref(),
            Some("Home")
        );
        assert_eq!(current(&ip("10.0.0.1"), true, &custom), None);
        let cf = parse_servers("1.1.1.1,1.0.0.1").unwrap();
        assert_eq!(current(&cf, true, &custom).as_deref(), Some("cloudflare"));
    }

    #[test]
    fn command_sets_both_families_and_can_undo() {
        let sys = "C:\\Windows\\System32";
        let c = command(sys, 12, &parse_servers("1.1.1.1,1.0.0.1").unwrap());
        assert!(c.contains("ipv4 set dnsservers name=12 source=static address=1.1.1.1"));
        assert!(c.contains("ipv4 add dnsservers name=12 address=1.0.0.1 index=2"));
        assert!(c.contains("ipv6 set dnsservers name=12 source=dhcp"));
        let auto = command(sys, 12, &[]);
        assert_eq!(auto.matches("source=dhcp").count(), 2);
        assert!(!auto.contains("static"));
    }
}
