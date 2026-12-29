//! Starts WinNotch when the user signs in, through the user's own Run key.

use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::System::Registry::*,
};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("WinNotch");

pub fn is_on() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

pub fn set(on: bool) -> Result<()> {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME).ok();
        }
        let command = HSTRING::from(format!("\"{}\"", std::env::current_exe()?.display()));
        let bytes = (command.len() as u32 + 1) * 2;
        RegSetKeyValueW(HKEY_CURRENT_USER, KEY, NAME, REG_SZ.0, Some(command.as_ptr().cast()), bytes).ok()
    }
}
