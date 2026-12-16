# Data sources

ccmiru reads the files that Claude Code already writes in its `.claude` folder. Everything is read-only. Transcripts are read incrementally: only the bytes added since the last pass are read again.

| File | Data used |
| --- | --- |
| `sessions/<pid>.json` | open sessions: PID, id, folder, name, status |
| `projects/<project>/<session>.jsonl` | transcript: model, tokens, branch, activity |
| `projects/<project>/<session>/subagents/agent-<id>.meta.json` | subagent type, description and completion |
| `projects/<project>/<session>/subagents/agent-<id>.jsonl` | subagent activity |

Since the format is undocumented, any unknown or missing field is ignored. A Claude Code update can therefore change what is displayed, or hide a section, but should never make ccmiru crash or modify anything.

## Sessions

The `sessions/<pid>.json` files describe the open sessions: process id, session id, working directory, name and status (`busy` or `idle`). ccmiru checks the PID read-only to decide whether a session is still running.

A session is **active** (shown in the grid by default) if:

- it is working (`working`), or
- one of its subagents is running, or
- it changed in the last 10 minutes.

`--all` or the `t` key shows every open session instead.

## Transcripts

The `projects/<project>/<session>.jsonl` files provide the model, token counts, git branch and activity lines. Project folders are named by replacing every non-alphanumeric character of the working directory with `-`: `C:\dev\mon-app` becomes `C--dev-mon-app`. ccmiru looks up the folder case-insensitively and falls back to searching every project folder for the session file.

## Subagents

Each subagent has a `.meta.json` file (type, description, completion) and a `.jsonl` transcript. Subagents are shown as:

| Symbol | Meaning |
| --- | --- |
| `●` | running |
| `◌` | idle for more than 2 minutes |
| `○` | finished |

Finished subagents remain visible for 15 minutes; the `a` key shows all of them.

## Task lists and plans

The task list of a session is rebuilt from its transcript, by replaying in order the calls to the tools that keep it:

| Tool | Effect |
| --- | --- |
| `update_plan` (desktop app) | `items` replaces the list; `advance` completes the current step and starts the next one; `done` and `start` mark steps by number |
| `wrap_up` (desktop app) | completes the current step |
| `TodoWrite` (CLI) | replaces the list |

On a first load, ccmiru only reads the last 8 MB of a very large transcript: a task list created before that point is not seen until the session updates it again.

The superpowers ledger is `.superpowers/sdd/<plan>/progress.md` in the session's working directory (converted to `/mnt/<drive>/…` under WSL for Windows sessions). ccmiru reads the most recent one, only if it was written after the session started, and takes the task titles from the plan file it points to (`plan-path`, relative to the repository root). The ledger lines it understands are `Task N: dispatched (… implementer <id> …)`, `Task N: fix round N/M`, `Task N: complete (…, review …)` and `Task N: minor (deferred): …`.

## Context window estimate

The transcript does not state the context window size, so ccmiru estimates it from the model name and the number of tokens already used:

- 1M tokens if the model name contains `[1m]`, starts with `claude-opus-5`, `claude-sonnet-5` or `claude-fable-5`, or if more than 200k tokens are already used;
- 200k tokens for Haiku models;
- 200k tokens otherwise.

The context gauge is therefore an estimate, not a value reported by Claude Code.

## What ccmiru does not do

- It does not write to `.claude`.
- It does not install hooks, run a server or open a port.
- It does not stop, kill or signal any Claude Code process.
- Apart from the optional OAuth usage request (see [Usage limits](Usage-Limits.md)), it makes no network call.
