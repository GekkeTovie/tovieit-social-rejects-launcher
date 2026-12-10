#!/bin/sh
# Installs the launcher for the current user. No root rights needed.
#   ./install.sh                     -> ~/.local/bin + menu entry + assets
#   PREFIX=/usr/local ./install.sh   (with root) -> system wide
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bin_name="tovieit-social-rejects-launcher"

if [ "${PREFIX:-}" = "" ]; then
    bin_dir="$HOME/.local/bin"
    data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
else
    bin_dir="$PREFIX/bin"
    data_dir="$PREFIX/share"
fi
app_dir="$data_dir/TovieITSocialRejectsLauncher"
desktop_dir="$data_dir/applications"
icon_dir="$data_dir/icons/hicolor/256x256/apps"

mkdir -p "$bin_dir" "$app_dir/assets/community" "$app_dir/community" "$desktop_dir" "$icon_dir"
install -m 755 "$here/$bin_name" "$bin_dir/$bin_name"

# Assets the launcher reads from disk: news banners and partner logos.
cp "$here/assets/news.json" "$app_dir/assets/news.json"
cp "$here/assets/community/sidetone-logo.png" "$app_dir/assets/community/sidetone-logo.png"
cp "$here/assets/community/sidetone-logo.png" "$app_dir/community/sidetone-logo.png"
cp "$here/assets/launcher-icon-256.png" "$icon_dir/$bin_name.png"

cat > "$desktop_dir/$bin_name.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=TovieIT | Social Rejects Launcher
Comment=Launch and update StillBell, SocialRejectsSMP and Tonebox
Exec="$bin_dir/$bin_name"
Icon=$icon_dir/$bin_name.png
Terminal=false
Categories=Game;Utility;
StartupWMClass=TovieIT
EOF
chmod 644 "$desktop_dir/$bin_name.desktop"

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$desktop_dir" || true

echo "Installed: $bin_dir/$bin_name"
echo "Menu entry: $desktop_dir/$bin_name.desktop"
echo "Check it:  $bin_dir/$bin_name --linux-check"
case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *) echo "Note: $bin_dir is not in PATH. Add it to your shell profile." ;;
esac
