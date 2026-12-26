# Licensing review

> Date: 2026-12-13 · ⚖️ **Not legal advice.** This is an engineering review of public license texts and terms. Points marked ⚖️ deserve a lawyer's look before any commercial use.

## Summary

- No licensing blocker for the current plan. Key points:
  1. **GPUI instead of Slint for the UI (D-007).** Slint is GPL-3.0-only **or** commercial, which would pin the binary to GPL-3.0-only and may conflict with SignPath's "no commercial dual-licensing" rule. GPUI is Apache-2.0.
  2. **Free code signing (SignPath) requires a public repository.** Until then, binaries are unsigned.
- **Everything:** the IPC protocol is implemented from public documentation; nothing from voidtools is redistributed.
- **Icons:** Lucide (ISC). Segoe Fluent Icons is never bundled; it is used only if Windows already provides it.
- **"Keywright" trademark:** nothing found in open searches; a formal search (EUIPO/INPI/UIBM) is still pending.

## 1. Our license: GPL-3.0-or-later

- GPL-3.0 is OSI-approved and FSF-free, which satisfies SignPath's "OSI license" condition.
- Every planned dependency is GPL-3.0-compatible:

| Dependency (planned) | License | Compatible with GPL-3.0-or-later? |
|---|---|---|
| `gpui-pre`, `gpui-pre-windows`, `gpui-component` / `gpui-kit` | Apache-2.0 | ✅ (Apache-2.0 → GPLv3 is one-way compatible) |
| `accesskit`, `accesskit_windows` | MIT OR Apache-2.0 | ✅ |
| `windows`, `windows-sys` | MIT OR Apache-2.0 | ✅ |
| `toml_edit`, `serde`, `notify`, `crossbeam-channel` | MIT OR Apache-2.0 (notify: CC0/MIT/Apache) | ✅ |
| `xxhash-rust` (via `notify`), and future transitive deps under BSL-1.0 | Boost Software License 1.0 (permissive, GPL-compatible) | ✅ |
| `enum-iterator` (via GPUI) | 0BSD (public-domain-like, GPL-compatible) | ✅ |
| `option-ext` (via GPUI) | MPL-2.0 (file-level copyleft; unmodified use is fine) | ✅ |
| Everything (voidtools) | Freeware; **not bundled** — Keywright talks to a running copy over its documented IPC | ✅ (no redistribution) |
| `rusqlite` (+ bundled SQLite) | MIT (+ public domain) | ✅ |
| `chacha20poly1305`, `argon2` (RustCrypto) | MIT OR Apache-2.0 | ✅ |
| Velopack | MIT | ✅ |
| Fluent UI System Icons | MIT | ✅ |
| Lucide icons (via gpui-kit-assets) | ISC | ✅ |
| Figtree, Sora (fonts, bundled) | OFL-1.1 (fonts are separate works embedded in the binary; the FSF lists it as free) | ✅ |

- Enforcement: `cargo-deny` (`deny.toml`) fails CI on any license outside the allowlist. `cargo-about` generates `THIRD_PARTY_NOTICES.md` per release.
- Apache-2.0 deps: we must keep their `NOTICE` contents in our notices file. `cargo-about` handles this.

### Why not Slint anymore (change to D-007)
- Slint is licensed `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`.
- Slint's FAQ states that when linking under GPLv3, "the work as a whole must be licensed under the GPL". Our files could stay "or-later", but every binary would effectively be **GPL-3.0-only**.
- The Royalty-free option is not GPL-compatible for downstream redistributors, so we could not use it in a GPL project.
- SignPath's conditions require "an OSI-approved Open Source license **without commercial dual-licensing for all components**". Whether a third-party dual-licensed library counts is ambiguous. An ambiguity in the signing path is a real risk for a hooks-based app that **needs** signing to avoid AV false positives.
- GPUI (Apache-2.0 only) removes both problems. It is also proven on Windows by rustyfiles (MIT). See DECISIONS.md D-007.

## 2. Reference projects (what we may and may not do)

| Project | License | Our use |
|---|---|---|
| AltSnap, AltDrag, Espanso, Ditto, CopyQ, GlazeWM, keymapper, Actiona, PyMacroRecord, atbswp | GPL family | **Behavior only.** Source not read (clean-room, D-016). Since we are GPL too, reuse would be *legal* with attribution, but we choose not to so the code stays original. |
| Kanata | LGPL-3.0 | Behavior only; not a dependency. |
| AutoHotkey | GPL-2.0 (**only**) | Behavior only. GPL-2.0-only is **incompatible** with GPL-3.0, so its code must never be reused. |
| PowerToys, EarTrumpet, Whim, KMonad, rustyfiles | MIT | Code **may** be read and small parts reused, keeping the MIT notice in THIRD_PARTY_NOTICES and a comment at the reuse site. |
| komorebi | Komorebi License 2.0 (source-available, restricts derivative works) | Behavior only; **never read source**. |
| Pulover's Macro Creator | License not detected by GitHub | Behavior only. |
| TinyTask, Jitbit, AquaSnap, Raycast, Everything | Proprietary | Public pages and documentation only; no decompiling (project rule §3). |
| Interception driver | LGPL non-commercial / paid commercial | Not used. |

