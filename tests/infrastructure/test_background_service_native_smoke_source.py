"""Pure strict source layers. No historical source, Native process or SQL executed."""
from pathlib import Path
import hashlib
import json
import re
import tomllib
import unittest

from tests.infrastructure.host19_native_smoke_source_fixture import (
    NATIVE_SMOKE_PATH,
    restore_native_smoke_before_schema19,
)
from tests.infrastructure.host19_native_webview_source_fixture import (
    NATIVE_WEBVIEW_PATHS,
    restore_native_runner_before_darwin_cleanup,
    restore_native_webview_before_schema19,
)
from tests.infrastructure.macos_ci_partition_source_fixture import normalize_partitioned_workflow, workflow_before_settings_removal
from tests.infrastructure.host_native_schema19_source_fixture import restore_settings_predecessor

from tests.infrastructure.host19_native_integration_owner_source_fixture import (
    SOURCE_LAYERS as INTEGRATION_OWNER_LAYERS,
    restore_integration_owner_before_schema19,
)

ROOT = Path(__file__).resolve().parents[2]
DESKTOP_DEV_PROFILE_LAYER = '''# This is a separate Cargo workspace. Match the root's runtime-sensitive dev
# overrides so the helper can reuse dependencies in one checkout-local target.
[profile.dev.package.libsqlite3-sys]
opt-level = 3

[profile.dev.package.agentbaton-core]
opt-level = 2
debug = 1

[profile.dev.package.agentbaton-workspaces]
opt-level = 2
debug = 1

[profile.dev.package.serde_json]
opt-level = 3
debug = 1

[profile.dev.package.serde_core]
opt-level = 3
debug = 1

[profile.dev.package.rusqlite]
opt-level = 2
debug = 1

'''


def previous_manifest():
    path = 'apps/desktop/src-tauri/Cargo.toml'
    return restore_settings_predecessor(path, (ROOT/path).read_bytes()).decode()


def strip_desktop_dev_profile_layer(manifest):
    """Peel only the reviewed dev profiles; retain the historical parent pin."""
    if manifest.count(DESKTOP_DEV_PROFILE_LAYER) != 1:
        raise ValueError('Expected exactly the reviewed desktop dev profiles')
    return manifest.replace(DESKTOP_DEV_PROFILE_LAYER, '', 1)



# Versioned Host registration dependency layer. These are complete immutable
# inputs, not a discovered baseline or permission to regenerate historical pins.
HOST_DESKTOP_LOCK_V1_SHA256 = '439c10289c6d0b2b130046b732cb46c8988ed3414636864eb0fda171261231b5'
PRE_HOST_DESKTOP_LOCK_SHA256 = 'f1ad092cfc6b1317d259831e197e160d100de8c6ef292b075104531276667515'
HOST_CORE_EDGE_V1 = (
    'name = "agentbaton-core"\nversion = "0.1.0"\ndependencies = [\n'
    ' "agentbaton-config",\n "agentbaton-providers",\n'
    ' "agentbaton-remote-host",\n "agentbaton-workspaces",\n'
)
# Exact reviewed node includes its additional adjacent newline in439 bytes.
HOST_PACKAGE_V1 = (
    '[[package]]\nname = "agentbaton-remote-host"\nversion = "0.1.0"\n'
    'dependencies = [\n "libc",\n "rusqlite",\n "serde",\n'
    ' "serde_json",\n "sha2",\n]\n\n\n'
)


def strip_host_registration_lock_v1(raw):
    """Exact439 -> exactf1ad, then the caller retains its original libc inverse."""
    if not isinstance(raw, bytes):
        raise ValueError('Host lock inverse requires exact bytes')
    pin = hashlib.sha256(raw).hexdigest()
    if pin == PRE_HOST_DESKTOP_LOCK_SHA256:
        return raw
    if pin != HOST_DESKTOP_LOCK_V1_SHA256:
        raise ValueError('Unknown complete desktop lock input for Host layer v1')
    source = raw.decode('utf-8')
    if source.count(HOST_CORE_EDGE_V1) != 1 or source.count(HOST_PACKAGE_V1) != 1:
        raise ValueError('Host v1 dependency edge/node must each occur exactly once')
    parent = source.replace(
        HOST_CORE_EDGE_V1,
        HOST_CORE_EDGE_V1.replace(' "agentbaton-remote-host",\n', '', 1), 1,
    ).replace(HOST_PACKAGE_V1, '', 1).encode('utf-8')
    if hashlib.sha256(parent).hexdigest() != PRE_HOST_DESKTOP_LOCK_SHA256:
        raise ValueError('Host layer did not restore the complete historical parent')
    return parent


