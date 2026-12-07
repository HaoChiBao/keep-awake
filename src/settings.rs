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
    M15,
    M30,
    M60,
}

impl DurationChoice {
    pub fn from_minutes(minutes: u32) -> Self {
        match minutes {
            15 => Self::M15,
            30 => Self::M30,
            _ => Self::M60,
        }
    }

    pub fn minutes(self) -> u32 {
        match self {
            Self::M15 => 15,
            Self::M30 => 30,
            Self::M60 => 60,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub setup_completed: bool,
    pub mode: Mode,
    pub timer_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            setup_completed: false,
            mode: Mode::Timer,
            timer_minutes: 60,
        }
    }
}

pub fn settings_from_raw(setup: Option<u32>, mode: Option<u32>, timer: Option<u32>) -> Settings {
    Settings {
        setup_completed: setup == Some(1),
        mode: if mode == Some(1) {
            Mode::Always
        } else {
            Mode::Timer
        },
        timer_minutes: round_preset(timer),
    }
}

/// Largest preset at or under a stored minute count. Missing or out of range stays at 1 hour.
pub fn round_preset(value: Option<u32>) -> u32 {
    let Some(n) = value.filter(|n| (1..=1440).contains(n)) else {
        return 60;
    };
    if n >= 60 {
        60
    } else if n >= 30 {
        30
    } else {
        15
    }
}

pub fn preset_caption(choice: DurationChoice) -> &'static str {
    match choice {
        DurationChoice::M15 => "Turns off after 15 minutes.",
        DurationChoice::M30 => "Turns off after 30 minutes.",
        DurationChoice::M60 => "Turns off after 1 hour.",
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
    let raw_timer = dword(&key, "TimerMinutes");
    let settings = settings_from_raw(
        dword(&key, "SetupCompleted"),
        dword(&key, "DefaultMode"),
        raw_timer,
    );
    if raw_timer.is_some_and(|raw| raw != settings.timer_minutes) {
        let _ = write_dword(&key, "TimerMinutes", settings.timer_minutes);
    }
    close(key);
    settings
}

#[cfg(windows)]
pub fn mark_setup_completed() -> bool {
    let Some(key) = open(KEY, true) else {
        return false;
    };
    let ok = write_dword(&key, "SetupCompleted", 1);
    close(key);
    ok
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
        && write_dword(&key, "TimerMinutes", settings.timer_minutes);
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
        menu_status, ms_until_next_mark, round_preset, run_needs_rewrite, settings_from_raw,
        tooltip, DurationChoice, Mode,
    };

    #[test]
    fn absent_registry_is_the_one_hour_default() {
        let settings = settings_from_raw(None, None, None);
        assert!(!settings.setup_completed);
        assert_eq!(settings.mode, Mode::Timer);
        assert_eq!(settings.timer_minutes, 60);
    }

    #[test]
    fn saved_minutes_round_down_to_a_preset() {
        assert_eq!(round_preset(Some(120)), 60);
        assert_eq!(round_preset(Some(95)), 60);
        assert_eq!(round_preset(Some(45)), 30);
        assert_eq!(round_preset(Some(15)), 15);
        assert_eq!(round_preset(Some(10)), 15);
        assert_eq!(round_preset(Some(0)), 60);
        assert_eq!(round_preset(None), 60);
        assert_eq!(settings_from_raw(Some(1), Some(1), Some(45)).timer_minutes, 30);
        assert_eq!(DurationChoice::from_minutes(60), DurationChoice::M60);
        assert_eq!(DurationChoice::M15.minutes(), 15);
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
