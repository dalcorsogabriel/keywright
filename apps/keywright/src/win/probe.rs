//! The packets behind the network tools: ping with a chosen distance (ICMP
//! through IP Helper, which needs no administrator), a port, a web page, a
//! question to a DNS server. Every call blocks, so it runs on a thread, and
//! only when the user asks for it (D-048).

use std::hash::{BuildHasher as _, Hasher as _};
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::time::{Duration, Instant};

use keywright_core::dnsq::{self, Reply};
use keywright_core::net::Fault;
use keywright_core::watch::Online;
use windows::Win32::Globalization::IdnToAscii;
use windows::Win32::NetworkManagement::Dns::{
    DNS_QUERY_STANDARD, DNS_RECORDW, DNS_TYPE, DNS_TYPE_PTR, DNS_TYPE_TEXT, DnsFree,
    DnsFreeRecordList, DnsQuery_W,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetNetworkConnectivityHint, ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH, IP_OPTION_INFORMATION,
    Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};
use windows::Win32::Networking::WinSock::{
    AF_INET6, IN6_ADDR, IN6_ADDR_0, NL_NETWORK_CONNECTIVITY_HINT,
    NetworkConnectivityLevelHintLocalAccess, NetworkConnectivityLevelHintNone, SOCKADDR_IN6,
};
use windows::core::PCWSTR;

use super::{http, wide};

const DATA: &[u8] = b"keywright";
/// The packet reached the host.
const OK: u32 = 0;
/// A router on the way returned it: too many hops (transit, reassembly).
const EXPIRED: [u32; 2] = [11013, 11014];

/// Who answered a probe, how fast, and whether it was the host itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Echo {
    pub from: Option<IpAddr>,
    pub ms: Option<u32>,
    pub host: bool,
}

const SILENCE: Echo = Echo {
    from: None,
    ms: None,
    host: false,
};

/// One echo request that may travel `ttl` steps.
pub fn echo(to: IpAddr, ttl: u8, timeout_ms: u32) -> Echo {
    if test::on() {
        return test::echo(to, ttl);
    }
    match to {
        IpAddr::V4(v4) => echo4(v4, ttl, timeout_ms),
        IpAddr::V6(v6) => echo6(v6, ttl, timeout_ms),
    }
}

fn hops(ttl: u8) -> IP_OPTION_INFORMATION {
    IP_OPTION_INFORMATION {
        Ttl: ttl,
        ..Default::default()
    }
}

fn answer(status: u32, from: IpAddr, ms: u32) -> Echo {
    if status == OK {
        Echo {
            from: Some(from),
            ms: Some(ms),
            host: true,
        }
    } else if EXPIRED.contains(&status) {
        Echo {
            from: Some(from),
            ms: Some(ms),
            host: false,
        }
    } else {
        SILENCE
    }
}

fn echo4(to: Ipv4Addr, ttl: u8, timeout_ms: u32) -> Echo {
    // Room for the reply, our data and an ICMP error, 8-byte aligned.
    let mut buf = [0u64; 32];
    let options = hops(ttl);
    // SAFETY: the handle is closed below; the buffers and options outlive
    // the call and their sizes are passed; a reply is read only when one was
    // counted, and the buffer is larger and more aligned than it.
    unsafe {
        let Ok(h) = IcmpCreateFile() else {
            return SILENCE;
        };
        let n = IcmpSendEcho(
            h,
            u32::from_ne_bytes(to.octets()),
            DATA.as_ptr().cast(),
            DATA.len() as u16,
            Some(&options),
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            timeout_ms,
        );
        let _ = IcmpCloseHandle(h);
        if n == 0 {
            return SILENCE;
        }
        let r = &*(buf.as_ptr().cast::<ICMP_ECHO_REPLY>());
        answer(
            r.Status,
            Ipv4Addr::from(r.Address.to_ne_bytes()).into(),
            r.RoundTripTime,
        )
    }
}

