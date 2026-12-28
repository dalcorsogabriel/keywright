//! Behavior tests for the keyboard engine, written as scripted key events.

use std::collections::HashSet;

use keywright_input::config::DEFAULT_KEYS_TOML;
use keywright_input::{Engine, Key, KeyEvent, Keymap, Step, keys::*};

fn engine() -> Engine {
    Engine::new(Keymap::default_keymap())
}

fn engine_with(toml: &str) -> Engine {
    Engine::new(Keymap::from_toml(toml).unwrap())
}

fn dn(e: &mut Engine, k: Key, t: u64) -> Step {
    e.process(KeyEvent::down(k, t))
}
fn up(e: &mut Engine, k: Key, t: u64) -> Step {
    e.process(KeyEvent::up(k, t))
}

fn pass() -> Step {
    Step {
        pass: true,
        ..Step::default()
    }
}
fn swallow() -> Step {
    Step::default()
}
fn emit(keys: &[(Key, bool)]) -> Step {
    Step {
        pass: false,
        keys: keys.to_vec(),
        commands: vec![],
    }
}
fn cmd(c: &str) -> Step {
    Step {
        pass: false,
        keys: vec![],
        commands: vec![c.to_string()],
    }
}

#[test]
fn unbound_keys_pass_through_untouched() {
    let mut e = engine();
    assert_eq!(dn(&mut e, A, 0), pass());
    assert_eq!(up(&mut e, A, 10), pass());
}

#[test]
fn caps_tap_is_escape() {
    let mut e = engine();
    assert_eq!(dn(&mut e, CAPS, 0), swallow());
    assert_eq!(e.next_deadline(), Some(200));
    assert_eq!(up(&mut e, CAPS, 80), emit(&[(ESC, true), (ESC, false)]));
    assert_eq!(e.next_deadline(), None);
}

#[test]
fn shift_caps_tap_is_real_caps_lock() {
    let mut e = engine();
    assert_eq!(dn(&mut e, LSHIFT, 0), pass());
    assert_eq!(dn(&mut e, CAPS, 10), swallow());
    assert_eq!(up(&mut e, CAPS, 60), emit(&[(CAPS, true), (CAPS, false)]));
    assert_eq!(up(&mut e, LSHIFT, 70), pass());
}

#[test]
fn hyper_h_acts_as_left_arrow_with_autorepeat() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    // Hold-on-other-press: H resolves Hyper immediately.
    assert_eq!(dn(&mut e, H, 30), emit(&[(LEFT, true)]));
    assert_eq!(e.active_layers(), vec!["hyper"]);
    assert_eq!(dn(&mut e, H, 300), emit(&[(LEFT, true)])); // auto-repeat
    assert_eq!(up(&mut e, H, 320), emit(&[(LEFT, false)]));
    assert_eq!(up(&mut e, CAPS, 400), swallow());
    assert!(e.active_layers().is_empty());
}

#[test]
fn hyper_never_sends_office_key_modifiers() {
    let mut e = engine();
    let all = [
        dn(&mut e, CAPS, 0),
        dn(&mut e, SPACE, 20),
        up(&mut e, SPACE, 40),
        up(&mut e, CAPS, 60),
    ];
    for step in &all {
        for (k, _) in &step.keys {
            assert!(!k.is_modifier(), "Hyper leaked modifier {k:?}");
        }
    }
    assert_eq!(all[1], cmd("palette.open"));
}

#[test]
fn shift_still_works_inside_hyper_for_selection() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    assert_eq!(dn(&mut e, LSHIFT, 20), pass()); // modifiers fall through
    assert_eq!(dn(&mut e, L, 30), emit(&[(RIGHT, true)]));
    assert_eq!(up(&mut e, L, 50), emit(&[(RIGHT, false)]));
    assert_eq!(up(&mut e, LSHIFT, 60), pass());
}

#[test]
fn unbound_keys_are_swallowed_while_hyper_is_held() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    assert_eq!(dn(&mut e, Z, 20), swallow());
    assert_eq!(up(&mut e, Z, 30), swallow());
}

