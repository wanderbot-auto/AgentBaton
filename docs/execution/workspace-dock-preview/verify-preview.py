#!/usr/bin/env python3
"""Drive built renderers with a local, isolated Core. Browser transport is test-only."""
import argparse
from contextlib import contextmanager
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import uuid

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[3]
FIXTURE = ROOT / "apps/desktop/tests/ui-simplification-fixture.py"
spec = importlib.util.spec_from_file_location("ui_fixture", FIXTURE)
fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fixture)
BASE_NAME = "Generated Codex version probe"
DERIVED_NAME = "Report Skill preview connection"
GOAL = "Review the local preview task"
SKILL = "---\nname: concise-report\ndescription: Write a concise report\n---\nSummarize the provided data.\n"


def wait_for(query, predicate):
    deadline = time.monotonic() + 12
    while True:
        try:
            value = query()
            if predicate(value):
                return value
        except (FileNotFoundError, ConnectionRefusedError):
            pass
        assert time.monotonic() < deadline, "Fixture daemon observation timed out"
        time.sleep(0.04)


def call(runtime, method, params=None, *, key=None, revision=None):
    request = {
        "api_version": 1, "request_id": uuid.uuid4().hex,
        "token": (runtime / "session.token").read_text().strip(),
        "method": method, "params": params or {},
    }
    if key is not None:
        request["idempotency_key"] = key
    if revision is not None:
        request["expected_revision"] = revision
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(8)
        connection.connect(str(runtime / "batond.sock"))
        connection.sendall(json.dumps(request).encode() + b"\n")
        with connection.makefile("rb") as reader:
            line = reader.readline(8_388_609)
    assert line.endswith(b"\n") and len(line) <= 8_388_608
    return json.loads(line)


def result(runtime, method, params=None, **kwargs):
    response = call(runtime, method, params, **kwargs)
    assert "error" not in response, (method, response)
    return response["result"]


def approve(runtime, method, params, kind, key):
    proposal = result(runtime, method, params, key=key)
    assert proposal["kind"] == kind
    return call(runtime, "approvals.finalize", {"proposal_id": proposal["id"]},
                key=f"finalize:{proposal['id']}", revision=proposal["revision"])


@contextmanager
def seeded(binary, output):
    with tempfile.TemporaryDirectory(prefix="dock-", dir=os.environ["BATON_RUNTIME_DIR"]) as directory:
        root = Path(directory).resolve()
        runtime = root / "rt"
        runtime.mkdir(mode=0o700)
        provider = root / "generated-codex"
        calls = root / "version-calls"
        provider.write_text(f"""#!/bin/sh
[ "$#" -eq 1 ] && [ "$1" = --version ] || exit 93
printf '%s\n' "$1" >> '{calls}'
printf '%s\n' 'Generated Codex preview probe 1.0'
""")
        provider.chmod(0o700)
        policy = root / "policy.toml"
        policy.write_text("sandbox_mode='read-only'\napproval_policy='untrusted'\n")
        skill = root / "concise-report"
        skill.mkdir()
        (skill / "SKILL.md").write_text(SKILL)
        with (output / "daemon.log").open("wb") as log:
            daemon = subprocess.Popen([str(binary)], stdout=log, stderr=subprocess.STDOUT,
                                      env={**os.environ, "BATON_RUNTIME_DIR": str(runtime)})
            try:
                wait_for(lambda: result(runtime, "system.snapshot"), lambda snapshot: snapshot["api_version"] == 1)
                registration = approve(runtime, "connections.propose", {
                    "name": BASE_NAME, "provider": "codex", "executable": str(provider),
                    "arguments": [], "configuration_source": str(policy),
                }, "connection", "generated-base")
                assert "error" not in registration, registration
                base = wait_for(
                    lambda: next(row for row in result(runtime, "connections.list") if row["name"] == BASE_NAME),
                    lambda row: row["probe_state"] == "ready",
                )
                task = result(runtime, "tasks.create", {"goal": GOAL}, key="preview-draft")
                yield runtime, base, skill, calls, task
            finally:
                if daemon.poll() is None:
                    daemon.terminate()
                    try:
                        daemon.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        daemon.kill()
                daemon.wait(timeout=5)


def install(context, url, runtime, writes=None):
    observed = set()
    disconnected = {"value": False}
    fixture.install(context, url, runtime, observed, disconnected, "en")

    def route(route):
        request = route.request
        if request.url != url + "/__fixture_read":
            return route.fallback()
        body = request.post_data_json
        command, args = body["command"], body["args"]
        if command == "managed_skill_preview":
            envelope = call(runtime, "managed_skills.preview", args["request"])
        elif command == "managed_skill_create" and writes is not None:
            selection, key = args["selection"], args["idempotencyKey"]
            assert selection["request"] == writes["expected"], selection
            assert len(selection["expected_preview_digest"]) == 64 and len(key) == 36
            writes["requests"].append(key)
            # Browser-only test owner for the generated fixture. The real app uses
            # Tauri's native approval and recovery journal for this exact operation.
            envelope = approve(runtime, "managed_skills.propose", selection, "managed_skill", key)
        else:
            return route.fallback()
        route.fulfill(status=200, json=envelope)

    context.route("**/*", route)
    return observed, disconnected


