# Remplacer dist par un workflow de release écrit à la main

Date : 2026-12-08 · Statut : approuvé

## Intention

Les releases de ccmiru sont produites par [dist](https://github.com/axodotdev/cargo-dist) depuis la 0.1.6. Son `release.yml` (311 lignes, généré) passe par `dist plan` / `dist build` / `dist host`, un manifeste JSON, des caches et des matrices calculées : on ne peut ni le lire d'un trait ni le corriger sans dist. Le mainteneur veut **un workflow simple, écrit à la main, qu'il maîtrise** : chaque étape se comprend en lisant le fichier.

Ce projet en prépare un second : afficher la disponibilité d'une nouvelle version et ajouter `ccmiru update` (voir « Exigences pour le projet 2 »). Ce second projet relancera le script d'installation de ce projet-ci.

## Objectifs

- Un seul fichier `.github/workflows/release.yml`, écrit à la main, d'environ 80 à 100 lignes, lisible de haut en bas.
- Les utilisateurs ne perdent rien de ce qu'ils voient aujourd'hui :
  - binaires pour les 5 plateformes actuelles ;
  - archives et sommes de contrôle attachées à la release ;
  - installation en une ligne, **aux mêmes URL** :
    - `https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.sh`
    - `https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.ps1`
  - notes de release tirées du CHANGELOG ;
  - publication sur crates.io.
- Les deux scripts d'installation deviennent des fichiers du dépôt, courts et lisibles.

## Non-objectifs

- Pas de modification automatique du `PATH` (décision du mainteneur). Le script affiche seulement quoi ajouter.
- Pas de reçu d'installation, pas de programme de mise à jour séparé (fonctions de dist abandonnées).
- Pas de pré-versions : seuls les tags `x.y.z` déclenchent une release.
- Pas de choix de version dans les scripts : ils installent toujours la dernière release.
- Pas de nouvelles plateformes (Windows ARM, musl…).

## Anti-objectifs (échec même si « ça marche »)

- Un workflow qui ne se comprend qu'avec la doc d'un outil tiers : pas d'action « boîte noire » qui fait la compilation ou l'empaquetage.
- Casser la commande d'installation des utilisateurs actuels ou du README.
- Des binaires Linux qui ne tournent plus sur les distributions où la 0.1.6 tournait (voir glibc ci-dessous).
- Publier sur crates.io une version dont la release GitHub a échoué (une version crates.io ne se supprime pas).

## Contraintes

- **glibc** : dist compilait sous `ubuntu-22.04`. Compiler sous `ubuntu-latest` (24.04) relèverait la glibc minimale (2.35 → 2.39). On reste donc sur `ubuntu-22.04` et `ubuntu-22.04-arm`.
- Les tags n'ont pas de « v » : `0.1.6`.
- Le tag doit correspondre à `version` dans `Cargo.toml`, sinon le workflow s'arrête avant de compiler.
- Le profil `release` de `Cargo.toml` (`lto = "thin"`, `strip = true`) devient le profil des binaires publiés.
- Le secret `CARGO_REGISTRY_TOKEN` existe déjà dans le dépôt.
- Sous Windows, un `ccmiru.exe` en cours d'exécution ne peut pas être écrasé, mais il peut être renommé.

## Approches envisagées

1. **Un runner natif par plateforme, `cargo build` simple. Retenue.** Une matrice de 4 machines (`ubuntu-22.04`, `ubuntu-22.04-arm`, `macos-latest` qui compile les deux cibles macOS, `windows-latest`). Il n'y a que des commandes cargo et shell, et ce qui compile en local compile en CI. Coût : 4 machines par release, le macOS est le plus lent, ce qui est acceptable pour des releases rares.
2. **Compilation croisée depuis une seule machine Linux** (`cargo-zigbuild` ou `cross`). Plus rapide, mais il faut un outil de plus, le SDK macOS est délicat et Windows passe par une autre chaîne de compilation. Écartée : on retrouve une complexité cachée.
3. **Action tierce** (`taiki-e/upload-rust-binary-action`). Moins de lignes, mais le comportement est caché dans l'action. Écartée : c'est une boîte noire, simplement plus petite.

Le mainteneur a choisi l'approche 1.

## Conception

### Fichiers

| Fichier | Action |
| --- | --- |
| `.github/workflows/release.yml` | réécrit à la main |
| `.github/workflows/publish-crate.yml` | supprimé (job intégré à `release.yml`) |
| `dist-workspace.toml` | supprimé |
| `Cargo.toml` | section `[profile.dist]` et commentaire associé supprimés |
| `install/ccmiru-installer.sh` | nouveau (Linux, macOS) |
| `install/ccmiru-installer.ps1` | nouveau (Windows) |
| `README.md` | installation et procédure de release mises à jour |
| `CHANGELOG.md` | entrée `[Unreleased]` → `Changed` |

`ci.yml` ne change pas.

### Workflow `release.yml`

Déclenchement : `push` d'un tag correspondant à `[0-9]+.[0-9]+.[0-9]+`. Permissions : `contents: write`.

**Job `build`** (matrice) :

| Machine | Cibles |
| --- | --- |
| `ubuntu-22.04` | `x86_64-unknown-linux-gnu` |
| `ubuntu-22.04-arm` | `aarch64-unknown-linux-gnu` |
| `macos-latest` | `aarch64-apple-darwin`, `x86_64-apple-darwin` |
| `windows-latest` | `x86_64-pc-windows-msvc` |

Étapes : checkout ; vérification tag = version de `Cargo.toml` ; `dtolnay/rust-toolchain@stable` avec les cibles ; `cargo build --release --locked --target <cible>` ; empaquetage ; envoi en artefact de workflow.

Empaquetage, pour chaque cible :
- `ccmiru-<cible>.tar.gz` (Unix) ou `ccmiru-<cible>.zip` (Windows), avec à la racine le binaire, `README.md`, `LICENSE` et `CHANGELOG.md` ;
- `ccmiru-<cible>.tar.gz.sha256` (ou `.zip.sha256`), au format de `sha256sum` : `<hash>  <nom de l'archive>`.

On passe de `.tar.xz` à `.tar.gz`, car `xz` n'est pas installé partout et ce sont maintenant nos scripts qui décompressent. Les noms restent ceux de dist, à l'extension près.

**Job `release`** (après `build`, `ubuntu-latest`) :
1. Récupère tous les artefacts.
2. Extrait du CHANGELOG la section `## [x.y.z]` jusqu'au `## [` suivant (avec `awk`) et l'écrit dans un fichier de notes. Si elle est vide, le job échoue.
3. `gh release create <tag> --verify-tag --title <tag> --notes-file <notes>` avec les archives, les `.sha256` et les deux scripts `install/ccmiru-installer.{sh,ps1}`. La release est créée en brouillon, les fichiers sont envoyés, puis elle est publiée : `releases/latest` ne pointe jamais vers une release incomplète.

Fichiers de la 0.1.6 qui ne sont plus produits : `dist-manifest.json`, `sha256.sum`, `source.tar.gz` et `source.tar.gz.sha256`. Ils n'ont aucun téléchargement, et GitHub fournit déjà l'archive des sources de chaque tag.

**Job `publish-crate`** (après `release`) : `cargo publish --locked` avec `CARGO_REGISTRY_TOKEN`. Comme il dépend de `release`, un échec de la release empêche la publication.

### Script `ccmiru-installer.sh` (POSIX `sh`)

1. Détecte la cible avec `uname -s` / `uname -m` : Linux `x86_64` ; Linux `aarch64` ou `arm64` ; Darwin `x86_64` ; Darwin `arm64`. Toute autre combinaison s'arrête avec un message clair.
2. Dossier d'installation : `CCMIRU_INSTALL_DIR` s'il est défini, sinon `$XDG_BIN_HOME`, sinon `$XDG_DATA_HOME/../bin`, sinon `~/.local/bin`. C'est le même ordre que dist (`install-path` de `dist-workspace.toml`), donc une mise à jour remplace le binaire existant au lieu d'en créer un second. Le dossier est créé s'il manque.
3. Télécharge l'archive et son `.sha256` depuis `https://github.com/haruka-7/ccmiru/releases/latest/download/` avec `curl --proto =https --tlsv1.2 -fsSL`, dans un dossier temporaire supprimé en sortie (`trap`).
4. Vérifie la somme de contrôle avec `sha256sum` ou, à défaut, `shasum -a 256`. En cas d'écart, le script s'arrête sans rien installer.
5. Décompresse, copie le binaire dans le dossier d'installation sous un nom temporaire, puis le renomme avec `mv`. Le remplacement est atomique et fonctionne même si ccmiru tourne.
6. Affiche le chemin installé et la version (`ccmiru --version`). Si le dossier n'est pas dans le `PATH`, il affiche la ligne à ajouter au profil shell.

Code de sortie différent de 0 à la moindre erreur (`set -eu`).

### Script `ccmiru-installer.ps1`

Mêmes étapes, adaptées à Windows :
- cible unique `x86_64-pc-windows-msvc` (Windows ARM l'exécute en émulation) ;
- dossier : `CCMIRU_INSTALL_DIR`, sinon `%USERPROFILE%\.local\bin` (emplacement utilisé par dist) ;
- téléchargement avec `Invoke-WebRequest`, vérification avec `Get-FileHash -Algorithm SHA256`, décompression avec `Expand-Archive` ;
- si `ccmiru.exe` existe déjà, il est d'abord renommé en `ccmiru.exe.old` (ce qui fonctionne même s'il tourne), puis le nouveau est copié. En cas d'échec, l'ancien est remis en place. Si un `ccmiru.exe.old` existe déjà, le script le supprime d'abord ; s'il ne peut pas (une autre instance tourne encore depuis ce fichier), il s'arrête avec un message demandant de fermer les ccmiru ouverts. Le nom `ccmiru.exe.old` est fixe : le projet 2 s'appuie dessus ;
- message `PATH` si le dossier n'y figure pas ;
- erreur bloquante à la moindre étape (`$ErrorActionPreference = 'Stop'`), code de sortie différent de 0.

## Exigences pour le projet 2 (`ccmiru update`)

Ce qui a déjà été décidé pour le projet 2, et que ce projet doit rendre possible :
- les scripts acceptent `CCMIRU_INSTALL_DIR`, pour que `ccmiru update` remplace le binaire là où il se trouve ;
- le script Windows gère le binaire en cours d'exécution (renommage en `.old`). ccmiru supprimera le `.old` au démarrage ;
- les URL `releases/latest/download/ccmiru-installer.{sh,ps1}` sont stables ;
- les tags restent `x.y.z`, et la redirection de `releases/latest` vers `/releases/tag/x.y.z` sert à connaître la dernière version.

Le reste du projet 2 (vérification au démarrage seulement, activée par défaut, désactivable avec `--no-update-check` / `CCMIRU_NO_UPDATE_CHECK`, ligne jaune dans l'en-tête, `cargo install` quand ccmiru vient de `~/.cargo/bin`) sera écrit dans son propre document.

## Décisions prises par l'assistant (à vérifier)

- Archives `.tar.gz` au lieu de `.tar.xz`, et noms de fichiers conservés (le mainteneur confirme que rien d’autre que les scripts ne télécharge les archives).
- Scripts placés dans `install/`.
- Pas de `wget` en repli : `curl` est requis (il l'est déjà pour l'usage OAuth de ccmiru).
- Archives « plates » (fichiers à la racine), contrairement à dist qui les mettait dans un sous-dossier `ccmiru-<cible>/`.
- Abandon de `dist-manifest.json`, `sha256.sum` et `source.tar.gz` (aucun téléchargement sur la 0.1.6).
- Le script `.sh` reprend les trois emplacements de dist, `$XDG_DATA_HOME/../bin` compris.
- Nom fixe `ccmiru.exe.old`, et arrêt avec un message clair s'il est verrouillé.
- Release créée en brouillon puis publiée une fois les fichiers envoyés.
- Vérification tag = `Cargo.toml` dans le workflow.
- Courte section « Releasing » dans le README : mettre à jour la version et le CHANGELOG, commiter, puis `git tag x.y.z && git push --tags`.

## Laissé au constructeur

- Le détail des étapes shell du workflow (empaquetage, extraction `awk`), dans le respect de la lisibilité.
- La façon de tester le workflow et les scripts avant la première vraie release (par exemple un tag de test sur un fork, ou un déclenchement manuel limité au job `build`).
- La formulation des messages des scripts.
