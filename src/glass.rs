//! Blurs what is behind the notch, for the glass theme.
//!
//! The notch is a layered window, which Windows cannot blur in its own shape. So this puts a second
//! window right behind it that shows nothing but the blurred backdrop. Needs Windows 11.

use windows::{
    core::{w, Interface, Result, BOOL},
    System::DispatcherQueue,
    Win32::{
        Foundation::*,
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH},
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{Composition::ICompositorDesktopInterop, *},
        },
        UI::WindowsAndMessaging::*,
    },
    UI::Composition::{Compositor, Desktop::DesktopWindowTarget, RectangleClip, SpriteVisual},
};
use windows_numerics::Vector2;

pub struct Glass {
    window: HWND,
    visual: SpriteVisual,
    clip: RectangleClip,
    /// Shows the visual for as long as it is kept.
    _target: DesktopWindowTarget,
}

impl Glass {
    pub fn new() -> Result<Self> {
        unsafe {
            if DispatcherQueue::GetForCurrentThread().is_err() {
                // One for the rest of the program: a thread cannot get a second one.
                std::mem::forget(CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                })?);
            }
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                lpszClassName: w!("WinNotchGlass"),
                ..Default::default()
            };
            // Fails the second time, when the class is already there.
            RegisterClassW(&class);
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )?;
            Self::fill(window).inspect_err(|_| {
                let _ = DestroyWindow(window);
            })
        }
    }

    unsafe fn fill(window: HWND) -> Result<Self> {
        let on = BOOL::from(true);
        DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), 4)?;
        let compositor = Compositor::new()?;
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, true)?;
        let visual = compositor.CreateSpriteVisual()?;
        visual.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        let clip = compositor.CreateRectangleClip()?;
        visual.SetClip(&clip)?;
        target.SetRoot(&visual)?;
        Ok(Self { window, visual, clip, _target: target })
    }

    /// Follows the notch: `area` in pixels on the screen, with the radius of its upper and lower corners.
    pub fn place(&self, notch: HWND, area: RECT, upper: f32, lower: f32) -> Result<()> {
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let (upper, lower) = (Vector2 { X: upper, Y: upper }, Vector2 { X: lower, Y: lower });
        self.visual.SetSize(Vector2 { X: width as f32, Y: height as f32 })?;
        self.clip.SetRight(width as f32)?;
        self.clip.SetBottom(height as f32)?;
        self.clip.SetTopLeftRadius(upper)?;
        self.clip.SetTopRightRadius(upper)?;
        self.clip.SetBottomLeftRadius(lower)?;
        self.clip.SetBottomRightRadius(lower)?;
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe { SetWindowPos(self.window, Some(notch), area.left, area.top, width, height, flags) }
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    DefWindowProcW(window, message, wparam, lparam)
}