def exercise_baseline(browser, dist, runtime, output):
    with fixture.serve(dist) as url, browser.new_context(viewport={"width": 1440, "height": 900}) as context:
        install(context, url, runtime)
        page = context.new_page()
        page.goto(url)
        expect(page.get_by_role("button", name=f"Open task: {GOAL}")).to_be_visible()
        page.screenshot(path=output / "baseline.png")
        page.get_by_role("button", name=f"Open task: {GOAL}").click()
        expect(page.get_by_role("button", name="Configure execution")).to_be_visible()
        page.keyboard.press("Escape")
        page.get_by_role("button", name="Capabilities", exact=True).click()
        expect(page.get_by_text(BASE_NAME, exact=True)).to_be_visible()
        page.get_by_role("button", name="Skills", exact=True).click()
        expect(page.get_by_role("heading", name="Managed Skills")).to_be_visible()
        page.get_by_role("button", name="History", exact=True).click()
        expect(page.get_by_text("Task created", exact=True)).to_be_visible()
        page.get_by_role("button", name="Settings", exact=True).click()
        expect(page.get_by_label("Language")).to_have_value("en")
        page.keyboard.press("Escape")
        page.keyboard.press("Meta+k")
        expect(page.get_by_role("dialog", name="Search tasks")).to_be_visible()


