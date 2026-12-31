//! The `input` group, the daemon's user service and uti for GNOME

use std::io;
use std::os::unix::fs::MetadataExt;
use std::process::{Command, ExitStatus, Stdio};

use gtk::{gio, glib, glib::ExitCode, prelude::*};

const GROUP: &str = "input";
const SERVICE: &str = "uti-daemon.service";
const EXTENSION: &str = "uti@noppomario.github.io";
/// On the session bus while uti for GNOME runs.
const EXTENSION_BUS_NAME: &str = "io.github.noppomario.uti.Shell";

/// Run by root with the user as `$1`. Fedora Atomic keeps the group in
/// /usr/lib/group, where usermod does not find it.
const JOIN_GROUP: &str = "grep -q '^input:' /etc/group || getent group input >> /etc/group
usermod -aG input \"$1\"";

/// What the setup depends on.
#[derive(Debug, Clone, Copy)]
struct System {
    /// The user is a member of the group (maybe from the next login on).
    member: bool,
    /// This session already has the group.
    member_now: bool,
    daemon: Daemon,
    /// The desktop has systemd start what belongs to the session.
    starts_services: bool,
    /// The session is GNOME.
    gnome: bool,
    extension_installed: bool,
}

/// Whether `name` has an owner on the session bus.
fn on_bus(name: &str) -> bool {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .and_then(|bus| {
            bus.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Some(&(name,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                1000,
                gio::Cancellable::NONE,
            )
        })
        .is_ok_and(|answer| answer.get::<(bool,)>() == Some((true,)))
}

/// What systemd knows of the daemon's service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Daemon {
    Installed,
    Missing,
    /// The user's systemd does not answer: another user's shell, or ssh
    /// without a session.
    Unreachable,
}

/// One thing to do or to tell the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    JoinGroup,
    /// Enable the service, and start it right away (`now`) where it can
    /// already read the keyboard.
    EnableDaemon {
        now: bool,
    },
    EnableExtension,
    DaemonMissing,
    SessionMissing,
    /// Tell how the compositor starts the daemon at login.
    TellAutostart,
    ExtensionMissing,
}

/// The steps for `system`, in order.
fn plan(system: System) -> Vec<Step> {
    let mut steps = Vec::new();
    match system.daemon {
        Daemon::Installed => {
            if !system.member {
                steps.push(Step::JoinGroup);
            }
            steps.push(Step::EnableDaemon {
                now: system.member_now,
            });
            if !system.starts_services {
                steps.push(Step::TellAutostart);
            }
        },
        // Without the daemon, nothing needs the group.
        Daemon::Missing => steps.push(Step::DaemonMissing),
        Daemon::Unreachable => return vec![Step::SessionMissing],
    }
    if system.gnome {
        steps.push(if system.extension_installed {
            Step::EnableExtension
        } else {
            Step::ExtensionMissing
        });
    }
    steps
}

/// Whether `id -nG` output `groups` has the group.
fn has_group(groups: &str) -> bool {
    groups.split_whitespace().any(|g| g == GROUP)
}

/// Whether `XDG_CURRENT_DESKTOP` value `desktop` (`ubuntu:GNOME`) is GNOME.
fn is_gnome(desktop: &str) -> bool {
    desktop.split(':').any(|d| d.eq_ignore_ascii_case("gnome"))
}

/// The Shell's `enabled` and `disabled` extensions with uti for GNOME
/// enabled; `None` if it already is.
fn with_extension(enabled: &[String], disabled: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let is_ours = |uuid: &String| uuid == EXTENSION;
    if enabled.iter().any(is_ours) && !disabled.iter().any(is_ours) {
        return None;
    }
    let mut enabled: Vec<String> = enabled.iter().filter(|u| !is_ours(u)).cloned().collect();
    enabled.push(EXTENSION.to_owned());
    Some((enabled, disabled.iter().filter(|u| !is_ours(u)).cloned().collect()))
}

/// Whether the `Groups:` line of a `/proc/PID/status` has group `gid`.
fn runs_with_group(status: &str, gid: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("Groups:"))
        .is_some_and(|groups| groups.split_whitespace().any(|g| g == gid))
}

/// Whether what the user's systemd starts has the group. That is not what a
/// shell says: after `newgrp`, only the shell has it, and a systemd that
/// outlives the login (linger) keeps the groups it started with.
fn services_have_group(uid: &str) -> Option<bool> {
    let service = format!("user@{uid}.service");
    let pid = output("systemctl", &["show", "-p", "MainPID", "--value", &service]);
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let entry = output("getent", &["group", GROUP]);
    Some(runs_with_group(&status, entry.split(':').nth(2)?))
}

