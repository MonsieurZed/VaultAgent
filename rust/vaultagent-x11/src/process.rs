//! Nom de processus lu dans `/proc/<pid>/comm`, sans chemin ni argument.

use std::fs;

/// Extrait le nom d'un contenu de `comm`.
///
/// Paramètres : le contenu brut du fichier.
/// Retour : le nom sans fin de ligne, ou `None` s'il est vide.
#[must_use]
pub fn parse_comm(raw: &str) -> Option<String> {
    let name = raw.trim_end_matches(['\n', '\r']).trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Lit le nom du processus d'un pid.
///
/// Paramètres : le pid.
/// Retour : le nom (par exemple `chrome`), ou `None` si le processus n'existe plus ou est illisible.
#[must_use]
pub fn process_name(pid: u32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .and_then(|raw| parse_comm(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comm_loses_its_newline() {
        assert_eq!(parse_comm("chrome\n").as_deref(), Some("chrome"));
        assert_eq!(parse_comm("Web Content\n").as_deref(), Some("Web Content"));
    }

    #[test]
    fn empty_comm_is_refused() {
        assert_eq!(parse_comm("\n"), None);
        assert_eq!(parse_comm(""), None);
    }

    #[test]
    fn own_process_is_readable() {
        assert!(process_name(std::process::id()).is_some());
        assert!(process_name(u32::MAX).is_none());
    }
}
