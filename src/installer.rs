//! Automatic Windows per-user installation into `%LOCALAPPDATA%\Programs\TovieITLauncher\`,
//! Start Menu shortcut creation with custom icon, and Settings -> Apps registration.

use crate::updater::CURRENT_VERSION;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const INSTALL_FOLDER_NAME: &str = "TovieITLauncher";
pub const INSTALLED_EXE_NAME: &str = "TovieIT-Social-Rejects-Launcher.exe";
pub const INSTALLED_ICO_NAME: &str = "launcher.ico";
pub const START_MENU_LNK_NAME: &str = "TovieIT Social Rejects Launcher.lnk";
pub const DISPLAY_NAME: &str = "TovieIT | Social Rejects Launcher";
pub const UNINSTALL_REG_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TovieITLauncher";

const EMBEDDED_ICO: &[u8] = include_bytes!("../assets/launcher.ico");

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub installed_exe: PathBuf,
    pub start_menu_lnk: PathBuf,
}

pub fn programs_install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
                .join("AppData")
                .join("Local")
        });
    base.join("Programs").join(INSTALL_FOLDER_NAME)
}

pub fn installed_exe_path() -> PathBuf {
    programs_install_dir().join(INSTALLED_EXE_NAME)
}

pub fn installed_ico_path() -> PathBuf {
    programs_install_dir().join(INSTALLED_ICO_NAME)
}

pub fn start_menu_shortcut_path() -> PathBuf {
    let appdata = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
                .join("AppData")
                .join("Roaming")
        });
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(START_MENU_LNK_NAME)
}

pub fn paths_equal_ci(a: &Path, b: &Path) -> bool {
    let na = a.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let nb = b.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    na.trim_end_matches('\\') == nb.trim_end_matches('\\')
}

pub fn is_running_from_dev_target(exe: &Path) -> bool {
    let lower = exe.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    lower.contains("\\target\\debug\\") || lower.contains("\\target\\release\\")
}

pub fn is_running_from_installed_location(exe: &Path) -> bool {
    let target_dir = programs_install_dir();
    exe.parent()
        .map(|p| paths_equal_ci(p, &target_dir))
        .unwrap_or(false)
}

/// Copies the executable (if needed) to `%LOCALAPPDATA%\Programs\TovieITLauncher\`,
/// drops `launcher.ico`, creates/updates the Windows Start Menu shortcut, and registers
/// the launcher in `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\TovieITLauncher`.
pub fn install_current_exe_to_programs(source_exe: &Path) -> Result<InstallResult, String> {
    let dir = programs_install_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create {}: {}", dir.display(), e))?;

    let target_exe = installed_exe_path();
    let target_ico = installed_ico_path();

    // Write custom multi-resolution .ico alongside executable
    let _ = fs::write(&target_ico, EMBEDDED_ICO);

    if !paths_equal_ci(source_exe, &target_exe) {
        let staged = dir.join(format!("{}.new", INSTALLED_EXE_NAME));
        fs::copy(source_exe, &staged).map_err(|e| {
            format!(
                "Could not copy launcher to {}: {}",
                staged.display(),
                e
            )
        })?;
        // Attempt atomic swap (if an older copy is still locked, try direct overwrite as fallback)
        if target_exe.exists() {
            let bak = dir.join(format!("{}.old", INSTALLED_EXE_NAME));
            let _ = fs::remove_file(&bak);
            if fs::rename(&target_exe, &bak).is_ok() {
                if let Err(e) = fs::rename(&staged, &target_exe) {
                    let _ = fs::rename(&bak, &target_exe);
                    let _ = fs::remove_file(&staged);
                    return Err(format!("Could not replace installed launcher: {}", e));
                }
                let _ = fs::remove_file(&bak);
            } else if let Err(e) = fs::copy(source_exe, &target_exe) {
                let _ = fs::remove_file(&staged);
                return Err(format!("Could not update installed launcher (is it running?): {}", e));
            } else {
                let _ = fs::remove_file(&staged);
            }
        } else {
            fs::rename(&staged, &target_exe)
                .map_err(|e| format!("Could not finalize installed launcher: {}", e))?;
        }
    }

    let lnk = start_menu_shortcut_path();
    create_start_menu_shortcut(&target_exe, &target_ico, &lnk)?;
    write_uninstall_registry(&dir, &target_exe, &target_ico)?;

    Ok(InstallResult {
        installed_exe: target_exe,
        start_menu_lnk: lnk,
    })
}

/// Ensures Start Menu shortcut, `.ico`, and Uninstall registry version stay current when
/// already running from `%LOCALAPPDATA%\Programs\TovieITLauncher\`.
pub fn refresh_installed_metadata_async() {
    std::thread::spawn(|| {
        let dir = programs_install_dir();
        let target_exe = installed_exe_path();
        let target_ico = installed_ico_path();
        if !target_exe.is_file() {
            return;
        }
        let _ = fs::write(&target_ico, EMBEDDED_ICO);
        let lnk = start_menu_shortcut_path();
        let _ = create_start_menu_shortcut(&target_exe, &target_ico, &lnk);
        let _ = write_uninstall_registry(&dir, &target_exe, &target_ico);
    });
}

