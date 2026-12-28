# Architecture & product decisions

Format: each decision has **Context → Decision → Alternatives rejected → Consequences**.
Status values: `Accepted`, `Provisional` (must be confirmed by a measured spike before Phase E builds on it), `Superseded`.

Research inputs: [Phase A](docs/research/01-phase-a-modules-1-3.md), [Phase B](docs/research/02-phase-b-synthesis-modules-1-3.md).

---

## D-001 · Product name: **Keywright** — `Accepted`

- **Context.** We need an original name with no trademark or project conflict.
- **Decision.** *Keywright*: a *wright* is a maker (shipwright, playwright); a keywright builds with keys. Short, English, easy to say in PT, IT, ES and EN.
  - Checks run on 2026-12-13: GitHub repository search and a general web search found no software named Keywright.
  - Not done: a formal trademark search (EUIPO, INPI, USPTO). See [docs/NAMING.md](docs/NAMING.md).
- **Alternatives.** See [docs/NAMING.md](docs/NAMING.md).
- **Consequences.** The binary, crates, AppData folder and GitHub repository are all `keywright`.

## D-002 · Project license: **GPL-3.0-or-later** — `Accepted`

- **Context.**
  - Most reference projects are GPL: AltSnap, AltDrag, Espanso, Ditto, CopyQ, GlazeWM, keymapper, Actiona.
  - Rule: no copying, but we want zero legal ambiguity if a GPL crate ever becomes the best dependency (for example, parts of the Espanso ecosystem published as crates).
  - We also want to keep the work from being closed by third parties.
- **Decision.** GPL-3.0-or-later for all first-party code. `LICENSE` holds the GPLv3 text.
- **Alternatives rejected.**
  - MIT/Apache-2.0: more permissive, but it would forbid ever linking GPL crates and lets others ship closed forks.
  - MPL-2.0: file-level copyleft, same GPL-dependency problem.
  - LGPL: no benefit for an end-user application.
- **Compatibility of expected dependencies.**
  - MIT, Apache-2.0 (compatible with GPLv3), BSD, ISC, Zlib, Unicode, MPL-2.0 and LGPL are all compatible.
  - The UI toolkit is GPUI (Apache-2.0, D-007), so binaries stay GPL-3.0-or-later. (Slint would have forced GPL-3.0-only; see docs/LICENSING.md.)
  - Never reusable: AutoHotkey code (GPL-2.0-only is incompatible with GPLv3).
  - Enforced by `cargo-deny` (D-015). Full review: [docs/LICENSING.md](docs/LICENSING.md).
- **Consequences.**
  - Anyone redistributing modified binaries must publish source.
  - The copyright holder can still re-license their own code later. Outside contributions would then need a CLA or DCO-based agreement; to be decided when the first external PR arrives.
- ⚖️ *Not legal advice.* The GPL-3.0-only ↔ GPL-3.0-or-later combination is standard practice, but this should be confirmed if the project is ever commercialized.

## D-003 · Language, toolchain and build — `Accepted`

- **Decision.**
  - Rust stable, pinned with `rust-toolchain.toml`. Target `x86_64-pc-windows-msvc`; `aarch64-pc-windows-msvc` later.
  - Win32 access through Microsoft's `windows` crate (MIT/Apache-2.0).
  - **CI on GitHub Actions `windows-latest`** builds, tests and packages every push. Contributors do not need Rust installed to get binaries.
  - The README documents the local install path anyway: `rustup` plus *Visual Studio Build Tools* with the "Desktop development with C++" workload.
- **No async runtime** (no tokio). Std threads plus `crossbeam-channel`, which keeps idle memory and thread count low. Async can be added inside a single module if a real need appears.
- **Alternatives rejected.**
  - `winapi` (unmaintained).
  - `windows-sys` alone: we use it where binary size matters, but the COM-heavy modules (audio, clipboard OLE) need `windows`.

## D-004 · Keyboard & mouse capture — `Accepted`

- **Context.**
  - Modules 1, 2, 3 and 5 all need to observe, and sometimes swallow or replace, input. No admin, no driver, no DLL injection.
  - Windows silently removes a low-level hook whose callback exceeds `LowLevelHooksTimeout`.
- **Decision.**
  - One dedicated **input thread** (`THREAD_PRIORITY_TIME_CRITICAL`) installs `WH_KEYBOARD_LL` and `WH_MOUSE_LL` and runs its own message loop.
  - The callback does only O(1) work. It normalizes the event, runs the pure state-machine pipeline (Phase B §1) and returns PASS, SWALLOW or REPLACE.
  - All side effects (launch app, show UI, write DB) are posted to worker threads.
  - Our own `SendInput` events carry a signature in `dwExtraInfo` and are ignored by the pipeline, which prevents feedback loops.
  - A **watchdog** tracks callback duration (p50/p99 exported to the inspector). It re-installs the hooks after a timeout, sleep/resume or session unlock.
  - **Menu masking.** A lone Alt or Win release after we consumed a gesture is followed by an unassigned VK so menus and Start don't open.
  - Simple global shortcuts that need no layer logic use `RegisterHotKey`. It is more robust (works even if hooks are dropped) and gives free conflict detection (D-006).
- **Alternatives rejected.**
  - **Interception driver**: admin install and reboot, commercial use needs a paid license, unmaintained since 2021, unsigned kernel driver risk.
  - **Raw Input only**: can observe but cannot block or replace keys.
  - **DLL injection / `SetWindowsHookEx` global non-LL hooks**: forbidden by project rules; AV-hostile; breaks with 32/64-bit mixes.
  - **`rdev` crate**: generic, limited grab support on Windows, does not expose the hook-thread control we need. Writing the ~300 lines ourselves is safer.
  - **Kernel driver**: requires EV signing and attestation; out of scope.
- **Consequences.** The pipeline core is platform-independent and fully unit-tested (deterministic event scripts with virtual time). Only `keywright-input-win` touches Win32.

## D-005 · Elevated windows (UIPI) — `Accepted (no elevation by default)`

- **Context.** A medium-integrity process cannot receive input from, inject into, or move windows of elevated processes. `uiAccess=true` bypasses this, but it requires an Authenticode-signed binary installed in a secure location (Program Files), which means admin.
- **Decision.**
  - The MVP runs non-elevated and **detects** when the target is elevated, then shows a one-time notice.
  - Post-MVP option: an opt-in elevated helper registered as a Task Scheduler task ("run with highest privileges") that handles only window moves and input for elevated targets over the same IPC.
