//! Windows settings the interface honors. They live here because this is the
//! only crate allowed to call the system directly.

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows::core::BOOL;

/// Whether the user wants animations: the Windows setting under
/// Accessibility, Visual effects. If it cannot be read, they are shown.
pub fn animations_enabled() -> bool {
    let mut enabled = BOOL::from(true);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL through `pvParam`,
    // which points to a live, properly aligned BOOL for the whole call.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || enabled.as_bool()
}

/// Where the pointer is on the screen, in physical pixels. The system says it
/// nowhere else when files are dropped.
pub fn cursor_position() -> Option<(i32, i32)> {
    let mut at = POINT::default();
    // SAFETY: GetCursorPos writes one POINT, which is alive and aligned for
    // the whole call.
    let read = unsafe { GetCursorPos(&raw mut at) };
    read.is_ok().then_some((at.x, at.y))
}
