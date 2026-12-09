# Handoff Guide for FreeBuff — TovieIT | Social Rejects Launcher

> **Quick summary for FreeBuff:** This project is a native Rust + `macroquad` desktop launcher for **StillBell** (`Minecraft 26.3` / `NeoForge 26.3.0.115` / `Java 25`), **SocialRejectsSMP** (`smp.socialrejects.xyz` / `Fabric 0.19.5`), and TovieIT desktop apps, styled in the warm obsidian & amber-gold night theme of `https://tovie.it.com`. It already launches Minecraft directly without PrismLauncher, auto-syncs Prism profile edits, displays StillBell's real artwork & circular emblem, and now includes a complete **GitHub Releases Self-Updater** that checks on startup, shows the changelog, and asks the user **Yes / No** before downloading, installing, and restarting.

---

## 1. Project Location, Build Stack & Brand Rules

- **Source directory:** `C:\Users\TovieIT\Documents\Craft Anything\team-offline\app`
- **Package / Binary name:** `tovieit-social-rejects-launcher` (`target/debug/tovieit-social-rejects-launcher.exe`, ~4.7 MB)
- **Current version:** `0.3.0` (`Cargo.toml` — exposed automatically via `env!("CARGO_PKG_VERSION")` in `src/updater.rs` and footer UI)
- **Language & dependencies (`Cargo.toml`):**
  - Rust edition `2021`
  - `macroquad = "0.4"` (rendering, windowing, PNG loading, input)
  - `serde = "1"` + `serde_json = "1"` (config, profiles, GitHub API & OAuth JSON)
  - `windows-sys = "0.59"` (`Win32_Foundation`, `Win32_UI_WindowsAndMessaging`, `Win32_System_Threading`, `Win32_Networking_WinHttp`) — **zero OpenSSL / reqwest bloat**; all HTTPS (Microsoft OAuth + GitHub Releases API + asset streaming) runs directly through native Windows WinHTTP.
- **Branding rule:** Strictly **TovieIT | Social Rejects Launcher** everywhere (window title, sidebar, binary name, docs). Do **not** reintroduce the legacy name `Team Offline` in any UI string or filename.
- **Visual theme (`tovie.it.com` `html[data-theme=night]`):**
  - `--bg`: `#0e0b08` | `--bg2`: `#13100c` | `--surface`: `#1a140e` | `--surface2`: `#221a12`
  - `--txt`: `#f2e9dd` | `--muted`: `#b6a896`
  - `--accent`: `#e6a96b` | `--accent2`: `#d9824f` | `--accent3`: `#f3c98b` | `--btn-ink`: `#1c1206`
  - `--destructive`: `#e5604d`

---

## 2. Runtime Data Directories (Outside Repo)

