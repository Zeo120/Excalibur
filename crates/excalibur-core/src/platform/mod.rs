//! OS-specific code lives in `linux/src` and `windows/src` at the repo root.
#[cfg(target_os = "linux")]
#[path = "../../../../linux/src/core.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "windows")]
#[path = "../../../../windows/src/core.rs"]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
compile_error!("Excalibur supports Linux and Windows only");
