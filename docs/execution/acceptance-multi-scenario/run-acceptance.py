#!/usr/bin/env python3
"""Seed and inspect a private real daemon, plus drive its built browser renderer using CDP."""
import argparse
from contextlib import closing, contextmanager
from datetime import datetime, timezone
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shlex
import shutil
import sqlite3
import socket
import subprocess
import sys
import uuid

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[3]
PEER = Path(__file__).with_name("local-peer.py")
PREVIEW = ROOT / "docs/execution/workspace-dock-preview/verify-preview.py"
spec = importlib.util.spec_from_file_location("acceptance_dock_fixture", PREVIEW)
bridge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bridge)

GOALS = {
    "CODE-01": "修复订单金额舍入，保留回归证据",
    "CODE-02": "检查补丁与固定命令结果，记录失败时的回退条件",
    "DATA-01": "冻结月度退款 CSV，核对列和汇总金额",
    "DATA-02": "核对报表缺列及行数异常，记录阻塞原因",
    "REC-01": "核对发送回执丢失后重启是否重复派发",
    "REC-02": "核对审批恢复能否找回已确认连接和原始事件",
}


def save(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
    process.wait(timeout=5)


@contextmanager
def daemon(binary, runtime, log):
    with log.open("wb") as stream:
        process = subprocess.Popen([str(binary)], env={**os.environ, "BATON_RUNTIME_DIR": str(runtime)},
                                   stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT)
        try:
            bridge.wait_for(lambda: bridge.result(runtime, "system.snapshot"), lambda row: row["api_version"] == 1)
            yield
        finally:
            stop(process)


@contextmanager
def chrome(playwright, binary, profile, log):
    with log.open("wb") as stream:
        process = subprocess.Popen([str(binary), "--remote-debugging-port=0", f"--user-data-dir={profile}",
                                    "--disable-gpu", "--disable-background-networking",
                                    "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows",
                                    "about:blank"], stdin=subprocess.DEVNULL, stdout=stream, stderr=subprocess.STDOUT)
        try:
            port_file = profile / "DevToolsActivePort"
            port = bridge.wait_for(lambda: int(port_file.read_text().splitlines()[0]), lambda value: value > 0)
            browser = playwright.chromium.connect_over_cdp(f"http://127.0.0.1:{port}")
            try:
                yield browser
            finally:
                browser.close()
        finally:
            stop(process)


def launcher(path, call):
    # The executable needs no arguments or credentials in the managed profile.
    peer = path.parent / PEER.name
    code = f"import runpy; p=runpy.run_path({str(peer)!r}); p[{call[0]!r}]({call[1]})"
    path.write_text(f"#!/bin/sh\nexec {shlex.quote(sys.executable)} -I -c {shlex.quote(code)} \"$@\"\n")
    path.chmod(0o700)


def git(directory, *args):
    env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1", GIT_TERMINAL_PROMPT="0")
    return subprocess.check_output(["git", "-C", str(directory), "-c", "core.hooksPath=/dev/null",
                                    "-c", "init.templateDir=", "-c", "user.name=AgentBaton fixture",
                                    "-c", "user.email=fixture@example.invalid",
                                    *args], env=env, text=True).strip()


def cli(baton, runtime, *args):
    result = subprocess.run([str(baton), *args], env={**os.environ, "BATON_RUNTIME_DIR": str(runtime)},
                            text=True, capture_output=True, check=False, timeout=15)
    assert result.returncode == 0, (args[0:2], result.stderr, result.stdout)
    return json.loads(result.stdout)["result"]


def approval(runtime, method, params, kind, key, revision=None):
    proposal = bridge.result(runtime, method, params, key=key, revision=revision)
    assert proposal["kind"] == kind, proposal["kind"]
    receipt = bridge.result(runtime, "approvals.finalize", {"proposal_id": proposal["id"]},
                            key=f"confirm:{key}", revision=proposal["revision"])
    return receipt, proposal


def seed(baton, runtime):
    projects, tasks, roots = {}, {}, {}
    for prefix in ("CODE", "DATA", "REC"):
        path = runtime / prefix.lower()
        path.mkdir(mode=0o700)
        (path / "input.txt").write_text(f"Generated {prefix} fixture\n")
        if prefix == "CODE":
            (path / "review-note.txt").write_text("验收清单包含源码、回归检查和产物摘要。\n")
        if prefix == "DATA":
            (path / "refunds.csv").write_text("id,amount\n001,10.00\n002,25.00\n")
            (path / "missing-column.csv").write_text("id\n001\n")
        git(path, "init", "--initial-branch=main", "-q")
        git(path, "add", ".")
        git(path, "commit", "-qm", "Generate isolated acceptance inputs")
        roots[prefix] = path
        projects[prefix] = cli(baton, runtime, "projects", "import", str(path), f"Acceptance {prefix}", f"project-{prefix}")
    for code, goal in GOALS.items():
        project = projects[code.split("-")[0]]["id"]
        args = ("tasks", "create", project, f"[{code}] {goal}", f"task-{code}")
        tasks[code] = cli(baton, runtime, *args)
        assert cli(baton, runtime, *args) == tasks[code]
    return projects, tasks, roots


def recovery_binding(choice, key):
    request = choice["request"]
    return {"kind": "managed_mcp", "request_key": key, "preview_digest": choice["expected_preview_digest"],
            "base_connection_id": request["base_connection_id"], "base_connection_revision": request["expected_base_revision"],
            "operation": request["operation"]}


def create_profiles(runtime, roots):
    base_exe, policy = runtime / "generated-codex", runtime / "policy.toml"
    launcher(base_exe, ("serve_codex", ""))
    policy.write_text("sandbox_mode='read-only'\napproval_policy='untrusted'\n")
    base, _ = approval(runtime, "connections.propose", {"name": "Acceptance local Codex peer", "provider": "codex",
                      "executable": str(base_exe), "arguments": [], "configuration_source": str(policy)},
                      "connection", "create-base")
    def ready(connection_id):
        return bridge.wait_for(lambda: next(c for c in bridge.result(runtime, "connections.list")
                               if c["id"] == connection_id), lambda c: c["probe_state"] == "ready")

    # A finalized connection can be wrapped by the daemon receipt.
    base = ready((base.get("connection") or base)["id"])
    profiles = {}
    for kind, skill, content, tool in (
        ("notes", "regression-checklist", "回归清单已读取：源码、测试和产物。", "read_note"),
        ("ledger", "csv-reconciliation", "对账说明已读取：校验金额列及合计。", "summarize_ledger"),
    ):
        folder = runtime / skill
        folder.mkdir(mode=0o700)
        skill_path = folder / "SKILL.md"
        skill_path.write_text(f"---\nname: {skill}\ndescription: Generated acceptance instructions\n---\n验收输出：{content}\n")
        skill_request = {"base_connection_id": base["id"], "expected_base_revision": base["revision"],
                         "new_name": f"Acceptance Skill {skill}", "operation": "replace", "skill_folder": str(folder)}
        prev = bridge.result(runtime, "managed_skills.preview", skill_request)
        assert prev["instruction"] == skill_path.read_text()
        skill_choice = {"request": skill_request, "expected_preview_digest": prev["preview_digest"]}
        skill_receipt, _ = approval(runtime, "managed_skills.propose", skill_choice, "managed_skill", f"skill-{kind}")
        derived = ready(skill_receipt["connection"]["id"])
        server = runtime / f"mcp-{kind}"
        source = roots["CODE"] / "review-note.txt" if kind == "notes" else roots["DATA"] / "refunds.csv"
        launcher(server, ("serve_mcp", f"{kind!r}, {str(source)!r}"))
        mcp_request = {"base_connection_id": derived["id"], "expected_base_revision": derived["revision"],
                       "new_name": f"Acceptance MCP {kind}", "operation": "replace",
                       "server": {"name": f"local_{kind}", "executable": str(server), "enabled_tools": [tool]}}
        previous = bridge.result(runtime, "managed_mcps.preview", mcp_request)
        choice = {"request": mcp_request, "expected_preview_digest": previous["preview_digest"]}
        key = str(uuid.uuid4())
        binding = recovery_binding(choice, key)
        proposal = bridge.result(runtime, "managed_mcps.propose", choice, key=key)
        assert proposal["kind"] == "managed_mcp"
        unresolved = bridge.result(runtime, "managed_creations.status", binding)
        assert unresolved["state"] == "unresolved" and unresolved["connection"] is None
        receipt = bridge.result(runtime, "approvals.finalize", {"proposal_id": proposal["id"]},
                                key=f"confirm:{key}", revision=proposal["revision"])
        final = ready(receipt["connection"]["id"])
        assert receipt["profile"]["runtime_used"] is None
        profiles[kind] = {"connection": final["id"], "skill_connection": derived["id"], "skill": skill,
                          "expected_output": content, "tool": tool, "server": str(server),
                          "server_sha256": sha(server), "proposal": proposal["id"], "proposal_revision": proposal["revision"],
                          "selection": choice, "recovery_binding": binding}
    return profiles


def abandon_profile(runtime, profile):
    request = {**profile["selection"]["request"], "new_name": "Acceptance abandoned MCP"}
    preview = bridge.result(runtime, "managed_mcps.preview", request)
    choice = {"request": request, "expected_preview_digest": preview["preview_digest"]}
    key = str(uuid.uuid4())
    binding = recovery_binding(choice, key)
    proposal = bridge.result(runtime, "managed_mcps.propose", choice, key=key)
    assert proposal["kind"] == "managed_mcp"
    assert bridge.result(runtime, "managed_creations.status", binding)["state"] == "unresolved"
    marker = {**binding, "entry_id": str(uuid.uuid4()),
              "created_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")}
    abandoned = bridge.result(runtime, "managed_creations.abandon", marker)
    assert abandoned["state"] == "abandoned" and abandoned["connection"] is None
    return {"binding": binding, "proposal_id": proposal["id"], "choice": choice}



