//! uti Windows prototype: popup in Slint, toggled by double Ctrl

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Without the Win32 glue (Linux dev builds) the hook side is unused.
#![cfg_attr(not(windows), allow(dead_code))]

mod keys;
mod place;
mod popup;
mod shared;
mod tap;
#[cfg(windows)]
mod windows;

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use keys::{map_key, Mods};
use popup::{Effect, Focus};
use shared::list::Tab;

slint::include_modules!();

type State = Rc<RefCell<popup::Popup>>;

fn main() -> Result<(), slint::PlatformError> {
    let ui = Popup::new()?;
    let state: State = Rc::new(RefCell::new(popup::Popup::new(sample_items())));

    render(&ui, &state.borrow());

    let (w, s) = (ui.as_weak(), state.clone());
    ui.on_key(move |text, ctrl, alt, meta, shift| {
        let Some(ui) = w.upgrade() else {
            return false;
        };
        if ctrl && text.eq_ignore_ascii_case("q") {
            let _ = slint::quit_event_loop();
            return true;
        }
        let Some(key) = map_key(
            &text,
            Mods {
                ctrl,
                alt,
                meta,
                shift,
            },
        ) else {
            return false;
        };
        let effect = s.borrow_mut().on_key(key);
        match effect {
            Some(e) => {
                apply(&ui, &s, e);
                true
            },
            None => false,
        }
    });

    let (w, s) = (ui.as_weak(), state.clone());
    ui.on_query_edited(move |q| {
        let Some(ui) = w.upgrade() else { return };
        s.borrow_mut().set_query(&q);
        render(&ui, &s.borrow());
    });

    let (w, s) = (ui.as_weak(), state.clone());
    ui.on_clicked(move |i| {
        let Some(ui) = w.upgrade() else { return };
        let effect = s.borrow_mut().click(i as usize);
        if let Some(e) = effect {
            apply(&ui, &s, e);
        }
    });

    STATE.with(|cell| *cell.borrow_mut() = Some(state.clone()));
    let (w, s) = (ui.as_weak(), state.clone());
    ui.on_tab_clicked(move |i| {
        let Some(ui) = w.upgrade() else { return };
        if let Some(tab) = Tab::ALL.get(i as usize) {
            s.borrow_mut().select_tab(*tab);
            render(&ui, &s.borrow());
        }
        ui.invoke_focus_search();
    });

    #[cfg(windows)]
    {
        let w = ui.as_weak();
        windows::start_hook(move || {
            let w = w.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = w.upgrade() {
                    toggle(&ui);
                }
            });
        });
    }

    // Shown once at start so it is obvious the app runs.
    show(&ui, &state);
    slint::run_event_loop_until_quit()
}

thread_local! {
    /// Popup state for the double Ctrl toggle, whose callback must be `Send`.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

#[cfg(windows)]
fn toggle(ui: &Popup) {
    if ui.window().is_visible() {
        let _ = ui.hide();
        return;
    }
    if let Some(state) = STATE.with(|c| c.borrow().clone()) {
        show(ui, &state);
    }
}

fn show(ui: &Popup, state: &State) {
    state.borrow_mut().reset();
    render(ui, &state.borrow());
    #[cfg(windows)]
    {
        let size = ui.window().size();
        let (x, y) = windows::popup_position((size.width as i32, size.height as i32));
        ui.window().set_position(slint::PhysicalPosition::new(x, y));
    }
    let _ = ui.show();
    #[cfg(windows)]
    windows::activate(ui.window());
    ui.invoke_focus_search();
}

fn apply(ui: &Popup, state: &State, effect: Effect) {
    match effect {
        Effect::Render | Effect::Unsupported => render(ui, &state.borrow()),
        // Pasting the chosen item comes after the prototype.
        Effect::Hide | Effect::Activate(_) => {
            let _ = ui.hide();
        },
    }
}

fn render(ui: &Popup, state: &popup::Popup) {
    let current = Tab::ALL.iter().position(|t| *t == state.tab()).unwrap_or(0);
    ui.set_current_tab(current as i32);
    ui.set_items(strings(state.visible_items().into_iter().map(str::to_owned)));
    ui.set_selected(state.selected() as i32);
    ui.set_list_focused(state.focus() == Focus::List);
    if ui.get_query() != state.query() {
        ui.set_query(state.query().into());
    }
    ui.invoke_show_row(state.selected() as i32);
}

fn strings(items: impl Iterator<Item = impl Into<SharedString>>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(items.map(Into::into).collect::<Vec<_>>()))
}

/// Placeholder items until clipboard, snippets and launcher are ported.
fn sample_items() -> [Vec<String>; 3] {
    let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect();
    [
        v(&[
            "https://github.com/noppomario/uti",
            "cargo build --release --target x86_64-pc-windows-msvc",
            "日本語のテキスト（フォント確認用）",
            "Lorem ipsum dolor sit amet, consectetur adipiscing elit",
            "C:\\Users\\Public\\Documents",
            "12345",
            "uti",
            "Slint",
            "Windows",
            "tenth item",
            "eleventh item",
            "twelfth item",
            "thirteenth item",
            "fourteenth item",
            "fifteenth item",
        ]),
        v(&["お世話になっております。", "Best regards,", "TODO: "]),
        v(&["Notepad", "Explorer", "Calculator", "Command Prompt"]),
    ]
}
