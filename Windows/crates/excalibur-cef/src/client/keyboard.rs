//! Browser shortcuts (new tab, close tab, reload, ...) caught before the page sees them.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{BrowserShortcut, CefEvent, ClientContext, HostKey, HostKeyCode};
use crate::platform::OsEvent;

wrap_keyboard_handler! {
    pub struct ExcaliburKeyboardHandler {
        ctx: Arc<ClientContext>,
    }

    impl KeyboardHandler {
        fn on_pre_key_event(
            &self,
            _browser: Option<&mut Browser>,
            event: Option<&KeyEvent>,
            _os_event: Option<&mut OsEvent>,
            is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(event) = event else {
                return 0;
            };

            // The flag type is i32 on Windows and u32 on Linux, so the cast is needed on one of them.
            #[allow(clippy::unnecessary_cast)]
            let (ctrl_flag, cmd_flag, shift_flag, alt_flag) = (
                sys::cef_event_flags_t::CEF_EVENTFLAG_CONTROL_DOWN.0 as u32,
                sys::cef_event_flags_t::CEF_EVENTFLAG_COMMAND_DOWN.0 as u32,
                sys::cef_event_flags_t::CEF_EVENTFLAG_SHIFT_DOWN.0 as u32,
                sys::cef_event_flags_t::CEF_EVENTFLAG_ALT_DOWN.0 as u32,
            );

            let cmd = (event.modifiers & (ctrl_flag | cmd_flag)) != 0
                && (event.modifiers & alt_flag) == 0;
            let alt = (event.modifiers & alt_flag) != 0
                && (event.modifiers & (ctrl_flag | cmd_flag)) == 0;
            let shift = (event.modifiers & shift_flag) != 0;

            if event.type_ == KeyEventType::RAWKEYDOWN || event.type_ == KeyEventType::KEYDOWN {
                let shortcut = shortcut_for_key(event.windows_key_code, cmd, alt, shift);

                if let Some(shortcut) = shortcut {
                    if let Some(flag) = is_keyboard_shortcut {
                        *flag = 1;
                    }
                    self.ctx.state.emit(CefEvent::Shortcut(shortcut));
                    return 1;
                }
            }

            // While the omnibox owns keyboard focus the page must not see typing meant for it, so
            // forward the keys to egui and swallow them here.
            if self.ctx.state.omnibox_focused() {
                // Chromium hands this handler only key-down events, and swallowing one also
                // drops the CHAR it would make, so the text is taken from the key-down itself.
                if event.type_ == KeyEventType::RAWKEYDOWN || event.type_ == KeyEventType::KEYDOWN {
                    if let Some(code) = host_key_code(event.windows_key_code, cmd) {
                        for pressed in [true, false] {
                            self.ctx.state.emit(CefEvent::HostKey(HostKey::Key {
                                code,
                                pressed,
                                ctrl: cmd,
                                shift,
                            }));
                        }
                    } else if !cmd {
                        let text = char::decode_utf16([event.character])
                            .filter_map(Result::ok)
                            .find(|c| !c.is_control());
                        if let Some(c) = text {
                            // emit, not a bare send: with Chromium on its own thread nothing
                            // else wakes the UI, so the letter would wait for the next repaint.
                            self.ctx
                                .state
                                .emit(CefEvent::HostKey(HostKey::Text(c.to_string())));
                        }
                    }
                }
                return 1;
            }
            0
        }
    }
}

/// Maps a CEF key code (Windows virtual-key codes on every OS) to the key egui understands.
fn host_key_code(key_code: i32, ctrl: bool) -> Option<HostKeyCode> {
    let code = match key_code {
        0x08 => HostKeyCode::Backspace,
        0x09 => HostKeyCode::Tab,
        0x0D => HostKeyCode::Enter,
        0x1B => HostKeyCode::Escape,
        0x23 => HostKeyCode::End,
        0x24 => HostKeyCode::Home,
        0x25 => HostKeyCode::Left,
        0x26 => HostKeyCode::Up,
        0x27 => HostKeyCode::Right,
        0x28 => HostKeyCode::Down,
        0x2E => HostKeyCode::Delete,
        0x41 if ctrl => HostKeyCode::A,
        0x43 if ctrl => HostKeyCode::C,
        0x56 if ctrl => HostKeyCode::Paste,
        0x58 if ctrl => HostKeyCode::X,
        0x5A if ctrl => HostKeyCode::Z,
        _ => return None,
    };
    Some(code)
}

