//! What is playing, from the media controls Windows already keeps for every player.
//!
//! Runs on its own thread, asleep until Windows reports a change or the user presses a button.

use std::sync::{
    mpsc::{channel, Receiver, Sender},
    Arc,
};

use windows::{
    core::Result,
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::{
        Graphics::Imaging::*,
        System::{
            Com::{CoCreateInstance, IStream, CLSCTX_INPROC_SERVER},
            WinRT::CreateStreamOverRandomAccessStream,
        },
    },
};

use crate::system;

pub const COVER_SIZE: u32 = 112;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// The moment the song would have started had it played without a pause.
    pub started: i64,
    /// The cover in `0xAARRGGBB`, `COVER_SIZE` pixels wide and high.
    pub cover: Option<Arc<[u32]>>,
}

impl Track {
    /// Players report their position with a little jitter.
    fn looks_like(&self, other: &Self) -> bool {
        let near = !self.playing || (self.started - other.started).abs() < 400;
        near && (&self.title, &self.artist, self.playing, &self.cover)
            == (&other.title, &other.artist, other.playing, &other.cover)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Previous,
    PlayPause,
    Next,
}

enum Request {
    Refresh,
    /// Another song, or its cover arrived.
    Song,
    Do(Command),
    /// Whether to report jumps within a song, which only lyrics need.
    Positions(bool),
}

pub struct Media {
    requests: Sender<Request>,
    updates: Receiver<Option<Track>>,
}

impl Media {
    /// `notify` is called on another thread each time `latest` has something new.
    pub fn start(notify: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = channel();
        let (outbox, updates) = channel();
        let events = requests.clone();
        std::thread::spawn(move || {
            // Without media controls (some Windows N editions) the tool just shows nothing playing.
            let _ = run(&inbox, &events, |track| {
                let _ = outbox.send(track);
                notify();
            });
        });
        Self { requests, updates }
    }

    pub fn latest(&self) -> Option<Option<Track>> {
        self.updates.try_iter().last()
    }

    pub fn send(&self, command: Command) {
        let _ = self.requests.send(Request::Do(command));
    }

    pub fn report_positions(&self, on: bool) {
        let _ = self.requests.send(Request::Positions(on));
    }
}

fn run(inbox: &Receiver<Request>, events: &Sender<Request>, publish: impl Fn(Option<Track>)) -> Result<()> {
    let manager = Manager::RequestAsync()?.get()?;
    let changed = events.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = changed.send(Request::Refresh);
        Ok(())
    }))?;
    let _ = events.send(Request::Refresh);

    let mut watched: Option<Watched> = None;
    let mut shown: Option<Track> = None;
    let mut positions = false;
    let mut cover = None;
    while let Ok(request) = inbox.recv() {
        // A player can close at any moment, so a failed call only means there is nothing to show.
        let session = manager.GetCurrentSession().ok();
        if let Request::Do(command) = request {
            if let Some(session) = &session {
                let _ = press(session, command);
            }
            continue;
        }
        if let Request::Positions(on) = request {
            (positions, watched) = (on, None);
        }
        if watched.as_ref().map(|w| &w.session) != session.as_ref() {
            watched = session.as_ref().and_then(|s| Watched::new(s, events, positions).ok());
            cover = session.as_ref().and_then(|s| read_cover(s).ok());
        } else if let (Request::Song, Some(session)) = (request, &session) {
            cover = read_cover(session).ok();
        }
        let track = session.and_then(|s| read(&s).ok()).filter(|t| !t.title.is_empty());
        let track = track.map(|track| Track { cover: cover.clone(), ..track });
        let same = match (&track, &shown) {
            (Some(track), Some(shown)) => track.looks_like(shown),
            (None, None) => true,
            _ => false,
        };
        if !same {
            shown = track.clone();
            publish(track);
        }
    }
    Ok(())
}

fn read(session: &Session) -> Result<Track> {
    let media = session.TryGetMediaPropertiesAsync()?.get()?;
    let playing = session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing;
    // Counted in units of 100 nanoseconds. The position is as old as the last update.
    let timeline = session.GetTimelineProperties()?;
    let age = if playing { system::file_time() - timeline.LastUpdatedTime()?.UniversalTime } else { 0 };
    let position = (timeline.Position()?.Duration + age.max(0)) / 10_000;
    Ok(Track {
        title: media.Title()?.to_string(),
        artist: media.Artist()?.to_string(),
        playing,
        started: system::now() as i64 - position,
        cover: None,
    })
}

/// Cut to a square and made small right away, as covers can be large.
fn read_cover(session: &Session) -> Result<Arc<[u32]>> {
    let picture = session.TryGetMediaPropertiesAsync()?.get()?.Thumbnail()?.OpenReadAsync()?.get()?;
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&picture)?;
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let side = width.min(height);
        let square = factory.CreateBitmapClipper()?;
        let (x, y) = ((width - side) / 2, (height - side) / 2);
        square.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: side as i32, Height: side as i32 })?;
        let small = factory.CreateBitmapScaler()?;
        small.Initialize(&square, COVER_SIZE, COVER_SIZE, WICBitmapInterpolationModeFant)?;
        let small = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &small)?;
        let mut bytes = vec![0; (COVER_SIZE * COVER_SIZE * 4) as usize];
        small.CopyPixels(std::ptr::null(), COVER_SIZE * 4, &mut bytes)?;
        Ok(bytes.as_chunks::<4>().0.iter().map(|bytes| u32::from_le_bytes(*bytes)).collect())
    }
}

fn press(session: &Session, command: Command) -> Result<bool> {
    match command {
        Command::Previous => session.TrySkipPreviousAsync(),
        Command::PlayPause => session.TryTogglePlayPauseAsync(),
        Command::Next => session.TrySkipNextAsync(),
    }?
    .get()
}

/// Reports changes in one session until dropped.
struct Watched {
    session: Session,
    media: i64,
    playback: i64,
    timeline: Option<i64>,
}

impl Watched {
    fn new(session: &Session, events: &Sender<Request>, positions: bool) -> Result<Self> {
        let (media, playback, timeline) = (events.clone(), events.clone(), events.clone());
        Ok(Self {
            session: session.clone(),
            media: session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = media.send(Request::Song);
                Ok(())
            }))?,
            playback: session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = playback.send(Request::Refresh);
                Ok(())
            }))?,
            timeline: positions
                .then(|| {
                    session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = timeline.send(Request::Refresh);
                        Ok(())
                    }))
                })
                .transpose()?,
        })
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback);
        if let Some(timeline) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(timeline);
        }
    }
}
