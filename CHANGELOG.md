# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-03

### Added

- First version of ccmiru.
- 5-hour and 7-day usage gauges with reset time, from the OAuth usage API or from a file written by the status line.
- One card per active session in a grid that adapts to the terminal width: status, project, git branch, model, context usage, output tokens, last activity, subagents and recent activity.
- Detail view with the session and its subagents, and the full activity of the selected item.
- Finished subagents kept for 15 minutes, with a key to show all of them.
- Automatic detection of the Windows `.claude` folder under WSL.
- Options `--claude-dir`, `--all`, `--no-oauth`, `--tick`, `--dump` and `--frame`.
- Codeberg pipelines: checks on every push, and Linux and Windows x86_64 binaries attached to each release.

[Unreleased]: https://codeberg.org/haruka/ccmiru/compare/0.1.0...main
[0.1.0]: https://codeberg.org/haruka/ccmiru/releases/tag/0.1.0
