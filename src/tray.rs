//! The icon beside the clock. It is the way back when the notch is hidden.

use windows::{
    core::Result,
    Win32::{
        Foundation::HWND,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

use crate::{
    eyes::Pose,
    led::{self, Canvas},
    settings::{Accent, EyeStyle},
};

const SIZE: usize = 32;

pub fn add(window: HWND, message: u32) -> Result<()> {
    let mut data = data(window);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = message;
    data.hIcon = icon()?;
    for (to, from) in data.szTip.iter_mut().zip("WinNotch".encode_utf16()) {
        *to = from;
    }
    unsafe {
        let added = Shell_NotifyIconW(NIM_ADD, &data).ok();
        // Windows keeps its own copy.
        let _ = DestroyIcon(data.hIcon);
        added
    }
}

pub fn remove(window: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(window));
    }
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() }
}

pub fn icon() -> Result<HICON> {
    let mut pixels = [0xFF00_0000u32; SIZE * SIZE];
    let middle = SIZE as f32 / 2.0;
    let mut canvas = Canvas { pixels: &mut pixels, width: SIZE, back: led::BLACK };
    led::paint(&mut canvas, (middle, middle), 0.75, Pose::default(), 0.0, Accent::Cyan.rgb(), EyeStyle::Pill);
    let mask = [0u8; SIZE * SIZE / 8];
    unsafe { CreateIcon(None, SIZE as i32, SIZE as i32, 1, 32, mask.as_ptr(), pixels.as_ptr().cast()) }
}
