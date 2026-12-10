#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod artwork;
mod community;
mod i18n;
mod installer;
mod mc_auth;
mod mc_engine;
mod mc_ping;
mod model;
mod news;
mod pack_updater;
mod selftest;
mod theme;
mod ui;
mod updater;

use crate::artwork::StillBellAssets;
use crate::mc_auth::demo_placeholder_account;
use crate::mc_engine::{
    build_launch_spec, inspect_profile_readiness, sanitize_log_line,
};
use crate::model::default_entries;
use crate::selftest::SelfTestRunner;
use crate::theme::Fonts;
use crate::ui::LauncherApp;
use macroquad::prelude::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};

static PREV_FOREGROUND_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Debug, Clone)]
struct CliOptions {
    screenshot_path: Option<PathBuf>,
    self_test_path: Option<PathBuf>,
    dry_run_launch: Option<String>,
    preview_update: bool,
    preview_devcode: bool,
    preview_feedback: bool,
    preview_patchnotes: bool,
    preview_community: bool,
    preview_settings: bool,
    lang: Option<String>,
    install_only: bool,
    uninstall: bool,
    no_self_install: bool,
    just_installed: bool,
}

fn parse_cli() -> CliOptions {
    let args: Vec<String> = std::env::args().collect();
    let mut screenshot_path = None;
    let mut self_test_path = None;
    let mut dry_run_launch = None;
    let mut preview_update = false;
    let mut preview_devcode = false;
    let mut preview_feedback = false;
    let mut preview_patchnotes = false;
    let mut preview_community = false;
    let mut preview_settings = false;
    let mut lang: Option<String> = None;
    let mut install_only = false;
    let mut uninstall = false;
    let mut no_self_install = false;
    let mut just_installed = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                if let Some(val) = args.get(i + 1) {
                    screenshot_path = Some(PathBuf::from(val));
                    i += 1;
                }
            }
            "--self-test" => {
                if let Some(val) = args.get(i + 1) {
                    self_test_path = Some(PathBuf::from(val));
                    i += 1;
                }
            }
            "--dry-run-launch" => {
                if let Some(val) = args.get(i + 1) {
                    dry_run_launch = Some(val.clone());
                    i += 1;
                }
            }
            "--preview-update" => {
                preview_update = true;
            }
            "--preview-devcode" => {
                preview_devcode = true;
            }
            "--preview-feedback" => {
                preview_feedback = true;
            }
            "--preview-patchnotes" => {
                preview_patchnotes = true;
            }
            "--preview-community" => {
                preview_community = true;
            }
            "--preview-settings" => {
                preview_settings = true;
            }
            "--lang" => {
                if let Some(val) = args.get(i + 1) {
                    lang = Some(val.clone());
                    i += 1;
                }
            }
            "--install" | "--install-only" => {
                install_only = true;
            }
            "--uninstall" => {
                uninstall = true;
            }
            "--no-self-install" => {
                no_self_install = true;
            }
            "--just-installed" => {
                just_installed = true;
            }
            _ => {}
        }
        i += 1;
    }
    CliOptions {
        screenshot_path,
        self_test_path,
        dry_run_launch,
        preview_update,
        preview_devcode,
        preview_feedback,
        preview_patchnotes,
        preview_community,
        preview_settings,
        lang,
        install_only,
        uninstall,
        no_self_install,
        just_installed,
    }
}

