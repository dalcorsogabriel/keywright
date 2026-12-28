# Requirements audit

Each product requirement, where it stands, and how we know.
Updated 2026-12-28. Numbers come from the Windows CI runner (Windows Server 2025, 4 virtual cores); a laptop will differ.

Status: ✅ done and checked in CI · 🔧 done, needs a real device or a human look ·
🟡 partly done · 📋 not done yet · ❌ not done on purpose (reason given)

"Real device" means a physical keyboard, mouse or audio device. CI can't
provide those: Windows marks injected input and Keywright ignores injected
input by design, so its own output never triggers it again.

## Before calling it stable

Everything marked ✅ is checked on Windows for every change. These points need
a person at a real PC for a few days, because a virtual machine has no
physical keyboard, sound card, battery, second screen or sleep:

- [ ] Hyper, remaps, snippets and accents typed on a physical keyboard
- [ ] Alt + drag and the magnets with a real mouse, also between two screens
      of different scale
- [ ] The keyboard still behaves after sleep, after the lock screen and after
      using a window that runs as administrator
- [ ] Mixer, microphone switch and lower sounds in a call with a real device,
      also when headphones are plugged in or out
- [ ] Dragging files and copies between Keywright and other apps
- [ ] The settings and the history are the same after updating from 0.7.1
      with "Update and restart"
- [ ] Narrator reads the settings window

Known limits that do not block it: no code signature yet (SmartScreen warns
on the first run), winget waits for approval, and the choice of the sound
output uses an interface Windows does not document (D-026).

## Core

| Requirement | Status | Evidence / note |
|---|---|---|
| Tray app | ✅ | CI starts it, checks the pipe answers, single instance, clean quit |
| Global hotkeys | ✅ / 🔧 | Non-Hyper shortcuts: CI presses one and sees the popup. Hyper shortcuts: engine unit tests; physical key needed |
| Config (TOML, hot reload) | ✅ | CI breaks and fixes each file and checks the reported state |
| Home page chosen by the user | ✅ | CI hides, moves, drags and restores blocks through UI Automation (D-058) |
| Settings window, GUI for everything | 🔧 | 12 pages; CI screenshots each page and a narrow window. Every option has an explanation |
| Modules architecture | ✅ | Actions catalog, one event loop (D-012, D-022) |
| Files survive mistakes and power cuts | ✅ | CI starts the app with a mistyped, empty, zeroed, UTF-16, locked and damaged file, with the key of another PC, and kills it ten times while it saves (D-060) |
| Upgrades | ✅ | Files written by 0.1.0, 0.3.1, 0.5.0, 0.6.0 and 0.7.1 are opened by a test and by the real app |
| Odd input | ✅ | About 26 000 made-up texts and byte strings go through every parser; none may end the program |
| Long use | ✅ | 45 rounds of opening every window, 300 copies: 46–49 MB after 15 rounds, 43–47 MB after 45, in two runs; handles, threads and drawing objects do not grow; 0.026 % CPU afterwards |
| Reported bugs | ✅ | Opening `snippets.toml` froze the PC: Windows 11 showed its modal "Select an app" dialog; now Notepad opens (CI: editor found, app answered in 32 ms). Esc closes the clipboard popup, an image reaches the history, the window shows the Keywright icon: all checked in CI |

## Modules

| # | Requirement | Status | Evidence / note |
|---|---|---|---|
| 1 | CapsLock = Esc on tap, Hyper on hold | 🔧 | Engine tests on Linux and Windows. Hyper key is selectable |
| 1 | Layers | 🔧 | Navigation layer; engine supports momentary/toggle layers (advanced file) |
| 1 | Double-tap | 🔧 | Shift/Ctrl/Alt ×2 as a shortcut for any action; engine unit-tested; needs a physical keyboard |
| 1 | Remaps | 🔧 | In-app editor with validation |
| 1 | Per-app rules | ✅ | Remaps and Hyper shortcuts can be limited to one app (D-029). Shortcuts without Hyper are global: Windows can't register them per app |
| 2 | Macro recorder | 🔧 | Record/stop checked in CI; capture needs real input. Editor, speed, repeat, shortcut per macro |
| 3 | AltSnap-style move/resize/snap/zones, no DLL injection | 🔧 | Low-level mouse hook + `SetWindowPos`; zone actions checked on Notepad in CI. Magnet to edges and windows, Ctrl for free placement |
| 4 | Clipboard: fuzzy search, pins | 🔧 | Popup checked in CI (opens, Esc closes, also after a click inside). Drag-out to other apps needs a real mouse |
| 4 | Text, image, files, HTML | ✅ / 🔧 | Text and image capture checked in CI; files and HTML need a manual check |
| 4 | Encrypted | ✅ | CI checks a copied secret is not readable in the vault |
| 4 | Ignore password managers | ✅ | Standard "do not record" clipboard formats + app list + sensitive-data filter (unit-tested) |
| 4 | Win+V takeover with fallback | ❌ | D-021. Win+V stays with Windows' own history; overriding a Win+ shortcut needs a hook trick that breaks with updates. Hyper+V opens ours |
| 5 | Espanso-style expansion | 🔧 | Needs physical typing; variables unit-tested |
| 5 | Importer | 🔧 | Espanso YAML subset (trigger/replace/word), unit-tested parser |
| 6 | EarTrumpet-style mixer | 🔧 | CI runner has no audio device. Master volume actions checked; per-app volume, solo, mic switch and media actions only smoke-run (exit code) |
| 7 | Floating shelf | ✅ / 🔧 | Opens in CI; Esc over it closes it (CI); drag-and-drop needs a mouse |
| 8 | Everything over IPC, never bundled | ✅ / 🔧 | Detection checked; live query needs Everything installed |

