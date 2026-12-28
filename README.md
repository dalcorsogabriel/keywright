<p align="center">
  <img src="docs/images/logo.svg" width="88" alt="Keywright logo">
</p>

<h1 align="center">Keywright</h1>

<p align="center">
  <b>Keyboard-first power tools for Windows 11, in one tiny tray app.</b><br>
  Hyper key · window snapping · encrypted clipboard · snippets · macros · per-app audio · network tools
</p>

<p align="center">
  <a href="https://github.com/dalcorsogabriel/keywright/actions/workflows/ci.yml"><img src="https://github.com/dalcorsogabriel/keywright/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/dalcorsogabriel/keywright/releases"><img src="https://img.shields.io/github/v/release/dalcorsogabriel/keywright?include_prereleases&label=release" alt="Latest release"></a>
  <a href="https://github.com/dalcorsogabriel/keywright/releases"><img src="https://img.shields.io/github/downloads/dalcorsogabriel/keywright/total" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11">
  <img src="https://img.shields.io/badge/written%20in-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/license-GPL--3.0-2F66EE" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/telemetry-none-2E7D32" alt="No telemetry">
</p>

<p align="center">
  <a href="https://github.com/dalcorsogabriel/keywright/releases">Download</a> ·
  <a href="#features">Features</a> ·
  <a href="#default-shortcuts">Shortcuts</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="FEATURES.md">Status</a>
</p>

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png"><img src="docs/images/hero-light.png" alt="Keywright settings window with the command palette open"></picture>
</p>

<p align="center">
  <img src="docs/images/tour.webp" width="720" alt="A short tour: Home, the live route, clipboard history, the command palette, the Appearance page and the shortcut sheet">
</p>

## Why Keywright

Most power users on Windows run four or five small tools side by side: one for
a Hyper key, one for Alt+drag, one for clipboard history, one for text
expansion, one for volume. Each installs its own keyboard hook, its own tray
icon and its own settings format. Keywright does all of it with **one input
engine and one settings window**, and stays out of the way.

| | |
|---|---|
| 🪶 **Light** | ~9 MB of memory and ~0.05 % CPU when idle; popups open in ~35 ms |
| ⌨️ **Keyboard-first** | Every action has a shortcut and lives in the command palette |
| 🔒 **Private** | No telemetry, no accounts, no network beyond the update check and what you ask for; clipboard and macros encrypted on disk |
| 📦 **Easy to install or carry** | A one-click setup, or a single exe to run from anywhere; no administrator rights (Windows asks for them only if you change the DNS) |
| 🎛️ **No config files needed** | Everything is set in the app; TOML files are there if you want them |

<sub>Numbers measured on the Windows CI runner for every commit; see [docs/SPEC-AUDIT.md](docs/SPEC-AUDIT.md).</sub>

## Features

### Command palette
Every command, app, snippet, macro and setting in one search box, with the
shortcut next to each. Type a sum and it becomes a calculator; type
`ping site.com`, `port 443` or `192.168.1.10/24` and it becomes a network tool.

<table>
  <tr>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/palette-calc-dark.png"><img src="docs/images/palette-calc-light.png" alt="Command palette used as a calculator"></picture></td>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/cheatsheet-dark.png"><img src="docs/images/cheatsheet-light.png" alt="Shortcut sheet shown while holding Hyper"></picture></td>
  </tr>
  <tr>
    <td align="center"><sub>Calculator in the palette</sub></td>
    <td align="center"><sub>Hold Hyper to see every shortcut</sub></td>
  </tr>
</table>

### Clipboard history
Text, images, files and rich text, encrypted on disk. Fuzzy search, pins,
plain-text paste, quick transforms, and drag any item into another app.
Password managers are skipped automatically.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/clipboard-image-dark.png"><img src="docs/images/clipboard-image-light.png" alt="Clipboard history with an image preview"></picture></p>

Select a part of the text to copy only that part. Images are found by the text
inside them, read on your PC.

### Network tools
For the daily questions of anyone who works with networks, without opening a
terminal.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/network-route-dark.png"><img src="docs/images/network-route-light.png" alt="Live route: every hop with loss, delay and jitter, and where it gets worse"></picture></p>

