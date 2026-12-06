//! Standalone, owner-confirmed MCP stdio diagnostics. No Provider or session is
//! opened here. Only trusted in-process code may turn a review into authority.
use super::*;
use crate::registry::Project;
use rustix::fs::{self as rfs, fcntl_getfl, fcntl_setfl, Access, AtFlags, Mode, OFlags};
use std::{
    collections::BTreeSet,
    fs::{self, DirBuilder, File},
    io::{self, Read, Seek, Write},
    os::unix::{fs::DirBuilderExt, process::ExitStatusExt},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus, Stdio},
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const JOURNAL_SCOPE: &str = "managed_mcp_diagnostic:v1";
const PENDING: &str = "pending";
const REVIEW_TTL: Duration = Duration::from_secs(60);
const IO_TIMEOUT: Duration = Duration::from_secs(4);
const EXIT_GRACE: Duration = Duration::from_millis(150);
const KILL_GRACE: Duration = Duration::from_millis(350);
const TICK: Duration = Duration::from_millis(5);
const MAX_FRAME: usize = 64 * 1024;
const MAX_STDOUT: usize = 4 * MAX_FRAME;
const MAX_STDERR: usize = 4 * MAX_FRAME;
const MAX_NOTIFICATIONS: usize = 32;
const MAX_PAGES: usize = 4;
const MAX_TOOLS: usize = 128;
const PROTOCOL: &str = "2025-06-18";
const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
const PRIVATE_DIR_FLAGS: OFlags = OFlags::DIRECTORY
    .union(OFlags::RDONLY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpDiagnosticEntryMode {
    Relocatable,
    RequiresOriginalLocation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedMcpDiagnosticRequest {
    pub project_id: String,
    pub project_revision: u64,
    pub connection_id: String,
    pub connection_revision: u64,
    pub server_name: String,
    pub entry_mode: McpDiagnosticEntryMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutomaticDiagnosticBinding {
    connection_id: String,
    connection_revision: u64,
    authorization: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DiagnosticBinding {
    Project(ManagedMcpDiagnosticRequest),
    Automatic(AutomaticDiagnosticBinding),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedMcpDiagnosticReview {
    pub diagnostic_id: String,
    pub request: DiagnosticBinding,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_digest: Option<String>,
    pub connection_name: String,
    pub connection_digest: String,
    pub config_revision: String,
    pub runtime_plan_digest: String,
    pub host_id: String,
    pub transport: String,
    pub server: ManagedMcpSummary,
    pub executable_identity: Value,
    pub arguments: Vec<String>,
    pub actions: [String; 3],
    pub environment: String,
    pub io_timeout_ms: u64,
    pub expires_at_ms: i64,
    pub warning: String,
}

#[derive(Debug)]
pub struct PendingMcpDiagnostic {
    review: ManagedMcpDiagnosticReview,
    review_digest: String,
    expires: Instant,
    #[cfg(test)]
    replace_source_before_spawn: Option<PathBuf>,
    #[cfg(test)]
    defer_wait_for_test: bool,
}

impl PendingMcpDiagnostic {
    pub fn review(&self) -> &ManagedMcpDiagnosticReview {
        &self.review
    }

    pub fn review_digest(&self) -> &str {
        &self.review_digest
    }

    /// Must be called only by the trusted owner-confirmation adapter after
    /// displaying the complete review and receiving affirmative consent.
    /// A renderer-provided digest, configuration approval, or Grant is not consent.
    pub fn confirm_after_owner_dialog(
        self,
        accepted_digest: Option<&str>,
    ) -> Result<OwnerConfirmedMcpDiagnostic> {
        if accepted_digest != Some(self.review_digest()) {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "Active MCP diagnosis requires separate confirmation of this exact review",
            ));
        }
        self.check_expiry()?;
        Ok(OwnerConfirmedMcpDiagnostic(self))
    }

    #[cfg(test)]
    pub(super) fn expire_for_test(&mut self) {
        self.expires = Instant::now();
    }

    #[cfg(test)]
    pub(super) fn replace_source_before_spawn_for_test(&mut self, replacement: PathBuf) {
        self.replace_source_before_spawn = Some(replacement);
    }

    #[cfg(test)]
    pub(super) fn defer_wait_for_exit_for_test(&mut self) {
        self.defer_wait_for_test = true;
    }

    fn check_expiry(&self) -> Result<()> {
        if Instant::now() >= self.expires || ms()? >= self.review.expires_at_ms {
            return Err(CoreError::new(
                "PERMISSION_DENIED",
                "Active MCP diagnostic confirmation expired",
            ));
        }
        Ok(())
    }
}

/// One-use native confirmation. There is no deserialization or public constructor.
#[derive(Debug)]
pub struct OwnerConfirmedMcpDiagnostic(PendingMcpDiagnostic);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpDiagnosticOutcome {
    Enumerated,
    Cancelled,
    TimedOut,
    ApprovalExpired,
    InputChanged,
    StartupFailed,
    UnsupportedExecutable,
    ProtocolFailed,
    UnsupportedProtocol,
    ToolsUnsupported,
    ResourceLimit,
    ProcessFailed,
    IoFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum McpDiagnosticExit {
    NotStarted,
    Reaped {
        exit_code: Option<i32>,
        signal: Option<i32>,
        kill_requested: bool,
    },
    Unknown {
        kill_requested: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpDiagnosticEntryCleanup {
    NotAllocated,
    Removed,
    WaitingForChild,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedMcpDiagnosticReceipt {
    pub diagnostic_id: String,
    pub review_digest: String,
    pub evidence_source: String,
    pub outcome: McpDiagnosticOutcome,
    pub direct_child: McpDiagnosticExit,
    pub protocol_version: Option<String>,
    pub runtime_snapshot_digest: Option<String>,
    pub launched_entry: Option<McpDiagnosticLaunchEvidence>,
    pub entry_directory: Option<String>,
    pub entry_cleanup: McpDiagnosticEntryCleanup,
    pub configured_tools_seen: Vec<String>,
    pub other_tool_count: Option<usize>,
    pub stderr_bytes_observed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpDiagnosticLaunchEvidence {
    pub sha256: String,
    pub device: u64,
    pub inode: u64,
}

impl ManagedMcpDiagnosticReceipt {
    /// In-process evidence of a completed list with a reaped direct child.
    /// Use a committed record or a separate journal check for durable evidence.
    pub fn verified(&self) -> bool {
        self.outcome == McpDiagnosticOutcome::Enumerated
            && self.launched_entry.is_some()
            && matches!(self.direct_child, McpDiagnosticExit::Reaped { .. })
            && self.entry_cleanup == McpDiagnosticEntryCleanup::Removed
    }

    pub fn needs_reconciliation(&self) -> bool {
        matches!(self.direct_child, McpDiagnosticExit::Unknown { .. })
            || matches!(
                self.entry_cleanup,
                McpDiagnosticEntryCleanup::WaitingForChild | McpDiagnosticEntryCleanup::Unknown
            )
    }
}

/// Keeps ownership if the diagnostic gets no proof of direct-child exit.
/// The caller retains this in-process handle until a receipt commits and the
/// child is reaped. Never reconstruct a kill target from journal text or a PID.
#[must_use]
#[derive(Debug)]
pub struct ManagedMcpDiagnosticAttempt {
    receipt: ManagedMcpDiagnosticReceipt,
    child: Option<Child>,
    entry: Option<OwnedDiagnosticEntry>,
    recorded: bool,
}

impl ManagedMcpDiagnosticAttempt {
    pub fn receipt(&self) -> &ManagedMcpDiagnosticReceipt {
        &self.receipt
    }

    pub fn has_unreaped_child(&self) -> bool {
        self.child.is_some()
    }

    pub fn journal_recorded(&self) -> bool {
        self.recorded
    }

    /// Poll only the exact retained child and retry a failed receipt commit.
    pub fn reconcile(&mut self, store: &mut Store) -> Result<()> {
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                let McpDiagnosticExit::Unknown { kill_requested } = self.receipt.direct_child
                else {
                    unreachable!("only an unknown exit can own a live child handle");
                };
                self.receipt.direct_child = reaped(status, kill_requested);
                qualify_exit(&mut self.receipt);
                self.child = None;
                self.recorded = false;
            }
        }
        self.persist_observation(store)
    }

    fn persist_observation(&mut self, store: &mut Store) -> Result<()> {
        if let Some(entry) = &mut self.entry {
            self.receipt
                .entry_directory
                .get_or_insert_with(|| entry.name.clone());
            let prior = self.receipt.entry_cleanup;
            self.receipt.entry_cleanup = if self.child.is_some() {
                McpDiagnosticEntryCleanup::WaitingForChild
            } else if entry.remove() {
                self.entry = None;
                McpDiagnosticEntryCleanup::Removed
            } else {
                McpDiagnosticEntryCleanup::Unknown
            };
            self.recorded &= prior == self.receipt.entry_cleanup;
        }
        if !self.recorded {
            record_receipt(store, &self.receipt)?;
            self.recorded = true;
        }
        Ok(())
    }
}

impl Drop for ManagedMcpDiagnosticAttempt {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            // Only the retained Child may be signaled. Leave the copy in
            // place unless stop is observed, and leave the durable marker
            // pending because Drop publishes no evidence.
            let _ = child.kill();
            if !matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
        }
        if let Some(entry) = &mut self.entry {
            entry.remove();
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedMcpDiagnosticRecord {
    pub review: ManagedMcpDiagnosticReview,
    pub review_digest: String,
    /// None after a committed launch intent with no durable result. Never
    /// interpret this state as a failed spawn or automatically repeat it.
    pub receipt: Option<ManagedMcpDiagnosticReceipt>,
}

impl Store {
    /// Explicit read-only preview. Merely listing or scanning capabilities does
    /// not call this API or run the approved executable.
    pub fn preview_managed_mcp_diagnostic(
        &self,
        request: &ManagedMcpDiagnosticRequest,
    ) -> Result<PendingMcpDiagnostic> {
        let expires = Instant::now() + REVIEW_TTL;
        let expires_at_ms = ms()? + REVIEW_TTL.as_millis() as i64;
        let review = review(
            &self.conn,
            request,
            &Uuid::new_v4().to_string(),
            expires_at_ms,
        )?;
        let review_digest = digest(&review)?;
        Ok(PendingMcpDiagnostic {
            review,
            review_digest,
            expires,
            #[cfg(test)]
            replace_source_before_spawn: None,
            #[cfg(test)]
            defer_wait_for_test: false,
        })
    }

    /// Runs bounded stdio I/O on the owning thread. An IPC adapter must schedule
    /// this outside its request loop and supply a trusted private runtime root.
    pub fn run_managed_mcp_diagnostic(
        &mut self,
        approval: OwnerConfirmedMcpDiagnostic,
        private_runtime: &Path,
        cancel: &AtomicBool,
    ) -> Result<ManagedMcpDiagnosticAttempt> {
        let pending = approval.0;
        pending.check_expiry()?;
        let cancelled_before_admission = cancel.load(Ordering::Acquire);
        if !cancelled_before_admission {
            private_directory(private_runtime)?;
        }
        admit(self, &pending, || recheck_source(&pending.review))?;
        let mut attempt = run_admitted(
            &pending,
            private_runtime,
            cancel,
            cancelled_before_admission,
            None,
            || recheck(&self.conn, &pending),
        );
        let _ = attempt.persist_observation(self);
        Ok(attempt)
    }

    /// An open intent covers live I/O, a pending receipt, or an unknown
    /// direct-child outcome. Update admission must consider this alongside
    /// the actor's live ownership state.
    pub fn has_unresolved_managed_mcp_diagnostic(&self) -> Result<bool> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM idempotency WHERE scope=?1 AND key=?2)",
                params![JOURNAL_SCOPE, PENDING],
                |row| row.get(0),
            )
            .map_err(db_error)
    }

    pub fn get_managed_mcp_diagnostic(
        &self,
        diagnostic_id: &str,
    ) -> Result<ManagedMcpDiagnosticRecord> {
        if !Uuid::parse_str(diagnostic_id).is_ok_and(|id| id.to_string() == diagnostic_id) {
            return Err(invalid("Expected an exact diagnostic identifier"));
        }
        diagnostic_record(&self.conn, diagnostic_id).map(|(record, _)| record)
    }
}

/// One actor-owned worker for the single durable diagnostic slot. The worker
/// never owns a Store or writes a receipt. The actor answers its binding
/// checks from current records and retains the original returned child handle.
#[derive(Default)]
pub struct ManagedMcpDiagnosticWorker {
    running: Option<RunningDiagnostic>,
    observation: Option<(ManagedMcpDiagnosticReview, ManagedMcpDiagnosticAttempt)>,
    automatic_started_at: Option<i64>,
    next_automatic_scan: Option<Instant>,
}

struct RunningDiagnostic {
    review: ManagedMcpDiagnosticReview,
    cancel: Arc<AtomicBool>,
    launch_gate: Arc<Mutex<()>>,
    checks: Receiver<SyncSender<Result<()>>>,
    thread: JoinHandle<ManagedMcpDiagnosticAttempt>,
}

impl ManagedMcpDiagnosticWorker {
    pub fn has_work(&self) -> bool {
        self.running.is_some() || self.observation.is_some()
    }

    pub fn start(
        &mut self,
        store: &mut Store,
        approval: OwnerConfirmedMcpDiagnostic,
        private_runtime: &Path,
    ) -> Result<String> {
        self.start_pending(store, approval.0, private_runtime)
    }

    fn start_pending(
        &mut self,
        store: &mut Store,
        pending: PendingMcpDiagnostic,
        private_runtime: &Path,
    ) -> Result<String> {
        if self.has_work() {
            return Err(reconciliation_required());
        }
        pending.check_expiry()?;
        let runtime_identity = private_directory(private_runtime)?;
        let runtime = private_runtime.to_path_buf();
        let review = pending.review.clone();
        let id = review.diagnostic_id.clone();
        let review_digest = pending.review_digest.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let launch_gate = Arc::new(Mutex::new(()));
        let worker_gate = launch_gate.clone();
        let automatic = matches!(&review.request, DiagnosticBinding::Automatic(_));
        let (sender, checks) = mpsc::sync_channel(1);
        // Recheck the file on the worker. The actor rechecks all review-bound
        // database records here and again before launch and completion.
        admit(store, &pending, || Ok(()))?;
        let thread = thread::Builder::new()
            .name("baton-mcp-diagnostic".into())
            .spawn(move || {
                if private_directory(&runtime).ok() != Some(runtime_identity) {
                    let mut attempt = empty_attempt(
                        pending.review.diagnostic_id.clone(),
                        pending.review_digest.clone(),
                    );
                    attempt.receipt.outcome = McpDiagnosticOutcome::InputChanged;
                    return attempt;
                }
                run_admitted(
                    &pending, &runtime, &worker_cancel, false, automatic.then_some(&*worker_gate),
                    || {
                        recheck_source(&pending.review)?;
                        request_binding_check(&sender, &worker_cancel)
                    },
                )
            });
        match thread {
            Ok(thread) => {
                self.running = Some(RunningDiagnostic {
                    review,
                    cancel,
                    launch_gate,
                    checks,
                    thread,
                })
            }
            Err(_) => {
                // No worker was started. Persist that observation against the
                // admitted durable intent or retry it on the next actor tick.
                let mut attempt = empty_attempt(id.clone(), review_digest);
                attempt.receipt.outcome = McpDiagnosticOutcome::StartupFailed;
                self.observation = Some((review, attempt));
            }
        }
        Ok(id)
    }

    pub(crate) fn finalize_managed_mcp(
        &self,
        store: &mut Store,
        proposal_id: &str,
        revision: u64,
    ) -> Result<Value> {
        if let Some(running) = &self.running {
            if let DiagnosticBinding::Automatic(binding) = &running.review.request {
                let _gate = running.launch_gate.lock().map_err(|_| reconciliation_required())?;
                let result = store.finalize_proposal(proposal_id, revision)?;
                if automatic::get_authorization(&store.conn, &binding.connection_id).is_err() {
                    running.cancel.store(true, Ordering::Release);
                }
                return Ok(result);
            }
        }
        store.finalize_proposal(proposal_id, revision)
    }

    pub(crate) fn mark_active(&self, catalog: &mut ManagedMcpCatalog) {
        let active = self.running.as_ref().map(|job| job.review.diagnostic_id.as_str())
            .or_else(|| self.observation.as_ref()
                .filter(|(_, attempt)| !attempt.receipt().needs_reconciliation())
                .map(|(review, _)| review.diagnostic_id.as_str()));
        if let Some(id) = active {
            for status in &mut catalog.diagnostics {
                if status.state == automatic::DiagnosticState::OutcomeUnknown
                    && status.diagnostic_id.as_deref() == Some(id)
                {
                    status.state = automatic::DiagnosticState::Checking;
                }
            }
        }
    }

    pub(crate) fn tick_automatic(&mut self, store: &mut Store, private_runtime: &Path) -> Result<()> {
        let now = ms()?;
        let started = *self.automatic_started_at.get_or_insert(now);
        let clock = Instant::now();
        if self.has_work() || self.next_automatic_scan.is_some_and(|scan| scan > clock) {
            return Ok(());
        }
        self.next_automatic_scan = Some(clock + Duration::from_secs(1));
        if store.has_unresolved_managed_mcp_diagnostic()? {
            return Ok(());
        }
        for id in automatic::due(&store.conn, now, started)? {
            let auth = automatic::get_authorization(&store.conn, &id)?;
            let connection = read_connection(&store.conn, &id)?;
            let profile = profile(&connection)?;
            if !profile.managed_mcp.as_ref().is_some_and(|server| auth.matches(&profile, server)) {
                automatic::retire(&store.conn, &id)?;
                continue;
            }
            if connection.probe_state != "ready" {
                continue;
            }
            self.start_pending(store, automatic_pending(auth, &connection, now)?, private_runtime)?;
            break;
        }
        Ok(())
    }

    pub fn tick(&mut self, store: &mut Store) -> Result<()> {
        if let Some(running) = &self.running {
            if let DiagnosticBinding::Automatic(binding) = &running.review.request {
                if automatic::get_authorization(&store.conn, &binding.connection_id).is_err() {
                    running.cancel.store(true, Ordering::Release);
                }
            }
            if let Ok(reply) = running.checks.try_recv() {
                let _ = reply.try_send(recheck_binding(&store.conn, &running.review));
            }
            if running.thread.is_finished() {
                self.join()?;
            }
        }
        if let Some((review, attempt)) = &mut self.observation {
            if attempt.receipt.outcome == McpDiagnosticOutcome::Enumerated
                && recheck_binding(&store.conn, review).is_err()
            {
                attempt.receipt.outcome = McpDiagnosticOutcome::InputChanged;
                attempt.recorded = false;
            }
            attempt.reconcile(store)?;
            if attempt.journal_recorded() && !attempt.receipt().needs_reconciliation() {
                self.observation = None;
            }
        }
        Ok(())
    }

    pub fn request_cancel_exact(&self, diagnostic_id: &str) -> Result<()> {
        let running = self
            .running
            .as_ref()
            .filter(|running| running.review.diagnostic_id == diagnostic_id)
            .ok_or_else(|| {
                CoreError::new("NOT_FOUND", "No running diagnostic with this identifier")
            })?;
        running.cancel.store(true, Ordering::Release);
        Ok(())
    }

    fn request_cancel(&self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Release);
        }
    }

    pub fn shutdown(&mut self, store: &mut Store) -> Result<()> {
        self.request_cancel();
        self.join()?;
        self.tick(store)?;
        if self.has_work() {
            return Err(reconciliation_required());
        }
        Ok(())
    }

    pub(crate) fn reap_owned_worker(&mut self) {
        self.request_cancel();
        let _ = self.join();
    }

    fn join(&mut self) -> Result<()> {
        if let Some(running) = self.running.take() {
            // Only the exact owned worker supplies an observation. A panic
            // leaves the committed intent unresolved.
            let result = running
                .thread
                .join()
                .map_err(|_| reconciliation_required())?;
            self.observation = Some((running.review, result));
        }
        Ok(())
    }
}

impl Drop for ManagedMcpDiagnosticWorker {
    fn drop(&mut self) {
        self.reap_owned_worker();
    }
}

fn request_binding_check(
    sender: &SyncSender<SyncSender<Result<()>>>,
    cancel: &AtomicBool,
) -> Result<()> {
    let (reply, result) = mpsc::sync_channel(1);
    sender.try_send(reply).map_err(|_| changed())?;
    let deadline = Instant::now() + IO_TIMEOUT;
    while !cancel.load(Ordering::Acquire) && Instant::now() < deadline {
        match result.recv_timeout(TICK) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Err(CoreError::new("DIAGNOSTIC_BINDING_NOT_READY", "The daemon could not verify the diagnostic binding in time"))
}

fn reconciliation_required() -> CoreError {
    CoreError::new(
        "DIAGNOSTIC_RECONCILIATION_REQUIRED",
        "A prior diagnostic intent must be reconciled before starting another",
    )
}

fn binding_records(
    db: &Connection,
    request: &ManagedMcpDiagnosticRequest,
) -> Result<(Project, ProviderConnection)> {
    key_valid(&request.project_id)?;
    let raw: Option<String> = db
        .query_row(
            "SELECT document FROM projects WHERE id=?1 AND octet_length(document)<=1048576",
            [&request.project_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    let project: Project = decode(&raw.ok_or_else(changed)?)?;
    if project.id != request.project_id
        || project.revision != request.project_revision
        || project.archived
    {
        return Err(changed());
    }
    let connection = read_connection(db, &request.connection_id)?;
    if connection.revision != request.connection_revision || connection.probe_state != "ready" {
        return Err(changed());
    }
    Ok((project, connection))
}

fn review(
    db: &Connection,
    request: &ManagedMcpDiagnosticRequest,
    id: &str,
    expires_at_ms: i64,
) -> Result<ManagedMcpDiagnosticReview> {
    let (project, connection) = binding_records(db, request)?;
    if connection.host_id != "local" {
        return Err(CoreError::new(
            "CAPABILITY_UNSUPPORTED",
            "Active MCP diagnostics currently support only the managed local stdio transport",
        ));
    }
    let profile = profile(&connection)?;
    let server = profile.managed_mcp.ok_or_else(|| {
        CoreError::new(
            "CAPABILITY_UNSUPPORTED",
            "No supported managed stdio MCP server at this connection revision",
        )
    })?;
    if server.name != request.server_name {
        return Err(changed());
    }
    if request.entry_mode != McpDiagnosticEntryMode::Relocatable
        || Path::new(&server.executable)
            .ancestors()
            .any(|part| part.extension().is_some_and(|ext| ext == "app"))
    {
        return Err(CoreError::new(
            "CAPABILITY_UNSUPPORTED",
            "Active MCP diagnosis requires a standalone program that can run from a private copy",
        ));
    }
    let source = source_binding(&server.executable)?;
    if source["executable_sha256"] != server.executable_sha256 {
        return Err(changed());
    }
    Ok(ManagedMcpDiagnosticReview {
        diagnostic_id: id.into(),
        request: DiagnosticBinding::Project(request.clone()),
        project_digest: Some(digest(&project)?),
        project_name: Some(project.name),
        connection_digest: digest(&connection)?,
        connection_name: connection.name,
        config_revision: profile.config_revision,
        runtime_plan_digest: profile.runtime_plan_digest,
        host_id: connection.host_id,
        transport: "stdio".into(),
        server,
        executable_identity: source["identity"].clone(),
        // The existing managed Codex MCP plan accepts precisely empty argv.
        arguments: vec![],
        actions: ["initialize", "notifications/initialized", "tools/list"].map(str::to_owned),
        environment: "fresh_baton_managed_state_without_credentials".into(),
        io_timeout_ms: IO_TIMEOUT.as_millis() as u64,
        expires_at_ms,
        warning: "This runs a verified private copy of the approved entry file under your operating system account. Confirm only a standalone program that can run at a new path. Its original sibling files are not copied. Native code can still access files, network, or start descendants using your account permissions. Entry-file verification does not cover interpreters, dependencies or other processes.".into(),
    })
}

fn automatic_pending(
    auth: automatic::Authorization,
    connection: &ProviderConnection,
    now: i64,
) -> Result<PendingMcpDiagnostic> {
    let review = ManagedMcpDiagnosticReview {
        diagnostic_id: Uuid::new_v4().to_string(),
        request: DiagnosticBinding::Automatic(AutomaticDiagnosticBinding {
            connection_id: auth.connection_id,
            connection_revision: connection.revision,
            authorization: auth.proposal_id,
        }),
        project_digest: None,
        project_name: None,
        connection_digest: digest(connection)?,
        connection_name: connection.name.clone(),
        config_revision: auth.config_revision,
        runtime_plan_digest: auth.runtime_plan_digest,
        host_id: connection.host_id.clone(),
        transport: "stdio".into(),
        server: auth.server,
        executable_identity: auth.executable_identity,
        arguments: vec![],
        actions: ["initialize", "notifications/initialized", "tools/list"].map(str::to_owned),
        environment: "fresh_baton_managed_state_without_credentials".into(),
        io_timeout_ms: IO_TIMEOUT.as_millis() as u64,
        expires_at_ms: now + REVIEW_TTL.as_millis() as i64,
        warning: "Automatic tool enumeration authorized for this managed connection".into(),
    };
    Ok(PendingMcpDiagnostic {
        review_digest: digest(&review)?,
        review,
        expires: Instant::now() + REVIEW_TTL,
        #[cfg(test)]
        replace_source_before_spawn: None,
        #[cfg(test)]
        defer_wait_for_test: false,
    })
}

fn recheck_binding(db: &Connection, review: &ManagedMcpDiagnosticReview) -> Result<()> {
    match &review.request {
        DiagnosticBinding::Project(request) => {
            let (project, connection) = binding_records(db, request)?;
            if Some(digest(&project)?) != review.project_digest
                || digest(&connection)? != review.connection_digest
            {
                return Err(changed());
            }
        }
        DiagnosticBinding::Automatic(binding) => {
            let auth = automatic::get_authorization(db, &binding.connection_id)?;
            let connection = read_connection(db, &binding.connection_id)?;
            let profile = profile(&connection)?;
            if binding.authorization != auth.proposal_id
                || connection.revision != binding.connection_revision
                || connection.probe_state != "ready"
                || connection.host_id != "local"
                || !auth.matches(&profile, &review.server)
                || auth.executable_identity != review.executable_identity
                || digest(&connection)? != review.connection_digest
            {
                return Err(changed());
            }
        }
    }
    Ok(())
}

fn recheck_source(review: &ManagedMcpDiagnosticReview) -> Result<()> {
    let source = source_binding(&review.server.executable)?;
    if source["executable_sha256"] != review.server.executable_sha256
        || source["identity"] != review.executable_identity
    {
        return Err(changed());
    }
    Ok(())
}

fn recheck(db: &Connection, pending: &PendingMcpDiagnostic) -> Result<()> {
    recheck_binding(db, &pending.review)?;
    recheck_source(&pending.review)
}

fn admit(
    store: &mut Store,
    pending: &PendingMcpDiagnostic,
    check_source: impl FnOnce() -> Result<()>,
) -> Result<()> {
    pending.check_expiry()?;
    let tx = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    recheck_binding(&tx, &pending.review)?;
    check_source()?;
    pending.check_expiry()?;
    journal_intent(&tx, pending)?;
    tx.commit().map_err(db_error)
}

fn empty_attempt(id: String, review_digest: String) -> ManagedMcpDiagnosticAttempt {
    ManagedMcpDiagnosticAttempt {
        receipt: ManagedMcpDiagnosticReceipt {
            diagnostic_id: id,
            review_digest: review_digest,
            evidence_source: "standalone_local_mcp_diagnostic".into(),
            outcome: McpDiagnosticOutcome::Cancelled,
            direct_child: McpDiagnosticExit::NotStarted,
            protocol_version: None,
            runtime_snapshot_digest: None,
            launched_entry: None,
            entry_directory: None,
            entry_cleanup: McpDiagnosticEntryCleanup::NotAllocated,
            configured_tools_seen: vec![],
            other_tool_count: None,
            stderr_bytes_observed: 0,
        },
        child: None,
        entry: None,
        recorded: false,
    }
}

fn run_admitted(
    pending: &PendingMcpDiagnostic,
    private_runtime: &Path,
    cancel: &AtomicBool,
    cancelled_before_admission: bool,
    launch_gate: Option<&Mutex<()>>,
    check: impl FnMut() -> Result<()>,
) -> ManagedMcpDiagnosticAttempt {
    let mut attempt = empty_attempt(
        pending.review.diagnostic_id.clone(),
        pending.review_digest.clone(),
    );
    if !cancelled_before_admission && !cancel.load(Ordering::Acquire) {
        match private_paths(private_runtime, &pending.review.diagnostic_id) {
            Ok(paths) => launch(pending, paths, cancel, &mut attempt, launch_gate, check),
            Err(_) => attempt.receipt.outcome = McpDiagnosticOutcome::StartupFailed,
        }
    }
    attempt
}

fn journal_intent(tx: &Transaction<'_>, pending: &PendingMcpDiagnostic) -> Result<()> {
    let id = &pending.review.diagnostic_id;
    let previous: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM idempotency WHERE scope=?1 AND key IN (?2,?3))",
            params![JOURNAL_SCOPE, PENDING, id],
            |row| row.get(0),
        )
        .map_err(db_error)?;
    if previous {
        return Err(reconciliation_required());
    }
    let source = match &pending.review.request {
        DiagnosticBinding::Project(_) => "local_owner_confirmation",
        DiagnosticBinding::Automatic(binding) => {
            let auth = automatic::get_authorization(tx, &binding.connection_id)?;
            automatic::reserve(tx, &auth, id)?;
            "managed_mcp_configuration_approval"
        }
    };
    tx.execute(
        "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,'null'),(?1,?4,?2,'null')",
        params![JOURNAL_SCOPE, id, encode(&pending.review)?, PENDING],
    )
    .map_err(db_error)?;
    event(
        tx,
        id,
        1,
        "mcp_diagnostic.launch_intent",
        json!({"review":pending.review,"review_digest":pending.review_digest}),
        source,
    )
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredDiagnosticObservation {
    revision: u64,
    receipt: ManagedMcpDiagnosticReceipt,
}

fn diagnostic_record(
    db: &Connection,
    id: &str,
) -> Result<(ManagedMcpDiagnosticRecord, Option<u64>)> {
    let record: Option<(String, String)> = db
        .query_row(
            "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2
             AND octet_length(payload)<=32768 AND octet_length(result)<=16384",
            params![JOURNAL_SCOPE, id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_error)?;
    let (payload, result) =
        record.ok_or_else(|| CoreError::new("NOT_FOUND", "Diagnostic record not found"))?;
    let review: ManagedMcpDiagnosticReview = decode(&payload)?;
    let review_digest = digest(&review)?;
    let stored: Option<StoredDiagnosticObservation> = decode(&result)?;
    let (receipt, revision) = stored.map_or((None, None), |observation| {
        (Some(observation.receipt), Some(observation.revision))
    });
    if review.diagnostic_id != id
        || receipt
            .as_ref()
            .is_some_and(|v| v.diagnostic_id != id || v.review_digest != review_digest)
    {
        return Err(changed());
    }
    Ok((
        ManagedMcpDiagnosticRecord {
            review,
            review_digest,
            receipt,
        },
        revision,
    ))
}

fn record_receipt(store: &mut Store, receipt: &ManagedMcpDiagnosticReceipt) -> Result<()> {
    let tx = store
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(db_error)?;
    let id = &receipt.diagnostic_id;
    let (before, last_revision) = diagnostic_record(&tx, id)?;
    let revision = if let Some(previous) = before.receipt {
        if encode(&previous)? == encode(receipt)? {
            return Ok(());
        }
        if !previous.needs_reconciliation() {
            return Err(changed());
        }
        last_revision
            .filter(|&v| v >= 2)
            .and_then(|v| v.checked_add(1))
            .ok_or_else(changed)?
    } else {
        2
    };
    let encoded = encode(&StoredDiagnosticObservation {
        revision,
        receipt: receipt.clone(),
    })?;
    let marker: Option<String> = tx
        .query_row(
            "SELECT payload FROM idempotency WHERE scope=?1 AND key=?2",
            params![JOURNAL_SCOPE, PENDING],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_error)?;
    if marker.as_ref() != Some(id) || before.review_digest != receipt.review_digest {
        return Err(changed());
    }
    tx.execute(
        "UPDATE idempotency SET result=?1 WHERE scope=?2 AND key=?3",
        params![encoded, JOURNAL_SCOPE, id],
    )
    .map_err(db_error)?;
    if let DiagnosticBinding::Automatic(binding) = before.review.request {
        automatic::settle(&tx, &binding.connection_id, receipt)?;
    }
    if !receipt.needs_reconciliation() {
        tx.execute(
            "DELETE FROM idempotency WHERE scope=?1 AND key=?2 AND payload=?3",
            params![JOURNAL_SCOPE, PENDING, id],
        )
        .map_err(db_error)?;
    }
    event(
        &tx,
        id,
        revision,
        "mcp_diagnostic.observed",
        json!(receipt),
        "standalone_local_mcp_diagnostic",
    )?;
    tx.commit().map_err(db_error)
}

struct PrivatePaths {
    run: PathBuf,
    work: PathBuf,
    work_identity: (u64, u64),
    runtime: RuntimeRoot,
    descriptor: agentbaton_config::runtime::SnapshotDescriptor,
}

fn private_directory(path: &Path) -> Result<(u64, u64)> {
    let denied = || {
        CoreError::new(
            "PERMISSION_DENIED",
            "MCP diagnosis requires an owned private runtime directory",
        )
    };
    let meta = fs::symlink_metadata(path).map_err(|_| denied())?;
    if !path.is_absolute()
        || fs::canonicalize(path).map_err(|_| denied())? != path
        || !meta.is_dir()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(denied());
    }
    Ok((meta.dev(), meta.ino()))
}

fn private_paths(runtime: &Path, id: &str) -> Result<PrivatePaths> {
    private_directory(runtime)?;
    let run = runtime.join(format!("mcp-diagnostic-{id}"));
    let work = run.join("work");
    let allocation_failed =
        || CoreError::new("INTERNAL_ERROR", "Cannot allocate private diagnostic state");
    let mut builder = DirBuilder::new();
    builder.mode(0o700);
    builder.create(&run).map_err(|_| allocation_failed())?;
    builder.create(&work).map_err(|_| allocation_failed())?;
    let work_identity = private_directory(&work)?;
    let root = RuntimeRoot::open(&run).map_err(crate::runtime_config::config_error)?;
    // Reuse the managed directory and environment rules with an empty plan.
    // No native configuration, tasks, or selected Skill bytes enter this runtime.
    let snapshot = root
        .materialize(
            crate::runtime_config::plan_for_provider("custom_acp")?,
            Ownership::BatonManaged,
        )
        .map_err(crate::runtime_config::config_error)?;
    Ok(PrivatePaths {
        run,
        work,
        work_identity,
        runtime: root,
        descriptor: snapshot.descriptor(),
    })
}

#[derive(Debug)]
struct OwnedDiagnosticEntry {
    run: File,
    name: String,
    directory: Option<File>,
    file: EntryFileOwnership,
}

#[derive(Debug)]
enum EntryFileOwnership {
    Absent,
    Unpinned,
    Pinned(File),
}

impl OwnedDiagnosticEntry {
    fn allocate<'a>(run: &Path, output: &'a mut Option<Self>) -> ProbeResult<&'a mut Self> {
        use McpDiagnosticOutcome::*;
        let expected = private_directory(run).map_err(|_| InputChanged)?;
        let parent = rfs::open(run, PRIVATE_DIR_FLAGS, Mode::empty())
            .map(File::from)
            .map_err(|_| StartupFailed)?;
        let meta = parent.metadata().map_err(|_| StartupFailed)?;
        if (meta.dev(), meta.ino()) != expected {
            return Err(InputChanged);
        }
        let name = format!("entry-{}", Uuid::new_v4());
        rfs::mkdirat(&parent, name.as_str(), Mode::RWXU).map_err(|_| StartupFailed)?;
        // Own the allocation from this point, including failures to open or
        // populate it. An unverified identity is retained for observation.
        let allocated = output.insert(Self {
            run: parent,
            name,
            directory: None,
            file: EntryFileOwnership::Absent,
        });
        let directory = rfs::openat(
            &allocated.run,
            allocated.name.as_str(),
            PRIVATE_DIR_FLAGS,
            Mode::empty(),
        )
        .map(File::from)
        .map_err(|_| StartupFailed)?;
        allocated.directory = Some(directory);
        Ok(allocated)
    }

    fn remove(&mut self) -> bool {
        let Some(directory) = &self.directory else {
            return false;
        };
        // Operate only on the held directory and the original run entry.
        // A moved/replaced file or directory is inconclusive, even if it
        // leaves the original name absent. The final rmdir requires empty.
        let Some(held) = rfs::fstat(directory).ok() else {
            return false;
        };
        let Ok(linked) = rfs::statat(&self.run, self.name.as_str(), AtFlags::SYMLINK_NOFOLLOW)
        else {
            return false;
        };
        if !same_inode(&held, &linked) || linked.st_mode & 0o777 != 0o700 {
            return false;
        }
        match &self.file {
            EntryFileOwnership::Unpinned => return false,
            EntryFileOwnership::Pinned(owned) => {
                let Ok(current) = rfs::statat(directory, "server", AtFlags::SYMLINK_NOFOLLOW)
                else {
                    return false;
                };
                if !rfs::fstat(owned).is_ok_and(|stat| same_inode(&stat, &current))
                    || rfs::unlinkat(directory, "server", AtFlags::empty()).is_err()
                {
                    return false;
                }
                self.file = EntryFileOwnership::Absent;
            }
            EntryFileOwnership::Absent => {}
        }
        rfs::unlinkat(&self.run, self.name.as_str(), AtFlags::REMOVEDIR).is_ok()
    }
}

fn same_inode(expected: &rfs::Stat, observed: &rfs::Stat) -> bool {
    (expected.st_dev, expected.st_ino) == (observed.st_dev, observed.st_ino)
}

struct PrivateExecutableCopy {
    directory: PathBuf,
    directory_identity: (u64, u64),
    path: PathBuf,
    identity: Value,
    evidence: McpDiagnosticLaunchEvidence,
}

impl PrivateExecutableCopy {
    fn from_approved_source(
        run: &Path,
        review: &ManagedMcpDiagnosticReview,
        cancel: &AtomicBool,
        owned_entry: &mut Option<OwnedDiagnosticEntry>,
    ) -> ProbeResult<Self> {
        use McpDiagnosticOutcome::*;

        let path = Path::new(&review.server.executable);
        let mut source = File::from(
            rfs::open(
                path,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|_| InputChanged)?,
        );
        let before = source.metadata().map_err(|_| InputChanged)?;
        if !before.is_file() || source_file_identity(&before) != review.executable_identity {
            return Err(InputChanged);
        }
        if before.len() > MAX_ENTRY_BYTES {
            return Err(ResourceLimit);
        }
        // Refuse security metadata and mount conditions the private copy
        // cannot preserve. Never make an otherwise non-executable source runnable.
        if before.mode() & 0o6000 != 0
            || rfs::accessat(rfs::CWD, path, Access::EXEC_OK, AtFlags::EACCESS).is_err()
            || !supports_private_copy(&source)
        {
            return Err(UnsupportedExecutable);
        }
        verify_relocatable_format(&mut source)?;

        let allocated = OwnedDiagnosticEntry::allocate(run, owned_entry)?;
        let directory = run.join(&allocated.name);
        let directory_identity = private_directory(&directory).map_err(|_| StartupFailed)?;
        let parent = allocated
            .directory
            .as_ref()
            .expect("the allocated directory is pinned");
        let held = parent.metadata().map_err(|_| StartupFailed)?;
        if (held.dev(), held.ino()) != directory_identity {
            return Err(InputChanged);
        }
        let staged = stage_entry(
            &mut source,
            parent,
            before.len(),
            cancel,
            &mut allocated.file,
        )?;
        let staged_len = staged.metadata().map_err(|_| StartupFailed)?.len();
        if staged_len != before.len()
            || source_file_identity(&source.metadata().map_err(|_| InputChanged)?)
                != review.executable_identity
        {
            return Err(InputChanged);
        }
        rfs::fchmod(&staged, Mode::RUSR | Mode::XUSR).map_err(|_| StartupFailed)?;
        staged.sync_all().map_err(|_| StartupFailed)?;
        if !preserved_security_metadata(&source, &staged) {
            return Err(UnsupportedExecutable);
        }
        let file = staged.metadata().map_err(|_| StartupFailed)?;
        Ok(Self {
            path: directory.join("server"),
            directory,
            directory_identity,
            identity: source_file_identity(&file),
            evidence: McpDiagnosticLaunchEvidence {
                sha256: review.server.executable_sha256.clone(),
                device: file.dev(),
                inode: file.ino(),
            },
        })
    }

    fn matches_private_copy(&self) -> bool {
        if private_directory(&self.directory).ok() != Some(self.directory_identity) {
            return false;
        }
        let same_file = || {
            fs::symlink_metadata(&self.path).is_ok_and(|m| {
                m.is_file()
                    && m.nlink() == 1
                    && m.uid() == rustix::process::geteuid().as_raw()
                    && m.mode() & 0o7777 == 0o500
                    && source_file_identity(&m) == self.identity
            })
        };
        same_file()
            && executable_digest(&self.path).is_ok_and(|sha| sha.as_str() == self.evidence.sha256)
            && same_file()
            && private_directory(&self.directory).ok() == Some(self.directory_identity)
    }
}

fn verify_relocatable_format(source: &mut File) -> ProbeResult<()> {
    use McpDiagnosticOutcome::*;
    let mut prefix = [0u8; 256];
    let n = source.read(&mut prefix).map_err(|_| IoFailed)?;
    source.rewind().map_err(|_| IoFailed)?;
    let bytes = &prefix[..n];
    if let Some(script) = bytes.strip_prefix(b"#!") {
        let len = script
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(UnsupportedExecutable)?;
        let line = &script[..len];
        let shebang = std::str::from_utf8(line).map_err(|_| UnsupportedExecutable)?;
        let interpreter = shebang.trim();
        if interpreter.starts_with('/')
            && !interpreter.chars().any(char::is_whitespace)
            && Path::new(interpreter)
                .file_name()
                .is_some_and(|name| name != "env")
        {
            return Ok(());
        }
    } else if native_executable_magic(bytes) {
        return Ok(());
    }
    Err(UnsupportedExecutable)
}

#[cfg(target_os = "macos")]
fn native_executable_magic(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe] | [0xca, 0xfe, 0xba, 0xbf])
    )
}

