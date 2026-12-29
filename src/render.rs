//! Draws the notch into a small bitmap and hands it to Windows.
//!
//! Software Direct2D keeps memory low: a GPU device costs far more than these few pixels need.

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA},
    },
};

use crate::eyes::Pose;

const RESTING: (f32, f32) = (200.0, 32.0);
const OPEN: (f32, f32) = (440.0, 240.0);
const CORNER: f32 = 16.0;
/// Faint layers around each eye. More are smoother and slower.
const GLOW_STEPS: u32 = 5;

const BLACK: D2D1_COLOR_F = rgb(0, 0, 0);
const WHITE: D2D1_COLOR_F = rgb(255, 255, 255);
const GREY: D2D1_COLOR_F = rgb(170, 175, 185);
const VISOR: D2D1_COLOR_F = rgb(16, 24, 32);
const LED: D2D1_COLOR_F = rgb(90, 220, 255);

/// Everything on screen. Equal frames look the same, so the second is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub openness: f32,
    pub eyes: Option<Pose>,
    pub time: String,
    pub date: String,
}

pub struct Renderer {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    small: IDWriteTextFormat,
    large: IDWriteTextFormat,
    surface: Surface,
    scale: f32,
}

impl Renderer {
    pub fn new(scale: f32) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&WHITE, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let surface = Surface::new((OPEN.0 * scale).ceil() as i32, (OPEN.1 * scale).ceil() as i32)?;
            Ok(Self { target, brush, small: text_format(&write, 14.0)?, large: text_format(&write, 34.0)?, surface, scale })
        }
    }

    /// Size in pixels of the notch at this openness.
    pub fn size(&self, openness: f32) -> SIZE {
        SIZE {
            cx: (mix(RESTING.0, OPEN.0, openness) * self.scale).round() as i32,
            cy: (mix(RESTING.1, OPEN.1, openness) * self.scale).round() as i32,
        }
    }

    pub fn draw(&self, window: HWND, center_x: i32, top: i32, frame: &Frame) -> Result<()> {
        let size = self.size(frame.openness);
        let (width, height) = (size.cx as f32 / self.scale, size.cy as f32 / self.scale);
        unsafe {
            self.target.BindDC(self.surface.dc, &RECT { left: 0, top: 0, right: size.cx, bottom: size.cy })?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            // Starts above the top edge, so only the bottom corners show as round.
            self.fill((0.0, -CORNER, width, height), CORNER, BLACK, 1.0);
            self.contents(width, height, frame);
            self.target.EndDraw(None, None)?;

            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let position = POINT { x: center_x - size.cx / 2, y: top };
            UpdateLayeredWindow(
                window,
                None,
                Some(&position),
                Some(&size),
                Some(self.surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    fn contents(&self, width: f32, height: f32, frame: &Frame) {
        let open = frame.openness;
        // The resting text fades out in the first half of opening, the panel fades in after it.
        let (resting, panel) = ((1.0 - open * 2.0).max(0.0), (open * 2.0 - 1.0).max(0.0));
        if let Some(pose) = frame.eyes {
            let x = mix(46.0, width / 2.0, open);
            let y = mix(height / 2.0, 76.0, open);
            self.eyes(x, y, mix(1.0, 3.4, open), pose, open);
            self.text(&frame.time, &self.small, (76.0, 0.0, width - 14.0, height), WHITE, resting);
            self.text(&frame.time, &self.large, (0.0, 134.0, width, 184.0), WHITE, panel);
            self.text(&frame.date, &self.small, (0.0, 186.0, width, 212.0), GREY, panel);
        } else {
            self.text(&frame.time, &self.small, (0.0, 0.0, width, height), WHITE, resting);
            self.text(&frame.time, &self.large, (0.0, 80.0, width, 130.0), WHITE, panel);
            self.text(&frame.date, &self.small, (0.0, 134.0, width, 160.0), GREY, panel);
        }
    }

    /// `happy` runs from 0 to 1 and raises the lower lids, leaving two arches.
    fn eyes(&self, x: f32, y: f32, scale: f32, pose: Pose, happy: f32) {
        let plate = (x - 25.0 * scale, y - 11.0 * scale, x + 25.0 * scale, y + 11.0 * scale);
        self.fill(plate, 9.0 * scale, VISOR, 1.0);
        let (half_w, half_h) = (4.5 * scale, (6.5 * (1.0 - pose.lid)).max(0.7) * scale);
        let y = y + pose.y * 2.0 * scale;
        let lower_lid = mix(plate.3, y + half_h * 0.3, happy);
        let visible = D2D_RECT_F { left: plate.0, top: plate.1, right: plate.2, bottom: lower_lid };
        unsafe { self.target.PushAxisAlignedClip(&visible, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        for side in [-1.0, 1.0] {
            let x = x + (side * 9.0 + pose.x * 5.0) * scale;
            for step in 0..=GLOW_STEPS {
                let grow = 2.5 * scale * (1.0 - step as f32 / GLOW_STEPS as f32);
                let (w, h) = (half_w + grow, half_h + grow);
                let alpha = if step == GLOW_STEPS { 1.0 } else { 0.07 };
                self.fill((x - w, y - h, x + w, y + h), w.min(h).min(4.0 * scale + grow), LED, alpha);
            }
        }
        unsafe { self.target.PopAxisAlignedClip() };
    }

    fn fill(&self, (left, top, right, bottom): (f32, f32, f32, f32), radius: f32, color: D2D1_COLOR_F, alpha: f32) {
        let shape = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top, right, bottom }, radiusX: radius, radiusY: radius };
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha, ..color });
            self.target.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    fn text(&self, text: &str, format: &IDWriteTextFormat, area: (f32, f32, f32, f32), color: D2D1_COLOR_F, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        let (left, top, right, bottom) = area;
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha, ..color });
            self.target.DrawText(
                &text,
                format,
                &D2D_RECT_F { left, top, right, bottom },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

/// A bitmap Direct2D draws into and Windows reads from.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Surface {
    fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut std::ptr::null_mut(), None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, previous })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn text_format(factory: &IDWriteFactory, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = factory.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(format)
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

fn mix(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}
