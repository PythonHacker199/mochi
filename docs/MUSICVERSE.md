# MusicVerse

A player and large lyrics on the desktop, for the music of any app. Off until somebody switches it on.

![The fifteen themes](images/music-themes.jpg)

## Rules

1. **A line comes when it is sung.** One clock follows the song, and nothing else decides about lines: no timer, no picture count, no animation.
2. **Nothing is invented.** If only the start of a line is known, the line is shown as one and no word is marked. If no time is known, the words stand still and say so.
3. Every element has a reason. One accent colour at a time, one grid, no decoration that moves by itself.
4. The taskbar keeps its place. The overlays go around it, the notch, the dock, the widgets and each other, and are gone over full-screen games and films.
5. The overlays never take the keyboard, and clicks go through the lyrics.
6. Nothing is listened to without a click on **Move with the real sound**. Without sound the shapes stand still.

## Why lyrics were early or late, up to version 0.5.0

Found by reading the code, and checked against what Chrome really tells Windows.

| Cause | What people saw | Now |
|---|---|---|
| Most files only know when a line starts. MOCHI guessed each word at 0.16 s per letter | Words ran ahead of slow singers | Without real word times no word is marked |
| Players say "paused" and "playing" before, or without, a new position. The old position was counted through the pause | After a pause every line was too early, by as long as the pause | The clock holds in a pause and goes on from there |
| The speed was ignored. While it loads, Chrome says "playing" at speed 0 | Lyrics ran on while the song was loading | Speed 0 stops the clock, other speeds are followed |
| The names of a new song came before its position | The new song began in the middle | A new song starts at 0 until its own position comes |
| MOCHI only waited for events, and jumped to each report | Lines twitched, and a missed event was never made good | It also looks every 2 seconds, and works small differences off softly |
| Some players only tell whole seconds | Up to a second late | Several reports together narrow it down; the page says so |
| Plain text was spread over the whole song | Times that were pure invention | It stays without times. Files that 0.5.0 wrote that way are recognised |
| A line began to fade in at its time and needed half a second | Everything felt late | It starts 0.1 to 0.18 s before, and can be read at its time |
| Lyrics for a recording of another length were taken silently | All lines off by the same time | Closer lengths win, and the timing page tells the difference |
| Late answers of the library were only compared by title | Lyrics of the song before | Every search has a number, and only the last one counts |

Measured on 27 December 2026 on a real Windows media session, with a test player that does all of this on purpose for 48 seconds:

| | 0.5.0 | Now |
|---|---|---|
| Another line on the screen than was sung | 20.2 s | 0.4 to 0.5 s |
| A line comes too early or too late by | up to 3 s | at most 18 ms |

## How the timing works

```text
Windows media session --- media.rs --- Clock (mochi-music/clock.rs) --- one position for all
  position, date, speed,    every event,    runs on by itself,             |
  paused, length            and every 2 s   holds, jumps, or steers        |
                                                                           v
.lrc file or lrclib.net -- lrc.rs -- Lyrics: words, lines or nothing -- which line -- words.rs
correction of the song, and of all songs --------------------------------^
```

`Playing::position` is the only place where the position is worked out, and `Playing::sung` the only one for lyrics. The notch, the widgets, the overlays and the editor all ask there.

| What is known | What is shown |
|---|---|
| Each word (`<00:12.90>word` or `[00:12.90]word`) | The word that is sung, with its real pauses |
| Each line (most files) | The whole line, and what comes next |
| Nothing | A page to read. **Ctrl + Alt + Page Down** turns it, or the arrows in the notch and on the whole screen |

**What MOCHI cannot know:** whether the times in a file are right, and how late a speaker plays. For that there are the corrections.

## Correcting and editing

![Corrections, and the editor](images/gallery-editor.png)

- **This song:** from -500 to +500 ms with a click, or up to 2 seconds with the slider. Minus is sooner. It is kept for the song and changes no file.
- **All songs:** for speakers and headphones that play late.
- **The editor:** words and times of each line, add, delete and move lines, all lines at once, undo and redo. **Space** gives the line its time while the song plays, at any place in the song; nothing has to start again. Lyrics come from a file (`.lrc`, `.txt`), can be written, and an earlier version can come back.

Own lyrics are in `%APPDATA%\MOCHI\lyrics` as `Artist - Title.lrc`. The version before is kept beside them as `.lrc.before`.

## The looks

![Twelve looks](images/music-lyrics.jpg)

