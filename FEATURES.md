# FEATURES — living list

Legend:
- ✅ built and checked automatically on Windows in CI
- 🔧 built and compiles; needs a real keyboard/mouse/audio device or a human look to confirm
- 📋 planned
- 💡 idea for later
- ❌ out of scope (with the reason)

CI cannot press physical keys: Windows marks injected input, and Keywright's
hook ignores injected input on purpose (so its own output never loops). Any
feature that starts from a physical key press is therefore 🔧 until tested on
real hardware.

To request a feature, add a line under "Requests".

## Core
- ✅ Tray icon (grey when paused); left click opens settings, right click opens the menu
- ✅ Single instance; CLI (`keywright status|pause|resume|reload|run|quit`) over a user-only named pipe
- ✅ Local log (`%LOCALAPPDATA%\Keywright\keywright.log`) that never contains typed keys; portable mode (`keywright.portable`)
- ✅ Hot reload of `settings.toml`, `snippets.toml` and (advanced mode) `keys.toml`; a broken file keeps the previous config and shows the error
- ✅ Crash safety: a panic or crash writes `crash-report.txt` and exits cleanly; the next start offers to open it
- ✅ Encrypted local storage (XChaCha20-Poly1305, key wrapped by DPAPI); CI checks a secret is not readable in the vault
- ✅ Window icon and tray icon from one embedded resource
- 🔧 Settings window: ten sections (Home, Keyboard, Text, Windows, Macros, Audio, Files, Network, This PC, Settings) with tabs, in a menu that floats on the left or right or shows only icons; English/Portuguese; a drawing beside the page shows what the option under the mouse does, or an ⓘ explains it when there is no room (D-046). CI opens every page
- 🔧 Appearance page: eight ready-made styles, 12 backgrounds, any main and second colour, letters, text size, glass, corners, movement, icons, charts, notices; a style travels as one line of text (D-049). *Contrast of every offered mix unit-tested; CI shows four of them*
- 🔧 Search in the settings (Ctrl+F): options, commands and tools by name or related words, English and Portuguese, accents and small mistakes ignored; on/off options switch in the results, others open with their row highlighted (D-053). *Index unit-tested against the pages; CI searches, switches one option and opens one row*
- 🔧 Own styles next to the ready-made ones: save, apply, update, rename, copy, delete; undo after changing style; a command per style (D-054). *CI saves one, changes style, comes back and undoes*
- 🔧 The settings and network windows come back with the same place and size (D-056)
- 🔧 Light that follows the mouse over cards, light along the screen edges while Hyper is held (D-052); both can be turned off. *CI counts the four windows of the light*
- 🔧 Responsive layout: icon-only sidebar under 760 px, rows stack instead of cutting text; works at 1366×768 and down to 440×380
- 🔧 Home: status alerts (engine not running, crash report, config error, keyboard problems, paused, servers down) and live blocks: connection and speed, latest copies (click to copy, can be hidden), sound of the playing apps, macros, window zones, shelf (drop files on it), battery, processor and memory; switches of all modules. Measures only while visible (D-051)
- 🔧 Home as the user wants it: blocks hidden, moved by dragging or with arrows, small, medium or wide; extra blocks for watched servers and chosen commands (D-058). *List logic unit-tested; CI turns blocks off and on, moves, drags and restores them*
- ✅ Files are never lost: a file with a mistake stays as it is and the last good copy is used; damaged vaults are set aside; nothing is written without the key (D-060). *CI breaks, empties, zeroes, re-encodes and locks the files, and kills the app ten times while it writes*
- ✅ Every reader of outside text and bytes is tried with thousands of odd inputs, so none can end the app
- ✅ Upgrades keep everything: files written by the real 0.1.0, 0.3.1, 0.5.0, 0.6.0 and 0.7.1 are opened by a test on every push
- 🔧 Coexistence hints: warns when AltSnap, Espanso, PowerToys Keyboard Manager, Kanata or KMonad run alongside the module that overlaps them; informs about AutoHotkey, Ditto, CopyQ, FancyZones (process names only, read locally)
- 🔧 Command palette (Hyper+Space): launchers, actions with their keys, macros, snippets, settings pages, Start-menu apps; inline calculator (Enter copies the result); the right side explains the chosen command and leads to its shortcut
- 🔧 Backup export/import (one file, not encrypted so another PC can read it; the page says so), reset settings, open config folder, copy diagnostic info
- 🔧 On-screen notices for volume, pause, copy and errors: an island at the top or bottom that lets clicks through; shortcut sheet (Hyper+/, or hold Hyper), where a click runs the command
- 📋 First-run tour
- 🔧 Profiles: save the current settings under a name (Work, Home…) and switch from General, the palette or a shortcut; snippets, macros and history are shared. CI switches to a profile file and checks it applied
- 📋 Input inspector (live keys, matched rules, latency)
- 💡 External plugins via the pipe API

