use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetWindowLongPtrW, IsDialogMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetWindowLongPtrW, CREATESTRUCTW, GWLP_USERDATA, MSG, SM_CXSMICON,
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CLOSE,
    WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION,
    WM_HOTKEY, WM_NCCREATE, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::draw::{Frame, Renderer};
use crate::hotkey::{self, Hotkey};
use crate::overlay::{self, Overlay};
use crate::power;
use crate::scene::{self, label_text, play, retarget_progress, Geometry, Timeline, Values};
use crate::settings::{self, menu_status, tooltip, Mode, Settings};
use crate::setup::{self, FormResult, SetupState};
use crate::tray::{self, MenuModel, Tray, WM_TRAY};

static READY: AtomicBool = AtomicBool::new(false);
const TIMER_ANIM: usize = 1;
const TIMER_MINUTE: usize = 2;
const TIMER_EXPIRE: usize = 3;
const NIN_SELECT: u32 = 1024;
const NIN_KEYSELECT: u32 = 1025;
const WM_SHOW_SETUP: u32 = 0x8000 + 8;
const WARN_MS: u64 = 300_000;

struct Session {
    end: Instant,
    total_ms: u64,
    warned: bool,
}

struct Anim {
    origin: Values,
    timeline: Timeline,
    started: Instant,
    hide_at_end: bool,
    then_timer: bool,
    then_warn: bool,
}

struct App {
    settings: Settings,
    geometry: Geometry,
    hwnd: HWND,
    setup: Option<SetupState>,
    awake: bool,
    hotkey: Option<Hotkey>,
    session: Option<Session>,
    values: Values,
    anim: Option<Anim>,
    reduced: bool,
    high_contrast: bool,
    apps_light: bool,
    system_light: bool,
    overlay: Option<Overlay>,
    tray: Option<Tray>,
    renderer: Option<Renderer>,
    shut: bool,
    taskbar_created: u32,
}

pub fn run() -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let instance = module_instance().map_err(|err| err.to_string())?;
    if already_running() {
        for _ in 0..20 {
            let hwnd = unsafe { FindWindowW(w!("StimAwake"), PCWSTR::null()).unwrap_or_default() };
            if !hwnd.0.is_null() {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_SHOW_SETUP, WPARAM(0), LPARAM(0));
                }
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        return Ok(());
    }
    let _mutex = hold_mutex();
    let settings = settings::load();
    settings::self_heal_run();
    let geometry = scene::shipped()?;
    let (apps_light, system_light) = tray::apps_and_system_light();
    register_class(instance).map_err(|err| err.to_string())?;
    let mut app = App {
        values: geometry.hidden,
        geometry,
        settings,
        hwnd: HWND::default(),
        setup: None,
        awake: false,
        hotkey: None,
        session: None,
        anim: None,
        reduced: reduced_motion(),
        high_contrast: high_contrast(),
        apps_light,
        system_light,
        overlay: None,
        tray: None,
        renderer: None,
        shut: false,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
    };
    let ptr = &mut app as *mut App;
    if let Err(err) = app.finish_setup(instance, ptr) {
        let hwnd = app.hwnd;
        app.shutdown();
        if !hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        return Err(err);
    }
    READY.store(true, Ordering::Release);
    if !app.settings.setup_completed {
        app.open_setup(false);
        let hwnd = app
            .setup
            .as_ref()
            .map(|setup| setup.hwnd)
            .unwrap_or_default();
        if !hwnd.0.is_null() {
            setup::show(hwnd);
        }
    }
    let mut msg = MSG::default();
    loop {
        let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if status.0 == 0 || status.0 == -1 {
            break;
        }
        let setup = app
            .setup
            .as_ref()
            .map(|setup| setup.hwnd)
            .unwrap_or_default();
        if !setup.0.is_null() && unsafe { IsDialogMessageW(setup, &msg) }.as_bool() {
            continue;
        }
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let _ = _mutex;
    Ok(())
}

struct MutexHold(*mut core::ffi::c_void);

impl Drop for MutexHold {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn hold_mutex() -> MutexHold {
    let name = crate::text::wide("Local\\StimAwake");
    MutexHold(unsafe { CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr()) })
}

fn already_running() -> bool {
    let name = crate::text::wide("Local\\StimAwake");
    unsafe {
        let handle = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
        if handle.is_null() {
            return false;
        }
        let exists = GetLastError() == 183;
        CloseHandle(handle);
        exists
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        attrs: *mut core::ffi::c_void,
        initial: i32,
        name: *const u16,
    ) -> *mut core::ffi::c_void;
    fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    fn GetLastError() -> u32;
}

