//! Linux Xlib implementations of the platform window helpers.

use cef::{sys, ImplBrowserHost};
use raw_window_handle::RawWindowHandle;

pub(crate) fn raw_handle_to_cef(
    handle: RawWindowHandle,
) -> Result<sys::cef_window_handle_t, String> {
    match handle {
        RawWindowHandle::Xlib(xlib) => Ok(xlib.window as sys::cef_window_handle_t),
        _ => Err("Unsupported native window handle for CEF child embedding".to_owned()),
    }
}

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
fn install_x_error_handlers() {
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

/// Installs the X error handlers before CEF initializes, so a `BadWindow` from a closing tab
/// is logged instead of terminating the process.
pub(crate) fn before_initialize() {
    install_x_error_handlers();
}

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

/// Command-line switches Chromium must see on this platform.
///
/// Our window is X11 (eframe is built with only the x11 backend), so Chromium must embed
/// into X11 too and never pick Wayland on its own.
pub(crate) fn command_line_switches() -> &'static [(&'static str, Option<&'static str>)] {
    &[("ozone-platform", Some("x11"))]
}

pub(crate) fn is_normal_subprocess_exit(_exit_code: i32) -> bool {
    false
}

/// The native event CEF passes alongside each key event (unused; only its type differs by OS).
pub(crate) type OsEvent = cef::sys::XEvent;
