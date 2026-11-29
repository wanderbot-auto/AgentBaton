//! Persisted local supervision. The daemon is the sole database writer; owned workers
//! perform only approved subprocess IO and report through bounded channels.
//! Private HOME and cleared environment are not OS or native-account isolation.
use crate::{
    execution::{DispatchIntent, ExecutionBinding, IntentState, StopEvidence},
    policy::{validate_grant_from_with_data, validate_grant_live_from_with_data},
    registry::ManagedWorkspace,
    storage::{db_error, decode, encode, now, Event, Store, Task, TaskState},
    CoreError, Result,
};
use agentbaton_config::runtime::RuntimePlan;
use agentbaton_config::{
    runtime::{RuntimeRequirements, RuntimeRoot},
    Ownership,
};
use agentbaton_providers::{
    connections::ProtocolRoute,
    driver::ManagedProviderProcess,
    installation::{
        executable_digest, probe_version_with_interpreter, resolve_version_probe_interpreter,
        verify_executable, BinaryDigest, VersionEvidence, VersionProbeInterpreter,
        VersionProbeRequest, VersionProbeState,
    },
    transport::ApprovedInstallation,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use time::OffsetDateTime;
use uuid::Uuid;

#[path = "sessions_owned_stop.rs"]
mod owned_stop;
#[path = "task_message_resolution.rs"]
mod task_message_resolution;
pub use task_message_resolution::{TaskMessageReceipt, TaskMessageResolution};
#[path = "sessions_planning.rs"]
pub(crate) mod planning;
use owned_stop::{CompletedTurnProof, RetainedReceipt};
#[path = "connection_probe.rs"]
mod connection_probe;
#[path = "managed_creation_recovery.rs"]
mod managed_creation_recovery;
pub use managed_creation_recovery::{
    BindingRecoveryOutcome, NoNewExecution, RecoveryConnection, RecoveryOutcome,
};
#[path = "managed_mcps.rs"]
pub(crate) mod managed_mcps;
pub use managed_mcps::{
    ManagedMcpCatalog, ManagedMcpConfirmation, ManagedMcpConnectionId, ManagedMcpFind,
    ManagedMcpOperation, ManagedMcpPreview, ManagedMcpProfile, ManagedMcpRequest,
    ManagedMcpSelection, ManagedMcpServerSelection, ManagedMcpSummary, ManagedMcpUnavailable,
};
#[path = "managed_skills.rs"]
mod managed_skills;
pub use connection_probe::{
    ConnectionInspectRequest, ConnectionInspection, ConnectionProbeAttempt,
    ConnectionProbeConfirmation, ConnectionProbeFind, ConnectionProbeId,
};
pub use managed_skills::{
    ManagedSkillCatalog, ManagedSkillConfirmation, ManagedSkillConnectionId, ManagedSkillFind,
    ManagedSkillOperation, ManagedSkillPreview, ManagedSkillProfile, ManagedSkillRequest,
    ManagedSkillSelection, ManagedSkillSummary, ManagedSkillUnavailable,
};

// Unit-test-only, one-shot fault injection at the exact atomic boundary. No
// product build, feature, IPC request or Provider can install this callback.
#[cfg(test)]
pub(crate) mod goal_reservation_fault_fixture {
    use super::{Connection, Task};
    type Fault = Box<dyn FnOnce(&Connection, &mut Task)>;
    std::thread_local! {
        static FAULT: std::cell::RefCell<Option<Fault>> = std::cell::RefCell::new(None);
    }
    pub(crate) struct Guard(std::marker::PhantomData<std::rc::Rc<()>>);
    pub(crate) fn install(fault: impl FnOnce(&Connection, &mut Task) + 'static) -> Guard {
        FAULT.with(|slot| {
            let mut slot = slot.borrow_mut();
            assert!(slot.is_none(), "no nested reservation fault fixture");
            *slot = Some(Box::new(fault));
        });
        Guard(std::marker::PhantomData)
    }
    pub(super) fn apply(db: &Connection, task: &mut Task) {
        let fault = FAULT.with(|slot| slot.borrow_mut().take());
        if let Some(fault) = fault {
            fault(db, task);
        }
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            FAULT.with(|slot| {
                let _ = slot.borrow_mut().take();
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConnection {
    pub id: String,
    pub name: String,
    pub provider: String,
    #[serde(default = "crate::routes::default_route")]
    pub protocol_route: ProtocolRoute,
    pub executable: PathBuf,
    pub arguments: Vec<String>,
    pub executable_sha256: String,
    pub environment_id: String,
    pub identity_ref: String,
    pub config_revision: String,
    #[serde(default)]
    pub runtime_plan: Option<RuntimePlan>,
    pub host_id: String,
    pub approval_id: String,
    pub probe_state: String,
    pub revision: u64,
    pub capability_snapshot_id: String,
    pub identity_status: String,
    pub config_status: String,
    pub created_at: String,
    pub version_evidence: Option<VersionEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_probe_interpreter: Option<VersionProbeInterpreter>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedSession {
    pub id: String,
    pub task_id: String,
    pub project_id: String,
    pub workspace_id: String,
    pub connection_id: String,
    pub grant_id: String,
    pub state: String,
    pub revision: u64,
    pub native_session_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_error: Option<String>,
    pub turn_state: Option<String>,
    pub attempt_id: String,
    pub intent_id: String,
    pub fencing_token: u64,
    #[serde(default)]
    pub runtime_snapshot: Option<crate::RuntimeBinding>,
}

/// Immutable acknowledgement of admission. Read the managed session for its
/// current process and turn state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskStartReceipt {
    pub session_id: String,
    task_id: String,
    attempt_id: String,
    task_revision: u64,
    spec_revision: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskStartIntent {
    receipt: TaskStartReceipt,
    workspace_binding_id: String,
    workspace_binding_revision: u64,
    grant_revision: u64,
    goal_sha256: String,
}

fn task_start_scope(task_id: &str) -> String {
    format!("local:{task_id}:tasks.start")
}

fn initial_task_goal_key(session_id: &str) -> String {
    format!("baton-initial-task-goal:{session_id}")
}

fn task_start_conflict() -> CoreError {
    CoreError::new(
        "CONFIG_CONFLICT",
        "This task already has a start receipt; recover the original request",
    )
}

/// The caller resolves this session-specific observation independently from an
/// authorized native verifier. Version output, a saved native ID and a claim by
/// the Provider do not establish identity or permission to load a session.
#[derive(Debug)]
pub struct NativeSessionRecoveryEvidence<'a> {
    pub session_id: &'a str,
    pub attempt_id: &'a str,
    pub native_session_id: &'a str,
    pub binding: &'a ExecutionBinding,
    /// Task specification revision captured when the original session was bound.
    pub task_spec_revision: u64,
    pub runtime: &'a crate::RuntimeBinding,
    pub connection_revision: u64,
    pub route: ProtocolRoute,
    pub executable_sha256: &'a BinaryDigest,
    pub support: &'a agentbaton_providers::connections::SupportManifest,
    pub valid_until_unix_ms: u64,
}

/// A handoff already selected and resolved by a trusted caller for this
/// project/task/attempt. Admission only carries its reference and digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSessionHandoff {
    pub project_id: String,
    pub task_id: String,
    pub source_attempt_id: String,
    pub reference: String,
    pub sha256: BinaryDigest,
}

#[derive(Debug)]
pub struct SessionRecoveryRequest<'a> {
    pub session_id: &'a str,
    pub expected_session_revision: u64,
    pub expected_task_revision: u64,
    pub native: Option<&'a NativeSessionRecoveryEvidence<'a>>,
    pub handoff: Option<&'a SelectedSessionHandoff>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionRecoveryReason {
    IncompleteHistory,
    UnresolvedProcess,
    UnresolvedTurn,
    UnresolvedTask,
    UnresolvedWriter,
    WorkspaceOrInputChanged,
    BindingOrApprovalChanged,
    IdentityUnverified,
    NativeSessionUnavailable,
    RuntimeSnapshotUnavailable,
    NativeRecoveryUnsupported,
    CompatibilityEvidenceUnavailable,
    CompatibilityEvidenceMismatch,
}

/// A read-only result for a trusted in-process caller, not an executable
/// command or a reservation. Recheck before an authorized side effect.
#[derive(Debug, PartialEq, Eq)]
pub enum SessionRecoveryAdmission {
    NativeEligible {
        attempt_id: String,
        native_session_id: String,
    },
    NewAttemptRequired {
        prior_attempt_id: String,
        reason: SessionRecoveryReason,
        handoff: Option<SelectedSessionHandoff>,
    },
    Reconcile {
        prior_attempt_id: String,
        reason: SessionRecoveryReason,
    },
}

impl Supervisor {
    /// Assesses recovery under the existing actor's read boundary. It never
    /// loads a session, creates an attempt, releases a fence, or replays a turn.
    pub fn assess_session_recovery(
        &self,
        store: &Store,
        request: &SessionRecoveryRequest<'_>,
    ) -> Result<SessionRecoveryAdmission> {
        use SessionRecoveryReason as Reason;
        if request.session_id.is_empty() || request.session_id.len() > 128 {
            return Err(invalid("A bounded session ID is required"));
        }
        let session = store.get_session(request.session_id)?;
        store.require_ordinary_session(request.session_id)?;
        let task = store.get(&session.task_id)?;
        if session.revision != request.expected_session_revision
            || task.revision != request.expected_task_revision
        {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Session or task changed before recovery assessment",
            ));
        }
        let reconcile = |reason| SessionRecoveryAdmission::Reconcile {
            prior_attempt_id: session.attempt_id.clone(),
            reason,
        };
        let Some(intent) = recovery_intent(&store.conn, &session, &task, request.session_id)?
        else {
            return Ok(reconcile(Reason::IncompleteHistory));
        };
        if self.owns(&session.id)
            || !matches!(session.state.as_str(), "stopped" | "failed")
            || intent.state != IntentState::Stopped
        {
            return Ok(reconcile(Reason::UnresolvedProcess));
        }
        let unresolved_turn: bool = store
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM session_turns WHERE session_id=?1 AND state!='ended')
              OR EXISTS(SELECT 1 FROM events WHERE json_extract(document,'$.aggregate_id')=?1
                  AND json_extract(document,'$.kind')='session.turn_ended'
                  AND json_extract(document,'$.payload.turn_state')='outcome_unknown')",
                [&session.id],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        if unresolved_turn
            || !matches!(
                session.turn_state.as_deref(),
                None | Some("completed" | "cancelled" | "interrupted")
            )
        {
            return Ok(reconcile(Reason::UnresolvedTurn));
        }
        if matches!(
            task.state,
            TaskState::OutcomeUnknown | TaskState::CancelRequested | TaskState::Running
        ) {
            return Ok(reconcile(Reason::UnresolvedTask));
        }
        if task.state == TaskState::Accepted {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "An accepted task cannot resume execution",
            ));
        }
        let unresolved_writer: bool = store.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_leases WHERE resource=?1 AND holder!='')
              OR EXISTS(SELECT 1 FROM command_workspace_fences WHERE workspace_id=?1)
              OR EXISTS(SELECT 1 FROM sessions WHERE workspace_id=?1 AND state NOT IN('stopped','failed'))
              OR EXISTS(SELECT 1 FROM conversations WHERE workspace_id=?1 AND state NOT IN('stopped','failed'))
              OR EXISTS(SELECT 1 FROM attempts a JOIN dispatch_intents d ON d.attempt_id=a.id WHERE a.task_id=?2 AND d.state!='stopped')",
            params![session.workspace_id, task.id],
            |r| r.get(0),
        ).map_err(db_error)?;
        if unresolved_writer {
            return Ok(reconcile(Reason::UnresolvedWriter));
        }
        let new_attempt = |reason| -> Result<_> {
            let handoff = request
                .handoff
                .map(|selected| {
                    if selected.project_id != session.project_id
                        || selected.task_id != task.id
                        || selected.source_attempt_id != session.attempt_id
                        || !recovery_reference(&selected.reference)
                    {
                        Err(invalid("Selected handoff does not belong to this attempt"))
                    } else {
                        Ok(selected.clone())
                    }
                })
                .transpose()?;
            Ok(SessionRecoveryAdmission::NewAttemptRequired {
                prior_attempt_id: session.attempt_id.clone(),
                reason,
                handoff,
            })
        };

        match store.get_grant(&session.grant_id).and_then(|grant| {
            crate::task_workspace_binding::require_task_binding_for_session(
                &store.conn,
                &task,
                &task.id,
                &intent.binding.workspace_id,
            )?;
            store.validate_execution_grant(
                &session.grant_id,
                grant.revision,
                &task.id,
                &intent.binding,
            )
        }) {
            Ok(_) => {}
            Err(error) => {
                return match error.code.as_str() {
                    "OUTCOME_UNKNOWN" | "WORKSPACE_BUSY" => Ok(reconcile(Reason::UnresolvedWriter)),
                    "INPUT_CHANGED" | "CONFIG_CONFLICT" => {
                        new_attempt(Reason::WorkspaceOrInputChanged)
                    }
                    "NOT_FOUND"
                    | "PERMISSION_DENIED"
                    | "AUTH_REQUIRED"
                    | "CAPABILITY_UNSUPPORTED"
                    | "STALE_REVISION" => new_attempt(Reason::BindingOrApprovalChanged),
                    _ => Err(error),
                }
            }
        };
        let Some(native_id) = session
            .native_session_id
            .as_deref()
            .filter(|id| id.len() <= 256 && recovery_reference(id))
        else {
            return new_attempt(Reason::NativeSessionUnavailable);
        };
        if session.state != "stopped"
            || intent.executor_instance.as_deref() != Some(session.id.as_str())
        {
            return new_attempt(Reason::NativeSessionUnavailable);
        }
        let Some(runtime) = store.runtime_binding(&session.id)? else {
            return new_attempt(Reason::RuntimeSnapshotUnavailable);
        };
        if session.runtime_snapshot.as_ref() != Some(&runtime)
            || runtime.session_id != session.id
            || runtime.attempt_id != session.attempt_id
            || runtime.connection_config_revision != intent.binding.config_revision
        {
            return new_attempt(Reason::RuntimeSnapshotUnavailable);
        }
        let connection = store.get_connection(&session.connection_id)?;
        if connection.protocol_route == ProtocolRoute::CodexAppServer {
            // This route starts ephemeral threads and has no native load contract.
            return new_attempt(Reason::NativeRecoveryUnsupported);
        }
        if connection.identity_status != "verified"
            || !recovery_reference(&intent.binding.identity_ref)
            || intent.binding.identity_ref == "unknown"
            || intent.binding.identity_ref.starts_with("unknown:")
        {
            return new_attempt(Reason::IdentityUnverified);
        }
        let Some(evidence) = request.native else {
            return new_attempt(Reason::CompatibilityEvidenceUnavailable);
        };
        if evidence.task_spec_revision == 0 || evidence.task_spec_revision != task.spec_revision {
            return new_attempt(Reason::WorkspaceOrInputChanged);
        }
        let now = u64::try_from(ms()?)
            .map_err(|_| CoreError::new("INTERNAL_ERROR", "Invalid recovery clock"))?;
        if !native_recovery_matches(evidence, &session, &intent, &runtime, &connection, now) {
            return new_attempt(Reason::CompatibilityEvidenceMismatch);
        }
        let plan = crate::runtime_config::approved_task_plan(
            &store.conn,
            &task.id,
            &session.project_id,
            &connection,
        )?;
        let actual = RuntimeRoot::open(&self.runtime.join("runtime-config")).and_then(|root| {
            root.verify_before_launch(&runtime.snapshot, RuntimeRequirements::default())
        });
        if !actual.is_ok_and(|snapshot| snapshot.plan_digest() == runtime.plan_digest)
            || plan
                .plan_digest()
                .map_err(crate::runtime_config::config_error)?
                != runtime.plan_digest
        {
            return new_attempt(Reason::RuntimeSnapshotUnavailable);
        }
        if verify_executable(&connection.executable, evidence.executable_sha256).is_err() {
            return new_attempt(Reason::CompatibilityEvidenceMismatch);
        }
        Ok(SessionRecoveryAdmission::NativeEligible {
            attempt_id: session.attempt_id,
            native_session_id: native_id.into(),
        })
    }
}

