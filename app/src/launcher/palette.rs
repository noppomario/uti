//! Items of the item palette, by category (no GIO types)

use crate::i18n::t;
use std::path::Path;

use super::apps::{self, AppMeta};
use super::places::{self, Bookmark, UserDir};
use super::power::PowerAction;
use super::{CommandItem, NodeKind};

/// The program behind GNOME Settings panels.
const CONTROL_CENTER: &str = "gnome-control-center";

/// A palette tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCategory {
    Basic,
    Applications,
    Power,
    Settings,
    Places,
}

impl PaletteCategory {
    pub const ALL: [PaletteCategory; 5] =
        [Self::Basic, Self::Applications, Self::Places, Self::Power, Self::Settings];

    /// The tabs to show: GNOME Settings, the last one, only with `panels`.
    pub fn shown(panels: &[SettingsPanel]) -> Vec<Self> {
        let mut shown = Self::ALL.to_vec();
        shown.retain(|c| *c != Self::Settings || !panels.is_empty());
        shown
    }

    /// Name in the main window's language.
    pub fn label(self) -> &'static str {
        crate::i18n::t(self.key())
    }

    /// Translation key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Basic => "main.palette.categories.basic",
            Self::Applications => "main.palette.categories.applications",
            Self::Power => "main.palette.categories.power",
            Self::Settings => "main.palette.categories.settings",
            Self::Places => "main.palette.categories.places",
        }
    }

    /// Icon name of its tab.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Basic => "uti-folder-symbolic",
            Self::Applications => "uti-view-app-grid-symbolic",
            Self::Power => "uti-system-shutdown-symbolic",
            Self::Settings => "uti-preferences-system-symbolic",
            Self::Places => "uti-user-home-symbolic",
        }
    }
}

/// Folders the Places category offers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    pub home: String,
    /// XDG user directories ([`places::user_dirs`]).
    pub user: Vec<(UserDir, String)>,
    pub bookmarks: Vec<Bookmark>,
}

fn directory(path: &str, name: Option<&str>) -> NodeKind {
    NodeKind::Directory {
        path: path.to_string(),
        name: name.map(String::from),
        icon: None,
    }
}

/// Home, the user directories, bookmarks (not already listed), the trash
/// (not on Windows, whose recycle bin is no folder) and recent files; paths under home saved with `~`.
fn places_items(p: &Places) -> Vec<PaletteItem> {
    let (home_name, trash) = (t("main.palette.home"), t("main.palette.trash"));
    let home = Path::new(&p.home);
    let mut out = vec![item(home_name, &["user-home"], directory("~", Some(home_name)))];
    for (dir, path) in &p.user {
        let saved = places::contract(path, home);
        out.push(item(&places::base_name(path), dir.icons(), directory(&saved, None)));
    }
    for b in &p.bookmarks {
        if b.path == p.home || p.user.iter().any(|(_, u)| *u == b.path) {
            continue;
        }
        let name = b.label.clone().unwrap_or_else(|| places::base_name(&b.path));
        let saved = places::contract(&b.path, home);
        out.push(item(&name, &["folder"], directory(&saved, b.label.as_deref())));
    }
    if cfg!(not(windows)) {
        out.push(item(trash, &["user-trash"], directory("trash:///", Some(trash))));
    }
    out.push(item(
        t("main.rows.recentFiles"),
        &["uti-document-open-recent-symbolic"],
        NodeKind::Recent { name: None },
    ));
    out
}

/// A panel of GNOME Settings, from its hidden `gnome-*-panel.desktop` file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsPanel {
    pub name: String,
    pub icon: Option<String>,
    /// Arguments of `gnome-control-center`: `wifi`, `system about`.
    pub args: Vec<String>,
}

impl SettingsPanel {
    /// The panel a desktop file describes: id `gnome-<x>-panel.desktop`
    /// running `gnome-control-center <panel>..`; `None` for anything else.
    pub fn from_desktop(id: &str, name: &str, icon: Option<&str>, argv: &[String]) -> Option<Self> {
        if !(id.starts_with("gnome-") && id.ends_with("-panel.desktop")) {
            return None;
        }
        let (program, args) = argv.split_first()?;
        let program = program.rsplit('/').next().unwrap_or(program);
        (program == CONTROL_CENTER && !args.is_empty()).then(|| Self {
            name: name.to_string(),
            icon: icon.map(String::from),
            args: args.to_vec(),
        })
    }
}

