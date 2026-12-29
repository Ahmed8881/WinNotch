//! Puts WinNotch on this PC for the current user, and takes it off again. Needs no administrator.

use std::{io, os::windows::process::CommandExt, path::PathBuf, process::Command};

use windows::{
    core::{w, Interface, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, LPARAM, WPARAM},
        System::{Com::*, Registry::*, Threading::*},
        UI::{
            Shell::{IShellLinkW, ShellLink},
            WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
        },
    },
};

use crate::autostart;

/// Where Windows lists what can be uninstalled.
const LISTED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WinNotch");

fn folder(variable: &str, rest: &str) -> io::Result<PathBuf> {
    Ok(PathBuf::from(std::env::var_os(variable).ok_or(io::ErrorKind::NotFound)?).join(rest))
}

fn program() -> io::Result<PathBuf> {
    folder("LOCALAPPDATA", r"Programs\WinNotch\winnotch.exe")
}

fn shortcut() -> io::Result<PathBuf> {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\WinNotch.lnk")
}

pub fn install() -> Result<()> {
    let (from, program) = (std::env::current_exe()?, program()?);
    close_running();
    if from != program {
        std::fs::create_dir_all(program.parent().unwrap_or(&program))?;
        std::fs::copy(&from, &program)?;
    }
    let path = HSTRING::from(program.as_path());
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&path)?;
        link.SetDescription(w!("A notch for Windows"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut()?.as_path()), true)?;
    }
    let size = std::fs::metadata(&program)?.len() as u32 / 1024;
    let program = program.display();
    for (name, value) in [
        (w!("DisplayName"), "WinNotch".into()),
        (w!("DisplayVersion"), env!("CARGO_PKG_VERSION").into()),
        (w!("DisplayIcon"), program.to_string()),
        (w!("UninstallString"), format!("\"{program}\" --uninstall")),
    ] {
        let value = HSTRING::from(value);
        let bytes = (value.len() as u32 + 1) * 2;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, LISTED, name, REG_SZ.0, Some(value.as_ptr().cast()), bytes).ok()? };
    }
    for (name, value) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size)] {
        let value: *const u32 = &value;
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, LISTED, name, REG_DWORD.0, Some(value.cast()), 4).ok()? };
    }
    Command::new(path.to_os_string()).spawn()?;
    Ok(())
}

/// Leaves the user's notes and settings where they are.
pub fn uninstall() -> Result<()> {
    const NO_WINDOW: u32 = 0x0800_0000;
    close_running();
    if autostart::is_on() {
        autostart::set(false)?;
    }
    match std::fs::remove_file(shortcut()?) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, LISTED).ok()? };
    let program = program()?;
    if program.exists() {
        // A running program cannot delete itself. `rmdir` only removes the folder when it is empty.
        // The path goes through the environment, so nothing in it can be read as a command.
        Command::new("cmd")
            .raw_arg(
                "/d /v:on /c \"ping -n 3 127.0.0.1 >nul & del \"!WINNOTCH!\\winnotch.exe\" & rmdir \"!WINNOTCH!\"\"",
            )
            .env("WINNOTCH", program.parent().unwrap_or(&program))
            .current_dir(std::env::temp_dir())
            .creation_flags(NO_WINDOW)
            .spawn()?;
    }
    Ok(())
}

/// Asks a running WinNotch to save and close, and waits for it.
fn close_running() {
    unsafe {
        let Ok(window) = FindWindowW(w!("WinNotch"), None) else { return };
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, id);
        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        if let Ok(process) = process {
            WaitForSingleObject(process, 5000);
            let _ = CloseHandle(process);
        }
    }
}
