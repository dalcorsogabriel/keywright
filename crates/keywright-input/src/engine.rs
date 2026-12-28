//! The keyboard state machine.
//!
//! The engine is pure: it receives timestamped key events and returns what to
//! do with each one. It never touches the OS, so every behavior (tap-hold
//! timing, layers, key-up consistency) is tested with scripted events.
//!
//! Contract with the platform layer (`keywright-input-win`):
//! * Call [`Engine::process`] for every physical key event (never for events
//!   Keywright injected itself) and apply the returned [`Step`].
//! * When [`Engine::next_deadline`] is `Some(t)`, call [`Engine::tick`] at `t`.
//! * Call [`Engine::release_all`] when input may have been lost (hook
//!   reinstalled, session locked, sleep), to avoid stuck keys.

use std::collections::{HashMap, HashSet};

use crate::binding::{Binding, Chord, DualRole, Hold, HoldPolicy, LayerId, Tap};
use crate::config::Keymap;
use crate::key::Key;

/// The action that pauses and resumes Keywright's keyboard features.
pub const PAUSE_COMMAND: &str = "core.toggle_pause";

/// A physical key event. `time` is in milliseconds from any fixed origin.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub down: bool,
    pub time: u64,
}

impl KeyEvent {
    pub fn down(key: Key, time: u64) -> KeyEvent {
        KeyEvent {
            key,
            down: true,
            time,
        }
    }
    pub fn up(key: Key, time: u64) -> KeyEvent {
        KeyEvent {
            key,
            down: false,
            time,
        }
    }
}

/// What the platform layer must do after an event (or a tick).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Let the original event through unchanged. When false it is swallowed.
    pub pass: bool,
    /// Key events to inject, in order: `(key, down)`.
    pub keys: Vec<(Key, bool)>,
    /// Actions to run, in order. Never executed inside the hook.
    pub commands: Vec<String>,
}

/// How a key that is down was handled, so its release does the matching thing
/// even if layers changed in between.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Route {
    Passed,
    Remapped(Key),
    Swallowed,
    HoldLayer(LayerId),
    HoldModifier(Key),
    Momentary(LayerId),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Activation {
    HeldBy(Key),
    Toggled,
}

#[derive(Debug)]
struct Pending {
    key: Key,
    dual: DualRole,
    deadline: u64,
    shifted: bool,
    buffer: Vec<KeyEvent>,
}

#[derive(Default)]
struct Out {
    keys: Vec<(Key, bool)>,
    commands: Vec<String>,
}

impl Out {
    fn key(&mut self, key: Key, down: bool) {
        self.keys.push((key, down));
    }
}

pub struct Engine {
    keymap: Keymap,
    active: Vec<(LayerId, Activation)>,
    routes: HashMap<Key, Route>,
    pending: Option<Pending>,
    /// Keys physically down right now, as seen by `process`.
    physical: HashSet<Key>,
    paused: bool,
    /// Lower-case exe name of the focused app, for `Keymap::apps`.
    app: Option<String>,
    /// A double-tap key that went down alone: (key, time).
    tap_down: Option<(Key, u64)>,
    /// The last clean tap of a double-tap key: (key, release time).
    last_tap: Option<(Key, u64)>,
}

impl Engine {
    pub fn new(keymap: Keymap) -> Engine {
        Engine {
            keymap,
            active: Vec::new(),
            routes: HashMap::new(),
            pending: None,
            physical: HashSet::new(),
            paused: false,
            app: None,
            tap_down: None,
            last_tap: None,
        }
    }

    /// Tells the engine which app has focus (per-app remaps).
    pub fn set_app(&mut self, exe: Option<&str>) {
        self.app = exe.map(str::to_lowercase);
    }

    /// Whether the named layer is active right now.
    pub fn layer_active(&self, name: &str) -> bool {
        self.active
            .iter()
            .any(|(id, _)| self.keymap.layers[*id].name == name)
    }

    /// Whether the named layer is active, or a key that will hold it is down
    /// and still undecided (used to read "Hyper+key" when recording a
    /// shortcut).
    pub fn layer_engaged(&self, name: &str) -> bool {
        self.layer_active(name)
            || self.pending.as_ref().is_some_and(|p| match p.dual.hold {
                Hold::Layer(l) => self.keymap.layers[l].name == name,
                Hold::Modifier(_) => false,
            })
    }