#[cfg(target_os = "linux")]
fn native_executable_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x7fELF")
}

#[cfg(target_os = "macos")]
fn stage_entry(
    source: &mut File,
    parent: &File,
    _bytes: u64,
    cancel: &AtomicBool,
    ownership: &mut EntryFileOwnership,
) -> ProbeResult<File> {
    use McpDiagnosticOutcome::*;
    if cancel.load(Ordering::Acquire) {
        return Err(Cancelled);
    }
    // Clone the already-open source and retain system provenance metadata.
    // There is no path-based or metadata-dropping fallback.
    rfs::fclonefileat(
        source,
        parent,
        "server",
        rfs::CloneFlags::NOFOLLOW | rfs::CloneFlags::NOOWNERCOPY,
    )
    .map_err(|error| match error {
        rustix::io::Errno::NOTSUP | rustix::io::Errno::XDEV => UnsupportedExecutable,
        _ => StartupFailed,
    })?;
    *ownership = EntryFileOwnership::Unpinned;
    let staged = open_read_only_entry(parent)?;
    *ownership = EntryFileOwnership::Pinned(staged.try_clone().map_err(|_| StartupFailed)?);
    Ok(staged)
}

#[cfg(target_os = "linux")]
fn stage_entry(
    source: &mut File,
    parent: &File,
    limit: u64,
    cancel: &AtomicBool,
    ownership: &mut EntryFileOwnership,
) -> ProbeResult<File> {
    use McpDiagnosticOutcome::*;
    let mut staged = File::from(
        rfs::openat(
            parent,
            "server",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| StartupFailed)?,
    );
    *ownership = EntryFileOwnership::Unpinned;
    let pinned = open_read_only_entry(parent)?;
    let staged_identity = rfs::fstat(&staged).map_err(|_| StartupFailed)?;
    let pinned_identity = rfs::fstat(&pinned).map_err(|_| StartupFailed)?;
    if !same_inode(&staged_identity, &pinned_identity) {
        return Err(InputChanged);
    }
    *ownership = EntryFileOwnership::Pinned(pinned);
    let mut written = 0u64;
    let mut chunk = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Cancelled);
        }
        let n = source.read(&mut chunk).map_err(|_| IoFailed)?;
        if n == 0 {
            return Ok(staged);
        }
        written += n as u64;
        if written > limit {
            return Err(InputChanged);
        }
        staged.write_all(&chunk[..n]).map_err(|_| IoFailed)?;
    }
}

