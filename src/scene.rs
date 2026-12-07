//! Overlay geometry. One renderer, switched by `direction`, `mark.type`, and
//! `progress.type` in `assets/overlay-geometry.json`.

use serde::Deserialize;

use crate::tween::{bezier, lerp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Daybreak,
    Readout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Sunrise,
    Dot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressKind {
    Ring,
    Bar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub fn from_bytes(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            r: lerp(self.r, other.r, t),
            g: lerp(self.g, other.g, t),
            b: lerp(self.b, other.b, t),
            a: lerp(self.a, other.a, t),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub dy: f32,
    pub std_dev: f32,
    pub color: Color,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub surface: Color,
    pub hairline: Color,
    pub text: Color,
    pub accent: Color,
    pub warn: Color,
    pub track: Color,
    pub shadows: Vec<Shadow>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pill {
    pub height: f32,
    pub width_compact: f32,
    pub width_expanded: f32,
    pub right_edge: f32,
    pub top: f32,
    pub radius: f32,
    pub origin_x: f32,
    pub origin_y: f32,
}

impl Pill {
    pub fn width(self, expand: f32) -> f32 {
        self.width_compact + (self.width_expanded - self.width_compact) * expand
    }

    pub fn left(self, expand: f32) -> f32 {
        self.right_edge - self.width(expand)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub angle_deg: f32,
    pub r0: f32,
    pub r1: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sunrise {
    pub disc_x: f32,
    pub disc_y: f32,
    pub sun_dx: f32,
    pub sun_dy: f32,
    pub dome_radius: f32,
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_w: f32,
    pub clip_h: f32,
    pub horizon_x: f32,
    pub horizon_y: f32,
    pub horizon_w: f32,
    pub horizon_h: f32,
    pub horizon_radius: f32,
    pub rays: Vec<Ray>,
    pub ray_width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub offset_x: f32,
    pub center_y: f32,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub radius: f32,
    pub stroke: f32,
    pub start_angle_deg: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Formats {
    pub idle: Option<String>,
    pub minutes: String,
    pub under_one: String,
    pub hours_minutes: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub font: String,
    pub weight: i32,
    pub size_dip: f32,
    pub tabular: bool,
    pub align_center: bool,
    pub x_from_pill_left: f32,
    pub center_in_left_of_mark: bool,
    pub center_y: f32,
    pub formats: Formats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueId {
    PillOpacity,
    PillScale,
    Expand,
    AccentMix,
    LabelOpacity,
    Progress,
    ProgressAlpha,
    SunDy,
    HorizonScaleX,
    RaysOpacity,
    RayOffset,
    MarkScale,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values {
    pub pill_opacity: f32,
    pub pill_scale: f32,
    pub expand: f32,
    pub accent_mix: f32,
    pub label_opacity: f32,
    pub progress: f32,
    pub progress_alpha: f32,
    pub sun_dy: f32,
    pub horizon_scale_x: f32,
    pub rays_opacity: f32,
    pub ray_offset: f32,
    pub mark_scale: f32,
}

impl Values {
    pub fn get(self, id: ValueId) -> f32 {
        match id {
            ValueId::PillOpacity => self.pill_opacity,
            ValueId::PillScale => self.pill_scale,
            ValueId::Expand => self.expand,
            ValueId::AccentMix => self.accent_mix,
            ValueId::LabelOpacity => self.label_opacity,
            ValueId::Progress => self.progress,
            ValueId::ProgressAlpha => self.progress_alpha,
            ValueId::SunDy => self.sun_dy,
            ValueId::HorizonScaleX => self.horizon_scale_x,
            ValueId::RaysOpacity => self.rays_opacity,
            ValueId::RayOffset => self.ray_offset,
            ValueId::MarkScale => self.mark_scale,
        }
    }

    pub fn set(&mut self, id: ValueId, value: f32) {
        match id {
            ValueId::PillOpacity => self.pill_opacity = value,
            ValueId::PillScale => self.pill_scale = value,
            ValueId::Expand => self.expand = value,
            ValueId::AccentMix => self.accent_mix = value,
            ValueId::LabelOpacity => self.label_opacity = value,
            ValueId::Progress => self.progress = value,
            ValueId::ProgressAlpha => self.progress_alpha = value,
            ValueId::SunDy => self.sun_dy = value,
            ValueId::HorizonScaleX => self.horizon_scale_x = value,
            ValueId::RaysOpacity => self.rays_opacity = value,
            ValueId::RayOffset => self.ray_offset = value,
            ValueId::MarkScale => self.mark_scale = value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Endpoint {
    Num(f32),
    Current,
    Remaining,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub value: ValueId,
    pub from: Endpoint,
    pub to: Endpoint,
    pub delay_ms: f32,
    pub duration_ms: f32,
    pub ease: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub duration_ms: f32,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timelines {
    pub on: Timeline,
    pub off: Timeline,
    pub timer_start: Timeline,
    pub timer_tick: Timeline,
    pub timer_cancel: Timeline,
    pub warn: Timeline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub direction: Direction,
    pub canvas_w: f32,
    pub canvas_h: f32,
    pub expand: bool,
    pub offset_x: f32,
    pub offset_y: f32,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub inset_right: f32,
    pub inset_bottom: f32,
    pub past_work: f32,
    pub pill: Pill,
    pub mark: MarkKind,
    pub sunrise: Sunrise,
    pub dot: Dot,
    pub progress: ProgressKind,
    pub ring: Ring,
    pub bar: Bar,
    pub label: Label,
    pub dark: Theme,
    pub light: Theme,
    pub hidden: Values,
    pub idle: Values,
    pub timelines: Timelines,
}

impl Geometry {
    pub fn theme(&self, light: bool) -> &Theme {
        if light {
            &self.light
        } else {
            &self.dark
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct PlaceInput {
    pub work_left: i32,
    #[allow(dead_code)]
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub monitor_left: i32,
    pub monitor_right: i32,
    pub monitor_bottom: i32,
    pub autohide: bool,
    pub canvas_w: f32,
    pub canvas_h: f32,
    pub past_work: f32,
    pub scale: f32,
}

pub fn place(input: &PlaceInput) -> Placement {
    let scale = if input.scale > 0.0 { input.scale } else { 1.0 };
    let w = (input.canvas_w * scale).round() as i32;
    let h = (input.canvas_h * scale).round() as i32;
    // Canvas formula, same for Daybreak and the expand window:
    // origin_x = work.right - (canvas.w - canvasRightPastWorkDIP)
    // origin_y = work.bottom - canvas.h
    // The expand anchor then shares the Daybreak pill's bottom-right corner.
    let past = (input.past_work * scale).round() as i32;
    let x = input.work_right - (w - past);
    let y = input.work_bottom - h;
    let bottom_delta = input.monitor_bottom - input.work_bottom;
    let side = input.work_left != input.monitor_left || input.work_right != input.monitor_right;
    let floor = if input.autohide && bottom_delta == 0 && !side {
        (48.0 * scale).round() as i32
    } else {
        0
    };
    Placement {
        x,
        y: y - floor,
        w: w.max(1),
        h: h.max(1),
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn label_text(formats: &Formats, timer_active: bool, remaining_ms: u64) -> Option<String> {
    if !timer_active {
        return formats.idle.clone();
    }
    let sec = remaining_ms as f32 / 1000.0;
    if sec < 60.0 {
        return Some(formats.under_one.clone());
    }
    let n = (sec / 60.0).ceil() as u32;
    if n >= 60 {
        if let Some(fmt) = &formats.hours_minutes {
            let h = n / 60;
            let mm = n % 60;
            return Some(
                fmt.replace("{h}", &h.to_string())
                    .replace("{mm}", &format!("{mm:02}")),
            );
        }
    }
    Some(formats.minutes.replace("{n}", &n.to_string()))
}

pub fn play(origin: &Values, timeline: &Timeline, t_ms: f32, remaining: f32) -> Values {
    let mut values = *origin;
    for track in &timeline.tracks {
        let from = endpoint(track.from, origin, track.value, remaining);
        let to = endpoint(track.to, origin, track.value, remaining);
        let local = t_ms - track.delay_ms;
        let k = if track.duration_ms <= 0.0 {
            1.0
        } else {
            (local / track.duration_ms).clamp(0.0, 1.0)
        };
        let eased = bezier(
            track.ease[0],
            track.ease[1],
            track.ease[2],
            track.ease[3],
            k,
        );
        values.set(track.value, lerp(from, to, eased));
    }
    values
}

pub fn snap_tracks(origin: &Values, timeline: &Timeline, remaining: f32) -> Values {
    play(origin, timeline, timeline.duration_ms.max(0.0), remaining)
}

pub fn from_current(mut timeline: Timeline) -> Timeline {
    for track in &mut timeline.tracks {
        if matches!(track.from, Endpoint::Num(_)) {
            track.from = Endpoint::Current;
        }
    }
    timeline
}

pub fn retarget_progress(timeline: &Timeline, to: f32) -> Timeline {
    let mut copy = timeline.clone();
    for track in &mut copy.tracks {
        if track.value == ValueId::Progress {
            if let Endpoint::Num(_) = track.to {
                track.to = Endpoint::Num(to);
            }
        }
    }
    copy
}

pub fn reduced_on() -> Timeline {
    Timeline {
        duration_ms: 150.0,
        tracks: vec![opacity_track(0.0, 1.0, 150.0)],
    }
}

pub fn reduced_off() -> Timeline {
    Timeline {
        duration_ms: 100.0,
        tracks: vec![Track {
            value: ValueId::PillOpacity,
            from: Endpoint::Current,
            to: Endpoint::Num(0.0),
            delay_ms: 0.0,
            duration_ms: 100.0,
            ease: [0.0, 0.0, 1.0, 1.0],
        }],
    }
}

fn opacity_track(from: f32, to: f32, ms: f32) -> Track {
    Track {
        value: ValueId::PillOpacity,
        from: Endpoint::Num(from),
        to: Endpoint::Num(to),
        delay_ms: 0.0,
        duration_ms: ms,
        ease: [0.0, 0.0, 1.0, 1.0],
    }
}

fn endpoint(end: Endpoint, origin: &Values, id: ValueId, remaining: f32) -> f32 {
    match end {
        Endpoint::Num(n) => n,
        Endpoint::Current => origin.get(id),
        Endpoint::Remaining => remaining,
    }
}

pub fn shipped() -> Result<Geometry, String> {
    let mut geometry = parse(include_str!("../assets/overlay-geometry.json"))?;
    let expand: ExpandFile =
        serde_json::from_str(include_str!("../assets/overlay-geometry.expand.json"))
            .map_err(|err| err.to_string())?;
    geometry.expand = true;
    geometry.canvas_w = expand.canvas.w;
    geometry.canvas_h = expand.canvas.h;
    geometry.offset_x = expand.daybreak_offset.x;
    geometry.offset_y = expand.daybreak_offset.y;
    geometry.anchor_x = expand.anchor.x;
    geometry.anchor_y = expand.anchor.y;
    geometry.inset_right = expand.placement.pill_inset_right;
    geometry.inset_bottom = expand.placement.pill_inset_bottom;
    geometry.past_work = expand.placement.canvas_right_past_work;
    let corner_x = geometry.pill.right_edge + geometry.offset_x;
    let corner_y = geometry.pill.top + geometry.pill.height + geometry.offset_y;
    if (corner_x - geometry.anchor_x).abs() > 0.01
        || (corner_y - geometry.anchor_y).abs() > 0.01
        || geometry.inset_right <= 0.0
        || geometry.inset_bottom <= 0.0
        || geometry.past_work < 0.0
    {
        return Err("expand anchor does not sit on the Daybreak pill corner".into());
    }
    Ok(geometry)
}

pub fn parse(text: &str) -> Result<Geometry, String> {
    let raw: Raw = serde_json::from_str(text).map_err(|err| err.to_string())?;
    convert(raw)
}

fn convert(raw: Raw) -> Result<Geometry, String> {
    let direction = match raw.direction.as_str() {
        "daybreak" => Direction::Daybreak,
        "readout" => Direction::Readout,
        other => return Err(format!("unknown direction {other}")),
    };
    let mark = match raw.mark.r#type.as_str() {
        "sunrise" => MarkKind::Sunrise,
        "dot" => MarkKind::Dot,
        other => return Err(format!("unknown mark {other}")),
    };
    let progress = match raw.progress.r#type.as_str() {
        "ring" => ProgressKind::Ring,
        "bar" => ProgressKind::Bar,
        other => return Err(format!("unknown progress {other}")),
    };
    Ok(Geometry {
        direction,
        canvas_w: raw.canvas.w,
        canvas_h: raw.canvas.h,
        expand: false,
        offset_x: 0.0,
        offset_y: 0.0,
        anchor_x: 0.0,
        anchor_y: 0.0,
        inset_right: 16.0,
        inset_bottom: 12.0,
        past_work: raw.placement.canvas_right_past_work,
        pill: Pill {
            height: raw.pill.height,
            width_compact: raw.pill.width_compact,
            width_expanded: raw.pill.width_expanded,
            right_edge: raw.pill.right_edge,
            top: raw.pill.top,
            radius: raw.pill.radius,
            origin_x: raw.pill.scale_origin.x,
            origin_y: raw.pill.scale_origin.y,
        },
        mark,
        sunrise: Sunrise {
            disc_x: raw.mark.sunrise.disc_center.x,
            disc_y: raw.mark.sunrise.disc_center.y,
            sun_dx: raw.mark.sunrise.sun_center.dx,
            sun_dy: raw.mark.sunrise.sun_center.dy,
            dome_radius: raw.mark.sunrise.dome.radius,
            clip_x: raw.mark.sunrise.dome_clip_rect.x,
            clip_y: raw.mark.sunrise.dome_clip_rect.y,
            clip_w: raw.mark.sunrise.dome_clip_rect.w,
            clip_h: raw.mark.sunrise.dome_clip_rect.h,
            horizon_x: raw.mark.sunrise.horizon.x,
            horizon_y: raw.mark.sunrise.horizon.y,
            horizon_w: raw.mark.sunrise.horizon.w,
            horizon_h: raw.mark.sunrise.horizon.h,
            horizon_radius: raw.mark.sunrise.horizon.radius,
            rays: raw
                .mark
                .sunrise
                .rays
                .into_iter()
                .map(|ray| Ray {
                    angle_deg: ray.angle_deg,
                    r0: ray.r0,
                    r1: ray.r1,
                })
                .collect(),
            ray_width: raw.mark.sunrise.ray_stroke.width,
        },
        dot: Dot {
            offset_x: raw.mark.dot.offset_x,
            center_y: raw.mark.dot.center_y,
            radius: raw.mark.dot.radius,
        },
        progress,
        ring: Ring {
            radius: raw.progress.ring.radius,
            stroke: raw.progress.ring.stroke,
            start_angle_deg: raw.progress.ring.start_angle_deg,
        },
        bar: Bar {
            height: raw.progress.bar.height,
        },
        label: Label {
            font: raw.label.font,
            weight: raw.label.weight,
            size_dip: raw.label.size_dip,
            tabular: raw.label.tabular_figures,
            align_center: raw.label.align == "center",
            x_from_pill_left: raw.label.x_from_pill_left.unwrap_or(0.0),
            center_in_left_of_mark: raw.label.center_in_left_of_mark,
            center_y: raw.label.center_y,
            formats: Formats {
                idle: raw.label.formats.idle,
                minutes: raw.label.formats.minutes,
                under_one: raw.label.formats.under_one,
                hours_minutes: raw.label.formats.hours_minutes,
            },
        },
        dark: theme(raw.themes.dark)?,
        light: theme(raw.themes.light)?,
        hidden: values(raw.values.hidden),
        idle: values(raw.values.idle),
        timelines: Timelines {
            on: timeline(raw.timelines.on)?,
            off: timeline(raw.timelines.off)?,
            timer_start: timeline(raw.timelines.timer_start)?,
            timer_tick: timeline(raw.timelines.timer_tick)?,
            timer_cancel: timeline(raw.timelines.timer_cancel)?,
            warn: timeline(raw.timelines.warn)?,
        },
    })
}

fn values(raw: RawValues) -> Values {
    Values {
        pill_opacity: raw.pill_opacity,
        pill_scale: raw.pill_scale,
        expand: raw.expand,
        accent_mix: raw.accent_mix,
        label_opacity: raw.label_opacity,
        progress: raw.progress,
        progress_alpha: raw.progress_alpha,
        sun_dy: raw.sun_dy,
        horizon_scale_x: raw.horizon_scale_x,
        rays_opacity: raw.rays_opacity,
        ray_offset: raw.ray_offset,
        mark_scale: raw.mark_scale,
    }
}

fn theme(raw: RawTheme) -> Result<Theme, String> {
    let mut shadows = Vec::new();
    for shadow in raw.shadow {
        shadows.push(Shadow {
            dy: shadow.dy,
            std_dev: shadow.std_dev,
            color: parse_color(&shadow.color)?,
        });
    }
    Ok(Theme {
        surface: parse_color(&raw.surface)?,
        hairline: parse_color(&raw.hairline)?,
        text: parse_color(&raw.text)?,
        accent: parse_color(&raw.accent)?,
        warn: parse_color(&raw.warn)?,
        track: parse_color(&raw.track)?,
        shadows,
    })
}

fn timeline(raw: RawTimeline) -> Result<Timeline, String> {
    let mut tracks = Vec::new();
    for track in raw.tracks {
        let Some(value) = value_id(&track.value) else {
            continue;
        };
        tracks.push(Track {
            value,
            from: endpoint_raw(track.from)?,
            to: endpoint_raw(track.to)?,
            delay_ms: track.delay_ms,
            duration_ms: track.duration_ms,
            ease: track.ease,
        });
    }
    Ok(Timeline {
        duration_ms: raw.duration_ms,
        tracks,
    })
}

fn endpoint_raw(raw: RawEnd) -> Result<Endpoint, String> {
    match raw {
        RawEnd::Num(n) => Ok(Endpoint::Num(n)),
        RawEnd::Str(text) => match text.as_str() {
            "current" => Ok(Endpoint::Current),
            "remaining/total" => Ok(Endpoint::Remaining),
            other => Err(format!("unknown track endpoint {other}")),
        },
    }
}

fn value_id(name: &str) -> Option<ValueId> {
    Some(match name {
        "pillOpacity" => ValueId::PillOpacity,
        "pillScale" => ValueId::PillScale,
        "expand" => ValueId::Expand,
        "accentMix" => ValueId::AccentMix,
        "labelOpacity" => ValueId::LabelOpacity,
        "progress" => ValueId::Progress,
        "progressAlpha" => ValueId::ProgressAlpha,
        "sunDy" => ValueId::SunDy,
        "horizonScaleX" => ValueId::HorizonScaleX,
        "raysOpacity" => ValueId::RaysOpacity,
        "rayOffset" => ValueId::RayOffset,
        "markScale" => ValueId::MarkScale,
        _ => return None,
    })
}

pub fn parse_color(text: &str) -> Result<Color, String> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).map_err(|err| err.to_string())?;
            let g = u8::from_str_radix(&hex[2..4], 16).map_err(|err| err.to_string())?;
            let b = u8::from_str_radix(&hex[4..6], 16).map_err(|err| err.to_string())?;
            return Ok(Color::from_bytes(r, g, b, 1.0));
        }
    }
    if let Some(body) = text
        .strip_prefix("rgba(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let parts: Vec<_> = body.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            let r: f32 = parts[0]
                .parse()
                .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            let g: f32 = parts[1]
                .parse()
                .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            let b: f32 = parts[2]
                .parse()
                .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            let a: f32 = parts[3]
                .parse()
                .map_err(|err: std::num::ParseFloatError| err.to_string())?;
            return Ok(Color::from_bytes(r as u8, g as u8, b as u8, a));
        }
    }
    Err(format!("unknown color {text}"))
}

#[derive(Deserialize)]
struct Raw {
    direction: String,
    canvas: RawCanvas,
    placement: RawPlacement,
    pill: RawPill,
    mark: RawMark,
    progress: RawProgress,
    label: RawLabel,
    themes: RawThemes,
    values: RawValueBlock,
    timelines: RawTimelines,
}

#[derive(Deserialize)]
struct RawCanvas {
    w: f32,
    h: f32,
}

#[derive(Deserialize)]
struct RawPlacement {
    #[serde(rename = "canvasRightPastWorkDIP")]
    canvas_right_past_work: f32,
}

#[derive(Deserialize)]
struct ExpandFile {
    canvas: RawCanvas,
    #[serde(rename = "daybreakOffset")]
    daybreak_offset: RawPoint,
    anchor: RawPoint,
    placement: ExpandPlacement,
}

#[derive(Deserialize)]
struct ExpandPlacement {
    #[serde(rename = "pillInsetRightDIP")]
    pill_inset_right: f32,
    #[serde(rename = "pillInsetBottomDIP")]
    pill_inset_bottom: f32,
    #[serde(rename = "canvasRightPastWorkDIP")]
    canvas_right_past_work: f32,
}

#[derive(Deserialize)]
struct RawPill {
    height: f32,
    #[serde(rename = "widthCompact")]
    width_compact: f32,
    #[serde(rename = "widthExpanded")]
    width_expanded: f32,
    #[serde(rename = "rightEdge")]
    right_edge: f32,
    top: f32,
    radius: f32,
    #[serde(rename = "scaleOrigin")]
    scale_origin: RawPoint,
}

#[derive(Deserialize)]
struct RawPoint {
    x: f32,
    y: f32,
}

#[derive(Deserialize)]
struct RawMark {
    r#type: String,
    sunrise: RawSunrise,
    dot: RawDot,
}

#[derive(Deserialize)]
struct RawSunrise {
    #[serde(rename = "discCenter")]
    disc_center: RawPoint,
    #[serde(rename = "sunCenter")]
    sun_center: RawSun,
    dome: RawDome,
    #[serde(rename = "domeClipRect")]
    dome_clip_rect: RawRect,
    horizon: RawHorizon,
    rays: Vec<RawRay>,
    #[serde(rename = "rayStroke")]
    ray_stroke: RawStroke,
}

#[derive(Deserialize)]
struct RawSun {
    dx: f32,
    dy: f32,
}

#[derive(Deserialize)]
struct RawDome {
    radius: f32,
}

#[derive(Deserialize)]
struct RawRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Deserialize)]
struct RawHorizon {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
}

#[derive(Deserialize)]
struct RawRay {
    #[serde(rename = "angleDeg")]
    angle_deg: f32,
    r0: f32,
    r1: f32,
}

#[derive(Deserialize)]
struct RawStroke {
    width: f32,
}

#[derive(Deserialize)]
struct RawDot {
    #[serde(rename = "offsetX")]
    offset_x: f32,
    #[serde(rename = "centerY")]
    center_y: f32,
    radius: f32,
}

#[derive(Deserialize)]
struct RawProgress {
    r#type: String,
    ring: RawRing,
    bar: RawBar,
}

#[derive(Deserialize)]
struct RawRing {
    radius: f32,
    stroke: f32,
    #[serde(rename = "startAngleDeg")]
    start_angle_deg: f32,
}

#[derive(Deserialize)]
struct RawBar {
    height: f32,
}

#[derive(Deserialize)]
struct RawLabel {
    font: String,
    weight: i32,
    #[serde(rename = "sizeDIP")]
    size_dip: f32,
    #[serde(rename = "tabularFigures")]
    tabular_figures: bool,
    align: String,
    #[serde(rename = "xFromPillLeft")]
    x_from_pill_left: Option<f32>,
    #[serde(rename = "centerInLeftOfMark")]
    center_in_left_of_mark: bool,
    #[serde(rename = "centerY")]
    center_y: f32,
    formats: RawFormats,
}

#[derive(Deserialize)]
struct RawFormats {
    idle: Option<String>,
    minutes: String,
    #[serde(rename = "underOne")]
    under_one: String,
    #[serde(rename = "hoursMinutes")]
    hours_minutes: Option<String>,
}

#[derive(Deserialize)]
struct RawThemes {
    dark: RawTheme,
    light: RawTheme,
}

#[derive(Deserialize)]
struct RawTheme {
    surface: String,
    hairline: String,
    text: String,
    accent: String,
    warn: String,
    track: String,
    shadow: Vec<RawShadow>,
}

#[derive(Deserialize)]
struct RawShadow {
    dy: f32,
    #[serde(rename = "stdDev")]
    std_dev: f32,
    color: String,
}

#[derive(Deserialize)]
struct RawValueBlock {
    hidden: RawValues,
    idle: RawValues,
}

#[derive(Deserialize)]
struct RawValues {
    #[serde(rename = "pillOpacity")]
    pill_opacity: f32,
    #[serde(rename = "pillScale")]
    pill_scale: f32,
    expand: f32,
    #[serde(rename = "accentMix")]
    accent_mix: f32,
    #[serde(rename = "labelOpacity")]
    label_opacity: f32,
    progress: f32,
    #[serde(rename = "progressAlpha")]
    progress_alpha: f32,
    #[serde(rename = "sunDy")]
    sun_dy: f32,
    #[serde(rename = "horizonScaleX")]
    horizon_scale_x: f32,
    #[serde(rename = "raysOpacity")]
    rays_opacity: f32,
    #[serde(rename = "rayOffset")]
    ray_offset: f32,
    #[serde(rename = "markScale")]
    mark_scale: f32,
}

#[derive(Deserialize)]
struct RawTimelines {
    on: RawTimeline,
    off: RawTimeline,
    #[serde(rename = "timerStart")]
    timer_start: RawTimeline,
    #[serde(rename = "timerTick")]
    timer_tick: RawTimeline,
    #[serde(rename = "timerCancel")]
    timer_cancel: RawTimeline,
    warn: RawTimeline,
}

#[derive(Deserialize)]
struct RawTimeline {
    #[serde(rename = "durationMs")]
    duration_ms: f32,
    tracks: Vec<RawTrack>,
}

#[derive(Deserialize)]
struct RawTrack {
    value: String,
    from: RawEnd,
    to: RawEnd,
    #[serde(rename = "delayMs")]
    delay_ms: f32,
    #[serde(rename = "durationMs")]
    duration_ms: f32,
    ease: [f32; 4],
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawEnd {
    Num(f32),
    Str(String),
}

#[cfg(test)]
mod tests {
    use super::{
        label_text, place, play, retarget_progress, shipped, Direction, MarkKind, PlaceInput,
        ProgressKind,
    };

    #[test]
    fn shipped_expand_canvas_uses_the_spec_insets() {
        let geometry = shipped().unwrap();
        assert_eq!(geometry.direction, Direction::Daybreak);
        assert_eq!(geometry.mark, MarkKind::Sunrise);
        assert_eq!(geometry.progress, ProgressKind::Ring);
        assert!(geometry.expand);
        assert_eq!(geometry.canvas_w, 272.0);
        assert_eq!(geometry.canvas_h, 96.0);
        assert_eq!(geometry.inset_right, 16.0);
        assert_eq!(geometry.inset_bottom, 12.0);
        let input = |scale| PlaceInput {
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1040,
            monitor_left: 0,
            monitor_right: 1920,
            monitor_bottom: 1080,
            autohide: false,
            canvas_w: geometry.canvas_w,
            canvas_h: geometry.canvas_h,
            past_work: geometry.past_work,
            scale,
        };
        let placed = place(&input(1.0));
        assert_eq!(placed.w, 272);
        assert_eq!(placed.h, 96);
        assert_eq!(placed.x, 1920 - (272 - 4));
        assert_eq!(placed.y, 1040 - 96);
        assert_eq!(placed.x + geometry.anchor_x as i32, 1920 - 8);
        assert_eq!(placed.y + geometry.anchor_y as i32, 1040 - 12);
        let daybreak = place(&PlaceInput {
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1040,
            monitor_left: 0,
            monitor_right: 1920,
            monitor_bottom: 1080,
            autohide: false,
            canvas_w: 88.0,
            canvas_h: 52.0,
            past_work: 4.0,
            scale: 1.0,
        });
        assert_eq!(placed.x + geometry.anchor_x as i32, daybreak.x + 76);
        assert_eq!(placed.y + geometry.anchor_y as i32, daybreak.y + 40);
        let hidpi = place(&input(1.5));
        assert_eq!(hidpi.w, 408);
        assert_eq!(hidpi.h, 144);
        assert_eq!(hidpi.x, 1920 - (408 - 6));
        assert_eq!(hidpi.y, 1040 - 144);
        let anchor_x = hidpi.x + (geometry.anchor_x * 1.5).round() as i32;
        let anchor_y = hidpi.y + (geometry.anchor_y * 1.5).round() as i32;
        assert_eq!(1920 - anchor_x, 12);
        assert_eq!(1040 - anchor_y, 18);
    }

    #[test]
    fn autohide_keeps_a_48_dip_floor() {
        let placed = place(&PlaceInput {
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1080,
            monitor_left: 0,
            monitor_right: 1920,
            monitor_bottom: 1080,
            autohide: true,
            canvas_w: 88.0,
            canvas_h: 52.0,
            past_work: 4.0,
            scale: 1.0,
        });
        assert_eq!(placed.y, 1080 - 48 - 52);
    }

    #[test]
    fn direction_switch_is_the_type_tags() {
        let raw = include_str!("../assets/overlay-geometry.json")
            .replacen(
                "\"direction\": \"daybreak\"",
                "\"direction\": \"readout\"",
                1,
            )
            .replacen("\"type\": \"sunrise\"", "\"type\": \"dot\"", 1)
            .replacen("\"type\": \"ring\"", "\"type\": \"bar\"", 1);
        let geometry = super::parse(&raw).unwrap();
        assert_eq!(geometry.direction, Direction::Readout);
        assert_eq!(geometry.mark, MarkKind::Dot);
        assert_eq!(geometry.progress, ProgressKind::Bar);
    }

    #[test]
    fn on_timeline_endpoints() {
        let geometry = shipped().unwrap();
        let start = play(&geometry.hidden, &geometry.timelines.on, 0.0, 1.0);
        assert_eq!(start.pill_opacity, 0.0);
        assert_eq!(start.sun_dy, 6.0);
        let end = play(
            &geometry.hidden,
            &geometry.timelines.on,
            geometry.timelines.on.duration_ms,
            1.0,
        );
        assert!((end.pill_opacity - 1.0).abs() < 1e-4);
        assert!((end.sun_dy - 0.0).abs() < 1e-3);
        assert!((end.rays_opacity - 1.0).abs() < 1e-3);
        assert!((end.pill_scale - 1.0).abs() < 1e-3);
    }

    #[test]
    fn labels_and_progress_retarget() {
        let geometry = shipped().unwrap();
        assert_eq!(label_text(&geometry.label.formats, false, 10_000), None);
        assert_eq!(
            label_text(&geometry.label.formats, true, 30_000).as_deref(),
            Some("<1m")
        );
        assert_eq!(
            label_text(&geometry.label.formats, true, 90_000).as_deref(),
            Some("2m")
        );
        let timeline = retarget_progress(&geometry.timelines.timer_start, 0.4);
        let end = play(&geometry.idle, &timeline, timeline.duration_ms, 0.4);
        assert!((end.progress - 0.4).abs() < 1e-4);
        assert!((end.progress_alpha - 1.0).abs() < 1e-4);
    }
}
