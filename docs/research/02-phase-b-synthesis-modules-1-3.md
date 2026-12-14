# Phase B — Synthesis for modules 1, 2, 3

> Status: **complete for modules 1–3** · Date: 2026-12-13
> Input: [Phase A report](01-phase-a-modules-1-3.md). Decisions that follow from this live in [DECISIONS.md](../../DECISIONS.md).

## Summary

- Modules 1, 2 and 3 (and later 5, text expansion) all depend on the **same** keyboard and mouse stream, so the core has **one input engine** (one hook thread) instead of one hook per tool as with Kanata + AltSnap + PowerToys + AHK today.
- The engine is a **pure state machine** (no Win32), testable on any OS with deterministic event sequences. Win32 lives in a thin layer.
- Each module's MVP is in "MVP scope" below. Product build order: **Core → Shortcuts/Hyper → Windows → Clipboard → Text expansion → Macros → Audio → Everything → Shelf**.

## 1. The central insight: one input engine

Today a power user on Windows runs several independent low-level hooks: Kanata or dual-key-remap, AltSnap, PowerToys KBM and FancyZones, AHK and Espanso. Each one:
- adds latency to every keystroke (hooks are called in a chain),
- can be silently unhooked by Windows when it is slow (LowLevelHooksTimeout),
- has its own idea of which modifiers are "down" (the cause of stuck-modifier bugs),
- needs its own config format, tray icon and AV exception.

**Keywright has one hook thread** shared by modules 1, 2, 3 and 5. It turns raw events into normalized `InputEvent`s and runs them through an ordered **pipeline**:

```
raw LL hook event
  → normalize (scancode, VK, extended, injected?, timestamp, foreground app context)
  → [recorder tap]           (module 2, only while an explicit recording is active)
  → [layer engine]           (module 1: dual-role keys, Hyper, layers, remaps)
  → [window-drag engine]     (module 3: modifier+mouse gestures)
  → [hotstring matcher]      (module 5, later)
  → decision: PASS | SWALLOW | REPLACE(events)
  → async side-effects posted to worker threads (never executed inside the hook)
```

- Every stage is a pure function `(state, event) -> (state, decision, effects)`. Same input sequence, same output. That makes the hard parts (tap-hold timing, Alt menu masking, click-through) **unit-testable on Linux CI**.
- Each stage gets a fixed time budget. A watchdog measures callback time and reinstalls hooks if Windows dropped them.

## 2. What we take from each project (behavior, credited)

| From | Lesson we keep |
|---|---|
| Kanata / KMonad | Layer model (base, momentary, toggle, one-shot), tap-hold with configurable timing, "tap-hold on other key press" semantics. Live reload of config. |
| AutoHotkey | Context-sensitive bindings (per window/app). "Menu mask" trick so a lone Alt/Win release does not open menus or Start. |
| PowerToys KBM | A GUI where you *press* the keys you want instead of typing names; searchable key picker; conflict detection. |
| keymapper | Readable context rules (exe, title, class, device). |
| dual-key-remap | Zero-config value of "CapsLock = Esc tap / modifier hold": it must work out of the box. |
| SharpKeys | Some users want a static remap with no running process. Possible future export to `Scancode Map`. |
| Pulover / Jitbit / Actiona | Recordings must be **editable** as a list of steps, with loops, delays and waits. |
| TinyTask | The minimal path (record → play) must stay one keystroke and one tiny window. |
| PyMacroRecord / atbswp / Actiona issues | Randomized delays, speed control, relative intervals, relative clicks, dark mode. |
| Kanata #595 | Recording caps and a visible indicator are safety features, not extras. |
| AltSnap / AltDrag | Move/resize from anywhere with a modifier; 9-region resize; scroll for transparency; exception lists; no DLL injection. |
| AltDrag #76/#34 | Survive display changes and sleep/resume. |
| FancyZones | Zone editor, Shift-drag into zones, multi-zone span, per-monitor layouts. Its top issues are our roadmap: maximize-in-zone, keyboard-to-zone, neighbor resize. |
| AquaSnap | Magnetic edges; double-click an edge to stretch in one direction. |
| komorebi / GlazeWM / Whim | Clean CLI/IPC control surface; Whim's plugin boundaries. (Tiling itself is out of scope.) |

