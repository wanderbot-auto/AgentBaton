use agentbaton_core::{
    client_recovery_journal::TaskMessageIntent,
    sessions::{ManagedSession, TaskMessageResolution},
    storage::Store,
};
use agentbaton_workspaces::validation::sha256;
use rusqlite::{params, Connection};
use serde_json::json;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const TEXT: &str = "Original task message";

fn add_session(db: &Connection, task_id: &str) -> ManagedSession {
    let time = "2026-11-29T00:00:00Z".to_owned();
    let session = ManagedSession {
        id: Uuid::new_v4().to_string(),
        task_id: task_id.into(),
        project_id: "fixture-project".into(),
        workspace_id: "fixture-workspace".into(),
        connection_id: "fixture-connection".into(),
        grant_id: "fixture-grant".into(),
        state: "ready".into(),
        revision: 5,
        native_session_id: None,
        created_at: time.clone(),
        updated_at: time,
        last_error: None,
        turn_state: None,
        attempt_id: "fixture-attempt".into(),
        intent_id: "fixture-intent".into(),
        fencing_token: 1,
        runtime_snapshot: None,
    };
    db.execute(
        "INSERT INTO sessions VALUES(?1,?2,?3,?4,?5,?6,?6,?7,?8,?9,'{}')",
        params![
            session.id,
            session.task_id,
            session.project_id,
            session.workspace_id,
            session.connection_id,
            session.grant_id,
            session.state,
            serde_json::to_string(&session).unwrap(),
            Uuid::new_v4().to_string()
        ],
    )
    .unwrap();
    session
}

fn fixture(dir: &Path) -> (PathBuf, Store, Connection, ManagedSession) {
    let path = dir.join("baton.sqlite");
    let mut store = Store::open(&path).unwrap();
    let task = store
        .create("fixture-project", "Fixture goal", "create")
        .unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "INSERT INTO projects VALUES('fixture-project','{}','1','1','/fixture');
         INSERT INTO managed_workspaces VALUES('fixture-workspace','fixture-project','{}','ready','fixture','{}','/workspace');
         INSERT INTO connections VALUES('fixture-connection','{}');
         INSERT INTO execution_grants VALUES('fixture-grant','fixture-project',NULL,'{}');",
    )
    .unwrap();
    let session = add_session(&db, &task.id);
    (path, store, db, session)
}

fn intent(session: &ManagedSession) -> TaskMessageIntent {
    TaskMessageIntent {
        session_id: session.id.clone(),
        request_key: Uuid::new_v4().to_string(),
        expected_revision: session.revision,
        text_sha256: sha256(TEXT.as_bytes()),
    }
}

#[test]
fn discarded_intent_refuses_late_send_after_reopen_without_creating_a_turn() {
    let dir = tempfile::tempdir().unwrap();
    let (path, mut store, db, session) = fixture(dir.path());
    let intent = intent(&session);
    let other = add_session(&db, &session.task_id);
    let sequence = store.sequence().unwrap();
    let original = store.resolve_task_message(&intent).unwrap();
    assert_eq!(
        original,
        TaskMessageResolution::Discarded {
            intent: intent.clone()
        }
    );
    assert_eq!(
        store.get_session(&session.id).unwrap().revision,
        session.revision
    );
    assert_eq!(store.sequence().unwrap(), sequence);
    drop(store);

    let mut reopened = Store::open(&path).unwrap();
    // The normal restart recovery updates the abandoned ready session. Use
    // its recovered state as the baseline for replays and delayed requests.
    let recovered = reopened.get_session(&session.id).unwrap();
    let recovered_sequence = reopened.sequence().unwrap();
    assert_eq!(recovered.state, "outcome_unknown");
    assert!(recovered.revision > session.revision);
    assert_eq!(reopened.resolve_task_message(&intent).unwrap(), original);
    assert_eq!(
        reopened
            .send_session(&session.id, TEXT, session.revision, &intent.request_key)
            .unwrap_err()
            .code,
        "TASK_MESSAGE_DISCARDED"
    );
    assert_eq!(
        reopened
            .send_session(
                &session.id,
                "changed text",
                session.revision,
                &intent.request_key
            )
            .unwrap_err()
            .code,
        "CONFIG_CONFLICT"
    );
    // The fence is scoped to the exact key and session. Alternate requests
    // reach the original revision guard.
    for (id, key) in [
        (session.id.as_str(), Uuid::new_v4().to_string()),
        (other.id.as_str(), intent.request_key.clone()),
    ] {
        assert_eq!(
            reopened.send_session(id, TEXT, 4, &key).unwrap_err().code,
            "STALE_REVISION"
        );
    }
    let mut changed = intent.clone();
    changed.text_sha256 = sha256(b"different");
    assert_eq!(
        reopened.resolve_task_message(&changed).unwrap_err().code,
        "CONFIG_CONFLICT"
    );
    assert_eq!(
        reopened.get_session(&session.id).unwrap().revision,
        recovered.revision
    );
    assert_eq!(reopened.sequence().unwrap(), recovered_sequence);
    assert_eq!(
        db.query_row("SELECT count(*) FROM session_turns", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn committed_turn_wins_and_returns_the_existing_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let (_, mut store, db, session) = fixture(dir.path());
    let intent = intent(&session);
    let turn_id = Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO session_turns VALUES(?1,?2,'pending',?3,?4,?5)",
        params![
            turn_id,
            session.id,
            json!({"turn_id":turn_id,"text":TEXT}).to_string(),
            intent.request_key,
            json!({"text":TEXT,"expected_revision":session.revision}).to_string(),
        ],
    )
    .unwrap();
    let TaskMessageResolution::Committed { receipt } = store.resolve_task_message(&intent).unwrap()
    else {
        panic!("The previously committed turn must be returned");
    };
    assert_eq!(receipt.turn_id, turn_id);
    assert_eq!(receipt.session_id, session.id);
    assert_eq!(receipt.task_id, session.task_id);
    assert_eq!(receipt.text, TEXT);
    assert!(
        !store
            .send_session(&session.id, TEXT, session.revision, &intent.request_key)
            .unwrap()
            .1
    );
    let mut changed = intent;
    changed.text_sha256 = sha256(b"different");
    assert_eq!(
        store.resolve_task_message(&changed).unwrap_err().code,
        "CONFIG_CONFLICT"
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM idempotency WHERE scope LIKE '%:sessions.discard_saved_message'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn a_future_revision_cannot_discard_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let (_, mut store, _, session) = fixture(dir.path());
    let mut intent = intent(&session);
    intent.expected_revision += 1;
    assert_eq!(
        store.resolve_task_message(&intent).unwrap_err().code,
        "STALE_REVISION"
    );
    intent.expected_revision -= 1;
    assert!(matches!(
        store.resolve_task_message(&intent).unwrap(),
        TaskMessageResolution::Discarded { .. }
    ));
}
