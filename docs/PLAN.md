# Excalibur(Unlocked): Linux plan v2

Branch `Excalibur(Unlocked)`, base `bfdcb67`. Target machine: BlackArch, Xfce 4.20 on X11, i5-10310U (4C/8T), 7.4 GiB RAM, Intel UHD.
Every phase ends with commands whose output decides pass or fail. Targets marked (T) are set before measuring; after Phase 1, any target the baseline already beats is tightened to 10% under the baseline.

## Phase 0: build and launch on X11

### Why it fails today
`cargo build --release -p excalibur-app` stops at `winit`: "platform not supported". `eframe` is built with `default-features = false`, so no Linux backend is compiled in. Everything after that is untested on Linux.

### Changes (file → change)

| # | File | Change | Status |
|---|---|---|---|
| 0.1 | `crates/excalibur-app/Cargo.toml` | Linux-only `eframe` feature `x11`. No `wayland` feature: X11 only (Xwayland covers Wayland desktops). | Written |
| 0.2 | `crates/excalibur-cef/Cargo.toml` | Linux-only `x11-dl = "2.21"` (dlopen, no link-time X11 dependency; winit already uses it). | Written |
| 0.3 | `crates/excalibur-cef/src/native.rs` | Linux versions of the three Win32 helpers on one lazily opened Xlib `Display`: `resize_native_child` → `XMoveResizeWindow` + `XFlush`; `set_native_child_visible` → `XMapWindow` / `XUnmapWindow`; `focus_native_parent` → `XSetInputFocus(.., RevertToParent, CurrentTime)`. | Written |
| 0.4 | `crates/excalibur-cef/src/client/life_span.rs` `do_close` | Linux: `XDestroyWindow(host.window_handle())`, return `1`. Today Linux returns `0`, which makes CEF send the close to the top-level window, so closing one tab would close the whole browser. | To do |
| 0.5 | `crates/excalibur-cef/src/bootstrap.rs` `bootstrap_cef` | Before `initialize`, install `XSetErrorHandler` and `XSetIOErrorHandler` that log and return 0. The default Xlib handler exits the process on `BadWindow`, which tab close races can trigger. Same thing CEF's own sample app does. | To do |
| 0.6 | `crates/excalibur-cef/src/app.rs` `on_before_command_line_processing` | Linux: append `ozone-platform=x11` so Chromium never picks Wayland while our window is X11. | To do |
| 0.7 | `crates/excalibur-app/build.rs` | Linux: `cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN` so `excalibur` finds `libcef.so` beside it without `LD_LIBRARY_PATH`. The runtime file copy already handles `.so`, `.pak`, `.dat`, `.bin`, `.json` and `locales/`. | To do |
| 0.7b | `crates/excalibur-cef/src/client/keyboard.rs` `on_pre_key_event` | The OS event parameter is typed `sys::MSG` (Win32 only), so the crate does not compile on Linux. Use `sys::cef_event_handle_t` (Linux: `*mut XEvent`). Found by the first Linux build. | To do |
| 0.8 | `scripts/build-linux.sh` | New: fmt check, clippy `-D warnings`, `cargo test --workspace`, release build, print binary and runtime sizes. Mirrors `build-release.ps1`. | To do |

### Acceptance

