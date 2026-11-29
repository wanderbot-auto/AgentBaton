"""Full-byte inverse of Task Workspace schema 19 driver and projector changes."""
import hashlib

DRIVER_PATH = "apps/desktop/tests/task-workspace-binding-real-ipc.py"
PROJECTOR_PATH = "scripts/record-task-workspace-ci-evidence.py"
DRIVER_PREVIOUS_SHA256 = "a4c0c4ef49a42c11000c25a135c664e121e47c5d94d3d1c90d5d22a47c5ce4b0"
DRIVER_CURRENT_SHA256 = "e83fdd4a10b11877a79e11b3691ca96db37460ee897f693eced5d368d44e3bdd"
DRIVER_INLINE_SHA256 = "9c5a21b9a1964fb478ef1e0405ef36bf7652c28d658dbaf89c7b5ae20902595d"
PROJECTOR_PREVIOUS_SHA256 = "dd602c15aac5429939a768ff5d3ff8cc7eab0d1c2c02fe8bed5ce4437fd9d1da"
PROJECTOR_CURRENT_SHA256 = "6f40d9aca7afb760f20c96ed9ba704160e8b9a3bbb618ec81a7651a9a8161a3f"
CURRENT_DRIVER_TABLES = (
    b"TABLES = tuple('''approval_proposals attempts budgets command_validation_policies\n"
    b'command_validation_runs command_workspace_fences connections conversation_budgets\n'
    b'conversation_dispatches conversation_turns conversations data_validation_policies\n'
    b'data_validation_runs data_workspace_creations data_workspace_previews data_workspace_receipts\n'
    b'dispatch_intents events execution_grants factory_attempts factory_budget_reservations\n'
    b'factory_child_goal_runs factory_child_plan_heads factory_child_plan_revisions factory_delegations\n'
    b'factory_handoffs factory_runs factory_scoped_handles factory_scopes factory_task_bindings\n'
    b'factory_task_lineage goal_external_action_journal goal_grant_revisions goal_graph_acceptances\n'
    b'goal_graph_candidates goal_graph_capabilities goal_graph_jobs goal_graph_owner_decisions\n'
    b'goal_graph_validations goal_ledgers goal_node_evidence goal_plan_heads goal_plan_proposals\n'
    b'goal_plan_revisions goal_run_nodes goal_run_reservations goal_runs goal_scopes host_registrations idempotency\n'
    b'integration_policies integrations integration_attempts integration_ref_fences\n'
    b'managed_workspaces projects session_runtime_snapshots session_turns sessions sqlite_sequence\n'
    b"tasks validation_policies validation_runs workspace_leases'''.split())\n"
)
CURRENT_DB_IMAGE = (
    b'def db_image(runtime):\n'
    b'    """All relational rows, including empty tables, sequence and FK state; never export DB bytes."""\n'
    b"    uri = (runtime / 'baton.sqlite3').absolute().as_uri() + '?mode=ro'\n"
    b'    with closing(sqlite3.connect(uri, uri=True, timeout=3)) as db:\n'
    b"        db.execute('PRAGMA query_only=ON')\n"
    b"        db.execute('BEGIN')\n"
    b"        version = db.execute('PRAGMA user_version').fetchone()\n"
    b'        require(version == (19,) and type(version[0]) is int)\n'
    b'        objects = db.execute("SELECT name, type, sql FROM main.sqlite_schema "\n'
    b'                             "WHERE type IN (\'table\',\'view\') ORDER BY name").fetchall()\n'
    b'        require({name for name, _, _ in objects} == set(TABLES)\n'
    b"                and all(kind == 'table' and type(sql) is str and sql.startswith('CREATE TABLE ')\n"
    b"                        for _, kind, sql in objects), 'Unexpected schema 19 table set')\n"
    b"        require(db.execute('SELECT 1 FROM main.host_registrations LIMIT 1').fetchone() is None,\n"
    b"                'Unexpected Host registration row')\n"
    b"        rows = {'host_registrations': []}\n"
    b'        for name in TABLES:\n'
    b"            if name == 'host_registrations':\n"
    b'                continue\n'
    b'            data = db.execute(\'SELECT * FROM main."\' + name + \'"\').fetchall()\n'
    b'            require(len(data) <= 10_000)\n'
    b'            rows[name] = sorted(repr(row) for row in data)\n'
    b"        require(not db.execute('PRAGMA foreign_key_check').fetchall())\n"
    b'        return rows\n'
    b'\n'
    b'\n'
)
PREVIOUS_DB_IMAGE = (
    b'def db_image(runtime):\n'
    b'    """All relational rows, including empty tables, sequence and FK state; never export DB bytes."""\n'
    b'    with sqlite3.connect(f\'file:{runtime / "baton.sqlite3"}?mode=ro\', uri=True, timeout=3) as db:\n'
    b"        db.execute('PRAGMA query_only=ON')\n"
    b"        db.execute('BEGIN')\n"
    b"        require(db.execute('PRAGMA user_version').fetchone()[0] == 18)\n"
    b'        names = [r[0] for r in db.execute("SELECT name FROM sqlite_schema WHERE type=\'table\' ORDER BY name")]\n'
    b'        rows = {}\n'
    b'        for name in names:\n'
    b"            require(bool(re.fullmatch(r'[A-Za-z0-9_]+', name)))\n"
    b'            data = db.execute(\'SELECT * FROM "\' + name + \'"\').fetchall()\n'
    b'            require(len(data) <= 10_000)\n'
    b'            rows[name] = sorted(repr(row) for row in data)\n'
    b"        require(not db.execute('PRAGMA foreign_key_check').fetchall())\n"
    b'        return rows\n'
    b'\n'
    b'\n'
)
CURRENT_PROBE = (
    b"        snapshot = result('system.snapshot', {})\n"
    b"        require(type(snapshot) is dict and type(snapshot.get('api_version')) is int and snapshot['api_version'] == 1\n"
    b"                and type(snapshot.get('database_schema_version')) is int and snapshot['database_schema_version'] == 19,\n"
    b"                'Actual private Core schema 19 required')\n"
    b'        no_execution(runtime)\n'
)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def replace(raw, current, previous):
    if raw.count(current) != 1:
        raise ValueError("Unexpected Task Workspace schema 19 source anchor")
    return raw.replace(current, previous, 1)


