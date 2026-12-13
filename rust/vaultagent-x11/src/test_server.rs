//! Serveur `Xvfb` jetable et fenêtre factice des tests réels ; rien ne touche au display de l'utilisateur.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt, CreateWindowAux, EventMask, InputFocus, PropMode, Window, WindowClass,
};
use x11rb::wrapper::ConnectionExt as WrapperExt;

use crate::session::Session;

/// Premier numéro de display essayé ; les numéros dont le verrou `/tmp/.X<n>-lock` existe sont sautés.
const FIRST_DISPLAY: u32 = 99;

/// Processus `Xvfb` tué à la destruction.
pub struct XServer {
    /// Processus du serveur.
    child: Child,
    /// Nom du display, par exemple `:99`.
    pub display: String,
}

impl XServer {
    /// Lance `Xvfb` sur un display libre.
    ///
    /// Retour : le serveur prêt à accepter des connexions, ou `None` si `Xvfb` est absent ou ne démarre pas.
    pub fn start() -> Option<Self> {
        let number = (FIRST_DISPLAY..FIRST_DISPLAY + 30).find(|n| !Path::new(&format!("/tmp/.X{n}-lock")).exists())?;
        let display = format!(":{number}");
        let child = Command::new("Xvfb")
            .args([display.as_str(), "-nolisten", "tcp", "-screen", "0", "640x480x24"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let server = Self { child, display };
        (0..50)
            .any(|_| {
                sleep(Duration::from_millis(100));
                Session::connect(Some(&server.display)).is_ok()
            })
            .then_some(server)
    }

    /// Ouvre une session sur ce serveur.
    ///
    /// Retour : la session.
    pub fn session(&self) -> Session {
        Session::connect(Some(&self.display)).expect("connexion au Xvfb de test")
    }
}

impl Drop for XServer {
    /// Arrête le serveur et attend sa fin pour libérer son verrou.
    fn drop(&mut self) {
        self.child.kill().unwrap_or_default();
        self.child.wait().unwrap_or_default();
    }
}

/// Crée une fenêtre visible, titrée, avec `_NET_WM_PID`, qui reçoit le focus et les touches.
///
/// Paramètres : la session et le titre.
/// Retour : l'identifiant de la fenêtre.
pub fn create_window(session: &Session, title: &str) -> Window {
    let conn = &session.conn;
    let window = conn.generate_id().expect("identifiant de fenêtre");
    let aux = CreateWindowAux::new().event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE);
    conn.create_window(
        0,
        window,
        session.root,
        0,
        0,
        200,
        100,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &aux,
    )
    .expect("create_window");
    conn.change_property8(
        PropMode::REPLACE,
        window,
        session.atoms.wm_name,
        session.atoms.utf8_string,
        title.as_bytes(),
    )
    .expect("titre");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        session.atoms.wm_pid,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )
    .expect("pid");
    conn.map_window(window).expect("map_window");
    conn.get_input_focus().expect("sync").reply().expect("sync");
    conn.set_input_focus(InputFocus::POINTER_ROOT, window, x11rb::CURRENT_TIME)
        .expect("focus");
    conn.get_input_focus().expect("sync").reply().expect("sync");
    window
}

/// Joue le rôle du gestionnaire de fenêtres : annonce la liste des clients et la fenêtre active.
///
/// Paramètres : la session et la fenêtre à annoncer.
pub fn announce(session: &Session, window: Window) {
    let conn = &session.conn;
    conn.change_property32(
        PropMode::REPLACE,
        session.root,
        session.atoms.client_list,
        AtomEnum::WINDOW,
        &[window],
    )
    .expect("client list");
    conn.change_property32(
        PropMode::REPLACE,
        session.root,
        session.atoms.active_window,
        AtomEnum::WINDOW,
        &[window],
    )
    .expect("active window");
    conn.get_input_focus().expect("sync").reply().expect("sync");
}

/// Vide la file d'événements de la session.
///
/// Paramètres : la session.
/// Retour : les événements reçus, dans l'ordre.
pub fn drain(session: &Session) -> Vec<Event> {
    session.conn.get_input_focus().expect("sync").reply().expect("sync");
    std::iter::from_fn(|| session.conn.poll_for_event().expect("événement")).collect()
}
