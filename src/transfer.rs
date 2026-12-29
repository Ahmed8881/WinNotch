//! Sends files to and from a phone on the same network, through a page the phone opens.
//!
//! The address holds a random key, so only someone who can see the notch can use it.

use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        mpsc::Sender,
        Arc,
    },
    thread,
    time::Duration,
};

use qrcodegen::{QrCode, QrCodeEcc};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

use crate::{
    net::escape,
    panel::{button, label, Action, Item, Look},
    system,
};

/// Switches itself off after this long without use.
pub const IDLE: u64 = 10 * 60_000;
const MOST_AT_ONCE: usize = 8;
const LONGEST_HEAD: u64 = 16 * 1024;

type Notify = Arc<dyn Fn() + Send + Sync>;

struct Server {
    key: String,
    /// What the phone may fetch.
    files: Vec<PathBuf>,
    /// Where files from the phone go.
    folder: PathBuf,
    received: Sender<PathBuf>,
    notify: Notify,
    stopped: AtomicBool,
    used: AtomicU64,
    busy: AtomicUsize,
}

pub struct Transfer {
    server: Arc<Server>,
    address: SocketAddr,
    /// The address as a square of cells, 1 for dark.
    pub code: String,
}

impl Transfer {
    pub fn start(
        files: Vec<PathBuf>,
        folder: PathBuf,
        received: Sender<PathBuf>,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        // Connecting a datagram socket sends nothing. It only shows which address would be used.
        let probe = UdpSocket::bind("0.0.0.0:0")?;
        probe.connect("192.0.2.1:9")?;
        Self::listen(SocketAddr::new(probe.local_addr()?.ip(), 0), files, folder, received, Arc::new(notify))
    }

    fn listen(
        at: SocketAddr,
        files: Vec<PathBuf>,
        folder: PathBuf,
        received: Sender<PathBuf>,
        notify: Notify,
    ) -> io::Result<Self> {
        let mut random = [0u8; 16];
        unsafe { BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
        let key: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let listener = TcpListener::bind(at)?;
        let address = listener.local_addr()?;
        let code = QrCode::encode_text(&format!("http://{address}/{key}/"), QrCodeEcc::Low)
            .map_err(|error| io::Error::other(error.to_string()))?;
        let cells = (0..code.size()).flat_map(|y| (0..code.size()).map(move |x| (x, y)));
        let code = cells.map(|(x, y)| if code.get_module(x, y) { '1' } else { '0' }).collect();
        let server = Arc::new(Server {
            key,
            files,
            folder,
            received,
            notify,
            stopped: AtomicBool::new(false),
            used: AtomicU64::new(system::now()),
            busy: AtomicUsize::new(0),
        });
        let accepting = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                if accepting.stopped.load(Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                if accepting.busy.fetch_add(1, Relaxed) >= MOST_AT_ONCE {
                    accepting.busy.fetch_sub(1, Relaxed);
                    continue;
                }
                let server = accepting.clone();
                thread::spawn(move || {
                    // A phone that goes away mid-way is nothing to report.
                    let _ = server.answer(stream);
                    server.busy.fetch_sub(1, Relaxed);
                });
            }
        });
        Ok(Self { server, address, code })
    }

    pub fn idle_at(&self) -> u64 {
        self.server.used.load(Relaxed) + IDLE
    }
}

pub fn items(running: Option<&Transfer>) -> Vec<Item> {
    let plain = |area, look, text: &str| Item { area, look, text: text.into(), action: None };
    let Some(transfer) = running else {
        return vec![
            label(80.0, 28.0, Look::Body, "Send files between this PC and your phone"),
            label(108.0, 24.0, Look::Small, "Both must be on the same network. Only use one you trust."),
            label(130.0, 24.0, Look::Small, "Windows may ask to let WinNotch through the firewall."),
            button((170.0, 168.0, 270.0, 200.0), Look::Button, "Start", Action::Transfer),
        ];
    };
    let mut items = vec![plain((16.0, 48.0, 196.0, 228.0), Look::Code, &transfer.code)];
    let lines = ["Point your phone's camera here", "Phone files go to Downloads", "Shelf files can be fetched"];
    for (row, line) in lines.into_iter().enumerate() {
        let top = 56.0 + row as f32 * 32.0;
        items.push(plain((208.0, top, 430.0, top + 28.0), Look::Name, line));
    }
    items.push(button((216.0, 196.0, 316.0, 226.0), Look::Button, "Stop", Action::Transfer));
    items
}

