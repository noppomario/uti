//! What a person does with uti, on every desktop of `tools/e2e/run.sh`, which
//! starts the desktop and uti. spec.toml lists what has to work.

mod appearance;
mod apps_power;
mod basics;
mod clipboard;
mod dnd;
mod edit;
mod external;
mod failures;
mod hotkey;
mod interruptions;
mod launcher;
mod look;
mod mouse;
mod nodes;
mod open;
mod palette;
mod pin;
mod resize;
mod scaled;
mod screens;
mod settings;
mod snippet_edit;
mod touch;
mod tray;
#[cfg(unix)]
mod upgrade;