fn recovery_reference(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
}

fn recovery_intent(
    db: &Connection,
    session: &ManagedSession,
    task: &Task,
    session_id: &str,
) -> Result<Option<DispatchIntent>> {
    let row = db
        .query_row(
            "SELECT a.binding,d.state,d.executor_instance,d.document
           FROM sessions s JOIN attempts a ON a.id=?2 AND a.task_id=s.task_id AND a.root_task_id=s.task_id
                JOIN dispatch_intents d ON d.attempt_id=a.id AND d.id=?3
          WHERE s.id=?1 AND s.task_id=?4 AND s.project_id=?5 AND s.workspace_id=?6
            AND s.connection_id=?7 AND s.grant_id=?8 AND s.state=?9",
            params![
                session_id, session.attempt_id, session.intent_id, task.id, task.project_id,
                session.workspace_id, session.connection_id, session.grant_id, session.state,
            ],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .optional()
        .map_err(db_error)?;
    let Some((binding, state, executor, record)) = row else {
        return Ok(None);
    };
    let intent: DispatchIntent = decode(&record)?;
    let binding: ExecutionBinding = decode(&binding)?;
    let intent_state = match intent.state {
        IntentState::Prepared => "prepared",
        IntentState::Sent => "sent",
        IntentState::OutcomeUnknown => "outcome_unknown",
        IntentState::Stopped => "stopped",
    };
    Ok((session.id == session_id
        && session.task_id == task.id
        && session.project_id == task.project_id
        && intent.task_id == task.id
        && intent.root_task_id == task.id
        && intent.id == session.intent_id
        && intent.attempt_id == session.attempt_id
        && intent_state == state
        && intent.executor_instance == executor
        && binding == intent.binding
        && binding.workspace_id == session.workspace_id
        && binding.connection_id == session.connection_id)
        .then_some(intent))
}

fn native_recovery_matches(
    evidence: &NativeSessionRecoveryEvidence<'_>,
    session: &ManagedSession,
    intent: &DispatchIntent,
    runtime: &crate::RuntimeBinding,
    connection: &ProviderConnection,
    now: u64,
) -> bool {
    let support = evidence.support;
    let Some(probe) = connection.version_evidence.as_ref() else {
        return false;
    };
    evidence.session_id == session.id
        && evidence.attempt_id == session.attempt_id
        && session.native_session_id.as_deref() == Some(evidence.native_session_id)
        && evidence.binding == &intent.binding
        && evidence.runtime == runtime
        && evidence.connection_revision == connection.revision
        && evidence.route == connection.protocol_route
        && evidence.executable_sha256.as_str() == connection.executable_sha256
        && evidence.valid_until_unix_ms > now
        && probe.state == VersionProbeState::Succeeded
        && probe.exit_code == Some(0)
        && probe.process_reaped
        && probe.executable_sha256 == *evidence.executable_sha256
        && probe.observed_at_unix_ms != 0
        && probe.version_line.as_deref() == Some(support.provider_version.as_str())
        && support.provider == connection.protocol_route.provider()
        && support.require_runtime_capability("session-load").is_ok()
        && support.capabilities.iter().any(|item| {
            item.capability == "session-load"
                && (probe.observed_at_unix_ms..=now).contains(&item.observed_at_unix_ms)
        })
}

fn invalid(message: &str) -> CoreError {
    CoreError::new("INVALID_REQUEST", message)
}
fn key_valid(key: &str) -> Result<()> {
    if key.is_empty() || key.len() > 256 {
        Err(invalid("A bounded idempotency key is required"))
    } else {
        Ok(())
    }
}
fn ms() -> Result<i64> {
    i64::try_from(OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000)
        .map_err(|_| CoreError::new("INTERNAL_ERROR", "Clock outside supported range"))
}
pub(crate) fn event(
    tx: &Transaction<'_>,
    id: &str,
    revision: u64,
    kind: &str,
    payload: Value,
    source: &str,
) -> Result<()> {
    let e = Event {
        sequence: 0,
        event_id: Uuid::new_v4().to_string(),
        aggregate_id: id.into(),
        revision,
        kind: kind.into(),
        occurred_at: now()?,
        payload,
        source: source.into(),
    };
    tx.execute("INSERT INTO events(document) VALUES(?1)", [encode(&e)?])
        .map_err(db_error)?;
    Ok(())
}
fn connection_from(conn: &Connection, id: &str) -> Result<ProviderConnection> {
    let raw: Option<String> = conn
        .query_row("SELECT document FROM connections WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(db_error)?;
    decode(&raw.ok_or_else(|| CoreError::new("NOT_FOUND", "Connection does not exist"))?)
}
fn recorded_session_turn(
    conn: &Connection,
    id: &str,
    text: &str,
    revision: u64,
    key: &str,
) -> Result<Option<String>> {
    let old = session_turn_record(conn, id, key)?;
    match old {
        Some((turn_id, payload))
            if payload == encode(&json!({"text":text,"expected_revision":revision}))? =>
        {
            Ok(Some(turn_id))
        }
        Some(_) => Err(turn_key_conflict()),
        None => Ok(None),
    }
}

fn turn_key_conflict() -> CoreError {
    CoreError::new(
        "CONFIG_CONFLICT",
        "Turn key already used with another message",
    )
}

fn session_turn_record(conn: &Connection, id: &str, key: &str) -> Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT id,payload FROM session_turns WHERE session_id=?1 AND idempotency_key=?2",
        params![id, key],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(db_error)
}

fn has_task_start(conn: &Connection, task_id: &str) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM idempotency WHERE scope=?1)",
        [task_start_scope(task_id)],
        |row| row.get(0),
    )
    .map_err(db_error)
}

fn task_start_record(
    conn: &Connection,
    task_id: &str,
) -> Result<Option<(String, String, TaskStartIntent)>> {
    let mut rows = conn
        .prepare("SELECT key,payload,result FROM idempotency WHERE scope=?1 LIMIT 2")
        .map_err(db_error)?;
    let mut rows = rows.query([task_start_scope(task_id)]).map_err(db_error)?;
    let Some(row) = rows.next().map_err(db_error)? else {
        return Ok(None);
    };
    let key = row.get(0).map_err(db_error)?;
    let payload = row.get(1).map_err(db_error)?;
    let result: String = row.get(2).map_err(db_error)?;
    let intent: TaskStartIntent = decode(&result)?;
    if rows.next().map_err(db_error)?.is_some() || intent.receipt.task_id != task_id {
        return Err(CoreError::new(
            "OUTCOME_UNKNOWN",
            "Task start receipt is inconsistent",
        ));
    }
    Ok(Some((key, payload, intent)))
}

