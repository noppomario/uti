//! Whether the compositor blurs what is behind a see-through window
//!
//! GTK asks for the blur itself (`backdrop-filter` in glass.css) through
//! ext-background-effect, but does not tell whether anything comes of it.
//! uti asks on a connection of its own, as in `clipboard.rs`.

use gtk::prelude::*;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::{
    self as manager, Capability, ExtBackgroundEffectManagerV1,
};

/// The first GTK that turns `backdrop-filter` of a window into that protocol.
const GTK: (u32, u32, u32) = (4, 23, 3);

/// Whether the compositor can blur now: KWin takes it back while its effect
/// is turned off.
#[derive(Default)]
struct State {
    blur: bool,
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Capabilities { flags } = event {
            state.blur = matches!(flags, WEnum::Value(f) if f.contains(Capability::Blur));
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// What the compositor says, or `None` without the protocol.
fn capability() -> Option<bool> {
    let conn = Connection::connect_to_env().ok()?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
    let _manager: ExtBackgroundEffectManagerV1 = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
    let mut state = State::default();
    queue.roundtrip(&mut state).ok()?;
    Some(state.blur)
}

/// Whether a see-through window of uti gets a blurred background.
pub fn supported() -> bool {
    (gtk::major_version(), gtk::minor_version(), gtk::micro_version()) >= GTK
        && gtk::gdk::Display::default().is_some_and(|d| d.type_().name() == "GdkWaylandDisplay")
        && capability() == Some(true)
        // Hyprland has the capability even with its blur turned off.
        && super::hyprland::blurs().unwrap_or(true)
}