# Exact outer layer for the UI navigation update. Older guards run after it.
DRIVER_UI_SHA256 = "c92576a6340f0db76947a4abb214f82377c4efeac98ccc024e129f3c862d5698"
_UI_PARENT_SHA256 = "e83fdd4a10b11877a79e11b3691ca96db37460ee897f693eced5d368d44e3bdd"
_UI_EDITS = (
    (161, 167, "8b9e6e05cfe467360dcdbded2d57196de63a410cd9192b951452e4a242c636a6",
        (
            b''
        )),
    (846, 858, "fada7759a82a803b4a334a9ccf0332067217aa591fdb1b9bd64ec3394f77c882",
        (
            b''
        )),
    (875, 876, "017d3b77a86b759be07feb6e435b9ec692dd01aa393db312191c0efe70645a89",
        (
            b"        expect(panel.get_by_text('Filesystem identity revalidated', exact=True)).to_be_visible()\n"
        )),
    (900, 901, "017d3b77a86b759be07feb6e435b9ec692dd01aa393db312191c0efe70645a89",
        (
            b"        expect(panel.get_by_text('Filesystem identity revalidated', exact=True)).to_be_visible()\n"
        )),
    (927, 928, "f1983be914713737564854b71edc49ff031b42c60c55b0fee42003c1edca07c8",
        (
            b''
        )),
    (929, 930, "b716a3f1dd1d5c6b9e8b067b0d2d4e45b46b5559ffce43d8eafec877cc18aaeb",
        (
            b"            button = page.get_by_test_id('task-thread').locator('.thread-back').get_by_role('button', name='Execution & approval', exact=True)\n"
        )),
    (941, 944, "08e8f63adb95b173f418a47d744291436b8ee4261b78cb137ab73ccaf917bca9",
        (
            b"            expect(dialog.locator('#session-task')).to_have_value(current_task['id'])\n"
            b"            expect(dialog.locator('#session-project')).to_have_value(project['id'])\n"
        )),
    (947, 947, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        (
            b"            expect(dialog.get_by_text('Stored binding is not fresh filesystem evidence or execution permission. Native Owner confirmation and the Core\xe2\x80\x99s current admission checks still apply.', exact=False)).to_be_visible()\n"
        )),
    (949, 952, "8c1d1e858fbb66491cf4a7a21de739d72ed629b150bdce72269c510211cf3b29",
        (
            b"            expect(dialog.locator('#session-grant')).to_have_value('')\n"
            b"            expect(dialog.locator('#session-grant option')).to_have_count(1)\n"
        )),
    (953, 954, "661b9c7a877110c80cff6cfff4ae5c603fca565abf06bf9277f5010ce4fcde97",
        (
            b"            expect(dialog.get_by_role('button', name='Create managed session', exact=True)).to_be_disabled()\n"
        )),
    (963, 972, "c95a292a15bc4fededfcacfe4d37a879a19af24cb715e382a10fbcb9309f5680",
        (
            b'        # Switch the real Task selector in this same mounted dialog; do not\n'
            b"        # preserve Task2's workspace for Task1 or authorize either recipient.\n"
            b"        read_start = len(report['http'])\n"
            b"        dialog.locator('#session-task').select_option(tasks[0]['id'])\n"
            b"        verify_dialog(dialog, read_start, t1, b2['receipt']['workspace_id'])\n"
            b"        read_start = len(report['http'])\n"
            b"        dialog.locator('#session-task').select_option(tasks[1]['id'])\n"
            b"        verify_dialog(dialog, read_start, t2_after, b1['receipt']['workspace_id'])\n"
            b"        dialog.get_by_role('button', name='Close', exact=True).click()\n"
            b'        expect(dialog).to_have_count(0)\n'
            b"        # Also exercise initialTaskId from Task1's own thread on a new mount.\n"
            b"        page.get_by_role('button', name='Back to tasks', exact=True).click()\n"
            b'        panel = open_task(tasks[0])\n'
            b'        dialog, read_start = open_execution()\n'
            b"        verify_dialog(dialog, read_start, t1, b2['receipt']['workspace_id'])\n"
        )),
    (981, 982, "afda70975162ecb01b34419c9c5fe66ac6667f990e6c1ed92d32031ae90d26ab",
        (
            b"        require(all(entry['method'] in {*READS.values(), 'events.subscribe', 'tasks.get', 'workspaces.resolve', 'workspaces.list', 'grants.list'}\n"
        )),
    (1030, 1031, "9b1ecbe24f531ef16de68c7bc43862e7a4691a8f207ee2887034c21918eb17e6",
        (
            b''
        )),
    (1033, 1034, "661b9c7a877110c80cff6cfff4ae5c603fca565abf06bf9277f5010ce4fcde97",
        (
            b"            expect(dialog.get_by_role('button', name='Create managed session', exact=True)).to_be_disabled()\n"
        )),
    (1053, 1056, "ad3ed34b570256c1ca9e91d886466a2ee7cb5d8545a31cf62e5932c6f0c08a15",
        (
            b''
        )),
    (1077, 1077, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        (
            b"        expect(dialog.get_by_text('Stored binding is not fresh filesystem evidence or execution permission. Native Owner confirmation and the Core\xe2\x80\x99s current admission checks still apply.', exact=False)).to_be_visible()\n"
        )),
    (1085, 1086, "da017fd65d69d2bd999c1b5beaf8c40b936d01b312a4b336ca9a2cc7e95d4b05",
        (
            b"        require(all(e['method'] in {*READS.values(), 'events.subscribe', 'tasks.get', 'workspaces.resolve', 'workspaces.list', 'grants.list', 'workspaces.prepare_task_git'}\n"
        )),
    (1105, 1106, "017d3b77a86b759be07feb6e435b9ec692dd01aa393db312191c0efe70645a89",
        (
            b"        expect(panel.get_by_text('Filesystem identity revalidated', exact=True)).to_be_visible()\n"
        )),
)


