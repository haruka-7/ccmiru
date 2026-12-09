# Annoncer les nouvelles versions et ajouter `ccmiru update`

Date : 2026-12-09 · Statut : approuvé

## Intention

Les utilisateurs de ccmiru ne savent pas quand une nouvelle version sort. ccmiru doit le leur dire dans le tableau de bord, et leur donner une commande qui fait la mise à jour.

Ce projet s'appuie sur le projet 1 (`2026-12-08-replace-dist-design.md`) : scripts d'installation du dépôt, URL stables, `CCMIRU_INSTALL_DIR`, tags `x.y.z`, et le renommage du binaire en `ccmiru.exe.old` par le script Windows.

## Comportement

### Notification

- **Une seule vérification**, au lancement du tableau de bord, dans un thread en arrière-plan. Pas de nouvelle vérification ensuite, même si ccmiru reste ouvert des jours.
- Appel : `curl -sSI --max-time 10 https://github.com/haruka-7/ccmiru/releases/latest` (`curl.exe` et `--ssl-no-revoke` sous Windows). ccmiru lit la version dans l'en-tête `Location: …/releases/tag/x.y.z`. Pas d'API GitHub, donc pas de limite de débit ni de jeton.
- Si cette version est plus récente que celle de ccmiru, l'en-tête affiche en jaune, à gauche de l'heure : `⬆ 0.1.8 available · ccmiru update`.
- Si GitHub ne répond pas, si `curl` est absent ou si la réponse est illisible : rien ne s'affiche, et aucune erreur n'apparaît.
- Les versions de forme différente de `x.y.z` (pré-versions) sont ignorées.
- Désactivation : `--no-update-check` ou `CCMIRU_NO_UPDATE_CHECK=1` (toute valeur non vide).
- `--dump` attend la réponse (10 s au plus) et affiche une ligne `Update: 0.1.8 available` ou `Update: up to date`, ou `Update: unknown` en cas d'échec, ou `Update: disabled`.
- `--frame` ne fait jamais l'appel (sortie déterministe pour les tests).

### `ccmiru update`

1. ccmiru interroge GitHub comme ci-dessus. En cas d'échec : message d'erreur, code 1.
2. Si la version est à jour : `ccmiru 0.1.7 is up to date`, code 0.
3. Sinon, **confirmation** : `Update ccmiru 0.1.7 to 0.1.8 with <méthode>? [y/N] `.
   - `<méthode>` est `cargo install ccmiru --locked` ou `the installer in <dossier>`.
   - Seul `y` ou `yes` (casse ignorée) lance la mise à jour. Toute autre réponse, une ligne vide ou la fin de l'entrée annulent : `Update cancelled`, code 0.
   - `ccmiru update --yes` (`-y`) saute la question, pour les scripts.
4. Méthode :
   - si le binaire est dans `$CARGO_HOME/bin` (par défaut `~/.cargo/bin`) : `cargo install ccmiru --locked` ;
   - sinon : téléchargement de `ccmiru-installer.sh` (ou `.ps1` sous Windows) depuis `releases/latest/download/` dans un dossier temporaire, puis lancement avec `sh` (ou `powershell -NoProfile -ExecutionPolicy Bypass -File`) et `CCMIRU_INSTALL_DIR` égal au dossier du binaire actuel.
5. ccmiru transmet la sortie de la commande telle quelle et renvoie son code de sortie. Pas de `sudo` : si le dossier n'est pas accessible en écriture, l'erreur du script s'affiche.

### Nettoyage sous Windows

Le script `.ps1` renomme le binaire en cours d'exécution en `ccmiru.exe.old`. Au démarrage, ccmiru supprime ce fichier s'il existe, sans erreur si la suppression échoue (une autre instance l'utilise encore).

## Code

- Nouveau module `src/update.rs` :
  - lecture de la version dans les en-têtes, comparaison `x.y.z`, choix de la méthode, nom du `.old` : des fonctions pures, testées unitairement ;
  - `UpdateCheck` : lance le thread, `poll()` à chaque tick, `wait(timeout)` pour `--dump` ;
  - `run(yes)` pour la sous-commande.
- `src/main.rs` : option `--no-update-check`, sous-commande `update`, aide, ligne de `--dump`, nettoyage du `.old`.
- `src/app.rs` : l'`App` porte l'`UpdateCheck` et le sonde dans `tick()`.
- `src/ui.rs` : seulement `draw_header` (une autre session travaille sur l'apparence du reste).
- Aucune nouvelle dépendance.

## Release 0.1.7

Ce projet sort avec le nouveau workflow, dans la 0.1.7.

- Les versions 0.1.6 et antérieures ne contiennent pas la vérification : leurs utilisateurs ne seront jamais prévenus de la 0.1.7. Les notes de version (tirées du CHANGELOG) le disent en tête, avec la commande d'installation à relancer une dernière fois à la main.
- README : une section « Updating » (notification, `ccmiru update`, désactivation, appel à GitHub au démarrage).
- CHANGELOG : entrées `Added` pour la notification et `ccmiru update`.
- Le tag et la publication restent une décision du mainteneur, hors de ce projet.

## Tests

- Unitaires : version lue depuis une redirection (et absence d'en-tête), comparaison (plus récente, égale, plus ancienne, pré-version rejetée), choix de la méthode, nom du `.old`, réponse à la confirmation.
- Manuels : `--dump` avec et sans réseau, `--no-update-check`, `ccmiru update` avec réponse `n`, puis une vraie mise à jour depuis un binaire de version abaissée, sous WSL et sous Windows.