impl Drop for Transfer {
    fn drop(&mut self) {
        self.server.stopped.store(true, Relaxed);
        // Lets the listener notice.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
    }
}

impl Server {
    fn answer(&self, stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut head = Vec::new();
        let mut limited = (&mut reader).take(LONGEST_HEAD);
        while !head.ends_with(b"\r\n\r\n") {
            if limited.read_until(b'\n', &mut head)? == 0 {
                return Ok(());
            }
        }
        let head = String::from_utf8_lossy(&head);
        let mut lines = head.lines();
        let mut request = lines.next().unwrap_or_default().split(' ');
        let (method, path) = (request.next().unwrap_or_default(), request.next().unwrap_or_default());
        let length = lines
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse::<u64>().ok());

        let allowed = path.strip_prefix('/').and_then(|path| path.split_once('/')).filter(|(key, _)| *key == self.key);
        let Some((_, path)) = allowed else { return reply(stream, "404 Not Found", "text/plain", b"Not found") };
        self.used.store(system::now(), Relaxed);
        match (method, path.split_once('/')) {
            ("GET", None) if path.is_empty() => {
                reply(stream, "200 OK", "text/html; charset=utf-8", self.page().as_bytes())
            }
            ("GET", Some(("get", index))) => {
                let path = index.parse().ok().and_then(|index: usize| self.files.get(index));
                match path.and_then(|path| Some((path, File::open(path).ok()?))) {
                    Some((path, file)) => self.send(stream, path, file),
                    None => reply(stream, "404 Not Found", "text/plain", b"This file is no longer there"),
                }
            }
            ("PUT", Some(("put", name))) => {
                let Some(length) = length else { return reply(stream, "411 Length Required", "text/plain", b"") };
                match self.receive(&mut reader, name, length) {
                    Ok(path) => {
                        if self.received.send(path).is_ok() {
                            (self.notify)();
                        }
                        reply(stream, "200 OK", "text/plain", b"Received")
                    }
                    Err(_) => reply(stream, "500 Internal Server Error", "text/plain", b"Could not save"),
                }
            }
            _ => reply(stream, "404 Not Found", "text/plain", b"Not found"),
        }
    }

    fn send(&self, mut stream: TcpStream, path: &Path, mut file: File) -> io::Result<()> {
        let name = escape(&path.file_name().unwrap_or_default().to_string_lossy());
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\
             Content-Disposition: attachment; filename*=UTF-8''{name}\r\nX-Content-Type-Options: nosniff\r\n\
             Connection: close\r\n\r\n",
            file.metadata()?.len()
        )?;
        io::copy(&mut file, &mut Counted { inner: stream, used: &self.used })?;
        Ok(())
    }

    fn receive(&self, body: &mut impl Read, name: &str, length: u64) -> io::Result<PathBuf> {
        fs::create_dir_all(&self.folder)?;
        let (path, file) = create_new(&self.folder, &safe_name(name))?;
        let copied = io::copy(&mut body.take(length), &mut Counted { inner: file, used: &self.used });
        if copied.is_ok_and(|copied| copied == length) {
            return Ok(path);
        }
        // Half a file helps nobody.
        let _ = fs::remove_file(&path);
        Err(io::ErrorKind::UnexpectedEof.into())
    }

    fn page(&self) -> String {
        let files: String = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, path)| path.is_file())
            .map(|(index, path)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                format!("<a href=\"get/{index}\">{}</a>", html(&name))
            })
            .collect();
        include_str!("transfer.html").replace("{files}", &files)
    }
}