/// If launched interactively from outside `%LOCALAPPDATA%\Programs\TovieITLauncher\` (e.g.
/// directly after downloading from GitHub Releases into Downloads), installs to Programs,
/// creates the Start Menu shortcut with custom icon, relaunches the installed copy, and
/// returns `true` so the caller exits immediately.
pub fn maybe_auto_install_and_relaunch() -> bool {
    #[cfg(not(windows))]
    {
        return false;
    }

    #[cfg(windows)]
    {
        let Ok(cur_exe) = std::env::current_exe() else {
            return false;
        };
        if is_running_from_dev_target(&cur_exe) {
            return false;
        }
        if is_running_from_installed_location(&cur_exe) {
            refresh_installed_metadata_async();
            return false;
        }

        match install_current_exe_to_programs(&cur_exe) {
            Ok(res) => {
                if Command::new(&res.installed_exe)
                    .arg("--just-installed")
                    .spawn()
                    .is_ok()
                {
                    return true;
                }
                false
            }
            Err(_) => false,
        }
    }
}

/// Removes Start Menu shortcut, Uninstall registry entry, and schedules removal of the
/// Programs folder after process exit (preserves `%LOCALAPPDATA%\TovieITSocialRejectsLauncher`
/// game instances & worlds).
pub fn uninstall_from_programs() -> Result<(), String> {
    let lnk = start_menu_shortcut_path();
    let _ = fs::remove_file(&lnk);
    delete_uninstall_registry();

    let dir = programs_install_dir();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let dir_s = dir.to_string_lossy().replace('"', "");
        let cmd = format!(
            "ping 127.0.0.1 -n 3 >nul & rmdir /s /q \"{}\"",
            dir_s
        );
        let _ = Command::new("cmd")
            .args(["/C", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_dir_all(&dir);
    }
    Ok(())
}

#[cfg(windows)]
fn create_start_menu_shortcut(
    target_exe: &Path,
    icon_file: &Path,
    lnk_path: &Path,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if let Some(parent) = lnk_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create Start Menu directory: {}", e))?;
    }

    let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let target_s = esc(target_exe);
    let work_s = esc(target_exe.parent().unwrap_or_else(|| Path::new(".")));
    let lnk_s = esc(lnk_path);
    let icon_loc = if icon_file.is_file() {
        format!("{},0", esc(icon_file))
    } else {
        format!("{},0", target_s)
    };

    let ps_script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $sc = $ws.CreateShortcut('{}'); \
         $sc.TargetPath = '{}'; \
         $sc.WorkingDirectory = '{}'; \
         $sc.Description = '{}'; \
         $sc.IconLocation = '{}'; \
         $sc.Save()",
        lnk_s, target_s, work_s, DISPLAY_NAME, icon_loc
    );

    let out = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps_script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to invoke PowerShell for shortcut creation: {}", e))?;

    if !out.status.success() {
        return Err(format!(
            "Start Menu shortcut creation failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn create_start_menu_shortcut(
    _target_exe: &Path,
    _icon_file: &Path,
    _lnk_path: &Path,
) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn write_uninstall_registry(
    install_dir: &Path,
    target_exe: &Path,
    icon_file: &Path,
) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_DWORD, REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn set_sz(hkey: HKEY, name: &str, value: &str) {
        let wn = wide(name);
        let wv = wide(value);
        let _ = RegSetValueExW(
            hkey,
            wn.as_ptr(),
            0,
            REG_SZ,
            wv.as_ptr() as *const u8,
            (wv.len() * 2) as u32,
        );
    }

    unsafe fn set_dword(hkey: HKEY, name: &str, value: u32) {
        let wn = wide(name);
        let bytes = value.to_le_bytes();
        let _ = RegSetValueExW(hkey, wn.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4);
    }

    let key_w = wide(UNINSTALL_REG_KEY);
    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, key_w.as_ptr(), &mut hkey) };
    if rc != 0 {
        return Err(format!("RegCreateKeyW failed with code {}", rc));
    }

    let icon_val = if icon_file.is_file() {
        icon_file.to_string_lossy().to_string()
    } else {
        format!("{},0", target_exe.to_string_lossy())
    };
    let uninstall_cmd = format!("\"{}\" --uninstall", target_exe.to_string_lossy());
    let size_kb = fs::metadata(target_exe)
        .map(|m| ((m.len() / 1024).max(1)) as u32)
        .unwrap_or(5000);

    unsafe {
        set_sz(hkey, "DisplayName", DISPLAY_NAME);
        set_sz(hkey, "DisplayVersion", CURRENT_VERSION);
        set_sz(hkey, "Publisher", "TovieIT");
        set_sz(hkey, "InstallLocation", &install_dir.to_string_lossy());
        set_sz(hkey, "DisplayIcon", &icon_val);
        set_sz(hkey, "UninstallString", &uninstall_cmd);
        set_sz(
            hkey,
            "URLInfoAbout",
            "https://github.com/GekkeTovie/tovieit-social-rejects-launcher",
        );
        set_dword(hkey, "NoModify", 1);
        set_dword(hkey, "NoRepair", 1);
        set_dword(hkey, "EstimatedSize", size_kb);
        RegCloseKey(hkey);
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_uninstall_registry(
    _install_dir: &Path,
    _target_exe: &Path,
    _icon_file: &Path,
) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn delete_uninstall_registry() {
    use windows_sys::Win32::System::Registry::{RegDeleteKeyW, HKEY_CURRENT_USER};
    let key_w: Vec<u16> = UNINSTALL_REG_KEY
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, key_w.as_ptr());
    }
}

