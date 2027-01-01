<p align="center"><img src="docs/banner.png" alt="Yield" width="720"></p>

<p align="center">
  <a href="https://github.com/YesD3v/Yield/releases/latest/download/Yield.exe"><b>Windows</b></a> ·
  <a href="https://github.com/YesD3v/Yield/releases/latest/download/Yield.AppImage"><b>Linux (AppImage)</b></a> ·
  <a href="https://github.com/YesD3v/Yield/releases/latest/download/yield.deb"><b>Debian and Ubuntu (.deb)</b></a> ·
  <a href="https://github.com/YesD3v/Yield/releases/latest/download/yield.pkg.tar.zst"><b>Arch (.pkg.tar.zst)</b></a> ·
  <a href="https://yesdev.net/yield/">Website</a> ·
  <a href="https://discord.gg/P2DFbPX3Qh">Discord</a>
</p>

A native music player for Windows and Linux, in one file of about 12 MB.

All of YouTube Music, and your playlists from Spotify, Apple Music, YouTube Music, Amazon Music, SoundCloud and Deezer. No
account, no ads, unlimited skips. The interface is drawn with Direct2D (Skia on Linux), songs are decoded with Symphonia and played through
WASAPI (PulseAudio or PipeWire on Linux). No web view, no runtime to install.

![Home in the Halftone look](docs/1.webp)

| Liquid glass | The queue |
|---|---|
| ![Home in the Liquid glass look](docs/2.webp) | ![The queue beside Home](docs/4.webp) |

**Device Sync:** attach your PC and your phones once, and your likes, playlists and history stay the same on all of them, and your look too if you want.
Every device can also control every other one: what plays, the queue and the volume. It goes straight from device to device in your own Wi-Fi,
encrypted, without a server and without an account. Works with [Yield for Android](https://github.com/YesD3v/yield-android) and
[for iPhone](https://github.com/YesD3v/yield-ios).

Yield learns from what you play, like and skip, and all of that stays on your devices: there's no telemetry.

## Getting it

**Windows** 10 and 11, 64-bit: download `Yield.exe` and run it, there's no installer. SmartScreen may warn the first time
because the exe isn't code-signed: click **More info**, then **Run anyway**. New versions come in through the app.

**Linux**, any 64-bit distribution from 2022 on: download `Yield.AppImage`, allow it to run and open it. New versions come in
through the app too.

```
chmod +x Yield.AppImage && ./Yield.AppImage
```

**Ubuntu 22.04, Debian 12** or newer: the .deb adds Yield to your apps. For a new version, download and install it again.

```
sudo apt install ./yield.deb
```

**Arch, CachyOS, EndeavourOS, Manjaro** and others with pacman: this package brings what Yield needs with it. For a new
version, download and install it again.

```
sudo pacman -U yield.pkg.tar.zst
```

## Building it

With [Rust](https://rustup.rs) and the Visual Studio build tools:

```
cargo build --release
```

On Linux it's the same command, with these installed first: `gcc g++ pkg-config libfontconfig-dev libfreetype-dev
libgl-dev libegl-dev`. `packaging/package.sh` makes the AppImage, the .deb and the package for Arch out of the built program, and
`packaging/notices.py` writes the lists of what Yield is made with.

- `Yield.exe --shot picture.png 1440x900 1 library` draws a screen to a picture, without a window.
- `YIELD_DATA_DIR` points it at another folder, and `YIELD_OFFSCREEN=1` opens the window far off the screen.

## Releasing

Yield updates itself from this repository's releases. Each needs a tag with its version (`v2026.12.19`, or `v2026.12.19.2` for
a second one that day), the programs as `Yield.exe`, `Yield.AppImage`, `yield.deb` and `yield.pkg.tar.zst`, and its news under a heading that starts with "New in". The program has to
be built with the same version: `version` in Cargo.toml, or `YIELD_VERSION=2026.12.19.2 cargo build --release`.

## License

Copyright © 2026 YesD3v. All rights reserved. What's allowed is in the [Yield License 3.0](LICENSE). Yield is
source-available, not Open Source:

- **Look, learn, fork and edit** it freely, in private. Forks to send improvements here are welcome.
- **Don't publish** Yield, a rebranded version, a competing product made from it, or its code in another app.
- **No money**: no paid or ad-supported apps.
- Breaking the rules ends your rights at once, and all copies must be destroyed.

Earlier versions keep the licenses they came with: see [NOTICE.md](NOTICE.md).

What it's built with is credited in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) for Windows and
[THIRD-PARTY-NOTICES-LINUX.txt](THIRD-PARTY-NOTICES-LINUX.txt) for Linux.
