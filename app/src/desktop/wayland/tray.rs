//! Tray icon: a StatusNotifierItem with a dbusmenu menu, served over the
//! app's own bus connection
//!
//! KDE Plasma and Waybar show these. Left click toggles the window; the menu
//! shows it, opens Settings or quits, like the Windows tray icon.

use std::cell::Cell;
use std::collections::HashMap;

use gtk::{gio, glib, prelude::*};

use super::super::daemon::{call, watch_name, Watcher};
use super::super::{DesktopEvent, APP_ID};
use crate::i18n::t;

const WATCHER: (&str, &str, &str) = (
    "org.kde.StatusNotifierWatcher",
    "/StatusNotifierWatcher",
    "org.kde.StatusNotifierWatcher",
);
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";

const ITEM_XML: &str = r#"<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="WindowId" type="i" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="ToolTip" type="(sa(iiay)ss)" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="ContextMenu"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
  </interface>
</node>"#;

const MENU_XML: &str = r#"<node>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="TextDirection" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconThemePath" type="as" access="read"/>
    <method name="GetLayout">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg type="ai" direction="in"/><arg type="as" direction="in"/>
      <arg type="a(ia{sv})" direction="out"/>
    </method>
    <method name="GetProperty">
      <arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" direction="in"/><arg type="s" direction="in"/>
      <arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
    <method name="EventGroup">
      <arg type="a(isvu)" direction="in"/><arg type="ai" direction="out"/>
    </method>
    <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
    <method name="AboutToShowGroup">
      <arg type="ai" direction="in"/><arg type="ai" direction="out"/><arg type="ai" direction="out"/>
    </method>
    <signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
  </interface>
</node>"#;

/// A menu entry: dbusmenu id, label (`None`: separator) and what it reports.
struct Entry {
    id: i32,
    label: Option<String>,
    event: Option<DesktopEvent>,
}

fn entries() -> Vec<Entry> {
    let item = |id, key, event| Entry {
        id,
        label: Some(t(key).to_string()),
        event: Some(event),
    };
    vec![
        item(1, "main.tray.show", DesktopEvent::Show),
        item(2, "main.tray.settings", DesktopEvent::OpenSettings),
        Entry {
            id: 3,
            label: None,
            event: None,
        },
        item(4, "main.tray.quit", DesktopEvent::Quit),
    ]
}

/// dbusmenu properties of `entry`.
fn properties(entry: &Entry) -> HashMap<String, glib::Variant> {
    let mut props = HashMap::new();
    match &entry.label {
        Some(label) => {
            props.insert("label".to_string(), label.to_variant());
        },
        None => {
            props.insert("type".to_string(), "separator".to_variant());
        },
    }
    props
}

/// The whole menu as `(ia{sv}av)`: root 0 with the entries as children.
fn layout(entries: &[Entry]) -> glib::Variant {
    let children: Vec<glib::Variant> = entries
        .iter()
        .map(|e| (e.id, properties(e), Vec::<glib::Variant>::new()).to_variant())
        .collect();
    let mut root = HashMap::new();
    root.insert("children-display".to_string(), "submenu".to_variant());
    (0i32, root, children).to_variant()
}

fn item_property(name: &str) -> glib::Variant {
    match name {
        "Category" => "ApplicationStatus".to_variant(),
        "Id" | "Title" => "uti".to_variant(),
        "Status" => "Active".to_variant(),
        "WindowId" => 0i32.to_variant(),
        "IconName" => APP_ID.to_variant(),
        "IconThemePath" => "".to_variant(),
        "ToolTip" => ("", Vec::<(i32, i32, Vec<u8>)>::new(), "uti", "").to_variant(),
        "ItemIsMenu" => false.to_variant(),
        "Menu" => glib::variant::ObjectPath::try_from(MENU_PATH.to_string())
            .map(|p| p.to_variant())
            .unwrap_or_else(|_| "".to_variant()),
        _ => "".to_variant(),
    }
}

fn menu_property(name: &str) -> glib::Variant {
    match name {
        "Version" => 3u32.to_variant(),
        "TextDirection" => "ltr".to_variant(),
        "Status" => "normal".to_variant(),
        _ => Vec::<String>::new().to_variant(),
    }
}

fn interface(xml: &str, name: &str) -> Option<gio::DBusInterfaceInfo> {
    gio::DBusNodeInfo::for_xml(xml).ok()?.lookup_interface(name)
}

thread_local! {
    /// Bumped when the menu changes.
    static REVISION: Cell<u32> = const { Cell::new(1) };
}

/// The served objects; unregistered on drop.
pub struct Tray {
    conn: gio::DBusConnection,
    registrations: Vec<gio::RegistrationId>,
    _watcher: Watcher,
}

impl Drop for Tray {
    fn drop(&mut self) {
        for id in self.registrations.drain(..) {
            let _ = self.conn.unregister_object(id);
        }
    }
}

