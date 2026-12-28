//! Network information shown in the Network popup: adapters, addresses and
//! listening ports. Everything here is read from this PC; nothing is sent
//! anywhere. The Win32 calls live in the app; this module holds the data
//! shapes and the conversions that are easy to get wrong.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Ethernet,
    WiFi,
    Loopback,
    Tunnel,
    Other,
}

impl Kind {
    /// From the IANA interface type Windows reports (`IfType`).
    pub fn from_if_type(t: u32) -> Kind {
        match t {
            6 => Kind::Ethernet,
            71 => Kind::WiFi,
            24 => Kind::Loopback,
            131 => Kind::Tunnel,
            _ => Kind::Other,
        }
    }

    pub fn label(self, pt: bool) -> &'static str {
        match (self, pt) {
            (Kind::Ethernet, _) => "Ethernet",
            (Kind::WiFi, _) => "Wi-Fi",
            (Kind::Loopback, _) => "Loopback",
            (Kind::Tunnel, false) => "Tunnel",
            (Kind::Tunnel, true) => "Túnel",
            (Kind::Other, false) => "Other",
            (Kind::Other, true) => "Outro",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub description: String,
    pub kind: Kind,
    pub up: bool,
    pub mac: String,
    /// Address and prefix length.
    pub addresses: Vec<(IpAddr, u8)>,
    pub gateways: Vec<IpAddr>,
    pub dns: Vec<IpAddr>,
    /// Windows' number for the adapter (`netsh` takes it as a name).
    pub index: u32,
    /// The DNS servers were set by hand instead of coming from the router.
    pub manual_dns: bool,
}

impl Adapter {
    /// Adapters worth showing first: connected, with an address, real hardware.
    pub fn rank(&self) -> (bool, bool, Kind) {
        (!self.up, self.addresses.is_empty(), self.kind)
    }