| Tab | What it answers |
|---|---|
| **Overview** | Addresses, gateway, DNS and Wi-Fi signal of this PC; "is it the internet or is it me?" |
| **Route** | Each hop to a site with delay, jitter and loss, measured live like `mtr`, and where it gets worse |
| **Ping** | ICMP, or a TCP port when ICMP is blocked, with a live chart |
| **DNS** | A, AAAA, CNAME, MX, TXT, NS, SOA, SRV, PTR and CAA from the server you choose |
| **Ports** | Which ports of a host answer, and which programs listen on this PC |
| **Watch** | Tells you when one of your servers goes down or comes back |
| **Subnet** | Range, mask, wildcard and splitting |

<table>
  <tr>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/network-ping-dark.png"><img src="docs/images/network-ping-light.png" alt="Live ping with a chart of the last two minutes"></picture></td>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/network-watch-dark.png"><img src="docs/images/network-watch-light.png" alt="Watched servers: which ones are up, since when"></picture></td>
  </tr>
  <tr>
    <td align="center"><sub>Live ping, by ICMP or by port</sub></td>
    <td align="center"><sub>Know when a server goes down</sub></td>
  </tr>
</table>

It has its own Start menu entry, works from the palette (`route site.com`,
`ping site.com:443`, `10.1.2.3/22`), needs no administrator rights, and runs
nothing while it is closed unless you ask it to watch your servers.

### Hyper key and shortcuts
CapsLock becomes **Hyper** when held and Esc when tapped (or pick another key).
Record any shortcut by pressing it; conflicts and keys Windows already uses are
flagged before you save. Hyper shortcuts can be limited to one app.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/shortcuts-dark.png"><img src="docs/images/shortcuts-light.png" alt="Shortcuts page with the recorder"></picture></p>

### Windows
Hold Alt and drag anywhere in a window to move it; right-drag to resize.
Windows stick to screen edges and to each other like magnets. Snap to zones
with the keyboard or by dropping with Shift. No DLL injection.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-dark.png"><img src="docs/images/windows-light.png" alt="Window settings"></picture></p>

### Snippets and macros
Type a trigger anywhere and it becomes text, with variables for the date, time
and clipboard. Espanso match files can be imported.

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/snippets-dark.png"><img src="docs/images/snippets-light.png" alt="Snippet editor"></picture></p>

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/recording-dark.png"><img src="docs/images/recording-light.png" alt="Recording indicator"></picture><br>
<sub>Keys are recorded only while you record a macro, and you always see it.</sub></p>

### Make it yours
Eight ready-made styles, or your own: background, main and second colour,
letter, text size, glass, corners, movement, icons and charts, all changed on
one page and seen at once. Save your mixes next to the ready-made ones, or
share one as a line of text.

Not sure where an option is? `Ctrl+F` searches all of them by name or by what
they do, in English and Portuguese, and forgives typing mistakes.

The Home page shows what you choose: hide, move and resize its blocks.
<sub>New in 0.9.0</sub>

<p align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/look-dark.png"><img src="docs/images/look-light.png" alt="Appearance page: ready-made styles and colours"></picture></p>

### Everything else

