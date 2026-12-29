//! Draws the notch into a small bitmap and hands it to Windows.
//!
//! Software Direct2D keeps memory low: a GPU device costs far more than these few pixels need.

use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::{UpdateLayeredWindowIndirect, ULW_ALPHA, UPDATELAYEREDWINDOWINFO},
    },
};

use crate::{
    eyes::Pose,
    led,
    panel::{Area, Item, Look, HEIGHT, WIDTH},
};

const RESTING: (f32, f32) = (200.0, 32.0);
const SMALL: (f32, f32) = (120.0, 6.0);
const OPEN: (f32, f32) = (WIDTH, HEIGHT);
/// Middle of the eyes while resting.
const RESTING_EYES: (f32, f32) = (46.0, 16.0);
const CORNER: f32 = 16.0;

const BLACK: D2D1_COLOR_F = rgb(0, 0, 0);
const WHITE: D2D1_COLOR_F = rgb(255, 255, 255);
const GREY: D2D1_COLOR_F = rgb(170, 175, 185);
const BUTTON: D2D1_COLOR_F = rgb(38, 38, 42);
const HOVER: D2D1_COLOR_F = rgb(68, 68, 76);

/// Everything on screen. Equal frames look the same, so the second is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Rests as a thin bar instead of the usual size.
    pub small: bool,
    pub accent: led::Color,
    pub openness: f32,
    pub eyes: Option<Pose>,
    /// The home tab shows the eyes large; other tabs keep them small in the corner.
    pub big_eyes: bool,
    /// Shown while resting.
    pub icon: &'static str,
    pub text: String,
    pub level: Option<f32>,
    /// Shown while open.
    pub items: Vec<Item>,
    pub hover: Option<usize>,
}