| Check | Command | Pass |
|---|---|---|
| Builds clean | `scripts/build-linux.sh` | exit 0, no clippy warnings |
| Tests | `cargo test --workspace` | all pass (13+ core) |
| Links locally | `ldd target/release/excalibur \| grep libcef` | resolves to `target/release/libcef.so` |
| Page is embedded, not a separate window | `xwininfo -root -tree \| grep -A3 Excalibur` | Chromium window is a child of the Excalibur window |
| Loads home page | launch, look | DuckDuckGo renders inside the content area |
| Tab close keeps app | Ctrl+T, then Ctrl+W | app stays open, 1 tab left |
| Tab switch hides others | 3 tabs, switch | `xwininfo -tree` shows inactive views as unmapped |
| Resize and sidebar toggle | drag window edge, `Ctrl+\` | page tracks the content rect, no gap or overlap |
| Keyboard goes to the right place | click URL pill and type | text lands in the pill, not the page |
| Clean exit | close window, wait 2 s, `pgrep -af excalibur` | no processes left; `/tmp/excalibur_cef_cache_*` removed |

Out of scope for Phase 0: Wayland-native, performance, sandbox, new features.

## Phase 1: baseline numbers

`scripts/bench-linux.sh` (new, bash + coreutils only). 5 runs, median reported, written to `BENCH.md`. Uses a local page `scripts/bench/page.html` (file URL) so the network does not affect the numbers.

| Metric | How it is measured |
|---|---|
| Cold start to window | `date +%s%N` before launch, `xdotool search --sync --name Excalibur` after |
| Start to first page load | `EXCALIBUR_BENCH=1` makes `LoadHandler::on_load_end` print one line with ms since process start (`client/load.rs`, 3 lines) |
| Memory (PSS) | sum of `Pss:` from `/proc/<pid>/smaps_rollup` over the excalibur process tree, 10 s after load, with 1 tab and with 10 tabs |
| Idle CPU | `/proc/<pid>/stat` utime+stime over 30 s idle, whole tree |
| Process count | `pgrep -c -f excalibur` |
| Sizes | `stat -c %s target/release/excalibur`, `du -sh target/release` runtime set |

## Phase 2: tuning (keep a change only if Phase 1 numbers improve)

| Change | Where | Expected effect |
|---|---|---|
| `[profile.release]` `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"` | root `Cargo.toml` | smaller binary, faster start |
| `RUSTFLAGS="-C target-cpu=native"` | `build-linux.sh --native` only, never committed as default | small CPU win on this laptop; keeps release builds portable |
| `--enable-low-end-device-mode` | `app.rs` switch list, A/B tested | lower renderer and GPU memory |
| `--renderer-process-limit` 4 → 2 | `BrowserConfig::default` | fewer processes with many tabs |
| `--disable-gpu` vs GPU on (Intel UHD) | A/B tested | GPU process memory vs scroll smoothness; decide on numbers |
| `--disable-features=BackForwardCache,Translate,MediaRouter,OptimizationHints` | `app.rs` | less background memory |
| Idle wakeup: `request_repaint_after(500ms)` → only while a tab sleeps or loads | `app/mod.rs` `logic` | idle CPU near zero |

Targets on this laptop:

| Metric | Target (T) |
|---|---|
| Cold start to window | ≤ 400 ms |
| Start to first load (local page) | ≤ 1.0 s |
| PSS, 1 tab | ≤ 180 MB |
| PSS, 10 tabs | ≤ 600 MB |
| Idle CPU over 30 s | ≤ 0.5 % |
| `excalibur` binary | ≤ 12 MB |

Cut: PGO and BOLT. Chromium is the bulk of memory and CPU, and our Rust code is a small slice of it, so the build complexity isn't worth it. Revisit only if a profile shows Rust code is hot.

## Phase 3: hardening

| Change | File | Verify |
|---|---|---|
| Turn the Chromium sandbox on: `no_sandbox: 0` on Linux. This kernel has `unprivileged_userns_clone = 1`, so the namespace sandbox works without SUID. | `bootstrap.rs` | open `chrome://sandbox` in a tab: all rows green; `grep Seccomp /proc/<renderer pid>/status` shows `2` |
| Move the cache and log from world-readable `/tmp/excalibur_cef_cache_<pid>` and `/tmp/excalibur_cef.log` (predictable path, symlink risk) to `$XDG_RUNTIME_DIR/excalibur/`, mode 0700 | `bootstrap.rs` | `stat -c %a $XDG_RUNTIME_DIR/excalibur` = `700` |
| No idle traffic | none (check only) | after 60 s idle on the local page, `ss -tnp \| grep excalibur` shows 0 connections |

Sandbox memory cost is measured with `bench-linux.sh` and reported. Out of scope: SUID `chrome-sandbox` fallback, DNS-over-HTTPS.

## Phase 4: SOC capture (one feature, done fully)

Records every request, matches it against an IOC domain list, and writes NDJSON a SIEM can ingest. Off by default.

New module `crates/excalibur-sec` (std only): record type, IOC set, writer thread.

CEF hooks:

| Hook | File | Captures |
|---|---|---|
| `RequestHandler::resource_request_handler` | `client/request.rs` | When capture is on, also return the handler for main-frame navigations (today it returns `None` for those, so page loads would be missed) |
| `ResourceRequestHandler::on_before_resource_load` | `client/request.rs` | `identifier`, method, URL, referrer, resource type, start time; blocker verdict |
| `ResourceRequestHandler::on_resource_response` | `client/request.rs` | status code, MIME type |
| `ResourceRequestHandler::on_resource_load_complete` | `client/request.rs` | final status, `received_content_length`, duration; emits the record |
| `RequestHandler::on_certificate_error` | `client/request.rs` | error code, URL, cert subject, issuer, validity; emits an alert |

