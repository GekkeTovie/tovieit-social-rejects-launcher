# Changelog

All notable changes to TovieIT | Social Rejects Launcher.

## Unreleased

### Text fixes
- The Dutch Settings text for the GitHub repository field is complete again: "… en vraagt eerst om te downloaden".
- The Dutch copy progress label reads "Kopiëren" instead of "Kopieren".
- The report button reads "Probleemformulier openen" and the English report note matches the Dutch one ("paths that contain it").

### Light theme and appearance
- The launcher has a **Light** theme next to the default **Dark** theme and a **Follow system** option in Settings → Appearance. The choice is saved in `library.json` as `"theme"` (`"dark"`, `"light"` or `"system"`) and survives a restart; configs without the field open dark. `--theme dark|light|system` forces a theme for previews and screenshots.
- All colours are named role tokens (surfaces, borders, typography, accents, states, artwork) in `src/theme.rs`, with `DARK` and `LIGHT` values side by side. Every screen, modal, title bar, DWM frame and procedural artwork reads the active palette. The light palette starts from tovie.it.com day tokens, with accent and state tones darkened so body text reaches 4.5:1 and control borders 3:1 on every surface (WCAG 2.1 AA; tests print the measured table).
- Contrast fixes in both themes: control borders raised to 3:1, dedicated destructive button backgrounds, opaque badges over artwork, a backing pill behind progress labels and a stronger profile modal header overlay. `docs/theme-audit.md` lists every screen and state; `docs/opensource-publication.md` holds the tovie.it.com Open-source work card package.

## 0.6.21 - 2026-12-18

### Tray and clean shutdown
- A notification-area (tray) icon appears while the launcher runs. A left click brings the launcher window back; a right click opens a menu with "Open launcher" and "Quit". The text follows the launcher language.
- Closing the window, choosing Quit in the tray menu and restarting for an update now stop the frame loop in an orderly way: the window placement is saved, the exit is logged, the tray icon is removed and its thread ends, and the process leaves through normal shutdown (releasing the single-instance lock) instead of a hard `process::exit`.

### Launcher and installer updates
- Installer (.exe) and MSI updates now run through a hidden helper like the portable update: it waits for the launcher to exit, saves the installed launcher as `.bak`, runs setup to completion, starts the new launcher and checks that it stays alive. Only then is `.bak` removed. If setup fails or the new launcher does not start, `.bak` is restored and the old launcher is started again.

### Update dialog and report preview
- The update dialog is fully translated: the primary button and the package hint come from the language files in Dutch and English.
- The preview update uses a version one number above the running launcher (no downgrade arrow) and no longer shows "Released Preview".
- The problem report form shows a readable preview: Markdown headings, code fences, `<details>`/`<summary>` tags and links are cleaned up on screen, while the issue text sent to GitHub keeps its Markdown. Non-ASCII text stays readable.

### Version
- `VERSION` holds `0.6.21`; `Cargo.toml` keeps the first three numbers, `0.6.21`.

## 0.6.20 - 2026-12-17

### Window controls
- On Windows the launcher draws its own title bar again: app icon and name on the left, minimize / maximize / close on the right, with the launcher's orange hover and red close button. The window keeps the normal overlapped styles (`WS_CAPTION`, `WS_MAXIMIZEBOX`, `WS_MINIMIZEBOX`, `WS_THICKFRAME`, `WS_SYSMENU`), so Windows still sees an ordinary desktop window and neither auto HDR nor Game Mode treats it as a game. There is still no popup, borderless or fullscreen mode; the maximized window stays inside the monitor work area with the taskbar visible.
- The native caption is hidden in `WM_NCCALCSIZE`; hit-testing returns the native caption and resize codes, so dragging, double-click, edge resizing, Snap and the system menu stay with the OS. The bar buttons use those native caption zones and actions (minimize, maximize/restore, close).
- Window placement is stored as the outer rectangle, including a saved maximized state, and restored without the native frame offset. A short startup guard re-applies the wanted placement if a third-party window manager reacts to the hidden creation rectangle, and that transient geometry is not saved as a user move.

### Version
- `VERSION` holds `0.6.20`; `Cargo.toml` keeps the first three numbers, `0.6.20`.

## 0.6.19 - 2026-12-17

