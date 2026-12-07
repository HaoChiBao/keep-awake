#![allow(clippy::too_many_arguments)]

use std::mem::ManuallyDrop;

use windows::core::w;
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Brush, ID2D1DCRenderTarget, ID2D1Factory, ID2D1Geometry, ID2D1Layer,
    ID2D1StrokeStyle, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_LAYER_OPTIONS_NONE,
    D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory6, IDWriteFontCollection, IDWriteTextFormat,
    IDWriteTextFormat3, IDWriteTextLayout, IDWriteTextLayout4, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_AXIS_TAG, DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE, DWRITE_FONT_AXIS_TAG_WEIGHT,
    DWRITE_FONT_AXIS_VALUE,
    DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC,
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::panel::{self, Control, Panel};
use crate::scene::{Color, Geometry, MarkKind, ProgressKind, Values};
use crate::text::wide;
use crate::tween::lerp;

pub struct Frame {
    pub values: Values,
    pub light: bool,
    pub high_contrast: bool,
    pub hc_window: Color,
    pub hc_text: Color,
    pub hc_gray: Color,
    pub hc_highlight: Color,
    pub hc_highlight_text: Color,
    pub label: Option<String>,
    pub panel: Panel,
    pub text_dip: f32,
    pub primary: String,
    pub secondary: String,
    pub warn_text: bool,
    pub selected: Control,
    pub hot: Control,
    pub pressed: Control,
    pub focus: Control,
    pub focus_visible: bool,
    pub dpi: f32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub px_w: i32,
    pub px_h: i32,
}

pub struct Renderer {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    stroke: ID2D1StrokeStyle,
    target: Option<ID2D1DCRenderTarget>,
    mem: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    #[cfg(test)]
    bits: *mut u8,
    px_w: i32,
    px_h: i32,
}

