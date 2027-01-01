//! Acrylic, the frosted glass of Windows 11, behind uti's windows
//!
//! GTK draws see-through windows here but asks for no blur, so uti asks the
//! Desktop Window Manager. That fills the whole native window: glass.css
//! leaves out GTK's shadow around it, and the corners and the shadow are those
//! of Windows.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DEFAULT, DWMWCP_ROUND,
};
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::Controls::MARGINS;

use crate::sys::wide;

/// Windows 11 22H2, the first with `DWMWA_SYSTEMBACKDROP_TYPE`.
const BUILD: u32 = 22621;

/// Whether the windows of uti are see-through now, for popovers that open later.
static ON: AtomicBool = AtomicBool::new(false);
static WAS_ON: AtomicBool = AtomicBool::new(false);

/// Whether Windows has acrylic and "Transparency effects" are on in Settings.
pub fn supported() -> bool {
    build() >= BUILD && transparency()
}

fn build() -> u32 {
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let name = wide("CurrentBuildNumber");
    let mut data = [0u16; 16];
    let mut size = size_of_val(&data) as u32;
    // SAFETY: valid NUL-terminated strings; `data` takes at most `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return 0;
    }
    let digits = data.iter().take_while(|&&c| c != 0).copied().collect::<Vec<_>>();
    String::from_utf16_lossy(&digits).parse().unwrap_or(0)
}

fn transparency() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("EnableTransparency");
    let mut on = 0u32;
    let mut size = size_of_val(&on) as u32;
    // SAFETY: valid NUL-terminated strings; `on` takes the four bytes of a DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut on).cast(),
            &mut size,
        )
    };
    // On unless turned off.
    status != ERROR_SUCCESS || on != 0
}

/// Turns the glass on or off for the windows that [`apply`] gets from now on.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Gives `hwnd` acrylic in light or dark, or takes it away.
pub fn apply(hwnd: HWND, dark: bool) {
    let on = ON.load(Ordering::Relaxed);
    // Nothing of GTK's is touched before the glass was on.
    if !WAS_ON.fetch_or(on, Ordering::Relaxed) && !on {
        return;
    }
    let (backdrop, corners, margin) = if on {
        (DWMSBT_TRANSIENTWINDOW, DWMWCP_ROUND, -1)
    } else {
        (DWMSBT_NONE, DWMWCP_DEFAULT, 0)
    };
    let attributes = [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark)),
        (DWMWA_WINDOW_CORNER_PREFERENCE, corners),
        (DWMWA_SYSTEMBACKDROP_TYPE, backdrop),
    ];
    let margins = MARGINS {
        cxLeftWidth: margin,
        cxRightWidth: margin,
        cyTopHeight: margin,
        cyBottomHeight: margin,
    };
    // SAFETY: a window of this process; the values outlive the calls.
    unsafe {
        DwmExtendFrameIntoClientArea(hwnd, &margins);
        for (attribute, value) in attributes {
            let size = size_of_val(&value) as u32;
            let result =
                DwmSetWindowAttribute(hwnd, attribute as u32, (&raw const value).cast(), size);
            if result < 0 && on {
                eprintln!("Glass: attribute {attribute} failed: {result:#x}");
            }
        }
    }
}
