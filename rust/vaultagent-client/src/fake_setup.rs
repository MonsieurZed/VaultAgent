//! Faux système d'installation en mémoire, pour les tests : fichiers, registre, raccourcis et processus lancés.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::error::ClientError;
use crate::setup_plan::Locations;
use crate::setup_system::{Folder, LOCKED_MESSAGE, RegistryValue, SetupSystem};

/// État en mémoire du faux système.
#[derive(Debug, Default)]
pub struct FakeState {
    /// Dossiers existants.
    pub dirs: BTreeSet<PathBuf>,
    /// Chemins qui sont des liens.
    pub links: BTreeSet<PathBuf>,
    /// Fichiers existants, avec leur contenu.
    pub files: BTreeMap<PathBuf, String>,
    /// Valeurs du registre, par `(clé, nom)`.
    pub registry: BTreeMap<(String, String), RegistryValue>,
    /// Raccourcis écrits : chemin du `.lnk` et ligne `cible arguments`.
    pub shortcuts: BTreeMap<PathBuf, String>,
    /// Lancements détachés : programme et arguments.
    pub spawned: Vec<(PathBuf, Vec<String>)>,
    /// Nombre d'essais de suppression de dossier encore refusés comme verrouillés.
    pub locked_removals: u32,
    /// Vrai si la copie vers le dossier installé est refusée comme verrouillée.
    pub copy_locked: bool,
    /// Attentes demandées, en millisecondes.
    pub pauses: Vec<u64>,
}

/// Faux système : l'exécutable courant, les dossiers du système et l'état.
pub struct FakeSetup {
    /// Exécutable courant simulé.
    pub exe: PathBuf,
    /// Dossiers du système simulés.
    pub locations: Locations,
    /// État modifiable.
    pub state: RefCell<FakeState>,
}

impl FakeSetup {
    /// Crée un système où l'exécutable courant est hors du dossier d'installation.
    ///
    /// Retour : le faux, avec un disque et un registre vides.
    #[must_use]
    pub fn new() -> Self {
        let state = FakeState {
            files: BTreeMap::from([
                (PathBuf::from("src/vaultagent.exe"), "binary".to_owned()),
                (PathBuf::from("src/vaultagent-tray.exe"), "tray-binary".to_owned()),
            ]),
            ..FakeState::default()
        };
        Self {
            exe: PathBuf::from("src/vaultagent.exe"),
            locations: Locations {
                local_app_data: PathBuf::from("local"),
                start_menu: PathBuf::from("menu"),
                desktop: PathBuf::from("desk"),
            },
            state: RefCell::new(state),
        }
    }

    /// Lit une valeur texte du registre simulé.
    ///
    /// Paramètres : la sous-clé et le nom.
    /// Retour : le texte, `None` si absent ou non textuel.
    #[must_use]
    pub fn text(&self, key: &str, name: &str) -> Option<String> {
        match self.state.borrow().registry.get(&(key.to_owned(), name.to_owned())) {
            Some(RegistryValue::Text(text)) => Some(text.clone()),
            _ => None,
        }
    }

    /// Pose une valeur texte dans le registre simulé.
    ///
    /// Paramètres : la sous-clé, le nom et le texte.
    pub fn put_text(&self, key: &str, name: &str, value: &str) {
        let entry = RegistryValue::Text(value.to_owned());
        self.state
            .borrow_mut()
            .registry
            .insert((key.to_owned(), name.to_owned()), entry);
    }
}

impl Default for FakeSetup {
    /// Équivaut à `FakeSetup::new`.
    fn default() -> Self {
        Self::new()
    }
}

impl SetupSystem for FakeSetup {
    /// Rend l'exécutable simulé.
    fn current_exe(&self) -> Result<PathBuf, ClientError> {
        Ok(self.exe.clone())
    }

    /// Rend le dossier simulé demandé.
    fn folder(&self, folder: Folder) -> Result<PathBuf, ClientError> {
        Ok(match folder {
            Folder::LocalAppData => self.locations.local_app_data.clone(),
            Folder::StartMenu => self.locations.start_menu.clone(),
            Folder::Desktop => self.locations.desktop.clone(),
        })
    }