impl Renderer {
    pub fn new() -> Result<Self> {
        let factory =
            unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let write = unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)? };
        let stroke = round_stroke(&factory)?;
        let screen = unsafe { GetDC(None) };
        let mem = unsafe { CreateCompatibleDC(screen) };
        unsafe {
            ReleaseDC(None, screen);
        }
        Ok(Self {
            factory,
            write,
            stroke,
            target: None,
            mem,
            dib: HBITMAP::default(),
            old: HGDIOBJ::default(),
            #[cfg(test)]
            bits: std::ptr::null_mut(),
            px_w: 0,
            px_h: 0,
        })
    }

    pub fn text_dip(&self, text: &str, size_dip: f32, weight: i32, dpi: f32) -> f32 {
        let scale = if dpi > 0.0 { dpi / 96.0 } else { 1.0 };
        let Ok(format) = text_format(
            &self.write,
            "Segoe UI Variable Text",
            weight,
            size_dip * scale,
        ) else {
            return size_dip * 0.6 * text.chars().count() as f32;
        };
        let chars = wide(text);
        let body = &chars[..chars.len().saturating_sub(1)];
        let Ok(layout) = (unsafe {
            self.write
                .CreateTextLayout(body, &format, 800.0 * scale, 40.0 * scale)
        }) else {
            return size_dip * 0.6 * text.chars().count() as f32;
        };
        pin_weight_layout(&layout, weight, body.len() as u32);
        if let Ok(typo) = unsafe { self.write.CreateTypography() } {
            unsafe {
                let _ = typo.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                });
                let _ = layout.SetTypography(
                    &typo,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: body.len() as u32,
                    },
                );
            }
        }
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
            return size_dip * 0.6 * text.chars().count() as f32;
        }
        // Overhang is the amount the ink passes the layout box, so a short
        // string in a wide box has a large negative right. Adding it to the
        // advance cancels the width; add it to layoutWidth instead. That is
        // the draw script's getBBox.
        ink_px(&layout, &metrics) / scale
    }

    pub fn paint(&mut self, hwnd: HWND, geometry: &Geometry, frame: &Frame) -> Result<()> {
        self.draw_frame(geometry, frame)?;
        present(hwnd, self.mem, frame)
    }

    fn draw_frame(&mut self, geometry: &Geometry, frame: &Frame) -> Result<()> {
        self.ensure(frame.px_w, frame.px_h)?;
        let target = self.target.as_ref().unwrap();
        let rect = RECT {
            left: 0,
            top: 0,
            right: frame.px_w,
            bottom: frame.px_h,
        };
        unsafe {
            target.BindDC(self.mem, &rect)?;
            target.BeginDraw();
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.SetTransform(&identity());
            target.Clear(Some(&color_f(Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            })));
            let drawn = paint_frame(
                target,
                &self.factory,
                &self.write,
                &self.stroke,
                geometry,
                frame,
            );
            let ended = target.EndDraw(None, None);
            drawn?;
            ended?;
        }
        Ok(())
    }

    fn ensure(&mut self, px_w: i32, px_h: i32) -> Result<()> {
        if self.px_w == px_w && self.px_h == px_h && !self.dib.0.is_null() && self.target.is_some()
        {
            return Ok(());
        }
        unsafe {
            if !self.dib.0.is_null() {
                SelectObject(self.mem, self.old);
                let _ = DeleteObject(HGDIOBJ(self.dib.0));
                self.dib = HBITMAP::default();
                #[cfg(test)]
                {
                    self.bits = std::ptr::null_mut();
                }
            }
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: px_w,
                biHeight: -px_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let dib = unsafe { CreateDIBSection(self.mem, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
        self.old = unsafe { SelectObject(self.mem, HGDIOBJ(dib.0)) };
        self.dib = dib;
        #[cfg(test)]
        {
            self.bits = bits.cast();
        }
        self.px_w = px_w;
        self.px_h = px_h;
        if self.target.is_none() {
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
            self.target = Some(unsafe { self.factory.CreateDCRenderTarget(&props)? });
        }
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.target = None;
        unsafe {
            if !self.mem.0.is_null() {
                if !self.dib.0.is_null() {
                    SelectObject(self.mem, self.old);
                    let _ = DeleteObject(HGDIOBJ(self.dib.0));
                }
                let _ = DeleteDC(self.mem);
            }
        }
    }
}

fn present(hwnd: HWND, mem: HDC, frame: &Frame) -> Result<()> {
    let dst = POINT {
        x: frame.origin_x,
        y: frame.origin_y,
    };
    let size = SIZE {
        cx: frame.px_w,
        cy: frame.px_h,
    };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        UpdateLayeredWindow(
            hwnd,
            None::<&HDC>,
            Some(&dst),
            Some(&size),
            mem,
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}

fn paint_frame(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    write: &IDWriteFactory,
    stroke: &ID2D1StrokeStyle,
    geometry: &Geometry,
    frame: &Frame,
) -> Result<()> {
    let scale = if frame.dpi > 0.0 {
        frame.dpi / 96.0
    } else {
        1.0
    };
    if geometry.expand {
        return paint_expand(target, factory, write, stroke, geometry, frame, scale);
    }
    let values = &frame.values;
    let theme = geometry.theme(frame.light);
    let (surface, hairline, text, accent, warn, track) = if frame.high_contrast {
        (
            frame.hc_window,
            frame.hc_text,
            frame.hc_text,
            frame.hc_text,
            frame.hc_highlight,
            frame.hc_gray,
        )
    } else {
        (
            theme.surface,
            theme.hairline,
            theme.text,
            theme.accent,
            theme.warn,
            theme.track,
        )
    };
    let ink = accent.lerp(warn, values.accent_mix);
    let opacity = values.pill_opacity.clamp(0.0, 1.0);
    if opacity <= 0.001 {
        return Ok(());
    }
    let left = geometry.pill.left(values.expand);
    let top = geometry.pill.top;
    let right = geometry.pill.right_edge;
    let bottom = top + geometry.pill.height;
    let x0 = snap(left, scale);
    let y0 = snap(top, scale);
    let x1 = snap(right, scale);
    let y1 = snap(bottom, scale);
    unsafe {
        target.SetTransform(&scale_about(
            snap(geometry.pill.origin_x, scale),
            snap(geometry.pill.origin_y, scale),
            values.pill_scale,
        ));
    }
    if !frame.high_contrast {
        if let Some(bitmap) = shadow_bitmap(
            target,
            x0,
            y0,
            x1,
            y1,
            (y1 - y0) * 0.5,
            frame.px_w,
            frame.px_h,
            scale,
            theme,
            opacity,
        )? {
            let dest = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: frame.px_w as f32,
                bottom: frame.px_h as f32,
            };
            unsafe {
                target.DrawBitmap(
                    &bitmap,
                    Some(&dest),
                    opacity,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }
    let fill = solid_brush(target, surface, opacity)?;
    let line = solid_brush(target, hairline, opacity)?;
    let radius = (y1 - y0) * 0.5;
    let pill = D2D1_ROUNDED_RECT {
        rect: rect(x0, y0, x1, y1),
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        target.FillRoundedRectangle(&pill, &fill);
        let hair = if frame.high_contrast {
            (2.0 * scale).round().max(1.0)
        } else {
            1.0
        };
        let inner = D2D1_ROUNDED_RECT {
            rect: rect(
                x0 + hair * 0.5,
                y0 + hair * 0.5,
                x1 - hair * 0.5,
                y1 - hair * 0.5,
            ),
            radiusX: (radius - hair * 0.5).max(0.0),
            radiusY: (radius - hair * 0.5).max(0.0),
        };
        target.DrawRoundedRectangle(&inner, &line, hair, None);
    }
    let mark = solid_brush(target, ink, opacity)?;
    match geometry.progress {
        ProgressKind::Ring if geometry.mark == MarkKind::Sunrise => {
            draw_ring(
                target, factory, geometry, values, &mark, stroke, track, scale, opacity,
            )?;
        }
        ProgressKind::Bar => draw_bar(
            target, factory, geometry, values, &mark, x0, y0, x1, y1, scale,
        )?,
        ProgressKind::Ring => {}
    }
    match geometry.mark {
        MarkKind::Sunrise => draw_sunrise(
            target, factory, geometry, values, &mark, stroke, scale, opacity,
        )?,
        MarkKind::Dot => {
            let cx = snap(left + geometry.dot.offset_x, scale);
            let cy = snap(geometry.dot.center_y, scale);
            let r = snap(geometry.dot.radius, scale) * values.mark_scale;
            unsafe {
                target.FillEllipse(&ellipse(cx, cy, r), &mark);
            }
        }
    }
    if values.label_opacity > 0.01 {
        if let Some(label) = frame.label.as_deref() {
            let color = if frame.high_contrast {
                frame.hc_text
            } else {
                text
            };
            let ink = solid_brush(target, color, opacity * values.label_opacity)?;
            draw_label(target, write, geometry, values, label, scale, left, &ink)?;
        }
    }
    unsafe {
        target.SetTransform(&identity());
    }
    Ok(())
}

fn paint_expand(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    write: &IDWriteFactory,
    stroke: &ID2D1StrokeStyle,
    geometry: &Geometry,
    frame: &Frame,
    scale: f32,
) -> Result<()> {
    let values = &frame.values;
    let theme = geometry.theme(frame.light);
    let panel = &frame.panel;
    let (surface, hairline, text, accent, warn, track) = if frame.high_contrast {
        (
            frame.hc_window,
            frame.hc_text,
            frame.hc_text,
            frame.hc_text,
            frame.hc_highlight,
            frame.hc_gray,
        )
    } else {
        (
            theme.surface,
            theme.hairline,
            theme.text,
            theme.accent,
            theme.warn,
            theme.track,
        )
    };
    let opacity = values.pill_opacity.clamp(0.0, 1.0);
    if opacity <= 0.001 && panel.reveal <= 0.001 && panel.open_w <= 0.001 && panel.ghost <= 0.001 {
        return Ok(());
    }
    let r = panel.reveal.max(values.expand).clamp(0.0, 1.0);
    let pill_w = panel::pill_width(frame.text_dip);
    let settled = panel::shape_settled(r, panel.open_w, panel.open_h);
    let shape = panel::container(r, pill_w, panel.open_w, panel.open_h);
    let hover_surface = if frame.light {
        Color::from_bytes(240, 240, 240, 0.97)
    } else {
        Color::from_bytes(48, 48, 48, 0.92)
    };
    let hover_line = if frame.light {
        Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.22,
        }
    } else {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.20,
        }
    };
    let tint = if frame.high_contrast {
        0.0
    } else {
        panel.hover * (1.0 - panel.surface)
    };
    let fill_color = surface.lerp(hover_surface, tint);
    let line_color = hairline.lerp(hover_line, tint);
    let cx = snap(panel::DISC_CX, scale);
    let cy = snap(panel::DISC_CY, scale);
    unsafe {
        target.SetTransform(&scale_about(cx, cy, panel.press));
    }
    let x0 = panel::device_px(shape.x, scale, settled);
    let y0 = panel::device_px(shape.y, scale, settled);
    let x1 = panel::device_px(shape.x + shape.w, scale, settled);
    let y1 = panel::device_px(shape.y + shape.h, scale, settled);
    if !frame.high_contrast {
        if let Some(bitmap) = shadow_bitmap(
            target,
            x0,
            y0,
            x1,
            y1,
            panel::device_px(shape.r, scale, settled),
            frame.px_w,
            frame.px_h,
            scale,
            theme,
            opacity,
        )? {
            let dest = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: frame.px_w as f32,
                bottom: frame.px_h as f32,
            };
            unsafe {
                target.DrawBitmap(
                    &bitmap,
                    Some(&dest),
                    opacity,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    }
    let radius = panel::device_px(shape.r, scale, settled);
    fill_round(
        target,
        x0,
        y0,
        x1,
        y1,
        radius,
        fill_color,
        opacity.max(panel.surface),
    )?;
    stroke_round(
        target,
        x0,
        y0,
        x1,
        y1,
        radius,
        line_color,
        opacity,
        scale,
        frame.high_contrast,
    )?;
    if panel.ghost > 0.001 && panel.open_w < 0.999 {
        let full = panel::panel_rect();
        fill_round(
            target,
            snap(full.x, scale),
            snap(full.y, scale),
            snap(full.x + full.w, scale),
            snap(full.y + full.h, scale),
            snap(full.r, scale),
            surface,
            panel.ghost * opacity,
        )?;
    }
    let (clip_x0, clip_y0, clip_x1, clip_y1, clip_r) = if panel.ghost > 0.5 {
        let full = panel::panel_rect();
        (
            snap(full.x, scale),
            snap(full.y, scale),
            snap(full.x + full.w, scale),
            snap(full.y + full.h, scale),
            snap(full.r, scale),
        )
    } else {
        (x0, y0, x1, y1, radius)
    };
    clip_round(
        target,
        factory,
        clip_x0,
        clip_y0,
        clip_x1,
        clip_y1,
        clip_r,
        |target| paint_expand_content(target, write, geometry, frame, scale, text, accent, warn),
    )?;
    unsafe {
        target.SetTransform(&identity());
    }
    let ink = accent.lerp(warn, values.accent_mix);
    let mark = solid_brush(target, ink, opacity)?;
    let mark_scale = values.pill_scale * lerp(panel::REST / panel::MARK, 1.0, r) * panel.press;
    let ox = snap(geometry.offset_x, scale);
    let oy = snap(geometry.offset_y, scale);
    unsafe {
        target.SetTransform(&mul(translate(ox, oy), scale_about(cx, cy, mark_scale)));
    }
    if geometry.progress == ProgressKind::Ring && geometry.mark == MarkKind::Sunrise {
        draw_ring(
            target, factory, geometry, values, &mark, stroke, track, scale, opacity,
        )?;
    }
    if geometry.mark == MarkKind::Sunrise {
        draw_sunrise(
            target, factory, geometry, values, &mark, stroke, scale, opacity,
        )?;
    }
    unsafe {
        target.SetTransform(&identity());
    }
    if frame.focus_visible && frame.focus == Control::Mark {
        let ring = solid_brush(target, accent, opacity)?;
        let radius = snap(16.0, scale);
        unsafe {
            target.DrawEllipse(
                &ellipse(cx, cy, radius),
                &ring,
                snap(2.0, scale).max(1.0),
                None,
            );
        }
    }
    Ok(())
}

fn paint_expand_content(
    target: &ID2D1DCRenderTarget,
    write: &IDWriteFactory,
    _geometry: &Geometry,
    frame: &Frame,
    scale: f32,
    text: Color,
    accent: Color,
    warn: Color,
) -> Result<()> {
    let panel = &frame.panel;
    let values = &frame.values;
    let pill = panel::pill_rect(
        panel.reveal.max(values.expand),
        panel::pill_width(frame.text_dip),
    );
    let room = panel::label_room(pill, frame.text_dip);
    let shown = values.label_opacity.max(panel.label) * panel.pill_label * room;
    if shown > 0.01 {
        if let Some(label) = frame.label.as_deref() {
            let color = if frame.warn_text { warn } else { text };
            let brush = solid_brush(target, color, shown * values.pill_opacity.max(0.001))?;
            let size = panel::label_size(label);
            let width = frame.text_dip * scale;
            let reveal = panel.reveal.max(values.expand);
            let settled = panel::shape_settled(reveal, panel.open_w, panel.open_h);
            let slide = (1.0 - shown) * panel::device_px(4.0, scale, settled);
            let right = panel::device_px(panel::footer_x(), scale, settled) + slide;
            let mid_y = panel::device_px(pill.y + pill.h * 0.5, scale, settled);
            place_text(
                target,
                write,
                label,
                size,
                600,
                scale,
                right - width,
                mid_y,
                &brush,
                true,
            )?;
        }
    }
    if panel.content <= 0.01 {
        return Ok(());
    }
    let content = panel.content * values.pill_opacity.max(panel.ghost);
    if !frame.high_contrast {
        let track = panel::track_rect();
        let track_color = if frame.light {
            Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.045,
            }
        } else {
            Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 0.06,
            }
        };
        fill_round(
            target,
            snap(track.x, scale),
            snap(track.y, scale),
            snap(track.x + track.w, scale),
            snap(track.y + track.h, scale),
            snap(track.r, scale),
            track_color,
            content,
        )?;
    }
    for (index, control) in panel::timers().into_iter().enumerate() {
        let item = panel::item_rect(index as u32);
        let mut fill = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        if frame.selected == control {
            fill = if frame.high_contrast {
                accent
            } else if frame.light {
                Color::from_bytes(186, 109, 0, 0.12)
            } else {
                Color::from_bytes(255, 194, 75, 0.18)
            };
        } else if frame.hot == control {
            fill = if frame.light {
                Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.05,
                }
            } else {
                Color {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 0.07,
                }
            };
        }
        if fill.a > 0.0 || frame.selected == control {
            fill_round(
                target,
                snap(item.x, scale),
                snap(item.y, scale),
                snap(item.x + item.w, scale),
                snap(item.y + item.h, scale),
                snap(item.r, scale),
                fill,
                content,
            )?;
        }
        let label = match control {
            Control::M15 => "15m",
            Control::M30 => "30m",
            Control::M60 => "1h",
            Control::Inf => "∞",
            _ => "",
        };
        let ink = if frame.selected == control && frame.high_contrast {
            frame.hc_highlight_text
        } else if frame.selected == control {
            if frame.light {
                Color::from_bytes(138, 80, 0, 1.0)
            } else {
                Color::from_bytes(255, 194, 75, 1.0)
            }
        } else if frame.high_contrast {
            text
        } else if frame.light {
            Color::from_bytes(26, 26, 26, 0.78)
        } else {
            Color::from_bytes(255, 255, 255, 0.78)
        };
        let brush = solid_brush(target, ink, content)?;
        let press = if frame.pressed == control { 0.96 } else { 1.0 };
        let mid_x = snap(item.x + item.w * 0.5, scale);
        let mid_y = snap(item.y + item.h * 0.5, scale);
        let (size, mid_y) = if control == Control::Inf {
            (15.0, mid_y + 0.5 * scale)
        } else {
            (12.0, mid_y)
        };
        unsafe {
            target.SetTransform(&mul(
                scale_about(mid_x, mid_y, press),
                scale_about(
                    snap(panel::DISC_CX, scale),
                    snap(panel::DISC_CY, scale),
                    panel.press,
                ),
            ));
        }
        place_text(
            target, write, label, size, 600, scale, mid_x, mid_y, &brush, false,
        )?;
        unsafe {
            target.SetTransform(&scale_about(
                snap(panel::DISC_CX, scale),
                snap(panel::DISC_CY, scale),
                panel.press,
            ));
        }
        if frame.focus_visible && frame.focus == control {
            let ring = solid_brush(target, accent, content)?;
            stroke_round(
                target,
                snap(item.x - 1.0, scale),
                snap(item.y - 1.0, scale),
                snap(item.x + item.w + 1.0, scale),
                snap(item.y + item.h + 1.0, scale),
                snap(item.r + 1.0, scale),
                accent,
                content,
                scale,
                true,
            )?;
            let _ = ring;
        }
    }
    let off = panel::off_rect();
    let off_fill = if frame.pressed == Control::Off {
        if frame.light {
            0.12
        } else {
            0.16
        }
    } else if frame.hot == Control::Off {
        if frame.light {
            0.09
        } else {
            0.12
        }
    } else if frame.light {
        0.06
    } else {
        0.08
    };
    let off_color = if frame.light {
        Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: off_fill,
        }
    } else {
        Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: off_fill,
        }
    };
    fill_round(
        target,
        snap(off.x, scale),
        snap(off.y, scale),
        snap(off.x + off.w, scale),
        snap(off.y + off.h, scale),
        snap(off.r, scale),
        off_color,
        content,
    )?;
    let off_ink = solid_brush(target, text, content)?;
    place_text(
        target,
        write,
        "Turn off",
        12.0,
        600,
        scale,
        snap(off.x + off.w * 0.5, scale),
        snap(off.y + off.h * 0.5, scale),
        &off_ink,
        false,
    )?;
    if frame.focus_visible && frame.focus == Control::Off {
        stroke_round(
            target,
            snap(off.x - 2.0, scale),
            snap(off.y - 2.0, scale),
            snap(off.x + off.w + 2.0, scale),
            snap(off.y + off.h + 2.0, scale),
            snap(off.r + 2.0, scale),
            accent,
            content,
            scale,
            true,
        )?;
    }
    let primary_size = if frame.primary == "∞" { 15.0 } else { 13.0 };
    let primary_color = if frame.warn_text { warn } else { text };
    let primary = solid_brush(target, primary_color, content)?;
    let secondary_color = Color { a: 0.62, ..text };
    let secondary = solid_brush(target, secondary_color, content)?;
    let primary_w = measure_layout(write, &frame.primary, primary_size, 600, scale);
    let secondary_w = measure_layout(write, &frame.secondary, 12.0, 400, scale);
    let right = snap(panel::footer_x(), scale);
    let y = snap(panel::panel_rect().y + 58.0, scale);
    let secondary_right = right;
    let primary_right = secondary_right - secondary_w - snap(5.0, scale);
    place_text(
        target,
        write,
        &frame.primary,
        primary_size,
        600,
        scale,
        primary_right - primary_w,
        y,
        &primary,
        true,
    )?;
    place_text(
        target,
        write,
        &frame.secondary,
        12.0,
        400,
        scale,
        secondary_right - secondary_w,
        y,
        &secondary,
        true,
    )?;
    let _ = primary_w;
    Ok(())
}

