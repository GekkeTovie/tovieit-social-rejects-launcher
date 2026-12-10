# TovieIT completion lessons

## 2026-12-10 — Linux port of the Social Rejects Launcher

**Trigger:** porting a Windows desktop app (macroquad/miniquad) to Ubuntu, Debian and Arch.

**What to do next time:** test with the *runtime* packages, not only the build packages.
A headless run under `xvfb-run` with `LIBGL_ALWAYS_SOFTWARE=1` exposes three things that
`cargo build` never shows: miniquad needs `libxkbcommon0`/`libxkbcommon` at start, `xvfb-run`
needs `xauth`, and text renders as smears without a font (`fonts-dejavu-core`/`ttf-dejavu`).
Also: `std::fs::copy` keeps the file time on Windows but not on Unix, so any "did this change?"
check that compares timestamps fails forever on Linux — call `File::set_times` after the copy.

**Evidence:** container runs in `packaging/linux/container-check.sh`; commit `da7bb06` with
38 tests green on Ubuntu, Debian 12 and Arch, and one screenshot per distro.

## 2026-12-10 — Custom title bar in macroquad

**Trigger:** drawing your own window chrome in macroquad (frameless window, shifted scene).

**What to do next time:** three macroquad rules cost a build each. (1) `Camera2D::from_display_rect`
gives a y-up scene on the screen, because `set_camera` flips `zoom.y` only when there is no render
target — use `zoom: vec2(2/w, 2/h)` with `target.y = h/2 - offset` for a y-down screen camera.
(2) The camera is applied when the batch is flushed, so a screen-space overlay drawn before
`set_camera` moves with the scene: draw it after `set_default_camera()`. (3) `quad_gl.scissor` is in
window pixels, not world units, so add the scene offset to the clip rect.

**Evidence:** `src/titlebar.rs`; screenshots `%TEMP%\titlebar-4.png` and `titlebar-final.png`;
button test with posted Windows messages (minimize, maximize, restore, double click, close).

## 2026-12-10 — Releasing 0.6.0 on the project's own GitHub

**Trigger:** shipping a launcher release with Windows and Linux assets.

**What to do next time:** push the tag first and let `release.yml` build and publish the Windows
exe, then add the Linux files with `gh release upload` and set the title and notes with
`gh release edit --notes-file`. A manual release made before the tag gets its body overwritten by
the workflow. Also: `sed` on a Windows checkout of `Cargo.toml` keeps a trailing `\r`, so every
script that reads the version needs `| tr -d '\r'` — a stray CR ended up in the asset file names.

**Evidence:** release v0.6.0 (tag and merge commit `750f392`), fix commit `67ada5d`, and the
downloaded assets match their `.sha256` files.