    /// Rend un dossier temporaire simulé.
    fn temp_dir(&self) -> PathBuf {
        PathBuf::from("temp")
    }

    /// Un chemin est un lien s'il a été déclaré tel.
    fn is_link(&self, path: &Path) -> bool {
        self.state.borrow().links.contains(path)
    }

    /// Un fichier existe s'il a été posé ou copié.
    fn file_exists(&self, path: &Path) -> bool {
        self.state.borrow().files.contains_key(path)
    }

    /// Un dossier existe s'il a été créé.
    fn dir_exists(&self, path: &Path) -> bool {
        self.state.borrow().dirs.contains(path)
    }

    /// Crée le dossier simulé.
    fn create_dir_all(&self, path: &Path) -> Result<(), ClientError> {
        self.state.borrow_mut().dirs.insert(path.to_path_buf());
        Ok(())
    }

    /// Copie le contenu simulé ; refuse si la copie est déclarée verrouillée.
    fn copy_file(&self, from: &Path, to: &Path) -> Result<(), ClientError> {
        let mut state = self.state.borrow_mut();
        if state.copy_locked {
            return Err(ClientError::Setup(LOCKED_MESSAGE.to_owned()));
        }
        let content = state.files.get(from).cloned().unwrap_or_default();
        state.files.insert(to.to_path_buf(), content);
        Ok(())
    }

    /// Supprime le dossier simulé et ses fichiers ; refuse tant que des essais verrouillés restent.
    fn remove_dir_all(&self, path: &Path) -> Result<(), ClientError> {
        let mut state = self.state.borrow_mut();
        if state.locked_removals > 0 {
            state.locked_removals -= 1;
            return Err(ClientError::Setup(LOCKED_MESSAGE.to_owned()));
        }
        state.dirs.retain(|dir| !dir.starts_with(path));
        state.files.retain(|file, _| !file.starts_with(path));
        Ok(())
    }

    /// Supprime le fichier simulé.
    fn remove_file(&self, path: &Path) -> Result<(), ClientError> {
        let mut state = self.state.borrow_mut();
        state.files.remove(path);
        state.shortcuts.remove(path);
        Ok(())
    }

    /// Lit une valeur texte simulée.
    fn registry_get(&self, key: &str, name: &str) -> Result<Option<String>, ClientError> {
        Ok(self.text(key, name))
    }

    /// Écrit une valeur simulée.
    fn registry_set(&self, key: &str, name: &str, value: &RegistryValue) -> Result<(), ClientError> {
        self.state
            .borrow_mut()
            .registry
            .insert((key.to_owned(), name.to_owned()), value.clone());
        Ok(())
    }

    /// Supprime une valeur simulée.
    fn registry_delete_value(&self, key: &str, name: &str) -> Result<(), ClientError> {
        self.state
            .borrow_mut()
            .registry
            .remove(&(key.to_owned(), name.to_owned()));
        Ok(())
    }

    /// Supprime une clé simulée et ses valeurs.
    fn registry_delete_key(&self, key: &str) -> Result<(), ClientError> {
        self.state.borrow_mut().registry.retain(|(stored, _), _| stored != key);
        Ok(())
    }

    /// Enregistre le raccourci simulé.
    fn write_shortcut(
        &self,
        link: &Path,
        target: &Path,
        arguments: &str,
        _directory: &Path,
    ) -> Result<(), ClientError> {
        let text = if arguments.is_empty() {
            target.display().to_string()
        } else {
            format!("{} {arguments}", target.display())
        };
        self.state.borrow_mut().shortcuts.insert(link.to_path_buf(), text);
        Ok(())
    }

    /// Note le lancement détaché ; le contenu de la copie temporaire est simulé.
    fn spawn_detached(&self, program: &Path, arguments: &[String]) -> Result<(), ClientError> {
        let mut state = self.state.borrow_mut();
        state.files.insert(program.to_path_buf(), "copy".to_owned());
        state.spawned.push((program.to_path_buf(), arguments.to_vec()));
        Ok(())
    }

    /// Note l'attente demandée sans attendre.
    fn pause(&self, milliseconds: u64) {
        self.state.borrow_mut().pauses.push(milliseconds);
    }
}
