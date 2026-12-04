//! `HKCU\Software\KeepAwake`, plus the Run value `KeepAwake`.

pub const KEY: &str = "Software\\KeepAwake";
pub const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const RUN_VALUE: &str = "KeepAwake";
pub const PRODUCT: &str = "Stim";
pub const TAGLINE: &str = "Keeps your laptop awake.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Timer,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurationChoice {
    M30,
    M60,
    M120,
    Custom,
}

impl DurationChoice {
    pub fn from_minutes(minutes: u32) -> Self {
        match minutes {
            30 => Self::M30,
            60 => Self::M60,
            120 => Self::M120,
            _ => Self::Custom,
        }
    }

    pub fn minutes(self, custom: u32) -> u32 {
        match self {
            Self::M30 => 30,
            Self::M60 => 60,
            Self::M120 => 120,
            Self::Custom => custom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub setup_completed: bool,
    pub mode: Mode,
    pub timer_minutes: u32,
    pub custom_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            setup_completed: false,
            mode: Mode::Timer,
            timer_minutes: 60,
            custom_minutes: 45,
        }
    }
}

pub fn settings_from_raw(
    setup: Option<u32>,
    mode: Option<u32>,
    timer: Option<u32>,
    custom: Option<u32>,
) -> Settings {
    Settings {
        setup_completed: setup == Some(1),
        mode: if mode == Some(1) {
            Mode::Always
        } else {
            Mode::Timer
        },
        timer_minutes: clamp_minutes(timer).unwrap_or(60),
        custom_minutes: clamp_minutes(custom).unwrap_or(45),
    }
}

fn clamp_minutes(value: Option<u32>) -> Option<u32> {
    value.filter(|n| (1..=1440).contains(n))
}

/// Whole minutes. Empty, 0, and anything outside 1..=1440 is invalid.
pub fn parse_minutes(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let n: u32 = text.parse().ok()?;
    if (1..=1440).contains(&n) {
        Some(n)
    } else {
        None
    }
}

pub fn digits_only(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_ascii_digit())
        .take(4)
        .collect()
}

pub fn normalize_minutes(text: &str) -> String {
    let digits = digits_only(text);
    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        if digits.is_empty() {
            String::new()
        } else {
            "0".to_string()
        }
    } else {
        trimmed.to_string()
    }
}

pub fn resolved_custom(text: &str, previous: u32) -> u32 {
    parse_minutes(&normalize_minutes(text)).unwrap_or(previous)
}

/// `None` under 60. Otherwise `1 h` or `1 h 30 min`.
pub fn custom_helper(minutes: u32) -> Option<String> {
    if minutes < 60 {
        return None;
    }
    let hours = minutes / 60;
    let mins = minutes % 60;
    if mins == 0 {
        Some(format!("{hours} h"))
    } else {
        Some(format!("{hours} h {mins} min"))
    }
}

pub fn preset_caption(choice: DurationChoice) -> Option<&'static str> {
    match choice {
        DurationChoice::M30 => Some("Turns off after 30 minutes."),
        DurationChoice::M60 => Some("Turns off after 1 hour."),
        DurationChoice::M120 => Some("Turns off after 2 hours."),
        DurationChoice::Custom => None,
    }
}

/// Milliseconds until the overlay label changes, or until expiry under one minute.
pub fn ms_until_next_mark(remaining_ms: u64) -> u64 {
    if remaining_ms == 0 {
        return 1;
    }
    if remaining_ms <= 60_000 {
        return if remaining_ms == 60_000 {
            1
        } else {
            remaining_ms
        };
    }
    let over = remaining_ms % 60_000;
    if over == 0 {
        60_000
    } else {
        over
    }
}

pub fn menu_status(awake: bool, remaining_ms: Option<u64>) -> String {
    if !awake {
        return "Off".to_string();
    }
    match remaining_ms {
        None => "Awake until turned off".to_string(),
        Some(ms) => format!("Awake · {} left", remaining_phrase(ms)),
    }
}

pub fn tooltip(awake: bool, remaining_ms: Option<u64>) -> String {
    if !awake {
        return format!("{PRODUCT} · off");
    }
    match remaining_ms {
        None => format!("{PRODUCT} · on until turned off"),
        Some(ms) => format!("{PRODUCT} · on, {} left", remaining_phrase(ms)),
    }
}

pub fn custom_menu_label(settings: &Settings) -> String {
    if settings.mode == Mode::Timer && !matches!(settings.timer_minutes, 30 | 60 | 120) {
        format!("Custom ({} min)…", settings.timer_minutes)
    } else {
        "Custom…".to_string()
    }
}

fn remaining_phrase(remaining_ms: u64) -> String {
    let sec = remaining_ms as f32 / 1000.0;
    if sec < 60.0 {
        return "<1 min".to_string();
    }
    let n = (sec / 60.0).ceil() as u32;
    if n >= 60 {
        let h = n / 60;
        let mm = n % 60;
        format!("{h} h {mm:02} min")
    } else {
        format!("{n} min")
    }
}

