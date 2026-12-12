# Project Memory

## Next goal: UI/UX
Improve the browser chrome's UI/UX (sidebar, URL pill, tab strip, drawers in `crates/excalibur-app/src/app/` and `drawer.rs`). Design notes live in DESIGN.md and PRODUCT.md.

## UI/UX progress
- Done: `TEXT_MUTED` raised to `#8a8a98` (>= 4.5:1 on shell/surface/pill); lock icon now warns on `http://` and has a tooltip.
- Ideas, not started: keyboard focus rings for icon buttons; screen-reader labels (egui `widget_info`); omnibox suggestions from history/bookmarks; empty-state copy in drawers; check text contrast on hover rows (muted is 3.95:1 on `BG_HOVER`).
- Can't be viewed here (no display/CEF): judge visual changes on a Windows build.

## Open items
- Chromium sandbox is still disabled (`no_sandbox: 1` in `crates/excalibur-cef/src/bootstrap.rs`). Enabling it on Windows needs the CEF sandbox library and `sandbox_info`; test on Windows.
- Command-line switches are passed straight to Chromium (`bootstrap.rs`); filter them before registering as a default browser.
- CEF cache dir and log use predictable temp paths (`bootstrap.rs`).

## Done
- Removed `--do-not-de-elevate`; popups only open for user-initiated http/https/about:blank URLs (PR #1).
- Split `app.rs`, `client.rs`, cef `lib.rs` and `storage.rs` into per-concern modules; added module docs and README source layout.
