//! Reads network adapters and listening ports from Windows (IP Helper).
//! Local only, except [`public_ip`], which runs when the user asks.

use std::collections::HashMap;
use std::net::IpAddr;

use keywright_core::net::{
    Adapter, Fault, FetchError, Kind, Listener, Proto, format_mac, ipv4_from_dword,
    ipv6_from_bytes, port_from_dword, tidy, tidy_listeners,
};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, GetExtendedTcpTable, GetExtendedUdpTable, IP_ADAPTER_ADDRESSES_LH,
    MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};

/// The IP address inside a SOCKADDR.
///
/// # Safety
/// `sa` must be null or point to a SOCKADDR_IN/SOCKADDR_IN6 sized for its
/// family, as IP Helper returns them.
unsafe fn sockaddr_ip(sa: *const SOCKADDR) -> Option<IpAddr> {
    if sa.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees the layout matches the family.
    unsafe {
        match (*sa).sa_family {
            f if f == AF_INET => {
                let v4 = &*(sa as *const SOCKADDR_IN);
                Some(IpAddr::V4(ipv4_from_dword(v4.sin_addr.S_un.S_addr)))
            }
            f if f == AF_INET6 => {
                let v6 = &*(sa as *const SOCKADDR_IN6);
                Some(IpAddr::V6(ipv6_from_bytes(v6.sin6_addr.u.Byte)))
            }
            _ => None,
        }
    }
}

fn wide_str(p: windows::core::PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: IP Helper strings are NUL-terminated and live in our buffer.
    unsafe { p.to_string().unwrap_or_default() }
}

/// Every network adapter with its addresses, tidied for display.
pub fn adapters() -> Vec<Adapter> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size: u32 = 16 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    // The list can grow between the two calls: retry a few times.
    for _ in 0..4 {
        buf = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is `size` bytes, 8-byte aligned.
        let r = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut size,
            )
        };
        match r {
            0 => break,
            111 => continue, // ERROR_BUFFER_OVERFLOW: `size` now holds the need
            _ => return Vec::new(),
        }
    }
    let mut out = Vec::new();
    let mut p = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    // SAFETY: walking the linked list GetAdaptersAddresses built in `buf`,
    // which stays alive for the whole loop.
    unsafe {
        while !p.is_null() {
            let a = &*p;
            let mut addresses = Vec::new();
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                if let Some(ip) = sockaddr_ip((*u).Address.lpSockaddr) {
                    addresses.push((ip, (*u).OnLinkPrefixLength));
                }
                u = (*u).Next;
            }
            let mut gateways = Vec::new();
            let mut g = a.FirstGatewayAddress;
            while !g.is_null() {
                if let Some(ip) = sockaddr_ip((*g).Address.lpSockaddr) {
                    gateways.push(ip);
                }
                g = (*g).Next;
            }
            let mut dns = Vec::new();
            let mut d = a.FirstDnsServerAddress;
            while !d.is_null() {
                if let Some(ip) = sockaddr_ip((*d).Address.lpSockaddr)
                    && keywright_core::net::is_useful(&ip)
                    && !keywright_core::net::is_placeholder_dns(&ip)
                {
                    dns.push(ip);
                }
                d = (*d).Next;
            }
            let mac_len = (a.PhysicalAddressLength as usize).min(a.PhysicalAddress.len());
            out.push(Adapter {
                name: wide_str(a.FriendlyName),
                description: wide_str(a.Description),
                kind: Kind::from_if_type(a.IfType),
                up: a.OperStatus.0 == 1,
                mac: format_mac(&a.PhysicalAddress[..mac_len]),
                addresses,
                gateways,
                dns,
                index: a.Anonymous1.Anonymous.IfIndex,
                manual_dns: has_manual_dns(a.AdapterName),
            });
            p = a.Next;
        }
    }
    tidy(out)
}

/// Whether DNS servers were typed in for this adapter. Windows keeps them
/// in the registry, readable by everyone; empty means "from the router".
fn has_manual_dns(guid: windows::core::PSTR) -> bool {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;
    if guid.is_null() {
        return false;
    }
    // SAFETY: IP Helper strings are NUL-terminated and live in its buffer.
    let guid = unsafe { guid.to_string() }.unwrap_or_default();
    ["Tcpip", "Tcpip6"].iter().any(|service| {
        let key = super::wide(&format!(
            "SYSTEM\\CurrentControlSet\\Services\\{service}\\Parameters\\Interfaces\\{guid}"
        ));
        // The second one is what Windows 11 sets for a single Wi-Fi network.
        ["NameServer", "ProfileNameServer"].iter().any(|value| {
            let value = super::wide(value);
            let mut buf = [0u16; 512];
            let mut size = std::mem::size_of_val(&buf) as u32;
            // SAFETY: NUL-terminated names, and a buffer with its byte size.
            let r = unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(key.as_ptr()),
                    PCWSTR(value.as_ptr()),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut size),
                )
            };
            r.is_ok() && buf[0] != 0
        })
    })
}

