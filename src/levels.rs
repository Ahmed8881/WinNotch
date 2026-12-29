//! Volume of the default speakers and brightness of the built-in screen.

use windows::{
    core::w,
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            Com::{CoCreateInstance, CLSCTX_ALL},
            IO::DeviceIoControl,
        },
    },
};

/// From 0 to 1, and whether it is muted. `None` without speakers.
pub fn volume() -> Option<(f32, bool)> {
    let speakers = speakers()?;
    unsafe { Some((speakers.GetMasterVolumeLevelScalar().ok()?, speakers.GetMute().ok()?.as_bool())) }
}

pub fn set_volume(level: f32, muted: bool) {
    if let Some(speakers) = speakers() {
        unsafe {
            let _ = speakers.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
            let _ = speakers.SetMute(muted, std::ptr::null());
        }
    }
}

fn speakers() -> Option<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()
    }
}

// From ntddvdeo.h. The bytes are: which of the two counts (1 mains, 2 battery, 3 both), and the two levels.
const QUERY_BRIGHTNESS: u32 = 0x0023_0498;
const SET_BRIGHTNESS: u32 = 0x0023_049C;

/// From 0 to 1. `None` when the screen has no backlight Windows can set, like most desktop monitors.
pub fn brightness() -> Option<f32> {
    let mut answer = [0u8; 3];
    let length = screen(QUERY_BRIGHTNESS, None, Some(&mut answer))?;
    let level = if answer[0] == 1 { answer[1] } else { answer[2] };
    (length == 3).then_some(f32::from(level) / 100.0)
}

/// Never goes fully dark.
pub fn set_brightness(level: f32) {
    let percent = (level.clamp(0.01, 1.0) * 100.0).round() as u8;
    screen(SET_BRIGHTNESS, Some(&[3, percent, percent]), None);
}

fn screen(code: u32, input: Option<&[u8; 3]>, output: Option<&mut [u8; 3]>) -> Option<u32> {
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let none = FILE_FLAGS_AND_ATTRIBUTES(0);
        let device = CreateFileW(w!("\\\\.\\LCD"), 0, share, None, OPEN_EXISTING, none, None).ok()?;
        let mut length = 0;
        let result = DeviceIoControl(
            device,
            code,
            input.map(|bytes| bytes.as_ptr().cast()),
            input.map_or(0, |_| 3),
            output.map(|bytes| bytes.as_mut_ptr().cast()),
            3,
            Some(&mut length),
            None,
        );
        let _ = CloseHandle(device);
        result.ok().map(|()| length)
    }
}