fn fill_round(
    target: &ID2D1DCRenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    color: Color,
    alpha: f32,
) -> Result<()> {
    if alpha <= 0.001 {
        return Ok(());
    }
    let brush = solid_brush(target, color, alpha)?;
    let shape = D2D1_ROUNDED_RECT {
        rect: rect(x0, y0, x1, y1),
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        target.FillRoundedRectangle(&shape, &brush);
    }
    Ok(())
}

fn stroke_round(
    target: &ID2D1DCRenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    color: Color,
    alpha: f32,
    scale: f32,
    strong: bool,
) -> Result<()> {
    let brush = solid_brush(target, color, alpha)?;
    let hair = if strong {
        snap(2.0, scale).max(1.0)
    } else {
        1.0
    };
    let shape = D2D1_ROUNDED_RECT {
        rect: rect(
            x0 + hair * 0.5,
            y0 + hair * 0.5,
            x1 - hair * 0.5,
            y1 - hair * 0.5,
        ),
        radiusX: (radius - hair * 0.5).max(0.0),
        radiusY: (radius - hair * 0.5).max(0.0),
    };
    unsafe {
        target.DrawRoundedRectangle(&shape, &brush, hair, None);
    }
    Ok(())
}

fn clip_round(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    draw: impl FnOnce(&ID2D1DCRenderTarget) -> Result<()>,
) -> Result<()> {
    let geo = rounded_path(factory, x0, y0, x1, y1, radius)?;
    let mask: ID2D1Geometry = geo.cast()?;
    let params = D2D1_LAYER_PARAMETERS {
        contentBounds: rect(x0, y0, x1, y1),
        geometricMask: ManuallyDrop::new(Some(mask)),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    };
    unsafe {
        target.PushLayer(&params, None::<&ID2D1Layer>);
    }
    let drawn = draw(target);
    unsafe {
        target.PopLayer();
    }
    drop(ManuallyDrop::into_inner(params.geometricMask));
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    drawn
}

