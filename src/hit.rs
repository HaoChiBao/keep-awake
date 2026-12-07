//! Invisible hit window. Alpha 1 is the target; alpha 0 falls through to other apps.

use std::sync::atomic::{AtomicIsize, Ordering};

use windows::core::{w, Error, Result};
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP,
    HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassExW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, UpdateLayeredWindow, CREATESTRUCTW,
    GWLP_USERDATA, HHOOK, HWND_TOPMOST, IDC_ARROW, MA_ACTIVATE, MA_NOACTIVATE, MSLLHOOKSTRUCT,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WA_INACTIVE,
    WH_MOUSE_LL, WM_ACTIVATE, WM_CAPTURECHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_RBUTTONDOWN, WM_TIMER,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::app::App;
use crate::panel::{self, Control};

pub const TIMER_INTENT: usize = 0x5101;
pub const TIMER_HIDE: usize = 0x5102;
pub const TIMER_WATCH: usize = 0x5103;
const WM_HOOK_CLICK: u32 = 0x8000 + 20;

static HOOK_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Hidden,
    Rest,
    Pill,
    Panel,
}

#[derive(Clone, Copy, Debug)]
pub enum Event {
    RevealIn,
    RevealOut,
    Hover(bool),
    Press(bool),
    Expand,
    Activate(Control),
    Deactivate,
    Key(u16),
    Hot,
}

pub struct Model {
    pub hwnd: HWND,
    shape: Shape,
    cursor_in: bool,
    tracking: bool,
    reveal_target: u8,
    reveal: f32,
    warned: bool,
    pressed: Control,
    hot: Control,
    intent_armed: bool,
    origin_x: i32,
    origin_y: i32,
    scale: f32,
    pill_w: f32,
    mem: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    px_w: i32,
    px_h: i32,
    hook: HHOOK,
}

impl Model {
    pub fn empty() -> Self {
        Self {
            hwnd: HWND::default(),
            shape: Shape::Hidden,
            cursor_in: false,
            tracking: false,
            reveal_target: 0,
            reveal: 0.0,
            warned: false,
            pressed: Control::None,
            hot: Control::None,
            intent_armed: false,
            origin_x: 0,
            origin_y: 0,
            scale: 1.0,
            pill_w: 64.0,
            mem: HDC::default(),
            dib: HBITMAP::default(),
            old: HGDIOBJ::default(),
            bits: std::ptr::null_mut(),
            px_w: 0,
            px_h: 0,
            hook: HHOOK::default(),
        }
    }

    pub fn create(instance: HINSTANCE, owner: HWND, app: *mut App) -> Result<HWND> {
        unsafe {
            let cursor = LoadCursorW(None, IDC_ARROW)?;
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(hit_proc),
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: w!("StimHit"),
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                let err = Error::from_win32();
                if windows::Win32::Foundation::WIN32_ERROR::from_error(&err)
                    != Some(ERROR_CLASS_ALREADY_EXISTS)
                {
                    return Err(err);
                }
            }
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("StimHit"),
                w!("Stim"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                owner,
                None,
                instance,
                Some(app.cast()),
            )
        }
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    pub fn hot(&self) -> Control {
        self.hot
    }

    pub fn pressed(&self) -> Control {
        self.pressed
    }

    pub fn place(&mut self, origin_x: i32, origin_y: i32, scale: f32, pill_w: f32) {
        let changed = self.origin_x != origin_x
            || self.origin_y != origin_y
            || (self.scale - scale).abs() > 0.01
            || (self.pill_w - pill_w).abs() > 0.5;
        self.origin_x = origin_x;
        self.origin_y = origin_y;
        self.scale = if scale > 0.0 { scale } else { 1.0 };
        self.pill_w = pill_w.max(1.0);
        if changed && self.shape != Shape::Hidden {
            self.repaint();
        }
    }

    pub fn sync_motion(&mut self, reveal: f32, warned: bool) {
        self.reveal = reveal;
        self.warned = warned;
    }

    pub fn aim(&mut self, target: u8) {
        self.reveal_target = target;
    }

