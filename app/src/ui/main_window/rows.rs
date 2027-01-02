//! The rows of every list

use adw::prelude::*;
use gtk::gio;

/// The start of `text`, enough to show: GTK lays out all it is given, also
/// what does not fit.
fn start_of(text: &str, chars: usize) -> &str {
    text.char_indices().nth(chars).map_or(text, |(end, _)| &text[..end])
}

/// What opens beside a row.
#[derive(Debug, Clone, Copy)]
pub enum Branch {
    Folder,
    /// A command's recent files.
    RecentFiles,
}

/// One row of a list.
pub struct RowSpec<'a> {
    /// Number shortcut shown (1-9).
    pub hint: Option<usize>,
    /// Shown in place of the number (Launcher rows).
    pub icon: Option<gio::Icon>,
    pub text: &'a str,
    pub tooltip: &'a str,
    /// Marker for children that open beside the row.
    pub branch: Option<Branch>,
}

/// Builds a list row.
pub fn build_row(spec: &RowSpec<'_>) -> gtk::ListBoxRow {
    let first_line = spec.text.lines().find(|l| !l.trim().is_empty());

    // Number shortcut hint for 1-9; kept as an empty slot after that so the
    // text stays aligned.
    let hint = gtk::Label::builder()
        .label(spec.hint.map(|n| n.to_string()).unwrap_or_default())
        .xalign(0.5)
        .width_chars(2)
        .valign(gtk::Align::Center)
        .css_classes(["dim-label", "numeric", "uti-index"])
        .build();
    let title = gtk::Label::builder()
        .label(start_of(first_line.unwrap_or_default().trim(), 300))
        .xalign(0.0)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .lines(1)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        // Bounds the natural width of Launcher levels, which size to fit.
        .max_width_chars(40)
        .build();

    let content = gtk::Box::builder().spacing(12).css_classes(["uti-row-box"]).build();
    match &spec.icon {
        Some(icon) => content.append(
            &gtk::Image::builder()
                .gicon(icon)
                .pixel_size(16)
                .valign(gtk::Align::Center)
                .css_classes(["uti-row-icon"])
                .build(),
        ),
        None => content.append(&hint),
    }
    content.append(&title);

    if let Some(branch) = spec.branch {
        if matches!(branch, Branch::RecentFiles) {
            // Split look (as Windows 7 jump lists): the name launches, the
            // part after the line lists recent files.
            content.append(
                &gtk::Separator::builder()
                    .orientation(gtk::Orientation::Vertical)
                    .css_classes(["uti-row-split"])
                    .build(),
            );
        }
        // A marker, not a button: hovering or clicking the row opens it.
        content.append(
            &gtk::Image::builder()
                .icon_name("uti-go-next-symbolic")
                .valign(gtk::Align::Center)
                .css_classes(["dim-label", "uti-row-button"])
                .build(),
        );
    }
    gtk::ListBoxRow::builder()
        .child(&content)
        .tooltip_text(start_of(spec.tooltip, 2000))
        .css_classes(["uti-row"])
        .build()
}

/// The text that `row` shows, for checks: of its label, not of its data.
pub fn shown_text(row: &gtk::ListBoxRow) -> Option<String> {
    pub fn find(widget: &gtk::Widget) -> Option<String> {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            return (!label.has_css_class("uti-index")).then(|| label.text().to_string());
        }
        let mut child = widget.first_child();
        while let Some(c) = child {
            if let Some(text) = find(&c) {
                return Some(text);
            }
            child = c.next_sibling();
        }
        None
    }
    find(row.upcast_ref())
}

/// A dim row saying a level has nothing to show (a list placeholder is not
/// shown in a list that never had rows).
pub fn empty_row(text: &str) -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .child(
            &gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .css_classes(["dim-label", "uti-row-box"])
                .build(),
        )
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .build()
}

/// A separator row between list rows (not selectable or activatable).
pub fn separator_row() -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .child(&gtk::Separator::new(gtk::Orientation::Horizontal))
        .selectable(false)
        .activatable(false)
        .focusable(false)
        .css_classes(["uti-separator"])
        .build()
}

/// Top of row `index` of `list` (its bottom for `below`), in list
/// coordinates.
pub fn row_edge(list: &gtk::ListBox, index: usize, below: bool) -> Option<f64> {
    let b = list.row_at_index(index as i32)?.compute_bounds(list)?;
    Some(f64::from(b.y() + if below { b.height() } else { 0.0 }))
}