#[test]
fn holding_caps_past_the_term_without_keys_types_nothing() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    assert_eq!(e.tick(199), swallow());
    assert_eq!(e.tick(200), swallow()); // resolves to Hyper, emits nothing
    assert_eq!(e.active_layers(), vec!["hyper"]);
    assert_eq!(up(&mut e, CAPS, 900), swallow());
    assert!(e.active_layers().is_empty());
}

#[test]
fn release_follows_the_press_even_if_the_layer_is_gone() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    dn(&mut e, J, 20); // Down arrow pressed
    up(&mut e, CAPS, 40); // Hyper released first
    assert_eq!(
        up(&mut e, J, 60),
        emit(&[(DOWN, false)]),
        "must release Down, not J"
    );
}

#[test]
fn chord_keeps_modifiers_the_user_is_holding() {
    let mut e = engine_with(
        r#"
        schema_version = 1
        [base]
        caps = { tap = "esc", hold = "layer:hyper" }
        [layers.hyper]
        t = "ctrl+shift+t"
        "#,
    );
    assert_eq!(dn(&mut e, LCTRL, 0), pass());
    dn(&mut e, CAPS, 10);
    assert_eq!(
        dn(&mut e, T, 20),
        emit(&[(LSHIFT, true), (T, true), (T, false), (LSHIFT, false)])
    );
}

const HOME_ROW: &str = r#"
schema_version = 1
[base]
f = { tap = "f", hold = "lctrl", policy = "permissive" }
"#;

#[test]
fn permissive_rollover_types_both_letters_in_order() {
    let mut e = engine_with(HOME_ROW);
    let j = Key::from_name("j").unwrap();
    let f = Key::from_name("f").unwrap();
    assert_eq!(dn(&mut e, f, 0), swallow());
    assert_eq!(dn(&mut e, j, 30), swallow()); // buffered
    assert_eq!(up(&mut e, f, 50), emit(&[(f, true), (f, false), (j, true)]));
    assert_eq!(up(&mut e, j, 70), pass());
}

#[test]
fn permissive_press_and_release_inside_becomes_hold() {
    let mut e = engine_with(HOME_ROW);
    let f = Key::from_name("f").unwrap();
    dn(&mut e, f, 0);
    dn(&mut e, C, 30);
    assert_eq!(
        up(&mut e, C, 60),
        emit(&[(LCTRL, true), (C, true), (C, false)])
    );
    assert_eq!(up(&mut e, f, 90), emit(&[(LCTRL, false)]));
}

#[test]
fn timeout_policy_waits_for_the_term() {
    let mut e = engine_with(
        r#"
        schema_version = 1
        tapping_term_ms = 150
        [base]
        a = { tap = "a", hold = "lshift", policy = "timeout" }
        "#,
    );
    dn(&mut e, A, 0);
    assert_eq!(dn(&mut e, X, 20), swallow());
    assert_eq!(up(&mut e, X, 40), swallow());
    assert_eq!(e.tick(150), emit(&[(LSHIFT, true), (X, true), (X, false)]));
    assert_eq!(up(&mut e, A, 200), emit(&[(LSHIFT, false)]));
}

#[test]
fn event_after_deadline_resolves_hold_first() {
    let mut e = engine_with(HOME_ROW);
    let f = Key::from_name("f").unwrap();
    dn(&mut e, f, 0);
    // No tick arrived (timer late); the next event is past the deadline.
    assert_eq!(dn(&mut e, X, 500), emit(&[(LCTRL, true), (X, true)]));
}

#[test]
fn toggle_and_momentary_layers() {
    let mut e = engine_with(
        r#"
        schema_version = 1
        [base]
        grave = "toggle:nav"
        tab = "layer:num"
        [layers.nav]
        fallthrough = true
        h = "left"
        [layers.num]
        j = "1"
        "#,
    );
    let grave = Key::from_name("grave").unwrap();
    let one = Key::from_name("1").unwrap();
    dn(&mut e, grave, 0);
    up(&mut e, grave, 10);
    assert_eq!(dn(&mut e, H, 20), emit(&[(LEFT, true)]));
    up(&mut e, H, 30);
    assert_eq!(dn(&mut e, A, 40), pass(), "nav falls through");
    up(&mut e, A, 50);
    dn(&mut e, TAB, 60);
    assert_eq!(dn(&mut e, J, 70), emit(&[(one, true)]));
    up(&mut e, J, 80);
    up(&mut e, TAB, 90);
    assert_eq!(e.active_layers(), vec!["nav"]);
    dn(&mut e, grave, 100);
    assert!(e.active_layers().is_empty());
}

