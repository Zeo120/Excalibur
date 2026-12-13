# UI/UX pass 2 — spec for OpenCode

Goal: the browser works for people on any laptop or screen, from 1280×720 at 1× to 4K at 2×,
including fractional scales (1.25×, 1.5×) and narrow, half-screen windows.
References: Zen Browser (sidebar modes, Essentials, accent on active tab) and Helium (minimal
URL bar, trimmed toolbar). Pure black theme stays. Least state; low-end hardware first.

## Hard rules (apply to every item)
- All sizes are egui points. Never read the screen size and never use physical pixels, except
  the existing CEF bounds conversion in `app/mod.rs` (`pixels_per_point`). egui and Chromium
  both follow the system scale (Xft.dpi on X11), so points scale correctly.
- Layout decisions use the available width in points (`ui.available_width()` or
  `ctx.content_rect().width()`), never fixed screen sizes.
- No egui popup, tooltip or menu may open over the page area: the page is a native window
  drawn on top of egui and clips it. Context menus on the tab strip may open to the right only
  if they fit inside the strip; otherwise use the status line (item 1).
- No new dependencies, no globals, no `target_os` outside `platform/`. Repaint only on events,
  never every frame (no animation loops).
- Constants for sizes go in `crates/excalibur-app/src/theme.rs` as `pub const ...: f32`.

## 1. Status line instead of tooltips (fixes clipped tooltips)
- New field `status_hint: Option<String>` on `ExcaliburBrowserApp`, set to `None` at the start
  of every `ui()` call.
- Replace all 18 `.on_hover_text(...)` calls in `excalibur-app` with
  `if resp.hovered() { self.status_hint = Some(text) }` (a small helper
  `fn hint(&mut self, resp: &egui::Response, text: impl Into<String>)`).
- `render_url_pill`: when the omnibox does NOT have focus and `status_hint` is `Some`, draw the
  hint text in `theme::TEXT_MUTED` instead of the URL (the TextEdit keeps its value; draw the
  hint as a label over the pill, or render a plain label in place of the TextEdit for that
  frame). Tab hover hint = "Title — url".
- Because the toolbar is drawn before the strip, a hint set in the strip shows one frame late;
  call `ctx.request_repaint()` when the hint changes so it appears on the next frame.

## 2. Three-mode tab strip (fixes indistinguishable tabs)
- Replace `tab_strip_hidden: bool` with `strip: StripMode` where
  `enum StripMode { Icons, Labels, Hidden }` (Copy, default Icons). Same single field.
- Ctrl+\ and the sidebar button cycle Icons → Labels → Hidden → Icons.
- Icons: width `theme::STRIP_ICONS_W = 48.0` (today). Labels: `theme::STRIP_LABELS_W = 220.0`,
  each row = icon + title (single line, truncated with "…"), height 32.
- Responsive: if the window content width is below `theme::STRIP_LABELS_MIN_WINDOW = 900.0`
  points, Labels renders as Icons (mode is kept; no extra state).
- The strip keeps the bottom buttons (history, settings) pinned to the bottom; the tab list
  scrolls between + and those buttons and must never overlap them at window height 420 pt
  (the window's min size).

## 3. Active tab accent bar (fixes weak active state)
- Active tab: 3 pt wide `theme::ACCENT` bar at the strip's left edge, full row height, rounded
  2 pt; drop the ring. Hover: `BG_HOVER` background as today.

## 4. Loading progress line (fixes "is it loading?")
- excalibur-cef `client/display.rs`: implement `on_loading_progress_change` and send
  `CefEvent::LoadProgress { tab_id, progress: f32 }` (0.0–1.0).
- excalibur-core `TabInfo`: add `pub load_progress: f32` (0.0 default).
- App: update it on the event; `request_repaint()`.
- Draw a 2 pt line along the bottom edge of the toolbar panel, width = toolbar width ×
  progress, colour `theme::ACCENT`, only while the active tab `is_loading`.

## 5. Shortcuts (fixes missing expected keys)
Add to `BrowserShortcut` + `shortcut_for_key` (keyboard.rs) and to `app/shortcuts.rs` (egui side):
- Ctrl+1..Ctrl+8: activate tab N (by strip order, pinned first); Ctrl+9: last tab.
  `GoToTab(u8)` with 1..=9.
- Alt+Left / Alt+Right: back / forward. `Back`, `Forward`.
- Ctrl+Shift+T: reopen last closed tab. App keeps `closed: VecDeque<String>` of URLs, max 10,
  pushed in the close-tab path (not for sleeping/discards), popped on reopen.
- Ctrl+V while the omnibox owns focus: in keyboard.rs map VK 0x56 with ctrl to a new
  `HostKeyCode::Paste`; in the app, on `HostKey::Key { code: Paste, pressed: true }` call
  `ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste)` (egui-winit then delivers an
  `Event::Paste` to the focused TextEdit).
- Unit tests in keyboard.rs for the new mappings.

## 6. Memory readout (fixes the unclear "2060 MB ●")
- Text: "RAM 2.0 GB" when ≥ 1024 MB, else "RAM 512 MB". Colour the text itself with the existing
  thresholds (success / warning / danger); remove the separate dot.
- The breakdown (host, Chromium + process count, sleeping tabs) goes to the status line on hover.
- Responsive (see R2).

## 7. Minimal URL (Helium)
- When the omnibox is not focused, show only the host (strip scheme, a leading "www.", path,
  query) in `TEXT_PRIMARY`, followed by the rest of the path in `TEXT_MUTED` if it fits.
  Focusing shows and selects the full URL (current behaviour).
- Keep `omnibox_text` as the full URL; this is render-only.

## 8. Pinned group (Zen Essentials)
- Pinned tabs first (already sorted), then a 1 pt `BORDER_HAIRLINE` divider with 6 pt margin,
  then the other tabs. No divider when there are no pinned tabs.

## R. Responsive toolbar
- R1. Toolbar height `theme::TOOLBAR_H = 40.0` points (unchanged).
- R2. By toolbar width in points:
  - ≥ 760: everything.
  - 560–760: RAM readout becomes text-less (a 8 pt coloured dot only, breakdown on hover via
    the status line); the forward button hides when it can't go forward.
  - < 560: the sleep button also hides (Alt+S still works).
- R3. The URL pill takes the remaining width with a minimum of 160 pt.
- R4. `window.rs` min inner size stays 640×420.

## Verify (run all, fix anything they report)
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:' | grep -v '/build.rs:'
```
The last command must print nothing. Do not commit; the reviewer tests on several screen
sizes and scales, then commits.
