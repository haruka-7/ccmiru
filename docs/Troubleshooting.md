# Troubleshooting

## The grid is empty

- A session is only shown if it is **active**: working, with a running subagent, or changed in the last **10 minutes**. Press `t` (or start with `--all`) to show every open session.
- Check that ccmiru watches the right `.claude` folder: `--claude-dir <path>`, `CCMIRU_CLAUDE_DIR`, `CLAUDE_CONFIG_DIR`. The folder must contain `projects/` or `sessions/`.
- Under WSL, ccmiru looks for the Windows `.claude` under `/mnt/c/Users/*`. If several Windows profiles exist, it picks the one whose `sessions/` changed most recently; pass `--claude-dir` to choose explicitly.
- Start a Claude Code session or send it a message: the dashboard reads what Claude Code writes, so there is nothing to show until a session has produced activity.

## ccmiru refuses to start

`<path> does not look like a .claude folder (no projects/ or sessions/)` means the selected folder is not a Claude Code config folder. Point `--claude-dir` at the folder that contains `projects/` and `sessions/` (usually `~/.claude`).

## The usage gauges stay empty

- The 5-hour / 7-day limits only exist for **Pro and Max** subscriptions. With an API key there is nothing to display.
- `curl` must be installed for the default OAuth source. On Windows, ccmiru uses `curl.exe`.
- If `.credentials.json` is missing, unreadable, or has no OAuth token (API-key login), the OAuth source cannot work.
- An expired token gives an explicit message; Claude Code renews it on the next request from a session.
- The endpoint is undocumented and may change. As a fallback, use the [status line method](Usage-Limits.md#2-status-line-documented-method), or run with `--no-oauth` if you only want the local source.
- On a corporate proxy, the Windows build passes `--ssl-no-revoke` to `curl`, but a proxy may still block the request.

Typical messages:

| Message | Meaning |
| --- | --- |
| `curl not found` | `curl` is not installed or not in `PATH` |
| `no OAuth token (API key login?)` | the stored credentials are not an OAuth token |
| `OAuth token expired` | Claude Code must renew the token first |
| `HTTP 401` / `403: token rejected` | the token was rejected |
| `HTTP 429: too many requests` | rate limited; retried after 5 minutes |
| `no OAuth response within the timeout` | the request took longer than 15 seconds |
| `credentials unreadable` / `credentials: invalid JSON` | `.credentials.json` is missing or malformed |
| `network: …` | `curl` could not reach `api.anthropic.com` |

## A session is shown as `stopped`

`stopped` means the process id recorded in `sessions/<pid>.json` is no longer running (ccmiru only reads the PID, it never signals the process). The card remains visible because the session file is still there; stopped sessions are sorted last.

## The plan progress line is missing

- The line only appears when the session keeps a task list (`update_plan` in the desktop app, `TodoWrite` in the CLI). A session that never created one has nothing to show.
- On a first load ccmiru reads only the last 8 MB of a very large transcript. A task list created before that point shows up at its next update.
- The **SDD plan** section needs `.superpowers/sdd/<plan>/progress.md` in the session's working directory, written after the session started. Under WSL, the Windows working directory must be reachable under `/mnt/<drive>/`.
- Task titles come from the plan file named in `plan-path`. If that file cannot be found from the working directory or one of its parents, tasks are listed as `Task N` only.

## `Esc` closes ccmiru

From the grid, `Esc` quits. In the detail view, `Esc` goes back to the grid. Use `q` or `Ctrl+C` to quit from anywhere.

## Language

The interface and the documentation are in English. Translations of the documentation are welcome.

## Does ccmiru send my data anywhere?

No, except the optional OAuth usage request to `api.anthropic.com` described in [Usage limits](Usage-Limits.md). Everything else is read locally. Use `--no-oauth` to disable the request entirely. ccmiru never writes to `.claude`, never installs a hook and never stops a process.

## ccmiru uses too much CPU

The default refresh interval is 1 second. Increase it with `--tick`, for example `--tick 2000` (the minimum accepted value is 200 ms). Transcripts are read incrementally, so a long session is not re-read from the beginning at every tick.

## Reporting a bug

Open an issue at <https://github.com/haruka-7/ccmiru/issues> and include:

- your OS (Linux, Windows, WSL) and the ccmiru version (`ccmiru --version`);
- the output of `ccmiru --dump` if possible (remove anything private first);
- what you expected and what happened.
