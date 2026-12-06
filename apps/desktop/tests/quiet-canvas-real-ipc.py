#!/usr/bin/env python3
"""Browser product verification against a real temporary daemon.

Only this test harness serves a bounded localhost invoke adapter. It is never
imported by Vite/product code, included in the desktop bundle or a native GUI
proof. No vendor executable, account, model or simulated completion is used.
"""
from __future__ import annotations
import argparse
import hashlib
import http.server
import importlib.metadata
import json
import os
from pathlib import Path
import re
import socket
import sqlite3
import subprocess
import tempfile
import threading
import time
import uuid
from functools import partial
from playwright.sync_api import expect, sync_playwright


def disclosure(container, label):
    return container.locator('summary').filter(has_text=re.compile('^' + re.escape(label) + '$'))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--batond', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    browser_source = parser.add_mutually_exclusive_group()
    browser_source.add_argument('--chromium', help='Explicit local Chromium, otherwise the pinned Playwright browser')
    browser_source.add_argument('--cdp-url', help='Connect to an existing Chromium over the Chrome DevTools Protocol')
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    binary = args.batond.resolve(strict=True)
    frontend = Path(__file__).resolve().parents[1] / 'dist'
    assert (frontend / 'index.html').is_file(), 'Build the actual product frontend first'
    report = {'dimension': 'actual built React frontend + test-only localhost adapter + real Unix daemon/SQLite; not native GUI or real Provider', 'daemon_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(), 'checks': [], 'screenshots': [], 'requests': []}
    def passed(name, **details):
        report['checks'].append({'name': name, 'status': 'passed', **details})
    with tempfile.TemporaryDirectory(prefix='baton-quiet-canvas-') as temporary:
        runtime = Path(temporary) / 'runtime'
        runtime.mkdir(mode=0o700)
        daemon_log = (output / 'daemon.log').open('wb')
        daemon = subprocess.Popen([str(binary)], env={**os.environ, 'BATON_RUNTIME_DIR': str(runtime)}, stdout=daemon_log, stderr=subprocess.STDOUT)
        server = None
        thread = None
        try:
            deadline = time.monotonic() + 5
            while not (runtime / 'session.token').is_file() or not (runtime / 'batond.sock').exists():
                assert daemon.poll() is None, 'Real daemon exited during startup'
                assert time.monotonic() < deadline, 'Real daemon startup timed out'
                time.sleep(.01)
            token = (runtime / 'session.token').read_text()
            def ipc(method, params, key=None, revision=None):
                request = {'api_version': 1, 'request_id': str(uuid.uuid4()), 'token': token, 'method': method, 'params': params}
                if key is not None:
                    request['idempotency_key'] = key
                if revision is not None:
                    request['expected_revision'] = revision
                with socket.socket(socket.AF_UNIX) as stream:
                    stream.settimeout(3)
                    stream.connect(str(runtime / 'batond.sock'))
                    stream.sendall(json.dumps(request).encode() + b'\n')
                    with stream.makefile('rb') as reader:
                        line = reader.readline(1_048_577)
                assert len(line) <= 1_048_576 and line.endswith(b'\n')
                response = json.loads(line)
                report['requests'].append({'method': method, 'error': response.get('error', {}).get('code'), 'side_effect_state': response.get('error', {}).get('side_effect_state')})
                return response
            def goal_database_state():
                with sqlite3.connect((runtime / 'baton.sqlite3').resolve().as_uri() + '?mode=ro', uri=True, timeout=1, isolation_level=None) as database:
                    database.execute('PRAGMA query_only=ON')
                    database.execute('BEGIN')
                    row = database.execute('SELECT (SELECT count(*) FROM goal_scopes),(SELECT count(*) FROM goal_plan_revisions),(SELECT count(*) FROM attempts),(SELECT COALESCE(max(sequence),0) FROM events)').fetchone()
                    return dict(zip(['scope_count', 'plan_count', 'attempt_count', 'sequence'], row))
            # Trusted private fixture setup, outside the HTTP allowlist. This
            # simulates choosing a generated directory, not an OS owner dialog
            # or approval of any grant/Goal/model/workspace.
            project_directory = Path(temporary) / 'goal-readonly-project'
            project_directory.mkdir(mode=0o700)
            (project_directory / 'generated.txt').write_text('Generated readonly project fixture; no execution authority.\n')
            fixture_project = ipc('projects.import', {'path': str(project_directory), 'name': 'Goal readonly generated project'}, key='goal-readonly-project')['result']
            report['fixture_project'] = {'id': fixture_project['id'], 'source': 'real Core projects.import over private Unix IPC', 'os_file_dialog': 'not_run', 'goal_authority': 'not_created'}
            class Handler(http.server.SimpleHTTPRequestHandler):
                def log_message(self, *_args):
                    pass
                def do_POST(self):
                    origin = f'http://127.0.0.1:{self.server.server_port}'
                    if self.path != '/__test_ipc' or self.headers.get('Origin') != origin or self.headers.get('Content-Type') != 'application/json':
                        self.send_error(403)
                        return
                    length = int(self.headers.get('Content-Length', '0'))
                    if not 0 < length <= 65536:
                        self.send_error(413)
                        return
                    try:
                        body = json.loads(self.rfile.read(length))
                        command, values = body['command'], body.get('args') or {}
                        allowed = {
                            'system_snapshot': ('system.snapshot', {}, set()),
                            'projects_list': ('projects.list', {}, set()),
                            'connections_list': ('connections.list', {}, set()),
                            'sessions_list': ('sessions.list', {}, set()),
                            'validation_policies_list': ('validation_policies.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'validations_list': ('validations.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'data_validation_policies_list': ('data_validation_policies.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'data_validations_list': ('data_validations.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'command_validation_policies_list': ('command_validation_policies.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'command_validations_list': ('command_validations.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'workspaces_resolve': ('workspaces.resolve', values.get('selection') or {}, {'selection'}),
                            'workspaces_list': ('workspaces.list', {'project_id': values.get('projectId', '')}, {'projectId'}),
                            'grants_list': ('grants.list', {'project_id': values.get('projectId', '')}, {'projectId'}),
                            'goal_scopes_list': ('goal_scopes.list', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'events_subscribe': ('events.subscribe', {'cursor': values.get('cursor', 0), 'limit': values.get('limit', 100)}, {'cursor', 'limit'}),
                            'tasks_get': ('tasks.get', {'task_id': values.get('taskId', '')}, {'taskId'}),
                            'tasks_history': ('tasks.history', {'task_id': values.get('taskId', ''), 'before': values.get('before'), 'after': values.get('after'), 'limit': values.get('limit', 60)}, {'taskId', 'before', 'after', 'limit'}),
                            'tasks_create': ('tasks.create', {'goal': values.get('goal', ''), **({'project_id': values['projectId']} if values.get('projectId') else {})}, {'goal', 'projectId', 'idempotencyKey'}),
                            'tasks_cancel': ('tasks.cancel', {'task_id': values.get('taskId', '')}, {'taskId', 'expectedRevision', 'idempotencyKey'}),
                        }
                        if command not in allowed:
                            self.send_error(403)
                            return
                        method, params, keys = allowed[command]
                        if not isinstance(values, dict) or set(values) - keys:
                            self.send_error(400)
                            return
                        response = ipc(method, params, values.get('idempotencyKey'), values.get('expectedRevision'))
                        raw = json.dumps(response).encode()
                        self.send_response(200)
                        self.send_header('Content-Type', 'application/json')
                        self.send_header('Content-Length', str(len(raw)))
                        self.end_headers()
                        self.wfile.write(raw)
                    except (OSError, ValueError, KeyError, AssertionError):
                        self.send_error(502)
            server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), partial(Handler, directory=str(frontend)))
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            url = f'http://127.0.0.1:{server.server_port}'
            with sync_playwright() as playwright:
                browser = (playwright.chromium.connect_over_cdp(args.cdp_url) if args.cdp_url
                           else playwright.chromium.launch(executable_path=args.chromium, headless=True,
                                                           args=['--disable-dev-shm-usage']))
                report['browser_transport'] = 'CDP' if args.cdp_url else 'Playwright'
                report['browser_version'] = browser.version
                report['playwright_version'] = importlib.metadata.version('playwright')
                context = browser.new_context(viewport={'width': 1488, 'height': 981}, locale='zh-CN')
                context.add_init_script("""localStorage.setItem('agentbaton.language','zh');window.__TAURI_INTERNALS__={invoke:async(command,args)=>{const response=await fetch('/__test_ipc',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({command,args})});if(!response.ok)throw new Error('Test adapter transport unavailable');return response.json();}};""")
                context.route('**/*', lambda route: route.continue_() if route.request.url.startswith(url + '/') else route.abort())
                page = context.new_page()
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.goto(url)
                page.get_by_text('本地后台已连接', exact=True).wait_for()
                new_card = page.get_by_test_id('new-task-card')
                expect(new_card).to_be_visible()
                expect(page.locator('.task-grid > :first-child')).to_have_attribute('data-testid', 'new-task-card')
                expect(page.get_by_test_id('task-card')).to_have_count(0)
                expect(page.locator('main textarea')).to_have_count(0)
                passed('empty workspace keeps first creation card and has no inline composer or sample task')
                goals = ['梳理工作区权限边界', '整理已记录的测试证据', '检查取消与恢复状态', '准备开发安装包验收清单', '检查项目配置的来源']
                task_ids = []
                for index, goal in enumerate(goals):
                    new_card.click()
                    guide = page.get_by_role('dialog', name='新建任务', exact=True)
                    task_goal = guide.locator('#task-creation-goal')
                    expect(task_goal).to_be_focused()
                    expect(guide.get_by_test_id('save-task-draft')).to_be_disabled()
                    guide.get_by_role('combobox', name='所属项目', exact=True).select_option(fixture_project['id'])
                    task_goal.fill(goal)
                    if index == 0:
                        creation_image = output / 'create-task.png'
                        page.screenshot(path=str(creation_image))
                        report['screenshots'].append(str(creation_image))
                        guide.get_by_test_id('save-configure-task').click()
                        setup = page.get_by_role('dialog', name='执行与授权', exact=True)
                        expect(setup.get_by_text('第 2 步，共 2 步', exact=True)).to_be_visible()
                        expect(setup.get_by_text(goal, exact=True)).to_be_visible()
                        expect(setup.locator('#session-workspace')).to_be_enabled()
                        expect(setup.get_by_role('alert')).to_have_count(0)
                        assert any(item['method'] == 'workspaces.resolve' and item['error'] is None for item in report['requests'])
                        expect(setup.get_by_role('button', name='创建有界执行授权', exact=True, include_hidden=True)).to_be_disabled()
                        execution_image = output / 'configure-task.png'
                        page.screenshot(path=str(execution_image))
                        report['screenshots'].append(str(execution_image))
                        setup.get_by_test_id('finish-task-configuration').click()
                    else:
                        guide.get_by_test_id('save-task-draft').click()
                    thread_view = page.get_by_test_id('task-thread')
                    thread_view.wait_for()
                    task_ids.append(thread_view.get_attribute('data-task-id'))
                    assert page.get_by_role('heading', name=goal, exact=True).is_visible()
                    task = ipc('tasks.get', {'task_id': task_ids[-1]})['result']
                    assert task['state'] == 'draft' and task['project_id'] == fixture_project['id']
                    assert thread_view.get_by_role('button', name='配置执行', exact=True).is_visible()
                    assert page.get_by_test_id('task-creation-form').count() == 0
                    assert page.get_by_test_id('task-message-form').count() == 0
                    page.get_by_role('button', name='返回任务', exact=True).click()
                assert len(set(task_ids)) == 5
                passed('five actual UI drafts persisted through Unix IPC', task_ids=task_ids)
                page.get_by_role('button', name='快捷对话', exact=True).click()
                assert page.get_by_role('button', name='发送到已有会话', exact=True).count() == 0
                assert page.get_by_role('button', name='独立对话', exact=True).is_visible()
                disclosure(page, '从摘要创建任务').press('Enter')
                page.get_by_label('草稿上下文', exact=True).fill('检查只读配置输入')
                page.get_by_role('button', name='转为任务', exact=True).click()
                dialog = page.get_by_role('dialog', name='从此摘要创建任务')
                assert dialog.is_visible()
                page.get_by_label('选定摘要', exact=True).fill('仅将此审核摘要保存为任务')
                dialog.locator('select').select_option(fixture_project['id'])
                dialog.get_by_role('button', name='创建任务草稿', exact=True).click()
                page.get_by_test_id('task-thread').wait_for()
                assert page.get_by_role('heading', name='仅将此审核摘要保存为任务').is_visible()
                page.get_by_role('button', name='返回任务', exact=True).click()
                passed('reviewed quick-context summary converts to actual draft, standalone model send unavailable')
                for state, count in [('active', 0), ('all', 6)]:
                    page.get_by_role('button', name='项目与工作区', exact=True).click()
                    projects = page.get_by_role('dialog', name='项目与工作区', exact=True)
                    projects.get_by_label('任务状态筛选', exact=True).select_option(state)
                    projects.get_by_role('button', name='关闭', exact=True).click()
                    expect(page.get_by_test_id('task-card')).to_have_count(count)
                    expect(page.locator('.task-grid > :first-child')).to_have_attribute('data-testid', 'new-task-card')
                passed('truthful recorded-state filtering')
                new_card.click()
                guide = page.get_by_role('dialog', name='新建任务', exact=True)
                guide.locator('#task-creation-goal').fill('任' * 6000)
                guide.get_by_test_id('save-task-draft').click()
                expect(guide.get_by_role('alert')).to_be_visible()
                assert any(item['error'] == 'INVALID_REQUEST' for item in report['requests'])
                assert len(ipc('system.snapshot', {})['result']['tasks']) == 6
                guide.locator('#task-creation-goal').fill('')
                guide.get_by_role('button', name='关闭', exact=True).click()
                expect(new_card).to_be_focused()
                expect(page.locator('main textarea')).to_have_count(0)
                passed('real core rejects oversized UTF-8 goal without inserting a task')
                for width, height in [(1488, 981), (1440, 900), (1024, 768), (390, 844)]:
                    page.set_viewport_size({'width': width, 'height': height})
                    page.wait_for_timeout(50)
                    layout = page.evaluate("""() => {
                        const grid = document.querySelector('.task-grid');
                        const dock = document.querySelector('.workspace-dock').getBoundingClientRect();
                        const header = document.querySelector('.appbar').getBoundingClientRect();
                        const leaves = [...document.querySelectorAll('body *')].filter(e => e.getClientRects().length && e.textContent.trim() && !e.children.length);
                        return {
                            columns: getComputedStyle(grid).gridTemplateColumns.split(' ').length,
                            overflow: document.documentElement.scrollWidth > innerWidth,
                            hasSidebar: !!document.querySelector('.sidebar'),
                            headerTop: header.top, dockBottom: dock.bottom, height: innerHeight,
                            palette: getComputedStyle(document.documentElement).colorScheme,
                            fonts: [...new Set(leaves.map(e => getComputedStyle(e).fontSize))],
                            weights: [...new Set(leaves.map(e => Number(getComputedStyle(e).fontWeight)))],
                            brandWeight: Number(getComputedStyle(document.querySelector('.brand')).fontWeight),
                            titleWeight: Number(getComputedStyle(grid.querySelector('h2')).fontWeight)
                        };
                    }""")
                    assert layout['columns'] == (2 if width == 390 else 6), layout
                    assert not layout['overflow'] and not layout['hasSidebar'], layout
                    expect(page.locator('.task-grid > :first-child')).to_have_attribute('data-testid', 'new-task-card')
                    expect(page.locator('main .composer-wrap')).to_have_count(0)
                    assert layout['headerTop'] == 0 and layout['dockBottom'] == layout['height'], layout
                    assert layout['palette'] == 'dark', layout
                    assert set(layout['fonts']) <= {'12px', '14px', '16px', '20px', '24px', '28px'}, layout
                    assert set(layout['weights']) <= {400, 500, 600, 650, 700}, layout
                    assert layout['brandWeight'] == 700 and layout['titleWeight'] == 600, layout
                    if width in (1024, 390):
                        search = page.get_by_role('button', name='搜索', exact=True)
                        workspace = page.get_by_role('button', name='任务工作区', exact=True)
                        for control in (search, workspace):
                            expect(control).to_be_visible()
                            if width == 390:
                                bounds = control.bounding_box()
                                assert bounds['width'] >= 44 and bounds['height'] >= 44, bounds
                        preferences = page.get_by_role('button', name='配置', exact=True)
                        preferences.click()
                        sheet = page.get_by_role('dialog', name='配置', exact=True)
                        expect(sheet.get_by_role('combobox', name='语言', exact=True)).to_be_visible()
                        appearance = sheet.get_by_role('radiogroup', name='外观', exact=True)
                        expect(appearance.get_by_role('radio', name='One Half Dark', exact=True)).to_be_checked()
                        expect(appearance.get_by_role('radio')).to_have_count(4)
                        expect(appearance.get_by_role('radio', name='Catppuccin Latte', exact=True)).to_be_visible()
                        page.keyboard.press('Escape')
                        expect(preferences).to_be_focused()
                        passed('workspace navigation, configuration and localized focus restore', width=width)
                    screenshot = output / f'home-{width}x{height}.png'
                    page.screenshot(path=str(screenshot))
                    report['screenshots'].append(str(screenshot))
                    passed(f'home layout {width}x{height}', **layout)
                    page.get_by_test_id('task-card').last.scroll_into_view_if_needed()
                    bounds = page.evaluate("""()=>({last:document.querySelector('.task-card:last-child').getBoundingClientRect().bottom,dock:document.querySelector('.workspace-dock').getBoundingClientRect().top})""")
                    assert bounds['last'] <= bounds['dock'], bounds
                    passed(f'last card remains accessible above the dock {width}x{height}')
                    page.get_by_test_id('task-card').first.click()
                    page.get_by_test_id('task-thread').wait_for()
                    assert page.get_by_test_id('task-card').count() == 0
                    screenshot = output / f'task-{width}x{height}.png'
                    page.screenshot(path=str(screenshot))
                    report['screenshots'].append(str(screenshot))
                    before_integrity = ipc('system.snapshot', {})['result']['sequence']
                    selected_task = page.get_by_test_id('task-thread').get_attribute('data-task-id')
                    actual_task = next(task for task in ipc('system.snapshot', {})['result']['tasks'] if task['id'] == selected_task)
                    assert actual_task['project_id'] == fixture_project['id']
                    integrity_reads = [
                        page.expect_response(
                            lambda response, command=command: response.url == url + '/__test_ipc'
                            and response.request.post_data_json.get('command') == command
                        )
                        for command in ('validation_policies_list', 'validations_list')
                    ]
                    with integrity_reads[0] as policy_read, integrity_reads[1] as record_read:
                        page.get_by_role('tab', name='产物', exact=True).click()
                    for response in (policy_read.value, record_read.value):
                        assert response.ok and response.json()['result'] == []
                    page.get_by_text('尚无产物完整性记录。', exact=True).wait_for()
                    page.wait_for_function("()=>[...document.querySelectorAll('button')].some(button=>button.textContent==='刷新完整性记录'&&!button.disabled)")
                    assert any(request['method'] == 'validation_policies.list' and request['error'] is None for request in report['requests'])
                    assert any(request['method'] == 'validations.list' and request['error'] is None for request in report['requests'])
                    integrity_boundary = page.get_by_text('文件完整性检查，不代表代码正确、任务验收或合入授权。', exact=True)
                    assert not integrity_boundary.is_visible()
                    disclosure(page, '文件检查策略与历史').press('Enter')
                    page.locator('summary').filter(has_text=re.compile('^审阅文件检查策略$')).click()
                    assert integrity_boundary.is_visible()
                    assert page.locator('.artifact-validation').get_by_text('请先停止并对账本任务的已登记会话，再批准文件检查。', exact=True).is_visible()
                    assert page.get_by_role('button', name='在原生负责人对话框中审阅', exact=True).is_disabled()
                    artifact_screenshot = output / f'artifacts-{width}x{height}.png'
                    page.screenshot(path=str(artifact_screenshot))
                    report['screenshots'].append(str(artifact_screenshot))
                    assert ipc('system.snapshot', {})['result']['sequence'] == before_integrity
                    assert not any(request['method'] in ['validation_policies.propose', 'approvals.finalize', 'validations.run'] for request in report['requests'])
                    passed(f'actual read-only integrity lists and no fabricated validation {width}x{height}', task_id=selected_task)
                    disclosure(page, '文件检查策略与历史').click()
                    advanced = disclosure(page, '高级验证')
                    assert not advanced.evaluate('(e)=>e.parentElement.open')
                    advanced.press('Enter')
                    data_panel = page.get_by_test_id('data-contract-validation')
                    data_panel.wait_for()
                    data_panel.locator('summary').filter(has_text=re.compile('^数据合同验证$')).click()
                    data_panel.get_by_text('尚无数据合同记录。', exact=True).wait_for()
                    data_form = disclosure(data_panel, '审阅数据合同')
                    assert not data_form.evaluate('(e)=>e.parentElement.open')
                    data_form.press('Enter')
                    page.wait_for_function("()=>document.querySelector('[data-testid=\"data-contract-validation\"] form>fieldset')?.disabled===false")
                    assert data_panel.get_by_role('button', name='刷新数据合同记录', exact=True).is_enabled()
                    assert data_panel.get_by_role('button', name='在原生对话框中审阅数据合同', exact=True).is_disabled()
                    assert any(request['method'] == 'data_validation_policies.list' and request['error'] is None for request in report['requests'])
                    assert any(request['method'] == 'data_validations.list' and request['error'] is None for request in report['requests'])
                    assert not page.evaluate('document.documentElement.scrollWidth > innerWidth')
                    data_screenshot = output / f'data-contract-{width}x{height}.png'
                    page.screenshot(path=str(data_screenshot))
                    report['screenshots'].append(str(data_screenshot))
                    assert ipc('system.snapshot', {})['result']['sequence'] == before_integrity
                    assert not any(request['method'] in ['data_validation_policies.propose', 'approvals.finalize', 'data_validations.run'] for request in report['requests'])
                    passed(f'actual read-only data contract lists and no fabricated validation {width}x{height}', task_id=selected_task)
                    data_panel.locator('summary').filter(has_text=re.compile('^数据合同验证$')).click()
                    command_panel = page.get_by_test_id('command-validation')
                    command_panel.wait_for()
                    assert not command_panel.locator(':scope > details').evaluate('(e)=>e.open')
                    command_panel.locator('summary').filter(has_text=re.compile('^固定命令验证$')).click()
                    command_panel.get_by_text('尚无命令观测记录。', exact=True).wait_for()
                    command_form = disclosure(command_panel, '审阅固定命令')
                    assert not command_form.evaluate('(e)=>e.parentElement.open')
                    command_form.press('Enter')
                    page.wait_for_function("()=>document.querySelector('[data-testid=\"command-validation\"] form>fieldset')?.disabled===false")
                    assert command_panel.get_by_role('button', name='刷新命令记录', exact=True).is_enabled()
                    assert command_panel.get_by_role('button', name='在原生对话框中审阅命令', exact=True).is_disabled()
                    assert command_panel.get_by_role('alert').count() == 0
                    for method in ['command_validation_policies.list', 'command_validations.list']:
                        assert any(request['method'] == method and request['error'] is None for request in report['requests'])
                    assert not page.evaluate('document.documentElement.scrollWidth > innerWidth')
                    command_screenshot = output / f'command-contract-{width}x{height}.png'
                    page.screenshot(path=str(command_screenshot))
                    report['screenshots'].append(str(command_screenshot))
                    assert ipc('system.snapshot', {})['result']['sequence'] == before_integrity
                    assert not any(request['method'] in ['command_validation_policies.propose', 'approvals.finalize', 'command_validations.run', 'command_validations.cancel'] for request in report['requests'])
                    passed(f'actual read-only command lists and no fabricated execution {width}x{height}', task_id=selected_task)
                    before_goal = goal_database_state()
                    assert all(before_goal[field] == 0 for field in ['scope_count', 'plan_count', 'attempt_count'])
                    goal_request_start = len(report['requests'])
                    page.locator('#tab-details').click()
                    goal_panel = page.get_by_test_id('goal-planning')
                    goal_panel.wait_for()
                    assert not goal_panel.locator(':scope > details').evaluate('(e)=>e.open')
                    goal_panel.locator(':scope > details > summary').click()
                    setup_scope = goal_panel.get_by_test_id('goal-scope-setup')
                    setup_scope.locator('summary').first.wait_for()
                    assert not setup_scope.evaluate('(e)=>e.open')
                    setup_scope.locator('summary').first.press('Enter')
                    page.wait_for_function("()=>document.querySelector('[data-testid=\"goal-planning\"] form>fieldset')?.disabled===false&&document.querySelector('[data-testid=\"goal-planning\"] [aria-busy]')?.getAttribute('aria-busy')==='false'")
                    goal_panel.get_by_text('需要已有且有效的本地根授予，请先登记并原生批准其精确执行范围。', exact=True).wait_for()
                    assert goal_panel.get_by_role('button', name='刷新 Goal 记录', exact=True).is_enabled()
                    assert goal_panel.get_by_role('button', name='在原生对话框中审阅 Goal 范围', exact=True).is_disabled()
                    assert goal_panel.get_by_role('alert').count() == 0
                    for name in ['保存初始计划提议', '保存修订计划提议', '读取就绪预览']:
                        actions = goal_panel.get_by_role('button', name=name, exact=True)
                        assert actions.count() == 0 or all(actions.nth(index).is_disabled() for index in range(actions.count()))
                    for method in ['grants.list', 'goal_scopes.list']:
                        assert any(request['method'] == method and request['error'] is None for request in report['requests'][goal_request_start:])
                    after_goal = goal_database_state()
                    assert before_goal == after_goal
                    assert ipc('system.snapshot', {})['result']['sequence'] == before_goal['sequence']
                    assert not any(request['method'] in ['goal_scopes.propose', 'goal_scopes.revoke', 'goal_plans.propose', 'goal_plans.revise', 'goal_plans.ready_preview', 'goal_plans.dispatch', 'goal_plans.reserve', 'goal_plans.accept', 'approvals.finalize'] for request in report['requests'])
                    assert not page.evaluate('document.documentElement.scrollWidth > innerWidth')
                    goal_screenshot = output / f'goal-readonly-{width}x{height}.png'
                    page.screenshot(path=str(goal_screenshot))
                    report['screenshots'].append(str(goal_screenshot))
                    passed(f'actual read-only empty Goal scope and disabled-or-absent writes {width}x{height}', task_id=selected_task, before_database=before_goal, after_database=after_goal, native_owner_dialog='not_run', dispatch='not_run')
                    page.get_by_role('button', name='返回任务', exact=True).click()
                page.set_viewport_size({'width': 1488, 'height': 981})
                page.get_by_role('button', name='搜索', exact=True).click()
                search = page.get_by_role('dialog', name='搜索任务')
                page.get_by_role('textbox', name='搜索任务', exact=True).fill(goals[0])
                assert search.get_by_role('button', name=re.compile(goals[0])).count() == 1
                page.keyboard.press('Escape')
                assert page.get_by_role('dialog').count() == 0
                assert page.get_by_role('button', name='搜索', exact=True).evaluate('(e)=>e===document.activeElement')
                page.keyboard.press('Control+k')
                page.get_by_role('dialog', name='搜索任务').wait_for()
                page.keyboard.press('Escape')
                passed('keyboard command search, Escape and focus restore')
                preferences = page.get_by_role('button', name='配置', exact=True)
                preferences.click()
                settings = page.get_by_role('dialog', name='配置', exact=True)
                expect(settings.get_by_role('button', name='关闭', exact=True)).to_be_focused()
                general = settings.get_by_role('button', name='常规', exact=True)
                hosts = settings.get_by_role('button', name='主机', exact=True)
                for retired in ('后台', '恢复'):
                    expect(settings.get_by_role('button', name=retired, exact=True)).to_have_count(0)
                expect(general).to_have_attribute('aria-pressed', 'true')
                configuration_image = output / 'configuration-general.png'
                page.screenshot(path=str(configuration_image), animations='disabled')
                report['screenshots'].append(str(configuration_image))
                page.keyboard.press('Tab')
                expect(general).to_be_focused()
                page.keyboard.press('Tab')
                expect(hosts).to_be_focused()
                page.keyboard.press('Enter')
                expect(hosts).to_have_attribute('aria-pressed', 'true')
                page.keyboard.press('Escape')
                expect(preferences).to_be_focused()
                passed('dock configuration exposes General and Hosts with keyboard navigation and focus return')
                page.get_by_role('button', name='项目与工作区', exact=True).click()
                projects = page.get_by_role('dialog', name='项目与工作区', exact=True)
                projects.get_by_role('combobox', name='项目', exact=True).select_option('')
                close = projects.get_by_role('button', name='关闭', exact=True)
                import_summary = disclosure(projects, '导入项目')
                assert import_summary.evaluate('(e)=>!e.parentElement.open')
                project_record = projects.locator('.task-list button').last
                close.focus()
                page.keyboard.press('Shift+Tab')
                expect(project_record).to_be_focused()
                page.keyboard.press('Shift+Tab')
                expect(import_summary).to_be_focused()
                page.keyboard.press('Tab')
                expect(project_record).to_be_focused()
                page.keyboard.press('Tab')
                expect(close).to_be_focused()
                page.keyboard.press('Escape')
                passed('actual projects modal wraps focus without entering closed details')
                page.get_by_test_id('task-card').first.click()
                page.get_by_role('button', name='配置执行', exact=True).click()
                execution = page.get_by_role('dialog', name='执行与授权', exact=True)
                limits = disclosure(execution, '高级设置').first
                assert not limits.evaluate('(e)=>e.parentElement.open')
                limits.press('Enter')
                duration = execution.locator('#grant-duration')
                assert duration.is_visible()
                assert duration.get_attribute('max') == '3600'
                duration.fill('3601')
                assert duration.evaluate('(e)=>e.validity.rangeOverflow')
                permission = execution.get_by_test_id('session-scope-review')
                assert not permission.evaluate('(e)=>e.open')
                permission.locator('summary').first.press('Enter')
                assert execution.get_by_role('button', name='创建有界执行授权', exact=True).is_disabled()
                duration.fill('3600')
                assert duration.evaluate('(e)=>e.validity.valid')
                page.keyboard.press('Escape')
                page.get_by_role('button', name='返回任务', exact=True).click()
                passed('actual grant duration input enforces3600second core boundary; no unsupported grant sent')
                page.emulate_media(reduced_motion='reduce')
                assert page.get_by_test_id('task-card').first.evaluate('(e)=>getComputedStyle(e).transitionDuration') == '0s'
                passed('reduced motion disables product transitions')
                page.get_by_test_id('task-card').first.click()
                page.get_by_role('tab', name='详情', exact=True).click()
                page.get_by_role('button', name='请求取消', exact=True).click()
                page.get_by_text('已停止（已确认）', exact=True).wait_for()
                cancel = page.get_by_role('button', name='请求取消', exact=True)
                assert cancel.count() == 0 or cancel.is_disabled()
                passed('actual never-dispatched draft cancellation is confirmed by core evidence')
                page.get_by_role('button', name='返回任务', exact=True).click()
                page.get_by_role('button', name='历史', exact=True).click()
                history = page.get_by_role('dialog', name='历史', exact=True)
                expect(history.get_by_text('已创建任务', exact=True)).to_have_count(6)
                expect(history.get_by_text('已确认停止', exact=True)).to_have_count(1)
                assert history.get_by_text('task.created', exact=True).filter(visible=True).count() == 0
                history.locator('.journal-list summary').filter(has_text='已创建任务').first.press('Enter')
                expect(history.get_by_text('task.created', exact=True).filter(visible=True)).to_have_count(1)
                history.locator('.journal-list summary').filter(has_text='已确认停止').press('Enter')
                expect(history.get_by_text('task.cancelled', exact=True).filter(visible=True)).to_have_count(1)
                passed('history uses actual journal events')
                assert not errors, errors
                passed('no browser runtime errors')
                context.close()
                browser.close()
            report['screenshot_sha256'] = {str(Path(name).name): hashlib.sha256(Path(name).read_bytes()).hexdigest() for name in report['screenshots']}
            (output / 'evidence.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
            print(json.dumps({'checks': len(report['checks']), 'screenshots': len(report['screenshots']), 'evidence': str(output / 'evidence.json')}, ensure_ascii=False))
        except BaseException:
            (output / 'failure-evidence.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
            raise
        finally:
            if server:
                server.shutdown()
                server.server_close()
            if thread:
                thread.join(timeout=2)
            if daemon.poll() is None:
                daemon.terminate()
                try:
                    daemon.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    daemon.kill()
                    daemon.wait(timeout=2)
            daemon_log.close()

if __name__ == '__main__':
    main()