impl App {
    fn finish_setup(&mut self, instance: HINSTANCE, ptr: *mut App) -> Result<(), String> {
        tray::allow_dark_menus();
        self.renderer = Some(Renderer::new().map_err(|err| err.to_string())?);
        self.hwnd = create_message_window(instance, ptr).map_err(|err| err.to_string())?;
        self.hotkey = hotkey::register(self.hwnd, Hotkey::default());
        let tip = self.tip();
        self.tray = Some(
            Tray::add(
                self.hwnd,
                false,
                self.system_light,
                &tip,
                icon_px(self.hwnd),
            )
            .map_err(|err| err.to_string())?,
        );
        self.overlay = Some(Overlay::create(instance).map_err(|err| err.to_string())?);
        power::set_awake(false);
        Ok(())
    }

    fn open_setup(&mut self, focus_custom: bool) {
        if self.setup.is_some() {
            return;
        }
        let instance = module_instance().unwrap_or_default();
        let startup = if self.settings.setup_completed {
            settings::run_enabled()
        } else {
            true
        };
        let px = icon_px(self.hwnd);
        let small = tray::icon(true, self.system_light, px).unwrap_or_default();
        let big = tray::icon(true, self.system_light, 32).unwrap_or_default();
        let copied = self.settings;
        let first = !copied.setup_completed;
        let host = self as *mut App as *mut ();
        let Ok(mut state) = setup::build(
            instance,
            &copied,
            first,
            startup,
            focus_custom,
            host,
            on_done,
            small,
            big,
        ) else {
            return;
        };
        state.light = self.apps_light;
        state.high_contrast = self.high_contrast;
        state.geometry = std::ptr::addr_of!(self.geometry);
        let hwnd = state.hwnd;
        self.setup = Some(state);
        let label = self
            .hotkey
            .map(|hotkey| hotkey.label())
            .unwrap_or_else(|| "Ctrl+Shift+Space".to_string());
        if let Some(setup) = self.setup.as_mut() {
            setup::attach(setup);
            setup::set_hotkey_label(setup.hwnd, &label);
        }
        let _ = hwnd;
    }

    fn show_existing_setup(&mut self, focus_custom: bool) {
        if self.setup.is_none() {
            self.open_setup(focus_custom);
        }
        let hwnd = self
            .setup
            .as_ref()
            .map(|setup| setup.hwnd)
            .unwrap_or_default();
        if !hwnd.0.is_null() {
            setup::show(hwnd);
        }
    }

    fn toggle(&mut self) {
        if self.awake {
            self.turn(false);
        } else {
            self.turn(true);
        }
    }

    fn turn(&mut self, on: bool) {
        if self.awake == on && self.anim.is_none() {
            return;
        }
        self.awake = on;
        power::set_awake(on);
        self.kill(TIMER_EXPIRE);
        self.kill(TIMER_MINUTE);
        if on {
            self.session = match self.settings.mode {
                Mode::Timer => {
                    let total = u64::from(self.settings.timer_minutes) * 60_000;
                    Some(Session {
                        end: Instant::now() + Duration::from_millis(total),
                        total_ms: total,
                        warned: false,
                    })
                }
                Mode::Always => None,
            };
            self.arm_session();
            self.play_on();
        } else {
            self.session = None;
            self.play_off();
        }
        self.refresh_tray();
    }

