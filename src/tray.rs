use std::mem::transmute;

use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE,
    REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NOTIFY_ICON_MESSAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CheckMenuRadioItem, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, MF_BYCOMMAND, MF_CHECKED,
    MF_DEFAULT, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_RIGHTALIGN,
    TPM_RIGHTBUTTON, WM_NULL,
};

use crate::ico;
use crate::settings::{DurationChoice, Mode};
use crate::text::wide;

pub const CMD_TOGGLE: u32 = 1;
pub const CMD_15: u32 = 10;
pub const CMD_30: u32 = 11;
pub const CMD_60: u32 = 12;
pub const CMD_UNTIL: u32 = 14;
pub const CMD_STARTUP: u32 = 20;
pub const CMD_SETTINGS: u32 = 21;
pub const CMD_QUIT: u32 = 22;
pub const WM_TRAY: u32 = 0x8000;

const ON_LIGHT: &[u8] = include_bytes!("../assets/tray/tray_on_light-taskbar.ico");
const ON_DARK: &[u8] = include_bytes!("../assets/tray/tray_on_dark-taskbar.ico");
const OFF_LIGHT: &[u8] = include_bytes!("../assets/tray/tray_off_light-taskbar.ico");
const OFF_DARK: &[u8] = include_bytes!("../assets/tray/tray_off_dark-taskbar.ico");

