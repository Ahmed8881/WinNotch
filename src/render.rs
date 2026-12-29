//! Draws the notch into a small bitmap and hands it to Windows.
//!
//! Software Direct2D keeps memory low: a GPU device costs far more than these few pixels need.

use std::{
    cell::{Cell, OnceCell, RefCell},
    sync::Arc,
};

use windows_numerics::{Matrix3x2, Vector2};

use windows::{
    core::{w, Interface, Result, PCWSTR},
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
    battery::Battery,
    eyes::Pose,
    led,
    media::COVER_SIZE,
    notch::BOUNCE,
    panel::{self, Area, Item, Look, COVER, HEADER, HEIGHT, WIDTH},
    pet::{self, Mood, Pet},
    settings::{Edge, EyeStyle, Kind, Rest, Settings, Shape, Theme, Visibility},
};

pub const RESTING: (f32, f32) = (186.0, 30.0);
/// Width with nothing but eyes.
pub const EYES_ONLY: f32 = 86.0;
/// A thin bar, without text or eyes.
pub const SMALL: (f32, f32) = (120.0, 6.0);
pub const OPEN: (f32, f32) = (WIDTH, HEIGHT);
/// Room for the notch at its largest.
pub const ROOM: (f32, f32) = (WIDTH * (1.0 + BOUNCE) + 2.0 * SHOULDER, HEIGHT * (1.0 + BOUNCE));
/// How far a notch curves out along the edge of the screen, on each side.
const SHOULDER: f32 = 12.0;

/// Width and height of that curve. A small notch has a small one, and the open panel has none.
fn curve(width: f32, height: f32, openness: f32) -> (f32, f32) {
    let left = (1.0 - openness).clamp(0.0, 1.0).powf(1.5);
    ((width * 0.095).min(SHOULDER) * left, (height * 0.35).min(10.0) * left)
}

/// The open panel is rounder than the resting notch.
fn rounding(frame: &Frame) -> f32 {
    frame.corners + 8.0 * frame.openness
}

/// Room at both ends of a short message, its glyph with the gap after it, and its bar with the gaps around it.
const END: f32 = 20.0;
const GLYPH: f32 = 32.0;
const BAR: (f32, f32, f32) = (20.0, 64.0, 12.0);
/// The bar's percentage does not move when it gets another digit.
const PERCENT: f32 = 34.0;
const LONGEST: f32 = 380.0;

pub fn shoulder(shape: Shape) -> f32 {
    if shape == Shape::Notch {
        SHOULDER
    } else {
        0.0
    }
}

const BLACK: D2D1_COLOR_F = rgb(0, 0, 0);
/// Space above a floating notch.
pub const FLOAT: f32 = 8.0;
const WHITE: D2D1_COLOR_F = rgb(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Palette {
    back: D2D1_COLOR_F,
    ink: D2D1_COLOR_F,
    muted: D2D1_COLOR_F,
    button: D2D1_COLOR_F,
    hover: D2D1_COLOR_F,
    /// Makes the user's colour readable on light backgrounds.
    accent: f32,
}

const fn palette(theme: Theme) -> Palette {
    let dark = Palette {
        back: BLACK,
        ink: WHITE,
        muted: rgb(172, 172, 177),
        button: rgb(38, 38, 42),
        hover: rgb(68, 68, 76),
        accent: 1.0,
    };
    let light = Palette {
        back: rgb(246, 247, 250),
        ink: rgb(24, 26, 32),
        muted: rgb(92, 97, 108),
        button: rgb(226, 229, 235),
        hover: rgb(203, 208, 217),
        accent: 0.5,
    };
    match theme {
        Theme::Black => dark,
        Theme::Midnight => Palette { back: rgb(10, 18, 40), button: rgb(28, 40, 72), hover: rgb(48, 64, 106), ..dark },
        Theme::Ember => Palette { back: rgb(38, 16, 6), button: rgb(70, 36, 20), hover: rgb(104, 58, 34), ..dark },
        Theme::Forest => Palette { back: rgb(8, 28, 20), button: rgb(24, 54, 42), hover: rgb(42, 82, 66), ..dark },
        Theme::Violet => Palette { back: rgb(26, 14, 44), button: rgb(52, 34, 80), hover: rgb(80, 56, 116), ..dark },
        Theme::Rose => Palette { back: rgb(44, 14, 28), button: rgb(78, 34, 54), hover: rgb(114, 56, 82), ..dark },
        Theme::Light => light,
        Theme::Silver => Palette {
            back: rgb(205, 210, 218),
            button: rgb(188, 194, 204),
            hover: rgb(168, 175, 187),
            muted: rgb(66, 71, 82),
            accent: 0.38,
            ..light
        },
        Theme::Ivory => Palette {
            back: rgb(250, 244, 230),
            button: rgb(235, 226, 206),
            hover: rgb(217, 205, 180),
            muted: rgb(108, 98, 80),
            ..light
        },
        Theme::Glass => Palette {
            back: D2D1_COLOR_F { a: 0.42, ..rgb(44, 48, 60) },
            button: D2D1_COLOR_F { a: 0.16, ..WHITE },
            hover: D2D1_COLOR_F { a: 0.3, ..WHITE },
            muted: rgb(226, 230, 238),
            ..dark
        },
    }
}

/// How the edge is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glow {
    /// All of it, this bright.
    All(f32),
    /// Around a place from 0 (left) to 1 (right).
    At(f32),
    /// The same, and another one coming the other way.
    Two(f32),
}

/// Everything on screen. Equal frames look the same, so the second is not drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Size while resting.
    pub rest: (f32, f32),
    pub accent: led::Color,
    pub theme: Theme,
    pub shape: Shape,
    /// How much of the background covers what is behind it.
    pub opacity: f32,
    pub outline: bool,
    pub corners: f32,
    pub eye_style: EyeStyle,
    /// Shown instead of the eyes.
    pub pet: Option<(Mood, Kind)>,
    /// Give the pet the user's colour.
    pub dyed: bool,
    pub edge: Option<Glow>,
    pub openness: f32,
    pub eyes: Option<Pose>,
    /// The home tab shows the eyes large (1); other tabs keep them small in the corner (0).
    pub big_eyes: f32,
    /// Shown while resting.
    pub icon: &'static str,
    pub text: String,
    /// Shown after the text, less important.
    pub detail: String,
    pub level: Option<f32>,
    /// The cover of the song on the resting notch.
    pub art: Option<Arc<[u32]>>,
    /// The cover of the song on the page, `COVER_SIZE` pixels wide and high.
    pub cover: Option<Arc<[u32]>>,
    /// The text is only the time or date.
    pub fact: bool,
    /// Windows blurs what is behind.
    pub glass: bool,
    /// Shown at the right while resting.
    pub battery: Option<Battery>,
    pub layout: Rest,
    /// From 0 to 1 while a new text appears.
    pub fresh: f32,
    /// How far the page is to the side while it slides in, and how much of it is there.
    pub slide: (f32, f32),
    /// Shown while open.
    pub items: Vec<Item>,
    pub hover: Option<usize>,
    /// The item the keyboard is on.
    pub focus: Option<usize>,
}

