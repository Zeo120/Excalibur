# Project Memory

## Next goal: UI/UX
Improve the browser chrome's UI/UX (sidebar, URL pill, tab strip, drawers in `crates/excalibur-app/src/app/` and `drawer.rs`). Design notes live in DESIGN.md and PRODUCT.md.

## Open items
- Chromium sandbox is still disabled (`no_sandbox: 1` in `crates/excalibur-cef/src/bootstrap.rs`). Enabling it on Windows needs the CEF sandbox library and `sandbox_info`; test on Windows.
- Command-line switches are passed straight to Chromium (`bootstrap.rs`); filter them before registering as a default browser.
- CEF cache dir and log use predictable temp paths (`bootstrap.rs`).

## Done
- Removed `--do-not-de-elevate`; popups only open for user-initiated http/https/about:blank URLs (PR #1).
- Split `app.rs`, `client.rs`, cef `lib.rs` and `storage.rs` into per-concern modules; added module docs and README source layout.
