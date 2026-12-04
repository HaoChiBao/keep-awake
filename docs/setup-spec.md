# Keep Awake: first-run setup window + tray menu (v1, native Win32)

Audience: MTS (Rust, `windows` crate, no Tauri/Electron). Self-contained.
Units are DIP (1 DIP = 1 px at 100%). Mockup: `index.html` (interactive; `?theme=dark|light&view=setup|tray&state=timer|custom|always|invalid|focus`).
Stills: `stills/` (1x and `@1.5x`). Overlay and tray-icon work: `../overlay-spec.md`, `../assets/`.
Priorities: **P0** must ship, **P1** should ship, **P2** polish (cut first).

---

## 1. Design call

**One small top-level window. Real child controls, painted by us with Direct2D.**

- Each interactive control is a real child HWND of its standard class (`BUTTON` auto-radio / auto-checkbox / default push button, `EDIT`). We subclass it (`SetWindowSubclass`) and paint it in `WM_PAINT` with Direct2D/DirectWrite.
- Why not pure classic controls: dark mode is broken there (black radio text, light-grey checkboxes, no `WM_CTLCOLOR` for `BUTTON` themes), there is no toggle or segmented control, and they read as Windows 7 next to the Win11 title bar and Mica.
- Why not a fully custom-drawn window: we would reimplement focus, Tab and arrow groups, mnemonics, IME for the field, and screen-reader exposure.
- The hybrid gets keyboard behavior, `IsDialogMessage`, and MSAA/Narrator (role and checked state, via the system proxies) for free. The look is identical on Windows 10 and 11 in both themes. It reuses the DirectWrite and Direct2D code from the overlay.
- Mica is polish (P2); everything else works on a solid background.

Defaults decided here:

| Setting | Default | Why |
|---|---|---|
| Default mode | **Timer** | Safe by default: a forgotten session ends itself, so the display and battery are not held forever. The Daybreak ring is the signature moment and only a timer shows it. |
| Timer length | **1 hour** | 30 min is too short for a meeting or a download. 2 h is a long time to forget. 1 h covers most sessions. |
| Custom value (prefill) | **45** | Never equal to a preset, so the first Custom tap is not a no-op. |
| Start with Windows | **On** (pre-checked on first run) | A hotkey app that is not running does nothing. It is visible and one click to turn off on the same screen. **Not applied unless Done is pressed** (see §7). |

---

## 2. Window

| | |
|---|---|
| Class / title | `KeepAwakeSetup` / caption `Keep Awake` |
| Style | `WS_OVERLAPPED \| WS_CAPTION \| WS_SYSMENU \| WS_CLIPCHILDREN` (no `WS_THICKFRAME`, no minimize or maximize; the caption shows only the close button) |
| Ex style | `WS_EX_CONTROLPARENT`. Not `TOOLWINDOW`, not `TOPMOST`: it gets a taskbar button so it can be found again. |
| Owner / modality | None, modeless. The hotkey and tray keep working while it is open. |
| Client size | **440 × 486 DIP**. Window size = `AdjustWindowRectExForDpi(client × scale, style, FALSE, exstyle, dpi)`. |
| Position | Centered in the work area of the monitor under the cursor (first run: primary monitor). Use the monitor's DPI for sizing. |
| Instances | One. A second open (tray "Settings…", second launch of the exe) activates the existing window: `ShowWindow(SW_RESTORE)`, `SetForegroundWindow`. |
| Icon | The existing tray `on` glyph at 16/20/24/32 (`WM_SETICON` small and big). |
| Closing | `WM_CLOSE` destroys the window only. **The app keeps running in the tray.** |

### Backdrop

- Windows 11 22621+: `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE=38, DWMSBT_MAINWINDOW=2)`, plus `DwmExtendFrameIntoClientArea(MARGINS{-1,-1,-1,-1})`.
- Windows 11 22000: `DWMWA_MICA_EFFECT=1029` (TRUE).
- Anything else (Windows 10, or any DWM failure): solid color from the token `mica` below.
- Where Mica should show (window background outside the cards), fill with `BLACK_BRUSH` (alpha 0). Text drawn directly on Mica (heading, subtitle, section label) uses `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE`.
- Every child control paints an **opaque** background (its card color). Children never sit on bare Mica, so Mica never needs per-pixel alpha from a child.
- Title bar: `DWMWA_USE_IMMERSIVE_DARK_MODE` (20; use 19 on builds before 18985) set from the app theme. Corners: leave the default (round on Windows 11).
- `WM_ERASEBKGND` returns 1. All painting happens in `WM_PAINT`.

