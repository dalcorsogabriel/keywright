# Keywright

**A light, keyboard-first utility suite for Windows 11, written in Rust.**

Keywright puts the small tools you reach for all day into one fast tray app:
a Hyper key with layers, rebindable global shortcuts, app launchers, a macro
recorder, Alt+drag window moving and resizing with magnetic edges and zones,
an encrypted clipboard history, text expansion, a per-app audio mixer, a
floating shelf and a search popup backed by Everything.

Everything is configured in the app. No files to edit unless you want to.

> **Status: pre-release.** All eight modules and the settings window are
> built, and every commit is built and smoke-tested on Windows in CI. Parts
> that need a physical keyboard or mouse (the Hyper key itself, text
> expansion, Alt+drag) cannot be exercised by CI and are being tested on
> real hardware. See [FEATURES.md](FEATURES.md) for the exact state of each
> feature.

## What it does

| Module | In short |
|---|---|
| **Keyboard** | CapsLock (or another key you choose) becomes **Hyper** when held and Esc when tapped. Remap keys, globally or per app. |
| **Shortcuts** | Every action has a shortcut you can record in the app, including double taps (Shift ×2). Hyper shortcuts can be limited to one app. Conflicts and keys Windows already uses are flagged before you save. |
| **Launchers** | Open programs, folders, files or URLs with a shortcut. Pick from the Start menu or browse. |
| **Windows** | Hold Alt (or Win) and drag anywhere in a window to move it; right-drag to resize. Edges and other windows pull the window in like a magnet; hold Ctrl to place it freely. Keyboard zones, topmost, transparency. |
| **Clipboard** | Encrypted history of text, images (screenshots included), files and rich text. Fuzzy search, pins, plain-text paste, quick transforms. Skips password managers. |
| **Snippets** | Type a trigger anywhere, get the replacement. Variables for date, time and clipboard. Imports Espanso match files. |
| **Macros** | Record keys and clicks only when you start a recording (a red pill shows it). Edit steps, speed and repeats; bind a macro to a shortcut. |
| **Audio** | Per-app volume mixer, mic mute, default output switch. |
| **Search** | Instant file search through [Everything](https://www.voidtools.com/) if you have it installed. Keywright never bundles it. |
| **Shelf** | A floating tray for files you are moving around. |

Also: a command palette (Hyper+Space) that finds actions, apps, snippets,
macros and settings and doubles as a calculator; light and dark themes with
Mica; English and Portuguese UI; works at 1366×768.

## Install

Keywright installs per user and never asks for administrator rights.

- **Portable:** download `keywright.exe`, put it in any folder and run it.
  Create an empty file named `keywright.portable` next to it to keep all
  data in that folder.
- **Releases, winget and Scoop** packages will follow the first public
  release.

Development builds are attached to each CI run as `keywright-dev-windows-x64`.
They are not code-signed yet, so Windows SmartScreen may warn on first run.

## Default shortcuts

Hyper = hold CapsLock. Everything below can be changed in **Settings → Shortcuts**.

| Shortcut | Action |
|---|---|
| Hyper+Space | Command palette |
| Hyper+V / Hyper+Shift+V | Clipboard history / paste as plain text |
| Hyper+E | Search files (Everything) |
| Hyper+M | Audio mixer |
| Hyper+X | Mute microphone |
| Hyper+R / Hyper+P | Record macro / play last macro |
| Hyper+Arrows | Move the window between zones |
| Hyper+Enter | Maximize inside the current zone |
| Hyper+T | Keep window on top |
| Hyper+S | Shelf |
| Hyper+, | Settings |
| Hyper+/ | Cheat sheet |
| Hyper+Esc | Pause everything |

Keywright leaves Windows' own shortcuts (Win+V, Alt+Tab, Win+Shift+S…) alone
by default.

## Command line

```
keywright status | pause | resume | reload | quit
keywright run <action>          e.g. keywright run clipboard.open
```

The CLI talks to the running app over a named pipe that only your user
account can open.

## Privacy

- No telemetry, no network calls, no accounts. Everything stays on your PC.
- Clipboard history and macros are encrypted at rest (XChaCha20-Poly1305 with
  a key protected by Windows DPAPI).
- Keys are only recorded during a macro recording you started, with a
  visible indicator. The log never contains what you type.

## Building from source

CI builds every commit. To build locally on Windows:

1. Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with "Desktop development with C++".
2. Install Rust with [rustup](https://rustup.rs/).
3. `cargo build --release -p keywright`

The input engine and core logic are platform-independent and tested on
Linux too: `cargo test -p keywright-core`.

## Documentation

| Document | Contents |
|---|---|
| [FEATURES.md](FEATURES.md) | What exists, what is planned, what was tested where |
| [DECISIONS.md](DECISIONS.md) | Technical decisions and the alternatives we rejected |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each release |
| [docs/SPEC-AUDIT.md](docs/SPEC-AUDIT.md) | Every original requirement and its status, with measured numbers |
| [packaging/](packaging/) | Scoop manifest and winget steps |
| [docs/DESIGN.md](docs/DESIGN.md) | Visual language |
| [docs/LICENSING.md](docs/LICENSING.md) | License research and clean-room rules |
| [docs/research/](docs/research/) | Module research |

## Inspirations

Keywright is an **original implementation**. It learns from the documented
*behavior* of the projects below; no code, assets or text were copied (see
[DECISIONS.md D-016](DECISIONS.md)). Names are used only to describe
compatibility and credit ideas. All trademarks belong to their owners.

| Project | License | What we learned |
|---|---|---|
| [Kanata](https://github.com/jtroo/kanata) | LGPL-3.0 | Layer and tap-hold model |
| [KMonad](https://github.com/kmonad/kmonad) | MIT | Origin of the layer model |
| [AutoHotkey](https://github.com/AutoHotkey/AutoHotkey) | GPL-2.0 | Context-sensitive hotkeys, menu masking |
| [PowerToys](https://github.com/microsoft/PowerToys) | MIT | Key-capture UI, zones, conflict detection |
| [keymapper](https://github.com/houmain/keymapper) | GPL-3.0 | Context rules |
| [dual-key-remap](https://github.com/ililim/dual-key-remap) | GPL-2.0 | CapsLock dual role |
| [AltSnap](https://github.com/RamonUnch/AltSnap) / [AltDrag](https://github.com/stefansundin/altdrag) | GPL-3.0 | Alt+drag move/resize, magnetic edges |
| [Espanso](https://github.com/espanso/espanso) | GPL-3.0 | Text expansion; match-file format (import only) |
| [Ditto](https://github.com/sabrogden/Ditto), [CopyQ](https://github.com/hluk/CopyQ) | GPL-3.0 | Clipboard history UX |
| [EarTrumpet](https://github.com/File-New-Project/EarTrumpet) | MIT | Per-app volume flyout |
| [Everything](https://www.voidtools.com/) | Freeware | Used through its public IPC; never bundled |
| [komorebi](https://github.com/LGUG2Z/komorebi), [GlazeWM](https://github.com/glzr-io/glazewm), [Whim](https://github.com/dalyIsaac/Whim) | various | CLI/IPC control, keyboard window control |
| Macro tools (Pulover's Macro Creator, Actiona, PyMacroRecord, atbswp) | various OSS | Editable macro steps |

## License

[GPL-3.0-or-later](LICENSE). Third-party notices are generated into
`THIRD_PARTY_NOTICES.md` with every release.