fn session_from(conn: &Connection, id: &str) -> Result<ManagedSession> {
    let raw: Option<String> = conn
        .query_row("SELECT document FROM sessions WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(db_error)?;
    decode(&raw.ok_or_else(|| CoreError::new("NOT_FOUND", "Session does not exist"))?)
}
fn save_session(
    tx: &Transaction<'_>,
    s: &mut ManagedSession,
    kind: &str,
    payload: Value,
    source: &str,
) -> Result<()> {
    s.revision += 1;
    s.updated_at = now()?;
    tx.execute(
        "UPDATE sessions SET document=?1,state=?2 WHERE id=?3",
        params![encode(s)?, s.state, s.id],
    )
    .map_err(db_error)?;
    event(tx, &s.id, s.revision, kind, payload, source)
}
struct ExpectedConnectionSnapshot<'a> {
    executable_sha256: &'a str,
    runtime_plan_digest: &'a str,
    runtime_plan: RuntimePlan,
    version_probe_interpreter: Option<VersionProbeInterpreter>,
}
fn connection_probe_interpreter(
    provider: &str,
    executable: &Path,
) -> Result<Option<VersionProbeInterpreter>> {
    if provider == "custom_acp" {
        return Ok(None);
    }
    resolve_version_probe_interpreter(executable).map_err(|_| {
        invalid("This launcher requires an executable Node.js installation for its version probe")
    })
}
impl Store {
    /// A local authenticated registration authorizes only one bounded version probe.
    /// A separate persisted execution grant is mandatory before session launch.
    pub fn register_connection(
        &mut self,
        name: &str,
        provider: &str,
        executable: &Path,
        arguments: &[String],
        key: &str,
    ) -> Result<ProviderConnection> {
        self.register_connection_exact(name, provider, executable, arguments, key, None)
    }
    fn register_connection_exact(
        &mut self,
        name: &str,
        provider: &str,
        executable: &Path,
        arguments: &[String],
        key: &str,
        expected: Option<ExpectedConnectionSnapshot<'_>>,
    ) -> Result<ProviderConnection> {
        key_valid(key)?;
        let protocol_route = crate::routes::validate_route_arguments(provider, arguments)?;
        let runtime_plan = match expected.as_ref() {
            Some(snapshot) => snapshot.runtime_plan.clone(),
            None => crate::runtime_config::plan_for_provider(provider)?,
        };
        let plan_digest = runtime_plan
            .plan_digest()
            .map_err(crate::runtime_config::config_error)?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected.runtime_plan_digest != plan_digest)
        {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Runtime configuration changed since the owner proposal",
            ));
        }
        if name.trim().is_empty()
            || name.len() > 256
            || arguments.len() > 32
            || arguments.iter().any(|a| a.len() > 4096)
        {
            return Err(invalid("Connection name and arguments must be bounded"));
        }
        let mut registration =
            json!({"name":name,"provider":provider,"executable":executable,"arguments":arguments});
        // Preserve historical default-registration keys; imported plans must be
        // part of the exact idempotency intent and cannot be swapped on replay.
        if !runtime_plan.source_refs.is_empty() {
            registration["runtime_plan_digest"] = json!(plan_digest);
        }
        let payload = encode(&registration)?;
        let old:Option<(String,String)>=self.conn.query_row("SELECT payload,result FROM idempotency WHERE scope='local:connections.register' AND key=?1",[key],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(db_error)?;
        if let Some((old, result)) = old {
            if old != payload {
                return Err(CoreError::new(
                    "CONFIG_CONFLICT",
                    "Connection key already used with another registration",
                ));
            }
            let c: ProviderConnection = decode(&result)?;
            return self.get_connection(&c.id);
        }
        let digest = executable_digest(executable).map_err(|_| {
            invalid("Select an existing canonical executable; digest verification failed")
        })?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected.executable_sha256 != digest.as_str())
        {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Selected executable changed since the owner confirmation proposal",
            ));
        }
        let version_probe_interpreter = connection_probe_interpreter(provider, executable)?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected.version_probe_interpreter != version_probe_interpreter)
        {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Node.js for the version probe changed since confirmation; review a new proposal",
            ));
        }
        let id = Uuid::new_v4().to_string();
        let config_revision =
            crate::runtime_config::configuration_revision(arguments, protocol_route, &plan_digest)?;
        let c = ProviderConnection {
            id: id.clone(),
            name: name.into(),
            provider: provider.into(),
            protocol_route,
            executable: executable.into(),
            arguments: arguments.to_vec(),
            executable_sha256: digest.as_str().into(),
            environment_id: Uuid::new_v4().to_string(),
            identity_ref: format!("unknown:{id}"),
            config_revision,
            runtime_plan: Some(runtime_plan),
            host_id: "local".into(),
            approval_id: Uuid::new_v4().to_string(),
            probe_state: "pending".into(),
            revision: 1,
            capability_snapshot_id: format!("client-no-tools:{id}"),
            identity_status: "unknown".into(),
            config_status: "private_environment_not_sandbox".into(),
            created_at: now()?,
            version_evidence: None,
            version_probe_interpreter,
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        tx.execute(
            "INSERT INTO connections VALUES(?1,?2)",
            params![c.id, encode(&c)?],
        )
        .map_err(db_error)?;
        tx.execute(
            "INSERT INTO idempotency VALUES('local:connections.register',?1,?2,?3)",
            params![key, payload, encode(&c)?],
        )
        .map_err(db_error)?;
        event(
            &tx,
            &c.id,
            c.revision,
            "connection.probe_authorized",
            json!({"connection_id":c.id,"executable_sha256":c.executable_sha256,"approval_id":c.approval_id,"scope":"version_probe_only","identity_status":"unknown"}),
            "user_action",
        )?;
        tx.commit().map_err(db_error)?;
        Ok(c)
    }
    pub fn get_connection(&self, id: &str) -> Result<ProviderConnection> {
        connection_from(&self.conn, id)
    }
    pub fn list_connections(&self) -> Result<Vec<ProviderConnection>> {
        let count: i64 = self
            .conn
            .query_row("SELECT count(*) FROM connections", [], |r| r.get(0))
            .map_err(db_error)?;
        if count > 1000 {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Connection listing exceeds its bounded limit",
            ));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT document FROM connections ORDER BY rowid DESC")
            .map_err(db_error)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_error)?;
        rows.map(|r| decode(&r.map_err(db_error)?)).collect()
    }
    pub fn get_session(&self, id: &str) -> Result<ManagedSession> {
        session_from(&self.conn, id)
    }
    pub fn list_sessions(&self) -> Result<Vec<ManagedSession>> {
        let count: i64 = self
            .conn
            .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
            .map_err(db_error)?;
        if count > 1000 {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Session listing exceeds its bounded limit",
            ));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT document FROM sessions ORDER BY rowid DESC")
            .map_err(db_error)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_error)?;
        rows.map(|r| decode(&r.map_err(db_error)?)).collect()
    }
    pub(crate) fn has_task_start(&self, task_id: &str) -> Result<bool> {
        has_task_start(&self.conn, task_id)
    }

    pub(crate) fn task_start_replay(
        &self,
        task_id: &str,
        key: &str,
        payload: &str,
    ) -> Result<Option<TaskStartReceipt>> {
        key_valid(key)?;
        let Some((original_key, original_payload, intent)) =
            task_start_record(&self.conn, task_id)?
        else {
            return Ok(None);
        };
        if original_key != key || original_payload != payload {
            return Err(task_start_conflict());
        }
        Ok(Some(intent.receipt))
    }

    pub(crate) fn reserve_task_start(
        &mut self,
        request: (&str, &str, &str, &str, u64, &str),
        payload: &str,
    ) -> Result<TaskStartReceipt> {
        let (task_id, workspace, connection, grant, revision, key) = request;
        key_valid(key)?;
        let session_key = format!("baton-task-start:{}", Uuid::new_v4());
        let (_, receipt) = self.create_session_inner(
            (
                task_id,
                workspace,
                connection,
                grant,
                revision,
                &session_key,
            ),
            None,
            None,
            Some((key, payload)),
        )?;
        receipt.ok_or_else(|| CoreError::new("INTERNAL_ERROR", "Task start receipt is missing"))
    }

    pub fn create_session(
        &mut self,
        task_id: &str,
        workspace_id: &str,
        connection_id: &str,
        grant_id: &str,
        expected_revision: u64,
        key: &str,
    ) -> Result<ManagedSession> {
        self.create_session_inner(
            (
                task_id,
                workspace_id,
                connection_id,
                grant_id,
                expected_revision,
                key,
            ),
            None,
            None,
            None,
        )
        .map(|(session, _)| session)
    }
    pub(crate) fn create_session_for_goal(
        &mut self,
        request: (&str, &str, &str, &str, u64, &str),
        context: crate::goal_store::GoalDispatchContext,
    ) -> Result<ManagedSession> {
        self.create_session_inner(request, Some(context), None, None)
            .map(|(session, _)| session)
    }
    pub(crate) fn create_session_for_factory(
        &mut self,
        request: (&str, &str, &str, &str, u64, &str),
        context: crate::factory::FactoryDispatchContext,
    ) -> Result<ManagedSession> {
        self.create_session_inner(request, None, Some(context), None)
            .map(|(session, _)| session)
    }
    fn create_session_inner(
        &mut self,
        request: (&str, &str, &str, &str, u64, &str),
        goal: Option<crate::goal_store::GoalDispatchContext>,
        factory: Option<crate::factory::FactoryDispatchContext>,
        task_start: Option<(&str, &str)>,
    ) -> Result<(ManagedSession, Option<TaskStartReceipt>)> {
        #[cfg(debug_assertions)]
        let mut factory_phase_clock = factory.as_ref().map(|_| Instant::now());
        let (task_id, workspace_id, connection_id, grant_id, expected_revision, key) = request;
        key_valid(key)?;
        let payload = encode(
            &json!({"task_id":task_id,"workspace_id":workspace_id,"connection_id":connection_id,"grant_id":grant_id,"expected_revision":expected_revision}),
        )?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT payload,document FROM sessions WHERE task_id=?1 AND idempotency_key=?2",
                params![task_id, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((old, document)) = old {
            if old != payload {
                return Err(CoreError::new(
                    "CONFIG_CONFLICT",
                    "Session key already used with another request",
                ));
            }
            if task_start.is_some() {
                return Err(task_start_conflict());
            }
            return Ok((decode(&document)?, None));
        }
        if task_start.is_some() && has_task_start(&tx, task_id)? {
            return Err(task_start_conflict());
        }
        let command_fenced: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM command_workspace_fences WHERE workspace_id=?1)",
                [workspace_id],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        if command_fenced {
            return Err(CoreError::new(
                "OUTCOME_UNKNOWN",
                "Workspace has an active or unreconciled command writer",
            ));
        }
        let raw: Option<String> = tx
            .query_row("SELECT document FROM tasks WHERE id=?1", [task_id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db_error)?;
        let mut task: Task =
            decode(&raw.ok_or_else(|| CoreError::new("NOT_FOUND", "Task does not exist"))?)?;
        let factory_goal_root = goal
            .as_ref()
            .map(|context| crate::goal_store::factory_goal_session_root(&tx, context, &task.id))
            .transpose()?
            .flatten();
        if factory.is_none()
            && factory_goal_root.is_none()
            && crate::factory::is_factory_task(&tx, &task.id)?
        {
            return Err(CoreError::new(
                "AUTH_REQUIRED",
                "Factory descendants require their private Factory dispatch context",
            ));
        }
        let canonical_root = if let Some(context) = factory.as_ref() {
            context.root_task_id().to_owned()
        } else {
            factory_goal_root.unwrap_or_else(|| task.id.clone())
        };
        if task.revision != expected_revision {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Task changed before session creation",
            ));
        }
        if task.state != TaskState::Draft
            && !((goal.is_some() || factory.is_some())
                && matches!(task.state, TaskState::Running | TaskState::OutcomeUnknown))
        {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "Only a draft task or current privately bound Goal node can start a managed session",
            ));
        }
        if task_start.is_some() {
            if task.code_workspace_binding.is_none() {
                return Err(CoreError::new(
                    "AUTH_REQUIRED",
                    "Prepare this task's isolated Git workspace before starting it",
                ));
            }
            let has_prior_execution: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM attempts WHERE task_id=?1) OR EXISTS(SELECT 1 FROM goal_runs WHERE task_id=?1)",
                [task_id], |row| row.get(0),
            ).map_err(db_error)?;
            if has_prior_execution {
                return Err(CoreError::new(
                    "CONFIG_CONFLICT",
                    "This task already has execution history; review it before starting another attempt",
                ));
            }
        }
        // Old idempotent Session receipts above remain historical reads. Only a
        // new admission must obey the Task's optional physical workspace binding.
        crate::task_workspace_binding::require_task_binding_for_session(
            &tx,
            &task,
            task_id,
            workspace_id,
        )?;
        let validate = if goal.is_some() || factory.is_some() {
            validate_grant_live_from_with_data
        } else {
            validate_grant_from_with_data
        };
        let grant = validate(
            &tx,
            grant_id,
            &task.project_id,
            workspace_id,
            connection_id,
            self.data_input.as_ref(),
        )?;
        let connection = connection_from(&tx, connection_id)?;
        let digest = BinaryDigest::parse(&connection.executable_sha256)
            .map_err(|_| invalid("Connection digest is invalid"))?;
        verify_executable(&connection.executable, &digest).map_err(|_| {
            CoreError::new(
                "INPUT_CHANGED",
                "Selected executable changed; register and approve it again",
            )
        })?;
        #[cfg(debug_assertions)]
        if let Some(clock) = factory_phase_clock.as_mut() {
            crate::ipc::goal_diagnostics::emit(
                "factory_admission_phase",
                Some(clock.elapsed()),
                [false; 6],
                5,
                None,
            );
            *clock = Instant::now();
        }
        let busy:i64=tx.query_row("SELECT count(*) FROM (SELECT workspace_id,state FROM sessions UNION ALL SELECT workspace_id,state FROM conversations) WHERE workspace_id=?1 AND state NOT IN('stopped','failed')",[workspace_id],|r|r.get(0)).map_err(db_error)?;
        let lease: Option<(String, i64)> = tx
            .query_row(
                "SELECT holder,fencing_token FROM workspace_leases WHERE resource=?1",
                [workspace_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if busy != 0 || lease.as_ref().is_some_and(|(holder, _)| !holder.is_empty()) {
            return Err(CoreError::new(
                "WORKSPACE_BUSY",
                "Workspace has an unreconciled writer; lease expiry is not proof of stop",
            ));
        }
        crate::policy::validate_ancestor_grant_budgets_from(&tx, grant_id)?;
        let total: i64 = tx
            .query_row(
                "SELECT count(*) FROM (SELECT root_grant_id,state FROM sessions UNION ALL SELECT root_grant_id,state FROM conversations) WHERE root_grant_id=?1",
                [&grant.root_grant_id],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        let active:i64=tx.query_row("SELECT count(*) FROM (SELECT root_grant_id,state FROM sessions UNION ALL SELECT root_grant_id,state FROM conversations) WHERE root_grant_id=?1 AND state NOT IN('stopped','failed')",[&grant.root_grant_id],|r|r.get(0)).map_err(db_error)?;
        let root = crate::policy::grant_from_for_supervisor(&tx, &grant.root_grant_id)?;
        if total >= i64::from(root.scope.max_attempts)
            || active >= i64::from(root.scope.max_concurrency)
        {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Shared root grant attempt or concurrency limit reached",
            ));
        }
        let own_total: i64 = tx
            .query_row(
                "SELECT count(*) FROM (SELECT grant_id,state FROM sessions UNION ALL SELECT grant_id,state FROM conversations) WHERE grant_id=?1",
                [grant_id],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        let own_active:i64=tx.query_row("SELECT count(*) FROM (SELECT grant_id,state FROM sessions UNION ALL SELECT grant_id,state FROM conversations) WHERE grant_id=?1 AND state NOT IN('stopped','failed')",[grant_id],|r|r.get(0)).map_err(db_error)?;
        if own_total >= i64::from(grant.scope.max_attempts)
            || own_active >= i64::from(grant.scope.max_concurrency)
        {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Execution grant attempt or concurrency limit reached",
            ));
        }
        let running: i64 = tx
            .query_row(
                "SELECT count(*) FROM (SELECT state FROM sessions UNION ALL SELECT state FROM conversations) WHERE state NOT IN('stopped','failed')",
                [],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        if running >= 4 {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Local supervisor concurrency limit reached",
            ));
        }
        if let Some(context) = goal.as_ref() {
            crate::goal_store::preflight_factory_goal_reservation(
                &tx,
                context,
                self.data_input.as_ref(),
            )?;
        }
        for scope in [
            format!("project:{}", task.project_id),
            format!("root:{}", canonical_root),
        ] {
            tx.execute(
                "INSERT OR IGNORE INTO budgets(scope,total_limit,parallel_limit) VALUES(?1,?2,?3)",
                params![scope, root.scope.max_attempts, root.scope.max_concurrency],
            )
            .map_err(db_error)?;
            if tx.execute("UPDATE budgets SET consumed=consumed+1,active=active+1 WHERE scope=?1 AND consumed<total_limit AND active<parallel_limit",[scope]).map_err(db_error)?!=1{return Err(CoreError::new("RESOURCE_LIMIT","Shared project or task budget exhausted"));}
        }
        let workspace_raw: String = tx
            .query_row(
                "SELECT document FROM managed_workspaces WHERE id=?1",
                [workspace_id],
                |r| r.get(0),
            )
            .map_err(db_error)?;
        let workspace: ManagedWorkspace = decode(&workspace_raw)?;
        let connection_binding = &grant.connection_bindings[connection_id];
        let binding = ExecutionBinding {
            connection_id: connection_id.into(),
            environment_id: connection.environment_id.clone(),
            identity_ref: connection.identity_ref.clone(),
            host_id: connection.host_id.clone(),
            workspace_id: workspace_id.into(),
            config_revision: connection.config_revision.clone(),
            input_revision: workspace.base_revision.clone(),
            capability_snapshot_id: connection_binding.capability_snapshot_id.clone(),
            policy_revision: format!("{}:{}", grant.id, grant.revision),
        };
        let intent = DispatchIntent {
            id: Uuid::new_v4().to_string(),
            attempt_id: Uuid::new_v4().to_string(),
            task_id: task.id.clone(),
            root_task_id: canonical_root.clone(),
            state: IntentState::Prepared,
            executor_instance: None,
            binding,
        };
        tx.execute(
            "INSERT INTO attempts VALUES(?1,?2,?3,?4,?5)",
            params![
                intent.attempt_id,
                task.id,
                canonical_root,
                encode(&intent.binding)?,
                format!("session:{key}")
            ],
        )
        .map_err(db_error)?;
        tx.execute(
            "INSERT INTO dispatch_intents VALUES(?1,?2,'prepared',NULL,?3)",
            params![intent.id, intent.attempt_id, encode(&intent)?],
        )
        .map_err(db_error)?;
        let id = Uuid::new_v4().to_string();
        let timestamp = now()?;
        let fencing_token = lease
            .map_or(0, |(_, token)| token)
            .checked_add(1)
            .ok_or_else(|| CoreError::new("RESOURCE_LIMIT", "Lease generation exhausted"))?;
        let expiry = ms()?
            .checked_add(grant.scope.max_duration_ms.min(3_600_000) as i64)
            .ok_or_else(|| invalid("Duration overflow"))?;
        tx.execute("INSERT INTO workspace_leases VALUES(?1,?2,?3,?4) ON CONFLICT(resource) DO UPDATE SET holder=excluded.holder,fencing_token=excluded.fencing_token,expires_at=excluded.expires_at",params![workspace_id,id,fencing_token,expiry]).map_err(db_error)?;
        let session = ManagedSession {
            id,
            task_id: task.id.clone(),
            project_id: task.project_id.clone(),
            workspace_id: workspace_id.into(),
            connection_id: connection_id.into(),
            grant_id: grant_id.into(),
            state: "starting".into(),
            revision: 1,
            native_session_id: None,
            created_at: timestamp.clone(),
            updated_at: timestamp.clone(),
            last_error: None,
            turn_state: None,
            attempt_id: intent.attempt_id.clone(),
            intent_id: intent.id.clone(),
            fencing_token: fencing_token as u64,
            runtime_snapshot: None,
        };
        tx.execute(
            "INSERT INTO sessions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                session.id,
                task.id,
                task.project_id,
                workspace_id,
                connection_id,
                grant_id,
                grant.root_grant_id,
                session.state,
                encode(&session)?,
                key,
                payload
            ],
        )
        .map_err(db_error)?;
        if let Some(context) = goal.as_ref() {
            crate::goal_store::reserve_session(
                &tx,
                context,
                &session,
                &intent.binding,
                self.data_input.as_ref(),
                self.graph_input.as_ref(),
            )?;
            #[cfg(test)]
            goal_reservation_fault_fixture::apply(&tx, &mut task);
            if task.state == TaskState::OutcomeUnknown
                && crate::goal_store::reserved_factory_goal_task_continuation(
                    &tx,
                    context,
                    &session,
                    self.data_input.as_ref(),
                )?
            {
                // The old generic unknown projection represented an actually
                // joined, normally completed Factory handoff. Only this fully
                // verified new derived reservation continues the Task; this is
                // neither a worker-start receipt nor a general unknown retry.
                task.state = TaskState::Running;
            }
        }
        if let Some(context) = factory.as_ref() {
            #[cfg(debug_assertions)]
            if let Some(clock) = factory_phase_clock.as_mut() {
                crate::ipc::goal_diagnostics::emit(
                    "factory_admission_phase",
                    Some(clock.elapsed()),
                    [false; 6],
                    6,
                    None,
                );
                *clock = Instant::now();
            }
            crate::factory::reserve_factory_session(
                &tx,
                context,
                &session,
                &intent.binding,
                self.data_input.as_ref(),
            )?;
            #[cfg(debug_assertions)]
            if let Some(clock) = factory_phase_clock.as_mut() {
                crate::ipc::goal_diagnostics::emit(
                    "factory_admission_phase",
                    Some(clock.elapsed()),
                    [false; 6],
                    7,
                    None,
                );
                *clock = Instant::now();
            }
        } else if goal.is_none() {
            Store::reserve_ordinary_shared_budget(&tx, &session, &grant, &canonical_root)?;
        }
        // Factory lineage and the exact reservation were verified above.
        // Check the Task pin before committing any attempt or launch intent.
        crate::runtime_config::check_task_plan(&tx, &task.id, &task.project_id, &connection)?;
        task.revision += 1;
        task.updated_at = timestamp;
        tx.execute(
            "UPDATE tasks SET document=?1 WHERE id=?2",
            params![encode(&task)?, task.id],
        )
        .map_err(db_error)?;
        event(
            &tx,
            &session.id,
            session.revision,
            "session.launch_reserved",
            json!({"task_id":task.id,"attempt_id":intent.attempt_id,"intent_id":intent.id,"binding":intent.binding,"fencing_token":session.fencing_token,"identity_status":"unknown","history_capture":{"normalized_updates":true,"raw_protocol":false,"stderr":false,"completeness":"partial"}}),
            "user_action",
        )?;
        if let Some(context) = goal.as_ref() {
            crate::goal_store::seal_factory_goal_read(
                &tx,
                context,
                &session.attempt_id,
                &session.intent_id,
                Some(&session),
                self.data_input.as_ref(),
            )?;
        }
        let start_receipt = task_start
            .map(|(key, request)| -> Result<_> {
                let binding = task.code_workspace_binding.as_ref().ok_or_else(|| {
                    CoreError::new("INPUT_CHANGED", "Task workspace binding is missing")
                })?;
                let intent = TaskStartIntent {
                    receipt: TaskStartReceipt {
                        session_id: session.id.clone(),
                        task_id: task_id.into(),
                        attempt_id: session.attempt_id.clone(),
                        task_revision: expected_revision,
                        spec_revision: task.spec_revision,
                    },
                    workspace_binding_id: binding.receipt.binding_id.clone(),
                    workspace_binding_revision: binding.revision,
                    grant_revision: grant.revision,
                    goal_sha256: agentbaton_workspaces::validation::sha256(task.goal.as_bytes()),
                };
                tx.execute(
                    "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,?4)",
                    params![task_start_scope(task_id), key, request, encode(&intent)?],
                )
                .map_err(db_error)?;
                Ok(intent.receipt)
            })
            .transpose()?;
        tx.commit().map_err(db_error)?;
        #[cfg(debug_assertions)]
        if let Some(clock) = factory_phase_clock {
            crate::ipc::goal_diagnostics::emit(
                "factory_admission_phase",
                Some(clock.elapsed()),
                [false; 6],
                8,
                None,
            );
        }
        Ok((session, start_receipt))
    }
    // Read a committed ordinary task turn by its original send intent. A
    // missing row is not evidence that an in-flight request will never commit.
    pub(crate) fn recover_session_send(
        &self,
        id: &str,
        text: &str,
        revision: u64,
        key: &str,
    ) -> Result<Option<(String, ManagedSession)>> {
        key_valid(key)?;
        self.require_ordinary_session(id)?;
        self.require_manual_turn_key(id, key)?;
        let turn_id = recorded_session_turn(&self.conn, id, text, revision, key)?;
        turn_id
            .map(|turn_id| Ok((turn_id, session_from(&self.conn, id)?)))
            .transpose()
    }

    fn require_ordinary_session(&self, id: &str) -> Result<()> {
        if crate::goal_store::owns_session(&self.conn, id)?
            || crate::factory::owns_session(&self.conn, id)?
        {
            return Err(CoreError::new(
                "AUTH_REQUIRED",
                "Owned turns require their private dispatcher",
            ));
        }
        Ok(())
    }

    fn require_manual_turn_key(&self, id: &str, key: &str) -> Result<()> {
        if key == initial_task_goal_key(id)
            && task_start_record(&self.conn, &self.get_session(id)?.task_id)?
                .is_some_and(|(_, _, intent)| intent.receipt.session_id == id)
        {
            return Err(CoreError::new(
                "AUTH_REQUIRED",
                "The recorded initial goal is owned by the daemon",
            ));
        }
        Ok(())
    }

    pub fn send_session(
        &mut self,
        id: &str,
        text: &str,
        revision: u64,
        key: &str,
    ) -> Result<(ManagedSession, bool)> {
        self.require_manual_turn_key(id, key)?;
        self.send_session_inner(id, text, revision, key, false, false)
    }
    fn initial_task_goal(
        &self,
        session: &ManagedSession,
        intent: &TaskStartIntent,
    ) -> Result<String> {
        let task = self.get(&session.task_id)?;
        let binding = task
            .code_workspace_binding
            .as_ref()
            .ok_or_else(|| CoreError::new("INPUT_CHANGED", "Task workspace binding is missing"))?;
        let dispatch = self.intent(&session.intent_id)?;
        let grant = validate_grant_from_with_data(
            &self.conn,
            &session.grant_id,
            &session.project_id,
            &session.workspace_id,
            &session.connection_id,
            self.data_input.as_ref(),
        )?;
        if task.state != TaskState::Running
            || task.project_id != session.project_id
            || intent.receipt.task_revision.checked_add(2) != Some(task.revision)
            || task.spec_revision != intent.receipt.spec_revision
            || agentbaton_workspaces::validation::sha256(task.goal.as_bytes()) != intent.goal_sha256
            || session.attempt_id != intent.receipt.attempt_id
            || grant.revision != intent.grant_revision
            || dispatch.state != IntentState::Sent
            || dispatch.executor_instance.as_deref() != Some(&session.id)
            || dispatch.attempt_id != session.attempt_id
            || dispatch.task_id != session.task_id
            || dispatch.binding.workspace_id != session.workspace_id
            || dispatch.binding.connection_id != session.connection_id
            || binding.state != crate::task_workspace_binding::TaskWorkspaceBindingState::Ready
            || binding.receipt.binding_id != intent.workspace_binding_id
            || binding.revision != intent.workspace_binding_revision
            || binding.receipt.workspace_id != session.workspace_id
            || binding.receipt.spec_revision != task.spec_revision
            || binding.receipt.source_pin.head != dispatch.binding.input_revision
            || self.get_project(&task.project_id)?.revision != binding.receipt.project_revision
        {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Task start binding changed before the first goal",
            ));
        }
        let connection = self.get_connection(&session.connection_id)?;
        let runtime = self.runtime_binding(&session.id)?;
        let plan = crate::runtime_config::approved_task_plan(
            &self.conn,
            &task.id,
            &task.project_id,
            &connection,
        )?
        .plan_digest()
        .map_err(crate::runtime_config::config_error)?;
        if !runtime.as_ref().is_some_and(|runtime| {
            runtime.session_id == session.id
                && runtime.attempt_id == session.attempt_id
                && runtime.connection_config_revision == connection.config_revision
                && runtime.plan_digest == plan
                && session.runtime_snapshot.as_ref() == Some(runtime)
                && dispatch.binding.config_revision == connection.config_revision
                && dispatch.binding.environment_id == connection.environment_id
                && dispatch.binding.identity_ref == connection.identity_ref
                && dispatch.binding.host_id == connection.host_id
        }) {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Approved runtime binding changed before the first goal",
            ));
        }
        Ok(task.goal)
    }

    fn record_initial_goal_blocked(&mut self, id: &str, code: &str) -> Result<()> {
        let mut session = self.get_session(id)?;
        session.state = "cancel_requested".into();
        session.last_error = Some("initial_task_goal_blocked".into());
        let tx = self.conn.transaction().map_err(db_error)?;
        save_session(
            &tx,
            &mut session,
            "session.initial_task_goal_blocked",
            json!({"code":code,"stop_confirmed":false}),
            "baton_supervisor",
        )?;
        tx.commit().map_err(db_error)
    }

    pub(crate) fn send_goal_session(
        &mut self,
        id: &str,
        text: &str,
        revision: u64,
        key: &str,
    ) -> Result<(ManagedSession, bool)> {
        self.send_session_inner(id, text, revision, key, true, false)
    }
    pub(crate) fn send_factory_session(
        &mut self,
        id: &str,
        text: &str,
        revision: u64,
        key: &str,
    ) -> Result<(ManagedSession, bool)> {
        self.send_session_inner(id, text, revision, key, false, true)
    }
    fn send_session_inner(
        &mut self,
        id: &str,
        text: &str,
        revision: u64,
        key: &str,
        goal: bool,
        factory: bool,
    ) -> Result<(ManagedSession, bool)> {
        key_valid(key)?;
        if crate::goal_store::owns_session(&self.conn, id)? != goal
            || crate::factory::owns_session(&self.conn, id)? != factory
        {
            return Err(CoreError::new(
                "AUTH_REQUIRED",
                "Goal-owned turns require their private fixed-node dispatcher",
            ));
        }
        if text.trim().is_empty()
            || text.len()
                > if factory {
                    agentbaton_providers::MAX_FRAME_BYTES / 8
                } else {
                    65536
                }
        {
            return Err(invalid("Message must be nonempty and at most 64 KiB"));
        }
        let payload = encode(&json!({"text":text,"expected_revision":revision}))?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if recorded_session_turn(&tx, id, text, revision, key)?.is_some() {
            return Ok((session_from(&tx, id)?, false));
        }
        if !goal && !factory {
            task_message_resolution::check_discarded_send(&tx, id, key, revision, text)?;
        }
        let mut session = session_from(&tx, id)?;
        if session.revision != revision {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Session changed; refresh before sending",
            ));
        }
        if session.state != "ready" {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "Session is not ready; unknown outcomes are never replayed",
            ));
        }
        validate_grant_live_from_with_data(
            &tx,
            &session.grant_id,
            &session.project_id,
            &session.workspace_id,
            &session.connection_id,
            self.data_input.as_ref(),
        )?;
        let lease: Option<(String, i64)> = tx
            .query_row(
                "SELECT holder,fencing_token FROM workspace_leases WHERE resource=?1",
                [&session.workspace_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if lease != Some((session.id.clone(), session.fencing_token as i64)) {
            return Err(CoreError::new(
                "WORKSPACE_BUSY",
                "Session writer lease no longer matches",
            ));
        }
        let turn_id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO session_turns VALUES(?1,?2,'pending',?3,?4,?5)",
            params![
                turn_id,
                id,
                encode(&json!({"turn_id":turn_id,"text":text}))?,
                key,
                payload
            ],
        )
        .map_err(db_error)?;
        session.state = "running".into();
        session.turn_state = Some("running".into());
        save_session(
            &tx,
            &mut session,
            "session.message_queued",
            json!({"turn_id":turn_id,"text":text}),
            "user_action",
        )?;
        tx.commit().map_err(db_error)?;
        Ok((session, true))
    }
    pub fn cancel_session(
        &mut self,
        id: &str,
        revision: u64,
        key: &str,
        owned: bool,
    ) -> Result<ManagedSession> {
        key_valid(key)?;
        let scope = format!("local:{id}:sessions.cancel");
        let payload = encode(&json!({"expected_revision":revision}))?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2",
                params![scope, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((old, _)) = old {
            if old != payload {
                return Err(CoreError::new("CONFIG_CONFLICT", "Cancel key was reused"));
            }
            return session_from(&tx, id);
        }
        let mut s = session_from(&tx, id)?;
        if revision == 0 || revision > s.revision {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Cancel revision is ahead of this immutable session",
            ));
        }
        if !owned && s.state != "stopped" {
            return Err(CoreError::new(
                "OUTCOME_UNKNOWN",
                "No owned process control exists; reconcile before claiming cancellation",
            ));
        }
        if s.state != "stopped" {
            s.state = "cancel_requested".into();
            save_session(
                &tx,
                &mut s,
                "session.cancel_requested",
                json!({}),
                "user_action",
            )?;
        }
        tx.execute(
            "INSERT INTO idempotency VALUES(?1,?2,?3,?4)",
            params![scope, key, payload, encode(&s)?],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(s)
    }
    pub(crate) fn record_turn_queue_failure(&mut self, id: &str) -> Result<()> {
        self.session_failure(id, "turn_queue_failure_requires_reconciliation")
    }
    pub(crate) fn recover_sessions(&mut self) -> Result<()> {
        let ids: Vec<String> = {
            let mut stmt=self.conn.prepare("SELECT id FROM sessions WHERE state NOT IN('stopped','failed','outcome_unknown')").map_err(db_error)?;
            let rows = stmt.query_map([], |r| r.get(0)).map_err(db_error)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(db_error)?
        };
        for id in ids {
            self.session_failure(&id, "daemon_restart_requires_reconciliation")?;
        }
        let pending: Vec<ProviderConnection> = {
            let mut stmt=self.conn.prepare("SELECT document FROM connections WHERE json_extract(document,'$.probe_state')='pending'").map_err(db_error)?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(db_error)?;
            rows.map(|r| decode(&r.map_err(db_error)?))
                .collect::<Result<Vec<_>>>()?
        };
        for c in pending {
            if let Some(a) = connection_probe::latest(&self.conn, &c.id)? {
                self.finish_connection_probe(&a.id, Err("probe_interrupted".into()), false)?;
            } else {
                self.finish_probe(&c.id, Err("probe_interrupted".into()))?;
            }
        }
        Ok(())
    }
    fn finish_probe(
        &mut self,
        id: &str,
        result: std::result::Result<VersionEvidence, String>,
    ) -> Result<()> {
        let mut c = self.get_connection(id)?;
        c.revision += 1;
        c.probe_state = if result
            .as_ref()
            .is_ok_and(|r| r.state == VersionProbeState::Succeeded)
        {
            "ready"
        } else {
            "failed"
        }
        .into();
        c.version_evidence = result.ok();
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE connections SET document=?1 WHERE id=?2",
            params![encode(&c)?, id],
        )
        .map_err(db_error)?;
        event(
            &tx,
            id,
            c.revision,
            "connection.probe_finished",
            json!({"probe_state":c.probe_state,"version_evidence":c.version_evidence,"identity_status":"unknown"}),
            "provider_runtime",
        )?;
        tx.commit().map_err(db_error)
    }
    fn session_failure(&mut self, id: &str, reason: &str) -> Result<()> {
        let mut s = self.get_session(id)?;
        if s.state == "stopped" {
            let tx = self.conn.transaction().map_err(db_error)?;
            save_session(
                &tx,
                &mut s,
                "session.late_failure",
                json!({"reason":reason,"received_after_stop":true}),
                "baton_supervisor",
            )?;
            return tx.commit().map_err(db_error);
        }
        if s.state != "cancel_requested" {
            s.state = "outcome_unknown".into();
        }
        s.last_error = Some(reason.into());
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute("UPDATE session_turns SET state='outcome_unknown' WHERE session_id=?1 AND state='pending'",[id]).map_err(db_error)?;
        save_session(
            &tx,
            &mut s,
            "session.outcome_unknown",
            json!({"reason":reason,"automatic_replay":false}),
            "baton_supervisor",
        )?;
        tx.commit().map_err(db_error)
    }
}

