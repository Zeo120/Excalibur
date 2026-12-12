//! Platform window helpers for embedding CEF child views (Win32 on Windows, Xlib on Linux, no-ops elsewhere).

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

#[cfg(target_os = "linux")]
mod x11 {
    //! One shared Xlib connection, opened lazily, used to move, show and focus CEF's child windows.
    use std::sync::OnceLock;
    use x11_dl::xlib::{Display, Xlib};

    pub(super) struct Conn {
        pub xlib: Xlib,
        pub display: *mut Display,
    }

    // The connection is only touched from the UI thread; Xlib itself is never initialized
    // for threads, so the pointer is never used concurrently.
    unsafe impl Send for Conn {}
    unsafe impl Sync for Conn {}

    pub(super) fn conn() -> Option<&'static Conn> {
        static CONN: OnceLock<Option<Conn>> = OnceLock::new();
        CONN.get_or_init(|| {
            let xlib = Xlib::open().ok()?;
            let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
            (!display.is_null()).then_some(Conn { xlib, display })
        })
        .as_ref()
    }
}

/// Destroys CEF's child X window for one tab. Used by `do_close` so closing a tab never
/// closes the whole browser window.
#[cfg(target_os = "linux")]
pub(crate) fn destroy_native_child(host: &cef::BrowserHost) {
    let window = host.window_handle();
    let Some(c) = x11::conn() else { return };
    if window == 0 {
        return;
    }
    unsafe {
        (c.xlib.XDestroyWindow)(c.display, window);
        (c.xlib.XFlush)(c.display);
    }
}

/// Replaces Xlib's default error handlers, which exit the process. A tab closing while
/// Chromium still references its window produces `BadWindow`; that must be logged, not fatal.
#[cfg(target_os = "linux")]
pub(crate) fn install_x_error_handlers() {
    use x11_dl::xlib::{Display, XErrorEvent, Xlib};

    unsafe extern "C" fn on_error(_d: *mut Display, e: *mut XErrorEvent) -> std::os::raw::c_int {
        if let Some(e) = unsafe { e.as_ref() } {
            eprintln!(
                "excalibur: X error code={} request={}.{} resource={:#x} (ignored)",
                e.error_code, e.request_code, e.minor_code, e.resourceid
            );
        }
        0
    }
    unsafe extern "C" fn on_io_error(_d: *mut Display) -> std::os::raw::c_int {
        eprintln!("excalibur: X server connection lost");
        0
    }

    let Ok(xlib) = Xlib::open() else { return };
    unsafe {
        (xlib.XSetErrorHandler)(Some(on_error));
        (xlib.XSetIOErrorHandler)(Some(on_io_error));
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn resize_native_child(
    host: &cef::BrowserHost,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) {
    let window = host.window_handle();
    let Some(c) = x11::conn() else { return };
    if window == 0 {
        return;
    }
    unsafe {
        (c.xlib.XMoveResizeWindow)(
            c.display,
            window,
            x,
            y,
            width.max(1) as u32,
            height.max(1) as u32,
        );
        (c.xlib.XFlush)(c.display);
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn set_native_child_visible(host: &cef::BrowserHost, visible: bool) {
    let window = host.window_handle();
    let Some(c) = x11::conn() else { return };
    if window == 0 {
        return;
    }
    unsafe {
        if visible {
            (c.xlib.XMapWindow)(c.display, window);
        } else {
            (c.xlib.XUnmapWindow)(c.display, window);
        }
        (c.xlib.XFlush)(c.display);
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn focus_native_parent(handle: RawWindowHandle) {
    let RawWindowHandle::Xlib(xlib_handle) = handle else {
        return;
    };
    let Some(c) = x11::conn() else { return };
    unsafe {
        (c.xlib.XSetInputFocus)(
            c.display,
            xlib_handle.window,
            x11_dl::xlib::RevertToParent,
            x11_dl::xlib::CurrentTime,
        );
        (c.xlib.XFlush)(c.display);
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub(crate) fn focus_native_parent(_handle: RawWindowHandle) {}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub(crate) fn set_native_child_visible(_host: &cef::BrowserHost, _visible: bool) {}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub(crate) fn resize_native_child(
    _host: &cef::BrowserHost,
    _x: i32,
    _y: i32,
    _width: i32,
    _height: i32,
) {
}
