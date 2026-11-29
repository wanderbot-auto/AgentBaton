//! Versioned, authenticated local IPC. No TCP listener, shell, SQL, or arbitrary file API.
use crate::{
    client_recovery_journal::{ClientRecoveryJournal, TaskMessageIntent},
    conversations::ConversationSupervisor,
    sessions::Supervisor,
    storage::Store,
    CoreError, Result,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc,
    },
    time::{Duration, Instant},
};
use uuid::Uuid;
#[cfg(debug_assertions)]
#[path = "goal_runtime_diagnostics.rs"]
pub(crate) mod goal_diagnostics;

#[path = "task_workspace_binding_ipc.rs"]
mod task_binding_wire;

#[path = "host_registry_ipc.rs"]
mod host_registry_wire;

pub const API_VERSION: u32 = 1;
const MAX_FRAME: u64 = 1_048_576;
const MAX_REPLY_FRAME: u64 = 32 * MAX_FRAME;
const REPLY_LIMIT_MESSAGE: &str = "Response exceeds local IPC limit; request a smaller batch";
const WRITE_REPLY_LIMIT_MESSAGE: &str = "Local IPC response exceeds its frame limit";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    api_version: u32,
    request_id: String,
    token: String,
    method: String,
    #[serde(default)]
    params: Value,
    expected_revision: Option<u64>,
    idempotency_key: Option<String>,
}
pub(crate) fn factory_history_query(
    raw: &str,
    token: &str,
) -> Result<Option<(String, crate::factory::FactoryHistoryQuery)>> {
    let request: Request = match serde_json::from_str(raw) {
        Ok(request) => request,
        Err(_) => return Ok(None),
    };
    if request.token != token
        || request.api_version != API_VERSION
        || request.request_id.is_empty()
        || request.request_id.len() > 128
    {
        return Ok(None);
    }
    if !matches!(
        request.method.as_str(),
        "factory_child_goals.get" | "factory_child_goals.list"
    ) {
        return Ok(None);
    }
    // Preserve the original two dispatch arms' None-only read envelope.
    if request.expected_revision.is_some() || request.idempotency_key.is_some() {
        return Err(invalid());
    }
    let query = params(request.params)?;
    let query = if request.method == "factory_child_goals.get" {
        crate::factory::FactoryHistoryQuery::Get(query)
    } else {
        crate::factory::FactoryHistoryQuery::List(query)
    };
    Ok(Some((request.request_id, query)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalScopeId {
    scope_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    goal: String,
    #[serde(default = "default_project")]
    project_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportProject {
    path: String,
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DataPreviewId {
    preview_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DataCreationId {
    creation_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectId {
    project_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReassociateProject {
    project_id: String,
    path: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateWorkspace {
    project_id: String,
    expected_head: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegisterConnection {
    name: String,
    provider: String,
    executable: String,
    #[serde(default)]
    arguments: Vec<String>,
    #[serde(default)]
    configuration_source: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateGrant {
    project_id: String,
    workspace_id: String,
    connection_id: String,
    max_attempts: u32,
    max_concurrency: u32,
    max_duration_ms: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantId {
    grant_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposalId {
    proposal_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ValidationTaskId {
    task_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ValidationPolicyId {
    policy_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateConversation {
    project_id: String,
    title: String,
    workspace_id: String,
    connection_id: String,
    grant_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConversationId {
    conversation_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendConversation {
    conversation_id: String,
    text: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CreateSession {
    task_id: String,
    workspace_id: String,
    connection_id: String,
    grant_id: String,
    #[serde(default)]
    require_enforcement: Option<RequiredEnforcement>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RequiredEnforcement {
    #[serde(default)]
    filesystem: bool,
    #[serde(default)]
    network: bool,
    #[serde(default)]
    identity: bool,
    #[serde(default)]
    configuration: bool,
}
impl CreateSession {
    fn verify_required_enforcement(&self, store: &Store) -> Result<()> {
        if let Some(required) = &self.require_enforcement {
            let grant = store.get_grant(&self.grant_id)?;
            crate::policy::require_enforcement(
                &grant,
                required.filesystem,
                required.network,
                required.identity,
            )?;
            if required.configuration {
                return Err(CoreError::new(
                    "ENFORCEMENT_UNAVAILABLE",
                    "Native configuration isolation has not been verified",
                ));
            }
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionId {
    session_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SendSession {
    session_id: String,
    text: String,
}
fn default_project() -> String {
    "local".into()
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskId {
    task_id: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Events {
    #[serde(default)]
    cursor: u64,
    #[serde(default = "default_limit")]
    limit: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskPage {
    before: Option<String>,
    #[serde(default = "default_limit")]
    limit: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskHistory {
    task_id: String,
    before: Option<u64>,
    after: Option<u64>,
    #[serde(default = "default_limit")]
    limit: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionHistory {
    task_id: String,
    session_id: String,
    before: Option<u64>,
    #[serde(default = "default_limit")]
    limit: u32,
}
fn default_limit() -> u32 {
    100
}
fn invalid() -> CoreError {
    CoreError::new("INVALID_REQUEST", "Malformed request or unknown fields")
}
fn params<T: for<'de> Deserialize<'de>>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| invalid())
}
fn background_read(
    request: &Request,
    token: &str,
    store: &Store,
    identity: &crate::background_status::BackgroundIdentity,
    owned_provider_workers: bool,
) -> Result<Value> {
    if request.token != token {
        return Err(CoreError::new(
            "AUTH_REQUIRED",
            "Local authentication failed",
        ));
    }
    if request.api_version != API_VERSION {
        return Err(CoreError::new(
            "VERSION_UNSUPPORTED",
            "Unsupported local API version",
        ));
    }
    if request.method != "system.background"
        || request.request_id.is_empty()
        || request.request_id.len() > 128
        || request.expected_revision.is_some()
        || request.idempotency_key.is_some()
    {
        return Err(invalid());
    }
    empty(&request.params)?;
    Ok(json!(identity.read(store, owned_provider_workers)?))
}

fn empty(v: &Value) -> Result<()> {
    if v.as_object().is_some_and(|o| o.is_empty()) || v.is_null() {
        Ok(())
    } else {
        Err(invalid())
    }
}

pub fn default_runtime_dir() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("BATON_RUNTIME_DIR") {
        return Ok(path.into());
    }
    let home = std::env::var_os("HOME").ok_or_else(|| {
        CoreError::new("INVALID_REQUEST", "HOME or BATON_RUNTIME_DIR is required")
    })?;
    #[cfg(target_os = "macos")]
    {
        Ok(PathBuf::from(home).join("Library/Application Support/dev.agentbaton/runtime"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home).join(".local/share"));
        Ok(data.join("agentbaton/runtime"))
    }
}
fn no_symlinks(path: &Path) -> Result<()> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(CoreError::new(
            "PERMISSION_DENIED",
            "Runtime paths must be absolute and contain no parent traversal",
        ));
    }
    let mut prefix = PathBuf::new();
    for component in path.components() {
        prefix.push(component);
        match fs::symlink_metadata(&prefix) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(CoreError::new(
                    "PERMISSION_DENIED",
                    "Runtime paths must not contain symbolic links",
                ))
            }
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(CoreError::new(
                    "PERMISSION_DENIED",
                    "Runtime path is inaccessible",
                ))
            }
            _ => {}
        }
    }
    Ok(())
}
fn check_private(path: &Path, directory: bool) -> Result<()> {
    no_symlinks(path)?;
    let m = fs::symlink_metadata(path).map_err(|_| {
        CoreError::new(
            "PERMISSION_DENIED",
            "Runtime state is missing or inaccessible",
        )
    })?;
    if m.uid() != rustix::process::geteuid().as_raw()
        || m.mode() & 0o077 != 0
        || (directory && !m.is_dir())
        || (!directory && !m.is_file())
    {
        return Err(CoreError::new("PERMISSION_DENIED","Runtime state must be owned by this user and private; existing permissions were not changed"));
    }
    Ok(())
}
fn ensure_runtime(path: &Path) -> Result<()> {
    no_symlinks(path)?;
    if !path.exists() {
        let parent = path.parent().ok_or_else(invalid)?;
        fs::create_dir_all(parent)
            .map_err(|_| CoreError::new("PERMISSION_DENIED", "Cannot create runtime parent"))?;
        let mut builder = fs::DirBuilder::new();
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700).create(path).map_err(|_| {
            CoreError::new(
                "PERMISSION_DENIED",
                "Cannot create private runtime directory",
            )
        })?;
    }
    check_private(path, true)
}
fn private_file(path: &Path) -> Result<File> {
    no_symlinks(path)?;
    if path.exists() {
        check_private(path, false)?;
    }
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)
        .map_err(|_| CoreError::new("PERMISSION_DENIED", "Cannot open private runtime state"))
}
// Only the owned automatic Goal lane receives this non-serializable envelope.
// Socket and Factory callers retain the original JSON Value byte-for-byte.
pub(crate) struct GoalAdvanceReply {
    wire: Value,
    admission: Option<crate::goal_store::GoalAdmissionObservation>,
}
impl GoalAdvanceReply {
    pub(crate) fn new(
        wire: Value,
        admission: Option<crate::goal_store::GoalAdmissionObservation>,
    ) -> Self {
        Self { wire, admission }
    }
    pub(crate) fn into_parts(self) -> (Value, Option<crate::goal_store::GoalAdmissionObservation>) {
        (self.wire, self.admission)
    }
}
pub(crate) enum ReadyReply {
    Wire(SyncSender<Value>),
    Goal(SyncSender<GoalAdvanceReply>),
}
impl ReadyReply {
    // Existing delayed-frame tests use blocking SyncSender::send. Preserve
    // its wait/disconnect behavior; the plain wire carries no observation.
    #[cfg(test)]
    pub(crate) fn send(&self, wire: Value) -> std::result::Result<(), mpsc::SendError<Value>> {
        match self {
            Self::Wire(sender) => sender.send(wire),
            Self::Goal(sender) => sender
                .send(GoalAdvanceReply::new(wire, None))
                .map_err(|mpsc::SendError(reply)| mpsc::SendError(reply.wire)),
        }
    }
    pub(crate) fn try_send(
        &self,
        wire: Value,
    ) -> std::result::Result<(), mpsc::TrySendError<Value>> {
        self.try_send_observed(GoalAdvanceReply::new(wire, None))
    }
    pub(crate) fn try_send_observed(
        &self,
        reply: GoalAdvanceReply,
    ) -> std::result::Result<(), mpsc::TrySendError<Value>> {
        match self {
            Self::Wire(sender) => sender.try_send(reply.wire),
            Self::Goal(sender) => sender.try_send(reply).map_err(|error| match error {
                mpsc::TrySendError::Full(reply) => mpsc::TrySendError::Full(reply.wire),
                mpsc::TrySendError::Disconnected(reply) => {
                    mpsc::TrySendError::Disconnected(reply.wire)
                }
            }),
        }
    }
}

// Preserve the original recorded-intent recovery reference and all error fields.
// The optional observation remains a same-reply Rust value, never a wire token.
pub(crate) fn recorded_goal_dispatch_error(
    run_id: &str,
    receipt: &Value,
    mut error: CoreError,
    admission: &mut Option<crate::goal_store::GoalAdmissionObservation>,
) -> CoreError {
    *admission = crate::goal_store::GoalAdmissionObservation::capture(run_id, &error);
    if error.side_effect_state == "not_started" {
        error.side_effect_state = "confirmed".into();
    }
    error.details_ref = receipt["intent_id"]
        .as_str()
        .map(|id| format!("recorded-goal-advance:{id}"));
    error
}

pub(crate) struct ReadyRequest {
    pub(crate) raw: String,
    pub(crate) reply: ReadyReply,
    pub(crate) deadline: Instant,
    pub(crate) factory_dispatch: Option<crate::factory::FactoryDispatchTicket>,
}
// A single turn owns at most the existing FIFO head while Factory/Goal ticks
// run. This is request custody, not cached data or authority. An early Owner
// read consumes one of the same sixteen admissions as the later drain.
struct ReadyTurn {
    head: Option<ReadyRequest>,
    served: usize,
}
impl ReadyTurn {
    fn queue_head(ready: &Receiver<ReadyRequest>, token: &str) -> (Self, Option<ReadyRequest>) {
        match ready.try_recv() {
            Ok(job) if queued_owner_factory_run_read(&job, token) => (
                Self {
                    head: None,
                    served: 1,
                },
                Some(job),
            ),
            head => (
                Self {
                    head: head.ok(),
                    served: 0,
                },
                None,
            ),
        }
    }
    fn next(&mut self, ready: &Receiver<ReadyRequest>) -> Option<ReadyRequest> {
        if self.served == 16 {
            return None;
        }
        let job = self.head.take().or_else(|| ready.try_recv().ok())?;
        self.served += 1;
        Some(job)
    }
}
fn queued_owner_factory_run_read(job: &ReadyRequest, token: &str) -> bool {
    #[derive(Deserialize)]
    struct TypedScopeEnvelope {
        params: FactoryScopeId,
    }
    if job.factory_dispatch.is_some() {
        return false;
    }
    let Ok(request) = serde_json::from_str::<Request>(&job.raw) else {
        return false;
    };
    request.api_version == API_VERSION
        && request.token == token
        && !request.request_id.is_empty()
        && request.request_id.len() <= 128
        && request.method == "factory_runs.get"
        && request.expected_revision.is_none()
        && request.idempotency_key.is_none()
        // Parse the original bytes: going through Value would erase duplicate
        // scope_id keys before the closed typed params can reject them.
        && serde_json::from_str::<TypedScopeEnvelope>(&job.raw)
            .map(|envelope| envelope.params)
            .is_ok()
}
fn configure_accepted_stream(stream: &UnixStream) -> std::io::Result<()> {
    // BSD/Darwin can inherit O_NONBLOCK from the listener. Deadline-based frame
    // IO requires a blocking accepted descriptor; do not depend on accept flags.
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))
}

#[derive(Deserialize)]
struct RequestHeader {
    method: String,
    idempotency_key: Option<String>,
}

fn socket_worker(mut stream: UnixStream, requests: SyncSender<ReadyRequest>) {
    if configure_accepted_stream(&stream).is_err() {
        return; // Configuration failure closes only this client worker.
    }
    let mut write_has_key = None;
    let response = match read_frame(&stream, MAX_FRAME) {
        Ok(raw) => {
            // Keep the original request semantics before handing it to the
            // actor. A response replaces the result and no longer has them.
            let header = serde_json::from_str::<RequestHeader>(&raw).ok();
            let is_write =
                !is_read_only_method(header.as_ref().map(|request| request.method.as_str()));
            let (reply, receive): (_, Receiver<Value>) = mpsc::sync_channel(1);
            let job = ReadyRequest {
                raw,
                reply: ReadyReply::Wire(reply),
                deadline: Instant::now() + Duration::from_secs(60),
                factory_dispatch: None,
            };
            if let Err(mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) =
                requests.try_send(job)
            {
                json!({
                    "request_id": response_request_id(&job.raw),
                    "error": CoreError::new("RESOURCE_LIMIT", "Local request queue is unavailable"),
                    "revision": 0,
                    "warnings": [],
                })
            } else {
                if is_write {
                    write_has_key = Some(
                        header
                            .and_then(|request| request.idempotency_key)
                            .is_some_and(|key| !key.is_empty()),
                    );
                }
                receive.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| {
                    json!({"request_id":null,"error":CoreError::transport(),"revision":0,"warnings":[]})
                })
            }
        }
        Err(error) => json!({"request_id":null,"error":error,"revision":0,"warnings":[]}),
    };
    if let Ok(mut output) = serde_json::to_vec(&response) {
        if output.len() as u64 >= MAX_REPLY_FRAME {
            let error = if let Some(has_key) = write_has_key {
                unverified_write_reply(
                    CoreError::new("RESOURCE_LIMIT", WRITE_REPLY_LIMIT_MESSAGE),
                    has_key,
                )
            } else {
                CoreError::new("RESOURCE_LIMIT", REPLY_LIMIT_MESSAGE)
            };
            output = serde_json::to_vec(&json!({
                "request_id": response["request_id"],
                "error": error,
                "revision": 0,
                "warnings": [],
            }))
            .unwrap_or_default();
        }
        output.push(b'\n');
        let _ = stream.write_all(&output);
    }
}
struct FactoryQueueClock {
    queued_at: Instant,
    recovery_round: Option<u32>,
}
impl FactoryQueueClock {
    fn initial(queued_at: Instant) -> Self {
        Self {
            queued_at,
            recovery_round: None,
        }
    }
    fn record_recovery(
        clocks: &mut std::collections::HashMap<String, Self>,
        task: String,
        round: u32,
        queued_at: Instant,
    ) {
        let current = clocks.entry(task).or_insert_with(|| Self {
            queued_at,
            recovery_round: Some(round),
        });
        if current.recovery_round.is_none_or(|old| round > old) {
            *current = Self {
                queued_at,
                recovery_round: Some(round),
            };
        }
    }
}

pub struct Daemon {
    background_identity: crate::background_status::BackgroundIdentity,
    listener: UnixListener,
    store: Store,
    history_workers: crate::factory::FactoryHistoryWorkers,
    token: String,
    _lock: File,
    socket: PathBuf,
    managed_root: PathBuf,
    supervisor: Supervisor,
    conversations: ConversationSupervisor,
    command_workers: crate::command_workers::CommandWorkers,
    data_workers: crate::data_workspace_workers::DataWorkspaceWorkers,
    goal_pending: Option<(String, Receiver<GoalAdvanceReply>)>,
    factory_queue_clocks: std::collections::HashMap<String, FactoryQueueClock>,
    factory_pending: Option<(String, Receiver<Value>)>,
    factory_fatal_error: Option<CoreError>,
    graph_workers: crate::goal_store::GraphWorkers,
    integration_workers: crate::integration::IntegrationWorkers,
}
impl Daemon {
    fn has_provider_workers(&self) -> bool {
        self.supervisor.has_workers() || self.conversations.has_workers()
    }
    pub fn bind(runtime_dir: &Path) -> Result<Self> {
        ensure_runtime(runtime_dir)?;
        let data_workers = crate::data_workspace_workers::DataWorkspaceWorkers::new(runtime_dir)?;
        let lock = private_file(&runtime_dir.join("writer.lock"))?;
        FileExt::try_lock_exclusive(&lock)
            .map_err(|_| CoreError::new("WORKSPACE_BUSY", "A daemon already owns this runtime"))?;
        let db = runtime_dir.join("baton.sqlite3");
        // Closing another fd for this inode after SQLite opens can release process-scoped
        // POSIX locks. Finish permission preparation before SQLite owns any connection.
        drop(private_file(&db)?);
        let store = Store::open(&db)?;
        let background_identity = crate::background_status::BackgroundIdentity::after_store_open()?;
        let managed_root = runtime_dir.join("workspaces");
        ensure_runtime(&managed_root)?;
        let socket = runtime_dir.join("batond.sock");
        if socket.exists() {
            let meta = fs::symlink_metadata(&socket)
                .map_err(|_| CoreError::new("PERMISSION_DENIED", "Cannot inspect old socket"))?;
            use std::os::unix::fs::FileTypeExt;
            if !meta.file_type().is_socket() {
                return Err(CoreError::new(
                    "PERMISSION_DENIED",
                    "Socket path contains an unexpected file",
                ));
            }
            fs::remove_file(&socket)
                .map_err(|_| CoreError::new("PERMISSION_DENIED", "Cannot remove stale socket"))?;
        }
        let listener = UnixListener::bind(&socket)
            .map_err(|_| CoreError::new("INTERNAL_ERROR", "Cannot bind private daemon socket"))?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))
            .map_err(|_| CoreError::new("PERMISSION_DENIED", "Cannot secure socket"))?;
        listener
            .set_nonblocking(true)
            .map_err(|_| CoreError::new("INTERNAL_ERROR", "Cannot configure socket"))?;
        let token = Uuid::new_v4().to_string() + &Uuid::new_v4().to_string();
        let mut token_file = private_file(&runtime_dir.join("session.token"))?;
        token_file
            .set_len(0)
            .map_err(|_| CoreError::new("INTERNAL_ERROR", "Cannot initialize authentication"))?;
        token_file
            .write_all(token.as_bytes())
            .and_then(|()| token_file.sync_all())
            .map_err(|_| CoreError::new("INTERNAL_ERROR", "Cannot initialize authentication"))?;
        Ok(Self {
            background_identity,
            listener,
            store,
            history_workers: Default::default(),
            token,
            _lock: lock,
            socket,
            managed_root,
            supervisor: Supervisor::new(runtime_dir),
            conversations: ConversationSupervisor::new(runtime_dir),
            command_workers: Default::default(),
            data_workers,
            goal_pending: None,
            factory_queue_clocks: Default::default(),
            factory_pending: None,
            factory_fatal_error: None,
            graph_workers: Default::default(),
            integration_workers: Default::default(),
        })
    }
    pub fn run(mut self, stop: Arc<AtomicBool>) -> Result<()> {
        #[cfg(debug_assertions)]
        let _diagnostic_flush = goal_diagnostics::FlushOnDrop::enter();
        #[cfg(debug_assertions)]
        self.trace_goal_stage("actor_run_enter", None, 0, None);
        let (requests, ready) = mpsc::sync_channel::<ReadyRequest>(16);
        let mut readers: Vec<std::thread::JoinHandle<()>> = vec![];
        while !stop.load(Ordering::Relaxed) {
            self.supervisor.tick(&mut self.store)?;
            self.conversations.tick(&mut self.store)?;
            // A terminal owned Goal turn committed by this outer service pass
            // must reach the original fresh stop policy before expensive ticks.
            // This hint selects no new work and is never a stop/join receipt.
            self.service_hinted_goal_stops()?;
            self.graph_workers.tick(&mut self.store)?;
            self.command_workers.tick(&mut self.store)?;
            self.data_workers.tick(&mut self.store)?;
            self.finish_data_admission();
            self.history_workers.poll(&self.store);
            self.finish_integration_read();
            if let Some(error) = self.factory_fatal_error.take() {
                return Err(error);
            }
            // A ready proof or finished integration stage need not wait behind
            // full Factory/Goal frontier scans for admission or join.
            // This keeps the existing supervisor/owned-worker pass above and
            // runs all ordinary stage checks; no armed-policy scan occurs here.
            self.integration_workers.tick_ready_stage(&mut self.store)?;
            // Inspect only the FIFO head after the original worker/fatal pass.
            // Other methods retain their position until the original drain.
            let (mut turn, early_read) = ReadyTurn::queue_head(&ready, &self.token);
            if let Some(job) = early_read {
                self.handle_ready_request(job);
                self.service_after_early_owner_read()?;
            }
            #[cfg(debug_assertions)]
            let factory_clock = Instant::now();
            #[cfg(debug_assertions)]
            self.trace_goal_stage("factory_tick_begin", None, 0, None);
            self.tick_factory()?;
            #[cfg(debug_assertions)]
            self.trace_goal_stage("factory_tick_end", Some(factory_clock.elapsed()), 0, None);
            // Factory dispatch can retain a fatal error while returning Ok.
            // Propagate it before any newly prioritized completion/continuation.
            if let Some(error) = self.factory_fatal_error.take() {
                return Err(error);
            }
            // The original worker may have a proof or completion ready after Factory work.
            self.integration_workers.tick_ready_stage(&mut self.store)?;
            #[cfg(debug_assertions)]
            let goal_clock = Instant::now();
            #[cfg(debug_assertions)]
            self.trace_goal_stage("goal_tick_begin", None, 0, None);
            self.tick_goals()?;
            #[cfg(debug_assertions)]
            self.trace_goal_stage("goal_tick_end", Some(goal_clock.elapsed()), 0, None);
            self.tick_integrations()?;
            while let Some(job) = turn.next(&ready) {
                self.handle_ready_request(job);
                self.service_after_ready_request()?;
                self.finish_integration_read();
                self.tick_integrations()?;
            }
            readers.retain(|reader| !reader.is_finished());
            match self.listener.accept() {
                Ok((stream, _)) if readers.len() < 8 => {
                    let sender = requests.clone();
                    if let Ok(reader) = std::thread::Builder::new()
                        .name("baton-local-client".into())
                        .spawn(move || socket_worker(stream, sender))
                    {
                        readers.push(reader);
                    }
                }
                Ok((stream, _)) => drop(stream),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Err(_) => return Err(CoreError::new("INTERNAL_ERROR", "Daemon socket failed")),
            }
        }
        drop(ready);
        drop(requests);
        self.history_workers.cancel_owned();
        self.integration_workers.stop_reads();
        if let Some((job, result)) = self.integration_workers.join_reads() {
            // Shutdown consumes the original worker and proof without admitting
            // a late mutation, even if its readonly observation completed first.
            drop(result);
            let _ = job.reply.try_send(self.ready_error(
                &job.raw,
                CoreError::new(
                    "CANCEL_REQUESTED",
                    "Daemon stopped before integration read admission",
                ),
            ));
        }
        if let Some((job, result)) = self.integration_workers.join_targets() {
            drop(result);
            let _ = job.reply.try_send(self.ready_error(
                &job.raw,
                CoreError::new(
                    "CANCEL_REQUESTED",
                    "Daemon stopped before integration targets observation admission",
                ),
            ));
        }
        self.integration_workers.shutdown_stages(&mut self.store)?;
        self.data_workers.shutdown(&mut self.store)?;
        self.command_workers.shutdown(&mut self.store)?;
        self.supervisor.shutdown(&mut self.store)?;
        self.conversations.shutdown(&mut self.store)?;
        self.graph_workers.shutdown(&mut self.store)?;
        self.history_workers.reap_owned_workers();
        self.history_workers.release_database(&self.store);
        for reader in readers {
            let _ = reader.join();
        }
        Ok(())
    }
    fn service_after_early_owner_read(&mut self) -> Result<()> {
        self.service_after_ready_request()?;
        // The same worker service can retain a fatal Factory error.
        // Propagate it before doing any further Factory/Goal work.
        if let Some(error) = self.factory_fatal_error.take() {
            return Err(error);
        }
        Ok(())
    }
    fn service_after_ready_request(&mut self) -> Result<()> {
        self.supervisor.tick(&mut self.store)?;
        self.conversations.tick(&mut self.store)?;
        // A committed owned Goal terminal turn may need its original
        // stop-only policy now; this never selects or admits new work.
        self.service_hinted_goal_stops()?;
        // Service owned workers and newly queued captures immediately.
        // Idle frontier reconciliation remains in the full outer pass;
        // this wake-up hint does not replace any admission checks.
        if self.graph_workers.has_workers() || !self.store.graph_capture_clocks.is_empty() {
            self.graph_workers.tick(&mut self.store)?;
        }
        self.command_workers.tick(&mut self.store)?;
        self.data_workers.tick(&mut self.store)?;
        self.finish_data_admission();
        self.history_workers.poll(&self.store);
        Ok(())
    }
    #[cfg(test)]
    fn handle(&mut self, raw: &str) -> Value {
        self.handle_observed(raw).wire
    }
    fn handle_observed(&mut self, raw: &str) -> GoalAdvanceReply {
        #[cfg(debug_assertions)]
        let diagnostic_clock = Instant::now();
        let request = serde_json::from_str::<Request>(raw);
        let id = request.as_ref().ok().map(|r| r.request_id.clone());
        let authenticated = request.as_ref().is_ok_and(|r| r.token == self.token);
        let mut admission = None;
        let result = request.map_err(|_| invalid()).and_then(|r| {
            if r.token == self.token && r.method == "workspace_open.context" {
                crate::workspace_open::validate_workspace_open_frame(raw)?;
            }
            self.dispatch(r, &mut admission)
        });
        let revision = if authenticated {
            self.store.sequence().unwrap_or(0)
        } else {
            0
        };
        let response = match result {
            Ok(value) => json!({"request_id":id,"result":value,"revision":revision,"warnings":[]}),
            Err(error) => json!({"request_id":id,"error":error,"revision":revision,"warnings":[]}),
        };
        #[cfg(debug_assertions)]
        self.trace_goal_stage(
            "request_handled",
            Some(diagnostic_clock.elapsed()),
            goal_diagnostics::method_tag(raw),
            response["error"]["code"].as_str(),
        );
        GoalAdvanceReply::new(response, admission)
    }
    fn dispatch(
        &mut self,
        r: Request,
        admission: &mut Option<crate::goal_store::GoalAdmissionObservation>,
    ) -> Result<Value> {
        if r.token != self.token {
            return Err(CoreError::new(
                "AUTH_REQUIRED",
                "Local authentication failed",
            ));
        }
        if r.api_version != API_VERSION {
            return Err(CoreError::new(
                "VERSION_UNSUPPORTED",
                "Unsupported local API version",
            ));
        }
        if r.request_id.is_empty() || r.request_id.len() > 128 {
            return Err(invalid());
        }
        if (self.has_provider_workers()
            || self.command_workers.has_workers()
            || self.data_workers.has_workers()
            || self.graph_workers.has_workers())
            && matches!(
                r.method.as_str(),
                "projects.import"
                    | "projects.reassociate"
                    | "workspaces.create"
                    | "workspaces.prepare_task_git"
                    | "connections.propose"
                    | "connections.inspect"
                    | "connections.reprobe.propose"
                    | "managed_mcps.preview"
                    | "managed_mcps.propose"
                    | "managed_skills.preview"
                    | "managed_skills.propose"
                    | "grants.propose"
                    | "goal_scopes.propose"
                    | "goal_plans.draft"
                    | "goal_plans.draft_multi"
                    | "goal_plans.advice_context"
                    | "goal_plans.advice_import"
                    | "goal_planning.prepare"
                    | "goal_planning.start"
                    | "factory_scopes.propose"
                    | "factory_runs.start"
                    | "approvals.finalize"
                    | "sessions.create"
                    | "tasks.start"
                    | "conversations.create"
                    | "command_validation_policies.propose"
            )
        {
            let replay=match r.method.as_str(){
                "factory_runs.start"=>{let p:FactoryScopeId=params(r.params.clone())?;self.store.factory_start_replay(&p.scope_id,r.expected_revision.ok_or_else(invalid)?,r.idempotency_key.as_deref().ok_or_else(invalid)?)?.is_some()},

                "goal_planning.start"=>{let p:crate::goal_store::GoalPlanningStartRequest=params(r.params.clone())?;match r.idempotency_key.as_deref(){Some(key)=>self.store.goal_planning_start_replay(&p,key)?.is_some(),None=>false}},
                "conversations.create"=> match r.idempotency_key.as_deref() { Some(key) => self.store.conversation_create_replay(r.params["project_id"].as_str().unwrap_or(""),key)?, None => false },
                "tasks.start" => {
                    let p: CreateSession = params(r.params.clone())?;
                    self.store.has_task_start(&p.task_id)?
                }
                "sessions.create"=>r.idempotency_key.as_ref().is_some_and(|key|self.store.conn.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE task_id=?1 AND idempotency_key=?2)",rusqlite::params![r.params["task_id"].as_str().unwrap_or(""),key],|row|row.get::<_,bool>(0)).unwrap_or(false)),
                "approvals.finalize"=>self.store.conn.query_row("SELECT result IS NOT NULL FROM approval_proposals WHERE id=?1",[r.params["proposal_id"].as_str().unwrap_or("")],|row|row.get::<_,bool>(0)).unwrap_or(false),
                _=>false,
            };
            let fixed_goal_execution = r.method == "approvals.finalize"
                && self.store.pending_goal_execution_approval(
                    r.params["proposal_id"].as_str().unwrap_or(""),
                )?;
            let fixed_project_config = r.method == "approvals.finalize"
                && self
                    .store
                    .is_project_config_proposal(r.params["proposal_id"].as_str().unwrap_or(""))?;
            if !replay && !fixed_goal_execution && !fixed_project_config {
                return Err(CoreError::new("WORKSPACE_BUSY","Stop active sessions before adding projects, workspaces, connections, grants or sessions. Concurrent setup is not yet supported"));
            }
        }
        match r.method.as_str() {
            "hosts.register" => host_registry_wire::register(&mut self.store, &r),
            "hosts.find_registration" => host_registry_wire::find_registration(&mut self.store, &r),
            "hosts.get" => host_registry_wire::get(&mut self.store, &r),
            "hosts.list" => host_registry_wire::list(&mut self.store, &r),
            "data_workspace_previews.start" => {
                let selection:crate::data_workspaces::DataWorkspaceSelection=params(r.params)?;
                Ok(json!(self.data_workers.preview(&mut self.store,&selection,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))
            }
            "data_workspace_previews.get" => {let p:DataPreviewId=params(r.params)?;Ok(json!(self.store.get_data_workspace_preview(&p.preview_id)?))}
            "data_workspace_previews.list" => {let p:ProjectId=params(r.params)?;Ok(json!(self.store.list_data_workspace_previews(&p.project_id)?))}
            "data_workspace_previews.cancel" => {let p:DataPreviewId=params(r.params)?;let record=self.store.cancel_data_workspace_preview(&p.preview_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;self.data_workers.cancel(&p.preview_id);Ok(json!(record))}
            "data_workspaces.propose" => {let p:DataPreviewId=params(r.params)?;Ok(json!(self.store.propose_data_workspace(&p.preview_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?,&self.managed_root)?))}
            "data_workspaces.get" => {let p:DataCreationId=params(r.params)?;Ok(json!(self.store.get_data_workspace_creation(&p.creation_id)?))}
            "data_workspaces.list" => {let p:ProjectId=params(r.params)?;Ok(json!(self.store.list_data_workspace_creations(&p.project_id)?))}
            "data_workspaces.cancel" => {let p:DataCreationId=params(r.params)?;let record=self.store.cancel_data_workspace_creation(&p.creation_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;self.data_workers.cancel(&p.creation_id);Ok(json!(record))}
            "data_workspaces.create" | "data_workspaces.approve" => Err(CoreError::new("AUTH_REQUIRED","A server-fixed preview and native data_workspace owner confirmation are required before copying")),
            "goal_node_approvals.propose"=>{let p:crate::goal_store::GraphNodeApprovalSelection=params(r.params)?;Ok(json!(self.store.propose_goal_node_acceptance(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "approvals.decline"=>{let p:ProposalId=params(r.params)?;self.store.decide_goal_node(&p.proposal_id,r.expected_revision.ok_or_else(invalid)?,false)}
            "goal_graph_runs.cancel"=>{let p:GoalRunId=params(r.params)?;let (receipt,stops)=self.store.cancel_goal_graph_with_stops(&p.run_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;for id in stops{self.supervisor.cancel(&id);}Ok(json!(receipt))}
            "goal_graph_runs.advance_plan"=>{let p:crate::goal_store::GoalPlanAdvance=params(r.params)?;Ok(json!(self.store.advance_goal_graph_plan(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "goal_graph_runs.propose"=>{let p:crate::goal_store::GraphRunSelection=params(r.params)?;Ok(json!(self.store.propose_goal_graph_run(&p,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "goal_graph_runs.get"=>{let p:GoalRunId=params(r.params)?;Ok(json!(self.store.goal_graph_details(&p.run_id)?))}
            "goal_graph_runs.list"=>{let p:TaskId=params(r.params)?;Ok(json!(self.store.list_goal_graph_runs(&p.task_id)?))}
            "goal_runs.propose"=>{let p:crate::goal_store::GoalRunSelection=params(r.params)?;Ok(json!(self.store.propose_goal_run(&p,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "goal_runs.get"=>{let p:GoalRunId=params(r.params)?;self.store.goal_run_details(&p.run_id)}
            "goal_runs.list"=>{let p:TaskId=params(r.params)?;Ok(json!(self.store.list_goal_runs(&p.task_id)?))}
            "goal_runs.cancel"=>{let p:GoalRunId=params(r.params)?;let (run,stops)=self.store.cancel_goal_with_stops(&p.run_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;for id in stops {self.supervisor.cancel(&id);}Ok(json!(run))}
            "goal_runs.advance_plan"=>{let p:crate::goal_store::GoalPlanAdvance=params(r.params)?;Ok(json!(self.store.advance_goal_plan(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "goal_runs.dispatch" | "goal_graph_runs.dispatch"=>{
                let mut p:crate::goal_store::GoalRunDispatch=params(r.params)?;let revision=r.expected_revision.ok_or_else(invalid)?;let key=r.idempotency_key.ok_or_else(invalid)?;
                let (receipt,new)=if r.method=="goal_graph_runs.dispatch"{self.store.admit_goal_graph_advance(&p,revision,&key)?}else{self.store.admit_goal_advance(&p,revision,&key)?};if !new{return Ok(receipt);}
                p.expected_ledger_revision=self.store.sequence()?;
                let started=Instant::now();
                let action=(||->Result<()> {
                    if r.method=="goal_graph_runs.dispatch" {if let Some(prepared)=self.store.prepare_graph_validation(&p,revision)? {self.graph_workers.start_validation(&mut self.store,prepared)?;return Ok(());}}
                    if let Some(session)=self.store.goal_dispatch_session(&p,revision)? {
                        if let Err(error)=self.supervisor.launch(&mut self.store,&session.id){self.supervisor.record_local_launch_failure(&mut self.store,&session.id)?;self.store.settle_goal_worker(&session.id,u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),true,true)?;return Err(error);}
                        return Ok(());
                    }
                    if let Some((id,text))=self.store.goal_prompt(&p,revision)?{if let Err(error)=self.supervisor.send_goal(&mut self.store,&id,&text){self.store.record_turn_queue_failure(&id)?;self.supervisor.cancel(&id);return Err(error);}}Ok(())
                })();
                if let Err(error)=action {return Err(recorded_goal_dispatch_error(&p.run_id,&receipt,error,admission));}Ok(receipt)
            }
            "factory_runs.start" => {
                let p: FactoryScopeId = params(r.params)?;
                let revision=r.expected_revision.ok_or_else(invalid)?;
                let key=r.idempotency_key.ok_or_else(invalid)?;
                let replay=self.store.factory_start_replay(&p.scope_id,revision,&key)?.is_some();
                let run=self.store.start_factory_run(&p.scope_id,revision,&key)?;
                if !replay && run.state=="queued" {self.factory_queue_clocks.entry(run.root_task_id.clone()).or_insert_with(||FactoryQueueClock::initial(Instant::now()));}
                Ok(json!(run))
            }
            "factory_runs.get" => {
                let p: FactoryScopeId = params(r.params)?;
                Ok(json!(self.store.get_factory_run(&p.scope_id)?))
            }
            "factory_runs.cancel" => {
                let p: FactoryScopeId = params(r.params)?;
                let record=self.store.cancel_factory_run(&p.scope_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;
                self.data_workers.cancel_factory(&p.scope_id);
                Ok(json!(record))
            }
            "factory_scopes.propose"=>{let p:crate::factory::FactoryScopeSelection=params(r.params)?;let path=crate::factory::companion_path()?;Ok(json!(self.store.propose_factory_scope(&p,&r.idempotency_key.ok_or_else(invalid)?,&path)?))}
            "factory_child_plans.context"=>{if r.expected_revision.is_some()||r.idempotency_key.is_some(){return Err(invalid())}let p:crate::factory::FactoryChildPlanQuery=params(r.params)?;Ok(json!(self.store.factory_child_planning_context(&p)?))}
            "factory_child_plans.get"=>{if r.expected_revision.is_some()||r.idempotency_key.is_some(){return Err(invalid())}let p:crate::factory::FactoryChildPlanQuery=params(r.params)?;Ok(json!(self.store.get_factory_child_plan(&p)?))}
            "factory_child_plans.list"=>{if r.expected_revision.is_some()||r.idempotency_key.is_some(){return Err(invalid())}let p:crate::factory::FactoryChildPlanQuery=params(r.params)?;Ok(json!(self.store.list_factory_child_plans(&p)?))}
            "factory_child_plans.submit"=>{let p:crate::factory::FactoryChildPlanUpdate=params(r.params)?;Ok(json!(self.store.submit_factory_child_plan(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "factory_child_goals.start"=>{let p:crate::factory::FactoryChildGoalStart=params(r.params)?;Ok(json!(self.store.start_factory_child_goal(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "factory_child_goals.get"=>{if r.expected_revision.is_some()||r.idempotency_key.is_some(){return Err(invalid())}let p:crate::factory::FactoryChildGoalQuery=params(r.params)?;Ok(json!(self.store.get_factory_child_goal(&p)?))}
            "factory_child_goals.list"=>{if r.expected_revision.is_some()||r.idempotency_key.is_some(){return Err(invalid())}let p:crate::factory::FactoryChildGoalQuery=params(r.params)?;Ok(json!(self.store.list_factory_child_goals(&p)?))}
            "factory_child_goals.advance_plan"=>{let p:crate::factory::FactoryChildGoalAdvance=params(r.params)?;Ok(json!(self.store.advance_factory_child_goal(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))}
            "factory_child_goals.cancel"=>{let p:crate::factory::FactoryChildGoalCancel=params(r.params)?;let (receipt,stops)=self.store.cancel_factory_child_goal_with_stops(&p,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;for id in stops{self.supervisor.cancel(&id);}Ok(json!(receipt))}
            "factory_scopes.get"=>{let p:FactoryScopeId=params(r.params)?;Ok(json!(self.store.get_factory_scope(&p.scope_id)?))}
            "factory_scopes.list"=>{let p:FactoryRootTaskId=params(r.params)?;Ok(json!(self.store.list_factory_scopes(&p.root_task_id)?))}
            "factory_scopes.revoke"=>{let p:FactoryScopeId=params(r.params)?;let record=self.store.revoke_factory_scope(&p.scope_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?;self.data_workers.cancel_factory(&p.scope_id);Ok(json!(record))}
            "goal_scopes.propose" => {
                let selection:crate::goal_store::GoalScopeSelection=params(r.params)?;
                let key=r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.propose_goal_scope(&selection,&key)?))
            }
            "goal_scopes.list" => {let p:TaskId=params(r.params)?;Ok(json!(self.store.list_goal_scopes(&p.task_id)?))}
            "goal_scopes.get" => {let p:GoalScopeId=params(r.params)?;Ok(json!(self.store.get_goal_scope(&p.scope_id)?))}
            "goal_scopes.revoke" => {let p:GoalScopeId=params(r.params)?;let key=r.idempotency_key.ok_or_else(invalid)?;Ok(json!(self.store.revoke_goal_scope(&p.scope_id,r.expected_revision.ok_or_else(invalid)?,&key)?))}
            "goal_planning.prepare" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::goal_store::GoalPlanningPrepareRequest = params(r.params)?;
                Ok(json!(self.store.prepare_goal_planning(&p)?))
            }
            "goal_planning.start" => {
                let p: crate::goal_store::GoalPlanningStartRequest = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let (run, new) = self.store.start_goal_planning(&p, r.expected_revision.ok_or_else(invalid)?, &key)?;
                if !new { return Ok(json!(run)); }
                let recorded = |mut error: CoreError| {
                    // A durable start receipt already exists. Even a secondary
                    // settlement/read failure must preserve its retry identity.
                    error.side_effect_state = "confirmed".into();
                    error.details_ref = Some(format!("local-planning-recorded:{}", run.conversation_id));
                    error
                };
                if let Err(error) = self.conversations.launch(&mut self.store, &run.conversation_id) {
                    if let Err(settlement) = self.conversations.record_local_launch_failure(&mut self.store, &run.conversation_id) {
                        return Err(recorded(settlement));
                    }
                    return Err(recorded(error));
                }
                Ok(json!(self.store.get_goal_planning(&run.conversation_id).map_err(recorded)?))
            }
            "goal_planning.get" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::goal_store::GoalPlanningId = params(r.params)?;
                Ok(json!(self.store.get_goal_planning(&p.conversation_id)?))
            }
            "goal_planning.list" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::goal_store::GoalPlanningListRequest = params(r.params)?;
                Ok(json!(self.store.list_goal_planning(&p.task_id)?))
            }
            "goal_planning.cancel" => {
                let p: crate::goal_store::GoalPlanningId = params(r.params)?;
                let run = self.store.cancel_goal_planning(&p.conversation_id, r.expected_revision.ok_or_else(invalid)?, &r.idempotency_key.ok_or_else(invalid)?)?;
                self.conversations.cancel(&run.conversation_id);
                Ok(json!(run))
            }
            "goal_plans.advice_context" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let query: crate::goal_store::GoalPlanAdviceQuery = params(r.params)?;
                Ok(json!(self.store.goal_plan_advice_context(&query)?))
            }
            "goal_plans.advice_import" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let request: crate::goal_store::GoalPlanAdviceImportRequest = params(r.params)?;
                Ok(json!(self.store.import_goal_plan_advice(&request)?))
            }
            "goal_plans.draft_multi" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let request: crate::goal_store::GoalMultiPlanDraftRequest = params(r.params)?;
                Ok(json!(self.store.goal_multi_plan_draft(&request)?))
            }
            "goal_plans.draft" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let request: crate::goal_store::GoalPlanDraftRequest = params(r.params)?;
                Ok(json!(self.store.goal_plan_draft(&request)?))
            }
            "goal_plans.propose" | "goal_plans.revise" => {
                let p:crate::goal_store::GoalPlanRawSubmission=params(r.params)?;
                let key=r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.submit_goal_plan_json(&p,&key,r.expected_revision.ok_or_else(invalid)?)?))
            }
            "goal_plans.get" => {let p:GoalScopeId=params(r.params)?;Ok(json!(self.store.get_goal_plan(&p.scope_id)?))}
            "goal_plans.list" => {let p:GoalScopeId=params(r.params)?;Ok(json!(self.store.list_goal_plan_revisions(&p.scope_id)?))}
            "goal_plans.ready_preview" => {let p:GoalScopeId=params(r.params)?;Ok(json!(self.store.preview_goal_ready(&p.scope_id,r.expected_revision.ok_or_else(invalid)?)?))}
            "goal_scopes.approve" | "goal_plans.dispatch" | "goal_plans.reserve" | "goal_plans.accept" => Err(CoreError::new("AUTH_REQUIRED","Renderer approval flags, dispatch/reservation and Task acceptance are not Goal preview methods")),
            "managed_creations.get" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let marker: crate::client_recovery_journal::ClientRecoveryMarker=params(r.params)?;
                Ok(json!(self.store.managed_creation_outcome(&marker)?))
            }
            "managed_creations.status" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let binding: crate::client_recovery_journal::ManagedCreationBinding=params(r.params)?;
                Ok(json!(self.store.managed_creation_binding_outcome(&binding)?))
            }
            "managed_creations.abandon" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let marker: crate::client_recovery_journal::ClientRecoveryMarker=params(r.params)?;
                // No execution, Grant, budget reset or probe scheduling here.
                Ok(json!(self.store.abandon_managed_creation(&marker)?))
            }
            "managed_mcps.list" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                empty(&r.params)?;
                Ok(json!(self.store.list_managed_mcp_profiles()?))
            }
            "managed_mcps.preview" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedMcpRequest = params(r.params)?;
                Ok(json!(self.store.preview_managed_mcp(&p)?))
            }
            "managed_mcps.propose" => {
                if r.expected_revision.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedMcpSelection = params(r.params)?;
                Ok(json!(self.store.propose_managed_mcp(&p, &r.idempotency_key.ok_or_else(invalid)?)?))
            }
            "managed_mcps.find" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedMcpFind = params(r.params)?;
                Ok(json!(self.store.find_managed_mcp(&p)?))
            }
            "managed_mcps.get" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedMcpConnectionId = params(r.params)?;
                Ok(json!(self.store.get_managed_mcp_profile(&p.connection_id)?))
            }
            "managed_skills.list" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                empty(&r.params)?;
                Ok(json!(self.store.list_managed_skill_profiles()?))
            }
            "managed_skills.preview" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedSkillRequest = params(r.params)?;
                Ok(json!(self.store.preview_managed_skill(&p)?))
            }
            "managed_skills.propose" => {
                if r.expected_revision.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedSkillSelection = params(r.params)?;
                Ok(json!(self.store.propose_managed_skill(&p, &r.idempotency_key.ok_or_else(invalid)?)?))
            }
            "managed_skills.find" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedSkillFind = params(r.params)?;
                Ok(json!(self.store.find_managed_skill(&p)?))
            }
            "managed_skills.get" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ManagedSkillConnectionId = params(r.params)?;
                Ok(json!(self.store.get_managed_skill_profile(&p.connection_id)?))
            }
            "connections.inspect" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ConnectionInspectRequest = params(r.params)?;
                Ok(json!(self.store.inspect_connection(&p)?))
            }
            "connections.reprobe.propose" => {
                if r.expected_revision.is_some() { return Err(invalid()); }
                let p: crate::sessions::ConnectionInspectRequest = params(r.params)?;
                Ok(json!(self.store.propose_connection_probe(&p, &r.idempotency_key.ok_or_else(invalid)?)?))
            }
            "connections.probe.get" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ConnectionProbeId = params(r.params)?;
                Ok(json!(self.store.get_connection_probe(&p.attempt_id)?))
            }
            "connections.probe.find" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() { return Err(invalid()); }
                let p: crate::sessions::ConnectionProbeFind = params(r.params)?;
                Ok(json!(self.store.find_connection_probe(&p)?))
            }
            "connections.propose" => {
                let p: RegisterConnection = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.propose_connection_with_configuration(
                    &p.name,
                    &p.provider,
                    Path::new(&p.executable),
                    &p.arguments,
                    p.configuration_source.as_deref(),
                    &key
                )?))
            }
            "approvals.finalize" => {
                let p: ProposalId = params(r.params)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let already_confirmed = self.store.conn.query_row("SELECT result IS NOT NULL FROM approval_proposals WHERE id=?1",[&p.proposal_id],|row|row.get::<_,bool>(0)).unwrap_or(false);
                let result = self.store.finalize_proposal(&p.proposal_id, revision)?;
                if !already_confirmed && result.get("dataset_revision").is_some() && result.get("preview_id").is_some() {
                    if let Some(id)=result["id"].as_str() {
                        if let Err(mut error)=self.data_workers.copy(&mut self.store,id) {
                            // The native owner receipt and creation intent have
                            // committed, even when no filesystem worker started.
                            // Keep unknown when a later local write is uncertain.
                            if error.side_effect_state=="not_started" {error.side_effect_state="confirmed".into();}
                            error.details_ref=Some(format!("data-copy-intent:{id}"));
                            error.message=format!("{}; owner approval and copy intent are recorded. Read the existing creation; this does not confirm filesystem copy or Ready",error.message);
                            return Err(error);
                        }
                    }
                }
                if !already_confirmed && result.get("profile").is_some() && result.get("connection").is_some() {
                    let id = result["connection"]["id"].as_str().filter(|id| !id.is_empty()).ok_or_else(|| {
                        let mut error = CoreError::new("OUTCOME_UNKNOWN", "Managed connection was approved but its probe binding is unavailable; reconcile the original creation key");
                        error.side_effect_state = "confirmed".into();
                        error
                    })?;
                    if let Err(error) = self.supervisor.probe(&self.store, id) {
                        let mut error = self.store.record_initial_probe_not_started(id).err().unwrap_or(error);
                        if matches!(error.side_effect_state.as_str(), "none" | "not_started") { error.side_effect_state = "confirmed".into(); }
                        let label = if result["profile"].get("managed_mcp").is_some() { "managed-mcp" } else { "managed-skill" };
                        error.details_ref = Some(format!("{label}-connection-probe-not-scheduled:{id}"));
                        return Err(error);
                    }
                }
                if !already_confirmed && result.get("probe_attempt").is_some() {
                    let id = result["probe_attempt"]["id"].as_str().ok_or_else(invalid)?;
                    if let Err(mut error) = self.supervisor.probe_retry(&mut self.store, id) {
                        if matches!(error.side_effect_state.as_str(), "none" | "not_started") { error.side_effect_state = "confirmed".into(); }
                        error.details_ref = Some(format!("connection-probe-attempt:{id}"));
                        return Err(error);
                    }
                }
                if !already_confirmed && result.get("provider").is_some() {
                    if let Some(id) = result["id"].as_str() {
                        if let Err(error) = self.supervisor.probe(&self.store, id) {
                            // This error is before the probe thread is spawned.
                            // Preserve that exact no-start proof; a later retry
                            // needs its own Native approval, never replay.
                            let mut error = self.store.record_initial_probe_not_started(id).err().unwrap_or(error);
                            // The owner-approved connection and confirmation
                            // receipt already committed; only probe scheduling
                            // failed. Never report the approval as not started.
                            if matches!(error.side_effect_state.as_str(), "none" | "not_started") { error.side_effect_state = "confirmed".into(); }
                            error.details_ref =
                                Some(format!("connection-approved-probe-not-scheduled:{id}"));
                            error.message = format!(
                                "{}; connection approval is recorded, but its version probe was not scheduled. Reconcile using the same proposal and existing connection",
                                error.message
                            );
                            return Err(error);
                        }
                    }
                }
                Ok(result)
            }
            "integration_policies.propose"=>{
                let selection:crate::integration::IntegrationPolicySelection=params(r.params)?;
                if r.expected_revision.is_some_and(|v|v!=selection.expected_task_revision){return Err(CoreError::new("STALE_REVISION","Integration outer CAS differs from the Task selection"));}
                let key=r.idempotency_key.ok_or_else(invalid)?;
                self.store.integration_proposal_replay(&selection,&key)?.map(|p|json!(p)).ok_or_else(||CoreError::new("AUTH_REQUIRED","A request-owned integration observation is required before proposing authority"))
            },
            "integration_targets.list"=>Err(CoreError::new("AUTH_REQUIRED","Integration targets require their request-owned observation")),
            "integration_context.get"=>Err(CoreError::new("AUTH_REQUIRED","Integration context requires its request-owned observation")),
            "integration_policies.get"=>{let p:crate::integration::IntegrationPolicyId=params(r.params)?;Ok(json!(self.store.get_integration_policy(&p.policy_id)?))},
            "integration_policies.list"=>{let p:crate::integration::IntegrationListQuery=params(r.params)?;Ok(json!(self.store.list_integration_policies(&p)?))},
            "integration_policies.revoke"=>{let p:crate::integration::IntegrationPolicyId=params(r.params)?;Ok(json!(self.store.revoke_integration_policy(&p.policy_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))},
            "integrations.start"=>Err(CoreError::new("AUTH_REQUIRED","Integration start requires its original queued Owner request")),
            "integrations.list"=>{let p:crate::integration::IntegrationListQuery=params(r.params)?;Ok(json!(self.store.list_integrations(&p)?))},
            "integrations.get"=>{let p:crate::integration::IntegrationRunId=params(r.params)?;Ok(json!(self.store.get_integration(&p.integration_id)?))},
            "integrations.cancel"=>{let p:crate::integration::IntegrationRunId=params(r.params)?;Ok(json!(self.store.cancel_integration(&p.integration_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))},
            "integrations.reconcile"=>{let p:crate::integration::IntegrationRunId=params(r.params)?;Ok(json!(self.store.reconcile_integration(&p.integration_id,r.expected_revision.ok_or_else(invalid)?,&r.idempotency_key.ok_or_else(invalid)?)?))},
            "connections.register" | "grants.create" => Err(CoreError::new(
                "AUTH_REQUIRED",
                "Server proposal and trusted native owner confirmation are required",
            )),
            "connections.list" => {
                empty(&r.params)?;
                Ok(json!(self.store.list_connections()?))
            }
            "grants.propose" => {
                let p: CreateGrant = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.propose_grant(
                    &p.project_id,
                    &p.workspace_id,
                    &p.connection_id,
                    p.max_attempts,
                    p.max_concurrency,
                    p.max_duration_ms,
                    &key
                )?))
            }
            "grants.list" => {
                let p: ProjectId = params(r.params)?;
                Ok(json!(self.store.list_grants(&p.project_id)?))
            }
            "grants.revoke" => {
                let p: GrantId = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                Ok(json!(self.store.revoke_grant(
                    &p.grant_id,
                    revision,
                    &key
                )?))
            }
            "sessions.create" => {
                let p: CreateSession = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                p.verify_required_enforcement(&self.store)?;
                let s = self.store.create_session(
                    &p.task_id,
                    &p.workspace_id,
                    &p.connection_id,
                    &p.grant_id,
                    revision,
                    &key,
                )?;
                if let Err(mut error) = self.supervisor.launch(&mut self.store, &s.id) {
                    self.supervisor
                        .record_local_launch_failure(&mut self.store, &s.id)?;
                    error.side_effect_state = "confirmed".into();
                    error.details_ref =
                        Some(format!("local-session-recorded-no-provider-start:{}", s.id));
                    return Err(error);
                }
                Ok(json!(s))
            }
            "command_validation_policies.propose" => {
                let selection: crate::command_validation::CommandValidationSelection =
                    params(r.params)?;
                Ok(json!(self.store.propose_command_validation_policy(
                    &selection,
                    &r.idempotency_key.ok_or_else(invalid)?
                )?))
            }
            "command_validation_policies.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self
                    .store
                    .list_command_validation_policies(&p.task_id)?))
            }
            "command_validation_policies.revoke" => {
                let p: ValidationPolicyId = params(r.params)?;
                let policy = self.store.revoke_command_validation_policy(
                    &p.policy_id,
                    r.expected_revision.ok_or_else(invalid)?,
                    &r.idempotency_key.ok_or_else(invalid)?,
                )?;
                self.command_workers.cancel_policy(&p.policy_id);
                Ok(json!(policy))
            }
            "command_validations.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self
                    .store
                    .list_command_validation_records(&p.task_id)?))
            }
            "command_validations.get" => {
                let p: CommandRunId = params(r.params)?;
                Ok(json!(self
                    .store
                    .get_command_validation_record(&p.run_id)?))
            }
            "command_validations.cancel" => {
                let p: CommandRunId = params(r.params)?;
                let record = self.store.request_command_cancel(
                    &p.run_id,
                    r.expected_revision.ok_or_else(invalid)?,
                    &r.idempotency_key.ok_or_else(invalid)?,
                    self.command_workers.owns(&p.run_id),
                )?;
                self.command_workers.cancel(&p.run_id);
                Ok(json!(record))
            }
            "command_validations.run" => {
                let p: ValidationPolicyId = params(r.params)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                if self.supervisor.has_owned_io() || self.conversations.has_workers() {
                    if let Some(replay) = self.store.command_replay(&p.policy_id, revision, &key)? {
                        return Ok(json!(replay));
                    }
                    return Err(CoreError::new(
                        "WORKSPACE_BUSY",
                        "Stop owned Provider sessions before executing a fixed validator",
                    ));
                }
                Ok(json!(self.command_workers.start(
                    &mut self.store,
                    &p.policy_id,
                    revision,
                    &key
                )?))
            }
            "data_validation_policies.propose" => {
                let selection: crate::data_validation::DataValidationSelection = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self
                    .store
                    .propose_data_validation_policy(&selection, &key)?))
            }
            "data_validation_policies.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self
                    .store
                    .list_data_validation_policies(&p.task_id)?))
            }
            "data_validation_policies.revoke" => {
                let p: ValidationPolicyId = params(r.params)?;
                let policy=self.store.revoke_data_validation_policy(&p.policy_id,r.expected_revision.ok_or_else(invalid)?)?;
                self.data_workers.cancel_validation_policy(&p.policy_id);
                Ok(json!(policy))
            }
            "data_validations.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self
                    .store
                    .list_data_validation_records(&p.task_id)?))
            }
            "data_validations.run" => {
                let p: ValidationPolicyId = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                if self.has_provider_workers() || self.command_workers.has_workers() {
                    return Err(CoreError::new(
                        "WORKSPACE_BUSY",
                        "Stop active owned sessions before this bounded data-validation operation",
                    ));
                }
                Ok(json!(self.store.run_data_validation(
                    &p.policy_id,
                    r.expected_revision.ok_or_else(invalid)?,
                    &key
                )?))
            }
            "validation_policies.propose" => {
                let selection: crate::validation::ValidationSelection = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self
                    .store
                    .propose_validation_policy(&selection, &key)?))
            }
            "validation_policies.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self.store.list_validation_policies(&p.task_id)?))
            }
            "validation_policies.revoke" => {
                let p: ValidationPolicyId = params(r.params)?;
                let record=self.store.revoke_validation_policy(&p.policy_id,r.expected_revision.ok_or_else(invalid)?)?;
                self.data_workers.cancel_validation_policy(&p.policy_id);
                Ok(json!(record))
            }
            "validations.list" => {
                let p: ValidationTaskId = params(r.params)?;
                Ok(json!(self.store.list_validation_records(&p.task_id)?))
            }
            "validations.run" => {
                let p: ValidationPolicyId = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                if self.has_provider_workers() || self.command_workers.has_workers() {
                    return Err(CoreError::new(
                        "WORKSPACE_BUSY",
                        "Stop active owned sessions before this bounded file-validation operation",
                    ));
                }
                Ok(json!(self.store.run_artifact_validation(
                    &p.policy_id,
                    r.expected_revision.ok_or_else(invalid)?,
                    &key
                )?))
            }
            "conversations.list" => {
                empty(&r.params)?;
                Ok(json!(self.store.list_conversations()?))
            }
            "conversations.history" => {
                let request: crate::conversations_history::ConversationHistoryRequest = params(r.params)?;
                Ok(json!(self.store.conversation_history(&request)?))
            }
            "conversations.get" => {
                let p: ConversationId = params(r.params)?;
                Ok(json!(self.store.get_conversation(&p.conversation_id)?))
            }
            "conversations.create" => {
                let p: CreateConversation = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let conversation = self.store.create_conversation(&p.project_id, &p.title, &p.workspace_id, &p.connection_id, &p.grant_id, &key)?;
                if let Err(mut error) = self.conversations.launch(&mut self.store, &conversation.id) {
                    self.conversations.record_local_launch_failure(&mut self.store, &conversation.id)?;
                    error.side_effect_state = "confirmed".into();
                    error.details_ref = Some(format!("local-conversation-recorded:{}", conversation.id));
                    return Err(error);
                }
                Ok(json!(self.store.get_conversation(&conversation.id)?))
            }
            "conversations.send" => {
                let p: SendConversation = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let (conversation, dispatch) = self.store.send_conversation(&p.conversation_id, revision, &p.text, &key)?;
                if dispatch {
                    if let Err(mut error) = self.conversations.send(&conversation.id, &p.text) {
                        self.conversations.cancel(&conversation.id);
                        self.store.conversation_failure(&conversation.id, "turn_queue_failed")?;
                        error.side_effect_state = "unknown".into();
                        return Err(error);
                    }
                }
                Ok(json!(conversation))
            }
            "conversations.cancel" => {
                let p: ConversationId = params(r.params)?;
                let conversation = self.store.cancel_conversation(&p.conversation_id, r.expected_revision.ok_or_else(invalid)?, &r.idempotency_key.ok_or_else(invalid)?)?;
                self.conversations.cancel(&conversation.id);
                Ok(json!(conversation))
            }
            "sessions.list" => {
                empty(&r.params)?;
                Ok(json!(self.store.list_sessions()?))
            }
            "sessions.history" => {
                let p: SessionHistory = params(r.params)?;
                self.store.session_history(&p.task_id, &p.session_id, p.before, p.limit)
            }
            "sessions.get" => {
                let p: SessionId = params(r.params)?;
                Ok(json!(self.store.get_session(&p.session_id)?))
            }
            "sessions.saved_message_receipts" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let intents: Vec<TaskMessageIntent> = params(r.params)?;
                if intents.len() > crate::client_recovery_journal::MESSAGE_LIMIT {
                    return Err(invalid());
                }
                let receipts: Vec<Value> = intents.iter().map(|intent| {
                    self.store.recover_saved_task_message(intent).unwrap_or(Value::Null)
                }).collect();
                Ok(json!(receipts))
            }
            "sessions.resolve_saved_message" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let intent: TaskMessageIntent = params(r.params)?;
                Ok(json!(self.store.resolve_task_message(&intent)?))
            }
            "sessions.send_receipt" => {
                let p: SendSession = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                Ok(match self.store.recover_session_send(&p.session_id, &p.text, revision, &key)? {
                    Some((turn_id, session)) => json!({"turn_id":turn_id,"session":session}),
                    None => Value::Null,
                })
            }
            "sessions.send" | "sessions.send_recoverable" => {
                let p: SendSession = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let (s, dispatch) =
                    self.store
                        .send_session(&p.session_id, &p.text, revision, &key)?;
                if dispatch {
                    if let Err(mut error) = self.supervisor.send(&s.id, &p.text) {
                        self.supervisor.cancel(&s.id);
                        // The turn committed before attempting to queue execution.
                        self.store.record_turn_queue_failure(&s.id).map_err(|mut failure| {
                            failure.side_effect_state = "unknown".into();
                            failure
                        })?;
                        error.side_effect_state = "unknown".into();
                        return Err(error);
                    }
                }
                Ok(json!(s))
            }
            "sessions.cancel" => {
                let p: SessionId = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let s = self.store.cancel_session(
                    &p.session_id,
                    revision,
                    &key,
                    self.supervisor.owns(&p.session_id),
                )?;
                self.supervisor.cancel(&s.id);
                Ok(json!(s))
            }
            "projects.import" => {
                let p: ImportProject = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.import_project(
                    Path::new(&p.path),
                    &p.name,
                    &key
                )?))
            }
            "projects.config.preview" => self.store.project_config_preview(params(r.params)?),
            "projects.config.get" => {
                let p: ProjectId = params(r.params)?;
                self.store.project_config_get(&p.project_id)
            }
            "projects.config.propose" => Ok(json!(self.store.project_config_propose(
                params(r.params)?,
                r.expected_revision.ok_or_else(invalid)?,
                &r.idempotency_key.ok_or_else(invalid)?,
            )?)),
            "projects.config.refresh" => self.store.project_config_refresh(
                params(r.params)?,
                r.expected_revision.ok_or_else(invalid)?,
                &r.idempotency_key.ok_or_else(invalid)?,
            ),
            "projects.config.reconcile" => self.store.project_config_reconcile(params(r.params)?),
            "projects.list" => {
                empty(&r.params)?;
                Ok(json!(self.store.list_projects()?))
            }
            "projects.archive" => {
                let p: ProjectId = params(r.params)?;
                let rev = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.archive_project(
                    &p.project_id,
                    rev,
                    &key
                )?))
            }
            "projects.reassociate" => {
                let p: ReassociateProject = params(r.params)?;
                let rev = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.reassociate_project(
                    &p.project_id,
                    Path::new(&p.path),
                    rev,
                    &key
                )?))
            }
            "workspaces.create" => {
                let p: CreateWorkspace = params(r.params)?;
                let rev = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.create_workspace(
                    &p.project_id,
                    rev,
                    &p.expected_head,
                    &self.managed_root,
                    &key
                )?))
            }
            "workspaces.prepare_task_git" => {
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.as_deref().ok_or_else(invalid)?;
                if revision == 0 || key.is_empty() || key.len() > 256 { return Err(invalid()); }
                let p: task_binding_wire::PrepareTaskGit = params(r.params)?;
                // No outer current-Task CAS: the Store recognizes the immutable
                // same-key receipt first, then freshly validates the binding.
                Ok(json!(self.store.prepare_task_git_workspace(
                    &p.with_task_revision(revision), &self.managed_root, key,
                )?))
            }
            "workspace_open.context" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let p: crate::WorkspaceOpenRequest = params(r.params)?;
                Ok(json!(self.store.workspace_open_context(&p.selection)?))
            }
            "workspaces.resolve" => {
                if r.expected_revision.is_some() || r.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let p: crate::CodeWorkspacePreparationRequest = params(r.params)?;
                let preparation = self.store.resolve_code_workspace_preparation(&p)?;
                Ok(json!(crate::workspace_resolution::CodeWorkspacePreparationWire::from(preparation)))
            }
            "workspaces.list" => {
                let p: ProjectId = params(r.params)?;
                Ok(json!(self.store.list_workspaces(&p.project_id)?))
            }
            "tasks.create" => {
                let p: Create = params(r.params)?;
                let key = r.idempotency_key.ok_or_else(invalid)?;
                Ok(json!(self.store.create_registered(
                    &p.project_id,
                    &p.goal,
                    &key
                )?))
            }
            "tasks.start_receipt" => {
                let p: CreateSession = params(r.params)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.as_deref().ok_or_else(invalid)?;
                let payload = crate::storage::encode(&(revision, &p))?;
                Ok(json!(self.store.task_start_replay(&p.task_id, key, &payload)?))
            }
            "tasks.start" => {
                let p: CreateSession = params(r.params)?;
                let revision = r.expected_revision.ok_or_else(invalid)?;
                let key = r.idempotency_key.as_deref().ok_or_else(invalid)?;
                let payload = crate::storage::encode(&(revision, &p))?;
                if let Some(receipt) = self.store.task_start_replay(&p.task_id, key, &payload)? {
                    return Ok(json!(receipt));
                }
                p.verify_required_enforcement(&self.store)?;
                let receipt = self.store.reserve_task_start(
                    (&p.task_id, &p.workspace_id, &p.connection_id, &p.grant_id, revision, key),
                    &payload,
                )?;
                if self.supervisor.launch(&mut self.store, &receipt.session_id).is_err() {
                    self.supervisor.record_local_launch_failure(&mut self.store, &receipt.session_id)
                        .map_err(|mut error| {
                            error.side_effect_state = "unknown".into();
                            error
                        })?;
                }
                Ok(json!(receipt))
            }
            "tasks.list" => {
                empty(&r.params)?;
                Ok(json!(self.store.list()?))
            }
            "tasks.page" => {
                let p: TaskPage = params(r.params)?;
                let (tasks, next) = self.store.task_page(p.before.as_deref(), p.limit)?;
                Ok(json!({"tasks":tasks,"next_cursor":next,"sequence":self.store.sequence()?}))
            }
            "tasks.get" => {
                let p: TaskId = params(r.params)?;
                Ok(json!(self.store.get(&p.task_id)?))
            }
            "tasks.cancel" => {
                let p: TaskId = params(r.params)?;
                let rev = r.expected_revision.ok_or_else(invalid)?;
                let (task, original) = self.store.cancel_task_request(&p.task_id, rev, r.idempotency_key.as_deref())?;
                if original {
                    self.command_workers.cancel_task(&task.id);
                    self.data_workers.cancel_task(&task.id);
                }
                Ok(json!(task))
            }
            "tasks.history" => {
                let p: TaskHistory = params(r.params)?;
                self.store.task_history(&p.task_id, p.before, p.after, p.limit)
            }
            "events.subscribe" => {
                let p: Events = params(r.params)?;
                self.store.events(p.cursor, p.limit)
            }
            "system.background" => background_read(&r, &self.token, &self.store, &self.background_identity, self.has_provider_workers()),
            "system.snapshot" => {
                empty(&r.params)?;
                let (tasks, next) = self.store.task_page(None, 1000)?;
                Ok(
                    json!({"tasks":tasks,"tasks_next_cursor":next,"sequence":self.store.sequence()?,"api_version":API_VERSION,"database_schema_version":self.store.conn.pragma_query_value(None,"user_version",|row|row.get::<_,u32>(0)).map_err(crate::storage::db_error)?}),
                )
            }
            _ => Err(CoreError::new(
                "CAPABILITY_UNSUPPORTED",
                "Unknown or unavailable method",
            )),
        }
    }
}
impl Drop for Daemon {
    fn drop(&mut self) {
        // Error/unwind paths also retain authority until every owned worker is
        // cancelled and joined. Unpersisted outcomes are reconciled on restart.
        self.history_workers.cancel_owned();
        self.integration_workers.stop_reads();
        self.integration_workers.stop_stages();
        // Consume the actual JoinHandle before unlinking the socket or
        // unlocking writer.lock, including early error/unwind paths.
        drop(self.integration_workers.join_reads());
        drop(self.integration_workers.join_targets());
        self.integration_workers.join_stages();
        self.graph_workers.reap_owned_workers();
        self.data_workers.reap_owned_workers();
        self.command_workers.reap_owned_workers();
        self.supervisor.reap_owned_workers();
        self.conversations.reap_owned_workers();
        self.history_workers.reap_owned_workers();
        self.history_workers.release_database(&self.store);
        let _ = fs::remove_file(&self.socket);
        // `run` has finished before self is dropped. Release this ownership
        // explicitly: duplicated/inherited descriptors can outlive this File.
        // Unlink first so a successor's socket is never removed after unlock.
        let _ = FileExt::unlock(&self._lock);
    }
}
fn read_frame(stream: &UnixStream, max_frame: u64) -> Result<String> {
    use std::io::Read;
    let mut reader = BufReader::new(stream).take(max_frame + 1);
    let mut bytes = Vec::new();
    reader
        .read_until(b'\n', &mut bytes)
        .map_err(|_| CoreError::transport())?;
    if bytes.len() as u64 > max_frame || !bytes.ends_with(b"\n") {
        return Err(CoreError::new(
            "RESOURCE_LIMIT",
            "IPC frame exceeds limit or is incomplete",
        ));
    }
    String::from_utf8(bytes).map_err(|_| invalid())
}
/// Recover a missing send acknowledgement with a read. Never issue a second
/// send from this helper, and keep the original uncertainty on a lookup miss.
pub fn send_session_with_receipt_recovery(runtime_dir: &Path, command: Value) -> Result<Value> {
    send_with_durable_intent(runtime_dir, command, |mut wire| {
        if wire["method"] != "sessions.send" {
            return call(runtime_dir, wire);
        }
        // An older daemon must reject this method before committing a turn
        // that it would not know how to recover.
        wire["method"] = json!("sessions.send_recoverable");
        let mut reply = call(runtime_dir, wire)?;
        if reply["error"]["code"] == "CAPABILITY_UNSUPPORTED"
            && reply["error"]["side_effect_state"] == "not_started"
        {
            reply["error"]["message"] = json!(
                "The running daemon does not support task message recovery. Restart the daemon with the updated app before sending."
            );
        }
        Ok(reply)
    })
}

