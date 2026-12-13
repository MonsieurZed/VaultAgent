//! Système de fenêtres Linux : adapte `vaultagent-x11` au trait `WindowSystem`.

use vaultagent_x11::{Session, TypeError, WindowInfo};
use zeroize::Zeroizing;

use crate::error::ClientError;
use crate::target_check::WindowSnapshot;
use crate::window_system::{TargetCheck, WindowSystem};

/// Fenêtres de la session X11 de l'environnement (`DISPLAY`).
pub struct LinuxSystem;

/// Convertit l'identité X11 en instantané indépendant du système.
///
/// Paramètres : l'identité lue par `vaultagent-x11`.
/// Retour : l'instantané.
fn snapshot(info: WindowInfo) -> WindowSnapshot {
    WindowSnapshot {
        handle: info.handle,
        process_id: info.process_id,
        process: info.process,
        title: info.title,
    }
}

impl LinuxSystem {
    /// Vérifie qu'une session X11 est joignable avant d'annoncer le système.
    ///
    /// Retour : le système, ou une erreur claire si `DISPLAY` est absent ou la connexion échoue.
    ///
    /// # Errors
    ///
    /// `Usage` sans `DISPLAY`, `Window` si la connexion X11 échoue.
    pub fn connect() -> Result<Self, ClientError> {
        if std::env::var_os("DISPLAY").is_none_or(|value| value.is_empty()) {
            return Err(ClientError::Usage(
                "Window commands need an X11 session: DISPLAY is not set (Wayland-only sessions are not supported)."
                    .to_owned(),
            ));
        }
        Session::connect(None).map_err(|error| ClientError::Window(error.to_string()))?;
        Ok(Self)
    }
}

impl WindowSystem for LinuxSystem {
    /// Lit le premier plan ; `None` sans fenêtre active, processus illisible ou connexion perdue.
    fn foreground(&self) -> Option<WindowSnapshot> {
        vaultagent_x11::foreground().ok().map(snapshot)
    }

    /// Liste les fenêtres du gestionnaire dont le processus est lisible.
    fn visible(&self) -> Vec<WindowSnapshot> {
        vaultagent_x11::visible_windows()
            .unwrap_or_default()
            .into_iter()
            .map(snapshot)
            .collect()
    }

    /// Demande l'activation ; un refus du gestionnaire apparaît à la relecture du premier plan.
    fn bring_to_front(&self, window: &WindowSnapshot) {
        vaultagent_x11::bring_to_front(window.handle).unwrap_or_default();
    }

    /// Tape par `XTest` en appelant `check` avant chaque caractère.
    fn type_text(&self, text: &Zeroizing<String>, check: TargetCheck<'_>) -> Result<(), ClientError> {
        vaultagent_x11::type_text(text, check)
            .map(|_| ())
            .map_err(|error| match error {
                TypeError::Refused { reason, .. } => ClientError::TargetRefused(Box::new(reason)),
                TypeError::X11(failure) => ClientError::Window(failure.to_string()),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_keeps_the_identity() {
        let info = WindowInfo {
            handle: 42,
            process_id: 7,
            process: "chrome".to_owned(),
            title: "Ma Banque".to_owned(),
        };
        let shot = snapshot(info);
        assert_eq!((shot.handle, shot.process_id), (42, 7));
        assert_eq!((shot.process.as_str(), shot.title.as_str()), ("chrome", "Ma Banque"));
    }
}