## 1 · Keyboard, Hyper, shortcuts, launchers
- 🔧 Hyper key: CapsLock by default, or Tab, Right Ctrl, Right Alt, Right Shift, Menu, Scroll Lock, F13–F20, or none (Settings → Keys & mouse; the Shortcuts page links there). Every choice is unit-tested to compile with the default shortcuts. Tap does Esc / its normal key / nothing; Shift+CapsLock toggles Caps Lock; hold time 100–600 ms
- ✅ Engine logic for tap/hold, layers and remaps (unit-tested on Linux and Windows)
- 🔧 Navigation layer option (Hyper + IJKL / HJKL as arrows)
- 🔧 Key remaps edited in the app, global or for one app (e.g. only in `code.exe`); invalid names rejected before saving; `block` turns a key off
- 🔧 Shortcut recorder for every action: click, press the keys, Esc cancels, Backspace removes. Warns about duplicates and keys Windows already uses (Win+V, Alt+Tab, Win+Shift+S…), and names the action that lost its keys
- ✅ Non-Hyper shortcuts registered with Windows (`RegisterHotKey`); CI presses Ctrl+Alt+Shift+F9 and checks the popup opens
- 🔧 Launchers: open apps, folders, files, URLs or commands with a shortcut; pick from the Start menu or browse; arguments, start folder; if the app is already open, start another, switch to it, or toggle it
- 🔧 Restore default shortcuts (keeps your custom ones)
- 🔧 Per-app Hyper shortcuts: the app button next to a shortcut limits it to one app (e.g. Hyper+G opens Git only while VS Code is in front; elsewhere Hyper+G does its normal job). Engine and compiler unit-tested; needs a physical keyboard to try
- ✅ Advanced mode: export the profile to `keys.toml` and edit it by hand
- 🔧 Double-tap shortcuts: tap Shift, Ctrl or Alt twice (e.g. Shift ×2 → palette). Recorded like any shortcut; the taps still reach Windows. Engine logic unit-tested; PowerToys Find My Mouse overlap (Ctrl ×2) is flagged on Home
- 💡 One-shot keys
- 💡 Leader sequences, chords, per-device rules
- 🔧 Accents (Hyper+Alt+letter, again for the next variant, Shift for capitals) for PT/ES/IT; list editable in Settings → Keys & mouse, shown on the shortcut sheet. *Logic unit-tested; needs a physical keyboard*
- ✅ Mouse ring as a popup (Hyper+Z): click, arrows or number keys; CI picks with a number and closes with Esc
- 🔧 Mouse ring by holding the middle or a side button (off by default): move towards an action and let go; quick clicks and drags pass through. *Needs a physical mouse*
- 🔧 Usage summary (Shortcuts page): most used, forgotten after 14 days, faster with keys; command names only (D-040)
- 💡 Importers: Kanata `.kbd` subset, simple AutoHotkey remaps

## 2 · Macros
- 🔧 Record keys, clicks, scroll and (optionally) mouse moves, only after you start it (Hyper+R, palette, tray, settings). *CI checks start/stop; real capture needs a physical keyboard.*
- ✅ Visible recording pill (top centre, red, Stop button) while recording
- 🔧 Time cap, release of held keys at the end, Stop playback action
- 🔧 Window-relative clicks (replay follows the window if it moved)
- 🔧 Editor: rename, speed (0.25×–10×), repeat, remove mouse moves, shorten pauses, add text or Run steps, delete steps
- 🔧 Bind any macro to a shortcut; play from the palette or CLI (`keywright run "macro.play:<name>"`)
- ✅ Encrypted storage (`macros.vault`)
- 🔧 Wait for a window (program and/or part of the title, with a time limit); stops the macro if it never comes. Steps can be added anywhere. *Matching unit-tested*
- 💡 Loops, variables, image conditions

