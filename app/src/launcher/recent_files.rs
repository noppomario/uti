//! Recent files module for reading system file history
//!
//! Reads recent files from:
//! - ~/.local/share/recently-used.xbel (freedesktop standard)
//! - VSCode storage.json (openedPathsList)

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{LazyLock, Mutex};

use quick_xml::de::from_str;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::HistorySource;

/// Maximum number of files to return per command
pub const MAX_FILES_PER_COMMAND: usize = 10;

/// Recent file entry returned to frontend
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub timestamp: String,
}

// XBEL XML structures for deserialization

#[derive(Debug, Deserialize)]
struct Xbel {
    #[serde(rename = "bookmark", default)]
    bookmarks: Vec<Bookmark>,
}

#[derive(Debug, Deserialize)]
struct Bookmark {
    #[serde(rename = "@href")]
    href: String,
    #[serde(rename = "@visited")]
    visited: Option<String>,
    #[serde(rename = "@modified")]
    modified: Option<String>,
    #[serde(default)]
    info: Option<BookmarkInfo>,
}

#[derive(Debug, Deserialize)]
struct BookmarkInfo {
    /// One for each program that keeps something about the file.
    #[serde(default)]
    metadata: Vec<Metadata>,
}

#[derive(Debug, Deserialize)]
struct Metadata {
    #[serde(rename = "applications", default)]
    applications: Option<Applications>,
}

#[derive(Debug, Deserialize)]
struct Applications {
    #[serde(rename = "application", default)]
    apps: Vec<Application>,
}

#[derive(Debug, Deserialize)]
struct Application {
    #[serde(rename = "@name")]
    name: String,
}

/// Get the path to the recently-used.xbel file
fn get_xbel_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("recently-used.xbel")
}

/// Decode a file:// URI to a file path
pub fn decode_file_uri(uri: &str) -> Option<String> {
    if !uri.starts_with("file://") {
        return None;
    }

    super::external::decode_local(&uri[7..])
}

/// Extract filename from path
fn get_filename(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_string()
}

/// Files of the histories that were not there when [`look_for_gone`] looked.
static GONE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

/// What to list of a history: not the files known to be gone. Takes no more
/// of `files` than that needs.
pub fn listed(files: impl IntoIterator<Item = RecentFile>) -> Vec<RecentFile> {
    let gone = GONE.lock().unwrap();
    files
        .into_iter()
        .filter(|file| !gone.contains(&file.path))
        .take(MAX_FILES_PER_COMMAND)
        .collect()
}

/// Looks in the background which files of the system's history and of
/// `sources` are gone. A list only uses what was found before: a server that
/// does not answer holds a file for minutes, and must not hold uti.
pub fn look_for_gone(sources: Vec<HistorySource>) {
    static LOOKER: LazyLock<Sender<Vec<HistorySource>>> = LazyLock::new(|| {
        let (tx, rx) = channel::<Vec<HistorySource>>();
        // Without the thread, nothing is known to be gone.
        let _ = std::thread::Builder::new().spawn(move || {
            while let Ok(first) = rx.recv() {
                // Asked several times since the last look: once is enough.
                let sources = rx.try_iter().last().unwrap_or(first);
                note_gone(crate::sys::recent::files());
                for source in &sources {
                    note_gone(source.recent_files());
                }
            }
        });
        tx
    });
    let _ = LOOKER.send(sources);
}

fn note_gone(files: impl IntoIterator<Item = RecentFile>) {
    for RecentFile { path, .. } in files {
        // Not locked while the file system is asked.
        let is_gone = matches!(Path::new(&path).try_exists(), Ok(false));
        let mut gone = GONE.lock().unwrap();
        if is_gone {
            gone.insert(path);
        } else {
            gone.remove(&path);
        }
    }
}

