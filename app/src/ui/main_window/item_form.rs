//! The form of the item editor beside the popup: launcher items and snippets
//! (ADR-043). Field rules live in `launcher::form`; this module only builds
//! widgets and reports what was saved.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use super::launcher::CASCADE_OVERLAP;
use crate::i18n::t;
use crate::launcher::apps::{AppMeta, Category};
use crate::launcher::form::{self, History};
use crate::launcher::power::PowerAction;
use crate::launcher::{places, CommandItem, NodeKind};
use crate::snippets::SnippetItem;

/// What the editor saves.
#[derive(Debug, Clone, PartialEq)]
pub enum Saved {
    Node(NodeKind),
    Snippet {
        label: Option<String>,
        value: String,
    },
}

/// What happened in the editor.
#[derive(Debug)]
pub enum EditorEvent {
    Save(Saved),
    Cancel,
    /// The file chooser opened (`true`) or closed.
    Dialog(bool),
}

pub type OnEvent = Rc<dyn Fn(EditorEvent)>;

/// Reads the fields; `None` while they cannot be saved.
type Read = Rc<dyn Fn() -> Option<Saved>>;

/// An open editor.
pub struct EditorUi {
    pub popover: gtk::Popover,
    /// Fields by name (`name`, `command`, `path`, `value`…), for focus
    /// and the e2e checks.
    pub fields: Vec<(&'static str, gtk::Widget)>,
    pub save: gtk::Button,
    /// The file chooser button of a path.
    pub browse: Option<gtk::Button>,
    /// The line with the keys, or why it is still open.
    pub hint: gtk::Label,
}

impl EditorUi {
    /// Says that the text could not be saved; the editor keeps it.
    pub fn show_not_saved(&self) {
        self.hint.set_text(t("launcher.editor.notSaved"));
        self.hint.set_css_classes(&["error", "caption"]);
        self.hint.set_ellipsize(gtk::pango::EllipsizeMode::None);
        self.hint.set_wrap(true);
    }

    /// Shows the editor left of `parent` (like the palette), focusing the
    /// first field.
    pub fn show(&self, height: i32) {
        self.popover.set_pointing_to(Some(&gdk::Rectangle::new(0, 0, 1, height.max(1))));
        self.popover.popup();
        if let Some((_, first)) = self.fields.first() {
            first.grab_focus();
        }
    }

    /// The text of field `widget`.
    pub fn text(widget: &gtk::Widget) -> String {
        if let Some(e) = widget.downcast_ref::<adw::EntryRow>() {
            return e.text().to_string();
        }
        if let Some(v) = widget.downcast_ref::<gtk::TextView>() {
            return buffer_text(&v.buffer());
        }
        widget
            .downcast_ref::<adw::ExpanderRow>()
            .map(|r| r.subtitle().to_string())
            .unwrap_or_default()
    }
}

fn buffer_text(buffer: &gtk::TextBuffer) -> String {
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).to_string()
}

pub fn entry(key: &'static str, text: &str) -> adw::EntryRow {
    adw::EntryRow::builder().title(t(key)).text(text).build()
}

/// A choice shown inline (an expander with radio rows): a drop-down's
/// popup would close at once inside the non-grabbing editor (ADR-040).
pub struct Choice {
    pub row: adw::ExpanderRow,
    pub selected: Rc<Cell<u32>>,
    buttons: Vec<gtk::CheckButton>,
}

impl Choice {
    pub fn new(title: &str, labels: &[String], selected: u32) -> Self {
        let row = adw::ExpanderRow::builder()
            .title(title)
            .subtitle(labels.get(selected as usize).cloned().unwrap_or_default())
            .build();
        let cell = Rc::new(Cell::new(selected));
        let mut buttons: Vec<gtk::CheckButton> = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            let check = gtk::CheckButton::builder().active(i as u32 == selected).build();
            if let Some(first) = buttons.first() {
                check.set_group(Some(first));
            }
            let option = adw::ActionRow::builder().title(label).activatable_widget(&check).build();
            option.add_prefix(&check);
            let (r, c, label) = (row.clone(), cell.clone(), label.clone());
            check.connect_toggled(move |b| {
                if b.is_active() {
                    c.set(i as u32);
                    r.set_subtitle(&label);
                }
            });
            row.add_row(&option);
            buttons.push(check);
        }
        Self {
            row,
            selected: cell,
            buttons,
        }
    }

    pub fn connect_changed(&self, f: impl Fn(u32) + Clone + 'static) {
        for b in &self.buttons {
            let (f, cell) = (f.clone(), self.selected.clone());
            b.connect_toggled(move |b| {
                if b.is_active() {
                    f(cell.get());
                }
            });
        }
    }
}