fn place_text(
    target: &ID2D1DCRenderTarget,
    write: &IDWriteFactory,
    text: &str,
    size_dip: f32,
    weight: i32,
    scale: f32,
    x: f32,
    y: f32,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    leading: bool,
) -> Result<()> {
    let format = text_format(write, "Segoe UI Variable Text", weight, size_dip * scale)?;
    // Leading and near: the layout box is 400 DIP wide, so center/center alignment
    // would park the glyphs in the middle of that box instead of on (x, y).
    unsafe {
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
    }
    let chars = wide(text);
    let body = &chars[..chars.len().saturating_sub(1)];
    let layout = unsafe { write.CreateTextLayout(body, &format, 400.0 * scale, 40.0 * scale)? };
    pin_weight_layout(&layout, weight, body.len() as u32);
    tabular(write, &layout, body.len() as u32);
    let mut metrics = DWRITE_TEXT_METRICS::default();
    unsafe { layout.GetMetrics(&mut metrics)? };
    // Glyphs can paint past the typographic width. End-anchored runs (the pill
    // label and the footer) pull that spill back so the ink stops at x + width.
    let spill = if leading {
        unsafe { layout.GetOverhangMetrics() }
            .map(|over| over.right.max(0.0))
            .unwrap_or(0.0)
    } else {
        0.0
    };
    let origin = if leading {
        point(x - spill, y - metrics.height * 0.5)
    } else {
        point(x - metrics.width * 0.5, y - metrics.height * 0.5)
    };
    unsafe {
        target.DrawTextLayout(origin, &layout, brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}

fn measure_layout(
    write: &IDWriteFactory,
    text: &str,
    size_dip: f32,
    weight: i32,
    scale: f32,
) -> f32 {
    let Ok(format) = text_format(write, "Segoe UI Variable Text", weight, size_dip * scale) else {
        return 0.0;
    };
    let chars = wide(text);
    let body = &chars[..chars.len().saturating_sub(1)];
    let Ok(layout) =
        (unsafe { write.CreateTextLayout(body, &format, 400.0 * scale, 40.0 * scale) })
    else {
        return 0.0;
    };
    pin_weight_layout(&layout, weight, body.len() as u32);
    tabular(write, &layout, body.len() as u32);
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        return 0.0;
    }
    metrics.width
}

fn tabular(
    write: &IDWriteFactory,
    layout: &windows::Win32::Graphics::DirectWrite::IDWriteTextLayout,
    len: u32,
) {
    if let Ok(typo) = unsafe { write.CreateTypography() } {
        unsafe {
            let _ = typo.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            });
            let _ = layout.SetTypography(
                &typo,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: len,
                },
            );
        }
    }
}

fn translate(x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: x,
        M32: y,
    }
}

fn mul(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

fn draw_label(
    target: &ID2D1DCRenderTarget,
    write: &IDWriteFactory,
    geometry: &Geometry,
    _values: &Values,
    text: &str,
    scale: f32,
    pill_left: f32,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
) -> Result<()> {
    let format = text_format(
        write,
        &geometry.label.font,
        geometry.label.weight,
        geometry.label.size_dip * scale,
    )?;
    let chars = wide(text);
    let body = &chars[..chars.len().saturating_sub(1)];
    let len = body.len() as u32;
    let layout = unsafe { write.CreateTextLayout(body, &format, 400.0 * scale, 40.0 * scale)? };
    pin_weight_layout(&layout, geometry.label.weight, len);
    if geometry.label.tabular {
        if let Ok(typo) = unsafe { write.CreateTypography() } {
            unsafe {
                let _ = typo.AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                });
                let _ = layout.SetTypography(
                    &typo,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: len,
                    },
                );
            }
        }
    }
    let mut metrics = DWRITE_TEXT_METRICS::default();
    unsafe { layout.GetMetrics(&mut metrics)? };
    let y = values_y(geometry, scale) - metrics.height * 0.5;
    let x = if geometry.label.center_in_left_of_mark {
        let right = snap(
            geometry.pill.right_edge - geometry.pill.width_compact,
            scale,
        );
        let left = snap(pill_left, scale);
        (left + right) * 0.5 - metrics.width * 0.5
    } else {
        snap(pill_left + geometry.label.x_from_pill_left, scale)
    };
    let _ = geometry.label.align_center;
    unsafe {
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
        target.DrawTextLayout(
            point(x, y),
            &layout,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
    }
    Ok(())
}

fn values_y(geometry: &Geometry, scale: f32) -> f32 {
    snap(geometry.label.center_y, scale)
}

