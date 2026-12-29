//! Draws the notch into a small bitmap and hands it to Windows.
//!
//! Software Direct2D keeps memory low: a GPU device costs far more than these few pixels need.

use std::cell::{Cell, RefCell};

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
    pet::{Mood, Pet},
    settings::{EyeStyle, Kind, Shape, Theme},
};

pub const RESTING: (f32, f32) = (200.0, 32.0);
/// A thin bar, without text or eyes.
pub const SMALL: (f32, f32) = (120.0, 6.0);
pub const OPEN: (f32, f32) = (WIDTH, HEIGHT);
/// Middle of the eyes while resting.
const RESTING_EYES: (f32, f32) = (46.0, 16.0);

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
        muted: rgb(170, 175, 185),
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
        // Dark enough that white text can be read over a white window.
        Theme::Glass => Palette {
            back: D2D1_COLOR_F { a: 0.66, ..rgb(14, 16, 22) },
            button: D2D1_COLOR_F { a: 0.16, ..WHITE },
            hover: D2D1_COLOR_F { a: 0.3, ..WHITE },
            muted: rgb(205, 210, 220),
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
    /// The home tab shows the eyes large; other tabs keep them small in the corner.
    pub big_eyes: bool,
    /// Shown while resting.
    pub icon: &'static str,
    pub text: String,
    pub level: Option<f32>,
    /// Shown while open.
    pub items: Vec<Item>,
    pub hover: Option<usize>,
    /// The item the keyboard is on.
    pub focus: Option<usize>,
}

