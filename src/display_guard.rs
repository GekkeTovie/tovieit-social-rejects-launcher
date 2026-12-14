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
}

impl HdrTarget {
    pub fn differs_from(&self, other: &HdrTarget) -> bool {
        self.hdr_on != other.hdr_on
    }
}

/// One attached display and its mode.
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

/// What a restore did, for the game log and the launcher log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub displays_checked: usize,
    pub hdr_restored: usize,
    pub modes_restored: usize,
    pub skipped_unsupported: usize,
    pub failed: usize,
}

impl RestoreReport {
    pub fn changed(&self) -> bool {
        self.hdr_restored > 0 || self.modes_restored > 0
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
            let mut line = format!("Display settings restored: {}.", parts.join(" and "));
            if self.failed > 0 {
                line.push_str(&format!(" {} call(s) failed.", self.failed));
            }
            return line;
        }
        if self.failed > 0 {
            return format!(
                "Display settings could not be read back ({} check(s) failed).",
                self.failed
            );
        }
        format!(
            "Display settings were unchanged ({} display(s) checked).",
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
        platform::restore(state)
    }
    #[cfg(not(windows))]
    {
        let _ = state;
        RestoreReport::default()
    }
}

#[cfg(windows)]
mod platform {
    use super::{DisplayState, HdrTarget, Mode, ModeEntry, RestoreReport};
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
            };
        }
        let value = legacy.Anonymous.value;
        HdrTarget {
            adapter_low: path.targetInfo.adapterId.LowPart,
            adapter_high: path.targetInfo.adapterId.HighPart,
            target_id: path.targetInfo.id,
            hdr_on: (value & 2) != 0 && legacy.colorEncoding != 0,
            supported: (value & 1) != 0,
            modern: false,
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
                if !saved.differs_from(current) {
                    continue;
                }
                if !current.supported {
                    report.skipped_unsupported += 1;
                    continue;
                }
                if set_hdr(current, saved.hdr_on) {
                    report.hdr_restored += 1;
                } else {
                    report.failed += 1;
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
            "Display settings were unchanged (3 display(s) checked)."
        );
    }

    #[test]
    fn a_restore_skips_a_target_that_lost_hdr_support() {
        let report = RestoreReport {
            displays_checked: 1,
            skipped_unsupported: 1,
            ..Default::default()
        };
        assert!(!report.changed());
        assert_eq!(
            report.summary(),
            "Display settings were unchanged (1 display(s) checked)."
        );
    }
}
