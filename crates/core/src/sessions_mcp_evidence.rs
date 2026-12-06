//! Correlate a raw-free Codex observation with the running task session.

use super::{save_session, ManagedSession};
use crate::{storage::db_error, Result};
use agentbaton_config::runtime::SnapshotDescriptor;
use agentbaton_providers::{McpToolObservation, UpdateKind};
use rusqlite::Transaction;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(super) struct ObservationScope {
    pub(super) snapshot: SnapshotDescriptor,
    pub(super) server: String,
    pub(super) enabled_tools: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnedObservation {
    native_thread: String,
    snapshot: SnapshotDescriptor,
    mcp_observation: McpToolObservation,
}

pub(super) fn project_update(
    update: agentbaton_providers::transport::ProviderEvent,
    local_session: &str,
    native_thread: &str,
    scope: Option<&ObservationScope>,
) -> Option<Value> {
    let UpdateKind::McpToolObserved { observation } = update.kind else {
        return Some(json!(update));
    };
    let scope = scope.filter(|scope| {
        scope.server == observation.server && scope.enabled_tools.contains(&observation.tool)
    })?;
    if update.local_binding != local_session || update.session_id != native_thread {
        return None;
    }
    Some(json!(OwnedObservation {
        native_thread: update.session_id,
        snapshot: scope.snapshot.clone(),
        mcp_observation: observation,
    }))
}

pub(super) fn persist(
    tx: &Transaction<'_>,
    session: &mut ManagedSession,
    update: Value,
) -> Result<()> {
    let Ok(evidence) = serde_json::from_value::<OwnedObservation>(update) else {
        return Ok(());
    };
    let Some(runtime) = session.runtime_snapshot.as_ref().filter(|binding| {
        binding.session_id == session.id
            && binding.attempt_id == session.attempt_id
            && binding.snapshot == evidence.snapshot
    }) else {
        return Ok(());
    };
    if !matches!(session.state.as_str(), "running" | "cancel_requested")
        || session.native_session_id.as_deref() != Some(evidence.native_thread.as_str())
    {
        return Ok(());
    }
    // More than one pending durable turn would be ambiguous. Never guess
    // which turn received the update or attach it to an already ended turn.
    let turn_id: Option<String> = tx
        .query_row(
            "SELECT CASE WHEN COUNT(*)=1 THEN MIN(id) END
             FROM session_turns WHERE session_id=?1 AND state='pending'",
            [&session.id],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    let Some(turn_id) = turn_id else {
        return Ok(());
    };
    let observation = evidence.mcp_observation;
    let payload = json!({
        "session_id": session.id,
        "turn_id": turn_id,
        "connection_id": session.connection_id,
        "attempt_id": session.attempt_id,
        "config_revision": runtime.connection_config_revision,
        "runtime_snapshot_id": runtime.snapshot.id,
        "native_turn_ref": observation.native_turn_ref,
        "tool_call_ref": observation.tool_call_ref,
        "server": observation.server,
        "tool": observation.tool,
        "state": observation.state,
    });
    save_session(
        tx,
        session,
        "session.mcp_tool_observed",
        payload,
        "provider_runtime",
    )
}
