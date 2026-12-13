# Focus spec: omnibox vs page keyboard focus

## Bug
After Ctrl+T the omnibox draws as focused (egui focus), but the new page takes X keyboard
focus when it loads, so typing lands in the page. Clicking into a page also leaves the
omnibox drawn as focused, and the URL pill stops updating (it skips updates while focused).

## Design (keep it minimal: no new dependencies, no globals, no `target_os` outside `platform/`)

### F1. excalibur-cef: share "omnibox owns focus" with CEF
- `crates/excalibur-cef/src/app.rs`: add `omnibox_focused: AtomicBool` to `SharedAppState`
  (init `false`), with `pub fn set_omnibox_focused(&self, v: bool)` and
  `pub(crate) fn omnibox_focused(&self) -> bool` (Ordering::Relaxed is enough).
- `crates/excalibur-cef/src/runtime.rs`: `pub fn set_omnibox_focused(&self, focused: bool)`
  forwarding to `shared_state`.
- `ClientContext` (client/mod.rs) gets `state: Arc<SharedAppState>`; pass it through
  `build_client(...)` from `CefRuntime::create_child_browser` (`self.shared_state.clone()`).

### F2. excalibur-cef: new `client/focus.rs` with a FocusHandler
- `wrap_focus_handler!` struct `ExcaliburFocusHandler { ctx: Arc<ClientContext> }`, wired in
  `ExcaliburClient::focus_handler()` the same way the other handlers are.
- `on_set_focus(browser, source) -> c_int`: return 1 (cancel) when
  `source == FocusSource::NAVIGATION` (check the exact Rust name in the cef 158 bindings)
  and `ctx.state.omnibox_focused()` is true. Otherwise return 0.
- `on_got_focus(browser)`: send `CefEvent::PageFocused { tab_id: ctx.tab_id }`.
- Add `PageFocused { tab_id: u64 }` to `CefEvent` in client/mod.rs.

### F3. excalibur-app
- In `ui()` (app/mod.rs), right after the toolbar is drawn, call
  `self.runtime.set_omnibox_focused(chrome.omnibox_focused)`.
- In `process_cef_events` (app/events.rs), handle `CefEvent::PageFocused { tab_id }`: if it is
  the active tab and the omnibox has egui focus, surrender it
  (`ctx.memory_mut(|m| m.surrender_focus(self.omnibox_id))`) and reset `self.omnibox_text`
  to the active tab's URL.