fn echo6(to: Ipv6Addr, ttl: u8, timeout_ms: u32) -> Echo {
    let mut buf = [0u64; 32];
    let options = hops(ttl);
    let address = |a: Ipv6Addr| SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        sin6_addr: IN6_ADDR {
            u: IN6_ADDR_0 { Byte: a.octets() },
        },
        ..Default::default()
    };
    // "::" lets Windows choose the source address.
    let (from, to) = (address(Ipv6Addr::UNSPECIFIED), address(to));
    // SAFETY: as in `echo4`; both socket addresses outlive the call, and
    // without an event it returns only when the reply is in the buffer.
    unsafe {
        let Ok(h) = Icmp6CreateFile() else {
            return SILENCE;
        };
        let n = Icmp6SendEcho2(
            h,
            None,
            None,
            None,
            &from,
            &to,
            DATA.as_ptr().cast(),
            DATA.len() as u16,
            Some(&options),
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            timeout_ms,
        );
        let _ = IcmpCloseHandle(h);
        if n == 0 {
            return SILENCE;
        }
        let r = &*(buf.as_ptr().cast::<ICMPV6_ECHO_REPLY_LH>());
        let words = { r.Address.sin6_addr }; // packed: copy it out
        let ip = Ipv6Addr::from(words.map(u16::from_be));
        answer(r.Status, ip.into(), r.RoundTripTime)
    }
}

/// Milliseconds to open a connection.
pub fn port(ip: IpAddr, port: u16, timeout: Duration) -> Result<u32, Fault> {
    if test::on() {
        return test::port(ip, port);
    }
    let started = Instant::now();
    match TcpStream::connect_timeout(&SocketAddr::new(ip, port), timeout) {
        Ok(_) => Ok(started.elapsed().as_millis() as u32),
        Err(e) => Err(fault(&e)),
    }
}

fn fault(e: &std::io::Error) -> Fault {
    match e.kind() {
        ErrorKind::ConnectionRefused => Fault::Refused,
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Fault::TimedOut,
        ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => Fault::Unreachable,
        _ => Fault::Other(e.to_string()),
    }
}

/// Every address of a name, IPv4 first. An address is its own answer.
pub fn resolve(host: &str) -> Result<Vec<IpAddr>, Fault> {
    if let Ok(ip) = host.parse() {
        return Ok(vec![ip]);
    }
    if test::on() {
        return test::resolve(host);
    }
    super::diag::resolve(host)
        .ok()
        .filter(|l| !l.is_empty())
        .ok_or(Fault::NoName)
}

/// Milliseconds until a page answers. "Sign in first" (401, 403) is an
/// answer too: the server is there.
pub fn page(url: &str) -> Result<u32, Fault> {
    let started = Instant::now();
    match http::status(url)? {
        s @ (404 | 410 | 500..) => Err(Fault::Status(s)),
        _ => Ok(started.elapsed().as_millis() as u32),
    }
}

/// What Windows knows about the connection. Asks nobody.
pub fn online() -> Online {
    if test::on() {
        return Online::Yes;
    }
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: fills the struct it is given.
    let r = unsafe { GetNetworkConnectivityHint(&mut hint) };
    let level = hint.ConnectivityLevel;
    if r.is_err() {
        Online::Yes // unknown: better to say something than nothing
    } else if level == NetworkConnectivityLevelHintNone {
        Online::No
    } else if level == NetworkConnectivityLevelHintLocalAccess {
        Online::Local
    } else {
        Online::Yes
    }
}

// --- DNS -------------------------------------------------------------------

/// "münchen.example" as it travels: "xn--mnchen-3ya.example".
pub fn ascii(name: &str) -> String {
    if name.is_ascii() {
        return name.to_string();
    }
    let from: Vec<u16> = name.encode_utf16().collect();
    let mut to = [0u16; 256];
    // SAFETY: both buffers are passed with their lengths.
    let n = unsafe { IdnToAscii(0, &from, Some(&mut to)) };
    usize::try_from(n)
        .ok()
        .filter(|n| *n > 0)
        .and_then(|n| String::from_utf16(&to[..n]).ok())
        .unwrap_or_else(|| name.to_string())
}

