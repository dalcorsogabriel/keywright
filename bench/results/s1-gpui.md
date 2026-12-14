# Spike S1 — GPUI on Windows (results)

- **Run:** GitHub Actions `windows-latest`, CI run 49136709209, commit `192ea07`, 2026-12-13.
- **Program:** `spikes/s1-gpui` (release, thin LTO), `gpui-kit` 0.13.0 / `gpui-pre` 0.3.16.
- **Reproduce:** push to any branch, or locally on Windows: `cd spikes/s1-gpui && cargo build --release && set S1_OUT=s1-result.json && target\release\s1-gpui.exe`.

## Raw result

```json
{"spike":"S1-gpui","gpui_kit":"0.13.0","backdrop":"MicaBackdrop","startup_to_run_ms":115.7,"idle_no_window":{"private_mb":7.9,"working_set_mb":21.6},"idle_cpu_percent_10s":0.000,"first_frame_ms":[111.7,31.1,30.4,36.6,35.9,30.5,36.3,36.7,36.8,35.7],"first_frame_median_ms":36.3,"after_10_windows":{"private_mb":16.4,"working_set_mb":41.4}}
```

Binary size: 18.1 MB (unsigned, symbols stripped).

## Against the budgets

| Metric | Budget | Measured | Verdict |
|---|---|---|---|
| Idle memory, no window (private bytes) | < 40 MB | **7.9 MB** (working set 21.6 MB) | Pass |
| Idle CPU, no window, 10 s | < 0.3 % | **0.000 %** | Pass |
| Popup first frame, warm (median of windows 2–10) | < 100 ms | **~36 ms** | Pass |
| Popup first frame, **first** window (cold GPU device) | < 100 ms | **111.7 ms** | **Fail** (see below) |
| Memory after opening/closing 10 windows | < 40 MB | 16.4 MB private / 41.4 MB working set | Pass (private); 8.5 MB retained |

## Caveats (honest)

- **CI VM, not real hardware.** The runner has no real GPU (Microsoft Basic Render Driver), so absolute numbers differ on a physical laptop. Must be re-run there.
- **Cold first window is over budget.** The first `open_window` pays for D3D11 device and pipeline creation. Mitigation to test: create the device (or a hidden 1×1 window) shortly after start-up, off the hotkey path, then measure idle memory again.
- **Retained memory.** Private bytes grew 7.9 → 16.4 MB after 10 windows; it should plateau, not grow per window. Check with 50 windows.
- **What was measured is `open_window` → first presented frame**, not hotkey → frame. The hotkey path adds a cross-thread message (µs range).
- **Not measured:** Mica actually visible (needs a screenshot on Windows 11, not Server), Narrator reading a form, 60 fps scroll at 1366×768.
- **GPUI quits on last window close by default on Windows** (`QuitMode::LastWindowClosed`). Keywright must set `QuitMode::Explicit`; the first S1 run died from this.
