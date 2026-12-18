//! Where the launcher keeps its files on each system.
//!
//! Windows keeps the old layout: `%LOCALAPPDATA%\TovieITSocialRejectsLauncher`.
//! Linux follows the XDG base directory spec: data (game files, runtime) in
//! `$XDG_DATA_HOME` (default `~/.local/share`), config (`library.json`) in
//! `$XDG_CONFIG_HOME` (default `~/.config`), cache in `$XDG_CACHE_HOME`.
//! macOS uses `~/Library/Application Support`.
//!
//! The core is a pure function of a platform plus environment values, so a
//! Windows machine can test the Linux and macOS results too.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Folder name used for the launcher's own files on every system.
pub const APP_DIR: &str = "TovieITSocialRejectsLauncher";

/// Writes a small state file atomically: a sibling temp file is written and
/// flushed to disk first, then renamed over the target.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state");
    let tmp = parent.join(format!(".{}.tmp-{}", name, std::process::id()));
    let result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
/// Binary name of the packaged Linux launcher in `~/.local/bin` and `/usr/bin`.
pub const LINUX_BIN_NAME: &str = "tovieit-social-rejects-launcher";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Linux,
    MacOs,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }

    /// Name the launcher user sees in `--linux-check` and in logs.
    pub fn name(self) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::Linux => "Linux",
            Platform::MacOs => "macOS",
        }
    }
}

/// The environment values the path choice depends on.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub home: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_cache_home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub user_profile: Option<PathBuf>,
}

fn non_empty(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

impl Env {
    /// Values from the running process.
    pub fn from_process() -> Self {
        Env {
            home: non_empty(std::env::var_os("HOME")),
            xdg_data_home: non_empty(std::env::var_os("XDG_DATA_HOME")),
            xdg_config_home: non_empty(std::env::var_os("XDG_CONFIG_HOME")),
            xdg_cache_home: non_empty(std::env::var_os("XDG_CACHE_HOME")),
            local_app_data: non_empty(std::env::var_os("LOCALAPPDATA")),
            app_data: non_empty(std::env::var_os("APPDATA")),
            user_profile: non_empty(std::env::var_os("USERPROFILE")),
        }
    }

    fn home_dir(&self) -> PathBuf {
        self.home
            .clone()
            .or_else(|| self.user_profile.clone())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn windows_local(&self) -> PathBuf {
        self.local_app_data
            .clone()
            .or_else(|| {
                self.user_profile
                    .clone()
                    .map(|home| home.join("AppData").join("Local"))
            })
            .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
    }

    fn windows_roaming(&self) -> PathBuf {
        self.app_data
            .clone()
            .or_else(|| {
                self.user_profile
                    .clone()
                    .map(|home| home.join("AppData").join("Roaming"))
            })
            .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\AppData\Roaming"))
    }

    fn xdg_data(&self) -> PathBuf {
        unix_absolute(&self.xdg_data_home)
            .unwrap_or_else(|| unix_join(&self.home_dir(), &[".local", "share"]))
    }

    fn xdg_config(&self) -> PathBuf {
        unix_absolute(&self.xdg_config_home)
            .unwrap_or_else(|| unix_join(&self.home_dir(), &[".config"]))
    }

    fn xdg_cache(&self) -> PathBuf {
        unix_absolute(&self.xdg_cache_home)
            .unwrap_or_else(|| unix_join(&self.home_dir(), &[".cache"]))
    }
}

/// Joins parts with `/`, also when the tests run on Windows.
fn unix_join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut out = base.to_string_lossy().replace('\\', "/");
    while out.ends_with('/') && out.len() > 1 {
        out.pop();
    }
    for part in parts {
        out.push('/');
        out.push_str(part);
    }
    PathBuf::from(out)
}

/// An absolute POSIX path from an XDG variable; `None` when it is unset or relative.
fn unix_absolute(value: &Option<PathBuf>) -> Option<PathBuf> {
    let raw = value.as_ref()?.to_string_lossy().replace('\\', "/");
    let trimmed = raw.trim();
    if trimmed.starts_with('/') {
        Some(PathBuf::from(trimmed.trim_end_matches('/').to_string()))
    } else {
        None
    }
}

/// Game files, runtime, instances and downloaded packs.
pub fn data_dir_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        Platform::Windows => env.windows_local().join(APP_DIR),
        Platform::MacOs => unix_join(
            &env.home_dir(),
            &["Library", "Application Support", APP_DIR],
        ),
        Platform::Linux => unix_join(&env.xdg_data(), &[APP_DIR]),
    }
}