- **Rejected.** Always running elevated: security and UX cost, and it breaks the "no admin" goal.
- ⚠️ **Flag:** `uiAccess` would need signing plus an admin install. Not planned.

## D-006 · Hotkey conflict detection — `Accepted`

- **Decision.** Three sources, merged in the UI:
  1. `RegisterHotKey` probe: a combo already registered by Windows or another app fails to register.
  2. Known Windows shortcuts table (maintained in-repo, Windows 11 24H2/25H2).
  3. Known tools: PowerToys (parse its settings JSON in `%LOCALAPPDATA%\Microsoft\PowerToys` when present), AutoHotkey (running `AutoHotkey*.exe` plus loaded script paths, flagged as "may intercept"), Espanso (its toggle key), AltSnap (read `AltSnap.ini`).
- **Limits.** Hook-based tools cannot be enumerated reliably. Detection for them is best-effort and labelled as such.

## D-007 · UI stack: **GPUI** (`gpui-pre` + `gpui-component`) — `Provisional (spike S1)` · revised 2026-12-13

**Requirements:**
- idle < 40 MB with no windows open
- popup time-to-first-frame < 100 ms
- Fluent look with Mica/Acrylic
- light/dark
- 60 fps animations
- Per-Monitor-V2 DPI
- screen reader support
- keyboard-first
- works well at 1366×768

