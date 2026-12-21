//! Power actions over D-Bus: GNOME's session manager and screen saver,
//! logind for suspend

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

/// Calls the D-Bus method behind `action`; with `dry_run` only logs it.
pub fn run(action: PowerAction, dry_run: bool) {
    let call = call(action);
    eprintln!("power: {} via {}", call.method, call.dest);
    if dry_run {
        return;
    }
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
    glib::spawn_future_local(async move {
        let result = match gio::bus_get_future(bus).await {
            Ok(conn) => {
                conn.call_future(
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
            },
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            eprintln!("power: {} failed: {e}", call.method);
        }
    });
}

/// The call that performs `action`. Log out, restart and power off go
/// through GNOME's session manager, which asks for confirmation.
fn call(action: PowerAction) -> DBusCall {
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
        PowerAction::Suspend => DBusCall {
            system: true,
            dest: "org.freedesktop.login1",
            path: "/org/freedesktop/login1",
            interface: "org.freedesktop.login1.Manager",
            method: "Suspend",
            // interactive: polkit may ask
            args: CallArgs::Bool(true),
        },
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
                .map(|a| call(*a))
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
    fn lock_and_suspend() {
        let lock = call(PowerAction::Lock);
        assert_eq!(
            (lock.system, lock.interface, lock.method),
            (false, "org.gnome.ScreenSaver", "Lock")
        );
        let suspend = call(PowerAction::Suspend);
        assert_eq!(
            (suspend.system, suspend.interface, suspend.method, suspend.args),
            (true, "org.freedesktop.login1.Manager", "Suspend", CallArgs::Bool(true))
        );
    }
}