def cdp_probe(browser, runtime, dist, output, tasks, profiles, checkpoint, recovery_binding_for_browser=None):
    with bridge.fixture.serve(dist) as url, browser.new_context(viewport={"width": 1360, "height": 900}) as context:
        observed = set()
        bridge.fixture.install(context, url, runtime, observed, {"value": False}, "en")
        if recovery_binding_for_browser:
            marker = {**recovery_binding_for_browser, "entry_id": str(uuid.uuid4()),
                      "created_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")}
            pending = [marker]

            def recovery_route(route):
                body = route.request.post_data_json if route.request.method == "POST" else {}
                if body.get("command") == "client_recovery_list":
                    result = {"entries": pending}
                elif body.get("command") == "client_recovery_get" and body.get("args") == {"entryId": marker["entry_id"]} and pending:
                    result = bridge.result(runtime, "managed_creations.get", marker)
                    result.pop("proof", None)
                    assert result["state"] == "confirmed"
                    pending.clear()
                else:
                    return route.fallback()
                route.fulfill(status=200, json={"result": result, "warnings": []})

            context.route(url + "/__fixture_read", recovery_route)
        page = context.new_page()
        page.set_default_timeout(6000)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(url + "/#workspace-preview")
        expect(page.get_by_test_id("task-card")).to_have_count(len(tasks))
        page.screenshot(path=output / f"{checkpoint}-home.png")
        for case in GOALS:
            card = page.locator(f'[data-testid="task-card"][data-task-id="{tasks[case]["id"]}"]')
            card.click()
            thread = page.get_by_test_id("task-thread")
            expect(thread).to_have_attribute("data-task-id", tasks[case]["id"])
            expect(thread.get_by_role("heading", name=tasks[case]["goal"], exact=True)).to_be_visible()
            if checkpoint == "after" and case in ("CODE-01", "DATA-01", "REC-01"):
                kind = "ledger" if case == "DATA-01" else "notes"
                expect(thread.get_by_text(profiles[kind]["expected_output"], exact=True)).to_be_visible()
            page.screenshot(path=output / f"{checkpoint}-{case}.png")
            thread.get_by_role("tab", name="Artifacts", exact=True).click()
            expect(thread.get_by_role("tab", name="Artifacts", exact=True)).to_have_attribute("aria-selected", "true")
            thread.get_by_role("tab", name="Details", exact=True).click()
            expect(thread.get_by_role("tabpanel")).to_be_visible()
            thread.get_by_role("button", name="Back to tasks").click()
        dock = page.get_by_role("navigation", name="Workspace tools")
        dock.get_by_role("button", name="Capabilities").click()
        capabilities = page.get_by_role("dialog", name="Capabilities")
        capabilities.get_by_role("button", name="Skills", exact=True).click()
        expect(capabilities.get_by_text("regression-checklist", exact=True).first).to_be_visible()
        capabilities.get_by_role("button", name="MCP", exact=True).click()
        expect(capabilities.get_by_text("local_ledger", exact=True)).to_be_visible()
        page.screenshot(path=output / f"{checkpoint}-managed-mcp.png")
        dock.get_by_role("button", name="History").click()
        history = page.get_by_role("dialog", name="History")
        history.get_by_label("Event type").select_option("capabilities")
        expect(history.get_by_text("Managed MCP connection recorded", exact=True).first).to_be_visible()
        if recovery_binding_for_browser:
            dock.get_by_role("button", name="Configuration").click()
            recovery = page.get_by_role("dialog", name="Configuration")
            recovery.get_by_role("button", name="Recovery", exact=True).click()
            recovery.get_by_role("button", name="Check original result", exact=True).click()
            expect(recovery.get_by_role("heading", name="Connection creation confirmed")).to_be_visible()
            expect(recovery.get_by_text(f"Acceptance MCP notes · {profiles['notes']['connection']}")).to_be_visible()
            page.screenshot(path=output / "after-recovery-confirmed.png")
        assert not errors, errors
        return len(observed)