---

## 3. Layout and controls

Everything is `client` coordinates in DIP, 440 × 486. Convert to pixels as in the overlay spec: **round each rect edge to a device pixel**, `px = round(dip × scale)` (do not round width). The same layout function runs at creation and in `WM_DPICHANGED`.

Typography: DirectWrite `Segoe UI Variable Text` (fall back to `Segoe UI` if absent); heading uses `Segoe UI Variable Display`.

| Role | Size / line | Weight | Color token |
|---|---|---|---|
| Heading | 20 / 28 | 600 | `text` |
| Subtitle | 14 / 20 | 400 | `text2` |
| Section label, keycaps | 14 / 20, 12 / 16 | 600 | `text` |
| Body (labels, segments, edit, button) | 14 / 20 | 400 (selected segment: 600) | `text` |
| Caption (descriptions, summary, helper) | 12 / 16 | 400 | `text2` |

### Elements, in order

| # | Element | Rect (x, y, w, h) | Notes |
|---|---|---|---|
| 1 | Badge | 24, 24, 40, 40 | Circle, fill `card`, 1 px inset stroke `card-stroke`. Daybreak sunrise glyph in `accent`, scaled 40/28 from the overlay geometry. Decorative, not focusable. |
| 2 | Heading | 76, 22, 340, 28 | `Set up Keep Awake` (first run) or `Keep Awake settings` (reopened from the tray). |
| 3 | Subtitle | 76, 50, 340, 20 | `Set your defaults. You can change them from the tray.` |
| 4 | Section label | 24, 88, 392, 20 | `Default mode`. A `STATIC` created before the radios, so it names the group for screen readers. |
| 5 | Card 1 | 24, 116, 392, 185 | Radius 8, fill `card`, 1 px inset stroke `card-stroke`. |
| 5a | Radio `Timer` (`IDC_MODE_TIMER`) | card 0, 0, 392, 48 | Whole row is the hit target. Dot: 20 DIP circle at (16, 14). Label at x = 44, y = 14. |
| 5b | Segmented group (`IDC_DUR_30`, `_60`, `_120`, `_CUSTOM`) | track: card 44, 48, 332, 36 | Track radius 8, fill `track`, 1 px inset stroke `control-stroke`. Four auto-radios, each 82 × 32 at card (44 + 2 + 82·i, 50), radius 6. Labels: `30 min`, `1 hour`, `2 hours`, `Custom`. |
| 5c | Slot | card 44, 88, 332, 32 | **Fixed height, never collapses.** See §4. |
| 5d | Divider | card 1, 132, 390, 1 | `divider`. |
| 5e | Radio `Always on` (`IDC_MODE_ALWAYS`) | card 0, 133, 392, 52 | Dot at (16, 16). Label `Always on` at (44, 8). Description at (44, 28): `Stays on until you press the hotkey again.` |
| 6 | Card 2 | 24, 313, 392, 97 | Same card style. Divider at card y = 48. |
| 6a | Hotkey row (display only) | card 0, 0, 392, 48 | Label `Hotkey` at (16, 14). Keycaps right-aligned, right margin 16, 24 tall at y = 12: `Ctrl` `+` `Shift` `+` `Space`. Cap: width = text + 16, radius 4, fill `key-bg`, 1 px stroke `key-stroke`, 2 px bottom edge `key-bottom`, text 12 / 600. `+` is 12 / 400 `text3` with 4 DIP either side. Not focusable. A `STATIC` carries the text `Ctrl+Shift+Space` for screen readers. |
| 6b | `Start with Windows` (`IDC_STARTUP`) | card 0, 49, 392, 48 | Auto-checkbox painted as a switch. Whole row is the hit target. Label at (16, 14) within the row. Switch: 40 × 20, radius 10, right margin 16, centered vertically. State word `On` / `Off` (14 / 400, `text`) right-aligned 12 DIP left of the switch. |
| 7 | `Done` (`IDOK`) | 328, 430, 88, 32 | `BS_DEFPUSHBUTTON`, radius 4. Right edge is 24 from the client edge, bottom 24. |

