//! Small furry pets. Each is one picture with a row of poses, rendered beforehand from the 3D
//! models in `art/pets.py`. Showing one costs no more than copying a small picture.

use windows::{
    core::{Interface, Result},
    Win32::{
        Graphics::Imaging::*,
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};

use crate::{
    eyes::Pose,
    led::{Canvas, Color},
    settings::Kind,
};

/// Half the size of the area a pet moves in, at scale 1.
pub const HALF: (f32, f32) = (25.0, 11.0);

/// Turned from left to right with open eyes, the same with closed eyes, then the faces.
const OPEN: usize = 9;
const CLOSED: usize = 5;
const HAPPY: usize = OPEN + CLOSED;
const SURPRISED: usize = HAPPY + 1;
const WORRIED: usize = SURPRISED + 1;
const POSES: usize = WORRIED + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mood {
    Normal,
    Happy,
    Sleepy,
    Surprised,
    Worried,
}

pub struct Pet {
    pub kind: Kind,
    /// `0xAARRGGBB` with the colour already multiplied by alpha, all poses side by side.
    pixels: Vec<u32>,
    row: usize,
    width: usize,
    height: usize,
}

impl Pet {
    pub fn load(kind: Kind) -> Result<Self> {
        Self::read(kind, POSES)
    }

    /// Only looking straight ahead, for a small picture.
    pub fn portrait(kind: Kind) -> Result<Self> {
        Self::read(kind, 1)
    }

    fn read(kind: Kind, poses: usize) -> Result<Self> {
        let picture: &[u8] = match kind {
            Kind::Bear => include_bytes!("pets/bear.png"),
            Kind::Cat => include_bytes!("pets/cat.png"),
            Kind::Dog => include_bytes!("pets/dog.png"),
            Kind::Bunny => include_bytes!("pets/bunny.png"),
            Kind::Fox => include_bytes!("pets/fox.png"),
            Kind::Panda => include_bytes!("pets/panda.png"),
            Kind::Penguin => include_bytes!("pets/penguin.png"),
        };
        unsafe {
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromMemory(picture)?;
            let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let source: IWICBitmapSource = decoder.GetFrame(0)?.cast()?;
            let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &source)?;
            let (mut row, mut height) = (0, 0);
            source.GetSize(&mut row, &mut height)?;
            let width = row / POSES as u32;
            let first = if poses == 1 { OPEN as u32 / 2 * width } else { 0 };
            let row = width * poses as u32;
            let area = WICRect { X: first as i32, Y: 0, Width: row as i32, Height: height as i32 };
            let mut bytes = vec![0; (row * height * 4) as usize];
            source.CopyPixels(&area, row * 4, &mut bytes)?;
            let pixels = bytes.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect();
            Ok(Self { kind, pixels, row: row as usize, width: width as usize, height: height as usize })
        }
    }

    /// Fills the same area as the eyes do. It walks to the side it is looking at.
    /// `dye` replaces its natural colour.
    pub fn paint(
        &self,
        canvas: &mut Canvas,
        (x, y): (f32, f32),
        scale: f32,
        pose: Pose,
        mood: Mood,
        dye: Option<Color>,
    ) {
        let height = canvas.pixels.len() / canvas.width;
        let across = self.width as f32 / self.height as f32 * HALF.1;
        let middle = x + pose.x * (HALF.0 - across).max(0.0) * scale;
        let (left, top) = (middle - across * scale, y - HALF.1 * scale);
        // How many pixels of the picture go into one on screen.
        let step = self.height as f32 / (HALF.1 * 2.0 * scale);
        let first = if self.row == self.width { 0 } else { self.width * pick(pose, mood) };

        // A portrait leaves what is around it alone.
        let half = if self.row == self.width { across } else { HALF.0 };
        let span = |from: f32, size: f32, limit: usize| {
            (from.floor().max(0.0) as usize)..((from + size).ceil().max(0.0) as usize).min(limit)
        };
        for row in span(y - HALF.1 * scale, HALF.1 * 2.0 * scale, height) {
            let rows = part(row as f32 - top, step, self.height);
            for column in span(x - half * scale, half * 2.0 * scale, canvas.width) {
                let columns = part(column as f32 - left, step, self.width);
                let mut sum = [0; 4];
                for line in rows.clone() {
                    let start = line * self.row + first;
                    for pixel in &self.pixels[start + columns.start..start + columns.end] {
                        for (sum, byte) in sum.iter_mut().zip(pixel.to_be_bytes()) {
                            *sum += u32::from(byte);
                        }
                    }
                }
                let count = (rows.len() * columns.len()).max(1) as f32;
                let [alpha, mut red, mut green, mut blue] = sum.map(|sum| sum as f32 / count);
                if let Some(dye) = dye {
                    // Keep light and shade, change the colour.
                    let light = (red * 0.3 + green * 0.6 + blue * 0.1) / 170.0;
                    [red, green, blue] = dye.map(|part| (part * light).min(alpha));
                }
                let mut behind = canvas.back.into_iter();
                canvas.pixels[row * canvas.width + column] =
                    [alpha, red, green, blue].into_iter().fold(0, |pixel, front| {
                        let back = behind.next().unwrap_or(0.0) * (1.0 - alpha / 255.0);
                        pixel << 8 | ((front + back + 0.5) as u32).min(255)
                    });
            }
        }
    }
}

