//! Identité des fenêtres X11 : fenêtre active et liste des clients du gestionnaire de fenêtres.

use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};

use crate::error::X11Error;
use crate::process::process_name;
use crate::session::Session;

/// Taille maximale lue pour une propriété, en mots de 32 bits.
const MAX_WORDS: u32 = 4096;

/// Instantané de l'identité d'une fenêtre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Identifiant de la fenêtre X11.
    pub handle: isize,
    /// Identifiant du processus propriétaire.
    pub process_id: u32,
    /// Nom du processus (`comm`).
    pub process: String,
    /// Titre de la fenêtre au moment de la lecture.
    pub title: String,
}

/// Lit une propriété de mots de 32 bits.
///
/// Paramètres : la session, la fenêtre, l'atome de la propriété.
/// Retour : les mots, vides si la propriété est absente.
fn words(session: &Session, window: Window, property: Atom) -> Result<Vec<u32>, X11Error> {
    let reply = session
        .conn
        .get_property(false, window, property, AtomEnum::ANY, 0, MAX_WORDS)?
        .reply()?;
    Ok(reply.value32().map_or_else(Vec::new, Iterator::collect))
}

/// Lit une propriété texte en octets.
///
/// Paramètres : la session, la fenêtre, la propriété et le type attendu.
/// Retour : le texte (UTF-8 avec remplacement), ou `None` si absent ou vide.
fn text(session: &Session, window: Window, property: Atom, kind: Atom) -> Result<Option<String>, X11Error> {
    let reply = session
        .conn
        .get_property(false, window, property, kind, 0, MAX_WORDS)?
        .reply()?;
    Ok((!reply.value.is_empty()).then(|| String::from_utf8_lossy(&reply.value).into_owned()))
}

/// Lit le titre : `_NET_WM_NAME`, à défaut `WM_NAME`.
///
/// Paramètres : la session et la fenêtre.
/// Retour : le titre, vide si la fenêtre n'en a pas.
fn title(session: &Session, window: Window) -> Result<String, X11Error> {
    let modern = text(session, window, session.atoms.wm_name, session.atoms.utf8_string)?;
    match modern {
        Some(value) => Ok(value),
        None => Ok(text(session, window, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())?.unwrap_or_default()),
    }
}

/// Lit l'identité d'une fenêtre.
///
/// Paramètres : la session et l'identifiant X11.
/// Retour : l'instantané, ou `None` si le pid ou le processus est illisible.
///
/// # Errors
///
/// `Request` si le serveur refuse la lecture.
pub fn describe(session: &Session, window: Window) -> Result<Option<WindowInfo>, X11Error> {
    let Some(&process_id) = words(session, window, session.atoms.wm_pid)?.first() else {
        return Ok(None);
    };
    let Some(process) = process_name(process_id) else {
        return Ok(None);
    };
    Ok(Some(WindowInfo {
        handle: isize::try_from(window).map_err(|_| X11Error::InvalidWindow)?,
        process_id,
        process,
        title: title(session, window)?,
    }))
}

/// Lit la fenêtre au premier plan d'une session.
///
/// Paramètres : la session.
/// Retour : son identité.
///
/// # Errors
///
/// `NoForegroundWindow` sans fenêtre active, `UnreadableProperty` si son pid ou son processus est illisible.
pub fn foreground_on(session: &Session) -> Result<WindowInfo, X11Error> {
    let active = words(session, session.root, session.atoms.active_window)?
        .first()
        .copied()
        .filter(|&window| window != 0)
        .ok_or(X11Error::NoForegroundWindow)?;
    describe(session, active)?.ok_or(X11Error::UnreadableProperty("_NET_WM_PID"))
}

/// Liste les clients du gestionnaire de fenêtres dont le processus est lisible.
///
/// Paramètres : la session.
/// Retour : leurs identités, dans l'ordre de `_NET_CLIENT_LIST`.
///
/// # Errors
///
/// `Request` si le serveur refuse la lecture de la liste.
pub fn visible_windows_on(session: &Session) -> Result<Vec<WindowInfo>, X11Error> {
    let clients = words(session, session.root, session.atoms.client_list)?;
    Ok(clients
        .into_iter()
        .filter_map(|window| describe(session, window).ok().flatten())
        .collect())
}

/// Lit la fenêtre au premier plan du display de l'environnement.
///
/// Retour : son identité.
///
/// # Errors
///
/// `Connect` sans display, puis les erreurs de `foreground_on`.
pub fn foreground() -> Result<WindowInfo, X11Error> {
    foreground_on(&Session::connect(None)?)
}

/// Liste les fenêtres du display de l'environnement.
///
/// Retour : leurs identités.
///
/// # Errors
///
/// `Connect` sans display, puis les erreurs de `visible_windows_on`.
pub fn visible_windows() -> Result<Vec<WindowInfo>, X11Error> {
    visible_windows_on(&Session::connect(None)?)
}
