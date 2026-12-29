//! Clipboard watch over the data-control protocol
//!
//! A Wayland client only sees clipboard changes while it has keyboard focus.
//! Data control (`ext-data-control-v1`, or the older
//! `wlr-data-control-unstable-v1`) is the protocol clipboard managers use
//! instead: it reports every new selection. It runs on a Wayland connection
//! of its own, in a thread of its own, so GTK's connection stays untouched.

use std::collections::HashMap;
use std::io::Read;

use wayland_client::backend::ObjectId;
use wayland_client::globals::{registry_queue_init, GlobalList, GlobalListContents};
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};

use super::super::{DesktopEvent, SECRET_HINT};
use crate::clipboard::MAX_BYTES;

/// Text types, best first: what a selection is read as.
const TEXT_TYPES: [&str; 5] =
    ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];

/// Type that Plasma's clipboard adds when it offers the last text again after
/// the app it came from quit: no new copy.
const SAME_AGAIN: &str = "application/x-kde-onlyReplaceEmpty";

/// The type to read a selection offered as `types` in, or `None` if it holds
/// no text, is marked secret or is no new copy.
fn pick_type(types: &[String]) -> Option<&'static str> {
    if types.iter().any(|t| t == SECRET_HINT || t == SAME_AGAIN) {
        return None;
    }
    TEXT_TYPES.into_iter().find(|wanted| types.iter().any(|t| t == wanted))
}

/// Text of `bytes` offered as `mime`. X11's STRING is Latin-1, but many
/// programs send UTF-8.
fn decode(mime: &str, bytes: Vec<u8>) -> Option<String> {
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(e) if mime == "STRING" => Some(e.as_bytes().iter().map(|b| char::from(*b)).collect()),
        Err(_) => None,
    }
}

/// Starts watching; `emit` runs on the watch thread for every new text.
///
/// # Returns
///
/// `false` if the compositor offers no data control (nothing is watched).
pub fn watch(emit: impl Fn(DesktopEvent) + Send + Clone + 'static) -> bool {
    let conn = match Connection::connect_to_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Clipboard watch: no Wayland connection: {e}");
            return false;
        },
    };
    let Ok((globals, mut queue)) = registry_queue_init::<State>(&conn) else {
        return false;
    };
    let qh = queue.handle();
    let Ok(seat) = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=1, ()) else {
        eprintln!("Clipboard watch: no seat");
        return false;
    };
    if !ext::start(&globals, &qh, &seat) && !wlr::start(&globals, &qh, &seat) {
        eprintln!("Clipboard watch: the compositor offers no data control");
        return false;
    }
    // The compositor first tells what the clipboard holds: no new copy, and
    // maybe an entry that the user deleted before uti was started again.
    let mut state = State::default();
    if let Err(e) = queue.roundtrip(&mut state) {
        eprintln!("Clipboard watch: no answer from the compositor: {e}");
        return false;
    }
    state.selection = None;
    let spawned = std::thread::Builder::new()
        .name("uti-clipboard".into())
        .spawn(move || run(conn, queue, state, emit));
    spawned.is_ok()
}

fn run(
    conn: Connection,
    mut queue: wayland_client::EventQueue<State>,
    mut state: State,
    emit: impl Fn(DesktopEvent) + Send + Clone + 'static,
) {
    loop {
        if let Err(e) = queue.blocking_dispatch(&mut state) {
            eprintln!("Clipboard watch stopped: {e}");
            return;
        }
        if state.finished {
            eprintln!("Clipboard watch stopped: the data device went away");
            return;
        }
        let Some((mime, read)) = state.selection.take() else {
            continue;
        };
        let (reader, writer) = match std::io::pipe() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Clipboard watch: pipe failed: {e}");
                continue;
            },
        };
        read(&writer);
        drop(writer);
        if let Err(e) = conn.flush() {
            eprintln!("Clipboard watch: flush failed: {e}");
            continue;
        }
        // The source app writes while this thread goes on dispatching, so a
        // slow or stuck source never stops the watch.
        let emit = emit.clone();
        let _ = std::thread::Builder::new().name("uti-clipboard-read".into()).spawn(move || {
            let mut bytes = Vec::new();
            if reader.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).is_err()
                || bytes.len() > MAX_BYTES
            {
                return;
            }
            if let Some(text) = decode(mime, bytes) {
                if !text.is_empty() {
                    emit(DesktopEvent::ClipboardText(text));
                }
            }
        });
    }
}

/// Asks the offer for its data in a type into the pipe's write end.
type ReadSelection = Box<dyn FnOnce(&std::io::PipeWriter) + Send>;