/// The saved settings file (`library.json`).
pub fn config_dir_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        // Windows keeps the file where earlier versions wrote it.
        Platform::Windows => data_dir_on(platform, env),
        Platform::MacOs => data_dir_on(platform, env),
        Platform::Linux => unix_join(&env.xdg_config(), &[APP_DIR]),
    }
}

pub fn cache_dir_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        Platform::Windows => data_dir_on(platform, env),
        Platform::MacOs => unix_join(&env.home_dir(), &["Library", "Caches", APP_DIR]),
        Platform::Linux => unix_join(&env.xdg_cache(), &[APP_DIR]),
    }
}

/// Folder for the launcher binary on Linux (`~/.local/bin`, no root needed).
pub fn bin_dir_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        Platform::Linux => unix_join(&env.home_dir(), &[".local", "bin"]),
        _ => data_dir_on(platform, env).join("bin"),
    }
}

/// Desktop entry that makes the launcher show up in the application menu.
pub fn desktop_file_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        Platform::Linux => {
            let entry = format!("{}.desktop", LINUX_BIN_NAME);
            unix_join(&env.xdg_data(), &["applications", entry.as_str()])
        }
        Platform::MacOs => data_dir_on(platform, env).join("Applications"),
        Platform::Windows => env
            .windows_roaming()
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("TovieIT Social Rejects Launcher.lnk"),
    }
}

/// Where Prism Launcher keeps its instances on this system.
pub fn prism_dir_on(platform: Platform, env: &Env) -> PathBuf {
    match platform {
        Platform::Windows => env.windows_roaming().join("PrismLauncher"),
        Platform::MacOs => unix_join(
            &env.home_dir(),
            &["Library", "Application Support", "PrismLauncher"],
        ),
        Platform::Linux => unix_join(&env.xdg_data(), &["PrismLauncher"]),
    }
}

pub fn data_dir() -> PathBuf {
    data_dir_on(Platform::current(), &Env::from_process())
}

pub fn config_dir() -> PathBuf {
    config_dir_on(Platform::current(), &Env::from_process())
}

pub fn state_file() -> PathBuf {
    config_dir().join("library.json")
}

pub fn cache_dir() -> PathBuf {
    cache_dir_on(Platform::current(), &Env::from_process())
}

pub fn bin_dir() -> PathBuf {
    bin_dir_on(Platform::current(), &Env::from_process())
}