fn send_with_durable_intent(
    runtime_dir: &Path,
    command: Value,
    request: impl FnMut(Value) -> Result<Value>,
) -> Result<Value> {
    if command["method"] != "sessions.send" {
        return Err(invalid());
    }
    let message: SendSession = params(command["params"].clone())?;
    if message.text.trim().is_empty() || message.text.len() > 65536 {
        return Err(invalid());
    }
    let intent = TaskMessageIntent {
        session_id: message.session_id,
        request_key: command["idempotency_key"]
            .as_str()
            .ok_or_else(invalid)?
            .into(),
        expected_revision: command["expected_revision"].as_u64().ok_or_else(invalid)?,
        text_sha256: agentbaton_workspaces::validation::sha256(message.text.as_bytes()),
    };
    let journal = ClientRecoveryJournal::new(runtime_dir)?;
    // Hold the native lock until the send has returned. A second desktop cannot
    // check and clear this marker while the first desktop is still sending.
    let mut messages = journal.task_messages()?;
    if messages.entries().contains(&intent) {
        // An exact retry of a retained send can only look up its receipt.
        return lookup_session_send(command, request)
            .ok_or_else(crate::client_recovery_journal::task_message_recovery_required);
    }
    messages.reserve(intent.clone())?;

    let reply = send_with_receipt_lookup(command, request);
    let definitive = match &reply {
        Err(error) => matches!(error.side_effect_state.as_str(), "none" | "not_started"),
        Ok(wire) => {
            wire["request_id"].is_string()
                && wire["error"]["code"] != "OUTCOME_UNKNOWN"
                && wire["error"]["code"] != "CONFIG_CONFLICT"
                && matches!(
                    wire["error"]["side_effect_state"].as_str(),
                    Some("none" | "not_started")
                )
        }
    };
    if definitive {
        // A cleanup failure leaves the marker available for the next read.
        let _ = messages.clear(&intent.session_id);
    }
    reply
}

