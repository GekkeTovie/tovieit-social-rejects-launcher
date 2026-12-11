#!/bin/sh
# Builds a Debian package from the release binary.
# Needs dpkg-deb (Debian/Ubuntu). Usage: packaging/linux/build-deb.sh
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

# VERSION holds the release number and may carry any count of numbers, so it
# comes first; Cargo.toml only holds the first three.
version="${VERSION:-$(tr -d '\r\n' < VERSION 2>/dev/null || true)}"
if [ -z "$version" ]; then
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1 | tr -d '\r')
fi
pkg=tovieit-social-rejects-launcher
stage="dist/${pkg}_${version}_amd64"

rm -rf "$stage"
mkdir -p "$stage/DEBIAN" \
    "$stage/usr/bin" \
    "$stage/usr/share/applications" \
    "$stage/usr/share/icons/hicolor/256x256/apps" \
    "$stage/usr/share/TovieITSocialRejectsLauncher/assets/community"

install -m 755 target/release/tovieit-social-rejects-launcher "$stage/usr/bin/$pkg"
install -m 644 assets/launcher-icon-256.png "$stage/usr/share/icons/hicolor/256x256/apps/$pkg.png"
install -m 644 assets/news.json "$stage/usr/share/TovieITSocialRejectsLauncher/assets/news.json"
install -m 644 assets/community/sidetone-logo.png \
    "$stage/usr/share/TovieITSocialRejectsLauncher/assets/community/sidetone-logo.png"

cat > "$stage/usr/share/applications/$pkg.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=TovieIT | Social Rejects Launcher
Comment=Launch and update StillBell, SocialRejectsSMP and Tonebox
Exec=/usr/bin/$pkg
Icon=/usr/share/icons/hicolor/256x256/apps/$pkg.png
Terminal=false
Categories=Game;Utility;
StartupWMClass=TovieIT
EOF

cat > "$stage/DEBIAN/control" <<EOF
Package: $pkg
Version: $version
Section: games
Priority: optional
Architecture: amd64
Depends: libc6, libgl1 | libgl1-mesa-glx, libx11-6, libxi6, libxkbcommon0, libasound2 | libasound2t64, xdg-utils, fonts-dejavu-core
Maintainer: TovieIT <hello@tovie.it.com>
Homepage: https://github.com/GekkeTovie/tovieit-social-rejects-launcher
Description: TovieIT | Social Rejects Launcher
 Launch and update StillBell, SocialRejectsSMP and Tonebox.
EOF

dpkg-deb --root-owner-group --build "$stage" "dist/${pkg}_${version}_amd64.deb"
sha256sum "dist/${pkg}_${version}_amd64.deb" > "dist/${pkg}_${version}_amd64.deb.sha256"
echo "built dist/${pkg}_${version}_amd64.deb"
