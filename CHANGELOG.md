# Changelog

All notable changes to TovieIT | Social Rejects Launcher.

## 0.6.0 — 2026-12-10

### Community tab
- New **Community** tab with partner projects, starting with **Sidetone by Dolfijn004**.
- Each project shows the right download for your system, taken from the author's own GitHub release.
- Links to the SocialRejects Discord and GitHub.

### Languages
- The launcher speaks **English and Dutch**. Pick one in Settings, or follow the system language.
- All screens, modals, toasts and the news banner are translated.

### News banner
- Scrolling news strip on the Library page, fed by `assets/news.json`.
- Banners can carry an icon, an accent colour and a link; hover pauses the scroll.
- The clip rectangle is always cleared again, so the rest of the UI keeps drawing.

### Linux
- Builds and runs on **Ubuntu 24.04, Debian 12 and Arch** (also CachyOS, EndeavourOS, Omarchy).
- Data, settings and cache follow the XDG folders (`~/.local/share`, `~/.config`, `~/.cache`).
- Links open through `xdg-open`, with `gio open` as fallback.
- Fonts are found in the distro font folders, so text renders on every distro.
- New `--linux-check` flag: prints the distro, the folders and any missing library.
- New `--install-linux` / `--uninstall-linux`: installs to `~/.local/bin` with a menu entry and icon, no root needed.
- Packages in `packaging/linux/`: `.tar.gz` with `install.sh`, `.deb`, and an Arch `PKGBUILD`.

### Window
- **Own window buttons** on Windows: the OS title bar is gone. The launcher draws its own bar with the app icon and name, plus minimize, maximize and close.
- Orange hover, red close button, rounded corners, drag to move, double click to maximize or restore.
- The buttons use the Windows messages, so minimize and close behave like the system ones.

### Fixes
- No more window flicker: frames are paced on the compositor instead of inside `SwapBuffers`.
- Prism sync keeps the file time, so it stops reporting changes on Linux.
- Manifest paths with a drive letter are rejected on every system.
- Two tests no longer depend on the Windows path layout or on the global language.

## 0.5.4 — 2026-12-09

- StillBell Patch Notes modal, automatic 5-minute update check and Update Now alerts.
