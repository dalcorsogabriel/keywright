//! Measurements behind "is it the internet or is it me?" and the palette's
//! network tools. Everything here talks to the network, so it only runs when
//! the user asks (D-038), and it blocks: call it from a thread.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use keywright_core::diag::{Pings, Probe, Web};
use keywright_core::net::{Kind, main_adapter};
use windows::Win32::NetworkManagement::Dns::{
    DNS_QUERY_BYPASS_CACHE, DNS_TYPE_A, DnsFree, DnsFreeRecordList, DnsQuery_W,
};
use windows::Win32::NetworkManagement::IpHelper::{
    ICMP_ECHO_REPLY, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};
use windows::Win32::NetworkManagement::WiFi::{
    WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    wlan_interface_state_connected, wlan_intf_opcode_rssi,
};
use windows::core::PCWSTR;

use super::{http, net, wide};

/// A resolver that answers ping and port 443 all over the world.
const SERVER: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
/// Microsoft's own page for "is there internet?", the one Windows uses.
const PAGE_HOST: &str = "www.msftconnecttest.com";
const PAGE: &str = "http://www.msftconnecttest.com/connecttest.txt";
const PAGE_TEXT: &[u8] = b"Microsoft Connect Test";

/// Round trip of one ping in milliseconds.
pub fn ping(to: Ipv4Addr, timeout_ms: u32) -> Option<u32> {
    const DATA: &[u8] = b"keywright";
    // Room for the reply, our data and an ICMP error, 8-byte aligned.
    let mut buf = [0u64; 32];
    // SAFETY: the handle is closed below; both buffers outlive the call and
    // their sizes are passed; a reply is read only when one was counted.
    unsafe {
        let h = IcmpCreateFile().ok()?;
        let n = IcmpSendEcho(
            h,
            u32::from_ne_bytes(to.octets()),
            DATA.as_ptr().cast(),
            DATA.len() as u16,
            None,
            buf.as_mut_ptr().cast(),
            std::mem::size_of_val(&buf) as u32,
            timeout_ms,
        );
        let _ = IcmpCloseHandle(h);
        if n == 0 {
            return None;
        }
        let r = &*(buf.as_ptr().cast::<ICMP_ECHO_REPLY>());
        (r.Status == 0).then_some(r.RoundTripTime)
    }
}

pub fn pings(to: Ipv4Addr, count: u32) -> Pings {
    let times: Vec<Option<u32>> = (0..count)
        .map(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(120));
            }
            ping(to, 1500)
        })
        .collect();
    Pings::from_times(&times)
}

/// Milliseconds a real name lookup takes (Windows' cache is skipped).
fn dns_time(name: &str) -> Option<u32> {
    let name = wide(name);
    let started = Instant::now();
    let mut records = std::ptr::null_mut();
    // SAFETY: a NUL-terminated name; the records are freed as documented.
    unsafe {
        let r = DnsQuery_W(
            PCWSTR(name.as_ptr()),
            DNS_TYPE_A,
            DNS_QUERY_BYPASS_CACHE,
            None,
            &mut records,
            None,
        );
        if !records.is_null() {
            DnsFree(Some(records.cast_const().cast()), DnsFreeRecordList);
        }
        r.is_ok().then(|| started.elapsed().as_millis() as u32)
    }
}

/// Wi-Fi signal in percent. Reads only the strength: asking for the network
/// itself would make Windows 11 request the location permission.
fn wifi_signal() -> Option<u8> {
    let mut version = 0u32;
    let mut h = Default::default();
    // SAFETY: the client handle and both allocations are released on every
    // path; the interface array is read within its count.
    unsafe {
        if WlanOpenHandle(2, None, &mut version, &mut h) != 0 {
            return None;
        }
        let mut best: Option<u8> = None;
        let mut list = std::ptr::null_mut();
        if WlanEnumInterfaces(h, None, &mut list) == 0 && !list.is_null() {
            let l = &*list;
            let items =
                std::slice::from_raw_parts(l.InterfaceInfo.as_ptr(), l.dwNumberOfItems as usize);
            for i in items
                .iter()
                .filter(|i| i.isState == wlan_interface_state_connected)
            {
                let mut size = 0u32;
                let mut data = std::ptr::null_mut();
                let r = WlanQueryInterface(
                    h,
                    &i.InterfaceGuid,
                    wlan_intf_opcode_rssi,
                    None,
                    &mut size,
                    &mut data,
                    None,
                );
                if r == 0 && !data.is_null() {
                    if size as usize >= std::mem::size_of::<i32>() {
                        // Windows' own scale: -100 dBm is 0 %, -50 dBm 100 %.
                        let dbm = data.cast::<i32>().read_unaligned();
                        let pct = (2 * (dbm + 100)).clamp(0, 100) as u8;
                        best = best.max(Some(pct));
                    }
                    WlanFreeMemory(data);
                }
            }
            WlanFreeMemory(list.cast_const().cast());
        }
        WlanCloseHandle(h, None);
        best
    }
}