BG_STEP_NAME = 'Actual Native background registration IPC in generated private paths'
# Exact workflow at 4ce910b and the same bytes with the new Native step.
BASE_WORKFLOW_SHA256 = 'e9e70c5340ca711528e6df6f9c2434104e021068054bf74cb5d3f9efc90984e5'
COMPOSED_WORKFLOW_SHA256 = '97500089880e6810080169f62779b0446c3aee85eada81ba20541b516c4c0357'
CURRENT_MAC_MATRIX = '        os: [macos-15]\n'
PREVIOUS_MAC_MATRIX = '        os: [macos-15, macos-15-intel]\n'
BG_STEP_INDEX = 46
BG_STEP = (
    '      - name: Actual Native background registration IPC in generated private paths\n'
    '        run: |\n'
    '          set -euo pipefail\n'
    '          cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --features native-smoke,custom-protocol --lib background_service -- --test-threads=1\n'
    '          cargo build --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --features native-smoke,custom-protocol --bin agentbaton-native-background-service-smoke\n'
    '          cp target/debug/batond apps/desktop/src-tauri/target/debug/batond\n'
    '          python3 scripts/native-background-service-smoke.py --binary apps/desktop/src-tauri/target/debug/agentbaton-native-background-service-smoke --daemon target/debug/batond --output artifacts/native-smoke/background-registration\n'
)


def restore_previous_mac_matrix(text):
    """Reverse only the exact Apple Silicon matrix change for historical pins."""
    from tests.infrastructure.test_schema19_browser_ci_workflow import normalize_workflow

    text = normalize_workflow(text)
    if text.count(CURRENT_MAC_MATRIX) != 1 or PREVIOUS_MAC_MATRIX in text:
        raise ValueError('Expected one Apple Silicon matrix')
    restored = text.replace(CURRENT_MAC_MATRIX, PREVIOUS_MAC_MATRIX, 1)
    if hashlib.sha256(restored.encode()).hexdigest() != COMPOSED_WORKFLOW_SHA256:
        raise ValueError('Apple Silicon matrix change did not preserve the exact parent workflow')
    return restored


def strip_background_native_smoke_layer(text):
    if CURRENT_MAC_MATRIX in text:
        text = restore_previous_mac_matrix(text)
    # Exact current whole input, exact adjacent block, exact old whole output.
    # No git-object dependency, old-code execution or arbitrary future hash list.
    if hashlib.sha256(text.encode()).hexdigest() != COMPOSED_WORKFLOW_SHA256:
        raise ValueError('Unknown or incomplete background Native workflow composition')
    headers = list(re.finditer(r'^      - .*\n', text, re.M))
    title = '      - name: ' + BG_STEP_NAME + '\n'
    indices = [i for i,h in enumerate(headers) if h.group(0)==title]
    if indices != [BG_STEP_INDEX] or BG_STEP_INDEX+1 >= len(headers):
        raise ValueError('Background Native step count/position changed')
    start,end = headers[BG_STEP_INDEX].start(),headers[BG_STEP_INDEX+1].start()
    if (text[start:end] != BG_STEP
            or headers[BG_STEP_INDEX-1].group(0) != '      - name: Native library tests with smoke features\n'
            or headers[BG_STEP_INDEX+1].group(0) != '      - name: Actual Native integration approval and early cancellation\n'):
        raise ValueError('Background Native exact block/neighbor changed')
    restored = text[:start]+text[end:]
    if hashlib.sha256(restored.encode()).hexdigest() != BASE_WORKFLOW_SHA256:
        raise ValueError('Background Native composition changed previous workflow')
    return restored