fn open_read_only_entry(parent: &File) -> ProbeResult<File> {
    rfs::openat(
        parent,
        "server",
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map(File::from)
    .map_err(|_| McpDiagnosticOutcome::StartupFailed)
}

#[cfg(target_os = "macos")]
const PROVENANCE: &str = "com.apple.provenance";

fn supports_private_copy(source: &File) -> bool {
    let mut names = [0u8; 256];
    let Ok(count) = rfs::flistxattr(source, &mut names[..]) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    let allowed = count == 0 || &names[..count] == b"com.apple.provenance\0";
    #[cfg(target_os = "linux")]
    let allowed = count == 0;
    allowed && supports_copy_on_platform(source)
}

fn preserved_security_metadata(source: &File, staged: &File) -> bool {
    #[cfg(target_os = "macos")]
    {
        if !supports_private_copy(source) || !supports_private_copy(staged) {
            return false;
        }
        let mut before = [0u8; 64];
        let mut after = [0u8; 64];
        match (
            rfs::fgetxattr(source, PROVENANCE, &mut before[..]),
            rfs::fgetxattr(staged, PROVENANCE, &mut after[..]),
        ) {
            (Ok(a), Ok(b)) => a == b && before[..a] == after[..b],
            (Err(a), Err(b)) => a == rustix::io::Errno::NOATTR && a == b,
            _ => false,
        }
    }
    #[cfg(target_os = "linux")]
    {
        supports_private_copy(source) && supports_private_copy(staged)
    }
}

#[cfg(target_os = "macos")]
fn supports_copy_on_platform(source: &File) -> bool {
    use std::{ffi::c_void, os::fd::AsRawFd};
    // Defined by Darwin sys/mount.h. Darwin statvfs does not expose MNT_NOEXEC.
    const MNT_NOEXEC: u32 = 0x4;
    if !rfs::fstatfs(source).is_ok_and(|mount| mount.f_flags & MNT_NOEXEC == 0) {
        return false;
    }
    unsafe extern "C" {
        fn acl_get_fd(fd: std::ffi::c_int) -> *mut c_void;
        fn acl_free(acl: *mut c_void) -> std::ffi::c_int;
    }
    // The live File owns this descriptor. Darwin returns ENOENT for an
    // ordinary file without an extended ACL. An ACL or an unknown lookup
    // result cannot authorize discarding its access control during relocation.
    let acl = unsafe { acl_get_fd(source.as_raw_fd()) };
    if acl.is_null() {
        return io::Error::last_os_error().raw_os_error()
            == Some(rustix::io::Errno::NOENT.raw_os_error());
    }
    // SAFETY: only a non-null, freshly allocated acl_t is released, exactly once.
    unsafe { acl_free(acl) };
    false
}

#[cfg(target_os = "linux")]
fn supports_copy_on_platform(source: &File) -> bool {
    // Linux access ACLs, file capabilities and labels appear as xattrs.
    rfs::fstatvfs(source).is_ok_and(|mount| !mount.f_flag.contains(rfs::StatVfsMountFlags::NOEXEC))
}

fn launch(
    pending: &PendingMcpDiagnostic,
    paths: PrivatePaths,
    cancel: &AtomicBool,
    attempt: &mut ManagedMcpDiagnosticAttempt,
    launch_gate: Option<&Mutex<()>>,
    mut check: impl FnMut() -> Result<()>,
) {
    use McpDiagnosticOutcome::*;
    let fresh = paths
        .runtime
        .verify_before_launch(&paths.descriptor, RuntimeRequirements::default());
    let Ok(snapshot) = fresh else {
        attempt.receipt.outcome = InputChanged;
        return;
    };
    let entry = match PrivateExecutableCopy::from_approved_source(
        &paths.run,
        &pending.review,
        cancel,
        &mut attempt.entry,
    ) {
        Ok(entry) => entry,
        Err(outcome) => {
            attempt.receipt.outcome = outcome;
            return;
        }
    };
    if cancel.load(Ordering::Acquire) {
        return;
    }
    if private_directory(&paths.work).ok() != Some(paths.work_identity)
        || !entry.matches_private_copy()
    {
        attempt.receipt.outcome = InputChanged;
        return;
    }
    if let Err(error) = check() {
        if !cancel.load(Ordering::Acquire) {
            attempt.receipt.outcome = if error.code == "DIAGNOSTIC_BINDING_NOT_READY" {
                StartupFailed
            } else {
                InputChanged
            };
        }
        return;
    }
    // No database RPC or copied-file verification runs under this gate.
    // Retirement and the final cancel-check plus spawn are serialized.
    let gate = match launch_gate.map(Mutex::lock).transpose() {
        Ok(gate) => gate,
        Err(_) => {
            attempt.receipt.outcome = StartupFailed;
            return;
        }
    };
    if pending.check_expiry().is_err() {
        attempt.receipt.outcome = ApprovalExpired;
        return;
    }
    if cancel.load(Ordering::Acquire) {
        return;
    }

    #[cfg(test)]
    if let Some(replacement) = &pending.replace_source_before_spawn {
        fs::rename(replacement, &pending.review.server.executable).unwrap();
    }
    attempt.receipt.runtime_snapshot_digest = Some(paths.descriptor.digest);
    let deadline = Instant::now() + IO_TIMEOUT;
    let child = Command::new(&entry.path)
        .args(&pending.review.arguments)
        .current_dir(&paths.work)
        .env_clear()
        .envs(snapshot.environment())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    drop(gate);
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            attempt.receipt.outcome = match error.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::Unsupported => UnsupportedExecutable,
                _ => StartupFailed,
            };
            return;
        }
    };
    attempt.receipt.launched_entry = Some(entry.evidence);
    let mut io = ProbeIo::new(&mut child, cancel, deadline);
    attempt.receipt.outcome = io
        .nonblocking()
        .and_then(|()| io.enumerate(&pending.review.server, &mut attempt.receipt))
        .err()
        .unwrap_or(Enumerated);
    let failed = attempt.receipt.outcome != Enumerated;
    let exit = stop(
        &mut child,
        &mut io,
        failed,
        #[cfg(test)]
        pending.defer_wait_for_test,
    );
    attempt.receipt.stderr_bytes_observed = io.stderr_bytes;
    attempt.receipt.direct_child = exit;
    if matches!(
        attempt.receipt.direct_child,
        McpDiagnosticExit::Unknown { .. }
    ) {
        attempt.child = Some(child);
    }
    qualify_exit(&mut attempt.receipt);
    if attempt.receipt.outcome == Enumerated {
        if cancel.load(Ordering::Acquire) {
            attempt.receipt.outcome = Cancelled;
        } else if io.stderr_bytes > MAX_STDERR {
            attempt.receipt.outcome = ResourceLimit;
        } else if let Err(error) = check() {
            attempt.receipt.outcome = if cancel.load(Ordering::Acquire) {
                Cancelled
            } else if error.code == "DIAGNOSTIC_BINDING_NOT_READY" {
                IoFailed
            } else {
                InputChanged
            };
        }
    }
}

