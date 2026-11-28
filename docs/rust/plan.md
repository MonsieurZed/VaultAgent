# VaultAgent en Rust — conception et tâches

Décision de Zed du 2026-11-15 : réécrire en Rust le **serveur Linux**, les **clients Node** et le **client
Windows**, avec une **interface en ligne de commande** pour les agents. Décision du 2026-11-16 : **que du
Rust**. Le moteur Bitwarden (`fork/agent.ts`) est remplacé par un moteur Rust natif sur les crates du SDK
officiel (`docs/decisions/2026-11-16-moteur-rust.md`) ; le serveur ne lance plus Node.

## Principes

- **Pas de big bang.** Le serveur et les clients Rust parlent le **même protocole HTTP** que ceux d'aujourd'hui.
  Chaque brique Rust se teste contre l'autre implémentation, puis remplace l'ancienne.
- **Les tests Node sont le cahier de cas.** Chaque test de `linux/test/*.test.mjs` a son équivalent Rust, écrit
  à partir de son intention, pas traduit ligne à ligne. Le protocole figé en tâche 0.3 sert de contrat commun.
- **Aucun secret en sortie** : la CLI renvoie des métadonnées et des reçus ; les valeurs entrent par l'entrée
  standard (jamais en argument) et sortent seulement vers le champ cible.
- Règles de Zed : skill `conduite-code`, `docs/rust-pratiques.md` (Reseau), code en anglais, docblocks en
  français, fichiers de moins de 300 lignes, `Cargo.lock` commité, dépendances justifiées.

## Architecture visée

Espace de travail cargo `rust/` dans ce dépôt (`rust-toolchain.toml`, édition 2024).

| Crate | Rôle | Plateformes |
|---|---|---|
| `vaultagent-core` | Logique pure : formes et patchs d'écriture, registre d'idempotence (trait de stockage), cycle de vie des fiches, demandes d'association, demandes de déverrouillage, signatures RSA-PSS, empreintes. Ni fichier, ni réseau, ni horloge. | toutes |
| `vaultagent-engine` | Moteur Bitwarden natif (crates `sdk-internal`, GPL-3.0) : trait `Engine` typé, runtime tokio interne derrière une façade bloquante, faux moteur pour les tests. | toutes |
| `vaultagent-server` | Bibliothèque + binaire : magasin chiffré, session, routes `/api/agent/*`, `/api/admin/*`, `/api/pair`, fichiers du front. | Linux |
| `vaultagent-client` | Bibliothèque + binaire `vaultagent` : association, lecture, écriture, déverrouillage, remplissage. Sorties JSON versionnées, codes de sortie stables. | toutes |
| `vaultagent-win32` | **Seule crate où `unsafe` est autorisé** : identité et premier plan des fenêtres, `SendInput`, DPAPI, clés NCrypt, WebAuthn Hello, icône de barre et carte d'approbation. Chaque bloc `unsafe` est justifié. | Windows |

Le front web du serveur (`linux/web/`) est remplacé par du HTML rendu par `vaultagent-server` (formulaires
classiques), sans aucun JS : le front n'appelle pas WebAuthn, Hello passe par le client Windows.

### Interface en ligne de commande (`vaultagent`)

Remplace `vault.mjs`, `agent-tools.mjs` et le client WinForms en mode console. Sous-commandes, toutes avec
`--vault <id>` et `--json` (par défaut pour un non-terminal) :

`pair-request <https-serveur>` · `status` · `vaults` · `catalog [recherche]` · `preview [id]` ·
`unlock [--wait s]` · `lock` · `create` · `update` · `delete` · `restore` · `folder create|rename|delete` ·
`seal` · `type <id> <champ> <origine> --process <exe> --title <fragment>` · `focus --process --title` ·
`foreground` · `tray` (Windows) · `settings` (Windows).

Codes de sortie : 0 succès ; 1 usage ou donnée invalide ; 2 refus du serveur ; 3 cible refusée (fenêtre) ;
4 coffre verrouillé ; 5 résultat indéterminé (reçu à conserver). Les valeurs secrètes de `create` et `update`
se fournissent par `--values-stdin` (un objet JSON `{username,password,totp,notes}`), jamais en argument.

### Décisions prises

- **Unsafe Win32** : crate isolée `vaultagent-win32`. Une note `docs/decisions/` l'explique ; `conduite-check`
  doit apprendre à accepter `unsafe` dans une crate déclarée (tâche 0.2). Toutes les autres crates gardent
  `#![forbid(unsafe_code)]`.