## 3 · Windows (behavior inspired by AltSnap; no DLL injection)
- 🔧 Alt (or Win, or Alt+Win) + left-drag anywhere moves a window; right-drag resizes from the nearest corner/edge
- ✅ Drags follow the pointer without a backlog in slow apps: only the newest position is sent, at most once per frame (D-045). CI drags a deliberately slow window both ways and compares
- 🔧 Magnet: windows stick to screen edges and to other windows' edges while you drag or resize; hold Ctrl to place freely; pull distance setting
- 🔧 Drag to a screen edge to snap (halves, quarters, top = maximize) with a preview overlay
- 🔧 Shift while dragging drops into a zone; layouts: halves, thirds, 60/40, 40/60, quarters, focus, 3×2 and 4×2 grids, rows; gap setting
- ✅ Keyboard zones (Hyper+arrows), maximize in zone, center, almost-maximize, move to next/previous monitor (zone moves tested on Notepad in CI)
- 🔧 Gestures also work on Keywright's own windows (settings, mixer, shelf…); our windows are moved asynchronously so the gesture never waits on our own UI thread
- ✅ Always-on-top toggle (tested in CI) with coloured border on Windows 11
- 🔧 Modifier + middle click (topmost, maximize, minimize, lower, close, center), modifier + wheel (opacity or volume), modifier + double click maximizes
- 🔧 Alt+click without dragging still reaches the app; gestures off in full-screen apps; excluded apps list with a running-app picker
- 🔧 Ghost window (Hyper+G): see-through (opacity setting, 45% by default), always on top and click-through; restore one with Hyper+G after Alt+Tab to it, or all from the tray. Undone on exit. *Style bits checked on Notepad in CI*
- ✅ Saved desks (Hyper+Shift+D / Hyper+D): CI saves, moves Notepad, restores it, closes it and restores again
- 💡 Zone editor, per-monitor layouts, dock/undock profiles
- ❌ Auto-tiling window manager (different product)

## 4 · Clipboard
- ✅ Encrypted history of text; CI copies a secret and checks it is not readable on disk
- 🔧 Images (screenshots included) stored as encrypted PNG; CI copies an image and checks a new blob appears
- 🔧 Files and rich text (HTML/RTF kept for pasting back)
- 🔧 Popup (Hyper+V): fuzzy search, filter chips (All/Text/Images/Files/Pinned, Tab cycles), image preview, Ctrl+1…9 quick paste, Shift+Enter plain paste, Ctrl+P pin, Delete removes, Esc closes (checked in CI, also after a click inside the popup). Clicking anywhere in the popup puts typing back in the search box
- 🔧 Drag an item out to another app: text as text, files as files, images as a PNG file plus bitmap (so Explorer, chat apps and editors all accept it). The temporary PNG lives in `%TEMP%\Keywright\drag` and is deleted at start and exit. *Needs a real mouse: Windows' drag loop cannot be driven from CI.*
- 🔧 Transforms on paste (upper, lower, title, sentence, trim, one line, sort/dedupe lines, camel/snake/kebab)
- 🔧 Paste as (right-click an item; offered only when it fits): a tab-separated table (what Excel, Sheets and browsers copy) as Markdown, CSV with commas, or CSV with semicolons for Excel in Italian/Portuguese locales; lines as a bulleted or numbered list (existing bullets and numbers replaced); one line. *Conversions unit-tested*
- ✅ Skips content marked private by password managers (`ExcludeClipboardContentFromMonitorProcessing` and related formats) plus a built-in list of password-manager apps and your own list
- 🔧 Sensitive-data filter (card numbers with a valid checksum, IBANs, private keys, access tokens and API keys), size limits, max items, max age, pause capture, clear history
- ✅ Paste in sequence (Hyper+Shift+Q, then Hyper+Q for each): CI pastes two copies in order into Notepad. An indicator shows how many are waiting
- 🔧 Copy text from the screen (Hyper+Shift+C) with Windows' OCR; language and line breaks in Settings → Clipboard. *Runs in CI; reading depends on the languages installed in Windows*
- 🔧 Copy a part: select text in the preview, Ctrl+C copies only that
- 🔧 Images are found by the text in them, read by Windows' OCR in the background (D-047); can be turned off
- 🔧 Scrollbars always visible in the list and the preview
- 🔧 A copied colour (`#2dd4bf`) shows itself and can be copied as RGB; a copied link can be opened. *Recognition unit-tested*
- ❌ Win+V takeover. Windows reserves Win+V; overriding it needs a keyboard hook trick that breaks when Windows updates. Keywright uses Hyper+V and leaves Win+V to Windows (D-021). Revisit only if a supported way appears.
- 💡 Ditto/CopyQ importers, sync between PCs (would break "everything local"; not planned)