#[test]
fn pause_makes_the_keyboard_stock_except_the_resume_path() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    assert_eq!(dn(&mut e, ESC, 20), cmd("core.toggle_pause"));
    up(&mut e, ESC, 30);
    up(&mut e, CAPS, 40);
    assert!(e.is_paused());

    // Paused: CapsLock tap is a real Caps Lock, Hyper+H types h.
    dn(&mut e, CAPS, 100);
    assert_eq!(up(&mut e, CAPS, 150), emit(&[(CAPS, true), (CAPS, false)]));
    dn(&mut e, CAPS, 200);
    assert_eq!(dn(&mut e, H, 220), pass()); // stock h, not reinjected
    assert_eq!(up(&mut e, H, 230), pass());

    // Hyper+Esc still resumes.
    assert_eq!(dn(&mut e, ESC, 240), cmd("core.toggle_pause"));
    up(&mut e, ESC, 250);
    up(&mut e, CAPS, 260);
    assert!(!e.is_paused());
}

#[test]
fn release_all_frees_everything_held_on_our_behalf() {
    let mut e = engine_with(HOME_ROW);
    let f = Key::from_name("f").unwrap();
    dn(&mut e, f, 0);
    e.tick(500); // f is now a held Ctrl
    dn(&mut e, A, 510); // passed through
    let step = e.release_all();
    assert_eq!(step.keys, vec![(A, false), (LCTRL, false)]);
    // A late release for keys we forgot is passed harmlessly.
    assert_eq!(up(&mut e, f, 600), pass());
}

#[test]
fn nested_dual_role_keys_keep_event_order() {
    let mut e = engine_with(
        r#"
        schema_version = 1
        [base]
        caps = { tap = "esc", hold = "layer:hyper", policy = "permissive" }
        a = { tap = "a", hold = "lshift", policy = "permissive" }
        [layers.hyper]
        h = "left"
        "#,
    );
    dn(&mut e, CAPS, 0);
    dn(&mut e, A, 10);
    dn(&mut e, H, 20);
    // Releasing caps first: it was a tap, then `a` and `h` replay in order;
    // `a` becomes pending again and `h` waits behind it.
    let s = up(&mut e, CAPS, 30);
    assert_eq!(s.keys, vec![(ESC, true), (ESC, false)]);
    let s = up(&mut e, A, 40);
    assert_eq!(s.keys, vec![(A, true), (A, false), (H, true)]);
}

#[test]
fn default_keys_reserve_the_owners_shortcuts() {
    // Alt+Space, Win+V, Win+J, Ctrl+Alt+G must never be produced by defaults.
    let km = Keymap::from_toml(DEFAULT_KEYS_TOML).unwrap();
    let forbidden = ["alt+space", "win+v", "win+j", "ctrl+alt+g"];
    for f in forbidden {
        assert!(!DEFAULT_KEYS_TOML.contains(f), "{f} in defaults");
    }
    assert!(
        km.base.keys().all(|k| !k.is_modifier()),
        "defaults don't remap modifiers"
    );
}