Switch drawing: off = 1 px ring `control-strong`, fill `control-alt`, knob 12 DIP `text2` at x = 4. On = fill `accent`, no ring, knob 12 DIP `on-accent` at x = 24. Pressed: knob grows to 14 DIP.

Radio drawing: off = 20 DIP circle, 1 px ring `control-strong`, fill `control-alt`. On = 20 DIP circle fill `accent` with a 10 DIP `on-accent` center dot. Hover: fill `control-hover`. Pressed: center dot shrinks to 8 DIP.

### Tokens

| Token | Dark | Light |
|---|---|---|
| `mica` (solid fallback; Mica tints it) | `#202020` | `#F3F3F3` |
| `card` | `#2B2B2B` | `#FBFBFB` |
| `card-stroke` | `#1A1A1A` | `#E5E5E5` |
| `divider` | white 8.4% | black 5.8% |
| `text` | `#FFFFFF` | `#1B1B1B` |
| `text2` | white 78.6% | black 60.6% |
| `text3` | white 54.4% | black 44.6% |
| `text-disabled` | white 36.3% | black 36.1% |
| `control` (idle / hover / pressed) | white 6.1% / 8.4% / 3.3% | white 70% / 50% / 30% |
| `control-stroke` | white 7% | black 5.8% |
| `control-strong` (radio and switch ring) | white 54.4% | black 44.6% |
| `control-alt` | white 4.2% | black 2.2% |
| `track` (segmented) | `#262626` | `#EDEDED` |
| `thumb` (selected segment) | `#4A4A4A` + 1 px white 9% inset | `#FFFFFF` + 1 px black 10% inset + 1 DIP shadow black 18% |
| `accent` (radio, switch, caret underline, glyph) | `#FFC24B` | `#BA6D00` |
| `accent-fill` (Done) idle / hover / pressed | `#FFC24B` / `#FFCB66` / `#E9AE40` | `#A35C00` / `#8F5100` / `#7A4500` |
| `on-accent` | `#1A1A1A` | `#FFFFFF` |
| `error` | `#FF99A4` | `#C42B1C` |
| `focus` ring | `#FFFFFF` | `#1B1B1B` |

The light `accent-fill` is deliberately darker than `accent`: white on `#BA6D00` is only 3.99:1, white on `#A35C00` is 5.14:1.

Measured contrast: `Done` text 10.8:1 dark, 5.1:1 light. `text2` on `card` 9.4:1 dark, 5.8:1 light. Error text on `card` 7.0:1 dark, 5.5:1 light. Radio ring on `card` 5.3:1 dark, 3.3:1 light (graphics need 3:1). Light `accent` on `card` is 3.85:1.

Disabled controls: text `text-disabled`; the selected segment keeps its place with fill `control` and no shadow.

Focus (keyboard only, i.e. UI state `UISF_HIDEFOCUS` cleared): 2 DIP ring in `focus`. Rows (radios, switch row): ring inset −2 DIP inside the row. Segments: ring inset −1. Done: 2 DIP outside with a 2 DIP gap. The field shows its focus as the 2 DIP bottom bar in `accent`.

### Motion

Nothing animates on keyboard actions. v1 needs no animation at all. Optional (P2): switch knob slides 150 ms, `cubic-bezier(0.23, 1, 0.32, 1)`; skip it when `SPI_GETCLIENTAREAANIMATION` is false. Pressed states are instant color/size changes.

---

## 4. Behavior

### Mode and timer

- State: `mode` ∈ {timer, always}; `duration` ∈ {30, 60, 120, custom}.
- Radios `Timer` and `Always on` are one group (`WS_GROUP` on `Timer`). The four segments are a second group (`WS_GROUP` on `30 min`). The `EDIT` carries `WS_GROUP` so the segment group ends before it.
- **Mode = Always on:** the segment group is disabled (`EnableWindow(FALSE)`), the slot is blank, the field is hidden. The segment selection stays visible but dimmed, and returns when Timer is picked again.
- **Slot content** (when Timer is selected):
  - 30 / 60 / 120: caption `Turns off after 30 minutes.` / `Turns off after 1 hour.` / `Turns off after 2 hours.`
  - Custom: the field row (below).
