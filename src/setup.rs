//! First-run setup window. Real Win32 controls, painted with Direct2D.
#![allow(clippy::too_many_arguments)]

use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, GetSysColor, MonitorFromPoint,
    BLACK_BRUSH, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW,
    COLOR_WINDOWTEXT, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT,
    SYS_COLOR_INDEX,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RIGHT,
    VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetParent, GetWindowLongPtrW,
    GetWindowTextW, SendMessageW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    CREATESTRUCTW, GWLP_USERDATA, GWL_STYLE, HMENU, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_NCCREATE, WM_PAINT, WM_SETICON, WS_CAPTION,
    WS_CHILD, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_GROUP, WS_OVERLAPPED, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};

use crate::draw::paint_badge;
use crate::scene::{Color, Geometry};
use crate::settings::{
    custom_helper, digits_only, normalize_minutes, parse_minutes, preset_caption, resolved_custom,
    DurationChoice, Mode, Settings, TAGLINE,
};
use crate::text::wide;

pub const IDC_MODE_LABEL: i32 = 101;
pub const IDC_TIMER: i32 = 102;
pub const IDC_ALWAYS: i32 = 103;
pub const IDC_30: i32 = 110;
pub const IDC_60: i32 = 111;
pub const IDC_120: i32 = 112;
pub const IDC_CUSTOM: i32 = 113;
pub const IDC_CAPTION: i32 = 120;
pub const IDC_MINUTES: i32 = 121;
pub const IDC_EDIT: i32 = 122;
pub const IDC_HELPER: i32 = 123;
pub const IDC_HOTKEY: i32 = 130;
pub const IDC_STARTUP: i32 = 131;
const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;
const EM_SETSEL: u32 = 177;
const EM_LIMITTEXT: u32 = 197;
const EN_CHANGE: u32 = 768;
const BM_SETCHECK: u32 = 241;
const BM_GETCHECK: u32 = 240;
const BST_CHECKED: usize = 1;
const CLIENT_W: f32 = 440.0;
const CLIENT_H: f32 = 486.0;

static ARROW_NAV: AtomicBool = AtomicBool::new(false);
static EDITING: AtomicBool = AtomicBool::new(false);

pub struct FormResult {
    pub settings: Settings,
    pub startup: bool,
}

pub struct SetupState {
    pub hwnd: HWND,
    pub dpi: u32,
    pub mica: bool,
    pub first_run: bool,
    pub mode_timer: bool,
    pub choice: DurationChoice,
    pub custom_text: String,
    pub startup: bool,
    pub previous_custom: u32,
    pub focus_custom: bool,
    pub icon_small: windows::Win32::UI::WindowsAndMessaging::HICON,
    pub icon_big: windows::Win32::UI::WindowsAndMessaging::HICON,
    pub pending_done: Option<FormResult>,
    pub pending_close: bool,
    pub geometry: *const Geometry,
    pub light: bool,
    pub high_contrast: bool,
    host: *mut (),
    on_done: unsafe fn(*mut (), FormResult),
    factory: ID2D1Factory,
    write: IDWriteFactory,
    target: ID2D1DCRenderTarget,
}

struct Dip {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub fn build(
    instance: HINSTANCE,
    settings: &Settings,
    first_run: bool,
    startup_shown: bool,
    focus_custom: bool,
    host: *mut (),
    on_done: unsafe fn(*mut (), FormResult),
    icon_small: windows::Win32::UI::WindowsAndMessaging::HICON,
    icon_big: windows::Win32::UI::WindowsAndMessaging::HICON,
) -> windows::core::Result<SetupState> {
    register(instance)?;
    let dpi = 96u32;
    let (win_w, win_h) = window_size(dpi);
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_CONTROLPARENT,
            w!("StimSetup"),
            w!("Stim"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            0,
            0,
            win_w,
            win_h,
            None,
            None,
            instance,
            None,
        )?
    };
    let mut choice = DurationChoice::from_minutes(settings.timer_minutes);
    let mut mode_timer = settings.mode == Mode::Timer;
    let mut custom_text = settings.custom_minutes.to_string();
    if focus_custom {
        mode_timer = true;
        choice = DurationChoice::Custom;
        custom_text = settings.custom_minutes.to_string();
    }
    let mut state = SetupState {
        hwnd,
        dpi,
        mica: false,
        first_run,
        mode_timer,
        choice,
        custom_text,
        startup: if first_run { true } else { startup_shown },
        previous_custom: settings.custom_minutes,
        focus_custom,
        icon_small,
        icon_big,
        pending_done: None,
        pending_close: false,
        geometry: std::ptr::null(),
        light: true,
        high_contrast: false,
        host,
        on_done,
        factory: unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? },
        write: unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? },
        target: dummy_target()?,
    };
    // target is replaced after we have a real one from the factory above.
    state.target = dc_target(&state.factory)?;
    create_children(&state)?;
    Ok(state)
}

fn dummy_target() -> windows::core::Result<ID2D1DCRenderTarget> {
    let factory =
        unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    dc_target(&factory)
}

fn dc_target(factory: &ID2D1Factory) -> windows::core::Result<ID2D1DCRenderTarget> {
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    unsafe { factory.CreateDCRenderTarget(&props) }
}

pub fn attach(state: &mut SetupState) {
    unsafe {
        SetWindowLongPtrW(
            state.hwnd,
            GWLP_USERDATA,
            state as *const SetupState as isize,
        );
        let _ = SendMessageW(
            state.hwnd,
            WM_SETICON,
            WPARAM(0),
            LPARAM(state.icon_small.0 as isize),
        );
        let _ = SendMessageW(
            state.hwnd,
            WM_SETICON,
            WPARAM(1),
            LPARAM(state.icon_big.0 as isize),
        );
    }
    for id in [
        IDC_TIMER,
        IDC_ALWAYS,
        IDC_30,
        IDC_60,
        IDC_120,
        IDC_CUSTOM,
        IDC_EDIT,
        IDC_STARTUP,
        IDOK,
        IDC_CAPTION,
        IDC_MINUTES,
        IDC_HELPER,
        IDC_HOTKEY,
        IDC_MODE_LABEL,
    ] {
        let child = child(state.hwnd, id);
        if child.0.is_null() {
            continue;
        }
        unsafe {
            let _ = SetWindowSubclass(
                child,
                Some(child_proc),
                id as usize,
                state as *const SetupState as usize,
            );
        }
    }
    state.mica = apply_chrome(state.hwnd);
    state.dpi = place_window(state.hwnd, state.first_run);
    layout(state);
    sync(state);
    if state.focus_custom {
        focus_edit(state.hwnd);
    } else {
        let id = if state.mode_timer {
            IDC_TIMER
        } else {
            IDC_ALWAYS
        };
        unsafe {
            let _ = SetFocus(child(state.hwnd, id));
        }
    }
}