| Purpose | Path |
|---|---|
| Standalone launcher root | `%LOCALAPPDATA%\TovieITLauncher\` |
| Library & settings JSON | `%LOCALAPPDATA%\TovieITLauncher\library.json` |
| Cached auth account (DO NOT COMMIT) | `%LOCALAPPDATA%\TovieITLauncher\account.json` |
| Standalone Minecraft instances | `%LOCALAPPDATA%\TovieITLauncher\instances\` |
| Staged GitHub updates & swap script | `%LOCALAPPDATA%\TovieITLauncher\updates\` |
| Legacy auto-migration source (read-only) | `%LOCALAPPDATA%\TeamOfflineLauncher\` |
| PrismLauncher auto-sync source (read-only) | `%APPDATA%\PrismLauncher\` |

---

## 3. Codebase Map (`app/src/` & `app/assets/`)

| File | Responsibility |
|---|---|
| `src/main.rs` | Entrypoint, CLI flags (`--screenshot`, `--self-test`, `--dry-run-launch`, `--preview-update`), Win32 `MINIQUADAPP` foreground activation vs background lowering, `prevent_quit()` + `is_quit_requested()` clean exit (prevents zombie macroquad process on close). |
| `src/updater.rs` | **GitHub Self-Updater module**: repo normalization (`owner/repo` or full URL), SemVer comparison (with `v`-prefix and prerelease rules), GitHub Releases API client via WinHTTP (`/releases/latest` for Stable, `/releases?per_page=10` for Beta), smart Windows asset selection (`.exe` portable > setup `.exe` > `.zip` > `.msi`), markdown changelog parser, streaming HTTPS downloader with live progress & exact byte-count check, and hidden PowerShell Windows PID-wait + `.bak` rollback + exe swap + auto-relaunch script. |
| `src/mc_engine.rs` | Direct Minecraft `26.3` runtime builder & launcher: NeoForge `26.3.0.115` (`net.neoforged.fml.startup.Client`, Java 25, `-Daetherfall.headbasis.helmet=true`, 8 GB RAM) for **StillBell**; Fabric `0.19.5` (`KnotClient`) + quick-play for **SocialRejectsSMP**. Includes Prism profile discovery, 1-click standalone migration, background live & pre-launch Prism profile auto-sync (`mods/`, `resourcepacks/`, `shaderpacks/`, `datapacks/`, `config/`, `saves/`, `options.txt`, `servers.dat`, `instance.cfg`, `mmc-pack.json`), G1GC/ZGC/Low-Memory JVM presets, and Crash Doctor log analyzer. |
| `src/mc_auth.rs` | Microsoft OAuth2 Device-Code login (`WinHTTP`), token auto-refresh, one-time read-only Prism `accounts.json` import (format v3), and Offline Dev mode with pure-Rust MD5 OfflinePlayer UUID v3. |
| `src/mc_ping.rs` | Live TCP Minecraft Server List Ping (SLP) for `smp.socialrejects.xyz` (online/max players + latency ms, 3500 ms timeout). |
| `src/model.rs` | `LibraryEntry`, `LauncherConfig` (`auto_check_updates`, `minimize_on_launch`, `auto_sync_prism`, `release_channel`, `github_repo`, `skipped_launcher_version`), `SavedState` persistence, and legacy entry upgrade logic. |
| `src/artwork.rs` | Loads embedded PNG assets via `include_bytes!`, aspect-ratio cover cropping (`draw_texture_cover`), circular StillBell emblem renderer (`draw_stillbell_emblem`), and procedural cover art for non-photo entries. |
| `src/theme.rs` | `tovie.it.com` palette, GPU triangle-fan rounded rectangles, smooth gradients, corner masks, and 2x supersampled font rendering. |
| `src/ui.rs` | Complete launcher UI: Sidebar (account card + TovieIT Hub status), Topbar (search + Add App), StillBell Hero with `Citadel \| Spire \| Pier` photo switcher, Library grid, Updates tab, Settings tab (Prism Auto-Sync + **GitHub Launcher Self-Updater** card + Preferences + Theme showcase), Profile & Runtime modal (with twilight pier header banner), Account modal, Add/Edit Entry modal, Live Console + Crash Doctor overlay, and **GitHub Update Prompt modal** (changelog + Yes/No). |
| `src/selftest.rs` | Scripted `--self-test` verification harness checking `move`, `act`, and `hud`. |
| `assets/stillbell-key-art.png` | StillBell floating citadel key art (Hero scene 0: `Citadel`). |
| `assets/stillbell-panorama.png` | Torchlit Bell Tower bridge panorama (Hero scene 1: `Spire` + StillBell library card banner). |
| `assets/stillbell-environment.png` | Twilight lantern-lit stone pier (Hero scene 2: `Pier` + StillBell Profile modal header). |
| `assets/stillbell-emblem.png` | 256x256 circular painted bronze bell medallion with clean transparent alpha (Hero title, library card, Profile modal). |

---

## 4. How the GitHub Self-Updater Works & How to Ship Updates

### Runtime User Flow
1. Whenever a user opens the launcher (normal interactive launch, with `auto_check_updates` enabled — default `true`), a background thread queries GitHub Releases without blocking Frame 1 (`<50ms` startup).
2. The target repository defaults to `GekkeTovie/tovieit-social-rejects-launcher` (`DEFAULT_GITHUB_REPO` in `src/updater.rs`) and can be edited live inside **Settings -> GitHub Launcher Self-Updater** (accepts either `owner/repo` or a full `https://github.com/owner/repo` URL).
3. If the latest GitHub Release tag (e.g. `v0.4.0`) is newer than `CARGO_PKG_VERSION` (`0.3.0`) and has not been explicitly skipped:
   - The **Launcher Update Available** modal opens automatically.
   - It shows the version jump (`v0.3.0 -> v0.4.0`), release title, publish date, and formatted scrollable **What's New — Changelog** parsed straight from the GitHub Release markdown body (`## Headings`, `- bullets`, `* bullets`).
   - It asks clearly: **"Do you want to download and install this update now?"**
     - **Yes, Download & Install:** streams the Windows release asset into `%LOCALAPPDATA%\TovieITLauncher\updates\v<version>\` with a live MB/% progress bar, verifies exact byte length, spawns a hidden PowerShell swap script (`apply-update.ps1`) that waits for the launcher PID to exit, backs up the old `.exe`, replaces it (or extracts `.zip` / runs setup `.exe` / `.msi`), and relaunches the updated launcher automatically.
     - **No, Later:** closes the dialog for this session; reopening the app will ask again (and the Sidebar / Updates tab also lets them reopen the changelog anytime).
     - **Skip vX.Y.Z:** saves `skipped_launcher_version` in `library.json` so startup won't nag for that specific tag (manual checks still show it).
     - **GitHub:** opens the GitHub Release page in the default browser.

### How to Publish a New Release on GitHub
1. Bump `version` in `app/Cargo.toml` (for example `0.3.0` -> `0.4.0`).
2. Build a release binary:
   ```powershell
   cargo build --release
   ```
   Output: `target/release/tovieit-social-rejects-launcher.exe` (all 4 StillBell PNGs are embedded via `include_bytes!`, so it's a single self-contained executable!).
3. Create a GitHub Release on your repo with tag `v0.4.0`, write human-readable changelog notes in Markdown (`## What's New`, `- ...`), and attach `tovieit-social-rejects-launcher.exe` (or a `.zip` / `Setup.exe` / `.msi`).
4. Note: GitHub's unauthenticated API works for **public** repositories (60 req/hr per IP). If the repo is kept **private**, add a GitHub Personal Access Token (`Authorization: Bearer ...`) setting in `src/updater.rs` (see Next Steps below).

