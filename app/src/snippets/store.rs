//! Snippets storage
//!
//! Handles loading and saving snippets to JSON file.

use super::SnippetItem;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Snippets configuration file structure
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SnippetsStore {
    #[serde(default)]
    pub items: Vec<SnippetItem>,
    /// Keys this version does not know, kept when saving.
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
    /// The file could be neither read nor kept.
    #[serde(skip)]
    at_risk: bool,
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

    /// Removes snippet `id`; returns it and where it was.
    pub fn remove(&mut self, id: &str) -> Option<(usize, SnippetItem)> {
        let index = self.items.iter().position(|i| i.id == id)?;
        Some((index, self.items.remove(index)))
    }

    /// Puts a removed snippet back at `index`; `false` if it is there again.
    pub fn restore(&mut self, index: usize, item: SnippetItem) -> bool {
        if self.items.iter().any(|i| i.id == item.id) {
            return false;
        }
        self.items.insert(index.min(self.items.len()), item);
        true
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
        let mut at_risk = false;
        let on_disk = crate::sys::fs::read_or_keep(path, &mut at_risk);
        let mut store = match on_disk.as_deref().map(Self::parse) {
            None => Self::default(),
            Some(Ok(store)) => store,
            Some(Err(e)) => {
                eprintln!("Failed to parse snippets: {e}");
                at_risk = !crate::sys::fs::keep_broken(path);
                Self::default()
            },
        };
        println!("Loaded {} snippets from: {path:?}", store.items.len());
        store.on_disk = on_disk;
        store.at_risk = at_risk;
        store
    }

    /// The snippets of a file. One without an id, or with that of another (a
    /// copy made by hand), gets an id of its own: edits find snippets by it.
    fn parse(text: &str) -> serde_json::Result<Self> {
        let mut store: Self = serde_json::from_str(text)?;
        let mut seen = HashSet::new();
        for item in &mut store.items {
            if item.id.is_empty() || !seen.insert(item.id.clone()) {
                item.id = uuid::Uuid::new_v4().to_string();
            }
        }
        Ok(store)
    }

    /// Reads `path` again if it changed since it was read or written (by
    /// hand); `true` when these are other snippets now. A file that is invalid
    /// is kept beside the next one saved, which has the snippets as they were.
    pub fn reload_if_changed(&mut self, path: &Path) -> bool {
        let now = crate::sys::fs::read_or_keep(path, &mut self.at_risk);
        if now == self.on_disk {
            return false;
        }
        let read = now.as_deref().map(Self::parse);
        self.on_disk = now;
        match read {
            Some(Ok(store)) => {
                self.items = store.items;
                self.extra = store.extra;
            },
            Some(Err(e)) => {
                eprintln!("Failed to parse snippets: {e}");
                self.at_risk = !crate::sys::fs::keep_broken(path);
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
        crate::sys::fs::replace(path, json.as_bytes(), &mut self.at_risk)?;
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
    fn a_snippet_copied_by_hand_is_one_of_its_own() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        let text = r#"{"items": [{"id": "a", "value": "1"}, {"id": "a", "value": "2"},
            {"value": "3"}, {"value": "4"}]}"#;
        for reload in [false, true] {
            let mut s = SnippetsStore::default();
            std::fs::write(&path, text).unwrap();
            if reload {
                assert!(s.reload_if_changed(&path));
            } else {
                s = SnippetsStore::load(&path);
            }
            assert_eq!(s.items[0].id, "a");
            let (second, third) = (s.items[1].id.clone(), s.items[2].id.clone());
            assert!(s.update(&second, None, "two".into()) && s.remove(&third).is_some());
            assert_eq!(values(&s), ["1", "two", "4"]);
        }
    }

    #[test]
    fn keys_this_version_does_not_know_stay() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        let text = r#"{"items": [{"id": "a", "value": "1", "note": "mine"}], "future": [1]}"#;
        std::fs::write(&path, text).unwrap();
        let mut s = SnippetsStore::load(&path);
        s.add("2".into(), None);
        s.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["items"][0]["note"], "mine");
        assert_eq!(saved["future"][0], 1);
        assert_eq!(saved.as_object().unwrap().len(), 2);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_replaced() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("snippets.json");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("inside"), "mine").unwrap();
        for load in [true, false] {
            let mut s = SnippetsStore::default();
            if load {
                s = SnippetsStore::load(&path);
            } else {
                assert!(!s.reload_if_changed(&path));
            }
            s.add("new".into(), None);
            s.save(&path).unwrap();
            let kept = dir.path().join("snippets.json.broken");
            assert_eq!(std::fs::read_to_string(kept.join("inside")).unwrap(), "mine");
            assert_eq!(values(&SnippetsStore::load(&path)), ["new"]);
            std::fs::remove_file(&path).unwrap();
            std::fs::rename(kept, &path).unwrap();
        }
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
        }
        for (name, broken) in [
            ("snippets.json.broken", &b"{\"items\": [],}"[..]),
            ("snippets.json.broken-2", b"{\0}\0\xff"),
        ] {
            assert_eq!(std::fs::read(dir.path().join(name)).unwrap(), broken);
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
        assert!(s.remove(&id).is_some());
        assert_eq!(values(&s), ["b"]);
        assert!(s.remove(&id).is_none());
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

    #[test]
    fn a_removed_snippet_goes_back_to_its_place() {
        let mut s = store(&["a", "b", "c"]);
        let id = s.items[1].id.clone();
        let (at, item) = s.remove(&id).unwrap();
        assert!(s.restore(at, item.clone()));
        assert_eq!(values(&s), ["a", "b", "c"]);
        assert!(!s.restore(0, item.clone()), "it is there");
        s.items.clear();
        assert!(s.restore(at, item));
        assert_eq!(values(&s), ["b"]);
    }
}