| | GPUI | Slint | egui | iced | Tauri |
|---|---|---|---|---|---|
| License | **Apache-2.0** | GPL-3.0-only / royalty-free (badge) / commercial | MIT/Apache | MIT | MIT/Apache |
| Model | Retained, GPU (D3D11 on Windows; WARP software fallback) | Declarative `.slint` + Rust | Immediate mode | Elm-style | WebView2 |
| Widget kit | `gpui-component` / `gpui-kit` (Longbridge, Apache-2.0, ~1.2M downloads) | Built-in incl. `fluent` style | Built-in, tool-like | Built-in | Any web kit |
| Accessibility | AccessKit → UI Automation **upstream** (`accesskit_windows` is a dependency of `gpui-pre-windows` 0.3.16) | AccessKit | AccessKit (eframe) | Not upstream (#552) | Browser a11y |
| Proven on Windows desktop | **Zed; rustyfiles** (file manager: Mica, 52 ms folder open, ~32 MB per window) | Many apps | Many tools | Some | Many |
| Popup cold start | Fast | Fast | Fast | Fast | Slow (WebView2 init) |
| API stability | `gpui` 0.3.0 standalone since 2026-12-09; `gpui-pre` 0.3.x churns | 1.x stable | Stable-ish | Breaking releases | Stable |

- **Decision.** GPUI through `gpui-pre` 0.3.x plus `gpui-component` (pinned exact versions, like rustyfiles does).
  - Mica/Acrylic come from `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE)` on the window HWND, the approach rustyfiles ships.
  - Our design tokens (Phase D) are mapped onto gpui-component's theme.
- **Why it changed from Slint** (see [docs/LICENSING.md](docs/LICENSING.md) §1):
  1. Slint under GPL makes every binary GPL-3.0-only, and its commercial dual licensing creates an ambiguity with SignPath's "no commercial dual-licensing for all components" condition. Signing is essential for a hooks-based app.
  2. GPUI now ships AccessKit/UIA support upstream, which removes our main objection.
  3. GPUI is the visual and performance reference we target (Zed, rustyfiles).
- **Risks.**
  - API churn: pin exact versions and wrap GPUI behind our own `keywright-ui` crate.
  - Idle memory with no window open is **unknown**; measured in S1.
  - The GPU device costs memory. GPUI's WARP path, as used by the rustyfiles fork, is an option for tiny popups.
- **Fallback.** Slint (accepting GPL-3.0-only binaries), then egui. Tauri and iced stay rejected (latency/memory; accessibility).
- **Spike S1 (gate before Phase E UI work).** A minimal GPUI app on Windows 11 measures:
  - (a) private bytes with tray only, and after opening/closing a window ×10
  - (b) hotkey → first frame of a popup
  - (c) Mica behind the window
  - (d) Narrator reads a form
  - (e) 60 fps list scroll at 1366×768
  - If (a) fails, try the two-process split (D-008) before switching toolkit.
- **S1 result (CI VM, 2026-12-13; [bench/results/s1-gpui.md](bench/results/s1-gpui.md)).**
  - Idle with no window: **7.9 MB** private, **0.000 %** CPU.
  - First frame: **~36 ms** warm median; **112 ms** for the very first window (cold D3D11 device), so pre-warming is needed.
  - After 10 windows: 16.4 MB private.
  - Must set `QuitMode::Explicit` (GPUI quits on last window close by default on Windows).
  - Still open: (c) Mica on real Windows 11, (d) Narrator, (e) 60 fps scroll, and a re-run on a physical laptop. Status stays `Provisional` until then, but the memory/CPU risk is retired.

## D-008 · Process model — `Accepted` (S1, 2026-12-13)

- **Decision.**
  - Single process `keywright.exe` with a core thread (tray, module host, IPC), the input thread (D-004), a worker pool (2 threads) and a UI thread that creates windows lazily.
  - With no windows open, UI resources are released (software renderer, no GPU context).
- **Alternative kept for S1.** `keywright.exe` (core, no UI libraries loaded) plus `keywright-ui.exe` launched on demand. Chosen only if S1 shows the single process cannot meet the idle target.
- **S1 outcome.** The single process idles at 7.9 MB private with GPUI loaded, far under 40 MB, so the two-process split is **not needed**. Keep single process.
- **C1 outcome.** The tray app with the keyboard hook idles at 2.0 MB private (CI VM; [bench/results/core-c1.md](bench/results/core-c1.md)).

## D-009 · Configuration — `Accepted`

- **Decision.**
  - Human-editable **TOML** files in `%APPDATA%\Keywright\` (one file per module plus `core.toml`).
  - Parsed with `toml_edit`, so GUI writes **preserve user comments and ordering**.
  - Every file has `schema_version`; migrations run on load.
  - `notify` watches the folder with a 150 ms debounce for hot reload.
  - An invalid file keeps the last good config active and shows the error with line and column in the UI and a toast.
- **Portable mode**: if `keywright.portable` exists next to the exe, all config and data live beside it.
- **Profiles** are folders under `profiles/`; export/import is a zip of config plus optional data.
- **Rejected.**
  - JSON: no comments.
  - YAML: ambiguous typing.
  - Registry: not diffable or portable.

## D-010 · Data storage & encryption — `Accepted` · revised 2026-12-13

- **Decision (revised).**
  - One encrypted **vault file** per kind of data in `%LOCALAPPDATA%\Keywright`: `clipboard.vault`, `macros.vault`, `shelf.vault`. Each file is JSON sealed with **XChaCha20-Poly1305** (RustCrypto) and written atomically (temp file + rename).
  - The 32-byte key is random and stored only wrapped with **DPAPI** (`CryptProtectData`, user scope) in `vault.key`. Copying the files to another user or PC does not open them.
  - A damaged or undecryptable file is renamed to `*.damaged`, logged and never overwritten silently.
  - Writes are debounced (0.8 s) and flushed on quit.
  - Search runs in memory over the decrypted list (300 items by default), so no plaintext index exists on disk.
- **Why the change from SQLite.** The data is small (hundreds of items). Whole-file sealing avoids per-row schemes, a C dependency (bundled SQLite) and any plaintext index. If history ever needs thousands of items with full-text search, SQLite returns as an option.
- **Not done yet.** Optional passphrase (Argon2id second wrap).
- ⚠️ DPAPI protects against offline disk theft and other users, **not** against malware running as the same user. Documented as such.

## D-011 · Local API, CLI and single instance — `Accepted`

- **Decision.**
  - Named pipe `\\.\pipe\keywright-<user-SID>` with a DACL limited to the current user, speaking **JSON-RPC 2.0**, newline-delimited.
  - The same `keywright.exe` acts as the CLI (`keywright run palette`, `keywright clip list`, `keywright macro play <name>`, `keywright config reload`).
  - Single instance: a named mutex; a second launch forwards its arguments over the pipe and exits.
- **Rejected.**
  - Localhost TCP (Kanata-style): reachable by any local process and exposed to browser DNS-rebinding mistakes.
  - COM server: heavy.
  - WM_COPYDATA: used *only* as a client for Everything 1.4 compatibility.

## D-012 · Module / plugin architecture — `Accepted`

- **Decision.**
  - Cargo workspace layout:
    - `keywright-core`: module host, config, event bus, action registry, IPC
    - `keywright-input`: pure pipeline
    - `keywright-input-win`: hooks and SendInput
    - `keywright-ui`
    - one crate per module: `mod-keys`, `mod-windows`, `mod-macros`, `mod-clipboard`, …
  - A module implements `trait Module` with:
    - `manifest()`: id, name, version, config schema, default bindings
    - `start(ctx)` / `stop()`
    - `on_event(&Event)` for bus events
    - `actions()`: named **verbs** (e.g., `windows.maximize_in_zone`) that hotkeys, the palette, the CLI and macros can all invoke
    - `settings_page()`: GPUI view built on our `keywright-ui` components
    - and, for input modules, a pipeline stage.
  - Modules never call each other directly. They talk through the bus and actions.
  - Each module is behind a cargo feature and a runtime on/off switch.
  - **Adding a feature = adding an action (and optionally a setting).** This is the main extension point.
- **External plugins**: out-of-process over the named-pipe API (any language). In-process WASM plugins are reconsidered after MVP.
- **Rejected.**
  - Rust `dylib` plugins: no stable ABI.
  - WASM now: `wasmtime` adds memory and binary size before there is any demand.
  - Embedded scripting now (Rhai/Lua): deferred; Rhai is the candidate for macro conditions later.

## D-013 · Installer & distribution — `Accepted` (S2, 2026-12-13)

- **Decision.** No admin, ever, for the default install. Two artifacts per release:
  1. **Portable zip** (also the Scoop manifest source).
  2. **Per-user installer** into `%LOCALAPPDATA%\Keywright.App` (Velopack installs to `%LOCALAPPDATA%\<packId>`), with Start-menu entry, "start at login" option and clean uninstall.
     - The packId must **not** be `Keywright`: uninstall deletes the whole install folder, and user data lives in `%LOCALAPPDATA%\Keywright` (D-010). Uninstall keeps user data unless the user ticks "also delete my data".
     - Candidate: **Velopack** (MIT, has a Rust SDK, per-user install, delta updates).
     - Fallback: Inno Setup with `PrivilegesRequired=lowest`.
- **Updates**: the check is **off by default** (privacy); the first-run wizard asks.
- **winget**: manifest pointing at the per-user installer with silent switches. **Scoop**: manifest for the portable zip.
- **Rejected.**
  - MSIX: requires a trusted signing certificate even to install locally, so unsigned early builds are painful.
  - WiX MSI: per-user MSI is fragile and the toolchain is heavy.
- **Spike S2**: verify Velopack per-user install, uninstall, "start at login" and winget silent install on a clean Windows 11 VM (GitHub `windows-latest` runner).
- **S2 result ([bench/results/s2-velopack.md](bench/results/s2-velopack.md)).** Velopack chosen.
  - 10.8 MB installer, `asInvoker` (no admin prompt), HKCU-only entries, Start-menu shortcut.
  - Install hook registered "start at login"; silent uninstall in 5.2 s left nothing behind.
  - The crate links an HTTPS client (permissive licences); it is used only if the user enables update checks.
  - Not yet tested: winget, a non-admin account, SmartScreen on the unsigned installer, updates.

## D-014 · Code signing & antivirus false positives — `Provisional (blocked by repo visibility)`

- **Context.** Low-level hooks plus SendInput are classic AV heuristics (dual-key-remap #72).
- **Decision.**
  - Reproducible builds: pinned toolchain, `cargo build --locked`, `cargo-auditable` metadata, CI-only release builds, SHA-256 sums published.
  - VirusTotal report link per release; false positives submitted to Microsoft Defender.
  - **Signing**: SignPath Foundation (free for OSS).
- ⚠️ **Blocking condition:** SignPath's free program requires a **public** open-source repository. While the repo stays private, releases are unsigned. Alternatives:
  - Azure Trusted Signing (paid, monthly; individual-developer eligibility by country must be checked)
  - stay unsigned until going public.
- No SmartScreen reputation is possible without signing. The README will warn users.
- SignPath conditions checked against our plan in [docs/LICENSING.md §6](docs/LICENSING.md). Besides the public repo, we need MFA, a code-signing policy page and team roles.

## D-015 · Dependency hygiene & notices — `Accepted`

- **Decision.**
  - `cargo-deny` in CI with a license allowlist (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0, LGPL-2.1+/3.0, GPL-3.0) and advisory checks.
  - `THIRD_PARTY_NOTICES.md` generated by `cargo-about` on every release.
  - New dependencies must be justified in the PR (size, maintenance, license).

## D-016 · Clean-room policy — `Accepted`

- **Decision.**
  - We study **behavior** (docs, UI, release notes, issue titles, public file formats such as `AltSnap.ini`, Espanso YAML and Ditto's DB schema as documented or observed in the user's own files).
  - We do **not** read or transcribe source code of GPL or closed reference projects, and we do not decompile anything.
  - Komorebi is source-available with restrictive terms: behavior-only inspiration.
  - **Permissively licensed projects** (MIT/Apache: PowerToys, EarTrumpet, rustyfiles, Whim) **may** be read. Small reused parts keep their license notice at the reuse site and in THIRD_PARTY_NOTICES.
  - Any exception (e.g., using a GPL crate as a dependency) is recorded here with its license.
- **Importers** parse the user's own config files. File formats are not copyrightable expression, but ⚖️ flag: importer test fixtures must be written by us, not copied from upstream repositories.

## D-017 · Privacy — `Accepted`

- **Decision.**
  - No telemetry, no analytics, no network calls by default.
  - The only optional network feature is the update check (opt-in).
  - Crash reports are written locally, and the user chooses to share them.
  - The recorder runs **only** inside a user-started recording with a visible indicator.
  - Clipboard and macro capture skip apps on a deny-list (password managers: KeePass/KeePassXC, Bitwarden, 1Password, Windows Credential UI). They also skip clipboard formats flagged as sensitive (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory=0`).

