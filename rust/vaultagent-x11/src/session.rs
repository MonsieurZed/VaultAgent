//! Connexion X11, fenêtre racine et atomes EWMH utilisés par la crate.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, ConnectionExt};
use x11rb::rust_connection::RustConnection;

use crate::error::X11Error;

/// Atomes dont la crate a besoin.
#[derive(Debug, Clone, Copy)]
pub struct Atoms {
    /// `_NET_ACTIVE_WINDOW`.
    pub active_window: Atom,
    /// `_NET_CLIENT_LIST`.
    pub client_list: Atom,
    /// `_NET_WM_PID`.
    pub wm_pid: Atom,
    /// `_NET_WM_NAME`.
    pub wm_name: Atom,
    /// `UTF8_STRING`.
    pub utf8_string: Atom,
}

/// Connexion ouverte au serveur X11 avec sa racine et ses atomes.
pub struct Session {
    /// Connexion pure Rust.
    pub conn: RustConnection,
    /// Fenêtre racine de l'écran par défaut.
    pub root: u32,
    /// Atomes internés à la connexion.
    pub atoms: Atoms,
}

/// Interne un atome existant ou nouveau.
///
/// Paramètres : la connexion et le nom.
/// Retour : l'atome, ou l'erreur de requête.
fn intern(conn: &RustConnection, name: &str) -> Result<Atom, X11Error> {
    Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

impl Session {
    /// Ouvre une connexion.
    ///
    /// Paramètres : le display (`:99`), ou `None` pour lire `DISPLAY`.
    /// Retour : la session, ou `Connect` si le serveur est injoignable.
    ///
    /// # Errors
    ///
    /// `Connect` sans display utilisable, `Request` si l'internement des atomes échoue.
    pub fn connect(display: Option<&str>) -> Result<Self, X11Error> {
        let (conn, screen) = RustConnection::connect(display).map_err(|error| X11Error::Connect(error.to_string()))?;
        let root = conn
            .setup()
            .roots
            .get(screen)
            .ok_or_else(|| X11Error::Connect("no screen".to_owned()))?
            .root;
        let atoms = Atoms {
            active_window: intern(&conn, "_NET_ACTIVE_WINDOW")?,
            client_list: intern(&conn, "_NET_CLIENT_LIST")?,
            wm_pid: intern(&conn, "_NET_WM_PID")?,
            wm_name: intern(&conn, "_NET_WM_NAME")?,
            utf8_string: intern(&conn, "UTF8_STRING")?,
        };
        Ok(Self { conn, root, atoms })
    }
}
