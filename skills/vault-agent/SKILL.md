---
name: vault-agent
description: Remplir et gérer des identifiants, TOTP et fiches partagées avec VaultAgent sans renvoyer les secrets au modèle. Utiliser avec plusieurs coffres/comptes via le client Windows/Linux associé au serveur VaultAgent.
license: MIT
---

# VaultAgent

Avec le serveur **3.0.0-preview.4 ou ultérieur**, commencer par `vaults()` et choisir le coffre
autorisé correspondant à la demande. Lire [references/multi-vault.md](references/multi-vault.md)
pour la sélection explicite et les fiches communes Admin/Agent. Ne jamais substituer un coffre
plus privilégié à celui demandé pour contourner un refus.

Avec le **client associé au serveur 3**, si le coffre est verrouillé, utiliser la demande
de déverrouillage décrite dans [references/unlock.md](references/unlock.md). Elle notifie
Zed et attend sa validation Oui/Non, ou utilise l'autorisation automatique déjà choisie par Zed.
L'agent ne clique jamais sur l'approbation et ne modifie pas cette politique.

Pour **enregistrer ou gérer des fiches**, utiliser le client associé au serveur Linux
**3.0.0-preview.2 ou ultérieur** : lire [references/write.md](references/write.md).
Cette méthode sait créer des connexions, notes sécurisées et dossiers, lire les adresses d'une fiche,
modifier les champs autorisés avec une révision attendue (adresses ajoutées ou retirées comprises), mettre
une fiche en corbeille ou la restaurer, renommer ou supprimer un dossier. Pas de suppression définitive.

