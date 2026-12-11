//! Embeds the multi-resolution Windows application icon (`assets/launcher.ico`: 16, 32, 48, 64,
//! 256px), PE version metadata, and PerMonitorV2 DPI manifest directly into the executable
//! resource table with zero external build dependencies.

use std::path::PathBuf;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security>
  </trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=assets/launcher.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=VERSION");
    write_language_list();

    let version = release_version();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    write_release_version(&out, &version);

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let ico = std::fs::read("assets/launcher.ico").expect("assets/launcher.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        entries.push((
            e[0],
            e[1],
            e[2],
            u16::from_le_bytes([e[4], e[5]]),
            u16::from_le_bytes([e[6], e[7]]),
            &ico[offset..offset + size],
        ));
    }

    // Build .res with RT_ICON (3) per frame + RT_GROUP_ICON (14) + RT_VERSION (16) + RT_MANIFEST (24)
    let mut res = Vec::new();
    res_entry(&mut res, 0, 0, 0, &[]);
    for (i, e) in entries.iter().enumerate() {
        res_entry(&mut res, 3, i as u16 + 1, 0x1010, e.5);
    }

    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes()); // reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // icon type
    group.extend_from_slice(&(count as u16).to_le_bytes());
    for (i, e) in entries.iter().enumerate() {
        group.extend_from_slice(&[e.0, e.1, e.2, 0]);
        group.extend_from_slice(&e.3.to_le_bytes());
        group.extend_from_slice(&e.4.to_le_bytes());
        group.extend_from_slice(&(e.5.len() as u32).to_le_bytes());
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
    }
    res_entry(&mut res, 14, 1, 0x1030, &group);

    res_entry(
        &mut res,
        16,
        1,
        0x0030,
        &version_info(
            "TovieIT | Social Rejects Launcher",
            "tovieit-social-rejects-launcher.exe",
            &version,
        ),
    );
    res_entry(&mut res, 24, 1, 0x0030, MANIFEST.as_bytes());

    let path = out.join("launcher.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

/// Reads the full release number from `VERSION`.
///
/// `VERSION` holds the release number and may have any count of numbers
/// (`0.6.2`, `0.6.1.2`, `0.6.1.2.3`) plus a suffix (`0.6.2-beta`). Cargo stops
/// at three, so `Cargo.toml` keeps the first three. The same number goes into
/// the Windows file version and into `CURRENT_VERSION`, so the running launcher
/// reports the version it was released as, however long that number is.
fn release_version() -> String {
    std::fs::read_to_string("VERSION")
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// Numbers of the release version, for the Windows file version.
///
/// Any count works. A suffix (`0.6.2-beta`) is not part of the number and is
/// dropped here; the text fields keep the string exactly as `VERSION` has it.
fn version_numbers(version: &str) -> Vec<u16> {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Writes that number as a constant for `src/updater.rs`.
fn write_release_version(out: &std::path::Path, version: &str) {
    let escaped = version.replace('"', "\\\"");
    // Just the string: `updater.rs` includes it as the value of a constant.
    std::fs::write(
        out.join("release_version.rs"),
        format!("\"{}\"\n", escaped),
    )
    .unwrap();
}

/// Collects `assets/i18n/*.json` into a list for `src/i18n.rs`.
///
/// One JSON file per language: adding a language is adding a file, nothing else.
fn write_language_list() {
    println!("cargo:rerun-if-changed=assets/i18n");

    let mut files: Vec<PathBuf> = std::fs::read_dir("assets/i18n")
        .map(|dir| {
            dir.flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    // English first: it is the fallback that the other files fill in.
    files.sort_by_key(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(|name| name != "en.json")
            .unwrap_or(true)
    });

    let mut generated = String::from("pub const LANGUAGE_FILES: &[&str] = &[\n");
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        generated.push_str(&format!("    include_str!(r\"{}\"),\n", abs.display()));
    }
    generated.push_str("];\n");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("i18n_languages.rs"), generated).unwrap();
}

fn res_entry(res: &mut Vec<u8>, kind: u16, name: u16, flags: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    if kind == 0 {
        res.extend_from_slice(&[0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0]);
    } else {
        res.extend_from_slice(&[0xff, 0xff]);
        res.extend_from_slice(&kind.to_le_bytes());
        res.extend_from_slice(&[0xff, 0xff]);
        res.extend_from_slice(&name.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&0u16.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(data);
    while res.len() % 4 != 0 {
        res.push(0);
    }
}

fn version_info(product: &str, file_name: &str, version: &str) -> Vec<u8> {
    // Windows holds four numbers in the fixed part: major.minor.build.revision.
    // Extra numbers stay in the FileVersion and ProductVersion text, which is
    // what Explorer shows, so a five-number release still displays in full.
    let v = version_numbers(version);
    let v0 = *v.first().unwrap_or(&0);
    let v1 = *v.get(1).unwrap_or(&0);
    let v2 = *v.get(2).unwrap_or(&0);
    let v3 = *v.get(3).unwrap_or(&0);
    let (ms, ls) = (
        ((v0 as u32) << 16) | v1 as u32,
        ((v2 as u32) << 16) | v3 as u32,
    );
    let mut fixed = Vec::new();
    for d in [0xFEEF04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend_from_slice(&d.to_le_bytes());
    }
    let text = |key: &str, value: &str| {
        let mut b = Vec::new();
        for c in value.encode_utf16().chain([0]) {
            b.extend_from_slice(&c.to_le_bytes());
        }
        node(key, Some((b, value.encode_utf16().count() as u16 + 1, 1)), vec![])
    };
    let table = node(
        "040904B0",
        None,
        vec![
            text("FileDescription", product),
            text("ProductName", product),
            text("CompanyName", "TovieIT"),
            text("InternalName", file_name.trim_end_matches(".exe")),
            text("OriginalFilename", file_name),
            text("FileVersion", version),
            text("ProductVersion", version),
        ],
    );
    let strings = node("StringFileInfo", None, vec![table]);
    let translation = node("Translation", Some((vec![0x09, 0x04, 0xB0, 0x04], 4, 0)), vec![]);
    let vars = node("VarFileInfo", None, vec![translation]);
    node("VS_VERSION_INFO", Some((fixed, 52, 0)), vec![strings, vars])
}

fn node(key: &str, value: Option<(Vec<u8>, u16, u16)>, children: Vec<Vec<u8>>) -> Vec<u8> {
    let (bytes, value_len, kind) = value.unwrap_or((vec![], 0, 1));
    let mut b = vec![0, 0];
    b.extend_from_slice(&value_len.to_le_bytes());
    b.extend_from_slice(&kind.to_le_bytes());
    for c in key.encode_utf16().chain([0]) {
        b.extend_from_slice(&c.to_le_bytes());
    }
    while b.len() % 4 != 0 {
        b.push(0);
    }
    b.extend_from_slice(&bytes);
    for child in children {
        while b.len() % 4 != 0 {
            b.push(0);
        }
        b.extend_from_slice(&child);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b
}