    fn play_on(&mut self) {
        let origin = self.sample();
        let warn = self.remaining_ms().is_some_and(|ms| ms <= WARN_MS);
        if self.reduced {
            let mut values = self.geometry.idle;
            if let Some(fraction) = self.fraction() {
                values.progress = fraction;
                values.progress_alpha = 1.0;
            }
            if warn {
                values = scene::snap_tracks(
                    &values,
                    &self.geometry.timelines.warn,
                    self.fraction().unwrap_or(1.0),
                );
                if let Some(session) = self.session.as_mut() {
                    session.warned = true;
                }
            }
            values.pill_opacity = 0.0;
            self.start_anim(values, scene::reduced_on(), false, false, false);
        } else {
            self.start_anim(
                origin,
                self.geometry.timelines.on.clone(),
                false,
                self.session.is_some(),
                warn,
            );
        }
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.show();
        }
        self.redraw();
    }

    fn play_off(&mut self) {
        let origin = self.sample();
        if self.reduced {
            self.start_anim(origin, scene::reduced_off(), true, false, false);
        } else {
            self.start_anim(
                origin,
                self.geometry.timelines.off.clone(),
                true,
                false,
                false,
            );
        }
        self.redraw();
    }

    fn start_anim(
        &mut self,
        origin: Values,
        timeline: Timeline,
        hide_at_end: bool,
        then_timer: bool,
        then_warn: bool,
    ) {
        self.values = origin;
        self.anim = Some(Anim {
            origin,
            timeline,
            started: Instant::now(),
            hide_at_end,
            then_timer,
            then_warn,
        });
        self.arm(TIMER_ANIM, 16);
    }

    fn on_anim(&mut self) {
        let Some(anim) = self.anim.as_ref() else {
            self.kill(TIMER_ANIM);
            return;
        };
        let elapsed = anim.started.elapsed().as_secs_f32() * 1000.0;
        let duration = anim.timeline.duration_ms;
        let remaining = self.fraction().unwrap_or(1.0);
        if elapsed >= duration {
            let hide = anim.hide_at_end;
            let then_timer = anim.then_timer;
            let then_warn = anim.then_warn;
            self.values = play(&anim.origin, &anim.timeline, duration, remaining);
            self.anim = None;
            self.kill(TIMER_ANIM);
            if hide {
                self.values = self.geometry.hidden;
                if let Some(overlay) = self.overlay.as_mut() {
                    overlay.hide();
                }
            } else if then_timer {
                let fraction = self.fraction().unwrap_or(1.0);
                let timeline = retarget_progress(&self.geometry.timelines.timer_start, fraction);
                self.start_anim(self.values, timeline, false, false, then_warn);
            } else if then_warn {
                if let Some(session) = self.session.as_mut() {
                    session.warned = true;
                }
                let timeline = self.geometry.timelines.warn.clone();
                self.start_anim(self.values, timeline, false, false, false);
            }
        } else if let Some(anim) = self.anim.as_ref() {
            self.values = play(&anim.origin, &anim.timeline, elapsed, remaining);
        }
        self.redraw();
    }

    fn on_minute(&mut self) {
        let Some(ms) = self.remaining_ms() else {
            self.kill(TIMER_MINUTE);
            return;
        };
        if ms == 0 {
            self.turn(false);
            return;
        }
        let fraction = self.fraction().unwrap_or(0.0);
        if self.anim.is_none() {
            self.values.progress = fraction;
        }
        let warn = ms <= WARN_MS;
        let already = self.session.as_ref().is_some_and(|session| session.warned);
        if warn && !already && self.anim.is_none() {
            if let Some(session) = self.session.as_mut() {
                session.warned = true;
            }
            if self.reduced {
                self.values =
                    scene::snap_tracks(&self.values, &self.geometry.timelines.warn, fraction);
            } else {
                let timeline = self.geometry.timelines.warn.clone();
                self.start_anim(self.values, timeline, false, false, false);
            }
        }
        self.redraw();
        self.refresh_tray();
        self.arm(
            TIMER_MINUTE,
            settings::ms_until_next_mark(ms).min(u64::from(u32::MAX)) as u32,
        );
    }

    fn on_expire(&mut self) {
        match self.remaining_ms() {
            Some(ms) if ms > 30 => self.arm(TIMER_EXPIRE, ms.min(u64::from(u32::MAX)) as u32),
            Some(_) | None => {
                if self.awake && self.session.is_some() {
                    self.turn(false);
                } else {
                    self.kill(TIMER_EXPIRE);
                }
            }
        }
    }

    fn arm_session(&mut self) {
        if let Some(ms) = self.remaining_ms() {
            self.arm(TIMER_EXPIRE, ms.min(u64::from(u32::MAX)) as u32);
            self.arm(
                TIMER_MINUTE,
                settings::ms_until_next_mark(ms).min(u64::from(u32::MAX)) as u32,
            );
        }
    }

    fn sample(&self) -> Values {
        if let Some(anim) = &self.anim {
            let elapsed = anim.started.elapsed().as_secs_f32() * 1000.0;
            play(
                &anim.origin,
                &anim.timeline,
                elapsed,
                self.fraction().unwrap_or(1.0),
            )
        } else {
            self.values
        }
    }

    fn remaining_ms(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        Some(
            session
                .end
                .saturating_duration_since(Instant::now())
                .as_millis() as u64,
        )
    }

    fn fraction(&self) -> Option<f32> {
        let session = self.session.as_ref()?;
        let left = self.remaining_ms()? as f32;
        let total = session.total_ms.max(1) as f32;
        Some((left / total).clamp(0.0, 1.0))
    }

    fn redraw(&mut self) {
        let visible = self
            .overlay
            .as_ref()
            .is_some_and(|overlay| overlay.is_visible())
            || self.anim.is_some();
        if !visible {
            return;
        }
        let monitor = overlay::primary();
        let place = overlay::place_on(&monitor, &self.geometry);
        let hwnd = match self.overlay.as_ref() {
            Some(overlay) => overlay.hwnd(),
            None => return,
        };
        let label = label_text(
            &self.geometry.label.formats,
            self.session.is_some(),
            self.remaining_ms().unwrap_or(0),
        );
        let frame = Frame {
            values: self.values,
            light: self.apps_light,
            high_contrast: self.high_contrast,
            hc_window: sys_color(COLOR_WINDOW),
            hc_text: sys_color(COLOR_WINDOWTEXT),
            hc_gray: sys_color(COLOR_GRAYTEXT),
            hc_highlight: sys_color(COLOR_HIGHLIGHT),
            label,
            dpi: monitor.dpi,
            origin_x: place.x,
            origin_y: place.y,
            px_w: place.w,
            px_h: place.h,
        };
        let geometry = std::ptr::from_ref(&self.geometry);
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let _ = renderer.paint(hwnd, unsafe { &*geometry }, &frame);
    }

    fn refresh_tray(&mut self) {
        let tip = self.tip();
        let px = icon_px(self.hwnd);
        let on = self.awake;
        let light = self.system_light;
        if let Some(tray) = self.tray.as_mut() {
            let _ = tray.update(on, light, &tip, px);
        }
    }

    fn tip(&self) -> String {
        tooltip(self.awake, self.remaining_ms().filter(|_| self.awake))
    }

    fn on_display(&mut self) {
        let (apps, system) = tray::apps_and_system_light();
        let reduced = reduced_motion();
        let contrast = high_contrast();
        let theme_changed = apps != self.apps_light
            || system != self.system_light
            || contrast != self.high_contrast;
        self.apps_light = apps;
        self.system_light = system;
        self.reduced = reduced;
        self.high_contrast = contrast;
        if theme_changed {
            tray::flush_menu_themes();
            self.refresh_tray();
        }
        if let Some(setup) = self.setup.as_mut() {
            setup.light = self.apps_light;
            setup.high_contrast = self.high_contrast;
            setup::repaint(setup.hwnd);
        }
        if let Some(overlay) = self.overlay.as_ref() {
            overlay.raise();
        }
        if self.awake || self.anim.is_some() {
            self.redraw();
        }
    }

    fn menu(&mut self) {
        let status = menu_status(self.awake, self.remaining_ms().filter(|_| self.awake));
        let toggle = if self.awake { "Turn off" } else { "Turn on" };
        let hotkey = self
            .hotkey
            .map(|hotkey| hotkey.label())
            .unwrap_or_else(|| "unavailable".to_string());
        let custom = settings::custom_menu_label(&self.settings);
        let startup = settings::run_enabled();
        let model = MenuModel {
            status: &status,
            toggle,
            hotkey: &hotkey,
            mode: self.settings.mode,
            minutes: self.settings.timer_minutes,
            custom_label: &custom,
            startup,
            setup_open: self.setup.is_some(),
        };
        let hwnd = self.hwnd;
        tray::popup(hwnd, &model);
    }

    fn on_menu(&mut self, id: usize) {
        match id as u32 {
            tray::CMD_TOGGLE => self.toggle(),
            tray::CMD_30 | tray::CMD_60 | tray::CMD_120 => {
                let minutes = match id as u32 {
                    tray::CMD_30 => 30,
                    tray::CMD_60 => 60,
                    _ => 120,
                };
                self.settings.mode = Mode::Timer;
                self.settings.timer_minutes = minutes;
                let _ = settings::save(&self.settings);
            }
            tray::CMD_CUSTOM => self.show_existing_setup(true),
            tray::CMD_ALWAYS => {
                self.settings.mode = Mode::Always;
                let _ = settings::save(&self.settings);
            }
            tray::CMD_STARTUP => {
                let next = !settings::run_enabled();
                let _ = settings::set_run(next);
            }
            tray::CMD_SETTINGS => self.show_existing_setup(false),
            tray::CMD_QUIT => unsafe {
                let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            _ => {}
        }
    }

    fn arm(&self, id: usize, ms: u32) {
        let ms = ms.max(1);
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetTimer(self.hwnd, id, ms, None);
        }
    }

    fn kill(&self, id: usize) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(self.hwnd, id);
        }
    }

    fn shutdown(&mut self) {
        if self.shut {
            return;
        }
        self.shut = true;
        power::set_awake(false);
        self.kill(TIMER_ANIM);
        self.kill(TIMER_MINUTE);
        self.kill(TIMER_EXPIRE);
        if !self.hwnd.0.is_null() {
            hotkey::unregister(self.hwnd);
        }
        if let Some(tray) = self.tray.as_mut() {
            tray.remove();
        }
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.destroy();
        }
        if let Some(setup) = self.setup.as_ref() {
            unsafe {
                let _ = DestroyWindow(setup.hwnd);
            }
        }
    }
}

