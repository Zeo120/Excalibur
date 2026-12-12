//! Browser shortcuts (new tab, close tab, reload, ...) caught before the page sees them.

use std::sync::Arc;

use cef::{rc::Rc, *};

use super::{BrowserShortcut, CefEvent, ClientContext};

/// The native event CEF passes alongside each key event (unused; only its type differs by OS).
#[cfg(target_os = "windows")]
type OsEvent = sys::MSG;
#[cfg(target_os = "linux")]
type OsEvent = sys::XEvent;
#[cfg(target_os = "macos")]
type OsEvent = ::std::os::raw::c_void;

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
            if event.type_ != KeyEventType::RAWKEYDOWN && event.type_ != KeyEventType::KEYDOWN {
                return 0;
            }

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

            let shortcut = shortcut_for_key(event.windows_key_code, cmd, alt, shift);

            if let Some(shortcut) = shortcut {
                if let Some(flag) = is_keyboard_shortcut {
                    *flag = 1;
                }
                let _ = self.ctx.event_tx.send(CefEvent::Shortcut(shortcut));
                return 1;
            }
            0
        }
    }
}

// Windows virtual-key codes used by browser shortcuts.
const VK_TAB: i32 = 0x09;
const VK_B: i32 = 0x42;
const VK_D: i32 = 0x44;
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
    if alt && !shift && key_code == VK_S {
        return Some(BrowserShortcut::ToggleSidebar);
    }
    if !cmd {
        return None;
    }
    match (key_code, shift) {
        (VK_T, false) => Some(BrowserShortcut::NewTab),
        (VK_W, false) => Some(BrowserShortcut::CloseTab),
        (VK_L, false) => Some(BrowserShortcut::FocusOmnibox),
        (VK_OEM_5_BACKSLASH, false) => Some(BrowserShortcut::ToggleSidebar),
        (VK_D, false) => Some(BrowserShortcut::ToggleBookmark),
        (VK_B, false) => Some(BrowserShortcut::ToggleBookmarksDrawer),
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
}