- **Interface Windows** : un binaire Rust unique ; icône de barre et carte d'approbation minimales en Win32.
  Plus de .NET sur TowerZ à la fin.
- **Validation d'une demande, une seule étape** (Zed, 15/11/2026) : réglage du bouclier « Validation : carte »
  ou « Validation : UAC ». Mode carte : Oui/Non seulement, sans invite UAC. Mode UAC : l'invite UAC directement,
  sans carte (bulle d'information avec le nom du client demandeur ; Annuler vaut refus). Passer de UAC à carte
  exige une validation UAC, pour qu'un agent ne puisse pas abaisser la sécurité seul ; le serveur retire alors
  la clé d'élévation enrôlée sur preuve signée par cette clé. Le client .NET actuel enchaîne carte puis UAC.

## Règles d'exécution (comme le plan Trackerr)

- Une tâche = un agent Sonnet neuf, un à la fois ; Opus prépare le brief et vérifie. Les tâches ∥ n'ont pas de
  fichier commun et peuvent tourner ensemble.
- Terminé = le test de la tâche **et** toute la suite `cargo test` passent, `cargo clippy` sans avertissement,
  `conduite-check --crate rust/<crate> --outils` vert. Le rapport cite la dernière ligne de chacun.
- Aucun réseau dans les tests : faux moteur, faux serveur, horloge injectée. Le moteur Node réel n'est lancé que
  par les tests marqués `intégration`, sur un compte factice.
- Pas de commit sans l'accord de Zed. Rien n'est déployé avant la tâche 2.6.

## Tâches

### Phase 0 — Fondations

| Id | But | Lire | Livrables | Test |
|---|---|---|---|---|
| 0.1 | Notes de décision : bibliothèque HTTP (serveur sans async si possible), crypto (RSA-PSS, AES-GCM, HMAC), TLS client, exception `unsafe`. | `docs/rust-pratiques.md`, `linux/http.mjs`, `linux/store.mjs` | `docs/decisions/*.md`, `DEPENDANCES.md` | relecture |
| 0.2 | Espace de travail vide, toolchain, `conduite-check` accepte `unsafe` dans une crate déclarée. | `apps/conduite-check` (Reseau) | `rust/Cargo.toml`, `rust-toolchain.toml`, crates vides, patch conduite-check + test | `cargo test` des deux dépôts |
| 0.3 | Figer le protocole : routes, corps, erreurs, en-têtes, reçus, avec exemples JSON. | `linux/http.mjs`, `linux/writes.mjs`, `remote-client/agent-tools.mjs`, `Remote/RemoteConnection.cs` | `docs/rust/protocole.md`, `rust/contrat/*.json` (cas dorés) | rejeu des cas dorés contre le serveur Node |

### Phase 1 — `vaultagent-core` (∥ entre elles)

| Id | But | Cahier de cas |
|---|---|---|
| 1.1 | Patch d'écriture (`name`, `folderId`, `notes`, champs de connexion, `addUris`, `removeUris`) et formes de requête, y compris cycle de vie. | `writes.test`, `write-lifecycle.test`, `fork/write-patch.mjs`, `write-checks.mjs` |
| 1.2 | Registre d'idempotence et reçus (trait de stockage), plan de vérification par relecture. | `write-ledger.mjs`, `write-lifecycle.mjs`, `writes.test` |
| 1.3 | Demandes d'association, appareils, clés d'approbateur, RSA-PSS. | `pair-requests.test`, `devices.mjs`, `keys.mjs` |
| 1.4 | Demandes de déverrouillage, validation UAC, vérification Hello. | `unlock.test`, `hello.test`, `unlock-requests.mjs`, `hello.mjs` |
| 1.5 | Coffres multiples, partage, droits des collections. | `multivault.test`, `vaults.mjs`, `sharing.mjs` |

### Phase 2 — Serveur Linux

| Id | But | Test |
|---|---|---|
| 2.1 | ~~Enfant Node~~ : fait le 16/11 puis rendu caduc par la décision « que du Rust » ; son code (`node_engine.rs`, `node_factory.rs`, `connect.rs`…) est retiré en 2.1b. | — |
| 2.1a | Prototype hors dépôt (`D:\claude-tmp`) : SDK épinglé, connexion, sync, liste et lecture d'une fiche contre Vaultwarden sur un compte factice. Résultat noté dans la décision du 16/11. | exécution réelle |
| 2.1b | Trait `Engine` typé (une méthode par opération, erreurs `stage:category` conservées), faux moteur, adaptation de `vaultagent-server` ; retrait du pilote Node. | suite complète, faux moteur |
| 2.1c | Moteur SDK : prélogin et jeton avec 2FA, crypto au déverrouillage, verrouillage avec purge, dépôts en mémoire, sync, liste, recherche, lecture, TOTP, dossiers. | intégration sur compte factice |
| 2.1d | Moteur SDK : création, mise à jour avec contrôle de révision, corbeille, restauration, organisations, collections, partage, passkeys. | intégration sur compte factice |
| 2.2 | Magasin chiffré, session, verrouillage, expiration. | `service.test` |
| 2.3 | Routes agent : `status`, `vaults`, `catalog`, `write-preview`, `write`, `sharing`, `share`, `seal`, `request-unlock`, `lock` (après 2.1b, ∥ avec 2.1c et 2.1d). | cas dorés 0.3 |
| 2.4a | Routes admin JSON et association, en-tête Authentik, téléchargements ; binaire `vaultagent-server` sur `tiny_http` autour de `route()`. | `client.test`, `pair-requests.test`, 10 cas dorés restants |
| 2.4b | Front en HTML rendu par Rust, **sans JS** (le front n'appelle pas WebAuthn) : formulaires POST puis redirection, langue fr/en/es, rafraîchissement par `meta refresh`, contrôle d'origine sur chaque formulaire. Remplace `linux/web/`. | rendu et formulaires testés |
| 2.5a | Image Docker `rust/Dockerfile` (binaire Rust seul, sans Node), sonde `healthcheck` en Rust, étape de test qui lance `cargo test` sous Linux (dont le test des permissions Unix), image démarrée contre le Vaultwarden jetable. | build et suite sous Linux, essai réel |
| 2.5b | Outil de parité en Rust : mêmes requêtes sur le serveur Node et le serveur Rust (admin, association, routes agent signées), mêmes réponses aux champs variables près. | parité sur le Vaultwarden jetable |
| 2.6 | Déploiement à côté de l'ancien (tag d'image distinct), bascule, retour arrière documenté ; Caddy du stack : `request_buffers` dans `reverse_proxy` et délais `read_header` et `read_body` (limite de `tiny_http`). Accord de Zed requis. | vérification sur le coffre de test puis réel |

### Phase 3 — Client et CLI (∥ avec la phase 2 dès 0.3)

| Id | But | Test |
|---|---|---|
| 3.1 | Configuration privée, association par approbation web, client HTTPS (redirections refusées, délais). | faux serveur |
| 3.2 | Lecture : `status`, `vaults`, `catalog`, `preview`. | contrat JSON |
| 3.3 | Écriture : `create`, `update`, `delete`, `restore`, `folder`, valeurs par entrée standard. | contrat JSON, aucun secret en sortie |
| 3.4 | `unlock` avec attente bornée, `lock`. | faux serveur |
| 3.5 | `seal` et remplissage par enveloppe RSA-OAEP / AES-GCM. | aller-retour factice |
| 3.6 | Aide, codes de sortie, sorties versionnées, tests d'intégration du binaire. | `tests/` |
| 3.7 | Compilation Linux x86-64 et installation sur la VM agents. | commande réelle sur compte factice |

### Phase 4 — Windows (après 3.6)

| Id | But | Test |
|---|---|---|
| 4.1 | `vaultagent-win32` : identité de fenêtre, premier plan unique, saisie `SendInput` avec contrôle de cible. | fenêtre factice du test |
| 4.2 | Stockage DPAPI du jeton et de la clé d'approbateur. | aller-retour sur TowerZ |
| 4.3 | Clé de validation UAC (DPAPI machine, ACL), signature par processus élevé ; retrait de la clé sur preuve UAC (passage en mode carte). | enrôlement, signature et retrait réels |
| 4.4 | Windows Hello (preuve WebAuthn) quand disponible. | `hello-status` |
| 4.5 | Icône de barre, carte d'approbation, réglages, notifications ; réglage de validation carte ou UAC, une seule étape par demande. | essai à la main avec Zed |
| 4.6 | Installeur, remplacement du client .NET, retrait de .NET si plus utilisé. | installation sur TowerZ |

### Phase 5 — Bascule

| Id | But |
|---|---|
| 5.1 | Réécrire le skill `vault-agent` pour appeler `vaultagent` ; créer ses fiches de scénarios (`tests/scenarios/`, absentes aujourd'hui) puis les rejouer. |
| 5.2 | Retirer le serveur Node, `remote-client/`, le client WinForms, `vault.mjs` et le test de contrat `linux/test/contract.test.mjs` (seule exception JS, accordée par Zed le 15/11/2026 pour la tâche 0.3) ; mettre à jour README et `architecture.md`. |
| 5.3 | Publier la release, mettre à jour `stacks/maison/vaultagent` et `stacks/agents`. |

### Phase 6 — Approbateur Android (décision de Zed du 16/11/2026, après la phase 4)

But : approuver un déverrouillage depuis le téléphone quand TowerZ est éteint. Le téléphone devient un second
approbateur, au même niveau de sécurité que TowerZ.

Déroulé :
1. Un agent demande un déverrouillage.
2. Le serveur publie une notification ntfy sur un sujet privé de `ntfy.zed.cx`. Elle ne contient aucun secret et ne
   déclenche aucune action par elle-même.
3. Un appui sur la notification ouvre l'application VaultAgent, qui affiche une carte : client demandeur, coffre,
   échéance.
4. « Accepter » demande l'empreinte ou le visage. Cette preuve libère une clé non exportable du Keystore Android
   (StrongBox si disponible), qui signe le même message `VaultAgent.Unlock.v2` envoyé par `decide-unlock`.
5. « Refuser » signe le refus sans biométrie.

| Id | But | Test |
|---|---|---|
| 6.1 | Note de décision : chaîne de compilation Android en Rust (NDK, `cargo-apk` ou `xbuild`, JNI pour Keystore et `BiometricPrompt`, interface native minimale), signature de l'APK, distribution par le catalogue `zed.cx`. | relecture par Zed |
| 6.2 | Serveur : approbateurs multiples par coffre (clé publique et type de preuve par appareil), preuve `keystore` (attestation de clé à l'enrôlement), notification ntfy à la création d'une demande. | cas dorés étendus, tests du serveur |
| 6.3 | Crate Android : association par approbation web (`pair-request --approver`), clé Keystore protégée par biométrie, signature. | appareil réel |
| 6.4 | Interface : liste et carte des demandes, Accepter (biométrie) ou Refuser, réception ntfy (UnifiedPush ou abonnement ntfy). | essai à la main avec Zed |
| 6.5 | Construction et publication de l'APK signé, mise à jour du catalogue Android et de la documentation. | installation sur le téléphone |

### Phase 7 — Refonte de l'interface web (demande de Zed du 17/11/2026)

Constat de Zed : l'interface `vaultagent.lan.zed.cx` est difficile à comprendre. Il veut tout revoir : plus d'erreur
en JSON brut, des libellés clairs, une seule page centrée sur ce qui sert souvent, et aucun défilement, tout
doit tenir à l'écran. Le front reste sans JavaScript, sous la même politique de sécurité du contenu.

| Id | But | Test |
|---|---|---|
| 7.1 | Note de conception ([interface-web.md](interface-web.md), rédigée le 17/11/2026) : inventaire des écrans et actions, vocabulaire, organisation des onglets, maquette qui tient sans défilement sur l'écran de TowerZ, pages d'erreur lisibles. | relecture par Zed |
| 7.2 | Erreurs : toute réponse d'erreur à une requête du navigateur devient une page ou un message lisible, les routes JSON gardent leur contrat. | cas dorés, tests du front |
| 7.3 | Page unique, pages secondaires et libellés selon 7.1, en français et dans les autres langues du front. | tests du front, essai par Zed |
| 7.4 | Mise en page sans défilement : listes longues paginées ou repliées. | essai par Zed sur TowerZ |

## Suivi

| Phase | État | Tests |
|---|---|---|
| 0 | Terminée le 15/11/2026 (`9622396`) | 49 cas dorés rejoués contre Node |
| 1 | Terminée le 15/11/2026 : `vaultagent-core` complet (1.1 à 1.5) (`e3bf8d1`) | 203 tests Rust, 102 tests Node |
| 2 | En cours : 2.1 (`vaultagent-engine`) et 2.2 (`vaultagent-server` : magasin, session, coffres) faites et vérifiées le 16/11/2026, non commitées (commit prévu en fin de phase). 16/11 : décision « que du Rust », phase 2 redécoupée (2.1a à 2.1d) ; 2.1a faite (prototype GO), 2.1b faite (trait `Engine` typé, faux moteur, pilote Node retiré) ; 2.1c et 2.1d faites ; 2.3 faite le 16/11/2026 (routes agent, cœur HTTP pur `route()`, 39 cas dorés rejoués) ; 2.4a faite le 16/11/2026 (routes administrateur, association, téléchargements, front Node servi tel quel, binaire sur `tiny_http`, 49 cas dorés rejoués) ; 2.4a faite ; 2.4b faite le 16/11/2026 (front HTML sans JavaScript rendu par Rust, formulaires POST /admin/*, 49 cas dorés rejoués dont front-index mis à jour) ; 2.5a faite ; 2.5b faite ; 2.6 faite le 16/11/2026 (image `vaultagent-rust:2cf7562` en service sur Maison, Caddy du stack durci, `/data` Node repris sans migration, déverrouillage et catalogue réels vérifiés ; reçu dans Reseau `progress/20261116-1520_vaultagent-serveur-rust_termine.md`). Phase 2 terminée ; suivant : phase 3 | 440 tests Rust |
| 3 | Terminée le 16/11/2026 : 3.1 à 3.6 (client `vaultagent` : configuration privée au format Node, HTTPS `ureq` sans redirection, `pair-request`, lectures, écritures avec `--values-stdin`, `unlock`/`lock`, `seal` sans valeur en clair et `fill_with` en bibliothèque, aide et codes de sortie 0 à 5) ; 3.7 faite (binaire Linux x86-64 construit dans `rust:1.100.0-bookworm`, installé sur la VM Agents dans `~/.local/opt/vaultagent-rust/`, à côté du client Node ; `status`, `vaults` et `catalog` réels sur l'association existante). Suivant : phase 4 | 542 tests Rust |
| 4 | En cours : 4.1 faite le 16/11/2026 (`vaultagent-win32` : fenêtre au premier plan, énumération, mise au premier plan, `SendInput` Unicode contrôlé caractère par caractère ; client : `TargetRequirement`, rapports, commandes `foreground`, `focus`, `type` avec code 3 et rapport sur stdout ; 4 tests Win32 réels lancés avec `--ignored`). 4.2 faite le 16/11/2026 (DPAPI : `protect` et `unprotect` de `vaultagent-win32` ; client : `remote-client.json` et `approval-key.dpapi` relus à l'identique du .NET, `pair-request --approver`, signature d'approbateur). 4.3 faite (essai UAC réel à faire avec Zed). 4.4 faite (essai Hello réel à faire avec Zed). 4.5a faite (route serveur, non déployée). 4.5b faite (essai à la main avec Zed à faire). 4.6a faite (installeur `vaultagent install`/`uninstall`, côte à côte avec le .NET). Essais réels sur TowerZ le 27/11/2026 : installation sans option, idempotence et refus de `--startup` vérifiés ; application de barre lancée par Zed, client .NET arrêté ; trois demandes de déverrouillage venues de la VM Agents approuvées sans aucune invite (acceptation automatique active), donc sans preuve que la barre Rust y a pris part ; défaut relevé : le raccourci ouvrait une console. Restent à essayer : invite UAC et son annulation (acceptation automatique à couper par Zed), mode carte, association, `--replace-dotnet` et désinstallation | 696 tests Rust, 16 ignorés (dont 4 Win32 réels et 2 invites UAC) |
| 7 | Code fait le 17/11/2026 : 7.1 (note `interface-web.md`, page unique validée par Zed), 7.2 (erreurs lisibles), 7.3 (page unique, pages secondaires, vocabulaire), 7.4 (sans défilement, pagination, confirmation du retrait, heure de Paris). Hors phase : `6b36943` (référent `same-origin`, révocation de nouveau possible). Essai par Zed sur TowerZ à faire | 765 tests Rust, 22 ignorés |

## Risques

- **SDK contre Vaultwarden** : non documenté et interface amont instable ; la tâche 2.1a tranche avant tout
  investissement, et chaque montée du commit épinglé rejoue l'intégration.
- **Délais HTTP** : `tiny_http` 0.12 n'expose pas le `TcpStream`, donc ni délai d'en-têtes ni délai de requête ;
  un client qui cale en plein corps bloque un fil de travail. Le proxy Caddy en amont borne les délais : à
  vérifier en 2.5 (réglages `timeouts` de Caddy), sinon revoir la bibliothèque HTTP par une décision.
- **Parité fine** : les 3 tests serveur déjà en échec (`client.test`, `hello.test`) sont corrigés en Node avant de
  servir de référence.
- **Windows Hello** est indisponible sur TowerZ : la tâche 4.4 peut se limiter à la vérification serveur.
- **Carte d'approbation en Win32** : le plus gros morceau d'interface ; si le coût dépasse l'estimation, on
  garde la validation par le web en secours, sans bloquer le reste.
- **Saisie sans intervention** (focus clavier, injection directe) reste un sujet à part : la CLI expose `focus` et
  `type`, l'injection par Chrome dédié aux agents est une tâche ultérieure, hors de ce plan.
