# Usage

Start ccmiru with no argument:

```bash
ccmiru
```

It refreshes the view on every tick (1 second by default) by reading the `.claude` folder. Nothing is written, and no process is ever stopped or signalled.

![ccmiru in action: grid, detail view and subagents](../assets/demo.gif)

## The grid

- One card per **active** session, in a grid that adapts to the terminal width.
- A session is active if it is working, if one of its subagents is running, or if it changed in the last **10 minutes**.
- Working sessions come first, then the others by session start date; stopped sessions are shown last. A card moves when its session starts or stops working, and the selection follows it.
- Press `t` to switch between active sessions and **all open sessions**.
- Session states: `working`, `idle`, `stopped` (the process is gone). Working sessions stand out with a bright green `● WORKING` label and a thick border, kept when the card is selected.
- Each card shows its last 4 lines of activity, most recent first.
- Subagents: `●` running, `◌` idle for more than 2 minutes, `○` finished.

## The detail view

Press `Enter` on a card to open the session. The left column lists the session and its subagents, the right column shows the selected item's details and full activity, most recent first: messages, tool calls, errors and prompts. `PgDn` goes back in time, `PgUp` towards the latest lines and `Home` back to the latest activity.

Finished subagents stay visible for 15 minutes; press `a` to show all of them (including older ones) or hide them again.

## Plan progress

When a session keeps a task list (the task list of the desktop app, or `TodoWrite` in the CLI), its card shows one line of progress under the context gauge:

```
■■■■□□ 3/6 ▶ Fix the reconnect test
```

Green squares are done, the yellow one is in progress, empty squares are still to do. Over 12 steps only the count is shown. The detail view of the session lists every step with `✓`, `▶` or `·`.

When every step is done, the line reads `✓ plan done`. It goes away as soon as you send the session a new request, and comes back with the next task list.

### superpowers plans

When a session executes a plan with the [superpowers](https://github.com/obra/superpowers) *subagent-driven-development* skill, the detail view adds a **SDD plan** section built from the skill's ledger. For each task of the plan it shows:

- `·` not started yet;
- `▶ implementing`, with how long ago the implementing subagent last wrote;
- `▶ fix round 1/5` while review fixes are being made;
- `✓` done, with the review result (`review clean`) and the number of minor remarks deferred to the end.

If the session has no task list, the card shows the ledger's progress instead.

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

## Options

| Option | Effect |
| --- | --- |
| `--claude-dir <path>` | `.claude` folder to watch (otherwise `CCMIRU_CLAUDE_DIR`, `CLAUDE_CONFIG_DIR`, the Windows `.claude` under WSL, then `~/.claude`) |
| `--all` | show every open session, not only active ones |
| `--no-oauth` | do not query the usage API (see [Usage limits](Usage-Limits.md)) |
| `--no-update-check` | do not check GitHub for a new version at startup (or set `CCMIRU_NO_UPDATE_CHECK=1`) |
| `--tick <ms>` | refresh interval, 1000 by default (minimum 200) |
| `--dump` | print a text snapshot and exit |
| `--frame 120x40` | print a rendering of the interface and exit |
| `-h`, `--help` | show the help |
| `-V`, `--version` | show the version |

## Commands

| Command | Effect |
| --- | --- |
| `ccmiru update` | install the latest release, after a confirmation (see [Installation](Installation.md#updating)) |
| `ccmiru update -y` | same, without the question |

## Examples

```bash
# watch another Claude Code profile
ccmiru --claude-dir ~/work/.claude

# show all open sessions from the start
ccmiru --all

# refresh twice per second
ccmiru --tick 500

# do not call the usage API
ccmiru --no-oauth

# one-shot text snapshot (waits up to 20 s for the first OAuth answer, 10 s for the version check)
ccmiru --dump

# render the interface at a given size, without colours
ccmiru --frame 120x40
```

`--dump` and `--frame` are useful in scripts, in a status line, or to check what ccmiru sees without opening the TUI.
