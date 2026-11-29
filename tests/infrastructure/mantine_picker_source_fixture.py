"""Restore exact pre-picker bytes before the protected historical driver inverses."""
import hashlib


PICKER_LAYERS = {
    'apps/desktop/src-tauri/src/bin/native_smoke.rs': (
        '57cf7b9826c7884bc5c2807f670a31696210702f7317a2880cb5457802e7c6ad',
        '58721865993d21d3aa7a34be91ae1080bcb850f9c157e7daa9611bf7d5f8ee9c',
        (
            (977, 1030, 'fa2999f733175f27b92885f90dd94af4f2c9b68494002423e42ef94d5ad09235',
             b''),
            (1193, 1197, '00ef4fd713fa3825b38df8651b7ed528919f0487371514832429508f4a996137',
             b''),
            (1277, 1293, 'f5335081f5ac5110a9fd9c29a3d2464aac65ff7d8449764fcc4209e4b9a0071a',
             b"  let projectSelect;\n  while(!(projectSelect=document.querySelector('.composer-project select'))||![...projectSelect.options].some(option=>option.value===fixtureProject.id)){require(Date.now()<deadline,'real project composer choice did not load');await new Promise(r=>setTimeout(r,25));}\n  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(projectSelect,fixtureProject.id);\n  projectSelect.dispatchEvent(new Event('change',{bubbles:true}));\n"),
        ),
    ),
    'apps/desktop/tests/integration-real-ipc.py': (
        '53f56d613c667c3d5f9b5ce2d185c45f0ff57512afe41f18a139ff688f11c730',
        'f730621d77cb75f94e214794615b1125ba0f33cc454431a3432a8b43e8ddd0bb',
        (
            (66, 74, '247bdef43c8f08c6d7b54852dbc2dd420f9d21a08b8e9d78d7dabddd3b52126b',
             b''),
            (1173, 1174, '408625249215eaa680911df331f187abc4751eea2ddf5772172eee984bdfea84',
             b"        panel.get_by_label('Existing local target branch').select_option(TARGET)\n"),
        ),
    ),
    'apps/desktop/tests/task-workspace-binding-real-ipc.py': (
        '70a863151723706e26616a378b4d0d1572fcbbea4f907a7927b0b2ba278d0b51',
        '9c5a21b9a1964fb478ef1e0405ef36bf7652c28d658dbaf89c7b5ae20902595d',
        (
            (57, 79, 'cff017d0ed24201b7a2e98056d2abccbf71d10961bd6568334f8ac4f70fc0bbf',
             b''),
            (944, 947, '65d68865dc206f46464442aa6f8ebd8fac65ff25ec77959aeb7ae531f501b369',
             b"            expect(dialog.locator('#session-task')).to_have_value(current_task['id'])\n            expect(dialog.locator('#session-project')).to_have_value(project['id'])\n            expect(dialog.locator('#session-workspace')).to_have_value(workspace_id)\n"),
            (950, 954, '856e41924455185ad7a425c7bba437db7fb00c898cffa834c03ba7780f50e566',
             b"            expect(dialog.locator('#session-connection')).to_have_value('')\n            expect(dialog.locator('#session-connection option')).to_have_count(1)\n            expect(dialog.locator('#session-grant')).to_have_value('')\n            expect(dialog.locator('#session-grant option')).to_have_count(1)\n"),
            (968, 969, '4546f54baa2c48130180ab8f5b6587889cad3cafb7aaa42e134ba6264763b41b',
             b"        dialog.locator('#session-task').select_option(tasks[0]['id'])\n"),
            (971, 972, '60ac923ed3a2417751be23d69949a6a36b71809c11791353f81b09bfffabed04',
             b"        dialog.locator('#session-task').select_option(tasks[1]['id'])\n"),
            (981, 982, 'b69806c5f6ec2cccf7e8617d699807032cccd3534c02258f7d501e5da18fe429',
             b"        expect(dialog.locator('#session-workspace')).to_have_value(b1['receipt']['workspace_id'])\n"),
            (1017, 1018, 'a2763ca942384cf22eb0b7b41f6326ad29a204cf863a332a5b194c47734f86be',
             b"        click(page.locator('.appbar'), 'Refresh')\n"),
            (1078, 1079, 'cb5aff24b4ac0440351d507569079fc9b9f51761d86f61e835031c66a4bb3007',
             b"        expect(dialog.locator('#session-workspace')).to_have_value(b3['receipt']['workspace_id'])\n"),
        ),
    ),
    'apps/desktop/tests/factory-child-goal-real-ipc.py': (
        '7e2df003b6ec45dbea0aa70103a49d592f0e99c2fd442d5b37aedc5b87c67657',
        '73470592d65790678a57a17bb14b13351f261902fc87411039e6ec5ff31c2e11',
        (
            (34, 35, 'e3610cbbec7e26d1ff5fb4cf9c5895fc97c49218907937721d334b12b62008c7',
             b"PLANNING_SHA256 = 'fe607d2c8bfeaf9ee34a0656b823bec9e00c11c9152501ebbd1e273bfbf79f39'\n"),
            (2043, 2045, 'a0d10e694c6dfff4e0c1805831e563451336753cfef6fd2f5ff21bc4836ca947',
             b"        planning.fixed_form_control(form,'Existing root Grant','select').select_option(grant['id'])\n        planning.fixed_form_control(form,'Existing connections','select').select_option([cid]);planning.fixed_form_control(form,'Existing workspaces','select').select_option([workspace['id']])\n"),
        ),
    ),
    'apps/desktop/tests/factory-child-planning-real-ipc.py': (
        '0a70100307a52439c63d66c537b98a0ab16e5b15fa76830276aa24155ced6c13',
        'fe607d2c8bfeaf9ee34a0656b823bec9e00c11c9152501ebbd1e273bfbf79f39',
        (
            (580, 591, 'ce9a89d69cb8df18daab45e562ca719c5d6d31f80bcd227a57dc8321ef5690b2',
             b''),
            (1203, 1206, 'c6486e4607a5a50f9233d830d48757125f8bfd96465e760ec684e17bcf108497',
             b"        fixed_form_control(form,'Existing root Grant','select').select_option(grant['id'])\n        fixed_form_control(form,'Existing connections','select').select_option([cid])\n        fixed_form_control(form,'Existing workspaces','select').select_option([workspace['id']])\n"),
        ),
    ),
}


