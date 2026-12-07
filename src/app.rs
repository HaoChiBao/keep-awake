use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::BOOL;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, FILETIME, HINSTANCE, HWND, LPARAM, LRESULT, SYSTEMTIME,
    WIN32_ERROR, WPARAM,
};
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW,
    COLOR_WINDOWTEXT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, SetWaitableTimer, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetForegroundWindow, GetMessageW, GetWindowLongPtrW, IsDialogMessageW, IsWindow, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    SetWindowLongPtrW, CREATESTRUCTW, GWLP_USERDATA, MSG, SM_CXSMICON, SPI_GETCLIENTAREAANIMATION,
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_NCCREATE,
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};

use crate::draw::{Frame, Renderer};
use crate::hit::{self, Event as HitEvent};
use crate::hotkey::{self, Hotkey};
use crate::overlay::{self, Overlay};
use crate::panel::{self, Control, Panel};
use crate::power;
use crate::scene::{
    self, play, retarget_progress, Endpoint, Geometry, Timeline, Track, ValueId, Values,
};
use crate::settings::{self, menu_status, tooltip, Mode, Settings};
use crate::setup::{self, FormResult, SetupState};
use crate::tray::{self, MenuModel, Tray, WM_TRAY};

static READY: AtomicBool = AtomicBool::new(false);
const TIMER_ANIM: usize = 1;
const WM_ANIM_FRAME: u32 = 0x8000 + 9;
const TIMER_MINUTE: usize = 2;
const TIMER_EXPIRE: usize = 3;
const TIMER_DWELL: usize = 4;
const WM_WTSSESSION_CHANGE: u32 = 0x2B1;
const WTS_SESSION_LOCK: usize = 7;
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
    started_ms: f64,
    hide_at_end: bool,
    then_timer: bool,
    then_warn: bool,
}

struct PanelAnim {
    origin: Panel,
    timeline: panel::Timeline,
    started_ms: f64,
}

pub(crate) struct App {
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
    pub(crate) hit: hit::Model,
    panel: Panel,
    panel_anim: Option<PanelAnim>,
    focus: Control,
    focus_visible: bool,
    keys_seen: bool,
    prev_focus: HWND,
    tray: Option<Tray>,
    renderer: Option<Renderer>,
    shut: bool,
    taskbar_created: u32,
    qpc_freq: i64,
    pace_stop: Arc<AtomicBool>,
    pace_pending: Arc<AtomicBool>,
    pace_thread: Option<JoinHandle<()>>,
}

pub fn run() -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let instance = module_instance().map_err(|err| err.to_string())?;
    let Some(_mutex) = try_primary() else {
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
    };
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
        hit: hit::Model::empty(),
        panel: Panel::default(),
        panel_anim: None,
        focus: Control::M15,
        focus_visible: false,
        keys_seen: false,
        prev_focus: HWND::default(),
        tray: None,
        renderer: None,
        shut: false,
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        qpc_freq: qpc_frequency(),
        pace_stop: Arc::new(AtomicBool::new(true)),
        pace_pending: Arc::new(AtomicBool::new(false)),
        pace_thread: None,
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
        app.open_setup();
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

