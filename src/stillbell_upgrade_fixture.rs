use super::LauncherApp;
use crate::mc_engine::standalone_root_dir;
use crate::pack_updater::read_local_pack_state;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const CORE: &str = "mods/aetherfall-wardblade-slice-0.1.0-hip-render.jar";
const OLD_CORE: &[u8] = b"old fixture Core";
const NEW_CORE: &[u8] = b"new approved fixture Core";

pub(crate) fn run_restarted(result: &Path) -> i32 {
    let outcome = std::panic::catch_unwind(update_stillbell);
    let status = match outcome {
        Ok(()) => "updated",
        Err(_) => "failed",
    };
    if fs::write(result, status).is_ok() && outcome.is_ok() {
        0
    } else {
        1
    }
}

fn update_stillbell() {
    let game = standalone_root_dir().join("instances/StillBell/minecraft");
    let mut app = LauncherApp::new(true);
    app.entries.retain(|entry| entry.is_stillbell());
    assert_eq!(app.entries.len(), 1);
    let entry = &app.entries[0];
    assert_eq!(Path::new(&entry.minecraft.as_ref().unwrap().game_dir), game);
    assert_eq!(entry.version, "0.1.1");
    assert!(entry.installed && app.stillbell_has_dev_code());
    assert_eq!(read_local_pack_state(&game).unwrap().version, "0.1.1");
    assert_eq!(fs::read(game.join(CORE)).unwrap(), OLD_CORE);

    app.check_for_updates();
    wait_for(&mut app, |app| app.pending_pack_checks.is_empty());
    assert_eq!(app.entries[0].latest_version, "0.1.2");
    assert!(app.entries[0].has_update());
    app.trigger_primary_action(0);
    assert!(app.active_pack_sync.is_some());
    wait_for(&mut app, |app| app.active_pack_sync.is_none());
    assert_eq!(app.entries[0].version, "0.1.2");
    assert_eq!(
        Path::new(&app.entries[0].minecraft.as_ref().unwrap().game_dir),
        game
    );
    assert_eq!(read_local_pack_state(&game).unwrap().version, "0.1.2");
    assert_eq!(fs::read(game.join(CORE)).unwrap(), NEW_CORE);
}