/// Output of `program`, empty if it fails.
fn output(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// Turns how `what` ended into an error unless it succeeded.
fn check(what: &str, status: io::Result<ExitStatus>) -> Result<(), String> {
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{what} failed ({status})")),
        Err(e) => Err(format!("{what} did not start: {e}")),
    }
}

fn systemctl(args: &[&str]) -> Result<(), String> {
    let status = Command::new("systemctl").arg("--user").args(args).status();
    check(&format!("systemctl --user {}", args.join(" ")), status)
}

/// Whether `systemctl --user` with `args` succeeds, without its output.
fn systemctl_succeeds(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn look(user: &str) -> System {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let extension_installed = std::iter::once(glib::user_data_dir())
        .chain(glib::system_data_dirs())
        .any(|dir| dir.join("gnome-shell/extensions").join(EXTENSION).is_dir());
    System {
        member: has_group(&output("id", &["-nG", user])),
        member_now: services_have_group(&output("id", &["-u"]))
            .unwrap_or_else(|| has_group(&output("id", &["-nG"]))),
        daemon: if systemctl_succeeds(&["cat", SERVICE]) {
            Daemon::Installed
        } else if systemctl_succeeds(&["show-environment"]) {
            Daemon::Missing
        } else {
            Daemon::Unreachable
        },
        // Unknown from ssh, where the desktop may just not run.
        starts_services: desktop.is_empty()
            || systemctl_succeeds(&["is-active", "graphical-session.target"]),
        // From ssh, whoever has the extension uses GNOME.
        gnome: is_gnome(&desktop) || (desktop.is_empty() && extension_installed),
        extension_installed,
    }
}

/// Enables uti for GNOME in the Shell's settings: `gnome-extensions enable`
/// refuses an extension installed after the login.
///
/// # Returns
///
/// Whether that changed anything.
fn enable_extension() -> Result<bool, String> {
    let schema = "org.gnome.shell";
    if gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup(schema, true))
        .is_none()
    {
        return Err("GNOME Shell's settings were not found".to_owned());
    }
    let settings = gio::Settings::new(schema);
    let list = |key: &str| settings.strv(key).iter().map(ToString::to_string).collect::<Vec<_>>();
    let changed = with_extension(&list("enabled-extensions"), &list("disabled-extensions"));
    if let Some((enabled, disabled)) = &changed {
        settings
            .set_strv("disabled-extensions", disabled.as_slice())
            .and_then(|()| settings.set_strv("enabled-extensions", enabled.as_slice()))
            .map_err(|e| format!("changing GNOME Shell's settings failed: {e}"))?;
        gio::Settings::sync();
    }
    if settings.boolean("disable-user-extensions") {
        println!("  Extensions are turned off in GNOME: turn them on in the Extensions app.");
    }
    Ok(changed.is_some())
}

/// Does `step` for `user`.
///
/// # Returns
///
/// Whether it needs a new login.
fn apply(step: Step, user: &str) -> Result<bool, String> {
    match step {
        Step::JoinGroup => {
            println!("Adding {user} to the {GROUP} group (sudo).");
            println!("  uti-daemon needs it to see double Ctrl and the mouse. Every program you");
            println!("  run can then read the keyboard and mouse.");
            let status = Command::new("sudo").args(["sh", "-ec", JOIN_GROUP, "sh", user]).status();
            check(&format!("sudo usermod -aG {GROUP} {user}"), status).map(|()| true)
        },
        Step::EnableDaemon { now } => {
            println!("Enabling {SERVICE}.");
            systemctl(&["daemon-reload"])?;
            if now {
                systemctl(&["enable", "--now", SERVICE])?;
            } else {
                systemctl(&["enable", SERVICE])?;
            }
            Ok(!now)
        },
        Step::EnableExtension => {
            println!("Enabling uti for GNOME.");
            let changed = enable_extension()?;
            // The Shell finds what was installed after the login at the next one.
            Ok(changed || (on_bus("org.gnome.Shell") && !on_bus(EXTENSION_BUS_NAME)))
        },
        Step::DaemonMissing => Err("the uti-daemon package is not installed: \
             install it and run `uti --setup` again"
            .to_owned()),
        Step::SessionMissing => Err("systemd does not answer for your user: \
             run `uti --setup` in a terminal on your desktop"
            .to_owned()),
        Step::TellAutostart => {
            println!("Your desktop does not start services at login. Add this command to what it");
            println!("  starts (`exec` for Sway, `exec-once =` for Hyprland), or double Ctrl does nothing:");
            println!("  systemctl --user start {SERVICE}");
            Ok(false)
        },
        Step::ExtensionMissing => {
            println!(
                "uti for GNOME is not installed: the popup opens at the center of the screen."
            );
            println!("  Install gnome-shell-extension-uti and run `uti --setup` again.");
            Ok(false)
        },
    }
}