- Slot content changes instantly. The window never resizes.

### Custom field

- Layout (inside the slot): `EDIT` frame 72 × 32 at slot (0, 0), radius 4, fill `control`, 1 px stroke `control-stroke`, 1 px bottom line `control-strong`. The native `EDIT` sits inside it at (10, 6), 52 × 20, no border. The `STATIC` `minutes` (14 / 400, `text`) sits 8 DIP right of the frame, and is created before the `EDIT` in z-order so it names the field to screen readers. An optional helper in `text2` 12 / 16 sits 8 DIP right of `minutes`.
- Frame states: focused = 2 DIP bottom bar in `accent`; hover = fill `control-hover`; invalid = 2 DIP bottom bar in `error`.
- Input: **whole minutes only**. `ES_NUMBER`, `EM_LIMITTEXT 4`. In `EN_CHANGE`, strip any non-digit characters (paste).
- **Valid: 1 to 1440** (1 minute to 24 hours).
- Helper text when valid and ≥ 60: `1 h`, `1 h 30 min`, `24 h` (`{h} h` plus ` {m} min` if m ≠ 0). Nothing under 60.
- **Invalid** (empty, `0`, or > 1440): error underline, helper becomes `Enter 1 to 1440.` in `error`, **Done is disabled**. Validation is live, on every keystroke. There is no modal or beep.
- On kill-focus and on Done, normalize leading zeros (`045` → `45`).
- Picking `Custom`: the field is enabled and prefilled with the last custom value (default `45`). **Pointer click or Space on `Custom` moves focus into the field and selects all.** Arrow-key arrival on Custom does not steal focus (Tab goes there next). Leaving Custom keeps the typed value for next time.
- The effective timer length is the preset value, or the validated custom value. If the custom value equals 30, 60 or 120, store it anyway; the UI shows the matching preset the next time it is opened.

### Done, Esc, close

| Action | Result |
|---|---|
| **Done** (click, Enter, Space on it) | Validate. Write `DefaultMode`, `TimerMinutes`, `CustomMinutes`, apply Start with Windows, set `SetupCompleted=1`, destroy the window. |
| **Esc**, caption close, Alt+F4 | Discard edits, destroy the window. On first run also set `SetupCompleted=1` so it never nags. **Start with Windows is not applied**, and nothing else is written; defaults stay implicit. |
| Enter anywhere (radio, segment, switch, field) | Same as Done (Done is the default button). Ignored while Done is disabled; the field keeps focus. |

There is no Cancel button and no "discard changes?" prompt. Nothing here is destructive.

### What the settings change

- Settings apply the **next time keep-awake is turned on**. A running session is never restarted or retimed.
- Hotkey press, off → on: Timer mode starts a timer of `TimerMinutes`; Always on mode has no timer. On → off turns it off in either mode.
- The hotkey stays registered and works while the setup window is open.

---

## 5. Keyboard and accessibility

Create controls in this order (z-order = tab order). Use `IsDialogMessageW` in the message loop and handle `DM_GETDEFID` (return `MAKELONG(IDOK, DC_HASDEFID)`).

1. `Default mode` STATIC (not a tab stop)
2. `Timer` radio, `Always on` radio (group, **one tab stop: the checked one**)
3. `30 min`, `1 hour`, `2 hours`, `Custom` radios (group, one tab stop: the checked one; skipped while disabled)
4. `minutes` STATIC, then the `EDIT` (tab stop only when Custom is selected and Timer mode)
5. `Start with Windows` checkbox
6. `Done`

Tab order as the user meets it: mode → segment → field (if Custom) → Start with Windows → Done.

