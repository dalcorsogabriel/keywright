//! Measurements that go on until somebody stops looking: the live route and
//! the live ping of the network tools, and the servers being watched. Each
//! one is a thread that lives as long as its handle.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use keywright_core::net::Fault;
use keywright_core::route::{MAX_HOPS, Route, Stats};
use keywright_core::watch::{Online, Target, counts};

use super::probe::{self, Echo};

/// Between two probes of the same hop or host.
const EVERY: Duration = Duration::from_secs(1);
const TIMEOUT_MS: u32 = 1500;
/// Hops asked at the same time while looking for the way.
const BATCH: u8 = 8;

pub(super) struct Shared<T> {
    state: Mutex<T>,
    stop: Mutex<bool>,
    wake: Condvar,
    changed: UnboundedSender<()>,
}

impl<T> Shared<T> {
    /// Changes the state and tells the window.
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let r = f(&mut lock(&self.state));
        let _ = self.changed.unbounded_send(());
        r
    }

    /// Waits; false when it is time to stop.
    pub(super) fn sleep_until(&self, when: Instant) -> bool {
        let mut stop = lock(&self.stop);
        loop {
            let left = when.saturating_duration_since(Instant::now());
            if *stop || left.is_zero() {
                return !*stop;
            }
            stop = self
                .wake
                .wait_timeout(stop, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn stopped(&self) -> bool {
        *lock(&self.stop)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running measurement. Dropping it ends its threads.
pub struct Live<T>(Arc<Shared<T>>);

impl<T: Send + 'static> Live<T> {
    pub(super) fn start(
        state: T,
        changed: UnboundedSender<()>,
        work: impl FnOnce(&Arc<Shared<T>>) + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            stop: Mutex::new(false),
            wake: Condvar::new(),
            changed,
        });
        let own = shared.clone();
        std::thread::spawn(move || work(&own));
        Live(shared)
    }

    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&lock(&self.0.state))
    }

    /// Changes what is shown right away, before the next look.
    pub fn edit(&self, f: impl FnOnce(&mut T)) {
        f(&mut lock(&self.0.state));
    }

    pub fn stop(&self) {
        *lock(&self.0.stop) = true;
        self.0.wake.notify_all();
    }

    pub fn running(&self) -> bool {
        !self.0.stopped()
    }
}

impl<T> Drop for Live<T> {
    fn drop(&mut self) {
        *lock(&self.0.stop) = true;
        self.0.wake.notify_all();
    }
}

/// A small thread for one blocking call; there can be 30 of them a second.
fn brief(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(f);
}

// --- Live route ------------------------------------------------------------

#[derive(Default)]
pub struct RouteState {
    pub ip: Option<IpAddr>,
    pub route: Route,
    /// The first look at the way is over.
    pub mapped: bool,
    pub error: Option<Fault>,
}

/// Finds the way to `host` and measures every hop once a second. `owners`
/// also asks whose network each hop is in.
pub fn route(host: String, owners: bool, changed: UnboundedSender<()>) -> Live<RouteState> {
    Live::start(RouteState::default(), changed, move |s| {
        let ip = match first_address(&host) {
            Ok(ip) => ip,
            Err(e) => {
                *lock(&s.stop) = true;
                s.with(|r| r.error = Some(e));
                return;
            }
        };
        s.with(|r| r.ip = Some(ip));
        map(s, ip);
        if s.stopped() {
            return;
        }
        let naming = Arc::new(AtomicBool::new(false));
        let mut next = Instant::now();
        while s.sleep_until(next) {
            next = Instant::now() + EVERY;
            name_hops(s, owners, &naming);
            let hops = lock(&s.state).route.next_round();
            for ttl in 1..=hops {
                let s = s.clone();
                brief(move || {
                    let e = probe::echo(ip, ttl, TIMEOUT_MS);
                    if !s.stopped() {
                        s.with(|r| r.route.add_live(ttl, e.from, e.ms, e.host));
                    }
                });
            }
        }
    })
}

