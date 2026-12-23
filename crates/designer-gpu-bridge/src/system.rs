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

/// Memory only this program uses, in bytes, as Windows counts it.
pub fn memory_in_use() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: the handle of the current process needs no closing, and
    // `counters` is alive and as large as `size` for the whole call.
    let read = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, size) };
    read.as_bool().then_some(counters.PagefileUsage as u64)
}

/// Time since the computer started.
pub fn uptime() -> std::time::Duration {
    // SAFETY: GetTickCount64 takes nothing and always answers.
    let elapsed = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() };
    std::time::Duration::from_millis(elapsed)
}

/// The time on the clock of the user: year, month, day, hour, minute and second.
pub fn local_time() -> [u16; 6] {
    // SAFETY: GetLocalTime takes nothing and always answers.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    [
        now.wYear,
        now.wMonth,
        now.wDay,
        now.wHour,
        now.wMinute,
        now.wSecond,
    ]
}

/// Characters that programs write without a key, such as those of the panel of
/// emojis. The long ones come in two halves, each as a key of its own.
#[cfg(feature = "winit")]
#[derive(Default)]
struct Halves(Option<u16>);

#[cfg(feature = "winit")]
impl Halves {
    /// The character, once it is whole.
    fn hear(&mut self, unit: u16) -> Option<char> {
        let first = self.0.take();
        if matches!(unit, 0xd800..0xdc00) {
            self.0 = Some(unit);
            return None;
        }
        let second = matches!(unit, 0xdc00..0xe000);
        char::decode_utf16(first.filter(|_| second).into_iter().chain([unit]))
            .next()
            .and_then(Result::ok)
            .filter(|whole| !whole.is_control())
    }
}

/// Tell of the characters that no key writes. winit would drop those that come
/// in two halves, and could end with a dead key.
#[cfg(feature = "winit")]
pub fn hear_characters<T>(
    builder: &mut winit::event_loop::EventLoopBuilder<T>,
    mut tell: impl FnMut(char) + 'static,
) {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_PACKET;
    use windows::Win32::UI::WindowsAndMessaging::{
        MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_CHAR, WM_DEADCHAR, WM_KEYDOWN, WM_KEYUP,
        WM_SYSDEADCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };
    use winit::platform::windows::EventLoopBuilderExtWindows as _;
    let mut halves = Halves::default();
    let mut pressed = false;
    builder.with_msg_hook(move |message| {
        // SAFETY: winit calls this with a pointer to the MSG it has just
        // received, which stays alive and unchanged during the call.
        let message = unsafe { &*message.cast::<MSG>() };
        // winit ends the program when the mark of a dead key arrives after its
        // release, as it does if a program posts both at once. Windows keeps
        // the accent for the next letter anyway.
        match message.message {
            WM_KEYDOWN | WM_SYSKEYDOWN => pressed = true,
            WM_KEYUP | WM_SYSKEYUP => pressed = false,
            WM_DEADCHAR | WM_SYSDEADCHAR => return !std::mem::take(&mut pressed),
            _ => {}
        }
        if message.wParam.0 & 0xffff != usize::from(VK_PACKET.0) {
            return false;
        }
        if message.message == WM_KEYDOWN {
            let mut written = MSG::default();
            // SAFETY: both pointers are to a live MSG for the whole call. The
            // window belongs to this thread, which is the one that runs the
            // hook. The first call queues the character that the second takes.
            let found = unsafe {
                let _ = TranslateMessage(message);
                PeekMessageW(
                    &raw mut written,
                    Some(message.hwnd),
                    WM_CHAR,
                    WM_CHAR,
                    PM_REMOVE,
                )
            };
            if found.as_bool() {
                let whole = halves.hear(written.wParam.0 as u16);
                whole.into_iter().for_each(&mut tell);
            }
        }
        matches!(message.message, WM_KEYDOWN | WM_KEYUP)
    });
}

#[cfg(all(test, feature = "winit"))]
mod tests {
    use super::*;

    #[test]
    fn two_halves_make_a_character() {
        let mut halves = Halves::default();
        assert_eq!(halves.hear(0xd83d), None);
        assert_eq!(halves.hear(0xde00), Some('\u{1f600}'));
        assert_eq!(halves.hear(0xf1), Some('ñ'));
        // A half alone is nothing, and does not spoil what follows.
        assert_eq!(halves.hear(0xde00), None);
        assert_eq!(halves.hear(0xd83d), None);
        assert_eq!(halves.hear(0x41), Some('A'));
        assert_eq!(halves.hear(0xd), None);
    }
}
