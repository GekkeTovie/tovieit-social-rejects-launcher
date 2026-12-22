# Theme audit — TovieIT | Social Rejects Launcher

Date: 2026-12-22
Scope: light theme, colour tokens per role, theme switch with saved preference, WCAG AA contrast check, every screen and state, before the project is updated on tovie.it.com.

## 1. What was there before

- **Stack:** Rust 2021 + macroquad 0.4 (immediate mode). There is no HTML/CSS: every surface, glyph, border, icon and artwork pixel is drawn in `src/ui.rs`, `src/titlebar.rs` and `src/artwork.rs`.
- **Colours:** one dark palette in `src/theme.rs`, taken from `html[data-theme=night]` of tovie.it.com. The 23 names were `pub const` values used 1,135 times directly as `palette::BG`, `palette::TXT`, `palette::LINE2` and so on; 61 more uses in `artwork.rs` plus title bar, window frame and one toast in `main.rs`.
- **Screens:** custom title bar (Windows), sidebar with account card and TovieIT Hub card, top bar, Library (news strip, hero card, library cards), Community, Updates, Settings (Prism sync, GitHub updater, report, preferences, language, theme showcase, library storage), status bar, toast, and modals for update, Dev Code, feedback, patch notes, report, profile, account and add/edit entry, plus the console overlay.
- **Artwork:** embedded PNGs (StillBell key art, panorama, environment, emblem; Tonebox icon; launcher icon) and six procedural schemes (SocialRejects, Tonebox, TovieToolbox, TovieSync, SocialCompanion, Custom) with their own hard-coded dark hex gradients.
- **Theme switching:** none. The old Settings card “Tovie.it.com Night Theme” only showed six fixed swatches.
- **Images:** the embedded PNG artwork files are unchanged.

## 2. Tokens per role

`src/theme.rs` now has one `Palette` struct with a field per role. `DARK` and `LIGHT` sit next to each other and fill the same fields. Every screen reads `palette::active().<role>`, so one switch changes the whole UI. `palette::hex_code` turns a token back into `#rrggbb` for the swatches in Settings.

| Role | Token | Dark | Light |
|---|---|---|---|
| Surface | `bg` | `#0e0b08` | `#f7f3ec` |
| Surface | `bg2` | `#13100c` | `#fbf9f3` |
| Surface | `surface` | `#1a140e` | `#ffffff` |
| Surface | `surface2` | `#221a12` | `#f1ebe0` |
| Surface | `surface_elevated` | `#281f16` | `#fffdf8` |
| Border | `line` (decorative hairline) | `#f5e8da` 9% | `#2d2012` 12% |
| Border | `line2` (cards and controls) | `#f5e8da` 42% | `#8c8173` |
| Border | `line_strong` (hover) | `#f5e8da` 55% | `#6b6052` |
| Border | `grid` (decorative) | `#f5e8da` 4.5% | `#2d2012` 5% |
| Text | `txt` | `#f2e9dd` | `#231d15` |
| Text | `muted` | `#b6a896` | `#6a6153` |
| Text | `faint` | `#968878` | `#6f6455` |
| Text | `btn_ink` (ink on accent fills) | `#1c1206` | `#fffdf9` |
| Accent | `accent3` (high) | `#f3c98b` | `#a24d15` |
| Accent | `accent` | `#e6a96b` | `#8f4213` |
| Accent | `accent2` (low) | `#d9824f` | `#75340e` |
| Accent | `glow` / `glow2` | `#e6a96b` 20% / `#d9824f` 15% | `#c1762f` 10% / `#a85a26` 7% |
| State | `online` / `online_bg` | `#6bd498` / same 14% | `#17603f` / same 12% |
| State | `update_bg` | `#f3c98b` 15% | `#f7ead8` |
| State | `destructive` | `#e5604d` | `#9c1f14` |
| State | `destructive_bg` / `_hover` | `#2b1511` / `#2f1714` | `#f8e4e0` / `#f3d8d1` |
| State | `scrim` | `#0e0b08` 82% | `#241a10` 45% |
| Artwork | `art_top` / `art_bottom` | `#1b1511` / `#0f0c09` | `#f3e9db` / `#e7dccb` |
| Artwork | `art_tile_a` / `art_tile_b` | `#241b13` / `#1d1610` | `#eadbc4` / `#e3d3bc` |