// Windows virtual-key codes used by browser shortcuts.
const VK_TAB: i32 = 0x09;
const VK_LEFT: i32 = 0x25;
const VK_RIGHT: i32 = 0x27;
const VK_H: i32 = 0x48;
const VK_L: i32 = 0x4C;
const VK_R: i32 = 0x52;
const VK_S: i32 = 0x53;
const VK_T: i32 = 0x54;
const VK_W: i32 = 0x57;
const VK_F5: i32 = 0x74;
const VK_OEM_5_BACKSLASH: i32 = 0xDC;

/// Maps a key press and its modifier state to a browser-level shortcut, if any.
///
/// `cmd` is Ctrl (or Command on macOS) without Alt; `alt` is Alt without Ctrl/Command.
fn shortcut_for_key(key_code: i32, cmd: bool, alt: bool, shift: bool) -> Option<BrowserShortcut> {
    if key_code == VK_F5 {
        return Some(BrowserShortcut::Reload);
    }
    if alt && !shift {
        return match key_code {
            VK_S => Some(BrowserShortcut::ToggleSidebar),
            VK_LEFT => Some(BrowserShortcut::Back),
            VK_RIGHT => Some(BrowserShortcut::Forward),
            _ => None,
        };
    }
    if !cmd {
        return None;
    }
    if (0x31..=0x39).contains(&key_code) {
        return Some(BrowserShortcut::GoToTab((key_code - 0x30) as u8));
    }
    match (key_code, shift) {
        (VK_T, false) => Some(BrowserShortcut::NewTab),
        (VK_T, true) => Some(BrowserShortcut::ReopenClosedTab),
        (VK_W, false) => Some(BrowserShortcut::CloseTab),
        (VK_L, false) => Some(BrowserShortcut::FocusOmnibox),
        (VK_OEM_5_BACKSLASH, false) => Some(BrowserShortcut::ToggleSidebar),
        (VK_H, false) => Some(BrowserShortcut::ToggleHistoryDrawer),
        (VK_R, _) => Some(BrowserShortcut::Reload),
        (VK_TAB, true) => Some(BrowserShortcut::PrevTab),
        (VK_TAB, false) => Some(BrowserShortcut::NextTab),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_keys_to_shortcuts() {
        assert_eq!(
            shortcut_for_key(VK_F5, false, false, false),
            Some(BrowserShortcut::Reload)
        );
        assert_eq!(
            shortcut_for_key(VK_T, true, false, false),
            Some(BrowserShortcut::NewTab)
        );
        assert_eq!(shortcut_for_key(VK_T, false, false, false), None);
        assert_eq!(
            shortcut_for_key(VK_TAB, true, false, true),
            Some(BrowserShortcut::PrevTab)
        );
        assert_eq!(
            shortcut_for_key(VK_S, false, true, false),
            Some(BrowserShortcut::ToggleSidebar)
        );
    }

    #[test]
    fn maps_number_back_forward_and_reopen_shortcuts() {
        assert_eq!(
            shortcut_for_key(0x31, true, false, false),
            Some(BrowserShortcut::GoToTab(1))
        );
        assert_eq!(
            shortcut_for_key(0x39, true, false, false),
            Some(BrowserShortcut::GoToTab(9))
        );
        assert_eq!(
            shortcut_for_key(VK_LEFT, false, true, false),
            Some(BrowserShortcut::Back)
        );
        assert_eq!(
            shortcut_for_key(VK_RIGHT, false, true, false),
            Some(BrowserShortcut::Forward)
        );
        assert_eq!(
            shortcut_for_key(VK_T, true, false, true),
            Some(BrowserShortcut::ReopenClosedTab)
        );
    }

    #[test]
    fn maps_host_keys_and_gates_letters_on_ctrl() {
        assert_eq!(host_key_code(0x08, false), Some(HostKeyCode::Backspace));
        assert_eq!(host_key_code(0x25, false), Some(HostKeyCode::Left));
        assert_eq!(host_key_code(0x0D, false), Some(HostKeyCode::Enter));
        assert_eq!(host_key_code(0x41, false), None);
        assert_eq!(host_key_code(0x41, true), Some(HostKeyCode::A));
        assert_eq!(host_key_code(0x56, true), Some(HostKeyCode::Paste));
        assert_eq!(host_key_code(0x56, false), None);
        assert_eq!(host_key_code(0x5A, true), Some(HostKeyCode::Z));
        assert_eq!(host_key_code(0x99, false), None);
    }
}
