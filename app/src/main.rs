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
    if args.setup {
        return sys::setup::run();
    }
    let minimized = args.minimized;
    let open_settings = args.settings;
    // GTK_THEME (set by some parent apps and terminals) replaces libadwaita's
    // stylesheet, which the popup's look depends on. Single-threaded here.
    std::env::remove_var("GTK_THEME");

    // `--toggle` (for compositor key bindings) toggles a running uti.
    #[cfg(not(windows))]
    if args.toggle && toggle_running_instance() {
        return gtk::glib::ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    {
        use desktop::windows::Request;
        let request = if args.toggle {
            Request::Toggle
        } else if open_settings {
            Request::Settings
        } else if minimized {
            Request::Nothing
        } else {
            Request::Show
        };
        if desktop::windows::signal_running_instance(request) {
            return gtk::glib::ExitCode::SUCCESS;
        }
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
        let css = gtk::CssProvider::new();
        css.load_from_string(STYLE);
        if let Some(settings) = gtk::Settings::default() {
            sys::fonts::apply(&settings);
            // GTK tells only its own stylesheets: without this, `@media (prefers-color-scheme)`
            // in ours is always light.
            settings
                .bind_property("gtk-interface-color-scheme", &css, "prefers-color-scheme")
                .sync_create()
                .build();
        }
        if let Some(display) = gtk::gdk::Display::default() {
            sys::icons::register(&display);
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        app::start(app, minimized, open_settings);
    });
    // GApplication emits `activate` on our own start (shown or not, decided
    // in `app::start`) and again when uti is launched a second time.
    let first_activation = std::cell::Cell::new(true);
    app.connect_activate(move |app| {
        if !first_activation.replace(false) {
            app.activate_action("show", None);
        }
    });
    // Registering starts this uti (`startup`) unless another one runs.
    if open_settings && app.register(None::<&gtk::gio::Cancellable>).is_ok() && app.is_remote() {
        app.activate_action("settings", None);
        // The request is sent by another thread, which exiting would stop.
        if let Some(Err(e)) =
            app.dbus_connection().map(|c| c.flush_sync(None::<&gtk::gio::Cancellable>))
        {
            eprintln!("failed to reach the running uti: {e}");
            return gtk::glib::ExitCode::FAILURE;
        }
        return gtk::glib::ExitCode::SUCCESS;
    }
    // Started at login while uti runs already: nothing to show.
    if minimized && app.register(None::<&gtk::gio::Cancellable>).is_ok() && app.is_remote() {
        return gtk::glib::ExitCode::SUCCESS;
    }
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