## 3. What we do differently / better

### Module 1 — Hotkeys, Hyper, layers

1. **Virtual Hyper.** CapsLock-hold activates an internal *Hyper layer*. Nothing is sent to the OS, so the Windows Office-key handlers (Ctrl+Shift+Alt+Win) never fire. A binding can still emit a real Hyper chord when the user wants it.
2. **Visual layer editor** with an on-screen keyboard that matches the active layout (ABNT2 first, plus US and IT). It shows what every key does on each layer. Nobody else offers this.
3. **Bindings by physical key or by character, explicitly.**
   - Physical (scancode) is the default for layers, so layers survive layout switches.
   - Character is offered for shortcuts like "Hyper+?".
   - The ABNT2-specific keys (`VK_ABNT_C1` /?, `VK_ABNT_C2` numpad .) are first-class.
4. **AltGr-safe.** Right Alt is never treated as Alt for our features. Defaults avoid Ctrl+Alt+letter (AltGr collisions on ABNT2/IT).
5. **Per-app rules** for key remaps *and* shortcuts, with multiple targets (PowerToys #6223, #6756).
6. **Input inspector**: live view of scancode/VK/layer/matched rule and the latency per event. The primary debugging tool for users and for us.
7. **Conflict detector**:
   - RegisterHotKey probing finds combos already taken by Windows or other apps.
   - Known-tool detection: running PowerToys (reads its settings JSON when present), AutoHotkey processes, Espanso, AltSnap.
   - Clear warnings in the UI.
8. **Pause-all toggle** (PowerToys #4879) plus an automatic pause for full-screen exclusive games (optional).

### Module 2 — Macros

1. **Safe by construction**:
   - Recording only starts by explicit user action.
   - Red overlay plus tray indicator while recording.
   - Hard caps (default 10 min, 50k events).
   - **Triple-Esc during playback always aborts.** It works on laptops without a Pause key, like the user's Dell.
   - The recorder never sees password fields when the foreground window is on the privacy deny-list.
2. **Window-relative coordinates by default.** Clicks are stored relative to the target window's client area plus the window identity (exe/class/title pattern). Playback finds the window, restores it if needed and scales for DPI. Absolute mode is available.
3. **Mouse path simplification.** Clicks, drags and scrolls are kept and jitter is dropped (a Ramer-Douglas-Peucker-like reduction). Recordings stay short and editable.
4. **Step editor**: reorder, delete, edit text/delays, insert "wait for window", humanize (random ±%), speed ×0.25–×8, repeat N or until stopped.
5. **Encrypted at rest** (see D-010). Export as readable TOML for sharing.

### Module 3 — Window drag/resize/snap

1. **Click-through if no drag.**
   - Left-Alt + press is held back until the pointer moves more than N px or a timeout passes.
   - Without movement, the original Alt+click is replayed to the target.
   - VS Code multi-cursor, Photoshop and Blender keep working without blacklists.
2. **Unified snapping**: screen edges, other windows (magnet), and zones. One overlay with animated preview, all from the same drag gesture.
3. **Maximize within zone** (FancyZones #279) and **keyboard to zone** (#492) in the MVP.
4. **Small-screen first**: zone presets tuned for 1366×768 (two columns, 60/40, three columns on ultrawide). Overlays and handles meet a minimum target size at 100% scaling.
5. **Robustness as a feature**:
   - Explicit handling of WM_DISPLAYCHANGE, DPI change, sleep/resume (WTS/power notifications) and hook loss.
   - An automated test matrix for these.
6. **Honest about elevation.** Elevated windows cannot be moved by a non-elevated process (UIPI). The UI says so when it happens instead of failing silently. An optional elevated helper is a post-MVP decision (D-005).

## 4. MVP scope (modules 1–3)

**Must (MVP)** · **Should (next)** · **Later**

| Module | Must | Should | Later |
|---|---|---|---|
| 1 Hotkeys/Hyper/layers | Dual-role keys (tap/hold); virtual Hyper; momentary and toggle layers; key→key/chord/mouse-button/action; per-app rules (exe/title/class); pause toggle; RegisterHotKey-based global shortcuts; conflict detection; input inspector; TOML + hot reload | One-shot keys, tap-dance/double-tap, visual layer editor with on-screen ABNT2 keyboard, accent sub-layer (¿ ¡ ñ) | Chords, leader sequences, per-device rules, Scancode Map export, importer from Kanata `.kbd` (subset) and AHK simple remaps |
| 2 Macros | Record (keys, clicks, scroll, simplified moves); step list editor (delete, edit delay/text); speed, repeat; play by hotkey; window-relative coords; triple-Esc abort; indicator; caps; encrypted storage | Humanize delays, wait-for-window step, loops, TOML export/import | Image/pixel conditions, OCR, variables, scheduling |
| 3 Windows | Left-Alt+drag move; Alt+right-drag 9-region resize; click-through-if-no-drag; edge snap (halves/quarters/maximize) with overlay; zones with grid templates; Shift-drag to zone; keyboard to zone; maximize-in-zone; always-on-top; scroll transparency; exception list; display/sleep robustness | Magnet snap to windows; simple zone editor (split/merge); per-monitor layouts; double-click-edge stretch | Layout profiles per monitor setup (dock/undock), neighbor resize, zone groups, AltSnap.ini importer |

## 5. Product-wide module order (value ÷ effort)

1. **Core**: tray, config, IPC/CLI, settings window shell, command palette, module host, input engine, inspector. Every module needs it.
2. **Module 1 Hotkeys/Hyper**: the trigger surface for everything else (Hyper+V, Hyper+Space...).
3. **Module 3 Windows**: uses the same engine and has the most visible daily value. Replaces AltSnap.
4. **Module 4 Clipboard**: high daily value; independent of the input engine apart from its hotkey.
5. **Module 5 Text expansion**: reuses the input engine; importer replaces Espanso.
6. **Module 2 Macros**: reuses the engine and recorder tap; less frequent use.
7. **Module 6 Audio mixer**: independent (WASAPI/COM). Replaces EarTrumpet.
8. **Module 8 Everything**: small, depends only on IPC to an external app.
9. **Module 7 Shelf**: needs solid OLE drag-and-drop work; lowest frequency.

## 6. Proposed default bindings (checked against the user's occupied shortcuts)

Occupied and **never** used as defaults: `Alt+Space` (rustyfiles), `Win+V` (Windows), `Win+J` (other clipboard), `Ctrl+Alt+G` (Gemini). Also avoided: `Ctrl+Alt+<letter/number>` (AltGr on ABNT2/IT) and `Ctrl+Shift+Alt+Win+*` (Office key).

| Binding | Action |
|---|---|
| CapsLock tap | Esc |
| CapsLock hold | Hyper layer (virtual) |
| Shift+CapsLock | Real Caps Lock toggle |
| Hyper+Space | Command palette |
| Hyper+V | Clipboard history (Win+V takeover stays **opt-in**) |
| Hyper+E | Everything search |
| Hyper+M | Audio mixer |
| Hyper+S | Shelf |
| Hyper+R / Hyper+P | Start-stop recording / play last macro |
| Hyper+←↑→↓ | Move window to adjacent zone |
| Hyper+Enter | Maximize within zone / restore |
| Hyper+T | Toggle always-on-top |
| Hyper+Esc | Pause/resume all of Keywright's input features |
| Left-Alt + left-drag | Move window |
| Left-Alt + right-drag | Resize from nearest edge/corner |
| Left-Alt + middle-click | Toggle always-on-top |
| Left-Alt + scroll | Window transparency |
| Esc ×3 (during playback) | Abort macro (hard-wired) |

The first-run wizard shows this table, runs the conflict detector and lets the user opt out of CapsLock as Hyper. Non-Hyper fallbacks are then proposed only if the detector confirms they are free on that machine.
