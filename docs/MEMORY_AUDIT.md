# Memory audit — 25 cases (2026-12-13, at ef89028)

Measured on the dev laptop (7.4 GiB RAM, `/tmp` is **tmpfs**, i.e. RAM), Xvfb 1366×768,
3 tabs (DuckDuckGo, GitHub, Wikipedia): **10 processes, 708 MB PSS** (real share of RAM),
1587 MB RSS (what the toolbar shows today).

Impact: **High** = tens to hundreds of MB, **Med** = a few MB or grows over time,
**Low** = allocation churn / KBs. "Measured" means seen on this machine; the rest are estimates.

## A. Chromium and OS level (largest wins)

| # | Where | What wastes memory | Impact | Fix |
|---|---|---|---|---|
| 1 | `excalibur-cef/src/bootstrap.rs:53-56`, `runtime.rs:279` | Cache dir lives in `/tmp` (tmpfs = RAM), one per PID. It is removed only after `shutdown()` returns, but CEF hits `Check failed: observers_.empty()` at shutdown and aborts first; crashes and kills leak it too. **Measured: 34 stale dirs = 320 MB of RAM** right now. | High (measured) | Cache under `$XDG_CACHE_HOME/excalibur` (disk); sweep dirs of dead PIDs at startup; remove before `shutdown()` where possible. |
| 2 | `excalibur-cef/src/app.rs:189` | No HTTP disk-cache cap; on tmpfs that cache is RAM. | High | `--disk-cache-size=67108864` (64 MB), plus #1. |
| 3 | `app.rs:189` | Not using Chromium's low-end mode (smaller raster tiles, discardable memory, smaller caches). Our target is low-end hardware. | High | `--enable-low-end-device-mode` by default; opt-out in settings. |
| 4 | `app.rs:189` | Chromium pre-spawns a **spare renderer** (an idle process, ~20–60 MB). | High | `--disable-features=SpareRendererForSitePerProcess`. |
| 5 | `app.rs:189` | Back/forward cache keeps the previous page of every tab alive in memory. | High | `--disable-features=BackForwardCache` (same flag list as #4). |
| 6 | `app.rs:189` | V8 tuned for speed, not size. | Med | `--js-flags=--optimize-for-size`. |
| 7 | `app.rs:189` | GPU shader disk cache written into the cache dir (tmpfs, see #1). | Med | `--disable-gpu-shader-disk-cache`. |
| 8 | `excalibur-core/src/config.rs:24`, `app/tabs.rs:133` | Background tabs stay alive 10 min; each idle renderer measured at **65–100 MB PSS**. No reaction to low memory. | High (measured) | Default 300 s; also sleep least-recently-used tabs when `MemAvailable` < 15 %. |
| 9 | process model | 3 tabs → 10 processes; the network-service utility alone is **46 MB PSS** (measured). | Med | Optional `--enable-features=NetworkServiceInProcess` for low-RAM machines (security trade-off: network code joins the browser process; keep off by default). |

## B. Host (our Rust code)

| # | Where | What wastes memory | Impact | Fix |
|---|---|---|---|---|
| 10 | `excalibur-core/src/platform/linux.rs:28-35` | RAM readout sums **RSS**, counting shared libcef pages once per process: shows **1587 MB vs 708 MB real** (measured). The warning colours trigger too early; `pages * 4` assumes 4 KiB pages. | Med (measured) | Sum `Pss:` from `/proc/<pid>/smaps_rollup`. |
| 11 | `linux.rs:15-38` | Every 5 s scans **all of `/proc`** (every process on the system), reading 2 files each and building a `HashMap<u32, Vec<u32>>`. | Med | Walk only our tree via `/proc/<pid>/task/*/children`. |
| 12 | `excalibur-app/src/app/mod.rs:136` | Memory-sampler thread gets the default 2 MiB stack (the X watcher uses 64 KiB). | Low | `.stack_size(64 * 1024)`. |
| 13 | `bootstrap.rs:34` | CEF→UI event channel is **unbounded**. While the window is minimized and not drawing, `LoadProgress`, `RequestBlocked { host: String }` and `FaviconUpdated` (up to 16 KB RGBA) pile up without limit. | Med | Coalesce progress per tab, cap with `sync_channel`, or drain in `logic()`. |
| 14 | `runtime.rs:61` | `poll_events` allocates a new `Vec` every frame. | Low | Return `self.event_rx.try_iter()`. |
| 15 | `client/request.rs:92` | A new `ResourceRequestHandler` (CEF ref-counted object + `Arc` clone) for **every subresource** (hundreds per page). | Med | One handler per client, created once in `ClientContext`. |
| 16 | `client/request.rs:113` | Every request URL converted UTF-16 → heap `String`, even when allowed (the common case). | Low | Extract the host into a stack buffer, allocate only when blocking. |
| 17 | `client/favicon.rs:49`, `display.rs:65` | Zero-fills `bin.size()` bytes then truncates (keeps capacity); asks for 64 px icons drawn at 16–20 pt. | Low | `Vec::with_capacity(expected)`; request `32 * pixels_per_point`. |
| 18 | `bootstrap.rs:35`, `app.rs:115` | `SharedAppState` holds a full `BrowserConfig` clone (URLs, templates) only to read `renderer_process_limit`. | Low | Store the `u32`. |
| 19 | `excalibur-core/src/tab.rs:44` | New tab's `title` is a second copy of the URL until the real title arrives. | Low | Empty title; UI falls back to the URL when empty. |
| 20 | `app/mod.rs:240` | Active tab URL cloned into the UI snapshot **every frame**. | Low | Borrow `&str` from `self.tabs` for the frame. |
| 21 | `app/mod.rs:258` | `idle_sleepable_ids()` builds a `Vec` every frame just to call `.len()`. | Low | Add `idle_sleepable_count()` that counts. |
| 22 | `app/chrome.rs:252-264, 470` | RAM label + breakdown `format!`ed every frame even when not hovered; minimal-URL split allocates two `String`s per frame. | Low | Format the label only when the snapshot changes; breakdown only on hover; split into `&str`s. |
| 23 | `excalibur-core/src/storage/history.rs:28` | History inserts a row per visit forever: no dedupe, no cap. DB and SQLite page cache grow without bound. | Med (grows) | `INSERT … ON CONFLICT(url) DO UPDATE` with a unique URL index; keep the newest 10 000 rows. |
| 24 | `excalibur-app/src/drawer.rs:60, 143` | Drawer keeps 100 history rows (with `String`s) after it closes; re-queries SQLite on every keystroke. | Low | Clear on close; query once per change after a short idle. |
| 25 | `storage/mod.rs:61`, `storage/bookmarks.rs` | Bookmarks UI was removed, but the table is still created and its code still compiled in. | Low | Remove `bookmarks.rs` and the table (or keep behind a feature). |

## Not memory, found on the way
- `client/display.rs:78`: `on_loading_progress_change` divides by 100, but CEF already reports
  0.0–1.0, so the new progress line stays near zero.

## Suggested order
1, 2, 3, 4, 5, 8 first (each is tens to hundreds of MB), then 10 (so the readout tells the
truth), then the rest. Measure PSS before and after each group with the same 3-tab scenario.