| Look | Idea |
|---|---|
| Subtitle | A film: low, centred, rows of the same length, the next line small below |
| Poetry | A printed page: running head, one column, a pencil mark at the line |
| Performance | Rows of the same width that fill the stage; words rise into them |
| Album art | The artwork whole and large, the words beside it on its colours |
| Karaoke | The line large between its neighbours, and a rule that shows how far it is |
| Dream | One line in a haze of the cover's colours, slow |
| Magazine | A grid of twelve columns, a large headline that changes its column, facts beside it |
| Pure type | Letters and nothing else |
| Linked words | The sentence as a path |
| Typewriter, Paper collage, Terminal | A sheet of paper, cut-out words, a log |

Version 0.5.0 had twenty. Eleven of them differed mostly in glow, particles or wobble, or needed word times that hardly any song has: Floating, Word orbit, Waveform, Particle dust, Hologram, Rain on glass, Tunnel, Constellation, Spotlight, Column and Liquid. They are gone, and settings and themes that name them get the look that comes closest. The small drifting lights are gone too.

**Shared rules** (`verse/style.rs`): type sizes grow by a third, from 13 to 84. Large type is tight, type for reading has air. Everything stands on a grid of 8. The accent keeps the hue of the cover but not its loudness, and always has a contrast of 4.5 on its ground.

**Movement:** Subtle only fades, Balanced travels 10 px, Expressive 26 px. Two lines in the same place are never on the screen together. With the animations of Windows switched off, lines only change.

## Players and sound

![Seven players](images/music-players.jpg)

Floating card, Capsule, Album cover, Minimal line, Cinematic, Receiver and Side panel, and one that fills the screen. Seven shapes follow the sound: Fine wave, Mirrored bars, Round spectrum, Dot field, Cover light, Ridge lines and Squares.

## The studio

A live preview, five layers to switch on and off, and a way back to the theme for each row. Own themes can be saved, renamed, duplicated, deleted, imported and exported. They are small files in `%APPDATA%\MOCHI\music-themes`, with choices only: no code and no paths. What is missing becomes the normal choice; a value MOCHI does not know is refused with a message.

```toml
name = "My evening"
show_player = true
player = "living"
look = "magazine"
colors = "cover"
motion = "subtle"
```

Themes and settings of version 0.5.0 keep working. `pace` becomes `motion`, and `player = "none"` becomes the layer that is off.

## Parts

| File | What it does |
|---|---|
| `mochi-music/clock.rs` | Where the song is |
| `mochi-music/lrc.rs`, `library.rs` | Lyrics, and what is known about their times; the right ones from the library |
| `mochi-music/sheet.rs` | Lyrics while they are edited |
| `media.rs` | The Windows media session |
| `verse.rs` | Options, themes, layers, places |
| `verse/style.rs` | Type, colours and movement |
| `verse/words.rs`, `players.rs`, `visuals.rs` | Looks, players and sound shapes |
| `verse/desk.rs`, `studio/timing.rs` | The editor |
| `shell/music.rs` | Windows, mouse, keys, dialogs |

## Speed

Between two lines nothing is drawn. Measured with a song playing, without notch and widgets:

| | CPU, of one core | Private memory |
|---|---|---|
| 0.5.0 Cinema | 2.8% | 61 MB |
| Subtitle | 2.2% | 62 MB |
| Magazine | 2.5% | 49 MB |
| Karaoke (its rule moves) | 2.8% | 62 MB |
| Dream (its haze moves) | 4.1% | 57 MB |
| MusicVerse page open, playing | 3.1% | 120 MB |

## Tests

- **Timing:** lines at their exact time, pauses, going on, jumps in both directions, new songs, loading, speed, whole seconds, reports out of order, sleep, two hours of drift, late answers, and whole sessions with players of different habits (`crates/mochi-music/tests/listening.rs`).
- **Lyrics:** times, several times, offsets, word times, broken times, two voices, other scripts, plain text.
- **Pictures:** `mochi-desktop --preview DIR` draws every look, player and theme, in light and dark, with long, short, untimed and mixed-script lines, without artwork, just before and after a line changes, and on upright, wide and small screens.

## Not there yet

- Not tried yet with Spotify, or by ear with a real song. The times that Chrome tells were recorded and are part of the tests.
- Word times cannot be set in the editor, only line times.
- Dragging the overlays and a second screen have not been tried on a real desktop.
- The gallery and the overlays cannot be read by screen readers.