### Window controls
- The window controls remain the native Windows caption (minimize, maximize/restore and close) with the normal overlapped frame, so edge resize, caption double-click, Snap and the system menu stay with the OS. The caption is now drawn in the launcher's dark colours and text colour, so the native buttons and title match the dark launcher instead of a default light Windows title bar. No custom frame, popup/borderless style or fullscreen path is added.
- On Linux the window advertises `WM_CLASS`/app id `TovieIT`, matching `StartupWMClass=TovieIT` in the installed desktop entry so the window manager and taskbar associate the window with the launcher.

### Version
- `VERSION` holds `0.6.19`; `Cargo.toml` keeps the first three numbers, `0.6.19`.

## 0.6.18 - 2026-12-15

### Native window and no fullscreen
- The launcher no longer has a fullscreen mode or an F11 shortcut. It uses the normal OS window everywhere: the Windows caption and resize border with minimize, maximize and close, and the native window frame and window-manager resize on Linux. The custom title bar, borderless/popup style, custom window procedure and DWM frame overrides are removed. A maximized launcher is a normal maximized desktop window with caption and taskbar, never a borderless or fullscreen game window, so it no longer presents the fullscreen window shape that Auto HDR, Game Mode and GPU drivers classify as a game.
- Native Windows resize and snap are back: the OS window procedure handles edge and corner hit tests, dragging the caption, double-click maximize, the maximize box for Snap Layouts and taskbar-aware maximize. Maximizing stays inside the work area instead of growing past the monitor. Linux uses the normal window-manager path for minimise, maximise, resize and snap.
- Window placement is remembered between sessions. On Windows the normal size, position and maximized state are restored; a saved position on a monitor that is still attached is kept, a size larger than the work area is cut down to that work area and an off-screen or disconnected-monitor position moves back onto the primary monitor. On Linux the last client size and, on X11 where the window manager allows it, the position are restored; Wayland compositors decide placement themselves and minimised or maximised state is not exposed by miniquad. Configs without a saved window keep the 1280x760 default.
- The launcher log records a window trace with native style bits (popup, caption, resize frame, maximize/minimize box, system menu), outer/client/monitor/work rectangles, window and monitor DPI, dpi scale, placement and a fullscreen-like flag. The trace is written at startup, after a settled move/resize/maximize and at exit, and the existing HDR trace stays at game launch and exit. The report's "HDR at this moment" line now uses the same modern Windows 11 advanced-colour mode query as the HDR trace, so it also reports HDR on when Windows returns plain RGB in the legacy fields. A problem report carries these lines.

### Version
- `VERSION` holds `0.6.18`; `Cargo.toml` keeps the first three numbers, `0.6.18`.

## 0.6.17 - 2026-12-15

### Safe StillBell downloads and pack recovery
- StillBell dev codes and other private request headers go only to the trusted first-party HTTPS origin, with an exact scheme, host and port match. External downloads, including the official Punchy and Punchy Moves files, start without private headers. The launcher checks every redirect, and once a download leaves the trusted origin the private headers stay off for the rest of the redirect chain, also when it returns. StillBell manifest and service requests reject redirects to another origin.
- Every pack file is checked for expected size and SHA-256 before it replaces an installed file. A failed or interrupted StillBell update records the target version before the first managed change. Play stays locked while that record exists, and a lower manifest cannot replace the interrupted target. A retry downloads only the remaining changed files, verifies the pack against the manifest, commits the pack state atomically and clears the lock.
- Saved access, settings, worlds and files outside the managed pack folders stay in place. A lower StillBell manifest is no longer selected as an update or repair.

### Version
- `VERSION` holds `0.6.17`; `Cargo.toml` keeps the first three numbers, `0.6.17`.

## 0.6.16 - 2026-12-14

### Fullscreen and colour
- After any Minecraft exit, when the HDR state and display mode are unchanged, the launcher asks Windows to reload the display mode once. This clears a gamma or colour table the game left behind, also when the saved game profile is windowed and the game went fullscreen with its own key.
- Leaving the launcher's own fullscreen (F11) does the same when no HDR or mode change was found.
- Removed an unused pending-display snapshot that could not restore after the launcher closed while the game was running.
- The report form now redacts tokens typed into the problem text (case-insensitive, `token:`, `accessToken:`, `Bearer` and similar). This was in 0.6.15 but missing from its changelog.