pub fn quoted_path(path: &str) -> String {
    format!("\"{path}\"")
}

pub fn run_needs_rewrite(existing: Option<&str>, path: &str) -> bool {
    let Some(existing) = existing else {
        return false;
    };
    let wanted = quoted_path(path);
    !existing.trim().eq_ignore_ascii_case(wanted.trim())
}

#[cfg(windows)]
pub fn load() -> Settings {
    let Some(key) = open(KEY, false) else {
        return Settings::default();
    };
    let settings = settings_from_raw(
        dword(&key, "SetupCompleted"),
        dword(&key, "DefaultMode"),
        dword(&key, "TimerMinutes"),
        dword(&key, "CustomMinutes"),
    );
    close(key);
    settings
}

#[cfg(windows)]
pub fn save(settings: &Settings) -> bool {
    let Some(key) = open(KEY, true) else {
        return false;
    };
    let ok = write_dword(&key, "SetupCompleted", u32::from(settings.setup_completed))
        && write_dword(
            &key,
            "DefaultMode",
            u32::from(settings.mode == Mode::Always),
        )
        && write_dword(&key, "TimerMinutes", settings.timer_minutes)
        && write_dword(&key, "CustomMinutes", settings.custom_minutes);
    close(key);
    ok
}

#[cfg(windows)]
pub fn run_enabled() -> bool {
    read_run().is_some()
}

#[cfg(windows)]
pub fn set_run(enabled: bool) -> bool {
    let Some(key) = open(RUN_KEY, true) else {
        return false;
    };
    let ok = if enabled {
        match exe_path() {
            Some(path) => write_sz(&key, RUN_VALUE, &quoted_path(&path)),
            None => false,
        }
    } else {
        delete_value(&key, RUN_VALUE)
    };
    close(key);
    ok
}

#[cfg(windows)]
pub fn self_heal_run() {
    let Some(existing) = read_run() else {
        return;
    };
    let Some(path) = exe_path() else {
        return;
    };
    if run_needs_rewrite(Some(&existing), &path) {
        let _ = set_run(true);
    }
}

#[cfg(windows)]
fn exe_path() -> Option<String> {
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(None, &mut buf) };
    if n == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

#[cfg(windows)]
fn read_run() -> Option<String> {
    let key = open(RUN_KEY, false)?;
    let value = read_sz(&key, RUN_VALUE);
    close(key);
    value.filter(|text| !text.is_empty())
}

#[cfg(windows)]
fn open(subkey: &str, create: bool) -> Option<windows::Win32::System::Registry::HKEY> {
    use crate::text::wide;
    use windows::Win32::System::Registry::{
        RegCreateKeyW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    };
    let name = wide(subkey);
    let mut key = HKEY::default();
    let status = unsafe {
        if create {
            RegCreateKeyW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR(name.as_ptr()),
                &mut key,
            )
        } else {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR(name.as_ptr()),
                0,
                KEY_QUERY_VALUE | KEY_SET_VALUE,
                &mut key,
            )
        }
    };
    if status.is_ok() {
        Some(key)
    } else {
        None
    }
}

#[cfg(windows)]
fn close(key: windows::Win32::System::Registry::HKEY) {
    unsafe {
        let _ = windows::Win32::System::Registry::RegCloseKey(key);
    }
}