/// Simulates what Windows sees (keys passed or injected) and checks that after
/// every key is released and time has passed, nothing is left held down.
#[test]
fn random_sequences_never_leave_keys_stuck() {
    let km = Keymap::from_toml(
        r#"
        schema_version = 1
        tapping_term_ms = 120
        [base]
        caps = { tap = "esc", tap_shifted = "caps", hold = "layer:hyper" }
        f = { tap = "f", hold = "lctrl", policy = "permissive" }
        d = { tap = "d", hold = "layer:hyper", policy = "timeout" }
        grave = "toggle:hyper"
        [layers.hyper]
        h = "left"
        j = "ctrl+shift+j"
        k = "cmd:test.k"
        esc = "cmd:core.toggle_pause"
        "#,
    )
    .unwrap();
    let pool: Vec<Key> = [
        "caps", "f", "d", "grave", "h", "j", "k", "esc", "a", "lshift", "lctrl",
    ]
    .iter()
    .map(|n| Key::from_name(n).unwrap())
    .collect();

    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut rand = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };

    for round in 0..2_000 {
        let mut e = Engine::new(km.clone());
        let mut os: HashSet<Key> = HashSet::new();
        let mut physical: HashSet<Key> = HashSet::new();
        let mut t = 0u64;
        let apply = |os: &mut HashSet<Key>, ev: Option<KeyEvent>, step: &Step| {
            if step.pass {
                let ev = ev.expect("only events can pass");
                if ev.down {
                    os.insert(ev.key);
                } else {
                    os.remove(&ev.key);
                }
            }
            for &(k, d) in &step.keys {
                if d {
                    os.insert(k);
                } else {
                    os.remove(&k);
                }
            }
        };
        for _ in 0..40 {
            t += rand(150) as u64;
            if rand(5) == 0 {
                let s = e.tick(t);
                apply(&mut os, None, &s);
                continue;
            }
            let k = pool[rand(pool.len())];
            let ev = if physical.contains(&k) && rand(3) != 0 {
                physical.remove(&k);
                KeyEvent::up(k, t)
            } else {
                physical.insert(k);
                KeyEvent::down(k, t)
            };
            let s = e.process(ev);
            apply(&mut os, Some(ev), &s);
        }
        let mut rest: Vec<Key> = physical.drain().collect();
        rest.sort();
        for k in rest {
            t += 10;
            let ev = KeyEvent::up(k, t);
            let s = e.process(ev);
            apply(&mut os, Some(ev), &s);
        }
        let s = e.tick(t + 10_000);
        apply(&mut os, None, &s);
        assert!(os.is_empty(), "round {round}: stuck keys {os:?}");
    }
}

#[test]
fn print_screen_and_unknown_keys_pass_even_while_caps_is_undecided_later() {
    let mut e = engine();
    let prtsc = Key::from_name("printscreen").unwrap();
    assert_eq!(dn(&mut e, prtsc, 0), pass());
    assert_eq!(up(&mut e, prtsc, 5), pass());
    // A key-up whose press we never saw is still delivered.
    assert_eq!(up(&mut e, prtsc, 9), pass());
}

#[test]
fn shifted_layer_bindings_take_precedence_while_shift_is_held() {
    let mut e = engine_with(
        r#"
schema_version = 1
[base]
caps = { tap = "esc", hold = "layer:hyper" }
[layers.hyper]
v = "cmd:clipboard.open"
"shift+v" = "cmd:clipboard.paste_plain"
"#,
    );
    dn(&mut e, CAPS, 0);
    assert_eq!(dn(&mut e, V, 10), cmd("clipboard.open"));
    up(&mut e, V, 20);
    assert_eq!(dn(&mut e, LSHIFT, 30), pass());
    assert_eq!(dn(&mut e, V, 40), cmd("clipboard.paste_plain"));
}

#[test]
fn per_app_overrides_apply_only_in_that_app() {
    let mut e = engine_with(
        r#"
schema_version = 1
[base]
f1 = "f2"
[apps."code.exe"]
f1 = "f3"
"#,
    );
    let (f1, f2, f3) = (
        Key::from_name("f1").unwrap(),
        Key::from_name("f2").unwrap(),
        Key::from_name("f3").unwrap(),
    );
    assert_eq!(dn(&mut e, f1, 0), emit(&[(f2, true)]));
    up(&mut e, f1, 5);
    e.set_app(Some("Code.exe"));
    assert_eq!(dn(&mut e, f1, 10), emit(&[(f3, true)]));
    up(&mut e, f1, 15);
    e.set_app(None);
    assert_eq!(dn(&mut e, f1, 20), emit(&[(f2, true)]));
}