unsafe fn on_done(host: *mut (), result: FormResult) {
    let hwnd = {
        let app = &mut *(host as *mut App);
        app.settings = result.settings;
        let _ = settings::save(&app.settings);
        let _ = settings::set_run(result.startup);
        app.setup
            .as_ref()
            .map(|setup| setup.hwnd)
            .unwrap_or_default()
    };
    if !hwnd.0.is_null() {
        let _ = DestroyWindow(hwnd);
    }
    let app = &mut *(host as *mut App);
    app.setup = None;
}

fn icon_px(hwnd: HWND) -> i32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) };
    if px > 0 {
        px
    } else {
        16
    }
}

fn sys_color(index: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> crate::scene::Color {
    let color = unsafe { GetSysColor(index) };
    crate::scene::Color {
        r: (color & 0xff) as f32 / 255.0,
        g: ((color >> 8) & 0xff) as f32 / 255.0,
        b: ((color >> 16) & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

fn reduced_motion() -> bool {
    let mut enabled = BOOL(1);
    let ok = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && enabled.0 == 0
}

fn high_contrast() -> bool {
    #[repr(C)]
    struct HighContrast {
        cb_size: u32,
        flags: u32,
        scheme: *mut u16,
    }
    let mut info = HighContrast {
        cb_size: std::mem::size_of::<HighContrast>() as u32,
        flags: 0,
        scheme: std::ptr::null_mut(),
    };
    let ok = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cb_size,
            Some(&mut info as *mut HighContrast as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && (info.flags & 1) != 0
}

fn module_instance() -> windows::core::Result<HINSTANCE> {
    let module = unsafe { GetModuleHandleW(None)? };
    Ok(HINSTANCE(module.0))
}

fn register_class(instance: HINSTANCE) -> windows::core::Result<()> {
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(msg_proc),
        hInstance: instance,
        lpszClassName: w!("StimAwake"),
        ..Default::default()
    };
    if unsafe { RegisterClassExW(&class) } == 0 {
        let err = windows::core::Error::from_win32();
        if WIN32_ERROR::from_error(&err) != Some(ERROR_CLASS_ALREADY_EXISTS) {
            return Err(err);
        }
    }
    Ok(())
}

fn create_message_window(instance: HINSTANCE, app: *mut App) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("StimAwake"),
            w!("Stim"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            Some(app.cast()),
        )
    }
}

unsafe extern "system" fn msg_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if !READY.load(Ordering::Acquire) || ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let taskbar = (*ptr).taskbar_created;
    match msg {
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            (*ptr).shutdown();
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_ENDSESSION => {
            (*ptr).shutdown();
            LRESULT(0)
        }
        WM_TRAY => {
            let event = (lparam.0 & 0xffff) as u32;
            if event == WM_CONTEXTMENU {
                (*ptr).menu();
            } else if event == NIN_SELECT || event == NIN_KEYSELECT {
                (*ptr).toggle();
            }
            LRESULT(0)
        }
        WM_SHOW_SETUP => {
            (*ptr).show_existing_setup(false);
            let hwnd = (*ptr)
                .setup
                .as_ref()
                .map(|setup| setup.hwnd)
                .unwrap_or_default();
            if !hwnd.0.is_null() {
                setup::show(hwnd);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            (*ptr).toggle();
            LRESULT(0)
        }
        WM_COMMAND => {
            (*ptr).on_menu(wparam.0 & 0xffff);
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_ANIM => (*ptr).on_anim(),
                TIMER_MINUTE => (*ptr).on_minute(),
                TIMER_EXPIRE => (*ptr).on_expire(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SYSCOLORCHANGE => {
            (*ptr).on_display();
            LRESULT(0)
        }
        other if other == taskbar => {
            let tip = (*ptr).tip();
            let on = (*ptr).awake;
            let light = (*ptr).system_light;
            let px = icon_px(hwnd);
            (*ptr).tray = Tray::add(hwnd, on, light, &tip, px).ok();
            if let Some(overlay) = (*ptr).overlay.as_ref() {
                overlay.raise();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
