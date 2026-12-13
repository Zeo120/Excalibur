//! OS-specific code lives in `linux/src` and `windows/src` at the repo root.
#[cfg(target_os = "linux")]
#[path = "../../../../linux/src/cef.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;
#[cfg(target_os = "windows")]
#[path = "../../../../windows/src/cef.rs"]
mod windows;
#[cfg(target_os = "windows")]
pub(crate) use windows::*;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("Excalibur supports Linux and Windows only");