/// The part of a picture `size` long that one pixel on screen covers; empty when outside.
fn part(at: f32, step: f32, size: usize) -> std::ops::Range<usize> {
    let from = at * step;
    if from + step <= 0.0 || from >= size as f32 {
        return 0..0;
    }
    let from = from.max(0.0) as usize;
    from..(((at + 1.0) * step) as usize).clamp(from + 1, size)
}

fn pick(pose: Pose, mood: Mood) -> usize {
    let turned = |poses: usize| ((pose.x.clamp(-1.0, 1.0) + 1.0) / 2.0 * (poses - 1) as f32).round() as usize;
    // The faces look straight ahead, so they give way when there is something to look at.
    let ahead = pose.x.abs() < 0.3;
    match mood {
        _ if pose.lid > 0.5 => OPEN + turned(CLOSED),
        Mood::Sleepy => OPEN + turned(CLOSED),
        Mood::Happy if ahead => HAPPY,
        Mood::Surprised if ahead => SURPRISED,
        Mood::Worried if ahead => WORRIED,
        _ => turned(OPEN),
    }
}

/// Something to say, different each time.
pub fn words(turn: u64) -> &'static str {
    const WORDS: [&str; 12] = [
        "Hi there",
        "Sit up straight",
        "You are doing well",
        "Rest your eyes a moment",
        "One thing at a time",
        "Shoulders down",
        "Nice and steady",
        "I am still here",
        "Time to stretch?",
        "Deep breath",
        "Saved your work?",
        "What are we making?",
    ];
    WORDS[(turn * 5 % WORDS.len() as u64) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{led, settings::Choice};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    const WIDTH: usize = 60;
    const EMPTY: u32 = 0xFF00_0000;

    fn picture(pet: &Pet, pose: Pose, mood: Mood) -> Vec<u32> {
        let mut pixels = vec![EMPTY; WIDTH * 30];
        let mut canvas = Canvas { pixels: &mut pixels, width: WIDTH, back: led::BLACK };
        pet.paint(&mut canvas, (30.0, 15.0), 1.0, pose, mood, None);
        pixels
    }

    #[test]
    fn every_pet_stays_in_its_area_and_has_different_poses() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for (kind, ..) in Kind::ALL {
            let pet = Pet::load(*kind).unwrap();
            assert_eq!(pet.row, pet.width * POSES, "{kind:?}");
            let side = |x| Pose { x, ..Pose::default() };
            let shut = Pose { lid: 1.0, ..Pose::default() };
            let pictures = [
                picture(&pet, side(-1.0), Mood::Normal),
                picture(&pet, side(0.0), Mood::Normal),
                picture(&pet, side(1.0), Mood::Normal),
                picture(&pet, shut, Mood::Normal),
                picture(&pet, side(0.0), Mood::Happy),
                picture(&pet, side(0.0), Mood::Surprised),
                picture(&pet, side(0.0), Mood::Worried),
            ];
            for (index, one) in pictures.iter().enumerate() {
                assert!(pictures[index + 1..].iter().all(|other| other != one), "{kind:?} {index}");
                assert!(one.iter().filter(|pixel| **pixel != EMPTY).count() > 150, "{kind:?}");
                for (index, _) in one.iter().enumerate().filter(|(_, pixel)| **pixel != EMPTY) {
                    assert!((5..55).contains(&(index % WIDTH)) && (4..26).contains(&(index / WIDTH)), "{kind:?}");
                }
            }
        }
    }

    #[test]
    fn says_something_else_each_time() {
        assert!((0..11).all(|turn| words(turn) != words(turn + 1)));
    }
}
