//! Color scheme, glass, size and scrollbars of the popup

use std::collections::HashMap;

use adw::prelude::*;

use crate::app::App;
use crate::state::appearance::{self, ColorScheme};
use crate::state::list::Tab;
use crate::state::scrollbar::Scrollbar;
use crate::state::size::Size;
use crate::ui;

/// Frosted glass, on top of style.css.
const GLASS: &str = include_str!("../../../data/glass.css");

/// The window height, trimmed so the list ends on a row boundary instead of
/// showing half of the next row above the footer. Row height depends on the
/// theme and font, so it is measured rather than hard-coded; `None` with too few
/// rows to do so.
pub fn fit_to_rows(
    root: &adw::ApplicationWindow,
    lists: &HashMap<Tab, gtk::ListBox>,
    tab: Tab,
) -> Option<i32> {
    // Not one of another tab, which may have other rows.
    let listbox = lists.get(&tab).filter(|list| list.is_mapped())?;
    // Two rows are needed to know the pitch.
    // In the parent's coordinates, which count the padding of the list.
    let parent = listbox.parent()?;
    let a = listbox.row_at_index(0)?.compute_bounds(&parent)?;
    let b = listbox.row_at_index(1)?.compute_bounds(&parent)?;
    let scrolled = listbox.ancestor(gtk::ScrolledWindow::static_type())?;
    let top = f64::from(a.y());
    let pitch = f64::from(b.y() - a.y());
    let gap = pitch - f64::from(a.height());
    let viewport = f64::from(scrolled.height());
    if pitch <= 0.0 || viewport <= 0.0 {
        return None;
    }
    // Same padding below the last full row as above the first one.
    let rows = ((viewport - 2.0 * top + gap) / pitch).floor().max(1.0);
    let fitted = 2.0 * top + rows * pitch - gap;
    let excess = (viewport - fitted).round() as i32;
    Some(root.height() - excess.max(0))
}

impl App {
    pub fn size(&self) -> Size {
        Size::parse(&self.config.theme.size)
    }

    /// Applies `theme.colorScheme` to every window.
    pub fn apply_color_scheme(&self) {
        let scheme = match ColorScheme::parse(&self.config.theme.color_scheme) {
            ColorScheme::System => adw::ColorScheme::Default,
            ColorScheme::Light => adw::ColorScheme::ForceLight,
            ColorScheme::Dark => adw::ColorScheme::ForceDark,
        };
        adw::StyleManager::default().set_color_scheme(scheme);
    }

    /// Makes the popup see-through, or not, as `theme.glass` and the desktop
    /// have it now, and shows in Settings whether it can be.
    pub fn sync_glass(&mut self) {
        let blurs = self.desktop.blurs();
        let high_contrast = adw::StyleManager::default().is_high_contrast();
        let on = appearance::glass(self.config.theme.glass, blurs, high_contrast);
        let display = WidgetExt::display(&self.ui.root);
        match self.glass.take() {
            Some(css) if !on => gtk::style_context_remove_provider_for_display(&display, &css),
            None if on => {
                let css = ui::stylesheet(GLASS);
                // Above style.css, whose rules it replaces.
                let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1;
                gtk::style_context_add_provider_for_display(&display, &css, priority);
                self.glass = Some(css);
            },
            unchanged => self.glass = unchanged,
        }
        if let Some(ui) = &self.settings {
            ui.set_glass(blurs, self.config.theme.glass);
        }
    }

    /// Resizes the main window for `theme.size`.
    pub fn apply_size(&mut self) {
        let size = self.size();
        for other in Size::ALL {
            self.ui.root.remove_css_class(other.css_class());
        }
        self.ui.root.add_css_class(size.css_class());
        let (width, height) = self.config.theme.window_size();
        self.applied_size.set((width, height));
        crate::desktop::set_size(self.ui.root.upcast_ref(), width, height);
        self.ui.toolbar.set_reveal_bottom_bars(size.show_footer());
        self.sync_search_bar();
        // Trim again on the next show, with the new row height.
        self.rows_fitted.set(false);
        self.sync_window_size_setting();
    }

    /// Keeps the size the user gave the pinned window, if any (ADR-044).
    pub fn save_window_size(&mut self) {
        let size = self.ui.root.default_size();
        if !self.ui.root.is_resizable()
            || size == self.applied_size.get()
            || size == self.pinned_size
        {
            return;
        }
        self.applied_size.set(size);
        // From now on the size it was pinned with is one the user may choose.
        self.pinned_size = size;
        let reloaded = self.config.reload_if_changed();
        self.config.theme.resize(size);
        self.save_config(reloaded);
        self.sync_window_size_setting();
    }

    fn sync_window_size_setting(&self) {
        if let Some(ui) = &self.settings {
            ui.set_resized(self.config.theme.resized());
        }
    }

    /// Applies `theme.scrollbar` to every list.
    pub fn apply_scrollbar(&self) {
        let style = Scrollbar::parse(&self.config.theme.scrollbar);
        for other in Scrollbar::ALL {
            self.ui.root.remove_css_class(other.css_class());
        }
        self.ui.root.add_css_class(style.css_class());
        let lists = self.ui.lists.values().chain(self.cascade.iter().map(|l| &l.list));
        for list in lists {
            self.style_scrolled(list);
        }
    }

    /// Applies `theme.scrollbar` to the scrolled window around `list`.
    pub fn style_scrolled(&self, list: &gtk::ListBox) {
        let style = Scrollbar::parse(&self.config.theme.scrollbar);
        let Some(pane) = list
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        else {
            return;
        };
        pane.set_vscrollbar_policy(if style.visible() {
            gtk::PolicyType::Automatic
        } else {
            // Scrolls without a scrollbar.
            gtk::PolicyType::External
        });
        pane.set_overlay_scrolling(style.overlays());
    }
}