## D-018 · Default keybinding policy — `Accepted`

- **Decision.**
  - Hyper-first defaults (see the Phase B §6 table).
  - Only **left** Alt for window gestures (right Alt = AltGr on ABNT2/IT).
  - No defaults on `Ctrl+Alt+<char>` or on the real Office-key chord.
  - Combos commonly taken by other tools are reserved: `Alt+Space`, `Win+V`, `Win+J`, `Ctrl+Alt+G`.
  - Win+V takeover is opt-in.

## D-019 · Testing & benchmarks — `Accepted`

- **Decision.**
  - **Unit tests**: pure pipeline with scripted events and virtual time (tap-hold edges, roll-over, menu masking, click-through). Runs on Linux and Windows CI.
  - **Windows integration tests**: hooks plus SendInput on `windows-latest` (interactive desktop session available on GitHub runners; to verify in S1).
  - **Benchmarks** (`keywright-bench`, results as JSON in `bench/results/`, reproducible command in README):
    - idle private working set after 10 min
    - idle CPU % over 10 min (`GetProcessTimes`)
    - hook callback latency p50/p99
    - hotkey → popup first frame
    - config reload time
  - Numbers are **targets to validate**, never claims, until measured.

## D-021 · Win+V and other system hotkeys are not taken over — `Accepted`

- **Decision.** Win+V belongs to Windows. Keywright's clipboard history opens with **Hyper+V** and leaves Windows' own history untouched. Keywright never registers or swallows Win+V, Win+J, Alt+Space or Ctrl+Alt+G.
- **Why.** Win+key system hotkeys cannot be re-registered by apps; intercepting them in the hook would fight Windows and other tools.

## D-022 · App architecture on GPUI — `Accepted`

- GPUI owns the UI thread and its message loop. A hidden Win32 window on that same thread holds the tray icon, the clipboard listener (`AddClipboardFormatListener`), power/session notifications and Everything IPC replies.
- The input thread, the pipe server and the file watcher send events into one channel. A GPUI task drains it with `&mut App`. All state is one GPUI global (`Keywright`).
- Popups (palette, clipboard, mixer, search) are created on demand and **closed**, not hidden, when dismissed, so an idle Keywright holds no UI memory.
- Navigation keys in popups are intercepted per window before the text field sees them.

## D-020 · Everything integration (preview for module 8) — `Accepted`

- **Decision.**
  - Detect a running Everything and query it with the documented IPC (`WM_COPYDATA`, QUERY2, full path + folder flag). `es.exe` uses the same IPC, so it adds nothing when Everything is not running and is not used.
  - **Never bundle or redistribute** Everything or `es.exe`.
  - If it is missing, show install guidance and a link.

## D-023 · Crash safety: no blocking Win32 calls on the UI thread — `Accepted` (2026-12-14)

- **Problem.** Opening `snippets.toml` from settings froze the PC and then crashed the app. `ShellExecute` on the UI thread can pump messages and re-enter GPUI while it is mid-update; with the low-level hook on the same process, a stalled UI thread also stalls everyone's keyboard.
- **Decision.**
  - Shell calls (open file/folder/URL, launchers), clipboard writes, focus changes and the audio default-device switch run on a dedicated worker thread (`win/shell.rs`). Results come back as events.
  - A panic hook and an unhandled-exception filter write `crash-report.txt` and call `TerminateProcess`, so a crash never leaves a hook installed in a half-dead process. A `running.marker` file tells the next start that the last exit was not clean; the user is only told when that run also left a report.
  - Clean-up (save, unghost, restore volumes, remove the marker) runs from GPUI's quit callback. At sign-out or shutdown GPUI answers `WM_ENDSESSION` by running that callback and exiting at once, so an event queued for later is never handled.
  - GPUI entities are never updated from inside their own update; such work goes through `cx.defer`.
  - Text files (`.toml`, `.txt`, `.log`…) open in Notepad directly when Windows has no app for the extension. CI showed that Windows 11 does not fail in that case: it opens the modal "Select an app to open this .toml file" dialog, which takes focus over everything. `shell::has_handler` asks the registry first (`AssocQueryStringW`) and treats `OpenWith.exe` as "no app".
- **Rejected.** Catching panics and continuing: state may be inconsistent and the hook would stay live.

## D-024 · Keyboard profile lives in settings; `keys.toml` is advanced mode — `Accepted` (2026-12-14)