Notes:

- **Light base:** surfaces and body text start from the day palette of tovie.it.com (`--bg #f7f3ec`, `--surface #fff`, `--surface2 #f1ebe0`, `--txt #231d15`, `--muted #6a6153`, `--faint #736858`).
- **Light accents and states are darker than the site day accents** (`#c1762f` became `#8f4213` / `#a24d15`), because small labels use the accent as text on white surfaces and the site orange does not reach 4.5:1 there. `btn_ink` flips to a cream white on the copper gradient in light, and stays dark on amber in dark.
- **Dark is unchanged except two border alphas** (`line2` 17% → 42%, `line_strong` 28% → 55%) and the new `destructive_bg` tokens, so control borders and destructive buttons reach 3:1 / 4.5:1 in the default theme too.
- **Artwork:** procedural art stops are tokens now. Embedded photos stay as they are; text-bearing badges that sit on top of artwork use opaque `surface2` instead of translucent `bg`, so their contrast no longer depends on the photo behind them.

## 3. Theme switch and saved preference

- **Where:** Settings → **Appearance** has three chips: **Dark** (default), **Light**, **Follow system**. Dutch labels: Weergave → **Donker**, **Licht**, **Volg systeem**. The selected chip shows the live palette hex values of the active theme in six swatches (Background, Surface, Accent Hi, Accent, Accent Lo, Text).
- **Saved setting:** the existing `library.json` gets one field: `"theme": "dark" | "light" | "system"`. No extra file is written. Configs written before this change have no field and open dark (`#[serde(default = "default_theme")]`).
- **Resolution:** `resolve_theme` in `src/theme.rs` maps `light` → light, `dark` / unknown → dark, `system` → the operating system preference. On Windows it reads `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`; on Linux it reads `GTK_THEME` / `COLOR_SCHEME`; fallback is dark.
- **Startup and switching:** the saved theme is applied in `LauncherApp::new` before the first frame, and immediately when a chip is clicked. `window::apply_theme_frame` re-applies the DWM immersive-dark flag, border, caption and text colours. Title bar, every screen, modal, toast and procedural artwork follow the active palette at once.
- **Preview flag:** `--theme dark|light|system` forces a theme for screenshots and previews without changing the saved config.
- **Limitation:** `system` is resolved at startup and when the mode is selected. If Windows switches its app theme while the launcher is already open, the launcher changes on the next start or after re-selecting the chip; there is no live registry polling.

## 4. Measured contrast (WCAG 2.1 AA)

Method: relative luminance of sRGB channels; translucent tokens are composited over the surface they are drawn on. Thresholds: 4.5:1 for body text and accent text, 3:1 for UI borders and large text. Reproduce with:

```sh
cargo test theme::tests::print_contrast_report -- --nocapture
```

The same pairs are asserted in `src/theme.rs` tests; the build fails when one drops below its threshold.

### Text and accent ink on surfaces (ratio:1)

| Ink \ Surface | Dark bg | Dark bg2 | Dark surface | Dark surface2 | Dark elevated | Light bg | Light bg2 | Light surface | Light surface2 | Light elevated |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `txt` | 16.33 | 15.78 | 15.19 | 14.27 | 13.47 | 15.09 | 15.86 | 16.69 | 14.07 | 16.42 |
| `muted` | 8.44 | 8.16 | 7.85 | 7.37 | 6.96 | 5.51 | 5.79 | 6.09 | 5.13 | 5.99 |
| `faint` | 5.69 | 5.50 | 5.29 | 4.97 | 4.69 | 5.23 | 5.49 | 5.79 | 4.88 | 5.69 |
| `accent` | 9.58 | 9.26 | 8.91 | 8.37 | 7.90 | 6.42 | 6.75 | 7.10 | 5.99 | 6.99 |
| `accent2` | 6.78 | 6.55 | 6.31 | 5.93 | 5.59 | 8.42 | 8.85 | 9.32 | 7.85 | 9.17 |
| `accent3` | 12.65 | 12.23 | 11.77 | 11.06 | 10.43 | 5.26 | 5.53 | 5.82 | 4.90 | 5.72 |
| `online` | 10.74 | 10.38 | 9.99 | 9.39 | 8.86 | 6.83 | 7.17 | 7.55 | 6.36 | 7.43 |
| `destructive` | 5.71 | 5.52 | 5.31 | 4.99 | 4.71 | 7.25 | 7.61 | 8.02 | 6.76 | 7.89 |

