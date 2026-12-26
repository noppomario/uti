//! Sway: gives the focus back to the window that had it
//!
//! A click on a popup of a layer surface (a menu, a Launcher level) makes
//! Sway focus the workspace below it, so once uti is hidden no window has the
//! keyboard. Asked over Sway's IPC socket which window was focused, and to
//! focus it again if none is by then.

use std::cell::Cell;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

const TIMEOUT: Duration = Duration::from_millis(200);
const MAGIC: &[u8] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;

/// Sends message `kind` with `payload`; the answer's payload.
fn request(socket: &Path, kind: u32, payload: &str) -> io::Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let length = u32::try_from(payload.len()).map_err(io::Error::other)?;
    let mut message = MAGIC.to_vec();
    message.extend(length.to_ne_bytes());
    message.extend(kind.to_ne_bytes());
    message.extend(payload.as_bytes());
    stream.write_all(&message)?;
    let mut header = [0; MAGIC.len() + 8];
    stream.read_exact(&mut header)?;
    let mut length = [0; 4];
    length.copy_from_slice(&header[MAGIC.len()..MAGIC.len() + 4]);
    let mut answer = String::new();
    stream.take(u64::from(u32::from_ne_bytes(length))).read_to_string(&mut answer)?;
    Ok(answer)
}

/// Id of the focused window in `tree`; `None` if a workspace or nothing is.
fn focused_window(tree: &Value) -> Option<i64> {
    let is = |key: &str, value: &str| tree.get(key).and_then(Value::as_str) == Some(value);
    if tree.get("focused").and_then(Value::as_bool) == Some(true)
        && (is("type", "con") || is("type", "floating_con"))
    {
        return tree.get("id")?.as_i64();
    }
    ["nodes", "floating_nodes"]
        .into_iter()
        .filter_map(|key| tree.get(key)?.as_array())
        .flatten()
        .find_map(focused_window)
}

/// Whether window `id` is on a workspace that is shown in `tree`: focusing
/// another one would leave the workspace the user has gone to.
fn is_shown(tree: &Value, id: i64) -> bool {
    if tree.get("id").and_then(Value::as_i64) == Some(id) {
        return tree.get("visible").and_then(Value::as_bool) != Some(false);
    }
    ["nodes", "floating_nodes"]
        .into_iter()
        .filter_map(|key| tree.get(key)?.as_array())
        .flatten()
        .any(|node| is_shown(node, id))
}

/// The window to focus after the popup.
pub struct Sway {
    socket: PathBuf,
    before: Cell<Option<i64>>,
}

impl Sway {
    /// Reaches the Sway of this session, if it is one.
    pub fn connect() -> Option<Self> {
        let socket = PathBuf::from(std::env::var_os("SWAYSOCK")?);
        socket.exists().then_some(Self {
            socket,
            before: Cell::new(None),
        })
    }

    fn tree(&self) -> Option<Value> {
        serde_json::from_str(&request(&self.socket, GET_TREE, "").ok()?).ok()
    }

    /// Remembers the focused window: call before showing the popup.
    pub fn remember(&self) {
        self.before.set(self.tree().as_ref().and_then(focused_window));
    }

    /// Focuses that window again if none has the focus now and it is shown.
    pub fn restore(&self) {
        let Some(id) = self.before.take() else {
            return;
        };
        if !self.tree().is_some_and(|t| focused_window(&t).is_none() && is_shown(&t, id)) {
            return;
        }
        if let Err(e) = request(&self.socket, RUN_COMMAND, &format!("[con_id={id}] focus")) {
            eprintln!("Sway focus failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(workspace: bool, window: bool, floating: bool) -> Value {
        serde_json::json!({"id": 1, "type": "root", "focused": false, "nodes": [
            {"id": 2, "type": "output", "focused": false, "nodes": [
                {"id": 3, "type": "workspace", "focused": workspace,
                 "nodes": [{"id": 4, "type": "con", "focused": window, "nodes": []}],
                 "floating_nodes": [{"id": 5, "type": "floating_con", "focused": floating}]}
            ]}
        ]})
    }

    #[test]
    fn finds_the_focused_window() {
        assert_eq!(focused_window(&tree(false, true, false)), Some(4));
        assert_eq!(focused_window(&tree(false, false, true)), Some(5));
    }

    #[test]
    fn a_window_of_a_hidden_workspace_is_not_shown() {
        let tree = serde_json::json!({"id": 1, "nodes": [
            {"id": 2, "nodes": [{"id": 4, "visible": false}]},
            {"id": 3, "nodes": [], "floating_nodes": [{"id": 5, "visible": true}]}
        ]});
        assert!(is_shown(&tree, 5));
        assert!(!is_shown(&tree, 4));
        assert!(!is_shown(&tree, 6), "closed meanwhile");
    }

    #[test]
    fn a_focused_workspace_is_no_window() {
        assert_eq!(focused_window(&tree(true, false, false)), None);
    }
}
