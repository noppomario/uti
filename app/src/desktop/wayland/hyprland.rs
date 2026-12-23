//! Hyprland: the pointer position from Hyprland's IPC socket
//!
//! `j/cursorpos` gives the pointer in layout coordinates; `j/clients` and
//! `j/monitors` tell whether a window of a shown workspace is under it
//! (Hyprland draws the wallpaper on a layer surface, so "on the desktop"
//! means "on no window").

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use gtk::{gio, glib};
use serde_json::Value;

use super::{CursorLocator, Pointer, PointerReply};

const TIMEOUT: Duration = Duration::from_millis(500);

/// The IPC socket of the Hyprland instance running this session.
fn socket() -> Option<PathBuf> {
    let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("hypr").join(signature).join(".socket.sock"))
}

/// Sends `command` and reads the whole answer.
fn request(socket: &std::path::Path, command: &str) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.write_all(command.as_bytes())?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

/// Reads `{"x": .., "y": ..}`.
fn parse_cursor(json: &str) -> Option<(i32, i32)> {
    let v: Value = serde_json::from_str(json).ok()?;
    let coordinate = |key| v.get(key)?.as_f64().map(|n| n.round() as i32);
    Some((coordinate("x")?, coordinate("y")?))
}

/// Whether no mapped, visible window of a shown workspace (each monitor's
/// active and special workspace) contains `pointer`; `false` if an answer
/// cannot be read.
fn on_desktop(pointer: (i32, i32), clients: &str, monitors: &str) -> bool {
    let (Ok(clients), Ok(monitors)) = (
        serde_json::from_str::<Vec<Value>>(clients),
        serde_json::from_str::<Vec<Value>>(monitors),
    ) else {
        return false;
    };
    let shown: Vec<i64> = monitors
        .iter()
        .flat_map(|m| {
            ["activeWorkspace", "specialWorkspace"]
                .into_iter()
                .filter_map(|key| m.get(key)?.get("id")?.as_i64())
        })
        .filter(|id| *id != 0)
        .collect();
    let pair = |v: Option<&Value>| -> Option<(i64, i64)> {
        let a = v?.as_array()?;
        Some((a.first()?.as_i64()?, a.get(1)?.as_i64()?))
    };
    let (px, py) = (i64::from(pointer.0), i64::from(pointer.1));
    !clients
        .iter()
        .filter(|c| c.get("mapped").and_then(Value::as_bool).unwrap_or(true))
        .filter(|c| !c.get("hidden").and_then(Value::as_bool).unwrap_or(false))
        .filter(|c| {
            c.get("workspace")
                .and_then(|w| w.get("id"))
                .and_then(Value::as_i64)
                .is_some_and(|id| shown.contains(&id))
        })
        .any(|c| {
            let (Some((x, y)), Some((w, h))) = (pair(c.get("at")), pair(c.get("size"))) else {
                return false;
            };
            (x..x + w).contains(&px) && (y..y + h).contains(&py)
        })
}

/// Asks Hyprland where the pointer is and what is under it.
fn locate(socket: &std::path::Path) -> Option<Pointer> {
    let (x, y) = parse_cursor(&request(socket, "j/cursorpos").ok()?)?;
    let desktop = match (request(socket, "j/clients"), request(socket, "j/monitors")) {
        (Ok(clients), Ok(monitors)) => on_desktop((x, y), &clients, &monitors),
        _ => false,
    };
    Some(Pointer {
        x,
        y,
        on_desktop: desktop,
    })
}

/// Pointer queries over Hyprland's IPC socket.
pub struct Hyprland {
    socket: PathBuf,
}

impl Hyprland {
    /// The locator of the running Hyprland, if this session is one.
    pub fn connect() -> Option<Self> {
        let socket = socket()?;
        socket.exists().then_some(Self { socket })
    }
}

impl CursorLocator for Hyprland {
    fn locate(&self, reply: PointerReply) {
        let socket = self.socket.clone();
        let answer = gio::spawn_blocking(move || locate(&socket));
        glib::spawn_future_local(async move {
            reply(answer.await.ok().flatten());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITORS: &str = r#"[{"id":0,"activeWorkspace":{"id":2,"name":"2"},
        "specialWorkspace":{"id":0,"name":""}}]"#;

    #[test]
    fn reads_the_cursor_position() {
        assert_eq!(parse_cursor(r#"{"x": 1200, "y": -30}"#), Some((1200, -30)));
        assert_eq!(parse_cursor(r#"{"x": 10.6, "y": 3}"#), Some((11, 3)));
        assert_eq!(parse_cursor("ok"), None);
    }

    #[test]
    fn a_window_on_a_shown_workspace_covers_the_desktop() {
        let clients = r#"[{"mapped":true,"hidden":false,"at":[100,100],"size":[400,300],
            "workspace":{"id":2}}]"#;
        assert!(!on_desktop((200, 200), clients, MONITORS));
        assert!(on_desktop((50, 50), clients, MONITORS));
    }

    #[test]
    fn windows_of_other_workspaces_do_not_count() {
        let clients = r#"[{"mapped":true,"hidden":false,"at":[0,0],"size":[1920,1080],
            "workspace":{"id":5}}]"#;
        assert!(on_desktop((200, 200), clients, MONITORS));
    }

    #[test]
    fn hidden_windows_do_not_count() {
        let clients = r#"[{"mapped":true,"hidden":true,"at":[0,0],"size":[1920,1080],
            "workspace":{"id":2}}]"#;
        assert!(on_desktop((200, 200), clients, MONITORS));
    }

    #[test]
    fn unreadable_answers_mean_no_desktop() {
        assert!(!on_desktop((0, 0), "", MONITORS));
    }
}
