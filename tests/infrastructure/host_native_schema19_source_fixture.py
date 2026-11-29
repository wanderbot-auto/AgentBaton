"""Restore the exact pre-handshake lib.rs for historical Host source checks."""
from hashlib import sha256

# Full reviewed native-handshake source and the 02f28862 Git blob.
_CURRENT_SHA256 = "732cdee38bf31f4dbcbe5d4a86f5626ea3010f08a4600f2a47e67ad03be9c204"
_PREDECESSOR_SHA256 = "338fbef7689416a71ec101aaad3ac5afb91e433c55d5c1c4bf413242108944d5"

_TASK_HISTORY_SHA256 = "adf99b38e6b3a30e26fc960ec552668f5104ad238e4e02539f44b02287efd236"
_TASK_HISTORY_COMMAND = b"""#[tauri::command]
async fn tasks_history(
    runtime: tauri::State<'_, Runtime>,
    task_id: String,
    before: Option<u64>,
    after: Option<u64>,
    limit: u32,
) -> Result<Value, String> {
    call(&runtime, json!({"method":"tasks.history","params":{"task_id":task_id,"before":before,"after":after,"limit":limit}}), false).await
}

"""
_TASK_HISTORY_ENTRY = b"        tasks_history,\n"


# Exact local Agent discovery bridge. The inverse restores the IPC remediation bytes.
_AGENT_DISCOVERY_SHA256 = "6d617a79d5867148c8955ca3778b0d7f8e521ee8d32befb5ed4985bcf0de8f94"
_AGENT_DISCOVERY_ADDITIONS = (
    b"mod connection_discovery;\n",
    b"""#[tauri::command]
async fn connections_discover() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        json!({"result":connection_discovery::discover(),"warnings":[]})
    })
    .await
    .map_err(|error| error.to_string())
}

""",
    b"        connections_discover,\n",
)