fn try_primary() -> Option<MutexHold> {
    let name = crate::text::wide("Local\\StimAwake");
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 1, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == 183 {
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }
    Some(MutexHold(handle))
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
        let overlay = Overlay::create(instance).map_err(|err| err.to_string())?;
        let owner = overlay.hwnd();
        let hit = hit::Model::create(instance, owner, ptr).map_err(|err| err.to_string())?;
        self.hit.hwnd = hit;
        self.overlay = Some(overlay);
        unsafe {
            let _ = WTSRegisterSessionNotification(self.hwnd, NOTIFY_FOR_THIS_SESSION);
        }
        power::set_awake(false);
        Ok(())
    }

    fn open_setup(&mut self) {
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
        let Ok(mut state) =
            setup::build(instance, &copied, first, startup, host, on_done, small, big)
        else {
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

    fn show_existing_setup(&mut self) {
        if self.setup.is_none() {
            self.open_setup();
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
            self.start_anim(
                values,
                scene::from_current(scene::reduced_on()),
                false,
                false,
                false,
            );
        } else {
            self.start_anim(
                origin,
                scene::from_current(self.geometry.timelines.on.clone()),
                false,
                self.session.is_some(),
                warn,
            );
        }
        self.panel.reveal = 1.0;
        self.panel.label = 1.0;
        self.panel.pill_label = 1.0;
        self.panel.open_w = 0.0;
        self.panel.open_h = 0.0;
        self.panel.surface = 0.0;
        self.panel.content = 0.0;
        self.panel.ghost = 0.0;
        self.hit.aim(1);
        self.hit.sync_motion(1.0, warn);
        self.hit.set_shape(hit::Shape::Pill);
        if let Some(overlay) = self.overlay.as_mut() {
            overlay.show();
        }
        self.arm(TIMER_DWELL, 1600);
        self.hit.resync();
        self.redraw();
    }

    fn play_off(&mut self) {
        self.kill(TIMER_DWELL);
        self.hit.set_shape(hit::Shape::Hidden);
        if self.panel.open() {
            self.begin_collapse(true);
        } else {
            self.restore_focus();
        }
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
            started_ms: qpc_ms(self.qpc_freq),
            hide_at_end,
            then_timer,
            then_warn,
        });
        self.kill(TIMER_ANIM);
        self.pace();
    }

    fn on_anim(&mut self) {
        let daybreak = self.step_daybreak();
        let panel_live = self.step_panel();
        self.redraw();
        if !daybreak && !panel_live {
            self.kill(TIMER_ANIM);
            self.pace_halt();
        }
    }

    fn step_daybreak(&mut self) -> bool {
        let Some(anim) = self.anim.as_ref() else {
            return false;
        };
        let elapsed = (qpc_ms(self.qpc_freq) - anim.started_ms) as f32;
        let duration = anim.timeline.duration_ms;
        let remaining = self.fraction().unwrap_or(1.0);
        if elapsed >= duration {
            let hide = anim.hide_at_end;
            let then_timer = anim.then_timer;
            let then_warn = anim.then_warn;
            self.values = play(&anim.origin, &anim.timeline, duration, remaining);
            self.anim = None;
            if hide {
                self.values = self.geometry.hidden;
                self.panel = Panel::default();
                self.panel_anim = None;
                self.hit.set_shape(hit::Shape::Hidden);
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
            self.anim.is_some()
        } else if let Some(anim) = self.anim.as_ref() {
            self.values = play(&anim.origin, &anim.timeline, elapsed, remaining);
            true
        } else {
            false
        }
    }

    fn step_panel(&mut self) -> bool {
        let Some(anim) = self.panel_anim.as_ref() else {
            return false;
        };
        let elapsed = (qpc_ms(self.qpc_freq) - anim.started_ms) as f32;
        let duration = anim.timeline.duration;
        let origin = anim.origin;
        let tracks = anim.timeline.tracks.clone();
        if elapsed >= duration {
            self.panel = panel::sample(&origin, &tracks, duration);
            self.panel_anim = None;
            if self.panel.open_w > 0.98 {
                self.panel.ghost = 0.0;
            }
            self.sync_hit_shape();
            false
        } else {
            self.panel = panel::sample(&origin, &tracks, elapsed);
            true
        }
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
                self.panel.reveal = 1.0;
                self.panel.label = 1.0;
            } else {
                let timeline = self.geometry.timelines.warn.clone();
                self.start_anim(self.values, timeline, false, false, false);
                self.start_panel(panel::reveal_in(&self.panel, false));
            }
            self.hit.sync_motion(1.0, true);
            self.hit.aim(1);
            if self.hit.shape() == hit::Shape::Rest {
                self.hit.set_shape(hit::Shape::Pill);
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
            let elapsed = (qpc_ms(self.qpc_freq) - anim.started_ms) as f32;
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
        let mut monitor = overlay::primary();
        if let Some(overlay) = self.overlay.as_ref() {
            let dpi = unsafe { GetDpiForWindow(overlay.hwnd()) };
            if dpi >= 96 {
                monitor.dpi = dpi as f32;
            }
        }
        let place = overlay::place_on(&monitor, &self.geometry);
        let hwnd = match self.overlay.as_ref() {
            Some(overlay) => overlay.hwnd(),
            None => return,
        };
        let until = self.awake && self.session.is_none();
        let remaining = self.remaining_ms().unwrap_or(0);
        let primary = if until {
            "∞".to_string()
        } else {
            panel::primary_label(false, remaining)
        };
        let secondary = if until {
            "Until off".to_string()
        } else {
            format!("left · ends {}", clock_after(remaining))
        };
        let label = if self.awake {
            Some(primary.clone())
        } else {
            None
        };
        let text_dip = self
            .renderer
            .as_ref()
            .map(|renderer| {
                renderer.text_dip(
                    label.as_deref().unwrap_or("0m"),
                    panel::label_size(label.as_deref().unwrap_or("0m")),
                    600,
                    monitor.dpi,
                )
            })
            .unwrap_or(24.0);
        let pill_w = panel::pill_width(text_dip);
        self.hit.place(place.x, place.y, monitor.dpi / 96.0, pill_w);
        self.hit
            .sync_motion(self.panel.reveal.max(self.values.expand), self.warned());
        let frame = Frame {
            values: self.values,
            light: self.apps_light,
            high_contrast: self.high_contrast,
            hc_window: sys_color(COLOR_WINDOW),
            hc_text: sys_color(COLOR_WINDOWTEXT),
            hc_gray: sys_color(COLOR_GRAYTEXT),
            hc_highlight: sys_color(COLOR_HIGHLIGHT),
            hc_highlight_text: sys_color(COLOR_HIGHLIGHTTEXT),
            label,
            panel: self.panel,
            text_dip,
            primary,
            secondary,
            warn_text: !until && self.session.is_some() && remaining <= WARN_MS,
            selected: self.selected_control(),
            hot: self.hit.hot(),
            pressed: self.hit.pressed(),
            focus: self.focus,
            focus_visible: self.focus_visible,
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
        self.collapse_now();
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
        self.hit.raise();
        self.hit.resync();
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
        let startup = settings::run_enabled();
        let model = MenuModel {
            status: &status,
            toggle,
            hotkey: &hotkey,
            mode: self.settings.mode,
            minutes: self.settings.timer_minutes,
            startup,
            setup_open: self.setup.is_some(),
        };
        let hwnd = self.hwnd;
        tray::popup(hwnd, &model);
    }

    fn on_menu(&mut self, id: usize) {
        match id as u32 {
            tray::CMD_TOGGLE => self.toggle(),
            tray::CMD_15 | tray::CMD_30 | tray::CMD_60 => {
                let minutes = match id as u32 {
                    tray::CMD_15 => 15,
                    tray::CMD_30 => 30,
                    _ => 60,
                };
                self.set_default(Mode::Timer, minutes);
            }
            tray::CMD_UNTIL => self.set_default(Mode::Always, self.settings.timer_minutes),
            tray::CMD_STARTUP => {
                let next = !settings::run_enabled();
                let _ = settings::set_run(next);
            }
            tray::CMD_SETTINGS => self.show_existing_setup(),
            tray::CMD_QUIT => unsafe {
                let _ = PostMessageW(self.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            _ => {}
        }
    }

    fn pace(&mut self) {
        if self.pace_thread.is_some() {
            return;
        }
        self.pace_stop.store(false, Ordering::Release);
        let stop = Arc::clone(&self.pace_stop);
        let pending = Arc::clone(&self.pace_pending);
        let hwnd = self.hwnd.0 as isize;
        self.pace_thread = Some(std::thread::spawn(move || pace_loop(hwnd, stop, pending)));
    }

    fn pace_halt(&mut self) {
        self.pace_stop.store(true, Ordering::Release);
        if let Some(thread) = self.pace_thread.take() {
            let _ = thread.join();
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
        self.pace_halt();
        self.kill(TIMER_ANIM);
        self.kill(TIMER_MINUTE);
        self.kill(TIMER_EXPIRE);
        self.kill(TIMER_DWELL);
        self.hit.destroy();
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

    fn set_default(&mut self, mode: Mode, minutes: u32) {
        self.settings.mode = mode;
        if mode == Mode::Timer {
            self.settings.timer_minutes = minutes;
        }
        let _ = settings::save(&self.settings);
        self.refresh_tray();
    }

    fn apply_mode(&mut self, mode: Mode, minutes: u32) {
        if !self.awake {
            return;
        }
        self.kill(TIMER_EXPIRE);
        self.kill(TIMER_MINUTE);
        let warned = self.warned();
        if mode == Mode::Timer {
            let total = u64::from(minutes) * 60_000;
            self.session = Some(Session {
                end: Instant::now() + Duration::from_millis(total),
                total_ms: total,
                warned: false,
            });
            self.arm_session();
            let mut timeline = retarget_progress(&self.geometry.timelines.timer_start, 1.0);
            if warned {
                timeline = with_unwarn(timeline);
            }
            self.start_anim(self.sample(), timeline, false, false, false);
        } else {
            self.session = None;
            let mut timeline = self.geometry.timelines.timer_cancel.clone();
            if warned {
                timeline = with_unwarn(timeline);
            }
            self.start_anim(self.sample(), timeline, false, false, false);
        }
        self.refresh_tray();
    }

    fn start_panel(&mut self, timeline: panel::Timeline) {
        if let Some(anim) = self.panel_anim.as_mut() {
            let fresh = qpc_ms(self.qpc_freq) - anim.started_ms < 20.0;
            let tint_only = timeline.tracks.iter().all(|track| {
                matches!(track.slot, panel::Slot::Hover | panel::Slot::Press)
            });
            let shaping = anim.timeline.tracks.iter().any(|track| {
                matches!(
                    track.slot,
                    panel::Slot::Reveal | panel::Slot::OpenW | panel::Slot::OpenH
                )
            });
            if fresh && tint_only && shaping && !timeline.tracks.is_empty() {
                anim.timeline.duration = anim.timeline.duration.max(timeline.duration);
                anim.timeline.tracks.extend(timeline.tracks);
                return;
            }
        }
        self.panel_anim = Some(PanelAnim {
            origin: self.panel,
            timeline,
            started_ms: qpc_ms(self.qpc_freq),
        });
        self.kill(TIMER_ANIM);
        self.pace();
    }

    fn on_dwell(&mut self) {
        self.kill(TIMER_DWELL);
        if self.panel.open() || self.hit.shape() == hit::Shape::Panel {
            return;
        }
        if !self.hit.cursor_in_pill() && !self.warned() {
            self.start_panel(panel::reveal_out(&self.panel, self.reduced));
        }
    }

    fn warned(&self) -> bool {
        self.session.as_ref().is_some_and(|session| session.warned)
            || self.remaining_ms().is_some_and(|ms| ms <= WARN_MS)
    }

    fn selected_control(&self) -> Control {
        if !self.awake {
            return Control::None;
        }
        match &self.session {
            None => Control::Inf,
            Some(session) => match session.total_ms / 60_000 {
                15 => Control::M15,
                30 => Control::M30,
                60 => Control::M60,
                _ => Control::None,
            },
        }
    }

    fn begin_expand(&mut self) {
        self.kill(TIMER_DWELL);
        self.prev_focus = unsafe { GetForegroundWindow() };
        if self.reduced {
            self.panel.reveal = 1.0;
        }
        self.start_panel(panel::expand(&self.panel, self.reduced));
        self.hit.set_shape(hit::Shape::Panel);
        let selected = self.selected_control();
        self.focus = if selected == Control::None {
            Control::M15
        } else {
            selected
        };
        self.focus_visible = false;
        self.keys_seen = false;
        unsafe {
            let _ = SetForegroundWindow(self.hit.hwnd);
            let _ = SetFocus(self.hit.hwnd);
        }
        if unsafe { GetForegroundWindow() } != self.hit.hwnd {
            self.hit.install_hook();
        }
        self.redraw();
    }

    fn begin_collapse(&mut self, restore: bool) {
        let to_pill = self.hit.cursor_in_pill() || self.warned();
        if self.reduced {
            self.panel.ghost = 1.0;
        }
        let timeline = panel::collapse(&self.panel, to_pill, self.reduced);
        if self.reduced {
            self.panel = panel::sample(&self.panel, &timeline.tracks, 0.0);
        }
        self.hit.remove_hook();
        self.start_panel(timeline);
        if restore {
            self.restore_focus();
        }
    }

    fn collapse_now(&mut self) {
        let keep = self.hit.cursor_in_pill() || self.warned();
        self.panel.open_w = 0.0;
        self.panel.open_h = 0.0;
        self.panel.surface = 0.0;
        self.panel.content = 0.0;
        self.panel.ghost = 0.0;
        self.panel.pill_label = 1.0;
        self.panel.reveal = if keep { 1.0 } else { 0.0 };
        self.panel.label = self.panel.reveal;
        self.panel_anim = None;
        self.hit.remove_hook();
        self.restore_focus();
        if self.awake {
            self.hit.aim(u8::from(keep));
            self.hit.set_shape(if keep {
                hit::Shape::Pill
            } else {
                hit::Shape::Rest
            });
        }
    }

    fn restore_focus(&mut self) {
        let hit = self.hit.hwnd;
        let prev = self.prev_focus;
        self.prev_focus = HWND::default();
        unsafe {
            if GetForegroundWindow() == hit && IsWindow(prev).as_bool() {
                let _ = SetForegroundWindow(prev);
            }
        }
    }

    fn activate(&mut self, control: Control) {
        match control {
            Control::M15 | Control::M30 | Control::M60 => {
                let minutes = control.minutes().unwrap_or(60);
                self.set_default(Mode::Timer, minutes);
                self.apply_mode(Mode::Timer, minutes);
                self.begin_collapse(true);
            }
            Control::Inf => {
                self.set_default(Mode::Always, self.settings.timer_minutes);
                self.apply_mode(Mode::Always, self.settings.timer_minutes);
                self.begin_collapse(true);
            }
            Control::Off => {
                self.begin_collapse(true);
                self.turn(false);
            }
            Control::Mark => self.begin_collapse(true),
            _ => {}
        }
    }

    fn on_key(&mut self, key: u16) {
        if self.hit.shape() != hit::Shape::Panel {
            return;
        }
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        if key == VK_ESCAPE.0 {
            self.begin_collapse(true);
        } else if key == VK_RETURN.0 || key == VK_SPACE.0 {
            self.activate(self.focus);
        } else if key == VK_TAB.0 {
            self.reveal_keys(false);
            if self.keys_seen {
                self.focus = panel::tab_next(self.focus, shift);
            }
            self.keys_seen = true;
            self.redraw();
        } else if key == VK_LEFT.0 || key == VK_UP.0 {
            self.rove_key(false);
        } else if key == VK_RIGHT.0 || key == VK_DOWN.0 {
            self.rove_key(true);
        } else if key == VK_HOME.0 || key == VK_END.0 {
            let next = if key == VK_HOME.0 {
                Control::M15
            } else {
                Control::Inf
            };
            if self.keys_seen {
                self.focus = next;
            }
            self.keys_seen = true;
            self.focus_visible = true;
            self.redraw();
        }
    }

    fn reveal_keys(&mut self, _unused: bool) {
        self.focus_visible = true;
    }

    fn rove_key(&mut self, next: bool) {
        if self.keys_seen && self.focus.is_timer() {
            self.focus = panel::rove(self.focus, next);
        }
        self.keys_seen = true;
        self.focus_visible = true;
        self.redraw();
    }

    fn sync_hit_shape(&mut self) {
        if self.hit.shape() == hit::Shape::Hidden {
            return;
        }
        let shape = if self.panel.open() {
            hit::Shape::Panel
        } else if self.panel.reveal > 0.5 {
            hit::Shape::Pill
        } else {
            hit::Shape::Rest
        };
        self.hit.aim(u8::from(self.panel.reveal > 0.5));
        self.hit.set_shape(shape);
    }

    pub(crate) fn on_hit(&mut self, event: HitEvent) {
        match event {
            HitEvent::RevealIn => self.start_panel(panel::reveal_in(&self.panel, self.reduced)),
            HitEvent::RevealOut => self.start_panel(panel::reveal_out(&self.panel, self.reduced)),
            HitEvent::Hover(true) => self.start_panel(panel::hover_in(&self.panel)),
            HitEvent::Hover(false) => self.start_panel(panel::hover_out(&self.panel)),
            HitEvent::Press(true) => self.start_panel(panel::press_down(&self.panel)),
            HitEvent::Press(false) => self.start_panel(panel::press_up(&self.panel)),
            HitEvent::Expand => self.begin_expand(),
            HitEvent::Activate(control) => self.activate(control),
            HitEvent::Deactivate => self.begin_collapse(false),
            HitEvent::Key(key) => self.on_key(key),
            HitEvent::Hot => self.redraw(),
        }
    }
}

fn with_unwarn(mut timeline: Timeline) -> Timeline {
    for value in [ValueId::AccentMix, ValueId::Expand, ValueId::LabelOpacity] {
        if timeline.tracks.iter().any(|track| track.value == value) {
            continue;
        }
        timeline.tracks.push(Track {
            value,
            from: Endpoint::Current,
            to: Endpoint::Num(0.0),
            delay_ms: 0.0,
            duration_ms: 200.0,
            ease: panel::EASE_OUT,
        });
    }
    timeline.duration_ms = timeline.duration_ms.max(200.0);
    timeline
}

fn clock_after(ms: u64) -> String {
    let end = std::time::SystemTime::now() + Duration::from_millis(ms);
    let Ok(unix) = end.duration_since(std::time::UNIX_EPOCH) else {
        return String::new();
    };
    let ticks = unix.as_secs() * 10_000_000
        + u64::from(unix.subsec_nanos() / 100)
        + 11_644_473_600 * 10_000_000;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err() {
            return String::new();
        }
        if SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
        format_user_time(&local)
    }
}

/// User-locale clock with no seconds. `LOCALE_NAME_USER_DEFAULT` is NULL, so a
/// null locale is that call. The format string stays null so the locale's own
/// short-time pattern supplies the AM/PM marker.
pub(crate) fn format_user_time(local: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 32];
    unsafe {
        let n = GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            Some(std::ptr::from_ref(local)),
            PCWSTR::null(),
            Some(&mut buf),
        );
        if n <= 1 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..n as usize - 1])
    }
}

