//! Paints the eyes straight into pixels.
//!
//! Direct2D costs about 0.6 ms per frame however little it draws. The eyes move many times a
//! second, so they skip it.

use crate::{eyes::Pose, settings::EyeStyle};

pub type Color = [f32; 3];

/// Half the size of the area the eyes move in, at scale 1.
pub const HALF: (f32, f32) = (30.0, 13.0);
const GLOW: f32 = 2.5;
/// Lifelike eyes are described for a ball of radius 6.
const BALL: f32 = 1.45;

pub struct Canvas<'a> {
    /// `0xAARRGGBB` with the colour already multiplied by alpha, row by row.
    pub pixels: &'a mut [u32],
    pub width: usize,
    /// What is behind the eyes, like a pixel, each part from 0 to 255: alpha, red, green, blue.
    pub back: [f32; 4],
}

pub const BLACK: [f32; 4] = [255.0, 0.0, 0.0, 0.0];

/// `x` and `y` are the middle of the eyes in pixels and `scale` is pixels per unit.
/// `happy` runs from 0 to 1 and raises the lower lids, leaving two arches.
/// There is nothing behind the eyes: they sit right on the notch.
pub fn paint(
    canvas: &mut Canvas,
    (x, y): (f32, f32),
    scale: f32,
    pose: Pose,
    happy: f32,
    color: Color,
    style: EyeStyle,
) {
    let height = canvas.pixels.len() / canvas.width;
    let (half_w, half_h) = (HALF.0 * scale, HALF.1 * scale);
    // Half the width and height of an eye, its corners, and how far it is from the middle.
    let (width, tall, round, apart) = match style {
        EyeStyle::Pill => (4.1, 9.1, 4.1, 13.2),
        EyeStyle::Round => (7.0, 7.0, 7.0, 13.0),
        EyeStyle::Square => (6.5, 6.5, 1.6, 13.0),
        EyeStyle::Wide => (8.5, 4.2, 4.0, 14.0),
        EyeStyle::Toy | EyeStyle::Amber | EyeStyle::Cat => (6.0 * BALL, 6.3 * BALL, 6.0 * BALL, 14.5),
    };
    let lifelike = matches!(style, EyeStyle::Toy | EyeStyle::Amber | EyeStyle::Cat);
    // An eyeball stays where it is and turns.
    let (turn_x, turn_y) = if lifelike { (0.0, 0.0) } else { (pose.x * 4.1, pose.y * 2.9) };
    let eye_h = (tall * (1.0 - pose.lid)).max(0.7) * scale;
    let eye_w = width * scale;
    let radius = eye_h.min(round * scale);
    let eye_y = turn_y * scale;
    // A cheek pushes up from below: a circle, so what is left of the eye is an arch.
    let cheek = 14.0 * scale;
    let cheek_y = eye_y + eye_h + cheek - eye_h * 1.15 * happy;

    let span = |middle: f32, half: f32, limit: usize| {
        ((middle - half).floor().max(0.0) as usize)..((middle + half).ceil().max(0.0) as usize).min(limit)
    };
    for row in span(y, half_h, height) {
        let dy = row as f32 + 0.5 - y;
        for column in span(x, half_w, canvas.width) {
            // The two eyes mirror each other around where they are looking.
            let dx = column as f32 + 0.5 - x - turn_x * scale;
            let from_eye = dx.abs() - apart * scale;
            let distance = rounded(from_eye, dy - eye_y, eye_w, eye_h, radius);
            let lid = if happy > 0.0 { 1.0 - coverage(from_eye.hypot(dy - cheek_y) - cheek) } else { 1.0 };
            let look = (from_eye * dx.signum() / scale / BALL, dy / scale / BALL);
            let (color, glow) = match iris(style, look, pose) {
                Some(color) => (color, 0.0),
                None => (color, (1.0 - distance / (GLOW * scale)).clamp(0.0, 1.0)),
            };
            let light = coverage(distance).max(glow * glow * 0.12) * lid;
            canvas.pixels[row * canvas.width + column] = blend(light, color, canvas.back);
        }
    }
}