def lex(source):
    """Small audited Rust lexical scanner, not a Rust compiler."""
    i=0
    while i<len(source):
        if source[i].isspace():i+=1;continue
        if source.startswith('//',i):
            end=source.find('\n',i);i=len(source) if end<0 else end+1;continue
        if source.startswith('/*',i):
            depth=1;j=i+2
            while depth:
                if source.startswith('/*',j):depth+=1;j+=2
                elif source.startswith('*/',j):depth-=1;j+=2
                else:j+=1
                if j>len(source):raise ValueError('Unclosed comment')
            i=j;continue
        raw=re.match(r'(?:br|r)(\#*)"',source[i:])
        if raw:
            end=source.find('"'+raw[1],i+len(raw[0]))
            if end<0:raise ValueError('Unclosed raw string')
            j=end+1+len(raw[1]);yield source[i:j],i,j;i=j;continue
        char=re.match(r"'(?:\\.|[^'\\])'",source[i:])
        if char:j=i+len(char[0]);yield source[i:j],i,j;i=j;continue
        if source[i]=='"':
            j=i+1
            while j<len(source):
                if source[j]=='\\':j+=2;continue
                if source[j]=='"':j+=1;break
                j+=1
            yield source[i:j],i,j;i=j;continue
        word=re.match(r'[A-Za-z_][A-Za-z_0-9]*|[0-9]+',source[i:])
        if word:j=i+len(word[0]);yield source[i:j],i,j;i=j
        else:yield source[i],i,i+1;i+=1


def original_function(source,name):
    match=re.search(r'\bfn '+re.escape(name)+r'\s*\(',source)
    if not match:raise ValueError('Missing old function')
    start=source.index('{',match.end());depth=0
    for token,a,z in lex(source[start:]):
        if token=='{':depth+=1
        elif token=='}':
            depth-=1
            if depth==0:return source[match.start():start+z]
    raise ValueError('Unclosed old function')


UNCHANGED_FILE_PINS = {
    'apps/desktop/src-tauri/src/native_parent.rs': '92e3b3a947a5d2131a136b84de07face812f1bafc3b74ec128238c216fdd1caf',
    'apps/desktop/src-tauri/src/bin/native_smoke.rs': '95da64173f62be210d35fd626006f76ff33cda5ce96b333517c1244d23d2a4e0',
    'apps/desktop/src-tauri/src/bin/native_owner_dialog_smoke.rs': 'e7b8e4bf6d6656f2dc9e5c2c92c656dad2ea7ad6230cb97243f13f2fae2d7fdb',
    'apps/desktop/src-tauri/src/native_owner_dialog_test/controller.rs': 'c82d39abb4074971a8bf43b25454b5b6698f6b3b6a7b35beb85dbfb41b8d959d',
    'apps/desktop/src-tauri/src/native_owner_dialog_test/macos.rs': '636d710271160a6b4640d5da2702fc012cdc61c788bab9463cc40910559a7010',
    'apps/desktop/src-tauri/src/native_owner_dialog_test/integration_database.rs': '8730e078ebb48136802c3a614c44636d656c9336f3974b37d5bf018a83762755',
    'scripts/native-macos-smoke.sh': '79841c8b178ed3a68a6a62d13ccc81581e43798be3c1c29a00bf161a8b3dfefd',
    'scripts/native-owner-dialog-smoke.py': 'e2ca962c8e5d8af29bc04bb477c6d9d4fc876b7143b33ffafca8a730944fad94',
    'scripts/native-run.py': '205d76e38721760744bd4d889e34ab3d2cf436ebc94583fee40fa17029ffac0a',
}
NATIVE_ACCEPTANCE_FOLLOWUP_SHA256 = '4c676e3f72912687d30844afcee5653c9420106ffe43d7cf33babb09b19d1f0a'
PARENT_NATIVE_AUDIT_SHA256 = 'fff2bf0cefea1a1004a83cbef4caf31d6b9b99e5870fb22cc32527706ce0ad58'
PARENT_ENSURE_DAEMON_SHA256 = 'e9708f857866f23dd41f988124b85216b50a1ed432690b2adacfd4f175e30a2b'


