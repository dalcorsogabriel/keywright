# Phase A — Research: Hotkeys/Hyper/Layers, Macros, Window Drag

> Status: **complete for modules 1, 2, 3** · Date: 2026-12-13 · Author: engineering
> Modules 4–8 are researched in a later milestone.

## Executive summary

- **21 projects** reviewed (16 open source, 5 closed or built into Windows) across three areas, with GitHub data (licence, language, last push, most-voted issues) collected on 2026-12-13.
- **Shortcuts/layers:** Kanata is the technical reference (Rust, layers, tap-hold) but has no GUI, a Lisp config, and reported bugs in its driverless Windows mode. PowerToys Keyboard Manager has a GUI, yet its most-voted requests for years are exactly our scope: per-app rules, CapsLock as a modifier, tap vs. hold, layers and mouse clicks.
- **Macros:** the space is **abandoned or closed**. Pulover's Macro Creator has had no push since 2022 and uses the obsolete AHK v1; TinyTask and Jitbit are closed. Active open-source projects are small Python tools. None records window-relative coordinates, and none addresses privacy or a recording indicator.
- **Windows:** AltSnap is excellent and light but has an INI config and a dated GUI. FancyZones has the most-voted requests of the whole study: maximize inside a zone (416 reactions) and auto-tiling (386). Tiling managers (komorebi, GlazeWM) solve a different problem.
- **Main gap:** nobody combines *keyboard layers + Alt-drag + zones + macros* in one input engine with a modern, keyboard-first GUI.

## Method and limits

- Repository metadata comes from the GitHub search API (`license`, `language`, `stargazers`, `pushedAt`, `openIssuesCount`), queried 2026-12-13.
- "Most-requested issues" = open issues sorted by reactions via the GitHub REST search API. Issue **titles and counts** only; bodies were not read in depth.
- **Behavior only.** By policy (D-016), no source code of GPL or closed projects was read or transcribed. Feature descriptions come from READMEs, docs, release notes, issue titles, reviews and general knowledge of the observable behavior.
- Closed-source tools were assessed from their public pages and reviews only. Nothing was downloaded, decompiled or run.
- Not verified: AutoHotkey's issue tracker is mainly its forum, so its demand data is anecdotal. The PowerToys "tap-alone" stable release version is reported inconsistently (0.101 preview vs 0.102); treated as "shipped late 2026".

---

## Module 1 — Hotkeys, Hyper key, layers, remapping

| Project | Link | License | Lang | ★ | Last push | Open issues |
|---|---|---|---|---|---|---|
| Kanata | https://github.com/jtroo/kanata | LGPL-3.0 | Rust | 8.2k | 2026-12-06 | 148 |
| AutoHotkey v2 | https://github.com/AutoHotkey/AutoHotkey | GPL-2.0 | C++ | 13.6k | 2026-12-12 | (forum) |
| PowerToys Keyboard Manager | https://github.com/microsoft/PowerToys | MIT | C++/C# | 142k | 2026-12-13 | 6,989 (whole suite) |
| KMonad | https://github.com/kmonad/kmonad | MIT | Haskell | 5.1k | 2026-06-15 | 211 |
| keymapper | https://github.com/houmain/keymapper | GPL-3.0 | C++ | 1.2k | 2026-12-12 | 12 |
| dual-key-remap | https://github.com/ililim/dual-key-remap | GPL-2.0 | C | 618 | 2026-10-26 | 11 |
| SharpKeys | https://github.com/randyrants/sharpkeys | MS-PL | C# | 7.0k | 2025-01-14 | 17 |
| *(tech ref)* Interception driver | https://github.com/oblitum/Interception | LGPL non-commercial / paid commercial | C | 2.1k | 2021-08-09 | 74 |

### Notes per project