fn draw_sunrise(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    geometry: &Geometry,
    values: &Values,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    scale: f32,
    opacity: f32,
) -> Result<()> {
    let sun = &geometry.sunrise;
    let cx = snap(sun.disc_x + sun.sun_dx, scale);
    let base_y = snap(sun.disc_y + sun.sun_dy, scale);
    let dy = values.sun_dy * scale;
    let radius = snap(sun.dome_radius, scale);
    let clip = rect(
        cx + snap(sun.clip_x, scale),
        base_y + snap(sun.clip_y, scale),
        cx + snap(sun.clip_x + sun.clip_w, scale),
        base_y + snap(sun.clip_y + sun.clip_h, scale),
    );
    unsafe {
        target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let geo = semicircle(factory, cx, base_y + dy, radius)?;
        target.FillGeometry(&geo, brush, None::<&ID2D1Brush>);
        target.PopAxisAlignedClip();
    }
    let hw = snap(sun.horizon_w, scale) * values.horizon_scale_x;
    let hh = snap(sun.horizon_h, scale).max(1.0);
    let hx = cx - snap(sun.horizon_w, scale) * 0.5 * values.horizon_scale_x;
    let horizon = D2D1_ROUNDED_RECT {
        rect: rect(
            hx,
            base_y + snap(sun.horizon_y, scale),
            hx + hw,
            base_y + snap(sun.horizon_y, scale) + hh,
        ),
        radiusX: hh * 0.5,
        radiusY: hh * 0.5,
    };
    unsafe {
        target.FillRoundedRectangle(&horizon, brush);
    }
    let ray_brush = brush_alpha(target, brush, values.rays_opacity * opacity)?;
    let width = snap(sun.ray_width, scale).max(1.0);
    for ray in &sun.rays {
        let rad = ray.angle_deg.to_radians();
        let (cos, sin) = (rad.cos(), rad.sin());
        let r0 = (ray.r0 + values.ray_offset) * scale;
        let r1 = (ray.r1 + values.ray_offset) * scale;
        unsafe {
            target.DrawLine(
                point(cx + cos * r0, base_y + sin * r0),
                point(cx + cos * r1, base_y + sin * r1),
                &ray_brush,
                width,
                stroke,
            );
        }
    }
    Ok(())
}

