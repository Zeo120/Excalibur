# Memory fixes — spec for OpenCode (cases from MEMORY_AUDIT.md)

Baseline (3 tabs, Xvfb 1366×768): 9 processes, PSS 650 MB, RSS 1400 MB.
Rules: no new dependencies, no globals, `target_os` only in `platform/` files, least state.
Case 9 (network service in process) is NOT done: security trade-off.

## Chromium level
- **1. Cache off tmpfs, no leaks.**
  - excalibur-core `platform/{linux,windows}.rs`: add `pub fn default_cache_dir() -> Option<PathBuf>`
    (Linux: `$XDG_CACHE_HOME/excalibur`, else `$HOME/.cache/excalibur`; Windows:
    `%LOCALAPPDATA%\Excalibur\Cache`). Re-export it like `default_data_dir`.
  - excalibur-cef `bootstrap.rs`: `cache_dir = default_cache_dir()/run-<pid>` (fallback: the
    current temp dir path). Before creating it, delete every sibling `run-<pid>` whose PID is not
    alive (Linux: `/proc/<pid>` missing; put the "is pid alive" check in excalibur-cef
    `platform/{linux,windows}.rs`, Windows via `OpenProcess`). Also move `log_file` into
    `default_cache_dir()/excalibur_cef.log`.
- **2, 3, 4, 5, 6, 7. Switches** in excalibur-cef `app.rs` `on_before_command_line_processing`
  (browser process):
  - `disk-cache-size=67108864`
  - `js-flags=--optimize-for-size`
  - `disable-gpu-shader-disk-cache`
  - `disable-features=SpareRendererForSitePerProcess,BackForwardCache` (ONE switch; Chromium
    keeps only the last `disable-features`)
  - `enable-low-end-device-mode` only when `config.low_end_mode` is true. Add
    `low_end_mode: bool` to `BrowserConfig` (default true) and persist it like the other
    settings in `storage/settings.rs`; add a checkbox "Low-end mode (less RAM, restart needed)"
    in the settings drawer.
- **8. Tab sleep.** Default `tab_sleep_timeout_secs` = 300. `MemorySnapshot` gets
  `system_available_pct: f32` (Linux: `MemAvailable / MemTotal` from `/proc/meminfo`; Windows:
  `GlobalMemoryStatusEx`). In `run_housekeeping`, when `system_available_pct < 15.0`, sleep the
  least-recently-active awake, unpinned, non-active tab (one per housekeeping tick).

## Host level
- **10.** Linux sampler: sum `Pss:` (kB) from `/proc/<pid>/smaps_rollup` (fall back to statm RSS
  only if smaps_rollup is unreadable; use `sysconf(_SC_PAGESIZE)` via libc-free
  `/proc/self/smaps_rollup` path, i.e. no page-size assumption).
- **11.** Walk only our tree: children from `/proc/<pid>/task/*/children`, recursively from
  `std::process::id()`. No full `/proc` scan, no HashMap.
- **12.** Sampler thread `.stack_size(128 * 1024)` (app/mod.rs).
- **13.** `CefEvent::RequestBlocked` carries only `tab_id` (drop `host: String`); progress events
  sent only when progress changed by ≥ 0.05 or reached 1.0 (keep the last value in
  `ClientContext` as an `AtomicU32` of the f32 bits).
- **14.** `CefRuntime::poll_events` returns `impl Iterator<Item = CefEvent> + '_`
  (`self.event_rx.try_iter()`); adapt `process_cef_events` (collect only if the borrow checker
  forces it — prefer looping with `while let Ok(ev) = self.runtime.try_recv_event()`).
- **15.** One `ResourceRequestHandler` per client: build it once in `build_client`, keep it in the
  request handler struct, return a clone (ref-count bump) from `resource_request_handler`.
- **16.** `on_before_resource_load`: get the host from the URL without allocating when allowed
  (convert the UTF-16 URL's host part into a `[u8; 256]` stack buffer, lower-case ASCII, then
  `DomainBlocker::matches_host`; make `matches_host` `pub`). Allocate nothing on the allow path.
- **17.** favicon.rs: `Vec::with_capacity(expected)` + `resize(expected, 0)` and read `expected`
  bytes; display.rs requests `max_image_size` 32 (logical; Chromium scales by DPR).
- **18.** `SharedAppState` stores `renderer_process_limit: u32` and `low_end_mode: bool`, not
  `BrowserConfig`.
- **19.** `open_tab`: `title: String::new()`; wherever the title is shown, fall back to the URL
  when the title is empty.
- **20.** `ActiveUiSnapshot.current_url`: avoid the per-frame clone (borrow, or store only what
  the frame needs; clone only when the omnibox text must be reset).
- **21.** `TabManager::idle_sleepable_count()` that counts without allocating; use it per frame.
- **22.** chrome.rs: RAM label string built only when `self.memory` changes (cache the formatted
  label next to `memory`); breakdown text built only when hovered; minimal-URL split returns
  `(&str, &str)`.
- **23.** history: unique index on `url`; `record_history` does
  `INSERT … ON CONFLICT(url) DO UPDATE SET title=excluded.title, visited_at=excluded.visited_at`;
  after insert, every 100th insert run `DELETE FROM history WHERE id NOT IN (SELECT id FROM
  history ORDER BY visited_at DESC LIMIT 10000)`. Migration: for existing DBs, delete duplicate
  rows (keep newest per url) before creating the unique index.
- **24.** drawer: clear `history` (and `shrink_to_fit`) when the drawer closes; re-query on
  keystroke only after 250 ms without typing (store one `Option<Instant>`).
- **25.** Remove `storage/bookmarks.rs` and the `bookmarks` table creation (leave existing tables
  in old DBs untouched) and any remaining bookmark code.

## Verify
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:' | grep -v '/build.rs:'
```
Add unit tests for: history dedupe + cap, `idle_sleepable_count`, the no-alloc host matcher,
the stale-cache sweep (with a fake dir). Do not commit.
