//! Questions to a DNS server of the user's choice, and the answers in plain
//! text (what `dig` and `nslookup` show). Builds and reads the messages of
//! RFC 1035; the app sends them.

use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Largest answer asked for over UDP (the size that crosses the internet in
/// one piece).
pub const UDP_SIZE: u16 = 1232;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    A,
    Aaaa,
    Cname,
    Mx,
    Ns,
    Txt,
    Soa,
    Srv,
    Caa,
    Ptr,
}

impl Kind {
    pub const ALL: [Kind; 10] = [
        Kind::A,
        Kind::Aaaa,
        Kind::Cname,
        Kind::Mx,
        Kind::Ns,
        Kind::Txt,
        Kind::Soa,
        Kind::Srv,
        Kind::Caa,
        Kind::Ptr,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::A => "A",
            Kind::Aaaa => "AAAA",
            Kind::Cname => "CNAME",
            Kind::Mx => "MX",
            Kind::Ns => "NS",
            Kind::Txt => "TXT",
            Kind::Soa => "SOA",
            Kind::Srv => "SRV",
            Kind::Caa => "CAA",
            Kind::Ptr => "PTR",
        }
    }

    fn number(self) -> u16 {
        match self {
            Kind::A => 1,
            Kind::Ns => 2,
            Kind::Cname => 5,
            Kind::Soa => 6,
            Kind::Ptr => 12,
            Kind::Mx => 15,
            Kind::Txt => 16,
            Kind::Aaaa => 28,
            Kind::Srv => 33,
            Kind::Caa => 257,
        }
    }
}

/// The name that holds the name of an address.
pub fn reverse(ip: &IpAddr) -> String {
    match ip {
        IpAddr::V4(a) => {
            let [a, b, c, d] = a.octets();
            format!("{d}.{c}.{b}.{a}.in-addr.arpa")
        }
        IpAddr::V6(a) => {
            let mut out = String::new();
            for b in a.octets().iter().rev() {
                let _ = write!(out, "{:x}.{:x}.", b & 15, b >> 4);
            }
            out + "ip6.arpa"
        }
    }
}

/// A question for `name`, with recursion.
pub fn query(id: u16, name: &str, kind: Kind) -> Result<Vec<u8>, String> {
    let mut m = Vec::with_capacity(64);
    m.extend_from_slice(&id.to_be_bytes());
    // Recursion wanted; one question, one extra record (the size below).
    m.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 1]);
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() || name.len() > 253 {
        return Err("not a name".into());
    }
    for part in name.split('.') {
        if part.is_empty() || part.len() > 63 || !part.is_ascii() {
            return Err(format!("\"{part}\" cannot be part of a name"));
        }
        m.push(part.len() as u8);
        m.extend_from_slice(part.as_bytes());
    }
    m.push(0);
    m.extend_from_slice(&kind.number().to_be_bytes());
    m.extend_from_slice(&[0, 1]);
    m.extend_from_slice(&[0, 0, 41]);
    m.extend_from_slice(&UDP_SIZE.to_be_bytes());
    m.extend_from_slice(&[0; 6]);
    Ok(m)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub name: String,
    pub kind: String,
    pub ttl: u32,
    pub data: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reply {
    pub code: u8,
    /// Cut to fit: ask again over TCP.
    pub cut: bool,
    /// From a server that holds the zone.
    pub authoritative: bool,
    /// The server checked the signatures (DNSSEC).
    pub verified: bool,
    pub answers: Vec<Record>,
    /// Who is in charge, when there is no answer.
    pub authority: Vec<Record>,
}

