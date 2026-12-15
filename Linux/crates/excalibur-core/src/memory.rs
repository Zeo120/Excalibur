//! System memory pressure, used to put idle tabs to sleep sooner when RAM runs low.

/// Available system memory as a percentage of total (100.0 when unknown). Cheap: one read of
/// the OS's memory counters, with no per-process walk.
pub use crate::platform::system_available_pct;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_available_pct_is_a_percentage() {
        let pct = system_available_pct();
        assert!((0.0..=100.0).contains(&pct), "got {pct}");
    }
}