/// The first look: eight distances at a time, until the host answers. A
/// batch of silence ends it too, unless the host is there and only the
/// routers before it say nothing.
fn map(s: &Arc<Shared<RouteState>>, ip: IpAddr) {
    let mut ttl = 1;
    let mut there = None;
    while ttl <= MAX_HOPS && !s.stopped() {
        let last = (ttl + BATCH - 1).min(MAX_HOPS);
        let answers: Vec<(u8, Echo)> = std::thread::scope(|scope| {
            let all: Vec<_> = (ttl..=last)
                .map(|t| (t, scope.spawn(move || probe::echo(ip, t, TIMEOUT_MS))))
                .collect();
            all.into_iter()
                .filter_map(|(t, h)| Some((t, h.join().ok()?)))
                .collect()
        });
        let silent = answers.iter().all(|(_, e)| e.from.is_none());
        let reached = s.with(|r| {
            for (t, e) in &answers {
                r.route.add(*t, e.from, e.ms, e.host);
            }
            r.route.reached.is_some()
        });
        if reached {
            break;
        }
        if silent && !*there.get_or_insert_with(|| probe::echo(ip, 128, TIMEOUT_MS).host) {
            break;
        }
        ttl = last + 1;
    }
    s.with(|r| {
        r.route.trim();
        r.mapped = true;
    });
}

/// Looks up the names (and owners) of new hops, on a thread of its own: a
/// slow DNS server must not hold up the measurement.
fn name_hops(s: &Arc<Shared<RouteState>>, owners: bool, busy: &Arc<AtomicBool>) {
    let new = lock(&s.state).route.unnamed();
    if new.is_empty() || busy.swap(true, Ordering::Relaxed) {
        return;
    }
    let (s, busy) = (s.clone(), busy.clone());
    std::thread::spawn(move || {
        for ip in new {
            if s.stopped() {
                break;
            }
            let name = probe::name_of(ip);
            s.with(|r| r.route.set_name(ip, &name));
            if owners {
                let owner = probe::owner_of(ip);
                s.with(|r| r.route.set_owner(ip, &owner));
            }
        }
        busy.store(false, Ordering::Relaxed);
    });
}

fn first_address(host: &str) -> Result<IpAddr, Fault> {
    probe::resolve(host)?.first().copied().ok_or(Fault::NoName)
}

// --- Live ping -------------------------------------------------------------

#[derive(Default)]
pub struct PingState {
    pub ip: Option<IpAddr>,
    pub stats: Stats,
    /// Why the last probe failed.
    pub error: Option<Fault>,
}

/// Pings `host` once a second, or connects to its `port` when there is one
/// (for servers that ignore ping).
pub fn ping(host: String, port: Option<u16>, changed: UnboundedSender<()>) -> Live<PingState> {
    Live::start(PingState::default(), changed, move |s| {
        let ip = match first_address(&host) {
            Ok(ip) => ip,
            Err(e) => {
                *lock(&s.stop) = true;
                s.with(|p| p.error = Some(e));
                return;
            }
        };
        s.with(|p| p.ip = Some(ip));
        let mut next = Instant::now();
        while s.sleep_until(next) {
            next = Instant::now() + EVERY;
            let r = match port {
                Some(p) => probe::port(ip, p, Duration::from_millis(2000)),
                None => {
                    let e = probe::echo(ip, 128, TIMEOUT_MS);
                    e.ms.filter(|_| e.host).ok_or(Fault::TimedOut)
                }
            };
            s.with(|p| {
                p.stats.add(r.as_ref().ok().copied());
                p.error = r.err();
            });
        }
    })
}

// --- Watched servers -------------------------------------------------------

/// One round of tests: (target as written, address tried, result).
pub type Round = Vec<(String, Option<IpAddr>, Result<u32, Fault>)>;

