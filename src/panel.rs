//! Hover pill and click-to-expand panel. Independent of the Daybreak timeline.

use crate::tween::{bezier, lerp};

pub const ANCHOR_X: f32 = 260.0;
pub const ANCHOR_Y: f32 = 84.0;
pub const DISC_CX: f32 = 246.0;
pub const DISC_CY: f32 = 70.0;
pub const REST: f32 = 20.0;
pub const PILL_H: f32 = 28.0;
pub const MARK: f32 = 28.0;
pub const GAP: f32 = 8.0;
pub const REST_INSET: f32 = 4.0;
pub const PANEL_W: f32 = 248.0;
pub const PANEL_H: f32 = 72.0;
pub const PANEL_R: f32 = 14.0;
pub const HIT_REST: f32 = 36.0;
pub const HIT_OUTSET: f32 = 4.0;

pub const EASE_OUT: [f32; 4] = [0.23, 1.0, 0.32, 1.0];
pub const EASE_IN_OUT: [f32; 4] = [0.77, 0.0, 0.175, 1.0];
pub const EASE_CSS: [f32; 4] = [0.25, 0.1, 0.25, 1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    None,
    M15,
    M30,
    M60,
    Inf,
    Off,
    Mark,
    Panel,
}

impl Control {
    pub fn minutes(self) -> Option<u32> {
        match self {
            Self::M15 => Some(15),
            Self::M30 => Some(30),
            Self::M60 => Some(60),
            _ => None,
        }
    }

    pub fn is_timer(self) -> bool {
        matches!(self, Self::M15 | Self::M30 | Self::M60 | Self::Inf)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panel {
    pub reveal: f32,
    pub label: f32,
    pub open_w: f32,
    pub open_h: f32,
    pub surface: f32,
    pub content: f32,
    pub pill_label: f32,
    pub press: f32,
    pub hover: f32,
    pub ghost: f32,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            reveal: 0.0,
            label: 0.0,
            open_w: 0.0,
            open_h: 0.0,
            surface: 0.0,
            content: 0.0,
            pill_label: 1.0,
            press: 1.0,
            hover: 0.0,
            ghost: 0.0,
        }
    }
}

impl Panel {
    pub fn get(self, slot: Slot) -> f32 {
        match slot {
            Slot::Reveal => self.reveal,
            Slot::Label => self.label,
            Slot::OpenW => self.open_w,
            Slot::OpenH => self.open_h,
            Slot::Surface => self.surface,
            Slot::Content => self.content,
            Slot::PillLabel => self.pill_label,
            Slot::Press => self.press,
            Slot::Hover => self.hover,
            Slot::Ghost => self.ghost,
        }
    }

    pub fn set(&mut self, slot: Slot, value: f32) {
        match slot {
            Slot::Reveal => self.reveal = value,
            Slot::Label => self.label = value,
            Slot::OpenW => self.open_w = value,
            Slot::OpenH => self.open_h = value,
            Slot::Surface => self.surface = value,
            Slot::Content => self.content = value,
            Slot::PillLabel => self.pill_label = value,
            Slot::Press => self.press = value,
            Slot::Hover => self.hover = value,
            Slot::Ghost => self.ghost = value,
        }
    }

