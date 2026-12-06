"""Drive the built renderer and local fixture programs through a private daemon using CDP."""
from contextlib import closing, contextmanager
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import uuid

from playwright.sync_api import expect, sync_playwright

root = Path(__file__).resolve().parents[3]
fixture_path = root / 'docs/execution/workspace-dock-preview/verify-preview.py'
spec = importlib.util.spec_from_file_location('auto_mcp_fixture', fixture_path)
wire = importlib.util.module_from_spec(spec)
spec.loader.exec_module(wire)
chrome = Path(os.environ['AGENTBATON_CDP_CHROME']).resolve(strict=True)
output = Path(sys.argv[1]).resolve()
output.mkdir()
runtime = Path(os.environ['BATON_RUNTIME_DIR']) / ('cdp-' + uuid.uuid4().hex[:5])
runtime.mkdir(mode=0o700)
daemon = root / 'target/debug/batond'
program = runtime / 'fixture-codex'
program.write_text('#!/bin/sh\nif [ "$1" = --version ]; then printf "codex-cli 0.130.0\\n"; else exit 1; fi\n')
program.chmod(0o700)
entry = runtime / 'fixture-mcp'
entry.write_text(f'#!{sys.executable}\n' + '''
import json, pathlib, sys
with pathlib.Path(__file__).open('rb') as source:
    assert source.read()
for line in sys.stdin:
    request = json.loads(line)
    method = request["method"]
    with pathlib.Path(METHODS).open("a") as log:
        log.write(method + "\\n")
    if method == "initialize":
        result = {"protocolVersion": request["params"]["protocolVersion"], "capabilities": {"tools": {}},
                  "serverInfo": {"name": "automatic fixture", "version": "1"}}
    elif method == "notifications/initialized":
        continue
    elif method == "tools/list":
        result = {"tools": [{"name": name, "inputSchema": {"type": "object"}}
                            for name in ["read_note", "outside_allowlist"]]}
    else:
        raise AssertionError(method)
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
'''.replace('METHODS', repr(str(runtime / 'methods.txt'))))
entry.chmod(0o700)
policy = runtime / 'policy.toml'
policy.write_text("sandbox_mode='read-only'\napproval_policy='untrusted'\n")
reads = set()
writes = []
errors = []
report = {"status": "failed", "transport": "CDP to built renderer; isolated Unix IPC and real SQLite behind test bridge"}

def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=8)
        except subprocess.TimeoutExpired:
            process.kill()
    process.wait(timeout=5)


@contextmanager
def running_daemon(log_path):
    with log_path.open('wb') as log:
        environment = {**os.environ, 'BATON_RUNTIME_DIR': str(runtime)}
        process = subprocess.Popen([str(daemon)], env=environment, stdin=subprocess.DEVNULL,
                                   stdout=log, stderr=subprocess.STDOUT)
        try:
            wire.wait_for(lambda: wire.result(runtime, 'system.snapshot'), lambda row: row['api_version'] == 1)
            yield
        finally:
            stop(process)


