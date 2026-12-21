//! uti: clipboard history, snippets and launcher popup for GNOME and Windows.

// No console window on Windows (release builds; debug builds keep the log).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod cli;
mod clipboard;
mod config;
mod desktop;
mod editor;
mod i18n;
mod launcher;
mod settings;
mod snippets;
mod state;
mod sys;
mod ui;

use adw::prelude::*;
use desktop::APP_ID;

/// The app's stylesheet, with the Windows additions there.
#[cfg(not(windows))]
const STYLE: &str = include_str!("../data/style.css");
#[cfg(windows)]
const STYLE: &str = concat!(include_str!("../data/style.css"), include_str!("../data/windows.css"));

fn main() -> gtk::glib::ExitCode {
    let args = cli::parse(std::env::args().skip(1));
    if args.version {
        println!("uti {}", env!("CARGO_PKG_VERSION"));
        return gtk::glib::ExitCode::SUCCESS;
    }
    let minimized = args.minimized;
    // GTK_THEME (set by some parent apps and terminals) replaces libadwaita's
    // stylesheet, which the popup's look depends on. Single-threaded here.
    std::env::remove_var("GTK_THEME");

    // `--toggle` (for compositor key bindings) toggles a running uti.
    // Windows has only "show" for a running instance, done below.
    #[cfg(not(windows))]
    if args.toggle && toggle_running_instance() {
        return gtk::glib::ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if desktop::windows::signal_running_instance(!minimized) {
        return gtk::glib::ExitCode::SUCCESS;
    }
    // GApplication owns APP_ID, which also makes uti single-instance on
    // Linux. Windows has no session bus: the desktop thread's window does it.
    let flags = if cfg!(windows) {
        gtk::gio::ApplicationFlags::NON_UNIQUE
    } else {
        gtk::gio::ApplicationFlags::empty()
    };
    let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();
    app.connect_startup(move |app| {
        // GTK's automatic font rendering (no hinting, subpixel positioning)
        // makes digit and capital tops look cut off at scale 1. Use the
        // desktop's own hinting / antialiasing settings instead.
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_font_rendering(gtk::FontRendering::Manual);
        }
        let css = gtk::CssProvider::new();
        css.load_from_string(STYLE);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        app::start(app, minimized);
    });
    // GApplication emits `activate` on our own start (shown or not, decided
    // in `app::start`) and again when uti is launched a second time.
    let first_activation = std::cell::Cell::new(true);
    app.connect_activate(move |app| {
        if !first_activation.replace(false) {
            app.activate_action("show", None);
        }
    });
    // Arguments are handled above; GTK gets none.
    let code = app.run_with_args::<&str>(&[]);
    #[cfg(windows)]
    desktop::windows::shutdown();
    code
}

/// Activates the `toggle` action of an already running uti over D-Bus.
///
/// # Returns
///
/// `true` if another uti runs and took the call (this one should exit).
#[cfg(not(windows))]
fn toggle_running_instance() -> bool {
    use gtk::{gio, glib};
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) else {
        return false;
    };
    let path = format!("/{}", APP_ID.replace('.', "/"));
    let params = ("toggle", Vec::<glib::Variant>::new(), glib::VariantDict::new(None)).to_variant();
    conn.call_sync(
        Some(APP_ID),
        &path,
        "org.freedesktop.Application",
        "ActivateAction",
        Some(&params),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        1000,
        None::<&gio::Cancellable>,
    )
    .is_ok()
}
