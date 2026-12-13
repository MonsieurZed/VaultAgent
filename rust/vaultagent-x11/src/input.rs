//! Frappe Unicode par `XTest`, un caractère à la fois, avec contrôle de la cible avant chaque caractère.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{ConnectionExt, KEY_PRESS_EVENT, KEY_RELEASE_EVENT};
use x11rb::protocol::xtest::{self, ConnectionExt as XTestExt};

use zeroize::Zeroizing;

use crate::error::{TypeError, X11Error};
use crate::grab::ensure_keyboard_free;
use crate::keysym::{free_keycode, keysym_for};
use crate::session::Session;

/// Keycode emprunté à la frappe, dont le mapping est vidé à la destruction.
struct BorrowedKeycode<'a> {
    /// Session qui porte la connexion.
    session: &'a Session,
    /// Keycode libre choisi.
    keycode: u8,
    /// Nombre de keysyms par keycode du serveur.
    per_keycode: u8,
}

impl BorrowedKeycode<'_> {
    /// Affecte un keysym à la première colonne du keycode, les autres restant vides.
    ///
    /// Paramètres : le keysym.
    /// Retour : `Ok` si le serveur a accepté le mapping.
    fn assign(&self, keysym: u32) -> Result<(), X11Error> {
        let mut row = vec![0_u32; usize::from(self.per_keycode)];
        row[0] = keysym;
        self.session
            .conn
            .change_keyboard_mapping(1, self.keycode, self.per_keycode, &row)?
            .check()?;
        Ok(())
    }

    /// Attend que le serveur ait traité toutes les requêtes envoyées.
    fn sync(&self) -> Result<(), X11Error> {
        self.session.conn.get_input_focus()?.reply()?;
        Ok(())
    }
}

impl Drop for BorrowedKeycode<'_> {
    /// Restaure le mapping vide du keycode, même après une erreur ou un refus.
    fn drop(&mut self) {
        let empty = vec![0_u32; usize::from(self.per_keycode)];
        if let Ok(cookie) = self
            .session
            .conn
            .change_keyboard_mapping(1, self.keycode, self.per_keycode, &empty)
        {
            cookie.check().unwrap_or_default();
        }
        self.session.conn.flush().unwrap_or_default();
    }
}

/// Réserve un keycode libre du mapping courant.
///
/// Paramètres : la session.
/// Retour : le keycode emprunté, ou `NoFreeKeycode` si le mapping est plein.
fn borrow_keycode(session: &Session) -> Result<BorrowedKeycode<'_>, X11Error> {
    let setup = session.conn.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let mapping = session.conn.get_keyboard_mapping(first, last - first + 1)?.reply()?;
    let keycode = free_keycode(first, usize::from(mapping.keysyms_per_keycode), &mapping.keysyms)
        .ok_or(X11Error::NoFreeKeycode)?;
    Ok(BorrowedKeycode {
        session,
        keycode,
        per_keycode: mapping.keysyms_per_keycode,
    })
}

/// Envoie un appui puis un relâchement du keycode par `XTest`.
///
/// Paramètres : la session et le keycode.
fn press_and_release(session: &Session, keycode: u8) -> Result<(), X11Error> {
    for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
        session.conn.xtest_fake_input(kind, keycode, 0, session.root, 0, 0, 0)?;
    }
    Ok(())
}

/// Tape un texte sur une session, `check` étant appelé avant chaque caractère.
///
/// Paramètres : la session, le texte secret (jamais copié ni journalisé) et le contrôle de cible.
/// Retour : le nombre de caractères tapés.
///
/// # Errors
///
/// `Refused` dès que `check` refuse (plus rien n'est tapé), `X11(KeyboardGrabbed)` si un autre client tient le
/// clavier avant un caractère, `X11` si l'extension `XTest` manque ou si le serveur refuse une requête ; le mapping emprunté est restauré dans tous les cas.
pub fn type_text_on<E>(
    session: &Session,
    text: &Zeroizing<String>,
    mut check: impl FnMut() -> Result<(), E>,
) -> Result<usize, TypeError<E>> {
    session
        .conn
        .extension_information(xtest::X11_EXTENSION_NAME)
        .map_err(X11Error::from)?
        .ok_or(X11Error::MissingExtension("XTEST"))?;
    let borrowed = borrow_keycode(session)?;
    let mut typed = 0;
    for character in text.chars() {
        check().map_err(|reason| TypeError::Refused { reason, typed })?;
        ensure_keyboard_free(session)?;
        borrowed.assign(keysym_for(character))?;
        borrowed.sync()?;
        press_and_release(session, borrowed.keycode)?;
        borrowed.sync()?;
        typed += 1;
    }
    Ok(typed)
}

/// Tape un texte sur le display de l'environnement.
///
/// Paramètres : le texte secret et le contrôle de cible.
/// Retour : le nombre de caractères tapés.
///
/// # Errors
///
/// `X11(Connect)` sans display, puis les erreurs de `type_text_on`.
pub fn type_text<E>(text: &Zeroizing<String>, check: impl FnMut() -> Result<(), E>) -> Result<usize, TypeError<E>> {
    type_text_on(&Session::connect(None)?, text, check)
}
