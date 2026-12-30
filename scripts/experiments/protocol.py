"""Exercise disposable CLI clients against a deterministic, loopback-only stub.
Run via observe.sh. Never log requests, transcripts, stderr, paths or identifiers.
"""
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Lock, Thread
import json
import os
import socket
import subprocess
import re

if (os.getenv("AGENTBASE_OFFLINE_FIXTURE") != "true"
        or [name for _, name in socket.if_nameindex()] != ["lo"]
        or Path.cwd() != Path("/work")):
    raise SystemExit("Use observe.sh with the isolated network and disposable filesystem.")


class Provider(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def respond(self, status, body, mime="application/json"):
        encoded = body.encode()
        self.send_response(status)
        self.send_header("content-type", mime)
        self.send_header("content-length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def do_GET(self):
        self.respond(404, "{}")

    def do_POST(self):
        # Match one synthetic marker only in offline fixtures. Never retain the body.
        body = self.rfile.read(int(self.headers.get("content-length", "0")))
        self.child = self.server.nested and b"ab-nested-instruction-448" in body
        del body
        path = self.path.split("?")[0]
        if path.endswith("/count_tokens"):
            self.respond(200, '{"input_tokens":10}')
            return
        if not path.endswith(("/messages", "/responses")):
            self.respond(404, "{}")
            return
        with self.server.guard:
            self.server.requests += 1
            self.request_number = self.server.requests
            self.first_child = self.child and not self.server.child_seen
            self.server.child_seen |= self.child
        if self.server.fail and self.request_number > 1:
            self.respond(400, json.dumps({
                "type": "error", "error": {"type": "invalid_request_error", "message": "Fixture failure"},
            }))
            return
        events = self.claude() if path.endswith("/messages") else self.codex()
        data = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events)
        self.respond(200, data, "text/event-stream")

    def claude(self):
        message = {"id": "msg_offline", "type": "message", "role": "assistant",
                   "model": "claude-sonnet-4-6", "content": [], "stop_reason": None,
                   "stop_sequence": None, "usage": {"input_tokens": 10, "output_tokens": 0}}
        nested = self.server.nested
        first = self.request_number == 1
        if self.server.tool and (first or self.first_child):
            tool = "Agent" if nested and first else "Read"
            params = ({"description": "Fixture", "subagent_type": "fixture",
                       "prompt": "Read the synthetic item."} if tool == "Agent"
                      else {"file_path": str(self.server.cwd / "item.txt")})
            payload = json.dumps(params)
            return [
                {"type": "message_start", "message": message},
                {"type": "content_block_start", "index": 0,
                 "content_block": {"type": "tool_use", "id": f"toolu_{self.request_number}",
                                   "name": tool, "input": {}}},
                {"type": "content_block_delta", "index": 0,
                 "delta": {"type": "input_json_delta", "partial_json": payload}},
                {"type": "content_block_stop", "index": 0},
                {"type": "message_delta", "delta": {"stop_reason": "tool_use", "stop_sequence": None},
                 "usage": {"output_tokens": 10}},
                {"type": "message_stop"},
            ]
        return [
            {"type": "message_start", "message": message},
            {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}},
            {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "done"}},
            {"type": "content_block_stop", "index": 0},
            {"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": None},
             "usage": {"output_tokens": 1}},
            {"type": "message_stop"},
        ]

    def codex(self):
        item = {"id": "msg_1", "type": "message", "role": "assistant", "status": "completed",
                "content": [{"type": "output_text", "text": "done", "annotations": []}]}
        if self.server.requests == 1 and self.server.tool:
            item = {"id": "fc_1", "type": "function_call", "name": "exec_command", "call_id": "call_1",
                    "arguments": json.dumps({"cmd": "/bin/sh ./fixture.sh"})}
        response = {"id": "resp_offline", "object": "response", "status": "completed",
                    "output": [item], "usage": {"input_tokens": 10, "output_tokens": 1, "total_tokens": 11}}
        if self.server.requests == 1 and self.server.tool:
            return [
                {"type": "response.created", "response": {"id": "resp_offline"}},
                {"type": "response.output_item.added", "output_index": 0, "item": item},
                {"type": "response.output_item.done", "output_index": 0, "item": item},
                {"type": "response.completed", "response": response},
            ]
        return [
            {"type": "response.created", "response": {"id": "resp_offline"}},
            {"type": "response.output_item.added", "output_index": 0, "item": {**item, "content": []}},
            {"type": "response.output_text.delta", "output_index": 0, "item_id": "msg_1",
             "content_index": 0, "delta": "done"},
            {"type": "response.output_item.done", "output_index": 0, "item": item},
            {"type": "response.completed", "response": response},
        ]


def worker(env, cwd, operation):
    request = {"version": 1, "action": "project", "project": str(cwd),
               "parent": str(cwd.parent), "operation": operation}
    data = subprocess.run(["agentbase-backend"], env=env, cwd=cwd, check=True, timeout=5,
                          input=json.dumps(request).encode(), capture_output=True)
    return json.loads(data.stdout)["data"]


