//! Primary monitor work-area detection and pet/leap placement math.

use deskpals_core::{PetMetadata, TerminalRect};

/// Default clearance above the taskbar when leaping out of a maximized terminal.
#[allow(dead_code)]
pub const MAXIMIZED_LEAP_CLEARANCE_PX: i32 = 120;

/// Primary monitor usable desktop rectangle (excluding the Windows taskbar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl WorkArea {
    /// Width of the usable work area in pixels.
    pub const fn width(&self) -> i32 {
        let w = self.right - self.left;
        if w > 0 {
            w
        } else {
            0
        }
    }

    /// Height of the usable work area in pixels.
    #[allow(dead_code)]
    pub const fn height(&self) -> i32 {
        let h = self.bottom - self.top;
        if h > 0 {
            h
        } else {
            0
        }
    }

    /// Y coordinate of the top edge of a bottom-docked Windows taskbar.
    pub const fn taskbar_top(&self) -> i32 {
        self.bottom
    }

    /// Clamps a sprite's top-left `x` coordinate inside `[left, right - sprite_width]`.
    pub fn clamp_x(&self, x: i32, sprite_width: i32) -> i32 {
        let max_x = (self.right - sprite_width).max(self.left);
        x.clamp(self.left, max_x)
    }
}

/// Queries the primary monitor work area via `SystemParametersInfoW(SPI_GETWORKAREA)`.
#[cfg(windows)]
pub fn query_primary_work_area() -> Result<WorkArea, String> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let mut rect = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_err(|err| format!("SystemParametersInfoW(SPI_GETWORKAREA) failed: {err}"))?;

    Ok(WorkArea {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

/// Fallback primary work area when compiling on non-Windows hosts.
#[cfg(not(windows))]
pub fn query_primary_work_area() -> Result<WorkArea, String> {
    Ok(WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    })
}

/// Queries the usable work area (`rcWork`) of the display containing `rect`.
///
/// Supports multi-monitor Extended Display setups (including negative virtual coordinates
/// for monitors placed left of or above the primary display), falling back to the primary
/// work area if lookup fails.
#[cfg(windows)]
pub fn query_work_area_for_rect(rect: TerminalRect) -> WorkArea {
    use std::mem::size_of;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    let target = RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    let hmonitor = unsafe { MonitorFromRect(&target, MONITOR_DEFAULTTONEAREST) };
    if !hmonitor.is_invalid() {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool() {
            let work = info.rcWork;
            if work.right > work.left && work.bottom > work.top {
                return WorkArea {
                    left: work.left,
                    top: work.top,
                    right: work.right,
                    bottom: work.bottom,
                };
            }
        }
    }

    query_primary_work_area().unwrap_or(WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    })
}

/// Non-Windows fallback returning the default primary work area.
#[cfg(not(windows))]
pub fn query_work_area_for_rect(_rect: TerminalRect) -> WorkArea {
    query_primary_work_area().unwrap_or(WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    })
}

/// Computes the resting top-left `y` coordinate for a pet sprite.
///
/// Land pets rest flush on the taskbar (`taskbar_top - sprite_height`), while aquatic pets
/// (`nemo`) float `hover_height_px` above the taskbar.
pub fn pet_resting_y(
    work_area: WorkArea,
    sprite_height: i32,
    is_aquatic: bool,
    hover_height_px: u16,
) -> i32 {
    let hover = if is_aquatic {
        i32::from(hover_height_px)
    } else {
        0
    };
    (work_area.taskbar_top() - sprite_height - hover).max(work_area.top)
}

/// Convenience wrapper computing resting `y` from [`PetMetadata`].
#[allow(dead_code)]
pub fn pet_resting_y_for_meta(work_area: WorkArea, sprite_height: i32, meta: &PetMetadata) -> i32 {
    pet_resting_y(work_area, sprite_height, meta.aquatic, meta.hover_height_px)
}

/// Computes the centered resting `(x, y)` position on the primary work area.
#[allow(dead_code)]
pub fn centered_resting_position(
    work_area: WorkArea,
    sprite_width: i32,
    sprite_height: i32,
    is_aquatic: bool,
    hover_height_px: u16,
) -> (i32, i32) {
    let raw_x = work_area.left + (work_area.width() - sprite_width) / 2;
    let x = work_area.clamp_x(raw_x, sprite_width);
    let y = pet_resting_y(work_area, sprite_height, is_aquatic, hover_height_px);
    (x, y)
}