pub fn prism_dir() -> PathBuf {
    prism_dir_on(Platform::current(), &Env::from_process())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows_env() -> Env {
        Env {
            local_app_data: Some(PathBuf::from(r"C:\Users\Tovie\AppData\Local")),
            app_data: Some(PathBuf::from(r"C:\Users\Tovie\AppData\Roaming")),
            user_profile: Some(PathBuf::from(r"C:\Users\Tovie")),
            ..Default::default()
        }
    }

    fn linux_env(home: &str) -> Env {
        Env {
            home: Some(PathBuf::from(home)),
            ..Default::default()
        }
    }

    fn flat_path(path: &Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn windows_keeps_the_local_appdata_layout() {
        let env = windows_env();
        // Separators are compared with `/` because these tests also run on Linux.
        assert_eq!(
            flat_path(&data_dir_on(Platform::Windows, &env)),
            "C:/Users/Tovie/AppData/Local/TovieITSocialRejectsLauncher"
        );
        // The settings file stays next to the game files, as it always did.
        assert_eq!(
            config_dir_on(Platform::Windows, &env),
            data_dir_on(Platform::Windows, &env)
        );
        assert!(flat_path(&prism_dir_on(Platform::Windows, &env))
            .ends_with("AppData/Roaming/PrismLauncher"));
    }

    #[test]
    fn linux_uses_the_xdg_folders_in_the_home_folder() {
        let env = linux_env("/home/tovie");
        assert_eq!(
            data_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.local/share/TovieITSocialRejectsLauncher")
        );
        assert_eq!(
            config_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.config/TovieITSocialRejectsLauncher")
        );
        assert_eq!(
            cache_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.cache/TovieITSocialRejectsLauncher")
        );
        assert_eq!(
            bin_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.local/bin")
        );
        assert_eq!(
            prism_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.local/share/PrismLauncher")
        );
        // No Windows folder anywhere on Linux.
        let all = [
            data_dir_on(Platform::Linux, &env),
            config_dir_on(Platform::Linux, &env),
            cache_dir_on(Platform::Linux, &env),
            prism_dir_on(Platform::Linux, &env),
        ];
        for path in all {
            let text = path.to_string_lossy();
            assert!(!text.contains("AppData"), "{text} must not use AppData");
            assert!(!text.contains('\\'), "{text} must use forward slashes");
        }
    }

    #[test]
    fn linux_honours_absolute_xdg_variables() {
        let env = Env {
            home: Some(PathBuf::from("/home/tovie")),
            xdg_data_home: Some(PathBuf::from("/mnt/games/share")),
            xdg_config_home: Some(PathBuf::from("/mnt/games/config")),
            xdg_cache_home: Some(PathBuf::from("/mnt/games/cache")),
            ..Default::default()
        };
        assert_eq!(
            data_dir_on(Platform::Linux, &env),
            PathBuf::from("/mnt/games/share/TovieITSocialRejectsLauncher")
        );
        assert_eq!(
            config_dir_on(Platform::Linux, &env),
            PathBuf::from("/mnt/games/config/TovieITSocialRejectsLauncher")
        );
        assert_eq!(
            cache_dir_on(Platform::Linux, &env),
            PathBuf::from("/mnt/games/cache/TovieITSocialRejectsLauncher")
        );
    }

    #[test]
    fn relative_xdg_variables_are_ignored() {
        let env = Env {
            home: Some(PathBuf::from("/home/tovie")),
            xdg_data_home: Some(PathBuf::from("relative/share")),
            ..Default::default()
        };
        assert_eq!(
            data_dir_on(Platform::Linux, &env),
            PathBuf::from("/home/tovie/.local/share/TovieITSocialRejectsLauncher")
        );
    }

    #[test]
    fn the_state_file_sits_in_the_config_folder_on_linux() {
        let env = linux_env("/home/tovie");
        assert_eq!(
            config_dir_on(Platform::Linux, &env).join("library.json"),
            PathBuf::from("/home/tovie/.config/TovieITSocialRejectsLauncher/library.json")
        );
    }

    #[test]
    fn the_desktop_entry_lands_in_the_applications_folder() {
        let env = linux_env("/home/tovie");
        assert_eq!(
            desktop_file_on(Platform::Linux, &env),
            PathBuf::from(
                "/home/tovie/.local/share/applications/tovieit-social-rejects-launcher.desktop"
            )
        );
    }

    #[test]
    fn macos_uses_application_support() {
        let env = Env {
            home: Some(PathBuf::from("/Users/tovie")),
            ..Default::default()
        };
        assert_eq!(
            data_dir_on(Platform::MacOs, &env),
            PathBuf::from("/Users/tovie/Library/Application Support/TovieITSocialRejectsLauncher")
        );
    }

    #[test]
    fn write_atomic_replaces_a_file_without_leaving_a_temp_file() {
        let dir = std::env::temp_dir().join(format!("tovieit-atomic-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("state.json");
        write_atomic(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_atomic(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
