# <img src="assets/icon.svg" width="48" align="center" alt=""> ccmiru

Terminal dashboard (TUI, written in Rust with [ratatui](https://ratatui.rs)) to watch Claude Code sessions, their subagents and the 5-hour / 7-day usage limits in real time.

The name comes from *miru* (見る), "to look" in Japanese.

![ccmiru showing four sessions as cards](assets/screenshot.png)

Everything is read locally, read-only, and refreshed every second. There is no hook or server to install, and no process is ever stopped or signalled.

## What it shows

- **5-hour and 7-day usage** (Pro / Max plans): coloured gauges and reset time.
- **One card per active session**, laid out in a grid that adapts to the terminal width. A session is active if it is working, if one of its subagents or background tasks is running, or if it changed in the last 10 minutes. The `t` key shows every open session. Each card contains:
  - the status (`working`, `background` when the turn is over but a command or agent it started still runs in the background, `idle`, `stopped`), the project, the git branch and the model;
  - context usage, output tokens and last activity;
  - the progress of its task list, when the session keeps one: `■■■□□ 3/5 ▶ current step`;
  - its subagents (● running, ◌ idle for more than 2 min, ○ finished), up to 4;
  - its last 4 lines of activity, most recent first.
- **Detail view** (`Enter` on a card): the session and its subagents on the left, and the details and full activity of the selected item on the right (messages, tool calls, errors, prompts). For a session, the details include its whole task list and, when it runs a [superpowers](https://github.com/obra/superpowers) plan, the state of each plan task.

- **A notice when a new version is out**: `⬆ x.y.z available · ccmiru update` in the header (see [Updating](#updating)).

Finished subagents stay visible for 15 minutes; the `a` key shows all of them.

![ccmiru in action: grid, detail view and subagents](assets/demo.gif)

## Installation

On Linux and macOS (x86_64 and ARM):

```sh
curl --proto =https --tlsv1.2 -LsSf https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.sh | sh
```

On Windows:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.ps1 | iex"
```

The scripts (in [`install/`](install)) download the archive for your platform, check its SHA-256 checksum and install `ccmiru` in `$XDG_BIN_HOME`, `$XDG_DATA_HOME/../bin` or `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows). They do not touch your profile: if the folder is not in your `PATH`, they print the line to add. Set `CCMIRU_INSTALL_DIR` to install somewhere else. The `.tar.gz` / `.zip` archives and their checksums are also attached to each [release](https://github.com/haruka-7/ccmiru/releases).

With Rust 1.82 or newer, from [crates.io](https://crates.io/crates/ccmiru):

```bash
cargo install ccmiru
ccmiru
```

Or from a clone of this repository:

```bash
cargo install --path .
```

### Under WSL, to watch Windows sessions

Nothing to configure: under WSL, ccmiru automatically finds the Windows `.claude` folder (`/mnt/c/Users/<name>/.claude`) and checks PIDs with `tasklist.exe`.

### Native Windows binary

The code has no platform-specific dependency. With Rust installed on Windows:

```powershell
cargo install --path .
```

## Updating

When a newer release exists, the header shows `⬆ x.y.z available · ccmiru update`. ccmiru makes **one request to GitHub at startup** (the `releases/latest` page, in the background; nothing else is sent, and a failure is silent). Disable it with `--no-update-check` or `CCMIRU_NO_UPDATE_CHECK=1`.

```sh
ccmiru update       # asks for confirmation first
ccmiru update -y    # no question, for scripts
```

A binary installed with `cargo install` is updated with `cargo install ccmiru --locked`; otherwise ccmiru reruns the installer script in the folder of the current binary.

Versions 0.1.6 and earlier cannot do this: rerun the installation command once.

## Options

| Option | Effect |
| --- | --- |
| `--claude-dir <path>` | `.claude` folder to watch (otherwise `CCMIRU_CLAUDE_DIR`, `CLAUDE_CONFIG_DIR`, the Windows `.claude` under WSL, then `~/.claude`) |
| `--all` | show every open session, not only active ones |
| `--no-oauth` | do not query the usage API (see below) |
| `--no-update-check` | do not check GitHub for a new version at startup |
| `--tick <ms>` | refresh interval, 1000 by default |
| `--dump` | print a text snapshot and exit |
| `--frame 120x40` | print a rendering of the interface and exit |

## Key bindings

| View | Key | Action |
| --- | --- | --- |
| Grid | `←` `↑` `↓` `→` / `h` `k` `j` `l` / `Tab` | select a session |
| Grid | `Enter` | open the detail view |
| Grid | `t` | active sessions or all open sessions |
| Detail | `↑` `↓` / `k` `j` | main session or subagent |
| Detail | `PgUp` / `PgDn` / `Home` | scroll up, scroll down, back to the latest activity |
| Detail | `Esc` / `Backspace` / `←` | back to the grid |
| Anywhere | `a` | show or hide finished agents |
| Anywhere | `r` | refresh now |
| Anywhere | `?` | help |
| Anywhere | `q` / `Ctrl+C` | quit (`Esc` too from the grid) |

## Data sources

| File | Data used |
| --- | --- |
| `sessions/<pid>.json` | open sessions: PID, id, folder, name, status |
| `projects/<project>/<session>.jsonl` | transcript: model, tokens, branch, activity |
| `projects/<project>/<session>/subagents/agent-<id>.meta.json` | subagent type, description and completion |
| `projects/<project>/<session>/subagents/agent-<id>.jsonl` | subagent activity |
| `<working directory>/.superpowers/sdd/<plan>/progress.md` | superpowers plan execution ledger, if any |

Transcripts are read incrementally: only the bytes added since the last pass are read again. Since the format is undocumented, any unknown or missing field is ignored.

The context window size is estimated from the model name (1M for the 5.x families, 200k otherwise).

## 5-hour / 7-day usage

There are two possible sources; ccmiru shows the most recent one.

### 1. OAuth API (enabled by default)

Every 2 minutes, ccmiru calls `GET https://api.anthropic.com/api/oauth/usage` with the token already stored in `.credentials.json`.

- This endpoint is undocumented and may change.
- The token is never displayed or written anywhere. It is passed to `curl` through standard input, so it does not show up in the process list.
- `curl` must be installed. On Windows, it runs with `--ssl-no-revoke` to get through corporate proxies.
- `--no-oauth` disables this source.

### 2. Status line (documented method)

The status line command receives a `rate_limits` object on its standard input. For ccmiru to use it, the status line must write this block to `~/.claude/ccmiru-usage.json`. Example to add to a Node status line script, after parsing the JSON into `d`:

```js
try {
  const rl = d.rate_limits;
  if (rl && (rl.five_hour || rl.seven_day)) {
    const fs = require('fs'), os = require('os'), path = require('path');
    const dir = process.env.CLAUDE_CONFIG_DIR || path.join(os.homedir(), '.claude');
    const file = path.join(dir, 'ccmiru-usage.json');
    fs.writeFileSync(file + '.tmp', JSON.stringify({ updated_at: Date.now(), five_hour: rl.five_hour ?? null, seven_day: rl.seven_day ?? null }));
    fs.renameSync(file + '.tmp', file);
  }
} catch {}
```

This file is only updated when a session renders its status line.

## Development

```bash
cargo test
cargo run -- --dump
```

The screenshot and the GIF above are recorded with [VHS](https://github.com/charmbracelet/vhs) on made-up sessions generated by `demo/fixtures.py`:

```bash
cargo install --path .
vhs demo/demo.tape
```

| Module | Role |
| --- | --- |
| `paths.rs` | locating the `.claude` folder and transcripts |
| `procs.rs` | PID checks (read-only) |
| `transcript.rs` | incremental JSONL reading |
| `store.rs` | session and subagent state |
| `usage.rs` | 5-hour / 7-day limits |
| `update.rs` | new-version check and `ccmiru update` |
| `app.rs` | selection, sorting, navigation |
| `ui.rs` | ratatui rendering |

### Releasing

Update `version` in `Cargo.toml` and add a `## [x.y.z]` section to `CHANGELOG.md`, commit, then:

```bash
git tag x.y.z && git push origin x.y.z
```

The [Release workflow](.github/workflows/release.yml) builds the five archives, creates the GitHub release with the CHANGELOG section as notes, attaches the installers, then publishes to crates.io. The installers can be tested locally with `sh install/test-installer.sh` (and `install\test-installer.ps1` on Windows).

## Documentation

The [`docs/`](docs/README.md) folder covers [installation](docs/Installation.md), [usage](docs/Usage.md), [data sources](docs/Data-Sources.md), [usage limits](docs/Usage-Limits.md), [development](docs/Development.md) and [troubleshooting](docs/Troubleshooting.md) in more detail.

## Support

ccmiru is free and developed in my spare time. If it is useful to you and you would like to support its development, you can buy me a coffee on Ko-fi:

[![Support me on Ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/haruka7)

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
