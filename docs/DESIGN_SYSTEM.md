# MOCHI Design

The visual language of MOCHI: cute, calm and premium. This page explains the rules. The values live in code, and the gallery app shows them all live.

![Cloud Light](images/cloud-light-welcome.png)

| Where | What |
|---|---|
| `assets/themes/*.toml` | Colours of the four themes |
| `crates/mochi-design` | Tokens, themes, preferences, mascot, icons, component styles. No drawing, no Windows calls |
| `crates/mochi-paint` | Draws the design system with Direct2D, on windows and into PNG files |
| `crates/mochi-music` | Reads timed lyrics and describes how each animation moves. No drawing, no Windows calls |
| `apps/mochi-desktop` | The menu bar, dock and music player |
| `apps/mochi-gallery` | Shows every colour and control |
| `assets/mascot/*.svg` | Mochi, exported from the code. Do not edit by hand |

## Five rules

1. **Soft colours fill, deep colours write.** The brand pastels reach only about 1.5:1 on white, so they are never used for text, and never as the only sign that a control is on.
2. **Colour never works alone.** A status has words, a chosen swatch has a tick, and a high meter says "High".
3. **Panels over the wallpaper use `text` only.** It is the one ink guaranteed readable on any wallpaper.
4. **One primary button per view.**
5. **Mochi speaks only when there is something to say.** Hello, empty, waiting, done, or needs a look. Never as wallpaper for a settings page.

## Themes

| Theme | Character | Accent |
|---|---|---|
| Cloud Light (default) | White surfaces, navy ink | Mochi Blue `#A8D8F0` |
| Cloud Dark | Midnight surfaces. Selected items are tinted, not filled, so nothing glares | Mochi Blue `#A8D8F0` |
| Cotton Candy | Warm white, plum ink | Cotton Pink `#F3C6D8` |
| Noir | Near black, in greys. Only Mochi and status colours have a tint | Soft white `#E8E8EE` |

![Cloud Dark](images/cloud-dark-welcome.png)
![Cotton Candy](images/cotton-candy-welcome.png)
![Noir](images/noir-welcome.png)

### Colour roles

| Role | Use for |
|---|---|
| `background`, `surface`, `surface_raised`, `surface_sunken` | Window, cards, floating things, wells |
| `border` | Decoration only |
| `border_strong` | Outlines that carry meaning, such as an empty checkbox |
| `text`, `text_secondary`, `text_tertiary` | Main, supporting and least important words |
| `accent` | Fill of the main action and of selected things |
| `on_accent` (derived) | Words on the accent |
| `accent_ink` (derived) | The accent as text, outline, slider or meter |
| `companion` | A second soft colour, for decoration |
| `success`, `warning`, `danger`, `info` | Each has a soft `fill` and a readable `ink` |

`on_accent` and `accent_ink` are calculated, not chosen. That is why people can pick any accent: MOCHI moves the lightness until the pair passes.

### Contrast is enforced

`Theme::from_toml` rejects a theme when a required pair is too weak: 4.5:1 for text, 3:1 for meaningful outlines and focus rings. Imported themes go through the same check.

### Add a theme

Copy a file in `assets/themes`, change the colours, add it to `ThemeId` in `theme.rs`, and run `cargo test`. A failing test names the pair and its ratio.

## Tokens

| Group | Values |
|---|---|
| Type (size / line) | Display 34/42, Title 22/30, Heading 16/22, Body 14/20, Label 14/20 semibold, Caption 12/16 |
| Spacing | 2, 4, 8, 12, 16, 24, 32, 48 |
| Corners | Small 7, Medium 12, Large 18, Panel 22, multiplied by the user's setting |
| Height | Flat, Resting, Raised, Floating |
| Motion | Quick 120 ms, Gentle 200 ms, Settle 320 ms |

The font is Segoe UI Variable, which comes with Windows 11, so nothing is bundled.

Motion uses one function, `approach`. It can reverse half way without a jump, and it stops asking for frames once it arrives. If Windows "Animation effects" is off, nothing animates.

## Personalisation

`Preferences` holds what people choose. `resolve` turns it into a `Design`, and clamps anything out of range, so a hand-edited file cannot break the interface.

| Setting | Range | Notes |
|---|---|---|
| `accent` | Any colour | Label colours follow |
| `transparency` | 0 to a limit per theme | 44% Cloud Light, 30% Cloud Dark, 43% Cotton Candy. Beyond that, text fails on some wallpapers |
| `material` | Solid, Mica, Acrylic | Solid is always opaque |
| `animation` | 0 to 1 | 0 is off |
| `corners` | 0 to 1.5 | 0 is square |
| `icons` | Line, Duotone | |
| `font` | Any installed font | |