    pub fn set_shape(&mut self, shape: Shape) {
        let changed = self.shape != shape;
        self.shape = shape;
        if shape == Shape::Hidden {
            self.kill(TIMER_INTENT);
            self.kill(TIMER_HIDE);
            self.kill(TIMER_WATCH);
            self.cursor_in = false;
            self.tracking = false;
            self.remove_hook();
            if !self.hwnd.0.is_null() {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
            return;
        }
        if changed {
            self.repaint();
        }
        if changed && !self.hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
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
        if shape != Shape::Hidden {
            self.arm(TIMER_WATCH, 50);
        }
    }

    pub fn raise(&self) {
        if self.hwnd.0.is_null() || self.shape == Shape::Hidden {
            return;
        }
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

    pub fn cursor_in_pill(&self) -> bool {
        let (x, y) = self.cursor_dip();
        panel::hit_pill(x, y, self.pill_w)
    }

    fn cursor_dip(&self) -> (f32, f32) {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.to_dip(pt.x, pt.y)
    }

    fn cursor_inside(&self) -> bool {
        let (x, y) = self.cursor_dip();
        self.contains(x, y)
    }

    pub fn install_hook(&mut self) {
        if !self.hook.0.is_null() || self.hwnd.0.is_null() {
            return;
        }
        HOOK_HWND.store(self.hwnd.0 as isize, Ordering::Relaxed);
        let module = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        if let Ok(hook) = unsafe {
            SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), HINSTANCE(module.0), 0)
        } {
            self.hook = hook;
        }
    }

