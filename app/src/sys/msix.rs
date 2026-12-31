//! uti as an MSIX package, from the Microsoft Store
//!
//! Windows keeps what a package writes to `%APPDATA%` and the registry to the
//! package: no other program sees it.

use std::path::PathBuf;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH,
};

/// The family name of the package uti runs from; `None` for the zips.
pub fn family() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    FAMILY
        .get_or_init(|| {
            let mut name = [0u16; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
            let mut length = name.len() as u32;
            // SAFETY: `name` has room for `length` characters.
            let status = unsafe { GetCurrentPackageFamilyName(&mut length, name.as_mut_ptr()) };
            // The length counts the NUL at the end.
            (status == ERROR_SUCCESS)
                .then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
        })
        .as_deref()
}

/// The folder of the package for the files of this user. Every program finds
/// them there, and they go when the package is uninstalled.
pub fn data_dir() -> Option<PathBuf> {
    let packages = dirs::data_local_dir()?.join("Packages");
    Some(packages.join(family()?).join("LocalState"))
}