**Kanata.** Cross-platform remapper inspired by QMK/KMonad. Layers, tap-hold (several variants), tap-dance, one-shot, chords, sequences ("leader"), dynamic macros, a TCP server for external control, and live reload.
- Windows backends: the default LLHOOK+SendInput build, `winIOv2` (also hooks, with different key naming), and an Interception-driver build (admin install plus reboot).
- Weak points:
  - Text config in a Lisp-like `.kbd` syntax, with a steep learning curve and no GUI.
  - Per-app layer switching is not native; it needs external tools or the TCP API (issue #40 closed as such).
  - Open Windows bug: "Kanata messes up keyboard from time to time" (#1307, 28 comments).
  - The highest-reacted issue ever is **"Nerf dynamic macros"** (#595): a user ran a macro that had been recording for days. That is a safety lesson for our recorder.
- Top requests: Bluetooth keyboard re-registration (#1390), key usage report (#259), trackpad zones for layers (#1401).

**AutoHotkey v2.** The de-facto Windows automation language. Hotkeys, hotstrings, remaps, context-sensitive `#HotIf` (per-window), GUI scripting, mouse/keyboard send.
- Inspiring behavior: the "menu mask key" (`A_MenuMaskKey`). It sends a dummy key to stop a bare Alt or Win release from activating the menu bar or Start menu. **We need the same trick for Alt-drag and Hyper.**
- Weak points:
  - Everything is a script; there is no declarative GUI.
  - The v1/v2 split still fragments the ecosystem.
  - Compiled scripts are frequent antivirus false positives.
  - Building a Hyper key needs non-trivial script idioms.

**PowerToys Keyboard Manager (KBM).** GUI remapper inside PowerToys. A new WinUI 3 editor was the default from 0.100 (June 2026). App-scoped shortcut remaps exist, and "tap-alone" remaps arrived in the late-2026 releases.
- Most-reacted open issues (label `Product-Keyboard Manager`). This list is effectively our spec of unmet demand:
  - #6223 multiple target apps per remap (104 reactions)
  - #6756 app-specific **key** remaps (99)
  - #3364 remap key → mouse click (97)
  - #3326 **CapsLock as a modifier** (87)
  - #4879 hotkey to toggle KBM on/off (50)
  - #5679 separate press vs **hold** action (36)
  - #5859 integrate a keyboard-layout creator (33)
  - #14535 disable Ctrl+Alt = AltGr on international layouts (27)
  - #3703 remaps break 3/4-finger touchpad taps (26)
  - #25960 disable dead keys (25)
  - #14963 **layers** (12)
- Weak points: it ships as part of a large suite (many processes, high idle RAM) and has had several reports of stuck modifiers (#9300, #34714).

**KMonad.** Haskell; its layers/tap-hold model inspired Kanata. Windows is a second-class platform. Last push in June 2026, so activity is slowing.

**keymapper.** Context-aware remapping (per-app, per-window title, per-device) with a readable text config, plus an Interception or hook backend on Windows. Small community. Good reference for *context matching rules*.

**dual-key-remap.** Does one thing: CapsLock → Esc on tap, Ctrl on hold. Popular because it is tiny.
- Issues: "Blocked by Windows Defender" (#72), stops working with games/GPU-bound apps (#79), "How to launch on startup" (#82).
- These show the cost of hook-based tools: AV trust, startup UX and edge cases.

**SharpKeys.** Writes the registry `Scancode Map`. Kernel-level 1:1 key swaps, zero runtime cost.
- Needs admin and a logoff/reboot.
- No combos, no layers, no per-app rules.
- Useful idea: offer an optional "hard remap" export for users who want a static swap without a running process.

**Interception driver (tech reference only).** A kernel filter driver used by Kanata and AutoHotInterception.
- Dual license: LGPL for non-commercial use, paid for commercial use.
- Requires admin install and a reboot, and its last push was 2021.
- **We will not depend on it** (see DECISIONS.md D-004).

### Module 1 — feature matrix

Legend: ✅ yes · 🟡 partial/indirect · ❌ no · — not applicable

| Feature | Kanata | AHK v2 | PT KBM | KMonad | keymapper | dual-key | SharpKeys | **Keywright (target)** |
|---|---|---|---|---|---|---|---|---|
| Global hotkeys → actions | ✅ | ✅ | 🟡 (shortcut→shortcut/app) | ✅ | ✅ | ❌ | ❌ | ✅ |
| Key → key remap | ✅ | ✅ | ✅ | ✅ | ✅ | 🟡 | ✅ | ✅ |
| Tap vs hold (dual role) | ✅ | 🟡 script | 🟡 tap-alone (new) | ✅ | ✅ | ✅ | ❌ | ✅ |
| Hyper key without Office-key side effects | 🟡 | 🟡 | ❌ | 🟡 | 🟡 | ❌ | ❌ | ✅ (virtual Hyper layer) |
| Layers (momentary/toggle/one-shot) | ✅ | 🟡 script | ❌ (#14963) | ✅ | ✅ | ❌ | ❌ | ✅ |
| Tap-dance / double tap | ✅ | 🟡 | ❌ | ✅ | 🟡 | ❌ | ❌ | ✅ |
| Chords / sequences (leader) | ✅ | 🟡 | ❌ | ✅ | ✅ | ❌ | ❌ | 🟡 (post-MVP) |
| Per-app rules | 🟡 via API | ✅ `#HotIf` | 🟡 shortcuts only (#6756) | ❌ | ✅ | ❌ | ❌ | ✅ |
| Key → mouse click / mouse → key | ✅ | ✅ | ❌ (#3364) | 🟡 | ✅ | ❌ | ❌ | ✅ |
| GUI editor | ❌ | ❌ | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| Text config + hot reload | ✅ | ✅ (script) | ❌ (JSON, internal) | ✅ | ✅ | 🟡 | ❌ | ✅ (TOML) |
| Toggle/pause hotkey | ✅ | ✅ | ❌ (#4879) | ✅ | ✅ | ❌ | — | ✅ |
| Conflict detection | ❌ | ❌ | ✅ (0.94+) | ❌ | ❌ | ❌ | — | ✅ (+ AHK/PowerToys detection) |
| Works without admin/driver | ✅ (hook build) | ✅ | ✅ | 🟡 | 🟡 | ✅ | ❌ | ✅ |
| Physical (scancode) vs layout-aware binding | ✅ | ✅ | 🟡 | ✅ | ✅ | — | ✅ | ✅ both, explicit |

---

## Module 2 — Macro recorder

| Project | Link | License | Lang | ★ | Last push | Notes |
|---|---|---|---|---|---|---|
| Pulover's Macro Creator | https://github.com/Pulover/PuloversMacroCreator | Open source (GitHub does not detect the LICENSE; verify) | AutoHotkey v1 | 2.1k | **2022-07-25** | Stale; AHK v1 is deprecated |
| Actiona | https://github.com/Jmgr/actiona | GPL-3.0 | C++/Qt | 748 | 2026-11-09 | Visual action editor |
| PyMacroRecord | https://github.com/LOUDO2/PyMacroRecord | GPL-3.0 | Python | 640 | 2026-12-04 | Simple recorder |
| atbswp | https://github.com/RMPR/atbswp | GPL-3.0 | Python | 753 | 2026-10-02 | Simple recorder |
| TinyTask | (vendor site, closed) | Freeware, closed | — | — | — | Record/play only, tiny |
| Jitbit Macro Recorder | https://www.jitbit.com/macro-recorder/ | Commercial, closed | — | — | — | Editor + scripting + compile to exe |
| *(also)* Kanata dynamic macros, AHK `Send`/`Click` | see Module 1 | | | | | |

### Notes

- **Pulover's Macro Creator** is the richest open option. It records keyboard and mouse, has an editable step list, loops, conditions (if window exists, pixel and image search), variables and functions, and exports AHK scripts.
  - Weak points: no commits since 2022, built on deprecated AHK v1, dated UI, script output inherits AHK's AV-false-positive issues.
- **Actiona.** Visual building blocks (click, key, wait window, pixel, run program, script). Cross-platform.
  - Top requests: Wayland (#145), OCR (#112), **relative clicks** (#188), mouse-condition action (#215), **randomness in parameters** (#243).
- **PyMacroRecord.** Top requests: **randomised delay** (#122), window size (#130), **dark mode** (#115), show the loaded file (#107), a bug recording `\` (#139, a layout/escaping problem).
- **atbswp.** Requests: **speed replay** (#37), **relative time intervals** (#43), Ctrl+key on Windows bug (#14), Flatpak.
- **TinyTask.** Its appeal is radical simplicity: one small window with record, play, speed and loop, and compile-to-exe. No editing, absolute screen coordinates, no official support.
- **Jitbit.** Commercial. Recorder plus a step editor with conditions and loops, scripting, and compile to exe. A user comment suggests slowed development (unverified).
- **Lesson from Kanata #595:** a recording left running for days. Recordings need a hard time/size cap, a visible indicator and an explicit stop.

### Module 2 — feature matrix

| Feature | Pulover | Actiona | PyMacroRecord | atbswp | TinyTask | Jitbit | **Keywright (target)** |
|---|---|---|---|---|---|---|---|
| Record keyboard + mouse | ✅ | 🟡 | ✅ | ✅ | ✅ | ✅ | ✅ |
| Step editor (insert/delete/edit) | ✅ | ✅ (visual) | ❌ | ❌ | ❌ | ✅ | ✅ |
| Speed multiplier / repeat count | ✅ | 🟡 | ✅ | 🟡 (#37) | ✅ | ✅ | ✅ |
| Play by hotkey | ✅ | 🟡 | ✅ | 🟡 | ✅ | ✅ | ✅ |
| Window-relative coordinates | 🟡 | 🟡 (#188) | ❌ | ❌ | ❌ | 🟡 | ✅ (default) |
| Wait for window / condition | ✅ | ✅ | ❌ | ❌ | ❌ | ✅ | 🟡 (post-MVP: wait-for-window first) |
| Randomized delays (humanize) | 🟡 | ❌ (#243) | ❌ (#122) | ❌ | ❌ | 🟡 | ✅ |
| Mouse path simplification (keep clicks, drop jitter) | ❌ | — | ❌ | ❌ | ❌ | 🟡 | ✅ |
| Emergency stop key | 🟡 | 🟡 | 🟡 | 🟡 | 🟡 | ✅ | ✅ (always on, non-configurable fallback) |
| Visible recording indicator | 🟡 | — | 🟡 | 🟡 | 🟡 | 🟡 | ✅ (overlay + tray) |
| Encrypted macro storage | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Max recording duration / size cap | ❌ | — | ❌ | ❌ | ❌ | ❌ | ✅ |
| Readable text format (diffable) | 🟡 (AHK) | 🟡 XML | 🟡 JSON | 🟡 | ❌ | ❌ | ✅ (TOML/JSON export) |
| DPI / multi-monitor aware playback | ❌ | 🟡 | ❌ | ❌ | ❌ | 🟡 | ✅ |
| Dark mode / modern UI | ❌ | 🟡 | ❌ (#115) | ❌ | ❌ | 🟡 | ✅ |

---

## Module 3 — Window drag/resize/snap (AltSnap-style)

| Project | Link | License | Lang | ★ | Last push | Open issues |
|---|---|---|---|---|---|---|
| AltSnap | https://github.com/RamonUnch/AltSnap | GPL-3.0 | C | 5.5k | 2026-12-12 | 133 |
| AltDrag (original) | https://github.com/stefansundin/altdrag | GPL-3.0 | C | 1.6k | 2024-11-12 | 138 (unmaintained) |
| PowerToys FancyZones | https://github.com/microsoft/PowerToys | MIT | C++ | 142k | 2026-12-13 | (suite) |
| komorebi | https://github.com/LGUG2Z/komorebi | Komorebi License 2.0 (source-available, PolyForm-Strict fork; **not OSI**) | Rust | 15.5k | 2026-12-13 | 136 |
| GlazeWM | https://github.com/glzr-io/glazewm | GPL-3.0 | Rust | 13.1k | 2026-06-20 | 444 |
| Whim | https://github.com/dalyIsaac/Whim | MIT | C# | 483 | 2026-03-06 | 78 |
| AquaSnap | https://www.nurgo-software.com/products/aquasnap | Closed; free tier for personal use (terms vary by source) | — | — | — | — |
| *(baseline)* Windows 11 Snap Layouts | built-in | — | — | — | — | — |

### Notes

**AltSnap** (maintained fork of AltDrag). Tiny C program built on low-level hooks.
- Features:
  - Alt + left-drag moves a window from anywhere.
  - Alt + right-drag resizes from the nearest edge or corner (9-region model).
  - Snapping to screen edges and other windows.
  - Zones/grid layouts: multiple layouts via `MaxLayouts` (1.60); zone selection by pointed or nearest-center zone (`ZSnapMode`).
  - Scroll-wheel actions (transparency, volume, Alt+Tab-like), middle/extra-button actions (always-on-top, minimize, lower, close).
  - Process/title/class blacklists (`exe:title|class` since 1.63) and an inactive-window scroll option.
- The old `hooks.dll` (DLL injection) path was removed or disabled in later versions. That matches our "no DLL injection" rule.
- Weak points: configuration lives in a large INI with a dense, dated dialog (#297 "GUI adjustments for Windows 10/11").
- Requests: WSLg windows unsupported (#191), consistent gaps at screen borders vs between windows (#566), animation (#333), FancyZones integration (#97, closed).

**AltDrag (original).** Effectively unmaintained.
- Its top issues are robustness lessons: "stops working when displays change" (#76, 36 comments) and "crashes after waking from sleep" (#34, 32 comments).
- **We must handle display-topology changes, sleep/resume and hook removal (LowLevelHooksTimeout) explicitly.**

**PowerToys FancyZones.** Zone editor (grid and canvas templates), Shift+drag to zones, spanning multiple zones, per-monitor and per-virtual-desktop layouts, Win+Arrow override, layout hotkeys.
- Highest demand in this whole study:
  - #279 maximize/fullscreen **within a zone** (416 reactions)
  - #2694 **auto-tiling** (386)
  - #4 layouts for docking/undocking laptops (313)
  - #492 **keyboard shortcuts to zones** (263)
  - #254 auto-resize side-by-side neighbors (108)
  - #2303 focus adjacent zone (95)
  - #2774 shared zone for video calls (94)
  - #8 magnet snapping to other windows (80)
  - #463 manual zone coordinates (77)
  - #16018 keep window groups (77)

**komorebi.** Tiling WM with a CLI (`komorebic`), workspaces, stacks and a status bar. Pairs with `whkd`/AHK for hotkeys.
- License: **source-available**, not open source. Commercial use requires a paid license, and redistribution or derivative works are restricted. **We will not read its code** and will only take inspiration from documented behavior.
- Requests: stacking rules (#460), remember workspace/monitor on monitor changes (#989), pin to multiple workspaces (#532), scratchpad (#1446).

**GlazeWM.** i3-inspired tiling WM in Rust (GPL-3.0), with YAML config and the Zebar status bar.
- Requests: stacking (#301, 94), **scrollable tiling like Niri/PaperWM** (#1039, 64), tabs (#1005, #233), background blur for transparent windows (#1129), **portable exe** (#656).
- Last push June 2026, so its pace is slowing.

**Whim.** C# tiling WM with a plugin architecture (layouts, bar and gaps as plugins). Useful reference for our module/plugin boundaries.
- Requests: scrolling layout (#800), winget/Chocolatey distribution (#792).

**AquaSnap (closed).** Docking (halves and quarters), magnetic alignment, "stretching" (double-click an edge to maximize in one direction) and "shake" (shake a title bar to make it transparent and topmost). Window tabbing in paid tiers. Free tier limited to personal or single-monitor use.

**Windows 11 Snap Layouts (baseline).** Hover the maximize button or press Win+Z, drag to the top of the screen, Snap Groups. Our module must **coexist** with it, not fight it.

### Module 3 — feature matrix

| Feature | AltSnap | FancyZones | komorebi | GlazeWM | Whim | AquaSnap | Win11 Snap | **Keywright (target)** |
|---|---|---|---|---|---|---|---|---|
| Modifier+drag move from anywhere | ✅ | ❌ | ❌ | 🟡 | ❌ | ❌ | ❌ | ✅ |
| Modifier+drag resize (nearest edge/corner) | ✅ | ❌ | 🟡 | 🟡 | ❌ | ❌ | ❌ | ✅ |
| Edge/corner snap (halves, quarters) | ✅ | 🟡 | — | — | — | ✅ | ✅ | ✅ |
| Custom zones / layout editor (GUI) | 🟡 INI | ✅ | — | — | — | ❌ | 🟡 fixed | ✅ |
| Shortcuts to zones (#492) | 🟡 | 🟡 | ✅ | ✅ | ✅ | ❌ | 🟡 | ✅ |
| Maximize within zone (#279) | ❌ | ❌ | — | — | — | ❌ | ❌ | ✅ (MVP) |
| Magnet snap to other windows | ✅ | ❌ (#8) | — | — | — | ✅ | ❌ | ✅ |
| Transparency by scroll / always-on-top | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ shake | ❌ | ✅ |
| Per-app exceptions | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | — | ✅ |
| Layout profiles per monitor setup (dock/undock, #4) | ❌ | 🟡 | 🟡 | 🟡 | 🟡 | ❌ | ❌ | ✅ (post-MVP) |
| Auto-tiling | ❌ | ❌ (#2694) | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ (out of scope; maybe "tile current zone group") |
| Snap preview overlay with animation | 🟡 | ✅ | — | — | — | ✅ | ✅ | ✅ |
| Robust to display change / sleep | 🟡 | ✅ | ✅ | ✅ | 🟡 | ✅ | ✅ | ✅ (explicit tests) |
| No DLL injection | ✅ (now) | ✅ | ✅ | ✅ | ✅ | ? | — | ✅ |
| Works on elevated windows without elevating | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ (UIPI; optional elevated helper, see D-005) |

---

## Gaps nobody covers well (modules 1–3)

1. **One input engine, one UI.** Users run Kanata or dual-key-remap, plus AltSnap, plus FancyZones, plus AHK at the same time: several hook chains, several tray icons, conflicting modifiers and four config formats. No tool unifies them.
2. **A Hyper key that is safe on Windows.** Emitting the real Ctrl+Shift+Alt+Win combination triggers the Windows "Office key" handlers (Office hub, LinkedIn, etc.). A *virtual* Hyper layer that never emits those modifiers, unless a binding asks for it, is not offered as a first-class feature by any GUI tool.
3. **Layers with a GUI.** Kanata/KMonad have layers but no GUI; PowerToys has a GUI but no layers (#14963). Nobody offers a visual layer editor with a live on-screen keyboard (ABNT2/IT/US).
4. **Alt-drag that respects Alt+click apps.** VS Code (multi-cursor), Photoshop and Blender use Alt+click, and AltSnap users rely on blacklists.
   - Gap: a "**click-through if no drag**" mode. Hold the press until a movement threshold; if none happens, replay the Alt+click to the target.
5. **Zones + Alt-drag + keyboard-to-zone in one tool, with "maximize within zone"** (FancyZones #279, the most-reacted request in the study).
6. **Macro recording that is safe and private.** Encrypted storage, a visible indicator, hard caps (Kanata #595), an always-available kill key and no background keystroke logging. Currently no recorder states any of this.
7. **Window-relative, DPI-aware macro playback** (Actiona #188, PyMacroRecord/atbswp limitations).
8. **Diagnosability.** A live "input inspector" (which key/scancode/VK was seen, which rule matched, latency) is missing everywhere. It would help with layout bugs like PyMacroRecord #139 and stuck modifiers in KBM (#9300, #34714).
9. **Robustness lessons.** Hook re-install after LowLevelHooksTimeout or sleep, display-topology changes (AltDrag #76/#34), stuck modifiers, AV false positives (dual-key-remap #72).
10. **Layout awareness for multilingual users (PT/EN/ES/IT on ABNT2).**
    - AltGr = Ctrl+Alt (PowerToys #14535) breaks shortcuts.
    - Dead keys get in the way (#25960).
    - Characters missing on ABNT2 for Spanish (¿ ¡) could be a Hyper sub-layer.

## Sources

- GitHub API (search) metadata and issue rankings, queried 2026-12-13, for every repository linked above.
- Komorebi licensing: https://komorebi.lgug2z.com/about/licensing/ and https://raw.githubusercontent.com/LGUG2Z/komorebi/master/LICENSE.md
- Kanata docs and releases: https://github.com/jtroo/kanata/blob/main/docs/config.adoc, https://github.com/jtroo/kanata/releases, https://docs.rs/crate/kanata/1.11.0/source/docs/interception.md
- PowerToys 0.98 (new KBM editor): https://devblogs.microsoft.com/commandline/powertoys-0-98-is-here-new-keyboard-manager-ux-the-command-palette-dock-and-better-cursorwrap/
- PowerToys 0.100: https://devblogs.microsoft.com/commandline/powertoys-0-100-is-here-new-shortcut-guide-command-palette-improvements-and-much-more/
- PowerToys 0.101: https://devblogs.microsoft.com/commandline/powertoys-0-101-is-here-window-hopper-insider-updates-and-command-palette-compact-mode/
- PowerToys 0.94 (shortcut conflict detection): https://devblogs.microsoft.com/commandline/powertoys-0-94-is-here-settings-search-shortcut-conflict-detection-and-more/
- PowerToys KBM docs: https://learn.microsoft.com/windows/powertoys/keyboard-manager
- AltSnap wiki and releases: https://github.com/RamonUnch/AltSnap/wiki, https://github.com/RamonUnch/AltSnap/releases, https://www.softpedia.com/progChangelog/AltSnap-Changelog-266157.html
- AquaSnap descriptions: https://www.softpedia.com/get/Desktop-Enhancements/Other-Desktop-Enhancements/AquaSnap.shtml, https://community.chocolatey.org/packages/aquasnap, https://alternativeto.net/software/aquasnap/about
- Interception licensing: https://deepwiki.com/oblitum/Interception/1.3-licensing
- Macro tools overview: https://alternativeto.net/software/jitbit-macro-recorder/, https://www.saashub.com/compare-tinytask-vs-jitbit-macro-recorder, https://blaze.today/blog/pulovers-macro-creator-alternatives/