# Exact IPC remediation bridge. The inverse restores the reviewed PR #39 bytes.
_IPC_REMEDIATION_SHA256 = "8d8d388cf09105d96e36f8568a7598b9b1687e283018b847cc08bfe0fd4145d6"
_IPC_REMEDIATION_EDITS = (
    (
        b'        if connect {\n'
        b'            return Ok(snapshot_with_message_recovery(&directory, ensure_daemon(&directory)?));\n'
        b'        }\n',
        b'        if connect {\n'
        b'            let mut snapshot = ensure_daemon(&directory)?;\n'
        b'            snapshot["result"]["task_message_recovery"] =\n'
        b'                match ipc::recover_task_messages(&directory) {\n'
        b'                    Ok(recovery) => recovery,\n'
        b'                    Err(error) => json!({"error":error.code}),\n'
        b'                };\n'
        b'            return Ok(snapshot);\n'
        b'        }\n'
    ),
    (
        b'#[tauri::command]\n'
        b"async fn system_connect(runtime: tauri::State<'_, Runtime>) -> Result<Value, String> {\n"
        b'    call(\n',
        b'#[tauri::command]\n'
        b"async fn system_snapshot(runtime: tauri::State<'_, Runtime>) -> Result<Value, String> {\n"
        b'    call(\n'
    ),
    (
        b'    .await\n'
        b'}\n'
        b'\n'
        b'fn snapshot_with_message_recovery(runtime: &Path, mut snapshot: Value) -> Value {\n'
        b'    snapshot["result"]["task_message_recovery"] = match ipc::recover_task_messages(runtime) {\n'
        b'        Ok(recovery) => recovery,\n'
        b'        Err(error) => json!({"error":error.code}),\n'
        b'    };\n'
        b'    snapshot\n'
        b'}\n'
        b'\n'
        b'#[tauri::command]\n'
        b"async fn system_snapshot(runtime: tauri::State<'_, Runtime>) -> Result<Value, String> {\n"
        b'    let directory = runtime.directory.clone();\n'
        b'    tauri::async_runtime::spawn_blocking(move || {\n'
        b'        let snapshot = match ipc::call(&directory, json!({"method":"system.snapshot","params":{}})) {\n'
        b'            Ok(snapshot) => snapshot,\n'
        b'            Err(_) if requires_start(&directory)? => return Ok(json!({\n'
        b'                "error":agentbaton_core::CoreError::new("BACKGROUND_OFFLINE","Local daemon socket is unavailable"),\n'
        b'                "warnings":[],\n'
        b'            })),\n'
        b'            Err(error) => return Err(error.to_string()),\n'
        b'        };\n'
        b'        if let Some(error) = snapshot.get("error") {\n'
        b'            return Err(error.to_string());\n'
        b'        }\n'
        b'        require_current_database_schema(&snapshot)?;\n'
        b'        Ok(snapshot_with_message_recovery(&directory, snapshot))\n'
        b'    }).await.map_err(|error| error.to_string())?\n'
        b'}\n',
        b'    .await\n'
        b'}\n'
    ),
    (
        b'#[tauri::command]\n'
        b'async fn tasks_start(\n'
        b"    runtime: tauri::State<'_, Runtime>,\n"
        b'    task_id: String,\n'
        b'    expected_revision: u64,\n'
        b'    workspace_id: String,\n'
        b'    connection_id: String,\n'
        b'    grant_id: String,\n'
        b') -> Result<Value, String> {\n'
        b'    let directory = runtime.directory.clone();\n'
        b'    tauri::async_runtime::spawn_blocking(move || {\n'
        b'        ipc::start_task_with_receipt_recovery(&directory, json!({"task_id":task_id,"workspace_id":workspace_id,"connection_id":connection_id,"grant_id":grant_id}), expected_revision)\n'
        b'    }).await.map_err(|error| error.to_string())\n'
        b'}\n'
        b'\n'
        b'#[tauri::command]\n'
        b'async fn sessions_history(\n'
        b"    runtime: tauri::State<'_, Runtime>,\n"
        b'    task_id: String,\n'
        b'    session_id: String,\n'
        b'    before: Option<u64>,\n'
        b') -> Result<Value, String> {\n'
        b'    call(&runtime, json!({"method":"sessions.history","params":{"task_id":task_id,"session_id":session_id,"before":before,"limit":100}}), false).await\n'
        b'}\n'
        b'\n'
        b'#[tauri::command]\n'
        b'async fn sessions_send(\n',
        b'#[tauri::command]\n'
        b'async fn sessions_send(\n'
    ),
    (
        b'    .map_err(|error| error.to_string())\n'
        b'}\n'
        b'\n'
        b'#[tauri::command]\n'
        b'async fn task_message_resolve(\n'
        b"    runtime: tauri::State<'_, Runtime>,\n"
        b'    session_id: String,\n'
        b'    request_key: String,\n'
        b') -> Result<Value, String> {\n'
        b'    let directory = runtime.directory.clone();\n'
        b'    tauri::async_runtime::spawn_blocking(move || {\n'
        b'        use agentbaton_core::sessions::TaskMessageResolution;\n'
        b'        match ipc::resolve_saved_task_message(&directory, &session_id, &request_key) {\n'
        b'            Ok(TaskMessageResolution::Committed { .. }) =>\n'
        b'                json!({"result":{"state":"committed"},"warnings":[]}),\n'
        b'            Ok(TaskMessageResolution::Discarded { .. }) =>\n'
        b'                json!({"result":{"state":"discarded"},"warnings":[]}),\n'
        b'            Err(error) => json!({"error":error,"warnings":[]}),\n'
        b'        }\n'
        b'    })\n'
        b'    .await\n'
        b'    .map_err(|error| error.to_string())\n'
        b'}\n'
        b'\n'
        b'#[tauri::command]\n'
        b'async fn tasks_page(\n'
        b"    runtime: tauri::State<'_, Runtime>,\n"
        b'    before: String,\n'
        b') -> Result<Value, String> {\n'
        b'    call(&runtime, json!({"method":"tasks.page","params":{"before":before,"limit":100}}), false).await\n'
        b'}\n',
        b'    .map_err(|error| error.to_string())\n'
        b'}\n'
    ),
    (
        b'        system_snapshot,\n'
        b'        system_connect,\n'
        b'        background_status,\n',
        b'        system_snapshot,\n'
        b'        background_status,\n'
    ),
    (
        b'        tasks_create,\n'
        b'        tasks_start,\n'
        b'        tasks_page,\n'
        b'        tasks_cancel,\n',
        b'        tasks_create,\n'
        b'        tasks_cancel,\n'
    ),
    (
        b'        sessions_get,\n'
        b'        sessions_history,\n'
        b'        sessions_create,\n',
        b'        sessions_get,\n'
        b'        sessions_create,\n'
    ),
    (
        b'        task_message_acknowledge,\n'
        b'        task_message_resolve,\n'
        b'        sessions_cancel\n',
        b'        task_message_acknowledge,\n'
        b'        sessions_cancel\n'
    ),
)