pub struct Renderer {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    small: IDWriteTextFormat,
    /// The same, from the left.
    line: IDWriteTextFormat,
    /// Time and battery while resting, from the left and from the right.
    clock: IDWriteTextFormat,
    /// A short message, and what comes after it.
    title: IDWriteTextFormat,
    detail: IDWriteTextFormat,
    percent: IDWriteTextFormat,
    row: IDWriteTextFormat,
    value: IDWriteTextFormat,
    value_center: IDWriteTextFormat,
    large_icon: IDWriteTextFormat,
    emoji: IDWriteTextFormat,
    emoji_small: IDWriteTextFormat,
    /// In front of a short message.
    sticker: IDWriteTextFormat,
    large: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    edit: IDWriteTextFormat,
    write: IDWriteFactory,
    surface: Surface,
    scale: f32,
    palette: Cell<Palette>,
    /// The pet shown last.
    pet: RefCell<Option<Pet>>,
    /// Small ones, for choosing.
    portraits: RefCell<Vec<Pet>>,
    big: IDWriteTextFormat,
    note: IDWriteTextFormat,
    caption: IDWriteTextFormat,
    tile: IDWriteTextFormat,
    corner: IDWriteTextFormat,
}

impl Renderer {
    pub fn new(scale: f32, size: (f32, f32)) -> Result<Self> {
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
            let surface = Surface::new((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32)?;
            let icons = icon_font(&write);
            let row = text_format(&write, INTER, 13.0)?;
            row.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let big = text_format(&write, INTER, 28.0)?;
            big.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let note = regular(&write, 13.0)?;
            note.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            note.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            let caption = text_format(&write, INTER, 13.0)?;
            let corner = text_format(&write, icons, 10.0)?;
            let tile = text_format(&write, icons, 13.0)?;
            let line = text_format(&write, INTER, 13.5)?;
            line.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let title = text_format(&write, INTER, 15.0)?;
            title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let detail = regular(&write, 13.5)?;
            detail.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            detail.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let clock = medium(&write, 11.0)?;
            clock.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let percent = medium(&write, 11.0)?;
            percent.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let value = text_format(&write, INTER, 13.0)?;
            value.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let edit = text_format(&write, INTER, 14.0)?;
            edit.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            edit.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            edit.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            Ok(Self {
                factory,
                target,
                brush,
                small: text_format(&write, INTER, 14.0)?,
                line,
                clock,
                title,
                detail,
                percent,
                row,
                value,
                value_center: text_format(&write, INTER, 12.0)?,
                emoji: text_format(&write, w!("Segoe UI Emoji"), 28.0)?,
                emoji_small: text_format(&write, w!("Segoe UI Emoji"), 14.0)?,
                sticker: text_format(&write, w!("Segoe UI Emoji"), 19.0)?,
                large_icon: text_format(&write, icons, 18.0)?,
                large: text_format(&write, INTER, 34.0)?,
                icon: text_format(&write, icons, 14.0)?,
                edit,
                write,
                surface,
                scale,
                palette: Cell::new(palette(Theme::Black)),
                pet: RefCell::new(None),
                portraits: RefCell::default(),
                big,
                note,
                caption,
                corner,
                tile,
            })
        }
    }

    /// Size in pixels of the notch at this openness.
    pub fn size(&self, openness: f32, rest: (f32, f32), shape: Shape) -> SIZE {
        SIZE {
            cx: ((mix(rest.0, OPEN.0, openness) + 2.0 * shoulder(shape)) * self.scale).round() as i32,
            cy: (mix(rest.1, OPEN.1, openness) * self.scale).round() as i32,
        }
    }

    /// Where the notch is on the screen without its shoulders, and the radius of its upper and lower corners.
    pub fn body_area(&self, frame: &Frame, center_x: i32, top: i32) -> (RECT, f32, f32) {
        let size = self.size(frame.openness, frame.rest, frame.shape);
        let side = (shoulder(frame.shape) * self.scale).round() as i32;
        let left = center_x - size.cx / 2;
        let height = size.cy as f32 / self.scale;
        let (upper, lower) = match frame.shape {
            Shape::Notch => (0.0, rounding(frame).min(height / 2.0)),
            Shape::Bar => (0.0, (frame.corners * 0.5).min(height)),
            Shape::Pill => (frame.corners.max(16.0).min(height / 2.0), frame.corners.max(16.0).min(height / 2.0)),
        };
        let area = RECT { left: left + side, top, right: left + size.cx - side, bottom: top + size.cy };
        (area, upper * self.scale, lower * self.scale)
    }

    /// `shown` is what is on screen now, if anything.
    pub fn draw(&self, window: HWND, center_x: i32, top: i32, frame: &Frame, shown: Option<&Frame>) -> Result<()> {
        if let (Some(pose), true) = (frame.eyes, shown.is_some_and(|shown| only_eyes_moved(shown, frame))) {
            return self.draw_eyes(window, pose, frame);
        }
        let mut colors = palette(frame.theme);
        colors.back.a = colors.back.a.min(frame.opacity);
        if frame.theme == Theme::Glass && !frame.glass {
            // Dark enough that white text can be read over a white window.
            colors.back.a = 0.72;
        }
        self.palette.set(colors);
        let size = self.size(frame.openness, frame.rest, frame.shape);
        let side = shoulder(frame.shape);
        let (width, height) = (size.cx as f32 / self.scale - 2.0 * side, size.cy as f32 / self.scale);
        let all = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
        unsafe {
            self.target.BindDC(self.surface.dc, &all)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            self.target.SetTransform(&Matrix3x2::translation(side, 0.0));
            let body = self.body(frame.shape, (width, height), rounding(frame), 0.0, frame.openness)?;
            self.brush.SetColor(&self.palette.get().back);
            self.target.FillGeometry(&body, &self.brush, None);
            self.contents(width, height, frame);
            let edge = self.body(frame.shape, (width, height), rounding(frame), 0.75, frame.openness)?;
            if frame.theme == Theme::Glass {
                self.shine(&edge, width, height)?;
            }
            if frame.outline {
                self.brush.SetColor(&self.palette.get().hover);
                self.target.DrawGeometry(&edge, &self.brush, 1.5, None);
            }
            match frame.edge {
                Some(Glow::All(bright)) => self.edge(&edge, width, None, bright, frame.accent)?,
                Some(Glow::At(place)) => self.edge(&edge, width, Some(place), 1.0, frame.accent)?,
                Some(Glow::Two(place)) => {
                    self.edge(&edge, width, Some(place), 1.0, frame.accent)?;
                    self.edge(&edge, width, Some(1.0 - place), 1.0, frame.accent)?;
                }
                None => {}
            }
            self.target.SetTransform(&Matrix3x2::identity());
            self.target.EndDraw(None, None)?;
        }
        if let Some(pose) = frame.eyes {
            let (middle, scale) = place_eyes(frame, width);
            self.paint_eyes(middle, scale, pose, frame);
        }
        self.present(window, Some(POINT { x: center_x - size.cx / 2, y: top }), size, all)
    }

