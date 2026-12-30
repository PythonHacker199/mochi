# MOCHI

Make your desktop feel like yours.

MOCHI is a small desktop companion for Windows 11, written in Rust, with the rules of its notch in [Blood](https://blood-lang.org). It brings **live wallpapers** behind your icons, **48 widgets** in **seven looks** and **four materials**, a **notch** with music, moving lyrics, tasks, timers, a clipboard and your PC at a glance, and **MusicVerse**: your music and its lyrics as large compositions on the desktop. The **Windows taskbar stays exactly as it is**; a panel behind it or a small dock above it are extras you can switch on.

![MOCHI on the desktop](docs/images/desktop-cloud-light.png)

## Start, use, quit

**[Download MOCHI for Windows 11](https://github.com/PythonHacker199/mochi/releases/latest)**

Open `MOCHI.exe`. There is no installer and no account. The gallery opens on the first start; open `MOCHI.exe` again to see it again. Everything is also in the **small cloud near the clock**. Windows puts it among the hidden icons at first: click the arrow (^), then the cloud. **Quit MOCHI** is at the bottom of its menu.

Windows may warn that it does not know the app, because the file has no paid signature yet.

### Scenes

![The first page of the gallery](docs/images/gallery-home.png)

A scene changes wallpaper, widgets, colours and notch with one click. It leaves the taskbar alone unless you allow more. Your notes, lists and other content stay, and **Go back** returns to what you had made yourself. Choose one to see it first: the picture is your own desktop, drawn by the same code as the real one.

| Scene | What you get |
|---|---|
| Architectural Minimal | White walls, one clock, and a lot of nothing |
| Midnight Editorial | The day in large type under the stars |
| Soft Clouds | Slow clouds, the weather, and Mochi in the corner |
| Creative Studio | Tasks, a cover and your folders on a poster grid |
| Typography First | Letters as large as the screen allows |
| Monochrome Desk | Greys only: time, month and focus |
| Nature Immersion | Northern lights, the moon, and a clock to read from afar |
| Analog Workspace | Paper, ink and a clock with hands |
| Neon City | Lit signs over a city at dusk |
| Data Observatory | Every reading of this PC in one place |

![The scene designer](docs/images/gallery-scenes.png)

Or make your own on the **Scenes** page. Drag widgets around, with guides and a grid if you like, or move them with the arrow keys. Every step can be taken back, and nothing changes on the desktop until you choose **Use it**. A saved scene is a small file that you can give to somebody else; it never contains your notes, your apps or a path on your PC.

### Live wallpapers

![The live wallpapers](docs/images/wallpapers.png)

Fifteen of them drawn by MOCHI, or your own film (`mp4`, `m4v`, `mov`, `wmv`, `avi`, `mkv`, `webm`, without sound) or picture. They move behind your desktop icons. They stop while a window covers the desktop, while the screen is off, in battery saver, and on battery if you turn off **Keep moving on battery**. Your own wallpaper is not changed and is back as soon as MOCHI quits. Films and pictures can fill the screen or be shown whole, and each screen can have its own.

### Notch

![The pages of the notch](docs/images/notch-pages.png)

Closed, it changes by itself with whatever goes on: the line being sung, the time left on a timer, a running stopwatch, a battery that charges or runs low, files on the shelf, and otherwise Mochi and the time. An **orange dot** means that some app uses the microphone, a **green dot** the camera.

![The closed notch](docs/images/notch-closed.png)

Point at it to open it:

| Page | What it does |
|---|---|
| Now | Everything at once: the song with its lyrics, the battery of your Bluetooth headphones, processor and memory, network, the timer, the first eight apps of your dock, and buttons for a screenshot, the microphone and the sound |
| Music | Cover, controls and lyrics in six animations. **+** shows the whole list |
| Focus | Focus rounds with breaks, a longer break after four rounds, a stopwatch, and your tasks |
| Copied | The last 30 texts and 3 pictures you copied, with search, pins, links that open and colours you can see. Off until you turn it on |
| Shelf | Drop files on the notch to keep them at hand, drag them out anywhere. Only the paths are kept, until MOCHI quits; your files are not moved or copied |
| Sound | The volume of the PC and of each app that plays something |
| This PC | Processor, memory, network, free space, battery, Bluetooth devices and how long the PC is on |

- **Scroll** on it for the volume, scroll with Shift for another song, click the wheel to pause. Over a list the wheel moves the list.
- **The camera button** takes a picture of the whole screen without the notch, saves it in `Pictures\Screenshots` and copies it. The button beside it opens the Snipping Tool of Windows for a part of the screen.
- **The pin** keeps the notch open. Without it, the notch closes when the pointer leaves.
- For a moment it tells when the volume changes, the charger goes in or out, the battery is low, a Bluetooth device connects, or something was copied.
- It can be a notch or a floating island; dark glass, black, or a dark or bright gradient; with eight sets of colours, one of them taken from the cover of the song; with or without a coloured edge. All of this is in **Settings, Notch**.
- While it is closed it can also say less: a large time, only cover and sound, a status line, or almost nothing.

![The closed notch in five layouts](docs/images/notch-layouts.png)

![The notch in the settings](docs/images/gallery-notch.png)

- When a window reaches the top of the screen, the notch shrinks to a thin line so it does not cover your tabs. To keep it open, choose **Notch > Keep it open over maximised windows**.
- It is gone while a game or film is full screen.

It works with whatever Windows says is playing: the Spotify app, YouTube Music in a browser, and most other players. There is no login.

### MusicVerse

![Lyrics that fill the screen](docs/images/music-immersive.jpg)

MusicVerse has two modes. It is off at first.

**Immersive lyrics.** The line that is sung fills your screen. Enter it on the **MusicVerse** page, in the menu of the cloud, or with **Ctrl + Alt + M**; **Esc** leaves it. It lies in front of your apps and behind the taskbar, never takes the keyboard, and steps back when you change to another app or a game fills the screen.

![Eleven compositions](docs/images/music-compositions.jpg)

- **Seventeen compositions** and an empty canvas: monumental type, solid letters, a half-tone film still, a magazine spread, a verse in space, moving rows, a cascade, a split screen, the artwork from edge to edge, an instrument, a collage, and more.
- **The lyric is the picture.** The name of the song is only a note. If there are no lyrics, the screen says why and shows the artwork; nothing is made up.
- **Behind it:** the artwork, its colours, low light, your wallpaper, a plain colour, or nothing at all.
- **At the lower edge** are the controls: composition, type, background, movement, artwork, graphs, the player, and the way out.
- **Any screen:** 16:9, 16:10, 21:9 and upright ones have layouts of their own.
- **The sound as an instrument sees it:** waveform, spectrum, pitch over time as a landscape, loudness. Only after you allow it, and never recorded.

![The canvas](docs/images/gallery-canvas.png)

On the **canvas** you take a composition apart: move and size its layers with the mouse, add others, change type, material, light, camera, colours and background, with undo and guides. Save it, or give the small file to a friend.

**Compact player.** A card, a capsule, a line of text or a side panel, with lyrics on the desktop if you like:

![Twelve looks of the lyrics](docs/images/music-lyrics.jpg)

- **Lyrics in time.** One clock follows the song through pauses, jumps, loading and speed. If a file does not say when each word is sung, MOCHI does not pretend to know.
- **Twelve looks of the lyrics**, each a composition of its own, from a film subtitle to a magazine page. **Seven players**, and one that **fills the screen** (Escape closes it).
- **Fifteen themes**, and everything can be combined: place, colours, font, material, size, movement.
- **Ctrl + Alt + M** hides it at once and brings it back.
- Lyrics too early or too late? Correct them for the song or for all songs. The **timing editor** changes words and times, and gives each line its time while you tap along.
- It never covers the taskbar, the notch or your widgets, never takes the keyboard, lets clicks through the lyrics, and is gone in full-screen games and films.

![The library on the MusicVerse page](docs/images/gallery-music.png)

More about it: [MusicVerse](docs/MUSICVERSE.md)

### Taskbar

![The taskbar in the settings](docs/images/gallery-taskbar.png)

| Choice | What MOCHI adds |
|---|---|
| **Native taskbar only** (at first) | Nothing |
| **Native taskbar, enhanced** | A panel of colour behind it, in seven looks and eight colours. It is never clearer than the signs of Windows need to be readable |
| **Native taskbar + MOCHI dock** | A small dock for your own apps, folders and files, beside the taskbar and never on it. Five styles; drag icons to sort them |

![The dock in five styles](docs/images/dock.png)

MOCHI does not change, cut or cover the taskbar in any of them, so nothing has to be repaired if MOCHI is ended by force. The page also has five switches of Windows itself, such as **Hide automatically**. They change Windows only when you click them, and MOCHI remembers how they were: **Put back what MOCHI changed** restores them, and so does `MOCHI.exe --reset`.

### Widgets

![All 48 widgets](docs/images/widgets.png)

| For | Widgets |
|---|---|
| Clocks | Clock, time and date, world clock, time in words, slim, ring, fine lines, flip, dots, airy letters, colour, tall, orbit |
| Days and weather | Calendar, big day, week, large month, year in dots, day/month/year, countdown, moon, weather |
| Your PC | System, large numbers, dial, processor, graphics card, network speed, drives, drives at work, temperature, all readings, battery, this PC, honeycomb, side column |
| Music | Music, dancing bars, large cover, clock with a dancing arch |
| Your day | Tasks, note, focus timer, shortcuts, shortcuts as words |
| Joy | Photos, kind words, Mochi |

Graphs have straight scales, with their ends and their time written on them. What Windows does not know, such as the temperature on many PCs, is said and not guessed.

They lie on the desktop behind your windows and stay visible after Windows+D. Drag them anywhere; they line up with each other. Right-click one to change its size, look, screen or what is in it, or to remove it. The menu also has three sizes, **Lock in place** and **Tidy up**.

![Seven looks](docs/images/looks.png)

Each widget works in every look: Plain, Editorial, Glass, Borderless, Sign, Paper and Instrument.

![Clear, glass, acrylic and opaque](docs/images/effects.png)

And in every material: **Clear** is only a thin edge, **Glass** is slightly blurred with a bright rim, **Acrylic** is strongly blurred, **Opaque** hides the wallpaper. A panel takes just as much colour as its text needs on your wallpaper. Right-click a widget to give it its own look or material.

### Privacy

No account, no ads, no tracking. MOCHI goes online for two things, and only after you ask for them:

- **Lyrics.** Looking them up is off until you click **Show lyrics**. From then on, MOCHI sends the title and artist of each song you play to [lrclib.net](https://lrclib.net), a free lyrics library. Turn it off with **Find lyrics online** in the menu. You can also use your own files without any connection: put `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics`.
- **Weather.** The widget sends the city you typed to [Open-Meteo](https://open-meteo.com), which provides the data under CC BY 4.0. Without a city nothing is sent.

The **Copied** page of the notch remembers nothing until you turn it on. Then it keeps the last texts and pictures in memory only, leaves out what password managers mark as private, and forgets them when you turn it off or quit. Only a text that you **pin** is written to the settings file on this PC, until you unpin it.

The dots for camera and microphone come from the list that Windows keeps for its own privacy page. MOCHI never opens a camera or a microphone, and does not record the screen. A screenshot is only taken when you click the button.

The gallery remembers what you used, for **Again** and **Lately** on its first page. The list stays in a file on this PC. Clear it or switch it off in **Settings, Privacy**.

Dancing bars listen to what the speakers play, only while they are visible. MusicVerse does so only after you switch on **Move with the real sound**. The sound is turned into bar heights at once and never saved or sent.

### Limits

- Web pages, animated GIFs and shader files do not work as wallpapers, and Rainmeter skin files cannot be opened. MOCHI's scenes, widgets and looks are its own.
- Use films up to 4K. Graphics cards cannot decode larger `mp4` films, so the processor has to: a film of 4500 x 3000 needed a whole core and 1.8 GB of memory.
- MOCHI is made for several screens, but this has only been tested with one real screen and with made-up ones.
- The shapes **Islands**, **Dock** and **Floating bar** of version 0.4 are gone. They cut the window of the taskbar, which could stay cut after a crash. Other icons or spacing inside the taskbar would need code inside Explorer, so MOCHI does not offer them.
- How much of the panel behind the taskbar you see depends on the tint of Windows. With **Transparency effects** off, little or nothing of it shows. Programs such as TranslucentTB can run at the same time.
- The panel lies only behind the taskbar of the main screen. The notch and each widget can go to another screen.
- Shuffle, repeat and moving within a song are only there if the music app offers them to Windows.
- Most lyrics only say when a line starts. Then the line is shown as one. Whether the times in a file are right, MOCHI cannot know.
- Glass and Acrylic show the blurred wallpaper, not other windows or desktop icons. Behind a moving wallpaper they show one moment of it, because blurring every frame would cost too much.
- The sound page needs speakers or headphones. Apps that use a device of their own, such as some music programs, are not in its list.
- The battery of a Bluetooth device is only there if the device tells it to Windows. The notch cannot record the screen, and does not show notifications of other apps.
- `mochi-brain.dll` belongs beside `MOCHI.exe`. Without it MOCHI runs, but copied texts have no kinds and the search is a plain one.
- Screen readers can read the menus, but not yet the notch, the widgets and the gallery. The menu has the same choices, apart from the scene designer and some finer settings.

Settings are in `%APPDATA%\MOCHI\desktop.toml`.

## Build it

Needs Rust 1.90 or newer and the Visual Studio C++ build tools.

```powershell
cargo run --release -p mochi-desktop
```

The rules of the notch are in the folder `brain`, written in Blood: what a copied text is, how a search ranks, what comes after a focus round, and what the closed notch has room for. They become `mochi-brain.dll`, which lies beside the program. MOCHI also builds and runs without it. To check, test and build it you need [Blood 0.0.27](https://github.com/anomalyco/blood) and Clang 16 or newer with `lld-link`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/brain.ps1
```

Blood is a very young language and says itself that it is not ready for production. So the DLL only gets texts and numbers and gives back numbers and one line of text. It opens no files, no windows and no connections, and a mistake inside it cannot end MOCHI.

To make the files for a public download, in `dist\`:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/release.ps1
```

They need nothing else installed. `SHA256SUMS.txt` lets people check their download.

## See the design system

A second program shows every colour and control of the design system.

```powershell
cargo run --release -p mochi-gallery
```

## Work on it

```powershell
cargo test --workspace
```

```powershell
cargo clippy --workspace --all-targets
```

After changing the mascot, export it again:

```powershell
cargo run --release -p mochi-gallery -- --export-mascot assets/mascot
```

To draw the gallery, wallpapers, widgets, notch, MusicVerse, taskbar panels and icons into PNG files without touching your desktop:

```powershell
cargo run -p mochi-desktop -- --preview review
```

Three tests only run on request. Two ask the real lyrics and weather services, and one **replaces what is on your clipboard**:

```powershell
cargo test -p mochi-desktop -- --ignored
```

To see every page of the design system in every theme as PNG:

```powershell
cargo run --release -p mochi-gallery -- --export-pages review
```

If the project lives in a synced folder such as OneDrive, keep build output out of it. Create `.cargo/config.toml` (git ignores it) with a path on your machine:

```toml
[build]
target-dir = "C:/path/outside/onedrive/mochi"
```

## Measured

MusicVerse was measured on its own: see [its page](docs/MUSICVERSE.md#speed). Newer numbers for the gallery and the monitors are in [the redesign](docs/REDESIGN.md#speed). The numbers below are from version 0.4.

Release builds, 20 December 2026, one Windows 11 PC with Intel graphics at 125% scaling.

**MOCHI 0.4**

| What | 0.4 | 0.3 |
|---|---|---|
| Program size | 1.3 MB | 1.2 MB |
| Memory in Task Manager, resting with seven glass widgets | 3 MB | 26 MB with standard widgets |
| Private memory, only the notch | 34 MB | 40 MB |
| Private memory, standard widgets | 43 MB | 42 MB |
| Private memory while the gallery is open | 130 MB | 130 to 165 MB |
| Private memory after closing the gallery | 47 MB | Not measured |
| CPU while resting or while a window covers the desktop | 0.0 to 0.4% of one core | The same |
| CPU with music in the closed notch | 1% of one core | Not measured |
| CPU with a moving scene | 2 to 4% of one core | 1 to 5% |

Task Manager counts only what is in use right now. Windows can give the rest of the private memory to other programs by writing it to its page file, so private memory is the more careful number. Most of it belongs to the graphics driver.

Measured with 0.3 and not again since:

| What | Result |
|---|---|
| CPU with a 720p film in view | 2% of one core |
| CPU with the open notch and moving lyrics (0.2) | 11% of one core |
| Private memory with a 720p film | 159 MB |
| Start to visible notch | 0.2 s, when it has been started before |

**Design system program**

| What | Result |
|---|---|
| Program size | 424 KB |
| CPU while idle | 0 ms in 10 s |
| Private memory after start | 49 MB |
| Private memory in heavy use | Peaked at 75 MB, then fell to 60 MB |
| Start to visible window | About 0.2 to 0.3 s; 0.8 to 2.4 s on the first run after a build |

## Documentation

- [MOCHI Design](docs/DESIGN_SYSTEM.md)
- [MusicVerse](docs/MUSICVERSE.md)
- [The redesign](docs/REDESIGN.md)
- [MOCHI 2.0: audit and roadmap](docs/MOCHI_2_PLAN.md)

## Licence

MOCHI is open source under the [MIT licence](LICENSE).
