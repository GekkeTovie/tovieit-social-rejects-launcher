# TovieIT | Social Rejects Launcher

<p align="center">
  <img src="assets/launcher-icon-256.png" alt="TovieIT | Social Rejects Launcher Icon" width="96" />
</p>

A native **Rust + macroquad** desktop launcher styled in the warm dark obsidian & amber-gold theme of [tovie.it.com](https://tovie.it.com). Install, update, and launch **StillBell**, **SocialRejectsSMP**, and **Tonebox** from a single portable Windows executable — **no PrismLauncher required**.

---

## What It Launches & Updates

| Title | Category | Launch Engine | Update & Install Mechanism |
|---|---|---|---|
| **StillBell** | Game (`Minecraft 26.3` + `NeoForge 26.3.0.115`) | Direct Java 25 (`net.neoforged.fml.startup.Client`), configurable RAM (`4–16 GB`), GC presets (`G1GC`, `ZGC`, `Low Memory`), Quick-Play World selection | Differential SHA-256 modpack sync from `https://tovie.it.com/launcher/packs/stillbell/manifest.json` — downloads only changed/new blobs, prunes replaced mod JARs, and preserves `saves/` & `options.txt` |
| **SocialRejectsSMP** | SMP Server (`smp.socialrejects.xyz`, `Minecraft 26.3` + `Fabric 0.19.5`) | Direct Java 25 (`KnotClient`) with quick-play server join + live TCP Server List Ping (SLP) online counter & latency | Differential SHA-256 sync of the clean performance + Simple Voice Chat Fabric pack from `https://tovie.it.com/launcher/packs/socialrejectssmp/manifest.json` |
| **Tonebox** | Desktop App ([GekkeTovie/tonebox](https://github.com/GekkeTovie/tonebox)) | Launches `%LOCALAPPDATA%\Programs\Tonebox\Tonebox.exe` | Reads installed version from Windows Registry, checks GitHub Releases (`GekkeTovie/tonebox`), verifies `.sha256`, and **runs the official `Tonebox-Setup-<version>.exe` installer** for both fresh installs and updates |
| **Launcher Self-Updater** | Single-file Windows `.exe` | Native Windows WinHTTP (zero OpenSSL bloat) | Checks GitHub Releases (`GekkeTovie/tovieit-social-rejects-launcher`) on startup, shows parsed Markdown changelog with Yes/No prompt, verifies `.sha256`, swaps executable safely with `.bak` rollback, and restarts |

---

## Quick Start (For Players & Friends)

1. Download **`tovieit-social-rejects-launcher.exe`** from the [Releases page](https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/latest) (you can optionally verify its checksum with `tovieit-social-rejects-launcher.exe.sha256`).
2. Place it anywhere (e.g. Desktop or `%LOCALAPPDATA%\Programs\TovieITLauncher\`) and double-click it — no installer or admin rights needed.
3. Click the **Account** card in the bottom-left sidebar and sign in with **Microsoft Device-Code Login** (or use **Offline Dev** mode for solo testing).
4. Pick any of the 3 titles and click **Install / Play**:
   - **StillBell** & **SocialRejectsSMP**: On first install, the launcher automatically downloads **Adoptium Temurin Java 25 JRE**, official **Minecraft 26.3** libraries & assets, **NeoForge 26.3.0.115** / **Fabric 0.19.5**, and all verified pack files into `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\`.
   - **Tonebox**: Downloads the latest verified `Tonebox-Setup-<version>.exe` from GitHub and opens Tonebox's own Setup window so you get Start Menu/Desktop shortcuts and Settings → Apps registration.

---

## Key Features

- **Zero-Prism Standalone Bootstrap**: Works out of the box on a clean Windows PC without installing Java, PrismLauncher, or NeoForge/Fabric manually.
- **Content-Addressed Delta Modpack Updates**: When a single mod updates in StillBell or SocialRejectsSMP, players only download that single changed JAR instead of re-downloading hundreds of megabytes.
- **Official Tonebox Setup Integration**: Always runs the real Tonebox Setup executable when installing or updating Tonebox, then automatically detects the updated version from Windows Registry.
- **Live Console & Crash Doctor**: Streams live Minecraft stdout/stderr inside the launcher (`L` shortcut) with automatic diagnosis for OOM, GPU/shader issues, Java 25 mismatches, and corrupt mod configs.
- **Optional PrismLauncher Read-Only Auto-Sync**: Developers who also keep a local PrismLauncher profile can optionally import or live-sync Prism profiles without the launcher ever writing to Prism's folder.
- **Keyboard Navigation & Polish**: Arrow keys to browse, `Enter` to launch, `1–6` to switch tabs, `/` to search, `L` for console, `U` to refresh updates, `Ctrl+V` paste in inputs, and embedded multi-resolution Windows icon (`16/32/48/64/256px`).

---

## Runtime Data Locations (Windows)

| Purpose | Path |
|---|---|
| Launcher root | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\` |
| Library & settings | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\library.json` |
| Cached auth account *(never commit)* | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\account.json` |
| Standalone Java 25 + MC 26.3 runtime | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\runtime\` |
| Standalone instances (StillBell, SocialRejectsSMP) | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\instances\` |
| Staged self-updates & Tonebox installers | `%LOCALAPPDATA%\TovieITSocialRejectsLauncher\updates\` |

---

## Publishing Updates (For Maintainers)

### 1. Publish a StillBell or SocialRejectsSMP Modpack Update (VPS)
Uses `tools/Publish-Pack.ps1` with the pack specs in `tools/packs/` to hash your local Prism instance (read-only), upload only new/changed SHA-256 blobs over SSH, and atomically update `manifest.json` on `tovie.it.com/launcher/`:

```powershell
# StillBell update
powershell -ExecutionPolicy Bypass -File .\tools\Publish-Pack.ps1 `
  -Pack stillbell `
  -Version 0.1.1 `
  -Changelog "## StillBell 0.1.1`n- Updated Core & combat balance"

# SocialRejectsSMP update (uses explicit allowlist so dev/personal mods are never included)
powershell -ExecutionPolicy Bypass -File .\tools\Publish-Pack.ps1 `
  -Pack socialrejectssmp `
  -Version 0.1.1 `
  -Changelog "## SocialRejectsSMP 0.1.1`n- Updated Fabric QoL & Voice Chat mods"
```

Add `-DryRun` first to preview matched files and total size without uploading.

### 2. Publish a New Launcher Release (GitHub Actions)
1. Bump `version` in `Cargo.toml` (e.g. `0.4.1` → `0.5.0`).
2. Commit, tag, and push:
   ```powershell
   git tag v0.5.0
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
.\target\debug\tovieit-social-rejects-launcher.exe --dry-run-launch stillbell
.\target\debug\tovieit-social-rejects-launcher.exe --dry-run-launch socialrejectssmp
```

---

## Architecture Overview

- `src/main.rs` — Entrypoint, CLI flags, multi-res window icon (`16/32/64px` RGBA), Win32 foreground/background focus handling.
- `src/pack_updater.rs` — Pure-Rust FIPS 180-4 SHA-256, WinHTTP client, Adoptium Java 25 + Mojang MC 26.3 + NeoForge/Fabric bootstrapper, VPS differential pack sync, and Tonebox Windows Registry + GitHub Setup runner.
- `src/updater.rs` — GitHub Releases launcher self-updater with SemVer comparison, `.sha256` verification, changelog parser, and `.bak`-backed swap script.
- `src/mc_engine.rs` — Direct Minecraft 26.3 launcher (NeoForge & Fabric), GC JVM presets, live console streaming, Crash Doctor, and optional read-only Prism auto-sync.
- `src/mc_auth.rs` — Microsoft OAuth2 Device-Code sign-in, token refresh, one-time Prism account import, and Offline Dev mode.
- `src/mc_ping.rs` — Native TCP Minecraft Server List Ping (SLP) for `smp.socialrejects.xyz`.
- `src/ui.rs`, `src/theme.rs`, `src/artwork.rs`, `src/model.rs` — `tovie.it.com` night-theme UI, GPU rounded primitives, embedded StillBell & Tonebox artwork, and persistent library state.
- `build.rs` — Zero-dependency PE resource generator embedding `assets/launcher.ico` (`16/32/48/64/256px`), version info, and PerMonitorV2 DPI manifest.

---

## License

Licensed under the [MIT License](LICENSE).