fn reaped(status: ExitStatus, kill_requested: bool) -> McpDiagnosticExit {
    McpDiagnosticExit::Reaped {
        exit_code: status.code(),
        signal: status.signal(),
        kill_requested,
    }
}

fn qualify_exit(receipt: &mut ManagedMcpDiagnosticReceipt) {
    if let McpDiagnosticExit::Reaped {
        exit_code,
        signal,
        kill_requested,
    } = receipt.direct_child
    {
        let clean = exit_code == Some(0);
        let forced = kill_requested && signal == Some(rustix::process::Signal::KILL.as_raw());
        if receipt.outcome == McpDiagnosticOutcome::Enumerated && !(clean || forced) {
            receipt.outcome = McpDiagnosticOutcome::ProcessFailed;
        }
    }
}

fn stop(
    child: &mut Child,
    io: &mut ProbeIo<'_>,
    abort: bool,
    #[cfg(test)] defer_wait: bool,
) -> McpDiagnosticExit {
    drop(io.stdin.take());
    #[cfg(test)]
    if defer_wait {
        return McpDiagnosticExit::Unknown {
            kill_requested: child.kill().is_ok(),
        };
    }
    if !abort {
        if let Some(status) = wait_for_exit(child, io, EXIT_GRACE) {
            return reaped(status, false);
        }
    } else if let Ok(Some(status)) = child.try_wait() {
        return reaped(status, false);
    }
    // The std::process::Child is still owned. Only it is signalled; a native
    // program's descendants may survive and cannot be certified by this result.
    let kill_requested = child.kill().is_ok();
    wait_for_exit(child, io, KILL_GRACE)
        .map(|status| reaped(status, kill_requested))
        .unwrap_or(McpDiagnosticExit::Unknown { kill_requested })
}

