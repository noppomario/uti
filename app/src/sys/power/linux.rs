//! Power actions over D-Bus: GNOME's session manager and screen saver or
//! Plasma's log out screen, logind for suspend and on every other desktop

use gtk::{gio, glib, prelude::*};

use crate::launcher::power::PowerAction;

/// A D-Bus method call without a reply value.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DBusCall {
    /// System bus (else the session bus).
    system: bool,
    dest: &'static str,
    path: &'static str,
    interface: &'static str,
    method: &'static str,
    args: CallArgs,
}

/// Arguments of a [`DBusCall`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CallArgs {
    None,
    Bool(bool),
    U32(u32),
}

const SESSION_MANAGER: (&str, &str, &str) = (
    "org.gnome.SessionManager",
    "/org/gnome/SessionManager",
    "org.gnome.SessionManager",
);

/// Who ends and locks the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Session {
    Gnome,
    Plasma,
    /// Sway, Hyprland and others have no service of their own.
    Logind,
}

impl Session {
    /// From `XDG_CURRENT_DESKTOP`; unset means GNOME, as elsewhere in uti.
    fn of(current_desktop: &str) -> Self {
        let is = |name: &str| current_desktop.split(':').any(|d| d.eq_ignore_ascii_case(name));
        if current_desktop.is_empty() || is("GNOME") {
            Self::Gnome
        } else if is("KDE") {
            Self::Plasma
        } else {
            Self::Logind
        }
    }
}

/// Calls the D-Bus method behind `action`, and `failed` if that was refused;
/// with `dry_run` only logs it.
pub fn run(action: PowerAction, dry_run: bool, failed: impl FnOnce() + 'static) {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let first = call(action, Session::of(&desktop));
    // Without a name for the desktop, it may be one without GNOME's services.
    let second = desktop.is_empty().then(|| logind(action)).filter(|c| *c != first);
    eprintln!("power: {} via {}", first.method, first.dest);
    if dry_run {
        return;
    }
    glib::spawn_future_local(async move {
        let mut result = perform(&first).await;
        let absent = |e: &glib::Error| {
            e.matches(gio::DBusError::ServiceUnknown) || e.matches(gio::DBusError::NameHasNoOwner)
        };
        if let (Err(e), Some(second)) = (&result, second) {
            if absent(e) {
                result = perform(&second).await;
            }
        }
        if let Err(e) = result {
            eprintln!("power: {} failed: {e}", first.method);
            if was_refused(&e) {
                failed();
            }
        }
    });
}

/// Whether nothing happens after `error`. GNOME answers only once its question
/// is, also with an error if the user cancels.
fn was_refused(error: &glib::Error) -> bool {
    use gio::IOErrorEnum::{Cancelled, Closed, TimedOut};
    ![Cancelled, Closed, TimedOut].iter().any(|kind| error.matches(*kind))
        && !error.matches(gio::DBusError::NoReply)
}

async fn perform(call: &DBusCall) -> Result<(), glib::Error> {
    let args = match call.args {
        CallArgs::None => None,
        CallArgs::Bool(b) => Some((b,).to_variant()),
        CallArgs::U32(u) => Some((u,).to_variant()),
    };
    let bus = if call.system {
        gio::BusType::System
    } else {
        gio::BusType::Session
    };
    gio::bus_get_future(bus)
        .await?
        .call_future(
            Some(call.dest),
            call.path,
            call.interface,
            call.method,
            args.as_ref(),
            None,
            gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
            -1,
        )
        .await
        .map(|_| ())
}

/// The call that performs `action`. GNOME and Plasma ask before they log out,
/// restart or power off; logind does not.
fn call(action: PowerAction, session: Session) -> DBusCall {
    match session {
        _ if action == PowerAction::Suspend => logind(action),
        Session::Gnome => gnome(action),
        Session::Plasma => plasma(action),
        Session::Logind => logind(action),
    }
}

fn plasma(action: PowerAction) -> DBusCall {
    let method = match action {
        PowerAction::LogOut => "promptLogout",
        PowerAction::Restart => "promptReboot",
        PowerAction::PowerOff => "promptShutDown",
        PowerAction::Lock | PowerAction::Suspend => return logind(action),
    };
    DBusCall {
        system: false,
        dest: "org.kde.LogoutPrompt",
        path: "/LogoutPrompt",
        interface: "org.kde.LogoutPrompt",
        method,
        args: CallArgs::None,
    }
}