Record (one JSON line, Elastic Common Schema names):

`@timestamp`, `event.kind` (`event` or `alert`), `event.category` (`web`), `event.action` (`request`, `blocked`, `ioc_match`, `tls_error`), `event.duration` (ns), `url.full`, `url.domain`, `http.request.method`, `http.request.referrer`, `http.response.status_code`, `http.response.mime_type`, `http.response.body.bytes`, `threat.indicator.domain` (on match), `tls.server.x509.subject.common_name`, `tls.server.x509.issuer.common_name` (on TLS error), `excalibur.tab_id`, `excalibur.resource_type`, `excalibur.request_id`.

Data flow: CEF IO thread → `mpsc` → one writer thread → `BufWriter` to `$XDG_DATA_HOME/excalibur/capture-YYYYMMDD.ndjson`, rotated at 50 MB. Nothing leaves the machine. IOC list: `~/.config/excalibur/ioc-domains.txt`, one domain per line, suffix match like `DomainBlocker`. New `BrowserConfig` fields: `capture_enabled: bool` (default `false`), `proxy_server: String` (passed as `--proxy-server`, so Burp or mitmproxy can intercept).

| Check | Command | Pass |
|---|---|---|
| Valid NDJSON | `jq -c . capture-*.ndjson > /dev/null` | exit 0 |
| Complete | load 10 local pages | every page has one `request` record with status and bytes |
| IOC alert | add a test domain, visit it | one line with `event.kind == "alert"` and `threat.indicator.domain` |
| Burp works | `proxy_server = 127.0.0.1:8080` | requests show in Burp's HTTP history |
| Overhead | `bench-linux.sh` with capture on and off | PSS +≤ 5 MB, first load +≤ 3 % |
| Off by default | fresh profile | no capture file created |