- **Decision.** Hyper key, tap behaviour, timing, remaps and shortcuts are stored in `settings.toml` and edited in the app. `keyboard::compile` turns them into the engine keymap.
  - Shortcuts that use Hyper go through the input engine. Shortcuts without Hyper use `RegisterHotKey`, so they work even if the hook is paused.
  - Hyper combines with Shift only (Ctrl/Alt/Win with Hyper add little and collide with apps).
  - **Advanced mode** exports the profile to `keys.toml`; from then on that file is the source and the app only shows it. A broken `keys.toml` keeps the running keymap and shows the error (D-009).
  - Before saving, the recorder warns about duplicates and about combos Windows already uses (`keyboard::reserved`).
- **Why.** Everything should be configurable in the app without editing files, with a power-user escape hatch.

## D-025 · One icon resource for window, tray and exe — `Accepted` (2026-12-14)

- **Decision.** `build.rs` draws the icon in code (`keywright-core::icon`) and embeds it as a Win32 `.ico` resource. Windows, the tray and Explorer read it by resource id. No image files, no third-party icon sets.
- **Why.** The settings window showed the default icon. One source means the three places can't drift.

## D-026 · Default audio output via an undocumented interface — `Accepted with risk` (2026-12-14)

- **Decision.** "Make default" and `audio.next_output` use `IPolicyConfig`, a COM interface Windows itself uses but does not document. It is called on the shell worker (D-023); any failure is reported in a notice, never a crash.
- **Risk.** Microsoft may change it in an update. Many volume tools rely on the same interface.
- **Legal note.** ⚖️ We did not disassemble Windows. Our code only uses two GUIDs and one method slot that have been publicly known for over a decade; it is a minimal declaration written by us, not copied from another project. Calling an undocumented OS interface is unsupported but not, on our reading, a licence breach. To be reviewed by counsel before a commercial release.
- **Fallback.** If it fails, the settings page links to Windows' Sound settings.

## D-027 · Settings window layout — `Accepted` (2026-12-14)

- **Decision.**
  - 12 pages in a sidebar. Under 760 px the sidebar shows icons only (with tooltips); when the content is under 620 px, rows stack label-above-control so text wraps instead of being cut.
  - Every option has a one-line explanation in the user's language.
  - Content is capped at 920 px wide for reading comfort; minimum window 440×380; default size fits 1366×768 with the taskbar.
  - Custom title bar with Mica. Destructive buttons ask for a second click instead of a modal dialog (keyboard-friendly, no focus trap).
  - Editors (shortcuts, remaps, launchers, snippets, macros, app lists) live in the window; files are an optional power-user path.

## D-028 · Coexistence with other tools — `Accepted` (2026-12-14)

- **Decision.** The Home page lists running processes (Toolhelp snapshot, names only, never sent anywhere) and warns when a tool overlaps an enabled module: AltSnap ↔ Windows; Espanso ↔ Snippets; PowerToys Keyboard Manager, Kanata, KMonad ↔ Hyper key. AutoHotkey, Ditto, CopyQ and FancyZones get an informational note.
- **Why.** Many users already run Espanso, AltSnap, PowerToys or EarTrumpet. Two hooks reacting to the same key or gesture cause double actions that look like Keywright bugs. Warning is better than silently disabling either tool.
- **Rejected.** Auto-disabling our module, or closing the other tool: surprising and intrusive.

## D-029 · Per-app shortcuts are Hyper-only — `Accepted` (2026-12-14)

- **Decision.** A shortcut can carry an `app` (exe name). Hyper shortcuts with an app go to `[layers.hyper.apps."<exe>"]` in the compiled keymap; the engine looks there first while that app has focus (Shift still beats plain, the app beats everywhere). The settings page sets it per action from a menu of running apps, read only when the menu opens.
- **Why not every shortcut.** Shortcuts without Hyper use `RegisterHotKey`, which is global: limiting one to an app would mean swallowing the keys everywhere else and re-sending them, which breaks other apps' own shortcuts. The compiler reports such entries instead of silently ignoring the app.
- **Rejected.** Profiles that switch automatically with the focused app: heavier, and surprising when settings change under you.

## D-030 · Esc targets are sent to the hook — `Accepted` (2026-12-14)

- **Decision.** The UI tells the hook which windows Esc should close: the open transient popups and the shelf. The hook only acts on Esc when the window in front is *not* one of them (then GPUI gets the key itself): it sends `popup.close` while a popup is open, or `shelf.close` when the pointer is over the shelf. The Esc release is swallowed with it.
- **Why.** Before, the hook guessed from "is another process in front"; a click inside the popup (or on the shelf) could leave Esc with nobody to handle it.

## D-031 · Drag out of the clipboard with the shell's data object — `Accepted` (2026-12-14)

- **Decision.** `SHCreateDataObject` + `SetData` (HGLOBAL) + `SHDoDragDrop` with the shell's default drop source; images also go out as a PNG file in a temp folder we clean. The drag runs from a spawned task, never inside a GPUI event handler, because the OLE drag loop pumps window messages (D-023).
- **Why.** No custom `IDropSource` / `IDataObject` COM classes to maintain; the shell's objects already handle formats and cursors.

## D-049 · The look is a setting, and every mix stays readable — `Accepted` (2026-12-26)

- **Decision.** The look is data (`[look]` in `settings.toml`): background, two colours, letters, material, light, corners, movement and a few shapes, with eight ready-made styles. The user picked the default, "Aurora", from a page with every combination. All colours that carry text are computed in `keywright-core/src/look.rs` from those few choices and nudged until they reach the contrast of DESIGN.md §3; a unit test tries every background with every offered accent in light and dark. A high-contrast theme of Windows wins over all of it, and Windows' "Transparency effects" and "Animation effects" switches are followed.
- **Dark by default.** New installations start dark. Files from before 0.6 that said "as in Windows" become dark once, because the look was designed there; files that chose light or dark keep their choice.
- **Why.** Utilities are on screen all day and tastes differ. A few choices with checked results give more freedom than a list of themes and cannot end in grey on grey.
- **Cost.** The background is drawn once and only the light under the mouse moves; nothing animates while nobody touches the app. A closed window costs nothing, as before.
- **Revises.** D-046's brand colour and list of accents; DESIGN.md's Mica windows (still available as the style "Like Windows").

