# TovieIT | Social Rejects Launcher

Native Rust + `macroquad` desktop launcher styled in the warm dark obsidian & amber-gold theme of [tovie.it.com](https://tovie.it.com), built to install, update, and launch **StillBell**, **SocialRejectsSMP**, and **Tonebox** from one unified hub — with zero PrismLauncher requirement.

## Supported Titles & Update Mechanics

| Title | Type | Launch Engine | Update Source |
|---|---|---|---|
| **StillBell** | Minecraft 26.3 + NeoForge 26.3.0.115 | Direct Java 25 (`net.neoforged.fml.startup.Client`), auto-bootstraps Java 25 + MC 26.3 + NeoForge | Differential SHA-256 modpack sync from `https://tovie.it.com/launcher/packs/stillbell/manifest.json` |
| **SocialRejectsSMP** | Minecraft 26.3 + Fabric 0.19.5 (`smp.socialrejects.xyz`) | Direct Java 25 (`KnotClient`) + quick-play join + live TCP SLP ping | Differential SHA-256 clean Fabric pack sync from `https://tovie.it.com/launcher/packs/socialrejectssmp/manifest.json` |
| **Tonebox** | Desktop Music Player (Spotify + Spicetify) | Launches `%LOCALAPPDATA%\Programs\Tonebox\Tonebox.exe` | GitHub Releases (`GekkeTovie/tonebox`) — verifies `.sha256` and runs the official **Tonebox Setup** installer |
| **Launcher itself** | Single-file Windows `.exe` | Native WinHTTP self-updater | GitHub Releases (`GekkeTovie/tovieit-social-rejects-launcher`) with changelog prompt, `.sha256` verification, `.bak` rollback, and automatic restart |

## Key Capabilities
- **Zero-Prism Standalone Install for Friends**: Automatically downloads Adoptium Temurin Java 25 JRE, official Minecraft 26.3 libraries & assets, Fabric 0.19.5 or NeoForge 26.3.0.115, and differential modpack updates.
- **Official Tonebox Setup Integration**: Detecting Tonebox via Windows Registry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tonebox`), installing or updating Tonebox downloads `Tonebox-Setup-<version>.exe`, verifies SHA-256, and launches the interactive Tonebox Setup window.
- **Built-in Microsoft Auth & Offline Dev Mode**: Microsoft OAuth2 Device-Code login, automatic token refresh, optional one-time read-only Prism account import, and Offline Dev mode.
- **Live Console & Crash Doctor**: Streams live stdout/stderr inside the launcher with automated crash diagnosis (OOM, GPU/shader, Java 25, corrupt config).
- **One-Command VPS Pack Publishing**: Run `tools\Publish-Pack.ps1 -Pack stillbell|socialrejectssmp -Version <ver> -Changelog "..."` to upload only changed SHA-256 blobs and update `manifest.json` atomically.

## Build from Source (Windows)

```powershell
cargo test
cargo build --release
```

Output: `target\release\tovieit-social-rejects-launcher.exe` (all artwork & icon embedded).

## License

Licensed under the [MIT License](LICENSE).
