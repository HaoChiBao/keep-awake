//! Hotkey chord parsing. Registration lives with the message loop.

pub const VK_SPACE: u16 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub vk: u16,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            ctrl: true,
            shift: true,
            alt: false,
            win: false,
            vk: VK_SPACE,
        }
    }
}

impl Hotkey {
    pub fn label(self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(key_name(self.vk));
        parts.join("+")
    }
}

/// Preferred chord first, then backups, with duplicates removed.
pub fn fallbacks(preferred: Hotkey) -> Vec<Hotkey> {
    let mut out = Vec::new();
    let mut push = |h: Hotkey| {
        if !out.contains(&h) {
            out.push(h);
        }
    };
    push(preferred);
    push(Hotkey::default());
    push(Hotkey {
        ctrl: true,
        alt: true,
        vk: VK_SPACE,
        ..Hotkey::default()
    });
    push(chord(true, true, false, false, b'K' as u16));
    push(chord(true, false, true, false, b'K' as u16));
    push(chord(true, true, false, false, vk_f(12)));
    push(chord(true, false, true, false, vk_f(12)));
    push(chord(true, true, true, false, VK_SPACE));
    out
}

fn chord(ctrl: bool, shift: bool, alt: bool, win: bool, vk: u16) -> Hotkey {
    Hotkey {
        ctrl,
        shift,
        alt,
        win,
        vk,
    }
}

fn vk_f(n: u16) -> u16 {
    0x70 + n - 1
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_hotkey(text: &str) -> Option<Hotkey> {
    let mut hotkey = Hotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: false,
        vk: 0,
    };
    let mut saw_key = false;
    for raw in text.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => hotkey.ctrl = true,
            "shift" => hotkey.shift = true,
            "alt" => hotkey.alt = true,
            "win" | "super" | "meta" => hotkey.win = true,
            other => {
                if saw_key {
                    return None;
                }
                hotkey.vk = key_vk(other)?;
                saw_key = true;
            }
        }
    }
    if !saw_key || !(hotkey.ctrl || hotkey.shift || hotkey.alt || hotkey.win) {
        return None;
    }
    Some(hotkey)
}

#[cfg_attr(not(test), allow(dead_code))]
fn key_vk(name: &str) -> Option<u16> {
    let named = match name {
        "space" | "spacebar" => Some(VK_SPACE),
        "tab" => Some(0x09),
        "enter" | "return" => Some(0x0D),
        "escape" | "esc" => Some(0x1B),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "end" => Some(0x23),
        "home" => Some(0x24),
        "insert" | "ins" => Some(0x2D),
        "delete" | "del" => Some(0x2E),
        "backspace" => Some(0x08),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let bytes = name.as_bytes();
    if bytes.len() == 1 {
        let c = bytes[0];
        if c.is_ascii_digit() {
            return Some(c as u16);
        }
        if c.is_ascii_lowercase() {
            return Some((c - b'a' + b'A') as u16);
        }
    }
    let rest = name.strip_prefix('f')?;
    let n: u16 = rest.parse().ok()?;
    if (1..=24).contains(&n) {
        Some(vk_f(n))
    } else {
        None
    }
}

fn key_name(vk: u16) -> &'static str {
    match vk {
        VK_SPACE => "Space",
        0x09 => "Tab",
        0x0D => "Enter",
        0x1B => "Esc",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x2D => "Insert",
        0x2E => "Delete",
        0x08 => "Backspace",
        0x30..=0x39 => digit_name(vk),
        0x41..=0x5A => letter_name(vk),
        0x70..=0x87 => fn_name(vk),
        _ => "Key",
    }
}

fn digit_name(vk: u16) -> &'static str {
    const NAMES: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    NAMES[(vk - 0x30) as usize]
}

fn letter_name(vk: u16) -> &'static str {
    const NAMES: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    NAMES[(vk - 0x41) as usize]
}

fn fn_name(vk: u16) -> &'static str {
    const NAMES: [&str; 24] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14",
        "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    ];
    NAMES[(vk - 0x70) as usize]
}

#[cfg(windows)]
pub fn modifiers(hotkey: Hotkey) -> windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};
    let mut mods = windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS(0);
    if hotkey.ctrl {
        mods |= MOD_CONTROL;
    }
    if hotkey.shift {
        mods |= MOD_SHIFT;
    }
    if hotkey.alt {
        mods |= MOD_ALT;
    }
    if hotkey.win {
        mods |= MOD_WIN;
    }
    mods
}

pub const HOTKEY_ID: i32 = 1;

#[cfg(windows)]
pub fn register(hwnd: windows::Win32::Foundation::HWND, preferred: Hotkey) -> Option<Hotkey> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_NOREPEAT};
    for candidate in fallbacks(preferred) {
        let mods = modifiers(candidate) | MOD_NOREPEAT;
        if unsafe { RegisterHotKey(hwnd, HOTKEY_ID, mods, candidate.vk as u32) }.is_ok() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(windows)]
pub fn unregister(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::Input::KeyboardAndMouse::UnregisterHotKey;
    unsafe {
        let _ = UnregisterHotKey(hwnd, HOTKEY_ID);
    }
}

#[cfg(test)]
mod tests {
    use super::{fallbacks, parse_hotkey, Hotkey, VK_SPACE};

    #[test]
    fn default_chord_parses_and_labels() {
        let h = parse_hotkey("ctrl+shift+space").unwrap();
        assert_eq!(h, Hotkey::default());
        assert_eq!(h.label(), "Ctrl+Shift+Space");
    }

    #[test]
    fn spacing_case_and_aliases() {
        let h = parse_hotkey(" Ctrl + ALT + K ").unwrap();
        assert!(h.ctrl && h.alt && !h.shift && !h.win);
        assert_eq!(h.vk, b'K' as u16);
        assert_eq!(h.label(), "Ctrl+Alt+K");
        assert_eq!(
            parse_hotkey("control+super+f12").unwrap().label(),
            "Ctrl+Win+F12"
        );
    }

    #[test]
    fn rejects_bare_keys_and_junk() {
        assert!(parse_hotkey("space").is_none());
        assert!(parse_hotkey("ctrl+shift").is_none());
        assert!(parse_hotkey("ctrl+nope").is_none());
        assert!(parse_hotkey("ctrl++k").is_none());
        assert!(parse_hotkey("").is_none());
    }

    #[test]
    fn fallbacks_lead_with_the_preferred_chord() {
        let preferred = parse_hotkey("ctrl+alt+space").unwrap();
        let list = fallbacks(preferred);
        assert_eq!(list[0], preferred);
        assert!(list.contains(&Hotkey::default()));
        let mut unique = list.clone();
        unique.dedup();
        assert_eq!(unique.len(), list.len());
        assert!(list.iter().any(|h| h.vk == VK_SPACE && h.ctrl && h.shift));
    }
}