#[cfg(windows)]
fn dword(key: &windows::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    use crate::text::wide;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_DWORD, REG_VALUE_TYPE};
    let name = wide(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut data = [0u8; 4];
    let mut len = data.len() as u32;
    let status = unsafe {
        RegQueryValueExW(
            *key,
            windows::core::PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(data.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if status.is_ok() && kind == REG_DWORD && len >= 4 {
        Some(u32::from_le_bytes(data))
    } else {
        None
    }
}

#[cfg(windows)]
fn write_dword(key: &windows::Win32::System::Registry::HKEY, name: &str, value: u32) -> bool {
    use crate::text::wide;
    use windows::Win32::System::Registry::{RegSetValueExW, REG_DWORD};
    let name = wide(name);
    let bytes = value.to_le_bytes();
    unsafe {
        RegSetValueExW(
            *key,
            windows::core::PCWSTR(name.as_ptr()),
            0,
            REG_DWORD,
            Some(&bytes),
        )
        .is_ok()
    }
}

#[cfg(windows)]
fn write_sz(key: &windows::Win32::System::Registry::HKEY, name: &str, value: &str) -> bool {
    use crate::text::wide;
    use windows::Win32::System::Registry::{RegSetValueExW, REG_SZ};
    let name = wide(name);
    let text = wide(value);
    let bytes = unsafe { std::slice::from_raw_parts(text.as_ptr().cast::<u8>(), text.len() * 2) };
    unsafe {
        RegSetValueExW(
            *key,
            windows::core::PCWSTR(name.as_ptr()),
            0,
            REG_SZ,
            Some(bytes),
        )
        .is_ok()
    }
}

#[cfg(windows)]
fn read_sz(key: &windows::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    use crate::text::wide;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_SZ, REG_VALUE_TYPE};
    let name = wide(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut len = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            *key,
            windows::core::PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut len),
        )
    };
    if status.is_err() || kind != REG_SZ || len < 2 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    let status = unsafe {
        RegQueryValueExW(
            *key,
            windows::core::PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        )
    };
    if status.is_err() {
        return None;
    }
    let words = len as usize / 2;
    let (chunks, _) = buf[..words * 2].as_chunks::<2>();
    let units: Vec<u16> = chunks
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

#[cfg(windows)]
fn delete_value(key: &windows::Win32::System::Registry::HKEY, name: &str) -> bool {
    use crate::text::wide;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::RegDeleteValueW;
    let name = wide(name);
    let status = unsafe { RegDeleteValueW(*key, windows::core::PCWSTR(name.as_ptr())) };
    status.is_ok() || status == ERROR_FILE_NOT_FOUND
}

#[cfg(test)]
mod tests {
    use super::{
        custom_helper, custom_menu_label, digits_only, menu_status, ms_until_next_mark,
        normalize_minutes, parse_minutes, resolved_custom, run_needs_rewrite, settings_from_raw,
        tooltip, DurationChoice, Mode, Settings,
    };

    #[test]
    fn absent_registry_is_the_one_hour_default() {
        let settings = settings_from_raw(None, None, None, None);
        assert!(!settings.setup_completed);
        assert_eq!(settings.mode, Mode::Timer);
        assert_eq!(settings.timer_minutes, 60);
        assert_eq!(settings.custom_minutes, 45);
    }

    #[test]
    fn out_of_range_dwords_fall_back() {
        let settings = settings_from_raw(Some(1), Some(9), Some(0), Some(99_999));
        assert!(settings.setup_completed);
        assert_eq!(settings.mode, Mode::Timer);
        assert_eq!(settings.timer_minutes, 60);
        assert_eq!(settings.custom_minutes, 45);
        let always = settings_from_raw(Some(0), Some(1), Some(95), Some(95));
        assert_eq!(always.mode, Mode::Always);
        assert_eq!(always.timer_minutes, 95);
        assert_eq!(DurationChoice::from_minutes(95), DurationChoice::Custom);
    }

    #[test]
    fn custom_minutes_rules() {
        assert_eq!(parse_minutes("45"), Some(45));
        assert_eq!(parse_minutes("1"), Some(1));
        assert_eq!(parse_minutes("1440"), Some(1440));
        assert_eq!(parse_minutes("0"), None);
        assert_eq!(parse_minutes("1441"), None);
        assert_eq!(parse_minutes(""), None);
        assert_eq!(parse_minutes("045"), Some(45));
        assert_eq!(normalize_minutes("045"), "45");
        assert_eq!(parse_minutes(&normalize_minutes("045")), Some(45));
        assert_eq!(digits_only("a1b2"), "12");
        assert_eq!(digits_only("123456"), "1234");
        assert_eq!(resolved_custom("0", 45), 45);
        assert_eq!(custom_helper(45), None);
        assert_eq!(custom_helper(60).as_deref(), Some("1 h"));
        assert_eq!(custom_helper(90).as_deref(), Some("1 h 30 min"));
        assert_eq!(custom_helper(120).as_deref(), Some("2 h"));
        assert_eq!(custom_helper(1440).as_deref(), Some("24 h"));
    }

    #[test]
    fn minute_marks_and_copy() {
        assert_eq!(ms_until_next_mark(120_100), 100);
        assert_eq!(ms_until_next_mark(120_000), 60_000);
        assert_eq!(ms_until_next_mark(60_000), 1);
        assert_eq!(ms_until_next_mark(30_000), 30_000);
        assert_eq!(menu_status(false, None), "Off");
        assert_eq!(menu_status(true, None), "Awake until turned off");
        assert_eq!(menu_status(true, Some(30_000)), "Awake · <1 min left");
        assert_eq!(menu_status(true, Some(42 * 60_000)), "Awake · 42 min left");
        assert_eq!(
            menu_status(true, Some(90 * 60_000)),
            "Awake · 1 h 30 min left"
        );
        assert_eq!(tooltip(false, None), "Stim · off");
        assert_eq!(tooltip(true, Some(42 * 60_000)), "Stim · on, 42 min left");
        let custom = Settings {
            mode: Mode::Timer,
            timer_minutes: 95,
            ..Settings::default()
        };
        assert_eq!(custom_menu_label(&custom), "Custom (95 min)…");
    }

    #[test]
    fn run_value_rewrites_only_when_the_path_differs() {
        assert!(!run_needs_rewrite(None, r"C:\stim-awake.exe"));
        assert!(!run_needs_rewrite(
            Some(r#""C:\stim-awake.exe""#),
            r"C:\stim-awake.exe"
        ));
        assert!(run_needs_rewrite(
            Some(r#""C:\old\stim-awake.exe""#),
            r"C:\stim-awake.exe"
        ));
    }
}
