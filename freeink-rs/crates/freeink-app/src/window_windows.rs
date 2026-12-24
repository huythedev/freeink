//! What eframe leaves undone for the window on Windows.

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, SendMessageW, SetWindowPos, ShowWindow, ICON_BIG, ICON_SMALL, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_HIDE, SW_MAXIMIZE, WM_GETICON, WM_SETICON,
};

/// Before the window is shown the first time.
///
/// # Safety
/// `window` must be a live window of this thread.
pub unsafe fn prepare(window: isize) {
    let window = HWND(window as *mut _);
    // eframe gives the taskbar its icon only once the window is in front, but after an update it
    // opens behind. The title bar already has the icon.
    let small = WPARAM(ICON_SMALL as usize);
    let icon = SendMessageW(window, WM_GETICON, small, LPARAM(0));
    SendMessageW(
        window,
        WM_SETICON,
        WPARAM(ICON_BIG as usize),
        LPARAM(icon.0),
    );

    // The size it has when it is not maximized must leave the taskbar free, too.
    let mut size = RECT::default();
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
    if GetWindowRect(window, &mut size).is_ok() && GetMonitorInfoW(monitor, &mut screen).as_bool() {
        let free = screen.rcWork;
        let (x, width) = middle(free.left, free.right, size.right - size.left);
        let (y, height) = middle(free.top, free.bottom, size.bottom - size.top);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = SetWindowPos(window, HWND::default(), x, y, width, height, flags);
    }
    // Not with `with_maximized`: eframe sets a size after that, and the window then keeps this
    // size, with its bottom behind the taskbar. eframe shows the window with the first frame:
    // until then nobody sees it.
    let cloak = |on: BOOL| {
        let size = size_of::<BOOL>() as u32;
        let _ = DwmSetWindowAttribute(window, DWMWA_CLOAK, (&raw const on).cast(), size);
    };
    cloak(true.into());
    let _ = ShowWindow(window, SW_MAXIMIZE);
    let _ = ShowWindow(window, SW_HIDE);
    cloak(false.into());
}

/// The start and length of something in the middle, with some room around it.
fn middle(start: i32, end: i32, length: i32) -> (i32, i32) {
    let length = length.min((end - start) * 9 / 10);
    (start + (end - start - length) / 2, length)
}
