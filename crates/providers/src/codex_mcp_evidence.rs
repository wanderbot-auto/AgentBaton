//! Raw-free projections of the repository-pinned Codex v2 MCP item notifications.

use crate::{McpToolObservation, McpToolObservationState};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_CALLS_PER_TURN: usize = 128;

#[derive(Default)]
pub(super) struct McpTurnEvidence {
    items: BTreeMap<String, McpToolObservation>,
    awaiting_ack: Vec<McpToolObservation>,
}

pub(super) fn call_ref(native_item_id: &str) -> String {
    digest(b"codex-mcp-call", native_item_id)
}

fn digest(domain: &[u8], identifier: &str) -> String {
    let mut sha = Sha256::new();
    sha.update(domain);
    sha.update([0]);
    sha.update(identifier.as_bytes());
    format!("{:x}", sha.finalize())
}

fn bounded_name<'a>(item: &'a Value, field: &str, valid: fn(u8) -> bool) -> Option<&'a str> {
    item[field]
        .as_str()
        .filter(|name| !name.is_empty() && name.len() <= 64 && name.bytes().all(valid))
}

impl McpTurnEvidence {
    pub(super) fn observe(
        &mut self,
        method: &str,
        params: &Value,
        turn_id: &str,
        item_id: &str,
        acknowledged: bool,
    ) -> Option<McpToolObservation> {
        let item = &params["item"];
        let state = match (method, item["status"].as_str()?) {
            ("item/started", "inProgress") if params["startedAtMs"].is_i64() => {
                McpToolObservationState::Started
            }
            ("item/completed", "completed")
                if params["completedAtMs"].is_i64() && item["error"].is_null() =>
            {
                McpToolObservationState::Completed
            }
            ("item/completed", "failed") if params["completedAtMs"].is_i64() => {
                McpToolObservationState::Failed
            }
            _ => return None,
        };
        // The pinned item requires arguments. Its value is deliberately opaque.
        item.get("arguments")?;
        let server = bounded_name(item, "server", |b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-'
        })?;
        let tool = bounded_name(item, "tool", |b| {
            b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
        })?;
        let observation = McpToolObservation {
            native_turn_ref: digest(b"codex-mcp-turn", turn_id),
            tool_call_ref: call_ref(item_id),
            server: server.into(),
            tool: tool.into(),
            state,
        };
        match self.items.get(&observation.tool_call_ref) {
            Some(prior)
                if prior.state == McpToolObservationState::Started
                    && state != McpToolObservationState::Started
                    && prior.server == server
                    && prior.tool == tool => {}
            Some(_) => return None,
            None if self.items.len() >= MAX_CALLS_PER_TURN => return None,
            None => {}
        }
        self.items
            .insert(observation.tool_call_ref.clone(), observation.clone());
        if acknowledged {
            Some(observation)
        } else {
            self.awaiting_ack.push(observation);
            None
        }
    }

    pub(super) fn acknowledge(&mut self) -> Vec<McpToolObservation> {
        std::mem::take(&mut self.awaiting_ack)
    }
}
