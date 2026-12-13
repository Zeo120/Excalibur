//! Linux Xlib implementations of the platform window helpers.

use cef::{sys, ImplBrowserHost};
use raw_window_handle::RawWindowHandle;

/// Returns the X window CEF should use as its parent: our content container inside the
/// eframe window (see [`content_container`]), not the eframe window itself.
pub(crate) fn raw_handle_to_cef(
    handle: RawWindowHandle,
) -> Result<sys::cef_window_handle_t, String> {
    match handle {
        RawWindowHandle::Xlib(xlib) => {
            let c = x11::conn().ok_or("X display unavailable")?;
            content_container(c, xlib.window)
                .ok_or_else(|| "Failed to create X content window".to_owned())
        }
        _ => Err("Unsupported native window handle for CEF child embedding".to_owned()),
    }
}

/// Name that marks our container, so it is found again by asking the X server instead of
/// keeping its id in Rust state.
const CONTAINER_NAME: &std::ffi::CStr = c"excalibur-content";

/// Finds or creates the content container: a child of the eframe window that uses the
/// screen's default visual and colormap.
///
/// eframe's window has a GL visual. Chromium creates its page window with the default visual
/// and no colormap of its own, and X rejects a child whose visual differs from its parent's
/// in that case (BadMatch), so the page window never exists. Chromium parented into this
/// container inherits a matching visual.
fn content_container(
    c: &x11::Conn,
    parent: std::os::raw::c_ulong,
) -> Option<std::os::raw::c_ulong> {
    use x11_dl::xlib::{CWBackPixel, CWBorderPixel, CWColormap, InputOutput, XSetWindowAttributes};

    for child in children(c, parent) {
        if has_name(c, child, CONTAINER_NAME) {
            return Some(child);
        }
    }
    unsafe {
        let screen = (c.xlib.XDefaultScreen)(c.display);
        let mut attrs: XSetWindowAttributes = std::mem::zeroed();
        attrs.background_pixel = 0x14_14_17; // theme::BG_SHELL, shown before a page paints
        attrs.border_pixel = 0;
        attrs.colormap = (c.xlib.XDefaultColormap)(c.display, screen);
        let window = (c.xlib.XCreateWindow)(
            c.display,
            parent,
            0,
            0,
            1,
            1,
            0,
            (c.xlib.XDefaultDepth)(c.display, screen),
            InputOutput as u32,
            (c.xlib.XDefaultVisual)(c.display, screen),
            CWBackPixel | CWBorderPixel | CWColormap,
            &mut attrs,
        );
        if window == 0 {
            return None;
        }
        (c.xlib.XStoreName)(c.display, window, CONTAINER_NAME.as_ptr());
        (c.xlib.XMapWindow)(c.display, window);
        // Chromium talks to the server on its own connection, so the window must exist there
        // before its id is handed over.
        (c.xlib.XSync)(c.display, 0);
        Some(window)
    }
}

/// Direct children of `window`, as reported by the X server.
fn children(c: &x11::Conn, window: std::os::raw::c_ulong) -> Vec<std::os::raw::c_ulong> {
    let (mut root, mut parent, mut list, mut count) = (0, 0, std::ptr::null_mut(), 0);
    unsafe {
        if (c.xlib.XQueryTree)(
            c.display,
            window,
            &mut root,
            &mut parent,
            &mut list,
            &mut count,
        ) == 0
        {
            return Vec::new();
        }
        if list.is_null() {
            return Vec::new();
        }
        let out = std::slice::from_raw_parts(list, count as usize).to_vec();
        (c.xlib.XFree)(list.cast());
        out
    }
}

/// Parent of `window`, or 0 if the server does not know it.
fn parent_of(c: &x11::Conn, window: std::os::raw::c_ulong) -> std::os::raw::c_ulong {
    let (mut root, mut parent, mut list, mut count) = (0, 0, std::ptr::null_mut(), 0);
    unsafe {
        if (c.xlib.XQueryTree)(
            c.display,
            window,
            &mut root,
            &mut parent,
            &mut list,
            &mut count,
        ) == 0
        {
            return 0;
        }
        if !list.is_null() {
            (c.xlib.XFree)(list.cast());
        }
    }
    parent
}

fn has_name(c: &x11::Conn, window: std::os::raw::c_ulong, name: &std::ffi::CStr) -> bool {
    let mut raw = std::ptr::null_mut();
    unsafe {
        if (c.xlib.XFetchName)(c.display, window, &mut raw) == 0 || raw.is_null() {
            return false;
        }
        let same = std::ffi::CStr::from_ptr(raw) == name;
        (c.xlib.XFree)(raw.cast());
        same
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
    let (w, h) = (width.max(1) as u32, height.max(1) as u32);
    let container = parent_of(c, window);
    unsafe {
        if container != 0 && has_name(c, container, CONTAINER_NAME) {
            // The container holds the page area; the page fills the container.
            (c.xlib.XMoveResizeWindow)(c.display, container, x, y, w, h);
            (c.xlib.XMoveResizeWindow)(c.display, window, 0, 0, w, h);
        } else {
            (c.xlib.XMoveResizeWindow)(c.display, window, x, y, w, h);
        }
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

#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_main_context_iteration(
        context: *mut std::ffi::c_void,
        may_block: std::os::raw::c_int,
    ) -> std::os::raw::c_int;
}

/// Dispatches Chromium's pending native events (X input, ConfigureNotify) without blocking.
///
/// With `external_message_pump`, Chromium on Linux watches its X connection through GLib's
/// default main context. Nothing in our winit loop iterates that context, so without this
/// the page never sees clicks, keys or resizes.
pub(crate) fn pump_native_events() {
    // Bounded so a flood of events cannot stall a UI frame.
    for _ in 0..64 {
        if unsafe { g_main_context_iteration(std::ptr::null_mut(), 0) } == 0 {
            break;
        }
    }
}