pub struct Renderer {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    small: IDWriteTextFormat,
    row: IDWriteTextFormat,
    value: IDWriteTextFormat,
    large: IDWriteTextFormat,
    icon: IDWriteTextFormat,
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
            let row = text_format(&write, w!("Segoe UI"), 13.0)?;
            row.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let value = text_format(&write, w!("Segoe UI"), 13.0)?;
            value.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            Ok(Self {
                target,
                brush,
                small: text_format(&write, w!("Segoe UI"), 14.0)?,
                row,
                value,
                large: text_format(&write, w!("Segoe UI"), 34.0)?,
                icon: text_format(&write, w!("Segoe MDL2 Assets"), 14.0)?,
                surface,
                scale,
            })
        }
    }

    /// Size in pixels of the notch at this openness.
    pub fn size(&self, openness: f32, small: bool) -> SIZE {
        let resting = if small { SMALL } else { RESTING };
        SIZE {
            cx: (mix(resting.0, OPEN.0, openness) * self.scale).round() as i32,
            cy: (mix(resting.1, OPEN.1, openness) * self.scale).round() as i32,
        }
    }

    /// `shown` is what is on screen now, if anything.
    pub fn draw(&self, window: HWND, center_x: i32, top: i32, frame: &Frame, shown: Option<&Frame>) -> Result<()> {
        if let (Some(pose), true) = (frame.eyes, shown.is_some_and(|shown| only_resting_eyes_moved(shown, frame))) {
            return self.draw_resting_eyes(window, pose, frame.accent);
        }
        let size = self.size(frame.openness, frame.small);
        let (width, height) = (size.cx as f32 / self.scale, size.cy as f32 / self.scale);
        let all = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
        unsafe {
            self.target.BindDC(self.surface.dc, &all)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            // Starts above the top edge, so only the bottom corners show as round.
            self.fill((0.0, -CORNER, width, height), CORNER, BLACK, 1.0);
            self.contents(width, height, frame);
            self.target.EndDraw(None, None)?;
        }
        if let Some(pose) = frame.eyes {
            let (x, y, scale) = if frame.big_eyes { (width / 2.0, 92.0, 2.8) } else { (46.0, 25.0, 1.0) };
            let open = frame.openness;
            let middle = (mix(RESTING_EYES.0, x, open), mix(RESTING_EYES.1, y, open));
            self.paint_eyes(middle, mix(1.0, scale, open), pose, open, frame.accent);
        }
        self.present(window, Some(POINT { x: center_x - size.cx / 2, y: top }), Some(size), all)
    }

    /// The eyes move far more often than anything else, so they get redrawn on their own.
    fn draw_resting_eyes(&self, window: HWND, pose: Pose, accent: led::Color) -> Result<()> {
        self.paint_eyes(RESTING_EYES, 1.0, pose, 0.0, accent);
        let (x, y) = RESTING_EYES;
        let area = RECT {
            left: ((x - led::HALF.0) * self.scale).floor() as i32,
            top: ((y - led::HALF.1) * self.scale).floor() as i32,
            right: ((x + led::HALF.0) * self.scale).ceil() as i32,
            bottom: ((y + led::HALF.1) * self.scale).ceil() as i32,
        };
        self.present(window, None, None, area)
    }

    fn paint_eyes(&self, (x, y): (f32, f32), size: f32, pose: Pose, happy: f32, accent: led::Color) {
        let mut canvas = self.surface.canvas();
        led::paint(&mut canvas, (x * self.scale, y * self.scale), size * self.scale, pose, happy, accent);
    }

    fn present(&self, window: HWND, position: Option<POINT>, size: Option<SIZE>, changed: RECT) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let resting = self.size(0.0, false);
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: position.as_ref().map_or(std::ptr::null(), |p| p),
            psize: size.as_ref().unwrap_or(&resting),
            hdcSrc: self.surface.dc,
            pptSrc: &POINT::default(),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: &changed,
            ..Default::default()
        };
        unsafe { UpdateLayeredWindowIndirect(window, &info).ok() }
    }

    fn contents(&self, width: f32, height: f32, frame: &Frame) {
        let open = frame.openness;
        // The resting text fades out in the first half of opening, the panel fades in after it.
        let (resting, panel) =
            (if frame.small { 0.0 } else { (1.0 - open * 2.0).max(0.0) }, (open * 2.0 - 1.0).max(0.0));
        let mut left = 12.0;
        if frame.eyes.is_some() {
            left = 78.0;
        }
        if !frame.icon.is_empty() {
            self.text(frame.icon, &self.icon, (left, 0.0, left + 20.0, height), WHITE, resting);
            left += 22.0;
        }
        if let Some(level) = frame.level {
            let (start, end, middle) = (left + 4.0, width - 56.0, height / 2.0);
            let bar = |end, color| self.fill((start, middle - 2.0, end, middle + 2.0), 2.0, color, resting);
            bar(end, HOVER);
            bar(start + (end - start) * level.clamp(0.0, 1.0), tint(frame.accent));
            left = end;
        }
        self.text(&frame.text, &self.small, (left, 0.0, width - 12.0, height), WHITE, resting);
        if panel > 0.0 {
            // Laid out for the full size, and kept centred while the notch grows into it.
            let shift = (width - WIDTH) / 2.0;
            for (index, item) in frame.items.iter().enumerate() {
                self.item(item, shift, frame.hover == Some(index), panel, frame.accent);
            }
        }
    }

    fn item(&self, item: &Item, shift: f32, hover: bool, alpha: f32, accent: led::Color) {
        let (left, top, right, bottom) = item.area;
        let area = (left + shift, top, right + shift, bottom);
        let (format, color, back) = match item.look {
            Look::Heading => (&self.large, WHITE, None),
            Look::Body => (&self.small, WHITE, None),
            Look::Muted => (&self.small, GREY, None),
            Look::Button => (&self.small, WHITE, Some(BUTTON)),
            Look::Icon => (&self.icon, WHITE, Some(BUTTON)),
            Look::IconOn => (&self.icon, tint(accent), Some(BUTTON)),
            Look::Row => (&self.row, WHITE, Some(BUTTON)),
            Look::Value => (&self.value, GREY, None),
        };
        if let Some(back) = back {
            self.fill(area, 8.0, if hover { HOVER } else { back }, alpha);
        }
        self.text(&item.text, format, (area.0 + 8.0, top, area.2 - 8.0, bottom), color, alpha);
    }

    fn fill(&self, (left, top, right, bottom): Area, radius: f32, color: D2D1_COLOR_F, alpha: f32) {
        let shape =
            D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top, right, bottom }, radiusX: radius, radiusY: radius };
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha, ..color });
            self.target.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    fn text(&self, text: &str, format: &IDWriteTextFormat, area: Area, color: D2D1_COLOR_F, alpha: f32) {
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
    pixels: *mut u32,
    width: usize,
    height: usize,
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
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, previous, pixels: pixels.cast(), width: width as usize, height: height as usize })
        }
    }

    fn canvas(&self) -> led::Canvas<'_> {
        // SAFETY: the bitmap is width * height pixels and lives as long as `self`. The flush makes
        // Windows finish its own drawing first, and nothing else draws while the canvas is in use.
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, self.width * self.height)
        };
        led::Canvas { pixels, width: self.width }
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

fn only_resting_eyes_moved(shown: &Frame, frame: &Frame) -> bool {
    shown.openness == 0.0 && shown.eyes.is_some() && *frame == Frame { eyes: frame.eyes, ..shown.clone() }
}

fn text_format(factory: &IDWriteFactory, font: PCWSTR, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = factory.CreateTextFormat(
            font,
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
        let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
        format.SetTrimming(&trimming, &factory.CreateEllipsisTrimmingSign(&format)?)?;
        Ok(format)
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

fn tint([r, g, b]: led::Color) -> D2D1_COLOR_F {
    rgb(r as u8, g as u8, b as u8)
}

fn mix(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}
