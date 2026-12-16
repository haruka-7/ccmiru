# Update notice and `ccmiru update` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tell ccmiru users in the dashboard header when a newer release exists, and add `ccmiru update` (with a confirmation) that installs it.

**Architecture:** A new module `src/update.rs` holds pure parsing/decision functions (unit tested), an `UpdateCheck` that runs one background `curl -sSI` at startup and is polled by `App::tick`, and `run(yes)` for the subcommand, which runs `cargo install` or the project's own installer script. `main.rs` wires the option, the subcommand, `--dump` and the `.old` cleanup; `ui.rs` only touches `draw_header`.

**Tech Stack:** Rust 1.82, ratatui 0.29, `std::process::Command` + curl (no new crate).

**Spec:** `docs/superpowers/specs/2026-12-09-update-notice-design.md`

## Global Constraints

- No new dependency in `Cargo.toml`.
- One check only, at dashboard startup, in a background thread; never in `--frame`.
- curl: `curl` (`curl.exe` plus `--ssl-no-revoke` on Windows), `--max-time 10`.
- Release URL: `https://github.com/haruka-7/ccmiru/releases/latest`; installers: `https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.sh` / `.ps1`.
- Only `x.y.z` (three unsigned integers) is a version; anything else (prerelease, `v` prefix) is ignored.
- Header text, yellow: `⬆ {version} available · ccmiru update` left of the clock.
- Disable: `--no-update-check` or `CCMIRU_NO_UPDATE_CHECK` set to a non-empty value.
- Messages (English, exact): `ccmiru {current} is up to date`, `Update ccmiru {current} to {latest} with {method}? [y/N] `, `Update cancelled`; `{method}` is `cargo install ccmiru --locked` or `the installer in {dir}`.
- `--dump` line: `Update  : {v} available` / `Update  : up to date` / `Update  : unknown` / `Update  : disabled` (aligned with the existing `Folder  :` lines).
- Errors of the check are silent in the TUI. No `sudo`.
- Comments and doc comments in French, like the rest of the code. Commits in English, author is the WSL global identity, no AI mention, no `Co-Authored-By`.
- `ui.rs`: change `draw_header` only (another session is reworking the rest of the look).
- CI gates: `cargo fmt -- --check`, `cargo clippy --locked -- -D warnings`, `cargo test --locked`.

## Review Focus

1. HTTP/2 responses send `location:` in lowercase and lines end with `\r\n`: the header must still be read (test `reads_lowercase_location_with_crlf`, Task 1).
2. `0.1.10` vs `0.1.9`: comparison must be numeric, not textual (test `compares_versions`, Task 1).
3. The confirmation reads EOF or an empty line when stdin is not a terminal or the user just hits Enter: must cancel, never update (test `accepts_only_yes`, Task 1).
4. Windows + cargo install: cargo cannot overwrite a running `ccmiru.exe`. Before running cargo on Windows, rename the running exe to `old_exe(..)`, and rename it back if cargo fails (manual check, Task 3).
5. `CCMIRU_NO_UPDATE_CHECK=` (empty) must not disable the check (test `disabled_by_env_needs_a_value`, Task 1).

---

### Task 1: Pure functions of `src/update.rs`

**Files:**
- Create: `src/update.rs`
- Modify: `src/main.rs:1-9` (add `mod update;`)

**Interfaces:**
- Produces:
  - `pub const CURRENT: &str = env!("CARGO_PKG_VERSION");`
  - `pub fn parse_location(headers: &str) -> Option<String>`: version from the `Location` header (case-insensitive name, trims `\r`), last path segment after `/releases/tag/`, only if `parse_version` accepts it.
  - `pub fn parse_version(v: &str) -> Option<(u64, u64, u64)>`
  - `pub fn is_newer(latest: &str, current: &str) -> bool`: false if either does not parse.
  - `pub enum Method { Cargo, Installer(PathBuf) }` (derive `Debug, PartialEq`)
  - `pub fn method(exe_dir: &Path, cargo_bin: Option<&Path>) -> Method`: `Cargo` when `exe_dir == cargo_bin`, else `Installer(exe_dir.to_path_buf())`. Callers pass canonicalized paths.
  - `pub fn old_exe(exe: &Path) -> PathBuf`: `exe` with `.old` appended to the file name (`ccmiru.exe` → `ccmiru.exe.old`).
  - `pub fn confirmed(answer: &str) -> bool`: trimmed, case-insensitive `y` or `yes`.
  - `pub fn disabled_by_env(value: Option<&std::ffi::OsStr>) -> bool`: true only for a non-empty value.