unsafe fn on_done(host: *mut (), result: FormResult) {
    let hwnd = {
        let app = &mut *(host as *mut App);
        if result.defaults {
            app.settings.setup_completed = true;
            app.set_default(result.settings.mode, result.settings.timer_minutes);
            if let Some(startup) = result.startup {
                let _ = settings::set_run(startup);
            }
        } else if !app.settings.setup_completed {
            let _ = settings::mark_setup_completed();
            app.settings.setup_completed = true;
        }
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

fn qpc_frequency() -> i64 {
    let mut freq = 0i64;
    unsafe {
        let _ = QueryPerformanceFrequency(&mut freq);
    }
    if freq > 0 {
        freq
    } else {
        1
    }
}

fn qpc_ms(freq: i64) -> f64 {
    let mut now = 0i64;
    unsafe {
        let _ = QueryPerformanceCounter(&mut now);
    }
    now as f64 * 1000.0 / freq as f64
}

fn pace_loop(hwnd: isize, stop: Arc<AtomicBool>, pending: Arc<AtomicBool>) {
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    let timer = unsafe {
        CreateWaitableTimerExW(
            None,
            None,
            CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            TIMER_ALL_ACCESS.0,
        )
    };
    let freq = qpc_frequency();
    let mut previous = qpc_ms(freq);
    while !stop.load(Ordering::Acquire) {
        let synced = unsafe { DwmFlush() };
        let now = qpc_ms(freq);
        let elapsed = now - previous;
        previous = now;
        // A DwmFlush that returns immediately is not a vblank. Wait instead of spinning.
        if synced.is_err() || elapsed < 2.0 {
            let due = -80_000i64;
            match &timer {
                Ok(timer) => unsafe {
                    let _ = SetWaitableTimer(*timer, &due, 0, None, None, false);
                    let _ = WaitForSingleObject(*timer, 20);
                },
                Err(_) => std::thread::sleep(Duration::from_millis(8)),
            }
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        if pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            unsafe {
                let _ = PostMessageW(hwnd, WM_ANIM_FRAME, WPARAM(0), LPARAM(0));
            }
        }
    }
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
            (*ptr).show_existing_setup();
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
                TIMER_DWELL => (*ptr).on_dwell(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_ANIM_FRAME => {
            (*ptr).pace_pending.store(false, Ordering::Release);
            (*ptr).on_anim();
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE if wparam.0 == WTS_SESSION_LOCK => {
            (*ptr).collapse_now();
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
            if let Some(tray) = (*ptr).tray.as_mut() {
                tray.abandon();
            }
            (*ptr).tray = Tray::add(hwnd, on, light, &tip, px).ok();
            if let Some(overlay) = (*ptr).overlay.as_ref() {
                overlay.raise();
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