    /// The rim of glass, which catches the light at the bottom.
    fn shine(&self, rim: &ID2D1Geometry, width: f32, height: f32) -> Result<()> {
        let stop = |position, a| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { a, ..WHITE } };
        let stops = [stop(0.0, 0.12), stop(0.55, 0.25), stop(1.0, 0.65)];
        let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: point(width * 0.45, 0.0),
            endPoint: point(width * 0.55, height),
        };
        unsafe {
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let brush = self.target.CreateLinearGradientBrush(&line, None, &stops)?;
            self.target.DrawGeometry(rim, &brush, 1.0, None);
        }
        Ok(())
    }

    /// The outline of the notch, moved inwards by `inset`.
    fn body(
        &self,
        shape: Shape,
        (width, height): (f32, f32),
        corners: f32,
        inset: f32,
        openness: f32,
    ) -> Result<ID2D1Geometry> {
        let (left, right, bottom) = (inset, width - inset, height - inset);
        unsafe {
            if shape != Shape::Notch {
                // A line starts above the top edge, so only its bottom corners show as round.
                let radius = match shape {
                    Shape::Pill => corners.max(16.0).min(height / 2.0),
                    _ => (corners * 0.5).min(height),
                };
                let top = if shape == Shape::Bar { -radius } else { inset };
                let rect = D2D_RECT_F { left, top, right, bottom };
                return self
                    .factory
                    .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius })?
                    .cast();
            }
            let (side, drop) = curve(width, height, openness);
            let round = corners.min(height - drop - inset);
            let arc = |x, y, radius: f32, sweep| D2D1_ARC_SEGMENT {
                point: point(x, y),
                size: D2D_SIZE_F { width: radius, height: radius },
                sweepDirection: sweep,
                ..Default::default()
            };
            let outwards = D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE;
            // Slimmer than a quarter of a circle.
            let bend = |x1, y1, x2, y2, x3, y3| D2D1_BEZIER_SEGMENT {
                point1: point(x1, y1),
                point2: point(x2, y2),
                point3: point(x3, y3),
            };
            const BEND: f32 = 0.45;
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            // The top edge is off the screen.
            sink.BeginFigure(point(left - side, -1.0), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(point(left - side, 0.0));
            sink.AddBezier(&bend(left - side * (1.0 - BEND), 0.0, left, drop * BEND, left, drop));
            sink.AddLine(point(left, bottom - round));
            sink.AddArc(&arc(left + round, bottom, round, outwards));
            sink.AddLine(point(right - round, bottom));
            sink.AddArc(&arc(right, bottom - round, round, outwards));
            sink.AddLine(point(right, drop));
            sink.AddBezier(&bend(right, drop * BEND, right + side * (1.0 - BEND), 0.0, right + side, 0.0));
            sink.AddLine(point(right + side, -1.0));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path.cast()
        }
    }

    /// The eyes move far more often than anything else, so they get redrawn on their own.
    fn draw_eyes(&self, window: HWND, pose: Pose, frame: &Frame) -> Result<()> {
        let size = self.size(frame.openness, frame.rest, frame.shape);
        let width = size.cx as f32 / self.scale - 2.0 * shoulder(frame.shape);
        let ((x, y), scale) = place_eyes(frame, width);
        self.paint_eyes((x, y), scale, pose, frame);
        let (half_w, half_h) = (led::HALF.0 * scale, led::HALF.1 * scale);
        let area = RECT {
            left: ((x - half_w) * self.scale).floor() as i32,
            top: ((y - half_h) * self.scale).floor() as i32,
            right: ((x + half_w) * self.scale).ceil() as i32,
            bottom: ((y + half_h) * self.scale).ceil() as i32,
        };
        self.present(window, None, size, area)
    }

    fn paint_eyes(&self, (x, y): (f32, f32), size: f32, pose: Pose, frame: &Frame) {
        let mut canvas = self.surface.canvas();
        let D2D1_COLOR_F { r, g, b, a } = self.palette.get().back;
        canvas.back = [a, r * a, g * a, b * a].map(|part| part * 255.0);
        let (middle, size) = ((x * self.scale, y * self.scale), size * self.scale);
        match frame.pet {
            Some((mood, kind)) => {
                let mut pet = self.pet.borrow_mut();
                if pet.as_ref().is_none_or(|pet| pet.kind != kind) {
                    *pet = Pet::load(kind).ok();
                }
                if let Some(pet) = pet.as_ref() {
                    pet.paint(&mut canvas, middle, size, pose, mood, frame.dyed.then_some(frame.accent));
                }
            }
            None => {
                let color = self.eye_color(frame.eye_style, frame.accent);
                led::paint(&mut canvas, middle, size, pose, frame.openness, color, frame.eye_style)
            }
        }
    }

    /// Draws a page of the settings window. Items after `front` stay in place over the rest.
    pub fn paint(
        &self,
        screen: HDC,
        settings: &Settings,
        glass: bool,
        items: &[Item],
        hover: Option<usize>,
        focus: Option<usize>,
    ) -> Result<()> {
        let accent = settings.accent.rgb();
        let colors = window_palette(settings, glass);
        self.palette.set(colors);
        let (width, height) = (self.surface.width as i32, self.surface.height as i32);
        unsafe {
            self.target.BindDC(self.surface.dc, &RECT { left: 0, top: 0, right: width, bottom: height })?;
            self.target.BeginDraw();
            self.target.Clear(Some(&colors.back));
            for (index, item) in items.iter().enumerate() {
                match item.look {
                    Look::Stage => self.stage(item.area, settings)?,
                    Look::Outline(shape) => self.outline_of(item.area, shape)?,
                    Look::Shown(visibility) => self.shown(item.area, visibility)?,
                    _ => self.item(item, 0.0, hover == Some(index), 1.0, accent),
                }
            }
            if let Some(item) = focus.and_then(|index| items.get(index)) {
                self.ring(item.area, 10.0, self.tint(accent));
            }
            self.target.EndDraw(None, None)?;
        }
        for item in items {
            self.portrait(item, settings);
        }
        unsafe { BitBlt(screen, 0, 0, width, height, Some(self.surface.dc), 0, 0, SRCCOPY) }
    }

    /// How high a text is over several lines.
    pub fn note_height(&self, text: &str, width: f32) -> f32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = DWRITE_TEXT_METRICS::default();
        unsafe {
            let Ok(layout) = self.write.CreateTextLayout(&units, &self.note, width, 1000.0) else { return 18.0 };
            let _ = layout.GetMetrics(&mut size);
        }
        size.height
    }

    /// Classic eyes are white, or black on a light notch. Other lit eyes have the user's colour.
    fn eye_color(&self, style: EyeStyle, accent: led::Color) -> led::Color {
        let ink = self.palette.get().ink;
        if style == EyeStyle::Pill {
            [ink.r, ink.g, ink.b].map(|part| part * 255.0)
        } else {
            accent
        }
    }

    /// Width of the resting notch around a short message.
    pub fn message_width(&self, glyph: bool, text: &str, detail: &str, level: bool) -> f32 {
        let glyph = if glyph { GLYPH } else { 0.0 };
        let detail = match (level, detail) {
            (true, _) => BAR.0 + BAR.1 + BAR.2 + PERCENT,
            (_, "") => 0.0,
            _ => 5.0 + self.measure(detail, &self.detail),
        };
        (2.0 * END + glyph + self.measure(text, &self.title) + detail).ceil().clamp(RESTING.0, LONGEST)
    }

    pub fn text_width(&self, text: &str) -> f32 {
        self.measure(text, &self.caption)
    }

    /// Eyes and pets are painted straight into the pixels, once Direct2D is done.
    fn portrait(&self, item: &Item, settings: &Settings) {
        let (left, top, right, bottom) = item.area;
        // Scrolled out of sight.
        if bottom < 0.0 || top * self.scale > self.surface.height as f32 {
            return;
        }
        let place = |x: f32, y: f32| (x * self.scale, y * self.scale);
        let middle = place((left + right) / 2.0, (top + bottom) / 2.0);
        let half = if matches!(item.look, Look::Portrait(_)) { pet::HALF } else { led::HALF };
        let size = (bottom - top) / (half.1 * 2.0) * self.scale;
        let mut canvas = self.surface.canvas();
        // The pixel in the corner is what is behind.
        let corner = (middle.1.max(0.0) as usize).min(self.surface.height - 1) * self.surface.width
            + (left * self.scale) as usize;
        canvas.back = canvas.pixels[corner].to_be_bytes().map(f32::from);
        match item.look {
            Look::Eyes(style) => {
                let color = self.eye_color(style, settings.accent.rgb());
                led::paint(&mut canvas, middle, size, Pose::default(), 0.0, color, style)
            }
            Look::Portrait(kind) => {
                let mut portraits = self.portraits.borrow_mut();
                if !portraits.iter().any(|pet| pet.kind == kind) {
                    portraits.extend(Pet::portrait(kind));
                }
                if let Some(pet) = portraits.iter().find(|pet| pet.kind == kind) {
                    let dye = (!settings.own_colours).then(|| settings.accent.rgb());
                    pet.paint(&mut canvas, middle, size, Pose::default(), Mood::Normal, dye);
                }
            }
            Look::Stage if settings.pet || settings.eyes => {
                let middle = place((left + right) / 2.0, top + 16.0);
                let look = if settings.pet { Look::Portrait(settings.kind) } else { Look::Eyes(settings.eye_style) };
                let half = if settings.pet { pet::HALF } else { led::HALF };
                let (x, y) = (middle.0 / self.scale, top + 16.0);
                let area = (x - half.0, y - half.1, x + half.0, y + half.1);
                self.portrait(&Item { area, look, text: String::new(), action: None }, settings);
            }
            _ => {}
        }
    }

    fn ring(&self, (left, top, right, bottom): Area, radius: f32, color: D2D1_COLOR_F) {
        let shape = outline_shape((left - 3.0, top - 3.0, right + 3.0, bottom + 3.0), radius + 3.0);
        unsafe {
            self.brush.SetColor(&color);
            self.target.DrawRoundedRectangle(&shape, &self.brush, 2.0, None);
        }
    }

    /// The notch as it is set up, at the top of a small screen.
    fn stage(&self, area: Area, settings: &Settings) -> Result<()> {
        let p = self.palette.get();
        self.fill(area, 14.0, p.button, 1.0);
        let mut colors = palette(settings.theme);
        colors.back.a = colors.back.a.min(settings.opacity.alpha());
        let alone = settings.eyes || settings.pet;
        let width = if alone { EYES_ONLY } else { RESTING.0 };
        let gap = if settings.shape == Shape::Pill { FLOAT } else { 0.0 };
        let left = (area.0 + area.2 - width) / 2.0;
        unsafe {
            self.target.SetTransform(&Matrix3x2::translation(left, area.1 + gap));
            let body = self.body(settings.shape, (width, RESTING.1), settings.corners.radius(), 0.0, 0.0)?;
            self.brush.SetColor(&colors.back);
            self.target.FillGeometry(&body, &self.brush, None);
            let edge = self.body(settings.shape, (width, RESTING.1), settings.corners.radius(), 0.75, 0.0)?;
            if settings.outline {
                self.brush.SetColor(&colors.hover);
                self.target.DrawGeometry(&edge, &self.brush, 1.5, None);
            }
            if settings.edge != Edge::Off {
                self.brush.SetColor(&self.tint(settings.accent.rgb()));
                self.target.DrawGeometry(&edge, &self.brush, 1.5, None);
            }
            if !alone {
                let (time, ..) = crate::system::clock(settings.clock, false);
                self.text(&time, &self.clock, (15.0, 0.0, 110.0, 30.0), colors.ink, 1.0);
                self.text("100", &self.percent, (110.0, 0.0, width - 15.0, 30.0), colors.ink, 1.0);
                self.battery((width - 63.0, 15.0), Battery { plugged_in: true, percent: 100 }, 1.0);
            }
            self.target.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }

    /// The top edge of a screen with a notch of this shape.
    fn outline_of(&self, area: Area, shape: Shape) -> Result<()> {
        let gap = if shape == Shape::Pill { 5.0 } else { 0.0 };
        let height = if shape == Shape::Bar { 12.0 } else { 26.0 };
        self.little(area, (0.5, 84.0, height, gap), shape)
    }

    /// A little notch hanging from a line. `place` is where, how wide and high, and the gap above.
    fn little(&self, area: Area, (middle, width, height, gap): (f32, f32, f32, f32), shape: Shape) -> Result<()> {
        let p = self.palette.get();
        let left = area.0 + (area.2 - area.0) * middle - width / 2.0;
        self.fill((area.0, area.1 - 0.5, area.2, area.1 + 0.5), 0.0, p.muted, 0.6);
        unsafe {
            // Nothing shows above the screen.
            let screen = D2D_RECT_F { left: area.0, top: area.1 - 0.5, right: area.2, bottom: area.3 + 8.0 };
            self.target.PushAxisAlignedClip(&screen, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.target.SetTransform(&Matrix3x2::translation(left, area.1 + gap));
            let body = self.body(shape, (width, height), 10.0, 0.5, 0.0)?;
            self.brush.SetColor(&BLACK);
            self.target.FillGeometry(&body, &self.brush, None);
            self.brush.SetColor(&p.muted);
            self.target.DrawGeometry(&body, &self.brush, 1.0, None);
            self.target.SetTransform(&Matrix3x2::identity());
            self.target.PopAxisAlignedClip();
        }
        Ok(())
    }

    fn shown(&self, area: Area, visibility: Visibility) -> Result<()> {
        let p = self.palette.get();
        match visibility {
            Visibility::Always => self.little(area, (0.5, 84.0, 26.0, 0.0), Shape::Notch),
            Visibility::Smart => {
                let (left, right) = (area.0 + (area.2 - area.0) * 0.58, area.2 - 8.0);
                self.fill((left, area.1, right, area.3), 4.0, p.hover, 0.7);
                self.little(area, (0.27, 60.0, 24.0, 0.0), Shape::Notch)?;
                self.fill(
                    ((left + right) / 2.0 - 11.0, area.1, (left + right) / 2.0 + 11.0, area.1 + 3.0),
                    1.5,
                    p.ink,
                    1.0,
                );
                Ok(())
            }
            Visibility::Minimal => self.little(area, (0.5, 40.0, 5.0, 0.0), Shape::Bar),
            Visibility::Desktop => self.little(area, (0.27, 60.0, 24.0, 0.0), Shape::Notch),
            Visibility::Hidden => {
                self.fill((area.0, area.1 - 0.5, area.2, area.1 + 0.5), 0.0, p.muted, 0.6);
                Ok(())
            }
        }
    }

    fn items(
        &self,
        items: &[Item],
        shift: f32,
        alpha: f32,
        hover: Option<usize>,
        focus: Option<usize>,
        accent: led::Color,
    ) {
        for (index, item) in items.iter().enumerate() {
            self.item(item, shift, hover == Some(index), alpha, accent);
        }
        if let Some(item) = focus.and_then(|index| items.get(index)) {
            let (left, top, right, bottom) = item.area;
            let shape = outline_shape((left + shift, top, right + shift, bottom), 8.0);
            unsafe {
                self.brush.SetColor(&self.tint(accent));
                self.target.DrawRoundedRectangle(&shape, &self.brush, 2.0, None);
            }
        }
    }

    fn edge(
        &self,
        shape: &ID2D1Geometry,
        width: f32,
        place: Option<f32>,
        bright: f32,
        accent: led::Color,
    ) -> Result<()> {
        const REACH: f32 = 90.0;
        let color = D2D1_COLOR_F { a: bright, ..self.tint(accent) };
        unsafe {
            let Some(place) = place else {
                self.brush.SetColor(&color);
                self.target.DrawGeometry(shape, &self.brush, 1.5, None);
                return Ok(());
            };
            let clear = D2D1_COLOR_F { a: 0.0, ..color };
            let stops = [(0.0, clear), (0.5, color), (1.0, clear)]
                .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let middle = -REACH + (width + 2.0 * REACH) * place;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: point(middle - REACH, 0.0),
                endPoint: point(middle + REACH, 0.0),
            };
            let brush = self.target.CreateLinearGradientBrush(&ends, None, &stops)?;
            self.target.DrawGeometry(shape, &brush, 2.0, None);
        }
        Ok(())
    }

    /// The user's colour, as seen on this theme.
    fn tint(&self, accent: led::Color) -> D2D1_COLOR_F {
        tint(accent.map(|part| part * self.palette.get().accent))
    }

    fn present(&self, window: HWND, position: Option<POINT>, size: SIZE, changed: RECT) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: position.as_ref().map_or(std::ptr::null(), |p| p),
            psize: &size,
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
        let p = self.palette.get();
        let open = frame.openness;
        // The resting text fades out in the first half of opening, the panel fades in after it.
        let (resting, panel) =
            (if frame.rest == SMALL { 0.0 } else { (1.0 - open * 2.0).max(0.0) }, (open * 2.0 - 1.0).max(0.0));
        // A new text rises into place.
        let (resting, rise) = (resting * frame.fresh, (1.0 - frame.fresh) * 8.0);
        let (top, bottom) = (rise, height + rise);
        let mut left = if frame.eyes.is_some() { 74.0 } else { 13.0 };
        let mut right = width - 15.0;
        let centered = frame.layout == Rest::Center && frame.icon.is_empty() && frame.eyes.is_none();
        if let Some(battery) = frame.battery {
            let percent = battery.percent.to_string();
            let number = self.measure(&percent, &self.clock);
            if centered {
                let all = self.measure(&frame.text, &self.clock) + if frame.text.is_empty() { 0.0 } else { 12.0 };
                right = (width + all + number + 26.3) / 2.0;
                left = right - all - number - 26.3;
            }
            self.text(&percent, &self.percent, (right - number - 2.0, top, right, bottom), p.ink, resting);
            right -= number + 26.3;
            self.battery((right, height / 2.0 + rise), battery, resting);
            right -= 6.0;
        }
        if frame.fact {
            let format = if centered && frame.battery.is_none() { &self.small } else { &self.clock };
            self.text(&frame.text, format, (left, top, right, bottom), p.ink, resting);
        } else if resting > 0.0 {
            self.message(width, height, rise, frame, resting);
        }
        if panel > 0.0 {
            // Laid out for the full size, and kept centred while the notch grows into it.
            let shift = (width - WIDTH) / 2.0;
            let header = frame.items.iter().take_while(|item| item.area.1 < HEADER).count();
            let (tabs, page) = frame.items.split_at(header);
            let inside = |index: Option<usize>| index.and_then(|index| index.checked_sub(header));
            self.items(tabs, shift, panel, frame.hover, frame.focus, frame.accent);
            let (slide, there) = frame.slide;
            if let Some(cover) = &frame.cover {
                let (left, top, right, bottom) = COVER;
                let area = (left + shift + slide, top, right + shift + slide, bottom);
                let _ = self.cover(cover, area, 9.0, panel * there);
            }
            self.items(page, shift + slide, panel * there, inside(frame.hover), inside(frame.focus), frame.accent);
        }
    }

    /// A glyph or a cover, a text, and then a detail or a bar.
    fn message(&self, width: f32, height: f32, rise: f32, frame: &Frame, alpha: f32) {
        let p = self.palette.get();
        let (top, bottom, middle) = (rise, height + rise, height / 2.0 + rise);
        let glyph = !frame.icon.is_empty() || frame.art.is_some();
        // A short one sits in the middle of a notch that is wider than it needs.
        let all = self.message_width(glyph, &frame.text, &frame.detail, frame.level.is_some());
        let mut left = END + ((width - all) / 2.0).max(0.0);
        if let Some(art) = &frame.art {
            let _ = self.cover(art, (left + 1.0, middle - 10.0, left + 21.0, middle + 10.0), 5.0, alpha);
        } else if frame.icon.starts_with(|c| c >= '\u{1F000}') {
            self.text(frame.icon, &self.sticker, (left - 3.0, top, left + 25.0, bottom), p.ink, alpha);
        } else if glyph {
            let color = match frame.icon {
                panel::icon::LOW => rgb(255, 69, 58),
                panel::icon::OFFLINE => p.muted,
                _ => p.ink,
            };
            self.text(frame.icon, &self.icon, (left, top, left + 22.0, bottom), color, alpha);
        }
        if glyph {
            left += GLYPH;
        }
        let end = width - END;
        let bar = if frame.level.is_some() { BAR.0 + BAR.1 + BAR.2 + PERCENT } else { 0.0 };
        let detail = if bar > 0.0 { 0.0 } else { self.measure(&frame.detail, &self.detail) };
        // A long title leaves some room for the artist.
        let room = (end - left - bar - if detail > 0.0 { 5.0 + detail.min(90.0) } else { 0.0 }).max(0.0);
        let text = self.measure(&frame.text, &self.title).min(room);
        self.text(&frame.text, &self.title, (left, top, left + text + 0.5, bottom), p.ink, alpha);
        left += text;
        if let Some(level) = frame.level {
            let start = left + BAR.0;
            let line = |end, color| self.fill((start, middle - 2.0, end, middle + 2.0), 2.0, color, alpha);
            line(start + BAR.1, p.hover);
            if level > 0.0 {
                line(
                    start + (BAR.1 * level.min(1.0)).max(4.0),
                    if frame.icon == panel::icon::SILENT { p.muted } else { p.ink },
                );
            }
            let area = (start + BAR.1 + BAR.2, top, width, bottom);
            self.text(&frame.detail, &self.detail, area, p.ink, alpha);
        } else if !frame.detail.is_empty() {
            self.text(&frame.detail, &self.detail, (left + 5.0, top, end + 1.0, bottom), p.muted, alpha);
        }
    }

    fn cover(&self, pixels: &[u32], (left, top, right, bottom): Area, round: f32, alpha: f32) -> Result<()> {
        let area = D2D_RECT_F { left, top, right, bottom };
        let size = D2D_SIZE_U { width: COVER_SIZE, height: COVER_SIZE };
        if pixels.len() != (COVER_SIZE * COVER_SIZE) as usize {
            return Ok(());
        }
        let format = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
        let properties = D2D1_BITMAP_PROPERTIES { pixelFormat: format, dpiX: 96.0, dpiY: 96.0 };
        unsafe {
            let bitmap = self.target.CreateBitmap(size, Some(pixels.as_ptr().cast()), COVER_SIZE * 4, &properties)?;
            let brush = self.target.CreateBitmapBrush(&bitmap, None, None)?;
            let scale = (right - left) / COVER_SIZE as f32;
            brush.SetTransform(&(Matrix3x2::scale(scale, scale) * Matrix3x2::translation(area.left, top)));
            brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
            brush.SetOpacity(alpha);
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area, radiusX: round, radiusY: round }, &brush);
        }
        Ok(())
    }

    /// `x` is its left side and `y` its middle.
    fn battery(&self, (x, y): (f32, f32), battery: Battery, alpha: f32) {
        let color = match battery {
            Battery { plugged_in: true, .. } => rgb(48, 209, 88),
            Battery { percent: 0..=20, .. } => rgb(255, 69, 58),
            _ => self.palette.get().ink,
        };
        // Lands on whole pixels at the usual scales.
        let (top, bottom) = (y - 5.0, y + 5.67);
        self.fill((x, top, x + 18.67, bottom), 3.0, color, alpha * 0.35);
        let end = x + 18.67 * f32::from(battery.percent.clamp(20, 100)) / 100.0;
        self.fill((x, top, end, bottom), 3.0, color, alpha);
        self.fill((x + 19.6, y - 1.7, x + 20.9, y + 2.3), 0.7, color, alpha * 0.6);
    }

    fn measure(&self, text: &str, format: &IDWriteTextFormat) -> f32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = DWRITE_TEXT_METRICS::default();
        unsafe {
            let Ok(layout) = self.write.CreateTextLayout(&units, format, 1000.0, 100.0) else { return 0.0 };
            let _ = layout.GetMetrics(&mut size);
        }
        size.width
    }

    fn item(&self, item: &Item, shift: f32, hover: bool, alpha: f32, accent: led::Color) {
        let p = self.palette.get();
        let (left, top, right, bottom) = item.area;
        let area = (left + shift, top, right + shift, bottom);
        let (format, color, back) = match item.look {
            Look::Heading => (&self.large, p.ink, None),
            Look::Body => (&self.small, p.ink, None),
            Look::Muted => (&self.small, p.muted, None),
            Look::Button => (&self.small, p.ink, Some(p.button)),
            Look::Icon => (&self.icon, p.ink, Some(p.button)),
            Look::IconOn => (&self.icon, self.tint(accent), Some(p.button)),
            Look::Row => (&self.row, p.ink, Some(p.button)),
            Look::Value => (&self.value, p.muted, None),
            Look::RowIcon => {
                return self.text(&item.text, &self.icon, (area.2 - 32.0, top, area.2, bottom), p.muted, alpha)
            }
            Look::Line => {
                self.fill(area, 8.0, p.button, alpha);
                (&self.row, p.ink, None)
            }
            Look::Name => (&self.row, p.ink, None),
            Look::Plain | Look::Chosen => {
                if hover || item.look == Look::Chosen {
                    self.fill(area, 8.0, if hover { p.hover } else { p.button }, alpha);
                }
                return self.text(&item.text, &self.row, (area.0 + 40.0, top, area.2, bottom), p.ink, alpha);
            }
            Look::Big => return self.text(&item.text, &self.big, area, p.ink, alpha),
            Look::Under => return self.text(&item.text, &self.line, area, p.muted, alpha),
            Look::Label => return self.text(&item.text, &self.line, area, p.ink, alpha),
            Look::Toggle(on) => {
                self.fill(area, 12.0, if on { p.ink } else { p.hover }, alpha);
                let knob = if on { area.2 - 21.0 } else { area.0 + 3.0 };
                let color = D2D1_COLOR_F { a: 1.0, ..if on { p.back } else { WHITE } };
                return self.fill((knob, top + 3.0, knob + 18.0, top + 21.0), 9.0, color, alpha);
            }
            Look::Note => return self.text(&item.text, &self.note, area, p.muted, alpha),
            Look::Section => return self.text(&item.text.to_uppercase(), &self.note, area, p.muted, alpha),
            Look::Caption => return self.text(&item.text, &self.caption, area, p.ink, alpha),
            Look::Divider => return self.fill(area, 0.0, p.button, alpha),
            Look::Badge(index) => {
                const COLORS: [D2D1_COLOR_F; 9] = [
                    rgb(116, 116, 124),
                    rgb(72, 72, 78),
                    rgb(191, 90, 242),
                    rgb(255, 149, 0),
                    rgb(94, 92, 230),
                    rgb(255, 69, 58),
                    rgb(50, 173, 230),
                    rgb(48, 209, 88),
                    rgb(10, 132, 255),
                ];
                self.fill(area, 7.0, COLORS[index % COLORS.len()], alpha);
                // Light from above.
                self.fill((area.0, top, area.2, (top + bottom) / 2.0), 7.0, WHITE, alpha * 0.08);
                return self.text(&item.text, &self.tile, area, WHITE, alpha);
            }
            Look::Pane => return self.fill(area, 0.0, p.button, alpha * 0.45),
            Look::Link => {
                return self.text(&item.text, &self.caption, area, if hover { p.ink } else { p.muted }, alpha);
            }
            Look::Corner => {
                if hover {
                    self.fill(area, 0.0, p.hover, alpha);
                }
                return self.text(&item.text, &self.corner, area, p.ink, alpha);
            }
            Look::Groove => return self.fill(area, 10.0, p.button, alpha),
            Look::Segment(on) => {
                if on || hover {
                    self.fill(area, 7.0, p.hover, if on { alpha } else { alpha * 0.4 });
                }
                return self.text(&item.text, &self.caption, area, if on { p.ink } else { p.muted }, alpha);
            }
            Look::Drop => {
                self.fill(area, 10.0, if hover { p.hover } else { p.button }, alpha);
                self.text("\u{E70D}", &self.tile, (area.2 - 34.0, top, area.2 - 6.0, bottom), p.muted, alpha * 0.8);
                return self.text(&item.text, &self.row, (area.0 + 14.0, top, area.2 - 36.0, bottom), p.ink, alpha);
            }
            Look::Option(on) => {
                self.fill(area, 12.0, p.button, if hover { alpha * 1.5 } else { alpha });
                if on {
                    self.ring((area.0 + 2.0, top + 2.0, area.2 - 2.0, bottom - 2.0), 12.0, p.ink);
                }
                return;
            }
            Look::Paint(theme) => {
                let colors = palette(theme);
                let glass = theme == Theme::Glass;
                let back = if glass { rgb(98, 116, 146) } else { D2D1_COLOR_F { a: 1.0, ..colors.back } };
                self.fill(area, 8.0, back, alpha);
                self.fill((area.0 + 8.0, bottom - 16.0, area.0 + 34.0, bottom - 8.0), 4.0, colors.hover, alpha);
                self.fill((area.0 + 38.0, bottom - 16.0, area.2 - 8.0, bottom - 8.0), 4.0, colors.button, alpha);
                return self.text("Aa", &self.row, (area.0 + 9.0, top + 4.0, area.2, top + 26.0), colors.ink, alpha);
            }
            Look::Swatch(color) => return self.fill(area, (bottom - top) / 2.0, tint(color.rgb()), alpha),
            // Only in the settings window, which draws them itself.
            Look::Eyes(_) | Look::Portrait(_) | Look::Outline(_) | Look::Shown(_) | Look::Stage => return,
            Look::Switch(on) => {
                let (right, middle) = (area.2 - 6.0, (top + bottom) / 2.0);
                let track = (right - 36.0, middle - 10.0, right, middle + 10.0);
                self.fill(track, 10.0, if on { self.tint(accent) } else { p.hover }, alpha);
                let knob = if on { right - 17.0 } else { right - 33.0 };
                self.fill((knob, middle - 7.0, knob + 14.0, middle + 7.0), 7.0, if on { p.back } else { p.ink }, alpha);
                return;
            }
            Look::Small => return self.text(&item.text, &self.value_center, area, p.muted, alpha),
            Look::Day { selected, today, marked } => {
                let color = if selected {
                    p.back
                } else if today {
                    self.tint(accent)
                } else {
                    p.ink
                };
                if selected || hover {
                    self.fill(area, 6.0, if selected { self.tint(accent) } else { p.hover }, alpha);
                }
                if marked {
                    let middle = (area.0 + area.2) / 2.0;
                    self.fill((middle - 1.5, bottom - 4.0, middle + 1.5, bottom - 1.0), 1.5, color, alpha);
                }
                return self.text(
                    &item.text,
                    &self.value_center,
                    (area.0, top - 2.0, area.2, bottom - 2.0),
                    color,
                    alpha,
                );
            }
            Look::Tile => {
                self.fill(area, 10.0, if hover { p.hover } else { p.button }, alpha);
                return self.text(
                    &item.text,
                    &self.value_center,
                    (area.0, bottom - 21.0, area.2, bottom - 2.0),
                    p.ink,
                    alpha,
                );
            }
            Look::Meter(level) => {
                self.fill(area, 8.0, p.button, alpha);
                let end = area.0 + (area.2 - area.0) * level.clamp(0.0, 1.0);
                // Narrower than its corners it would bulge out.
                if end - area.0 >= 16.0 {
                    self.fill((area.0, top, end, bottom), 8.0, self.tint(accent), alpha * 0.25);
                }
                return;
            }
            Look::Slider(level) => {
                let (middle, knob) = ((top + bottom) / 2.0, panel::knob(area, level));
                self.fill((area.0, middle - 2.0, area.2, middle + 2.0), 2.0, p.hover, alpha);
                self.fill((area.0, middle - 2.0, knob, middle + 2.0), 2.0, p.ink, alpha);
                let size = if hover { 7.0 } else { 6.0 };
                return self.fill((knob - size, middle - size, knob + size, middle + size), size, p.ink, alpha);
            }
            Look::Column(level) => {
                self.fill(area, 4.0, p.button, alpha);
                let filled = (bottom - top) * level.clamp(0.0, 1.0);
                if filled >= 8.0 {
                    self.fill((area.0, bottom - filled, area.2, bottom), 4.0, self.tint(accent), alpha);
                }
                return;
            }
            Look::Dial(hours, minutes) => {
                let (x, y) = ((area.0 + area.2) / 2.0, (top + bottom) / 2.0);
                let radius = (bottom - top) / 2.0;
                self.fill(area, radius, p.button, alpha);
                for (turn, length, width, color) in [(hours, 0.5, 3.0, p.ink), (minutes, 0.78, 2.0, self.tint(accent))]
                {
                    let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
                    let end = point(x + sin * radius * length, y - cos * radius * length);
                    unsafe {
                        self.brush.SetColor(&D2D1_COLOR_F { a: alpha * color.a, ..color });
                        self.target.DrawLine(point(x, y), end, &self.brush, width, None);
                    }
                }
                return;
            }
            Look::Code => return self.code(&item.text, area, alpha),
            Look::Card => return self.fill(area, 8.0, p.button, alpha),
            Look::Emoji => return self.text(&item.text, &self.emoji, area, self.tint(accent), alpha),
            Look::EmojiSmall => return self.text(&item.text, &self.emoji_small, area, self.tint(accent), alpha),
            Look::GlyphOff => (&self.large_icon, p.muted, None),
            Look::Glyph => (&self.large_icon, self.tint(accent), None),
            Look::Field { lines, caret } => return self.field(&item.text, area, lines, caret, p.ink, hover, alpha),
            Look::Hint { lines, caret } => {
                return self.field(&item.text, area, lines, caret.then_some(0), p.muted, hover, alpha)
            }
        };
        if let Some(back) = back {
            self.fill(area, 8.0, if hover { p.hover } else { back }, alpha);
        }
        self.text(&item.text, format, (area.0 + 8.0, top, area.2 - 8.0, bottom), color, alpha);
    }

    fn code(&self, cells: &str, (left, top, right, _): Area, alpha: f32) {
        let side = cells.len().isqrt();
        // Whole pixels, or the cells would blur into each other. Cameras need the light border.
        let cell = ((right - left) * self.scale / (side + 4) as f32).floor() / self.scale;
        let whole = |at: f32| (at * self.scale).round() / self.scale;
        let (left, top, size) = (whole(left), whole(top), cell * (side + 4) as f32);
        self.fill((left, top, left + size, top + size), 0.0, WHITE, alpha);
        for (index, _) in cells.bytes().enumerate().filter(|(_, cell)| *cell == b'1') {
            let (x, y) = (left + cell * (index % side + 2) as f32, top + cell * (index / side + 2) as f32);
            self.fill((x, y, x + cell, y + cell), 0.0, BLACK, alpha);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn field(
        &self,
        text: &str,
        area: Area,
        lines: bool,
        caret: Option<u32>,
        color: D2D1_COLOR_F,
        hover: bool,
        alpha: f32,
    ) {
        let p = self.palette.get();
        self.fill(area, 8.0, if hover && caret.is_none() { p.hover } else { p.button }, alpha);
        let Ok((layout, x, y)) = self.field_layout(text, area, lines, caret.unwrap_or(0)) else { return };
        let (left, top, right, bottom) = field_inside(area);
        unsafe {
            self.target
                .PushAxisAlignedClip(&D2D_RECT_F { left, top, right, bottom }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha * color.a, ..color });
            self.target.DrawTextLayout(point(x, y), &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            if let Some((at_x, at_y, height)) = caret.and_then(|caret| caret_place(&layout, caret)) {
                self.fill((x + at_x, y + at_y, x + at_x + 1.5, y + at_y + height), 0.0, p.ink, alpha);
            }
            self.target.PopAxisAlignedClip();
        }
    }

    /// The text, and where it starts once scrolled so the caret is in view.
    fn field_layout(&self, text: &str, area: Area, lines: bool, caret: u32) -> Result<(IDWriteTextLayout, f32, f32)> {
        let (left, top, right, bottom) = field_inside(area);
        let units: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.write.CreateTextLayout(&units, &self.edit, right - left, bottom - top)? };
        if lines {
            unsafe { layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)? };
        } else {
            unsafe { layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        }
        let (x, y, height) = caret_place(&layout, caret).unwrap_or_default();
        Ok((layout, left - (x + 2.0 - (right - left)).max(0.0), top - (y + height - (bottom - top)).max(0.0)))
    }

    /// Which unit of a field was clicked. `at` is measured on the open notch.
    pub fn caret_at(&self, item: &Item, at: (f32, f32)) -> Option<u32> {
        let Look::Field { lines, caret } = item.look else { return None };
        let (layout, x, y) = self.field_layout(&item.text, item.area, lines, caret.unwrap_or(0)).ok()?;
        let (mut after, mut inside) = Default::default();
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        unsafe { layout.HitTestPoint(at.0 - x, at.1 - y, &mut after, &mut inside, &mut hit).ok()? };
        Some(hit.textPosition + if after.as_bool() { hit.length } else { 0 })
    }

    fn fill(&self, (left, top, right, bottom): Area, radius: f32, color: D2D1_COLOR_F, alpha: f32) {
        let shape =
            D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top, right, bottom }, radiusX: radius, radiusY: radius };
        unsafe {
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha * color.a, ..color });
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
            self.brush.SetColor(&D2D1_COLOR_F { a: alpha * color.a, ..color });
            self.target.DrawText(
                &text,
                format,
                &D2D_RECT_F { left, top, right, bottom },
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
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
        led::Canvas { pixels, width: self.width, back: led::BLACK }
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

/// Middle of the eyes while resting: alone in the middle, or before a text.
fn resting_eyes(frame: &Frame) -> (f32, f32) {
    let alone = frame.text.is_empty() && frame.icon.is_empty() && frame.battery.is_none();
    (if alone { frame.rest.0 / 2.0 } else { 40.0 }, 15.0)
}

/// Middle of the eyes in the window, and how large they are.
fn place_eyes(frame: &Frame, width: f32) -> ((f32, f32), f32) {
    let (big, open) = (frame.big_eyes, frame.openness);
    let (x, y, scale) = (mix(46.0, width / 2.0, big), mix(25.0, 92.0, big), mix(1.0, 2.1, big));
    let rest = resting_eyes(frame);
    ((mix(rest.0, x, open) + shoulder(frame.shape), mix(rest.1, y, open)), mix(1.0, scale, open))
}

fn only_eyes_moved(shown: &Frame, frame: &Frame) -> bool {
    // In between, the notch itself moves too.
    matches!(shown.openness, 0.0 | 1.0) && shown.eyes.is_some() && *frame == Frame { eyes: frame.eyes, ..shown.clone() }
}

/// The settings window: like the theme, but calm, and see-through where Windows can blur what is behind.
fn window_palette(settings: &Settings, glass: bool) -> Palette {
    let light = settings.is_light();
    let ink = if light { BLACK } else { WHITE };
    let veil = |a: f32| D2D1_COLOR_F { a, ..ink };
    let back = if light { rgb(244, 245, 248) } else { BLACK };
    Palette {
        back: D2D1_COLOR_F {
            a: match (glass, settings.theme) {
                (false, _) => 1.0,
                (_, Theme::Glass) => 0.5,
                _ => 0.74,
            },
            r: back.r,
            g: back.g,
            b: back.b,
        },
        ink,
        muted: if light { rgb(86, 88, 96) } else { rgb(164, 164, 172) },
        button: veil(if light { 0.07 } else { 0.10 }),
        hover: veil(if light { 0.16 } else { 0.22 }),
        accent: if light { 0.5 } else { 1.0 },
    }
}

/// The typeface of the app. Letters it does not have come from the ones Windows has.
const INTER: PCWSTR = w!("Inter");

/// Inter comes with the app, so it looks the same on every PC. `None` if this Windows is too old for that.
fn inter(factory: &IDWriteFactory) -> Option<IDWriteFontCollection> {
    thread_local! {
        static INTER: OnceCell<Option<IDWriteFontCollection>> = const { OnceCell::new() };
    }
    INTER.with(|inter| inter.get_or_init(|| load_inter(factory).ok()).clone())
}

fn load_inter(factory: &IDWriteFactory) -> Result<IDWriteFontCollection> {
    const FILES: [&[u8]; 3] = [
        include_bytes!("fonts/Inter-Regular.ttf"),
        include_bytes!("fonts/Inter-Medium.ttf"),
        include_bytes!("fonts/Inter-SemiBold.ttf"),
    ];
    unsafe {
        let factory: IDWriteFactory5 = factory.cast()?;
        // Stays registered for as long as the app runs, because the fonts are read when they are needed.
        let loader = factory.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&loader)?;
        let set = factory.CreateFontSetBuilder()?;
        for bytes in FILES {
            let file =
                loader.CreateInMemoryFontFileReference(&factory, bytes.as_ptr().cast(), bytes.len() as u32, None)?;
            set.AddFontFile(&file)?;
        }
        factory.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
    }
}

