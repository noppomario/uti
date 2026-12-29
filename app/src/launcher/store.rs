//! Launcher configuration storage
//!
//! Loads `launcher.json` and saves edits to it (ADR-038): atomically, with
//! every id, keeping items and keys this version cannot read, and never
//! while the file fails to parse.

use super::{LauncherConfig, LauncherNode};
use serde_json::{Map, Value};
use std::io;
use std::path::{Path, PathBuf};

/// Get the path to the launcher configuration file
///
/// Returns `~/.config/uti/launcher.json`
pub fn get_launcher_config_path() -> PathBuf {
    crate::sys::paths::config_dir().join("launcher.json")
}

/// The launcher tree and what saving it needs.
#[derive(Debug, Clone)]
pub struct LauncherFile {
    pub nodes: Vec<LauncherNode>,
    /// Why the file could not be read; editing is off while set.
    pub error: Option<String>,
    /// Top-level keys other than `items`, and `commands` that `items` hides.
    extra: Map<String, Value>,
    /// The file as last read or written; `None` when it did not exist.
    on_disk: Option<String>,
}

impl LauncherFile {
    /// Reads `path`. A missing file gives the default tree; an invalid one
    /// too, with [`LauncherFile::error`] set.
    pub fn load(path: &Path) -> Self {
        let read = crate::sys::fs::read_to_string(path);
        let parsed = match &read {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(LauncherConfig::default()),
            Err(e) => Err(e.to_string()),
            Ok(text) => serde_json::from_str::<LauncherConfig>(text).map_err(|e| e.to_string()),
        };
        let (mut config, error) = match parsed {
            Ok(config) => (config, None),
            Err(e) => {
                eprintln!("Failed to parse {}: {e}", path.display());
                (LauncherConfig::default(), Some(e))
            },
        };
        let mut extra = std::mem::take(&mut config.extra);
        if config.items.is_some() && !config.commands.is_empty() {
            // Not shown, but written by the user.
            let commands = read.as_deref().ok().and_then(|text| {
                serde_json::from_str::<Map<String, Value>>(text).ok()?.remove("commands")
            });
            extra.extend(commands.map(|commands| ("commands".to_owned(), commands)));
        }
        Self {
            nodes: config.into_tree(),
            error,
            extra,
            on_disk: read.ok(),
        }
    }

    /// Reads `path` again if it changed since it was read or written;
    /// `true` when it did.
    pub fn reload_if_changed(&mut self, path: &Path) -> bool {
        match crate::sys::fs::read_if_there(path) {
            // None after an error: the file could not be read then.
            Ok(now) if now == self.on_disk && (now.is_some() || self.error.is_none()) => {
                return false;
            },
            Err(e) if self.error == Some(e.to_string()) => return false,
            _ => {},
        }
        let read = Self::load(path);
        if read.editable() {
            *self = read;
        } else {
            // The items stay, and cannot be edited until the file is right.
            self.error = read.error;
            self.on_disk = read.on_disk;
        }
        true
    }

    pub fn editable(&self) -> bool {
        self.error.is_none()
    }

    /// Applies `edit` to the tree and saves it; `Ok(false)` when nothing
    /// changed. When the file changed on disk since it was read, the edit
    /// is applied to the file as it is now (edits find nodes by id).
    pub fn edit(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut Vec<LauncherNode>) -> bool,
    ) -> Result<bool, EditError> {
        self.reload_if_changed(path);
        if let Some(e) = &self.error {
            return Err(EditError::Invalid(e.clone()));
        }
        self.apply(path, edit)
    }

    fn apply(
        &mut self,
        path: &Path,
        edit: impl FnOnce(&mut Vec<LauncherNode>) -> bool,
    ) -> Result<bool, EditError> {
        let mut nodes = self.nodes.clone();
        if !edit(&mut nodes) {
            return Ok(false);
        }
        #[derive(serde::Serialize)]
        struct Saved<'a> {
            items: &'a [LauncherNode],
            #[serde(flatten)]
            extra: &'a Map<String, Value>,
        }
        let saved = Saved {
            items: &nodes,
            extra: &self.extra,
        };
        let text = serde_json::to_string_pretty(&saved).map_err(io::Error::other)? + "\n";
        crate::sys::fs::write_atomic(path, text.as_bytes())?;
        self.nodes = nodes;
        self.on_disk = Some(text);
        Ok(true)
    }
}

impl LauncherFile {
    /// Replaces the file with the default tree (also when it fails to
    /// parse).
    pub fn reset(&mut self, path: &Path) -> Result<(), EditError> {
        let mut new = Self {
            nodes: Vec::new(),
            error: None,
            extra: Map::new(),
            on_disk: None,
        };
        new.apply(path, |nodes| {
            *nodes = super::default_tree();
            true
        })?;
        *self = new;
        Ok(())
    }
}