class NativeBackgroundSourceBoundaries(unittest.TestCase):
    def test_unrelated_daemon_startup_is_unchanged(self):
        lib = (ROOT/'apps/desktop/src-tauri/src/lib.rs').read_text()
        self.assertEqual(hashlib.sha256(original_function(lib, 'ensure_daemon').encode()).hexdigest(),
                         PARENT_ENSURE_DAEMON_SHA256)

    def test_host_lock_v1_restores_exact_parent_before_original_libc_inverse(self):
        raw = (ROOT/'apps/desktop/src-tauri/Cargo.lock').read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(), HOST_DESKTOP_LOCK_V1_SHA256)
        parent = strip_host_registration_lock_v1(raw)
        self.assertEqual(hashlib.sha256(parent).hexdigest(), PRE_HOST_DESKTOP_LOCK_SHA256)
        self.assertEqual(strip_host_registration_lock_v1(parent), parent)
        before = tomllib.loads(parent.decode())['package']
        current = tomllib.loads(raw.decode())['package']
        self.assertEqual(len(current), len(before) + 1)
        by_id = {(p['name'], p['version'], p.get('source')): p for p in current}
        for old in before:
            expected = dict(old)
            if old['name'] == 'agentbaton-core':
                expected['dependencies'] = sorted(old['dependencies'] + ['agentbaton-remote-host'])
            self.assertEqual(by_id[(old['name'], old['version'], old.get('source'))], expected)

    def test_host_lock_v1_refuses_changed_edges_nodes_versions_checksums_and_unknown_bytes(self):
        raw = (ROOT/'apps/desktop/src-tauri/Cargo.lock').read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(), HOST_DESKTOP_LOCK_V1_SHA256)
        source = raw.decode()
        checksum = re.search(r'checksum = "([0-9a-f]{64})"', source).group(1)
        changed_checksum = ('0' if checksum[0] != '0' else '1') + checksum[1:]
        bad = {
            'missing Core edge': source.replace(HOST_CORE_EDGE_V1, HOST_CORE_EDGE_V1.replace(' "agentbaton-remote-host",\n', '', 1), 1),
            'duplicate Core edge': source.replace(HOST_CORE_EDGE_V1, HOST_CORE_EDGE_V1.replace(' "agentbaton-remote-host",\n', ' "agentbaton-remote-host",\n "agentbaton-remote-host",\n', 1), 1),
            'changed Core edge': source.replace(HOST_CORE_EDGE_V1, HOST_CORE_EDGE_V1.replace(' "agentbaton-remote-host",', ' "agentbaton-remote-host 0.2.0",'), 1),
            'missing Host node': source.replace(HOST_PACKAGE_V1, '', 1),
            'duplicate Host node': source + HOST_PACKAGE_V1,
            'lock format version': source.replace('version = 4\n', 'version = 3\n', 1),
            'Host node padding': source.replace(HOST_PACKAGE_V1, HOST_PACKAGE_V1[:-1], 1),
            'Host version': source.replace(HOST_PACKAGE_V1, HOST_PACKAGE_V1.replace('version = "0.1.0"', 'version = "0.2.0"'), 1),
            'Host dependency': source.replace(HOST_PACKAGE_V1, HOST_PACKAGE_V1.replace(' "libc",', ' "not-approved",'), 1),
            'unrelated checksum': source.replace(checksum, changed_checksum, 1),
            'unrelated resolved edge': source.replace(' "syn 3.0.9",', ' "syn 2.0.119",', 1),
            'unknown suffix': source + '\n# unreviewed\n',
            'CRLF normalization': source.replace('\n', '\r\n'),
            'UTF8 BOM': '\ufeff' + source,
        }
        for label, changed in bad.items():
            self.assertNotEqual(changed, source, label)
            with self.subTest(label=label), self.assertRaises(ValueError):
                strip_host_registration_lock_v1(changed.encode())
        parent = strip_host_registration_lock_v1(raw)
        for unknown in (b'', b'unknown', parent + b'\n', parent.replace(b'\n', b'\r\n'), b'\xff', source):
            with self.subTest(unknown=type(unknown).__name__), self.assertRaises(ValueError):
                strip_host_registration_lock_v1(unknown)

    def test_all_parent_harness_guards_lock_and_cargo_source_are_exact(self):
        from tests.infrastructure.schema18_source_fixture import restore
        inverse = (Path(__file__).parent/'fixtures/native_acceptance_followup.json').read_bytes()
        self.assertEqual(hashlib.sha256(inverse).hexdigest(), NATIVE_ACCEPTANCE_FOLLOWUP_SHA256)
        layers = json.loads(inverse)
        for path, pin in UNCHANGED_FILE_PINS.items():
            raw = (ROOT/path).read_bytes()
            if path in INTEGRATION_OWNER_LAYERS:
                raw = restore_integration_owner_before_schema19(path, raw)
            if path == NATIVE_SMOKE_PATH:
                raw = restore_native_smoke_before_schema19(path, raw)
            if path in NATIVE_WEBVIEW_PATHS:
                raw = restore_native_webview_before_schema19(path, raw)
            if path in layers:
                layer = layers[path]
                self.assertEqual(hashlib.sha256(raw).hexdigest(), layer['after'], path)
                raw = restore(raw.decode(), layer['edits'], pin, AssertionError).encode()
            self.assertEqual(hashlib.sha256(raw).hexdigest(), pin, path)

        lock = strip_host_registration_lock_v1(
            (ROOT/'apps/desktop/src-tauri/Cargo.lock').read_bytes()
        ).decode('utf-8')
        addition = ('name = "agentbaton-desktop"\nversion = "0.1.0"\ndependencies = [\n'
                    ' "agentbaton-core",\n "libc",\n')
        self.assertEqual(lock.count(addition), 1)
        parent_lock = lock.replace(addition, addition.removesuffix(' "libc",\n'), 1)
        self.assertEqual(hashlib.sha256(parent_lock.encode()).hexdigest(),
                         '4d47820152c17d63b61829fa7d83d2fbbdb4c9cbbfdbd03168207f0e442e068d')

        manifest = strip_desktop_dev_profile_layer(previous_manifest())
        additions = (
            '# Reuse the exact already-locked POSIX ABI for per-user filesystem ownership.\nlibc = "=0.2.191"\n',
            '\n# Private generated-tree registration IPC; never enabled in application bundles.\n'
            '[[bin]]\nname = "agentbaton-native-background-service-smoke"\n'
            'path = "src/bin/native_background_service_smoke.rs"\nrequired-features = ["native-smoke"]\n',
        )
        for addition in additions:
            self.assertEqual(manifest.count(addition), 1)
            manifest = manifest.replace(addition, '', 1)
        self.assertEqual(hashlib.sha256(manifest.encode()).hexdigest(),
                         '3b6bb5205adb7610d639fb42cb7154c189e04030d8e18ccf71d2c42070bcb028')

    def test_darwin_cleanup_inverse_recovers_only_the_pinned_store19_runner(self):
        path = 'scripts/native-run.py'
        raw = (ROOT / path).read_bytes()
        previous = restore_native_runner_before_darwin_cleanup(raw)
        self.assertEqual(hashlib.sha256(previous).hexdigest(),
                         '12ae8dbc28abef5fbdd0031fffbb5d45d9ae78c724242abdf747432cc201e503')
        self.assertEqual(hashlib.sha256(restore_native_webview_before_schema19(path, raw)).hexdigest(),
                         UNCHANGED_FILE_PINS[path])
        with self.assertRaises(ValueError):
            restore_native_webview_before_schema19(path, previous)
        anchor = b'# Recheck the original group while its leader is still unreaped.\n'
        self.assertEqual(raw.count(anchor), 1)
        for invalid in (previous, raw.replace(anchor, b'', 1), raw + anchor, bytearray(raw)):
            with self.subTest(source_type=type(invalid).__name__, size=len(invalid)), self.assertRaises(ValueError):
                restore_native_runner_before_darwin_cleanup(invalid)

    def test_webview_schema19_inverse_refuses_unknown_and_historical_inputs(self):
        anchor = b'READONLY_SCHEMA_VERSION'
        for path in NATIVE_WEBVIEW_PATHS:
            source = (ROOT/path).read_bytes()
            parent = restore_native_webview_before_schema19(path, source)
            self.assertIn(anchor, source)
            variants = {
                'historical input': parent,
                'removed anchor': source.replace(anchor, b'', 1),
                'duplicate anchor': source.replace(anchor, anchor + anchor, 1),
                'moved anchor': source.replace(anchor, b'', 1) + anchor,
                'CRLF normalization': source.replace(b'\n', b'\r\n'),
                'unrelated suffix': source + b'# unknown bytes\n',
                'non-byte input': source.decode('utf-8'),
            }
            for label, changed in variants.items():
                with self.subTest(path=path, variant=label), self.assertRaises(ValueError):
                    restore_native_webview_before_schema19(path, changed)
            with self.assertRaises(ValueError):
                restore_native_webview_before_schema19('other/path', source)

    def test_dev_profile_layer_matches_root_and_refuses_changed_or_repeated_layer(self):
        layer = tomllib.loads(DESKTOP_DEV_PROFILE_LAYER)
        root = tomllib.loads((ROOT/'Cargo.toml').read_text())
        self.assertEqual(set(layer), {'profile'})
        self.assertEqual(set(layer['profile']), {'dev'})
        for package, settings in layer['profile']['dev']['package'].items():
            self.assertEqual(settings, root['profile']['dev']['package'][package])
        manifest = previous_manifest()
        for corrupt in (
            manifest.replace('opt-level = 2', 'opt-level = 0', 1),
            manifest.replace('debug = 1', 'debug = 0', 1),
            manifest + DESKTOP_DEV_PROFILE_LAYER,
            manifest.replace(DESKTOP_DEV_PROFILE_LAYER, '', 1),
        ):
            with self.assertRaises(ValueError):
                strip_desktop_dev_profile_layer(corrupt)

    def test_workflow_normalizers_peel_only_the_exact_new_layer(self):
        from tests.infrastructure import test_schema17_migration_workflow as workflow
        composed = workflow_before_settings_removal((ROOT/'.github/workflows/product.yml').read_text())
        parent = strip_background_native_smoke_layer(composed)
        for normalize in (workflow.strip_conversation_schema18, workflow.strip_private_browser_python):
            self.assertEqual(normalize(composed), normalize(parent))
            with self.assertRaises(ValueError):
                normalize(composed.replace('contents: read', 'contents: write', 1))

    def test_exact_new_mac_step_recovers_entire_parent_workflow(self):
        text=normalize_partitioned_workflow((ROOT/'.github/workflows/product.yml').read_text())
        old=strip_background_native_smoke_layer(text)
        self.assertEqual(hashlib.sha256(old.encode()).hexdigest(),BASE_WORKFLOW_SHA256)
        self.assertEqual(text.count(BG_STEP),1)
        self.assertEqual(restore_previous_mac_matrix(text).replace(BG_STEP,'',1),old)
        for predecessor in ('cargo build --release --locked --bin batond --bin baton',
                            'bash scripts/prepare-desktop-sidecars.sh'):
            # The preparation stays in the original host tests. The new
            # step uses their verified binaries and avoids rebuilding them.
            desktop = text[text.index('  desktop:\n'):]
            self.assertLess(desktop.index(predecessor), desktop.index(BG_STEP))
            self.assertNotIn(predecessor, BG_STEP)
        self.assertNotIn('continue-on-error',BG_STEP);self.assertNotIn('always()',BG_STEP)
        self.assertNotIn('timeout-minutes',BG_STEP)

    def test_any_unknown_missing_duplicate_moved_budget_or_permission_change_refuses(self):
        text=normalize_partitioned_workflow((ROOT/'.github/workflows/product.yml').read_text())
        variants=[text.replace(BG_STEP,'',1),text.replace(BG_STEP,BG_STEP*2,1),
                  BG_STEP+text.replace(BG_STEP,'',1),text+'# unknown\n',text.replace('\n','\r\n'),
                  text.replace('timeout-minutes: 60','timeout-minutes: 61',1),
                  text.replace('contents: read','contents: write',1),
                  text.replace('--lib background_service','--lib background_service --ignored',1),
                  text.replace(BG_STEP_NAME,'Hidden unknown name',1)]
        for value in variants:
            with self.subTest(mutation=value[-40:]),self.assertRaises(ValueError):strip_background_native_smoke_layer(value)

    def test_release_audit_still_refuses_retired_fixture_markers(self):
        source = (ROOT/'scripts/native-audit-release.sh').read_text()
        added = 'native_background_service_fixture_report|native_background_fixture_alarm|abg-registration-fixture-v1|'
        self.assertEqual(source.count(added), 1)
        self.assertEqual(hashlib.sha256(source.replace(added, '', 1).encode()).hexdigest(), PARENT_NATIVE_AUDIT_SHA256)
