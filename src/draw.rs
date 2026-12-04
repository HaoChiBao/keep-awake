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
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

use crate::scene::{Color, Geometry, MarkKind, ProgressKind, Values};
use crate::text::wide;

pub struct Frame {
    pub values: Values,
    pub light: bool,
    pub high_contrast: bool,
    pub hc_window: Color,
    pub hc_text: Color,
    pub hc_gray: Color,
    pub hc_highlight: Color,
    pub label: Option<String>,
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
            px_w: 0,
            px_h: 0,
        })
    }

    pub fn paint(&mut self, hwnd: HWND, geometry: &Geometry, frame: &Frame) -> Result<()> {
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
            present(hwnd, self.mem, frame)?;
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
            target, x0, y0, x1, y1, frame.px_w, frame.px_h, scale, theme, opacity,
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
    unsafe {
        if geometry.label.align_center {
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        } else {
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        }
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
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
    let cx = snap(sun.disc_x, scale);
    let cy = snap(sun.disc_y, scale);
    let radius = snap(geometry.ring.radius, scale);
    let width = snap(geometry.ring.stroke, scale).max(1.0);
    let track_brush = solid_brush(target, track, opacity * values.progress_alpha)?;
    unsafe {
        target.DrawEllipse(&ellipse(cx, cy, radius), &track_brush, width, stroke);
    }
    if values.progress <= 0.001 {
        return Ok(());
    }
    if values.progress >= 0.9995 {
        unsafe {
            target.DrawEllipse(&ellipse(cx, cy, radius), brush, width, stroke);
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
        target.DrawGeometry(&geo, brush, width, stroke);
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
            mask[y * w + x] = capsule_alpha(x as f32 + 0.5, y as f32 + 0.5, x0, y0, x1, y1);
        }
    }
    let mut image = vec![0u8; w * h * 4];
    for shadow in &theme.shadows {
        let blurred = blur(&mask, w, h, shadow.std_dev * scale);
        let dy = (shadow.dy * scale).round() as i32;
        for y in 0..h {
            let sy = y as i32 - dy;
            if sy < 0 || sy >= h as i32 {
                continue;
            }
            for x in 0..w {
                let a = blurred[sy as usize * w + x] * shadow.color.a;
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

fn capsule_alpha(x: f32, y: f32, left: f32, top: f32, right: f32, bottom: f32) -> f32 {
    let height = (bottom - top).max(1.0);
    let radius = height * 0.5;
    let cy = (top + bottom) * 0.5;
    let ax = left + radius;
    let bx = (right - radius).max(ax);
    let px = x.clamp(ax, bx);
    let dx = x - px;
    let dy = y - cy;
    let dist = (dx * dx + dy * dy).sqrt() - radius;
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
    let name = wide(family);
    let locale = wide("en-us");
    let weight = if weight >= 600 {
        DWRITE_FONT_WEIGHT(600)
    } else {
        DWRITE_FONT_WEIGHT_NORMAL
    };
    match unsafe {
        write.CreateTextFormat(
            windows::core::PCWSTR(name.as_ptr()),
            None::<&IDWriteFontCollection>,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size.max(1.0),
            windows::core::PCWSTR(locale.as_ptr()),
        )
    } {
        Ok(format) => Ok(format),
        Err(_) => {
            let fallback = wide("Segoe UI");
            unsafe {
                write.CreateTextFormat(
                    windows::core::PCWSTR(fallback.as_ptr()),
                    None::<&IDWriteFontCollection>,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size.max(1.0),
                    windows::core::PCWSTR(locale.as_ptr()),
                )
            }
        }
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
