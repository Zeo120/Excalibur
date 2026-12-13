# Top bar rework — spec for OpenCode

User verdict on the current UI: "UI is Trash". Reference they like: a flat dark browser with
one compact top row and a slim vertical tab strip. Match its look with our own code; no
copying of any product's assets or names.

Reference layout (measured at 1340 px wide, 1×):
- One top row, ~40 px tall, same near-black as the tab strip. No separate OS title bar.
- Left of the row, aligned over the tab strip: sidebar toggle, back, forward, reload. 16 px line
  icons in 32×32 hit boxes, muted grey (disabled = darker grey), white on hover with a soft
  rounded hover fill. Always visible.
- URL field starts right after the nav group with a gap, NOT a heavy pill: no border, no outline,
  no orange. Background only on a small rounded "search" chip at its left (≈ 50×24, radius 12,
  fill slightly lighter than the bar). Placeholder text "Search or enter address" in muted grey.
- Left tab strip ~48 px wide, always visible; active tab = favicon in a 32 px circle with a
  lighter fill; "+" under the tabs.
- Page area is inset: its top-left corner is rounded (~8 px) and separated from the chrome by a
  1 px hairline, so the chrome reads as a frame around the page.

## R1. Window without OS title bar (window.rs, app)
- `.with_decorations(false)`. The empty part of the toolbar row is a drag area:
  `ViewportCommand::StartDrag` on primary drag start, double-click toggles
  `ViewportCommand::Maximized`.
- Window buttons at the far right of the row: minimise, maximise/restore, close — 12 px line
  icons in 32×28 boxes, muted, hover fill BG_HOVER (close hover: STATUS_DANGER fill, white icon).
- Resize: 5 pt invisible zones on the window's left edge, top edge and the top-left/top-right
  corners (the only edges egui owns; page child window covers the rest) send
  `ViewportCommand::BeginResize(direction)` and set the matching resize cursor.
- Window title is still set (taskbar), just not drawn.

## R2. Toolbar row (chrome.rs `show_toolbar`)
- Height `TOOLBAR_H = 40`. Fill `BG_SHELL`. No hover-reveal: nav and window buttons always
  drawn. Undo the "controls only on hover" logic from the previous pass.
- Nav group at left: sidebar toggle, back, forward, reload/stop (same actions/hints as today).
  Back/forward drawn in `TEXT_MUTED.gamma_multiply(0.5)` when unavailable.
- URL field: starts 24 pt after the nav group, width `min(remaining - window buttons - 16,
  URL_BAR_MAX_W)`; left-aligned (not centred). Drawn as: transparent background, no stroke.
  When focused: fill `BG_PILL`, corner radius 8, **no orange stroke** (use a 1 px
  `BORDER_HAIRLINE` stroke at most). Hover (unfocused): fill `BG_PILL` at 60 %.
- Lock/shield icons stay but in `TEXT_MUTED`; the shield turns STATUS_SUCCESS only when it has
  blocked something on this page.
- Utilities (sleep, RAM) live just left of the window buttons, muted; RAM text only ≥ 760 pt.
- Progress line and status-line hints unchanged.

## R3. Tab strip (chrome.rs `show_tab_strip`)
- Icons mode width 48. Each tab: favicon centred in a 32 pt circle; active tab circle fill
  `BG_HOVER`, no orange accent bar in Icons mode (keep the bar for Labels mode). Sleeping tabs:
  favicon at 40 % opacity (no orange dot).
- "+" button directly below the last tab (not at the top), muted, hover fill.

## R4. Page frame
- The page rect (CEF bounds) is inset by 0 on the right/bottom, but the chrome paints a 1 px
  `BORDER_HAIRLINE` line along the page's top and left edges and a rounded 8 pt corner
  (paint a BG_SHELL quarter-circle mask into the page's top-left corner area by insetting the
  page bounds 1 pt and drawing the hairline/corner in egui).
- Remove any grey band between toolbar and page: everything around the page is `BG_SHELL`.

## R5. Theme
- `BG_PILL` = rgb(28,27,34) (a touch lighter so the focused field is visible on black).
- Keep pure black shell. ACCENT stays for the progress line, Labels-mode accent bar and
  selection only.

## Verify
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:' | grep -v '/build.rs:'
```
First build is from a clean target (CEF re-downloads); that is expected. Do not commit.