fn wait_for_exit(child: &mut Child, io: &mut ProbeIo<'_>, grace: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + grace;
    loop {
        io.drain_stderr().ok();
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(TICK),
            _ => return None,
        }
    }
}

type ProbeResult<T> = std::result::Result<T, McpDiagnosticOutcome>;

struct ProbeIo<'a> {
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    stderr: ChildStderr,
    cancel: &'a AtomicBool,
    deadline: Instant,
    stdout_bytes: usize,
    stderr_bytes: usize,
    stderr_nonblocking: bool,
    notifications: usize,
    incoming: Vec<u8>,
}

impl<'a> ProbeIo<'a> {
    fn new(child: &mut Child, cancel: &'a AtomicBool, deadline: Instant) -> Self {
        Self {
            stdin: child.stdin.take(),
            stdout: child.stdout.take().expect("piped stdout"),
            stderr: child.stderr.take().expect("piped stderr"),
            cancel,
            deadline,
            stdout_bytes: 0,
            stderr_bytes: 0,
            stderr_nonblocking: false,
            notifications: 0,
            incoming: vec![],
        }
    }

    fn nonblocking(&mut self) -> ProbeResult<()> {
        use std::os::fd::AsFd;
        let enable = |pipe: std::os::fd::BorrowedFd<'_>| {
            let flags = fcntl_getfl(pipe).map_err(|_| McpDiagnosticOutcome::IoFailed)?;
            fcntl_setfl(pipe, flags | OFlags::NONBLOCK).map_err(|_| McpDiagnosticOutcome::IoFailed)
        };
        enable(self.stderr.as_fd())?;
        self.stderr_nonblocking = true;
        enable(self.stdout.as_fd())?;
        enable(self.stdin.as_ref().expect("piped stdin").as_fd())?;
        Ok(())
    }

    fn boundary(&mut self) -> ProbeResult<()> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(McpDiagnosticOutcome::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(McpDiagnosticOutcome::TimedOut);
        }
        self.drain_stderr()
    }

    fn drain_stderr(&mut self) -> ProbeResult<()> {
        if !self.stderr_nonblocking {
            return Err(McpDiagnosticOutcome::IoFailed);
        }
        let mut chunk = [0u8; 4096];
        for _ in 0..4 {
            if self.stderr_bytes > MAX_STDERR {
                return Err(McpDiagnosticOutcome::ResourceLimit);
            }
            match self.stderr.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => self.stderr_bytes += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(McpDiagnosticOutcome::IoFailed),
            }
        }
        if self.stderr_bytes > MAX_STDERR {
            return Err(McpDiagnosticOutcome::ResourceLimit);
        }
        Ok(())
    }

    fn send(&mut self, frame: Value) -> ProbeResult<()> {
        let mut bytes = serde_json::to_vec(&frame).map_err(|_| McpDiagnosticOutcome::IoFailed)?;
        bytes.push(b'\n');
        let mut remaining = &bytes[..];
        while !remaining.is_empty() {
            self.boundary()?;
            match self.stdin.as_mut().expect("open input").write(remaining) {
                Ok(0) => return Err(McpDiagnosticOutcome::IoFailed),
                Ok(n) => remaining = &remaining[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(TICK),
                Err(_) => return Err(McpDiagnosticOutcome::IoFailed),
            }
        }
        Ok(())
    }

    fn read_frame(&mut self) -> ProbeResult<Value> {
        use McpDiagnosticOutcome::*;
        loop {
            self.boundary()?;
            if let Some(end) = self.incoming.iter().position(|&byte| byte == b'\n') {
                if end >= MAX_FRAME {
                    return Err(ResourceLimit);
                }
                let frame =
                    serde_json::from_slice(&self.incoming[..end]).map_err(|_| ProtocolFailed)?;
                self.incoming.drain(..=end);
                return Ok(frame);
            }
            if self.incoming.len() >= MAX_FRAME {
                return Err(ResourceLimit);
            }
            let mut chunk = [0u8; 4096];
            match self.stdout.read(&mut chunk) {
                Ok(0) => return Err(ProtocolFailed),
                Ok(n) => {
                    self.stdout_bytes += n;
                    if self.stdout_bytes > MAX_STDOUT {
                        return Err(ResourceLimit);
                    }
                    self.incoming.extend_from_slice(&chunk[..n]);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => std::thread::sleep(TICK),
                Err(_) => return Err(IoFailed),
            }
        }
    }

    fn response(&mut self, expected: u64) -> ProbeResult<Value> {
        use McpDiagnosticOutcome::*;
        loop {
            let mut frame = self.read_frame()?;
            let envelope = frame.as_object_mut().ok_or(ProtocolFailed)?;
            if envelope.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
                return Err(ProtocolFailed);
            }
            if envelope.contains_key("method") {
                // Notifications are ignored, including their content. Requests
                // from the server never get an approval, result, or callback.
                if envelope.contains_key("id")
                    || envelope.contains_key("result")
                    || envelope.contains_key("error")
                    || !envelope
                        .get("method")
                        .and_then(Value::as_str)
                        .is_some_and(|method| method.starts_with("notifications/"))
                {
                    return Err(ProtocolFailed);
                }
                self.notifications += 1;
                if self.notifications > MAX_NOTIFICATIONS {
                    return Err(ResourceLimit);
                }
                continue;
            }
            if envelope.get("id").and_then(Value::as_u64) != Some(expected)
                || envelope.contains_key("error")
            {
                return Err(ProtocolFailed);
            }
            return envelope
                .remove("result")
                .filter(Value::is_object)
                .ok_or(ProtocolFailed);
        }
    }

    fn enumerate(
        &mut self,
        server: &ManagedMcpSummary,
        receipt: &mut ManagedMcpDiagnosticReceipt,
    ) -> ProbeResult<()> {
        use McpDiagnosticOutcome::*;
        self.send(json!({
            "jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":PROTOCOL,"capabilities":{},
                "clientInfo":{"name":"AgentBaton MCP diagnostic","version":env!("CARGO_PKG_VERSION")}
            }
        }))?;
        let init = self.response(1)?;
        let version = init["protocolVersion"].as_str().ok_or(ProtocolFailed)?;
        if !matches!(version, PROTOCOL | "2024-11-05" | "2025-03-26") {
            return Err(UnsupportedProtocol);
        }
        let capabilities = init["capabilities"].as_object().ok_or(ProtocolFailed)?;
        for key in ["name", "version"] {
            init["serverInfo"][key]
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 256)
                .ok_or(ProtocolFailed)?;
        }
        receipt.protocol_version = Some(version.into());
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        match capabilities.get("tools") {
            Some(value) if value.is_object() => {}
            None => return Err(ToolsUnsupported),
            _ => return Err(ProtocolFailed),
        }

        let mut cursor: Option<String> = None;
        let mut cursors = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for page in 0..MAX_PAGES {
            let id = 2 + page as u64;
            let params = cursor
                .as_ref()
                .map_or_else(|| json!({}), |v| json!({"cursor":v}));
            self.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":params}))?;
            let result = self.response(id)?;
            let tools = result["tools"].as_array().ok_or(ProtocolFailed)?;
            if seen.len() + tools.len() > MAX_TOOLS {
                return Err(ResourceLimit);
            }
            for tool in tools {
                let name = tool["name"]
                    .as_str()
                    .filter(|v| !v.is_empty() && v.len() <= 256 && !v.chars().any(char::is_control))
                    .ok_or(ProtocolFailed)?;
                if !tool["inputSchema"].is_object()
                    || tool["inputSchema"]["type"] != "object"
                    || !seen.insert(name.to_owned())
                {
                    return Err(ProtocolFailed);
                }
            }
            let Some(next) = result.get("nextCursor") else {
                receipt.configured_tools_seen = server
                    .enabled_tools
                    .iter()
                    .filter(|name| seen.contains(*name))
                    .cloned()
                    .collect();
                receipt.other_tool_count = Some(seen.len() - receipt.configured_tools_seen.len());
                return Ok(());
            };
            let next = next
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 1024)
                .ok_or(ProtocolFailed)?
                .to_owned();
            if !cursors.insert(next.clone()) {
                return Err(ProtocolFailed);
            }
            cursor = Some(next);
        }
        Err(ResourceLimit)
    }
}

