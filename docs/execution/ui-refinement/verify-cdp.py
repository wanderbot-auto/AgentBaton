#!/usr/bin/env python3
"""Compare the local HTML with production front-end builds via Chrome CDP and an isolated daemon."""
import argparse
import importlib.util
import json
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[3]


def load_preview_fixture():
    path = ROOT / "docs/execution/workspace-dock-preview/verify-preview.py"
    spec = importlib.util.spec_from_file_location("dock_preview", path)
    preview = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(preview)
    return preview


def visible(page, selector):
    expect(page.locator(selector).first).to_be_visible()


def capture(page, output, name):
    page.screenshot(path=output / f"{name}.png", animations="disabled")


def layout(page, selectors):
    return page.evaluate("""selectors => Object.fromEntries(
      Object.entries(selectors).map(([name, selector]) => {
        const e = document.querySelector(selector);
        const { x, y, width, height } = e.getBoundingClientRect();
        const style = getComputedStyle(e);
        return [name, { x, y, width, height, color: style.color, background: style.backgroundColor,
          radius: style.borderRadius, font: style.fontSize, columns: style.gridTemplateColumns }];
      })
    )""", selectors)


def design_capture(browser, reference, output):
    with browser.new_context(viewport={"width": 1448, "height": 948}, reduced_motion="reduce") as context:
        page = context.new_page()
        page.goto(reference.as_uri())
        visible(page, ".task")
        page.locator(".app-surface").screenshot(path=output / "design-home.png")
        measurements = layout(page, {
            "surface": ".app-surface", "bar": ".bar", "grid": ".tasks",
            "card": ".task", "ring": ".task-ring", "composer": ".composer", "dock": ".dock",
        })
        page.get_by_role("button", name="历史", exact=True).click()
        visible(page, ".sheet.open")
        page.locator(".app-surface").screenshot(path=output / "design-history.png")
        page.keyboard.press("Escape")
        page.get_by_role("button", name="配置", exact=True).click()
        page.locator(".app-surface").screenshot(path=output / "design-settings.png")
        page.keyboard.press("Escape")
        page.locator(".task[data-task=docs]").click()
        page.locator(".app-surface").screenshot(path=output / "design-task.png")
        return measurements


