# MOCHI

Make your desktop feel like yours.

MOCHI is a small desktop companion for Windows 11, written in Rust. It brings **live wallpapers** behind your icons, **42 widgets** in **six looks** and **four materials**, a **notch** with music, moving lyrics, sound, a file shelf and a timer, and another shape for the **real Windows taskbar**. There is no second dock and no second desktop.

![MOCHI on the desktop](docs/images/desktop-cloud-light.png)

## Start, use, quit

**[Download MOCHI for Windows 11](https://github.com/PythonHacker199/mochi/releases/latest)**

Open `MOCHI.exe`. There is no installer and no account. The gallery opens on the first start; open `MOCHI.exe` again to see it again. Everything is also in the **small cloud near the clock**. Windows puts it among the hidden icons at first: click the arrow (^), then the cloud. **Quit MOCHI** is at the bottom of its menu.

Windows may warn that it does not know the app, because the file has no paid signature yet.

### Setups

![The gallery with nine setups](docs/images/gallery-setups.png)

A setup changes wallpaper, widgets, look, theme and taskbar with one click. Your notes, lists and other content stay. **Back to my own setup** returns to what you had made yourself.

| Setup | What you get |
|---|---|
| Soft clouds | Slow clouds, weather, calendar and music |
| Neon rain | Glowing edges in a rainy city |
| Northern night | Glass panels under an aurora |
| Clear glass | A flip clock, rings and a week, with everything shining through |
| Big letters | Large type and nothing else |
| Candy evening | Music, colour and a sky of lights |
| Study desk | Tasks, timer and a note on paper |
| Control room | Every reading of this PC, in green on black |
| Less is more | Only the time, over gentle waves |

### Live wallpapers

![Ten live wallpapers](docs/images/wallpapers.png)

Ten scenes drawn by MOCHI, or your own film (`mp4`, `m4v`, `mov`, `wmv`, `avi`, `mkv`, `webm`, without sound) or picture. They move behind your desktop icons. They stop while a window covers the desktop, while the screen is off, in battery saver, and on battery if you turn off **Keep moving on battery**. Your own wallpaper is not changed and is back as soon as MOCHI quits.

### Notch

![All states of the notch](docs/images/notch.png)

- With no music it shows the time. With music it shows the cover, the line being sung, and bars that follow how loud the music really is.
- Point at it to open it: controls, progress and lyrics. **+** gives the lyrics more room. Click the style name to change the animation: Flow, Glow, Pop, Wave, Type or Float.
- The other pages are one click away:

| Page | What it does |
|---|---|
| Sound | The volume of the PC and of each app that plays something |
| Shelf | Drop files on the notch to keep them at hand, drag them out anywhere. Only the paths are kept, until MOCHI quits; your files are not moved or copied |
| Copied | The last texts you copied. Off until you turn it on |
| Focus | 5, 15, 25 or 50 quiet minutes |
| This PC | Processor, memory, disk and network |

- **Scroll** on it for the volume, scroll with Shift for another song, click the wheel to pause.
- For a moment it tells when the volume changes, the charger goes in or out, the battery is low, or something was copied.
- It can be a notch or a floating island; black, or filled with a dark or bright gradient; with eight sets of colours, one of them taken from the cover of the song; with or without a glowing edge. All of this is on the **Notch** page of the gallery.

![The pages of the notch](docs/images/notch-pages.png)

![Shapes and gradients of the notch](docs/images/notch-colours.png)

![The Notch page of the gallery](docs/images/gallery-notch.png)

- When a window reaches the top of the screen, the notch shrinks to a thin line so it does not cover your tabs. To keep it open, choose **Notch > Keep it open over maximised windows**.
- It is gone while a game or film is full screen.

It works with whatever Windows says is playing: the Spotify app, YouTube Music in a browser, and most other players. There is no login.

### Taskbar

| Look | What you see |
|---|---|
| Islands | Weather, apps and tray on separate floating panels |
| Dock | Only the apps and the tray |
| Floating bar | One rounded bar |
| Windows default | No change |

The panels can be **Clear**, **Glass**, **Acrylic** or **Opaque**.

All buttons, previews and menus stay the ones from Windows. Your Windows settings are not changed, and the normal shape comes back when MOCHI quits. If MOCHI was ended by force in Task Manager, start and quit it again, or run `MOCHI.exe --reset`.

### Widgets

![All 42 widgets](docs/images/widgets.png)

| For | Widgets |
|---|---|
| Clocks | Clock, time and date, world clock, time in words, slim, ring, fine lines, flip, dots, airy letters, colour, tall, orbit |
| Days and weather | Calendar, big day, week, large month, year in dots, day/month/year, countdown, moon, weather |
| Your PC | System, processor, network speed, drives, battery, this PC, honeycomb, side column |
| Music | Music, dancing bars, large cover, clock with a dancing arch |
| Your day | Tasks, note, focus timer, shortcuts, shortcuts as words |
| Joy | Photos, kind words, Mochi |

They lie on the desktop behind your windows and stay visible after Windows+D. Drag them anywhere; they line up with each other. Right-click one to change its look or what is in it, or to remove it. The menu also has three sizes, **Lock in place** and **Tidy up**.

![Six looks](docs/images/looks.png)

Each widget works in every look: Soft card, Glass, No panel, Neon, Paper and Terminal.

![Clear, glass, acrylic and opaque](docs/images/effects.png)

And in every material: **Clear** is only a thin edge, **Glass** is slightly blurred with a bright rim, **Acrylic** is strongly blurred, **Opaque** hides the wallpaper. A panel takes just as much colour as its text needs on your wallpaper. Right-click a widget to give it its own look or material.

### Privacy

No account, no ads, no tracking. MOCHI goes online for two things, and only after you ask for them:

- **Lyrics.** Looking them up is off until you click **Show lyrics**. From then on, MOCHI sends the title and artist of each song you play to [lrclib.net](https://lrclib.net), a free lyrics library. Turn it off with **Find lyrics online** in the menu. You can also use your own files without any connection: put `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics`.
- **Weather.** The widget sends the city you typed to [Open-Meteo](https://open-meteo.com), which provides the data under CC BY 4.0. Without a city nothing is sent.

The **Copied** page of the notch remembers nothing until you turn it on. Then it keeps the last texts in memory only, leaves out what password managers mark as private, and forgets everything when you turn it off or quit.

Dancing bars listen to what the speakers play, only while they are visible. The sound is turned into bar heights at once and never saved or sent.

### Limits

- Web pages, animated GIFs and shader files do not work as wallpapers, and Rainmeter skin files cannot be opened. MOCHI's scenes, widgets and looks are its own.
- Use films up to 4K. Graphics cards cannot decode larger `mp4` films, so the processor has to: a film of 4500 x 3000 needed a whole core and 1.8 GB of memory.
- Wallpapers are made for several screens, but this has only been tested with one.
- The taskbar is changed from outside. Loading code into Explorer would allow more, such as larger icons, but it can crash Explorer, so MOCHI does not do it.
- Programs that also change the taskbar, such as TranslucentTB, can run at the same time. They change its colour, MOCHI changes its shape.
- Without such a program, Windows lays its own tint over the panels behind the taskbar, so Clear and Glass look less clear there than on widgets.
- Only a taskbar at the bottom of the main screen is shaped. The notch and widgets are on the main screen too.
- Most lyrics only say when a line starts. MOCHI estimates the timing of the words inside it.
- Glass and Acrylic show the blurred wallpaper, not other windows or desktop icons. Behind a moving wallpaper they show one moment of it, because blurring every frame would cost too much.
- The sound page needs speakers or headphones. Apps that use a device of their own, such as some music programs, are not in its list.
- Screen readers can read the menus, but not yet the notch, the widgets and the gallery. Every choice in the gallery is also in the menu.

Settings are in `%APPDATA%\MOCHI\desktop.toml`.

## Build it

Needs Rust 1.90 or newer and the Visual Studio C++ build tools.

```powershell
cargo run --release -p mochi-desktop
```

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

To draw the gallery, wallpapers, widgets, notch, taskbar panels and icons into PNG files without touching your desktop:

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

[MOCHI Design](docs/DESIGN_SYSTEM.md)

## Licence

MOCHI is open source under the [MIT licence](LICENSE).