pub fn show(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd);
    }
}

fn register(instance: HINSTANCE) -> windows::core::Result<()> {
    let class = windows::Win32::UI::WindowsAndMessaging::WNDCLASSEXW {
        cbSize: std::mem::size_of::<windows::Win32::UI::WindowsAndMessaging::WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(setup_proc),
        hInstance: instance,
        lpszClassName: w!("StimSetup"),
        hCursor: unsafe {
            windows::Win32::UI::WindowsAndMessaging::LoadCursorW(
                None,
                windows::Win32::UI::WindowsAndMessaging::IDC_ARROW,
            )?
        },
        ..Default::default()
    };
    if unsafe { windows::Win32::UI::WindowsAndMessaging::RegisterClassExW(&class) } == 0 {
        let err = windows::core::Error::from_win32();
        if windows::Win32::Foundation::WIN32_ERROR::from_error(&err)
            != Some(windows::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS)
        {
            return Err(err);
        }
    }
    Ok(())
}

fn create_children(state: &SetupState) -> windows::core::Result<()> {
    let p = state.hwnd;
    button(p, "Timer", IDC_TIMER, WS_GROUP | WS_TABSTOP | radio())?;
    button(p, "Always on", IDC_ALWAYS, radio())?;
    button(p, "30 min", IDC_30, WS_GROUP | WS_TABSTOP | radio())?;
    button(p, "1 hour", IDC_60, radio())?;
    button(p, "2 hours", IDC_120, radio())?;
    button(p, "Custom", IDC_CUSTOM, radio())?;
    stat(p, "Default mode", IDC_MODE_LABEL)?;
    stat(p, "Turns off after 1 hour.", IDC_CAPTION)?;
    stat(p, "minutes", IDC_MINUTES)?;
    edit(p)?;
    stat(p, "", IDC_HELPER)?;
    stat(p, "Ctrl+Shift+Space", IDC_HOTKEY)?;
    button(
        p,
        "Start with Windows",
        IDC_STARTUP,
        WS_TABSTOP | checkbox_style(),
    )?;
    button(p, "Done", IDOK, WS_TABSTOP | WINDOW_STYLE(1))?;
    Ok(())
}

fn radio() -> WINDOW_STYLE {
    WINDOW_STYLE(9)
}

fn checkbox_style() -> WINDOW_STYLE {
    WINDOW_STYLE(3)
}

fn button(parent: HWND, text: &str, id: i32, extra: WINDOW_STYLE) -> windows::core::Result<HWND> {
    let text = wide(text);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            PCWSTR(text.as_ptr()),
            WS_CHILD | WS_VISIBLE | extra,
            0,
            0,
            10,
            10,
            parent,
            HMENU(id as *mut _),
            None,
            None,
        )
    }
}

fn stat(parent: HWND, text: &str, id: i32) -> windows::core::Result<HWND> {
    let text = wide(text);
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            PCWSTR(text.as_ptr()),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x80),
            0,
            0,
            10,
            10,
            parent,
            HMENU(id as *mut _),
            None,
            None,
        )
    }
}

fn edit(parent: HWND) -> windows::core::Result<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_TABSTOP | WINDOW_STYLE(0x80) | WINDOW_STYLE(0x2000),
            0,
            0,
            10,
            10,
            parent,
            HMENU(IDC_EDIT as *mut _),
            None,
            None,
        )?;
        let _ = SendMessageW(hwnd, EM_LIMITTEXT, WPARAM(4), LPARAM(0));
        Ok(hwnd)
    }
}