    /// Drops an undecided dual-role key without tapping it: its release is
    /// swallowed. Used after a shortcut was captured for the settings window.
    pub fn abandon_pending(&mut self) {
        if let Some(p) = self.pending.take() {
            self.routes.insert(p.key, Route::Swallowed);
        }
    }

    /// Keys physically held right now.
    pub fn is_down(&self, key: Key) -> bool {
        self.physical.contains(&key)
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Swaps in a new keymap (hot reload). Keys currently down keep the
    /// behavior they started with until released.
    pub fn set_keymap(&mut self, keymap: Keymap) -> Step {
        let step = self.release_all();
        self.keymap = keymap;
        step
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    /// Names of the layers active right now, bottom to top.
    pub fn active_layers(&self) -> Vec<&str> {
        self.active
            .iter()
            .map(|(id, _)| self.keymap.layers[*id].name.as_str())
            .collect()
    }

    /// When the engine needs [`Engine::tick`] to be called.
    pub fn next_deadline(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.deadline)
    }

    /// Handles one physical key event.
    pub fn process(&mut self, ev: KeyEvent) -> Step {
        let repeat = ev.down && self.physical.contains(&ev.key);
        if ev.down {
            self.physical.insert(ev.key);
        } else {
            self.physical.remove(&ev.key);
        }
        let mut out = Out::default();
        self.advance(ev.time, &mut out);
        self.feed(ev, &mut out);
        if !repeat {
            self.double_tap(ev, &mut out);
        }
        let pass = out.keys == [(ev.key, ev.down)];
        Step {
            pass,
            keys: if pass { Vec::new() } else { out.keys },
            commands: out.commands,
        }
    }

    /// Lets time pass: resolves a dual-role key whose tapping term ran out.
    pub fn tick(&mut self, now: u64) -> Step {
        let mut out = Out::default();
        self.advance(now, &mut out);
        Step {
            pass: false,
            keys: out.keys,
            commands: out.commands,
        }
    }

    /// Windows itself got the press of this key, and has its release coming.
    pub fn reached(&self, key: Key) -> bool {
        self.routes.get(&key) == Some(&Route::Passed)
    }

    /// The release of a key that had reached Windows was never seen: from
    /// here on it is up.
    pub fn lost(&mut self, key: Key) {
        if self.reached(key) {
            self.routes.remove(&key);
            self.physical.remove(&key);
            self.tap_down = None;
            self.last_tap = None;
        }
    }

    /// The keys go to somebody else from now on, their releases included (a
    /// window of an administrator, the lock screen). Lets go of what Keywright
    /// holds on the user's behalf; what Windows got directly is its own to
    /// release, and may still be down.
    pub fn leave(&mut self) -> Step {
        self.routes.retain(|_, r| *r != Route::Passed);
        self.release_all()
    }

    /// Forgets all state and releases every key Keywright is holding down on
    /// the user's behalf. Use after the hook was reinstalled or input was lost.
    pub fn release_all(&mut self) -> Step {
        let mut out = Out::default();
        // Nothing was emitted yet for an undecided key or the presses buffered
        // behind it, so dropping them is the safe direction.
        self.pending = None;
        let mut routes: Vec<(Key, Route)> = self.routes.drain().collect();
        routes.sort_by_key(|(k, _)| *k);
        for (key, route) in routes {
            match route {
                Route::Passed => out.key(key, false),
                Route::Remapped(k) | Route::HoldModifier(k) => out.key(k, false),
                Route::Swallowed | Route::HoldLayer(_) | Route::Momentary(_) => {}
            }
        }
        self.active.retain(|(_, a)| *a == Activation::Toggled);
        self.physical.clear();
        self.tap_down = None;
        self.last_tap = None;
        Step {
            pass: false,
            keys: out.keys,
            commands: out.commands,
        }
    }

    /// Tracks lone taps of the `[double_tap]` keys. A tap is clean when the
    /// key went down with no other key held, nothing else went down before
    /// its release, and it was short. Two clean taps of the same key close
    /// together run the action. The taps pass through untouched.
    fn double_tap(&mut self, ev: KeyEvent, out: &mut Out) {
        if self.keymap.double_tap.is_empty() || self.paused {
            self.tap_down = None;
            self.last_tap = None;
            return;
        }
        let window = u64::from(self.keymap.double_tap_ms);
        if ev.down {
            let alone = self.physical.len() == 1;
            if alone && self.keymap.double_tap.contains_key(&ev.key) {
                if self.last_tap.is_some_and(|(k, _)| k != ev.key) {
                    self.last_tap = None;
                }
                self.tap_down = Some((ev.key, ev.time));
            } else {
                self.tap_down = None;
                self.last_tap = None;
            }
            return;
        }
        let Some((key, down_at)) = self.tap_down else {
            return;
        };
        if key != ev.key {
            return;
        }
        self.tap_down = None;
        if ev.time.saturating_sub(down_at) > window {
            self.last_tap = None;
            return;
        }
        match self.last_tap {
            Some((k, up_at)) if k == key && down_at.saturating_sub(up_at) <= window => {
                self.last_tap = None;
                if let Some(cmd) = self.keymap.double_tap.get(&key).cloned() {
                    self.command(&cmd, out);
                }
            }
            _ => self.last_tap = Some((key, ev.time)),
        }
    }

    fn advance(&mut self, now: u64, out: &mut Out) {
        if self.pending.as_ref().is_some_and(|p| now >= p.deadline) {
            self.resolve_hold(out);
        }
    }

    fn feed(&mut self, ev: KeyEvent, out: &mut Out) {
        if let Some(p) = self.pending.as_mut() {
            if ev.key == p.key {
                if ev.down {
                    return; // auto-repeat of the undecided key
                }
                let p = self.pending.take().expect("checked above");
                self.emit_tap(&p, out);
                self.replay(p.buffer, out);
                return;
            }
            p.buffer.push(ev);
            let resolve = match p.dual.policy {
                HoldPolicy::HoldOnOtherPress => ev.down,
                HoldPolicy::Permissive => {
                    !ev.down && p.buffer.iter().any(|e| e.down && e.key == ev.key)
                }
                HoldPolicy::Timeout => false,
            };
            if resolve {
                self.resolve_hold(out);
            }
            return;
        }
        self.handle(ev, out);
    }

    fn replay(&mut self, events: Vec<KeyEvent>, out: &mut Out) {
        for ev in events {
            self.feed(ev, out);
        }
    }

    fn resolve_hold(&mut self, out: &mut Out) {
        let Some(p) = self.pending.take() else { return };
        match p.dual.hold {
            Hold::Layer(layer) => {
                self.active.push((layer, Activation::HeldBy(p.key)));
                self.routes.insert(p.key, Route::HoldLayer(layer));
            }
            Hold::Modifier(m) => {
                out.key(m, true);
                self.routes.insert(p.key, Route::HoldModifier(m));
            }
        }
        self.replay(p.buffer, out);
    }

    fn emit_tap(&mut self, p: &Pending, out: &mut Out) {
        let tap = match (&p.dual.tap_shifted, p.shifted) {
            (Some(t), true) => t,
            _ => &p.dual.tap,
        };
        match tap {
            Tap::Key(k) => {
                out.key(*k, true);
                out.key(*k, false);
            }
            Tap::Chord(c) => self.emit_chord(c, out),
            Tap::Command(c) => self.command(c, out),
            Tap::Nothing => {}
        }
    }

    fn handle(&mut self, ev: KeyEvent, out: &mut Out) {
        if !ev.down {
            match self.routes.remove(&ev.key) {
                None | Some(Route::Passed) => out.key(ev.key, false),
                Some(Route::Remapped(k)) | Some(Route::HoldModifier(k)) => out.key(k, false),
                Some(Route::Swallowed) => {}
                Some(Route::HoldLayer(layer)) | Some(Route::Momentary(layer)) => {
                    self.active
                        .retain(|a| *a != (layer, Activation::HeldBy(ev.key)));
                }
            }
            return;
        }

        // Auto-repeat: the key is already down, repeat what its press did.
        if let Some(route) = self.routes.get(&ev.key) {
            match *route {
                Route::Passed => out.key(ev.key, true),
                Route::Remapped(k) => out.key(k, true),
                _ => {}
            }
            return;
        }

        let route = match self.lookup(ev.key) {
            None => {
                out.key(ev.key, true);
                Route::Passed
            }
            Some(Binding::Remap(k)) => {
                out.key(k, true);
                Route::Remapped(k)
            }
            Some(Binding::Chord(c)) => {
                self.emit_chord(&c, out);
                Route::Swallowed
            }
            Some(Binding::Command(c)) => {
                self.command(&c, out);
                Route::Swallowed
            }
            Some(Binding::Block) => Route::Swallowed,
            Some(Binding::Momentary(layer)) => {
                self.active.push((layer, Activation::HeldBy(ev.key)));
                Route::Momentary(layer)
            }
            Some(Binding::Toggle(layer)) => {
                if let Some(i) = self
                    .active
                    .iter()
                    .position(|a| *a == (layer, Activation::Toggled))
                {
                    self.active.remove(i);
                } else {
                    self.active.push((layer, Activation::Toggled));
                }
                Route::Swallowed
            }
            Some(Binding::DualRole(dual)) => {
                let term = dual.term_ms.unwrap_or(self.keymap.tapping_term_ms);
                self.pending = Some(Pending {
                    key: ev.key,
                    deadline: ev.time + u64::from(term),
                    shifted: self.physical.iter().any(|k| k.is_shift()),
                    dual,
                    buffer: Vec::new(),
                });
                return; // no route until it resolves
            }
        };
        self.routes.insert(ev.key, route);
    }

    /// The binding of `key` given the active layers (topmost first).
    fn lookup(&self, key: Key) -> Option<Binding> {
        if self.paused {
            return self.lookup_paused(key);
        }
        let shift = self.physical.iter().any(|k| k.is_shift());
        for (layer, _) in self.active.iter().rev() {
            let l = &self.keymap.layers[*layer];
            // Most specific first: Shift beats plain, the focused app beats
            // everywhere.
            let app = self.app.as_ref().and_then(|a| l.apps.get(a));
            if shift
                && let Some(b) = app
                    .and_then(|a| a.shifted.get(&key))
                    .or_else(|| l.shifted.get(&key))
            {
                return Some(b.clone());
            }
            if let Some(b) = app.and_then(|a| a.map.get(&key)) {
                return Some(b.clone());
            }
            if let Some(b) = l.map.get(&key) {
                return Some(b.clone());
            }
            if key.is_modifier() || l.fallthrough {
                continue;
            }
            return Some(Binding::Block);
        }
        if let Some(app) = &self.app
            && let Some(map) = self.keymap.apps.get(app)
            && let Some(b) = map.get(&key)
        {
            return Some(b.clone());
        }
        self.keymap.base.get(&key).cloned()
    }

    /// While paused the keyboard behaves stock, except for the path that
    /// resumes: a dual-role key holding a layer that has the pause command.
    fn lookup_paused(&self, key: Key) -> Option<Binding> {
        for (layer, _) in self.active.iter().rev() {
            if let Some(b @ Binding::Command(c)) = self.keymap.layers[*layer].map.get(&key)
                && c == PAUSE_COMMAND
            {
                return Some(b.clone());
            }
        }
        match self.keymap.base.get(&key) {
            Some(Binding::DualRole(d)) => match d.hold {
                Hold::Layer(l) if self.layer_has_pause(l) => Some(Binding::DualRole(DualRole {
                    tap: Tap::Key(key),
                    tap_shifted: None,
                    ..d.clone()
                })),
                _ => None,
            },
            _ => None,
        }
    }

    fn layer_has_pause(&self, layer: LayerId) -> bool {
        self.keymap.layers[layer]
            .map
            .values()
            .any(|b| matches!(b, Binding::Command(c) if c == PAUSE_COMMAND))
    }

    fn emit_chord(&self, chord: &Chord, out: &mut Out) {
        // Modifiers the user is already holding (and that reached Windows)
        // are left alone, so we don't release them under their finger.
        let held =
            |m: &Key| self.physical.contains(m) && self.routes.get(m) == Some(&Route::Passed);
        let mods: Vec<Key> = chord.mods.iter().copied().filter(|m| !held(m)).collect();
        for m in &mods {
            out.key(*m, true);
        }
        out.key(chord.key, true);
        out.key(chord.key, false);
        for m in mods.iter().rev() {
            out.key(*m, false);
        }
    }

    fn command(&mut self, cmd: &str, out: &mut Out) {
        if cmd == PAUSE_COMMAND {
            self.paused = !self.paused;
        }
        out.commands.push(cmd.to_string());
    }
}