def send_without_reply(runtime, params, key, revision, observe_completion):
    request = {"api_version": 1, "request_id": str(uuid.uuid4()),
               "token": (runtime / "session.token").read_text().strip(), "method": "sessions.send",
               "params": params, "idempotency_key": key, "expected_revision": revision}
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(5)
        stream.connect(str(runtime / "batond.sock"))
        stream.sendall(json.dumps(request).encode() + b"\n")
        # Keep the request stream open until an independent read observes completion.
        # Close without receiving the original response.
        return observe_completion()


def start_turn(runtime, projects, tasks, roots, case, profile):
    prefix = case.split("-")[0]
    project, task = projects[prefix], tasks[case]
    work = bridge.result(runtime, "workspaces.create", {"project_id": project["id"],
                         "expected_head": git(roots[prefix], "rev-parse", "HEAD")},
                         key=f"work-{case}", revision=project["revision"])
    grant, _ = approval(runtime, "grants.propose", {"project_id": project["id"], "workspace_id": work["id"],
                        "connection_id": profile["connection"], "max_attempts": 3, "max_concurrency": 1,
                        "max_duration_ms": 60000}, "grant", f"grant-{case}")
    create = {"task_id": task["id"], "workspace_id": work["id"], "connection_id": profile["connection"], "grant_id": grant["id"]}
    session = bridge.result(runtime, "sessions.create", create, key=f"session-{case}", revision=task["revision"])
    current = lambda: bridge.result(runtime, "sessions.get", {"session_id": session["id"]})
    ready = bridge.wait_for(current, lambda row: row["state"] == "ready")
    params = {"session_id": session["id"], "text": f"{case} 执行已审阅的本地 Skill，检查 MCP 工具目录。"}
    key = str(uuid.uuid4())
    def completed():
        return bridge.wait_for(current, lambda row: row.get("turn_state") == "completed")

    if case == "REC-01":
        done = send_without_reply(runtime, params, key, ready["revision"], completed)
    else:
        bridge.result(runtime, "sessions.send", params, key=key, revision=ready["revision"])
        done = completed()
    receipt = None if case == "REC-01" else bridge.result(
        runtime, "sessions.send_receipt", params, key=key, revision=ready["revision"])["turn_id"]
    observed = json.loads((Path(work["root"]) / "fixture-observation-1.json").read_text())
    assert observed["skill"] == profile["skill"] and observed["fixture_output"] == profile["expected_output"]
    assert observed["tools"] == [profile["tool"]] and observed["model_tool_approval"] == "unsupported_-32601"
    history = bridge.result(runtime, "tasks.history", {"task_id": task["id"], "limit": 50})
    assert any(profile["expected_output"] in json.dumps(event, ensure_ascii=False) for event in history["events"])
    bridge.result(runtime, "sessions.cancel", {"session_id": session["id"]}, key=f"stop-{case}", revision=done["revision"])
    bridge.wait_for(current, lambda row: row["state"] == "stopped")
    return {"work": work["id"], "session": session["id"], "receipt": receipt,
            "params": params, "key": key, "original_revision": ready["revision"], "observation": observed}


