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

/// The scheme of a URI (`https`), if it has one. Not in `localhost:3000`,
/// `C:\x` or `TODO: buy milk`.
fn scheme(uri: &str) -> Option<&str> {
    let (scheme, rest) = uri.split_once(':')?;
    let ok = !scheme.is_empty()
        && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        && scheme.len() > 1
        && !rest.is_empty()
        && (rest.starts_with("//") || !rest.contains(char::is_whitespace))
        && (matches!(scheme, "tel" | "sms") || !is_port(rest));
    ok.then_some(scheme)
}

/// Whether what follows a `:` starts with a port, not with the rest of a URI.
fn is_port(rest: &str) -> bool {
    let port = rest.split(['/', '?', '#']).next().unwrap_or_default();
    port.parse::<u16>().is_ok()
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

/// The path of what follows `file://`; `None` if it is not UTF-8 or, except on
/// Windows, on another computer.
pub fn decode_local(path: &str) -> Option<String> {
    let path = path
        .strip_prefix("localhost")
        .filter(|rest| rest.starts_with('/'))
        .unwrap_or(path);
    if !cfg!(windows) && !path.starts_with('/') {
        return None;
    }
    let path = percent_encoding::percent_decode_str(path).decode_utf8().ok()?;
    Some(if cfg!(windows) {
        windows_path(&path)
    } else {
        path.into_owned()
    })
}

/// The items of a `CIDA` ("Shell IDList Array", what Explorer drags): how
/// many (u32), offsets of their folder and of each item (u32), then the ID
/// lists. Returns each as an ID list from the desktop; `None` if malformed.
#[cfg(any(windows, test))]
pub fn id_lists(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    let number = |at: usize| {
        let bytes = data.get(at..at.checked_add(4)?)?;
        usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
    };
    // An ID list is a run of IDs, each with its size (u16) first, up to 0.
    let list = |at: usize| {
        let mut end = at;
        loop {
            let size = data.get(end..end.checked_add(2)?)?;
            match u16::from_le_bytes(size.try_into().ok()?) {
                0 => return data.get(at..end),
                1 => return None,
                size => end += usize::from(size),
            }
        }
    };
    let folder = list(number(4)?)?;
    (0..number(0)?)
        .map(|i| Some([folder, list(number(8 + 4 * i)?)?, &[0, 0]].concat()))
        .collect()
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
    let path = decode_local(path)?;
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
        assert_eq!(node("file://localhost/tmp/a.txt"), node("file:///tmp/a.txt"));
        assert_eq!(decode_local("server/x").is_some(), cfg!(windows));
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
        for text in ["C:", "C:\\x", "localhost:3000", "example.com:8080/x", "TODO: buy milk"] {
            assert_eq!(uri_list(text), None, "{text}");
        }
        for uri in ["mailto:1a@b.org", "tel:0123", "sms:12345", "callto:5551234", "trash:///"] {
            assert_eq!(uri_list(uri), Some(vec![uri.to_string()]));
        }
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
    fn items_dragged_from_explorer() {
        let mut data = Vec::new();
        for number in [2u32, 16, 21, 26] {
            data.extend(number.to_le_bytes());
        }
        data.extend([3, 0, b'C', 0, 0]);
        data.extend([3, 0, b'a', 0, 0]);
        data.extend([3, 0, b'b', 3, 0, b'c', 0, 0]);
        assert_eq!(
            id_lists(&data).unwrap(),
            [
                vec![3, 0, b'C', 3, 0, b'a', 0, 0],
                vec![3, 0, b'C', 3, 0, b'b', 3, 0, b'c', 0, 0]
            ]
        );
        assert_eq!(id_lists(&data[..data.len() - 1]), None, "cut short");
        data[26] = 1;
        assert_eq!(id_lists(&data), None, "an ID smaller than its size");
        assert_eq!(id_lists(&[255; 40]), None, "offsets outside");
    }
}
