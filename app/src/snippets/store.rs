//! Snippets storage
//!
//! Handles loading and saving snippets to JSON file.

use super::SnippetItem;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Snippets configuration file structure
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SnippetsStore {
    #[serde(default)]
    pub items: Vec<SnippetItem>,
    /// The file as last read or written; `None` when it did not exist.
    #[serde(skip)]
    on_disk: Option<String>,
}

impl SnippetsStore {
    /// Get storage file path (~/.config/uti/snippets.json)
    pub fn get_storage_path() -> PathBuf {
        crate::sys::paths::config_dir().join("snippets.json")
    }

    /// Appends a snippet and returns its new id (duplicates are allowed).
    pub fn add(&mut self, value: String, label: Option<String>) -> String {
        let item = SnippetItem::new(value, label);
        let id = item.id.clone();
        self.items.push(item);
        id
    }

    /// Replaces the label and value of snippet `id`; `false` if absent.
    pub fn update(&mut self, id: &str, label: Option<String>, value: String) -> bool {
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return false;
        };
        item.label = label;
        item.value = value;
        true
    }

    /// Removes snippet `id`; `false` if absent.
    pub fn remove(&mut self, id: &str) -> bool {
        let len = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != len
    }

    /// Moves snippet `id` by `delta` positions, clamped to the list;
    /// `false` if absent or already at that end.
    pub fn move_by(&mut self, id: &str, delta: isize) -> bool {
        let Some(from) = self.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let to = from.saturating_add_signed(delta).min(self.items.len() - 1);
        if to == from {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        true
    }

    /// Moves snippet `id` before snippet `before` (to the end for `None`);
    /// `false` if either is absent or the order stays the same.
    pub fn move_before(&mut self, id: &str, before: Option<&str>) -> bool {
        let Some(from) = self.items.iter().position(|i| i.id == id) else {
            return false;
        };
        let to = match before {
            Some(b) => match self.items.iter().position(|i| i.id == b) {
                Some(to) => to,
                None => return false,
            },
            None => self.items.len(),
        };
        if to == from || to == from + 1 {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(if to > from { to - 1 } else { to }, item);
        true
    }
}

impl SnippetsStore {
    /// Reads `path`; empty if there is no file or it is invalid.
    pub fn load(path: &Path) -> Self {
        let on_disk = crate::sys::fs::read_or_keep(path);
        let items = on_disk.as_deref().map(serde_json::from_str::<Self>);
        let items = match items {
            None => Vec::new(),
            Some(Ok(store)) => store.items,
            Some(Err(e)) => {
                eprintln!("Failed to parse snippets: {e}");
                crate::sys::fs::keep_broken(path);
                Vec::new()
            },
        };
        println!("Loaded {} snippets from: {path:?}", items.len());
        Self { items, on_disk }
    }

    /// Reads `path` again if it changed since it was read or written (by
    /// hand); `true` when these are other snippets now. A file that is invalid
    /// is kept beside the next one saved, which has the snippets as they were.
    pub fn reload_if_changed(&mut self, path: &Path) -> bool {
        let now = crate::sys::fs::read_or_keep(path);
        if now == self.on_disk {
            return false;
        }
        let read = now.as_deref().map(serde_json::from_str::<Self>);
        self.on_disk = now;
        match read {
            Some(Ok(store)) => self.items = store.items,
            Some(Err(e)) => {
                eprintln!("Failed to parse snippets: {e}");
                crate::sys::fs::keep_broken(path);
                return false;
            },
            None if path.exists() => return false,
            None => self.items.clear(),
        }
        true
    }

    /// Writes the snippets to `path`.
    pub fn save(&mut self, path: &Path) -> Result<(), std::io::Error> {
        let json = serde_json::to_string_pretty(self)?;
        crate::sys::fs::write_atomic(path, json.as_bytes())?;
        println!("Saved {} snippets to: {path:?}", self.items.len());
        self.on_disk = Some(json);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_get_storage_path() {
        let path = SnippetsStore::get_storage_path();
        assert!(path.ends_with("snippets.json"));
        assert!(path.to_string_lossy().contains("uti"));
    }

    #[test]
    fn a_file_edited_by_hand_is_read_again() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        let mut s = store(&["a"]);
        s.save(&path).unwrap();
        assert!(!s.reload_if_changed(&path));
        store(&["a", "by hand"]).save(&path).unwrap();
        assert!(s.reload_if_changed(&path));
        assert_eq!(values(&s), ["a", "by hand"]);
    }

    #[test]
    fn a_mistake_in_the_file_loses_no_snippets() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        let mut s = store(&["a", "b"]);
        s.save(&path).unwrap();
        for broken in [&b"{\"items\": [],}"[..], b"{\0}\0\xff"] {
            std::fs::write(&path, broken).unwrap();
            assert!(!s.reload_if_changed(&path));
            assert_eq!(values(&s), ["a", "b"]);
            assert_eq!(std::fs::read(dir.path().join("snippets.json.broken")).unwrap(), broken);
        }
        std::fs::remove_file(&path).unwrap();
        s.save(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(s.reload_if_changed(&path));
        assert!(s.items.is_empty());
    }

    #[test]
    fn test_default_store_is_empty() {
        let store = SnippetsStore::default();
        assert!(store.items.is_empty());
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("snippets.json");

        let mut store = SnippetsStore::default();
        store.items.push(SnippetItem::new("test".to_string(), Some("Test".to_string())));

        // Save
        let json = serde_json::to_string_pretty(&store).unwrap();
        std::fs::write(&path, json).unwrap();

        // Load
        let contents = std::fs::read_to_string(&path).unwrap();
        let loaded: SnippetsStore = serde_json::from_str(&contents).unwrap();

        assert_eq!(loaded.items.len(), 1);
        assert_eq!(loaded.items[0].value, "test");
    }

    #[test]
    fn test_deserialize_empty_store() {
        let json = r#"{"items": []}"#;
        let store: SnippetsStore = serde_json::from_str(json).unwrap();
        assert!(store.items.is_empty());
    }

    fn store(values: &[&str]) -> SnippetsStore {
        let mut s = SnippetsStore::default();
        for v in values {
            s.add((*v).to_string(), None);
        }
        s
    }

    fn values(s: &SnippetsStore) -> Vec<&str> {
        s.items.iter().map(|i| i.value.as_str()).collect()
    }

    #[test]
    fn add_appends_and_allows_duplicates() {
        let mut s = store(&["a"]);
        let id = s.add("a".to_string(), Some("A".to_string()));
        assert_eq!(values(&s), ["a", "a"]);
        assert_eq!(s.items[1].id, id);
        assert_ne!(s.items[0].id, id);
        assert_eq!(s.items[1].label.as_deref(), Some("A"));
    }

    #[test]
    fn update_changes_label_and_value_by_id() {
        let mut s = store(&["a", "b"]);
        let id = s.items[1].id.clone();
        assert!(s.update(&id, Some("B".to_string()), "bb".to_string()));
        assert_eq!(values(&s), ["a", "bb"]);
        assert_eq!(s.items[1].label.as_deref(), Some("B"));
        assert!(!s.update("missing", None, "x".to_string()));
    }

    #[test]
    fn remove_by_id() {
        let mut s = store(&["a", "b"]);
        let id = s.items[0].id.clone();
        assert!(s.remove(&id));
        assert_eq!(values(&s), ["b"]);
        assert!(!s.remove(&id));
    }

    #[test]
    fn move_by_clamps_at_both_ends() {
        let mut s = store(&["a", "b", "c"]);
        let a = s.items[0].id.clone();
        assert!(s.move_by(&a, 1));
        assert_eq!(values(&s), ["b", "a", "c"]);
        assert!(s.move_by(&a, 5));
        assert_eq!(values(&s), ["b", "c", "a"]);
        assert!(!s.move_by(&a, 1));
        assert!(s.move_by(&a, -2));
        assert_eq!(values(&s), ["a", "b", "c"]);
        assert!(!s.move_by(&a, -1));
        assert!(!s.move_by("missing", 1));
    }

    #[test]
    fn move_before_another_or_to_the_end() {
        let mut s = store(&["a", "b", "c"]);
        let id = |s: &SnippetsStore, i: usize| s.items[i].id.clone();
        let (a, c) = (id(&s, 0), id(&s, 2));
        assert!(s.move_before(&c, Some(&a)));
        assert_eq!(values(&s), ["c", "a", "b"]);
        assert!(s.move_before(&c, None));
        assert_eq!(values(&s), ["a", "b", "c"]);
        let b = id(&s, 1);
        assert!(!s.move_before(&b, Some(&b)), "before itself");
        assert!(!s.move_before(&b, Some(&c)), "before its next one");
        assert!(!s.move_before(&c, None), "already last");
        assert!(!s.move_before(&b, Some("missing")));
        assert!(s.move_before(&a, Some(&c)));
        assert_eq!(values(&s), ["b", "a", "c"]);
    }

    #[test]
    fn test_deserialize_missing_items_defaults_to_empty() {
        let json = r#"{}"#;
        let store: SnippetsStore = serde_json::from_str(json).unwrap();
        assert!(store.items.is_empty());
    }
}