def desktop_capture(preview, browser, runtime, manifest, dist, baseline, output):
    viewport = {"width": 1398, "height": 870}
    with preview.fixture.serve(baseline) as url, browser.new_context(viewport=viewport) as context:
        preview.fixture.install(context, url, runtime, set(), {"value": False}, "zh")
        page = context.new_page()
        page.goto(url + "/#workspace-preview")
        visible(page, ".task-card")
        capture(page, output, "before-home")

    with preview.fixture.serve(dist) as url, browser.new_context(viewport=viewport, reduced_motion="reduce") as context:
        reads = set()
        offline = {"value": False}
        preview.fixture.install(context, url, runtime, reads, offline, "zh")
        page = context.new_page()
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(url + "/#workspace-preview")
        expect(page.locator(".task-card")).to_have_count(41)
        page.mouse.move(1300, 860)
        capture(page, output, "app-home")
        measurements = layout(page, {
            "surface": "body", "bar": ".appbar", "grid": ".task-grid",
            "card": ".task-card", "ring": ".workspace-ring", "composer": ".composer", "dock": ".workspace-dock",
        })
        assert measurements["grid"]["width"] == 1280
        assert len(measurements["grid"]["columns"].split()) == 6
        assert measurements["card"]["radius"] == "4px" and measurements["card"]["height"] == 198
        assert measurements["ring"]["width"] == 64
        assert measurements["composer"]["width"] == 864 and measurements["composer"]["radius"] == "6px"
        assert measurements["bar"]["height"] == 56 and measurements["dock"]["height"] == 54

        card = page.locator(".task-card").first
        card.hover()
        assert card.evaluate("e => getComputedStyle(e).getPropertyValue('--light-x').trim().endsWith('px')")
        capture(page, output, "app-card-hover")
        composer = page.get_by_test_id("goal-input")
        send = page.locator(".send-button")
        expect(send).to_be_disabled()
        page.keyboard.press("Meta+n")
        expect(composer).to_be_focused()
        composer.fill("CDP 界面核对草稿")
        expect(send).to_be_enabled()
        capture(page, output, "app-composer-focus")
        composer.clear()

        draft_id = manifest["tasks"]["quarterly"]["id"]
        draft = page.locator(f'.task-card[data-task-id="{draft_id}"]')
        draft.click()
        visible(page, ".workspace-task-summary")
        visible(page, ".conversation article")
        capture(page, output, "app-task")
        page.get_by_role("tab", name="对话").focus()
        page.keyboard.press("ArrowRight")
        expect(page.get_by_role("tab", name="产物")).to_have_attribute("aria-selected", "true")
        page.keyboard.press("ArrowRight")
        expect(page.get_by_role("tab", name="详情")).to_have_attribute("aria-selected", "true")
        page.get_by_role("tab", name="对话").click()
        page.get_by_role("button", name="配置执行").click()
        execution = page.get_by_role("dialog", name="执行与授权")
        expect(execution).to_be_visible()
        expect(execution).to_have_css("width", "800px")
        capture(page, output, "app-execution")
        page.keyboard.press("Escape")
        page.get_by_role("button", name="返回任务").click()
        expect(draft).to_be_focused()

        page.get_by_role("button", name="快捷对话", exact=True).click()
        page.locator(".workspace-quick-session select").select_option(index=1)
        visible(page, ".workspace-quick-main .transcript li")
        capture(page, output, "app-quick")
        page.get_by_role("button", name="任务工作区").click()

        page.keyboard.press("Meta+k")
        search = page.get_by_role("dialog", name="搜索任务")
        expect(search).to_be_visible()
        expect(search).to_have_css("width", "640px")
        expect(page.locator("#task-search")).to_be_focused()
        page.locator("#task-search").fill("退款")
        capture(page, output, "app-search")
        page.keyboard.press("Escape")

        dock = page.get_by_role("navigation", name="工作区工具")
        dock.get_by_role("button", name="能力").click()
        visible(page, ".workspace-rail")
        capability = page.get_by_role("dialog", name="能力")
        expect(capability.get_by_role("button", name="连接", exact=True)).to_have_attribute("aria-pressed", "true")
        expect(capability.locator(".connection-list li").first).to_be_visible()
        capture(page, output, "app-capabilities")
        capability.get_by_role("button", name="Skill", exact=True).click()
        capability.get_by_role("button", name="添加 Skill", exact=True).click()
        visible(page, ".workspace-capability-form[open]")
        assert capability.locator(".workspace-capability-form").evaluate(
            "e => e.querySelectorAll('.workspace-capability-fields > label')[1].getBoundingClientRect().x > e.querySelector('label').getBoundingClientRect().x")
        capture(page, output, "app-skill")
        capability.get_by_role("button", name="MCP", exact=True).click()
        visible(page, ".workspace-capability")
        capture(page, output, "app-mcp")

        dock.get_by_role("button", name="历史").click()
        history = page.get_by_role("dialog", name="历史")
        expect(history.get_by_role("button", name="刷新")).to_be_enabled()
        visible(page, ".journal-list summary")
        capture(page, output, "app-history")
        history.get_by_role("button", name="对话", exact=True).click()
        expect(history.get_by_role("button", name="对话", exact=True)).to_have_attribute("aria-pressed", "true")
        history.locator(".journal-list summary").first.click()
        expect(history.locator(".journal-list details[open] pre").first).to_be_visible()
        capture(page, output, "app-history-evidence")
        page.keyboard.press("Escape")
        expect(dock.get_by_role("button", name="历史")).to_be_focused()

        dock.get_by_role("button", name="配置").click()
        expect(page.get_by_label("语言", exact=True)).to_have_value("zh")
        capture(page, output, "app-settings")
        spec = page.get_by_role("button", name="查看规格")
        spec.click()
        expect(page.get_by_role("dialog", name="界面规格")).to_be_visible()
        capture(page, output, "app-specification")
        page.keyboard.press("Escape")
        expect(spec).to_be_focused()
        for category in ("后台", "恢复", "主机"):
            page.locator(".workspace-rail").get_by_role("button", name=category, exact=True).click()
            expect(page.locator(".workspace-settings-heading")).to_have_text(category)
            capture(page, output, f"app-settings-{category}")
        page.keyboard.press("Escape")

        responsive = {}
        for width, height, columns in ((1100, 690, 6), (960, 700, 5), (780, 640, 4),
                                        (600, 600, 3), (390, 700, 2), (320, 480, 2)):
            page.set_viewport_size({"width": width, "height": height})
            assert page.locator(".task-grid").evaluate("e => getComputedStyle(e).gridTemplateColumns.split(' ').length") == columns
            assert page.locator(".page-scroll").evaluate("e => e.scrollWidth <= e.clientWidth + 1")
            assert page.locator(".appbar").evaluate("e => e.scrollWidth <= e.clientWidth + 1")
            assert page.locator(".workspace-dock").evaluate("e => e.scrollWidth <= e.clientWidth + 1 && e.getBoundingClientRect().bottom === innerHeight")
            responsive[str(width)] = columns
            if width in (390, 320):
                page.locator(".page-scroll").evaluate("e => { e.scrollTop = 0; }")
                capture(page, output, f"app-home-{width}")
                dock.get_by_role("button", name="历史").click()
                visible(page, ".journal-list summary")
                assert page.locator(".workspace-sheet-scroll").evaluate("e => e.scrollWidth <= e.clientWidth + 1")
                capture(page, output, f"app-history-{width}")
                page.keyboard.press("Escape")
        offline["value"] = True
        dock.get_by_role("button", name="历史").click()
        expect(page.get_by_text("无法读取最新历史。")).to_be_visible()
        capture(page, output, "app-offline-320")
        offline["value"] = False
        history.get_by_role("button", name="刷新", exact=True).click()
        visible(page, ".journal-list summary")
        assert not errors, errors
        return measurements, responsive, sorted(reads)