pub(crate) enum Work {
    Prompt(String),
    GoalPrompt {
        text: String,
        stop: owned_stop::TurnTicket,
    },
}
pub(crate) enum Outcome {
    Ready(String, String),
    Update(String, Value),
    Turn(String, String),
    GoalTurn {
        id: String,
        ticket: owned_stop::TurnTicket,
        state: String,
    },
    Failure(String, String),
}
pub(crate) struct WorkerReceipt {
    completed_turn: Option<CompletedTurnProof>,
    capture: Option<crate::factory::FactoryCapture>,
    pub(crate) elapsed_ms: u64,
    pub(crate) reason: String,
    pub(crate) process_reaped: bool,
    pub(crate) never_started: bool,
}
struct Worker {
    owned_stop: Option<Arc<owned_stop::LaunchBinding>>,
    commands: SyncSender<Work>,
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<WorkerReceipt>,
}
pub struct Supervisor {
    workers: HashMap<String, Worker>,
    retained_receipts: HashMap<String, RetainedReceipt>,
    probes: HashMap<String, JoinHandle<std::result::Result<VersionEvidence, String>>>,
    retry_probes: HashMap<String, JoinHandle<std::result::Result<VersionEvidence, String>>>,
    retry_probe_receipts: HashMap<String, std::result::Result<VersionEvidence, String>>,
    events: Receiver<Outcome>,
    sender: SyncSender<Outcome>,
    runtime: PathBuf,
    launch_clocks: HashMap<String, Instant>,
    // Process-local service hint, never permission or a stop/join receipt.
    goal_stop_hint: bool,
}
impl Supervisor {
    pub fn new(runtime: &Path) -> Self {
        let (sender, events) = mpsc::sync_channel(64);
        Self {
            workers: HashMap::new(),
            retained_receipts: HashMap::new(),
            probes: HashMap::new(),
            retry_probes: HashMap::new(),
            retry_probe_receipts: HashMap::new(),
            events,
            sender,
            runtime: runtime.into(),
            launch_clocks: HashMap::new(),
            goal_stop_hint: false,
        }
    }
    pub(crate) fn take_goal_stop_hint(&mut self) -> bool {
        std::mem::take(&mut self.goal_stop_hint)
    }
    fn environment(&self, c: &ProviderConnection) -> Result<BTreeMap<OsString, OsString>> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let base = self.runtime.join("environments");
        for path in [&base, &base.join(&c.environment_id)] {
            if !path.exists() {
                let mut b = std::fs::DirBuilder::new();
                b.mode(0o700).create(path).map_err(|_| {
                    CoreError::new(
                        "PERMISSION_DENIED",
                        "Cannot create private runtime environment",
                    )
                })?;
            }
            let m = std::fs::symlink_metadata(path)
                .map_err(|_| invalid("Environment directory inaccessible"))?;
            if !m.is_dir()
                || m.file_type().is_symlink()
                || m.permissions().mode() & 0o077 != 0
                || m.uid() != rustix::process::geteuid().as_raw()
            {
                return Err(CoreError::new("PERMISSION_DENIED","Runtime environment must be private and owned; no existing permissions changed"));
            }
        }
        let home = base.join(&c.environment_id);
        Ok(BTreeMap::from([
            (OsString::from("HOME"), home.as_os_str().to_owned()),
            (
                OsString::from("XDG_CONFIG_HOME"),
                home.join("config").into_os_string(),
            ),
            (
                OsString::from("XDG_STATE_HOME"),
                home.join("state").into_os_string(),
            ),
        ]))
    }
    pub(crate) fn configuration_root(&self) -> Result<RuntimeRoot> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let directory = self.runtime.join("runtime-config");
        match std::fs::DirBuilder::new().mode(0o700).create(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => {
                return Err(CoreError::new(
                    "RESOURCE_LIMIT",
                    "Cannot create private configuration staging directory",
                ))
            }
        }
        let meta = std::fs::symlink_metadata(&directory)
            .map_err(|_| invalid("Configuration namespace is inaccessible"))?;
        if !meta.is_dir()
            || meta.file_type().is_symlink()
            || meta.permissions().mode() & 0o077 != 0
            || meta.uid() != rustix::process::geteuid().as_raw()
        {
            return Err(CoreError::new("PERMISSION_DENIED", "Configuration namespace must be private and owned; existing permissions are not changed"));
        }
        RuntimeRoot::open(&directory).map_err(crate::runtime_config::config_error)
    }
    pub fn probe(&mut self, store: &Store, id: &str) -> Result<()> {
        let c = store.get_connection(id)?;
        if connection_probe::latest(&store.conn, id)?.is_some() {
            return Ok(());
        }
        if c.probe_state != "pending" || self.probes.contains_key(id) {
            return Ok(());
        }
        if self.probes.len() + self.retry_probes.len() >= 4 {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Version probe concurrency limit reached",
            ));
        }
        let environment = self.environment(&c)?;
        let id = c.id.clone();
        let request = VersionProbeRequest {
            executable: c.executable,
            expected_sha256: BinaryDigest::parse(&c.executable_sha256)
                .map_err(|_| invalid("Invalid connection digest"))?,
            working_directory: self.runtime.clone(),
            approval_reference: c.approval_id,
            environment,
            timeout: Duration::from_secs(3),
        };
        let interpreter = c.version_probe_interpreter;
        let thread = std::thread::Builder::new()
            .name("baton-version-probe".into())
            .spawn(move || {
                probe_version_with_interpreter(request, interpreter.as_ref())
                    .map_err(|_| "version_probe_failed".to_owned())
            })
            .map_err(|_| {
                CoreError::new(
                    "RESOURCE_LIMIT",
                    "Cannot start bounded version probe worker",
                )
            })?;
        self.probes.insert(id, thread);
        Ok(())
    }
    pub fn launch(&mut self, store: &mut Store, id: &str) -> Result<()> {
        if self.workers.contains_key(id) || self.retained_receipts.contains_key(id) {
            return Ok(());
        }
        self.launch_clocks
            .entry(id.to_owned())
            .or_insert_with(Instant::now);
        let s = store.get_session(id)?;
        if s.state != "starting" {
            return Ok(());
        }
        let c = store.get_connection(&s.connection_id)?;
        let plan =
            crate::runtime_config::approved_task_plan(&store.conn, &s.task_id, &s.project_id, &c)?;
        let goal_duration = store
            .goal_session_duration(id)?
            .or(store.shared_session_duration(id)?);
        let grant = if goal_duration.is_some() {
            crate::policy::validate_grant_live_from_with_data(
                &store.conn,
                &s.grant_id,
                &s.project_id,
                &s.workspace_id,
                &s.connection_id,
                store.data_input.as_ref(),
            )?
        } else {
            store.validate_grant(
                &s.grant_id,
                &s.project_id,
                &s.workspace_id,
                &s.connection_id,
            )?
        };
        let workspace = store
            .list_workspaces(&s.project_id)?
            .into_iter()
            .find(|w| w.id == s.workspace_id)
            .ok_or_else(|| invalid("Workspace unavailable"))?;
        let root = self.configuration_root()?;
        let snapshot = if let Some(binding) = store.runtime_binding(id)? {
            if binding.attempt_id != s.attempt_id
                || binding.connection_config_revision != c.config_revision
            {
                return Err(CoreError::new(
                    "INPUT_CHANGED",
                    "Attempt runtime binding changed",
                ));
            }
            root.verify_before_launch(&binding.snapshot, RuntimeRequirements::default())
                .map_err(crate::runtime_config::config_error)?
        } else {
            let snapshot = root
                .materialize(plan.clone(), Ownership::BatonManaged)
                .map_err(crate::runtime_config::config_error)?;
            let binding = crate::RuntimeBinding {
                session_id: s.id.clone(),
                attempt_id: s.attempt_id.clone(),
                connection_config_revision: c.config_revision.clone(),
                plan_digest: snapshot.plan_digest().into(),
                snapshot: snapshot.descriptor(),
            };
            store.bind_runtime(&binding)?;
            snapshot
        };
        if snapshot.plan_digest()
            != plan
                .plan_digest()
                .map_err(crate::runtime_config::config_error)?
        {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Materialized runtime differs from the approved plan",
            ));
        }
        // Recheck after the durable binding and immediately before committing
        // dispatch. This detects drift; it does not claim an OS race-free sandbox.
        let snapshot = root
            .verify_before_launch(&snapshot.descriptor(), RuntimeRequirements::default())
            .map_err(crate::runtime_config::config_error)?;
        let configuration = if c.protocol_route == ProtocolRoute::CodexAppServer {
            Some(crate::runtime_config::codex_snapshot_configuration(
                &snapshot,
            )?)
        } else {
            Some(
                snapshot
                    .acp_configuration()
                    .map_err(crate::runtime_config::config_error)?,
            )
        };
        let arguments: Vec<OsString> = match c.protocol_route {
            ProtocolRoute::CustomAcp => c.arguments.iter().map(OsString::from).collect(),
            ProtocolRoute::CodexAppServer => ["app-server", "--listen", "stdio://"]
                .into_iter()
                .map(OsString::from)
                .collect(),
            ProtocolRoute::QoderNativeAcp => vec![
                "--acp".into(),
                "--config-dir".into(),
                snapshot.provider_configuration_root().into_os_string(),
            ],
            ProtocolRoute::ClaudeAgentAcp => vec![],
            ProtocolRoute::CodexAcpAdapter => {
                return Err(CoreError::new(
                    "CAPABILITY_UNSUPPORTED",
                    "This connection does not authorize an alternative Codex adapter route",
                ))
            }
        };
        let managed_mcp = managed_mcps::ManagedMcpLaunch::new(&plan, &snapshot)?;
        let environment = snapshot.environment();
        let installation = ApprovedInstallation {
            executable: c.executable,
            expected_sha256: BinaryDigest::parse(&c.executable_sha256)
                .map_err(|_| invalid("Invalid connection digest"))?,
            arguments,
            workspace: workspace.root,
            approval_reference: grant.approval_id,
            environment,
        };
        let mut factory_mcp = store.factory_mcp_for_launch(id, &self.runtime)?;
        let owned_stop = if factory_mcp.is_none() {
            owned_stop::launch_binding(store, &s)?
        } else {
            None
        };
        let worker_owned_stop = owned_stop.clone();
        // The durable sent marker precedes worker spawn and any provider code.
        store.mark_dispatch_started(&s.intent_id, &s.id)?;
        if let Some(mcp) = factory_mcp.as_mut() {
            mcp.attach_data(store.data_input.take());
        }
        let (commands, receiver) = mpsc::sync_channel(8);
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let sender = self.sender.clone();
        let id = s.id.clone();
        let prelaunch_ms = u64::try_from(
            self.launch_clocks
                .get(&id)
                .ok_or_else(|| invalid("Missing owned launch clock"))?
                .elapsed()
                .as_millis(),
        )
        .unwrap_or(u64::MAX)
        .saturating_add(store.shared_session_queue(&id)?.unwrap_or(0));
        let duration = Duration::from_millis(
            goal_duration
                .unwrap_or(grant.scope.max_duration_ms)
                .min(grant.scope.max_duration_ms)
                .saturating_sub(prelaunch_ms),
        );
        if duration.is_zero() {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Queued/configuration preparation exhausted the original attempt runtime",
            ));
        }
        let thread = std::thread::Builder::new()
            .name("baton-provider".into())
            .spawn(move || {
                run_worker(
                    id,
                    WorkerLaunch {
                        route: c.protocol_route,
                        installation,
                        configuration,
                        factory_mcp,
                        owned_stop: worker_owned_stop,
                        planning: None,
                        managed_mcp,
                        prelaunch_ms,
                        duration,
                    },
                    receiver,
                    worker_cancel,
                    sender,
                )
            })
            .map_err(|_| {
                CoreError::new(
                    "RESOURCE_LIMIT",
                    "Cannot start owned provider worker; reconcile intent",
                )
            })?;
        self.launch_clocks.remove(&s.id);
        self.workers.insert(
            s.id,
            Worker {
                owned_stop,
                commands,
                cancel,
                thread,
            },
        );
        Ok(())
    }
    pub fn send(&mut self, id: &str, text: &str) -> Result<()> {
        self.workers
            .get(id)
            .ok_or_else(|| {
                CoreError::new(
                    "OUTCOME_UNKNOWN",
                    "No owned worker exists; reconcile before retry",
                )
            })?
            .commands
            .try_send(Work::Prompt(text.into()))
            .map_err(|_| {
                CoreError::new(
                    "RESOURCE_LIMIT",
                    "Worker command queue unavailable; reconcile queued turn",
                )
            })
    }
    // The Goal dispatcher has already committed its private exact turn intent.
    // This method only carries that intent into the existing owned command.
    pub(crate) fn send_goal(&mut self, store: &mut Store, id: &str, text: &str) -> Result<()> {
        let worker = self.workers.get(id).ok_or_else(|| {
            CoreError::new(
                "OUTCOME_UNKNOWN",
                "No owned worker exists; reconcile before retry",
            )
        })?;
        let Some(origin) = worker.owned_stop.as_ref() else {
            return self.send(id, text);
        };
        let stop = owned_stop::committed_ticket(store, origin, text)?;
        worker
            .commands
            .try_send(Work::GoalPrompt {
                text: text.into(),
                stop,
            })
            .map_err(|_| {
                CoreError::new(
                    "RESOURCE_LIMIT",
                    "Worker command queue unavailable; reconcile queued turn",
                )
            })
    }
    /// Only `launch` errors reach this path: no worker was inserted and a
    /// successful thread spawn has no fallible operation before insertion.
    pub(crate) fn record_local_launch_failure(
        &mut self,
        store: &mut Store,
        id: &str,
    ) -> Result<()> {
        if self.workers.contains_key(id) || self.retained_receipts.contains_key(id) {
            return Err(CoreError::new(
                "OUTCOME_UNKNOWN",
                "An owned worker exists; local no-start proof is unavailable",
            ));
        }
        let elapsed_ms = u64::try_from(
            self.launch_clocks
                .remove(id)
                .map(|s| s.elapsed().as_millis())
                .unwrap_or(0),
        )
        .unwrap_or(u64::MAX)
        .saturating_add(store.shared_session_queue(id)?.unwrap_or(0));
        self.retained_receipts.insert(
            id.into(),
            RetainedReceipt::new(WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "local_launch_failed_before_worker_start".into(),
                process_reaped: false,
                never_started: true,
                elapsed_ms,
            }),
        );
        self.flush_retained_receipts(store)
    }
    pub(crate) fn has_owned_io(&self) -> bool {
        !self.workers.is_empty()
            || !self.probes.is_empty()
            || !self.retry_probes.is_empty()
            || !self.retry_probe_receipts.is_empty()
            || !self.retained_receipts.is_empty()
    }
    pub fn has_workers(&self) -> bool {
        !self.workers.is_empty() || !self.retained_receipts.is_empty()
    }
    pub fn owns(&self, id: &str) -> bool {
        self.workers.contains_key(id) || self.retained_receipts.contains_key(id)
    }
    pub fn cancel(&self, id: &str) {
        if let Some(w) = self.workers.get(id) {
            w.cancel.store(true, Ordering::Relaxed);
        }
    }
    fn flush_retained_receipts(&mut self, store: &mut Store) -> Result<()> {
        let ids: Vec<_> = self.retained_receipts.keys().cloned().collect();
        for id in ids {
            Self::persist_receipt(store, &id, self.retained_receipts.get_mut(&id).unwrap())?;
            self.retained_receipts.remove(&id);
        }
        Ok(())
    }
    fn persist_receipt(store: &mut Store, id: &str, retained: &mut RetainedReceipt) -> Result<()> {
        let receipt = &retained.receipt;
        let progress = &mut retained.progress;
        if !progress.terminal {
            if let Some(proof) = &receipt.completed_turn {
                if receipt.reason == "event_backpressure" {
                    proof.persist_failed_backpressure(store, id)?;
                } else {
                    proof.persist(store, id)?;
                }
            }
            progress.terminal = true;
        }
        let mut s = store.get_session(id)?;
        if receipt.process_reaped || receipt.never_started {
            if !progress.task {
                let task = store.get(&s.task_id)?;
                if (receipt.reason == "cancelled" || s.state == "cancel_requested")
                    && s.last_error.as_deref() != Some("initial_task_goal_blocked")
                    && task.state != TaskState::CancelRequested
                    && !crate::goal_store::owns_session(&store.conn, id)?
                    && !store.factory_internal_stop_is_current(id)?
                {
                    store.cancel(&task.id, task.revision)?;
                }
                progress.task = true;
            }
            if !progress.stop {
                let proof = if receipt.never_started
                    && store.intent(&s.intent_id)?.state == IntentState::Prepared
                {
                    StopEvidence::NeverDispatched
                } else if receipt.never_started {
                    StopEvidence::ConfirmedNotStarted {
                        executor_instance: s.id.clone(),
                        receipt_ref: format!("owned-worker-no-start:{id}"),
                    }
                } else {
                    StopEvidence::ConfirmedStopped {
                        executor_instance: s.id.clone(),
                        receipt_ref: format!("owned-worker-stop:{id}"),
                    }
                };
                store.confirm_stop(&s.intent_id, proof)?;
                progress.stop = true;
            }
            if !progress.lease {
                store.release_workspace_lease(&s.workspace_id, &s.id, s.fencing_token)?;
                progress.lease = true;
            }
            s.state = "stopped".into();
        } else {
            s.state = "outcome_unknown".into();
        }
        if !progress.session {
            s.last_error = if receipt.reason == "cancelled" {
                s.last_error.clone()
            } else {
                Some(receipt.reason.clone())
            };
            let tx = store.conn.transaction().map_err(db_error)?;
            tx.execute("UPDATE session_turns SET state='outcome_unknown' WHERE session_id=?1 AND state='pending'",[id]).map_err(db_error)?;
            save_session(
                &tx,
                &mut s,
                "session.stopped",
                json!({"reason":receipt.reason,"process_reaped":receipt.process_reaped,"no_process_started":receipt.never_started,"task_accepted":false}),
                "baton_supervisor",
            )?;
            tx.commit().map_err(db_error)?;
            progress.session = true;
        }
        if !progress.goal {
            store.settle_goal_worker(
                id,
                receipt.elapsed_ms,
                receipt.process_reaped || receipt.never_started,
                receipt.never_started,
            )?;
            progress.goal = true;
        }
        if !progress.shared {
            store.settle_shared_session(
                id,
                receipt.elapsed_ms,
                receipt.process_reaped || receipt.never_started,
                receipt.never_started,
                receipt.capture.as_ref(),
            )?;
            progress.shared = true;
        }
        store.settle_factory_worker(
            id,
            receipt.process_reaped,
            receipt.never_started,
            &receipt.reason,
            receipt.capture.as_ref(),
        )
    }

    pub fn shutdown(&mut self, store: &mut Store) -> Result<()> {
        for worker in self.workers.values() {
            worker.cancel.store(true, Ordering::Relaxed);
        }
        while !self.workers.is_empty()
            || !self.probes.is_empty()
            || !self.retry_probes.is_empty()
            || !self.retry_probe_receipts.is_empty()
            || !self.retained_receipts.is_empty()
        {
            self.tick(store)?;
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
    fn dispatch_initial_task_goal(
        &mut self,
        store: &mut Store,
        session: &ManagedSession,
    ) -> Result<()> {
        let id = &session.id;
        if !self.workers.get(id).is_some_and(|worker| {
            !worker.cancel.load(Ordering::Relaxed) && !worker.thread.is_finished()
        }) {
            return Ok(());
        }
        let Some((_, _, intent)) = task_start_record(&store.conn, &session.task_id)? else {
            return Ok(());
        };
        if intent.receipt.session_id != *id {
            return Ok(());
        }
        let prepared = (|| {
            let text = store.initial_task_goal(session, &intent)?;
            let binding = session.runtime_snapshot.as_ref().ok_or_else(|| {
                CoreError::new("INPUT_CHANGED", "Approved runtime snapshot is missing")
            })?;
            let snapshot = self
                .configuration_root()?
                .verify_before_launch(&binding.snapshot, RuntimeRequirements::default())
                .map_err(crate::runtime_config::config_error)?;
            if snapshot.plan_digest() != binding.plan_digest {
                return Err(CoreError::new(
                    "INPUT_CHANGED",
                    "Approved runtime snapshot changed before the first goal",
                ));
            }
            Ok(text)
        })();
        let text = match prepared {
            Ok(text) => text,
            Err(error) => {
                self.cancel(id);
                return store.record_initial_goal_blocked(id, &error.code);
            }
        };
        let (_, dispatch) = match store.send_session_inner(
            id,
            &text,
            session.revision,
            &initial_task_goal_key(id),
            false,
            false,
        ) {
            Ok(send) => send,
            Err(error) => {
                self.cancel(id);
                if error.side_effect_state == "unknown" {
                    return store.record_turn_queue_failure(id);
                }
                return store.record_initial_goal_blocked(id, &error.code);
            }
        };
        if dispatch && self.send(id, &text).is_err() {
            self.cancel(id);
            store.record_turn_queue_failure(id)?;
        }
        Ok(())
    }

    pub fn tick(&mut self, store: &mut Store) -> Result<()> {
        self.tick_retry_probes(store)?;
        let complete: Vec<String> = self
            .probes
            .iter()
            .filter(|(_, thread)| thread.is_finished())
            .map(|(id, _)| id.clone())
            .collect();
        for id in complete {
            let thread = self.probes.remove(&id).unwrap();
            let result = thread
                .join()
                .unwrap_or_else(|_| Err("version_probe_worker_failed".into()));
            store.finish_probe(&id, result)?;
        }

        for (id, worker) in &self.workers {
            let s = store.get_session(id)?;
            let task = store.get(&s.task_id)?;
            let policy_invalid = crate::policy::checked_lineage(&store.conn, &s.grant_id).is_err()
                || !store.factory_session_policy_current(id)?;
            if policy_invalid && s.state != "cancel_requested" {
                let mut stopped = s.clone();
                stopped.state = "cancel_requested".into();
                stopped.last_error = Some("grant_revoked_or_expired".into());
                let tx = store.conn.transaction().map_err(db_error)?;
                save_session(
                    &tx,
                    &mut stopped,
                    "session.policy_stop_requested",
                    json!({"reason":"grant_revoked_or_expired","stop_confirmed":false}),
                    "baton_policy",
                )?;
                tx.commit().map_err(db_error)?;
            }
            if task.state == TaskState::CancelRequested || policy_invalid {
                worker.cancel.store(true, Ordering::Relaxed);
            }
        }
        for _ in 0..64 {
            match self.events.try_recv() {
                Ok(Outcome::Ready(id, native)) => {
                    let mut s = store.get_session(&id)?;
                    let first_ready = s.state == "starting";
                    if first_ready {
                        s.state = "ready".into();
                    }
                    s.native_session_id = Some(native);
                    let tx = store.conn.transaction().map_err(db_error)?;
                    save_session(
                        &tx,
                        &mut s,
                        "session.ready",
                        json!({"identity_status":"unknown","host_tools":false,"history_capture":{"normalized_updates":true,"raw_protocol":false,"stderr":false,"completeness":"partial"}}),
                        "provider_runtime",
                    )?;
                    tx.commit().map_err(db_error)?;
                    if first_ready {
                        self.dispatch_initial_task_goal(store, &s)?;
                    }
                }
                Ok(Outcome::Update(id, update)) => {
                    let mut s = store.get_session(&id)?;
                    let tx = store.conn.transaction().map_err(db_error)?;
                    save_session(
                        &tx,
                        &mut s,
                        "session.update",
                        json!({"update":update}),
                        "provider_runtime",
                    )?;
                    tx.commit().map_err(db_error)?;
                }
                Ok(Outcome::GoalTurn { id, ticket, state }) => {
                    ticket.persist_terminal(store, &id, &state)?;
                    self.goal_stop_hint = true;
                }
                Ok(Outcome::Turn(id, state)) => {
                    // The bound one-turn lane never uses an uncorrelated log
                    // event as its completion. In particular no late event may
                    // overwrite the retained, exactly identified receipt.
                    if self
                        .workers
                        .get(&id)
                        .is_some_and(|w| w.owned_stop.is_some())
                        || self
                            .retained_receipts
                            .get(&id)
                            .is_some_and(|r| r.receipt.completed_turn.is_some())
                    {
                        store.session_failure(&id, "uncorrelated_goal_turn")?;
                        self.cancel(&id);
                        continue;
                    }
                    let mut s = store.get_session(&id)?;
                    if s.state == "stopped" {
                        continue;
                    }

                    if s.state == "running" {
                        s.state = "ready".into();
                    }
                    s.turn_state = Some(state.clone());
                    let tx = store.conn.transaction().map_err(db_error)?;
                    tx.execute("UPDATE session_turns SET state='ended' WHERE session_id=?1 AND state='pending'",[&id]).map_err(db_error)?;
                    save_session(
                        &tx,
                        &mut s,
                        "session.turn_ended",
                        json!({"turn_state":state,"task_accepted":false}),
                        "provider_runtime",
                    )?;
                    tx.commit().map_err(db_error)?;
                    // Only an owned worker's correlated, committed Goal turn
                    // can request earlier service. The Actor must still run
                    // the complete fresh Goal stop policy before signalling it.
                    if self.workers.contains_key(&id)
                        && matches!(
                            state.as_str(),
                            "completed" | "cancelled" | "interrupted" | "outcome_unknown"
                        )
                        && crate::goal_store::owns_session(&store.conn, &id)?
                    {
                        self.goal_stop_hint = true;
                    }
                }
                Ok(Outcome::Failure(id, reason)) => {
                    store.session_failure(&id, &reason)?;
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        let done: Vec<String> = self
            .workers
            .iter()
            .filter(|(_, w)| w.thread.is_finished())
            .map(|(id, _)| id.clone())
            .collect();
        for id in done {
            let w = self.workers.remove(&id).unwrap();
            match w.thread.join() {
                Ok(receipt) => {
                    self.retained_receipts
                        .insert(id, RetainedReceipt::new(receipt));
                }
                Err(_) => store.session_failure(&id, "worker_panic_requires_reconciliation")?,
            }
        }
        self.flush_retained_receipts(store)
    }
}
impl Supervisor {
    /// No database mutation: after a fatal actor error, stop/join owned IO before
    /// releasing daemon authority; persisted ambiguous outcomes remain fenced.
    pub(crate) fn reap_owned_workers(&mut self) {
        for w in self.workers.values() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        for (_, w) in self.workers.drain() {
            let _ = w.thread.join();
        }
        for (_, probe) in self.probes.drain() {
            let _ = probe.join();
        }
        for (_, probe) in self.retry_probes.drain() {
            let _ = probe.join();
        }
    }
    #[cfg(test)]
    pub(crate) fn install_drop_fixture(&mut self, check: impl FnOnce() + Send + 'static) {
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let (commands, _receiver) = mpsc::sync_channel(1);
        let thread = std::thread::spawn(move || {
            while !worker_cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1));
            }
            check();
            WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "generated_drop_fixture".into(),
                process_reaped: true,
                never_started: true,
                elapsed_ms: 0,
            }
        });
        self.workers.insert(
            "generated-drop-fixture".into(),
            Worker {
                owned_stop: None,
                commands,
                cancel,
                thread,
            },
        );
    }
}
impl Drop for Supervisor {
    fn drop(&mut self) {
        self.reap_owned_workers();
    }
}