pub struct WatchState {
    pub targets: Vec<(String, Target)>,
    every: Duration,
    /// Targets that failed once: tested again soon, before saying anything.
    pub doubts: Vec<String>,
}

/// Tests the targets every `every` seconds and hands each round to `report`.
pub fn watch(
    targets: Vec<(String, Target)>,
    every: u32,
    report: impl Fn(Online, Round) + Send + 'static,
) -> Live<WatchState> {
    let state = WatchState {
        targets,
        every: Duration::from_secs(u64::from(every)),
        doubts: Vec::new(),
    };
    let (quiet, _) = futures::channel::mpsc::unbounded();
    Live::start(state, quiet, move |s| {
        // The settings page writes each keystroke's result at once: a new
        // list starts a new watch, so wait a moment before the first test.
        let mut full = Instant::now() + Duration::from_secs(2);
        let mut soon = full;
        // Confirmed to be down: tested with the others from then on.
        let mut down: Vec<String> = Vec::new();
        while s.sleep_until(soon.min(full)) {
            let all = Instant::now() >= full;
            let (todo, every) = {
                let w = lock(&s.state);
                let todo: Vec<(String, Target)> = w
                    .targets
                    .iter()
                    .filter(|(t, _)| all || w.doubts.contains(t))
                    .cloned()
                    .collect();
                (todo, w.every)
            };
            let round: Round = std::thread::scope(|scope| {
                let jobs: Vec<_> = todo
                    .iter()
                    .map(|(text, t)| (text, scope.spawn(move || test(t))))
                    .collect();
                jobs.into_iter()
                    .filter_map(|(text, h)| {
                        let (ip, r) = h.join().ok()?;
                        Some((text.clone(), ip, r))
                    })
                    .collect()
            });
            let failed: Vec<String> = round
                .iter()
                .filter(|(_, _, r)| r.is_err())
                .map(|(t, _, _)| t.clone())
                .collect();
            down.retain(|t| failed.contains(t) || !round.iter().any(|(x, _, _)| x == t));
            let online = probe::online();
            // What failed for the first time is tested again in 10 seconds.
            let fresh = {
                let mut w = lock(&s.state);
                let (known, new): (Vec<_>, Vec<_>) = failed
                    .into_iter()
                    .filter(|t| !down.contains(t))
                    .partition(|t| w.doubts.contains(t));
                // Only what is counted: see `counts`.
                down.extend(
                    known
                        .into_iter()
                        .filter(|t| round.iter().any(|(x, ip, _)| x == t && counts(online, *ip))),
                );
                w.doubts = new;
                !w.doubts.is_empty()
            };
            if s.stopped() {
                return;
            }
            report(online, round);
            let now = Instant::now();
            if all {
                full = now + every;
            }
            soon = if fresh {
                now + Duration::from_secs(10)
            } else {
                full
            };
        }
    })
}

fn test(t: &Target) -> (Option<IpAddr>, Result<u32, Fault>) {
    let host = match t {
        Target::Ping(h) | Target::Port(h, _) => h.clone(),
        Target::Web(url) => match keywright_core::tools::web(url) {
            Some(w) => w.host,
            None => return (None, Err(Fault::NoName)),
        },
    };
    let ip = match first_address(&host) {
        Ok(ip) => ip,
        Err(e) => return (None, Err(e)),
    };
    let r = match t {
        Target::Ping(_) => {
            // Three tries: Wi-Fi loses a packet now and then.
            (0..3)
                .find_map(|_| {
                    let e = probe::echo(ip, 128, TIMEOUT_MS);
                    e.ms.filter(|_| e.host)
                })
                .ok_or(Fault::TimedOut)
        }
        Target::Port(_, p) => probe::port(ip, *p, Duration::from_secs(4)),
        Target::Web(url) => probe::page(url),
    };
    (Some(ip), r)
}
