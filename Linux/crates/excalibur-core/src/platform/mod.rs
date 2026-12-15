//! Linux implementation of system memory pressure and default data/cache directories.

#[cfg(not(target_os = "linux"))]
compile_error!(
    "This is the Linux build of Excalibur; build the other platform from its own folder."
);

use std::path::{Path, PathBuf};

/// MemAvailable / MemTotal from `/proc/meminfo`; 100.0 when it cannot be read.
pub fn system_available_pct() -> f32 {
    let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") else {
        return 100.0;
    };
    let (mut total, mut available) = (0u64, 0u64);
    for line in meminfo.lines() {
        let value = |rest: &str| -> u64 {
            rest.split_whitespace()
                .next()
                .and_then(|kb| kb.parse().ok())
                .unwrap_or(0)
        };
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total = value(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available = value(rest);
        }
    }
    if total == 0 {
        100.0
    } else {
        (available as f64 / total as f64 * 100.0) as f32
    }
}

/// Returns `$XDG_DATA_HOME/excalibur`, else `$HOME/.local/share/excalibur`.
pub fn default_data_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return Some(PathBuf::from(xdg).join("excalibur"));
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("excalibur")
    })
}

/// Returns `$XDG_CACHE_HOME/excalibur`, else `$HOME/.cache/excalibur`.
pub fn default_cache_dir() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        return Some(PathBuf::from(xdg).join("excalibur"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache").join("excalibur"))
}

/// Creates `path` (and missing parents) readable only by the user (0700). An existing folder
/// of ours is tightened to 0700 too, since it may hold cookies and history; one owned by
/// someone else (such as `/tmp`) is left alone.
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    match std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Ok(()),
        other => other,
    }
}

/// The user's Downloads folder: `XDG_DOWNLOAD_DIR` from `~/.config/user-dirs.dirs` (or the
/// environment), else `$HOME/Downloads`.
pub fn default_download_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let from_line = |line: &str| -> Option<PathBuf> {
        let value = line
            .trim()
            .strip_prefix("XDG_DOWNLOAD_DIR=")?
            .trim_matches('"');
        let path = match value.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(value),
        };
        path.is_absolute().then_some(path)
    };
    if let Some(dir) = std::env::var("XDG_DOWNLOAD_DIR")
        .ok()
        .and_then(|v| from_line(&format!("XDG_DOWNLOAD_DIR={v}")))
    {
        return Some(dir);
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs")) {
        if let Some(dir) = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .find_map(from_line)
        {
            return Some(dir);
        }
    }
    Some(home.join("Downloads"))
}
