# The redesign: twelve briefs, one system

Asked for on 28 December 2026. This page says what is done in version 0.7, and what is not.

## Direction

1. **Type is the image.** One very large word per page. Everything else is quiet.
2. **Edges, not bubbles.** Hairlines and flat fields of colour make the structure. Corners are 2 to 10.
3. **Mochi is the only soft thing.** The cloud marks where you are and is the O in MOCHI. It is never decoration.
4. **One accent.** No gradients on things, no glow, no particles, unless somebody chooses them.
5. **Nothing pretends.** Previews are drawn by the same code as the desktop, with the person's own settings.
6. **The Windows taskbar stays as it is.** A scene never changes it without permission.

## What is done

| Brief | What there is | Open |
|---|---|---|
| 01 Identity | Tokens for signs, corners and shadows; a drawn wordmark; no sidebar and no cards | |
| 02 Home | The real desktop under the wordmark, things to try on, ten scenes, wall and widget collections, MusicVerse, what was used, two weeks of changes | |
| 03 Scene designer | Drag, arrow keys, guides, grid, layers, undo and redo, own scenes as files, rename, duplicate, export, import, the way back | |
| 04 Widgets | 48 widgets, redrawn flat; seven looks; own size, look, material and screen for each | |
| 05 Wallpapers | 15 scenes in four collections, search, favourites, used lately, a large preview, fit and crop for own files, one for each screen, three speeds | The large preview fills the window, not the screen. No extra effects over wallpapers |
| 06 Notch | Five closed layouts, large time, flat pages | |
| 07 Taskbar | Seven looks, eight colours, how solid, checks with reasons, live pictures | Only the main taskbar |
| 08 Dock | Five styles, distance, three answers to the pointer, sorting by dragging, own icons, a mark for programs that run | Apps from the store have no mark: Windows does not say which program they are |
| 09 System monitors | Graphics card, drives at work, temperature, a dial, large numbers, a table of everything; straight scales with their ends and time written on them; three speeds | Temperature only where Windows knows it |
| 10 Settings | 14 sections, search, reasons for what cannot be used, reset for each page, a copy of everything | Screen readers cannot read the gallery yet; the menu has the same choices |
| 11 Several screens | The real arrangement; wallpaper and widgets for each; notch, dock and MusicVerse on one of them. What belongs to a missing screen is kept | Tested with made-up screens only |
| 12 Polish | Keyboard everywhere, empty and unknown states, tests that click through every page | |

## How it was tested

- All tests of the workspace. One goes through every page of the gallery with random clicks, without a screen, with a small one, and with two of different scale.
- The real program on an invisible desktop, with a copy of real settings: scenes, dragging, going back, saving, search, settings, all dock styles and sorting, a widget whose screen is missing, and a clean end.
- Not tried in this version: the panel behind a real taskbar, full-screen apps, a second monitor, dialogs for files, and films as wallpapers in their new fit.

## Speed

Release build, 28 December 2026, an Intel graphics card at 125 %, on an invisible desktop.

| What | Processor, of one core | Private memory |
|---|---|---|
| Five widgets, resting | 0.0 % | 49 MB |
| Six monitors with every counter, every 2 seconds | 0.1 % | 51 MB |
| Gallery, first page | 0.5 % or less | 53 MB with simple settings, 139 MB after all pages |
| Gallery with a moving wallpaper | 1 to 3 % | 60 MB |
| Gallery closed again | 0.0 % | 57 MB |

## Limits that will not change

- MOCHI does not load code into Explorer, so it cannot change what is inside the taskbar.
- Temperatures are only shown where Windows gives them without a driver. MOCHI installs none and invents none.
- No fake 3D: the drawing is flat, in Direct2D.
