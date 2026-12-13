//! Samples RAM use of the browser process and its Chromium children.

/// Live working-set / RSS memory breakdown for the Excalibur process tree.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MemorySnapshot {
    pub host_mb: f64,
    pub chromium_mb: f64,
    pub total_mb: f64,
    pub child_process_count: usize,
    /// Available system memory as a percentage of total (100.0 when unknown).
    pub system_available_pct: f32,
}

pub use crate::platform::sample_process_tree_memory;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_process_tree_reports_positive_host_memory() {
        let snap = sample_process_tree_memory();
        assert!(snap.host_mb > 0.0, "expected host_mb > 0, got {snap:?}");
        assert!(snap.total_mb >= snap.host_mb);
    }
}
