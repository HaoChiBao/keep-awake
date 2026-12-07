#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod hotkey;
mod panel;
mod power;
mod scene;
mod settings;
mod text;
mod tween;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod hit;
#[cfg(windows)]
mod ico;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod tray;

fn main() {
    #[cfg(windows)]
    {
        if let Err(err) = app::run() {
            tray::report_error(&err);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("Stim runs on Windows only");
        std::process::exit(1);
    }
}
