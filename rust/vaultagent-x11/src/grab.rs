//! Contrôle qu'aucun autre client ne tient le clavier (écran de verrouillage, menu ouvert) avant une frappe.

use x11rb::CURRENT_TIME;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, GrabStatus};

use crate::error::X11Error;
use crate::session::Session;

/// Vérifie que le clavier est libre en le saisissant puis en le relâchant aussitôt.
///
/// Un écran de verrouillage garde `_NET_ACTIVE_WINDOW` sur la dernière fenêtre active mais saisit le clavier :
/// sans ce contrôle, la frappe partirait dans son champ.
///
/// Paramètres : la session.
/// Retour : `Ok` si la saisie a réussi, c'est-à-dire si aucun autre client ne tient le clavier.
///
/// # Errors
///
/// `KeyboardGrabbed` si un autre client tient le clavier, `Request` si le serveur refuse la requête.
pub fn ensure_keyboard_free(session: &Session) -> Result<(), X11Error> {
    let status = session
        .conn
        .grab_keyboard(false, session.root, CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?
        .reply()?
        .status;
    if status != GrabStatus::SUCCESS {
        return Err(X11Error::KeyboardGrabbed);
    }
    session.conn.ungrab_keyboard(CURRENT_TIME)?;
    session.conn.flush()?;
    Ok(())
}
