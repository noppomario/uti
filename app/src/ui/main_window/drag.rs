//! Dragging rows, and files and links from other apps

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::rows;
use crate::app::{send, App, Msg, Sender};
use crate::launcher::edit::{self, Place};
use crate::launcher::entry::{self, Entry};
use crate::launcher::external::{self, Local};
use crate::launcher::{LauncherNode, NodeKind};
use crate::state::drop::{self, Hit, Spot};
use crate::state::list::Tab;
use crate::state::tree::HOVER_DELAY;

/// A list rows are dragged within.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropList {
    /// Launcher level `depth` (0: the tab's list).
    Launcher(usize),
    Snippets,
    /// The item palette (a drag source only).
    Palette,
}

/// What a row drag carries.
enum Payload {
    Launcher(entry::Drag),
    /// A snippet, by id.
    Snippet(String),
    /// Files or links from another app: the nodes for them, known once
    /// dropped.
    External(Vec<NodeKind>),
}

/// A row drag in progress.
pub struct DragState {
    payload: Payload,
    /// List and visible row it started from.
    from: (DropList, usize),
    /// Where it was dropped, applied at the drag's end.
    dropped: Option<DropPlace>,
    /// Last row hovered, for spring-loading: (depth, index, opens).
    hovered: Option<(usize, usize, bool)>,
}

/// Where a drop puts the dragged item.
#[derive(Debug, Clone)]
enum DropPlace {
    Launcher(Place),
    /// Before this snippet (`None`: at the end).
    Snippet(Option<String>),
}

/// What shows the drop position in a list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Indicator {
    /// The insertion line at this height (list coordinates).
    Line(f64),
    /// The folder row (or empty-level row) dropped into.
    Into(usize),
}

/// How `spot` is shown in `list` of `len` rows: a line between rows, or
/// the folder row (the empty-level row for an empty level).
pub fn indicator(list: &gtk::ListBox, spot: Spot, len: usize) -> Option<Indicator> {
    match (spot, spot.line(len)) {
        (Spot::Into(i), _) => Some(Indicator::Into(i)),
        (_, Some(line)) => rows::row_edge(list, line.row, line.below).map(Indicator::Line),
        (_, None) => Some(Indicator::Into(0)),
    }
}

/// Lets row `index` of `list` be dragged while pinned (organize mode).
pub fn drag_rows(
    row: &gtk::ListBoxRow,
    list: DropList,
    index: usize,
    tx: &Sender,
    pin: &gtk::ToggleButton,
) {
    let (t, e, pin) = (tx.clone(), tx.clone(), pin.clone());
    drag_source(
        row,
        move || pin.is_active(),
        move || send(&t, Msg::DragBegin(list, index)),
        move || send(&e, Msg::DragEnd),
    );
}

/// Takes row drags over `list`.
pub fn take_rows(list_box: &gtk::ListBox, list: DropList, tx: &Sender, ok: &Rc<Cell<bool>>) {
    let (m, l, d) = (tx.clone(), tx.clone(), tx.clone());
    drop_target(
        list_box,
        ok.clone(),
        move |hit, external| send(&m, Msg::DragMotion(list, hit, external)),
        move || send(&l, Msg::DragLeave(list)),
        move |hit, uris| send(&d, Msg::Drop(list, hit, uris)),
    );
}

/// Content of a row drag inside the popup (drops from other apps carry
/// other values).
const DRAG_MARKER: &str = "uti-row";

/// `list` with an insertion line over it, shown while dragging.
pub fn with_drop_line(list: &gtk::ListBox) -> gtk::Overlay {
    let line = gtk::Box::builder()
        .valign(gtk::Align::Start)
        .can_target(false)
        .visible(false)
        .css_classes(["uti-drop-line"])
        .build();
    line.append(
        &gtk::Box::builder()
            .valign(gtk::Align::Center)
            .css_classes(["uti-drop-dot"])
            .build(),
    );
    line.append(
        &gtk::Box::builder()
            .hexpand(true)
            .valign(gtk::Align::Center)
            .css_classes(["uti-drop-bar"])
            .build(),
    );
    let overlay = gtk::Overlay::builder().child(list).build();
    overlay.add_overlay(&line);
    overlay
}