#[cfg(not(windows))]
fn delete_uninstall_registry() {}

/// Icon that ships with the Linux desktop entry (256x256 PNG).
#[cfg(any(target_os = "linux", test))]
const LINUX_ICON_PNG: &[u8] = include_bytes!("../assets/launcher-icon-256.png");

/// Copies the launcher to `~/.local/bin`, writes the desktop entry and the
/// icon, so the app shows up in the menu without root rights.
#[cfg(target_os = "linux")]
pub fn install_linux_launcher(source_exe: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;

    let env = crate::paths::Env::from_process();
    let bin_dir = crate::paths::bin_dir_on(crate::paths::Platform::Linux, &env);
    fs::create_dir_all(&bin_dir)
        .map_err(|e| format!("Could not create {}: {}", bin_dir.display(), e))?;
    let target = bin_dir.join(crate::paths::LINUX_BIN_NAME);
    if !paths_equal_ci(source_exe, &target) {
        fs::copy(source_exe, &target)
            .map_err(|e| format!("Could not copy launcher to {}: {}", target.display(), e))?;
    }
    let mode = fs::metadata(&target)
        .map(|m| m.permissions().mode())
        .unwrap_or(0o644);
    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode | 0o755));

    let icon_dir = crate::paths::data_dir_on(crate::paths::Platform::Linux, &env)
        .parent()
        .map(|share| {
            share
                .join("icons")
                .join("hicolor")
                .join("256x256")
                .join("apps")
        })
        .unwrap_or_else(|| PathBuf::from("icons"));
    let _ = fs::create_dir_all(&icon_dir);
    let icon_path = icon_dir.join(format!("{}.png", crate::paths::LINUX_BIN_NAME));
    let _ = fs::write(&icon_path, LINUX_ICON_PNG);

    let desktop = crate::paths::desktop_file_on(crate::paths::Platform::Linux, &env);
    if let Some(parent) = desktop.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create {}: {}", parent.display(), e))?;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment=Launch and update StillBell, SocialRejectsSMP and Tonebox\nExec=\"{}\"\nIcon={}\nTerminal=false\nCategories=Game;Utility;\nStartupWMClass=TovieIT\n",
        DISPLAY_NAME,
        target.display(),
        icon_path.display()
    );
    fs::write(&desktop, entry)
        .map_err(|e| format!("Could not write {}: {}", desktop.display(), e))?;
    Ok(target)
}

/// Removes the Linux binary, desktop entry and icon; game data stays.
#[cfg(target_os = "linux")]
pub fn uninstall_linux_launcher() -> Result<(), String> {
    let env = crate::paths::Env::from_process();
    let bin = crate::paths::bin_dir_on(crate::paths::Platform::Linux, &env)
        .join(crate::paths::LINUX_BIN_NAME);
    let desktop = crate::paths::desktop_file_on(crate::paths::Platform::Linux, &env);
    let icon = crate::paths::data_dir_on(crate::paths::Platform::Linux, &env)
        .parent()
        .map(|share| {
            share
                .join("icons")
                .join("hicolor")
                .join("256x256")
                .join("apps")
                .join(format!("{}.png", crate::paths::LINUX_BIN_NAME))
        });
    for path in [Some(bin), Some(desktop), icon].into_iter().flatten() {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_linux_icon_is_a_png() {
        assert_eq!(&LINUX_ICON_PNG[..8], b"\x89PNG\r\n\x1a\n");
        assert!(LINUX_ICON_PNG.len() > 2000);
    }

    #[test]
    #[cfg(windows)]
    fn install_paths_are_well_formed_and_windows_safe() {
        let exe = installed_exe_path();
        assert!(exe.to_string_lossy().ends_with("TovieITLauncher\\TovieIT-Social-Rejects-Launcher.exe"));
        let lnk = start_menu_shortcut_path();
        let lnk_name = lnk.file_name().unwrap().to_string_lossy();
        assert!(!lnk_name.contains('|'));
        assert!(lnk_name.ends_with(".lnk"));
        assert!(EMBEDDED_ICO.len() > 1000);
        assert!(is_running_from_dev_target(Path::new(
            r"C:\Users\Test\Projects\launcher\target\release\tovieit-social-rejects-launcher.exe"
        )));
        assert!(!is_running_from_dev_target(Path::new(
            r"C:\Users\Test\Downloads\tovieit-social-rejects-launcher.exe"
        )));
    }
}