/// Keeps the server from going idle during a long transfer.
struct Counted<'a, W> {
    inner: W,
    used: &'a AtomicU64,
}

impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.used.store(system::now(), Relaxed);
        self.inner.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn reply(mut stream: TcpStream, status: &str, kind: &str, body: &[u8]) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Turns the name a phone sent into one that can only be a plain file in our folder.
fn safe_name(escaped: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = escaped.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let hex = after.get(..2).and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match hex.filter(|_| first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    let name = String::from_utf8_lossy(&bytes);
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).collect();
    let (stem, extension) = name.rsplit_once('.').unwrap_or((&name, ""));
    let stem: String = stem.chars().take(100).collect();
    let extension: String = extension.chars().take(20).collect();
    let name = if extension.is_empty() { stem } else { format!("{stem}.{extension}") };
    let name = name.trim_matches([' ', '.']);
    // Windows opens a device for these, whatever follows the dot.
    let device = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = device.len() == 4 && (device.starts_with("COM") || device.starts_with("LPT"));
    if name.is_empty() {
        "file".into()
    } else if numbered || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        format!("_{name}")
    } else {
        name.into()
    }
}

/// Never replaces a file: a taken name gets a number.
pub fn create_new(folder: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    for number in 1..10_000 {
        let name = if number == 1 { name.to_owned() } else { format!("{stem} ({number}){extension}") };
        let path = folder.join(name);
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn names_cannot_leave_the_folder() {
        for (sent, saved) in [
            ("photo%201.jpg", "photo 1.jpg"),
            ("..%2F..%5Cevil.exe", "evil.exe"),
            ("C%3A%5Ca.txt", "a.txt"),
            ("x.txt%3Ahidden", "x.txthidden"),
            ("%2E%2E", "file"),
            ("", "file"),
            ("con.txt", "_con.txt"),
            ("LPT1", "_LPT1"),
            ("100%", "100%"),
            ("%C3%A9.png", "é.png"),
        ] {
            assert_eq!(safe_name(sent), saved, "{sent}");
        }
        assert!(safe_name(&"a".repeat(5000)).len() <= 100);
    }

    fn ask(address: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn serves_and_receives_only_with_the_key() {
        let folder = std::env::temp_dir().join(format!("winnotch-transfer-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let shared = folder.join("a<b.txt".replace('<', "&"));
        fs::write(&shared, "hello").unwrap();
        let (sender, received) = channel();
        let inbox = folder.join("in");
        let local = "127.0.0.1:0".parse().unwrap();
        let transfer = Transfer::listen(local, vec![shared], inbox.clone(), sender, Arc::new(|| {})).unwrap();
        let (at, key) = (transfer.address, transfer.server.key.clone());

        assert!(ask(at, "GET / HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(ask(at, "GET /wrong/get/0 HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(ask(at, &format!("GET /{key}/ HTTP/1.1\r\n\r\n")).contains("a&amp;b.txt"));
        assert!(ask(at, &format!("GET /{key}/get/0 HTTP/1.1\r\n\r\n")).ends_with("\r\n\r\nhello"));
        assert!(ask(at, &format!("GET /{key}/get/9 HTTP/1.1\r\n\r\n")).starts_with("HTTP/1.1 404"));

        for _ in 0..2 {
            let put = format!("PUT /{key}/put/n.txt HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc");
            assert!(ask(at, &put).starts_with("HTTP/1.1 200"));
        }
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [inbox.join("n.txt"), inbox.join("n (2).txt")]);
        // Cut short, so nothing is kept.
        let put = format!("PUT /{key}/put/half.txt HTTP/1.1\r\nContent-Length: 99\r\n\r\nabc");
        assert!(ask(at, &put).starts_with("HTTP/1.1 500"));
        assert!(!inbox.join("half.txt").exists());

        drop(transfer);
        thread::sleep(Duration::from_millis(100));
        assert!(TcpStream::connect_timeout(&at, Duration::from_millis(300)).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
