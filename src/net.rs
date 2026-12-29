//! Downloads small documents over HTTPS, each on a thread of its own.

use std::{
    ffi::c_void,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    thread,
};

use windows::{
    core::{w, Error, Result, HSTRING, PCWSTR},
    Win32::{Foundation::E_INVALIDARG, Networking::WinHttp::*},
};

use crate::business::{Range, Service};

const LIMIT: usize = 4 << 20;

/// What a download is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Topic {
    Cities,
    Weather,
    Rates,
    /// For the song with this title and artist.
    Lyrics(String, String),
    Business(Service, Range),
}

pub struct Reply {
    pub topic: Topic,
    /// `None` when it failed.
    pub text: Option<String>,
}

pub struct Net {
    sender: Sender<Reply>,
    pub replies: Receiver<Reply>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl Net {
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        let (sender, replies) = channel();
        Self { sender, replies, notify: Arc::new(notify) }
    }

    /// `key` is sent as proof of who is asking.
    pub fn get(&self, topic: Topic, url: String, key: Option<String>) {
        let (sender, notify) = (self.sender.clone(), self.notify.clone());
        thread::spawn(move || {
            let text = download(&url, key.as_deref()).ok();
            if sender.send(Reply { topic, text }).is_ok() {
                notify();
            }
        });
    }
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() {
            Err(Error::from_win32())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn download(url: &str, key: Option<&str>) -> Result<String> {
    let bad = || Error::from(E_INVALIDARG);
    let (host, path) = url.strip_prefix("https://").and_then(|rest| rest.split_once('/')).ok_or_else(bad)?;
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("WinNotch"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 15_000)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &HSTRING::from(format!("/{path}")),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // The answer comes from the service that was named, or not at all.
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never))?;
        let headers = key.map(|key| format!("Authorization: Bearer {key}").encode_utf16().collect::<Vec<u16>>());
        WinHttpSendRequest(request.0, headers.as_deref(), None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
        if status != 200 {
            return Err(bad());
        }
        let mut body = Vec::new();
        let mut part = [0u8; 8192];
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)?;
            if read == 0 {
                return String::from_utf8(body).map_err(|_| bad());
            }
            body.extend_from_slice(&part[..read as usize]);
            if body.len() > LIMIT {
                return Err(bad());
            }
        }
    }
}

/// Makes text safe inside a web address.
pub fn escape(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_everything_but_letters_and_digits() {
        assert_eq!(escape("a&b é"), "a%26b%20%C3%A9");
    }

    #[test]
    fn only_https_is_downloaded() {
        assert!(download("http://example.com/", None).is_err() && download("file:///c:/x", None).is_err());
    }
}