/// Get recent files from recently-used.xbel
///
/// # Arguments
///
/// * `app_name` - Application name to filter by (optional, e.g., "org.gnome.Nautilus")
///   - Required when using system XBEL (custom_path is None)
///   - Optional when using per-app XBEL (custom_path is Some)
/// * `custom_path` - Optional custom path to XBEL file (supports ~ expansion)
///
/// # Returns
///
/// Vector of recent files, sorted by timestamp (newest first)
pub fn get_recent_files_from_xbel(
    app_name: Option<&str>,
    custom_path: Option<&str>,
) -> Vec<RecentFile> {
    let xbel_path = match custom_path {
        Some(p) => expand_tilde(p),
        None => get_xbel_path(),
    };

    let content = match fs::read_to_string(&xbel_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to read recently-used.xbel: {}", e);
            return Vec::new();
        },
    };

    match app_name {
        Some(name) => files_from_xbel(&content, |apps| apps.contains(&name)),
        None => files_from_xbel(&content, |_| true),
    }
}

/// Recent files of the system XBEL recorded under any of `names`, newest
/// first.
pub fn get_recent_files_for_apps(names: &[String]) -> Vec<RecentFile> {
    let Ok(content) = fs::read_to_string(get_xbel_path()) else {
        return Vec::new();
    };
    files_from_xbel(&content, |apps| apps.iter().any(|a| names.iter().any(|n| n == a)))
}

/// Application names of a bookmark.
fn bookmark_apps(b: &Bookmark) -> Vec<&str> {
    b.info
        .as_ref()
        .into_iter()
        .flat_map(|info| &info.metadata)
        .filter_map(|m| m.applications.as_ref())
        .flat_map(|apps| &apps.apps)
        .map(|a| a.name.as_str())
        .collect()
}

/// Files of an XBEL document whose application names pass `keep`, newest
/// first.
fn files_from_xbel(content: &str, keep: impl Fn(&[&str]) -> bool) -> Vec<RecentFile> {
    let xbel: Xbel = match from_str(content) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("Failed to parse recently-used.xbel: {}", e);
            return Vec::new();
        },
    };
    let mut files: Vec<RecentFile> = xbel
        .bookmarks
        .iter()
        .filter(|b| keep(&bookmark_apps(b)))
        .filter_map(|b| {
            let path = decode_file_uri(&b.href)?;
            Some(RecentFile {
                name: get_filename(&path),
                path,
                // GLib sets `visited` only when a file is first added.
                timestamp: b.visited.clone().max(b.modified.clone()).unwrap_or_default(),
            })
        })
        .collect();
    files.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    files
}

/// Application names in the system `recently-used.xbel`.
pub fn get_available_apps() -> Vec<String> {
    let Ok(content) = fs::read_to_string(get_xbel_path()) else {
        return Vec::new();
    };
    let Ok(xbel) = from_str::<Xbel>(&content) else {
        return Vec::new();
    };
    let mut apps: Vec<String> = xbel
        .bookmarks
        .iter()
        .flat_map(|b| bookmark_apps(b).into_iter().map(String::from))
        .collect();
    apps.sort();
    apps.dedup();
    apps
}

/// Expand tilde to home directory
fn expand_tilde(path: &str) -> PathBuf {
    if let Some(stripped) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    PathBuf::from(path)
}

