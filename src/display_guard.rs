//! Saves the display state before a fullscreen session and puts it back after.
//!
//! A fullscreen app can change the HDR state or the display mode and not put it
//! back. The desktop then stays washed out, tinted or at the wrong size until a
//! restart. This module records the HDR state of every active display target and
//! the mode of every attached display, and restores only the values that
//! changed. It never writes a gamma ramp: Windows does not let the launcher read
//! one on every system, and Microsoft documents gamma writes as undefined while
//! HDR is on.
//!
//! Capture and restore are best effort. A failed read or write must never stop a
//! game from starting or the launcher from closing.

use std::fmt;

/// One display mode, as Windows reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub bits: u32,
}

impl Mode {
    /// True when the picture really changed. A refresh rate or bit depth of 0
    /// means Windows did not report it, so it cannot count as a change.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn differs_from(&self, other: &Mode) -> bool {
        self.width != other.width
            || self.height != other.height
            || (self.refresh_hz != 0
                && other.refresh_hz != 0
                && self.refresh_hz != other.refresh_hz)
            || (self.bits != 0 && other.bits != 0 && self.bits != other.bits)
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)?;
        if self.refresh_hz != 0 {
            write!(f, " {} Hz", self.refresh_hz)?;
        }
        if self.bits != 0 {
            write!(f, " {}-bit", self.bits)?;
        }
        Ok(())
    }
}

/// The HDR state of one display target.
///
/// `modern` is true when Windows answered the 24H2+ query. That decides which
/// write packet is safe: the new API changes HDR only, while the old API folds
/// HDR and wide colour together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdrTarget {
    pub adapter_low: u32,
    pub adapter_high: i32,
    pub target_id: u32,
    pub hdr_on: bool,
    pub supported: bool,
    pub modern: bool,
    pub active_mode: u32,
    pub value: u32,
    pub encoding: u32,
    pub bits: u32,
}

impl HdrTarget {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn differs_from(&self, other: &HdrTarget) -> bool {
        self.hdr_on != other.hdr_on
    }

    /// Name of `DISPLAYCONFIG_ADVANCED_COLOR_MODE` for the log.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn mode_label(&self) -> &'static str {
        match self.active_mode {
            0 => "SDR",
            1 => "WCG",
            2 => "HDR",
            _ => "other",
        }
    }
}

/// What to do with one HDR target during a restore.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
enum HdrAction {
    None,
    SkipUnsupported,
    Restore,
}

#[cfg_attr(not(windows), allow(dead_code))]
fn hdr_action(saved: &HdrTarget, current: &HdrTarget) -> HdrAction {
    if !saved.differs_from(current) {
        HdrAction::None
    } else if !current.supported {
        HdrAction::SkipUnsupported
    } else {
        HdrAction::Restore
    }
}

/// One attached display and its mode.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct ModeEntry {
    pub device: String,
    pub mode: Mode,
}

/// Everything the guard remembers.
#[derive(Clone, Debug, Default)]
pub struct DisplayState {
    pub modes: Vec<ModeEntry>,
    pub hdr: Vec<HdrTarget>,
}

impl DisplayState {
    /// One line per active display target and per display mode, for the
    /// launcher log. A report carries the last lines of that log, so a user
    /// can send the display trace with a problem report.
    pub fn trace_lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (i, target) in self.hdr.iter().enumerate() {
            out.push(format!(
                "display {} target {}: HDR={} active={} supported={} modern_api={} raw=0x{:X} encoding={} bits={}",
                i + 1,
                target.target_id,
                target.hdr_on,
                target.mode_label(),
                target.supported,
                target.modern,
                target.value,
                target.encoding,
                target.bits
            ));
        }
        for entry in &self.modes {
            out.push(format!("display mode {}: {}", entry.device, entry.mode));
        }
        out
    }
}

/// Writes every trace line of a display snapshot to the launcher log with a
/// shared prefix, so a problem report carries it.
pub fn log_trace(prefix: &str, state: &DisplayState) {
    for line in state.trace_lines() {
        let _ = crate::report::log_event(&format!("{}: {}", prefix, line));
    }
}

/// What a restore did, for the game log and the launcher log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub displays_checked: usize,
    pub hdr_restored: usize,
    pub modes_restored: usize,
    pub colours_reset: usize,
    pub skipped_unsupported: usize,
    pub failed: usize,
}

impl RestoreReport {
    pub fn changed(&self) -> bool {
        self.hdr_restored > 0 || self.modes_restored > 0 || self.colours_reset > 0
    }