fn run_dry_run_launch(entry_id: &str) -> i32 {
    let saved = crate::model::load_saved_state();
    let entries = if saved.entries.is_empty() {
        default_entries(true)
    } else {
        saved.entries
    };
    let Some(entry) = entries.iter().find(|e| e.id.eq_ignore_ascii_case(entry_id)) else {
        eprintln!("Entry '{}' not found.", entry_id);
        return 1;
    };
    let Some(profile) = &entry.minecraft else {
        eprintln!("Entry '{}' is not a Minecraft profile.", entry.name);
        return 1;
    };
    let readiness = inspect_profile_readiness(profile);
    let account = demo_placeholder_account();
    match build_launch_spec(profile, &account.to_launch_account()) {
        Ok(spec) => {
            let safe_game_args: Vec<String> = spec
                .game_args
                .iter()
                .enumerate()
                .map(|(idx, a)| {
                    if idx > 0 && spec.game_args[idx - 1] == "--accessToken" {
                        "[REDACTED]".to_string()
                    } else {
                        sanitize_log_line(a)
                    }
                })
                .collect();
            let out = serde_json::json!({
                "entry": entry.name,
                "ready": readiness.ready_to_launch(),
                "summary": readiness.summary_line,
                "active_mods": readiness.active_mods,
                "worlds": readiness.worlds.len(),
                "resource_packs": readiness.resource_packs,
                "libraries_resolved": spec.classpath.len(),
                "libraries_missing": readiness.libraries_missing,
                "patched_client_ready": readiness.patched_client_ready,
                "asset_index_ready": readiness.asset_index_ready,
                "java_exe": spec.java_exe.to_string_lossy(),
                "main_class": spec.main_class,
                "jvm_args": spec.jvm_args,
                "game_args": safe_game_args,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            0
        }
        Err(err) => {
            eprintln!("Dry-run launch failed: {}", err);
            1
        }
    }
}

#[cfg(windows)]
fn record_previous_foreground_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe {
        let hwnd = GetForegroundWindow();
        PREV_FOREGROUND_HWND.store(hwnd as isize, Ordering::SeqCst);
    }
}

#[cfg(not(windows))]
fn record_previous_foreground_window() {}

#[cfg(windows)]
fn find_miniquad_hwnd() -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible,
    };

    struct FindData {
        pid: u32,
        preferred: HWND,
        fallback: HWND,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let data = &mut *(lparam as *mut FindData);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == data.pid {
            let mut buf = [0u16; 64];
            let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                let cls = String::from_utf16_lossy(&buf[..len as usize]);
                if cls == "MINIQUADAPP" {
                    data.preferred = hwnd;
                    return 0;
                }
            }
            if data.fallback.is_null() && IsWindowVisible(hwnd) != 0 {
                data.fallback = hwnd;
            }
        }
        1
    }

    unsafe {
        let mut data = FindData {
            pid: GetCurrentProcessId(),
            preferred: std::ptr::null_mut(),
            fallback: std::ptr::null_mut(),
        };
        EnumWindows(Some(enum_cb), &mut data as *mut FindData as LPARAM);
        if !data.preferred.is_null() {
            data.preferred
        } else {
            data.fallback
        }
    }
}

#[cfg(windows)]
fn lower_window_without_focus() {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    unsafe {
        let hwnd = find_miniquad_hwnd();
        if !hwnd.is_null() {
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let prev = PREV_FOREGROUND_HWND.load(Ordering::SeqCst) as HWND;
            if !prev.is_null() && prev != hwnd {
                let _ = SetForegroundWindow(prev);
            }
        }
    }
}

#[cfg(not(windows))]
fn lower_window_without_focus() {}

