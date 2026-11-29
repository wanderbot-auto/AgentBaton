use super::{session_from, session_turn_record, turn_key_conflict};
use crate::{
    client_recovery_journal::TaskMessageIntent,
    storage::{db_error, decode, encode, Store},
    CoreError, Result,
};
use agentbaton_workspaces::validation::sha256;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TaskMessageReceipt {
    pub session_id: String,
    pub task_id: String,
    pub turn_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskMessageResolution {
    Committed { receipt: TaskMessageReceipt },
    Discarded { intent: TaskMessageIntent },
}

impl Store {
    pub(crate) fn recover_saved_task_message(&self, intent: &TaskMessageIntent) -> Result<Value> {
        self.check_task_message_intent(intent)?;
        Ok(json!(saved_receipt(&self.conn, intent)?))
    }

    /// Reconcile a saved ordinary send after the user confirms they want to
    /// discard it if uncommitted. Return its receipt if it already committed.
    /// A durable record excludes an uncommitted send before releasing the
    /// SQLite write transaction, even when its original request arrives later.
    pub fn resolve_task_message(
        &mut self,
        intent: &TaskMessageIntent,
    ) -> Result<TaskMessageResolution> {
        self.check_task_message_intent(intent)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if let Some(receipt) = saved_receipt(&tx, intent)? {
            return Ok(TaskMessageResolution::Committed { receipt });
        }
        let session = session_from(&tx, &intent.session_id)?;
        if intent.expected_revision > session.revision {
            return Err(CoreError::new(
                "STALE_REVISION",
                "Saved message revision is ahead of this session",
            ));
        }
        match discarded_intent(&tx, &intent.session_id, &intent.request_key)? {
            Some(original) if original != *intent => return Err(turn_key_conflict()),
            Some(_) => {}
            None => {
                tx.execute(
                    "INSERT INTO idempotency(scope,key,payload,result) VALUES(?1,?2,?3,?4)",
                    params![
                        discard_scope(&intent.session_id),
                        intent.request_key,
                        encode(intent)?,
                        r#"{"state":"discarded"}"#
                    ],
                )
                .map_err(db_error)?;
            }
        }
        tx.commit().map_err(db_error)?;
        Ok(TaskMessageResolution::Discarded {
            intent: intent.clone(),
        })
    }

    fn check_task_message_intent(&self, intent: &TaskMessageIntent) -> Result<()> {
        intent.validate()?;
        self.require_ordinary_session(&intent.session_id)?;
        self.require_manual_turn_key(&intent.session_id, &intent.request_key)
    }
}

fn saved_receipt(
    conn: &Connection,
    intent: &TaskMessageIntent,
) -> Result<Option<TaskMessageReceipt>> {
    let Some((turn_id, payload)) =
        session_turn_record(conn, &intent.session_id, &intent.request_key)?
    else {
        return Ok(None);
    };
    let payload: Value = decode(&payload)?;
    let text = payload["text"].as_str().ok_or_else(turn_key_conflict)?;
    if payload["expected_revision"].as_u64() != Some(intent.expected_revision)
        || sha256(text.as_bytes()) != intent.text_sha256
    {
        return Err(turn_key_conflict());
    }
    let session = session_from(conn, &intent.session_id)?;
    Ok(Some(TaskMessageReceipt {
        session_id: session.id,
        task_id: session.task_id,
        turn_id,
        text: text.into(),
    }))
}

fn discard_scope(session_id: &str) -> String {
    format!("local:{session_id}:sessions.discard_saved_message")
}

fn discarded_intent(
    conn: &Connection,
    session_id: &str,
    request_key: &str,
) -> Result<Option<TaskMessageIntent>> {
    let payload: Option<String> = conn
        .query_row(
            "SELECT payload FROM idempotency WHERE scope=?1 AND key=?2",
            params![discard_scope(session_id), request_key],
            |row| row.get(0),
        )
        .optional()
        .map_err(db_error)?;
    payload
        .map(|raw| {
            let intent: TaskMessageIntent = decode(&raw)?;
            intent.validate()?;
            if intent.session_id != session_id || intent.request_key != request_key {
                return Err(turn_key_conflict());
            }
            Ok(intent)
        })
        .transpose()
}

pub(super) fn check_discarded_send(
    conn: &Connection,
    session_id: &str,
    request_key: &str,
    revision: u64,
    text: &str,
) -> Result<()> {
    if let Some(intent) = discarded_intent(conn, session_id, request_key)? {
        if intent.expected_revision != revision || intent.text_sha256 != sha256(text.as_bytes()) {
            return Err(turn_key_conflict());
        }
        return Err(CoreError::new(
            "TASK_MESSAGE_DISCARDED",
            "The saved task message was discarded before submission",
        ));
    }
    Ok(())
}