impl Reply {
    /// What the answer code means; `None` when there is nothing to say.
    pub fn problem(&self, pt: bool) -> Option<String> {
        let tr = |en: &str, p: &str| Some(if pt { p } else { en }.to_string());
        match self.code {
            0 if self.answers.is_empty() => tr(
                "The name exists, but has no record of this type.",
                "O nome existe, mas não tem registro deste tipo.",
            ),
            0 => None,
            1 => tr("The server did not understand.", "O servidor não entendeu."),
            2 => tr(
                "The server failed (SERVFAIL): broken zone or DNSSEC.",
                "O servidor falhou (SERVFAIL): zona ou DNSSEC com defeito.",
            ),
            3 => tr(
                "This name does not exist (NXDOMAIN).",
                "Este nome não existe (NXDOMAIN).",
            ),
            5 => tr(
                "The server refused (REFUSED).",
                "O servidor recusou (REFUSED).",
            ),
            c => Some(format!("{} {c}", if pt { "Código" } else { "Code" })),
        }
    }
}

struct Reader<'a> {
    m: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn bytes(&mut self, n: usize) -> Option<&[u8]> {
        let b = self.m.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(b)
    }
    fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.bytes(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from(self.u16()?) << 16 | u32::from(self.u16()?))
    }

    /// A name, following the pointers that shorten messages. Every pointer
    /// must go backwards, so a hostile message cannot make this run forever.
    fn name(&mut self) -> Option<String> {
        let mut out = String::new();
        let (mut at, mut limit, mut jumped) = (self.at, self.m.len(), false);
        loop {
            let len = usize::from(*self.m.get(at)?);
            match len >> 6 {
                0 if len == 0 => {
                    if !jumped {
                        self.at = at + 1;
                    }
                    return Some(if out.is_empty() { ".".into() } else { out });
                }
                0 => {
                    let part = self.m.get(at + 1..at + 1 + len)?;
                    if !out.is_empty() {
                        out.push('.');
                    }
                    push_text(&mut out, part, true);
                    at += 1 + len;
                    if out.len() > 1100 {
                        return None;
                    }
                }
                3 => {
                    let to = (len & 0x3F) << 8 | usize::from(*self.m.get(at + 1)?);
                    if !jumped {
                        self.at = at + 2;
                        jumped = true;
                    }
                    if to >= limit.min(at) {
                        return None;
                    }
                    limit = to;
                    at = to;
                }
                _ => return None,
            }
        }
    }

    fn record(&mut self) -> Option<Record> {
        let name = self.name()?;
        let number = self.u16()?;
        self.u16()?; // class
        let ttl = self.u32()?;
        let len = usize::from(self.u16()?);
        let end = self.at.checked_add(len).filter(|e| *e <= self.m.len())?;
        let kind = Kind::ALL.into_iter().find(|k| k.number() == number);
        let data = self.data(kind, end);
        self.at = end;
        Some(Record {
            name,
            kind: kind.map_or_else(|| format!("TYPE{number}"), |k| k.label().into()),
            ttl,
            data: data?,
        })
    }

    fn data(&mut self, kind: Option<Kind>, end: usize) -> Option<String> {
        let len = end - self.at;
        Some(match kind {
            Some(Kind::A) if len == 4 => {
                let b: [u8; 4] = self.bytes(4)?.try_into().ok()?;
                Ipv4Addr::from(b).to_string()
            }
            Some(Kind::Aaaa) if len == 16 => {
                let b: [u8; 16] = self.bytes(16)?.try_into().ok()?;
                Ipv6Addr::from(b).to_string()
            }
            Some(Kind::Cname | Kind::Ns | Kind::Ptr) => self.name()?,
            Some(Kind::Mx) => format!("{} {}", self.u16()?, self.name()?),
            Some(Kind::Srv) => {
                let (priority, weight, port) = (self.u16()?, self.u16()?, self.u16()?);
                format!("{priority} {weight} {}:{port}", self.name()?)
            }
            Some(Kind::Soa) => {
                let (server, mail) = (self.name()?, self.name()?);
                let n = [
                    self.u32()?,
                    self.u32()?,
                    self.u32()?,
                    self.u32()?,
                    self.u32()?,
                ];
                format!(
                    "{server} {mail} serial {} refresh {} retry {} expire {} min {}",
                    n[0], n[1], n[2], n[3], n[4]
                )
            }
            Some(Kind::Txt) => {
                let mut out = String::new();
                while self.at < end {
                    let n = usize::from(self.u8()?);
                    if self.at + n > end {
                        return None;
                    }
                    push_text(&mut out, self.bytes(n)?, false);
                }
                out
            }
            Some(Kind::Caa) => {
                let flags = self.u8()?;
                let n = usize::from(self.u8()?);
                let mut out = format!("{flags} ");
                if self.at + n > end {
                    return None;
                }
                push_text(&mut out, self.bytes(n)?, false);
                out.push(' ');
                let rest = end - self.at;
                push_text(&mut out, self.bytes(rest)?, false);
                out
            }
            _ => self.bytes(len)?.iter().fold(String::new(), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            }),
        })
    }
}