pub struct Renderer {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    small: IDWriteTextFormat,
    row: IDWriteTextFormat,
    value: IDWriteTextFormat,
    value_center: IDWriteTextFormat,
    large_icon: IDWriteTextFormat,
    emoji: IDWriteTextFormat,
    emoji_small: IDWriteTextFormat,
    large: IDWriteTextFormat,
    title: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    edit: IDWriteTextFormat,
    write: IDWriteFactory,
    surface: Surface,
    scale: f32,
    palette: Cell<Palette>,
    /// The pet shown last.
    pet: RefCell<Option<Pet>>,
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
            let row = text_format(&write, w!("Segoe UI"), 13.0)?;
            row.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let title = text_format(&write, w!("Segoe UI"), 24.0)?;
            title.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let value = text_format(&write, w!("Segoe UI"), 13.0)?;
            value.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let edit = text_format(&write, w!("Segoe UI"), 14.0)?;
            edit.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            edit.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            edit.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            Ok(Self {
                target,
                brush,
                small: text_format(&write, w!("Segoe UI"), 14.0)?,
                row,
                value,
                value_center: text_format(&write, w!("Segoe UI"), 12.0)?,
                emoji: text_format(&write, w!("Segoe UI Emoji"), 28.0)?,
                emoji_small: text_format(&write, w!("Segoe UI Emoji"), 14.0)?,
                large_icon: text_format(&write, w!("Segoe MDL2 Assets"), 18.0)?,
                title,
                large: text_format(&write, w!("Segoe UI"), 34.0)?,
                icon: text_format(&write, w!("Segoe MDL2 Assets"), 14.0)?,
                edit,
                write,
                surface,
                scale,
                palette: Cell::new(palette(Theme::Black)),
                pet: RefCell::new(None),
            })
        }
    }

    /// Size in pixels of the notch at this openness.
    pub fn size(&self, openness: f32, rest: (f32, f32)) -> SIZE {
        SIZE {
            cx: (mix(rest.0, OPEN.0, openness) * self.scale).round() as i32,
            cy: (mix(rest.1, OPEN.1, openness) * self.scale).round() as i32,
        }
    }

    /// `shown` is what is on screen now, if anything.
    pub fn draw(&self, window: HWND, center_x: i32, top: i32, frame: &Frame, shown: Option<&Frame>) -> Result<()> {
        if let (Some(pose), true) = (frame.eyes, shown.is_some_and(|shown| only_resting_eyes_moved(shown, frame))) {
            return self.draw_resting_eyes(window, pose, frame);
        }
        let mut colors = palette(frame.theme);
        colors.back.a = colors.back.a.min(frame.opacity);
        self.palette.set(colors);
        let size = self.size(frame.openness, frame.rest);
        let (width, height) = (size.cx as f32 / self.scale, size.cy as f32 / self.scale);
        let all = RECT { left: 0, top: 0, right: size.cx, bottom: size.cy };
        unsafe {
            self.target.BindDC(self.surface.dc, &all)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            // Starts above the top edge, so only the bottom corners show as round.
            let above = if frame.shape == Shape::Bar { frame.corners } else { 0.0 };
            let radius = frame.corners.min((height + above) / 2.0);
            self.fill((0.0, -above, width, height), radius, self.palette.get().back, 1.0);
            self.contents(width, height, frame);
            if frame.outline {
                let shape = outline_shape((0.0, -above, width, height), radius);
                self.brush.SetColor(&self.palette.get().hover);
                self.target.DrawRoundedRectangle(&shape, &self.brush, 1.5, None);
            }
            let around = (0.0, -above, width, height);
            match frame.edge {
                Some(Glow::All(bright)) => self.edge(around, radius, None, bright, frame.accent)?,
                Some(Glow::At(place)) => self.edge(around, radius, Some(place), 1.0, frame.accent)?,
                Some(Glow::Two(place)) => {
                    self.edge(around, radius, Some(place), 1.0, frame.accent)?;
                    self.edge(around, radius, Some(1.0 - place), 1.0, frame.accent)?;
                }
                None => {}
            }
            self.target.EndDraw(None, None)?;
        }
        if let Some(pose) = frame.eyes {
            let (x, y, scale) = if frame.big_eyes { (width / 2.0, 92.0, 2.8) } else { (46.0, 25.0, 1.0) };
            let open = frame.openness;
            let middle = (mix(RESTING_EYES.0, x, open), mix(RESTING_EYES.1, y, open));
            self.paint_eyes(middle, mix(1.0, scale, open), pose, frame);
        }
        self.present(window, Some(POINT { x: center_x - size.cx / 2, y: top }), size, all)
    }

    /// The eyes move far more often than anything else, so they get redrawn on their own.
    fn draw_resting_eyes(&self, window: HWND, pose: Pose, frame: &Frame) -> Result<()> {
        self.paint_eyes(RESTING_EYES, 1.0, pose, frame);
        let (x, y) = RESTING_EYES;
        let area = RECT {
            left: ((x - led::HALF.0) * self.scale).floor() as i32,
            top: ((y - led::HALF.1) * self.scale).floor() as i32,
            right: ((x + led::HALF.0) * self.scale).ceil() as i32,
            bottom: ((y + led::HALF.1) * self.scale).ceil() as i32,
        };
        self.present(window, None, self.size(0.0, frame.rest), area)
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
            None => led::paint_as(&mut canvas, middle, size, pose, frame.openness, frame.accent, frame.eye_style),
        }
    }

    /// Draws a page of an ordinary window.
    pub fn paint(
        &self,
        screen: HDC,
        theme: Theme,
        accent: led::Color,
        items: &[Item],
        hover: Option<usize>,
        focus: Option<usize>,
    ) -> Result<()> {
        let mut colors = palette(theme);
        colors.back.a = 1.0;
        self.palette.set(colors);
        let (width, height) = (self.surface.width as i32, self.surface.height as i32);
        unsafe {
            self.target.BindDC(self.surface.dc, &RECT { left: 0, top: 0, right: width, bottom: height })?;
            self.target.BeginDraw();
            self.target.Clear(Some(&colors.back));
            self.items(items, 0.0, 1.0, hover, focus, accent);
            self.target.EndDraw(None, None)?;
            BitBlt(screen, 0, 0, width, height, Some(self.surface.dc), 0, 0, SRCCOPY)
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
        (left, top, right, bottom): Area,
        radius: f32,
        place: Option<f32>,
        bright: f32,
        accent: led::Color,
    ) -> Result<()> {
        const REACH: f32 = 90.0;
        let shape = outline_shape((left, top, right, bottom), radius);
        let color = D2D1_COLOR_F { a: bright, ..self.tint(accent) };
        unsafe {
            let Some(place) = place else {
                self.brush.SetColor(&color);
                self.target.DrawRoundedRectangle(&shape, &self.brush, 1.5, None);
                return Ok(());
            };
            let clear = D2D1_COLOR_F { a: 0.0, ..color };
            let stops = [(0.0, clear), (0.5, color), (1.0, clear)]
                .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
            let stops = self.target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let middle = -REACH + (right + 2.0 * REACH) * place;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: point(middle - REACH, 0.0),
                endPoint: point(middle + REACH, 0.0),
            };
            let brush = self.target.CreateLinearGradientBrush(&ends, None, &stops)?;
            self.target.DrawRoundedRectangle(&shape, &brush, 2.0, None);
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
        let mut left = 12.0;
        if frame.eyes.is_some() {
            left = 78.0;
        }
        if !frame.icon.is_empty() {
            self.text(frame.icon, &self.icon, (left, 0.0, left + 20.0, height), p.ink, resting);
            left += 22.0;
        }
        if let Some(level) = frame.level {
            let (start, end, middle) = (left + 4.0, width - 56.0, height / 2.0);
            let bar = |end, color| self.fill((start, middle - 2.0, end, middle + 2.0), 2.0, color, resting);
            bar(end, p.hover);
            bar(start + (end - start) * level.clamp(0.0, 1.0), self.tint(frame.accent));
            left = end;
        }
        self.text(&frame.text, &self.small, (left, 0.0, width - 12.0, height), p.ink, resting);
        if panel > 0.0 {
            // Laid out for the full size, and kept centred while the notch grows into it.
            let shift = (width - WIDTH) / 2.0;
            self.items(&frame.items, shift, panel, frame.hover, frame.focus, frame.accent);
        }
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
            Look::Title => (&self.title, p.ink, None),
            Look::Plain | Look::Chosen => {
                if hover || item.look == Look::Chosen {
                    self.fill(area, 8.0, if hover { p.hover } else { p.button }, alpha);
                }
                return self.text(&item.text, &self.row, (area.0 + 40.0, top, area.2, bottom), p.ink, alpha);
            }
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

fn point(x: f32, y: f32) -> windows_numerics::Vector2 {
    windows_numerics::Vector2 { X: x, Y: y }
}

fn tint([r, g, b]: led::Color) -> D2D1_COLOR_F {
    rgb(r as u8, g as u8, b as u8)
}

fn mix(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}