- Arrow keys move and select within a radio group (native auto-radio behavior). Space toggles the checkbox and presses buttons.
- Initial focus: the checked `Timer` or `Always on` radio.
- Focus rings follow the UI-state rules above; a mouse click never shows a ring.
- Screen reader names (Narrator must read name, role, state): radios `Timer`, `Always on`, group `Default mode`; segments `30 min`, `1 hour`, `2 hours`, `Custom`; field `minutes`; checkbox `Start with Windows`; `Hotkey Ctrl+Shift+Space`.
- Hit targets: every control is at least 32 DIP tall. Rows are 48 to 52.
- **High contrast** (`SPI_GETHIGHCONTRAST` with `HCF_HIGHCONTRASTON`) (P1): no Mica, no custom tokens. Use system colors: `COLOR_WINDOW`, `COLOR_WINDOWTEXT`, `COLOR_GRAYTEXT`, `COLOR_HIGHLIGHT`, `COLOR_HIGHLIGHTTEXT`, `COLOR_BTNFACE`. Cards get a 1 px `COLOR_WINDOWTEXT` border; the selected segment uses `COLOR_HIGHLIGHT`.
- Not supported in v1: Accessibility > Text size scaling (layout is fixed DIP).

---

## 6. Theme and DPI

- Follow **`AppsUseLightTheme`** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`, DWORD, 0 = dark). Re-read on `WM_SETTINGCHANGE` with `lParam == L"ImmersiveColorSet"` and repaint once, with no animation. Update `DWMWA_USE_IMMERSIVE_DARK_MODE` at the same time. (The tray *icon* follows `SystemUsesLightTheme`; see the overlay spec.)
- Manifest: **PerMonitorV2**. On `WM_DPICHANGED`, `SetWindowPos` to the suggested rect, recreate fonts and the D2D target, and re-run layout.
- Layout checks at 100, 125, 150 and 200%: no clipped text, edges on whole pixels, no 1 px seams between the card, divider and controls.
- Drawing: per-control `ID2D1DCRenderTarget` bound to the `HDC` from `BeginPaint`, at 96 dpi, scaling every DIP by `scale` yourself (same approach as the overlay). Keep one shared `ID2D1Factory` and `IDWriteFactory`.

---

## 7. Persistence and first run

Registry, per user, no admin. Chosen over a config file because the app already reads the registry for theme, writes are atomic, and there is no path, locking or permission surface.

`HKCU\Software\KeepAwake` (MTS may rename the key; keep the shape):

| Value | Type | Meaning | Default when absent |
|---|---|---|---|
| `SetupCompleted` | DWORD | 0/1; the first-run window has been shown and dismissed | 0 |
| `DefaultMode` | DWORD | 0 = timer, 1 = always on | 0 |
| `TimerMinutes` | DWORD | Effective timer length, 1 to 1440 | 60 |
| `CustomMinutes` | DWORD | Last custom value, 1 to 1440 (prefill) | 45 |

Start with Windows is **not** stored in our key. The truth is the Run value:

- `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `KeepAwake`, `REG_SZ` = the quoted full exe path, e.g. `"C:\Users\…\keep-awake.exe"`. On: write it. Off: delete it.
- Read the Run value every time the window or menu opens; the switch always shows the registry truth. Never trust a cached copy (the user can change it in Task Manager > Startup).
- On launch, if the value exists but points at a different path, rewrite it (self-heal after the exe moves).
- On first run the switch shows **On** even though nothing is written yet; it is applied only by Done.
- Clamp invalid or out-of-range registry values to the defaults on read.

**First run:** `SetupCompleted` missing or 0 → after the tray icon and hotkey exist, show the window once (foreground, centered, focus on the checked radio). The app is already usable underneath; closing it any way sets `SetupCompleted=1`. Launching from the Run key never shows it when `SetupCompleted=1`.

**Reopen:** tray `Settings…`, or a second launch. Same window, heading `Keep Awake settings`, controls loaded from the registry.

---

## 8. Tray menu

Native `HMENU` + `TrackPopupMenuEx`. **Do not owner-draw it.** Windows 11 renders the rounded Fluent menu itself; text and row height come from the system (the mockup is illustrative). Stills: `stills/tray-menu-dark.png`, `stills/tray-menu-light.png`.

