# Excalibur

Status: Active Chromium-Based Browser (`eframe`/`egui` + CEF `RuntimeStyle::ALLOY`)

## Overview

Excalibur is a low-memory desktop browser written in Rust. Native browser chrome runs in `eframe`/`egui` with no secondary JavaScript/Electron UI runtime, while web pages render in embedded Chromium child views via CEF.

## Workspace Architecture

- **[crates/excalibur-core](crates/excalibur-core)**:
  - `TabManager`: Multi-tab state, pinning, cycling, and idle/manual tab sleeping & waking.
  - `DomainBlocker`: Pre-network ad/tracker domain matching.
  - `Storage`: SQLite WAL persistence for bookmarks, browsing history, and `BrowserConfig` settings.
  - `normalize_url_or_search`: Omnibox URL vs. search query normalization.
  - `sample_process_tree_memory`: Live OS host + descendant Chromium RAM sampler (Windows Toolhelp / Linux `/proc`).
- **[crates/excalibur-cef](crates/excalibur-cef)**:
  - `CefRuntime`: CEF initialization (sandbox currently off: `no_sandbox`, `external_message_pump`, `--renderer-process-limit`, background services stripped), child browser lifecycle, visibility/resize management, and clean shutdown.
  - `ExcaliburClientHandle` / handlers: Custom Windows `do_close` destroying only the child HWND (so closing one tab never closes the browser window), popup routing to managed tabs, shortcut interception, subresource blocking, and favicon fetching via `on_favicon_urlchange` + `download_image`.
- **[crates/excalibur-app](crates/excalibur-app)**:
  - Zen-inspired dark zinc chrome (`240pt` vertical sidebar toggleable to a `42pt` compact top bar via `Ctrl+\` or `Alt+S`).
  - Integrated URL pill (HTTPS lock, select-all omnibox, tracker shield + count, bookmark star), tab favicons with domain monogram fallback, sleeping-tab restore cards, and Bookmarks / History / Settings drawers.

## Source Layout

Each file starts with a `//!` comment saying what it is responsible for.

```text
crates/
├── excalibur-core/src/        # no CEF or UI types; unit-tested
│   ├── lib.rs                 # re-exports
│   ├── config.rs              # BrowserConfig + defaults
│   ├── url.rs                 # omnibox input -> URL or search
│   ├── blocker.rs             # ad/tracker host matcher
│   ├── tab.rs                 # TabManager: tabs, pinning, sleep
│   ├── memory.rs              # process-tree RAM sampling
│   └── storage/               # SQLite (WAL)
│       ├── mod.rs             # Storage: open, schema, db path
│       ├── settings.rs        # load/save BrowserConfig
│       ├── bookmarks.rs
│       └── history.rs
├── excalibur-cef/src/         # everything that touches CEF
│   ├── lib.rs                 # re-exports
│   ├── bootstrap.rs           # startup, sub-processes, CEF settings
│   ├── app.rs                 # command-line switches, message pump hooks
│   ├── runtime.rs             # CefRuntime: create/show/resize/close browsers
│   ├── native.rs              # Win32 child-window helpers
│   └── client/                # per-tab CEF handlers -> CefEvent
│       ├── mod.rs             # CefEvent, BrowserShortcut, client wiring
│       ├── display.rs         # title, URL, favicon URL
│       ├── favicon.rs         # favicon bitmap download
│       ├── keyboard.rs        # browser shortcuts
│       ├── life_span.rs       # create/close, popup policy
│       ├── load.rs            # loading state
│       └── request.rs         # subresource blocking
└── excalibur-app/src/         # egui window
    ├── main.rs                # entry point
    ├── theme.rs, icons.rs     # colors, vector icons
    ├── drawer.rs              # bookmarks / history / settings drawers
    └── app/
        ├── mod.rs             # ExcaliburBrowserApp state + per-frame ui()
        ├── tabs.rs            # tab lifecycle
        ├── events.rs          # applies CefEvents to UI state
        ├── navigation.rs      # omnibox, bookmark & ad-block toggles
        ├── shortcuts.rs       # keyboard shortcuts
        ├── chrome.rs          # nav buttons, URL pill, sidebar, top bar
        ├── tab_widgets.rs     # tab rows, pinned tiles, pills, menu
        └── domain.rs          # domain label / monogram helpers
```

Data flow: CEF handlers in `excalibur-cef/src/client/` send `CefEvent`s over a channel; `app/events.rs` applies them each frame; UI actions call `CefRuntime` methods.

## Shortcuts

- `Ctrl+T` / `Ctrl+W`: New tab / Close tab (closing the last unpinned tab opens a new home tab)
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: Next / Previous tab
- `Ctrl+L` / `Escape`: Focus omnibox / Revert and unfocus omnibox
- `Ctrl+\` or `Alt+S`: Toggle vertical sidebar and compact top bar
- `Ctrl+D` / `Ctrl+B` / `Ctrl+H`: Bookmark page / Bookmarks drawer / History drawer
- `Ctrl+R` or `F5`: Reload (or wake sleeping tab)

## Building & Testing

Run the helper script from PowerShell (sets up MSVC/CMake/Ninja/Windows SDK/CEF paths, runs checks, builds release, and cleans intermediate build artifacts):

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

Or run workspace checks manually:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The release runtime is emitted at `D:\dev\excalibur-t\release\excalibur.exe` (or `<CARGO_TARGET_DIR>\release\excalibur.exe`).

## License

MIT License. Maintained by [Zeo120](https://github.com/Zeo120).
