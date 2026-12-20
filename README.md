# MOCHI

Make your desktop feel like yours.

MOCHI is a lightweight desktop companion for Windows 11, written in Rust. **Status: the menu bar, dock and music player work. Wallpapers, widgets, monitoring and the other parts are not built yet.**

![MOCHI Desktop](docs/images/desktop-cloud-light.png)

## Run it

Needs Rust 1.90 or newer and the Visual Studio C++ build tools.

```powershell
cargo run --release -p mochi-desktop
```

To close it, click Mochi at the top left and choose **Quit MOCHI**, or run:

```powershell
cargo run --release -p mochi-desktop -- --quit
```

MOCHI sits beside Windows and replaces nothing. It keeps a strip free at the top of the screen for its bar and gives it back when it closes. It does not change the Windows taskbar. If you want only the dock at the bottom, turn on "Automatically hide the taskbar" in Windows Settings.

### Menu bar

- **Mochi** opens the menu: theme, dock shape, lyrics animation, music player, quit.
- **Three round buttons** close, minimise and zoom the window in front.
- **The middle** shows the line being sung, or the song. Click it to show or hide the player.
- **The right side** shows the battery, quick settings, and the clock, which opens the Windows calendar.

### Dock

It starts with the apps pinned to your Windows taskbar and adds the ones that are open. Right-click an app for **New window**, **Keep in dock** and **Close**. Clicking an open app brings it forward, clicking again goes through its windows or minimises the only one. The dock slides away when a window needs the space; move the pointer to the bottom edge to call it back. Shapes: Cloud, Shelf, Islands, Clear.

### Music player

![Six lyrics animations](docs/images/lyrics.png)

It shows and controls whatever Windows says is playing: the Spotify app, YouTube Music in a browser, and most other players. There is no login. Lyrics move in six styles: Flow, Glow, Pop, Wave, Type and Float. Click the style name to change it, or click a line in Flow to jump there.

Keys while the player is in front: Space, left and right arrow (5 seconds), Escape.

**Lyrics and privacy.** Looking up lyrics is off until you click **Show lyrics**. From then on, MOCHI sends the title and artist of each song you play to [lrclib.net](https://lrclib.net), a free lyrics library. Nothing else is sent. You can turn it off again in the Mochi menu. You can also use your own files without any connection: put `Artist - Title.lrc` in `%APPDATA%\MOCHI\lyrics`.

### Limits

- The round buttons are in the bar. The title bars of other apps stay as they are, because changing them means loading code into those apps.
- Windows does not tell MOCHI the File and Edit menus of other apps, so the bar cannot show them.
- Most lyrics only say when a line starts. MOCHI estimates the timing of the words inside it.
- Only the main screen gets a bar and dock. Panels are see-through but not blurred.
- Windows that run as administrator cannot be controlled from the bar or dock.

Settings are in `%APPDATA%\MOCHI\desktop.toml`.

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

To draw the bar, dock and player into PNG files without touching your desktop:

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
| Program size | 0.7 MB |
| CPU while idle, or while the music is paused | 0.0% of one core |
| CPU while lyrics move | 5 to 13% of one core; Flow about 0.5% |
| Private memory | 48 MB after start, 54 to 58 MB with music |
| Start to visible dock | 0.5 to 1.2 s |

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
