//! What the blocks of the Home page show, read once a second while that page
//! is open: counters Windows keeps anyway. Nothing here uses the network.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use keywright_core::net::{Kind, Meter, main_adapter};
use keywright_core::sys::Battery;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use super::audio::{self, Mixer};
use super::live::Live;
use super::{net, power, probe};

const EVERY: Duration = Duration::from_secs(1);
/// Seconds of traffic in the chart.
pub const LOG: usize = 60;

/// What somebody shows; the rest is not read.
#[derive(Clone, Default)]
pub struct Wants(Arc<AtomicU8>);

impl Wants {
    const NET: u8 = 1;
    const SOUND: u8 = 2;
    const PC: u8 = 4;

    pub fn set(&self, net: bool, sound: bool, pc: bool) {
        let bit = |on: bool, b: u8| if on { b } else { 0 };
        let v = bit(net, Self::NET) | bit(sound, Self::SOUND) | bit(pc, Self::PC);
        self.0.store(v, Ordering::Relaxed);
    }

    fn has(&self, b: u8) -> bool {
        self.0.load(Ordering::Relaxed) & b != 0
    }
}

#[derive(Default)]
pub struct Pulse {
    /// The connection in use: its name and what it is.
    pub link: Option<(String, Kind)>,
    /// Bytes a second.
    pub down: f32,
    pub up: f32,
    pub log: VecDeque<f32>,
    /// None: no sound device.
    pub mixer: Option<Mixer>,
    pub mic_muted: Option<bool>,
    pub battery: Option<Battery>,
    /// Share of the processor in use, in percent.
    pub cpu: Option<u8>,
    pub memory: u8,
    /// The first look is over.
    pub ready: bool,
}

/// Bytes an adapter received and sent since it came up.
fn counters(index: u32) -> Option<(u64, u64)> {
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: index,
        ..Default::default()
    };
    // SAFETY: valid row with the index set, as the call asks.
    let r = unsafe { GetIfEntry2(&mut row) };
    (r.0 == 0).then_some((row.InOctets, row.OutOctets))
}

/// (idle, total) processor time.
fn times() -> Option<(u64, u64)> {
    let (mut idle, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: valid out pointers.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let n = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    // Kernel time includes the idle time.
    Some((n(idle), n(kernel) + n(user)))
}

fn memory_load() -> u8 {
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: struct with its length set.
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => m.dwMemoryLoad.min(100) as u8,
        Err(_) => 0,
    }
}

/// Reads until the handle is dropped. `window` is the one that shows it:
/// nothing is read while nobody can see it.
pub fn start(
    window: isize,
    system_sounds: &'static str,
    wants: Wants,
    changed: UnboundedSender<()>,
) -> Live<Pulse> {
    Live::start(Pulse::default(), changed, move |s| {
        audio::init_com();
        let mut meter = Meter::default();
        let mut adapter: Option<(u32, String, Kind)> = None;
        let mut cpu = times();
        let mut seen = Instant::now();
        let mut next = Instant::now();
        let mut n = 0u32;
        while s.sleep_until(next) {
            next = Instant::now() + EVERY;
            if crate::ui::out_of_sight(window) {
                continue;
            }
            // The connection, the charge and the sounds change slowly.
            let (net, sounds, pc) = (
                wants.has(Wants::NET),
                wants.has(Wants::SOUND),
                wants.has(Wants::PC),
            );
            if net && n.is_multiple_of(10) {
                let list = net::adapters();
                adapter = main_adapter(&list).map(|a| (a.index, a.name.clone(), a.kind));
            }
            let battery = (pc && n.is_multiple_of(20)).then(power::battery);
            let sound = (sounds && n.is_multiple_of(3))
                .then(|| (audio::read(system_sounds).ok(), audio::mic_muted()));
            let secs = seen.elapsed().as_secs_f32();
            seen = Instant::now();
            let speed = if !net {
                None
            } else if probe::made_up() {
                let wave = (n as f32 / 6.0).sin() + (n as f32 / 2.3).cos() * 0.4;
                Some((3_000_000.0 + 1_300_000.0 * wave, 240_000.0))
            } else {
                adapter
                    .as_ref()
                    .and_then(|(i, ..)| Some((*i, counters(*i)?)))
                    .and_then(|(i, (got, sent))| meter.add(i, got, sent, secs))
            };
            let now = times();
            let busy = cpu.zip(now).and_then(|((i0, t0), (i1, t1))| {
                let (idle, total) = (i1.saturating_sub(i0), t1.saturating_sub(t0));
                (total > 0).then(|| (100 - (idle * 100 / total).min(100)) as u8)
            });
            cpu = now;
            let memory = memory_load();
            let link = adapter
                .as_ref()
                .map(|(_, name, kind)| (name.clone(), *kind));
            s.with(|p| {
                p.link = link;
                (p.down, p.up) = speed.unwrap_or_default();
                p.log.push_back(p.down);
                while p.log.len() > LOG {
                    p.log.pop_front();
                }
                if let Some(b) = battery {
                    p.battery = b;
                }
                if let Some((mixer, mic)) = sound {
                    p.mixer = mixer;
                    p.mic_muted = mic;
                }
                p.cpu = busy;
                p.memory = memory;
                p.ready = true;
            });
            n += 1;
        }
    })
}
