//! Clipboard history storage with LRU eviction
//!
//! Manages clipboard history persistence to JSON file with configurable
//! maximum item limit. Uses LRU (Least Recently Used) strategy for eviction.

use super::ClipboardItem;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize)]
pub struct ClipboardStore {
    /// List of clipboard items, sorted by timestamp (newest first)
    pub items: Vec<ClipboardItem>,
    /// Maximum number of items to keep
    pub max_items: usize,
    /// The file could be neither read nor kept.
    #[serde(skip)]
    at_risk: bool,
}

impl ClipboardStore {
    /// Creates a new clipboard store with default settings
    ///
    /// Default max_items is 50.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            max_items: 50,
            at_risk: false,
        }
    }

    /// Creates a new clipboard store with a custom item limit
    ///
    /// # Arguments
    ///
    /// * `max_items` - Maximum number of items to store
    #[allow(dead_code)]
    pub fn new_with_limit(max_items: usize) -> Self {
        Self {
            items: Vec::new(),
            max_items,
            at_risk: false,
        }
    }

    /// Loads clipboard store from file
    ///
    /// Returns a new empty store if file doesn't exist or is invalid.
    ///
    /// # Arguments
    ///
    /// * `path` - Path to the JSON storage file
    pub fn load(path: &Path) -> Self {
        let mut at_risk = false;
        let content = crate::sys::fs::read_or_keep(path, &mut at_risk);
        let mut store = content.map_or_else(Self::new, |content| {
            serde_json::from_str(&content).unwrap_or_else(|e| {
                eprintln!("Failed to parse clipboard history: {e}");
                at_risk = !crate::sys::fs::keep_broken(path);
                Self::new()
            })
        });
        store.at_risk = at_risk;
        store
    }

    /// Saves clipboard store to file
    ///
    /// Creates parent directories if they don't exist.
    ///
    /// # Arguments
    ///
    /// * `path` - Path to the JSON storage file
    ///
    /// # Errors
    ///
    /// Returns error if file write fails
    pub fn save(&mut self, path: &Path) -> Result<(), std::io::Error> {
        let json = serde_json::to_string_pretty(self)?;
        crate::sys::fs::replace(path, json.as_bytes(), &mut self.at_risk)
    }

    /// Removes the item with `id`; returns it and where it was.
    pub fn remove_by_id(&mut self, id: &str) -> Option<(usize, ClipboardItem)> {
        let index = self.items.iter().position(|item| item.id == id)?;
        Some((index, self.items.remove(index)))
    }

    /// Puts a removed item back at `index`, unless its text was copied again
    /// since. The limit still holds.
    pub fn restore(&mut self, index: usize, item: ClipboardItem) {
        if self.items.iter().any(|i| i.text == item.text) {
            return;
        }
        self.items.insert(index.min(self.items.len()), item);
        self.items.truncate(self.max_items);
    }

    /// Loads the history from its XDG data location
    ///
    /// Moves the pre-v0.3 file from `~/.config/uti/clipboard.json` first.
    pub fn load_default() -> Self {
        Self::load_migrating(
            &crate::sys::paths::legacy_clipboard_history(),
            &crate::sys::paths::clipboard_history(),
        )
    }

    /// Loads `path`, first moving `legacy` there if needed. A migrated file is
    /// saved right away so the generated ids are persisted.
    pub fn load_migrating(legacy: &Path, path: &Path) -> Self {
        let migrated = crate::sys::paths::migrate_file(legacy, path).unwrap_or_else(|e| {
            eprintln!("Failed to migrate clipboard history: {}", e);
            false
        });
        crate::sys::fs::remove_leftovers(path);
        let mut store = Self::load(path);
        if migrated {
            if let Err(e) = store.save(path) {
                eprintln!("Failed to save migrated clipboard history: {}", e);
            }
        }
        store
    }

    /// Adds a new item to the clipboard history
    ///
    /// If the item already exists (same text), updates its timestamp.
    /// Enforces max_items limit by removing oldest items.
    ///
    /// # Arguments
    ///
    /// * `text` - The clipboard text content; one over [`super::MAX_BYTES`]
    ///   is left out
    pub fn add(&mut self, text: String) {
        if text.len() > super::MAX_BYTES {
            return;
        }
        // Remove existing item with same text if present
        self.items.retain(|item| item.text != text);

        // Add new item at the beginning (most recent)
        self.items.insert(0, ClipboardItem::new(text));

        // Enforce max_items limit
        if self.items.len() > self.max_items {
            self.items.truncate(self.max_items);
        }
    }

    /// Gets the storage file path
    ///
    /// `$XDG_DATA_HOME/uti/clipboard.json` (see [`crate::sys::paths`])
    pub fn get_storage_path() -> PathBuf {
        crate::sys::paths::clipboard_history()
    }
}