/// Asks `server` directly, without Windows' cache: over UDP, and over TCP
/// when the answer does not fit. Returns the milliseconds of the last round.
pub fn ask(server: IpAddr, name: &str, kind: dnsq::Kind) -> Result<(Reply, u32), Fault> {
    if test::on() {
        return test::ask(name, kind);
    }
    // Seeded by the system for every map: a number nobody can guess.
    let id = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish() as u16;
    let question = dnsq::query(id, &ascii(name), kind).map_err(Fault::Other)?;
    let to = SocketAddr::new(server, 53);
    let io = |e: std::io::Error| fault(&e);

    let any: IpAddr = if server.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = UdpSocket::bind(SocketAddr::new(any, 0)).map_err(io)?;
    socket.connect(to).map_err(io)?;
    let mut buf = [0u8; 4096];
    let mut last = Fault::TimedOut;
    for wait in [1200, 2500] {
        let started = Instant::now();
        socket.send(&question).map_err(io)?;
        let until = started + Duration::from_millis(wait);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            socket.set_read_timeout(Some(left)).map_err(io)?;
            match socket.recv(&mut buf) {
                Ok(n) => match dnsq::parse(&buf[..n], id) {
                    Ok(r) if r.cut => return ask_tcp(to, &question, id),
                    Ok(r) => return Ok((r, started.elapsed().as_millis() as u32)),
                    Err(e) => last = Fault::Other(e),
                },
                Err(e) => {
                    last = fault(&e);
                    // "Nobody listens there": Windows reports it at once.
                    if matches!(e.kind(), ErrorKind::ConnectionReset) {
                        return Err(Fault::Refused);
                    }
                    break;
                }
            }
        }
    }
    Err(last)
}

fn ask_tcp(to: SocketAddr, question: &[u8], id: u16) -> Result<(Reply, u32), Fault> {
    let limit = Duration::from_secs(4);
    let io = |e: std::io::Error| fault(&e);
    let started = Instant::now();
    let mut s = TcpStream::connect_timeout(&to, limit).map_err(io)?;
    s.set_read_timeout(Some(limit)).map_err(io)?;
    s.set_write_timeout(Some(limit)).map_err(io)?;
    let mut message = (question.len() as u16).to_be_bytes().to_vec();
    message.extend_from_slice(question);
    s.write_all(&message).map_err(io)?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len).map_err(io)?;
    let mut body = vec![0u8; usize::from(u16::from_be_bytes(len))];
    s.read_exact(&mut body).map_err(io)?;
    let r = dnsq::parse(&body, id).map_err(Fault::Other)?;
    Ok((r, started.elapsed().as_millis() as u32))
}

/// One question through Windows, so its own rules (VPN, encrypted DNS) hold.
fn system_query(name: &str, kind: DNS_TYPE) -> Option<String> {
    let name = wide(name);
    let mut records = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name; the list is walked while it is alive
    // and freed as documented; a record's data matches its type.
    unsafe {
        let _ = DnsQuery_W(
            PCWSTR(name.as_ptr()),
            kind,
            DNS_QUERY_STANDARD,
            None,
            &mut records,
            None,
        );
        let mut found = None;
        let mut p = records.cast_const().cast::<DNS_RECORDW>();
        while !p.is_null() && found.is_none() {
            let r = &*p;
            if r.wType == kind.0 {
                let text = if kind == DNS_TYPE_PTR {
                    r.Data.PTR.pNameHost
                } else if r.Data.TXT.dwStringCount > 0 {
                    r.Data.TXT.pStringArray[0]
                } else {
                    windows::core::PWSTR::null()
                };
                if !text.is_null() {
                    found = text.to_string().ok();
                }
            }
            p = r.pNext;
        }
        if !records.is_null() {
            DnsFree(Some(records.cast_const().cast()), DnsFreeRecordList);
        }
        found
    }
}

/// The name of an address, empty when it has none.
pub fn name_of(ip: IpAddr) -> String {
    if test::on() {
        return test::name_of(ip);
    }
    system_query(&dnsq::reverse(&ip), DNS_TYPE_PTR)
        .map(|n| n.trim_end_matches('.').to_string())
        .unwrap_or_default()
}

/// "AS64500 EXAMPLE - Example, IT": whose network a public address is in.
pub fn owner_of(ip: IpAddr) -> String {
    use keywright_core::route;
    if test::on() {
        return test::owner_of(ip);
    }
    let Some(number) = route::owner_query(&ip)
        .and_then(|q| system_query(&q, DNS_TYPE_TEXT))
        .and_then(|a| route::owner_number(&a))
    else {
        return String::new();
    };
    let name = system_query(&format!("AS{number}.asn.cymru.com"), DNS_TYPE_TEXT)
        .and_then(|a| route::owner_name(&a))
        .unwrap_or_default();
    format!("AS{number} {name}").trim_end().to_string()
}

/// The automatic tests run on a made-up network.
pub fn made_up() -> bool {
    test::on()
}

