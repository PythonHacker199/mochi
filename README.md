# MOCHI

Make your desktop feel like yours.

MOCHI is a small desktop companion for Windows 11, written in Rust. It adds a **notch** with music and moving lyrics, **widgets** on your normal desktop, and gives the **real Windows taskbar** another shape. There is no second dock and no second desktop.

![MOCHI on the desktop](docs/images/desktop-cloud-light.png)

## Start, use, quit

**[Download MOCHI for Windows 11](https://github.com/PythonHacker199/mochi/releases/latest)**

Open `MOCHI.exe`. There is no installer and no account. Everything is in the **small cloud near the clock**. Windows puts it among the hidden icons at first: click the arrow (^), then the cloud. **Quit MOCHI** is at the bottom of its menu.

Windows may warn that it does not know the app, because the file has no paid signature yet.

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

![Widgets in the four themes](docs/images/widgets.png)

Clock, time and date, calendar, system, battery, music, focus timer and Mochi. They lie on the desktop behind your windows and stay visible after Windows+D. Drag them anywhere; they line up with each other. Right-click one to remove it. The menu also has three sizes, **Lock in place** and **Tidy up**.

### Lyrics and privacy

Looking up lyrics is off until you click **Show lyrics**. From then on, MOCHI sends the title and artist of each song you play to [lrclib.net](https://lrclib.net), a free lyrics library. Nothing else is sent. Turn it off with **Find lyrics online** in the menu. You can also use your own files without any connection: put `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics`.

### Limits

- The taskbar is changed from outside. Loading code into Explorer would allow more, such as larger icons, but it can crash Explorer, so MOCHI does not do it.
- Programs that also change the taskbar, such as TranslucentTB, can run at the same time. They change its colour, MOCHI changes its shape.
- Only a taskbar at the bottom of the main screen is shaped. The notch and widgets are on the main screen too.
- Most lyrics only say when a line starts. MOCHI estimates the timing of the words inside it.
- Panels are see-through but not blurred.
- Screen readers can read the menus, but not yet the notch and widgets.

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

## Run the gallery

The gallery shows every colour and control of the design system.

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

To draw the notch, widgets, taskbar panels and icons into PNG files without touching your desktop:

```powershell
cargo run -p mochi-desktop -- --preview review
```

One test asks the real lyrics library, so it only runs on request:

```powershell
cargo test -p mochi-desktop -- --ignored
```

To see every page of the gallery in every theme as PNG:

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

**MOCHI Desktop**

| What | Result |
|---|---|
| Program size | 0.9 MB |
| CPU while idle | 0.0 to 0.2% of one core |
| CPU with the open notch and moving lyrics | 11% of one core |
| Private memory | 58 MB |
| Start to visible notch | 0.7 to 0.8 s |

**Gallery**

| What | Result |
|---|---|
| Program size | 424 KB |
| CPU while idle | 0 ms in 10 s |
| Private memory after start | 49 MB |
| Private memory in heavy use | Peaked at 75 MB, then fell to 60 MB |
| Start to visible window | About 0.2 to 0.3 s; 0.8 to 2.4 s on the first run after a build |

## Documentation

[MOCHI Design](docs/DESIGN_SYSTEM.md)
