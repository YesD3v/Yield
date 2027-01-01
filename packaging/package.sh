#!/bin/bash
# SPDX-FileCopyrightText: 2026 YesD3v
# SPDX-License-Identifier: LicenseRef-Yield-1.0
# Makes Yield.AppImage, yield.deb and yield.pkg.tar.zst (for Arch): package.sh <the built program> <folder for them> <the AppImage runtime>
# Needs: imagemagick, librsvg or rsvg for the icons (they're drawn from the mark), squashfs-tools, fakeroot, dpkg, zstd.
set -euo pipefail
exe=$(realpath "$1"); out=$(realpath -m "$2"); runtime=$(realpath "$3")
here=$(cd "$(dirname "$0")" && pwd); root=$(dirname "$here")
version=${YIELD_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# What both have in common: usr/.
tree="$work/tree"
install -Dm755 "$exe" "$tree/usr/bin/yield"
strip --strip-unneeded "$tree/usr/bin/yield"
install -Dm644 "$here/yield.desktop" "$tree/usr/share/applications/yield.desktop"
desktop-file-validate "$tree/usr/share/applications/yield.desktop"
icons="$tree/usr/share/icons/hicolor"
python3 -I "$here/icon.py" "$root/assets/yield.svg" "$work/icon.svg"
install -Dm644 "$work/icon.svg" "$icons/scalable/apps/yield.svg"
for n in 32 48 64 128 256 512; do
  mkdir -p "$icons/${n}x$n/apps"
  rsvg-convert -w $n -h $n "$work/icon.svg" -o "$icons/${n}x$n/apps/yield.png"
done
for f in LICENSE NOTICE.md; do install -Dm644 "$root/$f" "$tree/usr/share/doc/yield/$f"; done
install -Dm644 "$root/THIRD-PARTY-NOTICES-LINUX.txt" "$tree/usr/share/doc/yield/THIRD-PARTY-NOTICES.txt"

# ---- the .deb
deb="$work/deb"; cp -r "$tree" "$deb"; mkdir "$deb/DEBIAN"
cat > "$deb/usr/share/doc/yield/copyright" <<END
Yield is Copyright (C) 2026 YesD3v, under the Yield License, version 3.0: see LICENSE and NOTICE.md in this folder.
The components it's made with keep their own licenses: see THIRD-PARTY-NOTICES.txt in this folder.
END
cat > "$deb/DEBIAN/control" <<END
Package: yield
Version: $version
Section: sound
Priority: optional
Architecture: amd64
Maintainer: YesD3v <yesd3v@users.noreply.github.com>
Homepage: https://yesdev.net/yield/
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.35), libstdc++6, libgcc-s1, libfontconfig1, libfreetype6, libpulse0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libegl1 | libgl1
Recommends: xdg-desktop-portal, xdg-utils, libgl1-mesa-dri, libwayland-client0, fonts-noto-cjk
Description: All your music in one small app
 A bold, native music player: songs, playlists, lyrics that follow along,
 a miniplayer that floats over everything, and offline songs.
END
fakeroot dpkg-deb --build -Zxz "$deb" "$out/yield.deb" > /dev/null

# ---- for Arch and what's made from it: pacman -U yield.pkg.tar.zst
arch="$work/arch"; cp -r "$tree" "$arch"; mkdir -p "$arch/usr/share/licenses"; mv "$arch/usr/share/doc/yield" "$arch/usr/share/licenses/yield"; rmdir "$arch/usr/share/doc"
cat > "$arch/.PKGINFO" <<END
pkgname = yield
pkgbase = yield
pkgver = $version-1
pkgdesc = All your music in one small app
url = https://yesdev.net/yield/
builddate = $(date +%s)
packager = YesD3v <yesd3v@users.noreply.github.com>
size = $(du -sb "$arch/usr" | cut -f1)
arch = x86_64
license = LicenseRef-Yield-1.0
$(for d in 'glibc>=2.35' gcc-libs fontconfig freetype2 libpulse libx11 libxcursor libxi libxcb libxkbcommon libxkbcommon-x11 libglvnd; do echo "depend = $d"; done)
optdepend = mesa: draws with the graphics card
optdepend = xdg-desktop-portal: picks files and folders
optdepend = xdg-utils: opens links
optdepend = noto-fonts-cjk: Chinese, Japanese and Korean
END
(cd "$arch" && tar --owner=0 --group=0 --numeric-owner --sort=name -cf - .PKGINFO usr | zstd -19 -q -f -o "$out/yield.pkg.tar.zst")

# ---- the AppImage: a small program that mounts what's packed behind it
app="$work/Yield.AppDir"; cp -r "$tree" "$app"
ln -s usr/bin/yield "$app/AppRun"
cp "$here/yield.desktop" "$app/yield.desktop"
cp "$icons/256x256/apps/yield.png" "$app/yield.png"; ln -s yield.png "$app/.DirIcon"
# (Some desktops do without these. The program takes them only where the system doesn't have them, see src/linux/fell.rs.)
mkdir -p "$app/usr/lib/yield"
for l in libxkbcommon-x11.so.0 libxcb-xkb.so.1 libxkbcommon.so.0; do cp -L "/usr/lib/x86_64-linux-gnu/$l" "$app/usr/lib/yield/"; done
mksquashfs "$app" "$work/app.sqfs" -root-owned -noappend -comp zstd -Xcompression-level 19 -b 256K -quiet -no-progress
cat "$runtime" "$work/app.sqfs" > "$out/Yield.AppImage"
chmod 755 "$out/Yield.AppImage"; chmod 644 "$out/yield.pkg.tar.zst"
ls -l "$out"/yield.deb "$out"/yield.pkg.tar.zst "$out"/Yield.AppImage
