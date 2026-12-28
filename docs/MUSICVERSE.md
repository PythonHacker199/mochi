# MusicVerse

The music of any app as large compositions, or as a player with lyrics, on the desktop. Off until somebody switches it on.

![Eleven compositions, and one of them in other scripts](images/music-compositions.jpg)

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

## Compositions

New in 0.8.0. The looks up to 0.7 were small: twelve ways to set a line, most of them on the same blurred ground, with thin sound shapes and nothing that had depth. They stay for those who want something quiet. Beside them there is now one stage made of layers.

| Composition | Idea | What moves, and why |
|---|---|---|
| Typographic Monument | The line as a building, solid and lit | It grows out of the page when it is sung, and the camera settles |
| The 3D Record | Sleeve and record, as you would hold them | The record slides out when the song begins. It only turns with Expressive |
| Cinema Noir | One lamp, a half-tone portrait, credits | Lines fade |
| Generative Geometry | Rings around one middle, different for each song | Each ring is as thick as its pitch is strong |
| Editorial Giant | A spread in a magazine | Lines change |
| Spatial Verse | The verse as a room, the next lines further back | The lines walk forward, one with each line |
| Data Sonic | An instrument | Only what is measured |
| Abstract Canvas | Cut paper in the colours of the song | The forms breathe with their pitch |
| Pure Lyric | The words | Nothing but the change |
| Album Universe | The artwork is the place and its light | The words |
| Music Poster | The bill of a small venue | The words |

**One lyric state.** All of them ask the same clock as before. A line comes at its time; how it comes is the only thing a composition decides. Words light up one by one only if the file has times for words. Lyrics without times are a page to read.

**Type.** Rows are set as large as the place allows, balanced, and broken where a singer breathes: after a comma rather than after "the". Scripts with signs above and below get more room between rows, and right-to-left scripts begin on the right. Chinese and Japanese may break between characters. "By the song" takes fine serifs for slow songs and a narrow bold face for fast ones, from the words sung in each second.

**Colour.** From the two strongest colours of the artwork, toned down until they could be printed, or from the name of the song. The same song always looks the same. Ink and quiet ink have a contrast of at least 4.4 on the ground, the accent 3 for large type. All of this is tested for every scheme.

![Upright stages](images/music-upright.jpg)

**Stages.** Wide, square, upright, band, the whole desktop or the whole screen. A layer has a place for wide, one for upright and one for very wide stages, in thousandths, so nothing is stretched. Artwork is cropped, never pulled.

### Solid things

`mochi-paint/solid.rs` draws with the Direct3D 11 device that MOCHI has anyway. There is no new framework: wgpu would have brought a second device, a second way to show pictures and a few megabytes.

- Letters are the outlines of the real font, of any script, extruded with a fine bevel.
- One key light with a soft shadow, a room that is mirrored in metal and lacquer, one thin light from behind. Five materials, four lights.
- A scene that has not changed is only shown again. All solid layers together get a budget of pixels (1.6 million at Balanced), because many PCs have no graphics memory of their own.
- If the device cannot do it, each solid layer has a flat form.

### Sound

`sound.rs` measures the wave, 40 pitches from 45 Hz to 14 kHz in decibels, the peaks, three parts, the loudness and beats. The graphs write their scales on them. "Not measured" and "silent" are two different things, and look different. It listens only after **Move with the real sound** was chosen, only while something that is seen needs it, and keeps nothing.

### The canvas

![The canvas](images/gallery-canvas.png)

- Drag layers and their edges. They snap to the margins, the middle, the thirds and each other. Arrow keys move by 1 %, with Shift by 0.1 %. **Ctrl + Z**, **Ctrl + Y**, **Ctrl + D**, **Delete**, **Ctrl + S**.
- 24 elements in four groups, up to 24 layers. Only properties that have an effect are offered.
- It works on a draft. The desktop changes with **Use it**.
- **As it came** brings back one layer or all of it.

Own compositions are theme files with a `[stage]` in them. Older versions of MOCHI skip that and show the rest; files of older versions work as before.

## Correcting and editing

![Corrections, and the editor](images/gallery-editor.png)

- **This song:** from -500 to +500 ms with a click, or up to 2 seconds with the slider. Minus is sooner. It is kept for the song and changes no file.
- **All songs:** for speakers and headphones that play late.
- **The editor:** words and times of each line, add, delete and move lines, all lines at once, undo and redo. **Space** gives the line its time while the song plays, at any place in the song; nothing has to start again. Lyrics come from a file (`.lrc`, `.txt`), can be written, and an earlier version can come back.

Own lyrics are in `%APPDATA%\MOCHI\lyrics` as `Artist - Title.lrc`. The version before is kept beside them as `.lrc.before`.

## Player and lyrics

![The fifteen themes](images/music-themes.jpg)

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

## Themes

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
| `verse/piece.rs` | What a composition is: layers, formats, the ready-made ones |
| `verse/stage.rs` | Draws a composition, and knows when the next picture is needed |
| `verse/letters.rs`, `colours.rs`, `graphs.rs`, `shapes.rs` | Its type, colours, graphs and geometry |
| `mochi-paint/solid.rs`, `outline.rs`, `shaders/` | Solid things |
| `studio/easel.rs` | The library and the canvas |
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

The compositions, measured on 28 December 2026 on a PC with Intel graphics, wide, at Balanced. The screen of the PC was off during this, so take the numbers as a guide:

| | CPU, of one core | Private memory |
|---|---|---|
| MusicVerse off | 0.0% | 33 MB |
| Pure Lyric, Generative Geometry | 1.2%, 1.9% | 46 MB |
| Cinema Noir, Music Poster | 1.2%, 2.5% | 55 MB, 68 MB |
| Album Universe, Spatial Verse, The 3D Record | 0.3% to 0.9% | 83 to 94 MB |
| Data Sonic, listening to silence | 2.2% | 86 MB |
| Typographic Monument | 1.9% | 102 MB |

The memory for compositions is given back when they go out of sight.

## Tests

- **Compositions in time:** the test player of the clock (pause, going on, jumps, speed 1.5, loading, a new song) with a composition on an invisible desktop: every line within 5 ms of its time.
- **Compositions:** each with eight kinds of difficult lyrics, stages from 3 x 2 to 3440 x 1440, with and without artwork, sound, song and lyrics.
- **Canvas:** every step back and forth, dragging, sizes, snapping; and once with real window messages, from the library to the settings file.
- **Timing:** lines at their exact time, pauses, going on, jumps in both directions, new songs, loading, speed, whole seconds, reports out of order, sleep, two hours of drift, late answers, and whole sessions with players of different habits (`crates/mochi-music/tests/listening.rs`).
- **Lyrics:** times, several times, offsets, word times, broken times, two voices, other scripts, plain text.
- **Pictures:** `mochi-desktop --preview DIR` draws every look, player and theme, in light and dark, with long, short, untimed and mixed-script lines, without artwork, just before and after a line changes, and on upright, wide and small screens.

## Not there yet

- Data Sonic and the other graphs were tested with made-up and silent sound, not yet watched with a real song.
- The compositions have not been watched for long on a real screen, and not on a graphics card of AMD or NVIDIA.
- Not tried yet with Spotify, or by ear with a real song. The times that Chrome tells were recorded and are part of the tests.
- Word times cannot be set in the editor, only line times.
- Dragging the overlays and a second screen have not been tried on a real desktop.
- The gallery and the overlays cannot be read by screen readers.