    /// One line for the log. It never names a user or a path.
    pub fn summary(&self) -> String {
        if self.changed() {
            let mut parts = Vec::new();
            if self.hdr_restored > 0 {
                parts.push(format!("{} HDR state(s)", self.hdr_restored));
            }
            if self.modes_restored > 0 {
                parts.push(format!("{} display mode(s)", self.modes_restored));
            }
            if self.colours_reset > 0 {
                parts.push(format!(
                    "{} display colour table(s) reloaded",
                    self.colours_reset
                ));
            }
            let mut line = format!("Display settings restored: {}.", parts.join(" and "));
            if self.failed > 0 {
                line.push_str(&format!(" {} call(s) failed.", self.failed));
            }
            return line;
        }
        if self.failed > 0 {
            return format!(
                "Display settings could not be fully restored ({} check(s) failed).",
                self.failed
            );
        }
        if self.skipped_unsupported > 0 {
            return format!(
                "Display settings were unchanged ({} display setting(s) checked; {} left alone because HDR is not supported).",
                self.displays_checked, self.skipped_unsupported
            );
        }
        format!(
            "Display settings were unchanged ({} display setting(s) checked).",
            self.displays_checked
        )
    }
}

/// Records the HDR state and modes before a fullscreen session starts.
pub fn capture() -> DisplayState {
    #[cfg(windows)]
    {
        platform::capture()
    }
    #[cfg(not(windows))]
    {
        DisplayState::default()
    }
}

/// Puts back only the HDR states and modes that differ from the snapshot.
pub fn restore(state: &DisplayState) -> RestoreReport {
    #[cfg(windows)]
    {
        if state.hdr.is_empty() && state.modes.is_empty() {
            return RestoreReport {
                failed: 1,
                ..Default::default()
            };
        }
        platform::restore(state)
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        RestoreReport::default()
    }
}

/// Asks Windows to reload the current display mode once, which clears a gamma or
/// colour table a fullscreen game left behind. Returns the number of displays
/// that accepted the reset. This is the only recovery for a gamma table Windows
/// does not let the launcher read.
pub fn reset_colours() -> usize {
    #[cfg(windows)]
    {
        platform::reset_colours()
    }
    #[cfg(not(windows))]
    {
        0
    }
}


#[cfg(windows)]
mod platform {
    use super::{DisplayState, HdrAction, HdrTarget, Mode, ModeEntry, RestoreReport, hdr_action};
    use std::sync::OnceLock;
    use windows_sys::Win32::Devices::Display::*;
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    /// `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2` (Windows 11 24H2+).
    const GET_ADVANCED_COLOR_INFO_2: i32 = 15;
    /// `DISPLAYCONFIG_DEVICE_INFO_SET_HDR_STATE` (Windows 11 24H2+).
    const SET_HDR_STATE: i32 = 16;
    /// `DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR`.
    const ADVANCED_COLOR_MODE_HDR: u32 = 2;