    pub fn remove_hook(&mut self) {
        if self.hook.0.is_null() {
            return;
        }
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
        }
        self.hook = HHOOK::default();
        HOOK_HWND.store(0, Ordering::Relaxed);
    }

    pub fn resync(&mut self) {
        if self.hwnd.0.is_null() || self.shape == Shape::Hidden {
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let (x, y) = self.to_dip(pt.x, pt.y);
        self.cursor_in = self.contains(x, y);
        self.track();
        self.kill(TIMER_INTENT);
        self.kill(TIMER_HIDE);
        if self.shape == Shape::Rest && self.cursor_in && self.reveal <= 0.001 && !self.warned {
            self.arm_intent();
        } else if self.shape == Shape::Pill
            && !self.cursor_in
            && self.reveal_target == 1
            && !self.warned
        {
            self.arm(TIMER_HIDE, 50);
        }
        if self.cursor_in && self.shape == Shape::Pill {
            self.arm(TIMER_WATCH, 500);
        } else {
            self.kill(TIMER_WATCH);
        }
    }

    pub fn destroy(&mut self) {
        self.remove_hook();
        self.kill(TIMER_INTENT);
        self.kill(TIMER_HIDE);
        self.kill(TIMER_WATCH);
        self.free_dib();
        if !self.mem.0.is_null() {
            unsafe {
                let _ = DeleteDC(self.mem);
            }
            self.mem = HDC::default();
        }
        if !self.hwnd.0.is_null() {
            let hwnd = self.hwnd;
            self.hwnd = HWND::default();
            self.shape = Shape::Hidden;
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        match self.shape {
            Shape::Hidden => false,
            Shape::Rest => panel::hit_rest(x, y),
            Shape::Pill => panel::hit_pill(x, y, self.pill_w),
            Shape::Panel => panel::hit_control(x, y) != Control::None,
        }
    }

    fn hit_id(&self, x: f32, y: f32) -> Control {
        match self.shape {
            Shape::Rest if panel::hit_rest(x, y) => Control::Mark,
            Shape::Pill if panel::hit_pill(x, y, self.pill_w) => Control::Mark,
            Shape::Panel => panel::hit_control(x, y),
            _ => Control::None,
        }
    }

    fn to_dip(&self, sx: i32, sy: i32) -> (f32, f32) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        (
            (sx - self.origin_x) as f32 / scale,
            (sy - self.origin_y) as f32 / scale,
        )
    }

    fn screen_dip(&self, hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
        let pt = POINT {
            x: (lparam.0 as u32 & 0xffff) as i16 as i32,
            y: ((lparam.0 as u32) >> 16) as i16 as i32,
        };
        let mut screen = pt;
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut screen);
        }
        self.to_dip(screen.x, screen.y)
    }

    fn arm_intent(&mut self) {
        self.intent_armed = true;
        self.arm(TIMER_INTENT, 1);
    }

    fn begin_reveal(&mut self, emit: &mut dyn FnMut(Event)) {
        self.kill(TIMER_INTENT);
        if self.warned || self.shape != Shape::Rest || self.reveal > 0.001 {
            return;
        }
        let (x, y) = self.cursor_dip();
        if !panel::hit_rest(x, y) {
            return;
        }
        self.reveal_target = 1;
        self.shape = Shape::Pill;
        self.repaint();
        emit(Event::RevealIn);
        emit(Event::Hover(true));
        self.arm(TIMER_WATCH, 50);
    }

    fn arm(&mut self, id: usize, ms: u32) {
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let _ = SetTimer(self.hwnd, id, ms.max(1), None);
        }
    }

    fn kill(&mut self, id: usize) {
        if id == TIMER_INTENT {
            self.intent_armed = false;
        }
        if self.hwnd.0.is_null() {
            return;
        }
        unsafe {
            let _ = KillTimer(self.hwnd, id);
        }
    }

    fn track(&mut self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let mut event = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut event);
        }
        self.tracking = true;
    }

    fn on_enter(&mut self, emit: &mut dyn FnMut(Event)) {
        self.kill(TIMER_HIDE);
        if self.shape == Shape::Panel {
            return;
        }
        let showing = self.reveal > 0.0 || self.warned || self.shape == Shape::Pill;
        if showing {
            emit(Event::Hover(true));
            if self.reveal_target == 0 && !self.warned {
                self.reveal_target = 1;
                self.shape = Shape::Pill;
                self.repaint();
                emit(Event::RevealIn);
            }
        } else {
            self.begin_reveal(emit);
        }
    }

    fn repaint(&mut self) {
        if self.hwnd.0.is_null() || self.shape == Shape::Hidden {
            return;
        }
        let (left, top, right, bottom) = match self.shape {
            Shape::Rest => (228.0, 52.0, 264.0, 88.0),
            Shape::Pill => {
                let w = self.pill_w + panel::HIT_OUTSET * 2.0;
                let h = panel::PILL_H + panel::HIT_OUTSET * 2.0;
                (
                    panel::ANCHOR_X + panel::HIT_OUTSET - w,
                    panel::ANCHOR_Y + panel::HIT_OUTSET - h,
                    panel::ANCHOR_X + panel::HIT_OUTSET,
                    panel::ANCHOR_Y + panel::HIT_OUTSET,
                )
            }
            Shape::Panel => (12.0, 12.0, 260.0, 84.0),
            Shape::Hidden => return,
        };
        let scale = self.scale;
        let x0 = self.origin_x + (left * scale).round() as i32;
        let y0 = self.origin_y + (top * scale).round() as i32;
        let x1 = self.origin_x + (right * scale).round() as i32;
        let y1 = self.origin_y + (bottom * scale).round() as i32;
        let w = (x1 - x0).max(1);
        let h = (y1 - y0).max(1);
        if self.ensure(w, h).is_err() || self.bits.is_null() {
            return;
        }
        let stride = (w as usize) * 4;
        unsafe {
            std::ptr::write_bytes(self.bits, 0, stride * h as usize);
        }
        for py in 0..h {
            for px in 0..w {
                let dip_x = (x0 + px) as f32 + 0.5 - self.origin_x as f32;
                let dip_y = (y0 + py) as f32 + 0.5 - self.origin_y as f32;
                let (dx, dy) = (dip_x / scale, dip_y / scale);
                if self.contains(dx, dy) {
                    let i = (py as usize * stride) + px as usize * 4;
                    unsafe {
                        *self.bits.add(i + 3) = 1;
                    }
                }
            }
        }
        let dst = POINT { x: x0, y: y0 };
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None::<&HDC>,
                Some(&dst),
                Some(&size),
                self.mem,
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }

    fn ensure(&mut self, w: i32, h: i32) -> Result<()> {
        if self.mem.0.is_null() {
            self.mem = unsafe { CreateCompatibleDC(None) };
            if self.mem.0.is_null() {
                return Err(Error::from_win32());
            }
        }
        if self.px_w == w && self.px_h == h && !self.bits.is_null() {
            return Ok(());
        }
        self.free_dib();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = unsafe { CreateDIBSection(self.mem, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
        self.old = unsafe { SelectObject(self.mem, HGDIOBJ(dib.0)) };
        self.dib = dib;
        self.bits = bits.cast();
        self.px_w = w;
        self.px_h = h;
        Ok(())
    }

    fn free_dib(&mut self) {
        if self.dib.0.is_null() {
            return;
        }
        unsafe {
            SelectObject(self.mem, self.old);
            let _ = DeleteObject(HGDIOBJ(self.dib.0));
        }
        self.dib = HBITMAP::default();
        self.bits = std::ptr::null_mut();
        self.px_w = 0;
        self.px_h = 0;
    }
}

fn dispatch(
    model: &mut Model,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    emit: &mut dyn FnMut(Event),
) -> Option<LRESULT> {
    if model.hwnd != hwnd {
        return None;
    }
    match msg {
        WM_MOUSEACTIVATE => {
            let code = if model.shape == Shape::Panel {
                MA_ACTIVATE
            } else {
                MA_NOACTIVATE
            };
            Some(LRESULT(code as isize))
        }
        WM_MOUSEMOVE => {
            if !model.tracking {
                model.track();
            }
            let (x, y) = model.screen_dip(hwnd, lparam);
            if !model.cursor_in {
                model.cursor_in = true;
                model.on_enter(emit);
            } else if model.shape == Shape::Rest
                && model.reveal <= 0.001
                && !model.warned
                && panel::hit_rest(x, y)
            {
                model.begin_reveal(emit);
            }
            if model.shape == Shape::Panel {
                let hot = model.hit_id(x, y);
                if hot != model.hot {
                    model.hot = hot;
                    emit(Event::Hot);
                }
            }
            if model.cursor_in && model.shape == Shape::Pill {
                model.arm(TIMER_WATCH, 500);
            }
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            model.tracking = false;
            // Layered hit windows get WM_MOUSELEAVE while the cursor is still
            // inside the alpha mask. Acting on that cancels the hover timer
            // and collapses the pill immediately.
            if model.cursor_inside() {
                return Some(LRESULT(0));
            }
            model.cursor_in = false;
            model.kill(TIMER_INTENT);
            if model.shape == Shape::Pill {
                emit(Event::Hover(false));
            }
            if model.shape == Shape::Panel {
                model.hot = Control::None;
                emit(Event::Hot);
            } else if model.shape == Shape::Pill && model.reveal_target == 1 && !model.warned {
                model.arm(TIMER_HIDE, 50);
            }
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN => {
            model.kill(TIMER_INTENT);
            unsafe {
                let _ = SetCapture(hwnd);
            }
            let (x, y) = model.screen_dip(hwnd, lparam);
            let id = model.hit_id(x, y);
            model.pressed = id;
            if id == Control::Mark && model.shape != Shape::Panel {
                emit(Event::Press(true));
            }
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let (x, y) = model.screen_dip(hwnd, lparam);
            let id = model.hit_id(x, y);
            let pressed = model.pressed;
            model.pressed = Control::None;
            if id == pressed && id != Control::None && id != Control::Panel {
                if model.shape != Shape::Panel {
                    model.kill(TIMER_HIDE);
                    model.kill(TIMER_WATCH);
                    model.reveal_target = 1;
                    model.shape = Shape::Panel;
                    model.repaint();
                    emit(Event::Expand);
                } else {
                    emit(Event::Activate(id));
                }
            } else if pressed == Control::Mark && model.shape != Shape::Panel {
                emit(Event::Press(false));
            }
            Some(LRESULT(0))
        }
        WM_CAPTURECHANGED => {
            model.resync();
            Some(LRESULT(0))
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_INTENT => model.begin_reveal(emit),
                TIMER_HIDE => {
                    model.kill(TIMER_HIDE);
                    if !model.cursor_in_pill() {
                        model.reveal_target = 0;
                        emit(Event::RevealOut);
                    }
                }
                TIMER_WATCH => {
                    if model.shape == Shape::Hidden {
                        model.kill(TIMER_WATCH);
                    } else {
                        let inside = model.cursor_inside();
                        if inside && !model.cursor_in {
                            model.cursor_in = true;
                            model.on_enter(emit);
                        } else if !inside && model.cursor_in {
                            model.cursor_in = false;
                            model.tracking = false;
                            model.kill(TIMER_INTENT);
                            if model.shape == Shape::Pill {
                                emit(Event::Hover(false));
                                if model.reveal_target == 1 && !model.warned {
                                    model.arm(TIMER_HIDE, 50);
                                }
                            }
                        } else if inside && model.shape == Shape::Rest {
                            model.begin_reveal(emit);
                        }
                        model.arm(TIMER_WATCH, 50);
                    }
                }
                _ => {}
            }
            Some(LRESULT(0))
        }
        WM_KEYDOWN => {
            emit(Event::Key(wparam.0 as u16));
            Some(LRESULT(0))
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE && model.shape == Shape::Panel {
                emit(Event::Deactivate);
            }
            Some(LRESULT(0))
        }
        WM_HOOK_CLICK => {
            let (x, y) = model.to_dip(wparam.0 as i32, lparam.0 as i32);
            if model.shape == Shape::Panel && !model.contains(x, y) {
                emit(Event::Deactivate);
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}

unsafe extern "system" fn hit_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let created = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, created.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_USERDATA)
        as *mut App;
    if ptr.is_null() || (*ptr).hit.hwnd != hwnd {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let mut events = Vec::new();
    let handled = dispatch(&mut (*ptr).hit, hwnd, msg, wparam, lparam, &mut |ev| {
        events.push(ev);
    });
    for ev in events {
        (*ptr).on_hit(ev);
    }
    handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wparam, lparam))
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let raw = HOOK_HWND.load(Ordering::Relaxed);
            if raw != 0 {
                let hwnd = HWND(raw as *mut core::ffi::c_void);
                let _ = PostMessageW(
                    hwnd,
                    WM_HOOK_CLICK,
                    WPARAM(info.pt.x as usize),
                    LPARAM(info.pt.y as isize),
                );
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

impl Drop for Model {
    fn drop(&mut self) {
        self.destroy();
    }
}