/// A button choosing a file (or a `folder`) into `entry`.
fn browse_button(
    window: &adw::ApplicationWindow,
    entry: &adw::EntryRow,
    folder: bool,
    on_event: &OnEvent,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(if folder {
            "uti-folder-open-symbolic"
        } else {
            "uti-document-open-symbolic"
        })
        .tooltip_text(t("launcher.editor.browse"))
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let (window, entry, on_event) = (window.clone(), entry.clone(), on_event.clone());
    button.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::new();
        let home = dirs::home_dir().unwrap_or_default();
        let current = places::expand(&entry.text(), &home);
        if !current.is_empty() && !places::is_uri(&current) {
            let file = gio::File::for_path(&current);
            if folder {
                dialog.set_initial_folder(Some(&file));
            } else {
                dialog.set_initial_file(Some(&file));
            }
        }
        let (entry, e) = (entry.clone(), on_event.clone());
        let done = move |r: Result<gio::File, glib::Error>| {
            if let Some(path) = r.ok().and_then(|f| f.path()) {
                entry.set_text(&path.to_string_lossy());
            }
            e(EditorEvent::Dialog(false));
            entry.grab_focus();
        };
        on_event(EditorEvent::Dialog(true));
        if folder {
            dialog.select_folder(Some(&window), None::<&gio::Cancellable>, done);
        } else {
            dialog.open(Some(&window), None::<&gio::Cancellable>, done);
        }
    });
    button
}

/// Fields of a launcher item editor and how to read them.
pub struct Form {
    pub rows: Vec<gtk::Widget>,
    pub fields: Vec<(&'static str, gtk::Widget)>,
    pub entries: Vec<adw::EntryRow>,
    choices: Vec<Choice>,
    pub description: Option<&'static str>,
    pub browse: Option<gtk::Button>,
    read: Read,
}

impl Form {
    pub fn new(read: Read) -> Self {
        Self {
            rows: Vec::new(),
            fields: Vec::new(),
            entries: Vec::new(),
            choices: Vec::new(),
            description: None,
            browse: None,
            read,
        }
    }

    pub fn entry(&mut self, name: &'static str, entry: &adw::EntryRow) {
        self.rows.push(entry.clone().upcast());
        self.fields.push((name, entry.clone().upcast()));
        self.entries.push(entry.clone());
    }

    fn choice(&mut self, name: &'static str, choice: Choice) {
        self.rows.push(choice.row.clone().upcast());
        self.fields.push((name, choice.row.clone().upcast()));
        self.choices.push(choice);
    }
}

fn read<F: Fn() -> Option<NodeKind> + 'static>(f: F) -> Read {
    Rc::new(move || f().map(Saved::Node))
}