/// Reopening the desktop only queries SQLite through the daemon. Keep missing
/// or unverifiable receipts so a new send cannot silently replace them.
pub fn recover_task_messages(runtime_dir: &Path) -> Result<Value> {
    let journal = ClientRecoveryJournal::new(runtime_dir)?;
    let messages = journal.task_messages()?;
    let intents = messages.entries();
    let mut pending = Vec::new();
    let mut pending_requests = Vec::new();
    let mut recovered = Vec::new();
    let response = if intents.is_empty() {
        Value::Null
    } else {
        call(
            runtime_dir,
            json!({"method":"sessions.saved_message_receipts","params":intents}),
        )
        .unwrap_or(Value::Null)
    };
    for (index, intent) in intents.iter().enumerate() {
        if let Some(receipt) = checked_saved_receipt(&response["result"][index], intent) {
            recovered.push(receipt);
        } else {
            pending.push(intent.session_id.clone());
            pending_requests
                .push(json!({"session_id":intent.session_id,"request_key":intent.request_key}));
        }
    }
    Ok(
        json!({"pending_sessions": pending, "pending_requests": pending_requests, "recovered": recovered}),
    )
}

/// Derive the start key from the authorized selection so an identical desktop
/// request can be reconciled after reopening the execution controls.
pub fn start_task_with_receipt_recovery(
    runtime_dir: &Path,
    request: Value,
    revision: u64,
) -> Value {
    let key = format!(
        "desktop-start:{}",
        agentbaton_workspaces::validation::sha256(
            json!([revision, request]).to_string().as_bytes()
        )
    );
    let mut frame = json!({"method":"tasks.start","params":request,"expected_revision":revision,"idempotency_key":key});
    let response = call(runtime_dir, frame.clone()).unwrap_or_else(
        |error| json!({"request_id":null,"error":error,"revision":0,"warnings":[]}),
    );
    if response["error"]["side_effect_state"] == "unknown" {
        frame["method"] = json!("tasks.start_receipt");
        if let Ok(receipt) = call(runtime_dir, frame) {
            if receipt["result"].is_object() && receipt.get("error").is_none() {
                return receipt;
            }
        }
    }
    response
}