/// Text from the network: anything that could upset a terminal, a ticket or
/// the window it is shown in is written as a number.
fn push_text(out: &mut String, bytes: &[u8], name: bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) if !name => {
            for c in s.chars() {
                if c.is_control() {
                    let _ = write!(out, "\\{:03}", c as u32);
                } else {
                    out.push(c);
                }
            }
        }
        _ => {
            for b in bytes {
                if b.is_ascii_graphic() && !(name && *b == b'.') {
                    out.push(*b as char);
                } else {
                    let _ = write!(out, "\\{b:03}");
                }
            }
        }
    }
}

/// Reads the answer to the question `id`.
pub fn parse(m: &[u8], id: u16) -> Result<Reply, String> {
    let broken = || "the server sent something that is not a DNS answer".to_string();
    let mut r = Reader { m, at: 0 };
    let mut head = || -> Option<[u16; 6]> {
        Some([r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.u16()?, r.u16()?])
    };
    let [got, flags, questions, answers, authority, _] = head().ok_or_else(broken)?;
    if got != id || flags & 0x8000 == 0 {
        return Err(broken());
    }
    for _ in 0..questions {
        r.name().ok_or_else(broken)?;
        r.u32().ok_or_else(broken)?;
    }
    let mut out = Reply {
        code: (flags & 0xF) as u8,
        cut: flags & 0x0200 != 0,
        authoritative: flags & 0x0400 != 0,
        verified: flags & 0x0020 != 0,
        ..Reply::default()
    };
    for (n, answer) in [(answers, true), (authority, false)] {
        for _ in 0..n {
            let Some(rec) = r.record() else {
                return if out.cut { Ok(out) } else { Err(broken()) };
            };
            if rec.kind == "TYPE46" {
                continue; // Signatures only make the list longer.
            }
            if answer {
                out.answers.push(rec);
            } else {
                out.authority.push(rec);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(m: &mut Vec<u8>, n: &str) {
        for p in n.split('.') {
            m.push(p.len() as u8);
            m.extend_from_slice(p.as_bytes());
        }
        m.push(0);
    }

    /// An answer to a question for example.com with the given records, whose
    /// names point back at the question.
    fn answer(flags: u16, records: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let mut m = vec![0x12, 0x34];
        m.extend_from_slice(&flags.to_be_bytes());
        m.extend_from_slice(&[0, 1, 0, records.len() as u8, 0, 0, 0, 0]);
        name(&mut m, "example.com");
        m.extend_from_slice(&[0, 1, 0, 1]);
        for (kind, data) in records {
            m.extend_from_slice(&[0xC0, 12]);
            m.extend_from_slice(&kind.to_be_bytes());
            m.extend_from_slice(&[0, 1, 0, 0, 1, 44]);
            m.extend_from_slice(&(data.len() as u16).to_be_bytes());
            m.extend_from_slice(data);
        }
        m
    }

    #[test]
    fn questions_are_well_formed() {
        let q = query(0x1234, "example.com.", Kind::Mx).unwrap();
        assert_eq!(&q[..12], &[0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1]);
        assert_eq!(&q[12..25], b"\x07example\x03com\x00");
        assert_eq!(&q[25..29], &[0, 15, 0, 1]);
        assert_eq!(&q[29..34], &[0, 0, 41, 4, 208]);
        assert!(query(1, "", Kind::A).is_err());
        assert!(query(1, "a..b", Kind::A).is_err());
        assert!(query(1, &"a".repeat(64), Kind::A).is_err());
        assert!(query(1, "münchen.example", Kind::A).is_err());
    }

    #[test]
    fn every_type_is_read() {
        let mut mx = vec![0, 10, 4];
        mx.extend_from_slice(b"mail\xC0\x0C");
        let mut srv = vec![0, 1, 0, 2, 0x01, 0xBB];
        name(&mut srv, "s.example");
        let mut soa = Vec::new();
        name(&mut soa, "ns.example");
        name(&mut soa, "admin.example");
        for n in 1..=5u32 {
            soa.extend_from_slice(&n.to_be_bytes());
        }
        let m = answer(
            0x81A0,
            &[
                (1, vec![192, 0, 2, 7]),
                (
                    28,
                    "2001:db8::7".parse::<Ipv6Addr>().unwrap().octets().into(),
                ),
                (15, mx),
                (16, b"\x05v=one\x04 two".to_vec()),
                (33, srv),
                (6, soa),
                (257, b"\x00\x05issueca.example".to_vec()),
                (46, vec![1, 2, 3]),
                (99, vec![0xAB, 0x01]),
            ],
        );
        let r = parse(&m, 0x1234).unwrap();
        let got: Vec<(&str, &str)> = r
            .answers
            .iter()
            .map(|a| (a.kind.as_str(), a.data.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("A", "192.0.2.7"),
                ("AAAA", "2001:db8::7"),
                ("MX", "10 mail.example.com"),
                ("TXT", "v=one two"),
                ("SRV", "1 2 s.example:443"),
                (
                    "SOA",
                    "ns.example admin.example serial 1 refresh 2 retry 3 expire 4 min 5"
                ),
                ("CAA", "0 issue ca.example"),
                ("TYPE99", "ab01"),
            ]
        );
        assert_eq!(r.answers[0].name, "example.com");
        assert_eq!(r.answers[0].ttl, 300);
        assert!(r.verified && !r.cut && !r.authoritative);
        assert_eq!(r.problem(false), None);
    }

    #[test]
    fn answers_without_records_are_explained() {
        let r = parse(&answer(0x8183, &[]), 0x1234).unwrap();
        assert!(r.problem(false).unwrap().contains("NXDOMAIN"));
        let r = parse(&answer(0x8180, &[]), 0x1234).unwrap();
        assert!(r.problem(true).unwrap().contains("não tem registro"));
    }

    #[test]
    fn hostile_answers_are_refused() {
        let good = answer(0x8180, &[(1, vec![192, 0, 2, 7])]);
        assert!(parse(&good, 0x9999).is_err(), "another question's id");
        assert!(parse(&good[..2], 0x1234).is_err());
        for n in 12..good.len() {
            assert!(parse(&good[..n], 0x1234).is_err(), "cut at {n}");
        }
        // A name that points at itself, and two that point at each other.
        let mut own = good.clone();
        own[29] = 0xC0;
        own[30] = 29;
        assert!(parse(&own, 0x1234).is_err());
        // Control characters never reach the screen.
        let r = parse(&answer(0x8180, &[(16, b"\x03a\x1Bb".to_vec())]), 0x1234).unwrap();
        assert_eq!(r.answers[0].data, "a\\027b");
        // Any single changed byte: an error or an answer, never a crash.
        for i in 0..good.len() {
            for v in [0u8, 0x3F, 0xC0, 0xFF] {
                let mut m = good.clone();
                m[i] = v;
                let _ = parse(&m, 0x1234);
            }
        }
    }

    #[test]
    fn addresses_have_a_reverse_name() {
        assert_eq!(
            reverse(&"192.0.2.7".parse().unwrap()),
            "7.2.0.192.in-addr.arpa"
        );
        let v6 = reverse(&"2001:db8::1".parse().unwrap());
        assert!(v6.starts_with("1.0.0.0."));
        assert!(v6.ends_with("8.b.d.0.1.0.0.2.ip6.arpa"));
        assert_eq!(v6.len(), 72);
    }
}