/// The editor of launcher item `kind` (`None` for kinds without one);
/// `app` is the app of an `app` node.
pub fn node_editor(
    parent: &impl IsA<gtk::Widget>,
    window: &adw::ApplicationWindow,
    title: &str,
    kind: NodeKind,
    app: Option<&AppMeta>,
    width: i32,
    on_event: OnEvent,
) -> Option<EditorUi> {
    let folder = matches!(kind, NodeKind::Directory { .. });
    let opt = |o: &Option<String>| o.clone().unwrap_or_default();
    let form = match kind {
        NodeKind::Folder { name, .. } => {
            let name = entry("launcher.editor.name", &name);
            let n = name.clone();
            let mut form = Form::new(read(move || {
                Some(NodeKind::Folder {
                    name: form::optional(&n.text())?,
                    children: Vec::new(),
                })
            }));
            form.entry("name", &name);
            form
        },
        NodeKind::Command(c) => command_form(c),
        NodeKind::App {
            desktop_id,
            name,
            icon,
        } => {
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let icon = entry("launcher.editor.icon", &opt(&icon));
            let app_row = adw::ActionRow::builder()
                .title(t("launcher.editor.app"))
                .use_markup(false)
                .build();
            app_row.set_subtitle(&app.map_or(desktop_id.clone(), |a| a.name.clone()));
            let (n, i) = (name.clone(), icon.clone());
            let mut form = Form::new(read(move || {
                Some(NodeKind::App {
                    desktop_id: desktop_id.clone(),
                    name: form::optional(&n.text()),
                    icon: form::optional(&i.text()),
                })
            }));
            form.rows.push(app_row.upcast());
            form.entry("name", &name);
            form.entry("icon", &icon);
            form.description = Some("launcher.editor.defaults");
            form
        },
        NodeKind::Apps { name, category } => {
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let labels: Vec<String> = std::iter::once(t("launcher.editor.allCategories"))
                .chain(Category::ALL.iter().map(|c| c.label()))
                .map(String::from)
                .collect();
            let at = category.and_then(|c| Category::ALL.iter().position(|x| *x == c));
            let choice =
                Choice::new(t("launcher.editor.category"), &labels, at.map_or(0, |i| i as u32 + 1));
            let (n, sel) = (name.clone(), choice.selected.clone());
            let mut form = Form::new(read(move || {
                Some(NodeKind::Apps {
                    name: form::optional(&n.text()),
                    category: (sel.get() as usize)
                        .checked_sub(1)
                        .and_then(|i| Category::ALL.get(i).copied()),
                })
            }));
            form.entry("name", &name);
            form.choice("category", choice);
            form
        },
        NodeKind::Power { name, action } => {
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let labels: Vec<String> = std::iter::once(t("launcher.editor.allActions"))
                .chain(PowerAction::ALL.iter().map(|a| a.label()))
                .map(String::from)
                .collect();
            let at = action.and_then(|a| PowerAction::ALL.iter().position(|x| *x == a));
            let choice =
                Choice::new(t("launcher.editor.action"), &labels, at.map_or(0, |i| i as u32 + 1));
            let (n, sel) = (name.clone(), choice.selected.clone());
            let mut form = Form::new(read(move || {
                Some(NodeKind::Power {
                    name: form::optional(&n.text()),
                    action: (sel.get() as usize)
                        .checked_sub(1)
                        .and_then(|i| PowerAction::ALL.get(i).copied()),
                })
            }));
            form.entry("name", &name);
            form.choice("action", choice);
            form
        },
        NodeKind::File { path, name, icon } | NodeKind::Directory { path, name, icon } => {
            let path = entry("launcher.editor.path", &path);
            let browse = browse_button(window, &path, folder, &on_event);
            path.add_suffix(&browse);
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let icon = entry("launcher.editor.icon", &opt(&icon));
            let home = dirs::home_dir().unwrap_or_default();
            let (p, n, i) = (path.clone(), name.clone(), icon.clone());
            let mut form = Form::new(read(move || {
                let (path, name, icon) = (
                    form::path(&p.text(), &home)?,
                    form::optional(&n.text()),
                    form::optional(&i.text()),
                );
                Some(if folder {
                    NodeKind::Directory { path, name, icon }
                } else {
                    NodeKind::File { path, name, icon }
                })
            }));
            form.entry("path", &path);
            form.entry("name", &name);
            form.entry("icon", &icon);
            form.description = Some("launcher.editor.linkDefaults");
            form.browse = Some(browse);
            form
        },
        NodeKind::Url { url, name, icon } => {
            let url = entry("launcher.editor.url", &url);
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let icon = entry("launcher.editor.icon", &opt(&icon));
            let (u, n, i) = (url.clone(), name.clone(), icon.clone());
            let mut form = Form::new(read(move || {
                Some(NodeKind::Url {
                    url: form::url(&u.text())?,
                    name: form::optional(&n.text()),
                    icon: form::optional(&i.text()),
                })
            }));
            form.entry("url", &url);
            form.entry("name", &name);
            form.entry("icon", &icon);
            form.description = Some("launcher.editor.linkDefaults");
            form
        },
        NodeKind::Recent { name } => {
            let name = entry("launcher.editor.nameOptional", &opt(&name));
            let n = name.clone();
            let mut form = Form::new(read(move || {
                Some(NodeKind::Recent {
                    name: form::optional(&n.text()),
                })
            }));
            form.entry("name", &name);
            form
        },
        NodeKind::Separator | NodeKind::Raw(_) => return None,
    };
    let group = adw::PreferencesGroup::new();
    if let Some(key) = form.description {
        group.set_description(Some(t(key)));
    }
    for row in &form.rows {
        group.add(row);
    }
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    content.append(&group);
    let mut ui =
        panel(parent, title, &content, form.fields, form.read.clone(), width, &on_event, false);
    ui.browse = form.browse;
    let check = {
        let (save, read) = (ui.save.clone(), form.read.clone());
        move || save.set_sensitive(read().is_some())
    };
    for e in &form.entries {
        let check = check.clone();
        e.connect_changed(move |_| check());
        let (read, on_event) = (form.read.clone(), on_event.clone());
        e.connect_entry_activated(move |_| save(&read, &on_event));
    }
    for c in &form.choices {
        let check = check.clone();
        c.connect_changed(move |_| check());
    }
    Some(ui)
}