### Button ink on accent gradient stops (`btn_ink`)

| Stop | Dark | Light |
|---|---:|---:|
| `accent3` | 11.89 | 5.73 |
| `accent` | 9.00 | 6.99 |
| `accent2` | 6.37 | 9.17 |

### Borders, states and hover (ratio:1)

| Pair | Dark | Light |
|---|---:|---:|
| `line2` on surface / surface2 (worst) | 3.60 / 3.57 | 3.82 / 3.22 |
| `line_strong` on surface / surface2 | 5.29 / 5.16 | 6.14 / 5.18 |
| `line` (decorative divider, not a control boundary) | 1.24 | 1.27 |
| `online` on `online_bg` over surface / surface2 | 7.63 / 7.07 | 6.26 / 5.33 |
| `accent3` on `update_bg` over any surface | 8.39 / 7.74 (worst) | 4.91 |
| `destructive` on `destructive_bg` / `_hover` | 5.02 / 4.88 | 6.55 / 5.94 |
| Title bar regular hover icon (`accent` on 26% accent over bg2) | 5.44 | 4.46 |
| Title bar close hover icon (white on 92% destructive over bg2) | 3.92 | 6.93 |
| Focus border (`accent` on surface) | 8.91 | 7.10 |
| Selected chip label (`btn_ink` on gradient) | 11.89–6.37 | 5.73–9.17 |

## 5. Screen and state audit

Screenshots are in `shots/theme/` (1280×760, English unless noted; `*-appearance-en.png`, `*-updates-en.png` and `light-restarted-live-en.png` are live captures, the rest are `--preview-*` / `--screenshot` captures).

| Screen / state | Check | Result |
|---|---|---|
| Library — hero, news strip, library cards, selected border, hover, badges | Light + dark screenshots; token table | Pass. Cards/selected border use `line2` / `accent`; badges on photos use opaque `surface2`; hero scrim and StillBell photo fade follow `surface`. |
| Community tab — partner cards, logos, links | Light + dark screenshots | Pass. Surfaces, logo backing, buttons and chips follow the palette. |
| Updates view — rows, “up to date” badges, Patch Notes buttons, Check Again | Live light + dark screenshots (`light-updates-en.png`, `dark-updates-en.png`) | Pass. |
| Update modal — preview badge, changelog box, Yes/No buttons, download progress | `light-update-en.png`, `dark-update-en.png` | Pass. Yes/No use `btn_ink` on gradient / `destructive` ink on `destructive_bg`; download text sits on `bg2` track, contrast holds in both themes. |
| Settings — Prism, updater, report, preferences, language, storage, scrolled Appearance | `light-settings-en.png`, `dark-settings-en.png`, `light-settings-nl.png`, `light-appearance-en.png`, `dark-appearance-en.png` | Pass. Appearance chips and live swatches read correctly in both themes; focus border `accent`; toggles off use `muted` knob + `line2` border. |
| Modals — Dev Code, Feedback, Patch Notes, Report, Profile, Account, Add/Edit | `light-devcode-en.png`, `light-feedback-en.png`, `light-patchnotes-en.png`, `light-report-en.png`, `light-profile-en.png`, `light-account-en.png`, `light-addmodal-en.png` (+ dark previews) | Pass after fixes. Profile header overlay was too translucent on light; now stronger left-to-right `surface` gradient. |
| Console overlay — empty log, header, buttons | `light-console-en.png` | Pass. Log box uses `bg2`; muted log text 5.79:1 on `bg2` in light. |
| Loading / progress — hero action, updates card, settings migration button | Code audit + token tests | Fixed: `%` label sits on a `surface2` pill so it never draws directly on the copper gradient or the track. |
| Toast | Light live capture (`light-appearance-en.png`) | Pass. `surface_elevated` + `line_strong` + `txt`, accent stripe uses status colour. |
| Empty / offline / error states | Library not-installed badges, offline server count, error toasts and console | Pass: `muted` / `faint` / `destructive` on surfaces are all ≥ 4.5:1. |
| Disabled state | Search of `src/ui.rs` | No disabled controls exist; no disabled colour role was needed. |
| Scrollbar / shadows | Settings scroll screenshots | No separate scrollbar or drop-shadow widget is drawn; scroll position is clipped content. Modal dimming uses `scrim`; modal content itself is tested on `surface`. |
| Artwork — StillBell photos, panorama, environment; Tonebox, SocialRejects, Toolbox, Sync, Companion, Custom procedural art | Light + dark screenshots of Library/Community/Profile | Pass. Photo badges are opaque; procedural gradients use `art_top` / `art_bottom` / `art_tile_*`; accent glow tokens tuned down for light. |
| Title bar + Windows DWM frame | Live captures before/after switch, caption unit test (both palettes) | Pass. Hover icon contrast 5.44 dark / 4.46 light; close 3.92 / 6.93. |

