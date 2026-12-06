//! Durable authorization and scheduling for connection-scoped automatic checks.
use super::*;
use rusqlite::OptionalExtension;

const SCOPE: &str = "managed_mcp_auto_diagnostic:v1";
const FRESH_MS: i64 = 15 * 60 * 1000;
const RETRY_LIMIT: u8 = 3;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Authorization {
    pub connection_id: String,
    pub config_revision: String,
    pub runtime_plan_digest: String,
    pub server: ManagedMcpSummary,
    pub executable_identity: Value,
    pub proposal_id: String,
    pub enabled: bool,
}

impl Authorization {
    pub fn matches(&self, profile: &ManagedMcpProfile, server: &ManagedMcpSummary) -> bool {
        self.connection_id == profile.connection_id
            && self.config_revision == profile.config_revision
            && self.runtime_plan_digest == profile.runtime_plan_digest
            && mcp_summary_eq(&self.server, server)
    }
}

fn mcp_summary_eq(a: &ManagedMcpSummary, b: &ManagedMcpSummary) -> bool {
    a.name == b.name
        && a.executable == b.executable
        && a.executable_sha256 == b.executable_sha256
        && a.enabled_tools == b.enabled_tools
        && a.approval_mode == b.approval_mode
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticState {
    Pending,
    Checking,
    Available,
    Failed,
    NeedsAuthorization,
    Unsupported,
    Disabled,
    OutcomeUnknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    diagnostic_id: String,
    checked_at_ms: i64,
    state: DiagnosticState,
    outcome: diagnostics::McpDiagnosticOutcome,
    tools: Vec<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Schedule {
    next_due_at_ms: i64,
    attempts: u8,
    retry: bool,
    pending: Option<String>,
    last: Option<Observation>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DiagnosticStatus {
    pub connection_id: String,
    pub config_revision: String,
    pub state: DiagnosticState,
    pub diagnostic_id: Option<String>,
    pub last_checked_at_ms: Option<i64>,
    pub outcome: Option<diagnostics::McpDiagnosticOutcome>,
    pub configured_tools_seen: Vec<String>,
}

fn load(db: &Connection, connection_id: &str) -> Result<Option<(Authorization, Schedule)>> {
    let stored: Option<(String, String)> = db
        .query_row(
            "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2
         AND octet_length(payload)<=32768 AND octet_length(result)<=16384",
            params![SCOPE, connection_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    let Some((payload, result)) = stored else {
        return Ok(None);
    };
    let auth: Authorization = decode(&payload)?;
    if auth.connection_id != connection_id {
        return Err(changed());
    }
    Ok(Some((auth, decode(&result)?)))
}

pub(super) fn authorize(
    db: &Connection,
    profile: &ManagedMcpProfile,
    proposal_id: &str,
    executable_identity: Value,
) -> Result<()> {
    let auth = Authorization {
        connection_id: profile.connection_id.clone(),
        config_revision: profile.config_revision.clone(),
        runtime_plan_digest: profile.runtime_plan_digest.clone(),
        server: profile.managed_mcp.clone().ok_or_else(changed)?,
        executable_identity,
        proposal_id: proposal_id.into(),
        enabled: true,
    };
    db.execute(
        "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,?4)",
        params![
            SCOPE,
            auth.connection_id,
            encode(&auth)?,
            encode(&Schedule::default())?
        ],
    )
    .map_err(db_error)?;
    Ok(())
}

pub(super) fn retire(db: &Connection, connection_id: &str) -> Result<()> {
    if let Some((mut auth, _)) = load(db, connection_id)? {
        auth.enabled = false;
        db.execute(
            "UPDATE idempotency SET payload=?1 WHERE scope=?2 AND key=?3",
            params![encode(&auth)?, SCOPE, connection_id],
        )
        .map_err(db_error)?;
    }
    Ok(())
}

pub(super) fn status(
    db: &Connection,
    profile: &ManagedMcpProfile,
    server: &ManagedMcpSummary,
) -> Result<Option<DiagnosticStatus>> {
    let Some((auth, schedule)) = load(db, &profile.connection_id)? else {
        return Ok(None);
    };
    let last = schedule.last;
    let matched = auth.matches(profile, server);
    let state = if !matched {
        DiagnosticState::NeedsAuthorization
    } else if !auth.enabled {
        DiagnosticState::Disabled
    } else if schedule.pending.is_some() {
        DiagnosticState::OutcomeUnknown
    } else {
        last.as_ref()
            .map_or(DiagnosticState::Pending, |last| last.state)
    };
    let last = last.filter(|_| matched);
    Ok(Some(DiagnosticStatus {
        connection_id: profile.connection_id.clone(),
        config_revision: profile.config_revision.clone(),
        state,
        diagnostic_id: schedule
            .pending
            .or_else(|| last.as_ref().map(|last| last.diagnostic_id.clone())),
        last_checked_at_ms: last.as_ref().map(|last| last.checked_at_ms),
        outcome: last
            .as_ref()
            .filter(|last| last.state == state)
            .map(|last| last.outcome),
        configured_tools_seen: last
            .filter(|_| state == DiagnosticState::Available)
            .map_or_else(Vec::new, |last| last.tools),
    }))
}

pub(super) fn due(db: &Connection, now: i64, started: i64) -> Result<Vec<String>> {
    // Completed healthy checks are refreshed only on a subsequent daemon start.
    // Transient failures may retry in this process, up to the configured cap.
    let mut stmt = db
        .prepare(
            "SELECT i.key FROM idempotency i JOIN connections c ON c.id=i.key
         WHERE i.scope=?1 AND json_extract(c.document,'$.probe_state')='ready'
         AND octet_length(payload)<=32768 AND octet_length(result)<=16384
         AND json_extract(payload,'$.enabled')=1 AND json_extract(result,'$.pending') IS NULL
         AND json_extract(result,'$.next_due_at_ms')<=?2
         AND (json_extract(result,'$.last') IS NULL OR json_extract(result,'$.retry')=1
             OR (json_extract(result,'$.last.outcome') IN
                 ('enumerated','timed_out','startup_failed','process_failed','io_failed','approval_expired')
                 AND json_extract(result,'$.next_due_at_ms')<=?3))
         ORDER BY json_extract(result,'$.next_due_at_ms'), key LIMIT 8",
        )
        .map_err(db_error)?;
    let ids = stmt
        .query_map(params![SCOPE, now, started], |row| row.get(0))
        .map_err(db_error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db_error)?;
    Ok(ids)
}

pub(super) fn get_authorization(db: &Connection, connection_id: &str) -> Result<Authorization> {
    load(db, connection_id)?
        .map(|row| row.0)
        .filter(|auth| auth.enabled)
        .ok_or_else(changed)
}

fn save(db: &Connection, connection_id: &str, schedule: &Schedule) -> Result<()> {
    let changed_rows = db
        .execute(
            "UPDATE idempotency SET result=?1 WHERE scope=?2 AND key=?3",
            params![encode(schedule)?, SCOPE, connection_id],
        )
        .map_err(db_error)?;
    if changed_rows != 1 {
        return Err(changed());
    }
    Ok(())
}

pub(super) fn reserve(db: &Connection, auth: &Authorization, id: &str) -> Result<()> {
    let (current, mut schedule) = load(db, &auth.connection_id)?.ok_or_else(changed)?;
    if !current.enabled || encode(&current)? != encode(auth)? || schedule.pending.is_some() {
        return Err(changed());
    }
    if !schedule.retry {
        schedule.attempts = 0;
    }
    schedule.pending = Some(id.into());
    schedule.attempts = schedule.attempts.saturating_add(1);
    save(db, &auth.connection_id, &schedule)
}

pub(super) fn settle(
    db: &Connection,
    connection_id: &str,
    receipt: &diagnostics::ManagedMcpDiagnosticReceipt,
) -> Result<()> {
    use diagnostics::McpDiagnosticOutcome::*;
    let (auth, mut schedule) = load(db, connection_id)?.ok_or_else(changed)?;
    if schedule.pending.as_deref() != Some(&receipt.diagnostic_id) {
        return Err(changed());
    }
    if receipt.needs_reconciliation() {
        return Ok(());
    }
    let now = ms()?;
    let state = match receipt.outcome {
        Enumerated if receipt.verified() => DiagnosticState::Available,
        InputChanged => DiagnosticState::NeedsAuthorization,
        Cancelled if auth.enabled => DiagnosticState::Pending,
        UnsupportedExecutable | UnsupportedProtocol | ToolsUnsupported => {
            DiagnosticState::Unsupported
        }
        _ => DiagnosticState::Failed,
    };
    // Normal daemon shutdown cancels owned work. Resume after restart once
    // the child has been reaped and its cancellation receipt has committed.
    let resume = receipt.outcome == Cancelled
        && auth.enabled
        && matches!(
            receipt.direct_child,
            diagnostics::McpDiagnosticExit::NotStarted
                | diagnostics::McpDiagnosticExit::Reaped { .. }
        );
    if resume {
        schedule.attempts = schedule.attempts.saturating_sub(1);
    }
    schedule.retry = resume
        || (matches!(
            receipt.outcome,
            TimedOut | StartupFailed | ProcessFailed | IoFailed | ApprovalExpired
        ) && schedule.attempts < RETRY_LIMIT);
    let delay = if resume {
        0
    } else if schedule.retry {
        30_000_i64 << schedule.attempts.saturating_sub(1)
    } else {
        FRESH_MS
    };
    schedule.next_due_at_ms = now.saturating_add(delay);
    schedule.pending = None;
    schedule.last = Some(Observation {
        diagnostic_id: receipt.diagnostic_id.clone(),
        checked_at_ms: now,
        state,
        outcome: receipt.outcome,
        tools: if state == DiagnosticState::Available {
            receipt.configured_tools_seen.clone()
        } else {
            vec![]
        },
    });
    save(db, connection_id, &schedule)
}
