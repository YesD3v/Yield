<p align="center"><img src="docs/banner.png" alt="Yield" width="720"></p>

<p align="center">
  <a href="https://github.com/YesD3v/Yield/releases/latest/download/Yield.exe"><b>Download for Windows</b></a> ·
  <a href="https://yesd3v.github.io/yield/">Website</a> ·
  <a href="https://discord.gg/P2DFbPX3Qh">Discord</a>
</p>

[Yesify](https://github.com/YesD3v/Yesify-Desktop-App) for Windows, written again in Rust: the same look, in one file of 8 MB.

All of YouTube Music and your playlists from Spotify, Apple Music, SoundCloud and Deezer. No account, no ads, unlimited
skips. The interface is drawn with Direct2D, songs are decoded with Symphonia and played through WASAPI. No web view, no
runtime to install.

![Home in the Halftone look](docs/1.webp)

| Liquid glass | The queue |
|---|---|
| ![Home in the Liquid glass look](docs/2.webp) | ![The queue beside Home](docs/4.webp) |

## Getting it

Download `Yield.exe` and run it: there's no installer. It's for Windows 10 and 11, 64-bit. SmartScreen may warn the first
time because the exe isn't code-signed: click **More info**, then **Run anyway**. New versions come in through the app.

The first start copies your library from `%APPDATA%\Yesify`, if it's there. Yesify's own files are never changed.

## Building it

With [Rust](https://rustup.rs) and the Visual Studio build tools:

```
cargo build --release
```

- `Yield.exe --shot picture.png 1440x900 1 library` draws a screen to a picture, without a window.
- `YIELD_DATA_DIR` points it at another folder, and `YIELD_OFFSCREEN=1` opens the window far off the screen.

## Releasing

Yield updates itself from this repository's releases. Each needs a tag with its version (`v2026.12.19`, or `v2026.12.19.2` for
a second one that day), the program as `Yield.exe`, and its news under a heading that starts with "New in". The program has to
be built with the same version: `version` in Cargo.toml, or `YIELD_VERSION=2026.12.19.2 cargo build --release`.

## License

Copyright © 2026 YesD3v. All rights reserved, except for what the [Yield License 2.0](LICENSE) allows. Yield is
source-available, not Open Source:

- **Look, learn, fork and edit** it freely, in private.
- **Don't publish** Yield, a fork of it, a rebranded version or a competing product.
- **Reuse portions of its code** in public only in a free, non-competing app that isn't a music player, has all of its
  source code public, credits [YesD3v](https://github.com/YesD3v/Yield) for Yield and lists exactly what it took.
- **No paid apps, paywalls or ads** with Yield's code in them.

Earlier versions keep the licenses they came with: see [NOTICE.md](NOTICE.md).

What it's built with is credited in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