### Version
- `VERSION` holds `0.6.16`; `Cargo.toml` keeps the first three numbers, `0.6.16`.

## 0.6.15 - 2026-12-14

### Fullscreen and colour
- F11 switches the launcher to fullscreen and back. The status bar shows the key.
- Before a fullscreen switch, and before a Minecraft launch, the launcher records the HDR state of every active display and the mode of every attached display. When fullscreen ends, or the game exits, it puts back only the values that changed. After a fullscreen game, if neither changed, it asks Windows to reload the display mode once, which clears a gamma or colour table the game left behind.
- The HDR write uses the Windows 11 24H2+ packet on 24H2 and later, and the older advanced-colour packet before that. A display that no longer supports HDR is left alone.
- The guard does not change the ICC profile and never writes a gamma ramp: Windows does not let the launcher read one on every system, and Microsoft marks gamma writes as undefined while HDR is on.
- The game log and the launcher log get one line that says what was restored. The launcher log line goes into a problem report.

### Version
- `VERSION` holds `0.6.15`; `Cargo.toml` keeps the first three numbers, `0.6.15`.

## 0.6.14 - 2026-12-14

### Report a problem
- Settings has a "Report a problem" card, and the status bar has the same link. Both open a form with a short text box and "Include my logs" (on by default).
- The form shows the whole report before anything is sent: launcher version and build, Windows version and build number, launcher language, per display the resolution, refresh rate, scaling and HDR state, the desktop colour depth, the run mode and HDR state at that moment, the GPU and driver, and the last 200 lines of the launcher log.
- The form says what is not included: the user name, paths that hold it, account tokens, chat and profile content. The launcher removes the user name from the log and redacts token-like strings.
- "Create GitHub issue" opens a prefilled new issue on GitHub. The user still presses "Submit new issue"; the launcher never posts.
- The link stays under 8000 characters. A long log is cut first and the body says the log was shortened; the system data is kept whole.
- When the link cannot be built or the browser does not open, the same text appears in a window with "Copy", a line to paste it into a new issue, and the issues link as plain text.

### Log
- The launcher writes its last session to `launcher.log` in the launcher data folder and rotates the file above 128 KB.

### Version
- `VERSION` holds `0.6.14`; `Cargo.toml` keeps the first three numbers, `0.6.14`.

## 0.6.13 — 2026-12-14

### Text
- Bold text no longer turns into black blocks. macroquad rebuilds a font texture when its glyph atlas runs out of room, and the rebuilt texture could stay without data, so from the first frames on every bold glyph sampled black: measured 7 of 10 runs on 0.6.12 without the fix, 0 of 10 with it.
- Every glyph size the UI draws (10 to 21, 24 and 27) is now cached before the first frame, so the atlas no longer grows for the launcher's own text while the window is on screen. That adds 20 ms to startup.

### Version
- `VERSION` holds `0.6.13`; `Cargo.toml` keeps the first three numbers, `0.6.13`.

## 0.6.12 — 2026-12-14

### Library news strip
- The banner title and its line sit on the same line as the status dot and the View button again. The title stood 5.5 pixels too high and the line 3.5 pixels, because their baselines were pinned 1 pixel above and below the middle of the strip. All three now use the same whole-pixel baseline as the View label: the caps fill rows 172..180 and centre on the dot and the chip, which both sit on row 176.5.

### Version
- `VERSION` holds `0.6.12`; `Cargo.toml` keeps the first three numbers, `0.6.12`.

## 0.6.11 — 2026-12-14

### Sidebar
- The account pill fits its label again. The pill was a fixed 32 pixels wide, so "Account" ran 9 pixels past its right edge, onto the card border. The pill now measures its label, centres it with 6 pixels on both sides, and keeps the same 14 pixel inset as the card lines.
- The two bottom cards stop above the status bar. They were anchored to the window edge, so their last 14 pixels and the version line were drawn into the status bar. The version line now sits inside the card.

### Text
- Text is rasterised at its own pixel size and drawn 1:1. The 2x supersample drew every glyph at half scale, which split each 1 pixel stem into two half-lit pixels: 11 pixel text read as grey.
- The font atlas uses nearest sampling for crisp glyphs. The bold text still came out as solid black boxes in some runs; see 0.6.13 for the real cause.
- The status bar line uses MUTED instead of FAINT: 8.16:1 against the bar instead of 5.50:1.
- The status bar keeps 24 pixels on both sides, the same as the top bar, so the two bars line up on the right edge.