/// Reconcile the exact saved intent through an authenticated write before clearing it.
pub fn resolve_saved_task_message(
    runtime_dir: &Path,
    session_id: &str,
    key: &str,
) -> Result<crate::sessions::TaskMessageResolution> {
    let journal = ClientRecoveryJournal::new(runtime_dir)?;
    journal.resolve_task_message(session_id, key, |intent| {
        let response = call(
            runtime_dir,
            json!({"method":"sessions.resolve_saved_message","params":intent}),
        )?;
        if let Some(error) = response.get("error") {
            return Err(CoreError::deserialize(error).unwrap_or_else(|_| CoreError::transport()));
        }
        crate::sessions::TaskMessageResolution::deserialize(&response["result"])
            .map_err(|_| CoreError::transport())
    })
}

/// Clear only the exact marker acknowledged by the renderer, after validating
/// the receipt again. A delayed acknowledgement cannot clear a newer send.
pub fn acknowledge_task_message(runtime_dir: &Path, session_id: &str, key: &str) -> Result<()> {
    let journal = ClientRecoveryJournal::new(runtime_dir)?;
    let mut messages = journal.task_messages()?;
    let intent = messages
        .entries()
        .iter()
        .find(|intent| intent.session_id == session_id && intent.request_key == key);
    if let Some(intent) = intent {
        let response = call(
            runtime_dir,
            json!({
                "method": "sessions.saved_message_receipts",
                "params": [intent],
            }),
        )?;
        if checked_saved_receipt(&response["result"][0], intent).is_none() {
            return Err(crate::client_recovery_journal::task_message_recovery_required());
        }
        messages.clear(session_id)?;
    }
    Ok(())
}

fn checked_saved_receipt(receipt: &Value, intent: &TaskMessageIntent) -> Option<Value> {
    (receipt["session_id"] == intent.session_id
        && receipt["turn_id"].is_string()
        && receipt["task_id"].is_string()
        && receipt["text"].as_str().is_some_and(|text| {
            agentbaton_workspaces::validation::sha256(text.as_bytes()) == intent.text_sha256
        }))
    .then(|| {
        let mut receipt = receipt.clone();
        receipt["request_key"] = json!(intent.request_key);
        receipt
    })
}

fn send_with_receipt_lookup(
    command: Value,
    mut request: impl FnMut(Value) -> Result<Value>,
) -> Result<Value> {
    if command["method"] != "sessions.send" {
        return Err(invalid());
    }
    let original = request(command.clone());
    let uncertain = match &original {
        Ok(wire) => wire["error"]["side_effect_state"] == "unknown",
        Err(error) => error.side_effect_state == "unknown",
    };
    if !uncertain {
        return original;
    }
    lookup_session_send(command, request).map_or(original, Ok)
}

fn lookup_session_send(
    mut command: Value,
    mut request: impl FnMut(Value) -> Result<Value>,
) -> Option<Value> {
    command["method"] = json!("sessions.send_receipt");
    let mut wire = request(command).ok()?;
    if wire.get("error").is_some() || wire["result"]["turn_id"].as_str().is_none() {
        return None;
    }
    let session = wire["result"]
        .get_mut("session")
        .filter(|v| v.is_object())?
        .take();
    wire["result"] = session;
    Some(wire)
}

fn response_request_id(raw: &str) -> Option<String> {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|value| value["request_id"].as_str().map(str::to_owned))
}

// New methods default to requiring a trustworthy acknowledgement. Review the
// read-only contract before adding an exception, including reads with a key.
fn is_read_only_method(method: Option<&str>) -> bool {
    matches!(
        method,
        Some(
            "command_validation_policies.list"
                | "command_validations.get"
                | "command_validations.list"
                | "connections.inspect"
                | "connections.list"
                | "connections.probe.find"
                | "connections.probe.get"
                | "conversations.get"
                | "conversations.history"
                | "conversations.list"
                | "data_validation_policies.list"
                | "data_validations.list"
                | "data_workspace_previews.get"
                | "data_workspace_previews.list"
                | "data_workspaces.get"
                | "data_workspaces.list"
                | "events.subscribe"
                | "tasks.history"
                | "sessions.history"
                | "tasks.page"
                | "tasks.start_receipt"
                | "factory_child_goals.get"
                | "factory_child_goals.list"
                | "factory_child_plans.context"
                | "factory_child_plans.get"
                | "factory_child_plans.list"
                | "factory_runs.get"
                | "factory_scopes.get"
                | "factory_scopes.list"
                | "goal_graph_runs.get"
                | "goal_graph_runs.list"
                | "goal_planning.get"
                | "goal_planning.list"
                | "goal_plans.get"
                | "goal_plans.list"
                | "goal_plans.ready_preview"
                | "goal_runs.get"
                | "goal_runs.list"
                | "goal_scopes.get"
                | "goal_scopes.list"
                | "grants.list"
                | "hosts.find_registration"
                | "hosts.get"
                | "hosts.list"
                | "integration_context.get"
                | "integration_policies.get"
                | "integration_policies.list"
                | "integration_targets.list"
                | "integrations.get"
                | "integrations.list"
                | "managed_creations.get"
                | "managed_creations.status"
                | "managed_mcps.find"
                | "managed_mcps.get"
                | "managed_mcps.list"
                | "managed_mcps.preview"
                | "managed_skills.find"
                | "managed_skills.get"
                | "managed_skills.list"
                | "managed_skills.preview"
                | "projects.config.get"
                | "projects.config.preview"
                | "projects.list"
                | "sessions.get"
                | "sessions.list"
                | "sessions.saved_message_receipts"
                | "sessions.send_receipt"
                | "system.background"
                | "system.snapshot"
                | "tasks.get"
                | "tasks.list"
                | "validation_policies.list"
                | "validations.list"
                | "workspace_open.context"
                | "workspaces.list"
                | "workspaces.resolve"
        )
    )
}

fn unverified_write_reply(mut error: CoreError, has_key: bool) -> CoreError {
    error.side_effect_state = "unknown".into();
    error.retryable = false;
    if error.code == "PROVIDER_DISCONNECTED" {
        error.message = "Local IPC could not verify the write acknowledgement".into();
    }
    error.message.push_str(if has_key {
        ". Reconcile the write using the original idempotency key before retrying"
    } else {
        ". Reconcile the write outcome before retrying"
    });
    error
}

