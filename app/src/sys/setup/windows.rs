//! Nothing to set up on Windows: uti needs no daemon and no permission.

use gtk::glib::ExitCode;

/// Does nothing, successfully.
pub fn run() -> ExitCode {
    println!("Nothing to set up on Windows.");
    ExitCode::SUCCESS
}