def exercise_writes(preview, browser, runtime, base, skill, calls, dist, output):
    draft_goal = "CDP verified local draft"
    writes = {"requests": [], "expected": {
        "base_connection_id": base["id"], "expected_base_revision": base["revision"],
        "new_name": preview.DERIVED_NAME, "operation": "replace", "skill_folder": str(skill),
    }}
    with preview.fixture.serve(dist) as url, browser.new_context(viewport={"width": 1398, "height": 870}) as context:
        preview.install(context, url, runtime, writes)

        def create_draft(route):
            if route.request.url != url + "/__fixture_read":
                return route.fallback()
            body = route.request.post_data_json
            if body["command"] != "tasks_create":
                return route.fallback()
            args = body["args"]
            assert args["goal"] == draft_goal and len(args["idempotencyKey"]) == 36
            response = preview.call(runtime, "tasks.create", {"goal": args["goal"]}, key=args["idempotencyKey"])
            route.fulfill(status=200, json=response)

        context.route("**/*", create_draft)
        page = context.new_page()
        page.goto(url + "/#workspace-preview")
        composer = page.get_by_test_id("goal-input")
        composer.fill(draft_goal)
        composer.press("Enter")
        expect(page.get_by_role("heading", name=draft_goal)).to_be_visible()
        draft = next(task for task in preview.result(runtime, "system.snapshot")["tasks"] if task["goal"] == draft_goal)
        assert draft["state"] == "draft"
        page.get_by_role("button", name="Back to tasks").click()
        dock = page.get_by_role("navigation", name="Workspace tools")
        dock.get_by_role("button", name="Capabilities").click()
        panel = page.get_by_role("dialog", name="Capabilities")
        panel.get_by_role("button", name="Skills").click()
        panel.get_by_role("button", name="Add Skill").click()
        panel.get_by_label("Base Codex connection").select_option(base["id"])
        panel.get_by_label("New connection name").fill(preview.DERIVED_NAME)
        folder = panel.get_by_label("Selected Skill folder (SKILL.md only)")
        folder.fill(str(skill / "missing"))
        panel.get_by_role("button", name="Preview managed configuration").click()
        expect(panel.get_by_role("alert")).to_contain_text("Could not verify")
        assert not writes["requests"]
        folder.fill(str(skill))
        panel.get_by_role("button", name="Preview managed configuration").click()
        expect(panel.get_by_label("Complete selected SKILL.md")).to_have_value(preview.SKILL)
        confirm = panel.get_by_role("button", name="Confirm new connection")
        expect(confirm).to_be_disabled()
        capture(page, output, "app-skill-review")
        panel.get_by_role("checkbox", name="I reviewed", exact=False).check()
        confirm.click()
        expect(panel.get_by_text("New connection recorded")).to_be_visible()
        dock.get_by_role("button", name="History").click()
        history = page.get_by_role("dialog", name="History")
        history.get_by_role("button", name="Capabilities").click()
        event = history.get_by_text("Managed Skill connection recorded", exact=True)
        expect(event).to_be_visible()
        event.click()
        expect(history.get_by_text("connection.managed_skill_created", exact=True)).to_be_visible()

    connection = preview.wait_for(
        lambda: next(record for record in preview.result(runtime, "connections.list")
                     if record["name"] == preview.DERIVED_NAME),
        lambda record: record["probe_state"] == "ready",
    )
    events = [row for row in preview.result(runtime, "events.subscribe", {"cursor": 0})["events"]
              if row["kind"] == "connection.managed_skill_created"]
    assert len(writes["requests"]) == len(events) == 1 and events[0]["aggregate_id"] == connection["id"]
    assert calls.read_text().splitlines() == ["--version", "--version"]
    assert preview.result(runtime, "sessions.list") == []
    return {"draft_confirmed": True, "skill_events": 1, "version_only_calls": 2, "owner_confirmation": "browser test fixture"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference", "baseline", "dist", "binary", "fixture", "output"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    parser.add_argument("--cdp", required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    preview = load_preview_fixture()
    manifest = json.loads((args.fixture / "manifest.json").read_text())
    (args.output / "writes").mkdir(exist_ok=True)
    with sync_playwright() as playwright:
        browser = playwright.chromium.connect_over_cdp(args.cdp)
        design = design_capture(browser, args.reference.resolve(), args.output)
        with preview.fixture.running_fixture(args.fixture, args.binary.resolve(), manifest, args.output) as (runtime, _):
            desktop, responsive, methods = desktop_capture(preview, browser, runtime, manifest, args.dist, args.baseline, args.output)
        with preview.seeded(args.binary.resolve(), args.output / "writes") as (runtime, base, skill, calls, _):
            writes = exercise_writes(preview, browser, runtime, base, skill, calls, args.dist, args.output)
        result = {"browser": browser.version, "design": design, "desktop": desktop, "writes": writes,
                  "columns_by_width": responsive, "ipc_observations": methods, "page_errors": []}
        (args.output / "cdp.json").write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")
        print(f"PASS via Chrome CDP {browser.version}: design measurements, task routes, drawers, dialogs and responsive layout")


if __name__ == "__main__":
    main()
