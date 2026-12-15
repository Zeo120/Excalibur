# Excalibur

Status: Active Chromium-Based Browser (`eframe`/`egui` + CEF `RuntimeStyle::ALLOY`)

## Overview

Excalibur is a low-memory desktop browser written in Rust. Native browser chrome runs in `eframe`/`egui` with no secondary JavaScript/Electron UI runtime, while web pages render in embedded Chromium child views via CEF.

## Workspace Architecture

- **[crates/excalibur-core](crates/excalibur-core)**:
  - `TabManager`: Multi-tab state, pinning, cycling, and idle/manual tab sleeping & waking (idle tabs sleep after 30 minutes, sooner under memory pressure).
  - `DomainBlocker`: Pre-network ad/tracker domain matching.
  - `Storage`: SQLite WAL persistence for browsing history and `BrowserConfig` settings.
  - `normalize_url_or_search`: Omnibox URL vs. search query normalization.
  - `system_available_pct`: System memory pressure check that puts idle tabs to sleep sooner when RAM runs low.
- **[crates/excalibur-cef](crates/excalibur-cef)**:
  - `CefRuntime`: CEF initialization (Chromium's sandbox is on when the machine allows unprivileged user namespaces, otherwise Excalibur starts unsandboxed with a warning; Chromium runs its message loop on its own thread, `EXCALIBUR_CEF_THREAD=0` pumps it from egui instead; `--renderer-process-limit`, background services stripped), child browser lifecycle, visibility/resize management, and clean shutdown.
  - `ExcaliburClientHandle` / handlers: Custom Windows `do_close` destroying only the child HWND (so closing one tab never closes the browser window), popup routing to managed tabs, shortcut interception, subresource blocking, and favicon fetching via `on_favicon_urlchange` + `download_image`.
- **[crates/excalibur-app](crates/excalibur-app)**:
  - Zen-inspired dark zinc chrome (`240pt` vertical sidebar toggleable to a `42pt` compact top bar via `Ctrl+\` or `Alt+S`).
  - Integrated URL pill (HTTPS lock, select-all omnibox, tracker shield + count), tab favicons with domain monogram fallback, sleeping-tab restore cards, and History / Settings drawers.
  - On Linux, a second launch hands its URL to the already-running window over a Unix socket at `$XDG_RUNTIME_DIR/excalibur.sock` instead of opening a new window.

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
│   ├── memory.rs              # system memory pressure check
│   ├── platform/mod.rs        # #[path] to linux/src/core.rs or windows/src/core.rs
│   └── storage/               # SQLite (WAL)
│       ├── mod.rs             # Storage: open, schema, db path
│       ├── settings.rs        # load/save BrowserConfig
│       └── history.rs
├── excalibur-cef/src/         # everything that touches CEF
│   ├── lib.rs                 # re-exports
│   ├── bootstrap.rs           # startup, sub-processes, CEF settings
│   ├── app.rs                 # command-line switches, message pump hooks
│   ├── runtime.rs             # CefRuntime: create/show/resize/close browsers
│   ├── platform/mod.rs        # #[path] to linux/src/cef.rs or windows/src/cef.rs
│   └── client/                # per-tab CEF handlers -> CefEvent
│       ├── mod.rs             # CefEvent, BrowserShortcut, client wiring
│       ├── display.rs         # title, URL, favicon URL
│       ├── favicon.rs         # favicon bitmap download
│       ├── focus.rs           # page focus tracking
│       ├── keyboard.rs        # browser shortcuts
│       ├── life_span.rs       # create/close, popup policy
│       ├── load.rs            # loading state
│       └── request.rs         # subresource blocking
└── excalibur-app/src/         # egui window
    ├── main.rs                # entry point
    ├── args.rs, profile.rs    # CLI args, settings load
    ├── engine.rs, window.rs   # CEF startup, eframe window setup/teardown
    ├── logging.rs             # tracing setup
    ├── theme.rs, icons.rs     # colors, vector icons
    ├── drawer.rs              # history / settings drawers
    ├── platform/mod.rs        # #[path] to linux/src/app.rs or windows/src/app.rs
    └── app/
        ├── mod.rs             # ExcaliburBrowserApp state + per-frame ui()
        ├── tabs.rs            # tab lifecycle, sleep/wake, housekeeping
        ├── events.rs          # applies CefEvents to UI state
        ├── navigation.rs      # omnibox navigation, ad-block toggle
        ├── shortcuts.rs       # keyboard shortcuts
        ├── chrome.rs          # nav buttons, URL pill, sidebar, top bar
        ├── tab_widgets.rs     # tab rows, pinned tiles, pills, menu
        └── domain.rs          # domain label / monogram helpers

linux/src/                     # OS-specific code, pulled in via #[path]
├── core.rs                    # memory pressure, default data/cache dirs
├── cef.rs                     # X11 child-window embedding, sandbox check, GLib pump (pumped mode)
└── app.rs                     # single-instance socket ($XDG_RUNTIME_DIR/excalibur.sock)

windows/src/                   # OS-specific code, pulled in via #[path]
├── core.rs                    # memory pressure, default data/cache dirs
├── cef.rs                     # Win32 child-window embedding, sandbox stub
└── app.rs                     # system font loading
```

Data flow: CEF handlers in `excalibur-cef/src/client/` send `CefEvent`s over a channel; `app/events.rs` applies them each frame; UI actions call `CefRuntime` methods.

## Shortcuts

- `Ctrl+T` / `Ctrl+W`: New tab / Close tab (closing the last unpinned tab opens a new home tab)
- `Ctrl+Tab` / `Ctrl+Shift+Tab`: Next / Previous tab
- `Ctrl+L` / `Escape`: Focus omnibox / Revert and unfocus omnibox
- `Ctrl+\` or `Alt+S`: Toggle vertical sidebar and compact top bar
- `Ctrl+H`: History drawer
- `Ctrl+R` or `F5`: Reload (or wake sleeping tab)

## Building & Testing

- **Linux:** `linux/install.sh` builds and installs the app with a desktop launcher, shipping the English (`en-US`) Chromium locale only. See [linux/README.md](linux/README.md).
- **Windows:** `windows/build-release.ps1` sets up the toolchain, checks and builds. See [windows/README.md](windows/README.md).

Workspace checks on either system:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Plans, design notes and the memory audit are in [docs/](docs/).

## License

MIT License. Maintained by [Zeo120](https://github.com/Zeo120).