/// Height of the insertion line widget (dot included), for centering it.
const DROP_LINE_HEIGHT: f64 = 6.0;

fn drop_line(list: &gtk::ListBox) -> Option<gtk::Widget> {
    let overlay = list.parent().and_downcast::<gtk::Overlay>()?;
    let mut child = overlay.first_child();
    while let Some(w) = child {
        if w.has_css_class("uti-drop-line") {
            return Some(w);
        }
        child = w.next_sibling();
    }
    None
}

/// Shows the insertion line of `list` at `y` (list coordinates), or hides it.
fn show_drop_line(list: &gtk::ListBox, y: Option<f64>) {
    let Some(line) = drop_line(list) else {
        return;
    };
    if let Some(y) = y {
        line.set_margin_top((y - DROP_LINE_HEIGHT / 2.0).max(0.0) as i32);
    }
    line.set_visible(y.is_some());
}

/// The insertion line's top in `list` coordinates, when shown (debug state).
fn drop_line_y(list: &gtk::ListBox) -> Option<f64> {
    drop_line(list).filter(|l| l.is_visible()).map(|l| f64::from(l.margin_top()))
}

/// Highlights row `index` of `list` as the folder a drop goes into.
fn mark_drop_into(list: &gtk::ListBox, index: Option<usize>) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if index == Some(i as usize) {
            row.add_css_class("uti-drop-into");
        } else {
            row.remove_css_class("uti-drop-into");
        }
        i += 1;
    }
}

/// The row of `list` highlighted by [`mark_drop_into`] (debug state).
fn drop_into(list: &gtk::ListBox) -> Option<usize> {
    (0..)
        .map_while(|i| list.row_at_index(i))
        .position(|r| r.has_css_class("uti-drop-into"))
}

/// Lets `row` be dragged while `enabled()` holds; the row is dimmed and
/// shown under the pointer while dragged.
pub fn drag_source(
    row: &gtk::ListBoxRow,
    enabled: impl Fn() -> bool + 'static,
    on_begin: impl Fn() + 'static,
    on_end: impl Fn() + 'static,
) {
    let (r, dragged) = (row.clone(), row.clone());
    crate::desktop::drag_source(
        row.upcast_ref(),
        move || enabled().then(|| gdk::ContentProvider::for_value(&DRAG_MARKER.to_value())),
        move |drag, (x, y)| {
            let image = gtk::WidgetPaintable::new(Some(&r)).current_image();
            gtk::DragIcon::set_from_paintable(drag, &image, x, y);
            r.add_css_class("uti-dragging");
            on_begin();
        },
        move || {
            dragged.remove_css_class("uti-dragging");
            on_end();
        },
    );
}

/// The row of `list` at `y` (list coordinates) and `y` within it.
fn hit_at(list: &gtk::ListBox, y: f64) -> Option<crate::state::drop::Hit> {
    let row = list.row_at_y(y as i32)?;
    let b = row.compute_bounds(list)?;
    Some(crate::state::drop::Hit {
        index: row.index() as usize,
        y: y - f64::from(b.y()),
        height: f64::from(b.height()),
    })
}

/// A drag from another app (no drag of this process behind the drop).
pub fn external(target: &gtk::DropTarget) -> bool {
    target.current_drop().is_some_and(|d| d.drag().is_none())
}

/// URIs dropped from another app: files, or text holding URIs (links).
fn dropped_uris(value: &glib::Value) -> Option<Vec<String>> {
    if let Ok(files) = value.get::<gdk::FileList>() {
        return Some(files.files().iter().map(|f| f.uri().to_string()).collect());
    }
    if let Ok(file) = value.get::<gio::File>() {
        return Some(vec![file.uri().to_string()]);
    }
    crate::launcher::external::uri_list(&value.get::<String>().ok()?)
}