def exercise_preview(browser, dist, runtime, base, skill, output):
    writes = {"requests": [], "expected": {
        "base_connection_id": base["id"], "expected_base_revision": base["revision"],
        "new_name": DERIVED_NAME, "operation": "replace", "skill_folder": str(skill),
    }}
    with fixture.serve(dist) as url, browser.new_context(viewport={"width": 1440, "height": 900}) as context:
        reads, disconnected = install(context, url, runtime, writes)
        page = context.new_page()
        page_errors = []
        page.on("pageerror", lambda error: page_errors.append(str(error)))
        page.goto(url)
        page.get_by_role("button", name="Settings", exact=True).click()
        page.get_by_role("button", name="Open workspace preview").click()
        expect(page).to_have_url(url + "/#workspace-preview")
        dock = page.get_by_role("navigation", name="Workspace tools")
        expect(dock).to_be_visible()
        expect(page.get_by_role("button", name=f"Open task: {GOAL}")).to_be_visible()
        page.screenshot(path=output / "workspace.png", animations="disabled")
        card = page.get_by_role("button", name=f"Open task: {GOAL}")
        expect(card).to_have_css("background-color", "rgb(19, 26, 33)")
        capability = dock.get_by_role("button", name="Capabilities")
        history = dock.get_by_role("button", name="History")
        configuration = dock.get_by_role("button", name="Configuration")
        capability.click()
        panel = page.get_by_role("dialog", name="Capabilities")
        expect(panel.get_by_text(BASE_NAME, exact=True)).to_be_visible()
        skills_tab = panel.get_by_role("button", name="Skills", exact=True)
        skills_tab.click()
        expect(skills_tab).to_have_css("background-color", "rgb(28, 52, 46)")
        panel.get_by_text("Add Skill", exact=True).click()
        expect(panel.get_by_role("option", name=f"{BASE_NAME} · ready")).to_be_attached()
        panel.get_by_label("Base Codex connection").select_option(base["id"])
        panel.get_by_label("New connection name").fill(DERIVED_NAME)
        folder = panel.get_by_label("Selected Skill folder (SKILL.md only)")
        folder.fill(str(skill / "missing"))
        panel.get_by_role("button", name="Preview managed configuration").click()
        expect(panel.get_by_role("alert")).to_contain_text("Could not verify")
        assert not writes["requests"]
        folder.fill(str(skill))
        panel.get_by_role("button", name="Preview managed configuration").click()
        expect(panel.get_by_label("Complete selected SKILL.md")).to_have_value(SKILL)
        confirm = panel.get_by_role("button", name="Confirm new connection")
        expect(confirm).to_be_disabled()
        page.screenshot(path=output / "capabilities.png", animations="disabled")
        panel.get_by_role("checkbox", name="I reviewed", exact=False).check()
        confirm.click()
        expect(panel.get_by_text("New connection recorded")).to_be_visible()

        history.click()
        panel = page.get_by_role("dialog", name="History")
        panel.get_by_label("Event type").select_option("capabilities")
        event = panel.get_by_text("Managed Skill connection recorded", exact=True)
        expect(event).to_be_visible()
        expect(panel.get_by_text(DERIVED_NAME, exact=True).first).to_be_visible()
        event.click()
        expect(panel.get_by_text("connection.managed_skill_created", exact=True)).to_be_visible()
        assert len(writes["requests"]) == 1
        page.screenshot(path=output / "history.png", animations="disabled")
        configuration.click()
        panel = page.get_by_role("dialog", name="Configuration")
        panel.get_by_role("button", name="Background", exact=True).click()
        expect(panel.get_by_role("heading", name="Background service")).to_be_visible()
        expect(panel.get_by_role("status", name="").get_by_text("Background connected")).to_be_visible()
        assert ("background_status", "") in reads
        panel.get_by_role("button", name="General").click()
        panel.get_by_label("Language").select_option("zh")
        expect(page.get_by_role("dialog", name="配置")).to_be_visible()
        page.screenshot(path=output / "configuration.png", animations="disabled")
        assert page.evaluate("localStorage.getItem('agentbaton.language')") == "zh"
        page.locator("#ui-language").select_option("en")
        page.keyboard.press("Escape")
        expect(configuration).to_be_focused()
        page.keyboard.press("Meta+k")
        expect(page.get_by_role("dialog", name="Search tasks")).to_be_visible()
        page.keyboard.press("Escape")
        expect(page.get_by_role("dialog", name="Search tasks")).to_have_count(0)
        page.keyboard.press("Meta+n")
        expect(page.get_by_test_id("goal-input")).to_be_focused()

        page.set_viewport_size({"width": 390, "height": 700})
        card_grid = page.locator(".task-grid")
        assert card_grid.evaluate("(node) => getComputedStyle(node).gridTemplateColumns.split(' ').length === 1")
        assert page.locator(".page-scroll").evaluate("(node) => node.clientWidth >= node.scrollWidth")
        history.click()
        panel = page.get_by_role("dialog", name="History")
        expect(panel.get_by_text("Managed Skill connection recorded", exact=True)).to_be_visible()
        assert page.locator(".workspace-sheet-scroll").evaluate("(node) => node.clientWidth >= node.scrollWidth")
        assert page.locator(".workspace-dock").evaluate("(node) => Math.abs(node.getBoundingClientRect().bottom - innerHeight) < 1")
        page.screenshot(path=output / "narrow-history.png", animations="disabled")
        page.locator(".workspace-scrim").click(position={"x": 10, "y": 10})
        expect(panel).to_have_count(0)
        capability.click()
        capability.click()
        expect(page.get_by_role("dialog")).to_have_count(0)
        page.set_viewport_size({"width": 320, "height": 600})
        disconnected["value"] = True
        history.click()
        expect(page.get_by_role("dialog").get_by_role("alert")).to_contain_text("Could not load the latest history")
        assert dock.evaluate("(node) => node.getBoundingClientRect().right <= node.nextElementSibling.getBoundingClientRect().left")
        page.wait_for_function("document.querySelector('.workspace-sheet').getBoundingClientRect().top < 115")
        page.screenshot(path=output / "narrow-disconnected.png", animations="disabled")
        disconnected["value"] = False
        page.get_by_role("dialog").get_by_role("button", name="Refresh").click()
        expect(page.get_by_role("dialog").get_by_role("alert")).to_have_count(0)
        configuration.click()
        page.get_by_role("button", name="Switch to classic workspace").click()
        expect(page).to_have_url(url + "/")
        expect(dock).to_have_count(0)
        page.go_back()
        expect(dock).to_be_visible()
        page.go_forward()
        expect(dock).to_have_count(0)
        assert not page_errors, page_errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "dist", "binary", "browser", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with seeded(args.binary.resolve(), args.output) as (runtime, base, skill, calls, task):
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(executable_path=args.browser)
            try:
                exercise_baseline(browser, args.baseline.resolve(), runtime, args.output)
                exercise_preview(browser, args.dist.resolve(), runtime, base, skill, args.output)
                version = browser.version
            finally:
                browser.close()
        derived = wait_for(
            lambda: next(row for row in result(runtime, "connections.list") if row["name"] == DERIVED_NAME),
            lambda row: row["probe_state"] == "ready",
        )
        events = result(runtime, "events.subscribe", {"cursor": 0})["events"]
        rows = [row for row in events if row["kind"] == "connection.managed_skill_created"]
        assert len(rows) == 1 and rows[0]["aggregate_id"] == derived["id"]
        assert rows[0]["payload"]["base_connection_id"] == base["id"]
        assert calls.read_text().splitlines() == ["--version", "--version"]
        assert len(result(runtime, "system.snapshot")["tasks"]) == 1
        assert result(runtime, "sessions.list") == []
        record = {"dimension": "Chromium plus local daemon IPC with fixture owner",
                  "browser": version, "task_id": task["id"], "derived_connection_id": derived["id"],
                  "event_id": rows[0]["event_id"], "event_sequence": rows[0]["sequence"],
                  "version_only_invocations": 2, "native_approval": "not exercised by browser"}
    record["owned_daemon_joined"] = True
    (args.output / "browser.json").write_text(json.dumps(record, indent=2) + "\n")
    print("PASS: classic comparison, preview workflow, journal, settings, shortcuts, narrow layout and reconnect")


if __name__ == "__main__":
    main()
