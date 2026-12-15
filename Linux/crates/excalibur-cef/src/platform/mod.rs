//! Linux Xlib implementations of the platform window helpers.

#[cfg(not(target_os = "linux"))]
compile_error!(
    "This is the Linux build of Excalibur; build the other platform from its own folder."
);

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
            // A page is about to be created in it; it may have been hidden while the active
            // tab slept.
            unsafe {
                (c.xlib.XMapWindow)(c.display, child);
            }
            return Some(child);
        }
    }
    unsafe {
        let screen = (c.xlib.XDefaultScreen)(c.display);
        let mut attrs: XSetWindowAttributes = std::mem::zeroed();
        attrs.background_pixel = 0x00_00_00; // theme::BG_SHELL, shown before a page paints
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

/// Places the content container at `bounds` (eframe window coordinates) and returns where the
/// new CEF view goes inside it: the container's origin, at full size.
pub(crate) fn child_bounds(
    parent: sys::cef_window_handle_t,
    bounds: (i32, i32, i32, i32),
) -> (i32, i32, i32, i32) {
    let (x, y, w, h) = bounds;
    if let Some(c) = x11::conn() {
        unsafe {
            (c.xlib.XMoveResizeWindow)(c.display, parent, x, y, w.max(1) as u32, h.max(1) as u32);
            (c.xlib.XSync)(c.display, 0);
        }
    }
    (0, 0, w, h)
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

/// Lets CEF close a tab's view itself. On X11 CEF sends `WM_DELETE_WINDOW` to its own child
/// window, which tears the browser down and ends its renderer. Destroying that window from our
/// Xlib connection instead left the browser (and its renderer process) alive.
pub(crate) fn close_native_child(_host: &cef::BrowserHost) -> bool {
    false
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
    let container = parent_of(c, window);
    let is_container = container != 0 && has_name(c, container, CONTAINER_NAME);
    unsafe {
        if visible {
            (c.xlib.XMapWindow)(c.display, window);
            if is_container {
                (c.xlib.XMapWindow)(c.display, container);
            }
        } else {
            (c.xlib.XUnmapWindow)(c.display, window);
            // With no page left showing, hide the black container too, so the UI drawn
            // behind it (such as the sleeping-tab card) is visible.
            if is_container && !children(c, container).into_iter().any(|w| is_mapped(c, w)) {
                (c.xlib.XUnmapWindow)(c.display, container);
            }
        }
        (c.xlib.XFlush)(c.display);
    }
}

fn is_mapped(c: &x11::Conn, window: std::os::raw::c_ulong) -> bool {
    unsafe {
        let mut attrs: x11_dl::xlib::XWindowAttributes = std::mem::zeroed();
        (c.xlib.XGetWindowAttributes)(c.display, window, &mut attrs) != 0
            && attrs.map_state != x11_dl::xlib::IsUnmapped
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

/// Whether Chromium's sandbox can run here. We ship no setuid `chrome-sandbox`, so Chromium
/// needs unprivileged user namespaces. A forked child tries what Chromium does first: enter a
/// new user namespace and map its own uid. Ubuntu's AppArmor rule lets the first step pass and
/// fails the second, so both are checked. Must run while the process is single-threaded.
pub(crate) fn sandbox_available() -> bool {
    use std::os::raw::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn fork() -> c_int;
        fn unshare(flags: c_int) -> c_int;
        fn _exit(status: c_int) -> !;
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
        fn open(path: *const c_char, flags: c_int, ...) -> c_int;
        fn write(fd: c_int, buf: *const c_void, len: usize) -> isize;
        fn getuid() -> u32;
    }
    const CLONE_NEWUSER: c_int = 0x1000_0000;
    const O_WRONLY: c_int = 1;

    // "0 <uid> 1", built before fork: the child must not allocate.
    let mut map = [0u8; 32];
    let mut len = 0;
    for b in b"0 " {
        map[len] = *b;
        len += 1;
    }
    let uid = unsafe { getuid() };
    let digits = uid.to_string();
    for b in digits.bytes().chain(*b" 1") {
        map[len] = b;
        len += 1;
    }

    unsafe {
        let pid = fork();
        if pid == 0 {
            let ok = unshare(CLONE_NEWUSER) == 0 && {
                let fd = open(c"/proc/self/uid_map".as_ptr(), O_WRONLY);
                fd >= 0 && write(fd, map.as_ptr().cast(), len) == len as isize
            };
            _exit(if ok { 0 } else { 1 });
        }
        if pid < 0 {
            return false;
        }
        let mut status = 0;
        // Exited normally (low 7 bits zero) with code 0.
        waitpid(pid, &mut status, 0) == pid && status & 0x7f == 0 && (status >> 8) & 0xff == 0
    }
}

/// True while a process with `pid` exists.
pub(crate) fn is_process_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

/// The native event CEF passes alongside each key event (unused; only its type differs by OS).
pub(crate) type OsEvent = cef::sys::XEvent;

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: std::os::raw::c_int,
    events: std::os::raw::c_short,
    revents: std::os::raw::c_short,
}

#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_main_context_acquire(context: *mut std::ffi::c_void) -> std::os::raw::c_int;
    fn g_main_context_release(context: *mut std::ffi::c_void);
    fn g_main_context_prepare(
        context: *mut std::ffi::c_void,
        priority: *mut std::os::raw::c_int,
    ) -> std::os::raw::c_int;
    fn g_main_context_query(
        context: *mut std::ffi::c_void,
        max_priority: std::os::raw::c_int,
        timeout: *mut std::os::raw::c_int,
        fds: *mut PollFd,
        n_fds: std::os::raw::c_int,
    ) -> std::os::raw::c_int;
    fn g_main_context_check(
        context: *mut std::ffi::c_void,
        max_priority: std::os::raw::c_int,
        fds: *mut PollFd,
        n_fds: std::os::raw::c_int,
    ) -> std::os::raw::c_int;
    fn g_main_context_dispatch(context: *mut std::ffi::c_void);
}

unsafe extern "C" {
    fn poll(
        fds: *mut PollFd,
        nfds: std::os::raw::c_ulong,
        timeout: std::os::raw::c_int,
    ) -> std::os::raw::c_int;
}

/// What the UI thread hands the watcher after each pump: GLib's fds, and whether GLib
/// already has work ready without waiting on any of them.
struct Watch {
    fds: Vec<PollFd>,
    ready_now: bool,
}

/// Drives Chromium's native (X11) events.
///
/// With `external_message_pump`, Chromium on Linux reads its X connection through GLib's
/// default main context, which nothing in our winit loop runs. [`NativePump::pump`] runs one
/// non-blocking GLib iteration on the UI thread. A watcher thread then sleeps in `poll()` on
/// GLib's fds and wakes the UI only when one becomes readable, so input over the page is
/// handled at once and an idle browser costs no CPU.
pub(crate) struct NativePump {
    watch_tx: std::sync::mpsc::SyncSender<Watch>,
}

impl NativePump {
    pub(crate) fn new(state: std::sync::Arc<crate::app::SharedAppState>) -> Self {
        let (watch_tx, watch_rx) = std::sync::mpsc::sync_channel::<Watch>(1);
        let spawned = std::thread::Builder::new()
            .name("excalibur-x-watch".to_owned())
            .stack_size(64 * 1024)
            .spawn(move || {
                // Ends when the runtime (the sender) is dropped.
                // A GLib source can report "ready" on every iteration while having nothing to
                // do; waking at once each time redrew the window ~170 times a second while
                // idle. Real fd activity always wakes at once; repeated "ready" without fd
                // activity backs off (1, 2, 4 … 100 ms) and resets on the first real event.
                let mut backoff_ms: i32 = 0;
                for mut watch in watch_rx {
                    let n = watch.fds.len() as std::os::raw::c_ulong;
                    let wait = if watch.ready_now { backoff_ms } else { -1 };
                    let ready = unsafe { poll(watch.fds.as_mut_ptr(), n, wait) };
                    if ready < 0 {
                        continue;
                    }
                    backoff_ms = if watch.ready_now && ready == 0 {
                        (backoff_ms * 2).clamp(1, 100)
                    } else {
                        0
                    };
                    state.wake(0);
                }
            });
        if let Err(err) = spawned {
            eprintln!("excalibur: X event watcher not started ({err}); input may lag");
        }
        Self { watch_tx }
    }

    /// One GLib iteration (prepare, query, poll with no wait, check, dispatch), then hands the
    /// fds to the watcher. Runs on the UI thread before `do_message_loop_work`.
    pub(crate) fn pump(&self) {
        let ctx = std::ptr::null_mut();
        let mut fds = vec![
            PollFd {
                fd: -1,
                events: 0,
                revents: 0
            };
            16
        ];
        unsafe {
            if g_main_context_acquire(ctx) == 0 {
                return;
            }
            let mut priority = 0;
            g_main_context_prepare(ctx, &mut priority);
            let mut timeout = 0;
            let mut n = g_main_context_query(
                ctx,
                priority,
                &mut timeout,
                fds.as_mut_ptr(),
                fds.len() as _,
            );
            if n as usize > fds.len() {
                fds.resize(
                    n as usize,
                    PollFd {
                        fd: -1,
                        events: 0,
                        revents: 0,
                    },
                );
                n = g_main_context_query(
                    ctx,
                    priority,
                    &mut timeout,
                    fds.as_mut_ptr(),
                    fds.len() as _,
                );
            }
            fds.truncate(n.max(0) as usize);
            poll(fds.as_mut_ptr(), fds.len() as _, 0);
            if g_main_context_check(ctx, priority, fds.as_mut_ptr(), n) != 0 {
                g_main_context_dispatch(ctx);
            }
            g_main_context_release(ctx);
            for fd in &mut fds {
                fd.revents = 0;
            }
            // timeout == 0 means a source (e.g. queued X events) is ready without fd activity.
            // A full channel means the watcher already has a pending set; skipping is fine.
            let _ = self.watch_tx.try_send(Watch {
                fds,
                ready_now: timeout == 0,
            });
        }
    }
}

/// True while a mouse button is held. A page focus request that arrives during a click is
/// the user choosing the page; any other request is the page grabbing focus by itself.
pub(crate) fn pointer_button_down() -> bool {
    use x11_dl::xlib::{Button1Mask, Button2Mask, Button3Mask};
    let Some(c) = x11::conn() else { return false };
    let (mut root, mut child, mut rx, mut ry, mut wx, mut wy, mut mask) = (0, 0, 0, 0, 0, 0, 0);
    unsafe {
        let root_window = (c.xlib.XDefaultRootWindow)(c.display);
        (c.xlib.XQueryPointer)(
            c.display,
            root_window,
            &mut root,
            &mut child,
            &mut rx,
            &mut ry,
            &mut wx,
            &mut wy,
            &mut mask,
        );
    }
    mask & (Button1Mask | Button2Mask | Button3Mask) != 0
}