#[cfg(test)]
mod worker_tests {
    use super::*;
    use crate::conversation_tests::{fixture, Fixture};

    fn write_executable(path: &Path, content: &str) {
        fs::write(path, content).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn probe(fixture: &mut Fixture, id: &str) -> ProviderConnection {
        let mut supervisor = Supervisor::new(&fixture.runtime);
        supervisor.probe(&fixture.store, id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while supervisor.has_owned_io() {
            assert!(Instant::now() < deadline, "version probe stalled");
            supervisor.tick(&mut fixture.store).unwrap();
            thread::sleep(TICK);
        }
        let connection = fixture.store.get_connection(id).unwrap();
        assert_eq!(connection.probe_state, "ready");
        connection
    }

    fn diagnostic_fixture() -> (Fixture, ManagedMcpDiagnosticRequest) {
        diagnostic_fixture_with_policy(None)
    }

    fn diagnostic_fixture_with_policy(policy: Option<ManagedMcpDiagnosticPolicy>) -> (Fixture, ManagedMcpDiagnosticRequest) {
        let mut fixture = fixture();
        let executable = fixture.runtime.join("generated-diagnostic-mcp");
        let python = Command::new("python3")
            .args(["-c", "import sys; print(sys.executable)"])
            .output()
            .unwrap();
        assert!(python.status.success());
        let python = String::from_utf8(python.stdout).unwrap();
        let body = r#"
import json, sys, time
from pathlib import Path

methods = []
for line in sys.stdin:
    request = json.loads(line)
    method = request["method"]
    methods.append(method)
    Path("methods.json").write_text(json.dumps(methods))
    if method == "notifications/initialized":
        continue
    if method == "initialize":
        result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "generated-diagnostic", "version": "1"}}
    elif method == "tools/list":
        deadline = time.monotonic() + 3
        while not Path("release").exists():
            assert time.monotonic() < deadline
            time.sleep(0.01)
        result = {"tools": [{"name": "read_note", "inputSchema": {"type": "object"}}]}
    else:
        raise AssertionError(method)
    print(json.dumps({"id": request["id"], "jsonrpc": "2.0", "result": result}), flush=True)
"#;
        write_executable(&executable, &format!("#!{}\n{body}", python.trim()));
        let codex = fixture.runtime.join("generated-codex-version");
        write_executable(
            &codex,
            "#!/bin/sh\n[ \"$1\" = --version ] || exit 1\nprintf 'Generated Codex 1.0\\n'\n",
        );
        let proposal = fixture
            .store
            .propose_connection("Codex version fixture", "codex", &codex, &[], "worker-base")
            .unwrap();
        let base: ProviderConnection =
            serde_json::from_value(fixture.store.finalize_proposal(&proposal.id, 1).unwrap())
                .unwrap();
        let base = probe(&mut fixture, &base.id);
        let request = ManagedMcpRequest {
            base_connection_id: base.id,
            expected_base_revision: base.revision,
            new_name: "MCP worker fixture".into(),
            operation: ManagedMcpOperation::Replace,
            server: Some(ManagedMcpServerSelection {
                name: "worker_mcp".into(),
                executable: executable.to_str().unwrap().into(),
                enabled_tools: vec!["read_note".into()],
            }),
        };
        let preview = fixture.store.preview_managed_mcp(&request).unwrap();
        let proposal = fixture
            .store
            .propose_managed_mcp(
                &ManagedMcpSelection {
                    diagnostic_policy: policy,
                    request,
                    expected_preview_digest: preview.preview_digest,
                },
                "worker-derived",
            )
            .unwrap();
        let confirmed: ManagedMcpConfirmation =
            serde_json::from_value(fixture.store.finalize_proposal(&proposal.id, 1).unwrap())
                .unwrap();
        let connection = probe(&mut fixture, &confirmed.connection.id);
        let request = ManagedMcpDiagnosticRequest {
            project_id: fixture.project.id.clone(),
            project_revision: fixture.project.revision,
            connection_id: connection.id,
            connection_revision: connection.revision,
            server_name: "worker_mcp".into(),
            entry_mode: McpDiagnosticEntryMode::Relocatable,
        };
        (fixture, request)
    }