## Quality targets

| Target | Status | Measured |
|---|---|---|
| Idle memory < 40 MB | ✅ | 9.5 MB private bytes idle with no window opened yet; 40 MB after settings, network and clipboard were open and everything is closed again; 48–58 MB with several windows open (CI, 2026-12-28, no graphics card, so the drawing surfaces count too). Once windows were open, the new look costs 7–16 MB more than 0.5.0 |
| Idle CPU < 0.3 % | ✅ | 0.000–0.052 % of the machine over 30 s across runs (CI runner, 4 cores). A live route on screen, redrawn twice a second: 5.5 % with glass, 2.5 % with the solid material, on a machine that draws without a graphics card |
| Popups < 100 ms | ✅ | Median 29–38 ms (max 47 ms) from command to visible window over 5 runs each, *including* starting the CLI process (a hotkey skips that step). Painting of the first frame is not timed separately |
| Fluent look with Mica | 🔧 | Mica on settings; screenshots in CI artifacts |
| DPI aware | 🔧 | GPUI is per-monitor DPI aware; sizes are in logical pixels |
| Works at 1366×768 | 🔧 | Default window fits; at 560 and 460 px wide the sidebar becomes icons and rows stack (CI screenshots) |
| Works for days, through sleep and the lock screen | 🔧 | Lost key releases and removed hooks are handled and tested with simulated ones (D-059); a real sleep cannot be tried in CI |
| Keyboard-first | 🔧 | Popups are driven entirely by keys (arrows, Enter, Esc, Tab, Ctrl+1…9). Tab order in the settings window not yet verified |
| Accessible | 🟡 | GPUI exposes UI Automation via AccessKit. Icon-only buttons, switches (named after their setting), steppers and sidebar tabs have names; CI found 26 UI Automation elements on the home page, all named (12 tabs, 7 module switches, 7 buttons). The names stay while the light follows the pointer: GPUI drops those of a reused view, so nothing is reused while a screen reader listens (checked by `home.ps1`). Not tested with Narrator/NVDA yet |
| No admin / portable | ✅ | Per-user paths; `keywright.portable` |
| TOML + GUI + hot reload | ✅ | See Core |
| Importers | 🟡 | Espanso only. Kanata/AHK importers are ideas |
| Profiles | 🔧 | Named profiles in General; switch from the palette or a shortcut; CI switches one via the CLI |
| Export / import | 🔧 | One-file backup in General |
| winget / Scoop | ✅ / 🟡 | Scoop: `bucket/keywright.json`, updated by every release. winget: package submitted, waiting for approval |
| Conflict detection | 🔧 | Duplicate shortcuts, Windows-reserved keys, `RegisterHotKey` failures, overlapping tools (D-028) |
| CLI and named pipe | ✅ | CI drives the whole smoke test through it |

## Security and privacy

| Requirement | Status | Note |
|---|---|---|
| No telemetry, all local | ✅ | Nothing is sent about the user. The app uses the network for the daily update check (D-036, can be turned off) and for what the user asks for: network tools, public IP, watched servers (D-035, D-038, D-048). Requests go through Windows (WinHTTP, IP Helper); no HTTP or TLS library is linked |
| Clipboard and macros encrypted | ✅ | XChaCha20-Poly1305, key wrapped by DPAPI |
| Sensitive-data filters | ✅ | Unit-tested (cards with valid checksum, IBAN, private keys, tokens) |
| Visible recording indicator | ✅ | Red pill, checked in CI |
| Backup file | ⚠️ | The exported backup is plain JSON so another PC can import it; it contains macros. The General page says so |
| Never record keys outside a recording you started | ✅ / ⚠️ | Macros: yes. **Text expansion must look at what you type** to spot triggers: it keeps at most the last trigger-length characters in memory only, never on disk or in the log, clears them when the focused window changes, and does not look at all inside password managers or apps you exclude. Turn Snippets off to stop even that |
| Code signing (SignPath) | 📋 | The repository is public now; the application form is still to be sent (D-014). Until then SmartScreen warns on the first run |
| Reproducible builds | 🟡 | Pinned toolchain, `--locked`, CI-only release builds, SHA-256 sums. Bit-for-bit reproducibility not verified |
| VirusTotal | 📋 | Per release, once releases exist |

## Legal

| Point | Status |
|---|---|
| No copied code, assets, text, icons or names | ✅ Icons drawn in code or from Lucide (ISC). Clean-room policy D-016 |
| GPL projects (AltSnap, Espanso, Ditto, CopyQ) reimplemented from behavior | ✅ No source read for implementation |
| No decompiling, no DRM/licence circumvention | ✅ |
| Third-party names | ✅ Used only to describe compatibility and credit ideas (nominative use) |
| Undocumented audio interface (D-026) | ⚖️ Flagged: unsupported OS interface; not a licence issue on our reading |
| Name "Keywright" | ⚖️ No formal trademark search yet (docs/NAMING.md) |

⚖️ marks points that need legal review before a commercial release.
