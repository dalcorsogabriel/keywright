# Keywright design language (Phase D)

> Status: v1 · 2026-12-13. Tokens below are the source of truth. `keywright-ui` maps them onto the gpui-component theme. Contrast pairs were computed (WCAG 2.1); see §3.

## Summary

- **Look:** calm, native, fast. Windows 11 (Fluent 2, Mica), with more care for density, typography and motion than typical utilities.
- **Identity:** brand colour **Teak**, a warm amber. The user's Windows accent colour wins; Teak is the default and the icon colour.
- **Built for 1366×768:** 880×600 settings window, automatic compact mode, small popups anchored to the cursor.
- **Keyboard first:** everything is in the command palette (Hyper+Space), focus is always visible and Esc closes everything.
- **Accessible:** AA contrast checked, Windows high contrast, Narrator and reduced motion.

## 1. Principles

1. **Quiet chrome, loud content.** Neutral surfaces; color only for state (accent, recording, danger).
2. **Native first.** Mica/Acrylic, Segoe UI Variable, Windows accent and the light/dark setting, Win11 corner radii. A Keywright window should look like it shipped with Windows, only sharper.
3. **Keyboard first, mouse friendly.** Every action is a verb in the palette. Every list has type-to-filter. Every popup closes with Esc and returns focus to where it came from.
4. **Glanceable in under 100 ms.** Popups open in place (near the caret or cursor) with content ready. No spinners for local data.
5. **Small-screen respectful.** Designed at 1366×768 at 100% scale (720 px of usable height above the taskbar) and scales up, not down.
6. **Honest feedback.** Recording, pausing, conflicts and elevated-window limits are always visible and explained in plain words.

## 2. Materials

| Surface | Material | Fallback (transparency off, battery saver, Win10) |
|---|---|---|
| Settings window | **Mica** (`WindowBackgroundAppearance::MicaBackdrop`) | `bg.base` solid |
| Popups: palette, clipboard, mixer, shelf | **Acrylic** (DWM transient backdrop) with `layer` tint | `layer` solid |
| Overlays: snap preview, zones, recording pill | Layered window, no backdrop; own fill | same |
| Cards / groups inside windows | `layer` (semi-opaque over Mica) | solid |

Text never sits on a raw backdrop. It always has a `layer` fill under it, so contrast is guaranteed whatever the wallpaper.

## 3. Color tokens

The **accent** follows the Windows accent color by default (read from the system; updates live). The Keywright brand accent **Teak** is used for the app icon, for marketing, and as the accent when the user picks "Keywright" in Appearance.

| Token | Light | Dark | Use |
|---|---|---|---|
| `bg.base` | `#F3F3F3` | `#202020` | Window background when Mica is off |
| `layer` | `#FFFFFF` (≈80% over Mica) | `#2B2B2B` (≈80%) | Cards, popups, lists |
| `layer.alt` | `#F9F9F9` | `#323232` | Hover rows, secondary panels |
| `stroke.subtle` | `#E5E5E5` | `#3A3A3A` | Card borders, dividers |
| `stroke.control` | `#8A8A8A` | `#9A9A9A` | Input borders, toggles (≥3:1 vs layer) |
| `text.primary` | `#1B1B1B` | `#FFFFFF` | Body text |
| `text.secondary` | `#5C5C5C` | `#C8C8C8` | Descriptions, hints, shortcuts |
| `text.disabled` | `#A0A0A0` | `#787878` | Disabled (exempt from contrast) |
| `accent` (Teak) | `#8F4F12` | `#F0A868` | Links, selection, focus fills, primary buttons |
| `on.accent` | `#FFFFFF` | `#1B1B1B` | Text on accent fills |
| `success` | `#0F7B0F` | `#6CCB5F` | Saved, connected |
| `warning` | `#8A5300` | `#FCE100` | Conflicts, degraded (Everything missing) |
| `danger` | `#B3261E` | `#FF99A4` | Errors, destructive actions |
| `recording` | `#C42B1C` fill + `#FFFFFF` text | same | Macro recording pill and tray dot |
| `focus.ring` | `#1B1B1B` outer / `#FFFFFF` inner | inverse | 2 px focus ring |

**Verified contrast (WCAG 2.1):**
- Light theme:
  - `text.primary`: 17.2:1 on `layer`, 15.5:1 on `bg.base`
  - `text.secondary`: 6.7:1 / 6.0:1
  - `accent` text: 6.4:1 / 5.7:1
  - `on.accent` on accent: 6.4:1
  - `stroke.control`: 3.45:1
  - `danger` 6.5:1, `success` 5.4:1, `warning` 6.3:1
  - recording pill: 5.7:1
- Dark theme:
  - `text.primary`: 14.2:1 / 16.3:1
  - `text.secondary`: 8.5:1 / 9.7:1
  - `accent` text: 7.1:1 / 8.2:1
  - `on.accent` on accent: 8.6:1
  - `stroke.control`: 5.0:1
  - `danger` 7.0:1, `success` 7.0:1, `warning` 10.7:1
- When the **system accent** is used, Keywright picks the light/dark variant of it that reaches ≥4.5:1 against `layer`. Windows itself provides such variants (AccentLight1–3, AccentDark1–3).
- **High contrast themes**: all tokens map to system colors (`COLOR_WINDOW`, `COLOR_WINDOWTEXT`, `COLOR_HIGHLIGHT`, `COLOR_HOTLIGHT`…). Backdrops, shadows and decorative fills are disabled.

## 4. Typography