#[test]
fn layer_keys_can_be_limited_to_one_app() {
    let mut e = engine_with(
        r#"
schema_version = 1
[base]
caps = { tap = "esc", hold = "layer:hyper" }
[layers.hyper]
r = "cmd:macro.record_toggle"
"shift+r" = "cmd:macro.play_last"
[layers.hyper.apps."code.exe"]
r = "cmd:launch:terminal"
g = "cmd:launch:git"
"#,
    );
    let g = Key::from_name("g").unwrap();
    // Everywhere else: the layer's own bindings; g is not bound, so blocked.
    dn(&mut e, CAPS, 0);
    assert_eq!(dn(&mut e, R, 10), cmd("macro.record_toggle"));
    up(&mut e, R, 15);
    assert_eq!(dn(&mut e, g, 20), swallow());
    up(&mut e, g, 25);
    up(&mut e, CAPS, 30);
    // In the app: its bindings win, and Shift still picks the shifted one.
    e.set_app(Some("Code.exe"));
    dn(&mut e, CAPS, 100);
    assert_eq!(dn(&mut e, R, 110), cmd("launch:terminal"));
    up(&mut e, R, 115);
    assert_eq!(dn(&mut e, g, 120), cmd("launch:git"));
    up(&mut e, g, 125);
    dn(&mut e, LSHIFT, 130);
    assert_eq!(dn(&mut e, R, 140), cmd("macro.play_last"));
}

#[test]
fn abandoning_an_undecided_hyper_swallows_its_release() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    assert!(e.layer_engaged("hyper"));
    e.abandon_pending();
    assert!(!e.layer_engaged("hyper"));
    assert_eq!(up(&mut e, CAPS, 50), swallow());
}

// --- double tap ---

const DOUBLE: &str = r#"
schema_version = 1
[double_tap]
shift = "cmd:palette.open"
"#;

fn pass_cmd(c: &str) -> Step {
    Step {
        pass: true,
        keys: vec![],
        commands: vec![c.to_string()],
    }
}

#[test]
fn double_tap_shift_runs_the_action_and_lets_the_taps_through() {
    let mut e = engine_with(DOUBLE);
    assert_eq!(dn(&mut e, LSHIFT, 0), pass());
    assert_eq!(up(&mut e, LSHIFT, 60), pass());
    assert_eq!(dn(&mut e, LSHIFT, 200), pass());
    assert_eq!(up(&mut e, LSHIFT, 260), pass_cmd("palette.open"));
    // A third tap starts over instead of firing again.
    assert_eq!(dn(&mut e, LSHIFT, 400), pass());
    assert_eq!(up(&mut e, LSHIFT, 450), pass());
}

#[test]
fn double_tap_works_with_either_shift_but_not_one_of_each() {
    let mut e = engine_with(DOUBLE);
    for (t, k) in [(0, RSHIFT), (150, RSHIFT)] {
        dn(&mut e, k, t);
        let s = up(&mut e, k, t + 50);
        if t == 150 {
            assert_eq!(s.commands, vec!["palette.open".to_string()]);
        }
    }
    let mut e = engine_with(DOUBLE);
    dn(&mut e, LSHIFT, 0);
    up(&mut e, LSHIFT, 50);
    dn(&mut e, RSHIFT, 150);
    assert!(up(&mut e, RSHIFT, 200).commands.is_empty());
}

#[test]
fn double_tap_needs_two_quick_clean_taps() {
    // Gap too long.
    let mut e = engine_with(DOUBLE);
    dn(&mut e, LSHIFT, 0);
    up(&mut e, LSHIFT, 50);
    dn(&mut e, LSHIFT, 400);
    assert!(up(&mut e, LSHIFT, 450).commands.is_empty());
    // A letter in between (typing "Ab").
    let mut e = engine_with(DOUBLE);
    dn(&mut e, LSHIFT, 0);
    up(&mut e, LSHIFT, 50);
    dn(&mut e, A, 80);
    up(&mut e, A, 100);
    dn(&mut e, LSHIFT, 150);
    assert!(up(&mut e, LSHIFT, 200).commands.is_empty());
    // Shift used as a modifier (Shift+A) is not a tap.
    let mut e = engine_with(DOUBLE);
    dn(&mut e, LSHIFT, 0);
    dn(&mut e, A, 20);
    up(&mut e, A, 40);
    up(&mut e, LSHIFT, 60);
    dn(&mut e, LSHIFT, 100);
    assert!(up(&mut e, LSHIFT, 150).commands.is_empty());
    // A long press is not a tap.
    let mut e = engine_with(DOUBLE);
    dn(&mut e, LSHIFT, 0);
    up(&mut e, LSHIFT, 50);
    dn(&mut e, LSHIFT, 100);
    dn(&mut e, LSHIFT, 400); // auto-repeat
    assert!(up(&mut e, LSHIFT, 700).commands.is_empty());
    // Pressed while another key is held.
    let mut e = engine_with(DOUBLE);
    dn(&mut e, A, 0);
    dn(&mut e, LSHIFT, 10);
    up(&mut e, LSHIFT, 40);
    dn(&mut e, LSHIFT, 80);
    assert!(up(&mut e, LSHIFT, 120).commands.is_empty());
}

