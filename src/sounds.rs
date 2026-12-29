//! Background sounds, made up as they play so there are no recordings to load.

use std::{
    sync::{
        atomic::{AtomicU8, Ordering::Relaxed},
        mpsc::{channel, Sender},
        Arc,
    },
    thread,
    time::Duration,
};

use windows::Win32::Media::Audio::*;

use crate::panel::{Action, Area, Item, Look};

const RATE: u32 = 22_050;
/// Half a second.
const CHUNK: usize = RATE as usize / 2;
const CHUNKS: usize = 3;
const LEVELS: [&str; 4] = ["Off", "Quiet", "Medium", "Loud"];
pub const NAMES: [(&str, &str); 6] = [
    ("Rain", "\u{E753}"),
    ("Wind", "\u{E81E}"),
    ("Waves", "\u{E81D}"),
    ("Fire", "\u{E945}"),
    ("Deep noise", "\u{E9E9}"),
    ("Soft noise", "\u{E9D9}"),
];

type Levels = [AtomicU8; NAMES.len()];

#[derive(Default)]
pub struct Sounds {
    levels: Arc<Levels>,
    /// Wakes the player, which stops itself once everything is off.
    player: Option<Sender<()>>,
}

impl Sounds {
    pub fn change(&mut self, sound: usize) {
        let level = &self.levels[sound];
        level.store((level.load(Relaxed) + 1) % LEVELS.len() as u8, Relaxed);
        if self.playing() && self.player.as_ref().is_none_or(|player| player.send(()).is_err()) {
            let (sender, alive) = channel();
            let levels = self.levels.clone();
            thread::spawn(move || {
                // Without speakers there is nothing to do.
                let _ = play(&levels);
                drop(alive);
            });
            self.player = Some(sender);
        }
    }

    pub fn stop(&mut self) {
        self.levels.iter().for_each(|level| level.store(0, Relaxed));
    }

    pub fn playing(&self) -> bool {
        audible(&self.levels)
    }

    pub fn items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for (index, (name, icon)) in NAMES.iter().enumerate() {
            let (left, top) = (16.0 + (index % 3) as f32 * 138.0, 48.0 + (index / 3) as f32 * 74.0);
            let tile: Area = (left, top, left + 132.0, top + 68.0);
            let level = self.levels[index].load(Relaxed);
            let action = Some(Action::Sound(index));
            items.push(Item {
                area: tile,
                look: Look::Tile,
                text: format!("{name}: {}", LEVELS[level as usize]),
                action,
            });
            let look = if level > 0 { Look::Glyph } else { Look::GlyphOff };
            items.push(Item { area: (left, top + 8.0, tile.2, top + 38.0), look, text: (*icon).into(), action: None });
        }
        if self.playing() {
            let area = (16.0, 198.0, 424.0, 228.0);
            items.push(Item { area, look: Look::Button, text: "Stop all".into(), action: Some(Action::StopSounds) });
        }
        items
    }
}

fn audible(levels: &Levels) -> bool {
    levels.iter().any(|level| level.load(Relaxed) > 0)
}

/// Keeps a few chunks queued until every sound has faded out.
fn play(levels: &Levels) -> Option<()> {
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 1,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 2,
        nBlockAlign: 2,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let mut device = HWAVEOUT::default();
    let header_size = size_of::<WAVEHDR>() as u32;
    unsafe {
        if waveOutOpen(Some(&mut device), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) != 0 {
            return None;
        }
        let mut sound = Generator::new();
        let mut samples = vec![[0i16; CHUNK]; CHUNKS];
        let mut headers = [WAVEHDR::default(); CHUNKS];
        for (header, samples) in headers.iter_mut().zip(&mut samples) {
            header.lpData = windows::core::PSTR(samples.as_mut_ptr().cast());
            header.dwBufferLength = (CHUNK * 2) as u32;
            waveOutPrepareHeader(device, header, header_size);
            header.dwFlags |= WHDR_DONE;
        }
        'playing: loop {
            for (header, samples) in headers.iter_mut().zip(&mut samples) {
                // Windows changes the flag from its own thread. Speakers that stop answering end the sound.
                let mut waits = 0;
                while (&raw const header.dwFlags).read_volatile() & WHDR_DONE == 0 {
                    if waits == 50 {
                        break 'playing;
                    }
                    waits += 1;
                    thread::sleep(Duration::from_millis(100));
                }
                if !audible(levels) && sound.silent() {
                    break 'playing;
                }
                sound.fill(samples, levels);
                header.dwFlags &= !WHDR_DONE;
                if waveOutWrite(device, header, header_size) != 0 {
                    break 'playing;
                }
            }
        }
        waveOutReset(device);
        for header in &mut headers {
            waveOutUnprepareHeader(device, header, header_size);
        }
        waveOutClose(device);
    }
    Some(())
}