fn draw_ring(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    geometry: &Geometry,
    values: &Values,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    stroke: &ID2D1StrokeStyle,
    track: Color,
    scale: f32,
    opacity: f32,
) -> Result<()> {
    if values.progress_alpha <= 0.001 {
        return Ok(());
    }
    let sun = &geometry.sunrise;
    let cx = sun.disc_x * scale;
    let cy = sun.disc_y * scale;
    // Radius 11 and stroke 2 are the centerline and width. At 1.5x the centerline
    // is 16.5 px; rounding that to 17 pushes the outer edge 1 px toward the cap.
    // The ring sits 2 DIP inside the 28 DIP mark (outer radius 12 DIP).
    let radius = geometry.ring.radius * scale;
    let width = (geometry.ring.stroke * scale).max(1.0);
    let alpha = opacity * values.progress_alpha;
    let track_brush = solid_brush(target, track, alpha)?;
    let arc = brush_alpha(target, brush, alpha)?;
    unsafe {
        target.DrawEllipse(&ellipse(cx, cy, radius), &track_brush, width, stroke);
    }
    if values.progress <= 0.001 {
        return Ok(());
    }
    if values.progress >= 0.9995 {
        unsafe {
            target.DrawEllipse(&ellipse(cx, cy, radius), &arc, width, stroke);
        }
        return Ok(());
    }
    let sweep = values.progress * 360.0;
    let start = polar(cx, cy, radius, geometry.ring.start_angle_deg);
    let end = polar(cx, cy, radius, geometry.ring.start_angle_deg + sweep);
    let geo = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { geo.Open()? };
    unsafe {
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: end,
            size: D2D_SIZE_F {
                width: radius,
                height: radius,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if sweep > 180.0 {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        target.DrawGeometry(&geo, &arc, width, stroke);
    }
    Ok(())
}

fn draw_bar(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    geometry: &Geometry,
    values: &Values,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    scale: f32,
) -> Result<()> {
    if values.progress_alpha <= 0.001 || values.progress <= 0.001 {
        return Ok(());
    }
    let height = snap(geometry.bar.height, scale).max(1.0);
    let bar = rect(x0, y1 - height, x0 + (x1 - x0) * values.progress, y1);
    let pill = rounded_path(factory, x0, y0, x1, y1, (y1 - y0) * 0.5)?;
    let mask: ID2D1Geometry = pill.cast()?;
    let params = D2D1_LAYER_PARAMETERS {
        contentBounds: rect(x0, y0, x1, y1),
        geometricMask: ManuallyDrop::new(Some(mask)),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: identity(),
        opacity: values.progress_alpha,
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    };
    unsafe {
        target.PushLayer(&params, None::<&ID2D1Layer>);
        target.FillRectangle(&bar, brush);
        target.PopLayer();
    }
    Ok(())
}

pub fn paint_badge(
    target: &ID2D1DCRenderTarget,
    factory: &ID2D1Factory,
    geometry: &Geometry,
    cx: f32,
    cy: f32,
    diameter: f32,
    fill: Color,
    stroke_color: Color,
    accent: Color,
) -> Result<()> {
    let stroke = round_stroke(factory)?;
    let radius = diameter * 0.5;
    let fill_b = solid_brush(target, fill, 1.0)?;
    let line = solid_brush(target, stroke_color, 1.0)?;
    let mark = solid_brush(target, accent, 1.0)?;
    unsafe {
        target.FillEllipse(&ellipse(cx, cy, radius - 0.5), &fill_b);
        target.DrawEllipse(&ellipse(cx, cy, radius - 1.0), &line, 1.0, None);
    }
    let disc = 28.0;
    let glyph = diameter / disc;
    let sun = &geometry.sunrise;
    let ox = cx - sun.disc_x * glyph;
    let oy = cy - sun.disc_y * glyph;
    unsafe {
        target.SetTransform(&Matrix3x2 {
            M11: glyph,
            M12: 0.0,
            M21: 0.0,
            M22: glyph,
            M31: ox,
            M32: oy,
        });
    }
    let idle = geometry.idle;
    draw_sunrise(target, factory, geometry, &idle, &mark, &stroke, 1.0, 1.0)?;
    unsafe {
        target.SetTransform(&identity());
    }
    Ok(())
}

fn shadow_bitmap(
    target: &ID2D1DCRenderTarget,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    px_w: i32,
    px_h: i32,
    scale: f32,
    theme: &crate::scene::Theme,
    _opacity: f32,
) -> Result<Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap>> {
    if px_w <= 0 || px_h <= 0 || theme.shadows.is_empty() {
        return Ok(None);
    }
    let w = px_w as usize;
    let h = px_h as usize;
    let mut mask = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            mask[y * w + x] = round_alpha(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1, radius);
        }
    }
    let mut image = vec![0u8; w * h * 4];
    for shadow in &theme.shadows {
        // Daybreak stdDev is the gaussian sigma (D2D shadow StandardDeviation),
        // not a blur radius. Scale dy and sigma by dsf once. A half-pixel dy
        // stays fractional: rounding 1.5 and 4.5 up to 2 and 5 drops the 150%
        // shadow a third of a DIP too far.
        let blurred = blur(&mask, w, h, shadow.std_dev * scale);
        let dy = shadow.dy * scale;
        for y in 0..h {
            let sy = y as f32 - dy;
            let y0 = sy.floor() as i32;
            let frac = sy - y0 as f32;
            for x in 0..w {
                let a0 = shadow_sample(&blurred, w, h, x, y0);
                let a1 = shadow_sample(&blurred, w, h, x, y0 + 1);
                let a = (a0 * (1.0 - frac) + a1 * frac) * shadow.color.a;
                if a <= 0.0 {
                    continue;
                }
                let i = (y * w + x) * 4;
                blend_premul(&mut image[i..i + 4], shadow.color, a);
            }
        }
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let bitmap = unsafe {
        target.CreateBitmap(
            D2D_SIZE_U {
                width: px_w as u32,
                height: px_h as u32,
            },
            Some(image.as_ptr().cast()),
            (w * 4) as u32,
            &props,
        )?
    };
    Ok(Some(bitmap))
}

fn shadow_sample(blurred: &[f32], w: usize, h: usize, x: usize, y: i32) -> f32 {
    if y < 0 || y >= h as i32 {
        0.0
    } else {
        blurred[y as usize * w + x]
    }
}

fn blend_premul(pixel: &mut [u8], color: Color, alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    let src_a = (a * 255.0).round() as u8;
    let src = [
        (color.b * a * 255.0).round() as u8,
        (color.g * a * 255.0).round() as u8,
        (color.r * a * 255.0).round() as u8,
        src_a,
    ];
    let inv = 255 - src_a as u16;
    for (dst, src) in pixel.iter_mut().zip(src) {
        *dst = src + ((*dst as u16 * inv) / 255) as u8;
    }
}

fn round_alpha(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> f32 {
    let w = (right - left).max(1.0);
    let h = (bottom - top).max(1.0);
    let r = radius.max(0.0).min(w * 0.5).min(h * 0.5);
    let cx = x.clamp(left + r, (right - r).max(left + r));
    let cy = y.clamp(top + r, (bottom - r).max(top + r));
    let dx = x - cx;
    let dy = y - cy;
    let dist = (dx * dx + dy * dy).sqrt() - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

fn blur(src: &[f32], w: usize, h: usize, std: f32) -> Vec<f32> {
    if std < 0.35 {
        return src.to_vec();
    }
    let radius = (std * 3.0).ceil() as i32;
    let mut kernel = Vec::new();
    let mut sum = 0.0;
    for i in -radius..=radius {
        let x = i as f32 / std;
        let v = (-0.5 * x * x).exp();
        kernel.push(v);
        sum += v;
    }
    for value in &mut kernel {
        *value /= sum;
    }
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let sx = (x as i32 + k as i32 - radius).clamp(0, w as i32 - 1) as usize;
                acc += src[y * w + sx] * weight;
            }
            tmp[y * w + x] = acc;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (k, weight) in kernel.iter().enumerate() {
                let sy = (y as i32 + k as i32 - radius).clamp(0, h as i32 - 1) as usize;
                acc += tmp[sy * w + x] * weight;
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn semicircle(
    factory: &ID2D1Factory,
    cx: f32,
    cy: f32,
    radius: f32,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1PathGeometry> {
    let geo = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { geo.Open()? };
    unsafe {
        sink.BeginFigure(point(cx - radius, cy), D2D1_FIGURE_BEGIN_FILLED);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: point(cx + radius, cy),
            size: D2D_SIZE_F {
                width: radius,
                height: radius,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
    }
    Ok(geo)
}

fn rounded_path(
    factory: &ID2D1Factory,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1RoundedRectangleGeometry> {
    unsafe {
        factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
            rect: rect(x0, y0, x1, y1),
            radiusX: radius,
            radiusY: radius,
        })
    }
}

fn round_stroke(factory: &ID2D1Factory) -> Result<ID2D1StrokeStyle> {
    unsafe {
        factory.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                dashStyle: D2D1_DASH_STYLE_SOLID,
                dashOffset: 0.0,
            },
            None,
        )
    }
}

fn text_format(
    write: &IDWriteFactory,
    family: &str,
    weight: i32,
    size: f32,
) -> Result<IDWriteTextFormat> {
    // "Segoe UI Variable Text" is a static cut on some Windows builds. Asking
    // the v1 factory for weight 600 then returns Regular, and SetFontAxisValues
    // on that face is ignored. Prefer the typographic collection, and if 600
    // still measures like 400, use Segoe UI's real semibold face.
    // A frozen variable cut falls back to Segoe UI's static semibold file.
    // That path must not go back through the axis factory, which is what
    // resolved the cut to Regular in the first place.
    if weight >= 600 && variable_weight_is_static(write, family) {
        return build_static(write, "Segoe UI", weight, size);
    }
    build_format(write, family, weight, size)
}

fn variable_weight_is_static(write: &IDWriteFactory, family: &str) -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static CHOICE: AtomicU8 = AtomicU8::new(0);
    match CHOICE.load(Ordering::Acquire) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    let Some(semi) = build_format(write, family, 600, 12.0).ok() else {
        CHOICE.store(2, Ordering::Release);
        return true;
    };
    let Some(regular) = build_format(write, family, 400, 12.0).ok() else {
        CHOICE.store(2, Ordering::Release);
        return true;
    };
    let semi_m = probe_face(write, &semi, 600);
    let regular_m = probe_face(write, &regular, 400);
    let grown = semi_m.advance - regular_m.advance;
    let static_note = build_static(write, "Segoe UI", 600, 12.0)
        .ok()
        .map(|format| probe_face(write, &format, 600));
    // "Segoe UI Variable Text" is ahead of "Segoe UI" in the draw script's
    // font stack. A variable cut whose 600 advance barely leaves 400 is the
    // static text master, and CSS then falls through to Segoe UI semibold.
    // That is the face whose "24m" is ~26 DIP.
    let static_is_semibold = static_note
        .as_ref()
        .is_some_and(|face| face.advance >= semi_m.advance + 1.0 && semi_m.advance < 25.5);
    let frozen = grown < 0.4 || static_is_semibold;
    CHOICE.store(if frozen { 2 } else { 1 }, Ordering::Release);
    println!(
        "weight probe {family} advance {adv_s:.2}/{adv_r:.2} before-pin {pre:.2} ink {ink_s:.2}/{ink_r:.2} face {face_s}/{face_r} wght {wght:.0} opsz {opsz:.1} -> {chosen} static-segoe {static_adv}",
        adv_s = semi_m.advance,
        adv_r = regular_m.advance,
        pre = semi_m.before,
        ink_s = semi_m.ink,
        ink_r = regular_m.ink,
        face_s = semi_m.face,
        face_r = regular_m.face,
        wght = semi_m.wght,
        opsz = semi_m.opsz,
        chosen = if frozen { "Segoe UI" } else { family },
        static_adv = static_note
            .as_ref()
            .map(|m| format!("{:.2}/ink {:.2}", m.advance, m.ink))
            .unwrap_or_else(|| "n/a".to_string()),
    );
    frozen
}

struct FaceProbe {
    advance: f32,
    before: f32,
    ink: f32,
    face: i32,
    wght: f32,
    opsz: f32,
}

fn probe_face(write: &IDWriteFactory, format: &IDWriteTextFormat, weight: i32) -> FaceProbe {
    let empty = FaceProbe {
        advance: 0.0,
        before: 0.0,
        ink: 0.0,
        face: 0,
        wght: 0.0,
        opsz: 0.0,
    };
    let chars = wide("24m");
    let body = &chars[..chars.len().saturating_sub(1)];
    let Ok(layout) = (unsafe { write.CreateTextLayout(body, format, 400.0, 40.0) }) else {
        return empty;
    };
    let before = layout_advance(&layout);
    pin_weight_layout(&layout, weight, body.len() as u32);
    tabular(write, &layout, body.len() as u32);
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        return empty;
    }
    let mut face = DWRITE_FONT_WEIGHT_NORMAL;
    let _ = unsafe { layout.GetFontWeight(0, &mut face, None) };
    let (wght, opsz) = layout_axes(&layout);
    FaceProbe {
        advance: metrics.width,
        before,
        ink: ink_px(&layout, &metrics),
        face: face.0,
        wght,
        opsz,
    }
}

fn layout_advance(layout: &IDWriteTextLayout) -> f32 {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_err() {
        0.0
    } else {
        metrics.width
    }
}

fn layout_axes(layout: &IDWriteTextLayout) -> (f32, f32) {
    let Ok(variable) = layout.cast::<IDWriteTextLayout4>() else {
        return (0.0, 0.0);
    };
    let count = unsafe { variable.GetFontAxisValueCount(0) } as usize;
    if count == 0 {
        return (0.0, 0.0);
    }
    let mut axes = vec![
        DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: 0.0,
        };
        count
    ];
    if unsafe { variable.GetFontAxisValues(0, &mut axes, None) }.is_err() {
        return (0.0, 0.0);
    }
    let value = |tag: u32| {
        axes.iter()
            .find(|axis| axis.axisTag == DWRITE_FONT_AXIS_TAG(tag))
            .map(|axis| axis.value)
            .unwrap_or(0.0)
    };
    (
        value(DWRITE_FONT_AXIS_TAG_WEIGHT.0),
        value(DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE.0),
    )
}