## 5 · Snippets (text expansion)
- 🔧 Type a trigger anywhere → replacement; whole-word option; case-aware option (`:Sig` → capitalised); Backspace right after undoes. *Needs a physical keyboard: CI input is injected and ignored by design.*
- ✅ Variables `{{date}}`, `{{time}}`, `{{clipboard}}`, `{{cursor}}` (unit-tested)
- 🔧 Editor in the app: trigger, multi-line replacement, label, group, only-in-apps, enable switch; validation (≥ 2 characters, no spaces, unique)
- 🔧 Import from Espanso (finds `%APPDATA%\espanso\match` or asks for a file/folder; duplicates skipped). Format support is a subset: trigger(s), replace, word
- ✅ `snippets.toml` with hot reload
- ✅ "Open file" works on a PC with no app for `.toml`: it opens Notepad instead of the Windows "Select an app" dialog (that dialog was the freeze reported earlier; CI checks the file opens and the app keeps answering)
- 💡 Forms, regex triggers

## 6 · Audio
- ✅ Master volume up/down/mute actions with OSD (tested in CI)
- 🔧 Per-app volume and mute popup (Hyper+M). *The CI machine has no audio device.*
- 🔧 Volume of the app in front: Hyper+Shift+= / - / 0 (up, down, mute). Every audio session of that app's exe counts, so a browser's separate audio process is included
- 🔧 Solo: mute every other app; run it again to bring them back
- 🔧 Mixer footer: pick the output device; microphone mute and microphone device
- 🔧 Media keys as actions (play/pause, next, previous), so they can be bound to Hyper shortcuts
- 🔧 Microphone mute (Hyper+X), cycle default output or microphone, "Make default" in settings. Switching the default device uses an undocumented Windows interface (D-026); it may stop working after a Windows update, and Keywright then reports an error instead of crashing
- 🔧 Mouse wheel over a slider of the mixer moves it
- 🔧 Right-click an app in the mixer: mute, only this app, unmute all, 100 / 75 / 50 / 25 %
- 🔧 Device labels in the mixer footer no longer wrap; the device menu shrinks instead
- 🔧 Lower other sounds during calls (on by default): while a program uses the microphone, other programs drop to 30% of their volume (setting) and come back when it stops; sounds started during the call are lowered too; a volume you change meanwhile is left alone. Checks session state every 2 s, never audio. The calling program's own sounds are not lowered (a call in a browser tab leaves that browser's other tabs as they are). *Needs a real microphone; the CI machine has none*
- 💡 Move one app to another device

## 7 · Shelf
- ✅ Floating shelf window (opens in CI)
- 🔧 Drop files in, open, show in folder, copy paths, clear; contents encrypted
- ✅ Esc closes it when the pointer is over it, even if another app has focus (CI clicks inside and presses Esc)
- 🔧 Select like in File Explorer: click, Ctrl+click, Shift+click, or draw a box from an empty spot; Ctrl+A, Delete, Enter, Ctrl+C, Esc clears
- 🔧 Drag the selected items out together to a folder or app (shell drag and drop, D-031)
- 🔧 Right-click: open, open with, show in folder, terminal here, copy path / name / file, remove, properties
- 💡 Text and image items

## 8 · Search (Everything)
- ✅ Detects whether Everything runs; otherwise shows a link to voidtools.com (never bundled)
- 🔧 Search popup over Everything's IPC: open, show in folder, copy path. *Reply parser unit-tested; live search needs Everything installed.*
- 🔧 Drag a result out to another app or folder
- 🔧 Right-click a result: open, open with, show in folder, terminal here, copy path / name / file, add to the shelf, properties