def call_fixture_tool(profile):
    path = Path(profile["server"])
    assert sha(path) == profile["server_sha256"]
    rows = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {},
         "clientInfo": {"name": "fixture driver", "version": "1"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
        {"id": 3, "method": "tools/call", "params": {"name": profile["tool"], "arguments": {}}},
        {"id": 4, "method": "tools/call", "params": {"name": "outside_allowlist", "arguments": {}}},
    ]
    result = subprocess.run([str(path)], input="".join(json.dumps({"jsonrpc": "2.0", **row}) + "\n" for row in rows),
                            capture_output=True, text=True, timeout=10, check=True)
    init, listing, call, refused = [json.loads(line) for line in result.stdout.splitlines()]
    assert [init["id"], listing["id"], call["id"], refused["id"]] == [1, 2, 3, 4]
    assert [tool["name"] for tool in listing["result"]["tools"]] == [profile["tool"]]
    expected = {"read_note": "验收清单包含源码、回归检查和产物摘要。", "summarize_ledger": "月度退款样本：2 条，总金额 35.00 元。"}
    assert call["result"] == {"content": [{"type": "text", "text": expected[profile["tool"]]}], "isError": False}
    assert refused["error"]["code"] == -32601
    return {"transport": "local stdio", "caller": "explicit test driver", "tool": profile["tool"],
            "result": call["result"], "outside_allowlist": "refused"}