## Verify (run all, fix anything they report)
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --release -- -D warnings
cargo test --workspace --release
grep -rn 'target_os' crates --include=*.rs | grep -v '/platform/' | grep -v 'src/main.rs:1:' | grep -v '/build.rs:'
```
The last command must print nothing. Do not commit; the reviewer will.

## Round 2 (reviewer findings on X11)
Already done by the reviewer: `platform::pointer_button_down()` in excalibur-cef
(linux.rs: XQueryPointer; windows.rs: GetAsyncKeyState), and `on_set_focus` in
client/focus.rs now cancels any source while the omnibox owns focus unless a button is down.

Measured: after Ctrl+T, Chromium itself moves X focus to the new page window within 0.1 s
(no `on_set_focus` involved), and egui's omnibox never shows focus. So the host must keep its
own intent and re-take X focus.

### F4. excalibur-cef
- `platform::host_has_focus(handle: RawWindowHandle) -> bool`, same name in both files:
  - linux.rs: `XGetInputFocus` on `x11::conn()`; true when the focused window equals the eframe
    window from the Xlib handle (false if no conn or other handle kinds).
  - windows.rs: `GetFocus() == hwnd` from the Win32 handle.
- `CefRuntime::host_has_focus(&self, parent: RawWindowHandle) -> bool` forwarding to it.
- `CefEvent::PageFocused { tab_id, by_click: bool }`; `on_got_focus` fills `by_click` from
  `crate::platform::pointer_button_down()`.

### F5. excalibur-app (one new field, no other state)
- Field `omnibox_wants_focus: bool` on `ExcaliburBrowserApp` (init false).
- Set it to true wherever `focus_omnibox_next_frame = true` is set, and when the omnibox
  `TextEdit` response `gained_focus()` or is `clicked()` (render_url_pill).
- Set it to false when: navigation is submitted (Enter), Escape is pressed in the omnibox,
  `PageFocused { by_click: true }` arrives for the active tab, or any pointer press happens in
  the egui window outside the omnibox rect.
- In `ui()`, replace `self.runtime.set_omnibox_focused(chrome.omnibox_focused)` with
  `self.runtime.set_omnibox_focused(self.omnibox_wants_focus)`, and each frame while
  `omnibox_wants_focus` is true:
  - if the omnibox lacks egui focus: `ctx.memory_mut(|m| m.request_focus(self.omnibox_id))`;
  - if `!self.runtime.host_has_focus(handle)`: `self.runtime.focus_host_window(handle)`
    (handle from `frame.window_handle()`).
- `PageFocused` handler: only when `by_click` is true do the surrender + reset text, and clear
  `omnibox_wants_focus`.

Verify block as above. Do not commit.

## Round 3 (reviewer findings, tested on a separate Xvfb display)
Round 2 works for focus ownership (X focus stays on the eframe window, egui shows the
omnibox focused). But keys still do not reach egui when the pointer is over the page:
X delivers key events to the descendant under the pointer when the focus window is its
ancestor, so Chromium's child window gets them. Fix: while the omnibox owns focus, CEF
swallows key events and forwards them to egui.

### F6. excalibur-cef (no egui types in this crate)
- client/mod.rs: add
  ```rust
  pub enum HostKeyCode { Backspace, Delete, Enter, Escape, Tab, Left, Right, Up, Down, Home, End, A, C, X, Z }
  pub enum HostKey {
      Text(String),
      Key { code: HostKeyCode, pressed: bool, ctrl: bool, shift: bool },
  }
  ```
  and `CefEvent::HostKey(HostKey)`.
- keyboard.rs `on_pre_key_event`: keep the existing shortcut handling first and unchanged
  (it only looks at RAWKEYDOWN/KEYDOWN). Then, if `self.ctx.state.omnibox_focused()`:
  - `KeyEventType::CHAR`: if `event.character` is a printable char (>= 0x20, not 0x7f) and
    ctrl is not held, send `HostKey::Text(char.to_string())`.
  - `RAWKEYDOWN` / `KEYUP`: map `event.windows_key_code` (Windows VK codes on every OS:
    BACK 0x08, TAB 0x09, RETURN 0x0D, ESCAPE 0x1B, END 0x23, HOME 0x24, LEFT 0x25, UP 0x26,
    RIGHT 0x27, DOWN 0x28, DELETE 0x2E, A 0x41, C 0x43, X 0x58, Z 0x5A) to `HostKeyCode`
    and send `HostKey::Key { pressed: type == RAWKEYDOWN, ctrl, shift }`. Letters A/C/X/Z
    only when ctrl is held.
  - Return 1 for every event while the omnibox owns focus (swallow it), so the page never
    sees typing meant for the omnibox.
  The early `return 0` for non-down events must move below this block so CHAR and KEYUP
  reach it.

### F7. excalibur-app
- events.rs: on `CefEvent::HostKey`, push into this frame's egui input before the toolbar
  is drawn (process_cef_events already runs first in `ui()`):
  - `Text(s)` -> `ctx.input_mut(|i| i.events.push(egui::Event::Text(s)))`
  - `Key{..}` -> `egui::Event::Key { key, physical_key: None, pressed, repeat: false,
    modifiers: egui::Modifiers { ctrl, command: ctrl, shift, ..Default::default() } }`
    with the obvious `egui::Key` mapping (ArrowLeft etc.).
  Then `ctx.request_repaint()`.
- Paste (Ctrl+V) is out of scope; leave a one-line comment where it would go.

Verify block as above. Do not commit.

## Outcome (reviewer)
Round 3 as written did not type text: Chromium passes only RAWKEYDOWN to `on_pre_key_event`,
and swallowing it drops the CHAR. Text now comes from the key-down's `character`.
Round 2's `on_set_focus` cancel and host refocus were removed: a page Chromium never focused
ignores keys, so the host should let Chromium keep X focus and rely on forwarding.
