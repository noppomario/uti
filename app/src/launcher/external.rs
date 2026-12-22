//! Nodes for items dropped from other apps (no GIO types)

use std::path::Path;

use super::places;
use super::NodeKind;

/// What a dropped local URI is on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Local {
    Dir,
    File,
    /// Not readable (gone, no permission): nothing is added.
    Missing,
}

/// URIs of a `text/uri-list` (or of plain text holding URIs): one per
/// line, comments left out. `None` when a line is not a URI.
pub fn uri_list(text: &str) -> Option<Vec<String>> {
    let uris: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    let valid = !uris.is_empty() && uris.iter().all(|u| scheme(u).is_some());
    valid.then_some(uris)
}

/// The scheme of a URI (`https`), if it has one.
fn scheme(uri: &str) -> Option<&str> {
    let (scheme, rest) = uri.split_once(':')?;
    let ok = !scheme.is_empty()
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && !rest.is_empty();
    ok.then_some(scheme)
}

/// Host of a URL, for its default name (`example.com`), else the URL.
pub fn host(url: &str) -> String {
    url.split_once("://")
        .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest))
        .map(|h| h.rsplit('@').next().unwrap_or(h))
        .filter(|h| !h.is_empty())
        .unwrap_or(url)
        .to_string()
}

/// The Windows path of what follows `file://`: a drive (`/C:/x`) or a
/// network share (`server/share`).
fn windows_path(path: &str) -> String {
    match path.strip_prefix('/') {
        Some(drive) if drive.as_bytes().get(1) == Some(&b':') => drive.to_string(),
        Some(_) => path.to_string(),
        None => format!("//{path}"),
    }
}

/// Paths of a `CF_HDROP` (`DROPFILES`): the offset of the paths (u32), 12
/// bytes, whether they are UTF-16 (u32), then each path with its NUL up to
/// an empty one. `None` for the old kind that is not UTF-16.
#[cfg(any(windows, test))]
pub fn hdrop_paths(data: &[u8]) -> Option<Vec<String>> {
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let offset = usize::try_from(number(0)?).ok()?;
    if number(16)? == 0 {
        return None;
    }
    let units: Vec<u16> = data
        .get(offset..)?
        .as_chunks()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect();
    Some(
        units
            .split(|&u| u == 0)
            .take_while(|path| !path.is_empty())
            .map(String::from_utf16_lossy)
            .collect(),
    )
}

/// The node for a dropped URI: a folder as `directory`, the desktop file
/// of an installed app (`installed` says by desktop id) as `app`, another
/// file as `file`, anything not local as `url`. `local` says what a
/// `file://` path is; paths under `home` are saved with `~`.
pub fn node_for(
    uri: &str,
    local: impl Fn(&str) -> Local,
    installed: impl Fn(&str) -> bool,
    home: &Path,
) -> Option<NodeKind> {
    let Some(path) = uri.strip_prefix("file://") else {
        scheme(uri)?;
        return Some(NodeKind::Url {
            url: uri.to_string(),
            name: None,
            icon: None,
        });
    };
    let path = percent_encoding::percent_decode_str(path).decode_utf8().ok()?.into_owned();
    let path = if cfg!(windows) {
        windows_path(&path)
    } else {
        path
    };
    let saved = places::contract(&path, home);
    match local(&path) {
        Local::Missing => None,
        Local::Dir => Some(NodeKind::Directory {
            path: saved,
            name: None,
            icon: None,
        }),
        Local::File => {
            let id = places::base_name(&path);
            if id.ends_with(".desktop") && installed(&id) {
                return Some(NodeKind::App {
                    desktop_id: id,
                    name: None,
                    icon: None,
                });
            }
            Some(NodeKind::File {
                path: saved,
                name: None,
                icon: None,
            })
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/home/u";

    fn node(uri: &str) -> Option<NodeKind> {
        node_for(
            uri,
            |p| {
                if p.ends_with('/') || p.ends_with("Projects") {
                    Local::Dir
                } else if p.contains("gone") {
                    Local::Missing
                } else {
                    Local::File
                }
            },
            |id| id == "org.gnome.Nautilus.desktop",
            Path::new(HOME),
        )
    }

    #[test]
    fn folders_files_and_apps_by_what_they_are() {
        assert_eq!(
            node("file:///home/u/Projects"),
            Some(NodeKind::Directory {
                path: "~/Projects".to_string(),
                name: None,
                icon: None
            })
        );
        assert_eq!(
            node("file:///tmp/a%20b.pdf"),
            Some(NodeKind::File {
                path: "/tmp/a b.pdf".to_string(),
                name: None,
                icon: None
            })
        );
        assert_eq!(
            node("file:///usr/share/applications/org.gnome.Nautilus.desktop"),
            Some(NodeKind::App {
                desktop_id: "org.gnome.Nautilus.desktop".to_string(),
                name: None,
                icon: None
            })
        );
        assert!(
            matches!(node("file:///tmp/other.desktop"), Some(NodeKind::File { .. })),
            "not an installed app"
        );
        assert_eq!(node("file:///tmp/gone.txt"), None);
    }

    #[test]
    fn other_uris_are_links() {
        assert_eq!(
            node("https://example.com/a?b"),
            Some(NodeKind::Url {
                url: "https://example.com/a?b".to_string(),
                name: None,
                icon: None
            })
        );
        assert_eq!(node("not a uri"), None);
    }

    #[test]
    fn uri_lists_take_every_uri_or_none() {
        assert_eq!(
            uri_list("# comment\r\nfile:///a\r\nhttps://b.org/\r\n"),
            Some(vec!["file:///a".to_string(), "https://b.org/".to_string()])
        );
        assert_eq!(uri_list("https://example.com"), Some(vec!["https://example.com".to_string()]));
        assert_eq!(uri_list("hello world"), None);
        assert_eq!(uri_list("C:"), None);
        assert_eq!(uri_list(""), None);
    }

    #[test]
    fn hosts_name_links() {
        assert_eq!(host("https://user@example.com:8080/x?y"), "example.com:8080");
        assert_eq!(host("https://example.com"), "example.com");
        assert_eq!(host("mailto:a@b.org"), "mailto:a@b.org");
    }

    #[test]
    fn windows_paths_of_file_uris() {
        assert_eq!(windows_path("/C:/Users/u/a b.pdf"), "C:/Users/u/a b.pdf");
        assert_eq!(windows_path("server/share/x"), "//server/share/x");
        assert_eq!(windows_path("/home/u/x"), "/home/u/x");
    }

    #[test]
    fn paths_of_files_dragged_from_explorer() {
        let mut data = vec![20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        for unit in "C:\\a.txt\0D:\\\u{65e5}\u{672c}\0\0junk".encode_utf16() {
            data.extend(unit.to_le_bytes());
        }
        assert_eq!(hdrop_paths(&data).unwrap(), ["C:\\a.txt", "D:\\\u{65e5}\u{672c}"]);
        data[16] = 0;
        assert_eq!(hdrop_paths(&data), None, "not UTF-16");
        assert_eq!(hdrop_paths(&data[..10]), None, "cut short");
    }
}
