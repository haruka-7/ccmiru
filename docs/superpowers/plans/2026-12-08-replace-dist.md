# Remplacer dist : plan de mise en œuvre

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal :** remplacer le workflow de release généré par dist par un `release.yml` écrit à la main et deux scripts d'installation versionnés dans le dépôt.

**Architecture :** deux scripts autonomes (`install/ccmiru-installer.sh`, `install/ccmiru-installer.ps1`), chacun avec son script de test qui l'exécute sur une fausse release locale. Ensuite, un `release.yml` à trois jobs (`build` en matrice native → `release` → `publish-crate`) qui publie ces scripts avec les archives. dist est retiré dans la même tâche que la bascule.

**Tech Stack :** POSIX `sh`, Windows PowerShell 5.1, GitHub Actions, `gh`, cargo.

**Spec :** `docs/superpowers/specs/2026-12-08-replace-dist-design.md`

**Environnement :** le dépôt est dans WSL (`/home/pedro/dev/ccmiru`). Depuis Windows, on lance les commandes avec `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && …'`. Les tests PowerShell se lancent côté Windows avec `powershell -NoProfile -File \\wsl.localhost\Ubuntu\home\pedro\dev\ccmiru\install\test-installer.ps1`.

## Global Constraints

- Tags `x.y.z` sans « v », sans pré-version ; le workflow vérifie que le tag est égal à `version` dans `Cargo.toml`.
- URL de base des fichiers : `https://github.com/haruka-7/ccmiru/releases/latest/download/`.
- Noms : `ccmiru-<cible>.tar.gz` / `ccmiru-x86_64-pc-windows-msvc.zip`, plus `<archive>.sha256` au format `<hash>  <nom de l'archive>`. Archives plates : `ccmiru` (ou `ccmiru.exe`), `README.md`, `LICENSE`, `CHANGELOG.md` à la racine.
- Cibles : `x86_64-unknown-linux-gnu` (`ubuntu-22.04`), `aarch64-unknown-linux-gnu` (`ubuntu-22.04-arm`), `aarch64-apple-darwin` et `x86_64-apple-darwin` (`macos-latest`), `x86_64-pc-windows-msvc` (`windows-latest`). Pas de `ubuntu-latest` pour compiler (glibc).
- Dossier d'installation `.sh` : `CCMIRU_INSTALL_DIR`, sinon `$XDG_BIN_HOME`, sinon `$XDG_DATA_HOME/../bin`, sinon `~/.local/bin`. `.ps1` : `CCMIRU_INSTALL_DIR`, sinon `$env:USERPROFILE\.local\bin`.
- Aucune modification du `PATH` : seulement un message.
- `curl` requis (pas de repli `wget`) : `curl --proto =https --tlsv1.2 -fsSL`.
- Windows : l'ancien binaire est renommé `ccmiru.exe.old` (nom fixe). Un `.old` existant est supprimé d'abord ; s'il est verrouillé, le script s'arrête avec un message demandant de fermer les ccmiru ouverts.
- Le `.ps1` est exécuté par `irm … | iex` : **jamais `exit`** (ça fermerait la console de l'utilisateur). On utilise `throw`, ce qui donne un code de sortie 1 avec `powershell -File`.
- Variable de test non documentée, commune aux deux scripts : `CCMIRU_DOWNLOAD_URL` remplace l'URL de base (dossier local ou `file://` pour les tests).
- Commits : auteur `Haruka <haruka@memcat.eu>` (configuration déjà en place), messages en anglais, aucune mention d'IA ni de `Co-Authored-By`.

## Review Focus

1. Chemin d'installation contenant des espaces : tout doit être correctement entre guillemets. → test `installs_into_dir_with_spaces` (tâches 1 et 2).
2. Archive absente ou réseau en échec en cours de route : code de sortie différent de 0, rien n'est installé, l'ancien binaire reste en place. → test `missing_asset_keeps_old_binary` (tâches 1 et 2).
3. Mise à jour par-dessus un binaire existant (cas `ccmiru update`) : le binaire est remplacé, sans fichier temporaire oublié dans le dossier. → test `replaces_existing_binary` (tâches 1 et 2).
4. Machine non prise en charge (`uname` inconnu, par exemple FreeBSD ou armv7) : message clair et code différent de 0. → test `rejects_unsupported_platform` (tâche 1, avec un faux `uname` placé en tête du `PATH`).
5. macOS sans `sha256sum` : repli sur `shasum -a 256`. → job CI `installers` sur `macos-latest` (tâche 3), qui exécute la vraie détection Darwin.

---

### Tâche 1 : script d'installation Unix

**Files :**
- Create : `install/ccmiru-installer.sh`
- Create : `install/test-installer.sh`

**Interfaces :**
- Produces : `sh install/ccmiru-installer.sh`. Variables lues : `CCMIRU_INSTALL_DIR`, `XDG_BIN_HOME`, `XDG_DATA_HOME`, `HOME`, `CCMIRU_DOWNLOAD_URL`. Code 0 en cas de succès, différent de 0 sinon. Le binaire est installé sous `<dossier>/ccmiru`. `sh install/test-installer.sh` affiche `ok <nom>` par cas et sort avec un code différent de 0 au premier échec.

- [ ] **Étape 1 : écrire `install/test-installer.sh`**

Le script de test, en POSIX `sh` avec `set -eu`, prépare dans un `mktemp -d` une fausse release :
- un faux binaire `ccmiru`, script shell qui affiche `ccmiru 9.9.9` ;
- l'archive `ccmiru-<cible>.tar.gz`, où `<cible>` est déduite de `uname` sur le même principe que l'installeur ;
- son `.sha256`.

Il lance ensuite l'installeur avec `CCMIRU_DOWNLOAD_URL=file://<dossier>`, dans un `HOME` temporaire. Cas et vérifications :

```sh
installs_into_install_dir      # CCMIRU_INSTALL_DIR=$T/bin → "$T/bin/ccmiru" --version = "ccmiru 9.9.9", code 0
creates_missing_dir            # CCMIRU_INSTALL_DIR=$T/a/b/c inexistant → binaire installé
installs_into_dir_with_spaces  # CCMIRU_INSTALL_DIR="$T/with space/bin" → binaire installé
respects_xdg_bin_home          # sans CCMIRU_INSTALL_DIR, XDG_BIN_HOME=$T/xdg → $T/xdg/ccmiru
respects_xdg_data_home         # XDG_DATA_HOME=$T/data/share, XDG_BIN_HOME vide → $T/data/bin/ccmiru
defaults_to_local_bin          # aucune variable → $HOME/.local/bin/ccmiru
prints_path_hint               # dossier hors PATH → la sortie contient "export PATH="
rejects_bad_checksum           # .sha256 altéré → code ≠ 0, aucun ccmiru dans le dossier
missing_asset_keeps_old_binary # archive supprimée, ancien binaire présent → code ≠ 0, ancien binaire intact
replaces_existing_binary       # ancien binaire ("ccmiru 0.0.1") → remplacé par 9.9.9, le dossier ne contient que ccmiru
rejects_unsupported_platform   # faux uname en tête du PATH qui renvoie "FreeBSD" → code ≠ 0, sortie contient "unsupported"
```

- [ ] **Étape 2 : lancer les tests, ils doivent échouer**

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && sh install/test-installer.sh'`
Attendu : échec dès `installs_into_install_dir` (installeur absent).

- [ ] **Étape 3 : écrire `install/ccmiru-installer.sh`**

Le script, en POSIX `sh` avec `set -eu`, suit la spec (section « Script `ccmiru-installer.sh` ») :
- correspondance `uname -s`/`uname -m` → cible, avec `aarch64|arm64` ;
- choix du dossier dans l'ordre des contraintes globales ;
- dossier temporaire avec `trap 'rm -rf "$tmp"' EXIT` ;
- téléchargement par `curl` (`--proto =https` seulement si `CCMIRU_DOWNLOAD_URL` n'est pas défini) ;
- vérification avec `sha256sum -c`, sinon `shasum -a 256 -c` ;
- `tar -xzf` ;
- copie vers `<dossier>/.ccmiru.tmp.$$` puis `mv -f` vers `<dossier>/ccmiru` ;
- affichage du chemin installé et de `ccmiru --version` ;
- si `":$PATH:"` ne contient pas le dossier, affichage de la ligne `export PATH="<dossier>:$PATH"` à ajouter au profil shell.

Tous les messages d'erreur vont sur stderr et sont préfixés par `ccmiru-installer: `.

- [ ] **Étape 4 : lancer les tests, ils doivent passer**

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && sh install/test-installer.sh'`
Attendu : 11 lignes `ok …`, code 0.

- [ ] **Étape 5 : commit**

```bash
git add install/ccmiru-installer.sh install/test-installer.sh
git commit -m "Add hand-written Unix installer with tests"
```

### Tâche 2 : script d'installation Windows

**Files :**
- Create : `install/ccmiru-installer.ps1`
- Create : `install/test-installer.ps1`

**Interfaces :**
- Consumes : rien de la tâche 1, sauf la convention `CCMIRU_DOWNLOAD_URL`.
- Produces : `powershell -NoProfile -ExecutionPolicy Bypass -File install/ccmiru-installer.ps1`. Variables lues : `CCMIRU_INSTALL_DIR`, `USERPROFILE`, `CCMIRU_DOWNLOAD_URL`. Code 0 en cas de succès, 1 sur `throw`. Le binaire est installé sous `<dossier>\ccmiru.exe` et l'ancien est laissé en `<dossier>\ccmiru.exe.old` (le projet 2 le supprimera au démarrage).

- [ ] **Étape 1 : écrire `install/test-installer.ps1`**

Le script de test prépare dans un dossier temporaire une fausse release :
- `ccmiru.exe` : n'importe quel exécutable console qui sort en 0, par exemple une copie de `$env:SystemRoot\System32\whoami.exe` ;
- `ccmiru-x86_64-pc-windows-msvc.zip` contenant ce `ccmiru.exe` à la racine ;
- son `.sha256`.

Chaque cas lance l'installeur dans un processus `powershell -NoProfile -ExecutionPolicy Bypass -File …`, avec `CCMIRU_DOWNLOAD_URL` égal au chemin local du dossier. Cas et vérifications :

```powershell
installs_into_install_dir        # ccmiru.exe présent dans CCMIRU_INSTALL_DIR, code 0, octets identiques à la source
installs_into_dir_with_spaces    # "…\with space\bin"
defaults_to_userprofile          # USERPROFILE=$T\home → $T\home\.local\bin\ccmiru.exe
prints_path_hint                 # sortie contient "PATH"
rejects_bad_checksum             # code 1, pas de ccmiru.exe installé
missing_asset_keeps_old_binary   # zip supprimé, ancien ccmiru.exe (fichier texte "old") → code 1, ancien fichier intact, pas de .old
replaces_existing_binary         # ancien ccmiru.exe → nouveau en place, ancien devenu ccmiru.exe.old
replaces_running_binary          # ancien ccmiru.exe ouvert par [IO.File]::Open(…, 'Open', 'Read', 'Delete') pendant l'installation → succès, ancien devenu .old
removes_stale_old                # ccmiru.exe.old déjà présent et libre → supprimé puis remplacé, succès
locked_old_fails_cleanly         # ccmiru.exe.old ouvert avec FileShare None → code 1, sortie contient "close", ccmiru.exe intact
```

- [ ] **Étape 2 : lancer les tests, ils doivent échouer**

Run : `powershell -NoProfile -ExecutionPolicy Bypass -File \\wsl.localhost\Ubuntu\home\pedro\dev\ccmiru\install\test-installer.ps1`
Attendu : échec dès `installs_into_install_dir`.

- [ ] **Étape 3 : écrire `install/ccmiru-installer.ps1`**

Le script suit la spec (section « Script `ccmiru-installer.ps1` ») avec `$ErrorActionPreference = 'Stop'`, et uniquement `throw` en cas d'erreur, jamais `exit`.
- **Téléchargement :** si `CCMIRU_DOWNLOAD_URL` désigne un dossier existant, `Copy-Item` ; sinon `Invoke-WebRequest -UseBasicParsing`, avec `[Net.ServicePointManager]::SecurityProtocol` réglé sur TLS 1.2 pour PowerShell 5.1.
- **Vérification et décompression :** `Get-FileHash -Algorithm SHA256`, comparaison insensible à la casse avec le premier champ du `.sha256`, puis `Expand-Archive` dans un dossier temporaire supprimé dans un `finally`.
- **Remplacement :** suppression de l'ancien `.old` (en cas d'échec, `throw` avec un message « close every running ccmiru and retry ») ; renommage de `ccmiru.exe` en `.old` ; copie du nouveau. Si la copie échoue, l'ancien est remis en place.
- **Message `PATH` :** si le dossier n'est pas dans le `PATH` de l'utilisateur, le script affiche la commande à lancer.

Toutes les fonctions et variables sont locales au script : il s'exécute via `iex` dans la session de l'utilisateur.

- [ ] **Étape 4 : lancer les tests, ils doivent passer**

Run : même commande qu'à l'étape 2.
Attendu : 10 lignes `ok …`, code 0.

- [ ] **Étape 5 : commit**

```bash
git add install/ccmiru-installer.ps1 install/test-installer.ps1
git commit -m "Add hand-written Windows installer with tests"
```

### Tâche 3 : workflow de release à la main, retrait de dist

**Files :**
- Modify (réécriture complète) : `.github/workflows/release.yml`
- Modify : `.github/workflows/ci.yml` (nouveau job `installers`)
- Delete : `.github/workflows/publish-crate.yml`, `dist-workspace.toml`
- Modify : `Cargo.toml` (suppression de `[profile.dist]` et de son commentaire, lignes 25-29)
- Modify : `README.md` (section Installation, nouvelle section « Releasing » dans Development)
- Modify : `CHANGELOG.md` (`[Unreleased]`)

**Interfaces :**
- Consumes : `install/ccmiru-installer.{sh,ps1}` (tâches 1 et 2), publiés tels quels ; `install/test-installer.{sh,ps1}` lancés par la CI.
- Produces : une release GitHub contenant 5 archives, 5 `.sha256` et les 2 scripts, puis `cargo publish`.

- [ ] **Étape 1 : écrire l'extraction des notes et la vérifier en local**

Dans le job `release`, une commande `awk` lit `CHANGELOG.md` et produit la section `## [<tag>]` (sans son titre) jusqu'au `## [` suivant. Si le résultat est vide, `exit 1`. Vérification de la même commande en local avec le tag `0.1.6` :

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && TAG=0.1.6 && <commande awk>'`
Attendu : la section 0.1.6 du CHANGELOG, de `### Added` à la dernière puce `### Fixed`, sans la ligne `## [0.1.5]`. Avec `TAG=9.9.9`, sortie vide et code 1.

- [ ] **Étape 2 : réécrire `release.yml`**

Contenu fixé par la spec (section « Workflow `release.yml` ») et par les contraintes globales :
- `on.push.tags : ['[0-9]+.[0-9]+.[0-9]+']` et `workflow_dispatch` (lance seulement `build`, pour tester sans publier) ;
- `release` et `publish-crate` ont la condition `if: startsWith(github.ref, 'refs/tags/')` ;
- `build` vérifie tag = version de `Cargo.toml` (seulement sur un tag), empaquette avec `tar -czf` sous Unix et `Compress-Archive` sous Windows, écrit le `.sha256` (`sha256sum`, `shasum -a 256` sous macOS, `Get-FileHash` sous Windows, avec le même format), puis appelle `actions/upload-artifact@v7` ;
- `release` appelle `actions/download-artifact@v8` (avec `merge-multiple`), extrait les notes, puis exécute `gh release create "$TAG" --draft --verify-tag --title "$TAG" --notes-file notes.md <fichiers> install/ccmiru-installer.sh install/ccmiru-installer.ps1` et `gh release edit "$TAG" --draft=false` ;
- `publish-crate` (`needs: release`) exécute `cargo publish --locked` avec `CARGO_REGISTRY_TOKEN`.

Un commentaire d'en-tête de 2 ou 3 lignes explique comment publier une release. Cible : environ 100 lignes.

- [ ] **Étape 3 : ajouter le job `installers` à `ci.yml`**

Matrice `ubuntu-latest`, `macos-latest`, `windows-latest` :
- Unix : `sh install/test-installer.sh`, plus `shellcheck install/*.sh` sur Ubuntu seulement ;
- Windows : `powershell -NoProfile -ExecutionPolicy Bypass -File install/test-installer.ps1`.

- [ ] **Étape 4 : retirer dist**

`git rm .github/workflows/publish-crate.yml dist-workspace.toml`, puis supprimer `[profile.dist]` (avec son commentaire) dans `Cargo.toml`.

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && grep -rn -i "dist" --include=*.toml --include=*.yml . | grep -v target/ ; cargo build --release --locked'`
Attendu : aucune ligne `grep` ; compilation réussie.

- [ ] **Étape 5 : valider la syntaxe des workflows**

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && python3 -c "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]" .github/workflows/*.yml && echo YAML_OK'`
Attendu : `YAML_OK`. Si `actionlint` est disponible (`go install` ou binaire de release), `actionlint` ne signale rien.

- [ ] **Étape 6 : documentation**

- **README, Installation :** mêmes deux commandes. La phrase sur le `PATH` devient : les scripts installent dans `$XDG_BIN_HOME`, `$XDG_DATA_HOME/../bin` ou `~/.local/bin` (`%USERPROFILE%\.local\bin` sous Windows), vérifient la somme de contrôle, et indiquent la ligne à ajouter au `PATH` si besoin, sans modifier le profil ; `CCMIRU_INSTALL_DIR` impose un autre dossier ; les archives `.tar.gz` / `.zip` et leurs sommes sont attachées à chaque release.
- **README, Development, nouveau paragraphe « Releasing » :** mettre à jour `version` dans `Cargo.toml` et le CHANGELOG, commiter, `git tag x.y.z && git push origin x.y.z`.
- **CHANGELOG `[Unreleased]`, sous `### Changed` :** releases construites par un workflow GitHub Actions écrit à la main au lieu de dist ; archives `.tar.gz` (au lieu de `.tar.xz`) ; les installeurs ne modifient plus le `PATH` et indiquent quoi ajouter ; `dist-manifest.json`, `sha256.sum` et `source.tar.gz` ne sont plus publiés.

- [ ] **Étape 7 : vérification d'ensemble**

Run : `wsl -e bash -lc 'cd /home/pedro/dev/ccmiru && cargo fmt -- --check && cargo clippy --locked -- -D warnings && cargo test --locked && sh install/test-installer.sh'` puis le test PowerShell de la tâche 2.
Attendu : tout passe.

- [ ] **Étape 8 : commit**

```bash
git add .github Cargo.toml README.md CHANGELOG.md
git commit -m "Replace dist with a hand-written release workflow"
```

- [ ] **Étape 9 : validation sur GitHub (à faire par le mainteneur)**

Après le push de la branche :
- vérifier que le job `installers` de la CI passe sur les 3 systèmes ;
- lancer `release.yml` à la main (`workflow_dispatch`) et vérifier que les 5 archives et les 5 `.sha256` sont produits en artefacts, sans release ni publication.

La première vraie release (0.1.7) valide le reste. Après cette release, installer avec la commande du README sur Linux et sur Windows.