fn logind(action: PowerAction) -> DBusCall {
    // interactive: polkit may ask
    let manager = |method| ("/org/freedesktop/login1", "org.freedesktop.login1.Manager", method);
    // The caller's session, also when systemd started uti.
    let own =
        |method| ("/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", method);
    let ((path, interface, method), args) = match action {
        PowerAction::Lock => (own("Lock"), CallArgs::None),
        PowerAction::LogOut => (own("Terminate"), CallArgs::None),
        PowerAction::Suspend => (manager("Suspend"), CallArgs::Bool(true)),
        PowerAction::Restart => (manager("Reboot"), CallArgs::Bool(true)),
        PowerAction::PowerOff => (manager("PowerOff"), CallArgs::Bool(true)),
    };
    DBusCall {
        system: true,
        dest: "org.freedesktop.login1",
        path,
        interface,
        method,
        args,
    }
}

fn gnome(action: PowerAction) -> DBusCall {
    let session = |method, args| DBusCall {
        system: false,
        dest: SESSION_MANAGER.0,
        path: SESSION_MANAGER.1,
        interface: SESSION_MANAGER.2,
        method,
        args,
    };
    match action {
        PowerAction::Lock => DBusCall {
            system: false,
            dest: "org.gnome.ScreenSaver",
            path: "/org/gnome/ScreenSaver",
            interface: "org.gnome.ScreenSaver",
            method: "Lock",
            args: CallArgs::None,
        },
        PowerAction::Suspend => logind(action),
        // mode 0: normal, with the confirmation dialog
        PowerAction::LogOut => session("Logout", CallArgs::U32(0)),
        PowerAction::Restart => session("Reboot", CallArgs::None),
        PowerAction::PowerOff => session("Shutdown", CallArgs::None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_actions_use_gnome_confirmation() {
        let calls: Vec<(&str, &str, CallArgs)> =
            [PowerAction::LogOut, PowerAction::Restart, PowerAction::PowerOff]
                .iter()
                .map(|a| call(*a, Session::Gnome))
                .map(|c| (c.dest, c.method, c.args))
                .collect();
        assert_eq!(
            calls,
            [
                ("org.gnome.SessionManager", "Logout", CallArgs::U32(0)),
                ("org.gnome.SessionManager", "Reboot", CallArgs::None),
                ("org.gnome.SessionManager", "Shutdown", CallArgs::None),
            ]
        );
    }

    #[test]
    fn other_desktops_do_not_ask_gnome() {
        assert_eq!(Session::of("ubuntu:GNOME"), Session::Gnome);
        assert_eq!(Session::of("KDE"), Session::Plasma);
        assert_eq!(Session::of("Hyprland"), Session::Logind);
        assert_eq!(Session::of("sway:wlroots"), Session::Logind);
        assert_eq!(call(PowerAction::PowerOff, Session::Plasma).method, "promptShutDown");
        for session in [Session::Plasma, Session::Logind] {
            let lock = call(PowerAction::Lock, session);
            assert_eq!((lock.system, lock.method), (true, "Lock"));
        }
        for action in [PowerAction::LogOut, PowerAction::Restart, PowerAction::PowerOff] {
            assert_eq!(call(action, Session::Logind).dest, "org.freedesktop.login1");
        }
    }

    #[test]
    fn lock_and_suspend() {
        let lock = call(PowerAction::Lock, Session::Gnome);
        assert_eq!(
            (lock.system, lock.interface, lock.method),
            (false, "org.gnome.ScreenSaver", "Lock")
        );
        let suspend = call(PowerAction::Suspend, Session::Gnome);
        assert_eq!(
            (suspend.system, suspend.interface, suspend.method, suspend.args),
            (true, "org.freedesktop.login1.Manager", "Suspend", CallArgs::Bool(true))
        );
    }

    #[test]
    fn a_cancelled_question_is_no_failure() {
        let answered = |kind| was_refused(&glib::Error::new(kind, ""));
        assert!(!answered(gio::IOErrorEnum::Cancelled));
        assert!(!answered(gio::IOErrorEnum::TimedOut));
        assert!(answered(gio::IOErrorEnum::PermissionDenied));
        assert!(was_refused(&glib::Error::new(gio::DBusError::ServiceUnknown, "")));
        // As GNOME's session manager sends it.
        let name = "org.gtk.GDBus.UnmappedGError.Quark._g_2dio_2derror_2dquark.Code19";
        assert!(!was_refused(&gio::DBusError::new_for_dbus_error(name, "")));
    }
}
