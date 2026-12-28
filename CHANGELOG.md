# Changelog

All notable changes to Keywright. Versions follow [Semantic Versioning](https://semver.org/).

## 0.9.1 — 2026-12-28 (preview)

### Fixed
- The notes of a new version showed Markdown signs (`###`, `**`) in the app.
- Screen readers found a window empty after the mouse moved over a page where
  nothing else changed (since 0.6.0).

## 0.9.0 — 2026-12-28 (preview)

The last preview before 1.0: a full review of every part, and a Home page you
arrange yourself. Problems found now can still be fixed before 1.0; About →
"Report a problem" leads to the form.

### Added
- **The Home page is yours**: "Customize" hides, moves (by dragging or with
  the arrows) and resizes its blocks, with a small drawing of the result.
  New blocks for the watched servers and for commands you pick, both off at
  first. The Hyper line and the switches at the bottom can be hidden too.
- "Undo import" after importing a backup.
- A key can be turned off: remap it to `block`.
- The shelf has a scrollbar.
- "Report a problem" and "Diagnostic info" on the About page. The text holds
  versions and what is on or off, and no longer the paths of folders.

### Changed
- A settings or snippets file with a mistake is never written over: it stays
  as it is, a copy goes to `settings.broken.toml`, and the last good settings
  are used until the mistake is gone. Files saved as UTF-16 are read too.
- Files are written by a thread of their own and flushed to the disk, so a
  slow disk does not hold a window and a power cut does not leave half a file.
  A settings file left empty by one is put back from the last good copy.
- Notices and errors that came in English in the Portuguese interface
  (shortcut conflicts, sound, power, profiles, backups) are translated.
- Removing an app, a macro, a desk or a DNS choice also takes it out of the
  mouse ring and the Home page. Renaming a macro keeps it there.

### Fixed
- After a damaged history or an unreadable key, the next copy replaced the
  whole history. The old files are now kept, and new ones begin only when
  asked.
- A snippet with a trigger over 48 characters, typed or imported from
  Espanso, made the whole snippets file unreadable at the next start.
- An Alt or Hyper key whose release Windows did not report (lock screen, a
  window of an administrator) stayed held for Keywright.
- Windows silently removes keyboard hooks that it finds slow; Keywright
  notices and installs them again.
- Esc held to close a popup reached the app behind it, and letting go of Alt
  before the right button opened a context menu after a resize.
- Sounds lowered during a call stayed low when the output device changed
  before the call ended.
- Picking a copy could paste into the wrong window when the chosen one did
  not come to the front; now it is only copied, and a notice says so.
- A disconnected network drive froze the shelf and the menus of files.
- One client that connected to the local API and said nothing blocked every
  other one.
- A calculation with thousands of parentheses pasted in the palette closed
  the app.
- An icon was missing on "Begin new files".
- Ctrl+C in the file search copied the path even with text selected in the
  search field.

## 0.7.1 — 2026-12-28 (preview)

### Fixed
- Looking for a new version could fail with "the server refused for now (403)":
  GitHub's API answers 60 requests an hour for everybody behind one address.
  The app now reads the latest version from a plain file, and needs the API
  only for the release notes.
- Errors of the update and of the public IP lookup are told in the language of
  the app, also those Windows has no words for.
- The answer of "Check now" shows beside the button only, no longer also in a
  notice over the page.

### Changed
- When the daily check fails (no internet, for example) it is tried again
  after an hour instead of a day.
- When an update cannot be installed the page says so and offers to try again.

## 0.7.0 — 2026-12-26 (preview)

### Added
- **Search in the settings** (the box over the menu, or Ctrl+F): finds
  options, commands and tools by name or by related words, in English and
  Portuguese, with or without accents and with small typing mistakes. On/off
  options can be switched in the results; the others open with their row
  highlighted. Every option is also in the palette, which now finds settings
  and commands by related words too, and ignores accents.
- **Your own styles**: "Save as my style" keeps the current look under a name
  next to the ready-made ones. Own styles can be applied, updated, renamed,
  copied as text and deleted, are kept when a profile is loaded or the
  settings start over, and can be picked in the palette like the ready-made
  ones.
- "Undo the change of style" after picking another style or pasting one.
- The drawing beside the settings can be hidden (the X on it, or Appearance).
- Ping, route and the delay on Home stop when their window has been minimized
  for 5 minutes (1, 5, 15, 60 or never). What was measured stays, and one
  click starts it again. Watched servers go on, as they are meant to.
- "Keep awake" can turn itself off after 1, 2, 4 or 8 hours.
- The settings and network windows open where they were, with the same size.

### Changed
- Nothing is redrawn or read for a window that is minimized or on another
  virtual desktop.

### Fixed
- Picking a ready-made style threw away one's own mix without a way back.
- The settings window drew itself without pause while its Shortcuts page was
  open, which kept a processor core busy (also in 0.6.0).
- Every open window was drawn again every two seconds, by the check for a
  call that lowers other sounds.
- `keywright quit` could report an error although the program closed.

## 0.6.0 — 2026-12-26 (preview)

### Added
- A new look: glass surfaces over soft light, a gradient of two colours,
  larger titles and new letters.
- **Appearance** page (Settings → Settings → Appearance): eight ready-made
  styles, or your own mix of background, main and second colour (any colour),
  letter (any installed one), text size, material, see-through, corners,
  movement, icons and charts. The light that follows the mouse and the light
  along the edges of the screen while Hyper is held can be turned off. A style
  can be copied as one line of text and pasted on another PC.
- Home shows what is happening now: connection and speed, the latest copies,
  volume of the apps that play, macros, window zones, the shelf and this PC.
- Settings: a drawing next to each page shows what the option under the mouse
  does.
- Palette: the right side explains the chosen command, shows its keys and
  leads to where they are changed.
- Route: the way drawn as circles; click one for its numbers, its history and
  what you can do with it (ping, name, watch, copy). The table is still there.
- "Switch between light and dark" as a command, so it can have a shortcut.
- Clipboard: a copied colour shows itself and can be copied as RGB; a copied
  link has an Open button.
- Mixer: the mouse wheel over a slider moves it.
- File search: scrollbar, the list follows the arrows, and a result can be
  dragged out to another app.
- Shortcut sheet: opened on demand, a click runs the command.

### Changed
- Notices are a small island at the top of the screen (or at the bottom) that
  lets clicks through.
- The mouse ring is made of round buttons with the name in the middle.
- Settings files from before 0.6 that followed Windows' light or dark mode
  start in dark, the colours the new look was made for. One click on the sun
  or moon in the settings changes it.
- With windows open the new look takes 7–16 MB more memory than 0.5.0; with
  none it stays under 10 MB. The "Solid" material is the lightest to draw.

### Fixed
- The preview of a window zone kept its first colour after the accent changed.

## 0.5.0 — 2026-12-24 (preview)

### Added
- Network tools, in a window of their own (Hyper+W, the tray, the palette, or
  "Keywright Network" in the Start menu):
  - **Route**: every hop to a site or address with its delay, jitter and loss,
    measured again each second like `mtr`, and one sentence that says where it
    gets worse. Notices when the way changes. Copy the table as text. The
    owner of each hop can be shown (off by default; it asks a public DNS
    service).
  - **Ping**: a host by ICMP, or by opening a TCP port when ICMP is blocked,
    with a live chart, loss, average and jitter.
  - **DNS**: A, AAAA, CNAME, MX, TXT, NS, SOA, SRV, PTR and CAA questions to
    this PC's servers, a well-known one or your own.
  - **Ports**: try up to 64 ports of a host you choose, next to the list of
    ports open on this PC.
  - **Watch**: a list of your sites, addresses and ports. You are told when
    one goes down and when it comes back. Off until you turn it on.
  - **Subnet**: network, range, mask, wildcard and splitting.
- In the palette: `route site.com`, also as `trace` or `mtr`.
- Clipboard history: select a part of the text in the preview and press
  Ctrl+C to copy only that part.
- Clipboard history: images are found by the text in them, read by Windows'
  own OCR on this PC (Settings → Clipboard).
- Accent colour: Windows' own or one of five.
- `keywright --open <action>` starts the program if needed and runs an action.

### Changed
- A new look and a new icon. Settings has ten sections instead of thirteen
  pages; explanations moved behind an ⓘ (they can be shown again in General).
- The clipboard list and preview always show their scrollbars.
- The shortcut sheet is shorter and evenly divided.

### Fixed
- Holding a mouse button for the ring and holding Hyper for the shortcut sheet
  did nothing. The time limit of macro recordings did not work either.
- The shortcut sheet stayed open after Hyper was released.
- Buttons and switches ignored the accent colour.
- A hard black line on three sides of the clipboard history, the palette and
  the other popups, most visible in the light theme.
- Palette: `ping` accepts IPv6 addresses, `ping site.com:443` tests the port,
  and the answers are in the language of the app.
- With the "system" theme, switching Windows between light and dark needed a
  restart of Keywright.

## 0.4.1 — 2026-12-24 (preview)

### Fixed
- Dragging a window with Alt no longer lags or freezes slower apps (Brave,
  Claude and other Chromium-based ones). Every mouse position was sent to the
  app one by one and piled up; now the window goes straight to the newest
  one, at most once per screen frame. Resizing works the same way.

## 0.4.0 — 2026-12-24 (preview)

### Added
- Keywright installs as a regular program: `Keywright-Setup-<version>.exe`
  puts it in the Start menu, Windows search and Installed apps, with an
  uninstaller that asks whether to keep your settings. For your user only, no
  administrator rights. A loose exe has an Install button (Home and General
  pages) that keeps all settings. The portable zip is still there.
- The program shows its name and version in Task Manager and in its file
  properties.
- Copy text from the screen (Hyper+Shift+C): select an area and the text in
  it goes to the clipboard, read by Windows' own OCR on this PC. The picture
  is never saved.
- "Is it the internet or is it me?" (Hyper+Shift+W): tests the adapter,
  router, internet, DNS and web pages and says where the problem is.
- Paste in sequence (Hyper+Shift+Q starts, Hyper+Q pastes the next): copy
  several things, then paste them one at a time, in order.
- Accents (Hyper+Alt+letter, again for the next one; Shift for capitals) for
  Portuguese, Spanish and Italian on any keyboard. The list can be edited.
- Saved desks (Hyper+Shift+D saves, Hyper+D restores): open apps and the
  places of their windows. Several desks can have names and shortcuts.
- Mouse ring (Hyper+Z, or hold a mouse button you choose; off by default):
  up to eight actions around the pointer.
- DNS switching: automatic, well-known services or your own servers. Windows
  asks for administrator permission at each change.
- Network tools in the palette: `ping site.com`, `dns site.com`, `port 443`,
  `site.com:443` and subnet sums such as `192.168.1.10/24`.
- Macro step "Wait for a window", and steps can be added anywhere in a macro.
- Usage summary on the Shortcuts page: what you use, which shortcuts you
  forgot and what would be faster with keys. Counts command names only; can
  be turned off and cleared.

### Changed
- Opened from the Start menu, the installed program shows its window; at
  sign-in and after an update it stays in the tray.
- "Hyper & keys" is now "Keys & mouse".
- Long notices use a wider box and stay longer.

### Fixed
- Window commands chosen in the palette ("Center", "Minimize"...) said there
  was no active window; they now act on the window you came from.
- No more white corners behind the recording indicator and on-screen notices.

## 0.3.1 — 2026-12-23 (preview)

### Added
- Scoop bucket in this repository (`scoop bucket add keywright https://github.com/dalcorsogabriel/keywright`), updated by every release.
- winget manifests for 0.3.0 in `packaging/winget/`, ready to submit.
- README tour animation and release/download badges.

### Fixed
- "Keywright closed unexpectedly" no longer shows after every Windows shutdown
  or sign-out. Windows ended the app before its clean-up ran; now it saves
  history, macros and the shelf, brings ghost windows back and restores
  volumes lowered for a call before the PC turns off.
- That notice now appears only when there is a crash report to open; a power
  cut or a kill from Task Manager is just a line in the log.

## 0.3.0 — 2026-12-15 (preview)

### Added
- Ghost window (Hyper+G): makes the window in front see-through, always on
  top and click-through, so a video or a reference can sit over your work.
  Restore from the tray menu; undone when Keywright exits.
- Paste as: right-click a clipboard item to paste a copied table as
  Markdown, CSV (comma) or CSV (semicolon, for Excel in Italian/Portuguese
  locales), or lines as a bulleted or numbered list. Offered only when the
  text fits, and only from that menu.
- Lower other sounds during calls: while a program uses the microphone,
  other programs get quieter and come back when the call ends (Settings →
  Audio, on by default).
- Power: battery charge, health and charge cycles, and power plan switching
  on the System & network page, plus "Next power plan" and "Battery status"
  commands.

### Changed
- Started by Windows at sign-in, Keywright now stays in the tray and opens
  no window. The welcome page opens only on the very first start.
- The daily update check is on by default (a notification says so once;
  turn it off in Settings → About).

## 0.2.1 — 2026-12-15 (preview)

### Fixed
- Start with Windows silently stopped working when the exe was moved,
  renamed (release files carry the version) or deleted. Keywright now
  points the setting at itself on every start, and Settings → General says
  when Windows would not start it (file missing, another copy, or disabled
  in Task Manager). Turning the option on also clears a "Disabled" set in
  Task Manager.

## 0.2.0 — 2026-12-14 (preview)

Network tools and a System & network page, quick actions, right-click menus
everywhere, multi-select on the shelf, an opt-in update check, and fixes for
popups that could get stuck on screen.

### Added
- Network window (Hyper+W): adapters with IP addresses, gateway, DNS and MAC,
  and the TCP/UDP ports programs listen on, with the program behind each.
  Click a value to copy it. A regular window that stays open beside your
  work. Everything is read locally.
- Settings → System & network: this PC (Windows build, uptime, processor,
  memory, drives), connected adapters, open-port count, and every system
  command with a Run button.
- Public IP, only on request: "Show" on the System page or in the network
  window, or the "Copy my public IP" command. One HTTPS request to
  api.ipify.org (D-035).
- Every settings page ends with "Shortcuts for this section": that page's
  commands with their keys and a Run button. The Shortcuts page has Run
  buttons too.
- Quick actions, in the palette, the tray menu and bindable to any shortcut:
  copy my IP, clear the DNS cache, clean temporary files (older than a day),
  empty the Recycle Bin, restart Explorer, turn the screen off, lock the PC.
- Right-click menus in search results, the shelf, clipboard history, the
  mixer and the network popup.
- Updates: "Check now" in Settings → About, an optional daily check (off by
  default) and "Update and restart", which verifies the download's SHA-256
  before replacing the exe.
- Shelf: select several items (click, Ctrl, Shift, or draw a box) and drag
  them out together.

### Fixed
- Clipboard history: Paste, Plain text and Transform left the popup stuck on
  screen (Esc and clicking outside no longer closed it). Any button that
  closes its own window had the same problem.
- Settings home: the "Move and resize", "Snippets" and "App shortcuts" tiles
  opened another settings window instead of switching the page.
- The recording indicator's Stop button could leave the indicator on screen,
  and the click on it was saved as the last step of the macro (replaying it
  clicked whatever was there). Clicks on Keywright's own windows are no
  longer recorded.
- The shelf no longer asks the disk about every item on every redraw; an
  item on a disconnected network drive could freeze it while selecting.
- The network shortcut is Hyper+W, so it never takes a letter of the
  HJKL/IJKL arrow layers.
- Mixer: device labels no longer wrap and the device name no longer
  disappears in narrow layouts.
- Clipboard preview showed characters and words swapped.
- A broken `keys.toml` was not reported when it changed together with
  `settings.toml`.

## 0.1.0 — 2026-12-14 (preview)

First release for testing on real machines. Everything runs locally: no
telemetry, no network calls, no administrator rights.

### Keyboard
- Hyper key: CapsLock by default (tap = Esc, hold = Hyper, Shift+tap = Caps
  Lock), or Tab, Right Ctrl, Right Alt, Right Shift, Menu, Scroll Lock,
  F13–F20, or none.
- Every action can be rebound in the app with a recorder; duplicates and keys
  Windows already uses are flagged before saving.
- Double-tap shortcuts (Shift, Ctrl or Alt twice).
- Hyper shortcuts can be limited to one app.
- Key remaps, global or per app; navigation layer (HJKL or IJKL as arrows).
- Launchers: open apps, folders, files, URLs or commands with a shortcut;
  start, switch to, or toggle the app.
- Profiles: save the current settings under a name and switch from the
  palette, settings or a shortcut.
- Advanced mode: edit the compiled `keys.toml` by hand (hot reload).

### Windows
- Modifier + drag moves, right-drag resizes; magnet to screen and window
  edges; edge snap with preview; Shift-drop into zones (halves, thirds,
  quarters, grids…); keyboard zones and monitor moves; always on top with a
  coloured border; middle-click and wheel gestures; works on Keywright's own
  windows too. No DLL injection.

### Clipboard
- Encrypted history of text, images (screenshots included), files and rich
  text; fuzzy search, pins, filters, quick paste, plain paste, transforms.
- Drag an item out of the history into another app (text, files, images).
- Skips password managers and content they mark private; sensitive-data
  filter (card numbers, IBANs, private keys, tokens).

### Snippets, macros, audio, search, shelf
- Text expansion with variables and an Espanso importer.
- Macro recorder with a visible recording indicator, editor and encrypted
  storage. Keys are only recorded after you start a recording.
- Per-app volume mixer with output and microphone pickers; volume and mute
  for the app in front; solo (mute every other app); mic mute; output and
  microphone switching; media keys as bindable actions.
- Everything search over its IPC (Everything is not bundled).
- Floating shelf for files.

### App
- Settings window with 12 pages, an explanation on every option, light and
  dark themes, layouts that fit 1366×768 and narrower windows.
- Command palette, tray menu, CLI and named pipe (`keywright run <action>`).
- Crash safety: a crash writes a report and never leaves a keyboard hook
  behind.

### Fixed during the preview
- Opening `snippets.toml` on a PC with no app for `.toml` showed Windows'
  "Select an app" dialog and appeared to freeze; it now opens in Notepad.
- Esc closes the clipboard popup (also after clicking inside it) and the
  shelf when the pointer is over it; screenshots reach the history; the
  window uses the Keywright icon.
- Number fields in settings accept typed values.

### Known limits
- Not code-signed yet: SmartScreen may warn on first run.
- Win+V stays with Windows; Keywright's history is Hyper+V (D-021).
- Features that start from a physical key press are verified by unit tests
  and need a real keyboard to confirm (see FEATURES.md).