## 3. Importers and file formats
- Reading the user's own `AltSnap.ini`, Espanso YAML or a Ditto database to import settings is interoperability. File formats are not copyrightable expression (EU Software Directive 2009/24/EC, art. 6 allows decompilation for interoperability; **we don't even need that**, since these formats are plain text or SQLite).
- ⚖️ Test fixtures for importers are written by us, not copied from upstream repositories (upstream example configs are GPL-licensed content).

## 4. Everything (voidtools)
- Everything is freeware. The SDK page offers a DLL/Lib that talks to Everything over IPC. **The SDK zip's redistribution terms were not found publicly.** We therefore:
  - do **not** ship `Everything64.dll`, `es.exe` or any voidtools file;
  - implement the client side of the **documented** IPC ourselves: the 1.4 window-message/`WM_COPYDATA` interface and the 1.5 named pipe (`\\.\PIPE\Everything IPC`);
  - call `es.exe` only if the user installed it.
- Third-party Rust crate `everything-ipc` exists (license to check before use). Implementing a documented protocol is low risk.

## 5. Icons, fonts, trademarks
- **Icons:** Fluent UI System Icons (MIT) and/or Lucide (ISC) are bundled.
  - **Segoe Fluent Icons** and **Segoe UI Variable** are Windows system fonts. We reference them by name at runtime and **never bundle** them (no clear redistribution license).
  - **Bundled letters (D-050):** Figtree (© 2022 The Figtree Project Authors) and Sora (© 2019 The Sora Project Authors), both SIL Open Font License 1.1, unmodified and under their own names. The OFL allows bundling with software of any licence as long as the copyright notice and licence go along: they are in `apps/keywright/assets/fonts/`, in `THIRD_PARTY_NOTICES.md` and linked from About. They are not sold on their own.
  - The OFL lists no Reserved Font Name for either, and Keywright does not modify them anyway.
- **Microsoft trademarks** (Windows, Fluent, Mica, PowerToys): descriptive use only ("for Windows 11", "Fluent-style"). No Microsoft logos.
- **Other projects' names** (AltSnap, Espanso, EarTrumpet, Ditto, Everything): nominative use only ("imports Espanso configs", "inspired by AltSnap") in docs and the importer UI, never in our product name or branding.
- **"Keywright":** open web and GitHub searches found no conflicting software (2026-12-13). ⚖️ **To do before public launch:** search EUIPO eSearch / TMview (classes 9 and 42), INPI Brasil and UIBM Italia.

## 6. Code signing (SignPath Foundation) conditions that affect us
From https://signpath.org/terms (read 2026-12-13):

| Condition | Status |
|---|---|
| OSI license, no commercial dual-licensing for all components | ✅ GPL-3.0; all deps permissive single-licensed after dropping Slint |
| No proprietary components | ✅ (no Everything/voidtools binaries shipped) |
| **Public source repository** (application requirement) | ❌ **Repo is private.** Blocking until the repository is published. |
| Actively maintained, already released, functionality documented | Needs a first public release |
| MFA for all team members on GitHub and SignPath | To confirm |
| Team roles (authors, reviewers, approvers) and a code-signing policy page | To write: `docs/CODE_SIGNING.md` |
| Privacy: no undisclosed data collection; announce system changes; provide uninstall | ✅ by design (D-017, D-013) |
| "No hacking tools" | ✅ Input hooks for user automation are not security-bypass tools. Wording in docs must avoid presenting features as "bypass". |

Alternatives if the repo stays private: Azure Artifact (Trusted) Signing (paid; eligibility of individuals by country to check) or unsigned builds with SHA-256 and VirusTotal links.

## Sources
- Slint FAQ (licensing): https://raw.githubusercontent.com/slint-ui/slint/HEAD/FAQ.md · license list: https://raw.githubusercontent.com/slint-ui/slint/HEAD/LICENSE.md
- crates.io metadata (licenses, versions, dependencies of `gpui`, `gpui-pre`, `gpui-pre-windows`, `gpui-component`, `slint`, `accesskit`), queried 2026-12-13
- GPUI standalone announcement: https://zed.dev/blog/gpui-own-repository
- rustyfiles README (MIT, GPUI on Windows): https://github.com/gelenmedya/rustyfiles · fork: https://github.com/gelenmedya/gpui-pre-windows
- SignPath Foundation terms: https://signpath.org/terms · application write-up: https://zenn.dev/shm_7ec/articles/signpath-oss-code-signing?locale=en
- Everything SDK: https://voidtools.com/support/everything/sdk · IPC C example: https://ftp.voidtools.com/support/everything/sdk/ipc_c_example · pipe name: https://www.voidtools.com/forum/viewtopic.php?p=75090 · `everything-ipc` crate: https://docs.rs/crate/everything-ipc/0.1.3/source/src/lib.rs
- Fluent icons licensing: https://fluent2.microsoft.design/iconography
- INPI Brasil trademark guide: https://www.gov.br/inpi/en/services/trademarks/basic-guide