- [ ] **Step 1: Write the failing tests** in `#[cfg(test)] mod tests` at the end of `src/update.rs` (stubs with `todo!()` so it compiles):

```rust
#[test]
fn reads_version_from_redirect() {
    let h = "HTTP/1.1 302 Found\nLocation: https://github.com/haruka-7/ccmiru/releases/tag/0.1.8\n\n";
    assert_eq!(parse_location(h).as_deref(), Some("0.1.8"));
    assert_eq!(parse_location("HTTP/1.1 200 OK\n\n"), None);
    assert_eq!(parse_location("Location: https://github.com/haruka-7/ccmiru/releases/tag/0.2.0-beta.1\n"), None);
}

#[test]
fn reads_lowercase_location_with_crlf() {
    let h = "HTTP/2 302\r\nlocation: https://github.com/haruka-7/ccmiru/releases/tag/0.1.10\r\n\r\n";
    assert_eq!(parse_location(h).as_deref(), Some("0.1.10"));
}

#[test]
fn compares_versions() {
    assert!(is_newer("0.1.8", "0.1.7"));
    assert!(is_newer("0.1.10", "0.1.9"));
    assert!(is_newer("1.0.0", "0.9.9"));
    assert!(!is_newer("0.1.7", "0.1.7"));
    assert!(!is_newer("0.1.6", "0.1.7"));
    assert!(!is_newer("v0.1.8", "0.1.7"));
    assert!(!is_newer("0.1.8-rc.1", "0.1.7"));
    assert_eq!(parse_version("0.1"), None);
}

#[test]
fn picks_update_method() {
    let cargo = Path::new("/home/u/.cargo/bin");
    assert_eq!(method(cargo, Some(cargo)), Method::Cargo);
    let local = Path::new("/home/u/.local/bin");
    assert_eq!(method(local, Some(cargo)), Method::Installer(local.to_path_buf()));
    assert_eq!(method(local, None), Method::Installer(local.to_path_buf()));
}

#[test]
fn names_old_binary() {
    assert_eq!(old_exe(Path::new("C:/bin/ccmiru.exe")), PathBuf::from("C:/bin/ccmiru.exe.old"));
}

#[test]
fn accepts_only_yes() {
    for a in ["y", "Y", "yes", "YES", " y\n", "yes\r\n"] {
        assert!(confirmed(a), "{a:?}");
    }
    for a in ["", "\n", "n", "no", "yep", "o"] {
        assert!(!confirmed(a), "{a:?}");
    }
}

#[test]
fn disabled_by_env_needs_a_value() {
    assert!(!disabled_by_env(None));
    assert!(!disabled_by_env(Some(OsStr::new(""))));
    assert!(disabled_by_env(Some(OsStr::new("1"))));
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run (WSL, `~/dev/ccmiru`): `cargo test update::`
Expected: 7 tests FAIL (panic `not yet implemented`).

- [ ] **Step 3: Implement the functions** listed in Interfaces. Module doc comment in French explaining the GitHub redirect trick. Add `mod update;` to `src/main.rs`. Silence `dead_code` only on items not yet used (`#[allow(dead_code)]` on the module line until Task 3 removes it).

- [ ] **Step 4: Run the tests and the gates**

Run: `cargo test update:: && cargo fmt -- --check && cargo clippy --locked -- -D warnings`
Expected: 7 passed, fmt and clippy clean.

- [ ] **Step 5: Commit**

```bash
git add src/update.rs src/main.rs
git commit -m "Add version parsing and update method selection"
```

---

### Task 2: Startup check and header notice

**Files:**
- Modify: `src/update.rs` (add `Status`, `UpdateCheck`, `fetch_latest`, `cleanup_old_exe`)
- Modify: `src/app.rs` (field `pub update: UpdateCheck`, set to `UpdateCheck::disabled()` in `App::new`; `self.update.poll()` in `tick()`)
- Modify: `src/main.rs` (`--no-update-check`, HELP, start the check, `--dump` line, `.old` cleanup)
- Modify: `src/ui.rs` `draw_header` only

**Interfaces:**
- Consumes: `parse_location`, `is_newer`, `CURRENT`, `old_exe`, `disabled_by_env` (Task 1).
- Produces:
  - `pub fn fetch_latest() -> Result<String, String>`: `curl -sSI --max-time 10 <release URL>` (Windows: `curl.exe`, `--ssl-no-revoke`), stdout through `parse_location`; `Err` with a short reason otherwise.
  - `#[derive(Clone, Debug, PartialEq)] pub enum Status { Disabled, Pending, UpToDate, Available(String), Unknown }`
  - `pub struct UpdateCheck` with `pub fn start() -> Self` (spawns one thread calling `fetch_latest`, result over an `mpsc` channel), `pub fn disabled() -> Self`, `pub fn poll(&mut self)` (non-blocking `try_recv`, turns the result into `UpToDate` / `Available` / `Unknown`), `pub fn wait(&mut self, timeout: Duration)` (`recv_timeout`, then the same mapping; `Unknown` on timeout), `pub fn status(&self) -> &Status`, `pub fn available(&self) -> Option<&str>`.
  - `pub fn cleanup_old_exe()`: removes `old_exe(current_exe)` if it exists, ignores every error.