/// Takes row drags over `list`, and files and links dragged from other
/// apps (always copied, so the other app never deletes them): reports the
/// row under the pointer while moving (and whether the drag is from
/// another app) and at the drop (with the URIs from another app), and
/// scrolls near the edges of its scrolled window. `accept` says whether
/// the current spot takes the drop.
fn drop_target(
    list: &gtk::ListBox,
    accept: std::rc::Rc<std::cell::Cell<bool>>,
    on_motion: impl Fn(Option<crate::state::drop::Hit>, bool) + 'static,
    on_leave: impl Fn() + 'static,
    on_drop: impl Fn(Option<crate::state::drop::Hit>, Option<Vec<String>>) + 'static,
) {
    use std::cell::Cell;
    use std::rc::Rc;

    let target =
        gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::MOVE | gdk::DragAction::COPY);
    // A single file: what some apps offer on Windows.
    let types = [gdk::FileList::static_type(), gio::File::static_type(), glib::Type::STRING];
    target.set_types(&types);
    // Pixels to scroll per tick; a ticker runs while it is not zero.
    let scroll = Rc::new(Cell::new(0.0));
    let ticking = Rc::new(Cell::new(false));
    let (lb, a, s, t) = (list.clone(), accept.clone(), scroll.clone(), ticking);
    target.connect_motion(move |target, _, y| {
        let external = external(target);
        on_motion(hit_at(&lb, y), external);
        if let Some(pane) = lb
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        {
            let vy = lb.compute_point(&pane, &gtk::graphene::Point::new(0.0, y as f32));
            let vy = vy.map_or(0.0, |p| f64::from(p.y()));
            s.set(crate::state::drop::autoscroll(vy, f64::from(pane.height())));
            if s.get() != 0.0 && !t.get() {
                t.set(true);
                let (s, t) = (s.clone(), t.clone());
                glib::timeout_add_local(std::time::Duration::from_millis(30), move || {
                    let adj = pane.vadjustment();
                    if s.get() == 0.0 {
                        t.set(false);
                        return glib::ControlFlow::Break;
                    }
                    adj.set_value(adj.value() + s.get());
                    glib::ControlFlow::Continue
                });
            }
        }
        match (a.get(), external) {
            (false, _) => gdk::DragAction::empty(),
            (true, false) => gdk::DragAction::MOVE,
            (true, true) => gdk::DragAction::COPY,
        }
    });
    let s = scroll.clone();
    target.connect_leave(move |_| {
        s.set(0.0);
        on_leave();
    });
    let lb = list.clone();
    target.connect_drop(move |target, value, _, y| {
        scroll.set(0.0);
        if !external(target) {
            if value.get::<String>().ok().as_deref() != Some(DRAG_MARKER) {
                return false;
            }
            on_drop(hit_at(&lb, y), None);
        } else {
            let Some(uris) = dropped_uris(value) else {
                return false;
            };
            on_drop(hit_at(&lb, y), Some(uris));
        }
        accept.get()
    });
    list.add_controller(target);
}

impl App {
    /// A drag moved over `list`; one from another app (`external`) begins here.
    pub fn drag_over(&mut self, list: DropList, hit: Option<Hit>, external: bool) {
        if external && self.drag.is_none() && self.ui.pin.is_active() {
            self.drag = Some(DragState {
                payload: Payload::External(Vec::new()),
                from: (list, usize::MAX),
                dropped: None,
                hovered: None,
            });
            self.nav.tree_mut().cancel_pending();
        }
        self.drags.over();
        self.drag_motion(list, hit);
    }

    /// A drag from another app left some time ago, and did not come back.
    pub fn external_left(&mut self, token: u64) {
        let external =
            self.drag.as_ref().is_some_and(|d| matches!(d.payload, Payload::External(_)));
        if external && self.drags.stayed_away(token) {
            self.drag_end();
        }
    }

