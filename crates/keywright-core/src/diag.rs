//! "Is it the internet or is it me?": turns a few measurements into one
//! plain answer. The measuring lives in the app; the judging is here.

use crate::net::Kind;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pings {
    pub sent: u32,
    pub received: u32,
    /// Average round trip of the answers.
    pub avg_ms: u32,
}

impl Pings {
    pub fn from_times(times: &[Option<u32>]) -> Pings {
        let ok: Vec<u32> = times.iter().flatten().copied().collect();
        Pings {
            sent: times.len() as u32,
            received: ok.len() as u32,
            avg_ms: ok.iter().sum::<u32>() / (ok.len() as u32).max(1),
        }
    }

    pub fn answered(self) -> bool {
        self.received > 0
    }

    fn lossy(self) -> bool {
        self.received > 0 && (self.sent - self.received) * 4 >= self.sent
    }

    pub fn text(self, pt: bool) -> String {
        if !self.answered() {
            return if pt { "sem resposta" } else { "no answer" }.into();
        }
        let lost = self.sent - self.received;
        match (lost, pt) {
            (0, _) => format!("{} ms", self.avg_ms),
            (_, true) => format!("{} ms, {lost} de {} perdidos", self.avg_ms, self.sent),
            (_, false) => format!("{} ms, {lost} of {} lost", self.avg_ms, self.sent),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Web {
    Ok,
    /// Something else answered: a login page of a hotel or airport.
    Portal,
    #[default]
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    /// Kind and name of the adapter in use.
    pub adapter: Option<(Kind, String)>,
    pub has_address: bool,
    /// Wi-Fi signal in percent, when Windows tells.
    pub signal: Option<u8>,
    pub router: Option<Pings>,
    /// A server on the internet, by address (no name lookup).
    pub internet: Pings,
    /// The same server over TCP, for networks that block ping.
    pub internet_tcp: bool,
    /// Time of a name lookup; `None` when it failed.
    pub dns_ms: Option<u32>,
    pub web: Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    NotConnected,
    NoAddress,
    Router,
    WeakSignal,
    Provider,
    Dns,
    Portal,
    WebBlocked,
    SlowHome,
    SlowProvider,
    SlowDns,
    Good,
}

pub fn judge(p: &Probe) -> Verdict {
    if p.adapter.is_none() {
        return Verdict::NotConnected;
    }
    if !p.has_address {
        return Verdict::NoAddress;
    }
    let weak = p.signal.is_some_and(|s| s < 35);
    let router_answers = p.router.is_some_and(Pings::answered);
    match p.web {
        Web::Portal => return Verdict::Portal,
        Web::Failed => {
            if p.internet.answered() || p.internet_tcp {
                return if p.dns_ms.is_none() {
                    Verdict::Dns
                } else {
                    Verdict::WebBlocked
                };
            }
            return if router_answers {
                Verdict::Provider
            } else if weak {
                Verdict::WeakSignal
            } else {
                Verdict::Router
            };
        }
        Web::Ok => {}
    }
    // Online. A router that ignores ping says nothing about its speed.
    if p.router.is_some_and(|r| r.lossy() || r.avg_ms > 50) {
        return if weak {
            Verdict::WeakSignal
        } else {
            Verdict::SlowHome
        };
    }
    if p.internet.lossy() || p.internet.avg_ms > 200 {
        return Verdict::SlowProvider;
    }
    if p.dns_ms.is_some_and(|d| d > 800) {
        return Verdict::SlowDns;
    }
    Verdict::Good
}

impl Verdict {
    pub fn is_good(self) -> bool {
        self == Verdict::Good
    }

    /// The answer in one line.
    pub fn title(self, pt: bool) -> &'static str {
        let (en, p) = match self {
            Verdict::NotConnected => (
                "It's this PC: not connected to any network",
                "É este PC: não está conectado a nenhuma rede",
            ),
            Verdict::NoAddress => (
                "It's your network: the router gave no address",
                "É a sua rede: o roteador não deu um endereço",
            ),
            Verdict::Router => (
                "It's your network: the router does not answer",
                "É a sua rede: o roteador não responde",
            ),
            Verdict::WeakSignal => ("It's the Wi-Fi: weak signal", "É o Wi-Fi: sinal fraco"),
            Verdict::Provider => (
                "It's the internet: your network is fine, the provider is not answering",
                "É a internet: sua rede está bem, o provedor não responde",
            ),
            Verdict::Dns => (
                "It's the DNS: the internet works, names do not",
                "É o DNS: a internet funciona, os nomes não",
            ),
            Verdict::Portal => (
                "This network wants you to sign in first",
                "Esta rede pede login antes de liberar a internet",
            ),
            Verdict::WebBlocked => (
                "The internet answers, but web pages are blocked",
                "A internet responde, mas as páginas estão bloqueadas",
            ),
            Verdict::SlowHome => (
                "Online, but your own network is slow",
                "Conectado, mas a sua rede está lenta",
            ),
            Verdict::SlowProvider => (
                "Online, but the provider is slow",
                "Conectado, mas o provedor está lento",
            ),
            Verdict::SlowDns => (
                "Online, but the DNS is slow",
                "Conectado, mas o DNS está lento",
            ),
            Verdict::Good => (
                "All good: if a site fails, it's the site",
                "Tudo certo: se um site falha, é o site",
            ),
        };
        if pt { p } else { en }
    }

    /// What to do about it.
    pub fn advice(self, pt: bool) -> &'static str {
        let (en, p) = match self {
            Verdict::NotConnected => (
                "Turn Wi-Fi on or plug the cable in; check airplane mode.",
                "Ligue o Wi-Fi ou conecte o cabo; confira o modo avião.",
            ),
            Verdict::NoAddress => (
                "Disconnect and connect again. If it stays, restart the router.",
                "Desconecte e conecte de novo. Se continuar, reinicie o roteador.",
            ),
            Verdict::Router => (
                "Restart the router, or move closer to it.",
                "Reinicie o roteador ou chegue mais perto dele.",
            ),
            Verdict::WeakSignal => (
                "Move closer to the router or use a cable.",
                "Chegue mais perto do roteador ou use um cabo.",
            ),
            Verdict::Provider => (
                "Check the router's internet light and call the provider if it stays.",
                "Veja a luz de internet do roteador e ligue para o provedor se continuar.",
            ),
            Verdict::Dns => (
                "Clear the DNS cache, or choose another DNS in Settings → System & network.",
                "Limpe o cache DNS ou escolha outro DNS em Configurações → Sistema e rede.",
            ),
            Verdict::Portal => (
                "Open any site in the browser: the login page should appear.",
                "Abra qualquer site no navegador: a página de login deve aparecer.",
            ),
            Verdict::WebBlocked => (
                "Check VPN, proxy, antivirus or the firewall of this network.",
                "Confira VPN, proxy, antivírus ou o firewall desta rede.",
            ),
            Verdict::SlowHome => (
                "Someone may be using all of it, or the Wi-Fi is crowded. Try a cable.",
                "Alguém pode estar usando tudo, ou o Wi-Fi está congestionado. Teste com cabo.",
            ),
            Verdict::SlowProvider => (
                "Nothing to fix on this PC. Test again later.",
                "Nada para arrumar neste PC. Teste de novo mais tarde.",
            ),
            Verdict::SlowDns => (
                "Another DNS may help: Settings → System & network.",
                "Outro DNS pode ajudar: Configurações → Sistema e rede.",
            ),
            Verdict::Good => ("", ""),
        };
        if pt { p } else { en }
    }
}

/// One measured step, for the list under the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub label: &'static str,
    pub value: String,
    /// `None`: not a problem by itself (a router may ignore ping).
    pub ok: Option<bool>,
}

