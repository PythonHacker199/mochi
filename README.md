# MOCHI

Make your desktop feel like yours.

MOCHI is a lightweight desktop companion for Windows 11, written in Rust. **Status: the design system is built. The desktop features (bar, dock, wallpaper, widgets, monitoring) are not.**

![MOCHI Gallery](docs/images/cloud-light-welcome.png)

## Run the gallery

Needs Rust 1.90 or newer and the Visual Studio C++ build tools.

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

To see every page in every theme as PNG:

```powershell
cargo run --release -p mochi-gallery -- --export-pages review
```

If the project lives in a synced folder such as OneDrive, keep build output out of it. Create `.cargo/config.toml` (git ignores it) with a path on your machine:

```toml
[build]
target-dir = "C:/path/outside/onedrive/mochi"
```

## Measured

Release build of the gallery, 20 December 2026, one Windows 11 PC with Intel graphics at 125% scaling. These are for the gallery only, not the finished product.

| What | Result |
|---|---|
| Program size | 424 KB |
| CPU while idle | 0 ms in 10 s |
| Private memory after start | 49 MB |
| Private memory in heavy use | Peaked at 75 MB, then fell to 60 MB |
| Start to visible window | About 0.2 to 0.3 s; 0.8 to 2.4 s on the first run after a build |

## Documentation

[MOCHI Design](docs/DESIGN_SYSTEM.md)
