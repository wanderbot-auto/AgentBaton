use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs::OpenOptions, os::unix::fs::OpenOptionsExt, path::Path};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use uuid::Uuid;

/// Bound journal decoding before constructing an IPC response. Count limits
/// alone do not bound memory when normalized Provider messages are large.
pub const MAX_EVENT_PAGE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Draft,
    Running,
    CancelRequested,
    Cancelled,
    OutcomeUnknown,
    Accepted,
}
fn initial_spec_revision() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub goal: String,
    #[serde(default = "initial_spec_revision")]
    pub spec_revision: u64,
    pub state: TaskState,
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acceptance_sequence: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_workspace_binding: Option<crate::TaskWorkspaceBinding>,
    pub created_at: String,
    pub updated_at: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub sequence: u64,
    pub event_id: String,
    pub aggregate_id: String,
    pub revision: u64,
    pub kind: String,
    pub occurred_at: String,
    pub payload: Value,
    pub source: String,
}
pub(crate) fn db_error(error: rusqlite::Error) -> CoreError {
    let mut e = CoreError::new(
        "INTERNAL_ERROR",
        "Local database operation failed; reconcile before retrying writes",
    );
    e.side_effect_state = "unknown".into();
    // Numeric diagnostics only; no SQL, paths, parameter values or engine text.
    if let rusqlite::Error::SqliteFailure(code, _) = error {
        e.details_ref = Some(format!("sqlite-code:{}", code.extended_code));
    }
    e
}
pub(crate) fn now() -> Result<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|_| CoreError::new("INTERNAL_ERROR", "Clock formatting failed"))
}
pub(crate) fn encode<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value)
        .map_err(|_| CoreError::new("INTERNAL_ERROR", "Serialization failed"))
}
pub(crate) fn decode<T: for<'a> Deserialize<'a>>(value: &str) -> Result<T> {
    serde_json::from_str(value).map_err(|_| {
        CoreError::new(
            "INTERNAL_ERROR",
            "Stored record is invalid; restore or export the database",
        )
    })
}
pub struct Store {
    pub(crate) conn: Connection,
    // Ephemeral, exact-request authority; set only while dispatching a worker result.
    pub(crate) data_input: Option<crate::data_workspaces::DataInputWitness>,
    pub(crate) graph_input: Option<crate::goal_store::GraphReadWitness>,
    pub(crate) factory_read_control: Option<crate::factory::FactoryReadControl>,
    pub(crate) graph_capture_clocks: std::collections::HashMap<String, std::time::Instant>,
    // Timing notifications only, emitted after a verified new planner-recovery
    // transaction commits. They are neither persisted authority nor a refund.
    pub(crate) factory_recovery_queue_epochs: Vec<(String, u32, std::time::Instant)>,
}

