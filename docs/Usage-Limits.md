# Usage limits

The header shows the **5-hour** and **7-day** usage of Pro and Max plans, as coloured gauges with their reset time. With an API key instead of a subscription, there is no such limit and the gauges stay empty.

ccmiru supports two sources and displays the most recent snapshot. The rest of the dashboard works exactly the same without them.

## 1. OAuth API (enabled by default)

Every 2 minutes, ccmiru calls:

```text
GET https://api.anthropic.com/api/oauth/usage
```

with the token already stored by Claude Code in `.credentials.json` (in the watched `.claude` folder). On failure it waits 5 minutes before retrying.

Details:

- The endpoint is undocumented and may change or disappear.
- The token is never displayed, logged or written anywhere. It is passed to `curl` through standard input, so it does not appear in the process list.
- `curl` must be installed. On Windows, ccmiru runs `curl.exe` with `--ssl-no-revoke`, because corporate proxies often break revocation checks.
- An expired OAuth token produces an explicit message; Claude Code renews it on the next request from a session.
- A 429 response is retried after 5 minutes.

Disable this source with `--no-oauth`:

```bash
ccmiru --no-oauth
```

## 2. Status line (documented method)

The status line command receives a `rate_limits` object on its standard input. For ccmiru to use it, the status line must write this block to `ccmiru-usage.json` in the Claude config folder (`$CLAUDE_CONFIG_DIR`, or `~/.claude`).

Example to add to a Node status line script, after parsing the JSON into `d`:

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

The file is only updated when a session renders its status line, so its snapshot can be older than the OAuth one; ccmiru always shows the most recent of the two.

Expected format:

```json
{
  "updated_at": 1796288400000,
  "five_hour": { "used_percentage": 42.4, "resets_at": 1796299200 },
  "seven_day": { "used_percentage": 11.0, "resets_at": 1796889600 }
}
```

`updated_at` is a Unix timestamp in milliseconds. `resets_at` is a Unix timestamp in seconds (milliseconds are tolerated). Either window may be `null`.

## Which numbers are shown?

- `five_hour`: percentage of the 5-hour window used, and when it resets.
- `seven_day`: percentage of the 7-day window used, and when it resets.

If neither source has data, no gauge is drawn. Nothing is estimated: ccmiru only displays what the API or the status line reported.

## Privacy

The OAuth source sends the token only to `api.anthropic.com`, in a header written to `curl`'s standard input. Nothing is sent anywhere else, and no credential is ever persisted by ccmiru. Use `--no-oauth` if you want ccmiru to make no network request at all.