#[derive(Default)]
struct State {
    /// Types of the offers not yet chosen or dropped.
    types: HashMap<ObjectId, Vec<String>>,
    /// The new selection and its type, waiting to be read.
    selection: Option<(&'static str, ReadSelection)>,
    finished: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The same client code for both data-control protocols, which differ only
/// in names.
macro_rules! data_control {
    ($name:ident, $($base:ident)::+, $m:ident::$M:ident, $d:ident::$D:ident, $o:ident::$O:ident) => {
        mod $name {
            use std::os::fd::AsFd;

            use $($base)::+::{
                $d::{self as device, $D as Device},
                $m::{self as manager, $M as Manager},
                $o::{self as offer, $O as Offer},
            };

            use super::*;

            /// Binds the manager and asks for the seat's data device.
            pub fn start(globals: &GlobalList, qh: &QueueHandle<State>, seat: &wl_seat::WlSeat) -> bool {
                match globals.bind::<Manager, _, _>(qh, 1..=1, ()) {
                    Ok(m) => {
                        m.get_data_device(seat, qh, ());
                        true
                    },
                    Err(_) => false,
                }
            }

            impl Dispatch<Manager, ()> for State {
                fn event(
                    _: &mut Self,
                    _: &Manager,
                    _: manager::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                }
            }

            impl Dispatch<Device, ()> for State {
                fn event(
                    state: &mut Self,
                    _: &Device,
                    event: device::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                    match event {
                        device::Event::DataOffer { id } => {
                            state.types.insert(id.id(), Vec::new());
                        },
                        device::Event::Selection { id: Some(offer) } => {
                            let types = state.types.remove(&offer.id()).unwrap_or_default();
                            state.selection = match pick_type(&types) {
                                Some(t) => Some((
                                    t,
                                    Box::new(move |fd: &std::io::PipeWriter| {
                                        offer.receive(t.to_string(), fd.as_fd());
                                        offer.destroy();
                                    }),
                                )),
                                None => {
                                    offer.destroy();
                                    None
                                },
                            };
                        },
                        device::Event::PrimarySelection { id: Some(offer) } => {
                            state.types.remove(&offer.id());
                            offer.destroy();
                        },
                        device::Event::Finished => state.finished = true,
                        _ => {},
                    }
                }

                event_created_child!(State, Device, [
                    device::EVT_DATA_OFFER_OPCODE => (Offer, ()),
                ]);
            }

            impl Dispatch<Offer, ()> for State {
                fn event(
                    state: &mut Self,
                    offer: &Offer,
                    event: offer::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                    if let offer::Event::Offer { mime_type } = event {
                        if let Some(types) = state.types.get_mut(&offer.id()) {
                            types.push(mime_type);
                        }
                    }
                }
            }
        }
    };
}

data_control!(
    ext,
    wayland_protocols::ext::data_control::v1::client,
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_device_v1::ExtDataControlDeviceV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1
);
data_control!(
    wlr,
    wayland_protocols_wlr::data_control::v1::client,
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1
);

#[cfg(test)]
mod tests {
    use super::*;

    fn types(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn prefers_utf8_text() {
        let offered = types(&["text/html", "text/plain", "text/plain;charset=utf-8"]);
        assert_eq!(pick_type(&offered), Some("text/plain;charset=utf-8"));
    }

    #[test]
    fn falls_back_to_x11_names() {
        assert_eq!(pick_type(&types(&["image/png", "UTF8_STRING"])), Some("UTF8_STRING"));
    }

    #[test]
    fn skips_selections_without_text() {
        assert_eq!(pick_type(&types(&["image/png"])), None);
    }

    #[test]
    fn skips_what_plasma_offers_again() {
        let offered = types(&["text/plain", "application/x-kde-onlyReplaceEmpty"]);
        assert_eq!(pick_type(&offered), None);
    }

    #[test]
    fn an_old_x11_program_may_send_latin_1() {
        assert_eq!(decode("STRING", b"caf\xe9".to_vec()).as_deref(), Some("caf\u{e9}"));
        assert_eq!(decode("STRING", "caf\u{e9}".into()).as_deref(), Some("caf\u{e9}"));
        assert_eq!(decode("text/plain", b"caf\xe9".to_vec()), None);
    }

    #[test]
    fn skips_secrets_from_password_managers() {
        let offered = types(&["text/plain;charset=utf-8", "x-kde-passwordManagerHint"]);
        assert_eq!(pick_type(&offered), None);
    }
}
