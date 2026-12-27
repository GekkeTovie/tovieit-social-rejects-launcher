#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod artwork;
mod community;
mod display_guard;
mod http;
mod i18n;
mod installer;
mod mc_auth;
mod mc_engine;
mod mc_ping;
mod model;
mod nettrace;
mod news;
mod pack_updater;
mod paths;
mod release_source;
mod report;
mod window;
mod selftest;
mod theme;
mod titlebar;
mod tray;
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
    verify_pack: Option<String>,
    repair: bool,
    preview_update: bool,
    preview_devcode: bool,
    preview_feedback: bool,
    preview_patchnotes: bool,
    preview_community: bool,
    preview_settings: bool,
    preview_report: bool,
    lang: Option<String>,
    theme: Option<String>,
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
    let mut verify_pack = None;
    let mut repair = false;
    let mut preview_update = false;
    let mut preview_devcode = false;
    let mut preview_feedback = false;
    let mut preview_patchnotes = false;
    let mut preview_community = false;
    let mut preview_settings = false;
    let mut preview_report = false;
    let mut lang: Option<String> = None;
    let mut theme: Option<String> = None;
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
            "--verify-pack" => {
                if let Some(val) = args.get(i + 1) {
                    verify_pack = Some(val.clone());
                    i += 1;
                }
            }
            "--repair" => {
                repair = true;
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
            "--preview-report" => {
                preview_report = true;
            }
            "--lang" => {
                if let Some(val) = args.get(i + 1) {
                    lang = Some(val.clone());
                    i += 1;
                }
            }
            "--theme" => {
                if let Some(val) = args.get(i + 1) {
                    theme = Some(val.clone());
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
        verify_pack,
        repair,
        preview_update,
        preview_devcode,
        preview_feedback,
        preview_patchnotes,
        preview_community,
        preview_settings,
        preview_report,
        lang,
        theme,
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

/// `--verify-pack <entry>` compares an installed pack with its published manifest and
/// prints which files differ; with `--repair` it downloads those again. No window is
/// opened. Exit code 0 means the files match (or were repaired), 1 that they differ.
fn run_verify_pack(entry_id: &str, repair: bool) -> i32 {
    let saved = crate::model::load_saved_state();
    let Some(entry) = saved
        .entries
        .iter()
        .find(|e| e.id.eq_ignore_ascii_case(entry_id))
    else {
        eprintln!("Entry '{}' not found.", entry_id);
        return 2;
    };
    let (Some(url), Some(profile)) = (entry.pack_manifest_url.as_deref(), &entry.minecraft) else {
        eprintln!("Entry '{}' is not installed from an online pack.", entry.name);
        return 2;
    };
    let game_dir = PathBuf::from(&profile.game_dir);
    let dev_code = if entry.is_stillbell() {
        saved.config.stillbell_dev_code.clone()
    } else {
        None
    };
    let check = pack_updater::check_pack_blocking(
        entry.id.clone(),
        url,
        Some(&game_dir),
        dev_code.as_deref(),
    );
    let Some(manifest) = check.manifest else {
        eprintln!(
            "Could not read the pack manifest: {}",
            check.error.unwrap_or_else(|| "unknown error".to_string())
        );
        return 2;
    };
    let drift = match pack_updater::pack_drift(&manifest, &game_dir) {
        Ok(drift) => drift,
        Err(err) => {
            eprintln!("Pack check failed: {}", err);
            return 2;
        }
    };
    let differs: Vec<String> = drift
        .changed
        .iter()
        .map(|(path, why)| format!("{} ({})", path, why))
        .collect();
    let mut out = serde_json::json!({
        "entry": entry.name,
        "pack_version": manifest.version,
        "installed_version": check.local_version,
        "manifest_files": manifest.files.len(),
        "in_sync": differs.is_empty(),
        "differs": differs,
        "not_in_pack": drift.stale,
    });
    let mut code = if differs.is_empty() { 0 } else { 1 };
    if repair {
        // A newer pack can need another loader or Java, which only the launcher's
        // own update installs. Here the installed version is put right again.
        if check.local_version.as_deref() != Some(manifest.version.as_str()) {
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            eprintln!(
                "Not repaired: pack {} is not the installed version. Use Update in the launcher.",
                manifest.version
            );
            return 2;
        }
        match pack_updater::repair_pack_files_blocking(&manifest, &game_dir, dev_code.as_deref()) {
            Ok((downloaded, removed)) => {
                out["repaired"] = serde_json::json!({ "downloaded": downloaded, "removed": removed });
                code = 0;
            }
            Err(err) => {
                println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
                eprintln!("Repair failed: {}", err);
                return 2;
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    code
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
pub(crate) fn find_miniquad_hwnd() -> windows_sys::Win32::Foundation::HWND {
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

/// Brings the already shown launcher window to the front without changing its
/// placement or maximized state.
#[cfg(windows)]
fn bring_window_to_front() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, SetForegroundWindow, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    unsafe {
        let hwnd = find_miniquad_hwnd();
        if !hwnd.is_null() {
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

fn window_conf() -> Conf {
    #[cfg(all(windows, feature = "stillbell-upgrade-fixture"))]
    if let Some(result) = std::env::var_os("TOVIEIT_STILLBELL_FIXTURE_RESULT") {
        std::process::exit(crate::ui::stillbell_upgrade_fixture::run_restarted(
            &PathBuf::from(result),
        ));
    }
    let cli = parse_cli();
    if let Some(id) = &cli.dry_run_launch {
        let code = run_dry_run_launch(id);
        std::process::exit(code);
    }
    if let Some(id) = &cli.verify_pack {
        let code = run_verify_pack(id, cli.repair);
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
    let saved_window = if automated {
        None
    } else {
        crate::model::load_saved_window_geometry()
    };
    let (window_width, window_height) = crate::window::initial_client_size(saved_window.as_ref());
    Conf {
        window_title: WINDOW_TITLE.to_owned(),
        window_width: window_width as i32,
        window_height: window_height as i32,
        window_resizable: true,
        // Keep the process DPI-unaware so Windows virtualises the whole window in
        // one coordinate space at 100%, 125% and 150% scaling. Mouse coordinates
        // and the drawn client area stay aligned; miniquad has no per-monitor DPI
        // change handler, so becoming DPI-aware could mix two coordinate spaces.
        high_dpi: false,
        sample_count: 4,
        icon: Some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/launcher-icon-16.rgba"),
            medium: *include_bytes!("../assets/launcher-icon-32.rgba"),
            big: *include_bytes!("../assets/launcher-icon-64.rgba"),
        }),
        platform: miniquad::conf::Platform {
            // Present on the vertical blank. With a swap interval of zero the
            // compositor sometimes picked up the window while the frame was still
            // being drawn, so the title bar area stayed empty until something else
            // forced a repaint. Waiting for the blank costs nothing at this frame
            // rate and every presented frame is complete.
            swap_interval: Some(1),
            // Matches StartupWMClass=TovieIT in the installed desktop entries.
            linux_wm_class: "TovieIT",
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Writes the error and its place to `crash.log` and returns that path.
fn write_crash_log(
    folder: &std::path::Path,
    place: &str,
    message: &str,
) -> std::path::PathBuf {
    let _ = std::fs::create_dir_all(folder);
    let path = folder.join("crash.log");
    let _ = std::fs::write(&path, format!("{}\n{}\n", place, message));
    path
}

/// Shows an error a person can act on and writes it to `crash.log`.
///
/// Without this a panic only printed to a console that a windowed build does
/// not have, so the launcher simply vanished.
fn install_panic_report() {
    std::panic::set_hook(Box::new(|info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown error".to_string());
        let place = info
            .location()
            .map(|at| format!("{}:{}", at.file(), at.line()))
            .unwrap_or_else(|| "unknown place".to_string());
        let path = write_crash_log(&crate::paths::data_dir(), &place, &message);
        eprintln!("panic at {place}: {message}");
        show_error_box(&message, &path);
    }));
}

#[cfg(windows)]
fn show_error_box(message: &str, log: &std::path::Path) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let widen = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let body = widen(&format!(
        "The launcher hit an error and must close.\n\n{}\n\nDetails are written to:\n{}",
        message,
        log.display()
    ));
    let title = widen("TovieIT Launcher");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_error_box(message: &str, log: &std::path::Path) {
    eprintln!("{}\nThe full error is in {}", message, log.display());
}

pub(crate) const WINDOW_TITLE: &str = "TovieIT | Social Rejects Launcher";

#[cfg(windows)]
struct SingleInstanceGuard {
    handle: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
struct SingleInstanceGuard;

#[cfg(windows)]
fn acquire_named_mutex(name: &str) -> Option<SingleInstanceGuard> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
        if handle.is_null() {
            // Could not create the mutex: let the launcher start rather than block it.
            return Some(SingleInstanceGuard { handle });
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return None;
        }
        Some(SingleInstanceGuard { handle })
    }
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    acquire_named_mutex("Local\\TovieIT-Social-Rejects-Launcher")
}

#[cfg(not(windows))]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

#[cfg(windows)]
fn focus_existing_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };
    let title: Vec<u16> = WINDOW_TITLE.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn focus_existing_window() {}

fn runs_headless_cli() -> bool {
    // The upgrade fixture runs beside any launcher that is already open and must
    // not be stopped by its single-instance mutex.
    #[cfg(all(windows, feature = "stillbell-upgrade-fixture"))]
    if std::env::var_os("TOVIEIT_STILLBELL_FIXTURE_RESULT").is_some() {
        return true;
    }
    std::env::args().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "--screenshot"
                | "--self-test"
                | "--dry-run-launch"
                | "--verify-pack"
                | "--linux-check"
                | "--install"
                | "--install-only"
                | "--uninstall"
                | "--install-linux"
                | "--uninstall-linux"
        )
    })
}

fn main() {
    install_panic_report();
    // `--linux-check` must work without a window, so it runs before macroquad starts.
    if std::env::args().any(|arg| arg == "--linux-check") {
        std::process::exit(run_linux_check());
    }
    #[cfg(target_os = "linux")]
    if std::env::args().any(|arg| arg == "--install-linux") {
        let exe = std::env::current_exe().unwrap_or_default();
        match crate::installer::install_linux_launcher(&exe) {
            Ok(path) => {
                println!("Installed launcher: {}", path.display());
                println!("Desktop entry: {}", crate::paths::desktop_file_on(
                    crate::paths::Platform::Linux,
                    &crate::paths::Env::from_process()
                ).display());
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Install failed: {}", err);
                std::process::exit(1);
            }
        }
    }
    #[cfg(target_os = "linux")]
    if std::env::args().any(|arg| arg == "--uninstall-linux") {
        match crate::installer::uninstall_linux_launcher() {
            Ok(()) => {
                println!("Removed the launcher, desktop entry and icon. Game files stay.");
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("Uninstall failed: {}", err);
                std::process::exit(1);
            }
        }
    }
    let _single_instance = if runs_headless_cli() {
        None
    } else {
        match acquire_single_instance() {
            Some(guard) => Some(guard),
            None => {
                focus_existing_window();
                std::process::exit(0);
            }
        }
    };
    macroquad::Window::from_config(window_conf(), app_main());
}

/// Reports the system, the folders the launcher uses and the libraries it needs.
/// Exit code 0 means: this machine can run the launcher.
#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::acquire_named_mutex;
    use super::write_crash_log;

    #[cfg(windows)]
    #[test]
    fn a_named_mutex_blocks_a_second_launcher() {
        let name = format!("Local\\TovieIT-Launcher-test-{}", std::process::id());
        let first = acquire_named_mutex(&name).expect("first instance acquires mutex");
        assert!(acquire_named_mutex(&name).is_none(), "second instance is refused");
        drop(first);
        assert!(acquire_named_mutex(&name).is_some(), "mutex is free after exit");
    }

    #[test]
    fn the_crash_log_holds_the_error_and_its_place() {
        let folder = std::env::temp_dir().join("tovieit-crash-log-test");
        let _ = std::fs::remove_dir_all(&folder);
        let path = write_crash_log(&folder, "src/example.rs:12", "it broke");
        assert_eq!(path, folder.join("crash.log"));
        let text = std::fs::read_to_string(&path).expect("crash log is written");
        assert!(text.contains("src/example.rs:12"), "place is in the log: {text}");
        assert!(text.contains("it broke"), "message is in the log: {text}");
        let _ = std::fs::remove_dir_all(&folder);
    }
}

fn run_linux_check() -> i32 {
    let platform = crate::paths::Platform::current();
    println!(
        "TovieIT | Social Rejects Launcher {}",
        crate::updater::CURRENT_VERSION
    );
    println!(
        "system: {} / {} / {}",
        platform.name(),
        std::env::consts::OS,
        std::env::consts::ARCH
    );

    #[cfg(unix)]
    if let Ok(release) = std::fs::read_to_string("/etc/os-release") {
        for line in release.lines() {
            if line.starts_with("PRETTY_NAME=") || line.starts_with("ID=") || line.starts_with("VERSION_ID=") || line.starts_with("ID_LIKE=") {
                println!("{}", line.trim_matches('"'));
            }
        }
    }
    if let Ok(rustc) = std::process::Command::new("rustc").arg("--version").output() {
        let text = String::from_utf8_lossy(&rustc.stdout).trim().to_string();
        if !text.is_empty() {
            println!("rustc: {}", text);
        }
    }

    let data = crate::paths::data_dir();
    let config = crate::paths::config_dir();
    let cache = crate::paths::cache_dir();
    let bin = crate::paths::bin_dir();
    println!("data dir:   {}", data.display());
    println!("config dir: {}", config.display());
    println!("cache dir:  {}", cache.display());
    println!("bin dir:    {}", bin.display());
    println!(
        "desktop file: {}",
        crate::paths::desktop_file_on(platform, &crate::paths::Env::from_process()).display()
    );

    let mut ok = true;
    for (name, dir) in [("data", &data), ("config", &config), ("cache", &cache)] {
        let writable = std::fs::create_dir_all(dir).is_ok()
            && std::fs::write(dir.join(".tovieit-write-test"), b"ok").is_ok();
        let _ = std::fs::remove_file(dir.join(".tovieit-write-test"));
        println!("{} dir writable: {}", name, writable);
        ok &= writable;
    }

    #[cfg(target_os = "linux")]
    {
        let libs = [
            "libGL.so.1",
            "libX11.so.6",
            "libXi.so.6",
            "libxkbcommon.so.0",
            "libasound.so.2",
            "libdl.so.2",
            "libpthread.so.0",
        ];
        let mut loaded: Vec<String> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(out) = std::process::Command::new("ldd").arg(&exe).output() {
                loaded = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(|line| line.trim().to_string())
                    .collect();
            }
        }
        for lib in libs {
            let found = loaded.iter().any(|line| line.contains(lib) && !line.contains("not found"))
                || ["/usr/lib", "/usr/lib64", "/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu"]
                    .iter()
                    .any(|dir| std::path::Path::new(dir).join(lib).exists());
            println!("library {}: {}", lib, if found { "found" } else { "MISSING" });
            ok &= found;
        }
        let opener = ["xdg-open", "gio"].iter().any(|cmd| {
            std::process::Command::new("sh")
                .args(["-c", &format!("command -v {}", cmd)])
                .output()
                .map(|out| out.status.success())
                .unwrap_or(false)
        });
        println!("link opener (xdg-open or gio): {}", if opener { "found" } else { "MISSING" });
        ok &= opener;
        let graphics = std::env::var("DISPLAY").map(|d| !d.trim().is_empty()).unwrap_or(false)
            || std::env::var("WAYLAND_DISPLAY")
                .map(|d| !d.trim().is_empty())
                .unwrap_or(false);
        println!("graphics session (DISPLAY or WAYLAND_DISPLAY): {}", if graphics { "yes" } else { "no" });
    }

    println!("result: {}", if ok { "ok" } else { "missing something" });
    if ok { 0 } else { 1 }
}

async fn app_main() {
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
    if let Some(mode) = &cli.theme {
        crate::theme::palette::set_mode(crate::theme::resolve_theme(mode));
    }
    // The launcher keeps its own session log for report forms. Normal runs and
    // the report preview write it; other automated runs leave the disk alone.
    if !automated || cli.preview_report {
        let facts = crate::report::ReportData::collect_system();
        crate::report::log_session_start(&facts);
    }
    if cli.just_installed {
        app.push_toast(
            crate::i18n::t("toast_installed_programs"),
            crate::theme::palette::active().online,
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
    } else if cli.preview_report {
        app.open_report_preview("HDR colours look washed out in fullscreen");
    }
    let mut self_test = cli.self_test_path.as_ref().map(|_| SelfTestRunner::new(&app));
    let mut title_bar = titlebar::TitleBar::new();
    if titlebar::enabled() {
        title_bar.load_icon();
    }
    let mut window_tracker = crate::window::WindowTracker::new(if automated {
        None
    } else {
        app.config.window.clone()
    });

    let mut frame_count: u32 = 0;
    let mut window_positioned = false;
    let mut window_shown = false;
    let mut tray: Option<tray::Tray> = None;

    prevent_quit();

    loop {
        if is_quit_requested() || tray::quit_requested() {
            if !automated {
                if let Some(geometry) = window_tracker.current() {
                    app.set_window_geometry(geometry);
                }
                crate::window::log_window_trace("window exit");
            }
            if let Some(t) = tray.as_mut() {
                t.stop();
            }
            break;
        }

        if !window_positioned {
            if automated {
                lower_window_without_focus();
            } else {
                // Keep the window out of sight until the first frame is complete.
                // Windows shows a new window at once, so without this the desktop
                // shows a white, half-drawn launcher for the first frames.
                #[cfg(windows)]
                window::hide_until_first_frame(find_miniquad_hwnd());
            }
            window::apply_startup_geometry(if automated {
                None
            } else {
                app.config.window.as_ref()
            });
            window_positioned = true;
        }

        let dt = if automated { 1.0 / 60.0 } else { get_frame_time() };
        let scripted = self_test.as_mut().map(|st| st.next_input());

        app.update_simulation(dt, scripted);
        if crate::updater::take_restart_request() {
            if !automated {
                if let Some(geometry) = window_tracker.current() {
                    app.set_window_geometry(geometry);
                }
                crate::window::log_window_trace("window exit for update");
            }
            if let Some(t) = tray.as_mut() {
                t.stop();
            }
            break;
        }
        if titlebar::enabled() {
            titlebar::apply_camera();
        }
        app.draw(&fonts, &assets, !automated);
        if titlebar::enabled() {
            // The bar is drawn last, in screen space, so it stays on top.
            crate::ui::clear_clips();
            set_default_camera();
            title_bar.draw(&fonts);
        }

        if !window_shown {
            // The first frame is complete: show the window now. A saved
            // maximized window is revealed maximized; it never becomes
            // borderless or fullscreen.
            if !automated {
                let maximized = app
                    .config
                    .window
                    .as_ref()
                    .map(|g| g.maximized)
                    .unwrap_or(false);
                window::reveal_window(maximized);
                bring_window_to_front();
                crate::window::log_window_trace("window startup");
            }
            window_shown = true;
        }

        if !automated && window_shown && tray.is_none() {
            tray = tray::Tray::start();
        }

        if !automated {
            // The startup guard restores a placement that a window manager
            // changed right after showing; don't save that transient geometry.
            let guarding = window_shown && window::maintain_startup_placement();
            if !guarding {
                if let Some(geometry) = window_tracker.poll(get_time()) {
                    app.set_window_geometry(geometry);
                    crate::window::log_window_trace("window changed");
                }
            }
        }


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

        next_frame().await;
    }

    if let Some(mut t) = tray {
        t.stop();
    }
}
