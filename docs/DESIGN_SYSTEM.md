# MOCHI Design

The visual language of MOCHI: cute, calm and premium. This page explains the rules. The values live in code, and the gallery app shows them all live.

![Cloud Light](images/cloud-light-welcome.png)

| Where | What |
|---|---|
| `assets/themes/*.toml` | Colours of the four themes |
| `crates/mochi-design` | Tokens, themes, preferences, mascot, icons, component styles. No drawing, no Windows calls |
| `crates/mochi-paint` | Draws the design system with Direct2D, on windows and into PNG files |
| `crates/mochi-music` | Reads timed lyrics and describes how each animation moves. No drawing, no Windows calls |
| `apps/mochi-desktop` | The notch, widgets, MusicVerse, the dock and the panel behind the taskbar |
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
| Signs | Poster 96, Page 54, Section 32, Figure 76. One large word on each page |
| Corners | Small 2, Medium 4, Large 6, Panel 10, multiplied by the user's setting |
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

### Notch

Black glass: as black as the frame of the screen at the top, and a little lighter below (#0D0E15), with two soft lights in the colours of the song. They move with the song and stand still without one, so they cost nothing at rest. A thin edge catches light from below. Plain black (#08080B) and two gradients can be chosen instead. The upper corners curve outwards, the lower ones inwards. As an island it hangs 8 below the edge and all corners are round.

| State | Size | When |
|---|---|---|
| Lip | 110 x 5 | A window reaches the top edge |
| Closed | 76 to about 520 wide, 14, 32 or 50 high | Resting. In the first layout it is put together from what goes on |
| Notice | As wide as its text, 32 high | 1.8 s after a change of volume, power, devices or clipboard |
| Open | 584 wide; the height follows the page | Pointed at or clicked |

Things lie on tiles: 5.5 % white, a 7.5 % white edge, corners of 14, 8 between them and 14 to the edge of the notch. Under the pointer a tile gets brighter. One white button on each page stands out. The sign of the open page grows to hold its name, and the page comes in from that side.

Two colours have a meaning everywhere: orange (#FF9F43) for the microphone and green (#4ADE80) for the camera and for charging. A battery at 20 % or less is #FF7A59.

It opens after 160 ms, or 420 ms from the lip, so passing by does not open it. It closes 350 ms after the pointer leaves. The small content is gone before the large content appears.

Eight gradients of three colours each colour the edge, the bars, rings and sliders. Filled with a gradient, marks become white, because the same colours would not be seen. A test checks white text on every gradient.

With a cover, and without a gradient, the backdrop of the song is a soft mix of its colours, darkened until white text reaches about 7:1.

| Lyrics style | Moves by | What happens |
|---|---|---|
| Flow | Line | The list scrolls, the current line is brightest |
| Glow | Word | Words fill with light as they are sung |
| Pop | Word | Each word jumps in |
| Wave | Letter | A wave runs along the line |
| Type | Letter | Letters appear behind a caret |
| Float | Word | Words drift up into place |

Scripts whose letters join, such as Arabic, Hindi and Bengali, move by word in every style. With Windows animation effects turned off, lines change without moving and the notch changes size at once.

### Panel behind the taskbar

Windows draws the signs on the taskbar in white or black, whatever theme MOCHI has. So the panel follows the Windows colour mode, runs from edge to edge, and has seven looks. A "light" one under white signs is only as light as they allow. A test checks at least 6:1 for every look, colour and theme.

### MusicVerse

The twelve looks of the lyrics are compositions of their own: they differ in where words stand, in which type, and what is around them. They share type sizes, a grid of 8, one accent colour and one set of movements (`verse/style.rs`). Words without a ground are white with a dark shadow, or dark with a light one on light wallpapers. Movement never decides when a line comes. [More](MUSICVERSE.md)

Compositions have rules of their own, because they are pictures and not controls. One idea each. Large type against small, and nothing in between. Colours of the artwork as a printer would mix them, flat, without a gradient or a glow. Depth only where something is really solid: with a camera, one main light and its shadow. No rounded cards. Every layout has a place for wide, upright and very wide stages, and has to work without artwork, sound, lyrics and movement.

### Widgets

Cards are 156 x 156, 328 x 156 or 328 x 328 with a gap of 16, so two small ones are as wide as a large one. Text uses `text` only (rule 3). A ring always has its number inside (rule 2). Every widget is one idea: if it needs a heading to explain it, it is too much. An empty widget says what it is for and has one button.

### Looks

A look is a set of colours, a font and a panel. Widgets never ask which look they have, so every widget works in all of them. A test checks text contrast for each look in each theme.

| Look | Panel | Colours | Font |
|---|---|---|---|
| Plain | A flat card | Theme | Theme |
| Editorial | Solid and square, with a heavy rule on top | Theme | Theme |
| Glass | See-through, bright edge | White on dark | Theme |
| Borderless | None; a soft shadow behind the text | White | Theme |
| Sign | Dark, with a thin lit edge | Theme accent, brighter | Theme |
| Paper | Cream sheet with a margin line | Ink and red | Serif |
| Instrument | Black, thin edge | Green | Fixed width |

### Materials

A material is what a panel is made of. It is independent of the look, for widgets and for the taskbar.

| Material | Wallpaper behind it | Edge | Least own colour |
|---|---|---|---|
| Clear | Untouched | Thin line | 0%, at most 34% on mixed wallpapers |
| Glass | Slightly blurred, larger at the rim | Bright at two corners | 14% |
| Acrylic | Strongly blurred | Thin and light | 46% |
| Opaque | Hidden | That of the look | 100% |

Glass and Acrylic measure the darkest and lightest place behind the panel and take on colour until text reaches 4.5:1 on both. Clear chooses white or dark text for its place and adds a shadow. A test checks every look and theme over black, white and mixed wallpapers.

To cost almost nothing, the wallpaper is blurred once into two pictures of 256 and 72 pixels. All panels share them.

### Live wallpapers

A scene is a function of time. It keeps no earlier frames, so it can stop anywhere and looks the same in the gallery and on the desktop. Motion is slow and has no sudden flashes. Scenes are calm in the upper right, where widgets start.

### Gallery window

1240 x 780, smaller on small screens. Six pages are words in the masthead, and Mochi sits on the one that is open. Each page has a narrow column with its name and a wide one for its content. What is in use is filled with ink, or has a thick edge **and** a tick (rule 2). Tab goes through everything, arrow keys go to the nearest tile in their direction, Enter or Space chooses, Esc closes. Most choices are also in the tray menu, which screen readers can read.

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

- **Screen readers:** the controls are custom drawn and not yet exposed to Windows UI Automation. This includes the notch, the widgets and the gallery; only their menus can be read. This must be solved before release, and it should weigh in the UI framework decision.
- **Windows high contrast themes** are not supported yet.
- **Mica and Acrylic** are settings only. Nothing is blurred yet.
- **Not designed yet:** notification. Menus and the small windows for typing are the ones from Windows.
