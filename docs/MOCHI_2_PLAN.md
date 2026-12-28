# MOCHI 2.0: audit and roadmap

27 December 2026, based on version 0.4.0 (commit `5bf8434`).

## In short

- MOCHI 0.4 is one small Rust program (1.3 MB) with a notch, 42 widgets, ten live wallpapers, moving lyrics, setups and a gallery. Those parts work and stay.
- The brief describes eight existing modules (Bar, Dock, Studio, Pulse, Scenes, Widgets, Play, Smart) and five areas (Home, Customize, Performance, Library, Settings). **This repository does not have them under those names.** The table below shows what does exist and what it becomes.
- One part of 0.4 breaks the new rules: it cuts the real taskbar's window into panels. That goes first.
- Window management, automation, the library and icon or cursor themes do not exist yet.

## Architecture

| Area | Now |
|---|---|
| Programs | `mochi-desktop` (the app) and `mochi-gallery` (shows the design system) |
| Libraries | `mochi-design` (themes, tokens, icons), `mochi-paint` (drawing), `mochi-music` (lyrics and their motion) |
| Drawing | Direct2D and DirectWrite on DirectComposition windows. No web view, no wgpu |
| Windows | `windows-rs`, no code loaded into other programs |
| Work | One thread holds all state and sleeps until Windows reports something. Helper threads for media, sound, wallpaper, weather and pictures |
| Between programs | Window messages, only for "open the gallery" and "quit" |
| Settings | One TOML file. Written to a second file first, so a crash cannot leave half of it. A broken file is kept |
| Errors | Written to stderr. **There is no log file**, so a released program leaves no trace |
| Tests | 110 in version 0.4.0, plus sample pictures of every state |

## What exists and what it becomes

| Brief | Today | State |
|---|---|---|
| Bar | The notch: music, volume of each app, file shelf, copied texts, timer, PC readings | Partly. No profiles, search or free position |
| Dock | Removed after 0.1, because two docks got in the way of work | Missing. Comes back as an option that is off |
| Taskbar | Three shapes, made by cutting Explorer's window | **Has to be replaced** |
| Windows appearance | Only read (dark or light) | Missing |
| Window manager | None | Missing |
| Studio | The gallery: setups, wallpapers, widgets, look, notch | 0.7: a scene designer with undo; own scenes as files |
| Scenes | Nine setups with "back to my own setup" | 0.7: ten, and your own: create, rename, import, export. No schedule |
| Widgets | 42, with six looks and four materials | Works. No free resizing or groups; all on the main screen |
| Play / MusicVerse | Follows any player through Windows; line and word timing; six lyrics animations; sound-reactive bars and one wallpaper | Partly. 6 of 30 lyrics styles |
| Pulse | Readings of processor, memory, disk and network | Partly. No history, alerts, GPU or processes |
| Smart | None, apart from resting in full screen and on battery saver | Missing |
| Library | None | Missing |
| Several screens | Wallpaper on all, everything else on the main one | Partly, and tested on one screen only |

## Technical debt

1. The taskbar is changed from outside with `SetWindowRgn`. After a forced end it stays cut.
2. Widgets can lie on each other, and the space for the taskbar is a fixed number.
3. Only the window in front is looked at, so a full-screen film on the other screen is not noticed.
4. `shell.rs` and `events.rs` hold about 2,000 lines together. New modules get files of their own.
5. No log file, no settings backups, no version number in the settings file.
6. Screen readers can use the menu, but not the gallery.

## What Windows allows

| Wish | Verdict |
|---|---|
| Dark mode, transparency, accent colour on the taskbar, middle or left buttons, auto-hide | Yes. The same switches as in Windows settings, with the old value remembered |
| A coloured panel behind the taskbar | Yes, as MOCHI's own window. How much shows depends on Windows' own tint |
| Other icon spacing, icons or shapes inside the taskbar | **No.** It needs code inside Explorer |
| Choosing the accent colour | Only through the Windows settings page. There is no supported function |
| Border colour, corners and title bar of other apps' windows | Partly. Windows officially offers this to a program for its *own* windows. Needs a test per Windows version, and stays experimental |
| Shadows or transitions of other apps' windows | **No** |
| Moving and arranging windows, saved workspaces | Yes. Windows of programs run as administrator refuse it |
| A launcher of its own | Yes, beside the Start menu, never instead of it |
| Folder icons, cursors | Yes, with the old ones remembered |
| Icons of other apps | Only in MOCHI's dock and launcher |
| Temperature, GPU use | GPU use yes. Temperature is missing or wrong on many PCs without a driver, so it is shown only where Windows reports it |
| Notification badges | **No** supported way to read other apps' badges |
| Downloaded extensions | Data only (themes, scenes, presets). No downloaded code is run |

## Risks for speed

Now: 43 MB of private memory with the standard widgets, 0.0 to 0.4% of one core at rest. These are the limits for every phase:

| | Limit |
|---|---|
| At rest | Under 0.5% of one core |
| Everything off that the person does not use | No thread, no window, no memory of note |
| A new module, switched on and resting | At most 10 MB more |
| Full screen | Nothing drawn |

The largest risks are lyrics styles with many particles, blur behind moving things, and reading all processes too often.

## Roadmap

Each phase compiles, keeps what works, has its own tests and ends with updated documents. A later phase starts only after the one before it is accepted.

| Phase | Content | Needs |
|---|---|---|
| **1. Foundation** (0.5, done) | Untouched taskbar, layout service, Windows switches with restore, optional dock, three clear choices, 15 acceptance tests | – |
| 2. Safety net | Log file, settings version and migration, snapshots, undo and redo, one switch per module | 1 |
| 3. Dock and Bar | Dock styles that differ in use and not only in colour, folders, search, profiles; notch as a free bar | 1, 2 |
| 4. Windows and workspaces | Zones, visual layout editor, saved workspaces, rules per app | 1, 2 |
| 5. Scenes and Studio | Own scenes: create, copy, rename, import, export, schedule; editor with live preview | 2, 3 |
| **6. MusicVerse** (0.5 to 0.9) | Done: immersive lyrics that fill a screen, seventeen compositions made of layers, solid letters and objects, sound graphs with scales, a canvas; one playback clock, honest sync modes, timing editor, 12 looks, 7 players and whole screen, 7 sound shapes, 15 themes, layers, theme files. See [MusicVerse](MUSICVERSE.md). Open: word times in the editor, choice by time of day or music, a player on each screen | 1 |
| 7. Pulse | History, alerts, GPU, processes, MOCHI's own use, energy profiles | 2 |
| 8. Smart | Rules that ask first, with a history and a way back | 4, 5, 7 |
| 9. Library and assets | Everything saved in one place with search and preview; cursors and folder icons | 5 |
| 10. Several screens, access, polish | Things per screen, screen readers in the gallery, long tests | all |

This differs from the order in the brief. MusicVerse came forward because it was asked for next, and it changes nothing in Windows. The safety net still comes before anything else that changes Windows, because "every change is reversible" depends on it.

## Not planned

- A replacement for the taskbar, Start menu or Explorer.
- Code inside other programs, changed system files, or switched off protection.
- Controls that do nothing yet. A feature appears in the app when it works.
