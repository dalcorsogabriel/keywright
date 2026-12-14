# Core C1 — tray app (results)

- **Run:** GitHub Actions `windows-latest`, CI run 49156558012, 2026-12-13 (same code as run 49156263019, whose log is quoted below).
- **Reproduce:** the "Smoke test the CLI and the tray app" step in `.github/workflows/ci.yml`.

| Metric | Budget | Measured (CI VM) |
|---|---|---|
| Idle private memory, tray app with keyboard hook, ~10 s after start | < 40 MB | **2.0 MB** |
| `keywright.exe` size (release, stripped) | — | 0.9 MB |
| Hot reload after a file change | — | applied within 2 s (debounce 150 ms) |

Behaviour verified by the smoke test: status / pause / resume over the pipe, a second instance exits 0 and the first keeps running, a broken `keys.toml` is reported while the previous keymap stays, the fixed file is reloaded, `quit` stops it and the pipe disappears.

Not measured here: idle CPU of the tray app, hook latency under real typing, behaviour on physical hardware. GPUI (settings window) is not linked yet; S1 measured it separately (7.9 MB idle).