fn wait_for(app: &mut LauncherApp, done: impl Fn(&LauncherApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(app) {
        app.poll_background_tasks();
        assert!(Instant::now() < deadline, "StillBell update timed out");
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::pack_updater::sha256_file;
    use crate::updater::is_newer_version;
    use serde_json::{json, Value};
    use std::env;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{self, Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    const BASELINE_SHA: &str = "1cacd4fe3b17def5399037ae067b828278048e357b22dc52536cc84626b541a1";
    const BASELINE_REF: &str = "3525ea8f71435255c716a1b5a8c905353b515e42:src/updater.rs";
    const JAVA: &str = "java-25/bin/java.exe";
    const UNCHANGED: &str = "mods/unchanged.jar";
    const CONFIG: &str = "config/aetherfall_core/keybinds.json";
    const SAVE: &str = "saves/Fixture/level.dat";
    const EXE: &str = "Programs/TovieITLauncher/TovieIT-Social-Rejects-Launcher.exe";
    const USER_FILES: [(&str, &[u8]); 4] = [
        (CONFIG, b"user keybinds"),
        (SAVE, b"user world"),
        ("config/game.toml", b"user config"),
        ("options.txt", b"key_key.jump:key.keyboard.space"),
    ];

    fn put(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn seed_profile(profile: &Path, baseline_exe: &Path, endpoint: &str, code: &str) -> PathBuf {
        let data = profile.join("Local/TovieITSocialRejectsLauncher");
        let runtime = data.join("runtime");
        let game = data.join("instances/StillBell/minecraft");
        let java = put(&runtime, JAVA, b"existing fixture Java");
        for path in [
            "meta/org.lwjgl3/3.4.3.json",
            "meta/net.minecraft/26.3.json",
            "meta/net.neoforged/26.3.0.115.json",
            "assets/indexes/34.json",
        ] {
            put(&runtime, path, b"{}");
        }
        for path in [
            "libraries/com/mojang/minecraft/26.3/minecraft-26.3-client.jar",
            "libraries/net/neoforged/minecraft-client-patched/26.3.0.115/minecraft-client-patched-26.3.0.115.jar",
            "libraries/net/neoforged/neoforge/26.3.0.115/neoforge-26.3.0.115-universal.jar",
        ] {
            put(&runtime, path, b"existing fixture runtime");
        }
        put(&game, CORE, OLD_CORE);
        put(&game, UNCHANGED, b"unchanged");
        for (path, contents) in USER_FILES {
            put(&game, path, contents);
        }
        put(
            &game,
            ".tovieit-pack-state.json",
            br#"{"pack_id":"stillbell","version":"0.1.1","file_count":3}"#,
        );
        // This is the v0.5.4 on-disk schema, independent of the candidate's serialization.
        let state = json!({
            "config": {
                "auto_check_updates": false, "minimize_on_launch": false, "auto_sync_prism": false,
                "default_install_dir": data, "release_channel": "Stable", "github_repo": "",
                "stillbell_dev_code": code
            },
            "entries": [{
                "id": "stillbell", "name": "StillBell", "subtitle": "", "description": "",
                "kind": "Game", "artwork": "StillBell", "version": "0.1.1",
                "latest_version": "0.1.1", "launch_target": "", "server_address": "127.0.0.1:1",
                "changelog": "", "last_played": "Ready", "pinned": true, "installed": true,
                "pack_manifest_url": format!("{endpoint}/manifest"),
                "minecraft": {
                    "mc_version": "26.3","lwjgl_version": "3.4.3", "asset_index": "34",
                    "loader": {"NeoForge": {"version": "26.3.0.115", "neoform_version": "1"}},
                    "game_dir": game, "runtime_root": runtime, "java_path": java,
                    "min_ram_mb": 512, "max_ram_mb": 8192, "gc_mode": "G1Gc",
                    "custom_jvm_args": "", "window_width": 1280, "window_height": 720,
                    "fullscreen": false, "standalone_migrated": true, "auto_sync_prism": false
                }
            }]
        });
        put(&data, "library.json", &serde_json::to_vec(&state).unwrap());
        let exe = profile.join("Local").join(EXE);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::copy(baseline_exe, &exe).unwrap();
        exe
    }

    fn profile_environment(command: &mut Command, profile: &Path) {
        command
            .env("LOCALAPPDATA", profile.join("Local"))
            .env("APPDATA", profile.join("Roaming"))
            .env("USERPROFILE", profile)
            .creation_flags(0x0800_0000);
    }

    fn legacy_update_script(pid: u32, installed: &Path, downloaded: &Path) -> String {
        let output = Command::new("git")
            .args(["show", BASELINE_REF])
            .output()
            .unwrap();
        assert!(output.status.success(), "git history must include v0.5.4");
        let source = String::from_utf8(output.stdout).unwrap();
        let (_, rest) = source
            .split_once("pub fn build_windows_update_script(")
            .unwrap();
        let (_, template) = rest.split_once("r#\"").unwrap();
        let (script, _) = template.split_once("\"#,").unwrap();
        let quoted = |path: &Path| path.to_string_lossy().replace('\'', "''");
        script
            .replace("{pid}", &pid.to_string())
            .replace("{cur_str}", &quoted(installed))
            .replace("{dl_str}", &quoted(downloaded))
            .replace("{work_dir}", &quoted(installed.parent().unwrap()))
            .replace("{is_zip_ps}", "false")
            .replace("{{", "{")
            .replace("}}", "}")
    }

    fn helper(profile: &Path, script: &str, result: &Path) -> Command {
        let script_path = put(profile, "swap.ps1", script.as_bytes());
        let mut command = Command::new("powershell.exe");
        profile_environment(&mut command, profile);
        command
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script_path)
            .env("TOVIEIT_STILLBELL_FIXTURE_RESULT", result);
        command
    }

    fn endpoint(profile: &Path, code: String) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!(
            "http://{}/launcher/api/stillbell",
            listener.local_addr().unwrap()
        );
        let fixture_blob = put(profile, "approved-core.jar", NEW_CORE);
        let core_sha = sha256_file(&fixture_blob).unwrap();
        let unchanged_sha = sha256_file(&put(profile, "unchanged.jar", b"unchanged")).unwrap();
        let core_url = format!("{endpoint}/blobs/{}/{}", &core_sha[..2], core_sha);
        let manifest = json!({
            "pack_id": "stillbell", "schema_version": 1, "name": "StillBell", "version": "0.1.2",
            "server_address": "127.0.0.1:1",
            "minecraft": {"mc_version": "26.3", "lwjgl_version": "3.4.3", "asset_index": "34",
                "loader_type": "neoforge", "loader_version": "26.3.0.115", "recommended_ram_mb": 8192},
            "managed_dirs": ["mods", "resourcepacks"],
            "files": [
                {"path": CORE, "sha256": core_sha, "size": NEW_CORE.len(), "url": core_url},
                {"path": UNCHANGED, "sha256": unchanged_sha, "size": "unchanged".len(), "url": format!("{endpoint}/unexpected")},
                {"path": CONFIG, "sha256": "0".repeat(64), "size": 0, "preserve_if_exists": true, "url": format!("{endpoint}/unexpected")},
            ]
        }).to_string();
        let blob_path = core_url.split_once("/launcher").unwrap().1.to_owned();
        let downloads = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&downloads);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                respond(stream, &code, &manifest, &blob_path, &count);
            }
        });
        (endpoint, downloads)
    }

    fn respond(
        mut stream: TcpStream,
        code: &str,
        manifest: &str,
        blob_path: &str,
        count: &AtomicUsize,
    ) {
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut reader = BufReader::new(&mut stream);
        let mut request = String::new();
        if reader.read_line(&mut request).unwrap_or(0) == 0 {
            return;
        }
        let mut authorized = false;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                authorized |= name.eq_ignore_ascii_case("X-Dev-Code") && value.trim() == code;
            }
        }
        let path = request.split_whitespace().nth(1).unwrap_or("");
        let (status, body) = if !authorized {
            ("401 Unauthorized", &b""[..])
        } else if path == "/launcher/api/stillbell/manifest" {
            ("200 OK", manifest.as_bytes())
        } else if path.strip_prefix("/launcher") == Some(blob_path) {
            count.fetch_add(1, Ordering::Relaxed);
            ("200 OK", NEW_CORE)
        } else {
            ("404 Not Found", &b""[..])
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(body);
    }

    fn assert_profile(profile: &Path, code: &str, version: &str, core: &[u8]) {
        let data = profile.join("Local/TovieITSocialRejectsLauncher");
        let game = data.join("instances/StillBell/minecraft");
        let saved: Value =
            serde_json::from_slice(&fs::read(data.join("library.json")).unwrap()).unwrap();
        assert!(
            saved["config"]["stillbell_dev_code"].as_str() == Some(code),
            "fixture authorization was lost"
        );
        assert_eq!(
            saved["entries"][0]["minecraft"]["game_dir"]
                .as_str()
                .map(Path::new),
            Some(game.as_path())
        );
        assert_eq!(read_local_pack_state(&game).unwrap().version, version);
        assert_eq!(fs::read(game.join(CORE)).unwrap(), core);
        assert_eq!(fs::read(game.join(UNCHANGED)).unwrap(), b"unchanged");
        assert_eq!(
            fs::read(data.join("runtime").join(JAVA)).unwrap(),
            b"existing fixture Java"
        );
        for (path, contents) in USER_FILES {
            assert_eq!(fs::read(game.join(path)).unwrap(), contents, "{path}");
        }
    }

    fn run_gate(root: &Path, old: &Path, candidate: &Path) {
        assert_eq!(sha256_file(old).unwrap(), BASELINE_SHA);
        assert!(is_newer_version("0.5.4", env!("CARGO_PKG_VERSION")));
        let candidate_sha = sha256_file(candidate).unwrap();
        assert_ne!(candidate_sha, BASELINE_SHA);
        let nonce = root.file_name().unwrap().to_string_lossy();
        let code = format!("disposable-fixture-{nonce}");
        let (url, downloads) = endpoint(root, code.clone());
        let legacy = root.join("legacy");
        let installed = seed_profile(&legacy, old, &url, &code);
        let result = legacy.join("result.txt");

        let mut old_profile_probe = Command::new(&installed);
        profile_environment(&mut old_profile_probe, &legacy);
        let mut running = old_profile_probe
            .args(["--dry-run-launch", "stillbell"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let old_pid = running.id();
        assert!(
            running.wait().unwrap().success(),
            "the actual v0.5.4 exe rejected the fixture profile"
        );

        let interrupted_script = legacy_update_script(process::id(), &installed, candidate);
        let mut waiting = helper(&legacy, &interrupted_script, &result)
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_millis(700));
        assert!(
            waiting.try_wait().unwrap().is_none(),
            "helper did not wait for the open process"
        );
        waiting.kill().unwrap();
        waiting.wait().unwrap();
        assert_eq!(sha256_file(&installed).unwrap(), BASELINE_SHA);
        assert!(!result.exists());
        assert_profile(&legacy, &code, "0.1.1", OLD_CORE);
        println!("interruption before the v0.5.4 swap preserved the old exe and profile");

        let legacy_script = legacy_update_script(old_pid, &installed, candidate);
        assert!(helper(&legacy, &legacy_script, &result)
            .status()
            .unwrap()
            .success());
        assert_restarted(&result, &installed, &candidate_sha, &legacy, &code);
        assert_eq!(downloads.load(Ordering::Relaxed), 1);
        println!("exact v0.5.4 Windows swap relaunched the candidate and downloaded only the changed Core");
        println!("retained the installed profile, playtest access, saves, config and keybinds");
    }

    fn assert_restarted(
        result: &Path,
        installed: &Path,
        candidate_sha: &str,
        profile: &Path,
        code: &str,
    ) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Ok(status) = fs::read_to_string(result) {
                assert_eq!(
                    status, "updated",
                    "the relaunched candidate rejected the profile or failed the update"
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the installed candidate did not restart"
            );
            thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(sha256_file(installed).unwrap(), candidate_sha);
        assert_profile(profile, code, "0.1.2", NEW_CORE);
    }

    #[test]
    fn windows_launcher_upgrade_preserves_stillbell_updates() {
        let old =
            PathBuf::from(env::var_os("STILLBELL_COMPAT_BASELINE_EXE").expect("baseline exe path"));
        let candidate = PathBuf::from(
            env::var_os("STILLBELL_COMPAT_CANDIDATE_EXE").expect("candidate exe path"),
        );
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_dir = env::temp_dir();
        let root = temp_dir.join(format!(
            "stillbell-upgrade-fixture-{}-{nonce}",
            process::id()
        ));
        fs::create_dir(&root).unwrap();
        let result = std::panic::catch_unwind(|| run_gate(&root, &old, &candidate));
        // A child can still be releasing its executable after it wrote its receipt.
        let resolved = root.canonicalize().unwrap();
        assert_eq!(
            resolved.parent(),
            Some(temp_dir.canonicalize().unwrap().as_path())
        );
        let deadline = Instant::now() + Duration::from_secs(4);
        while let Err(error) = fs::remove_dir_all(&root) {
            assert!(
                Instant::now() < deadline,
                "could not remove the disposable fixture: {error}"
            );
            thread::sleep(Duration::from_millis(50));
        }
        if let Err(error) = result {
            std::panic::resume_unwind(error);
        }
    }
}