fn command_form(c: CommandItem) -> Form {
    let name = entry("launcher.editor.name", &c.name);
    let command = entry("launcher.editor.command", &c.command);
    let args = entry("launcher.editor.args", &form::format_args(&c.args));
    let icon = entry("launcher.editor.icon", c.icon.as_deref().unwrap_or_default());
    let (choice, value) = History::of(c.history_source.as_ref());
    let labels: Vec<String> = ["none", "appName", "xbelFile", "vscode"]
        .iter()
        .map(|k| tr_dyn(&format!("launcher.editor.historyOptions.{k}")))
        .collect();
    let history = Choice::new(
        t("launcher.editor.history"),
        &labels,
        History::ALL.iter().position(|h| *h == choice).unwrap_or(0) as u32,
    );
    let history_value = entry("launcher.editor.historyValue.appName", &value);
    let hv = history_value.clone();
    let show_value = move |selected: u32| {
        let key = ["", "appName", "xbelFile", "vscode"]
            .get(selected as usize)
            .copied()
            .unwrap_or_default();
        hv.set_visible(!key.is_empty());
        if !key.is_empty() {
            hv.set_title(&tr_dyn(&format!("launcher.editor.historyValue.{key}")));
        }
    };
    show_value(history.selected.get());
    history.connect_changed(show_value);
    let original = c.history_source.clone();
    let (n, cmd, a, i, sel, v) = (
        name.clone(),
        command.clone(),
        args.clone(),
        icon.clone(),
        history.selected.clone(),
        history_value.clone(),
    );
    let mut form = Form::new(read(move || {
        let choice = *History::ALL.get(sel.get() as usize)?;
        let text = v.text();
        // Unchanged: keep the source as written (it may set fields the
        // editor does not show).
        let history_source = if History::of(original.as_ref()) == (choice, text.to_string()) {
            original.clone()
        } else {
            choice.source(&text).ok()?
        };
        Some(NodeKind::Command(CommandItem {
            name: form::optional(&n.text())?,
            command: form::optional(&cmd.text())?,
            args: form::parse_args(&a.text())?,
            history_source,
            icon: form::optional(&i.text()),
        }))
    }));
    form.entry("name", &name);
    form.entry("command", &command);
    form.entry("args", &args);
    form.entry("icon", &icon);
    form.choice("history", history);
    form.entry("historyValue", &history_value);
    form
}

/// A key built at run time (no `'static` key for [`t`]).
fn tr_dyn(key: &str) -> String {
    crate::i18n::tr(crate::i18n::language(), key)
}

pub fn save(read: &Read, on_event: &OnEvent) {
    if let Some(saved) = read() {
        on_event(EditorEvent::Save(saved));
    }
}