### Testing the Updater Locally Before Publishing
- Click **Settings -> GitHub Launcher Self-Updater -> Preview Prompt** inside the app, OR run:
  ```powershell
  .\target\debug\tovieit-social-rejects-launcher.exe --preview-update
  ```
- Point **Settings -> GitHub Repository** at any public test repository with a release tag `> v0.3.0` and click **Check GitHub Now**.

---

## 5. Build & Verification Commands

> **Windows Tip:** Close any running `tovieit-social-rejects-launcher.exe` before running `cargo build` or Windows will return `os error 5 (Access Denied)` when overwriting the `.exe`.

```powershell
Set-Location 'C:\Users\TovieIT\Documents\Craft Anything\team-offline\app'

# 1. Unit tests (Prism auto-sync + 5 GitHub updater tests)
cargo test

# 2. Build (dev or release)
cargo build
# cargo build --release

# 3. Verify main UI screenshot (background, no focus steal)
.\target\debug\tovieit-social-rejects-launcher.exe --screenshot shots\now.png

# 4. Verify GitHub Update Changelog + Yes/No modal screenshot
.\target\debug\tovieit-social-rejects-launcher.exe --preview-update --screenshot shots\update-modal-preview.png

# 5. Verify interactive self-test (move, act, hud)
.\target\debug\tovieit-social-rejects-launcher.exe --self-test shots\selftest.json

# 6. Verify StillBell 26.3 NeoForge launch command without opening Minecraft
.\target\debug\tovieit-social-rejects-launcher.exe --dry-run-launch stillbell
```

All 6 unit tests, `--screenshot`, `--preview-update`, and `--self-test` currently pass with **0 warnings and 0 errors**.

---

## 6. Recommended Next Steps for FreeBuff

1. **Move to Standalone Git Repo & Set Up GitHub Releases CI:**
   - Initialize/copy `app/` into its own repository (e.g. `GekkeTovie/tovieit-social-rejects-launcher`), update `DEFAULT_GITHUB_REPO` in `src/updater.rs` if the final repo name differs, and add `.github/workflows/release.yml` so pushing tag `v*` compiles `cargo build --release` on `windows-latest` and attaches `tovieit-social-rejects-launcher.exe` automatically.
2. **Release Polish for Windows Double-Click Distribution:**
   - Add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `src/main.rs` so release builds open cleanly without a background console window.
   - Add a `build.rs` with `winres` to embed a crisp Windows `.ico` icon (generated from `assets/stillbell-emblem.png` or the TovieIT mark) and PE version metadata.
3. **Optional Updater Hardening:**
   - Add SHA-256 checksum verification (auto-download companion `.sha256` asset from the GitHub Release and verify before running `apply-update.ps1`).
   - Add optional read-only GitHub token support if distributing from a private repository.
   - Add `Ctrl+V` clipboard paste support in Settings / Modal text fields (`ui.rs`) for convenience.
4. **StillBell Modpack & TovieIT App Distribution for Friends:**
   - Currently StillBell syncs from the owner's local PrismLauncher profile (`Aetherfall Combat Testbuild 26.3`) and TovieIT apps (`TovieIT Toolbox`, `TovieIT Studio Sync`, `Social Rejects Companion`) have simulated placeholder updates.
   - Wire a real manifest URL or per-entry GitHub Release feed (`github_repo` on `LibraryEntry`) so friends who don't have PrismLauncher can download StillBell modpack updates and TovieIT apps directly from GitHub / `tovie.it.com`!
5. **Known Operational Rules & Guardrails:**
   - Never commit `%LOCALAPPDATA%\TovieITLauncher\account.json` (contains Microsoft OAuth tokens).
   - Never modify `C:\Users\TovieIT\ClaudeVault` (account-wide read-only rule).
   - Keep `PrismLauncher` files strictly read-only when syncing or importing.
   - Check `README.md` and `CREDITS.md` before publishing publicly — all 4 StillBell images in `assets/` are TovieIT's own artwork, and no third-party Minecraft binaries are checked into `app/`.