![Personalise](images/cloud-dark-personalise.png)

## Components

![Components](images/cloud-light-components.png)

| Component | Variants | States | Keyboard |
|---|---|---|---|
| Button | Primary, Secondary, Quiet, Danger; 28, 36, 44 high | Rest, hover, press, focus, disabled | Tab, Enter, Space |
| Toggle | | Off, on, hover, press, focus | Tab, Enter, Space |
| Checkbox | | Off, on, hover, press, focus | Tab, Enter, Space |
| Slider | | Rest, hover, drag, focus | Tab, arrows (5% steps) |
| Segmented control | 2 to 5 options | Idle, selected, hover, focus | Tab to the group, arrows inside |
| Sidebar item | | Idle, selected, hover, focus | Tab to the group, arrows inside |
| Accent swatch | | Idle, selected, hover, focus | Tab to the group, arrows inside |
| Badge | Neutral, Accent, Success, Warning, Danger, Info | | |
| Meter | Normal, High from 75%, Very high from 90% | | |
| Card, Panel | | | |
| Dock tile | | Rest, hover (lifts), press, running, focus | Tab, Enter, Space |
| Empty state | Mochi, title, one line, one button | | |

Focus rings appear only after keyboard use.

### Choosing

| Do | Avoid |
|---|---|
| Toggle for something that applies at once | Toggle that needs a Save button |
| Segmented control for 2 to 5 short options | Segmented control with long labels |
| "Delete preset" | "OK" on a button that deletes |
| Quiet button for "Skip" | Two primary buttons side by side |

### Using a style

```rust
use mochi_design::components::{self, ButtonKind, ButtonSize, State};
use mochi_design::Preferences;

let design = Preferences::default().resolve(true);
let hovered = State { hover: 1.0, ..State::default() };
let style = components::button(&design, ButtonKind::Primary, ButtonSize::Medium, hovered);
// style.fill, style.ink, style.radius ... draw them with any renderer.
```

## Desktop

### Window buttons

Close, minimise and zoom use the `danger`, `warning` and `success` tones. Their signs are always visible, not only on hover, because of rule 2. Each has a 24 px target around a 15 px dot. With no window to act on they turn into empty wells.

### Dock

| Shape | Look |
|---|---|
| Cloud | One floating panel |
| Shelf | Stands on the bottom edge |
| Islands | Apps and tools on separate panels |
| Clear | Icons only. Dots get a raised background, so they stay visible on any wallpaper |

Tiles grow to 1.45 times under the pointer, over 2.6 tiles to each side. The tile under the pointer never moves away from it. Dots show up to three open windows; the app in front has a bar instead.

### Player

With a cover, the backdrop is a soft mix of its colours, darkened until white text reaches about 7:1. Without one it uses the theme's own scene. Both the large and small player keep the title, the controls and the lyrics.

| Lyrics style | Moves by | What happens |
|---|---|---|
| Flow | Line | The list scrolls, the current line is brightest |
| Glow | Word | Words fill with light as they are sung |
| Pop | Word | Each word jumps in |
| Wave | Letter | A wave runs along the line |
| Type | Letter | Letters appear behind a caret |
| Float | Word | Words drift up into place |

Scripts whose letters join, such as Arabic, Hindi and Bengali, move by word in every style. With Windows animation effects turned off, lines change without moving and the dock does not swell.

## Mochi

A squashed, flat-bottomed cloud with a small puff on top that leans to one side. Those two features make the silhouette recognisable, so keep both.

| Face | Use for |
|---|---|
| Calm | Branding, welcome, About |
| Curious | Onboarding, search, empty lists |
| Delighted | Something worked |
| Sleepy | Paused wallpaper, gaming mode |
| Concerned | Something needs a look, always beside words that say how to fix it |

Do not stretch, recolour outside a theme, remove the puff, or go below 28 px wide, where the face stops being readable.

## Known gaps

- **Screen readers:** the controls are custom drawn and not yet exposed to Windows UI Automation. This includes the bar, dock and player; only their menus can be read. This must be solved before release, and it should weigh in the UI framework decision.
- **Windows high contrast themes** are not supported yet.
- **Mica and Acrylic** are settings only. Nothing is blurred yet.
- **Not designed yet:** text field, menu, dialog, notification, history graph, and the individual widgets.
