# Keywright design language

> Status: v2 · 2026-12-26 (v1 was the native Windows look of 0.1–0.5; it lives on as the style "Like Windows"). The source of truth for colours is `crates/keywright-core/src/look.rs`; `apps/keywright/src/ui/theme.rs` maps it onto the component library and `ui/widgets.rs` holds the shared pieces.

## Summary

- **Look:** "Aurora": glass surfaces over soft light, dark first, one gradient of two colours for what matters.
- **The user's choice:** eight ready-made styles, or any mix of background, colours, letter, material, light, corners, movement and shapes. Every mix is checked for contrast by a unit test (D-049).
- **Identity:** the keycap icon, drawn in the two colours of the look.
- **Built for 1366×768:** the settings window is 1080×700; the menu shrinks to icons and rows stack when there is less room.
- **Keyboard first:** everything is in the command palette (Hyper+Space), focus is always visible and Esc closes everything.
- **Accessible:** AA contrast checked, Windows high contrast wins over the look, Narrator names, Windows' animation and transparency switches are followed.

## 1. Principles

1. **Colour means something.** The gradient marks what is chosen, on or running. Red is only for trouble and recording. Each part of the app has its own tone between the two colours.
2. **Show, then tell.** Live numbers, drawings and icons first; one short line; the full explanation behind an ⓘ or in the panel beside the page (D-046).
3. **Keyboard first, mouse friendly.** Every action is a verb in the palette. Lists filter while typing. Popups close with Esc and return the focus.
4. **Glanceable in under 100 ms.** Popups open with their content ready. No spinners for local data.
5. **Still when nobody touches it.** Movement answers the user; nothing loops, except the beating dot of a recording.
6. **Honest feedback.** Recording, pausing, conflicts and limits are always visible and explained in plain words.

## 2. Materials

| Surface | Material | When Windows' transparency is off |
|---|---|---|
| Settings, Network, shelf | Blurred backdrop, the look's background at 100 − see-through %, the drawing (aurora, horizon, grid) on it | Solid |
| Popups | The same, with a little less see-through | Solid |
| Cards | Glass: a lighter layer with a bright line at the top and a soft glow outside | Solid card |
| Notices, ring, recording pill | Solid on a transparent window, glow around | same |
| Edges while Hyper is held | Layered click-through windows (D-052) | same |

See-through stops at 60 % (default 20 %), light windows use 40 % of it (a dark window behind would turn them grey), and what is behind is always blurred by Windows, so text stays readable on most wallpapers. On a very busy one, less see-through helps.

## 3. Colour

A look gives three colours (window, card, text) per mode, a main colour and a second one. The rest is computed:

- **Accent as text** is moved towards the text colour until it reaches 4.5:1 on the card.
- **Text on the gradient** is black or white, whichever has more contrast over both ends.
- **Muted text** is a mix of text and card that keeps 4.5:1.
- **Trouble, warning, good** keep their hue away from the accent, so a red accent does not look like an error.
- **Parts of the app** take steps between the two colours, a hue each, or only the accent.

`every_choice_reads_well` tries all backgrounds with all offered accents in both modes. Colours the user types go through the same rules.

High-contrast themes of Windows replace all of it with the system colours.

## 4. Letters

**Figtree** for text and **Sora** for titles, bundled under the OFL (D-050); any installed letter can be chosen. Monospace: **Cascadia Mono**. Numbers that change use tabular figures. Sizes follow the text-size setting (90–125 %).

| Style | Size | Weight | Use |
|---|---|---|---|
| Caption | 12 | 400 | Hints, metadata |
| Body | 14 | 400 | Rows, lists |
| Strong | 14 | 600 | Names, chosen items |
| Number | 27 | 600 | Live numbers |
| Title | 26 (setting) | 600 | Page titles |

## 5. Icons

- **Lucide** (ISC), as an SVG subset, in a soft tile, a full tile or as plain lines.
- **App icon / logo:** a **keycap** with a K. Drawn in code at every size (`keywright-core/src/icon.rs`, `widgets::logo`). Tray icon: the same drawing, grey when paused.

## 6. Shape and room

- 4 px grid. Corners follow one setting: cards use it whole, controls about half, key caps a third.
- Popups keep 8 px at the window edge, as Windows rounds them.
- Targets: at least 28×28 px for the mouse, all reachable by keyboard.

## 7. Layout at 1366×768

| Surface | Size | Place |
|---|---|---|
| Settings | 1080×700, down to 440×380 | Centred. Menu floats on the left; drawing on the right from 690 px of page |
| Command palette | 800×460 | Upper third; list left, explanation right |
| Clipboard | 860×500 | Centre or next to the pointer (setting) |
| File search | 700×440 | Upper third |
| Mixer | 400×520 | Upper third |
| Shortcut sheet | up to 1200 wide, as tall as needed | Centre |
| Mouse ring | 372 px, bubbles of 60 | Around the pointer |
| Notices | island 48 px high | Top centre, under the recording pill; or bottom |

## 8. Movement

| Setting | Opening | Hover | Pages |
|---|---|---|---|
| Fluid | blocks slide in one after the other, 220 ms | light follows the mouse | slide |
| Subtle | fade, 120 ms | — | fade |
| None (also when Windows says so) | at once | — | at once |

Nothing waits for an animation to accept input, and closing is always immediate.

## 9. Interaction patterns

- **Search in the settings:** one field over the menu (an icon when the menu is narrow), `Ctrl+F` from anywhere. Results replace the page; on/off options switch right there, the rest opens with its row a third down the page, highlighted for four seconds. `Esc` goes back to where one was.
- **Command palette:** the universal entry point. Fuzzy search across every module verb, setting and recent item. Each row shows its shortcut and the right side explains the chosen one. `Enter` runs, `Esc` closes.
- **Shortcut recorder:** to set a shortcut, press it. Keywright shows it as key caps and immediately shows conflicts (Windows, PowerToys, AHK, the user's reserved list) inline, with a "Use anyway" option.
- **Settings pages:** what a section is for, one or more cards with a name and a control per row, and the shortcuts of that section at the end. The drawing on the right follows the mouse.
- **Empty states:** one sentence plus one primary action (e.g., "Everything is not running. [How to install]").
- **Notices:** one island at a time, 1.5 s (longer for longer texts), clicks go through it. Windows notifications only for things that happen on their own (a server down, an update).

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
