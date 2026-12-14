# Spike S2 — Velopack per-user install (results)

- **Run:** GitHub Actions `windows-latest`, CI run 49139218956, commit `330a46e`, 2026-12-13.
- **Program:** `spikes/s2-velopack` (Rust crate `velopack` =1.3.39-g8d2844f, packed with `vpk` of the same version).
- **Reproduce:** see the `spike-s2` job in `.github/workflows/ci.yml`.

## Results

| Check | Result |
|---|---|
| Installer size | `KeywrightS2-win-Setup.exe` **10.8 MB** (full package `.nupkg` 2.9 MB) |
| Elevation | Installer manifest `requestedExecutionLevel level="asInvoker"`: **never asks for admin** |
| Silent install | `Setup.exe --silent`, exit 0 |
| Install location | `%LOCALAPPDATA%\KeywrightS2\current\` (per user) |
| Apps & Features entry | **HKCU** only (no HKLM): name, version, `UninstallString` and `QuietUninstallString` (`Update.exe --uninstall --silent`) |
| Start menu shortcut | Created, per user (`%APPDATA%\...\Start Menu\Programs\Keywright S2.lnk`) |
| Install hook | Ran: "start at login" registered in `HKCU\...\Run` |
| Silent uninstall | Exit 0 in 5.2 s |
| Leftovers after uninstall | **None**: no folder, no uninstall entry, no Run value, no shortcut |

## Findings

- **Install path differs from D-013's plan.** Velopack uses `%LOCALAPPDATA%\<packId>`, not `%LOCALAPPDATA%\Programs\Keywright`. Acceptable (still per user, no admin). Uninstall deletes that whole folder, so the packId must differ from the data folder name: Keywright uses packId `Keywright.App`, data stays in `%LOCALAPPDATA%\Keywright`.
- **The `velopack` crate always links an HTTPS client** (`ureq` → `rustls` → `aws-lc-rs`, all ISC/Apache/MIT/BSD). Licences are fine. It adds size and a C build step, and it does nothing unless the app calls the update API. Keywright only calls it when the user has turned update checks on (D-013, off by default).
- `Setup.exe --silent` returned in 0.3 s; the install had finished 3 s later. Silent installs for winget must be checked to wait for completion.

## Not tested

- winget install with a real manifest (`InstallerType: exe`, silent switch `--silent`).
- A standard (non-admin) Windows 11 account. The runner user is an admin; `asInvoker` + HKCU-only writes show no elevation is requested, but this was not run as a limited user.
- SmartScreen / Defender behaviour on the unsigned installer (expected warning until signing, D-014).
- Updates and delta packages; autostart actually launching at sign-in.
