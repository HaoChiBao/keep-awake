//! Keep the system and the display awake.
//!
//! `set_awake` is the whole surface. Call it on the thread that owns the
//! state. A macOS port can replace this module; nothing else should change.

pub fn set_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        SetThreadExecutionState(flags);
    }
    #[cfg(not(windows))]
    {
        let _ = on;
    }
}