- Theme (P1): at startup call `SetPreferredAppMode(AllowDark)` (uxtheme ordinal 135) and `FlushMenuThemes` (ordinal 136) on theme change, only on builds ≥ 18362, resolved with `GetProcAddress` by ordinal. If it fails, the menu stays light. This is the only undocumented API in this spec; it must fail soft.
- Open: `NIN_SELECT` / `NIN_KEYSELECT` (left click, Enter on the icon) **toggles keep-awake**, same as the hotkey. `WM_CONTEXTMENU` opens the menu. Use `NOTIFYICON_VERSION_4`. Call `SetForegroundWindow(hwnd)` before `TrackPopupMenuEx` and post `WM_NULL` after. Use `TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN` at the anchor point from the event.
- Rebuild the menu every time it opens. Nothing is cached.

```
Awake · 42 min left              (disabled status line)
Turn off      Ctrl+Shift+Space   (default item, bold)
─────────
Default mode                  ▸
   30 minutes
 ● 1 hour
   2 hours
   Custom…
   ─────────
   Always on
 ✓ Start with Windows
Settings…
─────────
Quit Keep Awake
```

| Item | Label | Behavior |
|---|---|---|
| Status | Off: `Off`. On, no timer: `Awake until turned off`. On, timer: `Awake · {n} min left`, `Awake · {h} h {mm} min left`, or `Awake · <1 min left` (never seconds) | Grayed (`MF_GRAYED`), not selectable. Computed when the menu opens. |
| Toggle | `Turn on` when off, `Turn off` when on, then `\tCtrl+Shift+Space` | `MFS_DEFAULT` (bold). Same code path as the hotkey. The shortcut text is display only. |
| Default mode ▸ | `Default mode` | Submenu, one radio group (`CheckMenuRadioItem`): `30 minutes`, `1 hour`, `2 hours`, `Custom…`, separator, `Always on`. |
| 30 minutes / 1 hour / 2 hours | | Sets `DefaultMode=0`, `TimerMinutes` = 30 / 60 / 120. Persists immediately. Does not touch a running session. |
| Custom… | `Custom…`; when the saved value is custom, `Custom ({n} min)…` and it is the checked radio | Opens `Settings…` with `Timer` + `Custom` selected and the field focused. **Nothing is persisted from the menu; the window's Done does that.** |
| Always on | | Sets `DefaultMode=1`. Persists immediately. |
| Start with Windows | `Start with Windows` | Checkable. Toggles the Run value immediately. Reads the registry for its check state each time the menu opens. On a write failure the check does not change (the menu rebuilds from the registry next time). |
| Settings… | `Settings…` | Opens the setup window (or activates it). |
| Quit Keep Awake | `Quit Keep Awake` | Clears `ES_CONTINUOUS` (`SetThreadExecutionState(ES_CONTINUOUS)`), `NIM_DELETE`, destroys the overlay with no animation, exits. |

- While the setup window is open, `Default mode` and `Start with Windows` are grayed in the menu. This avoids two writers racing the same fields. `Turn on/off`, `Settings…` and `Quit` stay live.
- Tooltip (`NIF_TIP`, 127 chars max): `Keep Awake · off` / `Keep Awake · on until turned off` / `Keep Awake · on, 42 min left`. Update it on state change and on the once-a-minute tick, not every second.
- Menu and window never show a menu accelerator that is not real: `Ctrl+Shift+Space` is the only shortcut and it is the registered global hotkey.

---

## 9. Out of scope for v1

Editing the hotkey; hotkey conflict UI (if `RegisterHotKey` fails, MTS decides the surface, this screen does not cover it); a one-off "turn on for…" menu; per-monitor overlay choice; text-size scaling; localization (strings are English constants in one table); installer; update checks.

---

## 10. Acceptance checklist

Run each in dark and light, at 100% and 150% on at least one machine, once on Windows 10 and once on Windows 11.

**Window**
1. Fresh registry (no `HKCU\Software\KeepAwake`): launching the app shows the setup window once; tray icon and hotkey already work underneath.
2. Window is exactly 440 × 486 DIP client (check at 100%: 440 × 486 px), not resizable, no minimize or maximize button, has a taskbar button, centered on the monitor under the cursor.
3. Heading reads `Set up Keep Awake` on first run and `Keep Awake settings` when opened from the tray.
4. Windows 11 22621+: Mica shows through the window margins; Windows 10 and older 11 show the solid `mica` color. The title bar matches the theme.
5. Opening the window a second time (tray `Settings…`, or launching the exe again) focuses the existing window; there is never a second window.