pub struct MenuModel<'a> {
    pub status: &'a str,
    pub toggle: &'a str,
    pub hotkey: &'a str,
    pub mode: Mode,
    pub minutes: u32,
    pub startup: bool,
    pub setup_open: bool,
}

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    pub fn add(
        hwnd: HWND,
        on: bool,
        light_taskbar: bool,
        tip: &str,
        px: i32,
    ) -> windows::core::Result<Self> {
        let icon = load_icon(on, light_taskbar, px)?;
        let tray = Self { hwnd, icon };
        tray.notify(NIM_ADD, tip)?;
        tray.version();
        Ok(tray)
    }

    pub fn update(
        &mut self,
        on: bool,
        light_taskbar: bool,
        tip: &str,
        px: i32,
    ) -> windows::core::Result<()> {
        let next = load_icon(on, light_taskbar, px)?;
        let old = self.icon;
        self.icon = next;
        let result = self.notify(NIM_MODIFY, tip);
        if !old.0.is_null() {
            unsafe {
                DestroyIcon(old).ok();
            }
        }
        result
    }

    pub fn remove(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let data = blank(self.hwnd, self.icon);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
        if !self.icon.0.is_null() {
            unsafe {
                DestroyIcon(self.icon).ok();
            }
        }
        self.icon = HICON::default();
        let _ = data;
    }

    pub fn abandon(&mut self) {
        if !self.icon.0.is_null() {
            unsafe {
                DestroyIcon(self.icon).ok();
            }
        }
        self.icon = HICON::default();
        self.hwnd = HWND::default();
    }

    fn version(&self) {
        let mut data = blank(self.hwnd, self.icon);
        unsafe {
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    fn notify(&self, message: NOTIFY_ICON_MESSAGE, tip: &str) -> windows::core::Result<()> {
        let mut data = blank(self.hwnd, self.icon);
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = WM_TRAY;
        let units = wide(tip);
        let n = units.len().min(128);
        data.szTip[..n].copy_from_slice(&units[..n]);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let ok = unsafe { Shell_NotifyIconW(message, &data) };
        if ok.as_bool() {
            Ok(())
        } else {
            Err(windows::core::Error::from_win32())
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
    }
}

pub fn icon(on: bool, light_taskbar: bool, px: i32) -> windows::core::Result<HICON> {
    load_icon(on, light_taskbar, px)
}

fn load_icon(on: bool, light_taskbar: bool, px: i32) -> windows::core::Result<HICON> {
    let bytes = match (on, light_taskbar) {
        (true, true) => ON_LIGHT,
        (true, false) => ON_DARK,
        (false, true) => OFF_LIGHT,
        (false, false) => OFF_DARK,
    };
    ico::load(bytes, px.max(16))
}

fn blank(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        hIcon: icon,
        ..Default::default()
    }
}

pub fn popup(hwnd: HWND, model: &MenuModel<'_>) {
    let Ok(menu) = build(model) else {
        return;
    };
    unsafe {
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
            point.x,
            point.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

fn build(model: &MenuModel<'_>) -> windows::core::Result<HMENU> {
    let menu = unsafe { CreatePopupMenu()? };
    append(&menu, MF_STRING | MF_GRAYED, 0, model.status)?;
    let toggle = format!("{}\t{}", model.toggle, model.hotkey);
    append(&menu, MF_STRING | MF_DEFAULT, CMD_TOGGLE, &toggle)?;
    append(&menu, MF_SEPARATOR, 0, "")?;
    let sub = unsafe { CreatePopupMenu()? };
    append(&sub, MF_STRING, CMD_15, "15 minutes")?;
    append(&sub, MF_STRING, CMD_30, "30 minutes")?;
    append(&sub, MF_STRING, CMD_60, "1 hour")?;
    append(&sub, MF_SEPARATOR, 0, "")?;
    append(&sub, MF_STRING, CMD_UNTIL, "Until off")?;
    let checked = if model.mode == Mode::Always {
        CMD_UNTIL
    } else {
        match DurationChoice::from_minutes(model.minutes) {
            DurationChoice::M15 => CMD_15,
            DurationChoice::M30 => CMD_30,
            DurationChoice::M60 => CMD_60,
        }
    };
    unsafe {
        let _ = CheckMenuRadioItem(sub, CMD_15, CMD_UNTIL, checked, MF_BYCOMMAND.0);
    }
    let mut parent = MF_POPUP | MF_STRING;
    if model.setup_open {
        parent |= MF_GRAYED;
    }
    let label = wide("Default mode");
    unsafe {
        AppendMenuW(menu, parent, sub.0 as usize, PCWSTR(label.as_ptr()))?;
    }
    let mut startup = MF_STRING;
    if model.startup {
        startup |= MF_CHECKED;
    }
    if model.setup_open {
        startup |= MF_GRAYED;
    }
    append(&menu, startup, CMD_STARTUP, "Start with Windows")?;
    append(&menu, MF_STRING, CMD_SETTINGS, "Settings…")?;
    append(&menu, MF_SEPARATOR, 0, "")?;
    append(&menu, MF_STRING, CMD_QUIT, "Quit Stim")?;
    Ok(menu)
}

fn append(
    menu: &HMENU,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
    id: u32,
    text: &str,
) -> windows::core::Result<()> {
    let text = wide(text);
    unsafe { AppendMenuW(*menu, flags, id as usize, PCWSTR(text.as_ptr())) }
}

pub fn allow_dark_menus() {
    if windows_build() < 18362 {
        return;
    }
    call_ordinal(135, true);
}

pub fn flush_menu_themes() {
    if windows_build() < 18362 {
        return;
    }
    call_ordinal(136, false);
}

fn call_ordinal(ordinal: usize, allow_dark: bool) {
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        let Some(proc) = GetProcAddress(lib, PCSTR(ordinal as *const u8)) else {
            return;
        };
        if allow_dark {
            let set: unsafe extern "system" fn(i32) -> i32 = transmute(proc);
            set(1);
        } else {
            let flush: unsafe extern "system" fn() = transmute(proc);
            flush();
        }
    }
}

fn windows_build() -> u32 {
    unsafe {
        let mut key = HKEY::default();
        let name = wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(name.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return 0;
        }
        let value = wide("CurrentBuildNumber");
        let mut kind = REG_VALUE_TYPE::default();
        let mut buf = [0u8; 32];
        let mut len = buf.len() as u32;
        let status = RegQueryValueExW(
            key,
            PCWSTR(value.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        if status.is_err() || kind != REG_SZ {
            return 0;
        }
        let words = (len as usize / 2).min(16);
        let (chunks, _) = buf[..words * 2].as_chunks::<2>();
        let units: Vec<u16> = chunks
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|u| *u != 0)
            .collect();
        String::from_utf16_lossy(&units).parse().unwrap_or(0)
    }
}

pub fn apps_and_system_light() -> (bool, bool) {
    let apps = personalize("AppsUseLightTheme");
    let system = personalize("SystemUsesLightTheme");
    let apps_light = apps.unwrap_or(true);
    (apps_light, system.unwrap_or(apps_light))
}

fn personalize(name: &str) -> Option<bool> {
    unsafe {
        let mut key = HKEY::default();
        let path = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        if RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            PCWSTR(path.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        )
        .is_err()
        {
            return None;
        }
        let value = wide(name);
        let mut kind = REG_VALUE_TYPE::default();
        let mut data = [0u8; 4];
        let mut len = 4u32;
        let status = RegQueryValueExW(
            key,
            PCWSTR(value.as_ptr()),
            None,
            Some(&mut kind),
            Some(data.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        if status.is_err() {
            return None;
        }
        Some(u32::from_le_bytes(data) != 0)
    }
}

pub fn report_error(text: &str) {
    let body = wide(text);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
            None,
            PCWSTR(body.as_ptr()),
            w!("Stim"),
            windows::Win32::UI::WindowsAndMessaging::MB_OK
                | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}