### Version
- `VERSION` holds `0.6.11`; `Cargo.toml` keeps the first three numbers, `0.6.11`.

## 0.6.10 — 2026-12-12

### Settings page
- The whole page scrolls now. The height left out the language card, so the theme swatches and the reset card stopped short of the end in the default window.
- Scroll with the wheel, the arrow keys, Page Up and Page Down, or by dragging the page.
- The page is clipped to its own area, so a scrolled card no longer draws over the title bar, the sidebar or the status bar.
- Opening Settings starts at the top instead of 150 pixels down.

### Window
- The window stops at 1024x640, the smallest size where every page still fits.
- In a narrow window the RAM pill on the Library hero is left out instead of running over the buttons.

### Version
- `VERSION` holds `0.6.10`; `Cargo.toml` keeps the first three numbers, `0.6.10`.

## 0.6.9 — 2026-12-11

### Pack files
- A pack is now compared with its published file list, not only with its version number. The launcher kept a note of the version it had installed and trusted that note. When the files changed afterwards the note still said the pack was up to date, so the launcher started a mix of old and new files and the game could stop on a black screen. This happened on an instance that was first imported from Prism: a later Prism sync copied the Prism mods back over the pack.
- The check looks at every file of the pack: is it there, has it the right size, and has it the right content. It runs in the background at start, every five minutes, on "check for updates" and right before a pack starts. After the first check a file is read again only when its size or date changed.
- When files differ the pack shows Update Now, and only the files that differ are downloaded. A launch waits for that and starts the game when it is done. Settings that a pack marks as yours to keep stay as they are, and so do worlds.
- Without an answer from the server (offline, no code, an error) the game starts as before. A launch waits at most 20 seconds for the check.
- An instance that a pack installed no longer takes files or loader settings from Prism. "Check for updates" skips it; "Sync now" and copying the Prism profile again refuse and say why.

### Command line
- `--verify-pack <entry>` prints which files of an installed pack differ from the published one, without opening a window. Add `--repair` to download those files again.

### Version
- `VERSION` holds `0.6.9`; `Cargo.toml` keeps the same number.

## 0.6.8 — 2026-12-11

### Sidebar
- The launcher name and logo show once, in the title bar. The sidebar no longer repeats them, so the navigation list starts at the top of the sidebar and the space above it is used instead of left empty.

### Version
- `VERSION` holds `0.6.8`; `Cargo.toml` keeps the same number.

## 0.6.7 — 2026-12-11

### Window frame
- The pale edge around the window is gone. Windows keeps a band of about 7 pixels on each side of a window for its own frame, and it painted that band with its light grey frame brush. The launcher now paints the band itself in the bar colour, closed with a 1 px line in a warm shade, so the window has a thin edge in its own theme instead of a grey one.
- The window has a soft shadow again, so it sits on the desktop instead of lying flat on it. The rounded corners stay.
- The band is painted only in the frame, never over the picture, so the title bar and the sidebar still stay in place after a move or a size change.

### Version
- `VERSION` holds `0.6.7`; `Cargo.toml` keeps the same number.

## 0.6.6 — 2026-12-11

### Title bar after a move
- The bar no longer disappears when the window is dragged. Windows kept a strip of 66 pixels at the top of the window for its own frame layer and drew that strip over the title bar, so only old pixels stayed there. The launcher now switches that frame layer off, so every pixel of the window comes from the launcher itself.
- The whole window is now marked for a new copy after the frame is drawn, not before. Before this the copy that followed a move still held the pixels from before the move.
- The same holds after a size change.

### Version
- `VERSION` holds `0.6.6`; `Cargo.toml` keeps the same number.

## 0.6.5 — 2026-12-11

### Title bar
- The window name stops before the three buttons. When it does not fit it is cut short and closed with three dots, so it never runs under the buttons or past the edge of the window.
- At 1280 and 900 pixels wide the whole name shows. At 600, 480 and 360 pixels wide it is shortened. With no room at all the name is left out and only the icon stays. The buttons stay where they were and the bar keeps its height.

### Version
- `VERSION` holds `0.6.5`; `Cargo.toml` keeps the same number.

