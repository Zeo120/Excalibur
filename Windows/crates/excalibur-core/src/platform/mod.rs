//! Windows implementation of system memory pressure and default data/cache directories.

#[cfg(not(target_os = "windows"))]
compile_error!(
    "This is the Windows build of Excalibur; build the other platform from its own folder."
);

use std::path::{Path, PathBuf};

/// Available physical memory as a percentage, from `GlobalMemoryStatusEx`.
pub fn system_available_pct() -> f32 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        (100u32.saturating_sub(status.dwMemoryLoad)) as f32
    } else {
        100.0
    }
}

/// Returns `%LOCALAPPDATA%\Excalibur`.
pub fn default_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Excalibur"))
}

/// Returns `%LOCALAPPDATA%\Excalibur\Cache`.
pub fn default_cache_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Excalibur").join("Cache"))
}

/// Creates `path` and missing parents; `%LOCALAPPDATA%` is already private to the user.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

/// Returns `%USERPROFILE%\Downloads`.
pub fn default_download_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(|dir| PathBuf::from(dir).join("Downloads"))
}
