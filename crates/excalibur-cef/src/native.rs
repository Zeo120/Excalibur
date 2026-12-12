//! Platform window helpers for embedding CEF child views (real on Windows, no-ops elsewhere).

use cef::{sys, ImplBrowserHost};
use raw_window_handle::RawWindowHandle;

pub(crate) fn raw_handle_to_cef(
    handle: RawWindowHandle,
) -> Result<sys::cef_window_handle_t, String> {
    match handle {
        #[cfg(target_os = "windows")]
        RawWindowHandle::Win32(win32) => Ok(sys::HWND(
            std::ptr::without_provenance_mut::<std::ffi::c_void>(win32.hwnd.get() as usize).cast(),
        )),
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(appkit) => Ok(appkit.ns_view.as_ptr() as sys::cef_window_handle_t),
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xlib(xlib) => Ok(xlib.window as sys::cef_window_handle_t),
        _ => Err("Unsupported native window handle for CEF child embedding".to_owned()),
    }
}

#[cfg(target_os = "windows")]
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

#[cfg(target_os = "windows")]
pub(crate) fn set_native_child_visible(host: &cef::BrowserHost, visible: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNA};
    let hwnd = host.window_handle().0;
    if !hwnd.is_null() {
        unsafe {
            ShowWindow(hwnd as _, if visible { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

#[cfg(target_os = "windows")]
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

#[cfg(not(target_os = "windows"))]
pub(crate) fn focus_native_parent(_handle: RawWindowHandle) {}

#[cfg(not(target_os = "windows"))]
pub(crate) fn set_native_child_visible(_host: &cef::BrowserHost, _visible: bool) {}

#[cfg(not(target_os = "windows"))]
pub(crate) fn resize_native_child(
    _host: &cef::BrowserHost,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) {
}
