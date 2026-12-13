//! Erreurs des enveloppes X11 : texte court, sans titre de fenêtre ni secret.

use std::fmt;

/// Échec d'une lecture ou d'une action sur le serveur X11.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11Error {
    /// Connexion impossible : `DISPLAY` absent ou serveur injoignable.
    Connect(String),
    /// Requête ou réponse X11 en erreur.
    Request(String),
    /// Extension X11 absente du serveur.
    MissingExtension(&'static str),
    /// Aucune fenêtre active n'est annoncée par le gestionnaire de fenêtres.
    NoForegroundWindow,
    /// Une propriété de fenêtre est absente ou illisible.
    UnreadableProperty(&'static str),
    /// Identifiant de fenêtre hors de l'intervalle X11.
    InvalidWindow,
    /// Aucun keycode libre pour porter un caractère temporaire.
    NoFreeKeycode,
    /// Un autre client tient le clavier (écran de verrouillage, menu) : la frappe n'atteindrait pas la cible.
    KeyboardGrabbed,
}

impl fmt::Display for X11Error {
    /// Écrit une phrase courte sans donnée de fenêtre.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(reason) => write!(formatter, "Cannot connect to the X11 display: {reason}."),
            Self::Request(reason) => write!(formatter, "X11 request failed: {reason}."),
            Self::MissingExtension(name) => write!(formatter, "The X11 extension {name} is missing."),
            Self::NoForegroundWindow => formatter.write_str("No window is in the foreground."),
            Self::UnreadableProperty(name) => write!(formatter, "The window property {name} is unreadable."),
            Self::InvalidWindow => formatter.write_str("The window identifier is not valid."),
            Self::NoFreeKeycode => formatter.write_str("No free keycode is available to type a character."),
            Self::KeyboardGrabbed => {
                formatter.write_str("Another client holds the keyboard (screen locked?): nothing is typed.")
            }
        }
    }
}

impl std::error::Error for X11Error {}

/// Échec d'une frappe : refus du contrôle de cible, ou erreur X11.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError<E> {
    /// Le contrôle de cible a refusé ; les caractères tapés avant sont comptés dans `typed`.
    Refused {
        /// Raison rendue par le contrôle.
        reason: E,
        /// Nombre de caractères déjà envoyés.
        typed: usize,
    },
    /// Une opération X11 a échoué.
    X11(X11Error),
}

impl<E> From<X11Error> for TypeError<E> {
    /// Enveloppe une erreur X11 dans une erreur de frappe.
    fn from(error: X11Error) -> Self {
        Self::X11(error)
    }
}

/// Convertit une erreur x11rb en `X11Error::Request`.
macro_rules! request_error {
    ($($source:ty),+) => {$(
        impl From<$source> for X11Error {
            /// Garde le texte de l'erreur x11rb, qui ne contient aucune donnée de fenêtre.
            fn from(error: $source) -> Self {
                Self::Request(error.to_string())
            }
        }
    )+};
}

request_error!(
    x11rb::errors::ConnectionError,
    x11rb::errors::ReplyError,
    x11rb::errors::ReplyOrIdError
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_short_sentences() {
        assert!(
            X11Error::Connect("no DISPLAY".to_owned())
                .to_string()
                .contains("no DISPLAY")
        );
        assert!(X11Error::MissingExtension("XTEST").to_string().contains("XTEST"));
        assert!(X11Error::NoForegroundWindow.to_string().contains("foreground"));
        assert!(
            X11Error::UnreadableProperty("_NET_WM_PID")
                .to_string()
                .contains("_NET_WM_PID")
        );
        assert!(X11Error::NoFreeKeycode.to_string().contains("keycode"));
        assert!(X11Error::InvalidWindow.to_string().contains("identifier"));
        assert!(X11Error::Request("x".to_owned()).to_string().contains("failed"));
    }
}