/// Host-selected runtime only. Reads private session authentication and applies the version envelope.
pub fn call(runtime_dir: &Path, command: Value) -> Result<Value> {
    let method = command["method"].as_str();
    let session_send = matches!(method, Some("sessions.send" | "sessions.send_recoverable"));
    let strict_receipt = matches!(
        method,
        Some("sessions.send_receipt" | "sessions.saved_message_receipts" | "tasks.start_receipt")
    );
    let is_write = !is_read_only_method(method);
    let has_key = command["idempotency_key"]
        .as_str()
        .is_some_and(|key| !key.is_empty());
    let before_write = || {
        let mut error = CoreError::transport();
        if method == Some("sessions.send_recoverable") {
            error.side_effect_state = "not_started".into();
            error.message = "Local daemon connection failed before sending the task message".into();
        } else if is_write && !session_send {
            error.side_effect_state = "not_started".into();
            error.message = "Local daemon connection failed before sending the request".into();
        }
        error
    };
    let unverified = |error| {
        if session_send {
            CoreError::transport()
        } else if is_write {
            unverified_write_reply(error, has_key)
        } else {
            error
        }
    };
    check_private(runtime_dir, true)?;
    let token_path = runtime_dir.join("session.token");
    check_private(&token_path, false)?;
    let token = fs::read_to_string(token_path).map_err(|_| before_write())?;
    let mut object = command.as_object().cloned().ok_or_else(invalid)?;
    let read_timeout = if matches!(
        object.get("method").and_then(Value::as_str),
        Some(
            "projects.import"
                | "projects.reassociate"
                | "workspaces.create"
                | "validations.run"
                | "data_validations.run"
        )
    ) {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(5)
    };
    object.insert("api_version".into(), json!(API_VERSION));
    object.insert("request_id".into(), json!(Uuid::new_v4().to_string()));
    object.insert("token".into(), json!(token));
    let mut stream =
        UnixStream::connect(runtime_dir.join("batond.sock")).map_err(|_| before_write())?;
    stream
        .set_read_timeout(Some(read_timeout))
        .map_err(|_| before_write())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| before_write())?;
    serde_json::to_writer(&mut stream, &object).map_err(|_| unverified(CoreError::transport()))?;
    stream
        .write_all(b"\n")
        .map_err(|_| unverified(CoreError::transport()))?;
    let raw = read_frame(&stream, MAX_REPLY_FRAME).map_err(unverified)?;
    let response: Value =
        serde_json::from_str(&raw).map_err(|_| unverified(CoreError::transport()))?;
    if (is_write || strict_receipt) && response["request_id"] != object["request_id"] {
        return Err(unverified(CoreError::transport()));
    }
    if is_write {
        match (response.get("result"), response.get("error")) {
            (Some(_), None) => (),
            (None, Some(error)) => {
                let mut reported = CoreError::deserialize(error)
                    .map_err(|_| unverified(CoreError::transport()))?;
                if !matches!(
                    reported.side_effect_state.as_str(),
                    "none" | "not_started" | "confirmed" | "unknown"
                ) {
                    return Err(unverified(CoreError::transport()));
                }
                // The daemon can generate this frame after committing a write.
                // Its request ID identifies the attempt, but the result was lost.
                if reported.code == "RESOURCE_LIMIT" && reported.message == REPLY_LIMIT_MESSAGE {
                    reported.message = WRITE_REPLY_LIMIT_MESSAGE.into();
                    return Err(unverified(reported));
                }
            }
            _ => return Err(unverified(CoreError::transport())),
        }
    }
    Ok(response)
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[test]
    fn actor_reply_wire_limit_accounts_for_delimiter_and_write_outcome() {
        let request_id = "actor-reply-limit";
        for (method, frame_size, expected_state) in [
            ("tasks.create", MAX_REPLY_FRAME, None),
            ("tasks.create", MAX_REPLY_FRAME + 1, Some("unknown")),
            ("tasks.list", MAX_REPLY_FRAME + 1, Some("not_started")),
        ] {
            let (receiver, mut sender) = UnixStream::pair().unwrap();
            sender
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let (requests, ready) = mpsc::sync_channel(1);
            let worker = std::thread::spawn(move || socket_worker(receiver, requests));
            let mut request = json!({
                "api_version": API_VERSION,
                "request_id": request_id,
                "token": "fixture",
                "method": method,
                "params": {},
            });
            if method == "tasks.create" {
                request["params"] = json!({"goal":"generated task"});
                request["idempotency_key"] = json!("original-test-key");
            }
            writeln!(sender, "{request}").unwrap();
            let accepted = ready.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&accepted.raw).unwrap(),
                request
            );
            let mut response = json!({"request_id": request_id, "result": ""});
            let framing_bytes = serde_json::to_vec(&response).unwrap().len() + 1;
            response["result"] = json!("x".repeat(frame_size as usize - framing_bytes));
            accepted.reply.send(response).unwrap();
            let received = read_frame(&sender, MAX_REPLY_FRAME).unwrap();
            worker.join().unwrap();
            if let Some(state) = expected_state {
                assert!((received.len() as u64) < MAX_REPLY_FRAME);
                let reply: Value = serde_json::from_str(&received).unwrap();
                assert_eq!(reply["request_id"], request_id);
                assert_eq!(reply["error"]["code"], "RESOURCE_LIMIT");
                assert_eq!(reply["error"]["side_effect_state"], state);
                assert_eq!(reply["error"]["retryable"], false);
                let message = reply["error"]["message"].as_str().unwrap();
                if state == "unknown" {
                    assert!(message.contains("original idempotency key"));
                    assert!(!message.contains("original-test-key"));
                } else {
                    assert_eq!(message, REPLY_LIMIT_MESSAGE);
                }
            } else {
                assert_eq!(received.len() as u64, MAX_REPLY_FRAME);
            }
        }
    }

    #[test]
    fn full_daemon_queue_reports_correlated_pre_dispatch_rejection() {
        let (receiver, mut sender) = UnixStream::pair().unwrap();
        sender
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let (requests, _ready) = mpsc::sync_channel(0);
        let worker = std::thread::spawn(move || socket_worker(receiver, requests));
        writeln!(
            sender,
            "{}",
            json!({
                "api_version": API_VERSION,
                "request_id": "queue-full",
                "token": "fixture",
                "method": "tasks.create",
                "params": {"goal": "queued"},
                "idempotency_key": "not-admitted"
            })
        )
        .unwrap();
        let response: Value =
            serde_json::from_str(&read_frame(&sender, MAX_REPLY_FRAME).unwrap()).unwrap();
        assert_eq!(response["request_id"], "queue-full");
        assert_eq!(response["error"]["code"], "RESOURCE_LIMIT");
        assert_eq!(response["error"]["side_effect_state"], "not_started");
        worker.join().unwrap();
    }

    #[test]
    fn unreachable_daemon_does_not_leave_a_pending_task_message() {
        let temp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = temp.path().canonicalize().unwrap();
        let token = runtime.join("session.token");
        fs::write(&token, "fixture token").unwrap();
        fs::set_permissions(token, fs::Permissions::from_mode(0o600)).unwrap();
        let mut send = json!({
            "method": "sessions.send",
            "params": {"session_id": "08c1d907-a7c2-4c49-a11b-657cc7a6d67a", "text": "message"},
            "expected_revision": 2,
            "idempotency_key": "484cda4d-7107-4817-b0a3-f2d947871ca6"
        });
        for key in [
            "484cda4d-7107-4817-b0a3-f2d947871ca6",
            "9c232d05-ec20-4ab3-809b-b7e5a61320d4",
        ] {
            send["idempotency_key"] = json!(key);
            let error = send_session_with_receipt_recovery(&runtime, send.clone()).unwrap_err();
            assert_eq!(error.code, "PROVIDER_DISCONNECTED");
            assert_eq!(error.side_effect_state, "not_started");
            assert_eq!(
                recover_task_messages(&runtime).unwrap()["pending_sessions"],
                json!([])
            );
        }
    }

    #[test]
    fn legacy_daemon_rejects_recoverable_send_without_fallback() {
        let temp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = temp.path().canonicalize().unwrap();
        let token = runtime.join("session.token");
        fs::write(&token, "fixture token").unwrap();
        fs::set_permissions(token, fs::Permissions::from_mode(0o600)).unwrap();
        let listener = UnixListener::bind(runtime.join("batond.sock")).unwrap();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            configure_accepted_stream(&stream).unwrap();
            let request: Value =
                serde_json::from_str(&read_frame(&stream, MAX_FRAME).unwrap()).unwrap();
            assert_eq!(request["method"], "sessions.send_recoverable");
            let reply = json!({
                "request_id": request["request_id"],
                "error": CoreError::new("CAPABILITY_UNSUPPORTED", "Unknown or unavailable method")
            });
            writeln!(stream, "{reply}").unwrap();
            listener
        });
        let reply = send_session_with_receipt_recovery(
            &runtime,
            json!({
                "method": "sessions.send",
                "params": {"session_id": "08c1d907-a7c2-4c49-a11b-657cc7a6d67a", "text": "message"},
                "expected_revision": 2,
                "idempotency_key": "484cda4d-7107-4817-b0a3-f2d947871ca6"
            }),
        )
        .unwrap();
        assert_eq!(reply["error"]["code"], "CAPABILITY_UNSUPPORTED");
        assert_eq!(reply["error"]["side_effect_state"], "not_started");
        let listener = worker.join().unwrap();
        listener.set_nonblocking(true).unwrap();
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        assert_eq!(
            recover_task_messages(&runtime).unwrap()["pending_sessions"],
            json!([])
        );
    }

    #[test]
    fn uncommitted_client_intent_survives_reopen_and_does_not_send_again() {
        let temp = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = temp.path().canonicalize().unwrap();
        let send = json!({
            "method": "sessions.send",
            "params": {"session_id": "08c1d907-a7c2-4c49-a11b-657cc7a6d67a", "text": "message"},
            "expected_revision": 2,
            "idempotency_key": "484cda4d-7107-4817-b0a3-f2d947871ca6"
        });
        assert!(
            send_with_durable_intent(&runtime, send.clone(), |_| Err(CoreError::transport()))
                .is_err()
        );
        let recovery = recover_task_messages(&runtime).unwrap();
        assert_eq!(
            recovery["pending_sessions"],
            json!([send["params"]["session_id"]])
        );
        let err = send_with_durable_intent(&runtime, send, |lookup| {
            assert_eq!(lookup["method"], "sessions.send_receipt");
            Ok(json!({"result": null}))
        })
        .unwrap_err();
        assert_eq!(err.code, "TASK_MESSAGE_RECOVERY_REQUIRED");
        assert_eq!(recover_task_messages(&runtime).unwrap(), recovery);
    }

    #[test]
    fn session_send_recovery_only_checks_the_original_intent() {
        let send = json!({
            "method": "sessions.send",
            "params": {"session_id": "session", "text": "message"},
            "expected_revision": 2,
            "idempotency_key": "original-key"
        });
        let mut lookup = send.clone();
        lookup["method"] = json!("sessions.send_receipt");
        let session = json!({"id":"session","revision":3});
        for found in [true, false] {
            let mut commands = Vec::new();
            let result = send_with_receipt_lookup(send.clone(), |command| {
                commands.push(command);
                match commands.len() {
                    1 => Err(CoreError::transport()),
                    2 if found => Ok(json!({"result":{"turn_id":"turn","session":session}})),
                    2 => Ok(json!({"result":null})),
                    _ => panic!("unexpected resend"),
                }
            });
            assert_eq!(commands, [send.clone(), lookup.clone()]);
            if found {
                assert_eq!(result.unwrap()["result"], session);
            } else {
                assert_eq!(result.unwrap_err().side_effect_state, "unknown");
            }
        }
    }

    #[test]
    fn inherited_nonblocking_stream_waits_for_the_delayed_complete_first_frame() {
        let (receiver, mut sender) = UnixStream::pair().unwrap();
        receiver.set_nonblocking(true).unwrap();
        let (requests, ready) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || socket_worker(receiver, requests));
        std::thread::sleep(Duration::from_millis(30));
        sender.write_all(b"{}\n").unwrap();
        let request = ready.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(request.raw, "{}\n");
        request
            .reply
            .send(json!({"result":"delayed-frame-read"}))
            .unwrap();
        let response: Value =
            serde_json::from_str(&read_frame(&sender, MAX_FRAME).unwrap()).unwrap();
        assert_eq!(response["result"], "delayed-frame-read");
        worker.join().unwrap();
    }

    #[test]
    fn daemon_drop_releases_its_lock_even_with_an_old_duplicate_descriptor() {
        let directory = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = directory.path().canonicalize().unwrap().join("runtime");
        let original = Daemon::bind(&runtime).unwrap();
        let old_duplicate = original._lock.try_clone().unwrap();
        assert_eq!(Daemon::bind(&runtime).err().unwrap().code, "WORKSPACE_BUSY");
        drop(original);
        assert!(!runtime.join("batond.sock").exists());
        // No retry or waiting: an old open-file-description duplicate must not
        // retain a stopped daemon's single-writer ownership.
        let replacement = Daemon::bind(&runtime).unwrap();
        assert_eq!(Daemon::bind(&runtime).err().unwrap().code, "WORKSPACE_BUSY");
        drop(old_duplicate);
        // Closing that old description must not release the new owner's lock.
        assert_eq!(Daemon::bind(&runtime).err().unwrap().code, "WORKSPACE_BUSY");
        assert!(runtime.join("batond.sock").exists());
        drop(replacement);
        let final_owner = Daemon::bind(&runtime).unwrap();
        drop(final_owner);
    }

    #[test]
    fn daemon_retains_its_writer_lock_until_owned_worker_cleanup_finishes() {
        let directory = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = directory.path().canonicalize().unwrap().join("runtime");
        let mut original = Daemon::bind(&runtime).unwrap();
        let old_duplicate = original._lock.try_clone().unwrap();
        let checked = Arc::new(AtomicBool::new(false));
        let worker_checked = checked.clone();
        let worker_runtime = runtime.clone();
        original.supervisor.install_drop_fixture(move || {
            assert_eq!(
                Daemon::bind(&worker_runtime).err().unwrap().code,
                "WORKSPACE_BUSY"
            );
            assert!(worker_runtime.join("batond.sock").exists());
            worker_checked.store(true, Ordering::SeqCst);
        });
        drop(original);
        assert!(checked.load(Ordering::SeqCst));
        let replacement = Daemon::bind(&runtime).unwrap();
        drop(old_duplicate);
        assert_eq!(Daemon::bind(&runtime).err().unwrap().code, "WORKSPACE_BUSY");
        drop(replacement);
    }

    #[test]
    fn fatal_actor_error_cancels_and_joins_owned_graph_reader_before_writer_lock_handoff() {
        let directory = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = directory.path().canonicalize().unwrap().join("runtime");
        let mut daemon = Daemon::bind(&runtime).unwrap();
        let old_duplicate = daemon._lock.try_clone().unwrap();
        let checked = Arc::new(AtomicBool::new(false));
        let observed = checked.clone();
        let worker_runtime = runtime.clone();
        daemon
            .graph_workers
            .install_drop_fixture(runtime.clone(), move || {
                assert_eq!(
                    Daemon::bind(&worker_runtime).err().unwrap().code,
                    "WORKSPACE_BUSY"
                );
                assert!(worker_runtime.join("batond.sock").exists());
                observed.store(true, Ordering::SeqCst);
            });
        // The synthetic reader has no authorized run: tick returns a real actor
        // error before run's normal shutdown branch. Drop must still reap it.
        let error = daemon.run(Arc::new(AtomicBool::new(false))).unwrap_err();
        assert_eq!(error.code, "NOT_FOUND");
        assert!(checked.load(Ordering::SeqCst));
        assert!(!runtime.join("batond.sock").exists());
        let successor = Daemon::bind(&runtime).unwrap();
        drop(old_duplicate);
        assert_eq!(Daemon::bind(&runtime).err().unwrap().code, "WORKSPACE_BUSY");
        drop(successor);
    }

    #[test]
    fn data_validation_run_refuses_owned_workers_before_any_file_validation() {
        let directory = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = directory.path().canonicalize().unwrap().join("runtime");
        let mut daemon = Daemon::bind(&runtime).unwrap();
        // Synthetic cancellation-observing owned worker, not a Provider session.
        daemon.supervisor.install_drop_fixture(|| {});
        let request = json!({"api_version":API_VERSION,"request_id":"busy-data","token":daemon.token,"method":"data_validations.run","params":{"policy_id":"must-not-be-looked-up"},"expected_revision":1,"idempotency_key":"busy"}).to_string();
        let response = daemon.handle(&request);
        assert_eq!(response["error"]["code"], "WORKSPACE_BUSY");
        assert_eq!(daemon.store.sequence().unwrap(), 0);
    }

    #[test]
    fn oversized_parser_returns_resource_limit_without_relying_on_error_delivery() {
        let (receiver, mut sender) = UnixStream::pair().unwrap();
        let writer = std::thread::spawn(move || {
            // The parser may reject before the writer completes; that socket
            // scheduling detail does not change the parser's required error.
            let result = sender.write_all(&[b'x'; 1025]);
            if let Err(error) = result {
                assert!(matches!(
                    error.kind(),
                    std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::NotConnected
                ));
            }
        });
        let error = read_frame(&receiver, 1024).unwrap_err();
        assert_eq!(error.code, "RESOURCE_LIMIT");
        drop(receiver);
        writer.join().unwrap();
    }
    #[test]
    fn nonblocking_accepted_stream_waits_for_a_delayed_authenticated_first_frame() {
        use std::sync::mpsc;
        let dir = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = dir.path().canonicalize().unwrap().join("runtime");
        let mut daemon = Daemon::bind(&runtime).unwrap();
        let mut client = UnixStream::connect(runtime.join("batond.sock")).unwrap();
        client
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let (accepted, _) = daemon.listener.accept().unwrap();
        // Linux accept does not inherit this flag; explicitly simulate the BSD
        // accepted descriptor state to make the portability regression deterministic.
        accepted.set_nonblocking(true).unwrap();
        let (ready, receive) = mpsc::sync_channel(1);
        let reader = std::thread::spawn(move || {
            configure_accepted_stream(&accepted).unwrap();
            ready.send(()).unwrap();
            let result = read_frame(&accepted, MAX_FRAME);
            (result, accepted)
        });
        receive.recv_timeout(Duration::from_secs(2)).unwrap();
        // Connection setup is complete before the peer starts sending its first
        // request; a nonblocking read must not fabricate a transport disconnect.
        std::thread::sleep(Duration::from_millis(50));
        let token = fs::read_to_string(runtime.join("session.token")).unwrap();
        let mut request=serde_json::to_vec(&json!({"api_version":API_VERSION,"request_id":"delayed","token":token,"method":"tasks.create","params":{"goal":"unknown project","project_id":"not-registered"},"idempotency_key":"delayed"})).unwrap();
        request.push(b'\n');
        client.write_all(&request).unwrap();
        let (frame, _accepted) = reader.join().unwrap();
        let response = daemon.handle(&frame.unwrap());
        assert_eq!(response["error"]["code"], "NOT_FOUND");
        assert_eq!(daemon.store.sequence().unwrap(), 0);
        assert!(
            matches!(daemon.listener.accept(),Err(error) if error.kind()==std::io::ErrorKind::WouldBlock)
        );
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandRunId {
    run_id: String,
}

impl Daemon {
    fn data_contexts_for_request(
        &self,
        raw: &str,
    ) -> Result<Vec<crate::data_workspaces::DataInputContext>> {
        let request: Request = match serde_json::from_str(raw) {
            Ok(request) => request,
            Err(_) => return Ok(vec![]),
        };
        if request.token != self.token
            || request.api_version != API_VERSION
            || request.request_id.is_empty()
            || request.request_id.len() > 128
        {
            return Ok(vec![]);
        }
        let mut ids = Vec::new();
        match request.method.as_str() {
            "factory_child_goals.start" | "factory_child_goals.advance_plan" => {
                let (scope, task, namespace, payload) = if request.method
                    == "factory_child_goals.start"
                {
                    let p: crate::factory::FactoryChildGoalStart = params(request.params.clone())?;
                    (
                        p.scope_id.clone(),
                        p.request.task_id.clone(),
                        format!(
                            "factory:{}:owner:{}:child-goal:start",
                            p.scope_id, p.request.task_id
                        ),
                        serde_json::to_string(&(
                            request.expected_revision.ok_or_else(invalid)?,
                            &p,
                        ))
                        .map_err(|_| invalid())?,
                    )
                } else {
                    let p: crate::factory::FactoryChildGoalAdvance =
                        params(request.params.clone())?;
                    (
                        p.scope_id.clone(),
                        p.request.task_id.clone(),
                        format!(
                            "factory:{}:owner:{}:child-goal:advance",
                            p.scope_id, p.request.task_id
                        ),
                        serde_json::to_string(&(
                            request.expected_revision.ok_or_else(invalid)?,
                            &p,
                        ))
                        .map_err(|_| invalid())?,
                    )
                };
                if self
                    .store
                    .factory_child_goal_action_replay(
                        &namespace,
                        request.idempotency_key.as_deref().ok_or_else(invalid)?,
                        &payload,
                    )?
                    .is_some()
                {
                    return Ok(vec![]);
                }
                let _ = task;
                ids.extend(
                    self.store
                        .get_factory_scope(&scope)?
                        .selection
                        .workspace_ids,
                );
            }

            "factory_child_plans.context" | "factory_child_plans.submit" => {
                let scope_id = request
                    .params
                    .get("scope_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(invalid)?;
                let scope = self.store.get_factory_scope(scope_id)?;
                if request.method == "factory_child_plans.submit" {
                    let p: crate::factory::FactoryChildPlanUpdate = params(request.params.clone())?;
                    if self.store.factory_child_plan_owner_replay(
                        &p,
                        request.expected_revision.ok_or_else(invalid)?,
                        request.idempotency_key.as_deref().ok_or_else(invalid)?,
                    )? {
                        return Ok(vec![]);
                    }
                }
                if !scope.revoked
                    && i128::from(scope.expires_at_ms)
                        > time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000
                    && !(request.method == "factory_child_plans.context"
                        && matches!(
                            self.store.get_factory_run(scope_id)?.run.state.as_str(),
                            "cancelled" | "blocked" | "completed" | "outcome_unknown"
                        ))
                {
                    ids.extend(scope.selection.workspace_ids);
                }
            }
            "factory_scopes.propose" => {
                let p: crate::factory::FactoryScopeSelection = params(request.params)?;
                if self.store.factory_proposal_replay(
                    &p,
                    request.idempotency_key.as_deref().ok_or_else(invalid)?,
                )? {
                    return Ok(vec![]);
                }
                ids.extend(self.store.get_grant(&p.grant_id)?.scope.workspace_ids);
                ids.extend(p.workspace_ids);
            }
            "grants.propose" => {
                let p: CreateGrant = params(request.params)?;
                let intent = json!({"project_id":p.project_id,"workspace_id":p.workspace_id,"connection_id":p.connection_id,"max_attempts":p.max_attempts,"max_concurrency":p.max_concurrency,"max_duration_ms":p.max_duration_ms});
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .data_proposal_replay("grant", &intent, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(p.workspace_id);
            }
            "tasks.start" => {
                let p: CreateSession = params(request.params)?;
                if self.store.has_task_start(&p.task_id)? {
                    return Ok(vec![]);
                }
                // Follow ordinary Session admission's workspace observation
                // path; the Store additionally requires the Task's own Git binding.
                ids.push(p.workspace_id);
            }
            "sessions.create" => {
                let p: CreateSession = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_ref() {
                    use rusqlite::OptionalExtension;
                    let old: Option<String> = self
                        .store
                        .conn
                        .query_row(
                            "SELECT id FROM sessions WHERE task_id=?1 AND idempotency_key=?2",
                            rusqlite::params![p.task_id, key],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(crate::storage::db_error)?;
                    if old.is_some() {
                        return Ok(vec![]);
                    }
                }
                ids.push(p.workspace_id);
            }
            "sessions.send" | "sessions.send_recoverable" => {
                let p: SendSession = params(request.params)?;
                let key = request.idempotency_key.as_deref().ok_or_else(invalid)?;
                let revision = request.expected_revision.ok_or_else(invalid)?;
                if self
                    .store
                    .recover_session_send(&p.session_id, &p.text, revision, key)?
                    .is_some()
                {
                    return Ok(vec![]);
                }
                ids.push(self.store.get_session(&p.session_id)?.workspace_id);
            }
            "goal_planning.prepare" | "goal_planning.start" => {
                let is_start = request.method == "goal_planning.start";
                let scope_id = if is_start {
                    let p: crate::goal_store::GoalPlanningStartRequest = params(request.params)?;
                    let key = request.idempotency_key.as_deref().ok_or_else(invalid)?;
                    if request.expected_revision.is_none() {
                        return Err(invalid());
                    }
                    if self.store.goal_planning_start_replay(&p, key)?.is_some() {
                        return Ok(vec![]);
                    }
                    p.preparation.query.scope_id
                } else {
                    if request.expected_revision.is_some() || request.idempotency_key.is_some() {
                        return Err(invalid());
                    }
                    params::<crate::goal_store::GoalPlanningPrepareRequest>(request.params)?
                        .query
                        .scope_id
                };
                if self.has_provider_workers()
                    || self.command_workers.has_workers()
                    || self.data_workers.has_workers()
                    || self.graph_workers.has_workers()
                {
                    return Err(CoreError::new(
                        "WORKSPACE_BUSY",
                        "Stop active owned execution before preparing a planning run",
                    ));
                }
                ids.push(self.store.get_goal_scope(&scope_id)?.workspace_id);
            }
            "goal_plans.draft"
            | "goal_plans.draft_multi"
            | "goal_plans.advice_context"
            | "goal_plans.advice_import" => {
                if request.expected_revision.is_some() || request.idempotency_key.is_some() {
                    return Err(invalid());
                }
                if self.has_provider_workers()
                    || self.command_workers.has_workers()
                    || self.data_workers.has_workers()
                    || self.graph_workers.has_workers()
                {
                    return Err(CoreError::new(
                        "WORKSPACE_BUSY",
                        "Stop active owned execution before validating a new plan draft",
                    ));
                }
                let scope_id = if request.method == "goal_plans.draft" {
                    params::<crate::goal_store::GoalPlanDraftRequest>(request.params)?.scope_id
                } else if request.method == "goal_plans.draft_multi" {
                    params::<crate::goal_store::GoalMultiPlanDraftRequest>(request.params)?.scope_id
                } else if request.method == "goal_plans.advice_context" {
                    params::<crate::goal_store::GoalPlanAdviceQuery>(request.params)?.scope_id
                } else {
                    params::<crate::goal_store::GoalPlanAdviceImportRequest>(request.params)?
                        .query
                        .scope_id
                };
                ids.push(self.store.get_goal_scope(&scope_id)?.workspace_id);
            }
            "goal_plans.propose" | "goal_plans.revise" => {
                let p: crate::goal_store::GoalPlanRawSubmission = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    let scope = format!("goal:{}:plan", p.scope_id);
                    let old: bool = self
                        .store
                        .conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM idempotency WHERE scope=?1 AND key=?2)",
                            rusqlite::params![scope, key],
                            |r| r.get(0),
                        )
                        .map_err(crate::storage::db_error)?;
                    if old {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_goal_scope(&p.scope_id)?.workspace_id);
            }
            "goal_node_approvals.propose" => {
                let p: crate::goal_store::GraphNodeApprovalSelection = params(request.params)?;
                if let (Some(revision), Some(key)) = (
                    request.expected_revision,
                    request.idempotency_key.as_deref(),
                ) {
                    if self
                        .store
                        .node_proposal_replay(&p, revision, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                let run = self.store.goal_graph_summary(&p.run_id)?.run;
                ids.push(self.store.get_goal_scope(&run.scope_id)?.workspace_id);
            }
            "goal_graph_runs.propose" => {
                let p: crate::goal_store::GraphRunSelection = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .graph_execution_proposal_replay(&p, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_goal_scope(&p.scope_id)?.workspace_id);
            }
            "goal_runs.propose" => {
                let p: crate::goal_store::GoalRunSelection = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .goal_execution_proposal_replay(&p, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_goal_scope(&p.scope_id)?.workspace_id);
            }
            "goal_graph_runs.advance_plan" => {
                let p: crate::goal_store::GoalPlanAdvance = params(request.params)?;
                if let (Some(key), Some(rev)) = (
                    request.idempotency_key.as_deref(),
                    request.expected_revision,
                ) {
                    if self
                        .store
                        .graph_plan_advance_replay(&p, rev, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                let r = self.store.goal_graph_summary(&p.run_id)?.run;
                ids.push(self.store.get_goal_scope(&r.scope_id)?.workspace_id);
            }
            "goal_runs.advance_plan" => {
                let p: crate::goal_store::GoalPlanAdvance = params(request.params)?;
                if let (Some(key), Some(revision)) = (
                    request.idempotency_key.as_deref(),
                    request.expected_revision,
                ) {
                    if self
                        .store
                        .goal_plan_advance_replay(&p, revision, key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                let run = self.store.get_goal_run(&p.run_id)?;
                ids.push(self.store.get_goal_scope(&run.scope_id)?.workspace_id);
            }
            "goal_runs.dispatch" | "goal_graph_runs.dispatch" => {
                let graph = request.method == "goal_graph_runs.dispatch";
                let p: crate::goal_store::GoalRunDispatch = params(request.params)?;
                if let (Some(key), Some(revision)) = (
                    request.idempotency_key.as_deref(),
                    request.expected_revision,
                ) {
                    if !graph && self.store.goal_advance_replay(&p, revision, key)?.is_some() {
                        return Ok(vec![]);
                    }
                }
                let run = if graph {
                    self.store.goal_graph_summary(&p.run_id)?.run
                } else {
                    self.store.get_goal_run(&p.run_id)?
                };
                ids.push(self.store.get_goal_scope(&run.scope_id)?.workspace_id);
            }
            "goal_plans.ready_preview" => {
                let p: GoalScopeId = params(request.params)?;
                ids.push(self.store.get_goal_scope(&p.scope_id)?.workspace_id);
            }
            "goal_scopes.propose" => {
                let p: crate::goal_store::GoalScopeSelection = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .data_proposal_replay("goal", &json!(p), key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.extend(self.store.get_grant(&p.grant_id)?.scope.workspace_ids);
            }
            "validation_policies.propose" => {
                let p: crate::validation::ValidationSelection = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .data_proposal_replay("validation", &json!(p), key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_session(&p.session_id)?.workspace_id);
            }
            "data_validation_policies.propose" => {
                let p: crate::data_validation::DataValidationSelection = params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .data_proposal_replay("data_validation", &json!(p), key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_session(&p.session_id)?.workspace_id);
            }
            "command_validation_policies.propose" => {
                let p: crate::command_validation::CommandValidationSelection =
                    params(request.params)?;
                if let Some(key) = request.idempotency_key.as_deref() {
                    if self
                        .store
                        .data_proposal_replay("command_validation", &json!(p), key)?
                        .is_some()
                    {
                        return Ok(vec![]);
                    }
                }
                ids.push(self.store.get_session(&p.session_id)?.workspace_id);
            }
            "validations.run" | "data_validations.run" | "command_validations.run" => {
                let p: ValidationPolicyId = params(request.params)?;
                let table = match request.method.as_str() {
                    "validations.run" => "validation_runs",
                    "data_validations.run" => "data_validation_runs",
                    _ => "command_validation_runs",
                };
                if let Some(key) = request.idempotency_key.as_ref() {
                    let q=format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE policy_id=?1 AND idempotency_key=?2)");
                    if self
                        .store
                        .conn
                        .query_row(&q, rusqlite::params![p.policy_id, key], |r| {
                            r.get::<_, bool>(0)
                        })
                        .map_err(crate::storage::db_error)?
                    {
                        return Ok(vec![]);
                    }
                }
                let workspace = match request.method.as_str() {
                    "validations.run" => {
                        self.store.get_validation_policy(&p.policy_id)?.workspace_id
                    }
                    "data_validations.run" => {
                        self.store
                            .get_data_validation_policy(&p.policy_id)?
                            .workspace_id
                    }
                    _ => {
                        self.store
                            .get_command_validation_policy(&p.policy_id)?
                            .workspace_id
                    }
                };
                ids.push(workspace);
            }
            "factory_runs.start" => {
                let p: FactoryScopeId = params(request.params)?;
                let scope = self.store.get_factory_scope(&p.scope_id)?;
                if self
                    .store
                    .factory_start_replay(
                        &p.scope_id,
                        request.expected_revision.ok_or_else(invalid)?,
                        request.idempotency_key.as_deref().ok_or_else(invalid)?,
                    )?
                    .is_none()
                {
                    ids.extend(scope.bindings.approved_grant.scope.workspace_ids);
                }
            }
            "approvals.finalize" | "approvals.decline" => {
                let p: ProposalId = params(request.params)?;
                let raw: Option<String> = {
                    use rusqlite::OptionalExtension;
                    self.store.conn.query_row("SELECT document FROM approval_proposals WHERE id=?1 AND result IS NULL AND octet_length(document)<=4194304",[p.proposal_id],|r|r.get(0)).optional().map_err(crate::storage::db_error)?
                };
                if let Some(raw) = raw {
                    let proposal: crate::sessions::ApprovalProposal = crate::storage::decode(&raw)?;
                    match proposal.kind.as_str() {
                        "factory" => {
                            // Declining pending authority performs no input read
                            // and must remain available while its read is owned.
                            if request.method == "approvals.decline" {
                                return Ok(vec![]);
                            }
                            if let Some(id) = proposal.snapshot["selection"]["grant_id"].as_str() {
                                ids.extend(self.store.get_grant(id)?.scope.workspace_ids);
                            }
                            if let Some(workspaces) =
                                proposal.snapshot["bindings"]["workspaces"].as_array()
                            {
                                if workspaces.len() > 1 {
                                    return Err(invalid());
                                }
                                for workspace in workspaces {
                                    ids.push(
                                        workspace["id"].as_str().ok_or_else(invalid)?.to_owned(),
                                    );
                                }
                            }
                        }

                        "goal_execution" | "goal_graph_execution" => {
                            if let Some(id) = proposal.snapshot["intent"]["scope_id"].as_str() {
                                ids.push(self.store.get_goal_scope(id)?.workspace_id);
                            }
                        }
                        "goal_node_acceptance" => {
                            if let Some(id) =
                                proposal.snapshot["run_binding"]["workspace_id"].as_str()
                            {
                                ids.push(id.to_owned());
                            }
                        }
                        "goal" => {
                            if let Some(id) = proposal.snapshot["intent"]["grant_id"].as_str() {
                                ids.extend(self.store.get_grant(id)?.scope.workspace_ids);
                            }
                        }
                        "grant" => {
                            if let Some(id) = proposal.snapshot["intent"]["workspace_id"].as_str() {
                                ids.push(id.to_owned())
                            }
                        }
                        "validation" | "data_validation" | "command_validation" => {
                            if let Some(session) =
                                proposal.snapshot["intent"]["session_id"].as_str()
                            {
                                ids.push(self.store.get_session(session)?.workspace_id)
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        ids.sort();
        ids.dedup();
        self.store.prepare_data_input_contexts(&ids)
    }
    fn factory_context_for_request(
        &self,
        raw: &str,
    ) -> Result<Option<crate::factory::FactoryReadPlan>> {
        let request: Request = serde_json::from_str(raw).map_err(|_| invalid())?;
        if request.token != self.token || request.api_version != API_VERSION {
            return Ok(None);
        }
        let derived = self.store.prepare_factory_goal_read_for_request(
            &request.method,
            &request.params,
            request.expected_revision,
            request.idempotency_key.as_deref(),
            raw,
        )?;
        let plan = if derived.is_some() {
            derived
        } else if matches!(
            request.method.as_str(),
            "factory_scopes.propose"
                | "factory_runs.start"
                | "approvals.finalize"
                | "factory_child_plans.context"
                | "factory_child_plans.submit"
        ) {
            self.store.prepare_factory_owner_read(
                &request.method,
                &request.params,
                request.expected_revision,
                request.idempotency_key.as_deref(),
                raw,
                None,
            )?
        } else {
            None
        };
        if plan.is_some() {
            if (!plan.as_ref().is_some_and(|p| p.is_child_planning())
                && (self.has_provider_workers()
                    || self.command_workers.has_workers()
                    || self.graph_workers.has_workers()))
                || self.data_workers.has_workers()
            {
                return Err(CoreError::new("WORKSPACE_BUSY","Stop active workers before a new Factory owner read; historical exact-key replies remain available"));
            }
            self.data_workers.runtime_privacy_pin()?;
        }
        Ok(plan)
    }
    fn graph_context_for_request(
        &self,
        raw: &str,
    ) -> Result<Option<crate::goal_store::GraphReadContext>> {
        let request: Request = serde_json::from_str(raw).map_err(|_| invalid())?;
        if request.token != self.token || request.api_version != API_VERSION {
            return Ok(None);
        }
        self.store.graph_request_read_context(
            &request.method,
            &request.params,
            request.expected_revision,
            request.idempotency_key.as_deref(),
        )
    }
    fn ready_error(&self, raw: &str, error: CoreError) -> Value {
        #[cfg(debug_assertions)]
        self.trace_goal_stage(
            "ready_error",
            None,
            goal_diagnostics::method_tag(raw),
            Some(&error.code),
        );
        let request_id = response_request_id(raw);
        json!({"request_id":request_id,"error":error,"revision":self.store.sequence().unwrap_or(0),"warnings":[]})
    }
    fn handle_ready_request(&mut self, job: ReadyRequest) {
        if Instant::now() > job.deadline {
            if job.factory_dispatch.is_some() {
                self.finish_factory_ticket_error(
                    job,
                    CoreError::new(
                        "RESOURCE_LIMIT",
                        "Queued private Factory dispatch expired before admission",
                    ),
                );
                return;
            }
            let _ = job.reply.try_send(json!({"request_id":response_request_id(&job.raw),"error":CoreError::new("RESOURCE_LIMIT","Queued request expired before admission"),"revision":0,"warnings":[]}));
            return;
        }
        if job.factory_dispatch.is_none() {
            match self.integration_start_for_request(&job.raw, job.deadline) {
                Err(error) => {
                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    return;
                }
                Ok(Some(view)) => {
                    let _ = job
                        .reply
                        .try_send(self.ready_success(&job.raw, json!(view)));
                    return;
                }
                Ok(None) => (),
            }
            match self.integration_targets_for_request(&job.raw) {
                Err(error) => {
                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    return;
                }
                Ok(Some(plan)) => {
                    if let Err(failure) = self.integration_workers.defer_targets(plan, job) {
                        let (error, job) = *failure;
                        let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    }
                    return;
                }
                Ok(None) => (),
            }
            match self.integration_read_for_request(&job.raw) {
                Err(error) => {
                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    return;
                }
                Ok(Some(plan)) => {
                    if let Err(failure) = self.integration_workers.defer_read(plan, job) {
                        let (error, job) = *failure;
                        let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    }
                    return;
                }
                Ok(None) => (),
            }
        }
        if let Some(ticket) = job.factory_dispatch.as_ref() {
            #[cfg(debug_assertions)]
            let phase_clock = Instant::now();
            let watch = (ticket.scope_id().to_owned(), ticket.scope_revision());
            let contexts = {
                if !ticket.for_request(&job.raw) {
                    Err(CoreError::new(
                        "AUTH_REQUIRED",
                        "Private Factory ticket does not match its exact request",
                    ))
                } else {
                    self.store.factory_ticket_data_contexts(ticket)
                }
            };
            #[cfg(debug_assertions)]
            goal_diagnostics::emit(
                "factory_admission_phase",
                Some(phase_clock.elapsed()),
                [false; 6],
                1,
                contexts.as_ref().err().map(|error| error.code.as_str()),
            );
            match contexts {
                Err(error) => self.finish_factory_ticket_error(job, error),
                Ok(contexts) if !contexts.is_empty() => {
                    #[cfg(debug_assertions)]
                    let phase_clock = Instant::now();
                    if let Err(failure) = self.data_workers.defer(contexts, None, None, job) {
                        let (error, job) = *failure;
                        self.finish_factory_ticket_error(job, error);
                    } else {
                        self.data_workers.watch_factory(&watch.0, watch.1);
                    }
                    #[cfg(debug_assertions)]
                    goal_diagnostics::emit(
                        "factory_admission_phase",
                        Some(phase_clock.elapsed()),
                        [false; 6],
                        2,
                        None,
                    );
                }
                Ok(_) => self.execute_factory_ticket(job),
            }
            return;
        }
        if serde_json::from_str::<Value>(&job.raw)
            .ok()
            .is_some_and(|v| v.get("scoped_token").is_some())
        {
            let contexts = (|| {
                let request: FactoryScopedRequest =
                    params(serde_json::from_str(&job.raw).map_err(|_| invalid())?)?;
                if request.api_version != 1
                    || request.request_id.is_empty()
                    || request.request_id.len() > 128
                    || !matches!(
                        request.method.as_str(),
                        "delegate_task"
                            | "get_task_status"
                            | "get_task_result"
                            | "cancel_task"
                            | "submit_child_plan"
                            | "execute_child_goal"
                            | "advance_child_goal"
                    )
                {
                    return Err(CoreError::new(
                        "AUTH_REQUIRED",
                        "Only the fixed scoped Factory methods can request a data observation",
                    ));
                }
                let prepared = self
                    .store
                    .factory_scoped_data_contexts(&request.handle_id, &request.scoped_token)?;
                let plan = if request.method == "submit_child_plan" {
                    let p: crate::factory::FactoryChildPlanSubmission = params(request.params)?;
                    Some(self.store.prepare_factory_scoped_child_plan_read(
                        &request.handle_id,
                        &request.scoped_token,
                        &p,
                        &job.raw,
                    )?)
                } else if matches!(
                    request.method.as_str(),
                    "execute_child_goal" | "advance_child_goal"
                ) {
                    let task = if request.method == "execute_child_goal" {
                        params::<crate::factory::FactoryChildGoalSubmission>(request.params)?
                            .task_id
                    } else {
                        params::<crate::factory::FactoryChildGoalAdvanceSubmission>(request.params)?
                            .request
                            .task_id
                    };
                    Some(self.store.prepare_factory_scoped_child_goal_read(
                        &request.handle_id,
                        &request.scoped_token,
                        &task,
                        &job.raw,
                    )?)
                } else {
                    None
                };
                Ok((prepared, plan))
            })();
            match contexts {
                Err(_) => {
                    let response = self.handle_factory_scoped(&job.raw);
                    let _ = job.reply.try_send(response);
                }
                Ok((prepared, plan)) if !prepared.inputs.is_empty() || plan.is_some() => {
                    if let Err(failure) = self.data_workers.defer(prepared.inputs, None, plan, job)
                    {
                        let (error, job) = *failure;
                        let _ = job
                            .reply
                            .try_send(self.factory_ready_error(&job.raw, error));
                    } else {
                        self.data_workers
                            .watch_factory(&prepared.scope_id, prepared.revision);
                    }
                }
                Ok(_) => {
                    let response = self.handle_factory_scoped(&job.raw);
                    let _ = job.reply.try_send(response);
                }
            }
            return;
        }

        #[cfg(debug_assertions)]
        let factory_clock = Instant::now();
        let factory = match self.factory_context_for_request(&job.raw) {
            Ok(plan) => plan,
            Err(error) => {
                #[cfg(debug_assertions)]
                self.trace_goal_stage(
                    "factory_preflight",
                    Some(factory_clock.elapsed()),
                    goal_diagnostics::method_tag(&job.raw),
                    Some(&error.code),
                );
                let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                return;
            }
        };
        #[cfg(debug_assertions)]
        self.trace_goal_stage(
            "factory_preflight",
            Some(factory_clock.elapsed()),
            goal_diagnostics::method_tag(&job.raw),
            None,
        );
        #[cfg(debug_assertions)]
        let graph_clock = Instant::now();
        let graph = match self.graph_context_for_request(&job.raw) {
            Ok(g) => g,
            Err(error) => {
                #[cfg(debug_assertions)]
                self.trace_goal_stage(
                    "graph_preflight",
                    Some(graph_clock.elapsed()),
                    goal_diagnostics::method_tag(&job.raw),
                    Some(&error.code),
                );
                let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                return;
            }
        };
        #[cfg(debug_assertions)]
        self.trace_goal_stage(
            "graph_preflight",
            Some(graph_clock.elapsed()),
            goal_diagnostics::method_tag(&job.raw),
            None,
        );
        #[cfg(debug_assertions)]
        let data_clock = Instant::now();
        let contexts = self.data_contexts_for_request(&job.raw);
        #[cfg(debug_assertions)]
        self.trace_goal_stage(
            "data_context",
            Some(data_clock.elapsed()),
            goal_diagnostics::method_tag(&job.raw),
            contexts.as_ref().err().map(|e| e.code.as_str()),
        );
        match contexts {
            Err(error) => {
                let _ = job.reply.try_send(self.ready_error(&job.raw, error));
            }
            Ok(contexts) if !contexts.is_empty() || graph.is_some() || factory.is_some() => {
                if let Err(failure) = self.data_workers.defer(contexts, graph, factory, job) {
                    let (error, job) = *failure;
                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                }
            }
            Ok(_) => {
                match factory_history_query(&job.raw, &self.token) {
                    Ok(Some((request_id, query))) => {
                        if let Err(failure) =
                            self.history_workers
                                .start(&self.store, query, request_id, job)
                        {
                            let (error, job) = *failure;
                            let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                        }
                        return;
                    }
                    Err(error) => {
                        let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                        return;
                    }
                    Ok(None) => {}
                }
                let response = self.handle_observed(&job.raw);
                let _ = job.reply.try_send_observed(response);
            }
        }
    }
    fn finish_data_admission(&mut self) {
        use crate::data_workspace_workers::CompletedDataRequest;
        let Some(completed) = self.data_workers.take_admission() else {
            return;
        };
        #[cfg(debug_assertions)]
        if let CompletedDataRequest::Input(job, result) = &completed {
            self.trace_goal_stage(
                "input_read_done",
                None,
                goal_diagnostics::method_tag(&job.raw),
                result.as_ref().as_ref().err().map(|e| e.code.as_str()),
            );
        }
        match completed {
            CompletedDataRequest::Input(job, result) => match *result {
                Err(error) => {
                    if job.factory_dispatch.is_some() {
                        self.finish_factory_ticket_error(job, error);
                    } else {
                        let _ = job
                            .reply
                            .try_send(self.factory_ready_error(&job.raw, error));
                    }
                }
                Ok(mut witness) => {
                    if Instant::now() > job.deadline || !witness.for_request(&job.raw) {
                        let error = CoreError::new(
                            "DEADLINE_EXCEEDED",
                            "Data observation expired or belongs to another exact request",
                        );
                        if job.factory_dispatch.is_some() {
                            self.finish_factory_ticket_error(job, error);
                        } else {
                            let _ = job
                                .reply
                                .try_send(self.factory_ready_error(&job.raw, error));
                        }
                        return;
                    }
                    debug_assert!(self.store.data_input.is_none());
                    self.store.graph_input = witness.graph.take();
                    self.store.data_input = Some(witness);
                    if job.factory_dispatch.is_some() {
                        self.execute_factory_ticket(job);
                        self.store.data_input = None;
                        self.store.graph_input = None;
                        return;
                    }
                    if serde_json::from_str::<Value>(&job.raw)
                        .ok()
                        .is_some_and(|v| v.get("scoped_token").is_some())
                    {
                        let response = self.handle_factory_scoped(&job.raw);
                        self.store.data_input = None;
                        self.store.graph_input = None;
                        let _ = job.reply.try_send(response);
                        return;
                    }
                    let request = serde_json::from_str::<Request>(&job.raw)
                        .expect("authenticated deferred request");
                    if request.method == "data_validations.run" {
                        let plan = (|| {
                            let p: ValidationPolicyId = params(request.params)?;
                            self.store.prepare_data_validation(
                                &p.policy_id,
                                request.expected_revision.ok_or_else(invalid)?,
                                &request.idempotency_key.ok_or_else(invalid)?,
                            )
                        })();
                        let witness = self.store.data_input.take().unwrap();
                        match plan {
                            Err(error) => {
                                let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                            }
                            Ok(crate::data_validation::DataValidationPlan::Replay(record)) => {
                                let _ = job
                                    .reply
                                    .try_send(self.ready_success(&job.raw, json!(record)));
                            }
                            Ok(crate::data_validation::DataValidationPlan::Check(prepared)) => {
                                if let Err(failure) =
                                    self.data_workers.validate_data(prepared, witness, job)
                                {
                                    let (error, job) = *failure;
                                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                                }
                            }
                        }
                    } else if request.method == "validations.run" {
                        let plan = (|| {
                            let p: ValidationPolicyId = params(request.params)?;
                            self.store.prepare_artifact_validation(
                                &p.policy_id,
                                request.expected_revision.ok_or_else(invalid)?,
                                &request.idempotency_key.ok_or_else(invalid)?,
                            )
                        })();
                        let witness = self.store.data_input.take().unwrap();
                        match plan {
                            Err(error) => {
                                let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                            }
                            Ok(crate::validation::ArtifactValidationPlan::Replay(record)) => {
                                let _ = job
                                    .reply
                                    .try_send(self.ready_success(&job.raw, json!(record)));
                            }
                            Ok(crate::validation::ArtifactValidationPlan::Check(prepared)) => {
                                if let Err(failure) =
                                    self.data_workers.validate_integrity(prepared, witness, job)
                                {
                                    let (error, job) = *failure;
                                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                                }
                            }
                        }
                    } else {
                        let response = self.handle_observed(&job.raw);
                        self.store.data_input = None;
                        self.store.graph_input = None;
                        let _ = job.reply.try_send_observed(response);
                    }
                }
            },
            CompletedDataRequest::Validation(job, result) => {
                match *result {
                    Err(error) => {
                        let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                    }
                    Ok((checked, witness)) => {
                        if Instant::now() > job.deadline || !witness.for_request(&job.raw) {
                            let _=job.reply.try_send(self.ready_error(&job.raw,CoreError::new("DEADLINE_EXCEEDED","Data validation receipt arrived after its exact request deadline")));
                            return;
                        }
                        debug_assert!(self.store.data_input.is_none());
                        self.store.data_input = Some(witness);
                        let record = self.store.finish_data_validation(checked);
                        self.store.data_input = None;
                        let response = match record {
                            Ok(record) => self.ready_success(&job.raw, json!(record)),
                            Err(error) => self.ready_error(&job.raw, error),
                        };
                        let _ = job.reply.try_send(response);
                    }
                }
            }
            CompletedDataRequest::Integrity(job, result) => match *result {
                Err(error) => {
                    let _ = job.reply.try_send(self.ready_error(&job.raw, error));
                }
                Ok((checked, witness)) => {
                    if Instant::now() > job.deadline || !witness.for_request(&job.raw) {
                        let _ = job.reply.try_send(self.ready_error(
                            &job.raw,
                            CoreError::new(
                                "DEADLINE_EXCEEDED",
                                "Integrity receipt arrived after its exact request deadline",
                            ),
                        ));
                        return;
                    }
                    debug_assert!(self.store.data_input.is_none());
                    self.store.data_input = Some(witness);
                    let record = self.store.finish_artifact_validation(checked);
                    self.store.data_input = None;
                    let response = match record {
                        Ok(record) => self.ready_success(&job.raw, json!(record)),
                        Err(error) => self.ready_error(&job.raw, error),
                    };
                    let _ = job.reply.try_send(response);
                }
            },
        }
    }
    fn ready_success(&self, raw: &str, result: Value) -> Value {
        let request_id = response_request_id(raw);
        json!({"request_id":request_id,"result":result,"revision":self.store.sequence().unwrap_or(0),"warnings":[]})
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalRunId {
    run_id: String,
}
impl Daemon {
    #[cfg(debug_assertions)]
    fn trace_goal_stage(
        &self,
        stage: &'static str,
        elapsed: Option<Duration>,
        count: usize,
        code: Option<&str>,
    ) {
        let (worker, retained) = self.data_workers.diagnostic_worker_state();
        goal_diagnostics::emit(
            stage,
            elapsed,
            [
                worker,
                retained,
                self.graph_workers.has_workers(),
                self.goal_pending.is_some(),
                self.factory_pending.is_some(),
                self.supervisor.has_workers(),
            ],
            count,
            code,
        );
    }
    fn service_goal_stop_requests(&mut self) -> Result<()> {
        for id in self.store.goal_stop_requests()? {
            self.supervisor.cancel(&id);
        }
        Ok(())
    }
    fn service_hinted_goal_stops(&mut self) -> Result<()> {
        if self.supervisor.take_goal_stop_hint() {
            self.service_goal_stop_requests()?;
        }
        Ok(())
    }
    fn tick_goals(&mut self) -> Result<()> {
        // This mandatory outer sweep remains fresh even without any hint.
        let _ = self.supervisor.take_goal_stop_hint();
        self.service_goal_stop_requests()?;
        #[cfg(debug_assertions)]
        self.trace_goal_stage("goal_after_stops", None, 0, None);
        if let Some((id, receiver)) = self.goal_pending.take() {
            match receiver.try_recv() {
                Ok(response) => {
                    let (response, admission) = response.into_parts();
                    #[cfg(debug_assertions)]
                    if response["error"]["code"] == "BUDGET_UNKNOWN" {
                        goal_diagnostics::emit(
                            "goal_budget_denied",
                            None,
                            [false; 6],
                            goal_diagnostics::budget_reason_tag(
                                response["error"]["message"].as_str(),
                            ),
                            Some("BUDGET_UNKNOWN"),
                        );
                    }
                    #[cfg(debug_assertions)]
                    self.trace_goal_stage(
                        "goal_pending_reply",
                        None,
                        0,
                        response["error"]["code"].as_str(),
                    );
                    if let Some(code) = response["error"]["code"].as_str() {
                        if !matches!(code, "STALE_REVISION" | "WORKSPACE_BUSY") {
                            self.store.block_goal_run_observed(
                                &id,
                                code,
                                response["error"]["details_ref"].as_str(),
                                admission.as_ref(),
                            )?;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.goal_pending = Some((id, receiver));
                    #[cfg(debug_assertions)]
                    self.trace_goal_stage("goal_pending_empty", None, 0, None);
                    return Ok(());
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    #[cfg(debug_assertions)]
                    self.trace_goal_stage(
                        "goal_pending_disconnect",
                        None,
                        0,
                        Some("INTERNAL_ADVANCE_INTERRUPTED"),
                    );
                    self.store
                        .block_goal_run(&id, "INTERNAL_ADVANCE_INTERRUPTED", None)?;
                }
            }
        }
        if self.data_workers.has_workers() || self.graph_workers.has_workers() {
            #[cfg(debug_assertions)]
            self.trace_goal_stage("goal_lane_busy", None, 0, None);
            return Ok(());
        }
        let mut next = None;
        for r in self.store.active_goal_runs()? {
            #[cfg(debug_assertions)]
            let ready_clock = Instant::now();
            let needs = self.store.goal_run_needs_advance(&r.id);
            #[cfg(debug_assertions)]
            self.trace_goal_stage(
                "goal_needs_advance",
                Some(ready_clock.elapsed()),
                usize::from(needs.as_ref().is_ok_and(|b| *b)),
                needs.as_ref().err().map(|e| e.code.as_str()),
            );
            if needs? {
                next = Some(r);
                break;
            }
        }
        let Some(run) = next else { return Ok(()) };
        #[cfg(debug_assertions)]
        self.trace_goal_stage("goal_selected", None, 1, None);
        let ledger = self.store.sequence()?;
        let method = if self.store.is_goal_graph_run(&run.id)? {
            "goal_graph_runs.dispatch"
        } else {
            "goal_runs.dispatch"
        };
        let raw=serde_json::to_string(&json!({"api_version":API_VERSION,"request_id":Uuid::new_v4().to_string(),"token":self.token,"method":method,"params":{"run_id":run.id,"expected_ledger_revision":ledger},"expected_revision":run.revision,"idempotency_key":format!("goal-advance:{}:{}:{}",run.id,run.revision,ledger)})).map_err(|_|CoreError::new("INTERNAL_ERROR","Cannot construct private Goal advancement"))?;
        let (reply, receive) = mpsc::sync_channel(1);
        self.goal_pending = Some((run.id, receive));
        self.handle_ready_request(ReadyRequest {
            raw,
            reply: ReadyReply::Goal(reply),
            deadline: Instant::now() + Duration::from_secs(60),
            factory_dispatch: None,
        });
        Ok(())
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FactoryScopeId {
    scope_id: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FactoryRootTaskId {
    root_task_id: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FactoryScopedRequest {
    api_version: u32,
    request_id: String,
    handle_id: String,
    scoped_token: String,
    method: String,
    params: Value,
    #[serde(default)]
    expected_revision: Option<u64>,
    #[serde(default)]
    idempotency_key: Option<String>,
}
impl Daemon {
    fn handle_factory_scoped(&mut self, raw: &str) -> Value {
        let request = match serde_json::from_str::<FactoryScopedRequest>(raw) {
            Ok(r) => r,
            Err(_) => {
                return json!({"request_id":null,"error":CoreError::new("AUTH_REQUIRED","Only the fixed scoped Factory envelope is accepted"),"revision":0,"warnings":[]})
            }
        };
        let id = request.request_id.clone();
        if request.api_version != 1
            || id.is_empty()
            || id.len() > 128
            || !matches!(
                request.method.as_str(),
                "delegate_task"
                    | "get_task_status"
                    | "get_task_result"
                    | "cancel_task"
                    | "submit_child_plan"
                    | "execute_child_goal"
                    | "advance_child_goal"
            )
        {
            return json!({"request_id":id,"error":CoreError::new("AUTH_REQUIRED","Scoped Factory callers cannot access owner approval, configuration or arbitrary IPC"),"revision":0,"warnings":[]});
        }
        // workspaces.resolve is an owner IPC read, never a scoped companion tool.
        let caller = match self
            .store
            .authenticate_factory_handle(&request.handle_id, &request.scoped_token)
        {
            Ok(c) => c,
            Err(_) => {
                return json!({"request_id":id,"error":CoreError::new("AUTH_REQUIRED","Factory scoped credential is unavailable, expired or does not own this active session"),"revision":0,"warnings":[]})
            }
        };
        let result = (|| match request.method.as_str() {
            "delegate_task" => {
                if request.expected_revision.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryDelegateRequest = params(request.params)?;
                self.store.factory_delegate(
                    caller,
                    &p,
                    &request.idempotency_key.ok_or_else(invalid)?,
                )
            }
            "get_task_status" => {
                if request.expected_revision.is_some() || request.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryTaskRequest = params(request.params)?;
                self.store.factory_status(&caller, &p.task_id)
            }
            "get_task_result" => {
                if request.expected_revision.is_some() || request.idempotency_key.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryTaskRequest = params(request.params)?;
                self.store.factory_result(&caller, &p.task_id)
            }
            "submit_child_plan" => {
                if request.expected_revision.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryChildPlanSubmission = params(request.params)?;
                self.store.factory_submit_child_plan(
                    caller,
                    &p,
                    &request.idempotency_key.ok_or_else(invalid)?,
                )
            }
            "execute_child_goal" => {
                if request.expected_revision.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryChildGoalSubmission = params(request.params)?;
                self.store.factory_execute_child_goal(
                    caller,
                    &p,
                    &request.idempotency_key.ok_or_else(invalid)?,
                )
            }
            "advance_child_goal" => {
                if request.expected_revision.is_some() {
                    return Err(invalid());
                }
                let p: crate::factory::FactoryChildGoalAdvanceSubmission = params(request.params)?;
                self.store.factory_advance_child_goal(
                    caller,
                    &p,
                    &request.idempotency_key.ok_or_else(invalid)?,
                )
            }
            "cancel_task" => {
                let p: crate::factory::FactoryTaskRequest = params(request.params)?;
                self.store.factory_cancel_task(
                    &caller,
                    &p.task_id,
                    request.expected_revision.ok_or_else(invalid)?,
                    &request.idempotency_key.ok_or_else(invalid)?,
                )
            }
            _ => Err(invalid()),
        })();
        match result {
            Ok(outcome) => {
                if request.method == "delegate_task" {
                    if let Some(task) = outcome.result["task_id"].as_str() {
                        self.factory_queue_clocks
                            .entry(task.to_owned())
                            .or_insert_with(|| FactoryQueueClock::initial(Instant::now()));
                    }
                }
                for session in outcome.stops {
                    self.supervisor.cancel(&session);
                }
                json!({"request_id":id,"result":outcome.result,"revision":self.store.sequence().unwrap_or(0),"warnings":[]})
            }
            Err(error) => {
                json!({"request_id":id,"error":error,"revision":self.store.sequence().unwrap_or(0),"warnings":[]})
            }
        }
    }
}

impl Daemon {
    fn tick_factory(&mut self) -> Result<()> {
        if let Some((scope, receiver)) = self.factory_pending.take() {
            match receiver.try_recv() {
                Ok(_) => {}
                Err(mpsc::TryRecvError::Empty) => {
                    self.factory_pending = Some((scope, receiver));
                    return Ok(());
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.store.block_factory_run(
                        &scope,
                        CoreError::new(
                            "OUTCOME_UNKNOWN",
                            "Private Factory dispatch result was interrupted; no automatic replay",
                        ),
                    )?;
                }
            }
        }
        if self.data_workers.has_workers()
            || self.graph_workers.has_workers()
            || self.command_workers.has_workers()
        {
            return Ok(());
        }
        #[cfg(debug_assertions)]
        let phase_clock = Instant::now();
        let action = self.store.next_factory_action()?;
        #[cfg(debug_assertions)]
        goal_diagnostics::emit(
            "factory_phase",
            Some(phase_clock.elapsed()),
            [false; 6],
            1,
            None,
        );
        for (task, round, queued_at) in self.store.factory_recovery_queue_epochs.drain(..) {
            FactoryQueueClock::record_recovery(
                &mut self.factory_queue_clocks,
                task,
                round,
                queued_at,
            );
        }
        let Some(action) = action else {
            return Ok(());
        };
        match action {
            crate::factory::FactoryAction::Stop(id) => self.supervisor.cancel(&id),
            crate::factory::FactoryAction::Prompt {
                session_id,
                text,
                context,
            } => {
                #[cfg(debug_assertions)]
                let phase_clock = Instant::now();
                let (raw, ticket) = context.prompt_ticket(session_id, text)?;
                #[cfg(debug_assertions)]
                goal_diagnostics::emit(
                    "factory_phase",
                    Some(phase_clock.elapsed()),
                    [false; 6],
                    5,
                    None,
                );
                self.schedule_factory_ticket(raw, ticket);
            }
            crate::factory::FactoryAction::Launch(context) => {
                let task = context.request().0.to_owned();
                let queued = self
                    .factory_queue_clocks
                    .remove(&task)
                    .map(|clock| clock.queued_at)
                    .unwrap_or_else(Instant::now);
                #[cfg(debug_assertions)]
                let phase_clock = Instant::now();
                let (raw, ticket) = context.ticket(queued)?;
                #[cfg(debug_assertions)]
                goal_diagnostics::emit(
                    "factory_phase",
                    Some(phase_clock.elapsed()),
                    [false; 6],
                    5,
                    None,
                );
                self.schedule_factory_ticket(raw, ticket);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod factory_queue_deadline_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_new_recovery_attempt_counts_its_queue_not_the_old_graph_interval() {
        let base = Instant::now();
        let prepared = base + Duration::from_secs(7);
        let verified_and_committed = prepared + Duration::from_millis(400);
        let observed = base + Duration::from_secs(8);
        let mut clocks = std::collections::HashMap::new();
        clocks.insert("child".into(), FactoryQueueClock::initial(base));
        FactoryQueueClock::record_recovery(&mut clocks, "child".into(), 1, prepared);
        let clock = clocks.remove("child").unwrap();
        assert_eq!(clock.recovery_round, Some(1));
        assert_eq!(
            observed.duration_since(clock.queued_at),
            Duration::from_secs(1)
        );
        assert_eq!(observed.duration_since(base), Duration::from_secs(8));
        assert_eq!(
            observed.duration_since(verified_and_committed),
            Duration::from_millis(600)
        );
        assert!(
            observed.duration_since(clock.queued_at)
                > observed.duration_since(verified_and_committed),
            "the new attempt must also count its pre-commit preparation and authority checks"
        );
        // Neither side is free: the new preparation/wait remains charged;
        // the prior Graph interval remains in its own unchanged reservations.
        assert!(observed.duration_since(clock.queued_at) > Duration::ZERO);
    }

    #[test]
    fn same_or_older_recovery_round_cannot_renew_real_wait_or_deadline() {
        let base = Instant::now();
        let mut clocks = std::collections::HashMap::new();
        FactoryQueueClock::record_recovery(&mut clocks, "child".into(), 2, base);
        FactoryQueueClock::record_recovery(
            &mut clocks,
            "child".into(),
            2,
            base + Duration::from_secs(3),
        );
        FactoryQueueClock::record_recovery(
            &mut clocks,
            "child".into(),
            1,
            base + Duration::from_secs(4),
        );
        let clock = clocks.get("child").unwrap();
        assert_eq!(clock.recovery_round, Some(2));
        assert_eq!(clock.queued_at, base);
        assert_eq!(
            (base + Duration::from_secs(5)).duration_since(clock.queued_at),
            Duration::from_secs(5)
        );
        assert!(
            (base + Duration::from_millis(1500)).duration_since(clock.queued_at)
                > Duration::from_millis(1200)
        );
    }

    #[test]
    fn recovery_epoch_changes_only_its_task_and_initial_queue_replays_keep_it() {
        let base = Instant::now();
        let prepared = base + Duration::from_secs(2);
        let mut clocks = std::collections::HashMap::new();
        clocks.insert("other".into(), FactoryQueueClock::initial(base));
        clocks.insert("child".into(), FactoryQueueClock::initial(base));
        FactoryQueueClock::record_recovery(&mut clocks, "child".into(), 1, prepared);
        clocks
            .entry("child".into())
            .or_insert_with(|| FactoryQueueClock::initial(base + Duration::from_secs(5)));
        assert_eq!(clocks["other"].queued_at, base);
        assert_eq!(clocks["other"].recovery_round, None);
        assert_eq!(clocks["child"].queued_at, prepared);
        assert_eq!(clocks["child"].recovery_round, Some(1));
        assert_eq!(
            (base + Duration::from_secs(8)).duration_since(clocks["child"].queued_at),
            Duration::from_secs(6)
        );
    }

    #[test]
    fn expired_scoped_queue_request_is_rejected_before_authentication_or_any_mutation() {
        let temp = tempfile::Builder::new()
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let runtime = temp.path().canonicalize().unwrap();
        let mut daemon = Daemon::bind(&runtime).unwrap();
        let sequence = daemon.store.sequence().unwrap();
        for method in [
            "delegate_task",
            "get_task_status",
            "get_task_result",
            "cancel_task",
        ] {
            let (send, recv) = std::sync::mpsc::sync_channel(1);
            let deadline = Instant::now();
            std::thread::sleep(Duration::from_millis(2));
            daemon.handle_ready_request(ReadyRequest{raw:json!({"api_version":1,"request_id":"generated-expired-scoped","handle_id":"missing-generated","scoped_token":"0".repeat(64),"method":method,"params":{},"expected_revision":1,"idempotency_key":"never-admit"}).to_string(),reply:ReadyReply::Wire(send),deadline,factory_dispatch:None});
            let response = recv.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(
                response["error"]["code"], "RESOURCE_LIMIT",
                "{method}: {response}"
            );
            assert_eq!(response["revision"], 0);
            assert_eq!(daemon.store.sequence().unwrap(), sequence);
            for table in [
                "factory_task_lineage",
                "factory_delegations",
                "factory_attempts",
                "factory_scoped_handles",
                "idempotency",
            ] {
                let count: i64 = daemon
                    .store
                    .conn
                    .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                    .unwrap();
                assert_eq!(count, 0, "{table}");
            }
        }
    }
}
impl Daemon {
    fn factory_ready_error(&self, raw: &str, error: CoreError) -> Value {
        if serde_json::from_str::<Value>(raw)
            .ok()
            .is_some_and(|v| v.get("scoped_token").is_some())
        {
            let id = serde_json::from_str::<Value>(raw)
                .ok()
                .and_then(|v| v["request_id"].as_str().map(str::to_owned));
            json!({"request_id":id,"error":error,"revision":0,"warnings":[]})
        } else {
            self.ready_error(raw, error)
        }
    }
    fn schedule_factory_ticket(
        &mut self,
        raw: String,
        ticket: crate::factory::FactoryDispatchTicket,
    ) {
        let scope = ticket.scope_id().to_owned();
        let (reply, receive) = mpsc::sync_channel(1);
        self.factory_pending = Some((scope, receive));
        #[cfg(debug_assertions)]
        let phase_clock = Instant::now();
        self.handle_ready_request(ReadyRequest {
            raw,
            reply: ReadyReply::Wire(reply),
            deadline: Instant::now() + Duration::from_secs(60),
            factory_dispatch: Some(ticket),
        });
        #[cfg(debug_assertions)]
        goal_diagnostics::emit(
            "factory_phase",
            Some(phase_clock.elapsed()),
            [false; 6],
            6,
            None,
        );
    }
    fn execute_factory_ticket(&mut self, mut job: ReadyRequest) {
        let Some(ticket) = job.factory_dispatch.take() else {
            return;
        };
        if Instant::now() > job.deadline || !ticket.for_request(&job.raw) {
            job.factory_dispatch = Some(ticket);
            self.finish_factory_ticket_error(
                job,
                CoreError::new(
                    "DEADLINE_EXCEEDED",
                    "Private Factory request expired before dispatch",
                ),
            );
            return;
        }
        let scope = ticket.scope_id().to_owned();
        let prompt_session = ticket.prompt().map(|(id, _)| id.to_owned());
        let result = (|| -> Result<Value> {
            if let Some((id, text)) = ticket.prompt() {
                self.store.factory_ticket_data_contexts(&ticket)?;
                let session = self.store.get_session(id)?;
                let (_, queued) = self.store.send_factory_session(
                    id,
                    text,
                    session.revision,
                    &format!("factory-turn:{}", session.attempt_id),
                )?;
                if queued {
                    self.supervisor.send(id, text)?;
                }
                return Ok(json!({"session_id":id,"turn_queued":queued,"task_accepted":false}));
            }
            let context = ticket.into_context();
            #[cfg(debug_assertions)]
            let phase_clock = Instant::now();
            let (task, workspace, connection, grant) = context.request();
            let args = (
                task.to_owned(),
                workspace.to_owned(),
                connection.to_owned(),
                grant.to_owned(),
            );
            let rev = self.store.get(&args.0)?.revision;
            let s = self.store.create_session_for_factory(
                (
                    &args.0,
                    &args.1,
                    &args.2,
                    &args.3,
                    rev,
                    &format!("factory-attempt:{}:{}", args.0, rev),
                ),
                context,
            )?;
            #[cfg(debug_assertions)]
            goal_diagnostics::emit(
                "factory_admission_phase",
                Some(phase_clock.elapsed()),
                [false; 6],
                3,
                None,
            );
            #[cfg(debug_assertions)]
            let phase_clock = Instant::now();
            if let Err(error) = self.supervisor.launch(&mut self.store, &s.id) {
                self.store.factory_launch_error(&s.id, error)?;
                self.supervisor
                    .record_local_launch_failure(&mut self.store, &s.id)?;
            }
            #[cfg(debug_assertions)]
            goal_diagnostics::emit(
                "factory_admission_phase",
                Some(phase_clock.elapsed()),
                [false; 6],
                4,
                None,
            );
            Ok(json!({"session_id":s.id,"attempt_id":s.attempt_id,"task_accepted":false}))
        })();
        let response = match result {
            Ok(value) => self.ready_success(&job.raw, value),
            Err(error) => {
                if let Some(id) = prompt_session.as_deref() {
                    self.supervisor.cancel(id);
                }
                if let Err(fatal) = self.store.block_factory_run(&scope, error.clone()) {
                    self.factory_fatal_error = Some(fatal);
                }
                self.ready_error(&job.raw, error)
            }
        };
        let _ = job.reply.try_send(response);
    }
    fn finish_factory_ticket_error(&mut self, mut job: ReadyRequest, error: CoreError) {
        if let Some(ticket) = job.factory_dispatch.take() {
            let result = if let Some((session, _)) = ticket.prompt() {
                self.supervisor.cancel(session);
                self.store
                    .block_factory_run(ticket.scope_id(), error.clone())
            } else {
                self.store.fail_factory_preflight(
                    ticket.scope_id(),
                    ticket.elapsed_ms(),
                    error.clone(),
                )
            };
            if let Err(fatal) = result {
                self.factory_fatal_error = Some(fatal);
            }
        }
        let _ = job
            .reply
            .try_send(self.factory_ready_error(&job.raw, error));
    }
}

#[cfg(test)]
#[path = "task_workspace_binding_ipc_tests.rs"]
mod task_binding_bridge_tests;

impl Daemon {
    fn integration_read_for_request(
        &self,
        raw: &str,
    ) -> Result<Option<crate::integration::IntegrationReadPlan>> {
        use crate::integration::IntegrationReadIntent as Intent;
        let request: Request = match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(_) => return Ok(None),
        };
        if request.token != self.token || request.api_version != API_VERSION {
            return Ok(None);
        }
        if request.request_id.is_empty() || request.request_id.len() > 128 {
            return Err(invalid());
        }
        let intent = match request.method.as_str() {
            "integration_context.get" => Intent::Context(params(request.params)?),
            "integration_policies.propose" => {
                let s: crate::integration::IntegrationPolicySelection = params(request.params)?;
                if request
                    .expected_revision
                    .is_some_and(|v| v != s.expected_task_revision)
                {
                    return Err(CoreError::new(
                        "STALE_REVISION",
                        "Integration outer CAS differs from the Task selection",
                    ));
                }
                let key = request.idempotency_key.as_deref().ok_or_else(invalid)?;
                if self.store.integration_proposal_replay(&s, key)?.is_some() {
                    return Ok(None);
                }
                Intent::Proposal(Box::new(s))
            }
            "approvals.finalize" => {
                let p: ProposalId = params(request.params)?;
                let Some(_proposal) = self
                    .store
                    .integration_proposal_for_request(&p.proposal_id)?
                else {
                    return Ok(None);
                };
                let revision = request.expected_revision.ok_or_else(invalid)?;
                if self
                    .store
                    .integration_finalization_replay(&p.proposal_id, revision)?
                    .is_some()
                {
                    return Ok(None);
                }
                Intent::Finalize {
                    proposal_id: p.proposal_id,
                    revision,
                }
            }
            _ => return Ok(None),
        };
        if self.has_provider_workers()
            || self.command_workers.has_workers()
            || self.data_workers.has_workers()
            || self.graph_workers.has_workers()
        {
            return Err(CoreError::new("WORKSPACE_BUSY","Stop active source writers before preparing an independent integration observation"));
        }
        self.store
            .prepare_integration_scope_read(intent, raw)
            .map(Some)
    }
    fn tick_integrations(&mut self) -> Result<()> {
        // Keep supervisor/parent stop reconciliation before this call. Only new
        // admission waits for other workers; existing owned work must always be
        // cancellable and genuinely joined/settled.
        self.integration_workers.tick_stages(&mut self.store)?;
        let idle = !self.has_provider_workers()
            && !self.command_workers.has_workers()
            && !self.data_workers.has_workers()
            && !self.graph_workers.has_workers()
            && self.factory_pending.is_none()
            && self.goal_pending.is_none();
        self.integration_workers
            .tick_armed(&mut self.store, &self.managed_root, idle)
    }
    fn integration_start_for_request(
        &mut self,
        raw: &str,
        deadline: Instant,
    ) -> Result<Option<crate::integration::IntegrationRunView>> {
        let request: Request = match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(_) => return Ok(None),
        };
        if request.method != "integrations.start"
            || request.token != self.token
            || request.api_version != API_VERSION
        {
            return Ok(None);
        }
        if request.request_id.is_empty() || request.request_id.len() > 128 {
            return Err(invalid());
        }
        let params: crate::integration::IntegrationPolicyId = params(request.params)?;
        let revision = request.expected_revision.ok_or_else(invalid)?;
        let key = request.idempotency_key.as_deref().ok_or_else(invalid)?;
        if let Some(view) = self
            .store
            .integration_start_replay(&params.policy_id, revision, key)?
        {
            return Ok(Some(view));
        }
        if !self.store.integration_existing_run(&params.policy_id)?
            && (self.has_provider_workers()
                || self.command_workers.has_workers()
                || self.data_workers.has_workers()
                || self.graph_workers.has_workers()
                || self.factory_pending.is_some()
                || self.goal_pending.is_some())
        {
            return Err(CoreError::new(
                "WORKSPACE_BUSY",
                "Stop active source writers before starting independent integration work",
            ));
        }
        // ReadyRequest's original socket admission clock is exactly deadline-60s;
        // it is not a fresh clock started after queuing, DB setup or API checks.
        let queued_at = deadline
            .checked_sub(Duration::from_secs(60))
            .ok_or_else(invalid)?;
        self.integration_workers
            .start(
                &mut self.store,
                &params.policy_id,
                revision,
                key,
                &self.managed_root,
                queued_at,
            )
            .map(Some)
    }
    fn integration_targets_for_request(
        &self,
        raw: &str,
    ) -> Result<Option<crate::integration::IntegrationTargetPlan>> {
        let request: Request = match serde_json::from_str(raw) {
            Ok(r) => r,
            Err(_) => return Ok(None),
        };
        if request.method != "integration_targets.list"
            || request.token != self.token
            || request.api_version != API_VERSION
        {
            return Ok(None);
        }
        if request.request_id.is_empty() || request.request_id.len() > 128 {
            return Err(invalid());
        }
        if self.has_provider_workers()
            || self.command_workers.has_workers()
            || self.data_workers.has_workers()
            || self.graph_workers.has_workers()
        {
            return Err(CoreError::new(
                "WORKSPACE_BUSY",
                "Stop active source writers before reading integration targets",
            ));
        }
        self.store
            .prepare_integration_targets_read(params(request.params)?, raw)
            .map(Some)
    }
    fn finish_integration_targets(&mut self) {
        let Some((job, result)) = self.integration_workers.poll_targets() else {
            return;
        };
        let response = (|| -> Result<Value> {
            let request: Request = serde_json::from_str(&job.raw).map_err(|_| invalid())?;
            if request.token != self.token
                || request.api_version != API_VERSION
                || request.method != "integration_targets.list"
            {
                return Err(CoreError::new(
                    "AUTH_REQUIRED",
                    "Integration targets request authentication changed",
                ));
            }
            let proof = result?;
            Ok(json!(proof.verify(&self.store, &job.raw, job.deadline)?))
        })();
        let response = match response {
            Ok(value) => self.ready_success(&job.raw, value),
            Err(error) => self.ready_error(&job.raw, error),
        };
        let _ = job.reply.try_send(response);
    }
    fn finish_integration_read(&mut self) {
        self.finish_integration_targets();
        let Some((job, result)) = self.integration_workers.poll_read() else {
            return;
        };
        let response = (|| -> Result<Value> {
            use crate::integration::IntegrationReadIntent as Intent;
            let request: Request = serde_json::from_str(&job.raw).map_err(|_| invalid())?;
            if request.token != self.token || request.api_version != API_VERSION {
                return Err(CoreError::new(
                    "AUTH_REQUIRED",
                    "Integration request authentication changed",
                ));
            }
            let proof = result?;
            if Instant::now() >= job.deadline {
                return Err(CoreError::new(
                    "DEADLINE_EXCEEDED",
                    "Integration observation arrived after the original request deadline",
                ));
            }
            match proof.intent() {
                Intent::Context(_) => {
                    if request.method != "integration_context.get" {
                        return Err(invalid());
                    }
                    proof.verify(&self.store, &job.raw, job.deadline)?;
                    Ok(json!(proof.context()))
                }
                Intent::Proposal(_) => {
                    let selection: crate::integration::IntegrationPolicySelection =
                        params(request.params)?;
                    Ok(json!(self.store.propose_integration_policy_observed(
                        &selection,
                        request.idempotency_key.as_deref().ok_or_else(invalid)?,
                        proof,
                        &job.raw,
                        job.deadline
                    )?))
                }
                Intent::Finalize {
                    proposal_id,
                    revision,
                } => {
                    let id = proposal_id.clone();
                    let revision = *revision;
                    self.store.finalize_integration_policy_observed(
                        &id,
                        revision,
                        proof,
                        &job.raw,
                        job.deadline,
                    )
                }
                Intent::Stage(_) => Err(CoreError::new(
                    "AUTH_REQUIRED",
                    "Only the private integration stage admission may consume this observation",
                )),
            }
        })();
        let response = match response {
            Ok(value) => self.ready_success(&job.raw, value),
            Err(error) => self.ready_error(&job.raw, error),
        };
        let _ = job.reply.try_send(response);
    }
}

#[cfg(test)]
#[path = "goal_stop_service_tests.rs"]
mod goal_stop_service_tests;

#[cfg(test)]
#[path = "ipc_owner_read_queue_tests.rs"]
mod owner_read_queue_tests;

#[cfg(test)]
mod conversation_wire_tests {
    use super::*;

    #[test]
    fn conversation_create_is_taskless_and_closed() {
        let payload = json!({"project_id":"p","title":"Discussion","workspace_id":"w","connection_id":"c","grant_id":"g"});
        let parsed: CreateConversation = params(payload.clone()).unwrap();
        assert_eq!(parsed.project_id, "p");
        assert_eq!(parsed.title, "Discussion");
        for field in [
            "task_id",
            "approved",
            "caller_id",
            "runtime_snapshot",
            "require_enforcement",
        ] {
            let mut extra = payload.clone();
            extra[field] = json!("untrusted");
            assert!(params::<CreateConversation>(extra).is_err());
        }
        let mut missing = payload;
        missing.as_object_mut().unwrap().remove("grant_id");
        assert!(params::<CreateConversation>(missing).is_err());
    }

    #[test]
    fn conversation_message_requires_exact_identity_and_closed_payload() {
        let parsed: SendConversation =
            params(json!({"conversation_id":"chat","text":"hello"})).unwrap();
        assert_eq!(parsed.conversation_id, "chat");
        assert_eq!(parsed.text, "hello");
        assert!(params::<SendConversation>(json!({"session_id":"chat","text":"hello"})).is_err());
        assert!(params::<SendConversation>(
            json!({"conversation_id":"chat","text":"hello","grant_id":"other"})
        )
        .is_err());
        assert!(params::<ConversationId>(json!({"conversation_id":"chat","force":true})).is_err());
    }
}

#[cfg(test)]
mod background_wire_tests {
    use super::*;
    #[test]
    fn background_owner_read_rejects_mutation_envelopes_and_scoped_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("db")).unwrap();
        let identity = crate::background_status::BackgroundIdentity::after_store_open().unwrap();
        let base = json!({"api_version":1,"request_id":"client-a","token":"owner","method":"system.background","params":{}});
        let read = |v: Value| {
            let r: Request = serde_json::from_value(v).map_err(|_| invalid())?;
            background_read(&r, "owner", &store, &identity, false)
        };
        let first = read(base.clone()).unwrap();
        if let Some(path) = std::env::var_os("AGENTBATON_BACKGROUND_STATUS_FIXTURE") {
            std::fs::write(path, serde_json::to_vec_pretty(&first).unwrap()).unwrap();
        }
        let mut next = base.clone();
        next["request_id"] = json!("client-b");
        assert_eq!(first, read(next).unwrap());
        let changes = store.conn.total_changes();
        for (field, value) in [
            ("expected_revision", json!(0)),
            ("idempotency_key", json!("key")),
            ("params", json!({"start":true})),
            ("params", json!([])),
            ("method", json!("system.snapshot")),
        ] {
            let mut bad = base.clone();
            bad[field] = value;
            assert!(read(bad).is_err());
        }
        let mut bad = base.clone();
        bad["token"] = json!("scoped-token");
        assert_eq!(read(bad).unwrap_err().code, "AUTH_REQUIRED");
        let scoped = json!({"api_version":1,"request_id":"scoped","handle_id":"handle","scoped_token":"scoped-token","method":"system.background","params":{}});
        assert!(serde_json::from_value::<Request>(scoped.clone()).is_err());
        let _: FactoryScopedRequest = serde_json::from_value(scoped.clone()).unwrap();
        assert!(read(scoped).is_err());
        assert_eq!(store.conn.total_changes(), changes);
    }
}