    #[repr(C)]
    struct GetAdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        value: u32,
        color_encoding: u32,
        bits_per_color_channel: u32,
        active_color_mode: u32,
    }

    #[repr(C)]
    struct SetHdrState {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        value: u32,
    }

    #[repr(C)]
    struct SetAdvancedColorState {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        value: u32,
    }

    fn text(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len]).trim().to_string()
    }

    fn wide(text: &str) -> Vec<u16> {
        let mut out: Vec<u16> = text.encode_utf16().collect();
        out.push(0);
        out
    }

    /// Windows build number, cached. 24H2 is 26100 and later.
    fn windows_build() -> u32 {
        static BUILD: OnceLock<u32> = OnceLock::new();
        *BUILD.get_or_init(|| unsafe {
            use windows_sys::Win32::System::Registry::*;
            let mut key: HKEY = std::ptr::null_mut();
            let path = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
            if RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key)
                != ERROR_SUCCESS
            {
                return 0;
            }
            let name = wide("CurrentBuildNumber");
            let mut buf = [0u16; 32];
            let mut size = (buf.len() * 2) as u32;
            let status = RegQueryValueExW(
                key,
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut u8,
                &mut size,
            );
            RegCloseKey(key);
            if status != ERROR_SUCCESS {
                return 0;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..len])
                .trim()
                .parse()
                .unwrap_or(0)
        })
    }

    /// One active display target, or `None` when Windows cannot describe it.
    unsafe fn hdr_target(path: &DISPLAYCONFIG_PATH_INFO) -> HdrTarget {
        let mut info: GetAdvancedColorInfo2 = std::mem::zeroed();
        info.header.r#type = GET_ADVANCED_COLOR_INFO_2 as _;
        info.header.size = std::mem::size_of::<GetAdvancedColorInfo2>() as u32;
        info.header.adapterId = path.targetInfo.adapterId;
        info.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut info.header) == 0 {
            return HdrTarget {
                adapter_low: path.targetInfo.adapterId.LowPart,
                adapter_high: path.targetInfo.adapterId.HighPart,
                target_id: path.targetInfo.id,
                hdr_on: info.active_color_mode == ADVANCED_COLOR_MODE_HDR,
                // Bit 4 is `highDynamicRangeSupported`.
                supported: info.value & (1 << 4) != 0,
                modern: true,
                active_mode: info.active_color_mode,
                value: info.value,
                encoding: info.color_encoding,
                bits: info.bits_per_color_channel,
            };
        }

        // On 24H2 and later the old setter changes wide colour, not HDR. If the
        // new query failed there, leave the target alone instead of guessing.
        if windows_build() >= 26100 {
            return HdrTarget {
                adapter_low: path.targetInfo.adapterId.LowPart,
                adapter_high: path.targetInfo.adapterId.HighPart,
                target_id: path.targetInfo.id,
                hdr_on: false,
                supported: false,
                modern: true,
                active_mode: 0,
                value: 0,
                encoding: 0,
                bits: 0,
            };
        }

        // Before 24H2 the advanced colour bit covers HDR and wide colour.
        let mut legacy: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = std::mem::zeroed();
        legacy.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        legacy.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        legacy.header.adapterId = path.targetInfo.adapterId;
        legacy.header.id = path.targetInfo.id;
        if DisplayConfigGetDeviceInfo(&mut legacy.header) != 0 {
            return HdrTarget {
                adapter_low: path.targetInfo.adapterId.LowPart,
                adapter_high: path.targetInfo.adapterId.HighPart,
                target_id: path.targetInfo.id,
                hdr_on: false,
                supported: false,
                modern: false,
                active_mode: 0,
                value: 0,
                encoding: 0,
                bits: 0,
            };
        }
        let value = legacy.Anonymous.value;
        let enabled = (value & 2) != 0;
        let hdr_on = enabled && legacy.colorEncoding != 0;
        HdrTarget {
            adapter_low: path.targetInfo.adapterId.LowPart,
            adapter_high: path.targetInfo.adapterId.HighPart,
            target_id: path.targetInfo.id,
            hdr_on,
            supported: (value & 1) != 0,
            modern: false,
            active_mode: if hdr_on {
                2
            } else if enabled {
                1
            } else {
                0
            },
            value,
            encoding: legacy.colorEncoding as u32,
            bits: legacy.bitsPerColorChannel,
        }
    }

    unsafe fn hdr_targets() -> Vec<HdrTarget> {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        if GetDisplayConfigBufferSizes(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            &mut mode_count,
        ) != ERROR_SUCCESS
            || path_count == 0
        {
            return Vec::new();
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> =
            vec![std::mem::zeroed(); path_count as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> =
            vec![std::mem::zeroed(); mode_count as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            std::ptr::null_mut(),
        ) != ERROR_SUCCESS
        {
            return Vec::new();
        }
        paths.truncate(path_count as usize);
        paths.iter().map(|path| hdr_target(path)).collect()
    }

    unsafe fn mode_entries() -> Vec<ModeEntry> {
        let mut out = Vec::new();
        let mut index = 0u32;
        loop {
            let mut display: DISPLAY_DEVICEW = std::mem::zeroed();
            display.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            if EnumDisplayDevicesW(std::ptr::null(), index, &mut display, 0) == 0 {
                break;
            }
            index += 1;
            if (display.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) == 0 {
                continue;
            }
            let device = text(&display.DeviceName);
            if device.is_empty() {
                continue;
            }
            let mut mode: DEVMODEW = std::mem::zeroed();
            mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
            if EnumDisplaySettingsW(display.DeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) == 0
            {
                continue;
            }
            out.push(ModeEntry {
                device,
                mode: Mode {
                    width: mode.dmPelsWidth,
                    height: mode.dmPelsHeight,
                    refresh_hz: mode.dmDisplayFrequency,
                    bits: mode.dmBitsPerPel,
                },
            });
        }
        out
    }

    pub fn capture() -> DisplayState {
        unsafe {
            DisplayState {
                modes: mode_entries(),
                hdr: hdr_targets(),
            }
        }
    }

    unsafe fn set_hdr(target: &HdrTarget, on: bool) -> bool {
        if target.modern {
            let mut packet: SetHdrState = std::mem::zeroed();
            packet.header.r#type = SET_HDR_STATE as _;
            packet.header.size = std::mem::size_of::<SetHdrState>() as u32;
            packet.header.adapterId = LUID {
                LowPart: target.adapter_low,
                HighPart: target.adapter_high,
            };
            packet.header.id = target.target_id;
            packet.value = on as u32;
            return DisplayConfigSetDeviceInfo(&packet.header) == 0;
        }
        let mut packet: SetAdvancedColorState = std::mem::zeroed();
        packet.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
        packet.header.size = std::mem::size_of::<SetAdvancedColorState>() as u32;
        packet.header.adapterId = LUID {
            LowPart: target.adapter_low,
            HighPart: target.adapter_high,
        };
        packet.header.id = target.target_id;
        packet.value = on as u32;
        DisplayConfigSetDeviceInfo(&packet.header) == 0
    }

    unsafe fn set_mode(entry: &ModeEntry, mode: &Mode) -> bool {
        let device = wide(&entry.device);
        let mut packet: DEVMODEW = std::mem::zeroed();
        packet.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        packet.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        packet.dmPelsWidth = mode.width;
        packet.dmPelsHeight = mode.height;
        if mode.refresh_hz != 0 {
            packet.dmFields |= DM_DISPLAYFREQUENCY;
            packet.dmDisplayFrequency = mode.refresh_hz;
        }
        if mode.bits != 0 {
            packet.dmFields |= DM_BITSPERPEL;
            packet.dmBitsPerPel = mode.bits;
        }
        ChangeDisplaySettingsExW(
            device.as_ptr(),
            &packet,
            std::ptr::null_mut(),
            0,
            std::ptr::null(),
        ) == 0
    }

    /// Reloads the current mode on every attached display. Windows rebuilds the
    /// colour pipeline from the display profile, which clears a stuck gamma table.
    pub fn reset_colours() -> usize {
        let entries = unsafe { mode_entries() };
        let mut count = 0;
        for entry in &entries {
            if unsafe { reset_mode(entry) } {
                count += 1;
            }
        }
        count
    }

    unsafe fn reset_mode(entry: &ModeEntry) -> bool {
        let device = wide(&entry.device);
        let mut packet: DEVMODEW = std::mem::zeroed();
        packet.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        packet.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        packet.dmPelsWidth = entry.mode.width;
        packet.dmPelsHeight = entry.mode.height;
        if entry.mode.refresh_hz != 0 {
            packet.dmFields |= DM_DISPLAYFREQUENCY;
            packet.dmDisplayFrequency = entry.mode.refresh_hz;
        }
        if entry.mode.bits != 0 {
            packet.dmFields |= DM_BITSPERPEL;
            packet.dmBitsPerPel = entry.mode.bits;
        }
        ChangeDisplaySettingsExW(
            device.as_ptr(),
            &packet,
            std::ptr::null_mut(),
            CDS_RESET,
            std::ptr::null(),
        ) == 0
    }

    pub fn restore(state: &DisplayState) -> RestoreReport {
        let mut report = RestoreReport::default();
        unsafe {
            let current_hdr = hdr_targets();
            for saved in &state.hdr {
                let Some(current) = current_hdr.iter().find(|cur| {
                    cur.adapter_low == saved.adapter_low
                        && cur.adapter_high == saved.adapter_high
                        && cur.target_id == saved.target_id
                }) else {
                    continue;
                };
                report.displays_checked += 1;
                match hdr_action(saved, current) {
                    HdrAction::None => {}
                    HdrAction::SkipUnsupported => report.skipped_unsupported += 1,
                    HdrAction::Restore => {
                        if set_hdr(current, saved.hdr_on) {
                            report.hdr_restored += 1;
                        } else {
                            report.failed += 1;
                        }
                    }
                }
            }

            let current_modes = mode_entries();
            for saved in &state.modes {
                let Some(current) = current_modes.iter().find(|cur| cur.device == saved.device) else {
                    continue;
                };
                report.displays_checked += 1;
                if !saved.mode.differs_from(&current.mode) {
                    continue;
                }
                if set_mode(saved, &saved.mode) {
                    report.modes_restored += 1;
                } else {
                    report.failed += 1;
                }
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, refresh: u32, bits: u32) -> Mode {
        Mode {
            width,
            height,
            refresh_hz: refresh,
            bits,
        }
    }

    fn hdr(id: u32, on: bool, supported: bool, modern: bool) -> HdrTarget {
        HdrTarget {
            adapter_low: 1,
            adapter_high: 0,
            target_id: id,
            hdr_on: on,
            supported,
            modern,
            active_mode: if on { 2 } else { 0 },
            value: if on { 0x73 } else { 0x51 },
            encoding: 0,
            bits: 8,
        }
    }

    #[test]
    fn a_different_resolution_needs_a_restore() {
        assert!(mode(3440, 1440, 180, 32).differs_from(&mode(1920, 1080, 180, 32)));
        assert!(mode(3440, 1440, 180, 32).differs_from(&mode(3440, 1440, 60, 32)));
        assert!(mode(3440, 1440, 180, 32).differs_from(&mode(3440, 1440, 180, 24)));
    }

    #[test]
    fn the_same_mode_needs_no_restore() {
        assert!(!mode(3440, 1440, 180, 32).differs_from(&mode(3440, 1440, 180, 32)));
    }

    #[test]
    fn an_unknown_refresh_rate_is_not_a_change() {
        assert!(!mode(3440, 1440, 0, 32).differs_from(&mode(3440, 1440, 180, 32)));
        assert!(!mode(3440, 1440, 180, 32).differs_from(&mode(3440, 1440, 0, 32)));
        assert!(!mode(3440, 1440, 180, 0).differs_from(&mode(3440, 1440, 180, 32)));
    }

    #[test]
    fn a_changed_hdr_state_needs_a_restore() {
        assert!(hdr(7, true, true, true).differs_from(&hdr(7, false, true, true)));
        assert!(hdr(7, false, true, true).differs_from(&hdr(7, true, true, true)));
    }

    #[test]
    fn the_same_hdr_state_needs_no_restore() {
        assert!(!hdr(7, false, true, true).differs_from(&hdr(7, false, true, true)));
    }

    #[test]
    fn a_restore_report_counts_only_what_changed() {
        let report = RestoreReport {
            displays_checked: 3,
            hdr_restored: 1,
            modes_restored: 1,
            colours_reset: 0,
            skipped_unsupported: 0,
            failed: 0,
        };
        assert!(report.changed());
        assert_eq!(
            report.summary(),
            "Display settings restored: 1 HDR state(s) and 1 display mode(s)."
        );
    }

    #[test]
    fn an_unchanged_desktop_says_so() {
        let report = RestoreReport {
            displays_checked: 3,
            ..Default::default()
        };
        assert!(!report.changed());
        assert_eq!(
            report.summary(),
            "Display settings were unchanged (3 display setting(s) checked)."
        );
    }

    #[test]
    fn a_changed_hdr_state_on_an_unsupported_target_is_skipped() {
        assert_eq!(
            hdr_action(&hdr(7, true, true, true), &hdr(7, false, false, true)),
            HdrAction::SkipUnsupported
        );
        assert_eq!(
            hdr_action(&hdr(7, true, true, true), &hdr(7, false, true, true)),
            HdrAction::Restore
        );
        assert_eq!(
            hdr_action(&hdr(7, false, true, true), &hdr(7, false, true, true)),
            HdrAction::None
        );
    }

    #[test]
    fn a_reloaded_colour_table_is_reported() {
        let report = RestoreReport {
            displays_checked: 3,
            colours_reset: 3,
            ..Default::default()
        };
        assert!(report.changed());
        assert_eq!(
            report.summary(),
            "Display settings restored: 3 display colour table(s) reloaded."
        );
    }

    #[test]
    fn a_failed_restore_is_reported() {
        let report = RestoreReport {
            displays_checked: 1,
            hdr_restored: 1,
            failed: 1,
            ..Default::default()
        };
        assert_eq!(
            report.summary(),
            "Display settings restored: 1 HDR state(s). 1 call(s) failed."
        );
    }

    #[test]
    fn the_trace_lists_each_hdr_target_and_mode() {
        let state = DisplayState {
            hdr: vec![hdr(256, true, true, true), hdr(260, false, true, true)],
            modes: vec![ModeEntry {
                device: "DISPLAY1".to_string(),
                mode: mode(3440, 1440, 180, 32),
            }],
        };
        let lines = state.trace_lines();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "display 1 target 256: HDR=true active=HDR supported=true modern_api=true raw=0x73 encoding=0 bits=8"
        );
        assert_eq!(
            lines[1],
            "display 2 target 260: HDR=false active=SDR supported=true modern_api=true raw=0x51 encoding=0 bits=8"
        );
        assert_eq!(lines[2], "display mode DISPLAY1: 3440x1440 180 Hz 32-bit");
    }
}
