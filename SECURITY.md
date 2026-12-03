# Security policy

## Supported versions

| Version | Supported |
| --- | --- |
| 0.1.x (latest release) | ✅ |
| older | ❌ |

Only the latest published release receives security fixes.

## Reporting a vulnerability

Please **do not open a public issue** and do not disclose the details publicly before a fix is available.

Preferred channel: **GitHub private vulnerability reporting**

<https://github.com/haruka-7/ccmiru/security/advisories/new>

Alternative: email **haruka@memcat.eu** with `ccmiru security` in the subject.

Please include:

- the ccmiru version (`ccmiru --version`) and your OS (Linux, Windows, WSL);
- the affected feature, option or file;
- steps to reproduce, or a proof of concept;
- the impact you think it has.

## What to expect

- An acknowledgement within 7 days (best effort, single maintainer).
- An assessment, and if the report is confirmed, a fix in a patch release.
- Coordinated disclosure: the advisory is published once a fixed version is available.
- Credit in the advisory, unless you prefer to stay anonymous.

There is no bug bounty.

## Scope

ccmiru runs as your user and reads Claude Code's local files without modifying them. Reports are especially welcome for:

- exposure of the OAuth token (in a log, the process list, a file, or to a host other than `api.anthropic.com`);
- command execution or argument injection, for example through the content of a transcript or session file;
- path traversal, or reading/writing files outside the watched `.claude` folder;
- affecting Claude Code processes (ccmiru must never stop, kill or signal them);
- unintended network requests, or telemetry;
- denial of service caused by crafted transcript files (crash loop, unbounded memory or CPU).

Out of scope:

- vulnerabilities in Claude Code itself, the Anthropic API, `ratatui` or other dependencies: report them upstream (tell us if ccmiru makes them exploitable);
- the undocumented usage endpoint changing, rate-limiting or being unavailable;
- issues that require an already compromised account, a malicious local user, or root;
- UI glitches, feature requests, and hardening suggestions without a concrete impact.

## Security model

- ccmiru reads the `.claude` folder **read-only**. It never writes there, installs no hook and starts no server or listening port.
- It runs with your user's privileges and does not try to elevate them.
- The only network request is the optional `GET https://api.anthropic.com/api/oauth/usage`, using the token already stored by Claude Code in `.credentials.json`.
- The token is passed to `curl` through standard input, so it does not appear in the process list. It is never displayed, logged or written by ccmiru.
- `--no-oauth` disables the network request entirely.
- Process checks are read-only: ccmiru never stops, kills or signals a Claude Code process.
- No telemetry, analytics or update check is sent anywhere.