    fn approved(
        store: &Store,
        request: &ManagedMcpDiagnosticRequest,
    ) -> OwnerConfirmedMcpDiagnostic {
        let preview = store.preview_managed_mcp_diagnostic(request).unwrap();
        let digest = preview.review_digest().to_owned();
        preview.confirm_after_owner_dialog(Some(&digest)).unwrap()
    }

    fn until(mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(8);
        while !condition() {
            assert!(Instant::now() < deadline, "diagnostic worker stalled");
            thread::sleep(TICK);
        }
    }

    #[test]
    fn managed_mcp_worker_keeps_actor_available_and_retries_receipt_without_relaunch() {
        let (mut fixture, request) = diagnostic_fixture();
        let mut worker = ManagedMcpDiagnosticWorker::default();
        let approval = approved(&fixture.store, &request);
        let id = worker
            .start(&mut fixture.store, approval, &fixture.runtime)
            .unwrap();
        let work = fixture.runtime.join(format!("mcp-diagnostic-{id}/work"));
        let methods = work.join("methods.json");
        let expected = json!(["initialize", "notifications/initialized", "tools/list"]);
        until(|| {
            worker.tick(&mut fixture.store).unwrap();
            fs::read(&methods)
                .ok()
                .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
                == Some(expected.clone())
        });

        // A real generated peer is waiting on disk while this actor serves
        // an unrelated read and the original persisted intent.
        assert_eq!(fixture.store.list_projects().unwrap().len(), 1);
        assert!(fixture
            .store
            .get_managed_mcp_diagnostic(&id)
            .unwrap()
            .receipt
            .is_none());
        let duplicate = approved(&fixture.store, &request);
        assert_eq!(
            worker
                .start(&mut fixture.store, duplicate, &fixture.runtime)
                .unwrap_err()
                .code,
            "DIAGNOSTIC_RECONCILIATION_REQUIRED"
        );

        fixture
            .store
            .conn
            .execute_batch(
                "CREATE TRIGGER deny_worker_receipt BEFORE INSERT ON events
             WHEN json_extract(NEW.document,'$.kind')='mcp_diagnostic.observed'
             BEGIN SELECT RAISE(ABORT,'generated write failure'); END;",
            )
            .unwrap();
        fs::write(work.join("release"), "").unwrap();
        until(|| worker.tick(&mut fixture.store).is_err());
        assert!(fixture
            .store
            .get_managed_mcp_diagnostic(&id)
            .unwrap()
            .receipt
            .is_none());
        assert!(fixture
            .store
            .has_unresolved_managed_mcp_diagnostic()
            .unwrap());
        let duplicate = approved(&fixture.store, &request);
        assert_eq!(
            worker
                .start(&mut fixture.store, duplicate, &fixture.runtime)
                .unwrap_err()
                .code,
            "DIAGNOSTIC_RECONCILIATION_REQUIRED"
        );
        fixture
            .store
            .conn
            .execute_batch("DROP TRIGGER deny_worker_receipt;")
            .unwrap();
        worker.tick(&mut fixture.store).unwrap();

        let receipt = fixture
            .store
            .get_managed_mcp_diagnostic(&id)
            .unwrap()
            .receipt
            .unwrap();
        assert!(receipt.verified());
        assert_eq!(receipt.configured_tools_seen, ["read_note"]);
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&methods).unwrap()).unwrap(),
            expected
        );
        assert!(!worker.has_work());
        assert!(!fixture
            .store
            .has_unresolved_managed_mcp_diagnostic()
            .unwrap());
        worker.shutdown(&mut fixture.store).unwrap();
    }

    #[test]
    fn managed_mcp_worker_rejects_actor_binding_drift_before_launch() {
        let (mut fixture, request) = diagnostic_fixture();
        let mut worker = ManagedMcpDiagnosticWorker::default();
        let approval = approved(&fixture.store, &request);
        let id = worker
            .start(&mut fixture.store, approval, &fixture.runtime)
            .unwrap();

        fixture
            .store
            .archive_project(
                &request.project_id,
                request.project_revision,
                "archive-before-gate",
            )
            .unwrap();
        until(|| {
            worker.tick(&mut fixture.store).unwrap();
            !worker.has_work()
        });
        let receipt = fixture
            .store
            .get_managed_mcp_diagnostic(&id)
            .unwrap()
            .receipt
            .unwrap();
        assert_eq!(receipt.outcome, McpDiagnosticOutcome::InputChanged);
        assert_eq!(receipt.direct_child, McpDiagnosticExit::NotStarted);
        assert!(!fixture
            .runtime
            .join(format!("mcp-diagnostic-{id}/work/methods.json"))
            .exists());
        assert!(!fixture
            .store
            .has_unresolved_managed_mcp_diagnostic()
            .unwrap());
    }

    #[test]
    fn managed_mcp_worker_does_not_block_daemon_unix_reads() {
        use crate::ipc::{call, Daemon};

        let (fixture, request) = diagnostic_fixture();
        let runtime = &fixture.runtime;
        drop(fixture.store);
        let database = runtime.join("baton.sqlite3");
        fs::rename(&fixture.path, &database).unwrap();
        fs::set_permissions(&database, fs::Permissions::from_mode(0o600)).unwrap();
        let mut daemon = Daemon::bind(runtime).unwrap();
        let preview = daemon.preview_managed_mcp_diagnostic(&request).unwrap();
        let digest = preview.review_digest().to_owned();
        let approval = preview.confirm_after_owner_dialog(Some(&digest)).unwrap();
        let id = daemon.start_managed_mcp_diagnostic(approval).unwrap();
        assert!(daemon.has_pending_managed_mcp_diagnostic().unwrap());
        assert_eq!(
            daemon
                .cancel_managed_mcp_diagnostic(&Uuid::new_v4().to_string())
                .unwrap_err()
                .code,
            "NOT_FOUND"
        );
        let work = runtime.join(format!("mcp-diagnostic-{id}/work"));
        let methods = work.join("methods.json");

        struct StopOnDrop(Arc<AtomicBool>);
        impl Drop for StopOnDrop {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        thread::scope(|scope| {
            let stop = Arc::new(AtomicBool::new(false));
            let stop_on_drop = StopOnDrop(stop.clone());
            let runner = scope.spawn(move || daemon.run(stop));
            until(|| fs::read_to_string(&methods).is_ok_and(|log| log.contains("tools/list")));

            let receipt = || {
                call(
                    runtime,
                    json!({
                        "method": "managed_mcps.diagnostic.get",
                        "params": {"diagnostic_id": id}
                    }),
                )
                .unwrap()
            };
            let snapshot =
                call(runtime, json!({"method": "system.snapshot", "params": {}})).unwrap();
            assert!(snapshot.get("result").is_some(), "{snapshot}");
            let pending = receipt();
            assert_eq!(pending["result"]["review_digest"], digest);
            assert!(pending["result"]["receipt"].is_null());
            let replay = call(
                runtime,
                json!({
                    "method":"managed_mcps.diagnostic.start",
                    "params":{"diagnostic_id":id,"approved":true}
                }),
            )
            .unwrap();
            assert!(replay.get("error").is_some(), "{replay}");

            fs::write(work.join("release"), "").unwrap();
            until(|| receipt()["result"]["receipt"]["outcome"] == json!("enumerated"));
            drop(stop_on_drop);
            runner.join().unwrap().unwrap();
        });

        let store = Store::open(&database).unwrap();
        assert!(store
            .get_managed_mcp_diagnostic(&id)
            .unwrap()
            .receipt
            .unwrap()
            .verified());
        assert!(!store.has_unresolved_managed_mcp_diagnostic().unwrap());
    }
    #[test]
    fn managed_mcp_automatic_diagnostics_follow_exact_configuration_through_restart() {
        use crate::ipc::{call, Daemon};
        let (fixture, request) = diagnostic_fixture_with_policy(Some(ManagedMcpDiagnosticPolicy::Automatic));
        let database = fixture.runtime.join("baton.sqlite3");
        drop(fixture.store);
        fs::rename(&fixture.path, &database).unwrap();
        fs::set_permissions(&database, fs::Permissions::from_mode(0o600)).unwrap();
        let runtime = &fixture.runtime;
        let check = || {
            let result = call(runtime, json!({"method":"managed_mcps.list","params":{}})).unwrap();
            assert_eq!(result["result"]["diagnostics"][0]["connection_id"], request.connection_id);
            result["result"]["diagnostics"][0].clone()
        };
        let mut diagnostic_id = String::new();
        for restart in [false, true] {
            let daemon = Daemon::bind(runtime).unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            thread::scope(|scope| {
                struct StopOnDrop(Arc<AtomicBool>);
                impl Drop for StopOnDrop {
                    fn drop(&mut self) { self.0.store(true, Ordering::Release); }
                }
                let guard = StopOnDrop(stop.clone());
                let runner = scope.spawn(move || daemon.run(stop));
                if !restart {
                    until(|| {
                        let status = check();
                        if status["state"] != "checking" { return false; }
                        diagnostic_id = status["diagnostic_id"].as_str().unwrap().into();
                        let work = runtime.join(format!("mcp-diagnostic-{diagnostic_id}/work"));
                        if !fs::read_to_string(work.join("methods.json")).is_ok_and(|text| text.contains("tools/list")) {
                            return false;
                        }
                        fs::write(work.join("release"), "").unwrap();
                        true
                    });
                    until(|| check()["state"] == "available");
                }
                let current = check();
                assert_eq!(current["state"], "available");
                assert_eq!(current["diagnostic_id"], diagnostic_id);
                assert_eq!(current["configured_tools_seen"], json!(["read_note"]));
                assert!(current["last_checked_at_ms"].as_i64().is_some());
                drop(guard);
                runner.join().unwrap().unwrap();
            });
        }
        let mut store = Store::open(&database).unwrap();
        let original = store.get_managed_mcp_diagnostic(&diagnostic_id).unwrap();
        assert!(original.receipt.unwrap().verified());
        assert!(matches!(original.review.request, DiagnosticBinding::Automatic(_)));
        let removal = ManagedMcpRequest {
            base_connection_id: request.connection_id,
            expected_base_revision: request.connection_revision,
            new_name: "MCP removed".into(),
            operation: ManagedMcpOperation::Remove,
            server: None,
        };
        let digest = store.preview_managed_mcp(&removal).unwrap().preview_digest;
        let proposal = store.propose_managed_mcp(&ManagedMcpSelection {
            request: removal, expected_preview_digest: digest,
            diagnostic_policy: Some(ManagedMcpDiagnosticPolicy::DisableBase),
        }, "disable-automatic-diagnostic").unwrap();
        store.finalize_proposal(&proposal.id, 1).unwrap();
        let diagnostics = store.list_managed_mcp_profiles().unwrap().diagnostics;
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].state, automatic::DiagnosticState::Disabled);
        assert!(diagnostics[0].configured_tools_seen.is_empty());
    }

    #[test]
    fn managed_mcp_auto_retirement_cancels_a_worker_waiting_for_launch() {
        let (mut fixture, request) =
            diagnostic_fixture_with_policy(Some(ManagedMcpDiagnosticPolicy::Automatic));
        let removal = ManagedMcpRequest {
            base_connection_id: request.connection_id.clone(),
            expected_base_revision: request.connection_revision,
            new_name: "MCP removed while checking".into(),
            operation: ManagedMcpOperation::Remove,
            server: None,
        };
        let preview = fixture.store.preview_managed_mcp(&removal).unwrap();
        let proposal = fixture.store.propose_managed_mcp(
            &ManagedMcpSelection {
                request: removal,
                expected_preview_digest: preview.preview_digest,
                diagnostic_policy: Some(ManagedMcpDiagnosticPolicy::DisableBase),
            },
            "retire-during-launch",
        ).unwrap();

        let mut worker = ManagedMcpDiagnosticWorker::default();
        worker.tick_automatic(&mut fixture.store, &fixture.runtime).unwrap();
        let running = worker.running.as_ref().unwrap();
        let mut reply = None;
        until(|| {
            reply = running.checks.try_recv().ok();
            reply.is_some()
        });
        let diagnostic_id = running.review.diagnostic_id.clone();
        recheck_binding(&fixture.store.conn, &running.review).unwrap();
        worker.finalize_managed_mcp(&mut fixture.store, &proposal.id, 1).unwrap();
        let _ = reply.unwrap().try_send(Ok(()));
        until(|| {
            worker.tick(&mut fixture.store).unwrap();
            !worker.has_work()
        });

        let receipt = fixture.store.get_managed_mcp_diagnostic(&diagnostic_id)
            .unwrap().receipt.unwrap();
        assert_eq!(receipt.direct_child, McpDiagnosticExit::NotStarted);
        assert_eq!(receipt.outcome, McpDiagnosticOutcome::Cancelled);
        assert_eq!(
            fixture.store.list_managed_mcp_profiles().unwrap().diagnostics[0].state,
            automatic::DiagnosticState::Disabled,
        );
    }

    #[test]
    fn managed_mcp_auto_bounds_transient_retry_and_resumes_confirmed_shutdown() {
        let (fixture, request) =
            diagnostic_fixture_with_policy(Some(ManagedMcpDiagnosticPolicy::Automatic));
        let db = &fixture.store.conn;
        let auth = automatic::get_authorization(db, &request.connection_id).unwrap();
        let attempt = |outcome| {
            let id = Uuid::new_v4().to_string();
            automatic::reserve(db, &auth, &id).unwrap();
            let mut attempt = empty_attempt(id, "test".into());
            attempt.receipt.outcome = outcome;
            automatic::settle(db, &request.connection_id, attempt.receipt()).unwrap();
        };
        let daemon_started = ms().unwrap();
        attempt(McpDiagnosticOutcome::Cancelled);
        assert_eq!(
            automatic::due(db, ms().unwrap(), daemon_started).unwrap(),
            vec![request.connection_id.clone()]
        );
        for delay in [30_000, 60_000] {
            let before = ms().unwrap();
            attempt(McpDiagnosticOutcome::TimedOut);
            assert!(automatic::due(db, before + delay - 1, daemon_started).unwrap().is_empty());
            assert_eq!(
                automatic::due(db, ms().unwrap() + delay, daemon_started).unwrap(),
                vec![request.connection_id.clone()]
            );
        }
        attempt(McpDiagnosticOutcome::TimedOut);
        let later = ms().unwrap() + 16 * 60_000;
        assert!(automatic::due(db, later, daemon_started).unwrap().is_empty());
        assert_eq!(
            automatic::due(db, later, later).unwrap(),
            vec![request.connection_id]
        );
    }

    #[test]
    fn managed_mcp_auto_preserves_unresolved_intent_and_rejects_source_drift() {
        let (mut fixture, request) = diagnostic_fixture_with_policy(Some(ManagedMcpDiagnosticPolicy::Automatic));
        let auth = automatic::get_authorization(&fixture.store.conn, &request.connection_id).unwrap();
        let executable = PathBuf::from(&auth.server.executable);
        write_executable(&executable, "#!/bin/sh\nexit 99\n");
        let mut worker = ManagedMcpDiagnosticWorker::default();
        worker.tick_automatic(&mut fixture.store, &fixture.runtime).unwrap();
        until(|| { worker.tick(&mut fixture.store).unwrap(); !worker.has_work() });
        let status = fixture.store.list_managed_mcp_profiles().unwrap().diagnostics.remove(0);
        assert_eq!(status.state, automatic::DiagnosticState::NeedsAuthorization);
        let receipt = fixture.store.get_managed_mcp_diagnostic(&status.diagnostic_id.unwrap()).unwrap().receipt.unwrap();
        assert_eq!(receipt.direct_child, McpDiagnosticExit::NotStarted);

        // Exercise the process-exit boundary after durable admission, before
        // a subsequent daemon can join the original child or collect a result.
        let connection = fixture.store.get_connection(&request.connection_id).unwrap();
        let pending = automatic_pending(auth, &connection, ms().unwrap()).unwrap();
        admit(&mut fixture.store, &pending, || Ok(())).unwrap();
        let id = pending.review.diagnostic_id;
        let mut reopened_worker = ManagedMcpDiagnosticWorker::default();
        reopened_worker.tick_automatic(&mut fixture.store, &fixture.runtime).unwrap();
        assert!(!reopened_worker.has_work());
        let pending_status = fixture.store.list_managed_mcp_profiles().unwrap().diagnostics.remove(0);
        assert_eq!(pending_status.state, automatic::DiagnosticState::OutcomeUnknown);
        assert_eq!(pending_status.diagnostic_id.as_deref(), Some(id.as_str()));
    }

}
