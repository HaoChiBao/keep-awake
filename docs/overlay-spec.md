# Keep-awake overlay: implementation spec (v1, Windows 11)

Audience: the Rust/Direct2D implementer. Self-contained. Every number lives in
`assets/overlay-geometry.json`, which is a copy of the recommended direction
(`assets/overlay-geometry.daybreak.json`) until James picks. The other direction
is `assets/overlay-geometry.readout.json`. Both files share one schema; implement
the renderer once. Units are DIP (1 DIP = 1 px at 100% scaling) unless stated.

Prototype: open `index.html` (hotkey button, timer buttons, theme and background
switches, direction switch). The prototype and the JSON are generated from
`src/geometry.js`.

Scope v1: Windows only, manual mode only (hotkey + timer). Out of scope: Mac,
agent mode, gaze mode, agent-mode colors, edge glow, a settings window, and
hiding the overlay during screen share.

---

## 1. Design

Two directions, one renderer. James has not picked yet. The recommended default
is Daybreak; both are production-ready.

**Daybreak (recommended):** a 28 DIP round badge in the bottom-right corner. The
glyph is a small sunrise (dome on a horizon, three rays) = "screen kept lit".
Turning on, the sun rises from behind the horizon (400 ms); turning off, it sets
(220 ms). A timer is a 2 DIP ring on the badge perimeter that drains from 12
o'clock clockwise. In the last 5 minutes the glyph and ring shift amber to coral
and the badge grows to the left to show `5m`…`<1m`.

Why not an eye (reads as being watched), a lock (reads as "screen locked", the
opposite of what the app does), or a dot-in-ring (reads as a recording indicator).

**Readout:** a text-first capsule, `● Awake` when on with no timer and `● 18m`
(or `● 1h 02m`) while a timer runs. A 2 DIP drain bar sits on the bottom edge of
the pill. Turning on, the pill expands left to reveal the label (360 ms); turning
off retraces that, faster (220 ms). The last 5 minutes recolor the dot and the
bar from amber to coral; the pill is already expanded and already showing
minutes, so warn is a color shift only.

Shared decisions (both directions):

- **Off = nothing drawn.** A permanent ghost is chrome on every screen all day
  for the default state. The tray icon (hollow) is the "is it off?" answer.
- **Hover does nothing.** The window is click-through (`WS_EX_TRANSPARENT`), so
  it never gets hover. Do not poll the cursor.
- **After the on/off transition the animation timer is killed and the window is
  fully static.** The only later repaints are the once-a-minute timer tick
  (see §9) and system events (theme, DPI, display change).
- Hotkey toggles ~2–10 times a day, so a short transition is justified: motion
  in the corner is the only confirmation a keyboard user will see in peripheral
  vision. Nothing loops.

---

## 2. Swap the direction

The pick is a file copy, not a code change.

```
copy assets/overlay-geometry.daybreak.json  →  assets/overlay-geometry.json
copy assets/overlay-geometry.readout.json   →  assets/overlay-geometry.json
```

(or load the chosen file by the same path at build time). Both files have the
same key tree, the same primitive types, and the same timeline-track format.
The renderer already knows how to draw a sunrise and a dot, a ring and a bar;
it switches on `direction`, `mark.type`, and `progress.type` from the file it
loaded. Read `canvas`, `pill`, and `placement` from the file — do not hardcode
88×52.

`assets/overlay-geometry.json` is a copy of the Daybreak file until James picks.

---

## 3. Window and placement

Create one layered window per overlay:

- Extended styles: `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST |
  WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`. Style `WS_POPUP`. Never call
  `SetForegroundWindow`. Show with `ShowWindow(hwnd, SW_SHOWNOACTIVATE)`.
- Process manifest: **PerMonitorV2** DPI awareness. Handle `WM_DPICHANGED` by
  rebuilding the surface and repositioning.
- Fixed canvas size from `canvas` in the JSON (Daybreak 88×52, Readout 112×52).
  Never resize the window; the pill animates inside it. The margin around the
  pill holds the shadow.