    /// A drag left `list`.
    pub fn drag_leave(&mut self, list: DropList) {
        // One from another app reports no end: it ended unless motion follows.
        if self
            .drag
            .as_ref()
            .is_some_and(|d| matches!(d.payload, Payload::External(_)) && d.dropped.is_none())
        {
            let token = self.drags.left();
            let t = self.tx.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                send(&t, Msg::ExternalLeft(token))
            });
        }
        if self.drop_shown().is_some_and(|(l, _)| l == list) {
            self.show_drop(None);
        }
        if let (DropList::Launcher(d), Some(tree)) = (list, self.nav.pointer_tree()) {
            tree.leave(d);
        }
    }

    /// Something was dropped on `list`.
    pub fn dropped(&mut self, list: DropList, hit: Option<Hit>, uris: Option<Vec<String>>) {
        let at = self.drop_at(list, hit).map(|(place, _)| place);
        let kinds = uris.map(|uris| self.dropped_nodes(&uris));
        if let Some(drag) = &mut self.drag {
            drag.dropped = at;
            if let (Payload::External(nodes), Some(kinds)) = (&mut drag.payload, kinds) {
                *nodes = kinds;
                // No drag end comes from another app: apply it once
                // the drop has returned.
                let t = self.tx.clone();
                glib::idle_add_local_once(move || send(&t, Msg::DragEnd));
            }
        }
        self.show_drop(None);
        // In case the source row is gone and never reports the end.
        let (t, drag, drags) = (self.tx.clone(), self.drags.current(), self.drags.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            if drags.is_current(drag) {
                send(&t, Msg::DragEnd);
            }
        });
    }

    /// A row drag started: remember what it carries.
    pub fn drag_begin(&mut self, list: DropList, index: usize) {
        self.drags.begin();
        let payload = match list {
            DropList::Launcher(d) => self
                .level_entries(d)
                .and_then(|l| l.get(index))
                .and_then(|e| self.sources().drag(e))
                .map(Payload::Launcher),
            DropList::Snippets => self
                .source(Tab::Snippets, index)
                .and_then(|i| self.snippets.items.get(i))
                .map(|s| Payload::Snippet(s.id.clone())),
            DropList::Palette => self
                .palette_item(index)
                .map(|item| Payload::Launcher(entry::Drag::Copy(item.kind.clone()))),
        };
        self.drag = payload.map(|payload| DragState {
            payload,
            from: (list, index),
            dropped: None,
            hovered: None,
        });
        self.nav.tree_mut().cancel_pending();
    }

    /// The drag moved over `list`: shows where it would land and
    /// spring-loads folders.
    fn drag_motion(&mut self, list: DropList, hit: Option<Hit>) {
        let at = self.drop_at(list, hit).map(|(_, indicator)| indicator);
        self.ui.drop_ok.set(at.is_some());
        self.show_drop(at.map(|indicator| (list, indicator)));
        let DropList::Launcher(d) = list else {
            return;
        };
        let len = self.level_entries(d).map_or(0, <[Entry]>::len);
        let Some(index) = hit.map(|h| h.index).filter(|&i| i < len) else {
            return;
        };
        let opens = matches!(at, Some(Indicator::Into(i)) if i == index);
        let Some(drag) = &mut self.drag else {
            return;
        };
        if drag.hovered == Some((d, index, opens)) {
            return;
        }
        drag.hovered = Some((d, index, opens));
        let Some(tree) = self.nav.pointer_tree() else {
            return;
        };
        if let Some(token) = tree.drag_hover(d, index, opens) {
            let t = self.tx.clone();
            glib::timeout_add_local_once(HOVER_DELAY, move || {
                send(&t, Msg::TreeHoverElapsed(token))
            });
        }
        self.sync_tree();
    }

    /// Where the dragged row would land over `hit` in `list`, and how that
    /// is shown; `None` where it cannot go (or would not move).
    fn drop_at(&self, list: DropList, hit: Option<Hit>) -> Option<(DropPlace, Indicator)> {
        let drag = self.drag.as_ref()?;
        match (list, &drag.payload) {
            (DropList::Launcher(d), payload @ (Payload::Launcher(_) | Payload::External(_))) => {
                let level = self.level_entries(d)?;
                let src = self.sources();
                let spot = drop::spot(level.len(), |i| src.is_folder(&level[i]), hit);
                let place = src.drop_place(&self.owners(d), level, spot)?;
                let moved = match payload {
                    Payload::Launcher(entry::Drag::Move(id)) => Some(id.as_str()),
                    _ => None,
                };
                let searching = self.searching(Tab::Launcher);
                if !drop::node_goes(&self.launcher.nodes, moved, &place, searching) {
                    return None;
                }
                let indicator = indicator(self.level_list(d)?, spot, level.len())?;
                Some((DropPlace::Launcher(place), indicator))
            },
            (DropList::Snippets, Payload::Snippet(_)) => {
                let visible = &self.tabs.get(&Tab::Snippets)?.visible;
                let spot = drop::spot(visible.len(), |_| false, hit);
                let searching = self.searching(Tab::Snippets);
                if !drop::row_goes(visible.len(), drag.from.1, spot, searching) {
                    return None;
                }
                let before = match spot {
                    Spot::Before(v) => Some(self.snippets.items.get(*visible.get(v)?)?.id.clone()),
                    _ => None,
                };
                let indicator = indicator(self.ui.lists.get(&Tab::Snippets)?, spot, visible.len())?;
                Some((DropPlace::Snippet(before), indicator))
            },
            _ => None,
        }
    }

    /// Lists that take row drops: the Launcher levels and Snippets.
    fn drop_lists(&self) -> Vec<(DropList, &gtk::ListBox)> {
        let mut lists: Vec<(DropList, &gtk::ListBox)> = (0..=self.cascade.len())
            .filter_map(|d| Some((DropList::Launcher(d), self.level_list(d)?)))
            .collect();
        lists.extend(self.ui.lists.get(&Tab::Snippets).map(|l| (DropList::Snippets, l)));
        lists
    }

    /// Shows the drop position in one list (none for `None`).
    fn show_drop(&self, at: Option<(DropList, Indicator)>) {
        for (list, widget) in self.drop_lists() {
            let shown = at.filter(|(l, _)| *l == list).map(|(_, i)| i);
            let line = match shown {
                Some(Indicator::Line(y)) => Some(y),
                _ => None,
            };
            let into = match shown {
                Some(Indicator::Into(i)) => Some(i),
                _ => None,
            };
            show_drop_line(widget, line);
            mark_drop_into(widget, into);
        }
    }

    /// The list showing a drop position, with its line height or folder row.
    pub fn drop_shown(&self) -> Option<(DropList, Indicator)> {
        self.drop_lists().into_iter().find_map(|(list, widget)| {
            drop_line_y(widget)
                .map(Indicator::Line)
                .or_else(|| drop_into(widget).map(Indicator::Into))
                .map(|i| (list, i))
        })
    }

    /// The drag ended: applies its drop, if any.
    pub fn drag_end(&mut self) {
        self.ui.drop_ok.set(false);
        self.show_drop(None);
        let Some(drag) = self.drag.take() else {
            return;
        };
        self.unpark();
        match (drag.payload, drag.dropped) {
            (Payload::Launcher(entry::Drag::Move(id)), Some(DropPlace::Launcher(place))) => {
                self.edit_launcher(Some(id.clone()), |nodes| {
                    edit::move_to(nodes, &id, &place).is_ok()
                });
            },
            (Payload::Launcher(entry::Drag::Copy(kind)), Some(DropPlace::Launcher(place))) => {
                let node = LauncherNode::new(kind);
                let id = node.id.clone();
                self.edit_launcher(Some(id), |nodes| edit::insert(nodes, &place, node));
            },
            (Payload::External(kinds), Some(DropPlace::Launcher(place))) => {
                let nodes: Vec<LauncherNode> = kinds.into_iter().map(LauncherNode::new).collect();
                let first = nodes.first().map(|n| n.id.clone());
                self.edit_launcher(first, |nodes_| {
                    nodes.into_iter().enumerate().all(|(i, node)| {
                        let at = Place {
                            parent: place.parent.clone(),
                            index: place.index + i,
                        };
                        edit::insert(nodes_, &at, node)
                    })
                });
            },
            (Payload::Snippet(id), Some(DropPlace::Snippet(before))) => {
                self.edit_snippets(|s| s.move_before(&id, before.as_deref()));
                self.select_snippet(&id);
            },
            _ => {},
        }
    }

    /// Nodes for URIs dropped from another app, in order; ones that are
    /// gone or not URIs are left out.
    fn dropped_nodes(&self, uris: &[String]) -> Vec<NodeKind> {
        let local = |path: &str| match gio::File::for_path(path)
            .query_file_type(gio::FileQueryInfoFlags::NONE, None::<&gio::Cancellable>)
        {
            gio::FileType::Directory => Local::Dir,
            gio::FileType::Unknown => Local::Missing,
            _ => Local::File,
        };
        let installed = |id: &str| self.app_meta.iter().any(|a| a.id == id);
        uris.iter()
            .filter_map(|uri| external::node_for(uri, local, installed, &self.home))
            .collect()
    }

    /// Unparents the levels closed during a drag.
    pub fn unpark(&mut self) {
        for popover in self.parked.drain(..) {
            popover.unparent();
        }
    }
}