def restore_ui_navigation(raw):
    if type(raw) is not bytes or hashlib.sha256(raw).hexdigest() != DRIVER_UI_SHA256:
        raise ValueError("UI navigation inverse requires the exact reviewed source")
    lines = raw.splitlines(keepends=True)
    for start, end, expected, old in reversed(_UI_EDITS):
        if not 0 <= start <= end <= len(lines) or hashlib.sha256(b''.join(lines[start:end])).hexdigest() != expected:
            raise ValueError("UI navigation source span changed")
        lines[start:end] = old.splitlines(keepends=True)
    result = b''.join(lines)
    if hashlib.sha256(result).hexdigest() != _UI_PARENT_SHA256:
        raise ValueError("UI navigation inverse did not recover the entire parent")
    return result


def restore_schema18_source(path, raw):
    if type(path) is not str or type(raw) is not bytes or path not in (DRIVER_PATH, PROJECTOR_PATH):
        raise ValueError("Expected raw Task Workspace bytes at a canonical source path")
    from tests.infrastructure.mantine_picker_source_fixture import restore_mantine_picker_source
    raw = restore_mantine_picker_source(path, raw, error=ValueError)
    if path == DRIVER_PATH:
        if digest(raw) == DRIVER_UI_SHA256:
            raw = restore_ui_navigation(raw)
        if digest(raw) == DRIVER_INLINE_SHA256:
            # Restore the exact schema 19 driver before reversing the schema migration.
            raw = replace(raw, b"page.get_by_role('region', name='Execution & approval', exact=True)",
                          b"page.get_by_role('dialog', name='Execution & approval', exact=True)")
            back = b"dialog.get_by_role('button', name='Back', exact=True).click()"
            if raw.count(back) != 3:
                raise ValueError("Unexpected inline Task Workspace return anchors")
            raw = raw.replace(back, b"dialog.get_by_role('button', name='Close', exact=True).click()")
            if digest(raw) != DRIVER_CURRENT_SHA256:
                raise ValueError("Task Workspace inverse did not restore the complete schema 19 driver")
        current, previous = DRIVER_CURRENT_SHA256, DRIVER_PREVIOUS_SHA256
        edits = (
            (b"real schema19 Owner Unix IPC", b"real schema18 Owner Unix IPC"),
            (b"from contextlib import closing\n", b""),
            (CURRENT_DRIVER_TABLES, b""),
            (CURRENT_DB_IMAGE, PREVIOUS_DB_IMAGE),
            (b"return {'schema': 19, 'no_execution_or_grants': True,",
             b"return {'schema': 18, 'no_execution_or_grants': True,"),
            (b"    manifest_raw = manifest_path.read_bytes()\n"
             b"    require(len(manifest_raw) <= 2_097_152)\n"
             b"    manifest = decode(manifest_raw)\n"
             b"    require(type(manifest) is dict and type(manifest.get('schema')) is int and manifest['schema'] == 19)\n",
             b"    manifest = decode(manifest_path.read_bytes())\n"
             b"    require(type(manifest.get('schema')) is int and manifest['schema'] == 18)\n"),
            (b"'manifest_sha256': sha(manifest_raw)",
             b"'manifest_sha256': sha(manifest_path.read_bytes())"),
            (CURRENT_PROBE, b""),
        )
    else:
        current, previous = PROJECTOR_CURRENT_SHA256, PROJECTOR_PREVIOUS_SHA256
        edits = (
            (b"goal_run_nodes goal_run_reservations goal_runs goal_scopes host_registrations idempotency",
             b"goal_run_nodes goal_run_reservations goal_runs goal_scopes idempotency"),
            (b"value['schema'] == 19", b"value['schema'] == 18"),
            (b"    require(counts['host_registrations'] == 0)\n", b""),
            (b"return {'schema': 19, 'driver_asserted_no_execution':",
             b"return {'schema': 18, 'driver_asserted_no_execution':"),
        )
    if digest(raw) != current:
        raise ValueError("Current Task Workspace source differs from the pinned file")
    for new, old in edits:
        raw = replace(raw, new, old)
    if digest(raw) != previous:
        raise ValueError("Task Workspace inverse did not restore the complete schema 18 file")
    return raw
