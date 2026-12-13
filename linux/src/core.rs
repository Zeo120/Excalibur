//! Linux implementation of memory sampling and default data/cache directories.

use std::path::{Path, PathBuf};

use crate::memory::MemorySnapshot;

/// Samples working-set memory for the host process and all descendant Chromium processes.
pub fn sample_process_tree_memory() -> MemorySnapshot {
    let self_pid = std::process::id();
    let host_kb = process_pss_kb(self_pid).unwrap_or(0);

    let mut chromium_kb = 0u64;
    let mut child_count = 0usize;
    let mut stack = child_pids(self_pid);
    while let Some(pid) = stack.pop() {
        child_count += 1;
        chromium_kb += process_pss_kb(pid).unwrap_or(0);
        stack.extend(child_pids(pid));
    }

    let host_mb = kb_to_mb(host_kb);
    let chromium_mb = kb_to_mb(chromium_kb);
    MemorySnapshot {
        host_mb,
        chromium_mb,
        total_mb: host_mb + chromium_mb,
        child_process_count: child_count,
        system_available_pct: system_available_pct(),
    }
}

fn kb_to_mb(kb: u64) -> f64 {
    kb as f64 / 1024.0
}

/// Direct children of every thread of `pid`, from `/proc/<pid>/task/*/children`.
fn child_pids(pid: u32) -> Vec<u32> {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    let mut children = Vec::new();
    for task in tasks.flatten() {
        if let Ok(list) = std::fs::read_to_string(task.path().join("children")) {
            children.extend(
                list.split_whitespace()
                    .filter_map(|pid| pid.parse::<u32>().ok()),
            );
        }
    }
    children
}

/// Proportional set size of `pid`; shared pages are counted once across the tree.
fn process_pss_kb(pid: u32) -> Option<u64> {
    match std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
        Ok(rollup) => rollup
            .lines()
            .find_map(|line| line.strip_prefix("Pss:"))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kb| kb.parse().ok()),
        Err(_) => statm_rss_kb(pid),
    }
}

/// Fallback for kernels without `smaps_rollup`: resident pages converted with the real page size.
fn statm_rss_kb(pid: u32) -> Option<u64> {
    let statm = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages.saturating_mul(page_size_bytes()) / 1024)
}

fn page_size_bytes() -> u64 {
    // _SC_PAGESIZE is 30 on Linux glibc and musl; ask sysconf instead of assuming 4 KiB.
    const SC_PAGESIZE: std::os::raw::c_int = 30;
    extern "C" {
        fn sysconf(name: std::os::raw::c_int) -> std::os::raw::c_long;
    }
    let size = unsafe { sysconf(SC_PAGESIZE) };
    if size > 0 {
        size as u64
    } else {
        4096
    }
}

/// MemAvailable / MemTotal from `/proc/meminfo`; 100.0 when it cannot be read.
fn system_available_pct() -> f32 {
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