/// Whether plain web pages arrive, or something answers in their place.
fn web() -> Web {
    match http::request(PAGE, "text/plain", 256 * 1024, false) {
        Ok((200, body)) if body.starts_with(PAGE_TEXT) => Web::Ok,
        Ok((s, _)) if s < 500 => Web::Portal,
        _ => Web::Failed,
    }
}

/// Runs `f` on its own thread and stops waiting after `limit` (a name
/// lookup without a server can take a quarter of a minute).
fn within<T: Send + 'static>(
    limit: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> impl FnOnce() -> Option<T> {
    let (tx, rx) = mpsc::channel();
    let started = Instant::now();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    move || {
        rx.recv_timeout(limit.saturating_sub(started.elapsed()))
            .ok()
    }
}

/// Measures every link at the same time; takes at most about 8 seconds.
pub fn probe() -> Probe {
    let list = net::adapters();
    let Some(a) = main_adapter(&list) else {
        return Probe::default();
    };
    let gateway = a.gateways.iter().find_map(|g| match g {
        IpAddr::V4(v4) => Some(*v4),
        IpAddr::V6(_) => None,
    });
    let limit = Duration::from_secs(8);
    let router = gateway.map(|g| within(limit, move || pings(g, 4)));
    let internet = within(limit, || pings(SERVER, 4));
    let tcp = within(limit, || {
        TcpStream::connect_timeout(&SocketAddr::from((SERVER, 443)), Duration::from_secs(4)).is_ok()
    });
    let dns = within(limit, || dns_time(PAGE_HOST));
    let page = within(limit, web);
    Probe {
        adapter: Some((a.kind, a.name.clone())),
        has_address: a.addresses.iter().any(|(ip, _)| match ip {
            IpAddr::V4(v4) => !v4.is_link_local(),
            IpAddr::V6(_) => true,
        }),
        signal: (a.kind == Kind::WiFi).then(wifi_signal).flatten(),
        router: router.map(|r| r().unwrap_or_default()),
        internet: internet().unwrap_or_default(),
        internet_tcp: tcp().unwrap_or_default(),
        dns_ms: dns().flatten(),
        web: page().unwrap_or_default(),
    }
}

/// Every address a name has, IPv4 first.
pub fn resolve(host: &str) -> Result<Vec<IpAddr>, String> {
    let host = host.to_string();
    let found = within(Duration::from_secs(10), move || {
        (host.as_str(), 0u16)
            .to_socket_addrs()
            .map(|a| a.map(|s| s.ip()).collect::<Vec<IpAddr>>())
    })()
    .ok_or("no answer from the DNS server")?;
    let mut out: Vec<IpAddr> = Vec::new();
    for ip in found.map_err(|_| "this name does not exist or the DNS does not answer")? {
        if !out.contains(&ip) {
            out.push(ip);
        }
    }
    out.sort_by_key(IpAddr::is_ipv6);
    Ok(out)
}

/// Milliseconds to connect to a port, or why it did not work.
pub fn connect(host: &str, port: u16) -> Result<(IpAddr, u32), String> {
    let mut last = "no address".to_string();
    for ip in resolve(host)?.into_iter().take(4) {
        let started = Instant::now();
        match TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_secs(3)) {
            Ok(_) => return Ok((ip, started.elapsed().as_millis() as u32)),
            Err(e) => {
                last = match e.kind() {
                    std::io::ErrorKind::ConnectionRefused => "closed (refused)".into(),
                    std::io::ErrorKind::TimedOut => "no answer (closed or filtered)".into(),
                    _ => e.to_string(),
                };
            }
        }
    }
    Err(last)
}