def db_evidence(db_path, tasks, profiles, turns, abandoned):
    with closing(sqlite3.connect(f"{db_path.as_uri()}?mode=ro", uri=True)) as db:
        assert db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
        assert not db.execute("PRAGMA foreign_key_check").fetchall()
        actual = {}
        for code, task in tasks.items():
            row = json.loads(db.execute("SELECT document FROM tasks WHERE id=?", (task["id"],)).fetchone()[0])
            assert row["goal"] == task["goal"] and row["project_id"] == task["project_id"]
            count, sequence = db.execute("""SELECT count(*),min(sequence) FROM events
                WHERE json_extract(document,'$.aggregate_id')=? AND json_extract(document,'$.kind')='task.created'""",
                (task["id"],)).fetchone()
            assert count == 1
            actual[code] = {"id": task["id"], "project_id": row["project_id"], "state": row["state"], "created_at_sequence": sequence}
        for profile in profiles.values():
            for key, event in (("connection", "connection.managed_mcp_created"), ("skill_connection", "connection.managed_skill_created")):
                assert db.execute("""SELECT count(*) FROM events WHERE json_extract(document,'$.aggregate_id')=?
                    AND json_extract(document,'$.kind')=?""", (profile[key], event)).fetchone() == (1,)
        assert db.execute("""SELECT count(*) FROM events WHERE json_extract(document,'$.kind')='managed_creation.abandoned'""").fetchone() == (1,)
        assert db.execute("SELECT result FROM approval_proposals WHERE id=?", (abandoned["proposal_id"],)).fetchone() == (None,)
        assert db.execute("SELECT count(*) FROM connections WHERE json_extract(document,'$.name')='Acceptance abandoned MCP'").fetchone() == (0,)
        for turn in turns.values():
            assert db.execute("SELECT id FROM session_turns WHERE session_id=? AND idempotency_key=?",
                              (turn["session"], turn["key"])).fetchall() == [(turn["receipt"],)]
        return {"schema": db.execute("PRAGMA user_version").fetchone()[0], "integrity": "ok",
                "tasks": actual, "session_turns_verified": len(turns)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baton", "batond", "chromium", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--frontend", type=Path, default=ROOT / "apps/desktop/dist")
    args = parser.parse_args()
    args.output = args.output.resolve()
    args.output.mkdir(mode=0o700, parents=True, exist_ok=False)
    runtime_root = Path(os.environ["BATON_RUNTIME_DIR"]).resolve(strict=True)
    assert runtime_root.stat().st_mode & 0o777 == 0o700
    runtime = runtime_root / args.output.name
    runtime.mkdir(mode=0o700)
    peer = runtime / PEER.name
    shutil.copyfile(PEER, peer)
    peer.chmod(0o400)
    assert sha(peer) == sha(PEER)
    db_path = runtime / "baton.sqlite3"
    record = {"status": "failed_or_interrupted", "runtime": str(runtime), "provider": "generated offline protocol peer",
              "daemon_sha256": sha(args.batond), "baton_sha256": sha(args.baton),
              "generated_peer_source_sha256": sha(PEER),
              "source_head": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()}
    try:
        with sync_playwright() as playwright, chrome(playwright, args.chromium.resolve(), args.output / "chrome",
                                                       args.output / "chromium.log") as browser:
            record["chrome_cdp_version"] = browser.version
            with daemon(args.batond.resolve(), runtime, args.output / "daemon-initial.log"):
                projects, tasks, roots = seed(args.baton.resolve(), runtime)
                save(args.output / "seeded-tasks.json", tasks)
                profiles = create_profiles(runtime, roots)
                abandoned = abandon_profile(runtime, profiles["notes"])
                record["cdp_initial_ipc_reads"] = cdp_probe(browser, runtime, args.frontend, args.output, tasks, profiles, "before")
                turns = {}
                for case, kind in (("CODE-01", "notes"), ("DATA-01", "ledger"), ("REC-01", "notes")):
                    turns[case] = start_turn(runtime, projects, tasks, roots, case, profiles[kind])
                record["direct_mcp_calls"] = {p["tool"]: call_fixture_tool(p) for p in profiles.values()}
            with daemon(args.batond.resolve(), runtime, args.output / "daemon-restarted.log"):
                recovery = turns["REC-01"]
                found = bridge.result(runtime, "sessions.send_receipt", recovery["params"],
                                      key=recovery["key"], revision=recovery["original_revision"])
                assert found["turn_id"] and found["session"]["id"] == recovery["session"]
                recovery["receipt"] = found["turn_id"]
                recovery["fault"] = "request sent over real Unix socket, connection closed without reading response"
                # The same creation key must resolve to the original approved connection after restart.
                profile = profiles["notes"]
                binding = profile["recovery_binding"]
                before = bridge.result(runtime, "system.snapshot")["sequence"]
                original = bridge.result(runtime, "managed_creations.status", binding)
                assert original["state"] == "confirmed" and original["connection"]["id"] == profile["connection"]
                abandoned_status = bridge.result(runtime, "managed_creations.status", abandoned["binding"])
                assert abandoned_status["state"] == "abandoned" and abandoned_status["connection"] is None
                refused = bridge.call(runtime, "managed_mcps.propose", abandoned["choice"],
                                      key=abandoned["binding"]["request_key"])
                assert refused["error"]["code"] == "PERMISSION_DENIED"
                after = bridge.result(runtime, "system.snapshot")["sequence"]
                assert before == after
                record["creation_recovery_after_restart"] = {"confirmed": original["connection"]["id"],
                                                              "abandoned": abandoned["proposal_id"], "sequence": before}
                record["cdp_after_restart_ipc_reads"] = cdp_probe(browser, runtime, args.frontend, args.output, tasks, profiles, "after", binding)
                assert bridge.result(runtime, "system.snapshot")["sequence"] == after
            record["sqlite"] = db_evidence(db_path, tasks, profiles, turns, abandoned)
            record["turns"] = turns
            record["profiles"] = profiles
            record["restart_receipt"] = found["turn_id"]
            snapshot = args.output / "baton.sqlite3"
            snapshot.touch(mode=0o600, exist_ok=False)
            with closing(sqlite3.connect(f"{db_path.as_uri()}?mode=ro", uri=True)) as source:
                with closing(sqlite3.connect(snapshot)) as copy:
                    source.backup(copy)
            assert db_evidence(snapshot, tasks, profiles, turns, abandoned) == record["sqlite"]
            record["database_sha256"] = sha(snapshot)
            record["status"] = "passed"
    finally:
        save(args.output / "acceptance.json", record)
    print("PASS six real SQLite tasks, Chrome CDP, managed Skill consumption, MCP listing/direct calls and restart recovery")


if __name__ == "__main__":
    main()
