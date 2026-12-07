use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, PostMessageW, RegisterClassExW,
    SetWindowPos, ShowWindow, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MOUSEACTIVATE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::scene::{self, Geometry, PlaceInput, Placement};

pub struct Monitor {
    pub work: RECT,
    pub full: RECT,
    pub dpi: f32,
    pub autohide: bool,
}

pub fn primary() -> Monitor {
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut dpi = 96u32;
    if !monitor.0.is_null() {
        unsafe {
            let _ = GetMonitorInfoW(monitor, &mut info);
            let mut dpi_y = 96u32;
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_err()
                || dpi == 0
            {
                dpi = 96;
            }
        }
    }
    // shell32 reads cbSize even for ABM_GETSTATE. A null pointer access-violates
    // on the first paint, so the overlay never appears.
    let mut bar = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut bar) };
    Monitor {
        work: info.rcWork,
        full: info.rcMonitor,
        dpi: dpi as f32,
        autohide: state & (ABS_AUTOHIDE as usize) != 0,
    }
}

pub fn place_on(monitor: &Monitor, geometry: &Geometry) -> Placement {
    scene::place(&PlaceInput {
        work_left: monitor.work.left,
        work_top: monitor.work.top,
        work_right: monitor.work.right,
        work_bottom: monitor.work.bottom,
        monitor_left: monitor.full.left,
        monitor_right: monitor.full.right,
        monitor_bottom: monitor.full.bottom,
        autohide: monitor.autohide,
        canvas_w: geometry.canvas_w,
        canvas_h: geometry.canvas_h,
        past_work: geometry.past_work,
        scale: monitor.dpi / 96.0,
    })
}

pub struct Overlay {
    hwnd: HWND,
    visible: bool,
}

impl Overlay {
    pub fn create(instance: HINSTANCE) -> Result<Self> {
        unsafe {
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(overlay_proc),
                hInstance: instance,
                lpszClassName: w!("StimOverlay"),
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                let err = Error::from_win32();
                if WIN32_ERROR::from_error(&err) != Some(ERROR_CLASS_ALREADY_EXISTS) {
                    return Err(err);
                }
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                w!("StimOverlay"),
                w!("Stim"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                instance,
                None,
            )?;
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            Ok(Self {
                hwnd,
                visible: false,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn show(&mut self) {
        self.visible = true;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn hide(&mut self) {
        self.visible = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn destroy(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let hwnd = self.hwnd;
        self.hwnd = HWND::default();
        self.visible = false;
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.destroy();
    }
}

unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            let app = FindWindowW(w!("StimAwake"), PCWSTR::null()).unwrap_or_default();
            if !app.0.is_null() {
                let _ = PostMessageW(app, msg, wparam, lparam);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
