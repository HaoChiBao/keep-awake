# Stim

Keeps your laptop awake.

Stim is a Windows tray app. The crate and the executable are `stim-awake` (`stim-awake.exe`). The first launch opens a setup window. After that, a tray icon and the hotkey turn keep-awake on and off.

The default hotkey is Ctrl+Shift+Space. If that combo is already registered, Stim tries another and shows the combo that actually registered.

While on, a small overlay sits at the bottom-right of the primary monitor's work area, above the taskbar. It is click-through and does not take focus. Turning it off plays a short animation, then hides the overlay. The default mode is a 1 hour timer. The tray menu can switch that to 30 minutes, 2 hours, a custom length, or always on. A running session is not retimed; the new mode applies the next time keep-awake is turned on.

The overlay follows the app light/dark setting (`AppsUseLightTheme`). The tray icon follows the taskbar (`SystemUsesLightTheme`).

There is no separate settings window. The first-run setup opens again from the tray as Settings.

## Settings

`HKCU\Software\KeepAwake`

| value | default | meaning |
| --- | --- | --- |
| `SetupCompleted` | absent | `1` after Done. Esc or closing the first-run window writes nothing, so setup shows again next launch |
| `DefaultMode` | `0` | `0` timer, `1` always on |
| `TimerMinutes` | `60` | whole minutes, 1 to 1440 |
| `CustomMinutes` | `45` | the Custom field's last value |

Start with Windows is the `KeepAwake` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. The setup switch defaults to on and is written only when Done is pressed. The tray item writes it immediately.

## Build

```
cargo build --release
```

The release binary is `target/release/stim-awake.exe`. Release builds use the Windows subsystem and do not open a console.

## Overlay

`assets/overlay-geometry.json` is compiled into the exe. It is the Daybreak direction: a pill, a sunrise mark, a progress ring, and a label. Canvas size and placement come from that file. There is no PNG frame fallback.

`docs/overlay-spec.md` is the renderer contract. `docs/setup-spec.md` is the first-run window.

Out of scope: mouse jiggling, a settings window beyond this setup screen, Tauri or Electron, and macOS.