    pub fn open(self) -> bool {
        self.open_w > 0.02 || self.open_h > 0.02 || self.content > 0.02 || self.ghost > 0.02
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Reveal,
    Label,
    OpenW,
    OpenH,
    Surface,
    Content,
    PillLabel,
    Press,
    Hover,
    Ghost,
}

#[derive(Clone, Copy, Debug)]
pub struct Track {
    pub slot: Slot,
    pub to: f32,
    pub delay: f32,
    pub dur: f32,
    pub ease: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct Timeline {
    pub duration: f32,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
}

pub fn primary_label(until_off: bool, remaining_ms: u64) -> String {
    if until_off {
        return "∞".into();
    }
    if remaining_ms < 60_000 {
        return "<1m".into();
    }
    let n = (remaining_ms as f64 / 60_000.0).ceil() as u32;
    if n < 60 {
        return format!("{n}m");
    }
    let h = n / 60;
    let m = n % 60;
    if m == 0 {
        format!("{h}h")
    } else {
        format!("{h}h {m}m")
    }
}

pub fn label_size(text: &str) -> f32 {
    if text == "∞" {
        15.0
    } else {
        12.0
    }
}

pub fn pill_width(text_dip: f32) -> f32 {
    MARK + GAP * 2.0 + text_dip.ceil()
}

pub fn pill_rect(reveal: f32, pill_w: f32) -> Rect {
    let h = lerp(REST, PILL_H, reveal);
    let w = lerp(REST, pill_w, reveal);
    let right = lerp(ANCHOR_X - REST_INSET, ANCHOR_X, reveal);
    let bottom = lerp(ANCHOR_Y - REST_INSET, ANCHOR_Y, reveal);
    Rect {
        x: right - w,
        y: bottom - h,
        w,
        h,
        r: h * 0.5,
    }
}

pub fn container(reveal: f32, pill_w: f32, open_w: f32, open_h: f32) -> Rect {
    let pill = pill_rect(reveal, pill_w);
    let px = ANCHOR_X - PANEL_W;
    let py = ANCHOR_Y - PANEL_H;
    let x = lerp(pill.x, px, open_w);
    let y = lerp(pill.y, py, open_h);
    let x1 = lerp(pill.x + pill.w, ANCHOR_X, open_w);
    let y1 = lerp(pill.y + pill.h, ANCHOR_Y, open_h);
    let h = y1 - y;
    Rect {
        x,
        y,
        w: x1 - x,
        h,
        r: (h * 0.5).min(PANEL_R),
    }
}

pub fn panel_rect() -> Rect {
    Rect {
        x: ANCHOR_X - PANEL_W,
        y: ANCHOR_Y - PANEL_H,
        w: PANEL_W,
        h: PANEL_H,
        r: PANEL_R,
    }
}

pub fn track_rect() -> Rect {
    let panel = panel_rect();
    Rect {
        x: panel.x + 8.0,
        y: panel.y + 8.0,
        w: 156.0,
        h: 32.0,
        r: 6.0,
    }
}

pub fn item_rect(index: u32) -> Rect {
    let track = track_rect();
    Rect {
        x: track.x + 2.0 + index as f32 * 38.0,
        y: track.y + 2.0,
        w: 38.0,
        h: 28.0,
        r: 4.0,
    }
}

pub fn off_rect() -> Rect {
    let panel = panel_rect();
    Rect {
        x: panel.x + 172.0,
        y: panel.y + 8.0,
        w: 68.0,
        h: 32.0,
        r: 6.0,
    }
}

pub fn footer_x() -> f32 {
    DISC_CX - 14.0 - GAP
}

pub fn hit_rest(x: f32, y: f32) -> bool {
    let dx = x - DISC_CX;
    let dy = y - DISC_CY;
    dx * dx + dy * dy <= (HIT_REST * 0.5) * (HIT_REST * 0.5)
}

pub fn hit_pill(x: f32, y: f32, pill_w: f32) -> bool {
    let w = pill_w + HIT_OUTSET * 2.0;
    let h = PILL_H + HIT_OUTSET * 2.0;
    let right = ANCHOR_X + HIT_OUTSET;
    let bottom = ANCHOR_Y + HIT_OUTSET;
    in_round(right - w, bottom - h, w, h, h * 0.5, x, y)
}

pub fn hit_control(x: f32, y: f32) -> Control {
    let panel = panel_rect();
    if !in_round(panel.x, panel.y, panel.w, panel.h, panel.r, x, y) {
        return Control::None;
    }
    for (index, control) in timers().into_iter().enumerate() {
        if in_box(item_rect(index as u32), x, y) {
            return control;
        }
    }
    if in_box(off_rect(), x, y) {
        return Control::Off;
    }
    let dx = x - DISC_CX;
    let dy = y - DISC_CY;
    if dx * dx + dy * dy <= 14.0 * 14.0 {
        return Control::Mark;
    }
    Control::Panel
}

pub fn label_room(pill: Rect, text_dip: f32) -> f32 {
    // expand-draw.js: fade across (gap.iconText - capClear). A settled pill is
    // sized so `extra` is at least that span, and the label is then fully on.
    let cap_clear = 3.0;
    let extra = (pill.w - pill.h) - (text_dip + GAP + cap_clear);
    if extra <= 0.0 {
        0.0
    } else {
        (extra / (GAP - cap_clear)).clamp(0.0, 1.0)
    }
}

fn in_box(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.x && y >= rect.y && x < rect.x + rect.w && y < rect.y + rect.h
}

fn in_round(x: f32, y: f32, w: f32, h: f32, r: f32, px: f32, py: f32) -> bool {
    if px < x || py < y || px >= x + w || py >= y + h {
        return false;
    }
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r
}

pub fn sample(origin: &Panel, tracks: &[Track], t_ms: f32) -> Panel {
    let mut panel = *origin;
    for track in tracks {
        let local = t_ms - track.delay;
        if local < 0.0 {
            continue;
        }
        let k = if track.dur <= 0.0 {
            1.0
        } else {
            (local / track.dur).clamp(0.0, 1.0)
        };
        let eased = bezier(
            track.ease[0],
            track.ease[1],
            track.ease[2],
            track.ease[3],
            k,
        );
        panel.set(track.slot, lerp(origin.get(track.slot), track.to, eased));
    }
    panel
}

fn track(slot: Slot, to: f32, delay: f32, dur: f32, ease: [f32; 4]) -> Track {
    Track {
        slot,
        to,
        delay,
        dur,
        ease,
    }
}

fn finish(tracks: Vec<Track>) -> Timeline {
    let duration = tracks.iter().map(|t| t.delay + t.dur).fold(0.0, f32::max);
    Timeline { duration, tracks }
}

fn scaled(distance: f32, reversal: bool, tracks: Vec<Track>) -> Timeline {
    let k = distance.clamp(0.0, 1.0);
    if k <= 0.001 {
        return finish(vec![]);
    }
    let tracks = tracks
        .into_iter()
        .map(|t| {
            let ease = if reversal
                && matches!(
                    t.slot,
                    Slot::OpenW | Slot::OpenH | Slot::Surface | Slot::Reveal
                ) {
                EASE_IN_OUT
            } else {
                t.ease
            };
            let dur = if t.dur <= 0.0 {
                0.0
            } else {
                (t.dur * k).round().max(60.0)
            };
            Track {
                delay: (t.delay * k).round(),
                dur,
                ease,
                ..t
            }
        })
        .collect();
    finish(tracks)
}

fn moving(value: f32) -> bool {
    value > 0.001 && value < 0.999
}

fn reversing(origin: &Panel) -> bool {
    moving(origin.open_w) || moving(origin.open_h) || moving(origin.reveal)
}

/// Settled rest, pill, and panel edges snap to device pixels. Moving edges do not.
pub fn shape_settled(reveal: f32, open_w: f32, open_h: f32) -> bool {
    !moving(reveal) && !moving(open_w) && !moving(open_h)
}

pub fn device_px(dip: f32, scale: f32, settled: bool) -> f32 {
    let px = dip * scale;
    if settled {
        px.round()
    } else {
        px
    }
}

pub fn reveal_in(origin: &Panel, reduced: bool) -> Timeline {
    if reduced {
        return finish(vec![
            track(Slot::Reveal, 1.0, 0.0, 0.0, EASE_OUT),
            track(Slot::Label, 1.0, 0.0, 100.0, EASE_CSS),
        ]);
    }
    scaled(
        1.0 - origin.reveal,
        moving(origin.reveal),
        vec![
            track(Slot::Reveal, 1.0, 0.0, 120.0, EASE_OUT),
            track(Slot::Label, 1.0, 0.0, 120.0, EASE_OUT),
        ],
    )
}

pub fn reveal_out(origin: &Panel, reduced: bool) -> Timeline {
    if reduced {
        return finish(vec![
            track(Slot::Label, 0.0, 0.0, 80.0, EASE_CSS),
            track(Slot::Reveal, 0.0, 80.0, 0.0, EASE_OUT),
        ]);
    }
    scaled(
        origin.reveal,
        moving(origin.reveal),
        vec![
            track(Slot::Label, 0.0, 0.0, 40.0, EASE_OUT),
            track(Slot::Reveal, 0.0, 40.0, 100.0, EASE_OUT),
        ],
    )
}

pub fn hover_in(origin: &Panel) -> Timeline {
    scaled(
        1.0 - origin.hover,
        false,
        vec![track(Slot::Hover, 1.0, 0.0, 100.0, EASE_CSS)],
    )
}

pub fn hover_out(origin: &Panel) -> Timeline {
    scaled(
        origin.hover,
        false,
        vec![track(Slot::Hover, 0.0, 0.0, 150.0, EASE_CSS)],
    )
}

pub fn press_down(origin: &Panel) -> Timeline {
    scaled(
        (0.96 - origin.press).abs(),
        false,
        vec![track(Slot::Press, 0.96, 0.0, 100.0, EASE_OUT)],
    )
}

pub fn press_up(origin: &Panel) -> Timeline {
    scaled(
        (1.0 - origin.press).abs(),
        false,
        vec![track(Slot::Press, 1.0, 0.0, 160.0, EASE_OUT)],
    )
}

pub fn expand(origin: &Panel, reduced: bool) -> Timeline {
    if reduced {
        return finish(vec![
            track(Slot::Reveal, 1.0, 0.0, 0.0, EASE_OUT),
            track(Slot::Ghost, 1.0, 0.0, 100.0, EASE_CSS),
            track(Slot::Content, 1.0, 0.0, 100.0, EASE_CSS),
            track(Slot::PillLabel, 0.0, 0.0, 100.0, EASE_CSS),
            track(Slot::Surface, 1.0, 100.0, 0.0, EASE_OUT),
            track(Slot::OpenW, 1.0, 100.0, 0.0, EASE_OUT),
            track(Slot::OpenH, 1.0, 100.0, 0.0, EASE_OUT),
        ]);
    }
    scaled(
        1.0 - origin.open_w,
        reversing(origin),
        vec![
            track(Slot::OpenW, 1.0, 0.0, 180.0, EASE_OUT),
            track(Slot::OpenH, 1.0, 0.0, 180.0, EASE_OUT),
            track(Slot::Surface, 1.0, 0.0, 180.0, EASE_OUT),
            track(Slot::Reveal, 1.0, 0.0, 180.0, EASE_OUT),
            track(Slot::PillLabel, 0.0, 0.0, 60.0, EASE_OUT),
            track(Slot::Content, 1.0, 30.0, 120.0, EASE_OUT),
            track(Slot::Press, 1.0, 0.0, 180.0, EASE_OUT),
            track(Slot::Ghost, 0.0, 0.0, 0.0, EASE_OUT),
        ],
    )
}

pub fn collapse(origin: &Panel, to_pill: bool, reduced: bool) -> Timeline {
    let to = if to_pill { 1.0 } else { 0.0 };
    if reduced {
        return finish(vec![
            track(Slot::OpenW, 0.0, 0.0, 0.0, EASE_OUT),
            track(Slot::OpenH, 0.0, 0.0, 0.0, EASE_OUT),
            track(Slot::Surface, 0.0, 0.0, 0.0, EASE_OUT),
            track(Slot::Reveal, to, 0.0, 0.0, EASE_OUT),
            track(Slot::Label, to, 0.0, 0.0, EASE_OUT),
            track(Slot::Ghost, 0.0, 0.0, 80.0, EASE_CSS),
            track(Slot::Content, 0.0, 0.0, 80.0, EASE_CSS),
            track(Slot::PillLabel, 1.0, 0.0, 80.0, EASE_CSS),
        ]);
    }
    scaled(
        origin.open_w.max(origin.open_h),
        reversing(origin),
        vec![
            track(Slot::Content, 0.0, 0.0, 60.0, EASE_OUT),
            track(Slot::OpenW, 0.0, 0.0, 140.0, EASE_OUT),
            track(Slot::OpenH, 0.0, 0.0, 140.0, EASE_OUT),
            track(Slot::Surface, 0.0, 0.0, 140.0, EASE_OUT),
            track(Slot::Reveal, to, 0.0, 140.0, EASE_OUT),
            track(Slot::Label, to, 0.0, 60.0, EASE_OUT),
            track(Slot::PillLabel, 1.0, 80.0, 60.0, EASE_OUT),
            track(Slot::Ghost, 0.0, 0.0, 0.0, EASE_OUT),
        ],
    )
}

pub fn timers() -> [Control; 4] {
    [Control::M15, Control::M30, Control::M60, Control::Inf]
}

pub fn tab_next(focus: Control, shift: bool) -> Control {
    if shift {
        if focus.is_timer() || focus == Control::None {
            Control::Mark
        } else if focus == Control::Off {
            Control::M15
        } else {
            Control::Off
        }
    } else if focus.is_timer() || focus == Control::None {
        Control::Off
    } else if focus == Control::Off {
        Control::Mark
    } else {
        Control::M15
    }
}

pub fn rove(focus: Control, next: bool) -> Control {
    let order = timers();
    let index = order.iter().position(|item| *item == focus);
    match (index, next) {
        (Some(i), true) => order[(i + 1) % order.len()],
        (Some(0), false) | (None, false) => order[order.len() - 1],
        (Some(i), false) => order[i - 1],
        (None, true) => order[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_the_footer_formatter() {
        assert_eq!(primary_label(true, 0), "∞");
        assert_eq!(primary_label(false, 30_000), "<1m");
        assert_eq!(primary_label(false, 24 * 60_000), "24m");
        assert_eq!(primary_label(false, 60 * 60_000), "1h");
        assert_eq!(primary_label(false, 65 * 60_000), "1h 5m");
    }

    #[test]
    fn pill_is_content_sized_and_the_disc_stays_put() {
        let pill = pill_rect(1.0, pill_width(26.1));
        assert_eq!(pill.w, 28.0 + 16.0 + 27.0);
        assert_eq!(pill.h, 28.0);
        let rest = pill_rect(0.0, pill.w);
        assert!((rest.w - 20.0).abs() < 0.01);
        let center = |rect: Rect| (rect.x + rect.w - rect.h * 0.5, rect.y + rect.h * 0.5);
        let (rx, ry) = center(rest);
        let (px, py) = center(pill);
        assert!((rx - DISC_CX).abs() < 0.01 && (ry - DISC_CY).abs() < 0.01);
        assert!((px - DISC_CX).abs() < 0.01 && (py - DISC_CY).abs() < 0.01);
    }

    #[test]
    fn gap_is_eight_and_the_hit_follows_the_pill() {
        let text = 26.1_f32;
        let width = pill_width(text);
        assert_eq!(GAP, 8.0);
        let mid_y = ANCHOR_Y - PILL_H * 0.5;
        assert!(hit_pill(ANCHOR_X - 1.0, mid_y, width));
        assert!(!hit_pill(ANCHOR_X + HIT_OUTSET + 2.0, mid_y, width));
        assert!(!hit_pill(ANCHOR_X - width - HIT_OUTSET - 2.0, mid_y, width));
        assert!(hit_rest(DISC_CX, DISC_CY));
        assert!(!hit_rest(DISC_CX - 19.0, DISC_CY));
    }

    #[test]
    fn container_grows_from_the_live_pill() {
        let open = container(1.0, 71.0, 1.0, 1.0);
        assert_eq!(open.w, PANEL_W);
        assert_eq!(open.h, PANEL_H);
        assert!((open.x + open.w - ANCHOR_X).abs() < 0.01);
        let mid = container(1.0, 71.0, 0.0, 0.0);
        let pill = pill_rect(1.0, 71.0);
        assert!((mid.x - pill.x).abs() < 0.01 && (mid.w - pill.w).abs() < 0.01);
    }

    #[test]
    fn reveal_and_collapse_timelines() {
        let origin = Panel::default();
        let shown = sample(&origin, &reveal_in(&origin, false).tracks, 120.0);
        assert!(shown.reveal > 0.99);
        let reduced = reveal_in(&origin, true);
        let snapped = sample(&origin, &reduced.tracks, 0.0);
        assert_eq!(snapped.reveal, 1.0);
        assert!(snapped.label < 0.01);
        let open = Panel {
            reveal: 1.0,
            label: 1.0,
            open_w: 1.0,
            open_h: 1.0,
            surface: 1.0,
            content: 1.0,
            ghost: 1.0,
            ..Panel::default()
        };
        let gone = sample(&open, &collapse(&open, false, true).tracks, 80.0);
        assert!(gone.open_w < 0.01 && gone.ghost < 0.01 && gone.reveal < 0.01);
    }

    #[test]
    fn expand_from_rest_eases_out_and_a_mid_reveal_reverses() {
        let fresh = expand(&Panel::default(), false);
        let open = fresh
            .tracks
            .iter()
            .find(|track| track.slot == Slot::OpenW)
            .unwrap();
        assert_eq!(open.ease, EASE_OUT);
        assert!((open.dur - 180.0).abs() < 0.01);
        let mid = Panel {
            reveal: 0.4,
            ..Panel::default()
        };
        let reversing = expand(&mid, false);
        let open = reversing
            .tracks
            .iter()
            .find(|track| track.slot == Slot::OpenW)
            .unwrap();
        assert_eq!(open.ease, EASE_IN_OUT);
        let hovered = Panel {
            reveal: 1.0,
            label: 1.0,
            ..Panel::default()
        };
        let timeline = expand(&hovered, false);
        let frame = sample(&hovered, &timeline.tracks, 40.0);
        let shape = container(frame.reveal, 71.0, frame.open_w, frame.open_h);
        assert!(shape.w > 71.0 && shape.w < PANEL_W);
        assert!(!shape_settled(frame.reveal, frame.open_w, frame.open_h));
        assert!((device_px(shape.x, 1.0, false) - shape.x).abs() < 1e-4);
        assert!((device_px(shape.x, 1.5, true) - (shape.x * 1.5).round()).abs() < 1e-4);
        let mut width = shape.w;
        for t in [56.0, 72.0, 88.0] {
            let next = sample(&hovered, &timeline.tracks, t);
            let grown = container(next.reveal, 71.0, next.open_w, next.open_h).w;
            assert!(grown > width + 0.25, "t={t} grew {width} -> {grown}");
            width = grown;
        }
    }

    #[test]
    fn settled_pill_label_is_fully_revealed() {
        let text = 26.1;
        let pill = pill_rect(1.0, pill_width(text));
        assert!((pill.w - 71.0).abs() < 0.01);
        assert_eq!(label_room(pill, text), 1.0);
        let tight = pill_rect(0.2, pill.w);
        assert_eq!(label_room(tight, text), 0.0);
    }

    #[test]
    fn expand_ease_matches_the_30ms_sizes() {
        let origin = Panel {
            reveal: 1.0,
            label: 1.0,
            pill_label: 1.0,
            ..Panel::default()
        };
        let timeline = expand(&origin, false);
        // Rounded targets from cubic-bezier(0.23, 1, 0.32, 1) over 180 ms,
        // starting at the 71x28 pill. The continuous rect is checked underneath.
        let expect = [
            (30.0, 177.59, 54.50, 0.0, 0.034),
            (60.0, 226.21, 66.58, 0.775, 0.0),
            (90.0, 241.98, 70.50, 0.966, 0.0),
            (120.0, 246.72, 71.68, 0.997, 0.0),
            (150.0, 247.88, 71.97, 1.0, 0.0),
            (180.0, 248.00, 72.00, 1.0, 0.0),
        ];
        for (t, width, height, content, pill_label) in expect {
            let frame = sample(&origin, &timeline.tracks, t);
            let shape = container(frame.reveal, 71.0, frame.open_w, frame.open_h);
            assert!(
                (shape.w - width).abs() < 0.08 && (shape.h - height).abs() < 0.08,
                "t={t} size {:.2}x{:.2}, expected {width}x{height}",
                shape.w,
                shape.h
            );
            assert!(
                (frame.content - content).abs() < 0.01,
                "t={t} content {} expected {content}",
                frame.content
            );
            assert!(
                (frame.pill_label - pill_label).abs() < 0.01,
                "t={t} pill_label {} expected {pill_label}",
                frame.pill_label
            );
            assert!((frame.label - 1.0).abs() < 0.001);
        }
    }
}