Out of scope: an Inspector UI (use `tail -f \| jq`), HAR export, remote IP (CEF's request API doesn't expose it), Tor profiles, the remote debugging port (it's an attack surface).

## Decisions for you

1. Phase order: 0 → 1 → 2 → 3 → 4, as above?
2. Sandbox on in Phase 3, accepting its memory cost (reported as a number)?
3. Is ECS NDJSON to a local file right for your SIEM, or do you need syslog or a socket?

## Status 2026-12-13 (resume here)

Done: Linux compile (674d0b1), restructure (cc7df85). Build, clippy -D warnings, 15 tests pass.
First X11 launch: window opens, DuckDuckGo loads, only the main process holds excalibur.db.

Open: page area is black. Two separate bugs, both already present on 674d0b1:
1. GPU process segfaults (exit_code=139) on the Intel iGPU. `--disable-gpu` stops the crash.
2. CEF's page window never exists on the X server. `host.window_handle()` returns an XID
   (always 0x4a00003, in Chromium's client range; its clipboard window 0x4a00000 exists),
   but `xwininfo -id` says no such window from the start, and the compositor logs
   `XGetWindowAttributes failed`. Not our do_close, not our X error handlers (tested off),
   and nothing is logged as an X error in /tmp/excalibur_cef.log.
   Hypothesis: CreateWindow rejected (visual/depth mismatch with the eframe glow window)
   or never sent.

Next: get an X protocol trace (X11 `xtrace` via pacman, needs the user's OK, or a small
Python X proxy) and look for CreateWindow with parent = eframe XID and its reply.

### Resolved 2026-12-13
- Root cause (X protocol trace through a Python proxy): Chromium's CreateWindow for the page
  failed with BadMatch. Its child uses the default visual (0x20) with no colormap, but eframe's
  window has a GL visual (0x2e0). Every later request hit BadWindow, and the GPU process
  segfaulted drawing into the missing window.
- Fix: a default-visual "excalibur-content" container inside the eframe window; CEF is parented
  there. Found again via XQueryTree + WM_NAME, so no Rust state holds its id.
- Second fix: with external_message_pump, Chromium reads X events through GLib's default
  context; pump_work now iterates it (bounded to 64 dispatches), so input and resize work.
- Verified on X11: page renders with GPU on (no exit 139), typing works, resize reflows,
  Ctrl+T / Ctrl+W / last-tab close keep the app alive, closing exits all processes in 3 s.
- Known gap: while the pointer is over the page, egui idles at its 500 ms tick, so Chromium's
  X events can wait up to 500 ms. Next: wake the UI loop when GLib's fds become readable.

### UI pass 2026-12-13 (384f984)
- Black (#000000) theme, 48 px icon tab strip, 40 px one-row toolbar, bookmarks UI removed.
- Input wake: 2863ade (GLib fd watcher thread), idle main-process CPU 0.4 %.
- Fixed (omnibox focus): X sends keys to the Chromium window under the pointer or holding focus,
  so the host cannot keep them by owning X focus. Instead the app owns an intent flag
  (`omnibox_wants_focus`, mirrored into `SharedAppState`); while set, `on_pre_key_event`
  forwards key-downs to egui as `CefEvent::HostKey` and swallows them. Chromium only reports
  key-downs there, so text comes from `KeyEvent::character`. A page click (`on_got_focus` with a
  mouse button down) clears the flag. Paste (Ctrl+V) is not forwarded yet. Spec: FOCUS.md.
  Tested on a separate Xvfb display: Ctrl+T then typing, Enter, page click, typing in the page.
- Known: with 2 tabs, one zygote outlived the window by ~10 s on close (it did exit).

### UI pass 2 2026-12-13 (spec: UI.md)
- Status line replaces tooltips (the native page window clips egui popups).
- Tab strip modes Icons / Labels / Hidden (Ctrl+\); Labels needs ≥ 900 pt width.
- Accent bar on the active tab, load-progress line, pinned group divider, minimal URL.
- Shortcuts: Ctrl+1..9, Alt+Left/Right, Ctrl+Shift+T (last 10 URLs), Ctrl+V in the omnibox.
- RAM readout "RAM x.x GB", responsive toolbar (760 / 560 pt breakpoints).
- Omnibox keys take one path only: the active page keeps X focus and forwards keys to egui.
- Window icon: ZTL knot (silver, transparent), assets/icon-128.rgba (raw RGBA, no decoder).
- Tested on Xvfb: 1280×720, 1366×768, 1920×1080 at 1.25× and 1.5×, 2560×1440,
  3840×2160 at 2×, 683 px wide window. Scale follows Xft.dpi for both egui and Chromium.

### Centred URL bar + memory audit 2026-12-13
- Default toolbar: only the URL bar, centred (max 680 pt); nav and RAM controls appear while
  the pointer is over the toolbar (no state). Spec: CENTER.md. Loading line fixed (CEF gives 0–1).
- MEMORY_AUDIT.md: 25 cases, 3 tabs = 708 MB PSS (toolbar shows RSS 1.6 GB). Not implemented yet.
- Known: on 4K with software rendering (Xvfb), typing right after Ctrl+T scrambled once in
  three runs; never seen at normal sizes. Likely a key-path switch while the new tab is created.

### Memory pass 2026-12-13 (OPT.md)
- Cases 1–8 and 10–25 of MEMORY_AUDIT.md done (9 skipped: security). Cache now in
  ~/.cache/excalibur/run-<pid> (disk, not tmpfs), stale runs swept on start.
- Fixed: sleeping/closing a tab never ended its renderer on Linux (we destroyed CEF's X window
  from our own connection; CEF now closes it itself). Ctrl+W frees ~95 MB.
- 3 tabs, Xvfb 1366×768: 646 MB PSS fresh (was 650), 492 MB after idle tabs sleep (was stuck).

### Top bar rework + lag fix 2026-12-13 (REF.md)
- Undecorated window: one flat 40 pt row (nav, quiet URL field, utilities, window buttons),
  drag/double-click on empty row, resize from left/top edges and top corners. Round-icon tab
  strip, hairline page frame, no orange URL outline.
- Lag: a GLib source reported "ready" every iteration and the X watcher woke the UI each time,
  so egui redrew ~170×/s while idle (main process ~50 % of a core on Xvfb). Watcher now backs
  off 1→100 ms on repeated "ready" without fd activity; real fd activity wakes at once.
  Idle ~22 frames/s, main CPU idle 50→19 %, scrolling 75→45 % (Xvfb, software GL).
- Known: after `cargo clean`, the first build can miss copying libcef.so beside the binary
  (build-script order race); `touch crates/excalibur-app/build.rs` and rebuild fixes it.