impl Tray {
    /// Serves the item and its menu, and registers the item with the tray
    /// host whenever one (re)appears.
    pub fn start(
        conn: &gio::DBusConnection,
        events: impl Fn(DesktopEvent) + Clone + 'static,
    ) -> Option<Self> {
        let item_info = interface(ITEM_XML, "org.kde.StatusNotifierItem")?;
        let menu_info = interface(MENU_XML, "com.canonical.dbusmenu")?;
        let e = events.clone();
        let item = conn
            .register_object(ITEM_PATH, &item_info)
            .method_call(move |_, _, _, _, method, _, invocation| {
                if method == "Activate" {
                    e(DesktopEvent::Toggle);
                }
                invocation.return_value(None);
            })
            .property(|_, _, _, _, name| item_property(name))
            .build();
        let menu = conn
            .register_object(MENU_PATH, &menu_info)
            .method_call(move |_, _, _, _, method, params, invocation| {
                invocation.return_value(menu_call(method, &params, &events).as_ref());
            })
            .property(|_, _, _, _, name| menu_property(name))
            .build();
        let registrations = match (item, menu) {
            (Ok(a), Ok(b)) => vec![a, b],
            (a, b) => {
                for e in [a.err(), b.err()].into_iter().flatten() {
                    eprintln!("Tray icon failed: {e}");
                }
                return None;
            },
        };
        let c = conn.clone();
        let watcher = watch_name(conn, WATCHER.0, move || {
            let c = c.clone();
            glib::spawn_future_local(async move {
                let params = (ITEM_PATH,).to_variant();
                if let Err(e) = call(&c, WATCHER, "RegisterStatusNotifierItem", params).await {
                    eprintln!("Tray icon not registered: {e}");
                }
            });
        });
        Some(Self {
            conn: conn.clone(),
            registrations,
            _watcher: Watcher::new(watcher),
        })
    }
}

impl Tray {
    /// Has the tray host read the menu again: its texts changed.
    pub fn language_changed(&self) {
        REVISION.set(REVISION.get() + 1);
        let params = (REVISION.get(), 0i32).to_variant();
        let interface = "com.canonical.dbusmenu";
        if let Err(e) =
            self.conn
                .emit_signal(None, MENU_PATH, interface, "LayoutUpdated", Some(&params))
        {
            eprintln!("Tray menu not updated: {e}");
        }
    }
}

/// Answers dbusmenu method `method`; a click reports its entry's event.
fn menu_call(
    method: &str,
    params: &glib::Variant,
    events: &impl Fn(DesktopEvent),
) -> Option<glib::Variant> {
    let entries = entries();
    match method {
        "GetLayout" => {
            Some(glib::Variant::tuple_from_iter([REVISION.get().to_variant(), layout(&entries)]))
        },
        "GetGroupProperties" => {
            let ids = params.child_value(0).get::<Vec<i32>>().unwrap_or_default();
            let props: Vec<(i32, HashMap<String, glib::Variant>)> = entries
                .iter()
                .filter(|e| ids.is_empty() || ids.contains(&e.id))
                .map(|e| (e.id, properties(e)))
                .collect();
            Some((props,).to_variant())
        },
        "GetProperty" => {
            let (id, name) = params.get::<(i32, String)>()?;
            let value = entries
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| properties(e).remove(&name))
                .unwrap_or_else(|| "".to_variant());
            Some((value,).to_variant())
        },
        "Event" => {
            let (id, kind) =
                (params.child_value(0).get::<i32>()?, params.child_value(1).str()?.to_string());
            if kind == "clicked" {
                clicked(&entries, id, events);
            }
            None
        },
        "EventGroup" => {
            for event in params.child_value(0).iter() {
                if let (Some(id), Some("clicked")) =
                    (event.child_value(0).get::<i32>(), event.child_value(1).str())
                {
                    clicked(&entries, id, events);
                }
            }
            Some((Vec::<i32>::new(),).to_variant())
        },
        "AboutToShow" => Some((false,).to_variant()),
        "AboutToShowGroup" => Some((Vec::<i32>::new(), Vec::<i32>::new()).to_variant()),
        _ => None,
    }
}

fn clicked(entries: &[Entry], id: i32, events: &impl Fn(DesktopEvent)) {
    if let Some(event) = entries.iter().find(|e| e.id == id).and_then(|e| e.event.clone()) {
        events(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_has_the_signature_dbusmenu_expects() {
        assert_eq!(layout(&entries()).type_().as_str(), "(ia{sv}av)");
    }

    #[test]
    fn get_layout_returns_revision_and_layout() {
        let reply =
            menu_call("GetLayout", &(0i32, -1i32, Vec::<String>::new()).to_variant(), &|_| {});
        assert_eq!(reply.unwrap().type_().as_str(), "(u(ia{sv}av))");
    }

    #[test]
    fn interfaces_parse() {
        assert!(interface(ITEM_XML, "org.kde.StatusNotifierItem").is_some());
        assert!(interface(MENU_XML, "com.canonical.dbusmenu").is_some());
    }

    #[test]
    fn a_click_reports_its_entry() {
        let seen = std::cell::RefCell::new(Vec::new());
        let params = (4i32, "clicked", 0i32.to_variant(), 0u32).to_variant();
        menu_call("Event", &params, &|e| seen.borrow_mut().push(e));
        assert_eq!(seen.into_inner(), vec![DesktopEvent::Quit]);
    }

    #[test]
    fn other_events_report_nothing() {
        let seen = std::cell::RefCell::new(Vec::new());
        let params = (4i32, "hovered", 0i32.to_variant(), 0u32).to_variant();
        menu_call("Event", &params, &|e| seen.borrow_mut().push(e));
        assert!(seen.into_inner().is_empty());
    }

    #[test]
    fn tooltip_has_its_signature() {
        assert_eq!(item_property("ToolTip").type_().as_str(), "(sa(iiay)ss)");
        assert_eq!(item_property("Menu").type_().as_str(), "o");
    }
}
