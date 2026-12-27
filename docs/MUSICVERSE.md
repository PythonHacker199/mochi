# MusicVerse

A player and large lyrics on the desktop, for the music of any app. Off until somebody switches it on.

![The fifteen themes](images/music-themes.jpg)

## Rules

1. The taskbar keeps its place, even while it is hidden by itself. The overlays are the last to be placed: they go around the notch, the dock, the widgets and each other, become smaller if they have to, and stay away if there is no room.
2. The overlays never have the keyboard. Clicks on the lyrics go to what lies behind them. Only the player on the whole screen has the keyboard, because the person has just opened it.
3. Nothing is shown over a full-screen game or film. While nobody can see an overlay, it is not drawn.
4. Nothing is listened to without a click on **Move with the real sound**.
5. No button without a function: shuffle and repeat are only there if the music app offers them.

## Parts

| File | What it does |
|---|---|
| `verse.rs` | All options, the themes, theme files, where the overlays go, and drawing a whole mix |
| `verse/players.rs` | Seven players and the one that fills the screen |
| `verse/words.rs` | Twenty looks of the lyrics |
| `verse/visuals.rs` | Ten things that move with the sound, and small lights |
| `shell/music.rs` | Windows, mouse, shortcut, files and dialogs |
| `studio/music.rs` | The page in the gallery, with a live preview |
| `mochi-music/tapping.rs` | Reads and writes lyrics files, moves them in time, tapping along |

It uses what MOCHI had already: `media.rs` for the song and its buttons, `sound.rs` for the sound, `mixer.rs` for the volume, `layout.rs` for free places, and `effects.rs` for the materials.

```text
Windows media session ─ media.rs ─┐
lyrics (own file, or lrclib.net) ─┤
speakers (only if allowed) ───────┼─ shell/music.rs ─ verse.rs ─┬─ players.rs
settings and theme files ─────────┘                             ├─ words.rs
                                                                └─ visuals.rs
```

## Choices

| | |
|---|---|
| Players | Glass card, Capsule (opens under the pointer), Living cover, Console, Cinema shelf, Side panel, Quiet line, none. **Fill the screen** works with all of them |
| Lyrics | Cinema, Kinetic, Floating, Neural links, Word orbit, Poetry, Waveform, Particle dust, Hologram, Rain on glass, Tunnel, Constellation, Typewriter, Spotlight, Paper collage, Karaoke, Column, Liquid, Terminal, Dream |
| Moves with the sound | Bars, Mirrored bars, Equaliser, Wave, Ring of bars, Round wave, Rings, Particles, Coloured light, Shapes |
| Free to combine | Nine places for each overlay or any other by dragging, material, size, see-through, colours, font, line spacing, ground, pace, small lights, cover |

## Lyrics

MOCHI looks for `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics` first, and online only if that is allowed. For the song that plays you can:

- take an `.lrc` or `.txt` file. Words without times get estimated ones, spread over the song
- edit them in Notepad and read them again
- move them by 0.1 or 0.5 seconds. This is kept for each song
- tap along: the song starts again, and one click for each line sets its time

Before MOCHI writes a lyrics file, it keeps the old one beside it as `.lrc.before`.

## Theme files

**Save this one** writes a small file into `%APPDATA%\MOCHI\music-themes`. It can be given to others and brought in with **Bring one from a file**. It holds choices only, no code and no paths. What is missing becomes the normal choice. A file that is too large, or has a value MOCHI does not know, is refused with a message.

```toml
name = "My evening"

[mix]
player = "living"
player_at = "right"
look = "stars"
lyrics_at = "middle"
colors = "aurora"
visual = "none"
motes = "many"
solid = 100
```

The choice in use is in `desktop.toml` under `[verse]` and `[verse.mix]`. Every name is optional there too, so settings of older versions keep working.

## Speed

| Quality | Pictures in a second | Particles |
|---|---|---|
| Low | 20 | Half |
| Balanced (at first) | 32 | Normal |
| High | As the screen | 1.4 times |
| Maximum | As the screen | 2.2 times |

Movement only runs while music plays. On battery, or in battery saver, **Less movement on battery** uses Low. If Windows has its animation effects switched off, lines change without moving.

Measured on 27 December 2026 (Windows 11, 1920 x 1200 at 125%, five widgets, song playing). These numbers come from a test build that also drew while the screen was off, because the PC was locked:

| | CPU of the whole machine | Private memory |
|---|---|---|
| MusicVerse on, no music | 0.0% | |
| Card and Cinema lyrics | 0.2% | 58 MB |
| A theme that listens to the sound, gallery open | 0.6% | 107 MB |
| Whole screen | 1.0% | |
| After 90 changes of theme, gallery open | | 131 MB, not growing |

## Tests

- Unit tests: places never overlap and never touch the taskbar, theme files, corrections, lyrics files, tapping, soft edges, particles.
- `mochi-desktop --preview DIR` draws `music-players`, `music-lyrics`, `music-sound`, `music-themes`, `music-full` and the pages of the gallery.
- On a real desktop with a silent test player: coming and going with the music, play, pause, next, previous, seek, shuffle, repeat, shortcut, full-screen window, whole screen and Escape, four themes clear of the taskbar, correction, tapping, clean end.

## Not there yet

- Dragging the overlays, the dialogs for files and names, and a second screen have not been tried on a real desktop.
- Layers cannot be put in another order: the order is ground, sound, lights, lyrics.
- No choice by time of day or kind of music, no direction of movement, and no sliders for blur and shadow.
- Editing happens in Notepad and not inside MOCHI.
- A player shows only what its app tells Windows. Some browsers do not say where the song is.
