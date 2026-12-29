//! What is playing, from the media controls Windows already keeps for every player.
//!
//! Runs on its own thread, asleep until Windows reports a change or the user presses a button.

use std::sync::mpsc::{channel, Receiver, Sender};

use windows::{
    core::Result,
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Previous,
    PlayPause,
    Next,
}

enum Request {
    Refresh,
    Do(Command),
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
    let mut shown = None;
    while let Ok(request) = inbox.recv() {
        // A player can close at any moment, so a failed call only means there is nothing to show.
        let session = manager.GetCurrentSession().ok();
        if let Request::Do(command) = request {
            if let Some(session) = &session {
                let _ = press(session, command);
            }
            continue;
        }
        if watched.as_ref().map(|w| &w.session) != session.as_ref() {
            watched = session.as_ref().and_then(|s| Watched::new(s, events).ok());
        }
        let track = session.and_then(|s| read(&s).ok()).filter(|t| !t.title.is_empty());
        if track != shown {
            shown = track.clone();
            publish(track);
        }
    }
    Ok(())
}

fn read(session: &Session) -> Result<Track> {
    let media = session.TryGetMediaPropertiesAsync()?.get()?;
    Ok(Track {
        title: media.Title()?.to_string(),
        artist: media.Artist()?.to_string(),
        playing: session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
    })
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
}

impl Watched {
    fn new(session: &Session, events: &Sender<Request>) -> Result<Self> {
        let (media, playback) = (events.clone(), events.clone());
        Ok(Self {
            session: session.clone(),
            media: session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = media.send(Request::Refresh);
                Ok(())
            }))?,
            playback: session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = playback.send(Request::Refresh);
                Ok(())
            }))?,
        })
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback);
    }
}