/// The snippet editor: `item`, or a new snippet for `None`.
pub fn snippet_editor(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    item: Option<&SnippetItem>,
    width: i32,
    on_event: OnEvent,
) -> EditorUi {
    let label = entry(
        "snippets.manager.label",
        item.and_then(|i| i.label.as_deref()).unwrap_or_default(),
    );
    let buffer = gtk::TextBuffer::new(None);
    buffer.set_text(item.map_or("", |i| i.value.as_str()));
    let view = gtk::TextView::builder()
        .buffer(&buffer)
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(8)
        .right_margin(8)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(140)
        .max_content_height(320)
        .propagate_natural_height(true)
        .child(&view)
        .build();
    let frame = gtk::Frame::builder()
        .child(&scrolled)
        .css_classes(["view", "uti-editor-text"])
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&label);
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    content.append(&group);
    content.append(&frame);
    let (l, b) = (label.clone(), buffer.clone());
    let read: Read = Rc::new(move || {
        let value = buffer_text(&b);
        (!value.trim().is_empty()).then(|| Saved::Snippet {
            label: form::optional(&l.text()),
            value,
        })
    });
    // The text comes first: it is what is usually edited.
    let fields = vec![("value", view.clone().upcast()), ("label", label.clone().upcast())];
    let ui = panel(parent, title, &content, fields, read.clone(), width, &on_event, true);
    let (s, r) = (ui.save.clone(), read.clone());
    buffer.connect_changed(move |_| s.set_sensitive(r().is_some()));
    let (r, e) = (read, on_event);
    label.connect_entry_activated(move |_| save(&r, &e));
    ui
}

/// The popover around `content`: a title above, Cancel and Save below.
/// Enter in an entry saves (Ctrl+Enter in a `multiline` editor), Esc
/// cancels.
#[allow(clippy::too_many_arguments)]
pub fn panel(
    parent: &impl IsA<gtk::Widget>,
    title: &str,
    content: &gtk::Box,
    fields: Vec<(&'static str, gtk::Widget)>,
    read: Read,
    width: i32,
    on_event: &OnEvent,
    multiline: bool,
) -> EditorUi {
    let heading = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let hint = gtk::Label::builder()
        .label(t(if multiline {
            "launcher.editor.hintMultiline"
        } else {
            "launcher.editor.hintKeys"
        }))
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label", "caption"])
        .build();
    // GTK closes an open popover that suddenly needs more room: a longer text
    // gets the two lines that the buttons leave it.
    let hint_room = gtk::ScrolledWindow::builder()
        .focusable(false)
        .hexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::External)
        .child(&hint)
        .build();
    let cancel = gtk::Button::builder().label(t("launcher.editor.cancel")).build();
    let save_button = gtk::Button::builder()
        .label(t("launcher.editor.save"))
        .css_classes(["suggested-action"])
        .sensitive(read().is_some())
        .build();
    let buttons = gtk::Box::builder().spacing(6).build();
    buttons.append(&hint_room);
    buttons.append(&cancel);
    buttons.append(&save_button);
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .width_request(width)
        .css_classes(["uti-editor-body"])
        .build();
    body.append(&heading);
    body.append(content);
    body.append(&buttons);
    let popover = gtk::Popover::builder()
        .has_arrow(false)
        .position(gtk::PositionType::Left)
        .valign(gtk::Align::Start)
        // No grab: a grabbing popup moves keyboard focus away from the
        // window, which hides it when unpinned; text still reaches the
        // focused field.
        .autohide(false)
        .css_classes(["uti-cascade", "uti-editor"])
        .child(&body)
        .build();
    popover.set_offset(-CASCADE_OVERLAP, 0);
    crate::desktop::keep_popover_above(&popover);
    popover.set_parent(parent);

    let e = on_event.clone();
    cancel.connect_clicked(move |_| e(EditorEvent::Cancel));
    let (r, e) = (read.clone(), on_event.clone());
    save_button.connect_clicked(move |_| save(&r, &e));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (r, e) = (read, on_event.clone());
    keys.connect_key_pressed(move |_, key, _, state| {
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        match key {
            gdk::Key::Escape => e(EditorEvent::Cancel),
            gdk::Key::Return | gdk::Key::KP_Enter if multiline && ctrl => save(&r, &e),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    popover.add_controller(keys);
    EditorUi {
        popover,
        fields,
        save: save_button,
        browse: None,
        hint,
    }
}