- [ ] **Step 1: Write the failing test** in `src/update.rs`: the result-to-status mapping is the only logic not covered by Task 1.

```rust
#[test]
fn maps_check_result_to_status() {
    assert_eq!(status_from(Ok("99.0.0".into())), Status::Available("99.0.0".into()));
    assert_eq!(status_from(Ok(CURRENT.into())), Status::UpToDate);
    assert_eq!(status_from(Ok("0.0.1".into())), Status::UpToDate);
    assert_eq!(status_from(Err("network".into())), Status::Unknown);
}
```

- [ ] **Step 2: Run it and see it fail**

Run: `cargo test maps_check_result_to_status`
Expected: compile error, `status_from` not found.

- [ ] **Step 3: Implement** `fn status_from(r: Result<String, String>) -> Status` and the items of Interfaces in `src/update.rs`.

- [ ] **Step 4: Wire it in**
  - `main.rs` `Args`: `update_check: bool` (default `true`); `"--no-update-check" => args.update_check = false`. HELP line under `--no-oauth`: `    --no-update-check      do not check GitHub for a new version at startup`.
  - `main()`: call `update::cleanup_old_exe()` first. After `App::new`, when `args.frame.is_none() && args.update_check && !update::disabled_by_env(std::env::var_os("CCMIRU_NO_UPDATE_CHECK").as_deref())`, set `app.update = UpdateCheck::start()`.
  - `dump()`: after the `OAuth` line, `app.update.wait(Duration::from_secs(10))` if `Pending`, then print one of the four `Update  :` lines (Global Constraints).
  - `ui.rs` `draw_header`: replace the clock widget by one right-aligned `Line` whose spans are, when `app.update.available()` is `Some(v)`, `Span::styled(format!("⬆ {v} available · ccmiru update  "), Style::new().fg(Color::Yellow).bold())`, then the dark-gray clock.

- [ ] **Step 5: Run the tests, the gates and the manual checks**

Run: `cargo test && cargo fmt -- --check && cargo clippy --locked -- -D warnings`
Expected: all pass.

Manual (WSL):
- `cargo run -- --dump | grep Update` → `Update  : up to date` (0.1.6 is the latest release and Cargo.toml is 0.1.6 or later).
- Temporarily set `version = "0.1.0"` in `Cargo.toml`, `cargo run -- --dump | grep Update` → `Update  : 0.1.6 available`; `cargo run` shows the yellow notice left of the clock. Restore `Cargo.toml` (and `Cargo.lock`) with `git checkout -- Cargo.toml Cargo.lock`.
- `cargo run -- --dump --no-update-check | grep Update` and `CCMIRU_NO_UPDATE_CHECK=1 cargo run -- --dump | grep Update` → `Update  : disabled`.
- `cargo run -- --frame 120x10` prints no `available` text, even with the 0.1.0 version.

- [ ] **Step 6: Commit**

```bash
git add src/update.rs src/app.rs src/main.rs src/ui.rs
git commit -m "Show a notice in the header when a new version is available"
```

---

### Task 3: `ccmiru update` command, docs and 0.1.7 notes