fn ink_px(layout: &IDWriteTextLayout, metrics: &DWRITE_TEXT_METRICS) -> f32 {
    let Some(over) = unsafe { layout.GetOverhangMetrics() }.ok() else {
        return metrics.width;
    };
    let ink = metrics.layoutWidth + over.left + over.right;
    if ink > 0.5 {
        ink
    } else {
        metrics.width
    }
}

fn build_format(
    write: &IDWriteFactory,
    family: &str,
    weight: i32,
    size: f32,
) -> Result<IDWriteTextFormat> {
    let name = wide(family);
    let locale = wide("en-us");
    // opsz tracks the em size. Leaving it unset keeps the small optical master,
    // and "24m" at 12/600 then measures like regular text (~24 DIP, not ~26).
    let axes = [
        DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: weight as f32,
        },
        DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE,
            value: size.max(1.0),
        },
    ];
    let weight_only = [axes[0]];
    if let Ok(factory) = write.cast::<IDWriteFactory6>() {
        if let Ok(collection) = unsafe {
            factory.GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)
        } {
            for axes in [&axes[..], &weight_only[..]] {
                if let Ok(format) = unsafe {
                    factory.CreateTextFormat(
                        windows::core::PCWSTR(name.as_ptr()),
                        &collection,
                        axes,
                        size.max(1.0),
                        windows::core::PCWSTR(locale.as_ptr()),
                    )
                } {
                    return format.cast();
                }
            }
        }
    }
    build_static(write, family, weight, size)
}

fn build_static(
    write: &IDWriteFactory,
    family: &str,
    weight: i32,
    size: f32,
) -> Result<IDWriteTextFormat> {
    let name = wide(family);
    let locale = wide("en-us");
    let face = if weight >= 600 {
        DWRITE_FONT_WEIGHT_SEMI_BOLD
    } else {
        DWRITE_FONT_WEIGHT_NORMAL
    };
    let format = unsafe {
        write.CreateTextFormat(
            windows::core::PCWSTR(name.as_ptr()),
            None::<&IDWriteFontCollection>,
            face,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size.max(1.0),
            windows::core::PCWSTR(locale.as_ptr()),
        )?
    };
    pin_weight_format(&format, weight);
    Ok(format)
}

fn axes_with_weight(current: &[DWRITE_FONT_AXIS_VALUE], weight: f32) -> Vec<DWRITE_FONT_AXIS_VALUE> {
    let mut axes = current.to_vec();
    if let Some(axis) = axes
        .iter_mut()
        .find(|axis| axis.axisTag == DWRITE_FONT_AXIS_TAG_WEIGHT)
    {
        axis.value = weight;
    } else {
        axes.push(DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: weight,
        });
    }
    axes
}

fn pin_weight_format(format: &IDWriteTextFormat, weight: i32) {
    let Ok(format) = format.cast::<IDWriteTextFormat3>() else {
        return;
    };
    let weight = weight as f32;
    let count = unsafe { format.GetFontAxisValueCount() } as usize;
    let axes = if count == 0 {
        axes_with_weight(&[], weight)
    } else {
        let mut current = vec![
            DWRITE_FONT_AXIS_VALUE {
                axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                value: weight,
            };
            count
        ];
        if unsafe { format.GetFontAxisValues(&mut current) }.is_err() {
            return;
        }
        axes_with_weight(&current, weight)
    };
    let _ = unsafe { format.SetFontAxisValues(&axes) };
}

fn pin_weight_layout(layout: &IDWriteTextLayout, weight: i32, len: u32) {
    let Ok(variable) = layout.cast::<IDWriteTextLayout4>() else {
        return;
    };
    let weight = weight as f32;
    let mut font_size = 0.0f32;
    let _ = unsafe { layout.GetFontSize(0, &mut font_size, None) };
    let count = unsafe { variable.GetFontAxisValueCount(0) } as usize;
    let mut axes = if count == 0 {
        Vec::new()
    } else {
        let mut current = vec![
            DWRITE_FONT_AXIS_VALUE {
                axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
                value: weight,
            };
            count
        ];
        if unsafe { variable.GetFontAxisValues(0, &mut current, None) }.is_err() {
            Vec::new()
        } else {
            current
        }
    };
    // SetFontWeight snaps a variable face to its static regular cut. The axis
    // values are the weight. opsz stays on the em size so the text master,
    // not the small one, draws the label.
    set_axis(&mut axes, DWRITE_FONT_AXIS_TAG_WEIGHT, weight);
    if font_size > 0.0 {
        set_axis(&mut axes, DWRITE_FONT_AXIS_TAG_OPTICAL_SIZE, font_size);
    }
    let _ = unsafe {
        variable.SetFontAxisValues(
            &axes,
            DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: len,
            },
        )
    };
}

fn set_axis(axes: &mut Vec<DWRITE_FONT_AXIS_VALUE>, tag: DWRITE_FONT_AXIS_TAG, value: f32) {
    if let Some(axis) = axes.iter_mut().find(|axis| axis.axisTag == tag) {
        axis.value = value;
    } else {
        axes.push(DWRITE_FONT_AXIS_VALUE {
            axisTag: tag,
            value,
        });
    }
}

fn brush_alpha(
    target: &ID2D1DCRenderTarget,
    brush: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    alpha: f32,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    let color = unsafe { brush.GetColor() };
    solid_brush(
        target,
        Color {
            r: color.r,
            g: color.g,
            b: color.b,
            a: 1.0,
        },
        alpha,
    )
}

fn identity() -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: 0.0,
        M32: 0.0,
    }
}

fn solid_brush(
    target: &ID2D1DCRenderTarget,
    color: Color,
    alpha: f32,
) -> Result<windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> {
    let mut color = color;
    color.a *= alpha;
    unsafe { target.CreateSolidColorBrush(&color_f(color), None) }
}

fn color_f(color: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

fn scale_about(ox: f32, oy: f32, scale: f32) -> Matrix3x2 {
    let scale = if scale.is_finite() {
        scale.max(0.01)
    } else {
        1.0
    };
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: ox * (1.0 - scale),
        M32: oy * (1.0 - scale),
    }
}

