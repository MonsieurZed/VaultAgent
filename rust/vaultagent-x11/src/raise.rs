//! Mise au premier plan d'une fenêtre par message client EWMH `_NET_ACTIVE_WINDOW`.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt, EventMask};

use crate::error::X11Error;
use crate::session::Session;

/// Indication de source « outil de pagination » : le gestionnaire accepte alors le changement de focus.
const SOURCE_PAGER: u32 = 2;

/// Demande l'activation d'une fenêtre sur une session.
///
/// Paramètres : la session et l'identifiant X11.
///
/// # Errors
///
/// `InvalidWindow` si l'identifiant dépasse 32 bits, `Request` si le serveur refuse l'envoi.
pub fn bring_to_front_on(session: &Session, window: isize) -> Result<(), X11Error> {
    let window = u32::try_from(window).map_err(|_| X11Error::InvalidWindow)?;
    let event = ClientMessageEvent::new(32, window, session.atoms.active_window, [SOURCE_PAGER, 0, 0, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    session.conn.send_event(false, session.root, mask, event)?.check()?;
    session.conn.flush()?;
    Ok(())
}

/// Demande l'activation d'une fenêtre du display de l'environnement.
///
/// Paramètres : l'identifiant X11.
///
/// # Errors
///
/// `Connect` sans display, puis les erreurs de `bring_to_front_on`.
pub fn bring_to_front(window: isize) -> Result<(), X11Error> {
    bring_to_front_on(&Session::connect(None)?, window)
}
