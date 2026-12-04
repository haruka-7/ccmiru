#!/usr/bin/env python3
"""Génère un faux dossier `.claude` pour les captures d'écran du README.

    python3 demo/fixtures.py /tmp/ccmiru-demo/.claude            # instantané
    python3 demo/fixtures.py /tmp/ccmiru-demo/.claude --live 40  # + activité pendant 40 s

Toutes les sessions, projets et messages sont inventés.
"""

import atexit
import json
import os
import shutil
import subprocess
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path

OPUS = "claude-opus-5-5"
SONNET = "claude-sonnet-5-5"
HAIKU = "claude-haiku-5-5"

# Sessions whose PID is still running are shown as active by ccmiru. Keep a few
# harmless processes alive while the demo runs, then stop them on exit.
_dummies = []


def dummy_pid():
    proc = subprocess.Popen(
        [sys.executable, "-c", "import time; time.sleep(3600)"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    _dummies.append(proc)
    return proc.pid


@atexit.register
def _stop_dummies():
    for proc in _dummies:
        if proc.poll() is None:
            proc.terminate()


def iso(t):
    return t.astimezone(timezone.utc).isoformat().replace("+00:00", "Z")


def slug(path):
    return "".join(c if c.isalnum() else "-" for c in path)


class Transcript:
    def __init__(self, path, branch, model, ctx, out0=0, t0=None):
        self.path, self.branch, self.model, self.ctx, self.n, self.last = path, branch, model, ctx, 0, None
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("")
        if out0:
            # Historique plus ancien : compte dans les tokens sans ajouter de ligne d'activité.
            self._assistant(t0, [], out0)

    def _write(self, obj):
        with self.path.open("a") as f:
            f.write(json.dumps(obj) + "\n")
        # L'heure du fichier suit le dernier événement, pour des « il y a … » réalistes.
        if "timestamp" in obj:
            self.last = datetime.fromisoformat(obj["timestamp"].replace("Z", "+00:00")).timestamp()
            os.utime(self.path, (self.last, self.last))

    def title(self, text):
        self._write({"type": "custom-title", "customTitle": text})

    def prompt(self, t, text):
        self._write({"type": "user", "timestamp": iso(t), "gitBranch": self.branch, "message": {"role": "user", "content": text}})

    def _assistant(self, t, content, out):
        self.n += 1
        self.ctx += out + 900
        usage = {"input_tokens": 4, "cache_read_input_tokens": self.ctx - 4, "cache_creation_input_tokens": 0, "output_tokens": out}
        msg = {"id": f"msg_{self.path.stem}_{self.n}", "model": self.model, "usage": usage, "content": content}
        self._write({"type": "assistant", "timestamp": iso(t), "gitBranch": self.branch, "message": msg})

    def text(self, t, text, out=2400):
        self._assistant(t, [{"type": "text", "text": text}], out)

    def tool(self, t, name, out=500, **inp):
        self._assistant(t, [{"type": "tool_use", "id": f"tu_{self.n}", "name": name, "input": inp}], out)

    def error(self, t, text):
        content = [{"type": "tool_result", "tool_use_id": f"tu_{self.n}", "is_error": True, "content": text}]
        self._write({"type": "user", "timestamp": iso(t), "gitBranch": self.branch, "message": {"role": "user", "content": content}})

    def event(self, t, ev):
        kind, *args = ev
        if kind == "tool":
            name, inp = args
            self.tool(t, name, **inp)
        elif kind == "text":
            self.text(t, args[0])
        elif kind == "error":
            self.error(t, args[0])
        elif kind == "prompt":
            self.prompt(t, args[0])


class Session:
    def __init__(self, root, pid, sid, cwd, branch, model, ctx, title, status, started, out0):
        self.root, self.pid, self.sid, self.cwd, self.status, self.started = root, pid, sid, cwd, status, started
        t0 = datetime.fromtimestamp(started / 1000, timezone.utc)
        self.tr = Transcript(root / "projects" / slug(cwd) / f"{sid}.jsonl", branch, model, ctx, out0, t0)
        self.tr.title(title)
        self.agents = {}
        self.save()

    def save(self):
        updated = time.time() if self.status == "busy" or self.tr.last is None else self.tr.last
        info = {
            "pid": self.pid, "sessionId": self.sid, "cwd": self.cwd, "status": self.status,
            "startedAt": self.started, "updatedAt": int(updated * 1000), "version": "demo", "pidDomain": "demo",
        }
        (self.root / "sessions" / f"{self.pid}.json").write_text(json.dumps(info))

    def agent(self, aid, kind, desc, finished=False):
        d = self.tr.path.with_suffix("") / "subagents"
        d.mkdir(parents=True, exist_ok=True)
        meta = {"agentType": kind, "description": desc, "finished": finished}
        meta_path = d / f"agent-{aid}.meta.json"
        meta_path.write_text(json.dumps(meta))
        tr = self.agents.get(aid) or Transcript(d / f"agent-{aid}.jsonl", self.tr.branch, HAIKU if kind == "Explore" else SONNET, 18_000)
        self.agents[aid] = tr
        if tr.last is not None and not finished:
            os.utime(meta_path, (tr.last, tr.last))
        return tr

    def finish(self, aid, kind, desc):
        self.agent(aid, kind, desc, finished=True)


def build(root):
    if root.exists():
        shutil.rmtree(root)
    (root / "sessions").mkdir(parents=True)
    now = datetime.now(timezone.utc)
    ago = lambda s: now - timedelta(seconds=s)
    started = int((now - timedelta(hours=2)).timestamp() * 1000)

    # 1. Migration d'API, très active, deux sous-agents.
    pay = Session(root, dummy_pid(), "5f0c1a2e-demo-0001", "/home/demo/dev/shop-api", "feature/payments", OPUS, 330_000,
                  "Migrate the payment API", "busy", started, 61_000)
    pay.tr.prompt(ago(900), "Migrate the payment client from the v1 REST API to the v2 SDK, keep the retry policy")
    pay.tr.tool(ago(860), "Agent", description="Find HTTP client calls", subagent_type="Explore")
    pay.tr.tool(ago(300), "Read", file_path="/home/demo/dev/shop-api/src/payment/client.ts")
    pay.tr.tool(ago(240), "Grep", pattern="fetchPayment", path="/home/demo/dev/shop-api/src")
    pay.tr.tool(ago(120), "Edit", file_path="/home/demo/dev/shop-api/src/payment/client.ts")
    pay.tr.text(ago(60), "The v2 SDK already retries on 429, so the custom backoff can go. Updating the tests next.")
    pay.tr.tool(ago(20), "Bash", command="npm test -- payment")
    ex = pay.agent("a1b2c3", "Explore", "Find HTTP client calls", finished=True)
    ex.prompt(ago(860), "List every place that calls the payment HTTP client")
    ex.tool(ago(850), "Grep", pattern="paymentClient\\.", path="/home/demo/dev/shop-api/src")
    ex.text(ago(840), "Found 7 call sites in 4 files.")
    up = pay.agent("d4e5f6", "general-purpose", "Update payment tests")
    up.prompt(ago(40), "Rewrite the payment tests for the v2 SDK mocks")
    up.tool(ago(30), "Read", file_path="/home/demo/dev/shop-api/test/payment.test.ts")
    up.tool(ago(10), "Edit", file_path="/home/demo/dev/shop-api/test/payment.test.ts")

    # 2. Revue de PR, au repos.
    rev = Session(root, dummy_pid(), "8b9d7e10-demo-0002", "/home/demo/dev/blog-engine", "main", SONNET, 140_000,
                  "Review PR #42", "idle", started, 6_400)
    rev.tr.prompt(ago(420), "Review PR #42 and check the cache invalidation fix")
    rev.tr.tool(ago(400), "Agent", description="Review the fix", subagent_type="code-reviewer")
    rev.tr.tool(ago(200), "Bash", command="cargo test cache::")
    rev.tr.text(ago(90), "## Verdict: ready to merge after one more test for the empty-cache case")
    cr = rev.agent("0a9b8c", "code-reviewer", "Review the fix", finished=True)
    cr.prompt(ago(400), "Review the diff of PR #42")
    cr.tool(ago(380), "Read", file_path="/home/demo/dev/blog-engine/src/cache.rs")
    cr.text(ago(300), "The fix covers the stale entry, but not an empty cache.")

    # 3. CI instable, deux agents en parallèle.
    ci = Session(root, dummy_pid(), "c3d4e5f6-demo-0003", "/home/demo/dev/rust-cli", "fix/ci-timeout", OPUS, 610_000,
                 "Fix the flaky CI job", "busy", started, 88_000)
    ci.tr.prompt(ago(600), "The integration job times out one run in five, find out why")
    # Liste de tâches tenue par la session, comme l'outil update_plan de l'app desktop.
    ci.tr.tool(ago(590), "mcp__ccd_turn__update_plan", items=[
        {"content": "Collect timings of the last 20 CI runs", "status": "completed"},
        {"content": "Find what slow runs have in common", "status": "in_progress"},
        {"content": "Fix the reconnect test", "status": "pending"},
        {"content": "Run the suite 50 times", "status": "pending"},
        {"content": "Open the pull request", "status": "pending"},
    ])
    ci.tr.tool(ago(500), "Bash", command="gh run list --workflow ci.yml --limit 20")
    ci.tr.tool(ago(150), "Agent", description="Compare slow and fast runs", subagent_type="Explore")
    ci.tr.tool(ago(140), "Agent", description="Bisect the slow test", subagent_type="general-purpose")
    ci.tr.error(ago(100), "Exit code 101: test net::tests::reconnect timed out after 60s")
    ci.tr.text(ago(30), "reconnect waits on a real DNS lookup; mocking the resolver should remove the flakiness.")
    cmp_ = ci.agent("11aa22", "Explore", "Compare slow and fast runs")
    cmp_.tool(ago(25), "Bash", command="gh run view 812 --log | grep -n 'reconnect'")
    bis = ci.agent("33bb44", "general-purpose", "Bisect the slow test")
    bis.tool(ago(15), "Bash", command="cargo test net::tests::reconnect -- --nocapture")

    # 4. Notes de version, au repos.
    docs = Session(root, dummy_pid(), "e7f8a9b0-demo-0004", "/home/demo/dev/docs-site", "release/2.4", HAIKU, 52_000,
                   "Write the 2.4 release notes", "idle", started, 3_100)
    docs.tr.prompt(ago(520), "Draft the 2.4 release notes from the merged PRs")
    docs.tr.tool(ago(500), "Bash", command="git log v2.3..HEAD --merges --oneline")
    docs.tr.tool(ago(380), "Write", file_path="/home/demo/dev/docs-site/content/releases/2.4.md")
    docs.tr.text(ago(300), "Draft written: 3 features, 9 fixes, 1 deprecation.")

    usage = {
        "updated_at": int(time.time() * 1000),
        "five_hour": {"used_percentage": 37, "resets_at": int(time.time()) + 2 * 3600 + 840},
        "seven_day": {"used_percentage": 18, "resets_at": int(time.time()) + 3 * 86400 + 5 * 3600},
    }
    (root / "ccmiru-usage.json").write_text(json.dumps(usage))
    return pay, rev, ci, docs, up, cmp_, bis


def live(seconds, pay, rev, ci, docs, up, cmp_, bis):
    """Rejoue une suite d'événements, une étape par seconde environ."""
    src = "/home/demo/dev/shop-api"
    steps = [
        (pay.tr, ("text", "Tests are running, meanwhile checking the webhook handler.")),
        (up, ("tool", "Bash", {"command": "npm test -- payment.test.ts"})),
        (bis, ("tool", "Edit", {"file_path": "/home/demo/dev/rust-cli/src/net/tests.rs"})),
        (cmp_, ("text", "Slow runs all hit the 8.8.8.8 fallback resolver.")),
        (ci.tr, ("tool", "Read", {"file_path": "/home/demo/dev/rust-cli/src/net/resolver.rs"})),
        (ci.tr, ("tool", "mcp__ccd_turn__update_plan", {"advance": True})),
        (up, ("text", "12 tests updated, all green.")),
        (pay.tr, ("tool", "Read", {"file_path": f"{src}/test/payment.test.ts"})),
        ("finish", (up, pay, "d4e5f6", "general-purpose", "Update payment tests")),
        (rev, "busy"),
        (rev.tr, ("prompt", "Add the missing test for the empty cache")),
        (rev.tr, ("tool", "Edit", {"file_path": "/home/demo/dev/blog-engine/src/cache.rs"})),
        (bis, ("tool", "Bash", {"command": "cargo test net:: -- --test-threads 1"})),
        ("finish", (cmp_, ci, "11aa22", "Explore", "Compare slow and fast runs")),
        (pay.tr, ("text", "Payment tests pass on the v2 SDK. Removing the old backoff helper.")),
        (pay.tr, ("tool", "Edit", {"file_path": f"{src}/src/payment/retry.ts"})),
        (rev.tr, ("tool", "Bash", {"command": "cargo test cache::"})),
        (ci.tr, ("tool", "Edit", {"file_path": "/home/demo/dev/rust-cli/src/net/resolver.rs"})),
        (ci.tr, ("tool", "mcp__ccd_turn__update_plan", {"advance": True})),
        (bis, ("text", "reconnect passes 50/50 runs with the mocked resolver.")),
        ("finish", (bis, ci, "33bb44", "general-purpose", "Bisect the slow test")),
        (rev.tr, ("text", "Test added and passing. PR #42 is ready.")),
        (rev, "idle"),
        (ci.tr, ("tool", "Bash", {"command": "cargo test"})),
        (pay.tr, ("tool", "Bash", {"command": "git diff --stat"})),
    ]
    end = time.time() + seconds
    i = 0
    while time.time() < end:
        target, ev = steps[i % len(steps)]
        now = datetime.now(timezone.utc)
        if target == "finish":
            _, sess, aid, kind, desc = ev
            sess.finish(aid, kind, desc)
        elif isinstance(target, Session):
            target.status = ev
            target.save()
        else:
            target.event(now, ev)
        for s in (pay, rev, ci, docs):
            if s.status == "busy":
                s.save()
        i += 1
        time.sleep(1.2)


if __name__ == "__main__":
    args = sys.argv[1:]
    root = Path(args[0]) if args and not args[0].startswith("--") else Path("/tmp/ccmiru-demo/.claude")
    built = build(root)
    if "--live" in args:
        live(float(args[args.index("--live") + 1]), *built)