fn layout(state: &SetupState) {
    let s = state.dpi as f32 / 96.0;
    let card = dip(24.0, 116.0, 392.0, 185.0);
    move_id(state.hwnd, IDC_MODE_LABEL, dip(24.0, 88.0, 392.0, 20.0), s);
    move_id(state.hwnd, IDC_TIMER, dip(card.x, card.y, 392.0, 48.0), s);
    move_id(
        state.hwnd,
        IDC_30,
        dip(card.x + 46.0, card.y + 50.0, 82.0, 32.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_60,
        dip(card.x + 128.0, card.y + 50.0, 82.0, 32.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_120,
        dip(card.x + 210.0, card.y + 50.0, 82.0, 32.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_CUSTOM,
        dip(card.x + 292.0, card.y + 50.0, 82.0, 32.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_ALWAYS,
        dip(card.x, card.y + 133.0, 392.0, 52.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_CAPTION,
        dip(card.x + 44.0, card.y + 88.0, 332.0, 32.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_EDIT,
        dip(card.x + 54.0, card.y + 94.0, 52.0, 20.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_MINUTES,
        dip(card.x + 124.0, card.y + 94.0, 70.0, 20.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_HELPER,
        dip(card.x + 200.0, card.y + 94.0, 160.0, 20.0),
        s,
    );
    let card2 = dip(24.0, 313.0, 392.0, 97.0);
    move_id(
        state.hwnd,
        IDC_HOTKEY,
        dip(card2.x, card2.y, 392.0, 48.0),
        s,
    );
    move_id(
        state.hwnd,
        IDC_STARTUP,
        dip(card2.x, card2.y + 49.0, 392.0, 48.0),
        s,
    );
    move_id(state.hwnd, IDOK, dip(328.0, 430.0, 88.0, 32.0), s);
}

fn move_id(parent: HWND, id: i32, place: Dip, scale: f32) {
    let rect = px(place, scale);
    unsafe {
        let _ = SetWindowPos(
            child(parent, id),
            None,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER,
        );
    }
}

fn sync(state: &SetupState) {
    set_checked(state.hwnd, IDC_TIMER, state.mode_timer);
    set_checked(state.hwnd, IDC_ALWAYS, !state.mode_timer);
    set_checked(state.hwnd, IDC_30, state.choice == DurationChoice::M30);
    set_checked(state.hwnd, IDC_60, state.choice == DurationChoice::M60);
    set_checked(state.hwnd, IDC_120, state.choice == DurationChoice::M120);
    set_checked(
        state.hwnd,
        IDC_CUSTOM,
        state.choice == DurationChoice::Custom,
    );
    set_checked(state.hwnd, IDC_STARTUP, state.startup);
    let timer = state.mode_timer;
    for id in [IDC_30, IDC_60, IDC_120, IDC_CUSTOM] {
        unsafe {
            let _ = EnableWindow(child(state.hwnd, id), timer);
        }
    }
    let custom = timer && state.choice == DurationChoice::Custom;
    show_id(state.hwnd, IDC_EDIT, custom);
    show_id(state.hwnd, IDC_MINUTES, custom);
    show_id(
        state.hwnd,
        IDC_HELPER,
        custom && helper_visible(&state.custom_text),
    );
    show_id(state.hwnd, IDC_CAPTION, timer && !custom);
    if timer && !custom {
        if let Some(text) = preset_caption(state.choice) {
            set_text(child(state.hwnd, IDC_CAPTION), text);
        }
    }
    if custom {
        let current = window_text(child(state.hwnd, IDC_EDIT));
        if current != state.custom_text {
            EDITING.store(true, Ordering::Relaxed);
            set_text(child(state.hwnd, IDC_EDIT), &state.custom_text);
            EDITING.store(false, Ordering::Relaxed);
        }
        let helper = helper_line(&state.custom_text);
        set_text(child(state.hwnd, IDC_HELPER), &helper);
    }
    let valid = !custom || parse_minutes(&normalize_minutes(&state.custom_text)).is_some();
    unsafe {
        let _ = EnableWindow(child(state.hwnd, IDOK), valid);
    }
}

fn helper_visible(text: &str) -> bool {
    helper_line(text).is_empty().not() || parse_minutes(&normalize_minutes(text)).is_none()
}

fn helper_line(text: &str) -> String {
    let normalized = normalize_minutes(text);
    match parse_minutes(&normalized) {
        Some(n) => custom_helper(n).unwrap_or_default(),
        None => "Enter 1 to 1440.".to_string(),
    }
}

trait BoolNot {
    fn not(self) -> bool;
}
impl BoolNot for bool {
    fn not(self) -> bool {
        !self
    }
}

fn show_id(parent: HWND, id: i32, on: bool) {
    unsafe {
        let _ = ShowWindow(child(parent, id), if on { SW_SHOW } else { SW_HIDE });
    }
}

fn set_checked(parent: HWND, id: i32, on: bool) {
    unsafe {
        let _ = SendMessageW(
            child(parent, id),
            BM_SETCHECK,
            WPARAM(if on { BST_CHECKED } else { 0 }),
            LPARAM(0),
        );
    }
}

fn child(parent: HWND, id: i32) -> HWND {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgItem(parent, id).unwrap_or_default() }
}

pub fn command(state: &mut SetupState, id: i32, note: u32) -> bool {
    if id == IDC_EDIT && note == EN_CHANGE {
        if EDITING.load(Ordering::Relaxed) {
            return false;
        }
        let raw = window_text(child(state.hwnd, IDC_EDIT));
        let digits = digits_only(&raw);
        if digits != raw {
            EDITING.store(true, Ordering::Relaxed);
            set_text(child(state.hwnd, IDC_EDIT), &digits);
            EDITING.store(false, Ordering::Relaxed);
        }
        state.custom_text = digits;
        sync(state);
        return true;
    }
    if note != 0 {
        return false;
    }
    match id {
        IDC_TIMER => state.mode_timer = true,
        IDC_ALWAYS => state.mode_timer = false,
        IDC_30 => state.choice = DurationChoice::M30,
        IDC_60 => state.choice = DurationChoice::M60,
        IDC_120 => state.choice = DurationChoice::M120,
        IDC_CUSTOM => {
            state.choice = DurationChoice::Custom;
            state.mode_timer = true;
            if !ARROW_NAV.load(Ordering::Relaxed) {
                focus_edit(state.hwnd);
            }
            ARROW_NAV.store(false, Ordering::Relaxed);
        }
        IDC_STARTUP => {
            state.startup = checked(child(state.hwnd, IDC_STARTUP));
        }
        IDOK => return finish(state),
        IDCANCEL => return close_without_save(state),
        _ => return false,
    }
    sync(state);
    true
}

fn finish(state: &mut SetupState) -> bool {
    let custom = resolved_custom(&state.custom_text, state.previous_custom);
    let minutes = if state.mode_timer {
        if state.choice == DurationChoice::Custom {
            match parse_minutes(&normalize_minutes(&state.custom_text)) {
                Some(n) => n,
                None => return false,
            }
        } else {
            state.choice.minutes(custom)
        }
    } else {
        state.choice.minutes(custom)
    };
    state.pending_done = Some(FormResult {
        settings: Settings {
            setup_completed: true,
            mode: if state.mode_timer {
                Mode::Timer
            } else {
                Mode::Always
            },
            timer_minutes: minutes,
            custom_minutes: custom,
        },
        startup: state.startup,
    });
    true
}

fn close_without_save(state: &mut SetupState) -> bool {
    state.pending_close = true;
    false
}

fn focus_edit(parent: HWND) {
    let edit = child(parent, IDC_EDIT);
    unsafe {
        let _ = SetFocus(edit);
        let _ = SendMessageW(edit, EM_SETSEL, WPARAM(0), LPARAM(-1));
    }
}

fn checked(hwnd: HWND) -> bool {
    unsafe { SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == BST_CHECKED as isize }
}

pub fn paint(state: &mut SetupState, geometry: &Geometry, light: bool, high_contrast: bool) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(state.hwnd, &mut ps) };
    if hdc.0.is_null() {
        return;
    }
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(state.hwnd, &mut client);
    }
    let scale = state.dpi as f32 / 96.0;
    let tokens = tokens(light, high_contrast);
    unsafe {
        if state.mica && !high_contrast {
            let brush = GetStockObject(BLACK_BRUSH);
            let _ = FillRect(hdc, &client, windows::Win32::Graphics::Gdi::HBRUSH(brush.0));
        }
        let _ = state.target.BindDC(hdc, &client);
        state.target.BeginDraw();
        state
            .target
            .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        state
            .target
            .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        if !(state.mica && !high_contrast) {
            if let Ok(brush) = solid(&state.target, tokens.mica) {
                state.target.FillRectangle(&d2(client), &brush);
            }
        }
        paint_cards(&state.target, &tokens, scale, high_contrast);
        paint_track(&state.target, &tokens, scale);
        if state.mode_timer && state.choice == DurationChoice::Custom {
            paint_field(
                &state.target,
                &tokens,
                scale,
                parse_minutes(&normalize_minutes(&state.custom_text)).is_some(),
            );
        }
        let _ = paint_badge(
            &state.target,
            &state.factory,
            geometry,
            snap(24.0 + 20.0, scale),
            snap(24.0 + 20.0, scale),
            snap(40.0, scale),
            tokens.card,
            tokens.card_stroke,
            tokens.accent,
        );
        let heading = if state.first_run {
            "Set up Stim"
        } else {
            "Stim settings"
        };
        let _ = draw_text(
            &state.write,
            &state.target,
            heading,
            76.0,
            22.0,
            340.0,
            28.0,
            20.0,
            true,
            tokens.text,
            scale,
            true,
            false,
        );
        let _ = draw_text(
            &state.write,
            &state.target,
            TAGLINE,
            76.0,
            50.0,
            340.0,
            20.0,
            14.0,
            false,
            tokens.text2,
            scale,
            false,
            false,
        );
        let _ = state.target.EndDraw(None, None);
    }
    unsafe {
        let _ = EndPaint(state.hwnd, &ps);
    }
}

fn paint_cards(target: &ID2D1DCRenderTarget, tokens: &Tokens, scale: f32, hc: bool) {
    for place in [
        dip(24.0, 116.0, 392.0, 185.0),
        dip(24.0, 313.0, 392.0, 97.0),
    ] {
        let r = px(place, scale);
        let rect = d2(r);
        let radius = snap(8.0, scale);
        let rounded = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };
        if let Ok(fill) = solid(target, tokens.card) {
            unsafe {
                target.FillRoundedRectangle(&rounded, &fill);
            }
        }
        if let Ok(line) = solid(target, tokens.card_stroke) {
            unsafe {
                target.DrawRoundedRectangle(
                    &rounded,
                    &line,
                    if hc { snap(2.0, scale) } else { 1.0 },
                    None,
                );
            }
        }
    }
    if let Ok(line) = solid(target, tokens.divider) {
        let a = px(dip(25.0, 248.0, 390.0, 1.0), scale);
        let b = px(dip(25.0, 361.0, 390.0, 1.0), scale);
        unsafe {
            target.FillRectangle(&d2(a), &line);
            target.FillRectangle(&d2(b), &line);
        }
    }
}

fn solid(
    target: &ID2D1DCRenderTarget,
    color: Color,
) -> windows::core::Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    unsafe { target.CreateSolidColorBrush(&cf(color), None) }
}

fn draw_text(
    write: &IDWriteFactory,
    target: &ID2D1DCRenderTarget,
    text: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    size: f32,
    semibold: bool,
    color: Color,
    scale: f32,
    display: bool,
    center: bool,
) -> windows::core::Result<()> {
    let family = if display {
        "Segoe UI Variable Display"
    } else {
        "Segoe UI Variable Text"
    };
    let format = text_format(
        write,
        family,
        if semibold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        },
        size * scale,
    )?;
    unsafe {
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetTextAlignment(if center {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        })?;
    }
    let chars = wide(text);
    let brush = solid(target, color)?;
    let origin = D2D_POINT_2F {
        x: snap(x, scale),
        y: snap(y, scale),
    };
    unsafe {
        target.DrawText(
            &chars[..chars.len() - 1],
            &format,
            &D2D_RECT_F {
                left: origin.x,
                top: origin.y,
                right: origin.x + snap(w, scale),
                bottom: origin.y + snap(h, scale),
            },
            &brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE(0),
        );
    }
    Ok(())
}

fn text_format(
    write: &IDWriteFactory,
    family: &str,
    weight: DWRITE_FONT_WEIGHT,
    size: f32,
) -> windows::core::Result<windows::Win32::Graphics::DirectWrite::IDWriteTextFormat> {
    let name = wide(family);
    let locale = wide("en-us");
    match unsafe {
        write.CreateTextFormat(
            PCWSTR(name.as_ptr()),
            None::<&IDWriteFontCollection>,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size.max(1.0),
            PCWSTR(locale.as_ptr()),
        )
    } {
        Ok(format) => Ok(format),
        Err(_) => {
            let fallback = wide("Segoe UI");
            unsafe {
                write.CreateTextFormat(
                    PCWSTR(fallback.as_ptr()),
                    None::<&IDWriteFontCollection>,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(1.0),
                    PCWSTR(locale.as_ptr()),
                )
            }
        }
    }
}

struct Tokens {
    mica: Color,
    card: Color,
    card_stroke: Color,
    divider: Color,
    text: Color,
    text2: Color,
    text3: Color,
    text_disabled: Color,
    control: Color,
    control_hover: Color,
    control_pressed: Color,
    control_stroke: Color,
    control_strong: Color,
    control_alt: Color,
    track: Color,
    thumb: Color,
    accent: Color,
    accent_fill: Color,
    accent_hover: Color,
    accent_pressed: Color,
    on_accent: Color,
    error: Color,
    focus: Color,
    key_bg: Color,
    key_stroke: Color,
    key_bottom: Color,
}

fn tokens(light: bool, hc: bool) -> Tokens {
    if hc {
        let window = sys(COLOR_WINDOW);
        let ink = sys(COLOR_WINDOWTEXT);
        let gray = sys(COLOR_GRAYTEXT);
        let hi = sys(COLOR_HIGHLIGHT);
        let on = sys(COLOR_HIGHLIGHTTEXT);
        return Tokens {
            mica: window,
            card: window,
            card_stroke: ink,
            divider: ink,
            text: ink,
            text2: gray,
            text3: gray,
            text_disabled: gray,
            control: window,
            control_hover: window,
            control_pressed: window,
            control_stroke: ink,
            control_strong: ink,
            control_alt: window,
            track: window,
            thumb: window,
            accent: hi,
            accent_fill: hi,
            accent_hover: hi,
            accent_pressed: hi,
            on_accent: on,
            error: ink,
            focus: ink,
            key_bg: window,
            key_stroke: ink,
            key_bottom: ink,
        };
    }
    if light {
        Tokens {
            mica: hex(0xF3, 0xF3, 0xF3, 1.0),
            card: hex(0xFB, 0xFB, 0xFB, 1.0),
            card_stroke: hex(0xE5, 0xE5, 0xE5, 1.0),
            divider: ink(0.0, 0.058),
            text: hex(0x1B, 0x1B, 0x1B, 1.0),
            text2: ink(0.0, 0.606),
            text3: ink(0.0, 0.446),
            text_disabled: ink(0.0, 0.361),
            control: ink(1.0, 0.70),
            control_hover: ink(1.0, 0.50),
            control_pressed: ink(1.0, 0.30),
            control_stroke: ink(0.0, 0.058),
            control_strong: ink(0.0, 0.446),
            control_alt: ink(0.0, 0.022),
            track: hex(0xED, 0xED, 0xED, 1.0),
            thumb: hex(0xFF, 0xFF, 0xFF, 1.0),
            accent: hex(0xBA, 0x6D, 0x00, 1.0),
            accent_fill: hex(0xA3, 0x5C, 0x00, 1.0),
            accent_hover: hex(0x8F, 0x51, 0x00, 1.0),
            accent_pressed: hex(0x7A, 0x45, 0x00, 1.0),
            on_accent: hex(0xFF, 0xFF, 0xFF, 1.0),
            error: hex(0xC4, 0x2B, 0x1C, 1.0),
            focus: hex(0x1B, 0x1B, 0x1B, 1.0),
            key_bg: hex(0xFF, 0xFF, 0xFF, 1.0),
            key_stroke: hex(0xE5, 0xE5, 0xE5, 1.0),
            key_bottom: ink(0.0, 0.16),
        }
    } else {
        Tokens {
            mica: hex(0x20, 0x20, 0x20, 1.0),
            card: hex(0x2B, 0x2B, 0x2B, 1.0),
            card_stroke: hex(0x1A, 0x1A, 0x1A, 1.0),
            divider: ink(1.0, 0.084),
            text: hex(0xFF, 0xFF, 0xFF, 1.0),
            text2: ink(1.0, 0.786),
            text3: ink(1.0, 0.544),
            text_disabled: ink(1.0, 0.363),
            control: ink(1.0, 0.061),
            control_hover: ink(1.0, 0.084),
            control_pressed: ink(1.0, 0.033),
            control_stroke: ink(1.0, 0.07),
            control_strong: ink(1.0, 0.544),
            control_alt: ink(1.0, 0.042),
            track: hex(0x26, 0x26, 0x26, 1.0),
            thumb: hex(0x4A, 0x4A, 0x4A, 1.0),
            accent: hex(0xFF, 0xC2, 0x4B, 1.0),
            accent_fill: hex(0xFF, 0xC2, 0x4B, 1.0),
            accent_hover: hex(0xFF, 0xCB, 0x66, 1.0),
            accent_pressed: hex(0xE9, 0xAE, 0x40, 1.0),
            on_accent: hex(0x1A, 0x1A, 0x1A, 1.0),
            error: hex(0xFF, 0x99, 0xA4, 1.0),
            focus: hex(0xFF, 0xFF, 0xFF, 1.0),
            key_bg: hex(0x3A, 0x3A, 0x3A, 1.0),
            key_stroke: ink(1.0, 0.08),
            key_bottom: ink(0.0, 0.45),
        }
    }
}

fn ink(channel: f32, a: f32) -> Color {
    Color {
        r: channel,
        g: channel,
        b: channel,
        a,
    }
}

fn sys(index: SYS_COLOR_INDEX) -> Color {
    let color = unsafe { GetSysColor(index) };
    Color {
        r: (color & 0xff) as f32 / 255.0,
        g: ((color >> 8) & 0xff) as f32 / 255.0,
        b: ((color >> 16) & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

fn hex(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_bytes(r, g, b, a)
}

fn cf(color: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

fn apply_chrome(hwnd: HWND) -> bool {
    let dark = !tray_light();
    let value = i32::from(dark);
    unsafe {
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as _,
            4,
        )
        .is_err()
        {
            let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(19), &value as *const _ as _, 4);
        }
        let backdrop = 2i32;
        let mica = if DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as _,
            4,
        )
        .is_ok()
        {
            true
        } else {
            let one = 1i32;
            DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(1029), &one as *const _ as _, 4).is_ok()
        };
        if mica {
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        mica
    }
}

fn tray_light() -> bool {
    crate::tray::apps_and_system_light().0
}

fn place_window(hwnd: HWND, first_run: bool) -> u32 {
    let monitor = unsafe {
        if first_run {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else {
            let mut cursor = POINT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cursor);
            MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST)
        }
    };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    let dpi = monitor_dpi(monitor).unwrap_or_else(|| current_dpi(hwnd));
    let (w, h) = window_size(dpi);
    let work = info.rcWork;
    let x = work.left + (work.right - work.left - w) / 2;
    let y = work.top + (work.bottom - work.top - h) / 2;
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER);
    }
    dpi
}

