//! Turns pictures into other formats with the codecs Windows has.

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

use windows::{
    core::{w, Interface, Result, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::GENERIC_READ,
        Graphics::Imaging::*,
        System::{
            Com::{StructuredStorage::*, *},
            Variant::VT_UI2,
        },
    },
};

use crate::{
    panel::{button, label, row_area, Action, Item, Look},
    settings::Choice,
    transfer::create_new,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Jpg,
    Png,
    Pdf,
    Ico,
}

impl Choice for Format {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self::Jpg, "jpg", "JPG"), (Self::Png, "png", "PNG"), (Self::Pdf, "pdf", "PDF"), (Self::Ico, "ico", "ICO")];
}

/// The longest side in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Longest(Option<u32>);

impl Choice for Longest {
    const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self(None), "full", "Full size"),
        (Self(Some(2560)), "2560", "2560 px"),
        (Self(Some(1920)), "1920", "1920 px"),
        (Self(Some(1280)), "1280", "1280 px"),
        (Self(Some(640)), "640", "640 px"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality(u8);

impl Choice for Quality {
    const ALL: &'static [(Self, &'static str, &'static str)] =
        &[(Self(90), "90", "High quality"), (Self(75), "75", "Medium quality"), (Self(50), "50", "Small file")];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub format: Format,
    pub longest: Longest,
    pub quality: Quality,
}

impl Default for Options {
    fn default() -> Self {
        Self { format: Format::Jpg, longest: Longest(None), quality: Quality(90) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Take the next picture from the shelf.
    Next,
    Format,
    Longest,
    Quality,
    Start,
}

#[derive(Default)]
pub struct Converter {
    pub picture: Option<PathBuf>,
    options: Options,
    busy: bool,
    note: String,
}

pub fn is_picture(path: &Path) -> bool {
    const KNOWN: [&str; 11] = ["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp", "heic", "ico", "avif"];
    path.extension().is_some_and(|extension| KNOWN.contains(&extension.to_string_lossy().to_lowercase().as_str()))
}

impl Converter {
    /// Returns the work to do, if it is time to start.
    pub fn act(&mut self, act: Act, shelf: &[&Path]) -> Option<(PathBuf, Options)> {
        self.note.clear();
        match act {
            Act::Next => {
                let at = shelf.iter().position(|path| self.picture.as_deref() == Some(*path)).map_or(0, |at| at + 1);
                self.picture = shelf.get(at).or(shelf.first()).map(|path| path.to_path_buf());
            }
            Act::Format => self.options.format = self.options.format.next(),
            Act::Longest => self.options.longest = self.options.longest.next(),
            Act::Quality => self.options.quality = self.options.quality.next(),
            Act::Start if !self.busy => {
                let picture = self.picture.clone()?;
                self.busy = true;
                self.note = "Converting".into();
                return Some((picture, self.options));
            }
            Act::Start => {}
        }
        None
    }

    pub fn finished(&mut self, made: &io::Result<PathBuf>) {
        self.busy = false;
        self.note = match made {
            Ok(path) => format!("Made {}", path.file_name().unwrap_or_default().to_string_lossy()),
            Err(_) => "This picture could not be converted".into(),
        };
    }

    pub fn items(&self) -> Vec<Item> {
        let name = self.picture.as_deref().and_then(Path::file_name).map(|name| name.to_string_lossy());
        let text = name.unwrap_or("Drop a picture here, or click to take one from the shelf".into());
        let options = self.options;
        let mut items = vec![button(row_area(0), Look::Row, &text, Action::Convert(Act::Next))];
        let choices = [
            (options.format.label(), Act::Format),
            (options.longest.label(), Act::Longest),
            (options.quality.label(), Act::Quality),
        ];
        for (index, (text, act)) in choices.into_iter().enumerate() {
            let left = 16.0 + index as f32 * 138.0;
            items.push(button((left, 88.0, left + 132.0, 122.0), Look::Button, text, Action::Convert(act)));
        }
        items.push(button((154.0, 136.0, 286.0, 170.0), Look::Button, "Convert", Action::Convert(Act::Start)));
        items.push(label(182.0, 28.0, Look::Muted, &self.note));
        items
    }
}

struct Picture {
    width: u32,
    height: u32,
    /// Blue, green, red, alpha.
    pixels: Vec<u8>,
}

/// Writes the result beside the original, and returns where. Runs on its own thread.
pub fn convert(source: &Path, options: Options) -> io::Result<PathBuf> {
    let bytes = unsafe {
        // Fails harmlessly when this thread has been set up before.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        encode(source, options)?
    };
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    let folder = source.parent().unwrap_or(Path::new("."));
    let (path, mut file) = create_new(folder, &format!("{stem}.{}", options.format.saved()))?;
    if let Err(error) = file.write_all(&bytes) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

unsafe fn encode(source: &Path, options: Options) -> Result<Vec<u8>> {
    let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    // An icon cannot be larger.
    let longest = if options.format == Format::Ico { Some(256) } else { options.longest.0 };
    let mut picture = read(&factory, source, longest)?;
    let quality = f32::from(options.quality.0) / 100.0;
    Ok(match options.format {
        Format::Png => write(&factory, &picture, &GUID_ContainerFormatPng, None)?,
        Format::Ico => ico(&picture, &write(&factory, &picture, &GUID_ContainerFormatPng, None)?),
        Format::Jpg | Format::Pdf => {
            on_white(&mut picture.pixels);
            let jpg = write(&factory, &picture, &GUID_ContainerFormatJpeg, Some(quality))?;
            if options.format == Format::Jpg {
                jpg
            } else {
                pdf(&picture, &jpg)
            }
        }
    })
}

unsafe fn read(factory: &IWICImagingFactory, path: &Path, longest: Option<u32>) -> Result<Picture> {
    let decoder =
        factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
    let frame = decoder.GetFrame(0)?;
    let turn = factory.CreateBitmapFlipRotator()?;
    turn.Initialize(&frame, turned(&frame))?;

    let (mut width, mut height) = (0, 0);
    turn.GetSize(&mut width, &mut height)?;
    let (new_width, new_height) = fit(width, height, longest);
    let scaler = factory.CreateBitmapScaler()?;
    // The rotator reads line by line, which is very slow unless it is copied first.
    let upright = factory.CreateBitmapFromSource(&turn, WICBitmapCacheOnLoad)?;
    scaler.Initialize(&upright, new_width, new_height, WICBitmapInterpolationModeFant)?;
    let converter = factory.CreateFormatConverter()?;
    converter.Initialize(
        &scaler,
        &GUID_WICPixelFormat32bppBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeCustom,
    )?;
    let mut pixels = vec![0; new_width as usize * new_height as usize * 4];
    converter.CopyPixels(std::ptr::null(), new_width * 4, &mut pixels)?;
    Ok(Picture { width: new_width, height: new_height, pixels })
}

/// Cameras store pictures sideways with a note saying how to turn them.
unsafe fn turned(frame: &IWICBitmapFrameDecode) -> WICBitmapTransformOptions {
    let Ok(notes) = frame.GetMetadataQueryReader() else { return WICBitmapTransformRotate0 };
    let read = |name: PCWSTR| {
        let mut value = PROPVARIANT::default();
        notes.GetMetadataByName(name, &mut value).ok()?;
        (value.vt() == VT_UI2).then(|| u16::try_from(&value).ok()).flatten()
    };
    match read(w!("/app1/ifd/{ushort=274}")).or_else(|| read(w!("/ifd/{ushort=274}"))) {
        Some(2) => WICBitmapTransformFlipHorizontal,
        Some(3) => WICBitmapTransformRotate180,
        Some(4) => WICBitmapTransformFlipVertical,
        Some(6) => WICBitmapTransformRotate90,
        Some(8) => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}

unsafe fn write(
    factory: &IWICImagingFactory,
    picture: &Picture,
    container: &GUID,
    quality: Option<f32>,
) -> Result<Vec<u8>> {
    let stream = CreateStreamOnHGlobal(Default::default(), true)?;
    let encoder = factory.CreateEncoder(container, std::ptr::null())?;
    encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
    let (mut frame, mut settings) = (None, None);
    encoder.CreateNewFrame(&mut frame, &mut settings)?;
    let frame = frame.ok_or_else(windows::core::Error::empty)?;
    if let (Some(quality), Some(settings)) = (quality, &settings) {
        let mut name: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
        let option = PROPBAG2 { pstrName: windows::core::PWSTR(name.as_mut_ptr()), ..Default::default() };
        settings.Write(1, &option, &quality.into())?;
    }
    frame.Initialize(settings.as_ref())?;
    frame.SetSize(picture.width, picture.height)?;
    let bitmap = factory.CreateBitmapFromMemory(
        picture.width,
        picture.height,
        &GUID_WICPixelFormat32bppBGRA,
        picture.width * 4,
        &picture.pixels,
    )?;
    // Converts to what the format can hold.
    frame.WriteSource(&bitmap.cast::<IWICBitmapSource>()?, std::ptr::null())?;
    frame.Commit()?;
    encoder.Commit()?;

    let mut size = 0;
    stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
    stream.Seek(0, STREAM_SEEK_SET, None)?;
    let mut bytes = vec![0; size as usize];
    let mut done = 0;
    while done < bytes.len() {
        let mut read = 0;
        let part = &mut bytes[done..];
        stream.Read(part.as_mut_ptr().cast(), part.len().min(1 << 30) as u32, Some(&mut read)).ok()?;
        if read == 0 {
            return Err(windows::core::Error::empty());
        }
        done += read as usize;
    }
    Ok(bytes)
}

fn fit(width: u32, height: u32, longest: Option<u32>) -> (u32, u32) {
    let side = width.max(height);
    match longest {
        Some(longest) if side > longest => {
            let scaled = |length: u32| ((u64::from(length) * u64::from(longest) / u64::from(side)) as u32).max(1);
            (scaled(width), scaled(height))
        }
        _ => (width, height),
    }
}

/// These formats have no transparency.
fn on_white(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        }
        pixel[3] = 255;
    }
}

/// An icon file holding one PNG.
fn ico(picture: &Picture, png: &[u8]) -> Vec<u8> {
    // 256 is written as 0.
    let side = |length: u32| length as u8;
    let mut file = vec![0, 0, 1, 0, 1, 0, side(picture.width), side(picture.height), 0, 0, 1, 0, 32, 0];
    file.extend((png.len() as u32).to_le_bytes());
    file.extend(22u32.to_le_bytes());
    file.extend(png);
    file
}

/// One page the size of the picture, at 96 dots an inch.
fn pdf(picture: &Picture, jpg: &[u8]) -> Vec<u8> {
    let (width, height) = (f64::from(picture.width) * 0.75, f64::from(picture.height) * 0.75);
    let drawing = format!("q {width:.2} 0 0 {height:.2} 0 0 cm /P Do Q");
    let image = format!(
        "<</Type/XObject/Subtype/Image/Width {}/Height {}/ColorSpace/DeviceRGB/BitsPerComponent 8\
         /Filter/DCTDecode/Length {}>>",
        picture.width,
        picture.height,
        jpg.len()
    );
    let page = format!(
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {width:.2} {height:.2}]\
         /Resources<</XObject<</P 5 0 R>>>>/Contents 4 0 R>>"
    );
    let objects: [(&str, Option<&[u8]>); 5] = [
        ("<</Type/Catalog/Pages 2 0 R>>", None),
        ("<</Type/Pages/Kids[3 0 R]/Count 1>>", None),
        (&page, None),
        (&format!("<</Length {}>>", drawing.len()), Some(drawing.as_bytes())),
        (&image, Some(jpg)),
    ];
    let mut file = b"%PDF-1.4\n".to_vec();
    let mut places = String::new();
    for (index, (description, stream)) in objects.into_iter().enumerate() {
        places += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{} 0 obj\n{description}\n", index + 1).bytes());
        if let Some(stream) = stream {
            file.extend(b"stream\n");
            file.extend(stream);
            file.extend(b"\nendstream\n");
        }
        file.extend(b"endobj\n");
    }
    let table = file.len();
    file.extend(format!("xref\n0 6\n0000000000 65535 f \n{places}trailer\n<</Size 6/Root 1 0 R>>\n").bytes());
    file.extend(format!("startxref\n{table}\n%%EOF\n").bytes());
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_proportions_and_never_enlarges() {
        assert_eq!(fit(4000, 3000, Some(1000)), (1000, 750));
        assert_eq!(fit(100, 50, Some(1000)), (100, 50));
        assert_eq!(fit(9000, 1, Some(1000)), (1000, 1));
    }

    #[test]
    fn converts_to_every_format_without_replacing_anything() {
        let folder = std::env::temp_dir().join(format!("winnotch-convert-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Half transparent red.
        let picture = Picture { width: 600, height: 300, pixels: [0, 0, 255, 128].repeat(600 * 300) };
        let source = folder.join("p.png");
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            std::fs::write(&source, write(&factory, &picture, &GUID_ContainerFormatPng, None).unwrap()).unwrap();
            for (format, name, start) in [
                (Format::Jpg, "p.jpg", &b"\xFF\xD8"[..]),
                (Format::Png, "p (2).png", b"\x89PNG"),
                (Format::Pdf, "p.pdf", b"%PDF"),
                (Format::Ico, "p.ico", b"\0\0\x01\0\x01\0\0\x80"),
            ] {
                let made = convert(&source, Options { format, ..Options::default() }).unwrap();
                assert_eq!(made, folder.join(name));
                assert!(std::fs::read(&made).unwrap().starts_with(start), "{name}");
            }
            let small = Options { longest: Longest(Some(640)), ..Options::default() };
            let jpg = read(&factory, &convert(&source, small).unwrap(), Some(100)).unwrap();
            assert_eq!((jpg.width, jpg.height), (100, 50));
            // Red over white is pink.
            assert!(jpg.pixels[0].abs_diff(127) < 6 && jpg.pixels[2] > 248, "{:?}", &jpg.pixels[..4]);
        }
        assert!(convert(&folder.join("missing.png"), Options::default()).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