_CURRENT_GUARD = (
    b'        || response["result"]["database_schema_version"].as_u64() != Some(19)\n'
    b'    {\n'
    b'        return Err("Authenticated daemon requires exact database schema19; '
    b'old/future/unknown schema is unsupported".into());\n'
)
_PREDECESSOR_GUARD = _CURRENT_GUARD.replace(b"Some(19)", b"Some(18)").replace(
    b"schema19;", b"schema18;"
)
_CURRENT_TEST_START = (
    b"    #[test]\n"
    b"    fn current_schema_requires_authenticated_exact_typed_nineteen() {\n"
    b'        let good = json!({"result":{"api_version":1,"database_schema_version":19}});\n'
)
_CURRENT_TEST_END = (
    b"    #[test]\n"
    b"    fn generic_owner_path_cannot_finalize_integration() {\n"
)
_PREDECESSOR_TEST = b"""    #[test]
    fn current_schema_requires_authenticated_exact_typed_eighteen() {
        let good = json!({"result":{"api_version":1,"database_schema_version":18}});
        assert!(require_current_database_schema(&good).is_ok());
        for bad in [
            Value::Null,
            json!(17),
            json!(19),
            json!(18.0),
            json!(true),
            json!("18"),
        ] {
            let mut response = good.clone();
            response["result"]["database_schema_version"] = bad;
            assert!(require_current_database_schema(&response).is_err());
        }
        let mut error = good.clone();
        error["error"] = Value::Null;
        assert!(require_current_database_schema(&error).is_err());
        assert!(
            require_current_database_schema(&json!({"result":{"database_schema_version":18}}))
                .is_err()
        );
    }
"""


def restore_host_native_schema18(source: bytes) -> bytes:
    """Accept only the fixed current lib.rs and recover the exact previous bytes."""
    if type(source) is not bytes:
        raise ValueError("Native handshake inverse requires raw bytes")
    if sha256(source).hexdigest() == _AGENT_DISCOVERY_SHA256:
        for addition in _AGENT_DISCOVERY_ADDITIONS:
            if source.count(addition) != 1:
                raise ValueError("Expected one exact local Agent discovery native addition")
            source = source.replace(addition, b"", 1)
        if sha256(source).hexdigest() != _IPC_REMEDIATION_SHA256:
            raise ValueError("Local Agent discovery inverse did not restore exact IPC remediation source")
    if sha256(source).hexdigest() == _IPC_REMEDIATION_SHA256:
        for changed, original in _IPC_REMEDIATION_EDITS:
            if source.count(changed) != 1:
                raise ValueError("Expected one exact IPC remediation native edit")
            source = source.replace(changed, original, 1)
        if sha256(source).hexdigest() != _TASK_HISTORY_SHA256:
            raise ValueError("IPC remediation inverse did not restore exact PR #39 source")
    if sha256(source).hexdigest() == _TASK_HISTORY_SHA256:
        for addition in (_TASK_HISTORY_COMMAND, _TASK_HISTORY_ENTRY):
            if source.count(addition) != 1:
                raise ValueError("Expected one exact task history native addition")
            source = source.replace(addition, b"", 1)
    if sha256(source).hexdigest() != _CURRENT_SHA256:
        raise ValueError("Unknown complete native schema19 source")
    for anchor in (_CURRENT_GUARD, _CURRENT_TEST_START, _CURRENT_TEST_END):
        if source.count(anchor) != 1:
            raise ValueError("Expected one exact native schema19 anchor")
    start = source.index(_CURRENT_TEST_START)
    end = source.index(_CURRENT_TEST_END)
    if end <= start:
        raise ValueError("Native schema19 test anchors are out of order")
    restored = source[:start] + _PREDECESSOR_TEST + source[end:]
    restored = restored.replace(_CURRENT_GUARD, _PREDECESSOR_GUARD, 1)
    if sha256(restored).hexdigest() != _PREDECESSOR_SHA256:
        raise ValueError("Native handshake inverse did not restore exact schema18 source")
    return restored
