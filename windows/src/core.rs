//! Windows implementation of memory sampling and default data/cache directories.

use std::path::{Path, PathBuf};

use crate::memory::MemorySnapshot;

/// Samples working-set memory for the host process and all descendant Chromium processes.
pub fn sample_process_tree_memory() -> MemorySnapshot {
    use std::collections::{HashMap, HashSet};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{
                GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_VM_READ,
            },
        },
    };

    let self_pid = unsafe { GetCurrentProcessId() };
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut entry) != 0 {
                loop {
                    children_map
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut descendants = HashSet::new();
    let mut stack = vec![self_pid];
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children_map.get(&pid) {
            for &kid in kids {
                if kid != self_pid && descendants.insert(kid) {
                    stack.push(kid);
                }
            }
        }
    }

    let query_mb = |pid: u32| -> f64 {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
            if handle.is_null() {
                return 0.0;
            }
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let ok = K32GetProcessMemoryInfo(handle, &mut counters, size);
            CloseHandle(handle);
            if ok != 0 {
                counters.WorkingSetSize as f64 / (1024.0 * 1024.0)
            } else {
                0.0
            }
        }
    };

    let host_mb = query_mb(self_pid);
    let mut chromium_mb = 0.0;
    for &pid in &descendants {
        chromium_mb += query_mb(pid);
    }

    MemorySnapshot {
        host_mb,
        chromium_mb,
        total_mb: host_mb + chromium_mb,
        child_process_count: descendants.len(),
        system_available_pct: system_available_pct(),
    }
}

/// Available physical memory as a percentage, from `GlobalMemoryStatusEx`.
fn system_available_pct() -> f32 {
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