- Z-order: set `HWND_TOPMOST` once at creation. Re-assert only on
  `WM_DISPLAYCHANGE`, `WM_SETTINGCHANGE` (work area), and the `TaskbarCreated`
  broadcast. Do not re-assert on a timer (flicker, wakeups). Windows toast
  banners will draw over it; that is fine.

### Position (primary monitor by default)

Use the monitor **work area** (`GetMonitorInfoW(...).rcWork`), never the full
monitor rect. This handles taskbar position and size automatically. Numbers
come from `placement` in the JSON:

```
origin_x = work.right  - (canvas.w - placement.canvasRightPastWorkDIP)
origin_y = work.bottom - canvas.h
# equivalents:
pill.right  = work.right  - placement.pillInsetRightDIP    // 16 from the screen edge
pill.bottom = work.bottom - placement.pillInsetBottomDIP   // 12 above the taskbar
```

`canvasRightPastWorkDIP` is 4, and `pill.rightEdge` sits 12 DIP inside the
canvas, so the pill is 16 DIP from the work-area edge in both directions.
Convert to physical pixels with `px = round(dip * scale)` where
`scale = GetDpiForMonitor / 96`. At 150% Daybreak is 132×78 px and Readout is
168×78 px.

- Taskbar at the bottom (Windows 11 default, 48 DIP tall): the pill sits 12 DIP
  above it.
- Taskbar at top/left/right: the work area already excludes it, so the pill
  stays in the work-area bottom-right corner. Nothing special.
- Auto-hide taskbar: the work area then extends to the screen bottom. Use
  `bottomInset = max(work.bottom delta, 48 DIP)` so the pill does not jump when
  the taskbar slides in.
- Multi-monitor: default `monitor = "primary"`. Config options `"cursor"`
  (monitor containing the cursor at toggle time) or a monitor index. Each
  monitor has its own scale: recompute on move. Do not span monitors.
- Fullscreen exclusive apps and games: do nothing special; the window just is
  not visible. Do not try to cover them.

### Rendering path

`ID2D1DCRenderTarget` over a memory DC with a 32bpp premultiplied-BGRA DIB
section (canvas px size), render, then
`UpdateLayeredWindow(... ULW_ALPHA, AC_SRC_ALPHA)`. Anti-aliasing:
`D2D1_ANTIALIAS_MODE_PER_PRIMITIVE`. Render with the DC target at 96 dpi and
multiply every DIP by `scale` yourself (you need to for the snapping rule
below). Text via DirectWrite.

The overlay is drawn from the JSON on every frame. There is no PNG frame
fallback.

### Pixel snapping rule (important at 125% and 150%)

Round static geometry to **device pixels**; do not draw at fractional pixel
positions at rest:

- For every rect edge, ring radius, stroke width, and circle diameter:
  `v_px = round(v_dip * scale)`.
- Round **edges**, not centers (an even-width stroke on an even DIP center
  otherwise lands on half pixels).
- Hairline border is **1 physical pixel**, inset (not 1 DIP).
- Motion values (sun offset, scale, opacity, progress) are allowed to be
  fractional while animating; at rest they land on the snapped positions
  because the end values are integers in DIP.

The prototype and the validator (`src/overlay-draw.js`) do exactly this
(`S()` vs `P()`). Compare at 100 / 125 / 150 / 200%.

---

## 4. Theme (follow the system app theme)

Read `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`
(DWORD, 0 = dark, 1 = light). Re-read on `WM_SETTINGCHANGE` with
`lParam == L"ImmersiveColorSet"`. Switch with no animation (repaint once).
The overlay follows **AppsUseLightTheme**; the tray icon follows
**SystemUsesLightTheme** (the taskbar can differ).

A layered window cannot use Mica/acrylic, so surfaces are plain alpha fills
tuned to Mica tones. Tokens are in `themes` in the JSON; they are the same
in both direction files:

