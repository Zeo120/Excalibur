//! CEF integration for Excalibur: process bootstrap, the `CefRuntime` that owns all
//! browser views, and the per-tab client handlers that report events to the UI.

pub mod app;
mod bootstrap;
pub mod client;
mod platform;
mod runtime;

pub use bootstrap::{bootstrap_cef, CefLibraryGuard, StartupOutcome};
pub use client::{
    BrowserShortcut, CefEvent, DownloadState, ExcaliburClientHandle, HostKey, HostKeyCode,
};
pub use runtime::CefRuntime;