/// A made-up network for the automatic tests: build machines cannot ping.
/// Only with KEYWRIGHT_TEST_NET in the environment; addresses and names are
/// the ones reserved for documentation.
mod test {
    use super::*;
    use keywright_core::dnsq::{Kind, Record};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU32, Ordering};

    pub fn on() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("KEYWRIGHT_TEST_NET").is_some())
    }

    /// (address, name, network, delay, one in how many probes gets lost)
    const WAY: [(&str, &str, &str, u32, u32); 8] = [
        ("192.168.1.1", "router.home.arpa", "", 1, 0),
        ("100.64.0.1", "", "", 7, 0),
        (
            "203.0.113.1",
            "edge1.isp.example",
            "AS64500 ISP-EXAMPLE",
            9,
            3,
        ),
        (
            "203.0.113.42",
            "core2.isp.example",
            "AS64500 ISP-EXAMPLE",
            11,
            0,
        ),
        ("", "", "", 0, 1),
        (
            "198.51.100.9",
            "peer.transit.example",
            "AS64501 TRANSIT-EXAMPLE",
            14,
            6,
        ),
        (
            "198.51.100.77",
            "dc1.host.example",
            "AS64502 HOST-EXAMPLE",
            31,
            6,
        ),
        (
            "192.0.2.80",
            "www.example.com",
            "AS64502 HOST-EXAMPLE",
            32,
            0,
        ),
    ];

    pub fn echo(to: IpAddr, ttl: u8) -> Echo {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let at = usize::from(ttl).min(WAY.len()) - 1;
        let (ip, _, _, delay, lost) = WAY[at];
        let host = at + 1 == WAY.len();
        // Another server than the one of the route loses some.
        let lost = if host && to != address(ip) { 6 } else { lost };
        let swing = (n * 7919 % 100) / 20;
        std::thread::sleep(Duration::from_millis(u64::from(delay)));
        // Mixed up, or the losses fall in step with a route and a ping that
        // run at the same time.
        let dice = n.wrapping_mul(0x9E37_79B9) >> 16;
        if ip.is_empty() || (lost > 0 && dice.is_multiple_of(lost)) {
            return SILENCE;
        }
        Echo {
            from: Some(if host { to } else { address(ip) }),
            ms: Some(delay + swing),
            host,
        }
    }

    fn address(ip: &str) -> IpAddr {
        ip.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
    }

    pub fn port(_: IpAddr, port: u16) -> Result<u32, Fault> {
        std::thread::sleep(Duration::from_millis(30));
        match port {
            22 | 80 | 443 => Ok(31),
            25 => Err(Fault::Refused),
            _ => Err(Fault::TimedOut),
        }
    }

    pub fn resolve(host: &str) -> Result<Vec<IpAddr>, Fault> {
        match host {
            "nas.home.arpa" => Ok(vec![address("192.168.1.20")]),
            h if h.ends_with("example.com") => Ok(vec![address("192.0.2.80")]),
            _ => Err(Fault::NoName),
        }
    }

    pub fn name_of(ip: IpAddr) -> String {
        find(ip).map_or(String::new(), |w| w.1.to_string())
    }

    pub fn owner_of(ip: IpAddr) -> String {
        find(ip).map_or(String::new(), |w| w.2.to_string())
    }

    fn find(ip: IpAddr) -> Option<&'static (&'static str, &'static str, &'static str, u32, u32)> {
        WAY.iter().find(|w| w.0 == ip.to_string())
    }

    pub fn ask(name: &str, kind: Kind) -> Result<(Reply, u32), Fault> {
        let data: &[&str] = match kind {
            Kind::A => &["192.0.2.80", "192.0.2.81"],
            Kind::Aaaa => &["2001:db8::80"],
            Kind::Mx => &["10 mx1.example.com", "20 mx2.example.com"],
            Kind::Ns => &["ns1.example.com", "ns2.example.com"],
            Kind::Txt => &["v=spf1 include:_spf.example.com -all"],
            Kind::Ptr => &["www.example.com"],
            _ => &[],
        };
        let answers = data
            .iter()
            .map(|d| Record {
                name: name.to_string(),
                kind: kind.label().to_string(),
                ttl: 3600,
                data: (*d).to_string(),
            })
            .collect();
        Ok((
            Reply {
                answers,
                verified: true,
                ..Reply::default()
            },
            12,
        ))
    }
}