    /// The address to copy when "the IP" is asked for: IPv4 first.
    pub fn main_ip(&self) -> Option<IpAddr> {
        self.addresses
            .iter()
            .map(|(a, _)| *a)
            .find(IpAddr::is_ipv4)
            .or_else(|| self.addresses.first().map(|(a, _)| *a))
    }
}

/// The adapter the internet goes through: connected and with a gateway
/// (virtual ones from Hyper-V, WSL or VPNs usually have none).
pub fn main_adapter(list: &[Adapter]) -> Option<&Adapter> {
    list.iter()
        .find(|a| a.up && !a.gateways.is_empty())
        .or_else(|| {
            list.iter()
                .find(|a| a.up && matches!(a.kind, Kind::Ethernet | Kind::WiFi))
        })
}

/// The `fec0::` addresses Windows lists when an adapter has no DNS server.
pub fn is_placeholder_dns(a: &IpAddr) -> bool {
    matches!(a, IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfec0)
}

/// Addresses people care about: no link-local IPv6 (`fe80::`), no APIPA
/// (`169.254.x.x`).
pub fn is_useful(a: &IpAddr) -> bool {
    match a {
        IpAddr::V4(v4) => !v4.is_link_local(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) != 0xfe80,
    }
}

/// Sorts adapters for display and drops loopback and disconnected virtual
/// ones without any address.
pub fn tidy(mut list: Vec<Adapter>) -> Vec<Adapter> {
    for a in &mut list {
        a.addresses.retain(|(ip, _)| is_useful(ip));
        a.addresses.sort_by_key(|(ip, _)| ip.is_ipv6());
    }
    list.retain(|a| a.kind != Kind::Loopback && (a.up || !a.addresses.is_empty()));
    list.sort_by(|a, b| a.rank().cmp(&b.rank()).then(a.name.cmp(&b.name)));
    list
}

/// `AA-BB-CC-DD-EE-FF`, the way Windows prints it.
pub fn format_mac(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join("-")
}

/// The port in a `MIB_TCPROW`/`MIB_UDPROW` DWORD (network byte order in the
/// low 16 bits).
pub fn port_from_dword(dw: u32) -> u16 {
    u16::from_be((dw & 0xffff) as u16)
}

/// An IPv4 address stored as the DWORD of an `in_addr` (bytes in network
/// order in memory).
pub fn ipv4_from_dword(dw: u32) -> Ipv4Addr {
    Ipv4Addr::from(dw.to_ne_bytes())
}

pub fn ipv6_from_bytes(b: [u8; 16]) -> Ipv6Addr {
    Ipv6Addr::from(b)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Proto {
    Tcp,
    Udp,
}

impl Proto {
    pub fn label(self) -> &'static str {
        match self {
            Proto::Tcp => "TCP",
            Proto::Udp => "UDP",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener {
    pub proto: Proto,
    pub addr: IpAddr,
    pub port: u16,
    pub pid: u32,
    /// Executable name, when Windows tells us.
    pub process: String,
}

impl Listener {
    /// Reachable from other machines (not only from this PC).
    pub fn is_public(&self) -> bool {
        !self.addr.is_loopback()
    }

    /// `0.0.0.0:80`, `[::]:443`.
    pub fn endpoint(&self) -> String {
        match self.addr {
            IpAddr::V4(a) => format!("{a}:{}", self.port),
            IpAddr::V6(a) => format!("[{a}]:{}", self.port),
        }
    }

    /// A link a browser can open for a TCP port on this PC.
    pub fn local_url(&self) -> Option<String> {
        (self.proto == Proto::Tcp).then(|| format!("http://localhost:{}", self.port))
    }
}

/// Why a host, a port or a page did not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// The name does not exist, or the DNS server is silent.
    NoName,
    /// Someone is there and said no: the port is closed.
    Refused,
    TimedOut,
    Unreachable,
    Certificate,
    /// A page answered with an error.
    Status(u32),
    Other(String),
}

impl Fault {
    pub fn text(&self, pt: bool) -> String {
        let (en, p) = match self {
            Fault::NoName => ("the name was not found", "o nome não foi encontrado"),
            Fault::Refused => ("closed (refused)", "fechada (recusou)"),
            Fault::TimedOut => ("no answer", "sem resposta"),
            Fault::Unreachable => ("no way to get there", "sem caminho até lá"),
            Fault::Certificate => ("the certificate is not valid", "o certificado não é válido"),
            Fault::Status(s) => {
                return format!(
                    "{} {s}",
                    if pt {
                        "a página deu erro"
                    } else {
                        "page error"
                    }
                );
            }
            Fault::Other(e) => return e.clone(),
        };
        if pt { p } else { en }.to_string()
    }
}

/// Why something could not be fetched for the app itself (a new version, the
/// public address).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The server was not reached.
    Way(Fault),
    /// It answered with something else than the file.
    Status(u32),
    TooBig,
}

impl FetchError {
    pub fn text(&self, pt: bool) -> String {
        let (en, p) = match self {
            FetchError::Way(Fault::NoName) => (
                "no internet, or the server's name was not found",
                "sem internet, ou o nome do servidor não foi encontrado",
            ),
            FetchError::Way(Fault::TimedOut) => {
                ("the server did not answer", "o servidor não respondeu")
            }
            FetchError::Way(Fault::Refused | Fault::Unreachable) => (
                "the server could not be reached",
                "não foi possível chegar ao servidor",
            ),
            FetchError::Way(Fault::Certificate) => (
                "the connection is not safe: the certificate is not valid",
                "a conexão não é segura: o certificado não é válido",
            ),
            FetchError::Way(f) => return f.text(pt),
            FetchError::Status(s @ (403 | 429)) => {
                return if pt {
                    format!("o servidor recusou por enquanto ({s}); tente mais tarde")
                } else {
                    format!("the server refused for now ({s}); try later")
                };
            }
            FetchError::Status(s) => {
                return if pt {
                    format!("o servidor respondeu com erro ({s})")
                } else {
                    format!("the server answered with an error ({s})")
                };
            }
            FetchError::TooBig => (
                "the download is larger than expected",
                "o download é maior que o esperado",
            ),
        };
        if pt { p } else { en }.to_string()
    }
}

/// What usually listens on a port, for the ports people meet at work.
pub fn service(port: u16) -> Option<&'static str> {
    const KNOWN: &[(u16, &str)] = &[
        (20, "FTP"),
        (21, "FTP"),
        (22, "SSH"),
        (23, "Telnet"),
        (25, "SMTP"),
        (53, "DNS"),
        (67, "DHCP"),
        (68, "DHCP"),
        (69, "TFTP"),
        (80, "HTTP"),
        (88, "Kerberos"),
        (110, "POP3"),
        (123, "NTP"),
        (135, "RPC"),
        (137, "NetBIOS"),
        (138, "NetBIOS"),
        (139, "NetBIOS"),
        (143, "IMAP"),
        (161, "SNMP"),
        (162, "SNMP trap"),
        (179, "BGP"),
        (389, "LDAP"),
        (443, "HTTPS"),
        (445, "SMB"),
        (465, "SMTPS"),
        (500, "IKE"),
        (514, "Syslog"),
        (587, "SMTP"),
        (636, "LDAPS"),
        (830, "NETCONF"),
        (853, "DNS over TLS"),
        (993, "IMAPS"),
        (995, "POP3S"),
        (1194, "OpenVPN"),
        (1433, "SQL Server"),
        (1521, "Oracle"),
        (1723, "PPTP"),
        (1812, "RADIUS"),
        (1813, "RADIUS"),
        (1883, "MQTT"),
        (1900, "SSDP"),
        (2049, "NFS"),
        (3000, "Grafana"),
        (3306, "MySQL"),
        (3389, "RDP"),
        (4500, "IPsec NAT-T"),
        (5060, "SIP"),
        (5201, "iperf3"),
        (5353, "mDNS"),
        (5355, "LLMNR"),
        (5432, "PostgreSQL"),
        (5900, "VNC"),
        (5985, "WinRM"),
        (6379, "Redis"),
        (8080, "HTTP"),
        (8291, "WinBox"),
        (8443, "HTTPS"),
        (8728, "RouterOS API"),
        (9090, "Prometheus"),
        (9200, "Elasticsearch"),
        (10_050, "Zabbix agent"),
        (10_051, "Zabbix"),
        (27_017, "MongoDB"),
        (51_820, "WireGuard"),
    ];
    KNOWN
        .binary_search_by_key(&port, |(p, _)| *p)
        .ok()
        .map(|i| KNOWN[i].1)
}

/// Sorted by port, then protocol; the same port on IPv4 and IPv6 for the
/// same process is kept once per address family.
pub fn tidy_listeners(mut list: Vec<Listener>) -> Vec<Listener> {
    list.sort_by(|a, b| {
        (a.port, a.proto, a.addr.is_ipv6(), a.pid).cmp(&(b.port, b.proto, b.addr.is_ipv6(), b.pid))
    });
    list.dedup_by(|a, b| {
        a.port == b.port && a.proto == b.proto && a.pid == b.pid && a.addr == b.addr
    });
    list
}

/// Case-insensitive filter on port, process, address and protocol.
pub fn matches(l: &Listener, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    q.split_whitespace().all(|w| {
        l.port.to_string().starts_with(w)
            || l.process.to_lowercase().contains(w)
            || l.endpoint().to_lowercase().contains(w)
            || l.proto.label().to_lowercase() == w
            || l.pid.to_string() == w
    })
}

/// A speed as people buy it: "12.4" and "Mb/s".
pub fn speed(bytes_per_second: f32) -> (String, &'static str) {
    let bits = bytes_per_second.max(0.0) * 8.0;
    let (v, unit) = match bits {
        b if b < 1e6 => (b / 1e3, "kb/s"),
        b if b < 1e9 => (b / 1e6, "Mb/s"),
        b => (b / 1e9, "Gb/s"),
    };
    let text = if unit == "kb/s" || v >= 100.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    (text, unit)
}

/// Turns the byte counters of an adapter into a speed.
#[derive(Debug, Clone, Default)]
pub struct Meter {
    last: Option<(u32, u64, u64)>,
}

impl Meter {
    /// Bytes a second (in, out) since the last look. The first look, another
    /// adapter and a counter that started again say nothing.
    pub fn add(&mut self, adapter: u32, got: u64, sent: u64, secs: f32) -> Option<(f32, f32)> {
        let last = self.last.replace((adapter, got, sent));
        let (a, g, s) = last?;
        if a != adapter || got < g || sent < s || secs <= 0.0 {
            return None;
        }
        Some(((got - g) as f32 / secs, (sent - s) as f32 / secs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener(proto: Proto, addr: &str, port: u16, process: &str) -> Listener {
        Listener {
            proto,
            addr: addr.parse().unwrap(),
            port,
            pid: 42,
            process: process.into(),
        }
    }

    #[test]
    fn placeholder_dns_servers_are_known() {
        assert!(is_placeholder_dns(&"fec0:0:0:ffff::1".parse().unwrap()));
        assert!(!is_placeholder_dns(&"fe80::1".parse().unwrap()));
        assert!(!is_placeholder_dns(&"192.168.1.1".parse().unwrap()));
    }

    #[test]
    fn ports_and_addresses_come_from_network_order() {
        // Port 80 as Windows stores it: 0x0050 in network order = bytes 00 50.
        let dw = u32::from(u16::from_ne_bytes([0x00, 0x50]));
        assert_eq!(port_from_dword(dw), 80);
        let dw = u32::from_ne_bytes([192, 168, 1, 20]);
        assert_eq!(ipv4_from_dword(dw), Ipv4Addr::new(192, 168, 1, 20));
    }

    #[test]
    fn known_ports_have_a_name() {
        // Binary search: every entry must be found, so the list is in order.
        for (p, n) in [
            (20, "FTP"),
            (22, "SSH"),
            (443, "HTTPS"),
            (1521, "Oracle"),
            (5985, "WinRM"),
            (51_820, "WireGuard"),
        ] {
            assert_eq!(service(p), Some(n));
        }
        assert_eq!((1..=65_535).filter(|p| service(*p).is_some()).count(), 64);
        assert_eq!(service(1), None);
        assert_eq!(Fault::Status(503).text(false), "page error 503");
        assert!(FetchError::Status(403).text(true).contains("recusou"));
        assert!(
            FetchError::Way(Fault::NoName)
                .text(true)
                .starts_with("sem internet")
        );
    }

    #[test]
    fn mac_is_printed_like_windows() {
        assert_eq!(
            format_mac(&[0, 0x1a, 0x2b, 0xff, 9, 10]),
            "00-1A-2B-FF-09-0A"
        );
        assert_eq!(format_mac(&[]), "");
    }

    #[test]
    fn link_local_addresses_are_hidden() {
        assert!(!is_useful(&"fe80::1".parse().unwrap()));
        assert!(!is_useful(&"169.254.3.4".parse().unwrap()));
        assert!(is_useful(&"192.168.0.2".parse().unwrap()));
        assert!(is_useful(&"2001:db8::1".parse().unwrap()));
    }

    #[test]
    fn adapters_are_sorted_connected_first() {
        let a = |name: &str, up: bool, kind: Kind, ip: Option<&str>| Adapter {
            name: name.into(),
            description: String::new(),
            kind,
            up,
            mac: String::new(),
            addresses: ip
                .map(|i| vec![(i.parse().unwrap(), 24)])
                .unwrap_or_default(),
            gateways: vec![],
            dns: vec![],
            index: 0,
            manual_dns: false,
        };
        let out = tidy(vec![
            a("Bluetooth", false, Kind::Other, None),
            a("Loopback", true, Kind::Loopback, Some("127.0.0.1")),
            a("Wi-Fi", true, Kind::WiFi, Some("192.168.1.5")),
            a("Ethernet", true, Kind::Ethernet, Some("10.0.0.2")),
            a("VPN", false, Kind::Tunnel, Some("fe80::2")),
        ]);
        let names: Vec<&str> = out.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Ethernet", "Wi-Fi"]);
        assert_eq!(out[1].main_ip(), Some("192.168.1.5".parse().unwrap()));
    }

    #[test]
    fn listeners_sort_dedupe_and_filter() {
        let list = tidy_listeners(vec![
            listener(Proto::Tcp, "0.0.0.0", 8080, "node.exe"),
            listener(Proto::Udp, "0.0.0.0", 53, "dns.exe"),
            listener(Proto::Tcp, "0.0.0.0", 8080, "node.exe"),
            listener(Proto::Tcp, "::", 8080, "node.exe"),
            listener(Proto::Tcp, "127.0.0.1", 135, "svchost.exe"),
        ]);
        let ports: Vec<u16> = list.iter().map(|l| l.port).collect();
        assert_eq!(ports, [53, 135, 8080, 8080]);
        assert_eq!(list[3].endpoint(), "[::]:8080");
        assert!(!list[1].is_public());
        assert_eq!(
            list[2].local_url().as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(list[0].local_url(), None);
        assert!(matches(&list[2], "node"));
        assert!(matches(&list[2], "80"));
        assert!(matches(&list[2], "tcp node"));
        assert!(!matches(&list[2], "udp"));
        assert!(matches(&list[0], ""));
    }

    #[test]
    fn speeds_read_like_a_contract() {
        let t = |b| {
            let (v, u) = speed(b);
            format!("{v} {u}")
        };
        assert_eq!(t(0.0), "0 kb/s");
        assert_eq!(t(1_500.0), "12 kb/s");
        assert_eq!(t(1_550_000.0), "12.4 Mb/s");
        assert_eq!(t(37_500_000.0), "300 Mb/s");
        assert_eq!(t(150_000_000.0), "1.2 Gb/s");
    }

    #[test]
    fn a_meter_needs_two_looks_at_the_same_adapter() {
        let mut m = Meter::default();
        assert_eq!(m.add(3, 1000, 10, 1.0), None);
        assert_eq!(m.add(3, 3000, 30, 2.0), Some((1000.0, 10.0)));
        assert_eq!(m.add(7, 9000, 90, 1.0), None);
        assert_eq!(m.add(7, 100, 90, 1.0), None); // the counter started again
        assert_eq!(m.add(7, 200, 90, 1.0), Some((100.0, 0.0)));
    }
}