## D-050 · Two letters come with the app — `Accepted` (2026-12-26)

- **Decision.** Figtree (four weights) and Sora (two weights) are compiled into the exe, unmodified, under the SIL Open Font License 1.1; the licences are in the repository, in the notices of each release and linked from About. Any installed letter can be chosen instead.
- **Why.** The chosen look depends on them and they are not part of Windows. 0.25 MB. They are registered for this process only; nothing is installed.
- **Revises.** DESIGN.md §4 ("none are bundled").

## D-051 · Home measures only while it is on screen — `Accepted` (2026-12-26)

- **Decision.** The live blocks read counters Windows already keeps (bytes per adapter, volume, battery, memory) once a second while the Home page is visible, and stop when it is minimized, closed or another page is open. The delay to the internet needs a ping to a server outside, so it is a separate switch, off by default.
- **Why.** A dashboard that keeps working behind closed doors is what makes utilities slow, and "nothing leaves the PC unless you ask" stays true.

## D-052 · The light at the edges is four click-through windows — `Accepted` (2026-12-26)

- **Decision.** While Hyper is held, a thread of its own draws four layered windows along the edges of the screen in use, about 130 ms after the key went down, and removes them after it is released. The mouse goes through them, they never take the focus, and they stay away from full-screen apps. A switch turns them off, and then the thread does not exist.
- **Why.** Hyper is a mode, and a mode should be visible. The keyboard thread only posts a message, so typing is never delayed by drawing. One full-screen window would cost several times the memory.

## D-053 · The settings are searched through an index with synonyms — `Accepted` (2026-12-26)

- **Decision.** `keywright-core/src/find.rs` lists every option with its page, its name in English and Portuguese and words people may type instead. The search ignores accents, small words and small typing mistakes. A unit test reads the pages' source and fails when an option is missing from the list or the list names one that is gone.
- **Why.** Names alone are not enough: people look for "transparency" or "tema", not for "Material". A list next to a test cannot fall behind the pages.
- **Rejected.** Collecting the rows while drawing (only knows the pages already opened, and has no synonyms).

## D-054 · Own styles belong to the user, not to a profile — `Accepted` (2026-12-26)

- **Decision.** A saved style is a name and the same line of text "Copy to share" gives (`[[styles]]` in `settings.toml`), at most 24. Loading a profile or starting over keeps them. Switching styles, one or several in a row, can be undone until Keywright quits.
- **Why.** A mix that took time to make must not be lost by one click on another tile or profile.

## D-055 · Measurements stop when nobody can see them — `Accepted` (2026-12-26)

- **Decision.** Ping, route and the delay on Home stop after their window has been minimized or on another virtual desktop for 5 minutes; the time can be changed or turned off. Results stay on screen with a note and "Start again"; Home goes on by itself when it is seen again. A window merely covered by another one still counts as seen. While nobody can see it, no window is redrawn. Watched servers are not affected: working unattended is their purpose.
- **Why.** A forgotten ping sends packets to somebody else's server for days and keeps a laptop from resting. Someone who wants a long test can choose "Never".
- **Open windows rest too.** A window is drawn when something in it changes. Changing the app's state tells every window, so periodic work reads first and writes only what is different; CI measures each page of the settings while nobody touches it.
- **Revises.** D-048 (a measurement ended only with Stop or by closing the window).

## D-056 · Windows come back where they were — `Accepted` (2026-12-26)

- **Decision.** The place, size and screen of the settings and network windows are kept in `places.toml` in the data folder, written one second after the window stands still. The place is used only when that screen is still connected, and is moved inside it if needed.
- **Why.** It belongs to this PC and its screens, so it is not part of the settings, profiles or backups.

## D-057 · The latest version comes from a file, not from the API — `Accepted` (2026-12-28)

- **Decision.** The check reads `bucket/keywright.json` (the Scoop manifest every release writes once its files are up) from raw.githubusercontent.com. Only when it names a newer version is the release list asked for the notes, and the update works without that answer. If the file cannot be read, the release list is asked as before.
- **Why.** GitHub's API allows 60 requests an hour per address without an account. Offices, mobile networks and VPNs share one address among many people, so the check failed with 403 for reasons the user could not see or change.
- **Checked.** CI cuts off the API, then finds, downloads, verifies and starts the latest release.
- **Revises.** D-034 (one request to the release list).

## D-058 · The Home page is the user's — `Accepted` (2026-12-28)

- **Decision.** "Customize" on Home turns the page into a list of its blocks: each can be hidden, moved (dragged, or with its arrows) and made small, medium or wide, with a small drawing of the result beside it. Two blocks are new and hidden at first: the watched servers, and a row of commands the user picks (or, while none is picked, the ones used most). The Hyper line at the top and the switches at the bottom can go too. Saved as a short list in `[home]` of `settings.toml`; the list stays empty while the page is as it was at first, so a new version may still improve the default.
- **Why.** The page showed the same nine things to everybody. A list with arrows works with the keyboard and a screen reader; free placement on a grid would not, and would have to be done again for every window width.
- **Rejected.** Dragging the blocks on the page itself (a block is full of things to click); pixels instead of three sizes.

## D-059 · A key whose release went unseen is let go — `Accepted` (2026-12-28)

- **Decision.** Windows does not always tell the hook about a release: the lock screen, an administrator's window, another desktop. Before acting on a held key (Alt + drag, Hyper) Keywright compares its own idea with what Windows says and lets go of what is no longer down. A watchdog notices when Windows removed the hooks (it does that to slow ones, without a word), installs them again and writes it to the log. A key pressed for a Keywright window is kept from the app behind it until it is released.
- **Why.** The alternative is a keyboard that behaves as if Alt were held until the user presses it again, which looks like a broken PC.

## D-060 · The user's files are never lost — `Accepted` (2026-12-28)

- **Decision.** Every file is written beside the old one, flushed to the disk and then renamed over it. A settings or snippets file with a mistake is left as it is, copied to `settings.broken.toml`, and the last good one (`settings.good.toml`) is used until the mistake is gone. A vault that cannot be read is renamed (`clipboard.damaged`) instead of being written over; without its key nothing is written at all until the user presses "Begin new files". Files are written on a thread of their own, so a slow disk does not hold the window.
- **Why.** Before this, starting with a damaged history and copying one text replaced the whole history with that text.

## D-061 · Stable releases — `Accepted` (2026-12-28)