def install_fixture(env, cwd):
    # Solely for this isolated synthetic CLI. No imported code, user settings or remote tools.
    private = Path(env["HOME"], ".skillhub")
    private.mkdir(mode=0o700)
    location = cwd.parent.stat()
    grant = {"path": str(cwd.parent), "identity": f"{location.st_dev}:{location.st_ino}", "tag": "a" * 64}
    (private / "agentbase-directories.json").write_text(json.dumps({"version": 1, "grants": [grant], "previous": None}))
    (private / "agentbase-directories.json").chmod(0o600)
    worker(env, cwd, {"type": "activityConsent", "enabled": True, "connections": True})
    names = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse",
             "PostToolUseFailure", "SessionEnd", "StopFailure", "SubagentStart", "SubagentStop"]
    handler = {"type": "command", "command": "/tools/agentbase-backend observe claude-hook --metadata-only"}
    return json.dumps({"hooks": {name: [{"hooks": [handler]}] for name in names}})


def probe(runtime, fail, name, hooks=False):
    home, cwd = Path("/work", name, "home"), Path("/work", name, "project")
    home.mkdir(parents=True, exist_ok=True)
    assert (cwd / ".git").is_file()
    env = {"HOME": str(home), "PATH": "/tools:/usr/bin", "LANG": "C.UTF-8", "CI": "1"}
    with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as server:
        server.fail = fail
        server.nested = name in {"nested", "nested-missing"}
        server.guard = Lock()
        server.child_seen = False
        server.cwd = cwd
        server.tool = runtime == "claude" or fail or name.endswith("repeat")
        (cwd / "fixture.sh").write_text("exit 7" if fail else "exit 0")
        if not fail and name != "nested-missing":
            (cwd / "item.txt").write_text("synthetic item")
        server.requests = 0
        Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}"
        if runtime == "codex":
            env["CODEX_HOME"] = str(home / ".codex")
            Path(env["CODEX_HOME"]).mkdir()
            Path(env["CODEX_HOME"], "config.toml").write_text(f'''
model_provider = "fixture"
model = "gpt-5.4"
[analytics]
enabled = false
[model_providers.fixture]
name = "fixture"
base_url = "{url}/v1"
wire_api = "responses"
request_max_retries = 0
stream_max_retries = 0
''')
            cmd = ["codex", "exec", "--json", "--ephemeral", "--skip-git-repo-check",
                   "--sandbox", "read-only", "--ignore-rules", "Synthetic protocol check"]
        else:
            env.update(ANTHROPIC_BASE_URL=url, ANTHROPIC_API_KEY="fixture",
                       CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1")
            allowed = "Agent,Read" if server.nested else "Read"
            cmd = ["claude", "--bare", "--no-session-persistence", "--strict-mcp-config",
                   "--tools", allowed, "--allowedTools", allowed,
                   "--model", "claude-sonnet-4-6", "--output-format", "stream-json", "--verbose",
                   "--system-prompt", "Offline protocol test", "-p", "Synthetic protocol check"]
        if hooks:
            cmd.remove("--bare")
            cmd += ["--settings", install_fixture(env, cwd)]
            if server.nested:
                cmd += ["--agents", json.dumps({"fixture": {
                    "description": "Offline fixture", "prompt": "Only read the synthetic file. ab-nested-instruction-448",
                    "tools": ["Read"],
                }})]
        try:
            proc = subprocess.run(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                  stdin=subprocess.DEVNULL, timeout=18, check=False)
        finally:
            server.shutdown()
        rows = [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]
        if proc.returncode != int(fail) or server.requests == 0:
            raise RuntimeError("Unexpected CLI outcome or offline provider not used")
        if hooks:
            activity = worker(env, cwd, {"type": "activity"})
            # Validate exact parentage before replacing all IDs with a child flag.
            sessions = [r["event"]["session"] for r in activity["entries"]]
            roots = {s["id"] for s in sessions if s["parentId"] is None}
            children = {s["id"] for s in sessions if s["parentId"] is not None}
            assert len(roots) == 1 and roots.isdisjoint(children)
            assert len(children) == int(server.nested) and server.child_seen == server.nested
            assert all(s["parentId"] in roots for s in sessions if s["id"] in children)
            return [{"kind": r["event"]["kind"], "outcome": r["event"]["outcome"],
                     "tool": r["event"]["tool"], "child": r["event"]["session"]["parentId"] is not None}
                    for r in reversed(activity["entries"])]
        records, native_id = redact(runtime, name, rows)
        return dict(runtime=runtime, case=name, exit=proc.returncode, records=records), native_id


def redact(runtime, name, rows):
    """Copy only a known subset of the wire format, substituting stable IDs."""
    output = []
    sessions = set()
    items = {}
    for r in rows:
        kind = r["type"]
        if runtime == "codex":
            if kind == "thread.started":
                sessions.add(r["thread_id"])
                output.append({"type": kind, "thread_id": name})
            elif kind in {"turn.started", "turn.completed", "turn.failed", "error"}:
                output.append({"type": kind})
            elif kind in {"item.started", "item.completed"}:
                raw = r["item"]
                if raw["type"] not in {"command_execution", "error", "agent_message"}:
                    raise RuntimeError("Unexpected item type")
                item = {"type": raw["type"], "id": items.setdefault(raw["id"], f"i{len(items)}")}
                if raw["type"] == "command_execution":
                    if raw["status"] not in {"in_progress", "completed", "failed"}:
                        raise RuntimeError("Unknown command status")
                    item["status"] = raw["status"]
                    if type(raw.get("exit_code")) is int:
                        item["exit_code"] = raw["exit_code"]
                output.append({"type": kind, "item": item})
        else:
            if kind == "system" and r.get("subtype") == "init":
                sessions.add(r["session_id"])
                output.append({"type": kind, "subtype": "init", "session_id": name})
            elif kind in {"assistant", "user"}:
                sessions.add(r["session_id"])
                for block in r["message"]["content"]:
                    if block["type"] == "tool_use" and block["name"] == "Read":
                        items[block["id"]] = "read"
                        safe = {"type": "tool_use", "name": "Read", "id": "read"}
                    elif block["type"] == "tool_result":
                        safe = {"type": "tool_result", "tool_use_id": items[block["tool_use_id"]]}
                        if "is_error" in block:
                            safe["is_error"] = bool(block["is_error"])
                    else:
                        continue
                    output.append({"type": kind, "session_id": name, "message": {"content": [safe]}})
            elif kind == "result":
                sessions.add(r["session_id"])
                if r.get("subtype") not in {"success", "error_during_execution", "error_max_turns"}:
                    raise RuntimeError("Unexpected result subtype")
                output.append({"type": kind, "session_id": name, "subtype": r["subtype"],
                               "is_error": bool(r["is_error"])})
    if len(sessions) != 1 or not all(sessions):
        raise RuntimeError("Session missing or ambiguous")
    return output, sessions.pop()


def git(*args):
    subprocess.run(["git", "-C", "/work/base", *args], check=True,
                   stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


Path("/work/base").mkdir()
Path("/work/home").mkdir()
git("init", "-q", "-b", "main")
git("-c", "user.name=Offline", "-c", "user.email=fixture@example.invalid",
    "commit", "--allow-empty", "-qm", "Fixture")
if Path("/tools/agentbase-backend").exists():
    result = {}
    for label in ("ok", "fail", "nested", "nested-missing"):
        git("worktree", "add", "-q", "-b", label, f"/work/{label}/project")
        result[label] = probe("claude", label == "fail", label, hooks=True)
    for label, entries in result.items():
        # Compare within each session. Independent handler processes can interleave.
        parent = [e for e in entries if not e["child"]]
        child = [e for e in entries if e["child"]]
        primary = ["started", "turnStarted", "toolStarted", "toolResult"]
        parent_kinds = [e["kind"] for e in parent]
        allowed = [primary + ["ended"]]
        if label == "fail":
            # StopFailure was not always delivered before the CLI exited.
            allowed.append(primary + ["error", "ended"])
        if child:
            allowed.append(primary + ["turnStarted", "ended"])
            assert [e["kind"] for e in child] == ["started", "toolStarted", "toolResult", "ended"]
            assert parent[2]["tool"] == parent[3]["tool"] == "agent"
            assert parent[3]["outcome"] == "succeeded"
            assert child[-1]["outcome"] == "unknown"
        assert parent_kinds in allowed and parent[-1]["outcome"] == "unknown", (label, entries)
        start, end = child[1:3] if child else parent[2:4]
        assert start["tool"] == end["tool"] == "read"
        assert end["outcome"] == ("failed" if label in {"fail", "nested-missing"} else "succeeded")
    print(json.dumps(result, indent=2))
    raise SystemExit(0)

versions = {}
cases = []
for client in ("codex", "claude"):
    version = subprocess.check_output([client, "--version"], stderr=subprocess.DEVNULL, timeout=5)
    versions[client] = re.search(rb"\d+\.\d+\.\d+", version)[0].decode()
    for label in ("ok", "fail", "repeat", "fail-repeat"):
        name = f"{client}-{label}"
        git("worktree", "add", "-q", "-b", name, f"/work/{name}/project")
        cases.append((client, label.startswith("fail"), name))
runs = [probe(*case) for case in cases if not case[2].endswith("repeat")]
with ThreadPoolExecutor(max_workers=4) as pool:
    pending = [pool.submit(probe, *case) for case in cases if case[2].endswith("repeat")]
    runs.extend(f.result() for f in pending)
if len({session for _, session in runs}) != len(runs):
    raise RuntimeError("Repeated native ID across different launches")
print(json.dumps({"versions": versions, "runs": [r for r, _ in runs]}, indent=2))