fn monitor_dpi(monitor: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<u32> {
    let mut x = 0u32;
    let mut y = 0u32;
    let status = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    if status.is_ok() && x > 0 {
        Some(x)
    } else {
        None
    }
}

fn window_size(dpi: u32) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: CLIENT_W as i32,
        bottom: CLIENT_H as i32,
    };
    let scale = dpi as f32 / 96.0;
    rect.right = (CLIENT_W * scale).round() as i32;
    rect.bottom = (CLIENT_H * scale).round() as i32;
    unsafe {
        let _ = AdjustWindowRectExForDpi(
            &mut rect,
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            false,
            WS_EX_CONTROLPARENT,
            dpi,
        );
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub fn on_dpi(state: &mut SetupState, dpi: u32, suggested: *const RECT) {
    state.dpi = dpi.max(96);
    unsafe {
        if let Some(rect) = suggested.as_ref() {
            let _ = SetWindowPos(
                state.hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER,
            );
        }
    }
    layout(state);
}

fn dip(x: f32, y: f32, w: f32, h: f32) -> Dip {
    Dip { x, y, w, h }
}

fn px(place: Dip, scale: f32) -> RECT {
    RECT {
        left: snap_i(place.x, scale),
        top: snap_i(place.y, scale),
        right: snap_i(place.x + place.w, scale),
        bottom: snap_i(place.y + place.h, scale),
    }
}

fn snap(dip: f32, scale: f32) -> f32 {
    (dip * scale).round()
}

fn snap_i(dip: f32, scale: f32) -> i32 {
    snap(dip, scale) as i32
}

fn d2(rect: RECT) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.left as f32,
        top: rect.top as f32,
        right: rect.right as f32,
        bottom: rect.bottom as f32,
    }
}

