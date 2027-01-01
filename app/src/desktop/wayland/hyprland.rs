//! Hyprland: the pointer position from Hyprland's IPC socket
//!
//! `j/cursorpos` gives the pointer in layout coordinates; `j/clients` and
//! `j/monitors` tell whether a window of a shown workspace is under it, and
//! `j/layers` whether a panel is (Hyprland draws the wallpaper on a layer
//! surface too, so "on the desktop" means "on no window and no panel").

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

/// Whether windows are blurred (`decoration:blur:enabled`), or `None` if this
/// is not Hyprland or it does not tell.
pub fn blurs() -> Option<bool> {
    parse_option(&request(&socket()?, "j/getoption decoration:blur:enabled").ok()?)
}

/// Reads an option that is on or off: a number, since some version a boolean.
fn parse_option(json: &str) -> Option<bool> {
    let v: Value = serde_json::from_str(json).ok()?;
    ["bool", "int"].into_iter().find_map(|key| {
        let value = v.get(key)?;
        value.as_bool().or_else(|| value.as_i64().map(|n| n != 0))
    })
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

/// Whether a surface above the wallpaper's layer (a panel, a notification)
/// contains `pointer`. One as large as its monitor does not count: it lets
/// clicks through, like the one that uti itself shows behind its popup.
fn on_panel(pointer: (i32, i32), layers: &str, monitors: &str) -> bool {
    // Waybar is on the bottom layer unless told otherwise.
    const ABOVE_WALLPAPER: [&str; 3] = ["1", "2", "3"];
    let (Ok(layers), Ok(monitors)) = (
        serde_json::from_str::<Value>(layers),
        serde_json::from_str::<Vec<Value>>(monitors),
    ) else {
        return false;
    };
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64);
    let (px, py) = (f64::from(pointer.0), f64::from(pointer.1));
    monitors.iter().any(|m| {
        let Some(levels) = m
            .get("name")
            .and_then(Value::as_str)
            .and_then(|name| layers.get(name)?.get("levels"))
        else {
            return false;
        };
        let scale = number(m, "scale").unwrap_or(1.0);
        let area = number(m, "width").zip(number(m, "height")).map(|(w, h)| w * h / scale / scale);
        ABOVE_WALLPAPER
            .iter()
            .filter_map(|l| levels.get(l)?.as_array())
            .flatten()
            .any(|l| {
                let place = (number(l, "x"), number(l, "y"), number(l, "w"), number(l, "h"));
                let (Some(x), Some(y), Some(w), Some(h)) = place else {
                    return false;
                };
                // Rounded sizes on a scaled monitor.
                let whole = area.is_some_and(|area| w * h >= area * 0.99);
                !whole && (x..x + w).contains(&px) && (y..y + h).contains(&py)
            })
    })
}

/// Asks Hyprland where the pointer is and what is under it.
fn locate(socket: &std::path::Path) -> Option<Pointer> {
    let (x, y) = parse_cursor(&request(socket, "j/cursorpos").ok()?)?;
    let desktop = match (request(socket, "j/clients"), request(socket, "j/monitors")) {
        (Ok(clients), Ok(monitors)) => {
            on_desktop((x, y), &clients, &monitors)
                && !request(socket, "j/layers").is_ok_and(|l| on_panel((x, y), &l, &monitors))
        },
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

    const MONITORS: &str = r#"[{"id":0,"name":"DP-1","width":3840,"height":2160,"scale":2.0,
        "activeWorkspace":{"id":2,"name":"2"},
        "specialWorkspace":{"id":0,"name":""}}]"#;

    #[test]
    fn reads_the_cursor_position() {
        assert_eq!(parse_cursor(r#"{"x": 1200, "y": -30}"#), Some((1200, -30)));
        assert_eq!(parse_cursor(r#"{"x": 10.6, "y": 3}"#), Some((11, 3)));
        assert_eq!(parse_cursor("ok"), None);
    }

    #[test]
    fn reads_whether_windows_are_blurred() {
        assert_eq!(parse_option(r#"{"option": "x", "int": 1, "set": true}"#), Some(true));
        assert_eq!(parse_option(r#"{"option": "x", "int": 0, "set": true}"#), Some(false));
        assert_eq!(parse_option(r#"{"option": "x", "bool": false, "set": true}"#), Some(false));
        assert_eq!(parse_option("no such option"), None);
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
    fn a_panel_covers_the_desktop_but_not_the_wallpaper() {
        let layers = r#"{"DP-1":{"levels":{
            "0":[{"x":0,"y":0,"w":1920,"h":1080,"namespace":"hyprpaper"}],
            "1":[{"x":0,"y":1054,"w":1920,"h":26,"namespace":"waybar"}],
            "2":[{"x":0,"y":0,"w":1920,"h":26,"namespace":"waybar"}],
            "3":[{"x":0,"y":0,"w":1920,"h":1080,"namespace":"through"}]}}}"#;
        assert!(on_panel((500, 10), layers, MONITORS));
        assert!(on_panel((500, 1060), layers, MONITORS));
        assert!(!on_panel((500, 26), layers, MONITORS));
        assert!(!on_panel((500, 10), "unknown request", MONITORS));
    }

    #[test]
    fn unreadable_answers_mean_no_desktop() {
        assert!(!on_desktop((0, 0), "", MONITORS));
    }
}