**Defaults and controls**
6. Initial state: `Timer` selected, `1 hour` selected, caption `Turns off after 1 hour.`, `Start with Windows` On, Done enabled.
7. Clicking anywhere in the `Timer` or `Always on` row selects it (the row is the hit target).
8. Selecting `Always on` dims and disables the four segments (they leave the tab order) and blanks the slot; going back restores the previous segment.
9. Each preset segment updates the caption (`30 minutes`, `1 hour`, `2 hours`).
10. Clicking `Custom` shows the field prefilled `45`, selected and focused, with the 2 DIP accent underline. Arrow-key arrival on `Custom` does not move focus into the field.
11. The field accepts digits only (typing a letter does nothing; pasting `a1b2` gives `12`), at most 4 characters.
12. Values 60 and up show the helper: `90` → `1 h 30 min`, `120` → `2 h`, `1440` → `24 h`. Values under 60 show none.
13. `0`, empty, and `1441` show `Enter 1 to 1440.`, the red underline, and a disabled Done. Enter does nothing and focus stays in the field. `1` and `1440` are accepted.
14. The window never changes size when switching mode, segment or error state; nothing below the slot moves.
15. The `Hotkey` row shows `Ctrl + Shift + Space` and is not focusable or clickable.
16. The `Start with Windows` row toggles on click anywhere in the row and on Space; the `On`/`Off` word updates with it.

**Keyboard**
17. Tab order: mode radio → segment radio → field (only with Custom) → Start with Windows → Done → back to mode. Arrow keys move and select within each radio group. Shift+Tab reverses.
18. Enter from any control (not while Done is disabled) is the same as Done. Esc closes without saving.
19. Focus rings appear on keyboard navigation and not after a mouse click; the ring is visible on every control in both themes.
20. Narrator reads the names, roles and states listed in §5.

**Persistence**
21. Done writes `SetupCompleted=1`, `DefaultMode`, `TimerMinutes` and `CustomMinutes` under `HKCU\Software\KeepAwake`, and the window closes; the app keeps running.
22. Done with `Start with Windows` On writes `Run\KeepAwake` (quoted exe path); Off deletes it. Relaunching the app shows the switch matching the registry.
23. First run, then Esc: `SetupCompleted=1`, **no** Run value written, and the window does not appear on the next launch.
24. Change the Run value in Task Manager > Startup; reopening shows the new state.
25. Reopen after a custom `95` was saved: `Custom` is selected with `95` and the helper `1 h 35 min`. A saved `60` reopens as `1 hour`.
26. Hotkey with Timer 1 h starts a 1 h timer with the ring; with `Always on` it turns on with no timer. A running session is not changed by saving settings.

**Theme and DPI**
27. Switching the Windows app theme while the window is open repaints it to the new theme with no restart and no animation.
28. Dragging the window between 100% and 150% monitors keeps the layout intact: no clipped text, crisp 1 px strokes, controls aligned to the cards.
29. High contrast mode: system colors, readable, all states distinguishable.

**Tray menu**
30. Right-click opens the menu: status line, toggle, `Default mode ▸`, `Start with Windows`, `Settings…`, `Quit Keep Awake`, as in the layout above. Left click toggles keep-awake.
31. The status line and the toggle label reflect the real state each time the menu opens, including `Awake · <1 min left`.
32. `Default mode` shows exactly one radio checked (the saved value). Picking an item persists immediately and moves the radio; no window opens, and a running session is unchanged.
33. `Custom…` opens `Settings…` on Timer + Custom with the field focused and nothing written until Done.
34. `Start with Windows` in the menu toggles the Run value immediately and its check matches Task Manager.
35. While the setup window is open, `Default mode` and `Start with Windows` are grayed.
36. `Quit Keep Awake` releases the awake state (display can sleep again), removes the tray icon, and exits with no overlay animation.
37. The menu follows the app theme on Windows 11 (dark/light) and falls back to light with no crash if the undocumented dark-menu calls are unavailable.
