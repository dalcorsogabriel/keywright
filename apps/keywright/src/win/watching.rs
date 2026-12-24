//! Keeps the watch on the user's servers in step with the settings, and
//! says when one goes down or comes back.

use std::collections::HashMap;

use gpui_kit::*;
use keywright_core::watch::{self as model, Change, Online, State, duration};

use super::app::{Event, Keywright, now_secs};
use super::live::{self, Live, Round, WatchState};
use super::tasks::Done;
use super::tray::Balloon;

#[derive(Default)]
pub struct Watching {
    live: Option<Live<WatchState>>,
    /// What the thread was started with.
    key: Option<(Vec<String>, u32)>,
    states: HashMap<String, State>,
    /// This PC has no network, so nothing is counted.
    pub offline: bool,
}

impl Watching {
    pub fn state(&self, target: &str) -> Option<&State> {
        self.states.get(target)
    }

    /// How many are down right now.
    pub fn down(&self) -> usize {
        self.states.values().filter(|s| s.up == Some(false)).count()
    }
}

/// Starts, restarts or stops the watch when the settings changed.
pub fn sync(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let cfg = &st.settings.network.watch;
    let targets: Vec<(String, model::Target)> = cfg
        .items
        .iter()
        .filter_map(|i| Some((i.target.clone(), model::target(&i.target)?)))
        .collect();
    let on = cfg.enabled && !targets.is_empty();
    let key = on.then(|| {
        (
            targets.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>(),
            cfg.every,
        )
    });
    if st.watch.key == key {
        return;
    }
    let w = &mut st.watch;
    if !on {
        *w = Watching::default(); // drops the thread
        return;
    }
    w.states.retain(|t, _| targets.iter().any(|(x, _)| x == t));
    let events = st.events.clone();
    w.live = Some(live::watch(targets, cfg.every, move |online, round| {
        let _ = events.unbounded_send(Event::Task(Done::Watched(online, round)));
    }));
    w.key = key;
}

pub fn tested(online: Online, round: Round, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if st.watch.live.is_none() {
        return; // turned off meanwhile
    }
    let pt = st.pt();
    let now = now_secs();
    st.watch.offline = online == Online::No;
    let mut news = Vec::new();
    for (target, ip, result) in round {
        if result.is_err() && !model::counts(online, ip) {
            continue;
        }
        let Some(item) = st
            .settings
            .network
            .watch
            .items
            .iter()
            .find(|i| i.target == target)
        else {
            continue;
        };
        let change = st.watch.states.entry(target).or_default().add(now, result);
        if let Some(c) = change {
            news.push((item.label().to_string(), c));
        }
    }
    let (mut down, mut back) = (Vec::new(), Vec::new());
    for (name, c) in news {
        match c {
            Change::Down(why) => down.push((name, why.text(pt))),
            Change::Up(secs) => back.push((name, duration(secs))),
        }
    }
    let names = |list: &[(String, String)]| -> String {
        let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
        names.join(", ")
    };
    let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
    // Several at once become one message: Windows shows only the last. Names
    // stay out of the log.
    if !back.is_empty() {
        st.log.line(&format!("watch: {} back", back.len()));
        let text = match &back[..] {
            [(name, away)] => {
                format!("{name} {} {away}", tr("is back after", "voltou depois de"))
            }
            many => format!("{} {}", tr("Back:", "Voltaram:"), names(many)),
        };
        st.tray.balloon(Balloon::Info, "Keywright", &text);
    }
    if !down.is_empty() {
        st.log.line(&format!("watch: {} down", down.len()));
        let text = match &down[..] {
            [(name, why)] => format!("{name} {}: {why}", tr("is down", "está fora do ar")),
            many => format!("{} {}", tr("Down:", "Fora do ar:"), names(many)),
        };
        st.tray.balloon(Balloon::Error, "Keywright", &text);
    }
}
