//! A small round pet, painted straight into pixels for the same reason as the eyes.

use crate::{
    eyes::Pose,
    led::{coverage, rounded, Canvas, Color, HALF},
};

const DARK: Color = [18.0, 20.0, 28.0];
const CHEEK: Color = [255.0, 120.0, 130.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    Normal,
    Happy,
    Sleepy,
    Surprised,
    Worried,
}

/// Fills the same area as the eyes do. It walks to the side it is looking at.
pub fn paint(canvas: &mut Canvas, (x, y): (f32, f32), scale: f32, pose: Pose, mood: Mood, fur: Color) {
    let height = canvas.pixels.len() / canvas.width;
    let lid = if mood == Mood::Sleepy { pose.lid.max(0.8) } else { pose.lid };
    let (eye_w, eye_h) = if mood == Mood::Surprised { (1.8, 2.6) } else { (1.4, 2.1) };
    let eye_h = (eye_h * (1.0 - lid)).max(0.45);
    let (mouth_w, mouth_h) = match mood {
        Mood::Happy => (2.2, 0.9),
        Mood::Surprised => (1.0, 1.2),
        _ => (1.2, 0.45),
    };
    let ear_y = if mood == Mood::Worried { -4.5 } else { -6.5 };
    let (body_x, body_y) = (pose.x * 13.0, 2.0);
    let (face_x, face_y) = (pose.x * 2.5, pose.y * 1.2);

    let span = |middle: f32, half: f32, limit: usize| {
        ((middle - half * scale).floor().max(0.0) as usize)
            ..((middle + half * scale).ceil().max(0.0) as usize).min(limit)
    };
    for row in span(y, HALF.1, height) {
        let dy = (row as f32 + 0.5 - y) / scale - body_y;
        for column in span(x, HALF.0, canvas.width) {
            let dx = (column as f32 + 0.5 - x) / scale - body_x;
            let inside = |distance: f32| coverage(distance * scale);
            let ears = rounded(dx.abs() - 6.5, dy - ear_y, 2.6, 2.6, 2.6);
            let body = inside(rounded(dx, dy, 10.0, 8.0, 7.5).min(ears));
            let (fx, fy) = (dx - face_x, dy - face_y);
            let eyes = inside(rounded(fx.abs() - 3.8, fy + 0.8, eye_w, eye_h, eye_w.min(eye_h)));
            let mouth = inside(rounded(fx, fy - 3.6, mouth_w, mouth_h, mouth_w.min(mouth_h)));
            let cheeks = inside(rounded(fx.abs() - 7.0, fy - 2.4, 1.3, 0.9, 0.9)) * 0.55;
            let dark = eyes.max(mouth);
            let part = |i: usize| {
                let color = fur[i] + (CHEEK[i] - fur[i]) * cheeks;
                color + (DARK[i] - color) * dark
            };
            let front = [255.0, part(0), part(1), part(2)];
            let back = canvas.back;
            canvas.pixels[row * canvas.width + column] =
                (0..4).fold(0, |pixel, i| pixel << 8 | (back[i] + (front[i] - back[i]) * body + 0.5) as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::led;

    const WIDTH: usize = 60;
    const EMPTY: u32 = 0xFF00_0000;

    fn picture(pose: Pose, mood: Mood) -> Vec<u32> {
        let mut pixels = vec![EMPTY; WIDTH * 30];
        let mut canvas = Canvas { pixels: &mut pixels, width: WIDTH, back: led::BLACK };
        paint(&mut canvas, (30.0, 15.0), 1.0, pose, mood, [255.0; 3]);
        pixels
    }

    #[test]
    fn stays_in_its_area_and_shows_moods() {
        for x in [-1.0, 1.0] {
            let pixels = picture(Pose { x, ..Pose::default() }, Mood::Normal);
            for (index, _) in pixels.iter().enumerate().filter(|(_, pixel)| **pixel != EMPTY) {
                let (column, row) = (index % WIDTH, index / WIDTH);
                assert!((5..55).contains(&column) && (4..26).contains(&row));
            }
            // Not cut off at the side.
            let edge = if x < 0.0 { 5 } else { 54 };
            assert!(pixels.iter().skip(edge).step_by(WIDTH).all(|&pixel| pixel == EMPTY));
        }
        let moods = [Mood::Normal, Mood::Happy, Mood::Sleepy, Mood::Surprised, Mood::Worried];
        let pictures = moods.map(|mood| picture(Pose::default(), mood));
        for (index, one) in pictures.iter().enumerate() {
            assert!(pictures[index + 1..].iter().all(|other| other != one));
        }
    }
}