## 0.6.4 — 2026-12-11

### Status bar
- The status bar ends at the edge of the window now, also when the window is narrower than the sidebar plus 320 pixels. A text that does not fit between the 22 pixel margins is left out, so nothing runs into the edge or over the other text.
- On a window of 360 pixels wide the bar shows no text at all; from 480 pixels wide the totals stay visible and the shortcuts line waits for room.

### Version
- `VERSION` holds `0.6.4`; `Cargo.toml` keeps the same number.

## 0.6.3 — 2026-12-11

### Top bar
- The top bar is now always visible. Windows keeps the pixels of a window in its own surface and copies a frame only where it thinks the window changed. After the caption was removed the strip at the top could keep old pixels, so the bar seemed gone until something else repainted that strip. The launcher now asks for a full repaint after it shows the window and after every resize, maximize, restore and move.
- A page draws only inside its own rectangle. Scrolled content no longer shows above the top bar and no longer shines through it.
- On a narrow window the top bar leaves out the search field and the add button instead of drawing them over the title or outside the window. The status bar drops a text that no longer fits.

### Version
- `VERSION` holds `0.6.3`; `Cargo.toml` keeps the same number.
## 0.6.2 — 2026-12-11

### Update check
- A version now counts every number it has. `0.6.1` is older than `0.6.1.2`, and `0.6.1.9` is older than `0.6.1.10`. A missing number counts as zero, so `0.6.1` and `0.6.1.0` are the same release.
- Three, four or five numbers all work, and so does a suffix such as `0.6.2-beta`. A suffix makes that version older than the same number without it. No code change is needed for a longer number.
- The number in `VERSION` alone sets the update check, the file version of the executable and the version in the sidebar.

### Version
- `VERSION` holds the release number and may carry any count of numbers. `Cargo.toml` keeps the first three, because Cargo stops at three.

## 0.6.1.2 — 2026-12-11

### Window on start
- The window now stays hidden until the first complete frame is drawn, so no white or half-drawn window shows while the launcher starts.
- Frames are presented on the vertical blank instead of swapping without a wait, so a half-drawn frame no longer reaches the screen and the top bar no longer stays empty.

### Version
- The release version now lives in `VERSION`, which also sets the file version of the executable. `Cargo.toml` keeps three numbers because Cargo refuses four.

## 0.6.1.1 — 2026-12-11

### Window drag
- Moving the launcher by its own title bar no longer flickers and no longer closes the launcher. The move started inside a frame, so the system drew a second frame on top of the one being drawn; that half-drawn frame is what made the top bar disappear for a moment.
- The move now starts between frames. Dragging, double click, maximize, restore, minimize and close all still work.

### Crash report
- If the launcher hits an error, it now writes the error and its place to `crash.log` in the launcher data folder, and shows a small window with that path. Before this, a windowed build simply vanished without a message.

### Update check
- A version with four numbers is now read as newer than the same version with three, so this update is offered to 0.6.1. (For example `0.6.1.1` is newer than `0.6.1`.)

## 0.6.1 — 2026-12-11

### Update check without the GitHub API
- The newest release is read from the normal GitHub pages: the `releases/latest` redirect gives the tag, `releases.atom` gives the notes and `releases/expanded_assets/<tag>` gives the files. These pages are not part of the 60-per-hour API budget.
- The JSON API is now only a fallback, and it is still used for the Beta channel, which needs the prerelease flag.
- GitHub is checked at most once every three hours on start. The **Check updates** button always checks and resets the timer.
- A failed check no longer shows a stale "up to date". The card says **Could not check** and the sidebar says **Update check failed**.
- The Community tab uses the same pages, so a start costs no API requests at all.
- New `TOVIEIT_NET_TRACE=1` logs every request, and `TOVIEIT_NET_SIMULATE=403|offline` (debug builds only) fakes a limit or no network.

### Window on smaller screens
- The window keeps the size it had: the client area no longer grows when the OS caption is dropped, so the picture is no longer stretched and no band above the bar shows the desktop.
- The white frame around the window is painted in the launcher colours on Windows 11.
- The resize border no longer shows the desktop through it.
- In a short window the two bottom cards are left out, so the navigation list stays readable.
- In a narrow window the extra buttons in the action row are left out instead of running past the card edge.
- The news strip is no longer clipped at the wrong height.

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