Fonts: **Segoe UI Variable** (Text optical size below 20 px, Display above), falling back to Segoe UI. Monospace: **Cascadia Mono** falling back to Consolas. All are system fonts and none are bundled (see LICENSING §5). Windows "Text size" accessibility scaling is honored.

| Style | Size / line | Weight | Use |
|---|---|---|---|
| Caption | 12 / 16 | 400 | Shortcut hints, metadata, timestamps |
| Body | 14 / 20 | 400 | Default text, list rows |
| Body strong | 14 / 20 | 600 | Labels, selected items |
| Body large | 18 / 24 | 400 | Palette input text |
| Subtitle | 20 / 28 | 600 | Section headers in settings |
| Title | 28 / 36 | 600 | Page titles (settings only) |

Key caps (shortcut hints) use Caption in a 1 px `stroke.subtle` box with 4 px radius, e.g. `⇪ Hyper` `Space`.

## 5. Iconography

- **Fluent UI System Icons** (MIT), *Regular* at 16/20 px, *Filled* for the selected or active state. Bundled as an SVG subset.
- Module icons: Keyboard (keys), Record (macros), Window (windows), Clipboard (clipboard), TextExpand (expansion), Speaker (audio), Tray (shelf), Search (Everything).
- **App icon / logo:** a **T monogram** drawn as a window frame whose crossbar is the latch: a vertical window mullion crossed by a horizontal Teak bar. It reads as "T" and as "keywright".
  - Tray icon: monochrome version that follows the taskbar theme.
  - Recording state: a small red dot on the tray icon.
  - Paused state: the crossbar drawn open.

## 6. Spacing, shape, elevation

- **4 px grid.** Common steps 4, 8, 12, 16, 24, 32.
- **Radii:** 4 px controls; 8 px cards, popups and overlays (Win11 window radius).
- **Control heights:** 32 px standard; 24 px in **compact density**. Compact turns on automatically when the work area is under 800 px tall, or by user choice.
- **Elevation:** popups use Windows' shadow (DWM) plus a 1 px `stroke.subtle` border. No custom drop shadows inside windows.
- **Targets:** at least 32×32 px for mouse (24 in compact) and always reachable by keyboard.

## 7. Layout at 1366×768

| Surface | Size | Placement |
|---|---|---|
| Settings window | 880×600 default, min 640×480 | Centered; remembers position |
| Settings navigation | 220 px rail with icon + label; collapses to a 48 px icon rail below 760 px width | Left |
| Command palette (Hyper+Space) | 560 px wide, max 8 rows visible (≈ 420 px) | Upper third of the active monitor |
| Clipboard (Hyper+V) | 420×480 | Next to the text caret, else near the cursor; kept on-screen |
| Mixer (Hyper+M) | 360 px wide, auto height | Above the tray area |
| Shelf | 96 px wide strip, expands to 280 px on hover/drag | Screen edge chosen by the user |
| Recording pill | auto width, 32 px high | Top center of the monitor with the cursor |
| Snap preview | Target rectangle, inset 4 px | Over the destination zone |

## 8. Motion

| Token | Duration | Easing | Use |
|---|---|---|---|
| `motion.fast` | 83 ms | decelerate `cubic-bezier(0.1, 0.9, 0.2, 1)` | Hover, press, toggle thumb |
| `motion.normal` | 167 ms | decelerate | Popup enter (fade + 8 px slide from the anchor) |
| `motion.exit` | 83 ms | accelerate `cubic-bezier(0.7, 0, 1, 0.5)` | Popup exit (fade only) |
| `motion.gentle` | 250 ms | decelerate | Snap preview moving between zones, page transitions |

- Animations run at the display refresh rate (GPUI).
- When **Windows "Animation effects" is off** (GPUI `App::reduce_motion`), everything is instant and the recording pill stops pulsing.
- Exits are always faster than entrances. Nothing waits on an animation to accept input.

## 9. Interaction patterns

- **Command palette:** the universal entry point. Fuzzy search across every module verb, setting and recent item. Each row shows its shortcut. `Enter` runs, `→` opens details, `Esc` closes.
- **Shortcut recorder:** to set a shortcut, press it. Keywright shows it as key caps and immediately shows conflicts (Windows, PowerToys, AHK, the user's reserved list) inline, with a "Use anyway" option.
- **Layer editor:** an on-screen keyboard in the user's layout (ABNT2 first, US, IT). Shows each key's binding on the selected layer; click or arrow to a key and press the new binding.
- **Settings pages:** one module per page. Top: on/off switch, one-line description, primary shortcut. Then grouped cards. "Open TOML" in each page header for power users.
- **Empty states:** one sentence plus one primary action (e.g., "Everything is not running. [How to install]").
- **Toasts:** bottom-right, max one at a time, 4 s, never for routine actions.

## 10. Accessibility checklist (per component)

- [ ] UI Automation name, role and state exposed (AccessKit via GPUI)
- [ ] Reachable and operable by keyboard; visible 2 px focus ring
- [ ] Contrast per §3; information never conveyed by color alone (recording = red **and** "Recording" text **and** dot)
- [ ] Works with Narrator: popups announce themselves; recording start and stop are announced
- [ ] Respects text scaling, high contrast and reduce motion
- [ ] Usable at 1366×768 / 100% and at 200% scaling

## 11. Voice

- Short, plain, sentence case. Name the thing and the action ("Clipboard history is paused").
- UI languages: **English** and **Português (Brasil)** first; **Español** and **Italiano** next.
- No jargon in the UI ("hook", "IPC" stay in docs). Errors say what happened and what to do next.
