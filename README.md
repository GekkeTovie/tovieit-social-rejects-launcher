# TovieIT | Social Rejects Launcher

<p align="center">
  <img src="assets/launcher-icon-256.png" alt="TovieIT | Social Rejects Launcher Icon" width="96" />
</p>

A native **Rust + macroquad** desktop launcher with a dark and a light theme taken from the night and day palettes of [tovie.it.com](https://tovie.it.com). Install, update, and launch **StillBell**, **SocialRejectsSMP**, and **Tonebox** from a single portable Windows executable — **no PrismLauncher required**. A tray icon keeps it within reach while the window is closed.

---

## What It Launches & Updates

| Title | Category | Launch Engine | Update & Install Mechanism |
|---|---|---|---|
| **StillBell** | Game (`Minecraft 26.3` + `NeoForge 26.3.0.115`) | Direct Java 25 (`net.neoforged.fml.startup.Client`), configurable RAM (`4–16 GB`), GC presets (`G1GC`, `ZGC`, `Low Memory`), auto-configured **StillBell Dev Test Server** (`tovie.it.com:40025` in `servers.dat`) | **Dev-Code gated** differential SHA-256 sync via `tovie.it.com/launcher/api/stillbell/*` — redeeming a Discord Playtester Code unlocks private Dev Builds, auto-whitelists the tester on the VPS Combat & Professions test server, and enables built-in **Feedback → GitHub Issues** reporting |
| **SocialRejectsSMP** | SMP Server (`smp.socialrejects.xyz`, `Minecraft 26.3` + `Fabric 0.19.5`) | Direct Java 25 (`KnotClient`) with quick-play server join + live TCP Server List Ping (SLP) online counter & latency | Differential SHA-256 sync of the clean performance + Simple Voice Chat Fabric pack from `https://tovie.it.com/launcher/packs/socialrejectssmp/manifest.json` |
| **Tonebox** | Desktop App ([GekkeTovie/tonebox](https://github.com/GekkeTovie/tonebox)) | Launches `%LOCALAPPDATA%\Programs\Tonebox\Tonebox.exe` | Reads installed version from Windows Registry, checks GitHub Releases (`GekkeTovie/tonebox`), verifies `.sha256`, and **runs the official `Tonebox-Setup-<version>.exe` installer** for both fresh installs and updates |
| **Launcher Self-Updater** | Single-file Windows `.exe` | Native Windows WinHTTP (zero OpenSSL bloat) | Checks GitHub Releases (`GekkeTovie/tovieit-social-rejects-launcher`) on startup, shows parsed Markdown changelog with Yes/No prompt, verifies `.sha256`, swaps executable safely with `.bak` rollback, and restarts |

---

## Community Tab (Partner Projects)

The **Community** tab (`5`) shows projects from other people that TovieIT and SocialRejects work with. Each project stays the author's own: the launcher shows the name, the author, one line about the project and links to their repository. Nothing is re-hosted, mirrored or bundled.

| Project | Author | Install file this launcher offers |
|---|---|---|
| **Sidetone** | Dolfijn004 ([repo](https://github.com/Dolfijn004/Sidetone)) | Windows → `Sidetone-Setup-<version>.exe`, Linux → `Sidetone-<version>.AppImage`, both from the author's own GitHub release |

How it works:

- The list lives in **`assets/community.json`**. Add one object to `projects` (name, author, summary, repo, releases page, release API URL and accepted file endings per platform) and the tab shows it — no page code changes.
- The launcher reads its own OS (`std::env::consts::OS`) and asks the GitHub API for `releases/latest`. It picks the matching asset: the Windows installer on Windows, the AppImage on Linux. No version number is hard-coded.
- No matching file, a failed API call or an unknown platform shows a plain **All releases** / **Open releases page** link to `https://github.com/Dolfijn004/Sidetone/releases`, so a button is never dead.
- Next to the project cards: the SocialRejects community block with the Discord (`https://dsc.gg/tovieit`) and the TovieIT GitHub (`https://github.com/GekkeTovie`).
- An author logo is optional. Put a square PNG at `assets/community/<logo file from community.json>` and it is shown; without it the tab draws a neutral mark. See `assets/community/README.md`.

---

## News Banner (Library Page)

On top of the **Library** page a single strip scrolls slowly from right to left: an icon, a title, one line of text and a **View** button. Hovering the strip stops it so you can read and click; it starts again when the mouse leaves. At the end the row wraps and comes back in on the other side.

All content lives in **`assets/news.json`**. One object is one banner:

```json
{
  "id": "sidetone",
  "enabled": true,
  "icon": "sidetone-logo.png",
  "accent": "#7c6cf0",
  "link": "https://github.com/Dolfijn004/Sidetone",
  "title": { "en": "Sidetone is now in the launcher", "nl": "Sidetone staat nu in de launcher" },
  "text":  { "en": "Dolfijn004's audio mixer.", "nl": "De audiomixer van Dolfijn004." }
}
```

- **Adding a banner**: add one object to `banners` and rebuild, or drop a new `assets/news.json` next to the exe (or in `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\assets\`) for an installed launcher.
- **Turning one off**: set `"enabled": false`. A banner without a link or without a title is skipped too.
- **Languages**: `title` and `text` hold one text per language code. A code that is missing shows the English text, so a half-translated banner still works. No Rust change is needed for a new banner.
- **Icon**: a PNG in `assets/news/` or `assets/community/`; `accent` is a `#rgb`, `#rrggbb` or `#rrggbbaa` colour used for the dot and the View button.
- **Long texts** are cut with `…`: the title at 280 px, the text at 330 px.

A test in `src/news.rs` fails the build when a banner has no title or text in English or Dutch, when two banners share an id, or when a link is not an `http(s)` URL.

---

## Languages (English & Nederlands)

The launcher UI comes in **English** and **Dutch**. Pick one in **Settings → Taal / Language**, with **System language** as the default: a Dutch Windows shows Dutch, every other or an unreadable system language shows English.

The choice is saved in the normal config file (`%LOCALAPPDATA%\TovieITSocialRejectsLauncher\library.json`, field `"language"`: `"system"`, `"en"` or `"nl"`), so it survives a restart. No other file is written.

How it works:

- Each language is one file: **`assets/i18n/en.json`** and **`assets/i18n/nl.json`**. A file holds `code`, `name` (the language as it calls itself) and a `strings` block of flat `snake_case` keys.
- **`build.rs`** collects every `assets/i18n/*.json` into `LANGUAGE_FILES`, so the app, the Settings chips and the tests all follow the folder.
- **`src/i18n.rs`** is the runtime: `t("key")` for plain text, `tf("key", &[&args])` for texts with `{}` placeholders, `set_language`, `resolve` (saved setting → language) and `system_language` (`GetUserDefaultUILanguage` on Windows, `LC_ALL`/`LANG` elsewhere). A key that is missing in the chosen language shows the English text; an unknown or unreadable language falls back to English.
- Tests in `src/i18n.rs` fail the build when a language misses a key or has an empty text. A narrow check fails when `src/ui.rs` passes a literal string to `fonts.draw` or `fonts.draw_mono`; text through other helpers is not checked.

**Adding a third language** needs no Rust change:

1. Copy `assets/i18n/en.json` to `assets/i18n/de.json` and set `"code": "de"`, `"name": "Deutsch"`.
2. Translate the values in `strings` (keep the keys exactly as they are).
3. Run `cargo build`: the file is picked up, the language appears in Settings, and `cargo test` checks that it is complete.
4. Optional: map the system language id to the new code in `system_locale_code()` in `src/i18n.rs` so "System language" can pick it automatically.

---

## Themes (Dark, Light & System)

The launcher comes in **Dark** (the default), **Light**, or **Follow system** to use the Windows light/dark preference. Pick one in **Settings → Appearance**. The choice is saved in the normal config file (`%LOCALAPPDATA%\TovieITSocialRejectsLauncher\library.json`, field `"theme"`: `"dark"`, `"light"` or `"system"`) and survives a restart. A config written before this setting existed opens dark; no other file is written.

How it works:

- **`src/theme.rs`** holds every colour as a role token in one `Palette` struct: surfaces, borders, typography, accents, states and artwork stops. `DARK` and `LIGHT` sit next to each other and every screen, modal, title bar, DWM frame and procedural artwork reads `palette::active().<role>`, so one switch changes the whole UI.
- The **light palette** starts from the day tokens of tovie.it.com, with accent and state colours darkened so body text reaches 4.5:1 and control borders reach 3:1 (WCAG 2.1 AA) on every surface. Tests in `src/theme.rs` measure every pair; `cargo test theme::tests::print_contrast_report -- --nocapture` prints the table and `docs/theme-audit.md` records it.
- **`resolve_theme`** maps `dark`, `light` or `system` to the active palette; `system` reads `AppsUseLightTheme` on Windows (and `GTK_THEME` / `COLOR_SCHEME` on Linux) at startup and when selected.
- **Preview flag:** `--theme dark|light|system` forces a theme for screenshots without saving it, e.g. `--preview-settings --theme light --screenshot shots/theme/light-settings-en.png`. Screenshot evidence for both themes is in `shots/theme/` and the full audit in `docs/theme-audit.md`.
- **Publication package:** `docs/opensource-publication.md` holds the description, screenshots and site proposal for the Open-source work section of tovie.it.com.

---

## Quick Start (For Players & Friends)

1. Download **`tovieit-social-rejects-launcher.exe`** from the [Releases page](https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/latest) (you can optionally verify its checksum with `tovieit-social-rejects-launcher.exe.sha256`).
2. Double-click it — on first launch it **automatically installs itself** into `%LOCALAPPDATA%\Programs\TovieITLauncher\`, embeds its custom multi-resolution icon, adds **TovieIT Social Rejects Launcher** to your **Windows Start Menu**, registers in **Settings → Apps** (no admin rights needed), and relaunches from `Programs`. *(Pass `--no-self-install` if you prefer pure portable mode.)*
3. Click the **Account** card in the bottom-left sidebar and sign in with **Microsoft Device-Code Login** (or use **Offline Dev** mode for solo testing).
4. Pick any of the 3 titles and click **Install / Play**:
   - **StillBell (Dev Playtest)**: Click **Dev Code**, paste your Discord Playtester Code (`STILLBELL-XXXX-XXXX`), and click **Verify & Unlock**. Your Minecraft account is automatically whitelisted on the **StillBell Dev Test Server** (`tovie.it.com:40025`, pre-loaded with the Combat Arena & Professions Testhal world) and added to Minecraft's Multiplayer server list (`servers.dat`). Use the **Feedback** button on StillBell's card anytime to open a tracked GitHub Issue with optional sanitized logs.
   - **SocialRejectsSMP**: On first install, the launcher automatically downloads **Adoptium Temurin Java 25 JRE**, official **Minecraft 26.3** libraries & assets, **Fabric 0.19.5**, and all verified pack files into `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\`.
   - **Tonebox**: Downloads the latest verified `Tonebox-Setup-<version>.exe` from GitHub and opens Tonebox's own Setup window so you get Start Menu/Desktop shortcuts and Settings → Apps registration.

---

## Key Features

- **StillBell Dev Build Codes & Auto-Whitelist**: StillBell Dev Builds are served privately behind Discord Playtester Codes (`X-Dev-Code`). Redeeming a code unlocks delta downloads, automatically whitelists the player's Microsoft Minecraft username on the VPS Combat & Professions test server, and upserts `servers.dat` via a pure-Rust NBT writer.
- **Built-in Playtester Feedback Loop**: Testers click **Feedback** right inside the launcher to file categorized GitHub Issues (`Combat`, `Professions`, `Bug / Crash`, `Visual`, `Balance`) with sanitized logs & build metadata — routed securely through the VPS API so zero GitHub tokens ever touch the client binary.
- **Zero-Prism Standalone Bootstrap**: Works out of the box on a clean Windows PC without installing Java, PrismLauncher, or NeoForge/Fabric manually.
- **Content-Addressed Delta Modpack Updates**: When a single mod updates in StillBell or SocialRejectsSMP, players only download that single changed JAR instead of re-downloading hundreds of megabytes.
- **Official Tonebox Setup Integration**: Always runs the real Tonebox Setup executable when installing or updating Tonebox, then automatically detects the updated version from Windows Registry.
- **Live Console & Crash Doctor**: Streams live Minecraft stdout/stderr inside the launcher (`L` shortcut) with automatic diagnosis for OOM, GPU/shader issues, Java 25 mismatches, and corrupt mod configs.
- **Optional PrismLauncher Read-Only Auto-Sync**: Developers who also keep a local PrismLauncher profile can optionally import or live-sync Prism profiles without the launcher ever writing to Prism's folder.
- **Community Tab for Partner Projects**: A dedicated **Community** tab lists projects from people TovieIT works with — starting with **Sidetone by Dolfijn004** — with the correct official install file per OS, fetched from the author's GitHub release, plus the SocialRejects Discord and GitHub.
- **Own Window Buttons**: on Windows the launcher draws its own bar in the app style (icon and name left, minimize / maximize / close right), with orange hover and a red close button. The native caption is hidden inside the normal overlapped window frame, so the window stays a normal desktop window (no popup, borderless or fullscreen mode) while drag to move, double click to maximize or restore, edge resize, Snap, the system menu and minimize / maximize / close stay with the OS.
- **Dark, Light & System Themes**: every colour is a role token with a dark and a light value; pick Dark, Light or Follow system in Settings → Appearance and the saved preference survives a restart. The light palette follows tovie.it.com's day palette and is checked against WCAG AA contrast in tests and screenshots.
- **Tray Icon & Clean Shutdown**: a notification-area icon appears while the launcher runs. Left click brings the window back; right click offers **Open launcher** and **Quit** in the launcher language. Closing the window or quitting saves the window placement, stops background threads, removes the tray icon and releases the single-instance lock instead of a hard exit.
- **Translated Update Dialog & Readable Report Preview**: the update dialog and its package hints follow the launcher language, the preview update shows a newer version instead of a downgrade, and the problem report form shows a readable preview with Markdown cleaned up on screen while the issue sent to GitHub keeps its Markdown and non-ASCII text.
- **Keyboard Navigation & Polish**: Arrow keys to browse, `Enter` to launch, `1–7` to switch tabs, `/` to search, `L` for console, `U` to refresh updates, `Ctrl+V` paste in inputs, and embedded multi-resolution Windows icon (`16/32/48/64/256px`).

---

## Runtime Data Locations (Windows)

| Purpose | Path |
|---|---|
| Installed app & custom icon | `%LOCALAPPDATA%\Programs\TovieITLauncher\` (`TovieIT-Social-Rejects-Launcher.exe`, `launcher.ico`) |
| Windows Start Menu shortcut | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\TovieIT Social Rejects Launcher.lnk` |
| Launcher data root | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\` |
| Library & settings | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\library.json` |
| Cached auth account *(never commit)* | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\account.json` |
| Standalone Java 25 + MC 26.3 runtime | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\runtime\` |
| Standalone instances (StillBell, SocialRejectsSMP) | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\instances\` |
| Staged self-updates & Tonebox installers | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\updates\` |

---

## Linux (Ubuntu, Debian, Arch)

The launcher builds and runs on Linux too. It keeps everything inside the XDG folders, so nothing is written to a Windows-style path.

| Purpose | Path |
|---|---|
| Binary | `~/.local/bin/tovieit-social-rejects-launcher` |
| Menu entry | `~/.local/share/applications/tovieit-social-rejects-launcher.desktop` |
| Icon | `~/.local/share/icons/hicolor/256x256/apps/tovieit-social-rejects-launcher.png` |
| Launcher data, runtime, instances | `${XDG_DATA_HOME:-~/.local/share}/TovieITSocialRejectsLauncher/` |
| Library & settings | `${XDG_CONFIG_HOME:-~/.config}/TovieITSocialRejectsLauncher/library.json` |
| Cache | `${XDG_CACHE_HOME:-~/.cache}/TovieITSocialRejectsLauncher/` |

### Install

```sh
# user install, no root: ~/.local/bin + menu entry + assets
./tovieit-social-rejects-launcher --install-linux
./tovieit-social-rejects-launcher --uninstall-linux   # keeps game files

# from a release tarball (same result, plus a PATH hint)
tar -xzf tovieit-social-rejects-launcher-*-linux-x86_64.tar.gz
cd tovieit-social-rejects-launcher-*-linux-x86_64 && ./install.sh

# system wide, with root
sudo PREFIX=/usr/local ./install.sh
```

Packaging lives in `packaging/linux/`:

| File | What it makes |
|---|---|
| `build-tarball.sh` | `dist/tovieit-social-rejects-launcher-<version>-linux-x86_64.tar.gz` (binary + assets + `install.sh`) |
| `build-deb.sh` | `dist/tovieit-social-rejects-launcher_<version>_amd64.deb` (`dpkg-deb`, installs to `/usr/bin`) |
| `PKGBUILD` | Arch package (`makepkg -si`) |

### Check the machine first

```sh
./tovieit-social-rejects-launcher --linux-check
```

Prints the distro from `/etc/os-release`, the folders above, and whether `libGL`, `libX11`, `libXi`, `libasound`, `libdl`, `libpthread`, `xdg-open`/`gio` and a graphics session are present. Exit code `0` means it can run.

### Build dependencies

| Distro | Packages |
|---|---|
| Ubuntu 24.04 | `build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev` |
| Debian 12 | `build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev` |
| Arch / CachyOS / EndeavourOS / Omarchy | `base-devel pkgconf libx11 libxi mesa alsa-lib` |

Runtime, for all three: `mesa`/`libgl1`, `libx11`, `libxi`, `libxkbcommon`/`libxkbcommon0` (miniquad's X11 backend needs it), `alsa-lib`/`libasound2`, `xdg-utils`, and a font (`fonts-dejavu-core`/`ttf-dejavu`). Add `xvfb` + `xauth` only when you run the launcher headless.

Rust 1.100 or newer (rustup stable is enough; the crates use no nightly features).

### Building and running in containers

```sh
packaging/linux/container-check.sh ubuntu   # also: debian, arch
```

Builds, runs `cargo test`, runs `--linux-check`, opens the window under `Xvfb` with `LIBGL_ALWAYS_SOFTWARE=1` and writes `out/news-nl-<distro>.png`, then installs into a clean `$HOME` with `install.sh`.

---

## Publishing Updates (For Maintainers)

### 1. Publish a StillBell or SocialRejectsSMP Modpack Update (VPS)
Uses `tools/Publish-Pack.ps1` with the pack specs in `tools/packs/` to hash your local Prism instance (read-only), upload only new/changed SHA-256 blobs over SSH, and atomically update `manifest.json` on `tovie.it.com/launcher/`:

```powershell
# StillBell private Dev Build update (automatically uploads to private Dev-Code store)
powershell -ExecutionPolicy Bypass -File .\tools\Publish-Pack.ps1 `
  -Pack stillbell `
  -Version 0.1.1 `
  -Changelog "## StillBell 0.1.1`n- Updated Core & combat balance" `
  -VerifyDevCode "STILLBELL-XXXX-XXXX"

# SocialRejectsSMP update (uses explicit allowlist so dev/personal mods are never included)
powershell -ExecutionPolicy Bypass -File .\tools\Publish-Pack.ps1 `
  -Pack socialrejectssmp `
  -Version 0.1.1 `
  -Changelog "## SocialRejectsSMP 0.1.1`n- Updated Fabric QoL & Voice Chat mods"
```

Add `-DryRun` first to preview matched files and total size without uploading.

### 2. Publish a New Launcher Release (GitHub Actions)
1. Bump `version` in `Cargo.toml` (e.g. `0.6.21` → `0.6.22`).
2. Commit, tag, and push:
   ```powershell
   git tag v0.6.22
   git push origin main --tags
   ```
3. `.github/workflows/release.yml` automatically runs `cargo test`, builds the release binary on `windows-latest`, generates the `.sha256` file, and publishes the GitHub Release. Existing launchers automatically notify users on next startup.

---

## Building & Testing Locally

Requires [Rust](https://rustup.rs) with the Windows MSVC toolchain:

```powershell
# Run all unit tests (SHA-256, manifest security, SemVer, GitHub asset picker, Prism sync)
cargo test

# Build release executable (embedded icon, PE version metadata, no console window)
cargo build --release
# Output: target\release\tovieit-social-rejects-launcher.exe

# Automated verification helpers (debug build)
.\target\debug\tovieit-social-rejects-launcher.exe --self-test shots\selftest.json
.\target\debug\tovieit-social-rejects-launcher.exe --screenshot shots\now.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-update --screenshot shots\update-modal.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-devcode --screenshot shots\devcode-modal.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-feedback --screenshot shots\feedback-modal.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-patchnotes --screenshot shots\patchnotes-modal.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-community --screenshot shots\community.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-settings --screenshot shots\settings.png

# Same page in both languages (--lang forces the language for that run)
.\target\debug\tovieit-social-rejects-launcher.exe --preview-community --lang en --screenshot shots\community-en.png
.\target\debug\tovieit-social-rejects-launcher.exe --preview-community --lang nl --screenshot shots\community-nl.png
.\target\debug\tovieit-social-rejects-launcher.exe --dry-run-launch stillbell
.\target\debug\tovieit-social-rejects-launcher.exe --dry-run-launch socialrejectssmp

# Compare an installed pack with the published one; add --repair to download what differs
.\target\debug\tovieit-social-rejects-launcher.exe --verify-pack stillbell
.\target\debug\tovieit-social-rejects-launcher.exe --verify-pack stillbell --repair
```

---

## Architecture Overview

- `src/main.rs` — Entrypoint, CLI flags, multi-res window icon (`16/32/64px` RGBA), Win32 foreground/background focus handling.
- `src/pack_updater.rs` — Pure-Rust FIPS 180-4 SHA-256, WinHTTP client, Adoptium Java 25 + Mojang MC 26.3 + NeoForge/Fabric bootstrapper, VPS differential pack sync, and Tonebox Windows Registry + GitHub Setup runner.
- `src/updater.rs` — GitHub Releases launcher self-updater with SemVer comparison, `.sha256` verification, changelog parser, and `.bak`-backed swap script.
- `src/mc_engine.rs` — Direct Minecraft 26.3 launcher (NeoForge & Fabric), GC JVM presets, live console streaming, Crash Doctor, and optional read-only Prism auto-sync.
- `src/mc_auth.rs` — Microsoft OAuth2 Device-Code sign-in, token refresh, one-time Prism account import, and Offline Dev mode.
- `src/mc_ping.rs` — Native TCP Minecraft Server List Ping (SLP) for `smp.socialrejects.xyz`.
- `src/ui.rs`, `src/theme.rs`, `src/artwork.rs`, `src/model.rs` — `tovie.it.com` dark/light theme UI, GPU rounded primitives, embedded StillBell & Tonebox artwork, and persistent library state.
- `src/tray.rs`, `src/window.rs`, `src/report.rs` — notification-area icon and clean shutdown, native window placement and theme frame, and the privacy-filtered report form and preview. `src/mc_engine.rs`, `src/pack_updater.rs`, `src/mc_ping.rs` and `src/mc_auth.rs` cover launching, pack sync, server ping and Microsoft sign-in.
- `src/community.rs`, `assets/community.json` — Community tab data (partner projects), OS detection, GitHub release lookup and per-platform install file picker with a releases-page fallback.
- `src/i18n.rs`, `assets/i18n/*.json` — Language runtime (`t`, `tf`, `set_language`, `resolve`, `system_language`) and one JSON text file per language; `build.rs` lists them in `LANGUAGE_FILES`.
- `src/news.rs`, `assets/news.json` — Library news strip: banners with a title and text per language, accent colour, icon and link; loads a file from disk when present.
- `assets/community/sidetone-logo.png` — The official Sidetone app icon from Dolfijn004's repository, shown on the Community card and in the news strip.
- `build.rs` — Zero-dependency PE resource generator embedding `assets/launcher.ico` (`16/32/48/64/256px`), version info, and PerMonitorV2 DPI manifest.

---

## License

Licensed under the [MIT License](LICENSE).