/// Sets uti up for the current user, telling what it does.
pub fn run() -> ExitCode {
    if std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) {
        eprintln!("Error: run `uti --setup` as yourself, without sudo; it asks for sudo itself.");
        return ExitCode::FAILURE;
    }
    let user = output("id", &["-un"]);
    if user.is_empty() {
        eprintln!("Error: your user name was not found.");
        return ExitCode::FAILURE;
    }
    let mut relogin = false;
    let mut failed = false;
    for step in plan(look(&user)) {
        match apply(step, &user) {
            Ok(needed) => relogin |= needed,
            Err(e) => {
                eprintln!("Error: {e}.");
                failed = true;
            },
        }
    }
    if failed {
        return ExitCode::FAILURE;
    }
    if relogin {
        // systemd then outlives the logout, with the old groups.
        if std::path::Path::new("/var/lib/systemd/linger").join(&user).exists() {
            println!("Done. Restart the computer, then start uti.");
        } else {
            println!("Done. Log out and back in, then start uti.");
        }
    } else {
        println!("Done. Start uti and press Ctrl twice.");
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    const READY: System = System {
        member: true,
        member_now: true,
        daemon: Daemon::Installed,
        starts_services: true,
        gnome: false,
        extension_installed: false,
    };

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_new_user_joins_the_group_and_gets_the_daemon_at_the_next_login() {
        let system = System {
            member: false,
            member_now: false,
            ..READY
        };
        assert_eq!(plan(system), [Step::JoinGroup, Step::EnableDaemon { now: false }]);
    }

    #[test]
    fn before_the_next_login_the_group_is_not_asked_for_again() {
        let system = System {
            member_now: false,
            ..READY
        };
        assert_eq!(plan(system), [Step::EnableDaemon { now: false }]);
    }

    #[test]
    fn a_member_gets_the_daemon_now() {
        assert_eq!(plan(READY), [Step::EnableDaemon { now: true }]);
    }

    #[test]
    fn no_group_without_the_daemon() {
        let system = System {
            member: false,
            daemon: Daemon::Missing,
            ..READY
        };
        assert_eq!(plan(system), [Step::DaemonMissing]);
    }

    #[test]
    fn a_shell_without_a_session_is_told_so() {
        let system = System {
            daemon: Daemon::Unreachable,
            gnome: true,
            ..READY
        };
        assert_eq!(plan(system), [Step::SessionMissing]);
    }

    #[test]
    fn a_desktop_that_starts_no_services_is_told_how() {
        let system = System {
            starts_services: false,
            ..READY
        };
        assert_eq!(plan(system), [Step::EnableDaemon { now: true }, Step::TellAutostart]);
    }

    #[test]
    fn the_groups_of_a_process_match_whole() {
        let status = "Name:\tsystemd\nUid:\t104\nGroups:\t10 1040 1500 \n";
        assert!(runs_with_group(status, "1040"));
        assert!(!runs_with_group(status, "104"));
        assert!(!runs_with_group("Name:\tsystemd\n", "104"));
    }

    #[test]
    fn the_extension_is_for_gnome_only() {
        let system = System {
            extension_installed: true,
            ..READY
        };
        assert!(!plan(system).contains(&Step::EnableExtension));
        assert!(plan(System {
            gnome: true,
            ..system
        })
        .contains(&Step::EnableExtension));
        assert!(plan(System {
            gnome: true,
            ..READY
        })
        .contains(&Step::ExtensionMissing));
    }

    #[test]
    fn group_names_match_whole() {
        assert!(has_group("me wheel input\n"));
        assert!(!has_group("me inputs"));
        assert!(!has_group(""));
    }

    #[test]
    fn gnome_sessions() {
        assert!(is_gnome("GNOME"));
        assert!(is_gnome("ubuntu:GNOME"));
        assert!(!is_gnome("KDE"));
        assert!(!is_gnome(""));
    }

    #[test]
    fn enabling_the_extension_keeps_the_others() {
        let (enabled, disabled) =
            with_extension(&strings(&["a@b"]), &strings(&[EXTENSION, "c@d"])).expect("a change");
        assert_eq!(enabled, strings(&["a@b", EXTENSION]));
        assert_eq!(disabled, strings(&["c@d"]));
        assert_eq!(with_extension(&enabled, &disabled), None);
    }
}
