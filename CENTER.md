# Single centred URL bar (default toolbar) — spec for OpenCode

User ask: "Default to just 1 single URL bar in the middle".

## C1. Toolbar layout (crates/excalibur-app/src/app/chrome.rs, `show_toolbar`)
- By default the toolbar shows only the URL pill, centred horizontally in the toolbar.
- Pill width = `min(toolbar inner width - 2 * 96.0, theme::URL_BAR_MAX_W)` with
  `URL_BAR_MAX_W = 680.0` (points, in theme.rs), never below 160 pt. Centre it by adding
  `(available - pill_w) / 2` space before it (no extra state).
- The nav controls (sidebar toggle, back, forward, reload/stop) and the utility controls
  (sleep, RAM) are NOT drawn unless the pointer is over the toolbar panel this frame:
  `ui.rect_contains_pointer(panel_rect)` using the previous frame's rect from
  `ctx.memory`/`ui.max_rect()` of the panel. When shown, nav controls sit at the left edge and
  utilities at the right edge; the pill stays centred and does not move.
- Keyboard shortcuts keep working regardless (Alt+Left/Right, F5, Ctrl+R, Ctrl+\, Alt+S).
- The loading line (2 pt) and the status-line hints stay as they are.
- No new fields on `ExcaliburBrowserApp`; hover is read every frame.

## C2. Fix (found by the reviewer)
- crates/excalibur-cef/src/client/display.rs `on_loading_progress_change`: CEF already gives
  0.0–1.0; remove the `/ 100.0`.

## Verify
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:' | grep -v '/build.rs:'
```
The build starts from a clean target (CEF is downloaded again), so the first build is slow.
Do not commit.