# Each merged input restores the exact local-development predecessor.
# The older PR picker inputs above remain independently verifiable.
MERGED_PICKER_LAYERS = {
    'apps/desktop/src-tauri/src/bin/native_smoke.rs': (
        'db6d035ccfbeae862e671e7e761b79833892b03d55d4cc66127ece8113648371',
        '67510f9afe40fc664930807d6f2a9577839e087c29f5ca2ef0f840c392103d26',
        (
            (977, 1030, 'fa2999f733175f27b92885f90dd94af4f2c9b68494002423e42ef94d5ad09235',
             b''),
            (1193, 1197, '00ef4fd713fa3825b38df8651b7ed528919f0487371514832429508f4a996137',
             b''),
            (1277, 1293, 'f5335081f5ac5110a9fd9c29a3d2464aac65ff7d8449764fcc4209e4b9a0071a',
             b'  let projectSelect;\n'
             b"  while(!(projectSelect=document.querySelector('.composer-project select'))||![...projectSelect.options].some(option=>option.value===fixtureProject.id)){require(Date.now()<deadline,'real project composer choice did not load');await new Promise(r=>setTimeout(r,25));}\n"
             b"  Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(projectSelect,fixtureProject.id);\n"
             b"  projectSelect.dispatchEvent(new Event('change',{bubbles:true}));\n"),
        ),
    ),
    'apps/desktop/tests/integration-real-ipc.py': (
        'ec7a71f7c5a6fcfb12658706135f1bd35abe26cfaacdafddca51996d87fc6d96',
        '26d7f4fe8cd2e0518de4916bedb6ff42048f93a8c13824836de5982af0c1b7c8',
        (
            (66, 74, '247bdef43c8f08c6d7b54852dbc2dd420f9d21a08b8e9d78d7dabddd3b52126b',
             b''),
            (1186, 1187, '408625249215eaa680911df331f187abc4751eea2ddf5772172eee984bdfea84',
             b"        panel.get_by_label('Existing local target branch').select_option(TARGET)\n"),
        ),
    ),
    'apps/desktop/tests/task-workspace-binding-real-ipc.py': (
        'b10d95790a17050bf257024f40e233c9750dff8f4849ddb5d6bf126e73a7d890',
        'c92576a6340f0db76947a4abb214f82377c4efeac98ccc024e129f3c862d5698',
        (
            (57, 71, '3a182c40b1fe8e96099da53ab90392fa315e9259e3e5d952b30304e46f1945a3',
             b''),
            (947, 948, '5c9a9e77a88665dfdd71ee12b6f071f2435dc5ee42cdad3ec706e220d2804ad2',
             b"            dialog = page.get_by_role('dialog', name='Execution & approval', exact=True)\n"),
            (958, 959, '38b2a05dec1ec0578d07114037a7a3907b0155a941a29e5239bbf1cd623debda',
             b"            expect(dialog.locator('#session-workspace')).to_have_value(workspace_id)\n"),
            (961, 963, '431ec8fe9135495e492e7c5ec585aa05de506d50875cdc1d5acc432e33c8adee',
             b"            expect(dialog.locator('#session-connection')).to_have_value('')\n"
             b"            expect(dialog.locator('#session-connection option')).to_have_count(1)\n"),
            (980, 981, 'd2fc26273366565837d77416703f8deb541bfc372312f830fff53424ee2b706f',
             b"            dialog.get_by_role('button', name='Close', exact=True).click()\n"),
            (987, 988, 'b69806c5f6ec2cccf7e8617d699807032cccd3534c02258f7d501e5da18fe429',
             b"        expect(dialog.locator('#session-workspace')).to_have_value(b1['receipt']['workspace_id'])\n"),
            (990, 991, 'b1da92ea13c3e9c38b6dcc8ca3fc786a119209424de3a4193a8c832ef730f3e5',
             b"        dialog.get_by_role('button', name='Close', exact=True).click()\n"),
            (1023, 1024, 'a2763ca942384cf22eb0b7b41f6326ad29a204cf863a332a5b194c47734f86be',
             b"        click(page.locator('.appbar'), 'Refresh')\n"),
            (1088, 1089, 'cb5aff24b4ac0440351d507569079fc9b9f51761d86f61e835031c66a4bb3007',
             b"        expect(dialog.locator('#session-workspace')).to_have_value(b3['receipt']['workspace_id'])\n"),
            (1107, 1108, 'b1da92ea13c3e9c38b6dcc8ca3fc786a119209424de3a4193a8c832ef730f3e5',
             b"        dialog.get_by_role('button', name='Close', exact=True).click()\n"),
        ),
    ),
    'apps/desktop/tests/factory-child-goal-real-ipc.py': (
        '6a814394b6fa0d5cb2cdc74f8a25552b34039078b344a50451d15a4b50b11c5d',
        'e69b5b2c549404accbb4e55b0bd1c96d5e5cb928e93ebb0f3a281e4eeedcec1c',
        (
            (34, 35, '1519a0890f2427d68d39936f06cd30faa6d1f2ca29f9fd6955d7179e4b41c78d',
             b"PLANNING_SHA256 = '2cf813bc87db8e2f8ee5d7006815087117155bddafa56022486b1a2adc14d303'\n"),
            (2046, 2048, 'a0d10e694c6dfff4e0c1805831e563451336753cfef6fd2f5ff21bc4836ca947',
             b"        planning.fixed_form_control(form,'Existing root Grant','select').select_option(grant['id'])\n"
             b"        planning.fixed_form_control(form,'Existing connections','select').select_option([cid]);planning.fixed_form_control(form,'Existing workspaces','select').select_option([workspace['id']])\n"),
        ),
    ),
    'apps/desktop/tests/factory-child-planning-real-ipc.py': (
        '8ff2e9ed74f7e06b28c10ec61796060403f3392e883897fd0ba382f518c3afa0',
        '2cf813bc87db8e2f8ee5d7006815087117155bddafa56022486b1a2adc14d303',
        (
            (580, 591, 'ce9a89d69cb8df18daab45e562ca719c5d6d31f80bcd227a57dc8321ef5690b2',
             b''),
            (1205, 1208, 'c6486e4607a5a50f9233d830d48757125f8bfd96465e760ec684e17bcf108497',
             b"        fixed_form_control(form,'Existing root Grant','select').select_option(grant['id'])\n"
             b"        fixed_form_control(form,'Existing connections','select').select_option([cid])\n"
             b"        fixed_form_control(form,'Existing workspaces','select').select_option([workspace['id']])\n"),
        ),
    ),
}


def restore_mantine_picker_source(path, raw, *, error=AssertionError):
    if type(path) is not str or type(raw) is not bytes:
        return raw
    digest = hashlib.sha256(raw).hexdigest()
    for layer in (MERGED_PICKER_LAYERS.get(path), PICKER_LAYERS.get(path)):
        if layer is not None and digest == layer[0]:
            break
    else:
        return raw  # Historical and unknown inputs still face the unchanged inner pins.
    _, previous, spans = layer
    lines = raw.splitlines(keepends=True)
    for start, end, span_sha, replacement in reversed(spans):
        if hashlib.sha256(b''.join(lines[start:end])).hexdigest() != span_sha:
            raise error('Unexpected Mantine picker source span')
        lines[start:end] = replacement.splitlines(keepends=True)
    restored = b''.join(lines)
    if hashlib.sha256(restored).hexdigest() != previous:
        raise error('Mantine picker inverse did not restore the pinned predecessor')
    return restored
