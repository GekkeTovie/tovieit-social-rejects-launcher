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
