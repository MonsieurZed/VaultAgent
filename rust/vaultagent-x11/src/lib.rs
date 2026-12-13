//! Fenêtres et frappe X11 de `VaultAgent`, sans `unsafe` : identité de la fenêtre active (`window`), mise au
//! premier plan (`raise`), frappe `XTest` contrôlée caractère par caractère (`input`), au-dessus de `x11rb`.
//!
//! Le gestionnaire de fenêtres doit annoncer `_NET_ACTIVE_WINDOW` et `_NET_CLIENT_LIST` (EWMH). Wayland n'est
//! pas géré : seule une session X11 (ou `XWayland` pour ses fenêtres) est lue.

#![cfg(target_os = "linux")]

pub mod error;
pub mod grab;
pub mod input;
pub mod keysym;
pub mod process;
pub mod raise;
pub mod session;
pub mod window;

#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod test_server;

pub use error::{TypeError, X11Error};
pub use input::{type_text, type_text_on};
pub use raise::{bring_to_front, bring_to_front_on};
pub use session::Session;
pub use window::{WindowInfo, describe, foreground, foreground_on, visible_windows, visible_windows_on};