## 6. Fixes that came out of the audit

1. **Control borders in dark and light:** `line2` / `line_strong` raised to meet 3:1 against every surface (dark alphas 42% / 55%; light opaque `#8c8173` / `#6b6052`). `line` and `grid` stay decorative hairlines.
2. **Destructive buttons:** the old `with_alpha(destructive, 0.20)` fill gave only ~3.4:1 with destructive text in dark. Replaced by `destructive_bg` / `destructive_bg_hover` tokens (5.02/4.88 dark, 6.55/5.94 light).
3. **Progress labels:** hero, updates card and migration button drew `txt` directly over a copper gradient / `surface2` track. The label now has a small `surface2` pill behind it (15.19:1 dark, 14.07:1 light for `txt`).
4. **Badges over artwork:** translucent `bg` pills (scene switcher, loader/status/meta/kind badges) could pick up the photo behind them. They use opaque `surface2` now, so text contrast is fixed.
5. **Profile modal header:** the `surface` gradient over the StillBell environment photo was too weak at the title/subtitle on light. Stronger gradient (96% → 62% over 78% width).
6. **Light accent/state tuning:** accent, online and destructive tones darkened until every text, pill and button pair passed WCAG AA (numbers above).

## 7. Evidence

- **Unit tests — `test`:** `cargo test --quiet` → 133 passed, 0 failed. New tests cover palette switching, text/accent contrast, state pills, 3:1 borders, title bar hover contrast, and `library.json` theme persistence/default.
- **Linux compile check — `test`:** `cargo check --target x86_64-unknown-linux-gnu --quiet` → exit 0 (only pre-existing unused-import warnings in `src/http.rs`).
- **Release build — `test`:** `cargo build --release --quiet` → exit 0, `target/release/tovieit-social-rejects-launcher.exe` (6,266,368 bytes).
- **Screenshots — `live measured` / `test`:** 27 images in `shots/theme/` (light and dark across Library, Community, Updates, Settings, all preview modals, live Appearance card, live Updates, live Profile/Account/Console/Add modal, live restart).
- **Live theme switch + persistence — `live measured`:** isolated data root; first start wrote `"theme": "dark"` in `library.json`. In Settings → Appearance, clicked Light. The UI changed immediately to the light palette (toast “Theme set to Light”, selected chip moved, light library screen), `library.json` then contained `"theme": "light"`, and after closing via `WM_CLOSE` and restarting the launcher opened in the light theme (`shots/theme/light-appearance-en.png`, `light-restarted-live-en.png`). Repeating the run with the Dutch UI produced the same result.
- **Not checked live:** Linux runtime (only cross-compiled); switching the Windows OS theme while `system` is selected (the registry read is compiled and tested only through `resolve_theme`); tray interaction was not part of this round.

## 8. Open items and decisions for Merlijn

- **Palette and names:** the light palette (site day surfaces + darker copper accents) and the labels “Appearance” / “Donker / Licht / Volg systeem” are a proposal. The exact light palette and theme name are taste; say if you want changes.
- **Live system switch:** currently `system` is read at startup and when selected. Polling the Windows setting while running can be added if you want it.
- **Release:** `VERSION` / `Cargo.toml` are still `0.6.21`. The change is only a local commit; nothing is pushed, tagged or released.
- **Site:** the launcher is already on tovie.it.com/work under Open-source work. See `docs/opensource-publication.md` for the ready package and proposal; the site itself was not changed.