pub fn lines(p: &Probe, pt: bool) -> Vec<Line> {
    let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
    let mut out = Vec::new();
    let conn = match &p.adapter {
        None => tr("not connected", "sem conexão").to_string(),
        Some((k, name)) => {
            let mut s = if k.label(pt) == name {
                name.clone()
            } else {
                format!("{} ({name})", k.label(pt))
            };
            if let Some(sig) = p.signal {
                s.push_str(&format!(", {} {sig}%", tr("signal", "sinal")));
            }
            s
        }
    };
    out.push(Line {
        label: tr("Connection", "Conexão"),
        value: conn,
        ok: Some(p.adapter.is_some() && p.has_address && p.signal.is_none_or(|s| s >= 35)),
    });
    if p.adapter.is_none() {
        return out;
    }
    let online = p.web == Web::Ok;
    if let Some(r) = p.router {
        out.push(Line {
            label: tr("Router", "Roteador"),
            value: r.text(pt),
            ok: if r.answered() {
                Some(!r.lossy() && r.avg_ms <= 50)
            } else if online {
                None
            } else {
                Some(false)
            },
        });
    }
    let by_tcp = !p.internet.answered() && p.internet_tcp;
    out.push(Line {
        label: "Internet",
        value: if by_tcp {
            tr("answers (ping is blocked)", "responde (ping bloqueado)").into()
        } else {
            p.internet.text(pt)
        },
        ok: Some(by_tcp || (p.internet.answered() && !p.internet.lossy())),
    });
    out.push(Line {
        label: "DNS",
        value: p.dns_ms.map_or_else(
            || tr("no answer", "sem resposta").to_string(),
            |d| format!("{d} ms"),
        ),
        ok: Some(p.dns_ms.is_some_and(|d| d <= 800)),
    });
    out.push(Line {
        label: tr("Web pages", "Páginas"),
        value: match p.web {
            Web::Ok => "OK",
            Web::Portal => tr("asks to sign in", "pede login"),
            Web::Failed => tr("do not open", "não abrem"),
        }
        .into(),
        ok: Some(online),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pings(received: u32, avg_ms: u32) -> Pings {
        Pings {
            sent: 4,
            received,
            avg_ms,
        }
    }

    fn healthy() -> Probe {
        Probe {
            adapter: Some((Kind::WiFi, "Wi-Fi".into())),
            has_address: true,
            signal: Some(80),
            router: Some(pings(4, 3)),
            internet: pings(4, 20),
            internet_tcp: true,
            dns_ms: Some(30),
            web: Web::Ok,
        }
    }

    #[test]
    fn good_even_when_the_router_ignores_ping() {
        assert_eq!(judge(&healthy()), Verdict::Good);
        let p = Probe {
            router: Some(pings(0, 0)),
            ..healthy()
        };
        assert_eq!(judge(&p), Verdict::Good);
        assert_eq!(lines(&p, false)[1].ok, None);
    }

    #[test]
    fn each_broken_link_is_named() {
        let offline = Probe {
            internet: pings(0, 0),
            internet_tcp: false,
            dns_ms: None,
            web: Web::Failed,
            ..healthy()
        };
        assert_eq!(judge(&offline), Verdict::Provider);
        let router_down = Probe {
            router: Some(pings(0, 0)),
            ..offline.clone()
        };
        assert_eq!(judge(&router_down), Verdict::Router);
        assert_eq!(
            judge(&Probe {
                signal: Some(20),
                ..router_down
            }),
            Verdict::WeakSignal
        );
        assert_eq!(
            judge(&Probe {
                dns_ms: None,
                web: Web::Failed,
                ..healthy()
            }),
            Verdict::Dns
        );
        assert_eq!(
            judge(&Probe {
                web: Web::Portal,
                ..healthy()
            }),
            Verdict::Portal
        );
        assert_eq!(
            judge(&Probe {
                web: Web::Failed,
                ..healthy()
            }),
            Verdict::WebBlocked
        );
        assert_eq!(judge(&Probe::default()), Verdict::NotConnected);
        assert_eq!(
            judge(&Probe {
                has_address: false,
                ..healthy()
            }),
            Verdict::NoAddress
        );
    }

    #[test]
    fn slowness_is_blamed_on_the_right_side() {
        assert_eq!(
            judge(&Probe {
                router: Some(pings(4, 120)),
                internet: pings(4, 300),
                ..healthy()
            }),
            Verdict::SlowHome
        );
        assert_eq!(
            judge(&Probe {
                internet: pings(3, 40),
                ..healthy()
            }),
            Verdict::SlowProvider
        );
        assert_eq!(
            judge(&Probe {
                dns_ms: Some(2000),
                ..healthy()
            }),
            Verdict::SlowDns
        );
        // Ping blocked on the way out is not slowness.
        assert_eq!(
            judge(&Probe {
                internet: pings(0, 0),
                ..healthy()
            }),
            Verdict::Good
        );
    }

    #[test]
    fn averages_ignore_lost_answers() {
        let p = Pings::from_times(&[Some(10), None, Some(20), Some(30)]);
        assert_eq!((p.sent, p.received, p.avg_ms), (4, 3, 20));
        assert_eq!(p.text(false), "20 ms, 1 of 4 lost");
        assert_eq!(Pings::from_times(&[None]).text(true), "sem resposta");
    }
}