struct Generator {
    seed: u32,
    /// Current loudness of each sound, moving gently to where it should be.
    gains: [f32; NAMES.len()],
    time: f32,
    brown: f32,
    soft: f32,
    rain: f32,
    wind: [f32; 2],
    waves: f32,
    crackle: f32,
    ember: f32,
}

impl Generator {
    fn new() -> Self {
        Self {
            seed: 0x9E37_79B9,
            gains: [0.0; NAMES.len()],
            time: 0.0,
            brown: 0.0,
            soft: 0.0,
            rain: 0.0,
            wind: [0.0; 2],
            waves: 0.0,
            crackle: 0.0,
            ember: 0.0,
        }
    }

    fn silent(&self) -> bool {
        self.gains.iter().all(|gain| *gain < 0.001)
    }

    /// Between -1 and 1.
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn fill(&mut self, samples: &mut [i16], levels: &Levels) {
        let wanted: [f32; NAMES.len()] = std::array::from_fn(|i| f32::from(levels[i].load(Relaxed)) / 3.0);
        for sample in samples {
            for (gain, wanted) in self.gains.iter_mut().zip(wanted) {
                *gain += (wanted - *gain) * 0.0004;
            }
            let mixed: f32 = self.next().into_iter().zip(self.gains).map(|(sound, gain)| sound * gain).sum();
            // Rounds off peaks instead of cutting them.
            *sample = (mixed.tanh() * 24_000.0) as i16;
        }
    }

    fn next(&mut self) -> [f32; NAMES.len()] {
        self.time = (self.time + 1.0 / RATE as f32) % 3600.0;
        let white = self.noise();
        let swell = |period: f32, phase: f32| (self.time / period * std::f32::consts::TAU + phase).sin() * 0.5 + 0.5;
        let (gust, wave) = (swell(11.0, 0.0) * 0.6 + swell(4.7, 1.0) * 0.4, swell(9.0, 0.0));
        let low = |state: &mut f32, amount: f32| {
            *state += (white - *state) * amount;
            *state
        };
        let rain = white - low(&mut self.rain, 0.25);
        let first = low(&mut self.wind[0], 0.02 + gust * 0.05);
        self.wind[1] += (first - self.wind[1]) * 0.1;
        let waves = low(&mut self.waves, 0.05 + wave * 0.25);
        let soft = low(&mut self.soft, 0.3);
        self.brown = (self.brown + white * 0.02) * 0.998;
        let ember = low(&mut self.ember, 0.01);
        // A few sharp pops a second.
        if self.noise() > 0.9994 {
            self.crackle = 1.0;
        }
        self.crackle *= 0.992;
        [
            rain * 0.22,
            self.wind[1] * (0.6 + gust * 2.4),
            waves * wave * wave * 1.1,
            ember * 2.0 + white * self.crackle * 0.5,
            self.brown * 1.6,
            soft * 0.35,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_but_never_clips_and_fades_out() {
        for index in 0..NAMES.len() {
            let levels = Levels::default();
            levels[index].store(3, Relaxed);
            let mut generator = Generator::new();
            let mut samples = vec![0i16; RATE as usize * 9];
            generator.fill(&mut samples, &levels);
            let loudness = (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt();
            assert!((400.0..9000.0).contains(&loudness), "{} {loudness}", NAMES[index].0);
            levels[index].store(0, Relaxed);
            generator.fill(&mut samples[..RATE as usize], &levels);
            assert!(generator.silent());
        }
    }
}