#[test]
fn double_tap_is_off_while_paused_and_reset_by_release_all() {
    let toml = r#"
schema_version = 1
[base]
f12 = "cmd:core.toggle_pause"
[double_tap]
ctrl = "cmd:clipboard.open"
"#;
    let mut e = engine_with(toml);
    e.set_paused(true);
    dn(&mut e, LCTRL, 0);
    up(&mut e, LCTRL, 50);
    dn(&mut e, LCTRL, 100);
    assert!(up(&mut e, LCTRL, 150).commands.is_empty());
    e.set_paused(false);
    dn(&mut e, LCTRL, 200);
    up(&mut e, LCTRL, 250);
    e.release_all();
    dn(&mut e, LCTRL, 300);
    assert!(up(&mut e, LCTRL, 350).commands.is_empty());
    dn(&mut e, LCTRL, 400);
    assert_eq!(
        up(&mut e, LCTRL, 450).commands,
        vec!["clipboard.open".to_string()]
    );
}

#[test]
fn double_tap_config_is_validated() {
    let bad = |section: &str| {
        Keymap::from_toml(&format!("schema_version = 1\n{section}"))
            .err()
            .map(|e| e.to_string())
    };
    assert!(
        bad("[double_tap]\na = \"cmd:x.y\"")
            .unwrap()
            .contains("double-tapped")
    );
    assert!(bad("[double_tap]\nwin = \"cmd:x.y\"").is_some());
    assert!(
        bad("[double_tap]\nshift = \"ctrl+c\"")
            .unwrap()
            .contains("cmd:")
    );
    assert!(bad("[double_tap]\nshift = \"cmd:a\"\nlshift = \"cmd:b\"").is_some());
    assert!(bad("double_tap_ms = 20").is_some());
    let km = Keymap::from_toml("schema_version = 1\n[double_tap]\nalt = \"cmd:x.y\"").unwrap();
    assert_eq!(
        km.double_tap.len(),
        1,
        "alt means left Alt only (AltGr types characters)"
    );
}

#[test]
fn a_release_that_was_never_seen_leaves_nothing_held() {
    let mut e = engine_with(DOUBLE);
    // Ctrl went down here and came up in a window of an administrator.
    assert_eq!(dn(&mut e, LCTRL, 0), pass());
    assert!(e.reached(LCTRL));
    e.lost(LCTRL);
    assert!(!e.is_down(LCTRL) && !e.reached(LCTRL));
    // Shift is alone again, so two taps of it count.
    dn(&mut e, LSHIFT, 1000);
    up(&mut e, LSHIFT, 1050);
    dn(&mut e, LSHIFT, 1100);
    assert_eq!(up(&mut e, LSHIFT, 1150), pass_cmd("palette.open"));
    // The release does come after all: it goes through.
    assert_eq!(up(&mut e, LCTRL, 1200), pass());
}

#[test]
fn a_key_we_took_is_not_lost_by_what_windows_says() {
    let mut e = engine();
    dn(&mut e, CAPS, 0);
    e.tick(1000);
    assert!(e.layer_active("hyper") && !e.reached(CAPS));
    e.lost(CAPS);
    assert!(e.layer_active("hyper"));
}

#[test]
fn leaving_lets_go_of_hyper_and_only_of_what_we_hold() {
    let mut e = engine();
    dn(&mut e, LCTRL, 0);
    dn(&mut e, CAPS, 10);
    e.tick(1000);
    assert!(e.layer_active("hyper"));
    let step = e.leave();
    // Windows got Ctrl itself; a release of ours would end a Ctrl+click.
    assert!(step.keys.is_empty(), "{:?}", step.keys);
    assert!(!e.layer_active("hyper") && !e.is_down(LCTRL));
}