@contextmanager
def chromium(playwright):
    with (output / 'chrome.log').open('wb') as log:
        profile = output / 'chrome'
        process = subprocess.Popen([
            str(chrome), '--headless', '--remote-debugging-port=0', f'--user-data-dir={profile}',
            '--disable-gpu', '--disable-background-networking', 'about:blank',
        ], stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
        try:
            port_file = profile / 'DevToolsActivePort'
            port = wire.wait_for(lambda: int(port_file.read_text().splitlines()[0]), lambda value: value > 0)
            browser = playwright.chromium.connect_over_cdp(f'http://127.0.0.1:{port}')
            try:
                yield browser
            finally:
                browser.close()
        finally:
            stop(process)


def status(connection_id):
    catalog = wire.result(runtime, 'managed_mcps.list')
    return next((row for row in catalog.get('diagnostics', []) if row['connection_id'] == connection_id), {})

def open_mcp(page, url):
    page.goto(url)
    dock = page.get_by_role('navigation', name='Workspace tools')
    dock.get_by_role('button', name='Capabilities', exact=True).click()
    panel = page.get_by_role('dialog', name='Capabilities', exact=True)
    panel.get_by_role('button', name='MCP', exact=True).click()
    return panel.get_by_role('region', name='Managed MCP', exact=True)

def card(panel):
    return panel.get_by_text('local_notes', exact=True).locator('xpath=ancestor::li')

def check_availability(page, panel, screenshot):
    visible = card(panel)
    expect(visible.get_by_role('status')).to_contain_text('Automatic diagnostic · Available', timeout=15000)
    expect(visible.locator('time')).to_be_visible()
    expect(panel.get_by_role('button', name='Run diagnostic')).to_have_count(0)
    visible.get_by_text('Configuration and runtime evidence', exact=True).click()
    expect(visible.get_by_text('Approved tools found in this check · read_note', exact=True)).to_be_visible()
    expect(visible.get_by_text('outside_allowlist', exact=False)).to_have_count(0)
    page.screenshot(path=output / screenshot, animations='disabled')

try:
    with sync_playwright() as playwright, chromium(playwright) as browser:
        report['chromium'] = browser.version
        with wire.fixture.serve(root / 'apps/desktop/dist') as url:
            context = browser.new_context(locale='en-US', viewport={'width': 1440, 'height': 960}, reduced_motion='reduce')
            wire.fixture.install(context, url, runtime, reads, {'value': False}, 'en')
            def bridge(route):
                body = route.request.post_data_json
                command, args = body.get('command'), body.get('args', {})
                if command == 'managed_creation_pending' and args == {'kind': 'managed_mcp'}:
                    response = {'result': {'entries': []}, 'warnings': []}
                elif command == 'managed_mcp_preview':
                    response = wire.call(runtime, 'managed_mcps.preview', args['request'])
                elif command == 'managed_mcp_create':
                    selection, key = args['selection'], args['idempotencyKey']
                    assert selection['diagnostic_policy'] == {
                        'replace': 'automatic', 'remove': 'disable_base',
                    }[selection['request']['operation']]
                    writes.append(selection['diagnostic_policy'])
                    proposal = wire.result(runtime, 'managed_mcps.propose', selection, key=key)
                    response = wire.call(runtime, 'approvals.finalize', {'proposal_id': proposal['id']},
                                         key=f'confirm:{key}', revision=proposal['revision'])
                    assert 'result' in response, response
                    created.append(response['result']['connection']['id'])
                else:
                    return route.fallback()
                route.fulfill(status=200, json=response)
            created = []
            context.route(url + '/__fixture_read', bridge)
            page = context.new_page()
            page.on('pageerror', lambda error: errors.append(str(error)))
            with running_daemon(output / 'daemon.log'):
                registration = wire.result(runtime, 'connections.propose',
                    {'name': 'CDP fixture Codex', 'provider': 'codex', 'executable': str(program),
                     'arguments': [], 'configuration_source': str(policy)}, key='cdp-base')
                base = wire.result(runtime, 'approvals.finalize', {'proposal_id': registration['id']},
                                   key='confirm:cdp-base', revision=registration['revision'])
                base_id = (base.get('connection') or base)['id']
                wire.wait_for(lambda: next(row for row in wire.result(runtime, 'connections.list') if row['id'] == base_id),
                              lambda row: row['probe_state'] == 'ready')
                panel = open_mcp(page, url)
                panel.get_by_role('button', name='Add MCP', exact=True).click()
                editor = panel.locator('.workspace-capability-form')
                editor.get_by_role('combobox').first.select_option(base_id)
                fields = editor.get_by_role('textbox')
                fields.nth(0).fill('CDP automatic notes')
                fields.nth(1).fill('local_notes')
                fields.nth(2).fill(str(entry))
                fields.nth(3).fill('read_note')
                editor.get_by_role('button', name='Preview', exact=False).click()
                expect(editor.get_by_text('Saving authorizes automatic handshake', exact=False)).to_be_visible()
                editor.get_by_role('checkbox').check()
                editor.get_by_role('button', name='Confirm new MCP connection', exact=True).click()
                check_availability(page, panel, 'automatic-diagnostic.png')
                assert writes == ['automatic']
                original = status(created[0])
                assert original['configured_tools_seen'] == ['read_note']
                assert (runtime / 'methods.txt').read_text().splitlines() == ['initialize', 'notifications/initialized', 'tools/list']
                with closing(sqlite3.connect(f'{(runtime / "baton.sqlite3").as_uri()}?mode=ro', uri=True)) as db:
                    stored = json.loads(db.execute('SELECT result FROM idempotency WHERE scope=? AND key=?',
                        ('managed_mcp_auto_diagnostic:v1', created[0])).fetchone()[0])
                    assert stored['pending'] is None and stored['last']['diagnostic_id'] == original['diagnostic_id']
                report['availability'] = original
            with running_daemon(output / 'daemon-restarted.log'):
                assert status(created[0]) == original
                panel = open_mcp(page, url)
                check_availability(page, panel, 'automatic-diagnostic-restarted.png')
                assert (runtime / 'methods.txt').read_text().splitlines() == ['initialize', 'notifications/initialized', 'tools/list']
                report['after_restart'] = 'same diagnostic ID, time and tools with no repeated startup'
                card(panel).get_by_role('button', name='Configure', exact=True).click()
                editor = panel.locator('.workspace-capability-form')
                editor.get_by_role('combobox').nth(1).select_option('remove')
                editor.get_by_role('textbox').first.fill('CDP retired notes')
                editor.get_by_role('button', name='Preview', exact=False).click()
                expect(editor.get_by_text('Saving stops automatic checks', exact=False)).to_be_visible()
                editor.get_by_role('checkbox').check()
                editor.get_by_role('button', name='Confirm new MCP connection', exact=True).click()
                expect(card(panel).get_by_role('status')).to_contain_text('Automatic diagnostic · Disabled')
                assert status(created[0])['state'] == 'disabled' and writes == ['automatic', 'disable_base']
                page.screenshot(path=output / 'automatic-diagnostic-disabled.png', animations='disabled')
                report['after_removal'] = 'original automatic diagnostics disabled'
            assert not errors, errors
            report['status'] = 'passed'
            context.close()
finally:
    (output / 'result.json').write_text(json.dumps(report, indent=2) + '\n')