/// Windows 11 has slimmer icons under the same numbers.
fn icon_font(factory: &IDWriteFactory) -> PCWSTR {
    let slim = w!("Segoe Fluent Icons");
    let (mut fonts, mut index, mut found) = (None, 0, false.into());
    unsafe {
        if factory.GetSystemFontCollection(&mut fonts, false).is_ok() {
            if let Some(fonts) = fonts {
                let _ = fonts.FindFamilyName(slim, &mut index, &mut found);
            }
        }
    }
    if found.as_bool() {
        slim
    } else {
        w!("Segoe MDL2 Assets")
    }
}

fn medium(factory: &IDWriteFactory, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = factory.CreateTextFormat(
            INTER,
            inter(factory).as_ref(),
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(format)
    }
}

fn regular(factory: &IDWriteFactory, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        factory.CreateTextFormat(
            INTER,
            inter(factory).as_ref(),
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!(""),
        )
    }
}

fn text_format(factory: &IDWriteFactory, font: PCWSTR, size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let own = font.as_wide() == INTER.as_wide();
        let format = factory.CreateTextFormat(
            font,
            if own { inter(factory) } else { None }.as_ref(),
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

/// A line along the edge, drawn just inside it.
fn outline_shape((left, top, right, bottom): Area, radius: f32) -> D2D1_ROUNDED_RECT {
    let rect = D2D_RECT_F { left: left + 0.75, top: top + 0.75, right: right - 0.75, bottom: bottom - 0.75 };
    D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }
}

const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

/// The part of a field that holds text.
fn field_inside((left, top, right, bottom): Area) -> Area {
    (left + 10.0, top + 6.0, right - 10.0, bottom - 6.0)
}

fn caret_place(layout: &IDWriteTextLayout, caret: u32) -> Option<(f32, f32, f32)> {
    let (mut x, mut y) = (0.0, 0.0);
    let mut hit = DWRITE_HIT_TEST_METRICS::default();
    unsafe { layout.HitTestTextPosition(caret, false, &mut x, &mut y, &mut hit).ok()? };
    Some((x, y, hit.height))
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn tint([r, g, b]: led::Color) -> D2D1_COLOR_F {
    rgb(r as u8, g as u8, b as u8)
}

fn mix(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}