fn set_text(hwnd: HWND, text: &str) {
    let text = wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(text.as_ptr()));
    }
}

fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n as usize])
}

unsafe extern "system" fn setup_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let created = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, created.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == 0x0400 {
        // DM_GETDEFID is 1024, which is WM_USER.
        return LRESULT(i32::from(IDOK as u16) as isize | ((21323i32) << 16) as isize);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE | WM_KEYDOWN if msg == WM_CLOSE || wparam.0 as u16 == VK_ESCAPE.0 => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xffff) as u32;
            on_dpi(&mut *ptr, dpi, lparam.0 as *const RECT);
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xffff) as i32;
            let note = (wparam.0 >> 16) as u32;
            command(&mut *ptr, id, note);
            let pending = (*ptr).pending_done.take();
            let close = (*ptr).pending_close;
            (*ptr).pending_close = false;
            if let Some(result) = pending {
                let host = (*ptr).host;
                let on_done = (*ptr).on_done;
                on_done(host, result);
            } else if close {
                let _ = DestroyWindow(hwnd);
            } else {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            if !(*ptr).geometry.is_null() {
                let geometry = &*(*ptr).geometry;
                let light = (*ptr).light;
                let hc = (*ptr).high_contrast;
                paint(&mut *ptr, geometry, light, hc);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn paint_track(target: &ID2D1DCRenderTarget, tokens: &Tokens, scale: f32) {
    let place = px(dip(68.0, 164.0, 332.0, 36.0), scale);
    fill_round(target, &place, snap(8.0, scale), tokens.track);
    stroke_round(target, &place, snap(8.0, scale), 1.0, tokens.control_stroke);
}

fn paint_field(target: &ID2D1DCRenderTarget, tokens: &Tokens, scale: f32, valid: bool) {
    let place = px(dip(68.0, 204.0, 72.0, 32.0), scale);
    fill_round(target, &place, snap(4.0, scale), tokens.control_alt);
    let color = if valid { tokens.accent } else { tokens.error };
    let y = place.bottom as f32 - snap(2.0, scale);
    fill_rect(
        target,
        place.left as f32,
        y,
        place.right as f32,
        place.bottom as f32,
        color,
    );
}

fn fill_round(target: &ID2D1DCRenderTarget, place: &RECT, radius: f32, color: Color) {
    let rect = d2(*place);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    if let Ok(brush) = solid(target, color) {
        unsafe {
            target.FillRoundedRectangle(&rounded, &brush);
        }
    }
}

fn stroke_round(target: &ID2D1DCRenderTarget, place: &RECT, radius: f32, width: f32, color: Color) {
    let rect = d2(*place);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    if let Ok(brush) = solid(target, color) {
        unsafe {
            target.DrawRoundedRectangle(&rounded, &brush, width, None);
        }
    }
}

fn fill_rect(target: &ID2D1DCRenderTarget, x0: f32, y0: f32, x1: f32, y1: f32, color: Color) {
    if let Ok(brush) = solid(target, color) {
        unsafe {
            target.FillRectangle(
                &D2D_RECT_F {
                    left: x0,
                    top: y0,
                    right: x1,
                    bottom: y1,
                },
                &brush,
            );
        }
    }
}

fn paint_control(state: &mut SetupState, hwnd: HWND, id: i32) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.0.is_null() {
        return;
    }
    let mut client = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
    }
    let scale = state.dpi as f32 / 96.0;
    let tokens = tokens(state.light, state.high_contrast);
    let w = (client.right - client.left) as f32;
    let h = (client.bottom - client.top) as f32;
    unsafe {
        let _ = state.target.BindDC(hdc, &client);
        state.target.BeginDraw();
        state
            .target
            .SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        state
            .target
            .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    }
    let ground = if id == IDC_MODE_LABEL || id == IDOK {
        tokens.mica
    } else if is_segment(id) {
        tokens.track
    } else {
        tokens.card
    };
    fill_rect(&state.target, 0.0, 0.0, w, h, ground);
    match id {
        IDC_MODE_LABEL => {
            let _ = draw_text(
                &state.write,
                &state.target,
                "Default mode",
                0.0,
                0.0,
                w,
                h,
                14.0 * scale,
                true,
                tokens.text,
                1.0,
                false,
                false,
            );
        }
        IDC_TIMER | IDC_ALWAYS => paint_radio(state, hwnd, id, w, h, scale, &tokens),
        IDC_30 | IDC_60 | IDC_120 | IDC_CUSTOM => {
            paint_segment(state, hwnd, id, w, h, scale, &tokens)
        }
        IDC_CAPTION | IDC_MINUTES | IDC_HELPER => {
            let label = window_text(hwnd);
            let bad =
                id == IDC_HELPER && parse_minutes(&normalize_minutes(&state.custom_text)).is_none();
            let color = if bad {
                tokens.error
            } else if id == IDC_MINUTES {
                tokens.text
            } else {
                tokens.text2
            };
            let _ = draw_text(
                &state.write,
                &state.target,
                &label,
                0.0,
                0.0,
                w,
                h,
                12.0 * scale,
                false,
                color,
                1.0,
                false,
                false,
            );
        }
        IDC_HOTKEY => paint_hotkey(state, hwnd, w, h, scale, &tokens),
        IDC_STARTUP => paint_switch(state, hwnd, w, h, scale, &tokens),
        IDOK => paint_done(state, hwnd, w, h, scale, &tokens),
        _ => {}
    }
    if shows_focus(state.hwnd, hwnd)
        && id != IDC_HOTKEY
        && id != IDC_MODE_LABEL
        && id != IDC_CAPTION
        && id != IDC_HELPER
        && id != IDC_MINUTES
    {
        let inset = if is_segment(id) {
            snap(1.0, scale)
        } else {
            snap(2.0, scale)
        };
        let place = RECT {
            left: inset as i32,
            top: inset as i32,
            right: (w - inset) as i32,
            bottom: (h - inset) as i32,
        };
        stroke_round(
            &state.target,
            &place,
            snap(4.0, scale),
            snap(2.0, scale),
            tokens.focus,
        );
    }
    unsafe {
        let _ = state.target.EndDraw(None, None);
    }
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

fn is_segment(id: i32) -> bool {
    matches!(id, IDC_30 | IDC_60 | IDC_120 | IDC_CUSTOM)
}

fn shows_focus(owner: HWND, hwnd: HWND) -> bool {
    let focused = unsafe { GetFocus() } == hwnd;
    let hidden = unsafe { SendMessageW(owner, 0x0129, WPARAM(0), LPARAM(0)).0 & 1 != 0 };
    focused && !hidden
}

fn pressed(hwnd: HWND) -> bool {
    button_bits(hwnd) & 4 != 0
}

fn hot(hwnd: HWND) -> bool {
    button_bits(hwnd) & 0x200 != 0
}

fn button_bits(hwnd: HWND) -> isize {
    unsafe { SendMessageW(hwnd, 242, WPARAM(0), LPARAM(0)).0 }
}

fn paint_radio(
    state: &SetupState,
    hwnd: HWND,
    id: i32,
    w: f32,
    _h: f32,
    scale: f32,
    tokens: &Tokens,
) {
    let on = (id == IDC_TIMER && state.mode_timer) || (id == IDC_ALWAYS && !state.mode_timer);
    let label = window_text(hwnd);
    let dot = snap(if pressed(hwnd) && on { 8.0 } else { 10.0 }, scale);
    let d = snap(20.0, scale);
    let x = snap(16.0, scale);
    let y = snap(if id == IDC_ALWAYS { 16.0 } else { 14.0 }, scale);
    let place = RECT {
        left: x as i32,
        top: y as i32,
        right: (x + d) as i32,
        bottom: (y + d) as i32,
    };
    if on {
        fill_round(&state.target, &place, d * 0.5, tokens.accent);
        let inner = RECT {
            left: (x + (d - dot) * 0.5) as i32,
            top: (y + (d - dot) * 0.5) as i32,
            right: (x + (d + dot) * 0.5) as i32,
            bottom: (y + (d + dot) * 0.5) as i32,
        };
        fill_round(&state.target, &inner, dot * 0.5, tokens.on_accent);
    } else {
        fill_round(&state.target, &place, d * 0.5, tokens.control_alt);
        stroke_round(&state.target, &place, d * 0.5, 1.0, tokens.control_strong);
    }
    let tx = snap(44.0, scale);
    let _ = draw_text(
        &state.write,
        &state.target,
        &label,
        tx,
        snap(if id == IDC_ALWAYS { 8.0 } else { 14.0 }, scale),
        w - tx,
        snap(20.0, scale),
        14.0 * scale,
        false,
        tokens.text,
        1.0,
        false,
        false,
    );
    if id == IDC_ALWAYS {
        let _ = draw_text(
            &state.write,
            &state.target,
            "Stays on until you press the hotkey again.",
            tx,
            snap(28.0, scale),
            w - tx - snap(16.0, scale),
            snap(16.0, scale),
            12.0 * scale,
            false,
            tokens.text2,
            1.0,
            false,
            false,
        );
    }
}

fn paint_segment(
    state: &SetupState,
    hwnd: HWND,
    id: i32,
    w: f32,
    h: f32,
    scale: f32,
    tokens: &Tokens,
) {
    let selected = match id {
        IDC_30 => state.choice == DurationChoice::M30,
        IDC_60 => state.choice == DurationChoice::M60,
        IDC_120 => state.choice == DurationChoice::M120,
        _ => state.choice == DurationChoice::Custom,
    };
    let enabled = state.mode_timer;
    let fill = if !enabled {
        tokens.control
    } else if selected {
        tokens.thumb
    } else if pressed(hwnd) {
        tokens.control_pressed
    } else if hot(hwnd) {
        tokens.control_hover
    } else {
        tokens.track
    };
    let place = RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    fill_round(&state.target, &place, snap(6.0, scale), fill);
    let label = window_text(hwnd);
    let color = if enabled {
        tokens.text
    } else {
        tokens.text_disabled
    };
    let _ = draw_text(
        &state.write,
        &state.target,
        &label,
        0.0,
        0.0,
        w,
        h,
        14.0 * scale,
        selected && enabled,
        color,
        1.0,
        false,
        true,
    );
}

fn paint_hotkey(state: &SetupState, hwnd: HWND, w: f32, _h: f32, scale: f32, tokens: &Tokens) {
    let _ = draw_text(
        &state.write,
        &state.target,
        "Hotkey",
        snap(16.0, scale),
        snap(14.0, scale),
        snap(80.0, scale),
        snap(20.0, scale),
        14.0 * scale,
        false,
        tokens.text,
        1.0,
        false,
        false,
    );
    let label = window_text(hwnd);
    let parts: Vec<&str> = label.split('+').filter(|part| !part.is_empty()).collect();
    let plus = snap(12.0, scale);
    let gap = snap(4.0, scale);
    let cap_h = snap(24.0, scale);
    let y = snap(12.0, scale);
    let mut total = 0.0;
    let widths: Vec<f32> = parts
        .iter()
        .map(|part| snap(part.chars().count() as f32 * 7.2 + 16.0, scale))
        .collect();
    for (i, width) in widths.iter().enumerate() {
        total += width;
        if i + 1 != widths.len() {
            total += plus + gap * 2.0;
        }
    }
    let mut x = w - snap(16.0, scale) - total;
    for (i, part) in parts.iter().enumerate() {
        let width = widths[i];
        let place = RECT {
            left: x as i32,
            top: y as i32,
            right: (x + width) as i32,
            bottom: (y + cap_h) as i32,
        };
        fill_round(&state.target, &place, snap(4.0, scale), tokens.key_bg);
        stroke_round(
            &state.target,
            &place,
            snap(4.0, scale),
            1.0,
            tokens.key_stroke,
        );
        fill_rect(
            &state.target,
            x,
            y + cap_h - snap(2.0, scale),
            x + width,
            y + cap_h,
            tokens.key_bottom,
        );
        let _ = draw_text(
            &state.write,
            &state.target,
            part,
            x,
            y,
            width,
            cap_h,
            12.0 * scale,
            true,
            tokens.text,
            1.0,
            false,
            true,
        );
        x += width + gap;
        if i + 1 != parts.len() {
            let _ = draw_text(
                &state.write,
                &state.target,
                "+",
                x,
                y,
                plus,
                cap_h,
                12.0 * scale,
                false,
                tokens.text3,
                1.0,
                false,
                true,
            );
            x += plus + gap;
        }
    }
}

fn paint_switch(state: &SetupState, hwnd: HWND, w: f32, h: f32, scale: f32, tokens: &Tokens) {
    let _ = draw_text(
        &state.write,
        &state.target,
        "Start with Windows",
        snap(16.0, scale),
        snap(14.0, scale),
        w * 0.6,
        snap(20.0, scale),
        14.0 * scale,
        false,
        tokens.text,
        1.0,
        false,
        false,
    );
    let sw = snap(40.0, scale);
    let sh = snap(20.0, scale);
    let sx = w - snap(16.0, scale) - sw;
    let sy = (h - sh) * 0.5;
    let word = if state.startup { "On" } else { "Off" };
    let _ = draw_text(
        &state.write,
        &state.target,
        word,
        sx - snap(48.0, scale),
        sy,
        snap(36.0, scale),
        sh,
        14.0 * scale,
        false,
        tokens.text,
        1.0,
        false,
        false,
    );
    let track = RECT {
        left: sx as i32,
        top: sy as i32,
        right: (sx + sw) as i32,
        bottom: (sy + sh) as i32,
    };
    let knob = snap(if pressed(hwnd) { 14.0 } else { 12.0 }, scale);
    if state.startup {
        fill_round(&state.target, &track, sh * 0.5, tokens.accent);
        let kx = sx + snap(24.0, scale);
        let ky = sy + (sh - knob) * 0.5;
        let dot = RECT {
            left: kx as i32,
            top: ky as i32,
            right: (kx + knob) as i32,
            bottom: (ky + knob) as i32,
        };
        fill_round(&state.target, &dot, knob * 0.5, tokens.on_accent);
    } else {
        fill_round(&state.target, &track, sh * 0.5, tokens.control_alt);
        stroke_round(&state.target, &track, sh * 0.5, 1.0, tokens.control_strong);
        let kx = sx + snap(4.0, scale);
        let ky = sy + (sh - knob) * 0.5;
        let dot = RECT {
            left: kx as i32,
            top: ky as i32,
            right: (kx + knob) as i32,
            bottom: (ky + knob) as i32,
        };
        fill_round(&state.target, &dot, knob * 0.5, tokens.text2);
    }
    let _ = hwnd;
}

fn paint_done(state: &SetupState, hwnd: HWND, w: f32, h: f32, scale: f32, tokens: &Tokens) {
    let enabled = unsafe { IsWindowEnabled(hwnd).as_bool() };
    let fill = if !enabled {
        tokens.control
    } else if pressed(hwnd) {
        tokens.accent_pressed
    } else if hot(hwnd) {
        tokens.accent_hover
    } else {
        tokens.accent_fill
    };
    let place = RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    fill_round(&state.target, &place, snap(4.0, scale), fill);
    let color = if enabled {
        tokens.on_accent
    } else {
        tokens.text_disabled
    };
    let _ = draw_text(
        &state.write,
        &state.target,
        "Done",
        0.0,
        0.0,
        w,
        h,
        14.0 * scale,
        true,
        color,
        1.0,
        false,
        true,
    );
}

unsafe extern "system" fn child_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let id = _id as i32;
    if msg == WM_ERASEBKGND && id != IDC_EDIT {
        return LRESULT(1);
    }
    if msg == WM_PAINT && id != IDC_EDIT && _data != 0 {
        paint_control(&mut *(_data as *mut SetupState), hwnd, id);
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN && wparam.0 as u16 == VK_ESCAPE.0 {
        let parent = GetParent(hwnd).unwrap_or_default();
        if !parent.0.is_null() {
            let _ = DestroyWindow(parent);
        }
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN {
        let key = wparam.0 as u16;
        if key == VK_LEFT.0 || key == VK_RIGHT.0 || key == VK_UP.0 || key == VK_DOWN.0 {
            ARROW_NAV.store(true, Ordering::Relaxed);
        } else if key == VK_SPACE.0 {
            ARROW_NAV.store(false, Ordering::Relaxed);
        }
    } else if msg == WM_LBUTTONDOWN {
        ARROW_NAV.store(false, Ordering::Relaxed);
    } else if msg == WM_KILLFOCUS && GetWindowLongPtrW(hwnd, GWL_STYLE) != 0 {
        let parent = GetParent(hwnd).unwrap_or_default();
        let ptr = GetWindowLongPtrW(parent, GWLP_USERDATA) as *mut SetupState;
        if !ptr.is_null() && child((*ptr).hwnd, IDC_EDIT) == hwnd {
            let normalized = normalize_minutes(&window_text(hwnd));
            (*ptr).custom_text = normalized.clone();
            EDITING.store(true, Ordering::Relaxed);
            set_text(hwnd, &normalized);
            EDITING.store(false, Ordering::Relaxed);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

pub fn set_hotkey_label(hwnd: HWND, label: &str) {
    set_text(child(hwnd, IDC_HOTKEY), label);
}

pub fn repaint(hwnd: HWND) {
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
    }
}

pub fn current_dpi(hwnd: HWND) -> u32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            96
        } else {
            dpi
        }
    }
}

use windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE;