/// A row of the palette: what it shows and the node it adds.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteItem {
    pub name: String,
    /// Theme icon names, best first.
    pub icons: Vec<String>,
    pub kind: NodeKind,
}

fn item(name: &str, icons: &[&str], kind: NodeKind) -> PaletteItem {
    PaletteItem {
        name: name.to_string(),
        icons: icons.iter().map(|s| s.to_string()).collect(),
        kind,
    }
}

/// The rows of `category`: generated menus first, then their single
/// items; categories of apps only when some app has them; panels by name.
pub fn items(
    category: PaletteCategory,
    apps: &[AppMeta],
    panels: &[SettingsPanel],
    places: &Places,
) -> Vec<PaletteItem> {
    match category {
        PaletteCategory::Places => places_items(places),
        PaletteCategory::Basic => vec![
            item(
                t("main.palette.newFolder"),
                &["folder"],
                NodeKind::Folder {
                    name: t("main.palette.newFolder").to_string(),
                    children: Vec::new(),
                },
            ),
            item(t("main.palette.separator"), &["uti-list-remove-symbolic"], NodeKind::Separator),
        ],
        PaletteCategory::Applications => {
            let all = item(
                t("main.rows.applications"),
                &["uti-view-app-grid-symbolic"],
                NodeKind::Apps {
                    name: None,
                    category: None,
                },
            );
            let categories = apps::group(apps).into_iter().map(|(c, _)| {
                item(
                    c.label(),
                    &[c.icon()],
                    NodeKind::Apps {
                        name: None,
                        category: Some(c),
                    },
                )
            });
            std::iter::once(all).chain(categories).collect()
        },
        PaletteCategory::Power => {
            let all = item(
                t("main.rows.power"),
                &["uti-system-shutdown-symbolic"],
                NodeKind::Power {
                    name: None,
                    action: None,
                },
            );
            let actions = PowerAction::ALL.into_iter().map(|a| {
                item(
                    a.label(),
                    &[a.icon()],
                    NodeKind::Power {
                        name: None,
                        action: Some(a),
                    },
                )
            });
            std::iter::once(all).chain(actions).collect()
        },
        PaletteCategory::Settings => {
            let mut panels: Vec<&SettingsPanel> = panels.iter().collect();
            panels.sort_by_key(|p| p.name.to_lowercase());
            panels
                .into_iter()
                .map(|p| PaletteItem {
                    name: p.name.clone(),
                    icons: vec![p
                        .icon
                        .clone()
                        .unwrap_or_else(|| "uti-preferences-system-symbolic".to_string())],
                    kind: NodeKind::Command(CommandItem {
                        name: p.name.clone(),
                        command: CONTROL_CENTER.to_string(),
                        args: p.args.clone(),
                        history_source: None,
                        icon: p.icon.clone(),
                    }),
                })
                .collect()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::apps::Category;

    fn app(name: &str, category: &str) -> AppMeta {
        AppMeta {
            id: format!("{name}.desktop"),
            name: name.to_string(),
            categories: vec![category.to_string()],
            ..Default::default()
        }
    }

    fn names(items: &[PaletteItem]) -> Vec<&str> {
        items.iter().map(|i| i.name.as_str()).collect()
    }

    fn argv(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn gnome_settings_tab_needs_panels() {
        assert!(!PaletteCategory::shown(&[]).contains(&PaletteCategory::Settings));
        let panel = SettingsPanel::default();
        assert_eq!(PaletteCategory::shown(&[panel]), PaletteCategory::ALL);
    }

    #[test]
    fn basic_has_folder_and_separator() {
        let items = items(PaletteCategory::Basic, &[], &[], &Places::default());
        assert_eq!(names(&items), ["New Folder", "Separator"]);
        assert!(matches!(&items[0].kind, NodeKind::Folder { name, children }
            if name == "New Folder" && children.is_empty()));
        assert_eq!(items[1].kind, NodeKind::Separator);
    }

    #[test]
    fn applications_lists_the_menu_then_categories_that_have_apps() {
        let apps = [app("Gimp", "Graphics"), app("Firefox", "Network"), app("Chess", "Game")];
        let items = items(PaletteCategory::Applications, &apps, &[], &Places::default());
        assert_eq!(names(&items), ["Applications", "Games", "Graphics", "Internet"]);
        assert_eq!(
            items[0].kind,
            NodeKind::Apps {
                name: None,
                category: None
            }
        );
        assert_eq!(
            items[1].kind,
            NodeKind::Apps {
                name: None,
                category: Some(Category::Game)
            }
        );
        assert_eq!(items[1].icons, ["uti-applications-games-symbolic"]);
    }

    #[test]
    fn power_lists_the_menu_then_each_action() {
        let items = items(PaletteCategory::Power, &[], &[], &Places::default());
        assert_eq!(names(&items), ["Power", "Lock", "Suspend", "Log Out", "Restart", "Power Off"]);
        assert_eq!(
            items[5].kind,
            NodeKind::Power {
                name: None,
                action: Some(PowerAction::PowerOff)
            }
        );
    }

    #[test]
    fn settings_lists_panels_by_name_as_commands() {
        let panels = [
            SettingsPanel {
                name: "Wi-Fi".to_string(),
                icon: Some("network-wireless-symbolic".to_string()),
                args: vec!["wifi".to_string()],
            },
            SettingsPanel {
                name: "about".to_string(),
                icon: None,
                args: vec!["system".to_string(), "about".to_string()],
            },
        ];
        let items = items(PaletteCategory::Settings, &[], &panels, &Places::default());
        assert_eq!(names(&items), ["about", "Wi-Fi"]);
        assert_eq!(items[0].icons, ["uti-preferences-system-symbolic"]);
        assert!(matches!(&items[0].kind, NodeKind::Command(c) if c.args == ["system", "about"]));
        let NodeKind::Command(c) = &items[1].kind else {
            panic!("not a command");
        };
        assert_eq!((c.name.as_str(), c.command.as_str()), ("Wi-Fi", "gnome-control-center"));
        assert_eq!(c.args, ["wifi"]);
        assert_eq!(c.icon.as_deref(), Some("network-wireless-symbolic"));
    }

    #[test]
    fn places_lists_home_user_dirs_bookmarks_trash_and_recent() {
        let places = Places {
            home: "/home/u".to_string(),
            user: vec![(UserDir::Documents, "/home/u/Documents".to_string())],
            bookmarks: vec![
                Bookmark {
                    path: "/home/u/Documents".to_string(),
                    label: None,
                },
                Bookmark {
                    path: "/srv/data".to_string(),
                    label: Some("Data".to_string()),
                },
            ],
        };
        let items = items(PaletteCategory::Places, &[], &[], &places);
        if cfg!(windows) {
            assert_eq!(names(&items), ["Home", "Documents", "Data", "Recent Files"]);
            return;
        }
        assert_eq!(names(&items), ["Home", "Documents", "Data", "Trash", "Recent Files"]);
        assert_eq!(items[0].kind, directory("~", Some("Home")));
        assert_eq!(items[1].kind, directory("~/Documents", None));
        assert_eq!(items[1].icons[0], "folder-documents");
        assert_eq!(items[2].kind, directory("/srv/data", Some("Data")));
        assert_eq!(items[3].kind, directory("trash:///", Some("Trash")));
        assert_eq!(items[4].kind, NodeKind::Recent { name: None });
    }

    #[test]
    fn panels_come_from_control_center_panel_desktop_files() {
        let wifi = SettingsPanel::from_desktop(
            "gnome-wifi-panel.desktop",
            "Wi-Fi",
            Some("network-wireless-symbolic"),
            &argv(&["gnome-control-center", "wifi"]),
        );
        assert_eq!(wifi.map(|p| p.args), Some(argv(&["wifi"])));
        let about = SettingsPanel::from_desktop(
            "gnome-about-panel.desktop",
            "About",
            None,
            &argv(&["gnome-control-center", "system", "about"]),
        );
        assert_eq!(about.map(|p| p.args), Some(argv(&["system", "about"])));
        let full_path = SettingsPanel::from_desktop(
            "gnome-sound-panel.desktop",
            "Sound",
            None,
            &argv(&["/usr/bin/gnome-control-center", "sound"]),
        );
        assert!(full_path.is_some());
    }

    #[test]
    fn other_desktop_files_are_not_panels() {
        let cc = argv(&["gnome-control-center", "wifi"]);
        assert_eq!(SettingsPanel::from_desktop("org.gnome.Settings.desktop", "S", None, &cc), None);
        let other = argv(&["ibus", "emoji"]);
        assert_eq!(
            SettingsPanel::from_desktop("gnome-emoji-panel.desktop", "E", None, &other),
            None
        );
        let bare = argv(&["gnome-control-center"]);
        assert_eq!(SettingsPanel::from_desktop("gnome-x-panel.desktop", "X", None, &bare), None);
    }
}
