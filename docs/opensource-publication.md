# Publication package — TovieIT | Social Rejects Launcher

Prepared 2026-12-22 for the Open-source work section of [tovie.it.com/work](https://tovie.it.com/work).
Site source was not found on this PC; only the rendered page and its CSS were read. **The site was not edited.**

## 1. What the site has now

`https://tovie.it.com/work` has a section `#open-source-work`:

- Kicker **Built in public**, heading **Open-source work**, intro “Selected tools and contributions to other projects.”
- Grid `.work-feat` with four `.wf` cards: ToneBox, **TovieIT | Social Rejects Launcher**, Sidetone (upstream contribution), Pollinations (upstream contribution).
- The launcher is already the second card (`transition-delay: 0.12s`):

| Field | Current value |
|---|---|
| Tag | Desktop distribution · Open source |
| Title | TovieIT \| Social Rejects Launcher |
| Text | A native Windows launcher that brings installations, game profiles and releases into one library. Its manifest-driven update checks which managed files actually need to change. |
| Link button | Browse the launcher on GitHub → (`https://github.com/GekkeTovie/tovieit-social-rejects-launcher`) |
| Screenshot `<details>` | Summary “View release or contribution record”; image `/media/work/launcher.webp`, alt “GitHub release page for TovieIT Launcher version 0.6.16”; caption “GitHub release record for v0.6.16.” |
| Chips | Rust · Release automation · SHA-256 · Windows |
| Card art | `/media/work/art/launcher.webp` |

The site CSS already carries `html[data-theme=day]` tokens (`--bg #f7f3ec`, `--surface #fff`, `--txt #231d15`, `--accent #c1762f`, …); the launcher light theme was built from those surfaces and adjusted for WCAG AA.

## 2. Short description (ready to paste)

**One line (card subtitle / meta):**
Native Rust launcher for Windows with a dark and a light theme.

**Card paragraph (fits the current card style, 2 sentences):**
A native Rust launcher for Windows that brings installs, game profiles and releases into one library. It has a dark and a light theme that follows your choice or the system, and its manifest-driven updates check which managed files actually need to change.

**Optional longer paragraph (for a detail block):**
The launcher installs, updates and launches StillBell, SocialRejectsSMP and Tonebox from one library. Game files and releases are verified with SHA-256 and only changed pack files are downloaded. The interface keeps the warm palette of tovie.it.com in both a default dark and a light theme, with saved preference, keyboard navigation and English/Dutch UI.

## 3. Screenshots in the package

Files are in `shots/theme/` (1280×760 PNG). The site serves WebP from `/media/work/`, so these need a WebP conversion when published; that conversion and upload were not done.

| Use | File | Alt text | Caption |
|---|---|---|---|
| Primary — light theme | `shots/theme/light-library-en.png` | TovieIT Launcher library in the light theme, with the StillBell hero card and the three-title library | Library in the light theme, with the StillBell hero card, news strip and library cards. |
| Theme switch | `shots/theme/light-appearance-en.png` | Launcher Settings showing the Appearance card with Light selected and the light palette tokens | Settings → Appearance: Dark, Light or Follow system, with the saved theme and live palette tokens. |
| Updates view | `shots/theme/light-updates-en.png` | TovieIT Launcher Updates view in the light theme | Updates view in the light theme with the “Everything is up to date” summary. |
| Dark theme | `shots/theme/dark-library-en.png` | TovieIT Launcher library in the default dark theme | The default dark theme of the same library. |
| Extra light screen (optional) | `shots/theme/light-update-en.png` | Update prompt modal in the light theme | Update prompt with changelog and Yes/No actions. |
| Extra light screen (optional) | `shots/theme/light-community-en.png` | Community tab in the light theme | Community tab with partner projects. |

Suggestion for the existing single `<details>`: use `light-library-en.png` as the main figure and, if a second image is welcome, put `dark-library-en.png` next to it (or in a second `<details>` titled “View dark theme”). Keep the total to 2–4 images.

## 4. Repo, licence and install

- **Repository:** https://github.com/GekkeTovie/tovieit-social-rejects-launcher
- **Licence:** MIT (`LICENSE`, Copyright (c) 2026 GekkeTovie (TovieIT))
- **Platform:** Windows (single portable `.exe`); Linux build and install scripts are in the repo (`packaging/linux/`).
- **Install (for visitors):**
  1. Download `tovieit-social-rejects-launcher.exe` from the [latest release](https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/latest); optional checksum is `tovieit-social-rejects-launcher.exe.sha256`.
  2. Double-click it. On first launch it installs itself to `%LOCALAPPDATA%\Programs\TovieITLauncher\`, adds a Start Menu entry and registers in Windows Apps; no admin rights needed.
  3. Portable mode: run with `--no-self-install`.

## 5. Proposal for tovie.it.com

**Where:** keep the existing card in `#open-source-work`, second position after ToneBox. Do not add a duplicate entry; refresh the existing card when the theme change is released.

**Form:** same `.wf` card layout, updated content:

1. **Text:** replace the current paragraph with the card paragraph from section 2 (adds the dark/light theme; still short and factual).
2. **Tag:** keep `Desktop distribution · Open source`.
3. **Link button:** keep “Browse the launcher on GitHub →”.
4. **Screenshot `<details>`:** replace the old GitHub release screenshot (`/media/work/launcher.webp`, v0.6.16) with the new light library screenshot. Suggested summary: “View interface screenshot”; caption: “Library in the light theme, with the StillBell hero card, news strip and library cards.” Optionally add the dark screenshot as a second figure.
5. **Card art:** optionally refresh `/media/work/art/launcher.webp` with a light-theme crop/hero image so the card matches the light screenshot.
6. **Chips:** suggest `Rust` · `Windows` · `Release automation` · `SHA-256` · `Dark & light themes` (add the fifth, or replace one if the row should stay at four).

**Not done:** the page was not edited, no WebP files were converted or uploaded, and the site generator/deploy path is not on this PC. If Merlijn points to the site source or asks to publish, the edits above map one-to-one to the existing card markup.

## 6. Decisions for Merlijn

- Approve or adjust the **light palette** and the **theme labels** (Appearance / Dark / Light / Follow system) before the card calls them final.
- Choose the **card text**, **chips** and which **1 or 2 screenshots** go in the card.
- Say whether the `/work` card should be updated now from this package or only after the theme release is pushed/tagged.
- Optionally provide the site repo/source location so the proposed card change can be prepared as a diff later.