## 9 · Network (Hyper+W, "Keywright Network" in the Start menu, or Settings → Network)
The look and the numbers are checked in CI with a made-up network, because its
machines cannot ping the internet; the real calls are run there against the
machine itself.
- 🔧 One window with tabs (Ctrl+1…7): Overview, Route, Ping, DNS, Ports, Watch, Subnet. Nothing runs after it closes (D-048), and route and ping stop after 5 minutes minimized (can be changed, D-055)
- 🔧 Overview: each adapter with status, IPv4/IPv6 and prefix, gateway, DNS, MAC; click a value to copy it. Public IP on request (D-035)
- ✅ Connection test (Hyper+Shift+W): adapter and Wi-Fi signal, router, internet, DNS, web; one sentence says where the problem is (D-038). *Verdicts unit-tested*
- 🔧 Route as a path of circles (click one for its history, ping, name, watch, copy) or as a table: every hop with delay, average, jitter, loss and recent probes, live; one sentence says where it gets worse; IPv4 and IPv6; copy as text; owner of each hop as an option. *Statistics and verdicts unit-tested*
- 🔧 Ping by ICMP or to a TCP port, with a live chart
- 🔧 DNS questions (ten types), over UDP and then TCP when the answer is cut, to this PC's servers, a known one or your own. *Parser tested with hostile input*
- 🔧 Ports: test up to 64 ports of a host; TCP and UDP listeners of this PC with program and PID, filter, right-click menu
- 🔧 Watch: up to 30 sites, addresses or ports, every 15 s or slower; a notification when one goes down (after two failures) or returns; off by default
- 🔧 Subnet: range, mask, wildcard, splitting. *Unit-tested*
- ✅ DNS switch: automatic, presets or your own; Windows asks for administrator each time (D-039). CI changes it and puts it back
- 🔧 Palette tools: `ping`, `route` (or `trace`, `mtr`), `dns`, `port 443`, `host:443`, subnet sums
- ❌ Network scanner and packet capture (D-048)
- 💡 Export of a route or a watch history; Wake-on-LAN; whois

## 10 · Quick actions (palette, tray → Quick actions, or any shortcut)
- ✅ Clear the DNS cache, clean temporary files, copy my IP (run in CI)
- 🔧 Clean temp only deletes items in %TEMP% older than a day; files in use are skipped; reports what it freed (D-033)
- 🔧 Empty the Recycle Bin (Windows asks first), restart Explorer, turn the screen off, lock the PC

## 11 · Clipboard menu
- 🔧 Right-click an item: paste, paste as plain text, copy without pasting, open link, open / show files, add files to the shelf, pin, delete

## 12 · Updates
- ✅ "Check now", with the answer beside the button (D-057)
- 🔧 Balloon, tray item and About page when a new version exists
- 🔧 Daily check is on by default since 0.3; older settings files are switched on once, with a notification saying so and where to turn it off (D-036)
- 🔧 "Update and restart": downloads the single exe, verifies SHA-256 against `SHA256SUMS.txt`, swaps the exe and restarts (D-034). The version comes from a file without GitHub's hourly limit (D-057). *CI updates a copy to the latest release with the API cut off*

## 13 · This PC (Settings)
- ✅ Renders in CI
- 🔧 Power: battery charge, power source, health (full charge vs. design capacity) and charge cycles; power plans with one-click switching, plus "Next power plan" and "Battery status" commands. Windows 11's power *mode* slider has no documented API and is left to Windows Settings. *Plan switching runs in CI; the CI machine has no battery*
- 🔧 This PC: computer and user name, Windows edition and build, uptime, processor and cores, memory in use, every local drive with free space (network drives are skipped so the page never stalls). Read from the registry and kernel counters, no WMI; click a value to copy it
- 🔧 Every system command listed with its keys and a Run button

## Settings
- 🔧 Start with Windows (HKCU Run, no admin): re-pointed at the running exe on every start; the General page warns when the registered file is missing, is another copy, or is disabled in Task Manager. *On/off and the Task Manager flag are checked in CI; a real sign-in is not*
- 🔧 Each page ends with "Shortcuts for this section": its commands with their keys (click to change) and a Run button, so nothing is reachable only by keyboard. Commands that act on the window in front or the selected text show keys only, since from settings they would hit the settings window
- 🔧 The Shortcuts page has the same Run buttons
- 🔧 Number fields accept typed values (Enter or leaving the field saves; out-of-range values are clamped) as well as − / + buttons

## Other actions
- 🔧 Keep the PC awake (Hyper+A)
- 🔧 Text transforms on the selected text (Hyper+Shift+U/L/T and more in the palette)

## Distribution
- ✅ Setup file and Install button (D-044): Start menu, Windows search, Installed apps, uninstaller that keeps your data unless you say otherwise; per user, no admin. CI installs, installs over a running copy, uninstalls, and installs from inside the app
- ✅ Portable single exe; per-user, no admin
- ✅ Release workflow (`release.yml`): portable zip (exe, `keywright.portable`, LICENSE, third-party notices for 174 crates) + standalone exe + `SHA256SUMS.txt`; a dry run on 2026-12-14 built and verified all three. A `v*` tag publishes a pre-release (not done yet)
- 📋 winget and Scoop: Scoop manifest template and steps are in `packaging/`; publishing needs the first public release
- 📋 Code signing via SignPath Foundation (needs a public repo) — D-014
- 📋 VirusTotal scan of each release; reproducible build notes

## Requests
*(empty: add yours here)*