- **Decision.** From 1.0.0 on, releases are normal GitHub releases (the "latest" one); versions below 1.0 and versions such as `1.1.0-beta.1` stay pre-releases. The settings file keeps its schema number: a newer version reads older files, and an older version refuses a newer schema instead of losing what it does not know.

## D-048 · Network tools are part of the app, and run only while you look — `Accepted` (2026-12-24)

- **Decision.** Route, ping, DNS, ports, watch and subnet live in one window with one tab each, next to the addresses and the connection test (D-038). They use Windows' own ICMP calls, which need no administrator rights, and plain sockets. A measurement starts with a click or a command and ends with Stop or when the window closes; another tab does not interrupt it. Port tests take at most 64 ports of one host per run. Watching servers is the only thing that runs by itself: off by default, only for targets the user typed, at most 30, every 15 s or slower, and silent while the PC is offline.
- **Why.** The author and many of the users Keywright wants to reach work with networks, and today they keep four or five tools open for this. A separate program would need its own tray, updates and settings; a window that costs nothing while closed gives the same separation, and its own Start menu entry makes it findable.
- **Privacy.** The log says how many watched servers are down, never which. The owner of a hop comes from Team Cymru's public DNS interface; it shows them the addresses on the route, so it is off by default and the switch says so.
- **Limits.** Routers may answer slowly or not at all without losing traffic, so loss is only blamed on a hop when it continues to the end. ICMP can be blocked; ping can use a TCP port instead.
- **Rejected.** Port ranges and whole subnets as targets (a scanner is another kind of tool, and is easily misused); packet capture (needs a driver and administrator rights); calling `tracert.exe` and reading its text (translated by Windows, slow).

## D-047 · Text inside copied images is indexed on this PC — `Accepted` (2026-12-24)

- **Decision.** When an image enters the clipboard history, Windows' OCR (D-041) reads it once in the background, and the text is stored encrypted with the item so that the search finds it. A switch in Settings → Clipboard turns it off. If the text holds something the sensitive-data filter would refuse, it is not stored.
- **Why.** Screenshots are hard to find again by thumbnail. No model is shipped and nothing leaves the PC.
- **Limits.** Only languages installed in Windows are read. Small or stylised text may be missed.

## D-046 · Fewer words on screen — `Accepted` (2026-12-24)

- **Decision.** Settings shows names and controls. An explanation sits behind an ⓘ, and one switch in General shows them all again. Thirteen pages became ten sections, with tabs where a section has several pages. The brand colour is blue instead of copper and the icon is a keycap. The accent is Windows' own or one of five, each checked for contrast in light and dark by a unit test.
- **Why.** An explanation under every option helped once and was in the way ever after.
- **Revises.** DESIGN.md's Teak identity.

## D-045 · Drags are paced by the app being dragged — `Accepted` (2026-12-24)

- **Decision.** During a drag the hook only stores the newest window position. A worker thread per drag passes it on with a synchronous `SetWindowPos`, waits for the next screen composition (`DwmFlush`) and takes the newest position again. The end of the drag (snap, zone, maximize, put back) goes through the same worker, so nothing arrives out of order. Keywright's own windows still get asynchronous moves (D-032), at the same pace.
- **Why.** Each mouse report used to post its own asynchronous move. Mice report 125 to 1000 times a second; an app that needs longer per move built up a queue and kept replaying it after the hand had stopped.
- **Limits.** An app that hangs in the middle of a drag keeps that one worker waiting until it answers; the hook and other drags are unaffected.
- **Rejected.** A fixed limit such as 60 moves a second: still too fast for a slow app and too slow for a 144 Hz screen.

## D-044 · The exe installs itself — `Accepted` (2026-12-24)

- **Decision.** `Keywright-Setup-<version>.exe` is the normal exe under another name: started without arguments it copies itself to `%LOCALAPPDATA%\Programs\Keywright`, creates the Start menu shortcut, writes the per-user "Installed apps" entry and starts the program. `keywright install` / `uninstall` do the same from a command line (`--quiet` for package managers), and a loose exe offers it with a button. Uninstalling asks first and, separately, whether to delete the user's data; the default keeps it.
- **Why.** Users look for programs in the Start menu, not in Downloads. The one-click updater (D-034) already replaces a single exe, so an installer framework would bring a second update mechanism, a larger download and a dependency for a file copy, a shortcut and a dozen registry values.
- **Revises.** D-013, which had chosen Velopack and `%LOCALAPPDATA%\Keywright.App`. `Programs\<name>` is Windows' folder for per-user programs. Data stays in `%LOCALAPPDATA%\Keywright`, outside the folder uninstall removes.
- **Limits.** Still unsigned (D-014): SmartScreen may warn when the setup file is opened. winget keeps using the single exe until its first package is accepted.

## D-038 · Connection check and network tools run only on request — `Accepted` (2026-12-24)

- **Decision.** "Is it the internet or is it me?" pings the router and `1.1.1.1`, resolves and fetches `www.msftconnecttest.com` (the page Windows itself uses for the same question). It runs when the user asks, never on a timer. Palette tools (`ping`, `dns`, `port`) run only after Enter; subnet sums are local.
- **Why.** Telling "Wi-Fi", "router", "provider" and "DNS" apart needs one probe beyond each of them. The signal strength comes from the WLAN RSSI query, which does not need the location permission Windows 11 asks for when listing networks.
- **Limits.** Networks that block ping are judged by the web test. The two servers see the PC's address, like any visit.

## D-039 · Changing DNS elevates one Windows command, never Keywright — `Accepted` (2026-12-24)

- **Decision.** The DNS switch runs Windows' own `netsh` through the UAC prompt, once per change, with full paths under System32 and arguments built from parsed IP addresses only. Keywright stays unelevated, installs no service and stores no permission. The result is read back from the adapter, not assumed.
- **Why.** Windows has no unelevated way to change an adapter's DNS. A helper service would remove the prompt but adds a privileged attack surface for a rare action.
- **Limits.** One prompt per change. It affects the adapter in use now. Company networks may need their own DNS; "Automatic" restores it.

## D-040 · Usage summary counts command names only — `Accepted` (2026-12-24)

- **Decision.** For each day, how many times each Keywright command ran from a shortcut or from a menu; 90 days, encrypted on this PC, with a switch and a clear button. No keys, texts, window titles or app names.
- **Why.** Enough to show forgotten shortcuts, and it cannot become a keylogger: only commands Keywright already ran are counted.

