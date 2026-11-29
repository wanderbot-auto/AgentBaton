use agentbaton_core::{
    ipc::{call, Daemon},
    storage::Store,
};
use serde_json::{json, Value};
use std::{
    fs::{OpenOptions, Permissions},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::JoinHandle,
};

struct Server {
    runtime: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    fn start(runtime: &Path) -> Self {
        let daemon = Daemon::bind(runtime).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let run = stop.clone();
        let thread = std::thread::spawn(move || daemon.run(run).unwrap());
        Self {
            runtime: runtime.into(),
            stop,
            thread: Some(thread),
        }
    }

    fn call(&self, request: Value) -> Value {
        call(&self.runtime, request).unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn fixture() -> tempfile::TempDir {
    tempfile::Builder::new()
        .permissions(Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}

#[test]
fn snapshot_and_task_pages_still_work_after_task_1001() {
    let dir = fixture();
    let root = dir.path().canonicalize().unwrap();
    let database = root.join("baton.sqlite3");
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&database)
        .unwrap();
    let mut store = Store::open(&database).unwrap();
    let first = store.create("local", "Task 1", "fixture-1").unwrap();
    for index in 2..=1000 {
        store
            .create(
                "local",
                &format!("Task {index}"),
                &format!("fixture-{index}"),
            )
            .unwrap();
    }
    drop(store);
    let server = Server::start(&root);
    let snapshot = || server.call(json!({"method":"system.snapshot","params":{}}));
    assert_eq!(
        snapshot()["result"]["tasks"].as_array().unwrap().len(),
        1000
    );
    let last = server.call(json!({"method":"tasks.create","params":{"goal":"Task 1001"},"idempotency_key":"fixture-1001"}));
    let snapshot = snapshot();
    assert_eq!(snapshot["result"]["tasks"][0]["id"], last["result"]["id"]);
    let cursor = snapshot["result"]["tasks_next_cursor"].as_str().unwrap();
    let extra = server.call(json!({"method":"tasks.create","params":{"goal":"Task 1002"},"idempotency_key":"fixture-1002"}));
    assert!(extra["result"].is_object());
    let page = server.call(json!({"method":"tasks.page","params":{"before":cursor,"limit":100}}));
    assert_eq!(page["result"]["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(page["result"]["tasks"][0]["id"], first.id);
    assert!(page["result"]["next_cursor"].is_null());
    assert_eq!(
        server.call(json!({"method":"tasks.page","params":{"before":"unknown","limit":100}}))
            ["error"]["code"],
        "STALE_REVISION"
    );
}

#[test]
fn cancel_replay_returns_original_receipt_and_one_event() {
    let dir = fixture();
    let root = dir.path().canonicalize().unwrap();
    let server = Server::start(&root);
    let create = server.call(json!({"method":"tasks.create","params":{"goal":"Cancel fixture"},"idempotency_key":"create"}));
    let mut cancel = json!({
        "method":"tasks.cancel","params":{"task_id":create["result"]["id"]},
        "expected_revision":create["result"]["revision"],"idempotency_key":"cancel"
    });
    let first = server.call(cancel.clone());
    assert_eq!(first["result"]["state"], "cancelled");
    drop(server);
    let server = Server::start(&root);
    assert_eq!(server.call(cancel.clone())["result"], first["result"]);
    cancel["expected_revision"] = first["result"]["revision"].clone();
    assert_eq!(server.call(cancel)["error"]["code"], "CONFIG_CONFLICT");
    let events =
        server.call(json!({"method":"events.subscribe","params":{"cursor":0,"limit":100}}));
    assert_eq!(
        events["result"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["kind"] == "task.cancelled")
            .count(),
        1
    );
}
