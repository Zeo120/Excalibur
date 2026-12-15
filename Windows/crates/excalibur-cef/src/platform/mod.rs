//! Win32 implementations of the platform window helpers.

#[cfg(not(target_os = "windows"))]
compile_error!(
    "This is the Windows build of Excalibur; build the other platform from its own folder."
);

use cef::{sys, ImplBrowserHost};
use raw_window_handle::RawWindowHandle;

pub(crate) fn raw_handle_to_cef(
    handle: RawWindowHandle,
) -> Result<sys::cef_window_handle_t, String> {
    match handle {
        RawWindowHandle::Win32(win32) => Ok(sys::HWND(
            std::ptr::without_provenance_mut::<std::ffi::c_void>(win32.hwnd.get() as usize).cast(),
        )),
        _ => Err("Unsupported native window handle for CEF child embedding".to_owned()),
    }
}

pub(crate) fn resize_native_child(
    host: &cef::BrowserHost,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            SetWindowPos(
                hwnd as _,
                std::ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

pub(crate) fn set_native_child_visible(host: &cef::BrowserHost, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNA};
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd as _, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

pub(crate) fn focus_native_parent(handle: RawWindowHandle) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    if let RawWindowHandle::Win32(win32) = handle {
        let hwnd = win32.hwnd.get() as *mut std::ffi::c_void;
        if !hwnd.is_null() {
            unsafe {
                if GetFocus() != hwnd {
                    SetFocus(hwnd);
                }
            }
        }
    }
}

/// Destroys only this tab's child HWND, so the default close never sends `WM_CLOSE` to the
/// host window. Returns true: the close is handled here.
pub(crate) fn close_native_child(host: &cef::BrowserHost) -> bool {
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd as _);
        }
    }
    true
}

pub(crate) fn before_initialize() {}

/// The Windows sandbox needs CEF's `cef_sandbox` library linked in, which is not done yet.
pub(crate) fn sandbox_available() -> bool {
    false
}

/// Command-line switches Chromium must see on this platform.
pub(crate) fn command_line_switches() -> &'static [(&'static str, Option<&'static str>)] {
    &[]
}

pub(crate) fn is_normal_subprocess_exit(exit_code: i32) -> bool {
    exit_code == cef::sys::cef_resultcode_t::CEF_RESULT_CODE_NORMAL_EXIT_AUTO_DE_ELEVATED as i32
}

/// True while a process with `pid` exists and is queryable.
pub(crate) fn is_process_alive(pid: u32) -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        CloseHandle(handle);
        true
    }
}

/// The native event CEF passes alongside each key event (unused; only its type differs by OS).
pub(crate) type OsEvent = cef::sys::MSG;

/// Chromium's native events arrive through the Win32 message loop that eframe already runs,
/// so there is nothing extra to pump.
pub(crate) struct NativePump;

impl NativePump {
    pub(crate) fn new(_state: std::sync::Arc<crate::app::SharedAppState>) -> Self {
        Self
    }

    pub(crate) fn pump(&self) {}
}

/// CEF views are direct children of the eframe window, so `bounds` are used as given.
pub(crate) fn child_bounds(
    _parent: sys::cef_window_handle_t,
    bounds: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    bounds
}

/// True while a mouse button is held (see the Linux version for why).
pub(crate) fn pointer_button_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
        .into_iter()
        .any(|vk| unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0)
}