Le **remplissage sous Windows** (et, depuis le client Rust, sous Linux X11, voir plus bas) passe par le client VaultAgent installé dans
`%LOCALAPPDATA%\Programs\VaultAgentClient` (le service autonome 2.x n'est plus utilisé).
Les champs disponibles sont `username`, `password` et `totp`. Le catalogue fournit les UUID,
titres et origines des fiches ; les valeurs sont remplies par un helper sans être renvoyées au modèle.

## Préparer la cible et l'accès

- Vérifier le site ou l'application demandés par l'utilisateur et le champ visé. Pour un site,
  comparer l'origine avec `origins` dans le catalogue. Une fiche trouvée par son nom ne suffit pas.
  Si plusieurs comptes conviennent ou si la cible diffère, demander le choix avant de remplir.
- Les commandes doivent s'exécuter sur le PC (Windows, ou Linux X11 avec le client Rust) où le client est installé et associé, avec le même
  compte et la même session Windows interactive. Un conteneur ou une session distante n'y accède
  pas automatiquement. Ne pas exposer le broker sur le réseau pour contourner cette limite.
- Le script local [scripts/vault.mjs](scripts/vault.mjs) accepte seulement les commandes ci-dessous.
  Résoudre son chemin depuis ce dossier de skill. Le lancer avec un Node 22 ou plus (celui du système ou de l'outil) :

```powershell
$node = 'node'
& $node '<chemin-du-skill>\scripts\vault.mjs' status
& $node '<chemin-du-skill>\scripts\vault.mjs' unlock 60
& $node '<chemin-du-skill>\scripts\vault.mjs' catalog 'nom du site'
```

`status` ne montre pas l'email du compte et ne prolonge pas la session. Si le client n'est pas associé,
laisser l'utilisateur l'associer depuis sa fenêtre ; ne pas lui demander de mot de passe dans le chat.
`unlock` envoie la demande et attend l'accord de l'utilisateur (carte Oui/Non du bouclier, avec
validation UAC ou Windows Hello si activée) ; l'agent ne l'approuve jamais lui-même. Après `denied`,
`failed` ou `expired`, arrêter et informer l'utilisateur. Déverrouiller **avant** de donner le focus au champ. Ne pas sonder périodiquement le coffre pour
empêcher son expiration. Ne pas modifier le timeout ou le mode de protection pour terminer une connexion.

## Choisir le mode de remplissage

**Navigateur avec locator dans un runtime JavaScript local :** lire
[references/browser.md](references/browser.md). Utiliser `fillBrowser` avec le locator exact, l'UUID
choisi et le champ. Cela convient notamment au navigateur intégré lorsque ses outils exposent ce runtime.

**Application Windows ou navigateur piloté par le bureau :** après déverrouillage, donner le focus
au champ puis lancer sans ouvrir une nouvelle fenêtre console :

```powershell
& $node '<chemin-du-skill>\scripts\vault.mjs' foreground
& $node '<chemin-du-skill>\scripts\vault.mjs' type UUID-DE-LA-FICHE password https://adresse-exacte-de-la-page --process chrome --title 'fragment du titre de la page'
```

Le script utilise `windowsHide`; `type` utilise `SendInput` Unicode. L'**origine HTTPS** doit être exactement
une adresse de la fiche (`origins` du catalogue), sinon le serveur refuse de remettre le secret.
**`--process` et `--title` sont obligatoires** : la saisie est refusée, avant toute lecture du secret, si la fenêtre active n'a pas ce
processus et ce fragment de titre, et interrompue si elle change pendant la frappe. Lire d'abord
`foreground` pour connaître le processus et le titre actuels. Un titre générique (`Chrome`,
`New Tab`, `Nouvel onglet`, nom d'un navigateur) est rejeté : si la page cible n'est pas ouverte et
visible, demander à l'utilisateur de l'ouvrir et de cliquer dans le champ, ne jamais forcer ni taper
dans un onglet vide. Le titre prouve la page, pas le champ : l'identité du champ reste à vérifier.
La commande insère du texte dans la sélection courante. Si le champ contient déjà une valeur,
la sélectionner dans l'interface avant de remplir, sans la lire. Pour TOTP, utiliser `totp` : le serveur
calcule le code à la demande, sans exposer la graine. Traiter chaque champ séparément.

Si les outils ne peuvent ni exécuter les commandes localement ni utiliser un locator local,
expliquer l'outil manquant. Ne pas passer un secret comme paramètre de texte fabriqué par le modèle.
La disponibilité dans Claude Code ou Codex dépend de leurs outils réels ; ce skill n'installe aucun MCP.

**Application ou navigateur sous Linux (session X11) :** le client Rust `vaultagent` tape par XTest dans la
fenêtre active. Il faut une session X11 avec `DISPLAY` (RDP XFCE, pas Wayland seul) et un gestionnaire de
fenêtres EWMH. Donner le focus au champ, puis :

```bash
vaultagent foreground
vaultagent type UUID-DE-LA-FICHE password https://adresse-exacte-de-la-page --process chrome --title 'fragment du titre de la page'
```

`--process` est le nom `comm` (`chrome`, 15 caractères au plus). Mêmes garanties que sous Windows : cible vérifiée
avant chaque caractère, refus code 3 si la fenêtre change, aucun presse-papiers, secret jamais affiché.

## Déposer un secret dans un fichier (Linux, client Rust)

Quand un outil local lit ses identifiants dans un fichier (clé d'API, mot de passe de service), le client
Rust `vaultagent` écrit les champs sans que la valeur passe par le modèle. La commande existe depuis le commit
`9b98afc` ; au 06/12/2026, seul le binaire de la VM Dev (`~/.local/opt/vaultagent-rust/`) l'a (`vaultagent
deposit --help` pour le vérifier ailleurs) :

```bash
vaultagent deposit UUID-DE-LA-FICHE https://origine-exacte --file ~/.secrets/outil.txt --line key=username --line secret=password
```

Chaque `--line NOM=CHAMP` (`username`, `password` ou `totp`) donne une ligne `NOM=valeur`, dans l'ordre.
Le fichier est remplacé d'un coup (dossier `0700`, fichier `0600`). Un fichier existant qui n'est pas en
`0600` ou à l'utilisateur, un lien ou une valeur vide ou multiligne : refus, rien n'est écrit. La sortie se
limite à `{"deposited":true,"file":…,"lines":N}`. Ne jamais lire ni afficher le fichier ensuite (`cat`,
`grep` d'une ligne) : vérifier seulement ses droits et son nombre de lignes (`stat`, `wc -l`). Ne plus écrire
de script qui ouvre l'enveloppe de `seal`.

## Vérifier et terminer

Le retour `{filled:true,...}` ou `{typed:true,...}` confirme l'opération de saisie, pas la connexion.
Soumettre le formulaire si la demande de l'utilisateur l'inclut, puis vérifier un résultat non sensible
comme la navigation ou un message de connexion. Éviter les captures et lectures DOM/AX après remplissage
qui révéleraient l'identifiant, un champ texte ou un secret rendu visible. Choisir le bouton de soumission
avant le remplissage si cela permet d'éviter une nouvelle inspection des champs.

Si la fenêtre change, redonner le focus et vérifier la cible avant une nouvelle saisie. En cas de
refus d'identifiants ou de code, arrêter les tentatives automatiques ; ne pas tester d'autres fiches
ou mots de passe. Un nouveau code TOTP peut être rempli si le site indique explicitement son expiration.
En cas d'annulation UAC/Hello, respecter l'annulation. Le verrouillage explicite est disponible :

```powershell
& $node '<chemin-du-skill>\scripts\vault.mjs' lock
```

Ne pas fermer de force une session partagée à la fin d'un remplissage ; conserver le délai choisi
par l'utilisateur, sauf demande de verrouillage ou fin d'une session temporaire convenue.

## Limites à respecter

- Ne pas lancer `get item`, `get password`, `get totp`, `list items`, `seal`, `worker-secret`, un export
  ou un autre profil CLI pour obtenir les valeurs. Ne pas lire les profils privés de ProgramData,
  `BW_SESSION`, les variables de déchiffrement du helper ou le presse-papiers.
- Conserver le helper installé : ne pas l'instrumenter pour afficher les données ni envoyer les
  valeurs à un outil ou service qui les ferait remonter dans la conversation.
- Cette voie évite le retour des secrets au modèle dans le flux normal. Elle ne protège pas contre
  du code arbitraire, un administrateur malveillant ou la page cible qui reçoit le secret.
- Le fournisseur Windows des passkeys du coffre et le parcours SSO interactif intégré ne sont pas
  livrés (le service autonome 2.x qui les expérimentait est retiré). Ne pas convertir une passkey en mot de passe ni présenter Hello comme un fournisseur de passkeys.
- Si le client est absent ou non associé, diagnostiquer avec `status` et `vaults`. Ne pas réinstaller,
  révoquer un client ou désactiver TLS comme simple tentative de connexion.
