//! Linux implementation of memory sampling and default data directory.

use std::path::PathBuf;

use crate::memory::MemorySnapshot;

/// Samples working-set memory for the host process and all descendant Chromium processes.
pub fn sample_process_tree_memory() -> MemorySnapshot {
    use std::collections::{HashMap, HashSet};

    let self_pid = std::process::id();
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut rss_kb_map: HashMap<u32, u64> = HashMap::new();

    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            if let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) {
                if let Some(close_paren) = stat.rfind(')') {
                    let fields: Vec<&str> = stat[close_paren + 2..].split_whitespace().collect();
                    if let Some(ppid) = fields.get(1).and_then(|s| s.parse::<u32>().ok()) {
                        children_map.entry(ppid).or_default().push(pid);
                    }
                }
            }
            if let Ok(statm) = std::fs::read_to_string(entry.path().join("statm")) {
                if let Some(pages) = statm
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    rss_kb_map.insert(pid, pages * 4);
                }
            }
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

    let host_mb = rss_kb_map.get(&self_pid).copied().unwrap_or(0) as f64 / 1024.0;
    let chromium_kb: u64 = descendants
        .iter()
        .filter_map(|pid| rss_kb_map.get(pid))
        .sum();
    let chromium_mb = chromium_kb as f64 / 1024.0;

    MemorySnapshot {
        host_mb,
        chromium_mb,
        total_mb: host_mb + chromium_mb,
        child_process_count: descendants.len(),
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
