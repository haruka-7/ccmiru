# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- The documentation moved from the GitHub wiki to the `docs/` folder of the repository.
- The repository moved from GitHub to `ssh://haruka@memcat.eu:8888/git/ccmiru.git`, and every link to GitHub now points to `https://memcat.eu/git/ccmiru`. This address is not served yet: until it is, the one-line installers, the new-version notice and `ccmiru update` do not work.

## [0.1.7] - 2026-12-09

### Added

- **Upgrading from 0.1.6 or earlier:** these versions cannot tell you about new releases. Rerun the installation command from the README once; from this version on, ccmiru shows when a new version is out and `ccmiru update` installs it.
- The header shows `⬆ x.y.z available · ccmiru update` when a newer release exists. ccmiru checks GitHub once at startup; disable it with `--no-update-check` or `CCMIRU_NO_UPDATE_CHECK=1`.
- `ccmiru update` installs the latest release, after a confirmation (`-y` skips it): with `cargo install` for a cargo install, otherwise with the installer script, in the folder of the current binary.

### Changed

- Releases are built by a hand-written GitHub Actions workflow instead of dist. The one-line installers keep the same URLs but are now plain scripts in `install/`: they verify the checksum, no longer edit your `PATH` (they print what to add) and honour `CCMIRU_INSTALL_DIR`.
- Archives are `.tar.gz` (instead of `.tar.xz`) with the files at the root. `dist-manifest.json`, `sha256.sum` and `source.tar.gz` are no longer published.
- The 5-hour and 7-day usage share a single `Usage` frame, one line each, with the data source in the frame title.
- The `WORKING` label of session cards no longer starts with a circle; circles are kept for subagents.

## [0.1.6] - 2026-12-07

### Added

- Prebuilt binaries for macOS (Intel and Apple Silicon) and Linux ARM64, and one-line installers for Linux/macOS (`curl … | sh`) and Windows (PowerShell). Releases are now built with [dist](https://github.com/axodotdev/cargo-dist).

### Fixed

- A session whose turn is over but which still runs a command or an agent in the background (`run_in_background`, a command moved to the background at its timeout, an async agent) shows `background` instead of `idle`, and stays in the grid until the task ends. Tasks started before the session's process (re)started are ignored.
- `wrap_up` checks off the whole task list, as the desktop app does: a turn closed with steps still pending no longer shows as unfinished (`1/4`).

## [0.1.5] - 2026-12-04

### Fixed

- A task list finished in the previous turn no longer shows as complete when the session starts a new request; the card waits for the new list.

## [0.1.4] - 2026-12-04

### Added

- Plan progress. Cards show the session's task list as `■■■□□ 3/5 ▶ current step`, rebuilt from the `update_plan` calls of the desktop app or `TodoWrite` in the CLI. The detail view lists every step.
- When a session executes a [superpowers](https://github.com/obra/superpowers) plan, the detail view also shows each plan task from `.superpowers/sdd/<plan>/progress.md` in the working directory: pending, being implemented, in a fix round, or done with its review result.

## [0.1.3] - 2026-12-04

### Changed

- Working sessions stand out more: a bright green `● WORKING` label, a thick border that stays when the card is selected, and they are listed first in the grid.
- Activity is listed most recent first, in the cards, the detail view and `--dump`. In the detail view, `PgDn` now goes back in time and `Home` returns to the latest activity.
- Screenshot and demo GIF regenerated.

## [0.1.2] - 2026-12-04

### Added

- GitHub wiki documentation: installation, usage, data sources, usage limits, development and troubleshooting.
- `SECURITY.md` with a security policy and private vulnerability reporting.
- Release notes are now extracted from the matching `CHANGELOG.md` section.

### Changed

- The whole interface is now in English: status labels, help screen, footer, error messages, `--help`, `--dump` and `--frame`.
- Screenshots and the demo GIF regenerated with the English interface.

## [0.1.1] - 2026-12-03

### Changed

- Repository migrated from Codeberg to GitHub; CI ported from Forgejo to GitHub Actions.

## [0.1.0] - 2026-12-03

### Added

- First version of ccmiru.
- 5-hour and 7-day usage gauges with reset time, from the OAuth usage API or from a file written by the status line.
- One card per active session in a grid that adapts to the terminal width: status, project, git branch, model, context usage, output tokens, last activity, subagents and recent activity.
- Detail view with the session and its subagents, and the full activity of the selected item.
- Finished subagents kept for 15 minutes, with a key to show all of them.
- Automatic detection of the Windows `.claude` folder under WSL.
- Options `--claude-dir`, `--all`, `--no-oauth`, `--tick`, `--dump` and `--frame`.
- CI pipelines: checks on every push, and Linux and Windows x86_64 binaries attached to each release.

[Unreleased]: https://memcat.eu/git/ccmiru/compare/0.1.7...main
[0.1.7]: https://memcat.eu/git/ccmiru/compare/0.1.6...0.1.7
[0.1.6]: https://memcat.eu/git/ccmiru/releases/tag/0.1.6
[0.1.5]: https://memcat.eu/git/ccmiru/releases/tag/0.1.5
[0.1.4]: https://memcat.eu/git/ccmiru/releases/tag/0.1.4
[0.1.3]: https://memcat.eu/git/ccmiru/releases/tag/0.1.3
[0.1.2]: https://memcat.eu/git/ccmiru/releases/tag/0.1.2
[0.1.1]: https://memcat.eu/git/ccmiru/releases/tag/0.1.1
[0.1.0]: https://memcat.eu/git/ccmiru/releases/tag/0.1.0