pub(crate) struct WorkerLaunch {
    pub(crate) route: ProtocolRoute,
    pub(crate) installation: ApprovedInstallation,
    pub(crate) configuration: Option<Value>,
    pub(crate) factory_mcp: Option<crate::factory::FactoryMcpLaunch>,
    owned_stop: Option<Arc<owned_stop::LaunchBinding>>,
    planning: Option<planning::PlanningCapture>,
    managed_mcp: managed_mcps::ManagedMcpLaunch,
    pub(crate) prelaunch_ms: u64,
    pub(crate) duration: Duration,
}
impl WorkerLaunch {
    pub(crate) fn planning_conversation(
        route: ProtocolRoute,
        installation: ApprovedInstallation,
        configuration: Option<Value>,
        prelaunch_ms: u64,
        duration: Duration,
        capture: planning::PlanningCapture,
        authority: managed_mcps::ManagedMcpLaunch,
    ) -> Self {
        let mut launch = Self::conversation(
            route,
            installation,
            configuration,
            prelaunch_ms,
            duration,
            authority,
        );
        launch.planning = Some(capture);
        launch
    }
    pub(crate) fn conversation(
        route: ProtocolRoute,
        installation: ApprovedInstallation,
        configuration: Option<Value>,
        prelaunch_ms: u64,
        duration: Duration,
        authority: managed_mcps::ManagedMcpLaunch,
    ) -> Self {
        Self {
            route,
            installation,
            configuration,
            factory_mcp: None,
            owned_stop: None,
            planning: None,
            managed_mcp: authority,
            prelaunch_ms,
            duration,
        }
    }
}
impl WorkerReceipt {
    pub(crate) fn conversation_no_start(elapsed_ms: u64) -> Self {
        Self {
            completed_turn: None,
            capture: None,
            elapsed_ms,
            reason: "local_launch_failed_before_worker_start".into(),
            process_reaped: false,
            never_started: true,
        }
    }
    pub(crate) fn conversation_panicked() -> Self {
        Self {
            completed_turn: None,
            capture: None,
            elapsed_ms: 0,
            reason: "worker_panicked".into(),
            process_reaped: false,
            never_started: false,
        }
    }
}
pub(crate) fn run_worker(
    id: String,
    mut launch: WorkerLaunch,
    commands: Receiver<Work>,
    cancel: Arc<AtomicBool>,
    events: SyncSender<Outcome>,
) -> WorkerReceipt {
    let started = Instant::now();
    let prior = launch.prelaunch_ms;
    let planning_capture = launch.planning.clone();
    let planning_cancel = cancel.clone();
    let mut receipt = (|| {
        if launch
            .planning
            .as_ref()
            .is_some_and(|capture| !capture.claim(&id))
        {
            let mut refused = WorkerReceipt::conversation_no_start(prior);
            refused.reason = "planning_launch_binding_changed".into();
            return refused;
        }
        if launch
            .factory_mcp
            .as_ref()
            .is_some_and(|m| m.check_data_boundary().is_err())
        {
            return WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "data_observation_expired_before_worker".into(),
                process_reaped: false,
                never_started: true,
                elapsed_ms: 0,
            };
        }
        let data = launch.factory_mcp.as_mut().and_then(|m| m.take_data());
        let execution_deadline = started + launch.duration;
        let mut capture_plan = launch
            .factory_mcp
            .as_mut()
            .and_then(|m| m.take_capture_plan());
        let mut receipt = run_worker_inner(id, launch, commands, cancel, events, data.as_ref());
        if let (Some(plan), Some(data)) = (capture_plan.as_mut(), data) {
            plan.attach_observation_contexts(data.into_observation_contexts());
        }
        if receipt.process_reaped && !receipt.never_started {
            receipt.capture = capture_plan.and_then(|p| p.capture(execution_deadline).ok());
        }
        receipt
    })();
    receipt.elapsed_ms = u64::try_from(started.elapsed().as_millis())
        .unwrap_or(u64::MAX)
        .saturating_add(prior);
    if let Some(capture) = planning_capture {
        capture.worker_finished(&receipt, planning_cancel.load(Ordering::Relaxed));
    }
    receipt
}
fn run_worker_inner(
    id: String,
    launch: WorkerLaunch,
    commands: Receiver<Work>,
    cancel: Arc<AtomicBool>,
    events: SyncSender<Outcome>,
    data: Option<&crate::data_workspaces::DataInputWitness>,
) -> WorkerReceipt {
    let WorkerLaunch {
        route,
        installation,
        configuration,
        factory_mcp,
        owned_stop,
        planning,
        managed_mcp,
        prelaunch_ms: _,
        duration,
    } = launch;
    let started = Instant::now();
    let notify = |outcome| events.try_send(outcome).is_ok();
    if cancel.load(Ordering::Relaxed) {
        return WorkerReceipt {
            completed_turn: None,
            capture: None,
            reason: "cancelled".into(),
            process_reaped: false,
            never_started: true,
            elapsed_ms: 0,
        };
    }
    let factory_mcp = match factory_mcp.map(|permit| permit.authorize()).transpose() {
        Ok(mcp) => mcp,
        Err(_) => {
            return WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "factory_launch_binding_changed".into(),
                process_reaped: false,
                never_started: true,
                elapsed_ms: 0,
            }
        }
    };
    if cancel.load(Ordering::Relaxed) || started.elapsed() >= duration {
        return WorkerReceipt {
            completed_turn: None,
            capture: None,
            reason: "factory_preflight_cancelled_or_deadline".into(),
            process_reaped: false,
            never_started: true,
            elapsed_ms: 0,
        };
    }
    if data.is_some_and(|d| d.check_worker_boundary().is_err()) {
        return WorkerReceipt {
            completed_turn: None,
            capture: None,
            reason: "data_changed_or_request_deadline_before_spawn".into(),
            process_reaped: false,
            never_started: true,
            elapsed_ms: 0,
        };
    }
    if managed_mcp.verify(&installation).is_err() {
        notify(Outcome::Failure(
            id.clone(),
            "managed_mcp_launch_binding_changed".into(),
        ));
        let mut receipt = WorkerReceipt::conversation_no_start(0);
        receipt.reason = "managed_mcp_launch_binding_changed".into();
        return receipt;
    }
    let remaining = duration.saturating_sub(started.elapsed());
    if cancel.load(Ordering::Relaxed) || remaining.is_zero() {
        let mut receipt = WorkerReceipt::conversation_no_start(0);
        receipt.reason = "managed_preflight_cancelled_or_deadline".into();
        return receipt;
    }
    let mut process = match ManagedProviderProcess::start(
        route,
        installation,
        remaining.min(Duration::from_secs(3)),
    ) {
        Ok(p) => p,
        Err(failure) => {
            notify(Outcome::Failure(
                id.clone(),
                "provider_initialization_failed".into(),
            ));
            return WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "initialization_failed".into(),
                process_reaped: false,
                never_started: failure.side_effect_state
                    == agentbaton_providers::transport::SideEffectState::None,
                elapsed_ms: 0,
            };
        }
    };
    if cancel.load(Ordering::Relaxed) || started.elapsed() >= duration {
        process.terminate();
        return WorkerReceipt {
            completed_turn: None,
            capture: None,
            reason: "launch_cancelled_or_timeout".into(),
            process_reaped: process.diagnostics().process_reaped,
            never_started: false,
            elapsed_ms: 0,
        };
    }
    let _ = process.set_io_timeout(
        duration
            .saturating_sub(started.elapsed())
            .min(Duration::from_secs(3)),
    );
    if let Some(configuration) = configuration {
        let configured = if let Some(mcp) = factory_mcp {
            process.configure_factory_session_configuration(&configuration, &mcp)
        } else {
            process.configure_session_configuration(&configuration)
        };
        if configured.is_err() {
            process.terminate();
            return WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "provider_configuration_unsupported".into(),
                process_reaped: process.diagnostics().process_reaped,
                never_started: false,
                elapsed_ms: 0,
            };
        }
    }
    let native = match process.new_session(&id) {
        Ok(n) => n,
        Err(_) => {
            process.terminate();
            notify(Outcome::Failure(
                id.clone(),
                "provider_session_creation_failed".into(),
            ));
            return WorkerReceipt {
                completed_turn: None,
                capture: None,
                reason: "session_creation_failed".into(),
                process_reaped: process.diagnostics().process_reaped,
                never_started: false,
                elapsed_ms: 0,
            };
        }
    };
    if planning.as_ref().is_some_and(|p| !p.ready(&id, &native))
        || !notify(Outcome::Ready(id.clone(), native.clone()))
    {
        process.terminate();
        return WorkerReceipt {
            completed_turn: None,
            capture: None,
            reason: "event_backpressure".into(),
            process_reaped: process.diagnostics().process_reaped,
            never_started: false,
            elapsed_ms: 0,
        };
    }
    let mut pending = false;
    let mut stop_ticket: Option<owned_stop::TurnTicket> = None;
    let mut completed_turn = None;
    let mut dropped = 0;
    let reason = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = process.cancel(&native);
            break "cancelled";
        }
        if started.elapsed() >= duration {
            break "duration_limit";
        }
        match commands.try_recv() {
            Ok(work) => {
                let (text, ticket) = match work {
                    Work::Prompt(text) => (text, None),
                    Work::GoalPrompt { text, stop } => (text, Some(stop)),
                };
                if ticket
                    .as_ref()
                    .is_some_and(|t| !t.matches(owned_stop.as_ref(), &id, &native))
                    || (owned_stop.is_some() && ticket.is_none())
                {
                    break "goal_turn_binding_changed";
                }

                if pending {
                    break "duplicate_worker_turn";
                }
                if planning
                    .as_ref()
                    .is_some_and(|p| !p.begin(&id, &native, &text, ticket.is_none()))
                {
                    break "planning_turn_binding_changed";
                }
                let remaining = duration.saturating_sub(started.elapsed());
                let _ = process.set_io_timeout(remaining.min(Duration::from_secs(60)));
                if process.begin_prompt(&native, &text).is_err() {
                    break "provider_prompt_failed";
                }
                pending = true;
                stop_ticket = ticket;
            }
            Err(TryRecvError::Disconnected) => break "supervisor_disconnected",
            Err(TryRecvError::Empty) => {}
        }
        let mut turn_completed = None;
        if pending {
            match process.poll_prompt(&native, Duration::from_millis(25)) {
                Ok(Some(state)) => {
                    pending = false;
                    turn_completed = Some(state);
                }
                Ok(None) => {}
                Err(error) => {
                    #[cfg(debug_assertions)]
                    crate::ipc::goal_diagnostics::emit(
                        "provider_prompt_failure",
                        Some(started.elapsed()),
                        [
                            error.kind == agentbaton_providers::transport::FailureKind::Timeout,
                            started.elapsed() >= duration,
                            pending,
                            false,
                            false,
                            false,
                        ],
                        crate::ipc::goal_diagnostics::provider_failure_tag(error.kind),
                        None,
                    );
                    // Preserve the original public reason/state and deadline.
                    let _ = error;
                    break "provider_protocol_or_timeout_failure";
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Capture the correlated original turn before any lossy log forwarding.
        // Backpressure remains a failure; it cannot erase this historical fact.
        if turn_completed == Some(agentbaton_providers::TurnState::Completed) {
            if let Some(ticket) = stop_ticket.take() {
                completed_turn = Some(ticket.completed());
            }
        }
        let updates = process.take_updates();
        let mut planning_updates_valid = true;
        if let Some(capture) = &planning {
            // Account the entire drained sequence even when an earlier update
            // invalidates capture. Actor forwarding is not the capture source.
            for update in &updates {
                planning_updates_valid &= capture.update(update);
            }
        }
        if !planning_updates_valid {
            break "planning_capture_incomplete";
        }
        for update in updates {
            if !notify(Outcome::Update(id.clone(), json!(update))) {
                process.terminate();
                notify(Outcome::Failure(id.clone(), "event_backpressure".into()));
                return WorkerReceipt {
                    completed_turn,
                    capture: None,
                    reason: "event_backpressure".into(),
                    process_reaped: process.diagnostics().process_reaped,
                    never_started: false,
                    elapsed_ms: 0,
                };
            }
        }
        // Raw evidence is intentionally not forwarded or persisted. Normalized updates are retained.
        process.take_evidence();
        let diagnostics = process.diagnostics();
        if diagnostics.update_records_dropped > dropped {
            if let Some(capture) = &planning {
                capture.invalidate();
                break "planning_stream_gap";
            }
            let count = diagnostics.update_records_dropped - dropped;
            dropped = diagnostics.update_records_dropped;
            if !notify(Outcome::Update(
                id.clone(),
                json!({"kind":{"kind":"stream_gap","dropped_records":count}}),
            )) {
                break "event_backpressure";
            }
        }
        if let Some(state) = turn_completed {
            if let Some(capture) = &planning {
                if cancel.load(Ordering::Relaxed) {
                    capture.invalidate();
                    break "cancelled";
                }
                match commands.try_recv() {
                    Ok(_) => {
                        capture.invalidate();
                        break "planning_duplicate_prompt";
                    }
                    Err(TryRecvError::Disconnected) => {
                        capture.invalidate();
                        break "supervisor_disconnected";
                    }
                    Err(TryRecvError::Empty) => {}
                }
                if !capture.terminal(state) {
                    break "planning_terminal_incomplete";
                }
                // Only this planning worker ends automatically; ordinary turns
                // retain their existing multi-turn semantics.
                break "planning_completed";
            }
            if completed_turn.is_some() {
                // Exactly the process this worker already owns. The receipt
                // carries the terminal proof even if the Actor is busy.
                break "cancelled";
            }
            let state = serde_json::to_value(state)
                .ok()
                .and_then(|s| s.as_str().map(str::to_owned))
                .unwrap_or_else(|| "outcome_unknown".into());
            let outcome = if let Some(ticket) = stop_ticket.take() {
                Outcome::GoalTurn {
                    id: id.clone(),
                    ticket,
                    state,
                }
            } else {
                Outcome::Turn(id.clone(), state)
            };
            if !notify(outcome) {
                break "event_backpressure";
            }
        }
    };
    if let Some(capture) = &planning {
        // A failed poll may already have normalized earlier frames. Preserve
        // their measured bytes even though no complete response can be used.
        let remaining = process.take_updates();
        for update in &remaining {
            capture.update(update);
        }
        if !remaining.is_empty() || process.diagnostics().update_records_dropped > 0 {
            capture.invalidate();
        }
    }
    process.terminate();
    if reason != "cancelled" && reason != "planning_completed" {
        notify(Outcome::Failure(id.clone(), reason.into()));
    }
    WorkerReceipt {
        completed_turn,
        capture: None,
        reason: reason.into(),
        process_reaped: process.diagnostics().process_reaped,
        never_started: false,
        elapsed_ms: 0,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalProposal {
    pub id: String,
    pub kind: String,
    pub revision: u64,
    pub snapshot: Value,
    pub created_at: String,
    pub expires_at_ms: i64,
    pub consumed: bool,
}
impl Store {
    pub fn propose_connection(
        &mut self,
        name: &str,
        provider: &str,
        executable: &Path,
        arguments: &[String],
        key: &str,
    ) -> Result<ApprovalProposal> {
        self.propose_connection_with_configuration(name, provider, executable, arguments, None, key)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn propose_connection_with_configuration(
        &mut self,
        name: &str,
        provider: &str,
        executable: &Path,
        arguments: &[String],
        configuration_source: Option<&str>,
        key: &str,
    ) -> Result<ApprovalProposal> {
        let protocol_route = crate::routes::validate_route_arguments(provider, arguments)?;
        key_valid(key)?;
        if let Some(path) = configuration_source {
            let old: Option<String> = self.conn.query_row(
                "SELECT result FROM idempotency WHERE scope='local:approvals.propose:connection' AND key=?1",
                [key], |row| row.get(0)).optional().map_err(db_error)?;
            if let Some(old) = old {
                let proposal: ApprovalProposal = decode(&old)?;
                if proposal.snapshot["intent"]
                    != json!({"name":name,"provider":provider,"executable":executable,"arguments":arguments})
                    || proposal.snapshot["configuration_import"]["source_path"] != path
                {
                    return Err(CoreError::new(
                        "CONFIG_CONFLICT",
                        "Proposal key already used with another configuration selection",
                    ));
                }
                // Replay the exact preview even if the selected source vanished.
                // Finalization distinguishes committed registration from first use.
                return Ok(proposal);
            }
        }
        let (plan, configuration_import) = if let Some(path) = configuration_source {
            let (plan, preview) = crate::runtime_config::selected_configuration(provider, path)?;
            (plan, Some(preview))
        } else {
            (crate::runtime_config::plan_for_provider(provider)?, None)
        };
        let plan_digest = plan
            .plan_digest()
            .map_err(crate::runtime_config::config_error)?;
        if name.trim().is_empty()
            || name.len() > 256
            || arguments.len() > 32
            || arguments.iter().any(|s| s.len() > 4096)
        {
            return Err(invalid("Connection selection must be bounded"));
        }
        let digest = executable_digest(executable)
            .map_err(|_| invalid("Select an existing canonical executable"))?;
        let mut snapshot = json!({"intent":{"name":name,"provider":provider,"executable":executable,"arguments":arguments},"protocol_route":protocol_route,"runtime_plan_digest":plan_digest,"executable_sha256":digest.as_str(),"scope":"version_probe_only","identity_status":"unknown","enforcement":{"filesystem_sandbox":false,"network_sandbox":false,"native_identity_isolation":false},"warning":"Executes selected program with --version only; no session/model invocation approved"});
        if let Some(preview) = configuration_import {
            snapshot["configuration_import"] = preview;
        }
        if let Some(interpreter) = connection_probe_interpreter(provider, executable)? {
            snapshot["version_probe_interpreter"] = json!(interpreter);
        }
        self.persist_proposal("connection", snapshot, key)
    }

    fn connection_plan_for_confirmation(&self, snapshot: &Value, key: &str) -> Result<RuntimePlan> {
        let provider = snapshot["intent"]["provider"]
            .as_str()
            .ok_or_else(|| invalid("Stored Provider is invalid"))?;
        let Some(import) = snapshot.get("configuration_import") else {
            return crate::runtime_config::plan_for_provider(provider);
        };
        if !((provider == "claude_code" && import["format"] == "claude_restrictions_v1")
            || (provider == "codex" && import["format"] == "codex_selected_policy_v1"))
        {
            return Err(invalid("Unsupported stored configuration import"));
        }
        // Registration commits independently before proposal completion. Resolve
        // that durable result on retry even if the external source later changes.
        let old: Option<String> = self.conn.query_row(
            "SELECT result FROM idempotency WHERE scope='local:connections.register' AND key=?1",
            [key], |row| row.get(0)).optional().map_err(db_error)?;
        if let Some(old) = old {
            return crate::runtime_config::approved_plan(&decode::<ProviderConnection>(&old)?);
        }
        let path = import["source_path"]
            .as_str()
            .ok_or_else(|| invalid("Stored configuration source is invalid"))?;
        let (plan, current_preview) =
            crate::runtime_config::selected_configuration(provider, path)?;
        if *import != current_preview {
            return Err(CoreError::new(
                "INPUT_CHANGED",
                "Selected configuration changed; review a new proposal",
            ));
        }
        Ok(plan)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn propose_grant(
        &mut self,
        project_id: &str,
        workspace_id: &str,
        connection_id: &str,
        max_attempts: u32,
        max_concurrency: u32,
        max_duration_ms: u64,
        key: &str,
    ) -> Result<ApprovalProposal> {
        let intent = json!({"project_id":project_id,"workspace_id":workspace_id,"connection_id":connection_id,"max_attempts":max_attempts,"max_concurrency":max_concurrency,"max_duration_ms":max_duration_ms});
        if let Some(old) = self.data_proposal_replay("grant", &intent, key)? {
            return Ok(old);
        }
        let refs = crate::policy::grant_proposal_refs_with_data(
            &self.conn,
            project_id,
            workspace_id,
            connection_id,
            self.data_input.as_ref(),
        )?;
        let snapshot = json!({"intent":{"project_id":project_id,"workspace_id":workspace_id,"connection_id":connection_id,"max_attempts":max_attempts,"max_concurrency":max_concurrency,"max_duration_ms":max_duration_ms},"refs":refs,"scope":"bounded_local_session_execution","enforcement":{"filesystem_sandbox":false,"network_sandbox":false,"native_identity_isolation":false},"warning":"Selected process may use its native capabilities. Baton-mediated tools deny additional roots/recipients; private environment is not an OS sandbox. Native account identity is unknown."});
        self.persist_proposal("grant", snapshot, key)
    }
    pub(crate) fn persist_proposal(
        &mut self,
        kind: &str,
        snapshot: Value,
        key: &str,
    ) -> Result<ApprovalProposal> {
        key_valid(key)?;
        let scope = format!("local:approvals.propose:{kind}");
        let payload = encode(&snapshot)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        managed_creation_recovery::ensure_open(&tx, kind, key)?;
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2",
                params![scope, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((old, result)) = old {
            if old != payload {
                return Err(CoreError::new(
                    "CONFIG_CONFLICT",
                    "Proposal key already used with another snapshot",
                ));
            }
            return decode(&result);
        }
        let proposal = ApprovalProposal {
            id: Uuid::new_v4().to_string(),
            kind: kind.into(),
            revision: 1,
            snapshot,
            created_at: now()?,
            expires_at_ms: ms()?
                .checked_add(300_000)
                .ok_or_else(|| invalid("Clock overflow"))?,
            consumed: false,
        };
        tx.execute(
            "INSERT INTO approval_proposals(id,document) VALUES(?1,?2)",
            params![proposal.id, encode(&proposal)?],
        )
        .map_err(db_error)?;
        tx.execute(
            "INSERT INTO idempotency VALUES(?1,?2,?3,?4)",
            params![scope, key, payload, encode(&proposal)?],
        )
        .map_err(db_error)?;
        event(
            &tx,
            &proposal.id,
            1,
            "approval.proposed",
            approval_event_payload(kind, &proposal.snapshot)?,
            "user_action",
        )?;
        tx.commit().map_err(db_error)?;
        Ok(proposal)
    }
    /// Only the private authenticated CLI or a Rust host following native owner confirmation
    /// calls this method. It is deliberately absent from renderer Tauri commands.
    pub fn finalize_proposal(&mut self, id: &str, revision: u64) -> Result<Value> {
        let sizes:Option<(i64,i64)>=self.conn.query_row("SELECT octet_length(document),COALESCE(octet_length(result),0) FROM approval_proposals WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(db_error)?;
        if sizes.is_some_and(|(document, result)| {
            !(0..=4_194_304).contains(&document) || !(0..=4_194_304).contains(&result)
        }) {
            return Err(CoreError::new(
                "RESOURCE_LIMIT",
                "Stored owner proposal exceeds its raw-byte bound",
            ));
        }
        let old: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT document,result FROM approval_proposals WHERE id=?1 AND octet_length(document)<=4194304 AND (result IS NULL OR octet_length(result)<=4194304)",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        let (document, result) = old
            .ok_or_else(|| CoreError::new("NOT_FOUND", "Owner approval proposal does not exist"))?;
        let mut proposal: ApprovalProposal = decode(&document)?;
        if proposal.kind == crate::project_config::KIND {
            return self.finalize_project_config(proposal, revision, result);
        }
        if proposal.kind == "managed_mcp" {
            return self.finalize_managed_mcp(id, revision);
        }
        if proposal.kind == "managed_skill" {
            return self.finalize_managed_skill(id, revision);
        }
        if proposal.kind == "connection_probe" {
            return self.finalize_connection_probe(id, revision);
        }
        if proposal.kind == "integration" {
            return self.integration_finalization_replay(id,revision)?.ok_or_else(||CoreError::new("AUTH_REQUIRED","Integration native finalization requires its original request-owned observation"));
        }
        if proposal.kind == "factory" {
            let companion: crate::factory::FactoryCompanionBinding =
                serde_json::from_value(proposal.snapshot["bindings"]["companion"].clone())
                    .map_err(|_| {
                        CoreError::new("INPUT_CHANGED", "Factory companion contract is invalid")
                    })?;
            return self.finalize_factory_scope(id, revision, &companion.executable);
        }
        if proposal.kind == "goal_node_acceptance" {
            return self.decide_goal_node(id, revision, true);
        }
        if proposal.kind == "goal_graph_execution" {
            return self.finalize_goal_graph_run(id, revision);
        }
        if proposal.kind == "goal_execution" {
            return self.finalize_goal_run(id, revision);
        }
        if proposal.kind == "data_workspace" {
            return self.finalize_data_workspace_proposal(id, revision);
        }
        if proposal.kind == "goal" {
            return self.finalize_goal_scope_proposal(id, revision);
        }
        if let Some(result) = result {
            if proposal.kind == "connection" {
                let approved: ProviderConnection = decode(&result)?;
                let current = connection_from(&self.conn, &approved.id)?;
                if current.approval_id != approved.approval_id
                    || current.executable_sha256 != approved.executable_sha256
                {
                    return Err(invalid("Stored connection approval no longer matches"));
                }
                return Ok(json!(current));
            }
            return decode(&result);
        }
        if proposal.revision != revision {
            return Err(CoreError::new("STALE_REVISION", "Owner proposal changed"));
        }
        let imported_registration_committed = proposal.kind == "connection"
            && proposal.snapshot.get("configuration_import").is_some()
            && self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM idempotency WHERE scope='local:connections.register' AND key=?1)",
                [format!("proposal:{}", proposal.id)], |row| row.get::<_, bool>(0)).map_err(db_error)?;
        // Expiry blocks a first approval, not reconciliation of a registration
        // already committed under that exact proposal before a lost result.
        if proposal.expires_at_ms <= ms()? && !imported_registration_committed {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "Owner proposal expired; prepare and review a fresh snapshot",
            ));
        }
        let intent = &proposal.snapshot["intent"];
        let text = |field: &str| -> Result<&str> {
            intent[field]
                .as_str()
                .ok_or_else(|| invalid("Stored proposal intent is invalid"))
        };
        let key = format!("proposal:{}", proposal.id);
        let result = match proposal.kind.as_str() {
            "connection" => {
                let arguments: Vec<String> = serde_json::from_value(intent["arguments"].clone())
                    .map_err(|_| invalid("Stored arguments invalid"))?;
                let runtime_plan =
                    self.connection_plan_for_confirmation(&proposal.snapshot, &key)?;
                json!(self.register_connection_exact(
                    text("name")?,
                    text("provider")?,
                    Path::new(text("executable")?),
                    &arguments,
                    &key,
                    Some(ExpectedConnectionSnapshot {
                        executable_sha256: proposal.snapshot["executable_sha256"].as_str().ok_or_else(|| invalid("Stored proposal executable digest is missing"))?,
                        runtime_plan_digest: proposal.snapshot["runtime_plan_digest"].as_str().ok_or_else(|| CoreError::new("INPUT_CHANGED", "Stored proposal predates the current runtime plan; prepare a fresh proposal"))?,
                        runtime_plan,
                        version_probe_interpreter: serde_json::from_value(proposal.snapshot["version_probe_interpreter"].clone())
                            .map_err(|_| invalid("Stored version probe interpreter is invalid"))?,
                    })
                )?)
            }
            "grant" => {
                let max_attempts = u32::try_from(
                    intent["max_attempts"]
                        .as_u64()
                        .ok_or_else(|| invalid("Stored attempt limit invalid"))?,
                )
                .map_err(|_| invalid("Attempt limit overflow"))?;
                let max_concurrency = u32::try_from(
                    intent["max_concurrency"]
                        .as_u64()
                        .ok_or_else(|| invalid("Stored concurrency invalid"))?,
                )
                .map_err(|_| invalid("Concurrency overflow"))?;
                let duration = intent["max_duration_ms"]
                    .as_u64()
                    .ok_or_else(|| invalid("Stored duration invalid"))?;
                json!(self.create_grant_checked(
                    text("project_id")?,
                    text("workspace_id")?,
                    text("connection_id")?,
                    max_attempts,
                    max_concurrency,
                    duration,
                    true,
                    &key,
                    Some(&proposal.snapshot["refs"])
                )?)
            }
            "validation" => self.approve_validation_policy(&proposal)?,
            "data_validation" => self.approve_data_validation_policy(&proposal)?,
            "command_validation" => self.approve_command_validation_policy(&proposal)?,
            _ => return Err(invalid("Unknown owner proposal kind")),
        };
        proposal.consumed = true;
        proposal.revision += 1;
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE approval_proposals SET document=?1,result=?2 WHERE id=?3",
            params![encode(&proposal)?, encode(&result)?, id],
        )
        .map_err(db_error)?;
        event(
            &tx,
            id,
            proposal.revision,
            "approval.confirmed",
            json!({"kind":proposal.kind,"proposal_id":id,"consumed":true}),
            "local_owner_confirmation",
        )?;
        tx.commit().map_err(db_error)?;
        Ok(result)
    }
}

/// Keep approved Skill instructions in authoritative review/configuration records,
/// not in general event history. Unmarked historical proposal payloads are unchanged.
pub(crate) fn approval_event_payload(kind: &str, snapshot: &Value) -> Result<Value> {
    fn contains_managed_skill(value: &Value) -> bool {
        match value {
            Value::Object(fields) => {
                matches!(
                    fields.get("source_ref").and_then(Value::as_str),
                    Some("baton-managed-codex-skill" | "baton-managed-codex-mcp")
                ) || fields.values().any(contains_managed_skill)
            }
            Value::Array(values) => values.iter().any(contains_managed_skill),
            _ => false,
        }
    }
    if matches!(
        kind,
        "managed_skill" | "managed_mcp" | crate::project_config::KIND
    ) || contains_managed_skill(snapshot)
    {
        use sha2::{Digest, Sha256};
        Ok(
            json!({"kind":kind,"snapshot_digest":format!("{:x}",Sha256::digest(encode(snapshot)?.as_bytes()))}),
        )
    } else {
        Ok(json!({"kind":kind,"snapshot":snapshot}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_owned_receipt_survives_a_completely_full_event_channel() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let python = std::process::Command::new("python3")
            .args(["-c", "import sys;print(sys.executable)"])
            .output()
            .unwrap();
        let exe = root.join("fixture");
        let body="import json,sys\nfor line in sys.stdin:\n r=json.loads(line);m=r['method'];print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'protocolVersion':1,'agentCapabilities':{}} if m=='initialize' else {'sessionId':'fixture'}}),flush=True)\n";
        std::fs::write(
            &exe,
            format!(
                "#!{}\n{}",
                String::from_utf8(python.stdout).unwrap().trim(),
                body
            ),
        )
        .unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700)).unwrap();
        let digest = executable_digest(&exe).unwrap();
        let (sender, _receiver) = mpsc::sync_channel(1);
        sender
            .send(Outcome::Failure("full".into(), "queue".into()))
            .unwrap();
        let (_commands, receiver) = mpsc::sync_channel(1);
        let receipt = run_worker(
            "session".into(),
            WorkerLaunch {
                route: ProtocolRoute::CustomAcp,
                installation: ApprovedInstallation {
                    executable: exe,
                    expected_sha256: digest,
                    arguments: vec![],
                    workspace: root,
                    approval_reference: "fixture-only".into(),
                    environment: BTreeMap::new(),
                },
                configuration: None,
                factory_mcp: None,
                owned_stop: None,
                planning: None,
                managed_mcp: managed_mcps::ManagedMcpLaunch::test_empty(),
                prelaunch_ms: 0,
                duration: Duration::from_secs(2),
            },
            receiver,
            Arc::new(AtomicBool::new(false)),
            sender,
        );
        assert_eq!(receipt.reason, "event_backpressure");
        assert!(
            receipt.process_reaped,
            "Authoritative stop proof must survive log-channel exhaustion"
        );
    }
    #[test]
    fn queued_late_ready_turn_and_failure_cannot_resurrect_a_confirmed_stopped_session() {
        let mut store = Store::open(Path::new(":memory:")).unwrap();
        let task = store.create("p", "fixture domain task", "k").unwrap();
        store.conn.execute_batch("INSERT INTO projects VALUES('p','{}','1','1','/fixture');INSERT INTO managed_workspaces VALUES('w','p','{}','ready','k','{}','/fixture-workspace');INSERT INTO connections VALUES('c','{}');INSERT INTO execution_grants VALUES('g','p',NULL,'{}');INSERT INTO workspace_leases VALUES('w','',1,0);").unwrap();
        let session = ManagedSession {
            id: "s".into(),
            task_id: task.id.clone(),
            project_id: "p".into(),
            workspace_id: "w".into(),
            connection_id: "c".into(),
            grant_id: "g".into(),
            state: "stopped".into(),
            revision: 5,
            native_session_id: None,
            created_at: now().unwrap(),
            updated_at: now().unwrap(),
            last_error: None,
            turn_state: None,
            attempt_id: "a".into(),
            intent_id: "i".into(),
            fencing_token: 1,
            runtime_snapshot: None,
        };
        store
            .conn
            .execute(
                "INSERT INTO sessions VALUES('s',?1,'p','w','c','g','g','stopped',?2,'k','{}')",
                params![task.id, encode(&session).unwrap()],
            )
            .unwrap();
        let mut supervisor = Supervisor::new(Path::new("/unused-fixture"));
        assert!(supervisor
            .sender
            .try_send(Outcome::Ready("s".into(), "native".into()))
            .is_ok());
        assert!(supervisor
            .sender
            .try_send(Outcome::Turn("s".into(), "completed".into()))
            .is_ok());
        assert!(supervisor
            .sender
            .try_send(Outcome::Failure("s".into(), "late_failure".into()))
            .is_ok());
        supervisor.tick(&mut store).unwrap();
        assert_eq!(store.get_session("s").unwrap().state, "stopped");
        assert_eq!(store.workspace_lease("w").unwrap().unwrap().holder, "");
        assert_eq!(store.get(&task.id).unwrap().state, TaskState::Draft);
        assert_eq!(
            store
                .conn
                .query_row("SELECT count(*) FROM budgets", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