/// Get recent files from VSCode state.vscdb SQLite database
///
/// VSCode stores recent files in `state.vscdb` SQLite database.
/// The key `history.recentlyOpenedPathsList` contains JSON with entries array.
/// Each entry has either `fileUri` (for files), `folderUri` (for folders),
/// or `workspace.configPath` (for workspaces).
///
/// # Arguments
///
/// * `vscdb_path` - Path to state.vscdb (supports ~ expansion)
///
/// # Returns
///
/// Vector of recent files
pub fn get_recent_files_from_vscode(vscdb_path: &str) -> Vec<RecentFile> {
    let path = expand_tilde(vscdb_path);

    // Open SQLite database (read-only)
    let conn = match rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to open VSCode state.vscdb at {:?}: {}", path, e);
            return Vec::new();
        },
    };

    // VS Code may be writing: rather no files than a popup that hangs.
    let _ = conn.busy_timeout(std::time::Duration::from_millis(100));

    // Query the history.recentlyOpenedPathsList key
    let query_result: Result<String, _> = conn.query_row(
        "SELECT value FROM ItemTable WHERE key = 'history.recentlyOpenedPathsList'",
        [],
        |row| row.get(0),
    );

    let json_str = match query_result {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to query VSCode recent files: {}", e);
            return Vec::new();
        },
    };

    let json: Value = match serde_json::from_str(&json_str) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to parse VSCode recent files JSON: {}", e);
            return Vec::new();
        },
    };

    // Navigate to entries array
    let entries = match json.get("entries").and_then(|v| v.as_array()) {
        Some(arr) => arr,
        None => {
            eprintln!("No entries found in VSCode recent files");
            return Vec::new();
        },
    };

    entries
        .iter()
        .filter_map(|entry| {
            // Try fileUri first (individual files), then folderUri (folders),
            // then workspace.configPath (workspaces)
            let uri = entry
                .get("fileUri")
                .or_else(|| entry.get("folderUri"))
                .or_else(|| entry.get("workspace").and_then(|w| w.get("configPath")))
                .and_then(|v| v.as_str())?;

            let path = decode_file_uri(uri)?;
            let name = get_filename(&path);

            Some(RecentFile {
                path,
                name,
                timestamp: String::new(), // VSCode doesn't store timestamps
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore] // Run with: cargo test test_real_system -- --ignored --nocapture
    fn test_real_system_apps() {
        let apps = get_available_apps();
        println!("Available apps in recently-used.xbel:");
        for app in &apps {
            println!("  - {}", app);
        }
        assert!(!apps.is_empty(), "Should have at least one app");
    }

    #[test]
    #[ignore] // Run with: cargo test test_real_system -- --ignored --nocapture
    fn test_real_system_nautilus() {
        // System XBEL with app filter
        let files = get_recent_files_from_xbel(Some("org.gnome.Nautilus"), None);
        println!("Recent files for org.gnome.Nautilus:");
        for file in &files {
            println!("  - {} ({})", file.name, file.path);
        }
    }

    #[test]
    #[ignore] // Run with: cargo test test_real_system -- --ignored --nocapture
    fn test_real_system_text_editor() {
        // Per-app XBEL without filter (all entries from custom path)
        let files = get_recent_files_from_xbel(
            None,
            Some("~/.local/share/org.gnome.TextEditor/recently-used.xbel"),
        );
        println!("Recent files for gnome-text-editor:");
        for file in &files {
            println!("  - {} ({})", file.name, file.path);
        }
    }

    #[test]
    fn test_decode_file_uri_simple() {
        let uri = "file:///home/user/test.txt";
        assert_eq!(decode_file_uri(uri), Some("/home/user/test.txt".to_string()));
    }

    #[test]
    fn test_decode_file_uri_with_spaces() {
        let uri = "file:///home/user/My%20Documents/test.txt";
        assert_eq!(decode_file_uri(uri), Some("/home/user/My Documents/test.txt".to_string()));
    }

    #[test]
    fn test_decode_file_uri_with_japanese() {
        let uri = "file:///home/user/%E3%83%86%E3%82%B9%E3%83%88.txt";
        assert_eq!(decode_file_uri(uri), Some("/home/user/テスト.txt".to_string()));
    }

    #[test]
    fn test_decode_file_uri_non_file() {
        let uri = "https://example.com/test.txt";
        assert_eq!(decode_file_uri(uri), None);
    }

    #[test]
    fn test_get_filename() {
        assert_eq!(get_filename("/home/user/test.txt"), "test.txt");
        assert_eq!(get_filename("/home/user/folder/"), "folder");
        assert_eq!(get_filename("test.txt"), "test.txt");
    }

    #[test]
    fn test_get_xbel_path() {
        let path = get_xbel_path();
        assert!(path.ends_with("recently-used.xbel"));
    }

    #[test]
    fn test_parse_xbel_sample() {
        let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0">
  <bookmark href="file:///home/user/test.txt" visited="2025-01-01T12:00:00Z">
    <info>
      <metadata owner="http://freedesktop.org">
        <applications>
          <application name="org.gnome.TextEditor"/>
        </applications>
      </metadata>
    </info>
  </bookmark>
</xbel>"#;

        let xbel: Xbel = from_str(sample).expect("Failed to parse sample XBEL");
        assert_eq!(xbel.bookmarks.len(), 1);
        assert_eq!(xbel.bookmarks[0].href, "file:///home/user/test.txt");
        let files = files_from_xbel(sample, |apps| apps.contains(&"org.gnome.TextEditor"));
        assert_eq!(files[0].name, "test.txt");
        assert!(files_from_xbel(sample, |apps| apps.contains(&"loupe")).is_empty());
    }

    #[test]
    fn a_file_may_have_metadata_of_several_programs() {
        let meta = |app: &str| {
            format!(
                r#"<metadata owner="{app}"><applications><application name="{app}"/></applications></metadata>"#
            )
        };
        let sample = format!(
            r#"<xbel><bookmark href="file:///a"><title>A</title><info>{}{}<metadata owner="c"/></info></bookmark>
            <bookmark href="file:///b"/></xbel>"#,
            meta("a"),
            meta("b")
        );
        for app in ["a", "b"] {
            assert_eq!(files_from_xbel(&sample, |apps| apps.contains(&app)).len(), 1);
        }
        assert_eq!(files_from_xbel(&sample, |_| true).len(), 2);
    }

    #[test]
    fn deleted_files_leave_their_place_to_others() {
        let dir = tempfile::tempdir().unwrap();
        let file = |i: usize| RecentFile {
            path: dir.path().join(i.to_string()).to_string_lossy().into_owned(),
            name: i.to_string(),
            timestamp: String::new(),
        };
        let files: Vec<_> = (0..MAX_FILES_PER_COMMAND + 3).map(file).collect();
        for f in &files[2..] {
            fs::write(&f.path, "").unwrap();
        }
        assert_eq!(listed(files.clone())[0].name, "0", "not looked at yet");
        note_gone(files.clone());
        assert_eq!(listed(files.clone()), files[2..MAX_FILES_PER_COMMAND + 2]);
        fs::write(&files[1].path, "").unwrap();
        note_gone(files.clone());
        assert_eq!(listed(files.clone())[0].name, "1", "it is back");
    }

    #[test]
    fn a_database_in_use_does_not_hold_uti() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.vscdb");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE ItemTable (key TEXT, value TEXT); BEGIN EXCLUSIVE;")
            .unwrap();
        let start = std::time::Instant::now();
        assert!(get_recent_files_from_vscode(path.to_str().unwrap()).is_empty());
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn test_expand_tilde() {
        let path = expand_tilde("~/test");
        assert!(path.ends_with("test"));
        assert!(!path.to_string_lossy().contains("~"));
    }

    #[test]
    fn test_expand_tilde_no_tilde() {
        let path = expand_tilde("/home/user/test");
        assert_eq!(path, PathBuf::from("/home/user/test"));
    }

    #[test]
    fn test_parse_vscode_state_db() {
        // Create a temp SQLite database with the same structure as VSCode's state.vscdb
        let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
        let db_path = temp_dir.path().join("state.vscdb");

        let conn = rusqlite::Connection::open(&db_path).expect("Failed to create test db");
        conn.execute("CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value TEXT)", [])
            .expect("Failed to create table");

        for name in ["project 1", "test.txt", "x.code-workspace"] {
            fs::write(temp_dir.path().join(name), "").unwrap();
        }
        let base = temp_dir.path().to_string_lossy().replace('\\', "/");
        let base = base.trim_start_matches('/');
        let sample_json = format!(
            r#"{{"entries":[{{"folderUri":"file:///{base}/project%201"}},{{"fileUri":"file:///{base}/test.txt"}},{{"workspace":{{"configPath":"file:///{base}/x.code-workspace"}}}}]}}"#
        );
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            ["history.recentlyOpenedPathsList", &sample_json],
        )
        .expect("Failed to insert test data");

        let files = get_recent_files_from_vscode(db_path.to_str().unwrap());
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["project 1", "test.txt", "x.code-workspace"]);
        assert!(files[1].path.ends_with(&format!("{base}/test.txt")));
    }

    #[test]
    #[ignore] // Run with: cargo test test_real_vscode -- --ignored --nocapture
    fn test_real_vscode_insiders() {
        let files = get_recent_files_from_vscode(
            "~/.config/Code - Insiders/User/globalStorage/state.vscdb",
        );
        println!("Recent files for VSCode Insiders:");
        for file in &files {
            println!("  - {} ({})", file.name, file.path);
        }
    }
}