| Module | In short |
|---|---|
| **Launchers** | Open or bring forward programs, folders, files and URLs with a shortcut |
| **Macros** | Record keys and clicks, edit steps, speed and repeats, bind to a shortcut |
| **Audio** | Per-app mixer, volume and mute for the app in front, solo, mic mute, output and mic switching, media keys; other sounds get quieter while you are on a call |
| **Search** | Instant file search through [Everything](https://www.voidtools.com/) if you have it (never bundled) |
| **Shelf** | A floating tray for files: select several and drag them out together |
| **Text from the screen** | Select an area and copy the text in it, read by Windows on your PC |
| **Paste in sequence** | Copy several things, then paste them one at a time; good for forms |
| **Accents** | Hyper+Alt+letter types ñ, ¿, à, ç and more on any keyboard |
| **Saved desks** | Save which apps are open and where, and bring them back with a shortcut |
| **Mouse ring** | Hold a mouse button and pick one of eight actions around the pointer |
| **Connection test** | Is it the Wi-Fi, the router, the DNS or the internet? One click to know, and to switch DNS |
| **System page** | This PC at a glance (Windows build, memory, drives, uptime), battery health, power plans and every system command with a button |
| **Ghost window** | Make any window see-through, always on top and click-through (Hyper+G), e.g. a video or a reference over your work |
| **Paste as** | Right-click a clipboard item to paste a copied table as Markdown or CSV, or lines as a bulleted or numbered list |
| **Quick actions** | Clear DNS cache, clean old temp files, empty the Recycle Bin, restart Explorer, screen off, lock |
| **Profiles** | Save settings under a name and switch with a shortcut |
| **CLI** | `keywright run <action>` over a named pipe only your account can open |

English and Portuguese UI, light and dark themes, works at 1366×768.

## Install

Keywright installs per user and never asks for administrator rights.

**Setup file (recommended):** download `Keywright-Setup-<version>.exe` from
[Releases](https://github.com/dalcorsogabriel/keywright/releases) and open it.
Keywright appears in the Start menu, in Windows search and in Installed apps,
where you can also remove it.

**With Scoop:**

```powershell
scoop bucket add keywright https://github.com/dalcorsogabriel/keywright
scoop install keywright
```

**Without installing:**

1. Download the latest build from [Releases](https://github.com/dalcorsogabriel/keywright/releases).
2. **Portable zip:** unzip anywhere and run `keywright.exe`; settings stay in that folder.
   **Single exe:** run it from anywhere; settings go to your user profile.
3. Hold CapsLock and press Space.

> [!NOTE]
> Keywright is a **preview**; 1.0 is next. Builds are not code-signed yet, so Windows
> SmartScreen may warn on first run; verify the download with `SHA256SUMS.txt`.
> A winget package is on its way.

## Default shortcuts

Hyper = hold CapsLock. Everything can be changed in **Settings → Shortcuts**.

| Shortcut | Action |
|---|---|
| Hyper+Space | Command palette |
| Hyper+V / Hyper+Shift+V | Clipboard history / paste as plain text |
| Hyper+Shift+Q / Hyper+Q | Start a paste sequence / paste the next item |
| Hyper+Shift+C | Copy text from the screen |
| Hyper+Alt+letter | Accents (again for the next one) |
| Hyper+E | Search files (Everything) |
| Hyper+M | Audio mixer |
| Hyper+Shift+= / − / 0 | Volume up / down / mute for the app in front |
| Hyper+X | Mute microphone |
| Hyper+R / Hyper+P | Record macro / play last macro |
| Hyper+Arrows | Move the window between zones |
| Hyper+Enter | Maximize inside the current zone |
| Hyper+Shift+D / Hyper+D | Save the desk / restore it |
| Hyper+Z | Mouse ring |
| Hyper+T | Keep window on top |
| Hyper+G | Ghost window (see-through, clicks pass through) |
| Hyper+S | Shelf |
| Hyper+W / Hyper+Shift+W | Network tools / connection test |
| Hyper+, | Settings |
| Hyper+/ | Shortcut sheet |
| Hyper+Esc | Pause everything |

Keywright leaves Windows' own shortcuts (Win+V, Alt+Tab, Win+Shift+S…) alone.

## Command line

```
keywright status | pause | resume | reload | quit
keywright run <action>          e.g. keywright run network.route:example.com
keywright --open <action>       the same, starting Keywright first if needed
```

## Privacy

- No telemetry, no accounts. Everything stays on your PC. The only automatic
  network request is the daily update check (a plain read of the latest
  version number from GitHub; turn it off in Settings → About).
- Other requests happen only when you ask: the public IP button
  (api.ipify.org), the connection test (your router, 1.1.1.1 and
  www.msftconnecttest.com) and the network tools, which contact the host you
  type. Showing the owner of each hop is off by default; it sends the
  addresses on the route to Team Cymru's public DNS service.
- Watching servers is off by default and only tests the ones you list.
- Clipboard history, macros and saved desks are encrypted at rest (XChaCha20-Poly1305 with
  a key protected by Windows DPAPI).
- Keys are only recorded during a macro recording you started, with a
  visible indicator. The log never contains what you type.
- The usage summary counts which Keywright commands ran, never keys or texts;
  it stays encrypted on your PC and can be turned off.
- Text on the screen and in copied images is read by Windows on your PC. The
  picture taken from the screen is never saved.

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
| [bucket/](bucket/) | Scoop manifest, updated by each release |
| [packaging/](packaging/) | winget manifests and store steps |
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