impl Default for ClipboardStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_new_creates_empty_store() {
        let store = ClipboardStore::new();
        assert_eq!(store.items.len(), 0);
        assert_eq!(store.max_items, 50);
    }

    #[test]
    fn test_new_with_limit_sets_custom_limit() {
        let store = ClipboardStore::new_with_limit(5);
        assert_eq!(store.max_items, 5);
    }

    #[test]
    fn test_add_inserts_item_at_beginning() {
        let mut store = ClipboardStore::new();
        store.add("first".to_string());
        store.add("second".to_string());

        assert_eq!(store.items.len(), 2);
        assert_eq!(store.items[0].text, "second");
        assert_eq!(store.items[1].text, "first");
    }

    #[test]
    fn test_add_removes_duplicate_and_updates_timestamp() {
        let mut store = ClipboardStore::new();
        store.add("item1".to_string());
        std::thread::sleep(std::time::Duration::from_secs(1));
        store.add("item2".to_string());

        let first_timestamp = store.items[1].timestamp;

        std::thread::sleep(std::time::Duration::from_secs(1));
        store.add("item1".to_string());

        // Should still have 2 items
        assert_eq!(store.items.len(), 2);
        // item1 should be first now
        assert_eq!(store.items[0].text, "item1");
        // Timestamp should be updated (newer)
        assert!(store.items[0].timestamp > first_timestamp);
    }

    #[test]
    fn test_add_enforces_max_items_limit() {
        let mut store = ClipboardStore::new_with_limit(3);
        store.add("item1".to_string());
        store.add("item2".to_string());
        store.add("item3".to_string());
        store.add("item4".to_string());

        assert_eq!(store.items.len(), 3);
        // Most recent items should be kept
        assert_eq!(store.items[0].text, "item4");
        assert_eq!(store.items[1].text, "item3");
        assert_eq!(store.items[2].text, "item2");
        // item1 should be evicted
        assert!(!store.items.iter().any(|i| i.text == "item1"));
    }

    #[test]
    fn test_load_returns_empty_store_when_file_not_exists() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("nonexistent.json");

        let store = ClipboardStore::load(&path);
        assert_eq!(store.items.len(), 0);
        assert_eq!(store.max_items, 50);
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("test_clipboard.json");

        let mut store = ClipboardStore::new_with_limit(5);
        store.add("test1".to_string());
        store.add("test2".to_string());

        store.save(&path).unwrap();

        let loaded = ClipboardStore::load(&path);
        assert_eq!(loaded.items.len(), 2);
        assert_eq!(loaded.max_items, 5);
        assert_eq!(loaded.items[0].text, "test2");
        assert_eq!(loaded.items[1].text, "test1");
    }

    #[test]
    fn test_save_creates_parent_directories() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("nested").join("dir").join("clipboard.json");

        let mut store = ClipboardStore::new();
        store.save(&path).unwrap();

        assert!(path.exists());
    }

    #[test]
    fn test_load_returns_empty_store_on_invalid_json() {
        let temp_dir = TempDir::new().unwrap();
        let path = temp_dir.path().join("invalid.json");

        fs::write(&path, "invalid json content").unwrap();

        let store = ClipboardStore::load(&path);
        assert_eq!(store.items.len(), 0);
    }

    #[test]
    fn a_history_that_cannot_be_read_is_not_replaced() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("clipboard.json");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside"), "mine").unwrap();
        let mut store = ClipboardStore::load(&path);
        store.add("new".to_string());
        store.save(&path).unwrap();
        let kept = dir.path().join("clipboard.json.broken/inside");
        assert_eq!(fs::read_to_string(kept).unwrap(), "mine");
        assert_eq!(ClipboardStore::load(&path).items[0].text, "new");
    }

    #[test]
    fn legacy_items_without_id_get_unique_ids() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("clipboard.json");
        fs::write(
            &path,
            r#"{"items":[{"text":"a","timestamp":1},{"text":"b","timestamp":2}],"max_items":50}"#,
        )
        .unwrap();

        let store = ClipboardStore::load(&path);

        assert_eq!(store.items.len(), 2);
        assert!(!store.items[0].id.is_empty());
        assert_ne!(store.items[0].id, store.items[1].id);
    }

    #[test]
    fn ids_survive_save_and_load() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("clipboard.json");
        let mut store = ClipboardStore::new();
        store.add("x".to_string());
        let id = store.items[0].id.clone();
        store.save(&path).unwrap();

        assert_eq!(ClipboardStore::load(&path).items[0].id, id);
    }

    #[test]
    fn remove_by_id_removes_only_that_item() {
        let mut store = ClipboardStore::new();
        store.add("first".to_string());
        store.add("second".to_string());
        let first_id = store.items[1].id.clone();

        assert_eq!(
            store.remove_by_id(&first_id).map(|(at, i)| (at, i.id)),
            Some((1, first_id.clone()))
        );
        assert!(store.remove_by_id(&first_id).is_none());

        let texts: Vec<_> = store.items.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, vec!["second"]);
    }

    #[test]
    fn migrated_history_is_saved_with_ids() {
        let dir = TempDir::new().unwrap();
        let legacy = dir.path().join("config/clipboard.json");
        let path = dir.path().join("data/clipboard.json");
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, r#"{"items":[{"text":"a","timestamp":1}],"max_items":50}"#).unwrap();

        let store = ClipboardStore::load_migrating(&legacy, &path);

        assert!(!legacy.exists());
        let on_disk = ClipboardStore::load(&path);
        assert_eq!(on_disk.items[0].id, store.items[0].id);
    }

    #[test]
    fn a_removed_item_goes_back_to_its_place() {
        let mut store = ClipboardStore::new_with_limit(3);
        ["a", "b", "c"].into_iter().for_each(|t| store.add(t.to_string()));
        let texts = |s: &ClipboardStore| s.items.iter().map(|i| i.text.clone()).collect::<Vec<_>>();
        let id = store.items[1].id.clone();
        let (at, item) = store.remove_by_id(&id).unwrap();
        store.restore(at, item.clone());
        assert_eq!(texts(&store), ["c", "b", "a"]);
        assert_eq!(store.items[1].id, id);
        // Copied again meanwhile: once is enough.
        store.restore(0, item.clone());
        assert_eq!(texts(&store), ["c", "b", "a"]);
        // The limit holds, and a place past the end is the end.
        store.remove_by_id(&id);
        store.add("d".to_string());
        store.restore(0, item.clone());
        assert_eq!(texts(&store), ["b", "d", "c"]);
        store.items.truncate(1);
        store.items[0].text = "e".to_string();
        store.restore(9, item);
        assert_eq!(texts(&store), ["e", "b"]);
    }
}