| Token | Dark (apps = dark) | Light (apps = light) |
|---|---|---|
| surface | `rgba(32,32,32,0.88)` (#202020) | `rgba(252,252,252,0.94)` (#FCFCFC) |
| hairline (1 device px, inside edge) | `rgba(255,255,255,0.12)` | `rgba(0,0,0,0.16)` |
| accent (sun, dot, ring, bar) | `#FFC24B` | `#BA6D00` |
| warn (last 5 min) | `#FF8A63` | `#C2410C` |
| track (ring track / unused for the bar) | `rgba(255,255,255,0.20)` | `rgba(0,0,0,0.14)` |
| label text | `rgba(255,255,255,0.96)` | `rgba(26,26,26,0.96)` |
| shadow 1 | dy 1, gaussian stdDev 1, `rgba(0,0,0,0.30)` | dy 1, stdDev 1, `rgba(0,0,0,0.22)` |
| shadow 2 | dy 3, stdDev 4, `rgba(0,0,0,0.28)` | dy 3, stdDev 4, `rgba(0,0,0,0.18)` |

Shadows: `ID2D1Effect` shadow (or Gaussian blur of the pill alpha), drawn
under the pill, scaled by `pillOpacity`. Per-frame cost is fine because it
only runs during the short on/off transitions; cache one static bitmap per
state if you want zero work at rest.

Measured contrast (WCAG, glyph vs the pill after compositing over black /
white / mid-gray / saturated blue): dark theme accent 7.0 to 10.6, warn 4.9
to 7.3; light theme accent 3.4 to 3.9, warn 4.0 to 5.1 (graphics threshold is
3:1). Label text 11+ in both. The pill edge against the wallpaper is weakest
for dark-on-black (1.2:1) and light-on-white (1.0:1): the hairline and shadow
carry the shape there, and the glyph stays legible regardless. See
`stills/A-contrast-cross-cases.png`.

---

## 5. Schema (implement once)

`schemaVersion` is 1. Top-level fields, in order: `schemaVersion`, `direction`
(`"daybreak"` | `"readout"`), `recommended`, `canvas`, `placement`, `pill`,
`mark`, `progress`, `label`, `themes`, `values`, `timelines`, `motion`.

The renderer draws four primitives, switching on type tags:

| Primitive | Field | Types | How to draw |
|---|---|---|---|
| Pill | `pill` | capsule (rounded rect) | Always. Width = `widthCompact + (widthExpanded-widthCompact)*expand`. Right edge is fixed; it grows **left**. Fill = `surface`, then a 1 device-px inside hairline. |
| Mark | `mark.type` | `"sunrise"` \| `"dot"` | Sunrise: dome (semicircle path) + horizon (rounded rect) + three stroked rays, clipped so the dome can rise from behind the horizon. Dot: a circle at `(pill.left + offsetX, centerY)`, radius × `markScale`. Fill = accent lerp warn by `accentMix`. |
| Progress | `progress.type` | `"ring"` \| `"bar"` | Ring: track circle + value arc of `progress * 360°` from `startAngleDeg`, clockwise, on `mark.sunrise.discCenter`. Bar: a 2 DIP rect on the bottom edge of the pill, width = `pill.width * progress`, clipped to the capsule. Opacity = `progressAlpha`. |
| Label | `label` | text | DirectWrite, Segoe UI Variable Text, weight 600, 12 DIP, tabular figures if available. Opacity = `labelOpacity`. See formats below. |

Both files contain **both** mark variants and **both** progress variants, so
the key tree is identical. Draw only the variant named by `type`.

`pill.scaleOrigin` is the transform origin for `pillScale` (and the whole
stack: pill, mark, progress, label, shadow).

### Animated values

The value struct is the same in both files (unused keys sit at idle defaults
and are simply not animated):

`pillOpacity`, `pillScale`, `expand`, `accentMix`, `labelOpacity`,
`progress`, `progressAlpha`, `sunDy`, `horizonScaleX`, `raysOpacity`,
`rayOffset`, `markScale`.

`values.hidden` is the off state (window hidden after the off timeline).
`values.idle` is on, no timer, settled. `progress = remaining/total`.
`accentMix` 0 = accent, 1 = warn, lerp in sRGB. `sunDy` is DIP, positive =
down (behind the horizon).

### Label formats

```
if !timerActive:          text = formats.idle        // null → draw nothing
else if remaining < 60s:  text = formats.underOne    // "<1m"
else:
    n = ceil(remaining/60)
    if formats.hoursMinutes and n >= 60:
        text = formats.hoursMinutes with {h}=floor(n/60), {mm}=pad(n%60, 2)
    else:
        text = formats.minutes with {n}               // "18m"
```

Never seconds (nothing repaints per second). Daybreak: `idle` and
`hoursMinutes` are null; the label is only shown in the last 5 minutes
(centered in `[pill.left, rightEdge-widthCompact]`). Readout: `idle` is
`"Awake"`; the label is shown whenever the overlay is on, start-aligned at
`pill.left + xFromPillLeft`.

### Timeline tracks

Every timeline (`on`, `off`, `timerStart`, `timerTick`, `timerCancel`,
`warn`) is a list of tracks:

```
{ "value": "<name>", "from": <number|"current">, "to": <number|"remaining/total">,
  "delayMs": <n>, "durationMs": <n>, "ease": [0.23, 1, 0.32, 1] }
```

`from: "current"` means start from the live value (interrupted animations
never jump). `to: "remaining/total"` is only used by `timerTick`. Every
track uses that same cubic-bezier (strong ease-out, no overshoot). Exit
retraces entrance, faster.

---

## 6. Daybreak geometry and states

Canvas 88×52. Pill: height 28, top 12, right edge 76, radius 14, compact
width 28, expanded width 64, scale origin = disc center (62, 26).

**Sunrise** (C = (62, 26), sun center S = C + (0, 4) = (62, 30)):

- Dome: semicircle radius 4, flat side down, path relative to S:
  `M-4 0 A4 4 0 0 1 4 0 Z`. Offset by `sunDy`. Clip to
  `(S.x-12, S.y-16, 24, 16)` so it emerges from behind the horizon.
- Horizon: rounded rect `x -7..7, y 0..2` relative to S, radius 1, scaled
  horizontally about S.x by `horizonScaleX`.
- Rays: 3 lines from S, angles -90 (up), -45, -135, from radius 7 to 10
  (both plus `rayOffset`), stroke 2, round caps, alpha = `raysOpacity`.

**Ring:** radius 11, stroke 2, round caps, centered on C. Track = full
circle at `themes.*.track` × `progressAlpha`. Value arc starts at 12
o'clock (-90°), sweeps clockwise by `progress * 360°`. At
`progress >= 0.9995` draw a full circle (avoid a degenerate arc).

| State | pill | mark | progress | notes |
|---|---|---|---|---|
| off | not drawn (window hidden) | none | none | tray icon hollow |
| turning on | `on` timeline, 400 ms | sun rises, rays fade in last | none | |
| on, idle ("until off") | compact, snapped | full sunrise, accent | none | static, zero wakeups |
| timer on | compact | full sunrise, accent | track + arc, accent | ring updates once a minute |
| last 5 min | expanded (64 wide) | sunrise in warn color | arc in warn color | label `Nm`; one-shot transition |
| turning off | `off` timeline, 220 ms | sun sets, rays fade first | fades with the pill | window hidden after the last frame |
| hover | n/a | n/a | n/a | click-through, nothing |

Daybreak on / off / warn tracks (from the JSON):

**On, 400 ms** (hotkey or tray On)

| value | from | to | delay ms | duration ms |
|---|---|---|---|---|
| pillOpacity | 0 | 1 | 0 | 200 |
| pillScale | 0.94 | 1 | 0 | 300 |
| horizonScaleX | 0.5 | 1 | 0 | 260 |
| sunDy | 6 | 0 | 60 | 340 |
| raysOpacity | 0 | 1 | 220 | 180 |
| rayOffset | -1.5 | 0 | 220 | 180 |

**Off, 220 ms** (hotkey, tray Off, timer end)

| value | from | to | delay ms | duration ms |
|---|---|---|---|---|
| raysOpacity | current | 0 | 0 | 90 |
| sunDy | current | 6 | 0 | 160 |
| labelOpacity | current | 0 | 0 | 90 |
| pillOpacity | current | 0 | 40 | 180 |
| pillScale | current | 0.97 | 0 | 220 |

Then hide the window and reset values to `hidden`.

**Warn, 440 ms**, once when remaining ≤ 300 s: `accentMix` 0→1 (400 ms),
`expand` 0→1 (320 ms), `labelOpacity` 0→1 (delay 120, 200 ms). Label text
then changes each minute with no animation.

---

## 7. Readout geometry and states

Canvas 112×52. Pill: height 28, top 12, right edge 100, radius 14, compact
width 28, expanded width 84, scale origin = (86, 26) (the right-hand disc
center, `rightEdge - 14`). On-idle is already expanded (`expand = 1`) so
`"Awake"` fits.

**Dot:** center = `(pill.left + 14, 26)`, radius `4 * markScale`, fill =
accent lerp warn.

**Bar:** height 2 DIP, aligned to the bottom inside edge of the pill, width
= `pill.width * progress`, clipped to the capsule, opacity = `progressAlpha`,
fill = accent lerp warn.

**Label:** start-aligned at `pill.left + 28`, vertically centered on y = 26.
`"Awake"` with no timer; `{n}m` while a timer runs; `{h}h {mm}m` when
`ceil(remaining/60) >= 60` (so 90 minutes is `1h 30m`, 60 minutes is
`1h 00m`); `<1m` under a minute.

| State | pill | mark | progress | notes |
|---|---|---|---|---|
| off | not drawn (window hidden) | none | none | tray icon hollow |
| turning on | `on` timeline, 360 ms | dot grows 0.4→1 | none | pill expands left, `"Awake"` fades in |
| on, idle ("until off") | expanded (84 wide), snapped | dot, accent | none | label `"Awake"`; static, zero wakeups |
| timer on | expanded | dot, accent | drain bar, accent | label switches to minutes; bar updates once a minute |
| last 5 min | expanded | dot in warn color | bar in warn color | color only; minutes already visible |
| turning off | `off` timeline, 220 ms | dot shrinks, label out, pill contracts | fades with the pill | window hidden after the last frame |
| hover | n/a | n/a | n/a | click-through, nothing |

Readout on / off / warn tracks (from the JSON):

**On, 360 ms**

| value | from | to | delay ms | duration ms |
|---|---|---|---|---|
| pillOpacity | 0 | 1 | 0 | 160 |
| pillScale | 0.94 | 1 | 0 | 300 |
| expand | 0 | 1 | 0 | 360 |
| markScale | 0.4 | 1 | 0 | 300 |
| labelOpacity | 0 | 1 | 140 | 200 |

**Off, 220 ms**

| value | from | to | delay ms | duration ms |
|---|---|---|---|---|
| labelOpacity | current | 0 | 0 | 90 |
| expand | current | 0 | 0 | 200 |
| markScale | current | 0.4 | 0 | 200 |
| pillOpacity | current | 0 | 40 | 180 |
| pillScale | current | 0.97 | 0 | 220 |

**Warn, 400 ms**, once when remaining ≤ 300 s: `accentMix` 0→1 (400 ms) only.

---

## 8. Shared timelines and the frame loop

These three timelines are the same in both files (they tween `progress` and
`progressAlpha`; the renderer draws a ring or a bar from those values):

- **Timer start, 360 ms** (a 30m/1h/2h timer is selected while on):
  `progressAlpha` current→1 (200 ms), `progress` 0→1 (360 ms). For a timer
  that is mid-way when this plays, set `to` to the current remaining
  fraction instead of 1. On Readout the label switches from `"Awake"` to
  minutes with no extra animation.
- **Timer tick, 240 ms**, once per minute: `progress` current →
  `remaining/total`. Snapping with no tween is acceptable. Label text
  updates on the same tick with no animation.
- **Timer cancel, 200 ms** (timer cleared, or "Until off" chosen):
  `progress` and `progressAlpha` current→0. On Readout the label returns
  to `"Awake"`.

Interruption: if On is triggered mid-Off (or the reverse), start new tracks
`from: "current"`. Only the tracks of the new timeline run; clear the old
ones.

### Frame loop

```text
on start(timeline):
  t0 = QueryPerformanceCounter(); register tracks; SetTimer(hwnd, ID_ANIM, 16, None)   // or a thread paced by DwmFlush
on WM_TIMER(ID_ANIM):
  t = now_ms - t0
  for each track: k = clamp((t - delay)/duration, 0, 1); value = lerp(from, to, bezier(k))   // before delay: value = from
  render(); UpdateLayeredWindow()
  if t >= timeline.durationMs: render final exact values; KillTimer(ID_ANIM); (if off: ShowWindow(SW_HIDE))
```

Drive from the clock, not frame counting, so timer jitter never changes the
duration. At 60 Hz a 400 ms On is about 25 frames and a 220 ms Off is about
14 (a 30 fps cap gives 13 and 7 and still looks fine). After the final frame
there is no timer, no thread wake, and no repaint until the next event.

Easing function (reference):

```rust
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 { return 0.0 } if t >= 1.0 { return 1.0 }
    let (cx, bx) = (3.0 * x1, 3.0 * (x2 - x1) - 3.0 * x1);
    let ax = 1.0 - cx - bx;
    let (cy, by) = (3.0 * y1, 3.0 * (y2 - y1) - 3.0 * y1);
    let ay = 1.0 - cy - by;
    let x = |s: f32| ((ax * s + bx) * s + cx) * s;
    let y = |s: f32| ((ay * s + by) * s + cy) * s;
    let dx = |s: f32| (3.0 * ax * s + 2.0 * bx) * s + cx;
    let mut s = t;
    for _ in 0..8 { let e = x(s) - t; if e.abs() < 1e-6 { return y(s) } let d = dx(s); if d.abs() < 1e-6 { break } s -= e / d; }
    let (mut lo, mut hi) = (0.0, 1.0); s = t;
    for _ in 0..24 { let e = x(s) - t; if e.abs() < 1e-6 { break } if e > 0.0 { hi = s } else { lo = s } s = (lo + hi) / 2.0 }
    y(s)
}
```

---

## 9. Timer logic and repaint budget

- Remaining time is computed from a monotonic end time (`Instant`), never
  decremented. Sleep/resume safe.
- One `SetTimer` aimed at the **next minute boundary of remaining time**
  (not a fixed 60 s from now), so labels flip on the minute. After it fires:
  tween `progress` (or snap), update label text, re-arm.
- `remaining <= 300 s` → play `warn` once. `remaining <= 0` → play `off`
  and release the power request.
- Idle cost target: 0 wakeups when on with no timer; 1 wakeup per minute
  with a timer; a 14–25 frame burst on toggle.
- Tray tooltip carries the exact remaining time (`Awake · 1h 42m left`);
  the overlay is deliberately approximate.

---

## 10. Accessibility fallbacks

- **Reduced motion** (`SystemParametersInfo(SPI_GETCLIENTAREAANIMATION)` ==
  FALSE, re-read on `WM_SETTINGCHANGE`): On = `pillOpacity` 0→1 over 150 ms,
  everything else snapped to idle. Off = `pillOpacity` 1→0 over 100 ms.
  Timer tick and warn: snap (no tween); the warn color and any label still
  change. No scale, no translate.
- **High contrast** (`SPI_GETHIGHCONTRAST` with `HCF_HIGHCONTRASTON`, plus
  `WM_SYSCOLORCHANGE`): no alpha, no shadow. Pill fill = `COLOR_WINDOW`,
  border = 2 DIP `COLOR_WINDOWTEXT`, mark / progress / label =
  `COLOR_WINDOWTEXT`, ring track = `COLOR_GRAYTEXT`, last-5 state uses
  `COLOR_HIGHLIGHT` for the mark and the ring or bar.
- **Color independence, Daybreak:** warn is never color-only (the label
  appears and the pill widens). On/off is shape (present or absent).
- **Color independence, Readout:** on/off is shape; during a timer the
  minutes are already visible, so "last 5" is a color shift of the dot and
  bar (the shrinking count is the non-color cue). High contrast still
  recolors those with `COLOR_HIGHLIGHT`.
- Expose nothing to UIA: the window is decorative, click-through, never
  focused. The tray icon tooltip and menu are the accessible surface.

---

## 11. Tray icons

Files in `assets/tray/`: `tray_{on|off}_{dark-taskbar|light-taskbar}_{16|20|24|32}.png`, one `.ico` per state and taskbar theme (`tray_on_dark-taskbar.ico` etc.; each holds 16/20/24/32 PNG entries), and SVG masters in `assets/tray/svg/`.
`dark-taskbar` = white glyph (use when `SystemUsesLightTheme == 0`), `light-taskbar` = #1A1A1A glyph (`SystemUsesLightTheme == 1`).
Size by DPI: 16 @100%, 20 @125%, 24 @150%, 32 @200%; pick via `GetSystemMetricsForDpi(SM_CXSMICON, dpi)` and `LoadImage` from the `.ico` with that size; or load the PNGs. Swap the icon (`NIM_MODIFY`) on `WM_SETTINGCHANGE` for theme.
**On = filled dome and horizon, plus three stroked line rays** at -90°, -45° and -135° (same glyph as the overlay, not filled dots or rounded rects). **Off = hollow** (outlined dome and horizon, no rays). Straight edges (horizon, even-width vertical rays) sit on integer pixel boundaries; the dome arc and the 45° rays are anti-aliased. These are hand-hinted per size, so do not resample them from the 16 px file.

Ray strokes, all with `stroke-linecap="round"`, chosen so each width fills a whole number of pixels:

| Size | Stroke | Vertical ray | Gap (dome to inner cap) | Notes |
|---|---|---|---|---|
| 16 | 1 px | centered at x=8.5 (fills one pixel column; a 1 px stroke on x=8 would AA across two columns) | 1.5 px | All three rays stay. Side rays are slightly lighter because a 1 px 45° line is anti-aliased, but they stay distinct from the dome and from each other. |
| 20 | 2 px | centered at x=10 | 2 px | 1.5 px was tried and sat off the pixel grid (the vertical ray went soft), so it snapped to 2. |
| 24 | 2 px | centered at x=12 | 2 px | |
| 32 | 2 px | centered at x=16 | 3 px | |

Rebuild with `node src/tray.js && python3 src/traysheet.py`. Review sheet: `stills/tray-icons-sheet.png` (4x nearest-neighbour).

16 px masters (copy of `assets/tray/svg/*_16.svg`, dark-taskbar fill shown):

```svg
<!-- on (filled, stroked rays) -->
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2" y="11" width="12" height="2" rx="0" fill="#FFFFFF" shape-rendering="crispEdges"/><path d="M4 11A4 4 0 0 1 12 11Z" fill="#FFFFFF"/><line x1="8.5" y1="5" x2="8.5" y2="2.5" stroke="#FFFFFF" stroke-width="1" stroke-linecap="round" fill="none"/><line x1="12.243" y1="6.757" x2="14.01" y2="4.99" stroke="#FFFFFF" stroke-width="1" stroke-linecap="round" fill="none"/><line x1="3.757" y1="6.757" x2="1.99" y2="4.99" stroke="#FFFFFF" stroke-width="1" stroke-linecap="round" fill="none"/></svg>
<!-- off (hollow) -->
<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="2" y="11" width="12" height="2" rx="0" fill="#FFFFFF" shape-rendering="crispEdges"/><path fill-rule="evenodd" fill="#FFFFFF" d="M4 11A4 4 0 0 1 12 11Z M5 11A3 3 0 0 1 11 11Z"/></svg>
```

32 px masters:

```svg
<!-- on (filled, stroked rays) -->
<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect x="3" y="22" width="26" height="3" rx="1" fill="#FFFFFF" shape-rendering="crispEdges"/><path d="M8 22A8 8 0 0 1 24 22Z" fill="#FFFFFF"/><line x1="16" y1="10" x2="16" y2="5" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" fill="none"/><line x1="24.485" y1="13.515" x2="28.021" y2="9.979" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" fill="none"/><line x1="7.515" y1="13.515" x2="3.979" y2="9.979" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" fill="none"/></svg>
<!-- off (hollow) -->
<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32"><rect x="3" y="22" width="26" height="3" rx="1" fill="#FFFFFF" shape-rendering="crispEdges"/><path fill-rule="evenodd" fill="#FFFFFF" d="M8 22A8 8 0 0 1 24 22Z M10 22A6 6 0 0 1 22 22Z"/></svg>
```
(The 20 and 24 px files are in `assets/tray/svg/`; they are separate hinted designs, not scaled. 20 and 24 use the same 2 px stroked-ray construction as 32, scaled to their grids.)

---

## 12. Assets index

| Path | What |
|---|---|
| `assets/overlay-geometry.json` | The file to load. Copy of the recommended direction (Daybreak) until James picks. |
| `assets/overlay-geometry.daybreak.json` | Daybreak: sunrise mark, ring progress, all timelines. Identical schema to the Readout file. |
| `assets/overlay-geometry.readout.json` | Readout: dot mark, bar progress, `"Awake"` / minutes label, all timelines. |
| `assets/tray/` | Tray PNGs (16/20/24/32), `.ico` per state × taskbar theme, SVG masters. Unchanged by the direction pick; the tray is the Daybreak sunrise, filled / hollow. |
| `stills/` | PNG stills at 2x: `A-daybreak/` and `B-readout/` per state and theme; state sheets; `A-contrast-cross-cases.png`; `tray-icons-sheet.png`. |
| `stills/validate/` | JSON-renderer shots and a side-by-side comparison against the prototype stills (`comparison-sheet.png`). |
| `video/` | `A-daybreak-dark+light.mp4` and `B-readout-dark+light.mp4` (hotkey on, off, on, 30 min timer time-lapse ×400 through the last 5 minutes, auto-off; dark left, light right). |
| `index.html`, `proto-data.js`, `src/` | Prototype (`src/overlay-draw.js` is the shared drawer), plus `src/build.js`, `src/validate-geometry.js`, `src/tray.js`. Needs `playwright-core` and Chrome. |

The prototype's engine (`play`, the tween loop, `OverlayDraw.draw`) is a
direct model of the Rust loop.

---

## 13. Implementation checklist

1. Layered window; place from `rcWork` using `placement` + `canvas` from the
   JSON; PerMonitorV2.
2. Implement the four primitives (pill, sunrise, dot, ring, bar, label) and
   the value / track player with the bezier above. Load
   `overlay-geometry.json`. Confirm that copying the Readout file over it
   swaps the direction with no code change.
3. Draw idle, timer, and last-5 (dark and light) at 100/125/150/200% and
   compare with `stills/` and `stills/validate/`. Verify snapping.
4. Minute tick + warn + timer cancel.
5. Theme, reduced-motion, and high-contrast handling.
6. Tray icon pair by taskbar theme and DPI (already designed; do not
   resample the 16 px file).
7. Confirm idle CPU is 0 (no timers alive) with Process Explorer after a
   toggle.