/// Pre-v19 snapshot only. Earlier backup names/branches remain unchanged.
/// A private, held staging directory isolates SQLite's pathname API; publication
/// uses linkat with no replacement. Failed/partial staging evidence is retained.
fn pre_host_backup(
    source: &mut Connection,
    path: &Path,
    expected_version: u32,
    destination: &Path,
) -> Result<()> {
    use rusqlite::{
        backup::{Backup, StepResult},
        OpenFlags, TransactionBehavior,
    };
    use rustix::fs::{AtFlags, Mode, OFlags};
    use std::{
        fs::{self, File},
        os::unix::fs::MetadataExt,
        time::{Duration, Instant},
    };
    let refused = || {
        CoreError::new(
            "INTERNAL_ERROR",
            "Cannot safely preserve pre-v19 migration backup",
        )
    };
    let parent = fs::canonicalize(
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )
    .map_err(|_| refused())?;
    let destination_parent = fs::canonicalize(
        destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )
    .map_err(|_| refused())?;
    if destination_parent != parent {
        return Err(refused());
    }
    let name = destination.file_name().ok_or_else(refused)?;
    let directory: File = rustix::fs::open(
        &parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| refused())?
    .into();
    let dir_info = directory.metadata().map_err(|_| refused())?;
    if dir_info.uid() != rustix::process::geteuid().as_raw() || dir_info.mode() & 0o022 != 0 {
        return Err(refused());
    }
    let stage_name = format!(".pre-v19-stage-{}", Uuid::new_v4());
    rustix::fs::mkdirat(&directory, &stage_name, Mode::from_bits_truncate(0o700))
        .map_err(|_| refused())?;
    let stage: File = rustix::fs::openat(
        &directory,
        &stage_name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| refused())?
    .into();
    let stage_info = stage.metadata().map_err(|_| refused())?;
    if stage_info.uid() != rustix::process::geteuid().as_raw()
        || stage_info.mode() & 0o7777 != 0o700
    {
        return Err(refused());
    }
    let held: File = rustix::fs::openat(
        &stage,
        "snapshot.sqlite3",
        OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_bits_truncate(0o600),
    )
    .map_err(|_| refused())?
    .into();
    let pin = held.metadata().map_err(|_| refused())?;
    if pin.uid() != rustix::process::geteuid().as_raw()
        || pin.nlink() != 1
        || pin.mode() & 0o7777 != 0o600
        || !pin.is_file()
    {
        return Err(refused());
    }
    let stage_path = parent.join(&stage_name);
    let file_path = stage_path.join("snapshot.sqlite3");
    let same = |a: &fs::Metadata, b: &fs::Metadata| a.dev() == b.dev() && a.ino() == b.ino();
    let verify_paths = || -> Result<()> {
        let p = fs::symlink_metadata(&parent).map_err(|_| refused())?;
        let s = fs::symlink_metadata(&stage_path).map_err(|_| refused())?;
        let f = fs::symlink_metadata(&file_path).map_err(|_| refused())?;
        if !same(&p, &dir_info)
            || p.uid() != dir_info.uid()
            || p.mode() & 0o022 != 0
            || !same(&s, &stage_info)
            || s.uid() != stage_info.uid()
            || s.mode() & 0o7777 != 0o700
            || !same(&f, &pin)
            || !f.is_file()
            || f.uid() != pin.uid()
            || f.nlink() != 1
            || f.mode() & 0o7777 != 0o600
        {
            return Err(refused());
        }
        Ok(())
    };
    verify_paths()?;
    let source_tx = source
        .transaction_with_behavior(TransactionBehavior::Deferred)
        .map_err(db_error)?;
    let version: u32 = source_tx
        .pragma_query_value(Some("main"), "user_version", |r| r.get(0))
        .map_err(db_error)?;
    if version != expected_version {
        return Err(CoreError::new(
            "INPUT_CHANGED",
            "Pre-v19 source version changed before snapshot",
        ));
    }
    let mut target = Connection::open_with_flags(
        &file_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(db_error)?;
    target
        .busy_timeout(Duration::from_millis(100))
        .map_err(db_error)?;
    target
        .pragma_update(None, "synchronous", "FULL")
        .map_err(db_error)?;
    verify_paths()?;
    {
        let backup = Backup::new(&source_tx, &mut target).map_err(db_error)?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if Instant::now() > deadline {
                return Err(CoreError::new(
                    "WORKSPACE_BUSY",
                    "Pre-v19 backup deadline exceeded",
                ));
            }
            match backup.step(64).map_err(db_error)? {
                StepResult::Done => break,
                StepResult::More => {}
                StepResult::Busy | StepResult::Locked => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                _ => return Err(refused()),
            }
        }
    }
    let copied: u32 = target
        .pragma_query_value(Some("main"), "user_version", |r| r.get(0))
        .map_err(db_error)?;
    if copied != expected_version {
        return Err(refused());
    }
    target.close().map_err(|(_, error)| db_error(error))?;
    source_tx.commit().map_err(db_error)?;
    verify_paths()?;
    if held.metadata().map_err(|_| refused())?.len() == 0 {
        return Err(refused());
    }
    held.sync_all().map_err(|_| refused())?;
    stage.sync_all().map_err(|_| refused())?;
    // Exclusive link publication cannot replace an existing regular file or link.
    rustix::fs::linkat(
        &stage,
        "snapshot.sqlite3",
        &directory,
        name,
        AtFlags::empty(),
    )
    .map_err(|_| refused())?;
    rustix::fs::unlinkat(&stage, "snapshot.sqlite3", AtFlags::empty()).map_err(|_| refused())?;
    // Persist the removal of the staging hardlink before reporting single-link
    // publication; syncing only its parent would not persist this directory edit.
    stage.sync_all().map_err(|_| refused())?;
    let current_parent = fs::symlink_metadata(&parent).map_err(|_| refused())?;
    let current_stage = fs::symlink_metadata(&stage_path).map_err(|_| refused())?;
    if !same(&current_parent, &dir_info)
        || current_parent.uid() != dir_info.uid()
        || current_parent.mode() & 0o022 != 0
        || !same(&current_stage, &stage_info)
        || current_stage.uid() != stage_info.uid()
        || current_stage.mode() & 0o7777 != 0o700
    {
        return Err(refused());
    }
    let final_info = fs::symlink_metadata(parent.join(name)).map_err(|_| refused())?;
    if !same(&final_info, &pin)
        || !final_info.is_file()
        || final_info.uid() != pin.uid()
        || final_info.nlink() != 1
        || final_info.mode() & 0o7777 != 0o600
    {
        return Err(refused());
    }
    // Remove only this invocation's verified, empty directory. Never recurse;
    // failure leaves backup/staging evidence and prevents source migration.
    rustix::fs::unlinkat(&directory, &stage_name, AtFlags::REMOVEDIR).map_err(|_| refused())?;
    directory.sync_all().map_err(|_| refused())?;
    Ok(())
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path).map_err(db_error)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))
            .map_err(db_error)?;
        let version: u32 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(db_error)?;
        if version > 19 {
            return Err(CoreError::new(
                "VERSION_UNSUPPORTED",
                "Database was created by a newer application",
            ));
        }
        if version > 0 && version < 19 {
            let backup = path.with_extension(format!("pre-v19-{}.sqlite3", Uuid::new_v4()));
            pre_host_backup(&mut conn, path, version, &backup)?;
        }
        if version > 0 && version < 18 {
            let backup = path.with_extension(format!("pre-v18-{}.sqlite3", Uuid::new_v4()));
            let file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&backup)
                .map_err(|_| {
                    CoreError::new(
                        "INTERNAL_ERROR",
                        "Cannot create integration migration backup",
                    )
                })?;
            file.set_permissions(
                <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o600),
            )
            .map_err(|_| {
                CoreError::new(
                    "INTERNAL_ERROR",
                    "Cannot secure integration migration backup",
                )
            })?;
            drop(file);
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 16 {
            let backup = path.with_extension(format!("pre-v16-{}.sqlite3", Uuid::new_v4()));
            let file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&backup)
                .map_err(|_| {
                    CoreError::new(
                        "INTERNAL_ERROR",
                        "Cannot create Task workspace migration backup",
                    )
                })?;
            file.set_permissions(
                <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o600),
            )
            .map_err(|_| {
                CoreError::new(
                    "INTERNAL_ERROR",
                    "Cannot secure Task workspace migration backup",
                )
            })?;
            drop(file);
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 15 {
            let backup = path.with_extension(format!("pre-v15-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new(
                            "INTERNAL_ERROR",
                            "Cannot create child Goal authority migration backup",
                        )
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 14 {
            let backup = path.with_extension(format!("pre-v14-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new(
                            "INTERNAL_ERROR",
                            "Cannot create Factory child-plan migration backup",
                        )
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 13 {
            let backup = path.with_extension(format!("pre-v13-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new("INTERNAL_ERROR", "Cannot create Factory migration backup")
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 12 {
            let backup = path.with_extension(format!("pre-v12-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new(
                            "INTERNAL_ERROR",
                            "Cannot create Goal graph migration backup",
                        )
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 11 {
            let backup = path.with_extension(format!("pre-v11-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new(
                            "INTERNAL_ERROR",
                            "Cannot create Goal runtime migration backup",
                        )
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version > 0 && version < 10 {
            let backup = path.with_extension(format!("pre-v10-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new(
                            "INTERNAL_ERROR",
                            "Cannot create data-workspace migration backup",
                        )
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        if version == 0 {
            let tables:u32=conn.query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",[],|r|r.get(0)).map_err(db_error)?;
            if tables != 0 {
                return Err(CoreError::new(
                    "VERSION_UNSUPPORTED",
                    "Unrecognized database; refusing an in-place migration",
                ));
            }
            let tx = conn.transaction().map_err(db_error)?;
            tx.execute_batch("CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT NOT NULL); CREATE TABLE events(sequence INTEGER PRIMARY KEY AUTOINCREMENT, document TEXT NOT NULL); CREATE TABLE idempotency(scope TEXT NOT NULL, key TEXT NOT NULL, payload TEXT NOT NULL, result TEXT NOT NULL, PRIMARY KEY(scope,key)); PRAGMA user_version=1;").map_err(db_error)?;
            tx.commit().map_err(db_error)?;
        }
        conn.execute_batch("PRAGMA foreign_keys=ON;")
            .map_err(db_error)?;
        if version > 0 && version < 7 {
            let backup = path.with_extension(format!("pre-v7-{}.sqlite3", Uuid::new_v4()));
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&backup)
                .map_err(|_| {
                    CoreError::new("INTERNAL_ERROR", "Cannot create pre-migration backup")
                })?;
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        crate::execution::migrate(&mut conn, version)?;
        migrate_registry(&mut conn, version)?;
        migrate_sessions(&mut conn, version)?;
        migrate_runtime_snapshots(&mut conn, version)?;
        migrate_validations(&mut conn, version)?;
        migrate_data_validations(&mut conn, version)?;
        if version > 0 && version < 8 {
            let backup = path.with_extension(format!("pre-v8-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new("INTERNAL_ERROR", "Cannot create command-migration backup")
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        migrate_command_validations(&mut conn, version)?;
        if version > 0 && version < 9 {
            let backup = path.with_extension(format!("pre-v9-{}.sqlite3", Uuid::new_v4()));
            drop(
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&backup)
                    .map_err(|_| {
                        CoreError::new("INTERNAL_ERROR", "Cannot create Goal-migration backup")
                    })?,
            );
            conn.backup(rusqlite::MAIN_DB, &backup, None)
                .map_err(db_error)?;
        }
        crate::goal_store::migrate(&mut conn, version)?;
        crate::data_workspaces::migrate(&mut conn, version)?;
        crate::goal_store::migrate_runtime(&mut conn, version)?;
        crate::goal_store::migrate_graph(&mut conn, version)?;
        crate::factory::migrate(&mut conn, version)?;
        crate::task_workspace_binding::migrate(&mut conn, version)?;
        crate::integration::migrate(&mut conn, version)?;
        crate::conversations::migrate(&mut conn, version)?;
        // Do not commit the Host increment until bounded authority audit succeeds.
        // The daemon runtime lock serializes normal product writers; the transaction
        // also pins this startup check against concurrent SQLite writers.
        {
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(db_error)?;
            crate::host_registry_migration::migrate_in_transaction(&tx)?;
            Self::validate_host_registry_startup(&tx)?;
            tx.commit().map_err(db_error)?;
        }
        conn.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;",
        )
        .map_err(db_error)?;
        let mut store = Self {
            conn,
            data_input: None,
            graph_input: None,
            factory_read_control: None,
            graph_capture_clocks: Default::default(),
            factory_recovery_queue_epochs: Vec::new(),
        };
        store.recover_integrations()?;
        store.recover_dispatches()?;
        store.recover_workspace_creations()?;
        store.recover_task_workspace_bindings()?;
        store.recover_sessions()?;
        store.recover_conversations()?;
        store.recover_command_validations()?;
        store.recover_data_workspace_operations()?;
        store.recover_factory_runs()?;
        store.recover_graph_jobs()?;
        store.recover_goal_runs()?;
        Ok(store)
    }
    /// Authenticated entry point: new tasks require an active registered project or legacy local scope.
    /// Replay returns its original result even after archive, avoiding ambiguity about an earlier write.
    pub fn create_registered(&mut self, project_id: &str, goal: &str, key: &str) -> Result<Task> {
        if project_id != "local" {
            let scope = format!("local:{project_id}:tasks.create");
            let old: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2",
                    params![scope, key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db_error)?;
            if let Some((payload, result)) = old {
                if payload != encode(&json!({"project_id":project_id,"goal":goal}))? {
                    return Err(CoreError::new(
                        "CONFIG_CONFLICT",
                        "Idempotency key already used with a different request",
                    ));
                }
                return decode(&result);
            }
            let project = self.get_project(project_id)?;
            if project.archived {
                return Err(CoreError::new(
                    "PERMISSION_DENIED",
                    "Archived project cannot accept new tasks",
                ));
            }
        }
        self.create(project_id, goal, key)
    }
    pub fn create(&mut self, project_id: &str, goal: &str, key: &str) -> Result<Task> {
        if goal.trim().is_empty()
            || goal.len() > 16384
            || key.is_empty()
            || key.len() > 256
            || project_id.is_empty()
            || project_id.len() > 128
        {
            return Err(CoreError::new(
                "INVALID_REQUEST",
                "Goal, project and idempotency key are required and must fit their size limits",
            ));
        }
        let payload = encode(&json!({"project_id":project_id,"goal":goal}))?;
        // There is one authenticated local user; keys are additionally scoped by project and method.
        let scope = format!("local:{project_id}:tasks.create");
        let tx = self.conn.transaction().map_err(db_error)?;
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2",
                params![scope, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        if let Some((old_payload, result)) = old {
            if old_payload != payload {
                return Err(CoreError::new(
                    "CONFIG_CONFLICT",
                    "Idempotency key already used with a different request",
                ));
            }
            return decode(&result);
        }
        let timestamp = now()?;
        let task = Task {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.into(),
            goal: goal.into(),
            spec_revision: 1,
            state: TaskState::Draft,
            revision: 1,
            acceptance_ref: None,
            acceptance_sequence: None,
            code_workspace_binding: None,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        tx.execute(
            "INSERT INTO tasks VALUES(?1,?2)",
            params![task.id, encode(&task)?],
        )
        .map_err(db_error)?;
        crate::project_config::pin_task(&tx, project_id, &task.id)?;
        append_event(&tx, &task, "task.created", json!({"goal":task.goal}))?;
        tx.execute(
            "INSERT INTO idempotency VALUES(?1,?2,?3,?4)",
            params![scope, key, payload, encode(&task)?],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(task)
    }
    pub fn get(&self, id: &str) -> Result<Task> {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT document FROM tasks WHERE id=?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_error)?;
        let task: Task =
            decode(&raw.ok_or_else(|| CoreError::new("NOT_FOUND", "Task does not exist"))?)?;
        crate::goal_store::verify_task_acceptance_state(&self.conn, &task)?;
        Ok(task)
    }
    pub fn list(&self) -> Result<Vec<Task>> {
        let count: i64 = self
            .conn
            .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
            .map_err(db_error)?;
        if count > 1000 {
            return Err(CoreError::new("RESOURCE_LIMIT","Task listing exceeds 1000 records; use tasks.get until paginated listing is available"));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT document FROM tasks ORDER BY rowid DESC LIMIT 1000")
            .map_err(db_error)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_error)?;
        rows.map(|r| {
            let task: Task = decode(&r.map_err(db_error)?)?;
            crate::goal_store::verify_task_acceptance_state(&self.conn, &task)?;
            Ok(task)
        })
        .collect()
    }
    /// Page by an existing task ID so insertions cannot shift already-read rows.
    pub fn task_page(
        &self,
        before: Option<&str>,
        limit: u32,
    ) -> Result<(Vec<Task>, Option<String>)> {
        if !(1..=1000).contains(&limit) {
            return Err(CoreError::new(
                "INVALID_REQUEST",
                "Task page limit must be 1 through 1000",
            ));
        }
        let before_rowid = before
            .map(|id| {
                self.conn
                    .query_row("SELECT rowid FROM tasks WHERE id=?1", [id], |row| {
                        row.get::<_, i64>(0)
                    })
                    .optional()
                    .map_err(db_error)?
                    .ok_or_else(|| {
                        CoreError::new("STALE_REVISION", "Task page cursor is unavailable")
                    })
            })
            .transpose()?;
        let sql = if before_rowid.is_some() {
            "SELECT document FROM tasks WHERE rowid<?1 ORDER BY rowid DESC LIMIT ?2"
        } else {
            "SELECT document FROM tasks ORDER BY rowid DESC LIMIT ?2"
        };
        let mut stmt = self.conn.prepare_cached(sql).map_err(db_error)?;
        let rows = stmt
            .query_map(params![before_rowid, limit + 1], |row| {
                row.get::<_, String>(0)
            })
            .map_err(db_error)?;
        let mut tasks = Vec::new();
        let mut remaining = MAX_EVENT_PAGE_BYTES;
        for row in rows {
            let raw = row.map_err(db_error)?;
            if tasks.len() == limit as usize || raw.len() > remaining {
                let cursor = tasks
                    .last()
                    .map(|task: &Task| task.id.clone())
                    .ok_or_else(|| {
                        CoreError::new("RESOURCE_LIMIT", "A task exceeds the bounded task page")
                    })?;
                return Ok((tasks, Some(cursor)));
            }
            remaining -= raw.len();
            let task = decode(&raw)?;
            crate::goal_store::verify_task_acceptance_state(&self.conn, &task)?;
            tasks.push(task);
        }
        Ok((tasks, None))
    }

    pub fn cancel(&mut self, id: &str, expected_revision: u64) -> Result<Task> {
        self.cancel_task_request(id, expected_revision, None)
            .map(|(task, _)| task)
    }

    pub(crate) fn cancel_task_request(
        &mut self,
        id: &str,
        expected_revision: u64,
        key: Option<&str>,
    ) -> Result<(Task, bool)> {
        let scope = format!("local:{id}:tasks.cancel");
        let payload = encode(&json!({"expected_revision":expected_revision}))?;
        if let Some(key) = key {
            if key.is_empty() || key.len() > 256 {
                return Err(CoreError::new(
                    "INVALID_REQUEST",
                    "Invalid task cancellation key",
                ));
            }
            let prior: Option<(String, String)> = self
                .conn
                .query_row(
                    "SELECT payload,result FROM idempotency WHERE scope=?1 AND key=?2",
                    params![scope, key],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(db_error)?;
            if let Some((prior_payload, result)) = prior {
                if prior_payload != payload {
                    return Err(CoreError::new(
                        "CONFIG_CONFLICT",
                        "Cancellation key already used with another revision",
                    ));
                }
                return Ok((decode(&result)?, false));
            }
        }
        let mut task = self.get(id)?;
        if task.revision != expected_revision {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Task changed; refresh before cancelling",
            ));
        }
        if matches!(
            task.state,
            TaskState::Accepted | TaskState::Cancelled | TaskState::CancelRequested
        ) {
            if let Some(key) = key {
                self.conn
                    .execute(
                        "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,?4)",
                        params![scope, key, payload, encode(&task)?],
                    )
                    .map_err(db_error)?;
            }
            return Ok((task, true));
        }
        let active:i64=self.conn.query_row("SELECT count(*) FROM attempts a JOIN dispatch_intents d ON d.attempt_id=a.id WHERE a.task_id=?1 AND d.state!='stopped'",[id],|r|r.get(0)).map_err(db_error)?;
        let command_active:bool=self.conn.query_row("SELECT EXISTS(SELECT 1 FROM command_validation_runs WHERE task_id=?1 AND state IN('prepared','running','cancel_requested','outcome_unknown'))",[id],|r|r.get(0)).map_err(db_error)?;
        let planning_active =
            crate::goal_store::planning::has_active_goal_planning(&self.conn, id)?;
        let no_attempt =
            task.state == TaskState::Draft && active == 0 && !command_active && !planning_active;
        task.state = if no_attempt {
            TaskState::Cancelled
        } else {
            TaskState::CancelRequested
        };
        task.revision += 1;
        task.updated_at = now()?;
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE tasks SET document=?1 WHERE id=?2",
            params![encode(&task)?, id],
        )
        .map_err(db_error)?;
        append_event(
            &tx,
            &task,
            if no_attempt {
                "task.cancelled"
            } else {
                "task.cancel_requested"
            },
            json!({"stop_evidence":if no_attempt {Some("no_attempt_dispatched")} else {None}}),
        )?;
        if let Some(key) = key {
            tx.execute(
                "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,?4)",
                params![scope, key, payload, encode(&task)?],
            )
            .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok((task, true))
    }
    // Called only after owned planning settlement. A stop request is not stop
    // evidence: every mapped planning worker and other task intent must already
    // be reconciled before completing the user's separate Task cancellation.
    pub(crate) fn complete_goal_planning_task_cancel(&mut self, id: &str) -> Result<()> {
        let mut task = self.get(id)?;
        if task.state != TaskState::CancelRequested {
            return Ok(());
        }
        let active: bool = self.conn.query_row("SELECT EXISTS(SELECT 1 FROM attempts a JOIN dispatch_intents d ON d.attempt_id=a.id WHERE a.task_id=?1 AND d.state!='stopped') OR EXISTS(SELECT 1 FROM command_validation_runs WHERE task_id=?1 AND state IN('prepared','running','cancel_requested','outcome_unknown')) OR EXISTS(SELECT 1 FROM goal_graph_jobs j JOIN goal_runs r ON r.id=j.run_id WHERE r.task_id=?1 AND j.state IN('prepared','running','cancel_requested','outcome_unknown'))",[id],|r|r.get(0)).map_err(db_error)?;
        if active || crate::goal_store::planning::has_active_goal_planning(&self.conn, id)? {
            return Ok(());
        }
        task.state = TaskState::Cancelled;
        task.revision += 1;
        task.updated_at = now()?;
        let tx = self.conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE tasks SET document=?1 WHERE id=?2",
            params![encode(&task)?, id],
        )
        .map_err(db_error)?;
        append_event(
            &tx,
            &task,
            "task.cancelled",
            json!({"stop_evidence":"all_task_and_purpose_bound_planning_writers_reconciled"}),
        )?;
        tx.commit().map_err(db_error)?;
        Ok(())
    }
    pub fn sequence(&self) -> Result<u64> {
        self.conn
            .query_row("SELECT COALESCE(MAX(sequence),0) FROM events", [], |r| {
                r.get::<_, i64>(0)
            })
            .map(|v| v as u64)
            .map_err(db_error)
    }
    /// Read retained transcript events for sessions belonging to a single task.
    /// Sequence cursors are exclusive and never confer write authority.
    pub fn task_history(
        &self,
        task_id: &str,
        before: Option<u64>,
        after: Option<u64>,
        limit: u32,
    ) -> Result<Value> {
        self.scoped_task_history(task_id, None, before, after, limit)
    }

    pub(crate) fn session_history(
        &self,
        task_id: &str,
        session_id: &str,
        before: Option<u64>,
        limit: u32,
    ) -> Result<Value> {
        let belongs = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE id=?1 AND task_id=?2)",
                params![session_id, task_id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(db_error)?;
        if !belongs {
            return Err(CoreError::new(
                "NOT_FOUND",
                "Session does not belong to the selected task",
            ));
        }
        self.scoped_task_history(task_id, Some(session_id), before, None, limit)
    }

    fn scoped_task_history(
        &self,
        task_id: &str,
        session_id: Option<&str>,
        before: Option<u64>,
        after: Option<u64>,
        limit: u32,
    ) -> Result<Value> {
        const MAX_SAFE_SEQUENCE: u64 = 9_007_199_254_740_991;
        if !(1..=100).contains(&limit)
            || (before.is_some() && after.is_some())
            || before
                .into_iter()
                .chain(after)
                .any(|cursor| cursor == 0 || cursor >= MAX_SAFE_SEQUENCE)
        {
            return Err(CoreError::new(
                "INVALID_REQUEST",
                "Invalid task history page",
            ));
        }
        self.get(task_id)?;
        let has_sessions = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sessions WHERE task_id=?1)",
                [task_id],
                |row| row.get::<_, bool>(0),
            )
            .map_err(db_error)?;
        if !has_sessions {
            return Ok(json!({"task_id":task_id,"events":[],"next_cursor":null}));
        }
        let order = if after.is_some() { "ASC" } else { "DESC" };
        let filter = if session_id.is_some() {
            "AND json_extract(document,'$.aggregate_id')=?5"
        } else {
            "AND (?5 IS NULL)
             AND json_extract(document,'$.kind') IN ('session.message_queued','session.update')
             AND json_extract(document,'$.aggregate_id') IN (SELECT id FROM sessions WHERE task_id=?1)
             AND (json_extract(document,'$.kind')='session.message_queued'
                  OR json_extract(document,'$.payload.update.kind.kind')='agent_text')"
        };
        let sql = format!(
            "SELECT sequence,octet_length(document) FROM events
             WHERE sequence>?2 AND sequence<?3 {filter}
             ORDER BY sequence {order} LIMIT ?4"
        );
        let mut query = self.conn.prepare_cached(&sql).map_err(db_error)?;
        let rows = query
            .query_map(
                params![
                    task_id,
                    after.unwrap_or(0) as i64,
                    before.unwrap_or(MAX_SAFE_SEQUENCE) as i64,
                    limit + 1,
                    session_id
                ],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .map_err(db_error)?;
        let mut documents = self
            .conn
            .prepare_cached("SELECT document FROM events WHERE sequence=?1")
            .map_err(db_error)?;
        let mut events = Vec::new();
        let mut remaining = MAX_EVENT_PAGE_BYTES;
        let mut next_cursor = None;
        for row in rows {
            let (sequence, bytes) = row.map_err(db_error)?;
            let bytes = bytes as usize;
            if events.len() == limit as usize || bytes > remaining {
                let Some(last) = events.last().map(|event: &Event| event.sequence) else {
                    return Err(CoreError::new(
                        "RESOURCE_LIMIT",
                        "A task message exceeds the history page byte limit",
                    ));
                };
                next_cursor = Some(last);
                break;
            }
            let raw: String = documents
                .query_row([sequence], |row| row.get(0))
                .map_err(db_error)?;
            if raw.len() != bytes {
                return Err(CoreError::new(
                    "INPUT_CHANGED",
                    "Task history changed during pagination",
                ));
            }
            let mut event: Event = decode(&raw)?;
            event.sequence = sequence as u64;
            events.push(event);
            remaining -= bytes;
        }
        if after.is_none() {
            events.reverse();
        }
        let mut page = json!({"task_id":task_id,"events":events,"next_cursor":next_cursor});
        if let Some(session_id) = session_id {
            page["session_id"] = json!(session_id);
        }
        Ok(page)
    }

    pub fn events(&self, cursor: u64, limit: u32) -> Result<Value> {
        let sequence = self.sequence()?;
        if cursor > sequence {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Event cursor is ahead of this journal; obtain a snapshot",
            ));
        }
        if limit == 0 || limit > 500 {
            return Err(CoreError::new(
                "INVALID_REQUEST",
                "Event batch limit must be 1 through 500",
            ));
        }
        let mut stmt = self
            .conn
            .prepare(
                "SELECT sequence,octet_length(document) FROM events WHERE sequence>?1 ORDER BY sequence LIMIT ?2",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map(params![cursor as i64, limit], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?))
            })
            .map_err(db_error)?;
        let mut events = Vec::new();
        let mut raw_bytes = 0usize;
        let mut byte_limited = false;
        let mut documents = self
            .conn
            .prepare_cached("SELECT document FROM events WHERE sequence=?1")
            .map_err(db_error)?;
        for row in rows {
            let (seq, bytes) = row.map_err(db_error)?;
            let bytes = usize::try_from(bytes)
                .map_err(|_| CoreError::new("INTERNAL_ERROR", "Invalid journal record length"))?;
            if bytes > MAX_EVENT_PAGE_BYTES.saturating_sub(raw_bytes) {
                if events.is_empty() {
                    let mut error = CoreError::new(
                        "RESOURCE_LIMIT",
                        "One journal record exceeds the bounded event page; it was not skipped",
                    );
                    error.details_ref = Some(format!("event-sequence:{seq}"));
                    return Err(error);
                }
                byte_limited = true;
                break;
            }
            let sequence_id = i64::try_from(seq)
                .map_err(|_| CoreError::new("INTERNAL_ERROR", "Invalid journal sequence"))?;
            let raw: String = documents
                .query_row([sequence_id], |row| row.get(0))
                .map_err(db_error)?;
            // Same connection/read snapshot, with a defensive post-read check.
            if raw.len() != bytes {
                return Err(CoreError::new(
                    "INPUT_CHANGED",
                    "Journal record changed during bounded pagination",
                ));
            }
            let mut event: Event = decode(&raw)?;
            event.sequence = seq;
            events.push(event);
            raw_bytes += bytes;
        }
        let next_cursor = events.last().map_or(cursor, |e| e.sequence);
        Ok(
            json!({"events":events,"next_cursor":next_cursor,"sequence":sequence,"gap":false,"page_bytes":raw_bytes,"byte_limited":byte_limited}),
        )
    }
}
pub(crate) fn append_event(
    tx: &rusqlite::Transaction<'_>,
    task: &Task,
    kind: &str,
    payload: Value,
) -> Result<()> {
    let event = Event {
        sequence: 0,
        event_id: Uuid::new_v4().to_string(),
        aggregate_id: task.id.clone(),
        revision: task.revision,
        kind: kind.into(),
        occurred_at: task.updated_at.clone(),
        payload,
        source: "user_action".into(),
    };
    tx.execute("INSERT INTO events(document) VALUES(?1)", [encode(&event)?])
        .map_err(db_error)?;
    Ok(())
}

fn migrate_registry(conn: &mut Connection, original_version: u32) -> Result<()> {
    if original_version < 3 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY,document TEXT NOT NULL,device TEXT NOT NULL,inode TEXT NOT NULL,root TEXT UNIQUE NOT NULL,UNIQUE(device,inode));
        CREATE TABLE managed_workspaces(id TEXT PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id),document TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN('creating','ready','outcome_unknown')),idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,root TEXT UNIQUE NOT NULL,UNIQUE(project_id,idempotency_key));
        CREATE TABLE workspace_leases(resource TEXT PRIMARY KEY REFERENCES managed_workspaces(id),holder TEXT NOT NULL,fencing_token INTEGER NOT NULL,expires_at INTEGER NOT NULL);
        PRAGMA user_version=3;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

fn migrate_sessions(conn: &mut Connection, version: u32) -> Result<()> {
    if version < 4 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE approval_proposals(id TEXT PRIMARY KEY,document TEXT NOT NULL,result TEXT);
        CREATE TABLE connections(id TEXT PRIMARY KEY,document TEXT NOT NULL);
        CREATE TABLE execution_grants(id TEXT PRIMARY KEY,project_id TEXT NOT NULL REFERENCES projects(id),parent_id TEXT REFERENCES execution_grants(id),document TEXT NOT NULL);
        CREATE TABLE sessions(id TEXT PRIMARY KEY,task_id TEXT NOT NULL REFERENCES tasks(id),project_id TEXT NOT NULL REFERENCES projects(id),workspace_id TEXT NOT NULL REFERENCES managed_workspaces(id),connection_id TEXT NOT NULL REFERENCES connections(id),grant_id TEXT NOT NULL REFERENCES execution_grants(id),root_grant_id TEXT NOT NULL REFERENCES execution_grants(id),state TEXT NOT NULL,document TEXT NOT NULL,idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(task_id,idempotency_key));
        CREATE TABLE session_turns(id TEXT PRIMARY KEY,session_id TEXT NOT NULL REFERENCES sessions(id),state TEXT NOT NULL,document TEXT NOT NULL,idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(session_id,idempotency_key));
        PRAGMA user_version=4;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

fn migrate_runtime_snapshots(conn: &mut Connection, version: u32) -> Result<()> {
    if version < 5 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE session_runtime_snapshots(session_id TEXT PRIMARY KEY REFERENCES sessions(id),attempt_id TEXT NOT NULL UNIQUE REFERENCES attempts(id),config_revision TEXT NOT NULL,document TEXT NOT NULL);PRAGMA user_version=5;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

// Validation policy approval is separate from execution authorization. A passed
// artifact-integrity record is not task acceptance or permission to integrate.
fn migrate_validations(conn: &mut Connection, version: u32) -> Result<()> {
    if version < 6 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE validation_policies(id TEXT PRIMARY KEY,task_id TEXT NOT NULL REFERENCES tasks(id),session_id TEXT NOT NULL REFERENCES sessions(id),attempt_id TEXT NOT NULL REFERENCES attempts(id),workspace_id TEXT NOT NULL REFERENCES managed_workspaces(id),approval_id TEXT NOT NULL UNIQUE REFERENCES approval_proposals(id),document TEXT NOT NULL);
        CREATE TABLE validation_runs(id TEXT PRIMARY KEY,policy_id TEXT NOT NULL REFERENCES validation_policies(id),task_id TEXT NOT NULL REFERENCES tasks(id),state TEXT NOT NULL CHECK(state IN('integrity_passed','failed')),document TEXT NOT NULL,idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(policy_id,idempotency_key));
        PRAGMA user_version=6;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

// Data contract policies and receipts never share the integrity-only namespace.
fn migrate_data_validations(conn: &mut Connection, version: u32) -> Result<()> {
    if version < 7 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE data_validation_policies(id TEXT PRIMARY KEY,task_id TEXT NOT NULL REFERENCES tasks(id),session_id TEXT NOT NULL REFERENCES sessions(id),attempt_id TEXT NOT NULL REFERENCES attempts(id),workspace_id TEXT NOT NULL REFERENCES managed_workspaces(id),approval_id TEXT NOT NULL UNIQUE REFERENCES approval_proposals(id),document TEXT NOT NULL);
        CREATE TABLE data_validation_runs(id TEXT PRIMARY KEY,policy_id TEXT NOT NULL REFERENCES data_validation_policies(id),task_id TEXT NOT NULL REFERENCES tasks(id),state TEXT NOT NULL CHECK(state IN('contract_passed','contract_failed')),document TEXT NOT NULL,idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(policy_id,idempotency_key));
        PRAGMA user_version=7;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

fn migrate_command_validations(conn: &mut Connection, version: u32) -> Result<()> {
    if version < 8 {
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute_batch("CREATE TABLE command_validation_policies(id TEXT PRIMARY KEY,task_id TEXT NOT NULL REFERENCES tasks(id),session_id TEXT NOT NULL REFERENCES sessions(id),attempt_id TEXT NOT NULL REFERENCES attempts(id),workspace_id TEXT NOT NULL REFERENCES managed_workspaces(id),approval_id TEXT NOT NULL UNIQUE REFERENCES approval_proposals(id),document TEXT NOT NULL);
CREATE TABLE command_validation_runs(id TEXT PRIMARY KEY,policy_id TEXT NOT NULL REFERENCES command_validation_policies(id),task_id TEXT NOT NULL REFERENCES tasks(id),workspace_id TEXT NOT NULL REFERENCES managed_workspaces(id),state TEXT NOT NULL CHECK(state IN('prepared','running','cancel_requested','command_passed','command_failed','outcome_unknown')),document TEXT NOT NULL,idempotency_key TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(policy_id,idempotency_key));
CREATE TABLE command_workspace_fences(workspace_id TEXT PRIMARY KEY REFERENCES managed_workspaces(id),run_id TEXT NOT NULL UNIQUE REFERENCES command_validation_runs(id));
CREATE TRIGGER command_fence_attempt BEFORE INSERT ON attempts WHEN EXISTS(SELECT 1 FROM command_workspace_fences WHERE workspace_id=json_extract(NEW.binding,'$.workspace_id')) BEGIN SELECT RAISE(ABORT,'command workspace remains fenced'); END;
CREATE TRIGGER command_fence_lease_insert BEFORE INSERT ON workspace_leases WHEN EXISTS(SELECT 1 FROM command_workspace_fences WHERE workspace_id=NEW.resource) BEGIN SELECT RAISE(ABORT,'command workspace remains fenced'); END;
CREATE TRIGGER command_fence_lease_update BEFORE UPDATE ON workspace_leases WHEN EXISTS(SELECT 1 FROM command_workspace_fences WHERE workspace_id=NEW.resource) BEGIN SELECT RAISE(ABORT,'command workspace remains fenced'); END;
PRAGMA user_version=8;").map_err(db_error)?;
        tx.commit().map_err(db_error)?;
    }
    Ok(())
}

/// Schema-only reference for the integration migration. Uses the existing
/// migration functions against a fresh private in-memory connection, with no
/// Store construction/recovery, filesystem access or predecessor row mutation.
pub(crate) fn integration_schema16_reference() -> Result<Connection> {
    let mut conn = Connection::open_in_memory().map_err(db_error)?;
    conn.execute_batch("CREATE TABLE tasks(id TEXT PRIMARY KEY, document TEXT NOT NULL); CREATE TABLE events(sequence INTEGER PRIMARY KEY AUTOINCREMENT, document TEXT NOT NULL); CREATE TABLE idempotency(scope TEXT NOT NULL, key TEXT NOT NULL, payload TEXT NOT NULL, result TEXT NOT NULL, PRIMARY KEY(scope,key)); PRAGMA user_version=1; PRAGMA foreign_keys=ON;").map_err(db_error)?;
    crate::execution::migrate(&mut conn, 0)?;
    migrate_registry(&mut conn, 0)?;
    migrate_sessions(&mut conn, 0)?;
    migrate_runtime_snapshots(&mut conn, 0)?;
    migrate_validations(&mut conn, 0)?;
    migrate_data_validations(&mut conn, 0)?;
    migrate_command_validations(&mut conn, 0)?;
    crate::goal_store::migrate(&mut conn, 0)?;
    crate::data_workspaces::migrate(&mut conn, 0)?;
    crate::goal_store::migrate_runtime(&mut conn, 0)?;
    crate::goal_store::migrate_graph(&mut conn, 0)?;
    crate::factory::migrate(&mut conn, 0)?;
    crate::task_workspace_binding::migrate(&mut conn, 0)?;
    Ok(conn)
}

#[cfg(test)]
mod host19_backup_tests {
    use super::*;
    use rusqlite::types::Value as SqlValue;
    use std::{collections::BTreeMap, fs, os::unix::fs::PermissionsExt};
    type Rows = BTreeMap<String, Vec<Vec<SqlValue>>>;
    fn rows(db: &Connection) -> Rows {
        let names: Vec<String> = db
            .prepare("SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(std::result::Result::unwrap)
            .collect();
        names
            .into_iter()
            .map(|name| {
                let mut s = db
                    .prepare(&format!(
                        "SELECT rowid,* FROM \"{}\" ORDER BY rowid",
                        name.replace('"', "\"\"")
                    ))
                    .unwrap();
                let width = s.column_count();
                let values = s
                    .query_map([], |r| {
                        (0..width)
                            .map(|i| r.get(i))
                            .collect::<rusqlite::Result<Vec<SqlValue>>>()
                    })
                    .unwrap()
                    .map(std::result::Result::unwrap)
                    .collect();
                (name, values)
            })
            .collect()
    }
    fn backup_files(root: &Path) -> Vec<std::path::PathBuf> {
        fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains(".pre-v19-")
                    && p.extension().is_some_and(|e| e == "sqlite3")
            })
            .collect()
    }
    #[test]
    fn host19_backup_exclusive_destination_refuses_regular_symlink_and_unsafe_parent() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("source.sqlite3");
        let mut store = crate::host_registry_migration::structural18_store(&path).unwrap();
        store
            .create("local", "untouched history", "original")
            .unwrap();
        let before = rows(&store.conn);
        let destination = root.path().join("source.pre-v19-fixed.sqlite3");
        fs::write(&destination, b"existing untouched").unwrap();
        assert!(pre_host_backup(&mut store.conn, &path, 18, &destination).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"existing untouched");
        assert_eq!(rows(&store.conn), before);
        fs::remove_file(&destination).unwrap();
        std::os::unix::fs::symlink(&path, &destination).unwrap();
        assert!(pre_host_backup(&mut store.conn, &path, 18, &destination).is_err());
        assert_eq!(rows(&store.conn), before);
        fs::remove_file(&destination).unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o770)).unwrap();
        let error = Store::open(&path).err().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(error.code, "INTERNAL_ERROR");
        assert_eq!(rows(&store.conn), before);
        assert_eq!(
            store
                .conn
                .pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            18
        );
    }
    #[test]
    fn host19_backup_captures_committed_wal_and_preserves_old_rows_and_private_mode() {
        use std::os::unix::fs::MetadataExt;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("wal.sqlite3");
        let mut old = crate::host_registry_migration::structural18_store(&path).unwrap();
        old.conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        old.create("local", "committed WAL 原始 data", "wal-row")
            .unwrap();
        let before = rows(&old.conn);
        assert!(
            fs::metadata(root.path().join("wal.sqlite3-wal"))
                .unwrap()
                .len()
                > 0
        );
        let current = Store::open(&path).unwrap();
        assert_eq!(
            current
                .conn
                .pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            19
        );
        let files = backup_files(root.path());
        assert_eq!(files.len(), 1);
        let info = fs::symlink_metadata(&files[0]).unwrap();
        assert!(info.is_file());
        assert_eq!(info.mode() & 0o7777, 0o600);
        assert_eq!(info.nlink(), 1);
        let backup =
            Connection::open_with_flags(&files[0], rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
        assert_eq!(
            backup
                .pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                .unwrap(),
            18
        );
        assert_eq!(rows(&backup), before);
        let after = rows(&current.conn);
        for (name, values) in before {
            assert_eq!(after[&name], values);
        }
        drop(current);
        drop(old);
        drop(backup);
        Store::open(&path).unwrap();
        assert_eq!(backup_files(root.path()).len(), 1);
    }
    #[test]
    fn host19_future20_refusal_keeps_delete_mode_main_and_file_inventory_exact() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("future.sqlite3");
        drop(Store::open(&path).unwrap());
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "journal_mode", "DELETE").unwrap();
        db.pragma_update(None, "user_version", 20).unwrap();
        drop(db);
        let before = fs::read(&path).unwrap();
        let mut names: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .map(|p| p.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(
            Store::open(&path).err().unwrap().code,
            "VERSION_UNSUPPORTED"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        let mut after: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .map(|p| p.unwrap().file_name())
            .collect();
        after.sort();
        assert_eq!(after, names);
    }
    #[test]
    fn host19_invalid_current_schema_refuses_before_history_recovery() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("invalid.sqlite3");
        let mut store = Store::open(&path).unwrap();
        store
            .create("local", "preserve before startup validation", "invalid")
            .unwrap();
        store
            .conn
            .execute_batch("DROP INDEX host_registrations_name_id;")
            .unwrap();
        let before = rows(&store.conn);
        drop(store);
        assert!(Store::open(&path).is_err());
        let db = Connection::open(&path).unwrap();
        assert_eq!(rows(&db), before);
        assert_eq!(backup_files(root.path()).len(), 0);
    }
}