/// A `launcher.json` with the default tree, for one that does not exist yet.
pub fn default_file() -> String {
    let items = super::default_tree();
    serde_json::to_string_pretty(&serde_json::json!({ "items": items })).unwrap_or_default() + "\n"
}

/// Why an edit was not saved.
#[derive(Debug)]
pub enum EditError {
    /// `launcher.json` fails to parse (the message).
    Invalid(String),
    Io(io::Error),
}

impl From<io::Error> for EditError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(e) => write!(f, "launcher.json is invalid: {e}"),
            Self::Io(e) => write!(f, "failed to save launcher.json: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::{edit, CommandItem, NodeKind};
    use tempfile::TempDir;

    fn file(dir: &TempDir, contents: Option<&str>) -> PathBuf {
        let path = dir.path().join("launcher.json");
        if let Some(c) = contents {
            std::fs::write(&path, c).unwrap();
        }
        path
    }

    fn saved(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn push_separator(nodes: &mut Vec<LauncherNode>) -> bool {
        nodes.push(LauncherNode::new(NodeKind::Separator));
        true
    }

    #[test]
    fn the_file_made_for_an_editor_shows_what_no_file_does() {
        let dir = TempDir::new().unwrap();
        let kinds = |f: &LauncherFile| f.nodes.iter().map(|n| n.kind.clone()).collect::<Vec<_>>();
        let none = LauncherFile::load(&dir.path().join("none.json"));
        let made = LauncherFile::load(&file(&dir, Some(&default_file())));
        assert_eq!(kinds(&made), kinds(&none));
        assert!(!made.nodes.is_empty());
    }

    #[test]
    fn a_file_in_another_encoding_is_not_replaced() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, None);
        std::fs::write(&path, b"{\"items\": [\xe9]}").unwrap();
        let mut f = LauncherFile::load(&path);
        assert!(!f.editable());
        assert!(f.edit(&path, push_separator).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"{\"items\": [\xe9]}");
        f.reset(&path).unwrap();
        assert!(f.editable() && saved(&path)["items"].is_array());
    }

    #[test]
    fn keys_this_version_does_not_know_stay_with_their_item() {
        let dir = TempDir::new().unwrap();
        let items = r#"{"items": [
            {"id": "f", "type": "folder", "name": "Dev", "color": "red", "children": [
                {"id": "c", "type": "command", "name": "Ls", "command": "ls", "icon": null,
                 "note": {"by": "hand"}}]}]}"#;
        let path = file(&dir, Some(items));
        let mut f = LauncherFile::load(&path);
        let named = |name: &str, icon: Option<&str>| {
            NodeKind::Command(CommandItem {
                name: name.into(),
                command: "ls".into(),
                args: Vec::new(),
                history_source: None,
                icon: icon.map(String::from),
            })
        };
        assert!(f.edit(&path, |n| edit::update(n, "c", named("List", Some("x")))).unwrap());
        let folder = saved(&path)["items"][0].clone();
        assert_eq!(folder["color"], "red");
        let item = &folder["children"][0];
        assert_eq!((&item["name"], &item["icon"]), (&"List".into(), &"x".into()));
        assert_eq!(item["note"]["by"], "hand");
        assert!(f.edit(&path, |n| edit::update(n, "c", named("List", None))).unwrap());
        let item = saved(&path)["items"][0]["children"][0].clone();
        assert_eq!((item.get("icon"), &item["note"]["by"]), (None, &"hand".into()));
        assert!(!LauncherFile::load(&path).nodes.is_empty(), "no key twice");
    }

    #[test]
    fn nor_is_one_made_while_there_was_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("launcher.json");
        let mut f = LauncherFile::load(&path);
        std::fs::write(&path, b"\xe9").unwrap();
        assert!(f.edit(&path, push_separator).is_err());
        assert!(!f.reload_if_changed(&path), "read once");
        assert_eq!(std::fs::read(&path).unwrap(), b"\xe9");
        std::fs::remove_file(&path).unwrap();
        assert!(f.edit(&path, push_separator).unwrap(), "deleted to start over");
    }

    #[test]
    fn an_edit_that_is_not_saved_is_not_shown() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some(r#"{"items": []}"#));
        let mut f = LauncherFile::load(&path);
        // No file can replace a folder.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        f.on_disk = None;
        assert!(f.apply(&path, push_separator).is_err());
        assert!(f.reset(&path).is_err());
        assert!(f.nodes.is_empty());
    }

    #[test]
    fn test_get_launcher_config_path() {
        let path = get_launcher_config_path();
        assert!(path.ends_with("launcher.json"));
        assert!(path.to_string_lossy().contains("uti"));
    }

    #[test]
    fn a_missing_file_is_the_default_tree_and_the_first_edit_writes_it() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, None);
        let mut f = LauncherFile::load(&path);
        assert!(f.editable());
        assert_eq!(f.nodes.len(), crate::launcher::default_tree().len());
        assert!(f.edit(&path, push_separator).unwrap());
        let items = saved(&path)["items"].as_array().unwrap().clone();
        assert_eq!(items.len(), 8);
        assert!(items.iter().all(|i| i["id"].as_str().is_some_and(|id| !id.is_empty())));
    }

    #[test]
    fn commands_move_to_items_and_other_keys_stay() {
        let dir = TempDir::new().unwrap();
        let path = file(
            &dir,
            Some(r#"{"commands": [{"id": "a", "name": "A", "command": "a"}], "future": 1}"#),
        );
        let mut f = LauncherFile::load(&path);
        f.edit(&path, push_separator).unwrap();
        let json = saved(&path);
        assert!(json.get("commands").is_none());
        assert_eq!(json["future"], 1);
        assert_eq!(json["items"][0]["id"], "a");
        assert_eq!(json["items"][0]["type"], "command");
    }

    #[test]
    fn commands_beside_items_stay_in_the_file() {
        let dir = TempDir::new().unwrap();
        let text = r#"{"items": [], "commands": [{"name": "A", "command": "a", "note": 1}]}"#;
        let path = file(&dir, Some(text));
        let mut f = LauncherFile::load(&path);
        assert!(f.edit(&path, push_separator).unwrap());
        assert_eq!(saved(&path)["commands"][0]["note"], 1);
        assert_eq!(LauncherFile::load(&path).nodes.len(), 1);
    }

    #[test]
    fn after_a_reset_an_edit_finds_its_item() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, None);
        let mut f = LauncherFile::load(&path);
        f.reset(&path).unwrap();
        let last = f.nodes.last().unwrap().clone();
        assert!(f.edit(&path, |nodes| edit::remove(nodes, &last.id).is_some()).unwrap());
        assert!(!f.nodes.iter().any(|n| n.kind == last.kind));
        assert_eq!(f.nodes.len(), crate::launcher::default_tree().len() - 1);
    }

    #[test]
    fn an_invalid_file_shows_the_default_tree_and_is_not_overwritten() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some("{ not json"));
        let mut f = LauncherFile::load(&path);
        assert!(!f.editable());
        assert!(!f.nodes.is_empty());
        assert!(matches!(f.edit(&path, push_separator), Err(EditError::Invalid(_))));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn unreadable_items_survive_an_edit() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some(r#"{"items": [{"type": "future", "path": "~"}]}"#));
        let mut f = LauncherFile::load(&path);
        f.edit(&path, push_separator).unwrap();
        assert_eq!(saved(&path)["items"][0], serde_json::json!({"type": "future", "path": "~"}));
    }

    #[test]
    fn edits_apply_to_the_file_as_changed_on_disk() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some(r#"{"items": [{"type": "separator", "id": "s"}]}"#));
        let mut f = LauncherFile::load(&path);
        std::fs::write(&path, r#"{"items": [{"type": "folder", "id": "x", "name": "X"}]}"#)
            .unwrap();
        f.edit(&path, push_separator).unwrap();
        let items = saved(&path)["items"].clone();
        assert_eq!(items[0]["id"], "x");
        assert_eq!(items.as_array().unwrap().len(), 2);

        std::fs::write(&path, "broken").unwrap();
        assert!(matches!(f.edit(&path, push_separator), Err(EditError::Invalid(_))));
        assert!(!f.editable());
        assert_eq!(f.nodes.len(), 2, "the items are still shown");
        assert!(!f.reload_if_changed(&path), "unchanged since");
        std::fs::write(&path, r#"{"items": []}"#).unwrap();
        assert!(f.reload_if_changed(&path) && f.editable() && f.nodes.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn reset_waits_for_an_invalid_file_that_is_in_use() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some("{ broken"));
        let mut f = LauncherFile::load(&path);
        let holder = crate::sys::fs::hold(&path);
        f.reset(&path).unwrap();
        holder.join().unwrap();
        assert!(LauncherFile::load(&path).editable());
    }

    #[test]
    fn reset_writes_the_default_tree_even_over_an_invalid_file() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, Some(r#"{ not json, "future": 1"#));
        let mut f = LauncherFile::load(&path);
        f.reset(&path).unwrap();
        assert!(f.editable());
        let items = saved(&path)["items"].as_array().unwrap().clone();
        assert_eq!(items.len(), crate::launcher::default_tree().len());
        assert!(!f.reload_if_changed(&path), "the written file is known");
    }

    #[test]
    fn unchanged_edits_do_not_write() {
        let dir = TempDir::new().unwrap();
        let path = file(&dir, None);
        let mut f = LauncherFile::load(&path);
        assert!(!f.edit(&path, |_| false).unwrap());
        assert!(!path.exists());
    }
}