**Files:**
- Modify: `src/update.rs` (add `run`)
- Modify: `src/main.rs` (subcommand, `-y`/`--yes`, HELP)
- Modify: `README.md` (new `## Updating` section after `## Installation`'s subsections, before `## Options`; `--no-update-check` in the options list)
- Modify: `CHANGELOG.md` (`[Unreleased]`)

**Interfaces:**
- Consumes: `fetch_latest`, `is_newer`, `method`, `Method`, `confirmed`, `old_exe`, `CURRENT`.
- Produces: `pub fn run(yes: bool) -> anyhow::Result<i32>`; `main` exits with the returned code.

- [ ] **Step 1: Implement `run(yes)`** in `src/update.rs`, following the spec's steps 1 to 5:
  - `fetch_latest()` error → `bail!("cannot check the latest version: {e}")` (exit code 1 through `main`'s `Result`).
  - Not newer → print `ccmiru {CURRENT} is up to date`, `Ok(0)`.
  - Cargo bin: `CARGO_HOME` env, else `home/.cargo` (`HOME`, or `USERPROFILE` on Windows), joined with `bin`, canonicalized; exe dir from `std::env::current_exe()?.canonicalize()?.parent()`.
  - Unless `yes`: print the question with `print!` + `flush`, read one line from stdin (EOF = empty), cancel with `Update cancelled`, `Ok(0)` unless `confirmed`.
  - `Method::Cargo`: on Windows only, rename the exe to `old_exe(exe)` first (remove a stale `.old` before); run `cargo install ccmiru --locked` with inherited stdio; on failure on Windows, rename `.old` back. Return cargo's exit code.
  - `Method::Installer(dir)`: temp dir `std::env::temp_dir().join(format!("ccmiru-update-{}", std::process::id()))`; download with `curl -fsSL --max-time 60 -o <file> <installer URL>` (Windows: `curl.exe`, `--ssl-no-revoke`, `.ps1`); run `sh <file>` or `powershell -NoProfile -ExecutionPolicy Bypass -File <file>` with env `CCMIRU_INSTALL_DIR=<dir>` and inherited stdio; remove the temp dir (ignore errors); return the script's exit code (`1` if killed by a signal).
  - Remove the `#[allow(dead_code)]` added in Task 1.

- [ ] **Step 2: Wire the subcommand** in `main.rs`: `Args` gains `update: bool, yes: bool`; `"update" => args.update = true`, `"-y" | "--yes" => args.yes = true`; after parsing, `bail!("--yes only applies to ccmiru update")` if `yes && !update`. In `main`, before detecting the claude dir: `if args.update { std::process::exit(update::run(args.yes)?); }` (after `cleanup_old_exe`). HELP:

```
USAGE
    ccmiru [OPTIONS]
    ccmiru update [-y]     install the latest release (asks first; -y skips the question)
```

- [ ] **Step 3: Docs**
  - README `## Updating`: the header notice and its text; one request to GitHub at startup (`releases/latest`, nothing sent but the request itself); `--no-update-check` / `CCMIRU_NO_UPDATE_CHECK=1`; `ccmiru update` asks before installing, `-y` skips; it uses `cargo install ccmiru --locked` for a cargo install, otherwise reruns the installer in the folder of the current binary; versions 0.1.6 and earlier have neither: rerun the installation command once.
  - CHANGELOG `[Unreleased]`: a first `### Added` section, above `### Changed`, starting with this note, then two entries:
    - `**Upgrading from 0.1.6 or earlier:** these versions cannot tell you about new releases. Rerun the installation command from the README once; from this version on, ccmiru shows when a new version is out and \`ccmiru update\` installs it.`
    - `The header shows \`⬆ x.y.z available · ccmiru update\` when a newer release exists. ccmiru checks GitHub once at startup; disable it with \`--no-update-check\` or \`CCMIRU_NO_UPDATE_CHECK=1\`.`
    - `\`ccmiru update\` installs the latest release, after a confirmation (\`-y\` skips it): with \`cargo install\` for a cargo install, otherwise with the installer script, in the folder of the current binary.`

- [ ] **Step 4: Gates and manual checks**

Run: `cargo test && cargo fmt -- --check && cargo clippy --locked -- -D warnings`
Expected: all pass.

Manual (WSL), with `version = "0.1.0"` temporarily in `Cargo.toml` and the binary copied to a scratch folder:
- `cargo build --release && mkdir -p /tmp/ccu && cp target/release/ccmiru /tmp/ccu/ && echo n | /tmp/ccu/ccmiru update` → question naming `the installer in /tmp/ccu`, then `Update cancelled`, exit 0.
- `/tmp/ccu/ccmiru update < /dev/null` → `Update cancelled`.
- `/tmp/ccu/ccmiru update -y` → installer output, then `/tmp/ccu/ccmiru --version` prints `ccmiru 0.1.6`.
- `ccmiru --yes` → error `--yes only applies to ccmiru update`.
- Restore with `git checkout -- Cargo.toml Cargo.lock`; with the real version, `cargo run -- update` → `ccmiru 0.1.6 is up to date` (or later), no question.

Manual (Windows, from the user, or via the PowerShell tool on a Windows build): `ccmiru update -y` from a 0.1.0-labelled `ccmiru.exe` in a scratch folder replaces it while running and leaves `ccmiru.exe.old` (0.1.6 does not clean it up); running a dev build of this branch from that folder once removes it.

- [ ] **Step 5: Commit**

```bash
git add src/update.rs src/main.rs README.md CHANGELOG.md
git commit -m "Add ccmiru update with a confirmation"
```