/// The colour of a lifelike eye, lit from the upper left, `(x, y)` from its middle. `None` for lit eyes.
fn iris(style: EyeStyle, (x, y): (f32, f32), pose: Pose) -> Option<Color> {
    // The iris at its edge and near the pupil, its size, and half the width of the pupil.
    let (edge, inner, size, pupil_w) = match style {
        EyeStyle::Toy => ([52.0, 98.0, 150.0], [150.0, 205.0, 235.0], 4.1, 1.9),
        EyeStyle::Amber => ([122.0, 54.0, 10.0], [255.0, 190.0, 70.0], 5.4, 2.4),
        EyeStyle::Cat => ([48.0, 92.0, 34.0], [206.0, 226.0, 98.0], 5.8, 1.1),
        _ => return None,
    };
    let mix = |from: Color, to: Color, amount: f32| -> Color {
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * amount.clamp(0.0, 1.0))
    };
    let (ix, iy) = (x - pose.x * 1.8, y - pose.y * 1.4);
    let (out, angle) = (ix.hypot(iy) / size, iy.atan2(ix));
    // Fibres run from the pupil to the rim, uneven like the real thing.
    let fibres = (angle * 23.0 + (angle * 7.0).sin() * 2.0).sin() * 0.5 + (angle * 41.0).sin() * 0.3;
    let mut color = mix(inner, edge, (out - 0.35) * 1.5 + fibres * 0.16);
    // Light passes through and gathers on the side away from the lamp.
    color = mix(color, inner, ((ix + iy) / size * 0.6).max(0.0) * (1.0 - out).max(0.0) * 1.6);
    color = mix(color, [16.0, 12.0, 12.0], (out - 0.80) * 4.5);
    let pupil_h = if style == EyeStyle::Cat { 4.7 } else { pupil_w };
    let pupil = 1.0 - (ix / pupil_w).hypot(iy / pupil_h);
    color = mix(color, [6.0, 5.0, 8.0], pupil * pupil_w * 1.6 + 0.5);
    let white = mix([246.0, 243.0, 240.0], [176.0, 160.0, 158.0], (x.hypot(y) / 6.5).powi(3));
    color = mix(color, white, (out - 1.0) * size * 1.6 + 0.5);
    // The upper lid throws a shadow, and the ball turns away from the light at its edge.
    let shade = ((-y - 2.2) / 5.0).max(0.0) * 0.75 + ((x.hypot(y) - 4.6) / 2.4).max(0.0) * 0.45;
    color = mix(color, [10.0, 8.0, 12.0], shade);
    let spot = |sx: f32, sy: f32, size: f32| (1.0 - ((x - sx).hypot(y - sy) - size) / 0.7).clamp(0.0, 1.0);
    let color = mix(color, [255.0; 3], spot(-1.9, -2.3, 0.9) * 0.95);
    Some(mix(color, [255.0; 3], spot(2.0, 2.4, 0.3) * 0.4))
}

fn blend(light: f32, color: Color, back: [f32; 4]) -> u32 {
    let front = |i: usize| if i == 0 { 255.0 } else { color[i - 1] };
    (0..4).fold(0, |pixel, i| pixel << 8 | (back[i] + (front(i) - back[i]) * light + 0.5) as u32)
}

/// How much of a pixel is inside a shape whose edge is `distance` away.
pub fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Distance to a rounded box centred on zero; negative inside.
pub fn rounded(x: f32, y: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let (x, y) = (x.abs() - half_w + radius, y.abs() - half_h + radius);
    let outside = if x > 0.0 && y > 0.0 { (x * x + y * y).sqrt() } else { x.max(y) };
    outside - radius
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Choice;

    const LED: Color = [90.0, 220.0, 255.0];
    const WIDTH: usize = 60;
    const BLACK: u32 = 0xFF00_0000;

    fn picture(pose: Pose, happy: f32) -> Vec<u32> {
        let mut pixels = vec![BLACK; WIDTH * 30];
        paint(
            &mut Canvas { pixels: &mut pixels, width: WIDTH, back: super::BLACK },
            (30.0, 15.0),
            1.0,
            pose,
            happy,
            LED,
            EyeStyle::Pill,
        );
        pixels
    }

    fn lit(pixels: &[u32]) -> usize {
        pixels.iter().filter(|&&p| p == 0xFF5A_DCFF).count()
    }

    #[test]
    fn looks_straight_ahead_symmetrically() {
        let pixels = picture(Pose::default(), 0.0);
        assert!(lit(&pixels) > 100);
        for row in pixels.chunks(WIDTH) {
            assert!(row.iter().eq(row.iter().rev()));
        }
    }

    #[test]
    fn blinking_and_smiling_show_less_light() {
        let open = lit(&picture(Pose::default(), 0.0));
        assert!(lit(&picture(Pose { lid: 1.0, ..Pose::default() }, 0.0)) < open / 4);
        assert!(lit(&picture(Pose::default(), 1.0)) < open);
    }

    #[test]
    fn stays_inside_its_area_and_repaints_cleanly() {
        let looking = Pose { x: 1.0, y: -1.0, lid: 0.0 };
        let mut pixels = picture(looking, 0.0);
        assert!(pixels[..WIDTH * 2].iter().all(|&p| p == BLACK));
        paint(
            &mut Canvas { pixels: &mut pixels, width: WIDTH, back: super::BLACK },
            (30.0, 15.0),
            1.0,
            Pose::default(),
            0.0,
            LED,
            EyeStyle::Pill,
        );
        assert_eq!(pixels, picture(Pose::default(), 0.0));
    }

    #[test]
    fn every_style_draws_two_different_looking_eyes() {
        let pictures: Vec<_> = EyeStyle::ALL
            .iter()
            .map(|(style, ..)| {
                let mut pixels = vec![BLACK; WIDTH * 30];
                let mut canvas = Canvas { pixels: &mut pixels, width: WIDTH, back: super::BLACK };
                paint(&mut canvas, (30.0, 15.0), 1.0, Pose::default(), 0.0, LED, *style);
                pixels
            })
            .collect();
        for (index, one) in pictures.iter().enumerate() {
            assert!(pictures[index + 1..].iter().all(|other| other != one));
        }
    }

    #[test]
    fn off_the_canvas_is_ignored() {
        let mut pixels = vec![BLACK; 100];
        paint(
            &mut Canvas { pixels: &mut pixels, width: 10, back: super::BLACK },
            (2.0, 2.0),
            1.0,
            Pose::default(),
            0.0,
            LED,
            EyeStyle::Pill,
        );
        paint(
            &mut Canvas { pixels: &mut pixels, width: 10, back: super::BLACK },
            (-500.0, 900.0),
            1.0,
            Pose::default(),
            0.0,
            LED,
            EyeStyle::Pill,
        );
    }
}