/// Calls an IP Helper "extended table" function into an 8-byte aligned buffer.
fn table(mut call: impl FnMut(*mut core::ffi::c_void, &mut u32) -> u32) -> Option<Vec<u64>> {
    let mut size: u32 = 0;
    call(std::ptr::null_mut(), &mut size);
    for _ in 0..4 {
        size += 1024; // room for rows added meanwhile
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        match call(buf.as_mut_ptr().cast(), &mut size) {
            0 => return Some(buf),
            122 => continue, // ERROR_INSUFFICIENT_BUFFER
            _ => return None,
        }
    }
    None
}

/// TCP ports waiting for connections and UDP ports bound, with their process.
pub fn listeners() -> Vec<Listener> {
    let names = process_names();
    let name = |pid: u32| match pid {
        0 => "System Idle".to_string(),
        4 => "System".to_string(),
        _ => names.get(&pid).cloned().unwrap_or_default(),
    };
    let mut out = Vec::new();
    let v4 = AF_INET.0 as u32;
    let v6 = AF_INET6.0 as u32;
    // SAFETY (all four blocks): the tables were filled by Windows in an
    // aligned buffer; rows are read within `dwNumEntries`.
    if let Some(buf) = table(|p, s| unsafe {
        GetExtendedTcpTable(Some(p), s, false, v4, TCP_TABLE_OWNER_PID_LISTENER, 0)
    }) {
        let t = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
        let rows = unsafe { std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) };
        for r in rows {
            out.push(Listener {
                proto: Proto::Tcp,
                addr: IpAddr::V4(ipv4_from_dword(r.dwLocalAddr)),
                port: port_from_dword(r.dwLocalPort),
                pid: r.dwOwningPid,
                process: name(r.dwOwningPid),
            });
        }
    }
    if let Some(buf) = table(|p, s| unsafe {
        GetExtendedTcpTable(Some(p), s, false, v6, TCP_TABLE_OWNER_PID_LISTENER, 0)
    }) {
        let t = unsafe { &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID) };
        let rows = unsafe { std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) };
        for r in rows {
            out.push(Listener {
                proto: Proto::Tcp,
                addr: IpAddr::V6(ipv6_from_bytes(r.ucLocalAddr)),
                port: port_from_dword(r.dwLocalPort),
                pid: r.dwOwningPid,
                process: name(r.dwOwningPid),
            });
        }
    }
    if let Some(buf) =
        table(|p, s| unsafe { GetExtendedUdpTable(Some(p), s, false, v4, UDP_TABLE_OWNER_PID, 0) })
    {
        let t = unsafe { &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID) };
        let rows = unsafe { std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) };
        for r in rows {
            out.push(Listener {
                proto: Proto::Udp,
                addr: IpAddr::V4(ipv4_from_dword(r.dwLocalAddr)),
                port: port_from_dword(r.dwLocalPort),
                pid: r.dwOwningPid,
                process: name(r.dwOwningPid),
            });
        }
    }
    if let Some(buf) =
        table(|p, s| unsafe { GetExtendedUdpTable(Some(p), s, false, v6, UDP_TABLE_OWNER_PID, 0) })
    {
        let t = unsafe { &*(buf.as_ptr() as *const MIB_UDP6TABLE_OWNER_PID) };
        let rows = unsafe { std::slice::from_raw_parts(t.table.as_ptr(), t.dwNumEntries as usize) };
        for r in rows {
            out.push(Listener {
                proto: Proto::Udp,
                addr: IpAddr::V6(ipv6_from_bytes(r.ucLocalAddr)),
                port: port_from_dword(r.dwLocalPort),
                pid: r.dwOwningPid,
                process: name(r.dwOwningPid),
            });
        }
    }
    tidy_listeners(out)
}

/// pid → executable name for every process (no rights needed).
fn process_names() -> HashMap<u32, String> {
    keywright_input_win::winutil::process_table()
        .into_iter()
        .collect()
}

/// The computer's name.
pub fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}

/// The System32 folder, asked from Windows (not from the environment, which
/// other programs can change).
pub fn system_dir() -> String {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer length is passed with the slice.
    let n =
        unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut buf)) }
            as usize;
    if n == 0 || n >= buf.len() {
        return "C:\\Windows\\System32".into();
    }
    String::from_utf16_lossy(&buf[..n])
}

/// Clears Windows' DNS cache with the built-in `ipconfig /flushdns`
/// (no administrator rights needed). Blocks until it finishes.
pub fn flush_dns() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(format!("{}\\ipconfig.exe", system_dir()))
        .arg("/flushdns")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

/// This network's public address, as an outside service sees it. Only on
/// request (D-035): the service learns the address and the time, nothing
/// else. Blocking: call from a thread.
pub fn public_ip() -> Result<IpAddr, FetchError> {
    let body = super::http::get(PUBLIC_IP_SERVICE, "text/plain", 256)?;
    let text = String::from_utf8_lossy(&body);
    text.trim()
        .parse::<IpAddr>()
        .map_err(|_| FetchError::Way(Fault::Other("no address in the answer".into())))
}

/// Answers with the caller's address as plain text.
pub const PUBLIC_IP_SERVICE: &str = "https://api.ipify.org";
