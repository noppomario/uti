//! The package manager whose folder uti runs from

use crate::sys::msix;

/// The page of the store that updates this copy of uti by itself.
pub fn page() -> Option<&'static str> {
    msix::family().map(|_| "ms-windows-store://downloadsandupdates")
}

/// The command for this copy of uti; `None` for the portable zip and the package
/// from the Microsoft Store.
pub fn command() -> Option<&'static str> {
    update_command(std::env::current_exe().ok()?.to_str()?)
}

fn update_command(exe: &str) -> Option<&'static str> {
    let exe = exe.to_lowercase();
    if exe.contains(r"\scoop\apps\") {
        Some("scoop update uti")
    } else if exe.contains(r"\winget\packages\") {
        Some("winget upgrade noppomario.uti")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_folder_of_the_package_manager() {
        assert_eq!(
            update_command(r"C:\Users\me\scoop\apps\uti\current\uti\uti.exe"),
            Some("scoop update uti")
        );
        assert_eq!(
            update_command(
                r"C:\Users\me\AppData\Local\Microsoft\WinGet\Packages\noppomario.uti_x\uti\uti.exe"
            ),
            Some("winget upgrade noppomario.uti")
        );
        assert_eq!(update_command(r"D:\uti\uti.exe"), None);
    }
}