fn snap(dip: f32, scale: f32) -> f32 {
    (dip * scale).round()
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn point(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

fn ellipse(cx: f32, cy: f32, radius: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: point(cx, cy),
        radiusX: radius.max(0.0),
        radiusY: radius.max(0.0),
    }
}

fn polar(cx: f32, cy: f32, radius: f32, deg: f32) -> D2D_POINT_2F {
    let rad = deg.to_radians();
    point(cx + radius * rad.cos(), cy + radius * rad.sin())
}

#[allow(dead_code)]
fn _font_fallback_name() -> windows::core::PCWSTR {
    w!("Segoe UI")
}

#[cfg(test)]
impl Renderer {
    fn copy_bgra(&self) -> Vec<u8> {
        let n = (self.px_w.max(0) * self.px_h.max(0) * 4) as usize;
        if self.bits.is_null() || n == 0 {
            return Vec::new();
        }
        unsafe { std::slice::from_raw_parts(self.bits, n).to_vec() }
    }
}

#[cfg(test)]
mod snapshot {
    use super::*;
    use crate::scene;

    #[test]
    #[ignore = "Windows CI renders these PNGs and uploads them"]
    fn snapshot_pngs() {
        let geometry = scene::shipped().expect("geometry");
        let mut renderer = Renderer::new().expect("renderer");
        let dir =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/overlay-snapshots");
        std::fs::create_dir_all(&dir).expect("snapshot dir");
        let clock = crate::app::format_user_time(&windows::Win32::Foundation::SYSTEMTIME {
            wHour: 16,
            wMinute: 31,
            ..windows::Win32::Foundation::SYSTEMTIME::default()
        });
        let secondary = format!("left · ends {clock}");
        println!("footer clock 16:31 via GetTimeFormatEx(LOCALE_NAME_USER_DEFAULT, TIME_NOSECONDS) = {clock:?}");
        let label_dip = renderer.text_dip("24m", 12.0, 600, 96.0);
        println!(
            "hover label 24m size=12 weight=600 tabular=1 text_dip={label_dip:.2} pill_w={:.2}",
            panel::pill_width(label_dip)
        );
        let scales = [(96.0_f32, "100"), (144.0, "150")];
        let themes = [(false, "dark"), (true, "light")];
        for (dpi, scale_name) in scales {
            for (light, theme) in themes {
                render_png(
                    &mut renderer,
                    &geometry,
                    &dir,
                    &format!("rest-{theme}-{scale_name}"),
                    dpi,
                    light,
                    Panel::default(),
                    &secondary,
                );
                let hover = Panel {
                    reveal: 1.0,
                    label: 1.0,
                    pill_label: 1.0,
                    ..Panel::default()
                };
                let text_dip = renderer.text_dip("24m", 12.0, 600, dpi);
                let pill_w = panel::pill_width(text_dip);
                let room = panel::label_room(panel::pill_rect(1.0, pill_w), text_dip);
                let shown = hover.label * hover.pill_label * room;
                println!(
                    "hover-{theme}-{scale_name} text_dip={text_dip:.2} pill={pill_w:.1}x28 label={:.3} pill_label={:.3} hover_tint={:.3} room={room:.3} shown={shown:.3}",
                    hover.label, hover.pill_label, hover.hover
                );
                render_png(
                    &mut renderer,
                    &geometry,
                    &dir,
                    &format!("hover-{theme}-{scale_name}"),
                    dpi,
                    light,
                    hover,
                    &secondary,
                );
                render_png(
                    &mut renderer,
                    &geometry,
                    &dir,
                    &format!("panel-{theme}-{scale_name}"),
                    dpi,
                    light,
                    Panel {
                        reveal: 1.0,
                        open_w: 1.0,
                        open_h: 1.0,
                        surface: 1.0,
                        content: 1.0,
                        pill_label: 0.0,
                        ..Panel::default()
                    },
                    &secondary,
                );
            }
        }
        let origin = Panel {
            reveal: 1.0,
            label: 1.0,
            pill_label: 1.0,
            ..Panel::default()
        };
        let timeline = panel::expand(&origin, false);
        let text_dip = renderer.text_dip("24m", 12.0, 600, 96.0);
        let pill_w = panel::pill_width(text_dip);
        let expect = [
            (0.0_f32, 71.0, 28.0, 0.0, 1.0),
            (30.0, 178.0, 54.0, 0.0, 0.03),
            (60.0, 226.0, 67.0, 0.78, 0.0),
            (90.0, 242.0, 71.0, 0.97, 0.0),
            (120.0, 247.0, 72.0, 1.0, 0.0),
            (150.0, 248.0, 72.0, 1.0, 0.0),
            (180.0, 248.0, 72.0, 1.0, 0.0),
        ];
        for (t, ew, eh, ec, el) in expect {
            let panel = panel::sample(&origin, &timeline.tracks, t);
            let shape = panel::container(panel.reveal, pill_w, panel.open_w, panel.open_h);
            println!(
                "expand t={t:.0}ms container={:.2}x{:.2} @({:.2},{:.2}) content={:.4} pill_label={:.4} label={:.4} expected~{ew:.0}x{eh:.0} content~{ec:.2} pill_label~{el:.2} pill_w={pill_w:.2}",
                shape.w, shape.h, shape.x, shape.y, panel.content, panel.pill_label, panel.label
            );
            render_png(
                &mut renderer,
                &geometry,
                &dir,
                &format!("expand-dark-100-{:03}", t as i32),
                96.0,
                false,
                panel,
                &secondary,
            );
        }
    }

    fn render_png(
        renderer: &mut Renderer,
        geometry: &Geometry,
        dir: &std::path::Path,
        name: &str,
        dpi: f32,
        light: bool,
        panel: Panel,
        secondary: &str,
    ) {
        let scale = dpi / 96.0;
        let label = "24m";
        let text_dip = renderer.text_dip(label, panel::label_size(label), 600, dpi);
        let mut values = geometry.idle;
        values.progress = 0.62;
        values.progress_alpha = 1.0;
        let frame = Frame {
            values,
            light,
            high_contrast: false,
            hc_window: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            hc_text: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            hc_gray: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            hc_highlight: Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            hc_highlight_text: Color {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            label: Some(label.to_string()),
            panel,
            text_dip,
            primary: "24m".to_string(),
            secondary: secondary.to_string(),
            warn_text: false,
            selected: Control::M60,
            hot: Control::None,
            pressed: Control::None,
            focus: Control::None,
            focus_visible: false,
            dpi,
            origin_x: 0,
            origin_y: 0,
            px_w: (geometry.canvas_w * scale).round() as i32,
            px_h: (geometry.canvas_h * scale).round() as i32,
        };
        renderer.draw_frame(geometry, &frame).expect(name);
        let bgra = renderer.copy_bgra();
        let rgba = straight_rgba(&bgra);
        assert!(
            rgba.chunks(4).any(|px| px[3] > 0),
            "{name} rendered an empty frame"
        );
        let path = dir.join(format!("{name}.png"));
        let file = std::fs::File::create(&path).expect("png file");
        let mut encoder = png::Encoder::new(file, frame.px_w as u32, frame.px_h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(&rgba).expect("png data");
    }

    fn straight_rgba(bgra: &[u8]) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(bgra.len());
        let (pixels, _) = bgra.as_chunks::<4>();
        for px in pixels {
            let alpha = px[3];
            if alpha == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let scale = 255.0 / f32::from(alpha);
            for channel in [px[2], px[1], px[0]] {
                let straight = (f32::from(channel) * scale).round().min(255.0);
                rgba.push(straight as u8);
            }
            rgba.push(alpha);
        }
        rgba
    }
}