/// Ensures the interactive launcher window is restored, visible, and brought cleanly to the front.
#[cfg(windows)]
fn bring_window_to_front() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };

    unsafe {
        let hwnd = find_miniquad_hwnd();
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            SetWindowPos(
                hwnd,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn bring_window_to_front() {}

/// Waits for the desktop compositor's next frame. Together with a swap interval of
/// zero this paces the launcher without stalling inside SwapBuffers.
#[cfg(windows)]
fn wait_for_compositor() {
    use windows_sys::Win32::Graphics::Dwm::DwmFlush;
    unsafe {
        DwmFlush();
    }
}

#[cfg(not(windows))]
fn wait_for_compositor() {}

fn window_conf() -> Conf {
    let cli = parse_cli();
    if let Some(id) = &cli.dry_run_launch {
        let code = run_dry_run_launch(id);
        std::process::exit(code);
    }
    if cli.install_only {
        let cur = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
        match installer::install_current_exe_to_programs(&cur) {
            Ok(res) => {
                println!(
                    "Installed: {} (Start Menu: {})",
                    res.installed_exe.display(),
                    res.start_menu_lnk.display()
                );
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Install failed: {}", err);
                std::process::exit(1);
            }
        }
    }
    if cli.uninstall {
        let _ = installer::uninstall_from_programs();
        std::process::exit(0);
    }
    let automated = cli.screenshot_path.is_some() || cli.self_test_path.is_some();
    if !automated && !cli.no_self_install && !cli.just_installed {
        if installer::maybe_auto_install_and_relaunch() {
            std::process::exit(0);
        }
    }
    if automated {
        record_previous_foreground_window();
    }
    Conf {
        window_title: "TovieIT | Social Rejects Launcher".to_owned(),
        window_width: 1280,
        window_height: 760,
        window_resizable: true,
        high_dpi: false,
        sample_count: 4,
        icon: Some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/launcher-icon-16.rgba"),
            medium: *include_bytes!("../assets/launcher-icon-32.rgba"),
            big: *include_bytes!("../assets/launcher-icon-64.rgba"),
        }),
        platform: miniquad::conf::Platform {
            // Swap without waiting for vblank and pace on the compositor instead.
            // Waiting inside SwapBuffers lets the driver show the freshly cleared
            // back buffer right after the next frame starts, which flashes the window.
            swap_interval: Some(0),
            ..Default::default()
        },
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let cli = parse_cli();
    let automated = cli.screenshot_path.is_some() || cli.self_test_path.is_some();
    let fonts = Fonts::load();
    let assets = StillBellAssets::load();
    let mut app = LauncherApp::new(!automated);
    // The saved setting decides the language; "system" follows Windows.
    crate::i18n::set_language(&crate::i18n::resolve(&app.config.language));
    app.refresh_language_texts();
    if let Some(code) = &cli.lang {
        crate::i18n::set_language(&crate::i18n::resolve(code));
        app.config.language = code.clone();
        app.refresh_language_texts();
    }
    if cli.just_installed {
        app.push_toast(
            crate::i18n::t("toast_installed_programs"),
            crate::theme::palette::ONLINE,
        );
    }
    if cli.preview_update {
        app.open_preview_update_modal();
    } else if cli.preview_devcode {
        app.open_dev_code_modal(Some(crate::i18n::t("devcode_modal_intro")));
    } else if cli.preview_feedback {
        app.open_feedback_modal();
    } else if cli.preview_patchnotes {
        app.open_patch_notes_modal(0);
    } else if cli.preview_community {
        app.open_community_tab();
    } else if cli.preview_settings {
        app.open_settings_tab();
    }
    let mut self_test = cli.self_test_path.as_ref().map(|_| SelfTestRunner::new(&app));

    let mut frame_count: u32 = 0;
    let mut window_positioned = false;

    prevent_quit();

    loop {
        if is_quit_requested() {
            std::process::exit(0);
        }

        if !window_positioned {
            if automated {
                lower_window_without_focus();
            } else {
                bring_window_to_front();
            }
            window_positioned = true;
        }

        let dt = if automated { 1.0 / 60.0 } else { get_frame_time() };
        let scripted = self_test.as_mut().map(|st| st.next_input());

        app.update_simulation(dt, scripted);
        app.draw(&fonts, &assets, !automated);

        if let Some(st) = &mut self_test {
            st.observe(&app);
            if st.is_finished() {
                if let Some(out_path) = &cli.self_test_path {
                    if let Err(err) = st.write_report(&app, out_path) {
                        eprintln!("Failed to write self-test report: {}", err);
                        std::process::exit(1);
                    }
                }
                if cli.screenshot_path.is_none() || frame_count >= 120 {
                    std::process::exit(0);
                }
            }
        }

        frame_count += 1;

        if let Some(shot_path) = &cli.screenshot_path {
            if frame_count == 120 {
                let img = get_screen_data();
                if let Some(parent) = shot_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                }
                img.export_png(shot_path.to_string_lossy().as_ref());
                if cli.self_test_path.is_none()
                    || self_test.as_ref().map_or(true, |s| s.is_finished())
                {
                    std::process::exit(0);
                }
            }
        }

        wait_for_compositor();
        next_frame().await;
    }
}
