# MOCHI

Make your desktop feel like yours.

MOCHI is a small desktop companion for Windows 11, written in Rust. It brings **live wallpapers** behind your icons, **24 widgets** in **six looks**, a **notch** with music and moving lyrics, and another shape for the **real Windows taskbar**. There is no second dock and no second desktop.

![MOCHI on the desktop](docs/images/desktop-cloud-light.png)

## Start, use, quit

**[Download MOCHI for Windows 11](https://github.com/PythonHacker199/mochi/releases/latest)**

Open `MOCHI.exe`. There is no installer and no account. The gallery opens on the first start; open `MOCHI.exe` again to see it again. Everything is also in the **small cloud near the clock**. Windows puts it among the hidden icons at first: click the arrow (^), then the cloud. **Quit MOCHI** is at the bottom of its menu.

Windows may warn that it does not know the app, because the file has no paid signature yet.

### Setups

![The gallery with six setups](docs/images/gallery-setups.png)

A setup changes wallpaper, widgets, look, theme and taskbar with one click. Your notes, lists and other content stay. **Back to my own setup** returns to what you had made yourself.

| Setup | What you get |
|---|---|
| Soft clouds | Slow clouds, weather, calendar and music |
| Neon rain | Glowing edges in a rainy city |
| Northern night | Glass panels under an aurora |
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

All buttons, previews and menus stay the ones from Windows. Your Windows settings are not changed, and the normal shape comes back when MOCHI quits. If MOCHI was ended by force in Task Manager, start and quit it again, or run `MOCHI.exe --reset`.

### Widgets

![All 24 widgets](docs/images/widgets.png)

| For | Widgets |
|---|---|
| Time | Clock, time and date, time in words, world clock, calendar, countdown, day/month/year, moon |
| Your PC | System, processor, network speed, drives, battery, this PC |
| Music | Music, dancing bars |
| Your day | Tasks, note, focus timer, weather, shortcuts |
| Joy | Photos, kind words, Mochi |

They lie on the desktop behind your windows and stay visible after Windows+D. Drag them anywhere; they line up with each other. Right-click one to change its look or what is in it, or to remove it. The menu also has three sizes, **Lock in place** and **Tidy up**.

![Six looks](docs/images/looks.png)

Each widget works in every look: Soft card, Glass, No panel, Neon, Paper and Terminal.

### Privacy

No account, no ads, no tracking. MOCHI goes online for two things, and only after you ask for them:

- **Lyrics.** Looking them up is off until you click **Show lyrics**. From then on, MOCHI sends the title and artist of each song you play to [lrclib.net](https://lrclib.net), a free lyrics library. Turn it off with **Find lyrics online** in the menu. You can also use your own files without any connection: put `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics`.
- **Weather.** The widget sends the city you typed to [Open-Meteo](https://open-meteo.com), which provides the data under CC BY 4.0. Without a city nothing is sent.

Dancing bars listen to what the speakers play, only while they are visible. The sound is turned into bar heights at once and never saved or sent.

### Limits

- Web pages, animated GIFs and shader files do not work as wallpapers, and Rainmeter skin files cannot be opened. MOCHI's scenes, widgets and looks are its own.
- Use films up to 4K. Graphics cards cannot decode larger `mp4` films, so the processor has to: a film of 4500 x 3000 needed a whole core and 1.8 GB of memory.
- Wallpapers are made for several screens, but this has only been tested with one.
- The taskbar is changed from outside. Loading code into Explorer would allow more, such as larger icons, but it can crash Explorer, so MOCHI does not do it.
- Programs that also change the taskbar, such as TranslucentTB, can run at the same time. They change its colour, MOCHI changes its shape.
- Only a taskbar at the bottom of the main screen is shaped. The notch and widgets are on the main screen too.
- Most lyrics only say when a line starts. MOCHI estimates the timing of the words inside it.
- Panels are see-through but not blurred.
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

Two tests ask the real lyrics and weather services, so they only run on request:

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

**MOCHI 0.3**

| What | Result |
|---|---|
| Program size | 1.2 MB |
| CPU while idle or while a window covers the desktop | 0.0 to 0.4% of one core |
| CPU with a moving scene in view | 1 to 5% of one core |
| CPU with a 720p film in view | 2% of one core |
| CPU with the open notch and moving lyrics (0.2) | 11% of one core |
| Private memory, standard widgets | 46 MB |
| Private memory with a scene | 58 to 95 MB |
| Private memory with a 720p film | 159 MB |
| Private memory while the gallery is open | 130 to 165 MB |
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