## D-041 · Text from the screen uses Windows' OCR — `Accepted` (2026-12-24)

- **Decision.** `Windows.Media.Ocr` on a picture of the selected area, kept in memory and dropped after reading. Languages are those installed in Windows.
- **Why.** No model to ship (the exe stays small), nothing leaves the PC, and it is a documented API.
- **Rejected.** Bundling Tesseract (tens of MB); any online service.

## D-042 · Mouse ring and accents live in the input thread — `Accepted` (2026-12-24)

- **Decision.** The ring button is off by default. When on, a press is held back only until it is clear whether it is a click, a drag or a hold; clicks and drags are passed on. The ring window never takes the focus while the button is held. Accents replace the last typed character only right after typing it.
- **Why.** Delaying a mouse button is noticeable, so it has to be a choice.

## D-043 · Saved desks remember apps and places, not documents — `Accepted` (2026-12-24)

- **Decision.** A desk holds, per window, the program, its position, state and monitor, encrypted. Restoring moves open windows, starts each missing app once and waits up to 20 seconds for its window.
- **Why.** What is open inside an app belongs to the app; guessing command lines could reopen the wrong thing or run something unexpected.

## D-036 · Update check on by default — `Accepted` (2026-12-15)

- **Decision.** The daily update check (D-034) is on by default. Settings files from older versions are switched on once, at start, with a tray notification that says what is checked and where to turn it off; after that the user's choice stands.
- **Why.** The user asked to be told about new versions without having to look. The request reads only the public release list on GitHub and sends nothing but what any HTTPS request carries (IP address, time, the generic User-Agent `Keywright`).
- **Revises.** D-034's "off by default". Everything else in D-034 (one-click install, checksum, no silent install) stays.

## D-037 · Lowering other sounds during calls — `Accepted` (2026-12-15)

- **Decision.** Every 2 s Keywright asks Windows which programs have a running capture (microphone) session. While at least one does, other programs' audio sessions are set to 30% (setting) of their volume; the originals are restored when no program uses the microphone, on turning the option off, on pause and on exit. A volume the user changed during the call is not overwritten.
- **Why.** Windows' own "communications activity" ducking only reacts to apps that open the communications device role, which many call apps in browsers do not. Session state is metadata; no audio is read, so this does not conflict with "never record outside a recording I started".
- **Limits.** Sounds from the calling program itself are left alone, so a call in a browser does not lower other tabs of the same browser. Polling costs one short COM enumeration every 2 s.
- **Rejected.** Muting instead of lowering; event-driven session notifications (more code for the same result at this interval).

## D-035 · Public IP only on request — `Accepted` (2026-12-14)

- **Decision.** The public IP is looked up only when the user presses "Show" / "Refresh" (System page or network window) or runs "Copy my public IP". One HTTPS GET to `https://api.ipify.org` through WinHTTP with the generic User-Agent `Keywright`; the answer must parse as an IP address. The result stays in memory and is never written to disk or logs.
- **Why.** The user asked for it, and the address cannot be known without asking someone outside the network. Doing it only on an explicit click keeps "nothing leaves the PC unless you ask" true. ipify is a long-running free service that returns plain text and says it does not log visitors.
- **Limits.** The service sees the address and the time of the request (that is inherent to the question). Behind a VPN it reports the VPN's exit address, which is correct for "how the internet sees me".
- **Revises.** D-033 had rejected a public-IP button; this keeps that rule for anything automatic.
- **Rejected.** Fetching on window open; several services in parallel; DNS-based tricks (OpenDNS `myip`), which need a raw DNS client for no gain.

## D-034 · Update check is opt-in; install is one click — `Accepted` (2026-12-14)

- **Decision.** Settings → About has "Check now" and a "Check once a day" switch that is **off by default**. A check is one HTTPS GET of the public GitHub release list (`api.github.com/repos/dalcorsogabriel/keywright/releases`) through WinHTTP, with the generic User-Agent `Keywright` and nothing else. A newer release is announced (balloon, tray item, About page); it is installed only when the user presses "Update and restart": the single exe and `SHA256SUMS.txt` are downloaded, the hash is checked with Windows' BCrypt, the running exe is renamed to `.old`, the new one takes its place and starts once the old process has quit (`KEYWRIGHT_WAIT_PID`); the `.old` file is removed on the next start. Copies under Scoop or winget are told to update through them.
- **Why.** "Everything local" is a core promise: an automatic request on by default would break it. A silent install would replace code without the user seeing it; one click keeps them in control. WinHTTP and BCrypt come with Windows, so no HTTP or crypto crate is added.
- **Limits.** The checksum comes from the same release as the exe, so it catches corrupted downloads, not a compromised GitHub account; code signing (D-014) is what will close that gap. While the repository is private GitHub answers 404 and the check reports that.
- **Rejected.** Auto-install in the background; a separate updater exe; checking on every start.

## D-033 · Quick actions stay conservative — `Accepted` (2026-12-14)

- **Decision.** "Clean temporary files" only touches the user's `%TEMP%`, only items not modified for 24 hours, never follows links, and leaves anything in use. "Empty the Recycle Bin" keeps Windows' own confirmation. "Restart Explorer" ends the shell process found through `GetShellWindow` (the user's own, no admin) and starts `explorer.exe` only if Windows does not within six seconds. The network popup reads adapters and listeners with IP Helper and never contacts the internet, so there is no public IP lookup.
- **Why.** One keystroke should never delete something a running program is still writing, or work the user did not expect to lose. Anything wider (browser caches, Windows Update leftovers, prefetch) needs admin rights or knowledge of other apps' formats, and is what Disk Cleanup and Storage Sense already do.
- **Rejected.** Killing every `explorer.exe` (also closes File Explorer windows that run in separate processes); a public-IP button (sends a request to a third-party service).

## D-032 · Gestures on our own windows are asynchronous — `Accepted` (2026-12-14)

- **Decision.** Window gestures no longer skip `keywright.exe`. When the target belongs to our process, `SetWindowPos` gets `SWP_ASYNCWINDOWPOS`.
- **Why.** The hook thread and our UI thread are in the same process; a synchronous move would make the hook wait for a UI thread that may be busy, and Windows drops slow hooks.