/// Returns `true` when `terminal` effectively fills the work area (maximized fallback case).
#[allow(dead_code)]
pub fn is_terminal_maximized(work_area: WorkArea, terminal: TerminalRect) -> bool {
    let fills_width = terminal.width() >= (work_area.width() * 9) / 10;
    let touches_top = terminal.top <= work_area.top + 16;
    let reaches_taskbar = terminal.bottom >= work_area.bottom - 4;
    fills_width && touches_top && reaches_taskbar
}

/// Computes the Terminal Leap spawn `(x, y)` from a terminal bounding rectangle.
///
/// Normal windows spawn from the terminal bottom-center exit point; maximized terminals fall back
/// to `~120 px` above the taskbar so the leap arc has room to land cleanly.
#[allow(dead_code)]
pub fn leap_origin(
    work_area: WorkArea,
    terminal: TerminalRect,
    sprite_width: i32,
    sprite_height: i32,
) -> (i32, i32) {
    let (exit_x, exit_y) = terminal.exit_point();
    let x = work_area.clamp_x(exit_x - sprite_width / 2, sprite_width);
    let y = if is_terminal_maximized(work_area, terminal) {
        (work_area.taskbar_top() - sprite_height - MAXIMIZED_LEAP_CLEARANCE_PX).max(work_area.top)
    } else {
        (exit_y - sprite_height).clamp(
            work_area.top,
            (work_area.taskbar_top() - sprite_height).max(work_area.top),
        )
    };
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK_AREA: WorkArea = WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    #[test]
    fn computes_land_and_aquatic_resting_y() {
        assert_eq!(pet_resting_y(WORK_AREA, 64, false, 0), 976);
        assert_eq!(pet_resting_y(WORK_AREA, 64, true, 18), 958);
    }

    #[test]
    fn computes_normal_and_maximized_terminal_leap_origin() {
        let normal_term = TerminalRect {
            left: 200,
            top: 120,
            right: 1000,
            bottom: 720,
        };
        assert!(!is_terminal_maximized(WORK_AREA, normal_term));
        assert_eq!(leap_origin(WORK_AREA, normal_term, 64, 64), (568, 656));

        let max_term = TerminalRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        assert!(is_terminal_maximized(WORK_AREA, max_term));
        assert_eq!(
            leap_origin(WORK_AREA, max_term, 64, 64),
            (928, 1040 - 64 - 120)
        );
    }

    #[test]
    fn clamps_horizontal_position_inside_work_area() {
        assert_eq!(WORK_AREA.clamp_x(-40, 64), 0);
        assert_eq!(WORK_AREA.clamp_x(1900, 64), 1920 - 64);
        assert_eq!(
            centered_resting_position(WORK_AREA, 64, 64, false, 0),
            (928, 976)
        );
    }

    #[test]
    fn extended_right_and_negative_left_monitors_compute_accurate_leap_and_clamping() {
        let right_monitor = WorkArea {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        let right_term = TerminalRect {
            left: 2200,
            top: 160,
            right: 3000,
            bottom: 760,
        };
        let (rx, ry) = leap_origin(right_monitor, right_term, 128, 128);
        assert!(rx >= right_monitor.left && rx + 128 <= right_monitor.right);
        assert!(ry >= right_monitor.top && ry + 128 <= right_monitor.bottom);
        assert_eq!(right_monitor.clamp_x(1800, 128), 1920);
        assert_eq!(right_monitor.clamp_x(3900, 128), 3840 - 128);

        let left_monitor = WorkArea {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let left_term = TerminalRect {
            left: -1400,
            top: 140,
            right: -600,
            bottom: 720,
        };
        let (lx, ly) = leap_origin(left_monitor, left_term, 128, 128);
        assert!(lx >= left_monitor.left && lx + 128 <= left_monitor.right);
        assert!(ly >= left_monitor.top && ly + 128 <= left_monitor.bottom);
        assert_eq!(left_monitor.clamp_x(-2000, 128), -1920);
        assert_eq!(left_monitor.clamp_x(50, 128), -128);
    }
}
