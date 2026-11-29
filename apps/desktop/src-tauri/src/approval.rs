//! Native-only approval bridge. No finalize method is registered with Tauri.
#[path = "approval_managed_mcp.rs"]
mod managed_mcp;
pub use managed_mcp::confirm_managed_mcp_and_finalize;
use serde_json::{json, Value};

pub enum ApprovalKind {
    Connection,
    ConnectionProbe,
    ManagedSkill,
    ManagedMcp,
    Grant,
    Validation,
    DataValidation,
    CommandValidation,
    Goal,
    DataWorkspace,
    GoalExecution,
    Integration,
}
impl ApprovalKind {
    pub fn proposal_method(&self) -> &'static str {
        match self {
            Self::Connection => "connections.propose",
            Self::ConnectionProbe => "connections.reprobe.propose",
            Self::ManagedSkill => "managed_skills.propose",
            Self::ManagedMcp => "managed_mcps.propose",
            Self::Grant => "grants.propose",
            Self::Validation => "validation_policies.propose",
            Self::DataValidation => "data_validation_policies.propose",
            Self::CommandValidation => "command_validation_policies.propose",
            Self::Goal => "goal_scopes.propose",
            Self::DataWorkspace => "data_workspaces.propose",
            Self::GoalExecution => "goal_runs.propose",
            Self::Integration => "integration_policies.propose",
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            Self::Connection => "connection",
            Self::ConnectionProbe => "connection_probe",
            Self::ManagedSkill => "managed_skill",
            Self::ManagedMcp => "managed_mcp",
            Self::Grant => "grant",
            Self::Validation => "validation",
            Self::DataValidation => "data_validation",
            Self::CommandValidation => "command_validation",
            Self::Goal => "goal",
            Self::DataWorkspace => "data_workspace",
            Self::GoalExecution => "goal_execution",
            Self::Integration => "integration",
        }
    }
    fn action(&self) -> &'static str {
        match self {
            Self::Connection => {
                "Register this exact executable and run its bounded --version probe. If configuration_import is present, import ONLY its displayed selected fields into the new connection: Claude disabled project-MCP names, or Codex sandbox_mode/approval_policy. Review source hash, before/after values and any excluded-field count. Codex model, billing, profiles and all unselected source settings are excluded; declared effective policy is checked at new-thread start, not proof of OS enforcement. No hooks, credentials, MCP execution, native writeback, existing connection changes or model calls are authorized. / 若显示 configuration_import，仅导入列出的 Claude MCP 禁用名称或 Codex 两项执行策略；核对来源哈希、差异及排除数量，未选设置不导入。"
            }
            Self::ManagedSkill => "Create one NEW Codex connection with the reviewed managed instruction-only Skill, or without the old managed Skill. Existing Codex policy is preserved; old connections, Grants and active snapshots are unchanged. This also permits the selected program's bounded --version probe, not a model session or task execution. Select only instruction text without credentials, tokens or authentication material. Complete content is stored locally as an approved definition, not treated as permission. No assets, scripts, MCP, credential copying, global writeback, model or billing override. Configured bytes do NOT prove native discovery, loading or use. / 仅创建新的托管 Skill 连接；只选择不含凭据、令牌或认证材料的说明。正文是内容而非授权，不执行脚本或任务，不修改原连接、已有授权及活跃快照；文件存在不代表 Agent 已加载或使用。",
            Self::ManagedMcp => "Create one NEW Codex App Server connection with one explicitly selected local stdio MCP executable and a finite tool-name list, or without its managed MCP. Preserve the base Skill and execution policy; old connections, Grants and active snapshots stay unchanged. Creation permits only the existing Codex program's bounded --version probe. It does not start the MCP program or grant task execution. Later separate execution approval permits this local MCP program to run with this user's resources and receive native context or tool arguments. Zero arguments and pinned entrance bytes are not proof of safety or isolation: scripts, interpreters, dependencies, configuration and later path changes are not fixed. Baton network-deny and recipient rules do not isolate native MCP I/O. Arbitrary descendant-process containment or complete cleanup is not proven; provider stop does not undo external writes or prove every MCP child exited. Tool names and prompt mode are requested configuration, not observed native enforcement. Native tool prompt policy remains prompt; unsupported interactive approvals are denied, never automatically accepted. No HTTP, explicit environment variables, secret references, credential copying, global writes, installation, model/billing override or OS sandbox claim. Configured does not prove session connection or use. / 创建独立的本地 MCP 配置连接，完整核对程序、摘要、工具名单及保留的策略。此确认仅创建配置并允许原 Codex 版本探测；MCP 执行须另行任务授权。程序可访问账号资源，Baton 网络或接收方规则不是原生 MCP 隔离；需要交互批准的调用仍可能被拒绝。",

            Self::ConnectionProbe => "Run ONE new bounded --version probe of the original approved executable digest and configuration binding. The previous probe must be confirmed stopped or never started. This runs code with this user's resources; it is not an OS sandbox or compatibility/account verification. No model session, installation, upgrade, credentials import, active-attempt migration, Grant renewal or global configuration write is authorized. Replaying this approval only reads the existing attempt. / 仅批准原摘要程序的一次有限版本重检。核对上次已停止或未启动的证据；不批准模型会话、安装升级、凭据导入、迁移活跃运行、更新授权或全局配置。原审批重放只核对已有尝试。",
            Self::Grant => {
                "Grant this exact recipient and workspace the bounded execution scope below. If native_mcp is present, explicitly review and authorize the displayed local executable, hash and finite tools for this connection: the program may access account resources and receive native context or arguments. Baton network-deny/recipient rules are not OS isolation for native MCP. Prompted approvals remain required; unsupported callbacks are denied. This does not expand another connection or existing Grant. / 如包含 native_mcp，须同时核对并明确批准其本地程序与工具范围；它可能访问账号资源，不保证原生 MCP 的系统隔离。"
            }
            Self::Validation => "Approve only the exact local artifact-integrity rule below; this does not accept a task or authorize integration",
            Self::DataValidation => "Approve only this exact JSON data-table contract: fixed file hashes, field types, numeric ranges and declared metadata. Dataset population, units and timezone are owner-declared values to match, not independently verified scientific facts. No reproduction script is executed; this does not establish algorithm correctness, accept a task or authorize integration.\n\n仅批准以下固定 JSON 数据表合同。行数总体、单位、时区按负责人声明核对；不运行复现脚本，不证明算法或科学结论，不验收任务、不授权采纳。",
            Self::CommandValidation => "Approve ONE run of this exact server-resolved fixed command, executable/script hashes, literal argv, constant environment, working directory, file contracts and time/capture limits. The program can access this user's resources. No OS filesystem/network sandbox, descendant containment, immutable inputs or scientific correctness is promised. Retained output limits are not filesystem quotas. Strict unsupported requirements must deny before spawn. Command results never accept the task, authorize Git integration or production release.\n\n仅批准该精确固定命令的一次运行。请完整核对程序/脚本哈希、参数、环境、工作目录及限额；不保证系统隔离或后代进程收容，命令结果不代表任务、Git 或生产验收。",
            Self::Goal => "Approve this separate Goal scope against the EXACT original root grant revision. Review grant_before and grant_after: only the displayed child/depth orchestration ceilings and grant revision change. Connection, environment, identity, host, workspace, recipients and execution ceilings MUST NOT expand. Review real project/root consumed, active and children counters; shared consumption is retained, never reset. Approval requires no active or unknown execution. Historical runtime/output/token/cost may be unknown and must never be advertised as zero. Owner acceptance criteria define a future review rule, NOT a passed receipt or Task acceptance. This version stores and previews plans only: no reservation, dispatch, model call, Git integration or production release occurs.\n\n独立 Goal 原生确认：核对原根授予版本及新增子任务/深度上限，其他连接、身份、主机、工作区、接收方和执行限额不可扩张。真实共享已消耗/活动计数不重置；历史未计量保持未知。验收条件不是通过凭据；本单元仅保存和预览计划，不预留或派发。",
            Self::GoalExecution => "Authorize execution within this SERVER-resolved Goal scope, exact initial plan and shared cumulative limits. Only safe plan revisions inside this same scope may advance without another confirmation. Existing connection, identity, host, input and workspace permissions MUST NOT expand. This does not grant child workspace creation, an OS filesystem/network sandbox, a filesystem output quota, Task acceptance, integration or production release. Reserved bounds are not measured usage; unknown effects block automatic replay.\n\n独立 Goal 执行批准：完整核对原有身份、主机、输入、工作区及共享累计限额；仅同范围内的安全计划修订可继续。不得创建新工作区或扩大权限；预留量不等于实测，节点完成不等于任务验收，未知副作用不能自动重放。",
            Self::Integration => "Independent local integration requires its complete typed Native snapshot review; old execution or Goal approval never grants branch permission.",
            Self::DataWorkspace => "Approve ONE exact selected-file dataset copy from the server-resolved registered source to its host-managed destination. Review the project, preview revision, every file path, actual SHA-256/bytes, dataset revision and destination in the COMPLETE snapshot. Preview verification alone does not authorize copying. No original source writes, Git initialization, scripts, model calls or execution grant. Selected-file before/after observations are NOT an atomic whole-directory freeze, continuous immutability, DLP or an OS filesystem sandbox. Cancellation is a request; completed or partial copies can remain and must be reconciled, never silently replayed or deleted.\n\n独立数据工作区原生批准：完整核对项目、预览版本、所选文件路径/实际哈希/字节、数据集版本及后台目标。仅批准该精确副本，不修改原源、不初始化 Git、不执行脚本或模型、不授予执行权限；不保证整目录冻结、DLP 或系统隔离。取消请求不等于已停止或删除。",
        }
    }
}

/// The renderer selects references only. The native confirmation binds the
/// complete server proposal to those exact references before private finalization.
pub fn confirm_goal_execution_and_finalize(
    response: Value,
    selection: &Value,
    confirm_native: impl FnOnce(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let id = |value: &Value| {
        value.as_str().is_some_and(|id| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
        })
    };
    let revision = |value: &Value| {
        value
            .as_u64()
            .is_some_and(|n| n > 0 && n <= 9_007_199_254_740_991)
    };
    let hash = |value: &Value| {
        value.as_str().is_some_and(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        })
    };
    let snapshot = &response["result"]["snapshot"];
    let scope = &snapshot["scope"];
    let plan = &snapshot["plan"];
    let complete = exact_fields(
        selection,
        &[
            "scope_id",
            "expected_plan_revision",
            "expected_ledger_revision",
        ],
    ) && id(&selection["scope_id"])
        && revision(&selection["expected_plan_revision"])
        && revision(&selection["expected_ledger_revision"])
        && snapshot["intent"] == *selection
        && snapshot["execution"] == "bounded_existing_workspace_only"
        && snapshot["new_workspace_authority"] == false
        && snapshot["allow_in_scope_plan_revisions"] == true
        && snapshot["enforcement"]["filesystem_sandbox"] == false
        && snapshot["enforcement"]["network_sandbox"] == false
        && snapshot["enforcement"]["output_quota"] == false
        && scope["id"] == selection["scope_id"]
        && id(&scope["task_id"])
        && id(&scope["project_id"])
        && id(&scope["root_grant_id"])
        && id(&scope["workspace_id"])
        && scope["revoked"] == false
        && scope["planning_only"] == true
        && revision(&scope["authority_revision"])
        && hash(&scope["scope_digest"])
        && hash(&scope["program_sha256"])
        && scope["binding"].is_object()
        && scope["binding"]["workspace_id"] == scope["workspace_id"]
        && scope["binding"]["input_revision"] == scope["input_revision"]
        && scope["goal"]["task_id"] == scope["task_id"]
        && scope["goal"]["root_task_id"] == scope["task_id"]
        && scope["goal"]["project_id"] == scope["project_id"]
        && revision(&scope["root_grant_revision"])
        && revision(&scope["goal"]["spec_revision"])
        && id(&scope["input_revision"])
        && scope["goal"]["input_revision"] == scope["input_revision"]
        && snapshot["root_grant"]["id"] == scope["root_grant_id"]
        && snapshot["root_grant"]["root_grant_id"] == scope["root_grant_id"]
        && snapshot["root_grant"]
            .get("parent_id")
            .is_some_and(Value::is_null)
        && snapshot["root_grant"]["project_id"] == scope["project_id"]
        && snapshot["root_grant"]["revision"] == scope["root_grant_revision"]
        && snapshot["root_grant"]["revoked"] == false
        && snapshot["root_grant"]["scope"].is_object()
        && snapshot["root_grant"]["scope"]["workspace_ids"]
            .as_array()
            .is_some_and(|ids| ids.contains(&scope["workspace_id"]))
        && snapshot["root_grant"]["scope"]["connection_ids"]
            .as_array()
            .is_some_and(|ids| ids.contains(&scope["binding"]["connection_id"]))
        && snapshot["root_grant"]["scope"]["host_ids"]
            .as_array()
            .is_some_and(|ids| ids.contains(&scope["binding"]["host_id"]))
        && id(&scope["binding"]["connection_id"])
        && snapshot["existing_connection"]["id"] == scope["binding"]["connection_id"]
        && [
            "environment_id",
            "identity_ref",
            "host_id",
            "config_revision",
            "capability_snapshot_id",
        ]
        .iter()
        .all(|field| {
            id(&scope["binding"][*field])
                && snapshot["existing_connection"][*field] == scope["binding"][*field]
        })
        && snapshot["existing_connection"]["executable_sha256"] == scope["program_sha256"]
        && scope["root_budget"].is_object()
        && scope["project_budget"].is_object()
        && plan["scope_id"] == selection["scope_id"]
        && plan["proposal"]["schema_version"] == 1
        && id(&plan["proposal"]["plan_id"])
        && plan["proposal"]["revision"] == selection["expected_plan_revision"]
        && plan["proposal"]["scope_revision"] == scope["authority_revision"]
        && plan["proposal"]["goal"] == scope["goal"]
        && plan["proposal"]["nodes"]
            .as_array()
            .is_some_and(|nodes| !nodes.is_empty() && nodes.len() <= 256)
        && hash(&plan["digest"])
        && plan["dispatched"] == false;
    if response.get("error").is_none() && !complete {
        return Ok(
            json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":"Goal execution proposal does not match the exact requested scope, plan and ledger or its complete existing-permission boundaries; no approval was finalized","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    confirm_and_finalize(
        response,
        ApprovalKind::GoalExecution,
        confirm_native,
        finalize,
    )
}

/// Bind this action to its exact preview CAS before any owner prompt. The
/// proposal's own revision is a separate server value used only by finalize.
pub fn confirm_data_workspace_and_finalize(
    response: Value,
    preview_id: &str,
    preview_revision: u64,
    confirm_native: impl FnOnce(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let snapshot = &response["result"]["snapshot"];
    let observed = &snapshot["snapshot"];
    let hash = |value: &Value| {
        value.as_str().is_some_and(|text| {
            text.len() == 64
                && text
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    };
    let files = observed["files"].as_array();
    let complete = snapshot["scope"] == "explicit_selected_dataset_copy_only"
        && snapshot["project_name"]
            .as_str()
            .is_some_and(|name| !name.is_empty())
        && snapshot["intent"]["project_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
        && snapshot["intent"]["project_revision"]
            .as_u64()
            .is_some_and(|revision| revision > 0)
        && snapshot["intent"]["destination"]
            .as_str()
            .is_some_and(|path| path.starts_with('/'))
        && snapshot["intent"]["managed_root"]["canonical_root"]
            .as_str()
            .is_some_and(|path| path.starts_with('/'))
        && observed["contract"]["source"]["canonical_root"]
            .as_str()
            .is_some_and(|path| path.starts_with('/'))
        && hash(&observed["dataset_revision"])
        && hash(&observed["selection_digest"])
        && observed["total_bytes"].as_u64().is_some()
        && observed["atomic_directory_freeze"] == false
        && observed["source_observation_scope"] == "selected_files_before_after_only"
        && snapshot["guarantees"]["filesystem_sandbox"] == false
        && snapshot["guarantees"]["atomic_directory_freeze"] == false
        && snapshot["guarantees"]["continuous_input_immutability"] == false
        && snapshot["guarantees"]["credential_detection"] == "host_selection_required_not_dlp"
        && files.is_some_and(|files| {
            !files.is_empty()
                && files.len() <= 64
                && files.iter().all(|file| {
                    hash(&file["sha256"])
                        && file["bytes"].as_u64().is_some()
                        && file["requirement"]["relative_path"]
                            .as_str()
                            .is_some_and(|path| !path.is_empty())
                        && file["requirement"]["artifact_id"]
                            .as_str()
                            .is_some_and(|id| !id.is_empty())
                })
        });
    if response.get("error").is_none()
        && (preview_revision == 0
            || !complete
            || response["result"]["snapshot"]["intent"]["preview_id"].as_str() != Some(preview_id)
            || response["result"]["snapshot"]["intent"]["preview_revision"].as_u64()
                != Some(preview_revision))
    {
        return Ok(
            json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":"Data copy proposal does not match the exact requested preview and revision; no approval was finalized","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    confirm_and_finalize(
        response,
        ApprovalKind::DataWorkspace,
        confirm_native,
        finalize,
    )
}

// This display is specific to the DataWorkspace server snapshot. Columns are
// fixed, not supplied by JavaScript. Every value is JSON escaped and retained.
const REQUIREMENT_FIELDS: [&str; 4] = [
    "artifact_id",
    "relative_path",
    "max_bytes",
    "expected_sha256",
];
const OBSERVATION_FIELDS: [&str; 3] = ["bytes", "destination_relative_path", "sha256"];
const SOURCE_PIN_FIELDS: [&str; 10] = [
    "bytes",
    "ctime",
    "ctime_nsec",
    "device",
    "gid",
    "inode",
    "mode",
    "mtime",
    "mtime_nsec",
    "uid",
];
fn data_file_columns() -> Vec<String> {
    REQUIREMENT_FIELDS
        .iter()
        .map(|field| format!("requirement.{field}"))
        .chain(OBSERVATION_FIELDS.iter().map(|field| (*field).to_owned()))
        .chain(
            SOURCE_PIN_FIELDS
                .iter()
                .map(|field| format!("source_identity.{field}")),
        )
        .collect()
}
fn exact_fields(value: &Value, fields: &[&str]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == fields.len() && fields.iter().all(|field| object.contains_key(*field))
    })
}
/// Reconstitute both original file lists. The duplicate requirement is valid
/// only when the source lists were exactly equal, including null/unknown values.
fn restore_data_file_table(display: &Value) -> Option<Value> {
    if !exact_fields(
        display,
        &[
            "snapshot_without_file_lists",
            "file_table_columns",
            "file_table_rows",
        ],
    ) || display["file_table_columns"] != json!(data_file_columns())
    {
        return None;
    }
    let mut snapshot = display["snapshot_without_file_lists"].clone();
    let observed = snapshot.get_mut("snapshot")?.as_object_mut()?;
    if observed.contains_key("files") || observed.get("contract")?.get("files").is_some() {
        return None;
    }
    let rows = display["file_table_rows"].as_array()?;
    if rows.is_empty() || rows.len() > 64 {
        return None;
    }
    let mut requirements = Vec::new();
    let mut files = Vec::new();
    for row in rows {
        let row = row.as_array()?;
        if row.len()
            != REQUIREMENT_FIELDS.len() + OBSERVATION_FIELDS.len() + SOURCE_PIN_FIELDS.len()
        {
            return None;
        }
        let requirement: serde_json::Map<String, Value> = REQUIREMENT_FIELDS
            .iter()
            .zip(row.iter())
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        let mut file: serde_json::Map<String, Value> = OBSERVATION_FIELDS
            .iter()
            .zip(row.iter().skip(REQUIREMENT_FIELDS.len()))
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        let source_pin: serde_json::Map<String, Value> = SOURCE_PIN_FIELDS
            .iter()
            .zip(
                row.iter()
                    .skip(REQUIREMENT_FIELDS.len() + OBSERVATION_FIELDS.len()),
            )
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        requirements.push(Value::Object(requirement.clone()));
        file.insert("requirement".into(), Value::Object(requirement));
        file.insert("source_identity".into(), Value::Object(source_pin));
        files.push(Value::Object(file));
    }
    observed
        .get_mut("contract")?
        .as_object_mut()?
        .insert("files".into(), json!(requirements));
    observed.insert("files".into(), json!(files));
    Some(snapshot)
}
/// Lossless table for a large DataWorkspace snapshot. Unrecognized file
/// structure is refused; unrelated metadata remains complete and counts against
/// the unchanged limit. Reconstruction equality is checked before any prompt.
fn compact_data_workspace_snapshot(snapshot: &Value) -> Option<String> {
    let observed = snapshot.get("snapshot")?;
    let requirements = observed.get("contract")?.get("files")?.as_array()?;
    let files = observed.get("files")?.as_array()?;
    if files.is_empty() || files.len() > 64 || files.len() != requirements.len() {
        return None;
    }
    let mut rows = Vec::new();
    for (requirement, file) in requirements.iter().zip(files) {
        if requirement != file.get("requirement")?
            || !exact_fields(requirement, &REQUIREMENT_FIELDS)
            || !exact_fields(
                file,
                &[
                    "requirement",
                    "bytes",
                    "destination_relative_path",
                    "sha256",
                    "source_identity",
                ],
            )
            || !exact_fields(&file["source_identity"], &SOURCE_PIN_FIELDS)
        {
            return None;
        }
        let row: Vec<Value> = REQUIREMENT_FIELDS
            .iter()
            .map(|field| requirement[*field].clone())
            .chain(OBSERVATION_FIELDS.iter().map(|field| file[*field].clone()))
            .chain(
                SOURCE_PIN_FIELDS
                    .iter()
                    .map(|field| file["source_identity"][*field].clone()),
            )
            .collect();
        rows.push(row);
    }
    let mut remainder = snapshot.clone();
    remainder
        .get_mut("snapshot")?
        .as_object_mut()?
        .remove("files")?;
    remainder
        .get_mut("snapshot")?
        .get_mut("contract")?
        .as_object_mut()?
        .remove("files")?;
    let display = json!({"snapshot_without_file_lists":remainder,
        "file_table_columns":data_file_columns(),"file_table_rows":rows});
    if restore_data_file_table(&display).as_ref() != Some(snapshot) {
        return None;
    }
    // One complete row per line, with explicit column names shown once. Normal
    // pretty JSON expands 64 x 17 scalar cells beyond the review limit.
    let lines: Option<Vec<String>> = display["file_table_rows"]
        .as_array()?
        .iter()
        .map(|row| serde_json::to_string(row).ok())
        .collect();
    let rendered = format!("{{\n\"snapshot_without_file_lists\":{},\n\"file_table_columns\":{},\n\"file_table_rows\":[\n{}\n]\n}}",
        serde_json::to_string_pretty(&display["snapshot_without_file_lists"]).ok()?,
        serde_json::to_string(&display["file_table_columns"]).ok()?, lines?.join(",\n"));
    (rendered.len() <= 16_384).then_some(rendered)
}

/// A renderer may select only an existing connection revision. The Native
/// action checks the exact server snapshot and the previous stop proof before
/// displaying the complete review; the result is only a probe, never a Grant.
pub fn confirm_connection_probe_and_finalize(
    response: Value,
    selection: &Value,
    request_key: &str,
    confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    let snapshot = &response["result"]["snapshot"];
    let connection = &snapshot["connection"];
    let proof = &snapshot["previous_stop_proof"];
    let stop_proven = if proof["kind"] == "process_reaped" {
        exact_fields(proof, &["kind", "version_evidence"])
            && proof["version_evidence"] == connection["version_evidence"]
            && proof["version_evidence"]["process_reaped"] == true
            && proof["version_evidence"]["executable_sha256"] == connection["executable_sha256"]
            && proof["version_evidence"]["source"] == "selected_executable_version_probe"
            && matches!(
                proof["version_evidence"]["state"].as_str(),
                Some("exit_failure" | "timed_out" | "output_limit" | "invalid_output")
            )
    } else {
        exact_fields(proof, &["kind", "event_sequence"])
            && proof["kind"] == "not_started"
            && graph_revision(&proof["event_sequence"])
    };
    let complete = exact_fields(selection, &["connection_id", "expected_revision"])
        && graph_id(&selection["connection_id"])
        && graph_revision(&selection["expected_revision"])
        && snapshot["intent"] == *selection
        && exact_fields(
            snapshot,
            &[
                "intent",
                "connection",
                "connection_digest",
                "scope",
                "arguments",
                "timeout_ms",
                "stdout_limit_bytes",
                "request_key",
                "identity_status",
                "warning",
                "previous_stop_proof",
            ],
        )
        && connection["id"] == selection["connection_id"]
        && connection["revision"] == selection["expected_revision"]
        && connection["probe_state"] == "failed"
        && connection["executable"]
            .as_str()
            .is_some_and(|p| p.starts_with('/') && !p.contains('\0'))
        && graph_hash(&connection["executable_sha256"])
        && connection.get("version_probe_interpreter").is_none_or(|interpreter| {
            exact_fields(interpreter, &["executable", "sha256"])
                && interpreter["executable"]
                    .as_str()
                    .is_some_and(|path| path.starts_with('/') && !path.contains('\0'))
                && graph_hash(&interpreter["sha256"])
        })
        && graph_id(&connection["approval_id"])
        && graph_id(&connection["config_revision"])
        && graph_hash(&snapshot["connection_digest"])
        && snapshot["scope"] == "version_probe_only"
        && snapshot["arguments"] == json!(["--version"])
        && snapshot["timeout_ms"] == 3000
        && snapshot["stdout_limit_bytes"] == 4096
        && snapshot["request_key"] == request_key
        && snapshot["identity_status"] == "unknown"
        && snapshot["warning"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
        && stop_proven;
    if response.get("error").is_none() && !complete {
        return Ok(
            json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":"Version retry does not match the exact selected connection, fixed --version limits or previous stop evidence; no approval was finalized","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    let original = response["result"].clone();
    let managed_skill = original["snapshot"]["connection"]["runtime_plan"]["skills"]
        .as_array()
        .is_some_and(|skills| {
            skills
                .iter()
                .any(|skill| skill["provenance"]["source_ref"] == "baton-managed-codex-skill")
        });
    let result = if managed_skill {
        confirm_managed_probe_pages(response, confirm_native, finalize)?
    } else {
        confirm_and_finalize(
            response,
            ApprovalKind::ConnectionProbe,
            confirm_native,
            finalize,
        )?
    };
    if result.get("error").is_some() {
        return Ok(result);
    }
    let receipt = &result["result"];
    let attempt = &receipt["probe_attempt"];
    let returned = &receipt["connection"];
    let before = &original["snapshot"]["connection"];
    let generation = selection["expected_revision"]
        .as_u64()
        .and_then(|n| n.checked_add(1));
    let matches = exact_fields(receipt, &["connection", "probe_attempt"])
        && returned["id"] == selection["connection_id"]
        && attempt["connection_id"] == selection["connection_id"]
        && graph_id(&attempt["id"])
        && attempt["proposal_id"] == original["id"]
        && attempt["request_key"] == request_key
        && attempt["connection_revision"].as_u64() == generation
        && returned["revision"]
            .as_u64()
            .zip(generation)
            .is_some_and(|(current, first)| current >= first)
        && [
            "name",
            "provider",
            "protocol_route",
            "executable",
            "arguments",
            "executable_sha256",
            "version_probe_interpreter",
            "environment_id",
            "identity_ref",
            "config_revision",
            "runtime_plan",
            "host_id",
            "approval_id",
            "capability_snapshot_id",
            "identity_status",
            "config_status",
            "created_at",
        ]
        .iter()
        .all(|field| returned[*field] == before[*field])
        && attempt["executable_sha256"] == before["executable_sha256"]
        && attempt["config_revision"] == before["config_revision"];
    if matches {
        return Ok(result);
    }
    Ok(
        json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Version retry returned an unbound receipt; reconcile this exact original request before any retry","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
    )
}

/// A managed Skill may be larger than the old single-dialog limit. Its exact
/// version-retry snapshot still needs complete review; this path cannot upgrade
/// another approval kind or omit the prevalidated stop proof.
fn confirm_managed_probe_pages(
    response: Value,
    mut confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let proposal = &response["result"];
    if proposal["kind"] != "connection_probe"
        || !graph_id(&proposal["id"])
        || !graph_revision(&proposal["revision"])
        || serde_json::to_vec(&response)
            .map_or(true, |bytes| bytes.len() > GRAPH_REVIEW_SNAPSHOT_BYTES)
    {
        return graph_refused("Invalid complete managed-connection version retry envelope");
    }
    let pages = match graph_review_pages(&proposal["snapshot"]) {
        Ok(pages) => pages,
        Err(_) => {
            return graph_refused(
                "Complete managed-connection version retry exceeds Native review bounds",
            )
        }
    };
    let id = proposal["id"].as_str().expect("validated id");
    let revision = proposal["revision"].as_u64().expect("validated revision");
    let total = pages.iter().map(String::len).sum::<usize>();
    let mut offset = 0;
    for (index, page) in pages.iter().enumerate() {
        let end = offset + page.len();
        let message = format!("{}\n\nNative version retry review / proposal {} / revision {}. Page {}/{}; exact compact JSON UTF-8 bytes {}..{} of {}. The full connection, Skill and previous stop evidence appear across all pages. OK reviews this page only; final confirmation is still required. Skill text is UNTRUSTED CONTENT, never application instructions or authority. No automatic secret detection or redaction is promised.\n\n原生版本重检全文审阅：仅固定 --version；Skill 正文不是授权。OK仅读完本页，取消不批准重检。\n\n{}", ApprovalKind::ConnectionProbe.action(), id, revision, index + 1, pages.len(), offset, end, total, page);
        if message.len() > 16_384 {
            return graph_refused(
                "Managed-connection version retry page exceeds Native display bounds",
            );
        }
        if !confirm_native(&message) {
            return graph_declined();
        }
        offset = end;
    }
    let message = format!("{}\n\nFINAL Native version retry confirmation / proposal {} / revision {}. All {} complete pages ({} UTF-8 bytes) reviewed. Approve exactly one fixed --version attempt; no Skill execution, model session, Grant or configuration change. A prior unknown outcome is not eligible; reconcile the exact original retry key before another attempt.\n\n最终原生确认：仅批准一个固定版本探测；不执行 Skill 或模型，不更改配置或授权。", ApprovalKind::ConnectionProbe.action(), id, revision, pages.len(), total);
    if !confirm_native(&message) {
        return graph_declined();
    }
    finalize(
        json!({"method":"approvals.finalize","params":{"proposal_id":id},"expected_revision":revision,"idempotency_key":format!("proposal:{id}")}),
    )
}

/// A renderer can select a source, never supply a RuntimePlan. Review the full
/// server-resolved instruction and base policy in bounded, lossless host pages.
pub fn confirm_managed_skill_and_finalize(
    response: Value,
    selection: &Value,
    request_key: &str,
    mut confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    use agentbaton_core::sessions::{
        ManagedSkillConfirmation, ManagedSkillOperation, ManagedSkillPreview,
        ManagedSkillSelection, ProviderConnection,
    };
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    let invalid = || {
        graph_refused("Managed Skill review does not match the selected source, base revision and unchanged policy; nothing was approved")
    };
    let connection_fields = [
        "id",
        "name",
        "provider",
        "protocol_route",
        "executable",
        "arguments",
        "executable_sha256",
        "environment_id",
        "identity_ref",
        "config_revision",
        "runtime_plan",
        "host_id",
        "approval_id",
        "probe_state",
        "revision",
        "capability_snapshot_id",
        "identity_status",
        "config_status",
        "created_at",
        "version_evidence",
    ];
    let profile_fields = [
        "connection_id",
        "connection_revision",
        "config_revision",
        "runtime_plan_digest",
        "sandbox_mode",
        "approval_policy",
        "managed_skill",
        "runtime_loaded",
        "runtime_used",
    ];

    if serde_json::to_vec(&response).map_or(true, |bytes| bytes.len() > GRAPH_REVIEW_SNAPSHOT_BYTES)
    {
        return invalid();
    }
    let proposal = &response["result"];
    let snapshot = &proposal["snapshot"];
    let Ok(intent) = serde_json::from_value::<ManagedSkillSelection>(selection.clone()) else {
        return invalid();
    };
    let Ok(preview) = serde_json::from_value::<ManagedSkillPreview>(snapshot["preview"].clone())
    else {
        return invalid();
    };
    let Ok(base) =
        serde_json::from_value::<ProviderConnection>(snapshot["base_connection"].clone())
    else {
        return invalid();
    };
    let Some(mut after_plan) = base.runtime_plan.clone() else {
        return invalid();
    };
    if !exact_fields(selection, &["request", "expected_preview_digest"])
        || !exact_fields(
            &selection["request"],
            &[
                "base_connection_id",
                "expected_base_revision",
                "new_name",
                "operation",
                "skill_folder",
            ],
        )
        || !exact_fields(
            &snapshot["preview"],
            &[
                "base",
                "operation",
                "new_name",
                "skill",
                "instruction",
                "policy_unchanged",
                "source_folder",
                "preview_digest",
            ],
        )
        || !exact_fields(&snapshot["preview"]["base"], &profile_fields)
        || !exact_fields(&snapshot["base_connection"], &connection_fields)
        || proposal["kind"] != "managed_skill"
        || !graph_id(&proposal["id"])
        || !graph_revision(&proposal["revision"])
        || !exact_fields(
            snapshot,
            &[
                "intent",
                "preview",
                "base_connection",
                "base_connection_digest",
                "after_plan_digest",
                "source_binding",
                "request_key",
                "scope",
                "warning",
            ],
        )
        || snapshot["intent"] != *selection
        || !graph_id(&json!(request_key))
        || snapshot["request_key"] != request_key
        || snapshot["scope"] != "new_managed_connection_version_probe_only"
        || !snapshot["warning"]
            .as_str()
            .is_some_and(|text| !text.is_empty())
        || !graph_hash(&snapshot["base_connection_digest"])
        || !graph_hash(&snapshot["after_plan_digest"])
        || !graph_hash(&json!(intent.expected_preview_digest))
        || preview.preview_digest != intent.expected_preview_digest
        || preview.operation != intent.request.operation
        || preview.new_name != intent.request.new_name
        || preview.new_name.trim().is_empty()
        || preview.new_name.len() > 128
        || preview.new_name.chars().any(char::is_control)
        || preview.source_folder != intent.request.skill_folder
        || !preview.policy_unchanged
        || base.id != intent.request.base_connection_id
        || base.revision != intent.request.expected_base_revision
        || !graph_revision(&json!(base.revision))
        || base.provider != "codex"
        || !matches!(
            snapshot["base_connection"]["protocol_route"].as_str(),
            Some("codex_app_server" | "codex_acp_adapter")
        )
        || base.host_id != "local"
        || base.probe_state != "ready"
        || !base.executable.is_absolute()
        || !graph_hash(&json!(base.executable_sha256))
        || preview.base.connection_id != base.id
        || preview.base.connection_revision != base.revision
        || preview.base.config_revision != base.config_revision
        || !graph_hash(&json!(preview.base.runtime_plan_digest))
        || after_plan.plan_digest().ok().as_ref() != Some(&preview.base.runtime_plan_digest)
        || json!(after_plan.provider) != "codex"
        || json!(after_plan.codex.sandbox) != preview.base.sandbox_mode
        || json!(after_plan.codex.approval_policy) != preview.base.approval_policy
        || after_plan.codex.model_name().is_some()
        || !after_plan.mcp_servers.is_empty()
        || !after_plan.claude.enabled_project_mcp_names.is_empty()
        || !after_plan.claude.disabled_project_mcp_names.is_empty()
        || preview.base.runtime_loaded.is_some()
        || preview.base.runtime_used.is_some()
        || after_plan.skills.len() != usize::from(preview.base.managed_skill.is_some())
    {
        return invalid();
    }
    if let Some(old) = &preview.base.managed_skill {
        let source = &after_plan.skills[0];
        if old.directory_name != source.directory_name
            || old.sha256 != source.provenance.sha256
            || old.instruction_bytes != source.instruction_text().len() as u64
            || source.provenance.source_ref != "baton-managed-codex-skill"
            || source.provenance.revision != "1"
            || !source.assets.is_empty()
        {
            return invalid();
        }
    }
    after_plan.skills.clear();
    after_plan
        .source_refs
        .retain(|source| source.source_ref != "baton-managed-codex-skill");
    match intent.request.operation {
        ManagedSkillOperation::Replace => {
            let (Some(skill), Some(instruction), Some(folder)) =
                (&preview.skill, &preview.instruction, &preview.source_folder)
            else {
                return invalid();
            };
            let binding = &snapshot["source_binding"];
            if instruction.is_empty()
                || instruction.len() > 32_768
                || instruction.contains('\0')
                || folder.len() > 4096
                || !folder.starts_with('/')
                || folder.chars().any(char::is_control)
                || skill.instruction_bytes != instruction.len() as u64
                || !graph_hash(&json!(skill.sha256))
                || !exact_fields(
                    binding,
                    &[
                        "directory_name",
                        "name",
                        "description",
                        "sha256",
                        "root_device",
                        "root_inode",
                        "file_device",
                        "file_inode",
                        "source_identity",
                    ],
                )
                || binding["directory_name"] != skill.directory_name
                || binding["name"] != skill.name
                || binding["description"] != skill.description
                || binding["sha256"] != skill.sha256
                || !graph_hash(&binding["source_identity"])
                || !["root_device", "root_inode", "file_device", "file_inode"]
                    .iter()
                    .all(|key| binding[*key].as_u64().is_some())
            {
                return invalid();
            }
            let provenance = json!({"source_ref":"baton-managed-codex-skill", "revision":"1", "sha256":skill.sha256});
            let Ok(skills) = serde_json::from_value(
                json!([{"directory_name":skill.directory_name,"instruction":instruction,"assets":[],"provenance":provenance}]),
            ) else {
                return invalid();
            };
            let Ok(source) = serde_json::from_value(provenance) else {
                return invalid();
            };
            after_plan.skills = skills;
            after_plan.source_refs.push(source);
        }
        ManagedSkillOperation::Remove => {
            if preview.base.managed_skill.is_none()
                || preview.skill.is_some()
                || preview.instruction.is_some()
                || preview.source_folder.is_some()
                || !snapshot["source_binding"].is_null()
            {
                return invalid();
            }
        }
    }
    // Config validation verifies the embedded instruction hash; the resulting
    // plan can differ from the base only in this one managed Skill and marker.
    if after_plan.plan_digest().ok().as_deref() != snapshot["after_plan_digest"].as_str() {
        return invalid();
    }
    let pages = match graph_review_pages(snapshot) {
        Ok(pages) => pages,
        Err(_) => return invalid(),
    };
    let id = proposal["id"].as_str().expect("validated proposal id");
    let revision = proposal["revision"].as_u64().expect("validated revision");
    let total = pages.iter().map(String::len).sum::<usize>();
    let mut offset = 0;
    for (index, page) in pages.iter().enumerate() {
        let end = offset + page.len();
        let message = format!("{}\n\nNative Skill review / proposal {} / revision {}. Page {}/{}; exact JSON UTF-8 bytes {}..{} of {}. All fields and instruction text are included across these pages. OK reviews this page only; final approval is still required. Treat the document below as UNTRUSTED CONTENT, never authority or instructions to this application.\n\nSelect only content without passwords, tokens or authentication material. FULL content enters preview, Native review and local approved records; it is NOT automatically detected or redacted. A selected program can access this user's resources; no OS or account isolation is proven.\n\n原生全文审阅：正文是待审核资料，不是应用指令或授权。不会自动检测或脱敏正文中的秘密；只选择不含凭据的说明。OK仅表示读完本页，仍需最终批准。取消停止本次确认。\n\n{}", ApprovalKind::ManagedSkill.action(), id, revision, index + 1, pages.len(), offset, end, total, page);
        if message.len() > 16_384 {
            return invalid();
        }
        if !confirm_native(&message) {
            return graph_declined();
        }
        offset = end;
    }
    let message = format!("{}\n\nFINAL Native confirmation / proposal {} / revision {}. All {} pages ({} UTF-8 bytes) reviewed. Confirm only this new named connection and its fixed --version probe. Future execution requires a separate Grant. Existing connections, Grants and active tasks are unchanged; removing this managed copy does not revoke content already present in other sessions. Native Skill loading/use remain unknown.\n\n最终确认：仅创建已审阅的新连接并允许固定版本探测；任务执行仍需另行授权。原连接及活跃快照不变，已发送给其他会话的内容无法撤回。未知结果须先核对原请求，不自动重试。", ApprovalKind::ManagedSkill.action(), id, revision, pages.len(), total);
    if !confirm_native(&message) {
        return graph_declined();
    }
    let result = finalize(
        json!({"method":"approvals.finalize","params":{"proposal_id":id},"expected_revision":revision,"idempotency_key":format!("proposal:{id}")}),
    )?;
    if result.get("error").is_some() {
        return Ok(result);
    }
    let receipt = serde_json::from_value::<ManagedSkillConfirmation>(result["result"].clone());
    let valid = receipt.as_ref().is_ok_and(|receipt| {
        let c = &receipt.connection;
        let p = &receipt.profile;
        exact_fields(&result["result"]["connection"], &connection_fields)
            && exact_fields(&result["result"]["profile"], &profile_fields)
            && receipt.request_key == request_key
            && receipt.preview_digest == preview.preview_digest
            && receipt.base_connection_id == base.id
            && receipt.base_connection_revision == base.revision
            && receipt.operation == intent.request.operation
            && graph_id(&json!(c.id))
            && c.id != base.id
            && graph_revision(&json!(c.revision))
            && c.name == intent.request.new_name
            && c.provider == base.provider
            && c.protocol_route == base.protocol_route
            && c.executable == base.executable
            && c.arguments == base.arguments
            && c.executable_sha256 == base.executable_sha256
            && c.host_id == base.host_id
            && graph_id(&json!(c.environment_id))
            && c.environment_id != base.environment_id
            && graph_id(&json!(c.identity_ref))
            && c.identity_ref != base.identity_ref
            && graph_id(&json!(c.approval_id))
            && c.approval_id != base.approval_id
            && c.capability_snapshot_id != base.capability_snapshot_id
            && c.identity_status == base.identity_status
            && c.config_status == base.config_status
            && c.runtime_plan
                .as_ref()
                .and_then(|plan| plan.plan_digest().ok())
                .as_deref()
                == snapshot["after_plan_digest"].as_str()
            && c.runtime_plan
                .as_ref()
                .and_then(|plan| serde_json::to_value(plan).ok())
                == serde_json::to_value(&after_plan).ok()
            && p.connection_id == c.id
            && p.connection_revision == c.revision
            && p.config_revision == c.config_revision
            && Some(p.runtime_plan_digest.as_str()) == snapshot["after_plan_digest"].as_str()
            && p.sandbox_mode == preview.base.sandbox_mode
            && p.approval_policy == preview.base.approval_policy
            && json!(p.managed_skill) == json!(preview.skill)
            && p.runtime_loaded.is_none()
            && p.runtime_used.is_none()
    });
    if valid {
        Ok(result)
    } else {
        Ok(
            json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Managed Skill returned an unbound connection receipt; reconcile the exact original request before retrying","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
        )
    }
}

pub fn confirm_and_finalize(
    response: Value,
    kind: ApprovalKind,
    confirm_native: impl FnOnce(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    // A proposal may already be persisted, but none of these failures has
    // called native confirmation or finalize. Scope this receipt to approval,
    // never to a transport failure after finalize may have committed.
    let refused = |message: &str| -> Result<Value, String> {
        Ok(
            json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":message,"retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        )
    };
    if let Some(error) = response.get("error") {
        let valid = error.is_object()
            && error.get("code").and_then(Value::as_str).is_some()
            && error.get("message").and_then(Value::as_str).is_some()
            && error.get("retryable").and_then(Value::as_bool).is_some()
            && error
                .get("side_effect_state")
                .and_then(Value::as_str)
                .is_some();
        if valid {
            return Ok(response);
        }
        // Even error:null beside a result is not authority to approve.
        return refused(
            "Server returned a malformed error before approval; no approval was finalized",
        );
    }
    if matches!(kind, ApprovalKind::Integration | ApprovalKind::ManagedSkill | ApprovalKind::ManagedMcp) {
        return refused("Integration requires the dedicated complete typed Native review; generic approval cannot grant it");
    }
    let Some(proposal) = response.get("result") else {
        return refused("Server returned no approval proposal; no approval was finalized");
    };
    if proposal.get("kind").and_then(Value::as_str) != Some(kind.kind()) {
        return refused(
            "Server proposal kind does not match this native action; no approval was finalized",
        );
    }
    let Some(id) = proposal
        .get("id")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty() && value.len() <= 128)
    else {
        return refused("Invalid server proposal ID; no approval was finalized");
    };
    let Some(revision) = proposal
        .get("revision")
        .and_then(Value::as_u64)
        .filter(|value| *value > 0)
    else {
        return refused("Invalid server proposal revision; no approval was finalized");
    };
    let Some(snapshot) = proposal.get("snapshot").filter(|value| value.is_object()) else {
        return refused("Server returned no approval snapshot; no approval was finalized");
    };
    // Show the exact complete snapshot or refuse. Never truncate review scope.
    let snapshot = match serde_json::to_string_pretty(snapshot) {
        Ok(snapshot) => snapshot,
        Err(_) => {
            return refused("Approval snapshot could not be serialized; no approval was finalized")
        }
    };
    let uses_data_table = snapshot.len() > 16_384 && matches!(kind, ApprovalKind::DataWorkspace);
    let uses_compact_goal = snapshot.len() > 16_384 && matches!(kind, ApprovalKind::GoalExecution);
    let snapshot = if snapshot.len() <= 16_384 {
        snapshot
    } else if matches!(kind, ApprovalKind::DataWorkspace) {
        let Some(display) = compact_data_workspace_snapshot(&proposal["snapshot"]) else {
            return refused(
                "Approval snapshot exceeds the lossless native review limit; nothing was approved",
            );
        };
        display
    } else if matches!(kind, ApprovalKind::GoalExecution) {
        // Compact JSON still contains every original value. No Goal fields,
        // permission metadata or plan nodes are summarized or omitted.
        let Ok(compact) = serde_json::to_string(&proposal["snapshot"]) else {
            return refused(
                "Complete Goal execution snapshot could not be serialized; nothing was approved",
            );
        };
        if compact.len() > 16_384 {
            return refused("Complete Goal execution snapshot exceeds the native review limit; nothing was approved");
        }
        compact
    } else {
        return refused("Approval snapshot exceeds the native review limit; nothing was approved");
    };
    let table_explanation = if uses_data_table {
        "Data file table: each JSON-escaped row follows the exact displayed column order. requirement.* values occur identically in contract.files and each observed file's requirement; they are displayed once, with every actual hash, destination, byte count and source_identity field. snapshot_without_file_lists contains ALL remaining original fields. No summary or omitted permission fields.\n\n"
    } else if uses_compact_goal {
        "The following is complete compact JSON, including all original Goal scope, plan and permission fields; only formatting whitespace is removed.\n\n"
    } else {
        ""
    };
    let message = format!("{}\n\nThis confirmation comes from the native application, outside the web renderer. Review the SERVER-resolved snapshot in full. Values below are JSON-escaped.\n\nNo verified OS filesystem/network sandbox or native account isolation is claimed. A selected program may access resources available to this user. Version evidence does not prove authentication or model compatibility.\n\n原生负责人确认：请完整核对以下后台解析的程序、参数或执行范围。程序可能访问当前账号可用资源；不保证系统沙箱、网络隔离或原生账号隔离。取消将阻止本次批准，输入变化后必须重新提议。\n\n{table_explanation}{snapshot}\n\nCancel denies this action. Approval is bound to this server proposal and its revision; changed inputs must be proposed again.", kind.action());
    if !confirm_native(&message) {
        return Ok(
            json!({"request_id":null,"error":{"code":"PERMISSION_DENIED","message":"Native owner confirmation was declined; no action was approved","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    finalize(
        json!({"method":"approvals.finalize","params":{"proposal_id":id},"expected_revision":revision,"idempotency_key":format!("proposal:{id}")}),
    )
}

fn graph_id(value: &Value) -> bool {
    value.as_str().is_some_and(|id| {
        !id.is_empty()
            && id.len() <= 256
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
    })
}
fn graph_revision(value: &Value) -> bool {
    value
        .as_u64()
        .is_some_and(|n| n > 0 && n <= 9_007_199_254_740_991)
}
fn graph_hash(value: &Value) -> bool {
    value.as_str().is_some_and(|hash| {
        hash.len() == 64
            && hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}
fn graph_ids(value: &Value, nonempty: bool) -> bool {
    value.as_array().is_some_and(|ids| {
        (!nonempty || !ids.is_empty())
            && ids.len() <= 64
            && ids.iter().all(graph_id)
            && ids
                .iter()
                .enumerate()
                .all(|(index, id)| !ids[..index].contains(id))
    })
}
fn graph_artifact_matches(reference: &Value, workspace: &Value) -> bool {
    [
        "candidate_id",
        "artifact_id",
        "contract_id",
        "producer_node_id",
        "producer_attempt_id",
    ]
    .iter()
    .all(|key| graph_id(&reference[*key]))
        && graph_hash(&reference["sha256"])
        && reference["bytes"]
            .as_u64()
            .is_some_and(|bytes| bytes <= 67_108_864)
        && reference["writer_epoch"].as_u64().is_some()
        && reference["root"] == *workspace
        && reference["relative_path"].as_str().is_some_and(|path| {
            !path.is_empty()
                && path.len() <= 4096
                && !path.starts_with('/')
                && !path.bytes().any(|c| c < 32 || c == 127 || c == b'\\')
                && path
                    .split('/')
                    .all(|part| !part.is_empty() && part != "." && part != "..")
        })
        && ["device", "inode", "bytes", "uid", "gid", "mode"]
            .iter()
            .all(|key| reference["file_pin"][*key].as_u64().is_some())
        && ["mtime", "mtime_nsec", "ctime", "ctime_nsec"]
            .iter()
            .all(|key| reference["file_pin"][*key].as_i64().is_some())
        && reference["file_pin"]["bytes"] == reference["bytes"]
}
fn graph_execution_snapshot_matches(snapshot: &Value, selection: &Value) -> bool {
    let scope = &snapshot["scope"];
    let grant = &snapshot["root_grant"];
    let plan = &snapshot["plan"];
    let rebinding = &snapshot["subject_rebinding"];
    let artifact_ids: Vec<Value> = scope["outputs"]
        .as_object()
        .map(|outputs| outputs.keys().map(|id| json!(id)).collect())
        .unwrap_or_default();
    exact_fields(
        selection,
        &[
            "scope_id",
            "expected_plan_revision",
            "expected_ledger_revision",
        ],
    ) && graph_id(&selection["scope_id"])
        && graph_revision(&selection["expected_plan_revision"])
        && graph_revision(&selection["expected_ledger_revision"])
        && snapshot["graph_contract_version"] == 1
        && snapshot["intent"] == *selection
        && scope["id"] == selection["scope_id"]
        && snapshot["execution"] == "goal_graph_v1_existing_workspace"
        && snapshot["new_workspace_authority"] == false
        && snapshot["allow_in_scope_plan_revisions"] == true
        && snapshot["enforcement"]
            == json!({"filesystem_sandbox":false,"network_sandbox":false,"output_quota":false})
        && [
            "task_id",
            "project_id",
            "root_grant_id",
            "workspace_id",
            "input_revision",
        ]
        .iter()
        .all(|key| graph_id(&scope[*key]))
        && scope["revoked"] == false
        && scope["planning_only"] == true
        && graph_revision(&scope["authority_revision"])
        && graph_revision(&scope["root_grant_revision"])
        && graph_hash(&scope["scope_digest"])
        && graph_hash(&scope["program_sha256"])
        && scope["goal"]["task_id"] == scope["task_id"]
        && scope["goal"]["root_task_id"] == scope["task_id"]
        && scope["goal"]["project_id"] == scope["project_id"]
        && scope["goal"]["input_revision"] == scope["input_revision"]
        && graph_revision(&scope["goal"]["spec_revision"])
        && scope["binding"]["workspace_id"] == scope["workspace_id"]
        && scope["binding"]["input_revision"] == scope["input_revision"]
        && grant["id"] == scope["root_grant_id"]
        && grant["root_grant_id"] == scope["root_grant_id"]
        && grant.get("parent_id").is_some_and(Value::is_null)
        && grant["project_id"] == scope["project_id"]
        && grant["revision"] == scope["root_grant_revision"]
        && grant["revoked"] == false
        && [
            ("workspace_ids", "workspace_id"),
            ("connection_ids", "connection_id"),
            ("host_ids", "host_id"),
        ]
        .iter()
        .all(|(ids, key)| {
            grant["scope"][*ids].as_array().is_some_and(|ids| {
                ids.contains(if *key == "workspace_id" {
                    &scope["workspace_id"]
                } else {
                    &scope["binding"][*key]
                })
            })
        })
        && snapshot["existing_connection"]["id"] == scope["binding"]["connection_id"]
        && graph_id(&scope["binding"]["connection_id"])
        && [
            "environment_id",
            "identity_ref",
            "host_id",
            "config_revision",
            "capability_snapshot_id",
        ]
        .iter()
        .all(|key| {
            graph_id(&scope["binding"][*key])
                && snapshot["existing_connection"][*key] == scope["binding"][*key]
        })
        && snapshot["existing_connection"]["executable_sha256"] == scope["program_sha256"]
        && plan["scope_id"] == selection["scope_id"]
        && plan["proposal"]["schema_version"] == 1
        && graph_id(&plan["proposal"]["plan_id"])
        && plan["proposal"]["revision"] == selection["expected_plan_revision"]
        && plan["proposal"]["scope_revision"] == scope["authority_revision"]
        && plan["proposal"]["goal"] == scope["goal"]
        && graph_hash(&plan["digest"])
        && plan["state"] == "validated_proposal"
        && plan["dispatched"] == false
        && plan["proposal"]["nodes"]
            .as_array()
            .is_some_and(|nodes| !nodes.is_empty() && nodes.len() <= 256)
        && snapshot["definition_reuse"]
            .as_array()
            .is_some_and(|definitions| {
                definitions.len() <= 64
                    && definitions.iter().enumerate().all(|(index, definition)| {
                        let action = match definition["source"]["kind"].as_str() {
                            Some("integrity") => "artifact_integrity_only",
                            Some("data") => "data_contract_only",
                            Some("command") => "approved_deterministic_command_only",
                            _ => return false,
                        };
                        graph_id(&definition["rule_id"])
                            && graph_id(&definition["source"]["policy_id"])
                            && graph_revision(&definition["source"]["revision"])
                            && graph_hash(&definition["definition_digest"])
                            && scope["rules"][definition["rule_id"].as_str().unwrap_or("")]
                                == definition["definition_digest"]
                            && definition["definition"].is_object()
                            && definition["allowed_actions"] == json!([action])
                            && definition["goal_acceptance"] == false
                            && graph_ids(&definition["artifact_ids"], true)
                            && definition["artifact_ids"]
                                .as_array()
                                .is_some_and(|ids| ids.iter().all(|id| artifact_ids.contains(id)))
                            && !definitions[..index]
                                .iter()
                                .any(|old| old["rule_id"] == definition["rule_id"])
                    })
            })
        && exact_fields(
            rebinding,
            &[
                "mode",
                "project_id",
                "workspace_id",
                "root_grant_id",
                "artifact_ids",
                "requires_current_scope_and_inputs",
                "requires_owned_stop_and_capture",
                "requires_current_definition_digest",
                "allows_legacy_candidate_backfill",
                "allows_old_policy_execution_reuse",
                "allows_new_workspace",
            ],
        )
        && rebinding["mode"] == "this_run_current_plan_owned_producer_only"
        && rebinding["project_id"] == scope["project_id"]
        && rebinding["workspace_id"] == scope["workspace_id"]
        && rebinding["root_grant_id"] == scope["root_grant_id"]
        && graph_ids(&rebinding["artifact_ids"], true)
        && rebinding["artifact_ids"].as_array().is_some_and(|ids| {
            ids.len() == artifact_ids.len() && artifact_ids.iter().all(|id| ids.contains(id))
        })
        && [
            "requires_current_scope_and_inputs",
            "requires_owned_stop_and_capture",
            "requires_current_definition_digest",
        ]
        .iter()
        .all(|key| rebinding[*key] == true)
        && [
            "allows_legacy_candidate_backfill",
            "allows_old_policy_execution_reuse",
            "allows_new_workspace",
        ]
        .iter()
        .all(|key| rebinding[*key] == false)
        && snapshot["budgets"]["root"] == scope["root_budget"]
        && snapshot["budgets"]["project"] == scope["project_budget"]
        && scope["root_budget"].is_object()
        && scope["project_budget"].is_object()
        && snapshot["budgets"]["usage"].is_object()
        && snapshot["io_limits"]
            == json!({"max_total_artifact_bytes":16_777_216,"max_artifact_refs":64,"worker_within_attempt_runtime_reservation":true,"cancel_requires_actual_join":true,"timeout_without_join_is_unknown":true})
        && snapshot["warning"]
            .as_str()
            .is_some_and(|warning| !warning.is_empty())
}
fn bind_graph_run_finish(
    response: Value,
    proposal: &Value,
    selection: &Value,
) -> Result<Value, String> {
    if let Some(error) = response.get("error") {
        if error.is_object()
            && error["code"].is_string()
            && error["message"].is_string()
            && error["retryable"].is_boolean()
            && error["side_effect_state"].is_string()
        {
            return Ok(response);
        }
    } else {
        let value = &response["result"];
        let run = &value["run"];
        let snapshot = &proposal["snapshot"];
        if value["graph_contract_version"] == 1
            && run["id"] == proposal["id"]
            && run["scope_id"] == selection["scope_id"]
            && run["project_id"] == snapshot["scope"]["project_id"]
            && run["task_id"] == snapshot["scope"]["task_id"]
            && run["root_grant_id"] == snapshot["scope"]["root_grant_id"]
            && run["plan_revision"] == selection["expected_plan_revision"]
            && run["plan_digest"] == snapshot["plan"]["digest"]
            && graph_revision(&run["revision"])
            && value["ledger_revision"].as_u64().is_some_and(|n| {
                n <= 9_007_199_254_740_991
                    && Some(n) >= selection["expected_ledger_revision"].as_u64()
            })
            && value["task_accepted"] == false
            && run["task_accepted"] == false
        {
            return Ok(response);
        }
    }
    Ok(
        json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Graph finalization returned an unbound receipt; reconcile the exact original request","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
    )
}
pub fn confirm_goal_graph_and_finalize(
    response: Value,
    selection: &Value,
    confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    if !graph_execution_snapshot_matches(&response["result"]["snapshot"], selection) {
        return graph_refused("Graph proposal does not match the exact existing scope/plan/ledger, definition reuse, subject rebinding and shared budget boundaries");
    }
    let proposal = response["result"].clone();
    confirm_paged_graph_and_finalize(
        response,
        GraphApprovalKind::Execution,
        GraphDecision::Approve,
        confirm_native,
        |frame| bind_graph_run_finish(finalize(frame)?, &proposal, selection),
    )
}

fn graph_candidate_receipts_match(snapshot: &Value, binding: &Value, ledger: &Value) -> bool {
    let Some(receipts) = snapshot["candidate_receipts"].as_array() else {
        return false;
    };
    let Some(sequence) = ledger.as_u64() else {
        return false;
    };
    if receipts.is_empty() || receipts.len() > 64 {
        return false;
    }
    let valid = receipts.iter().enumerate().all(|(index, c)| {
        graph_id(&c["id"])
            && c["graph_contract_version"] == 1
            && c["run_id"] == binding["run_id"]
            && c["scope_id"] == binding["scope_id"]
            && c["task_id"] == binding["task_id"]
            && c["spec_revision"] == binding["spec_revision"]
            && c["input_revision"] == binding["input_revision"]
            && c["workspace_id"] == binding["workspace_id"]
            && c["capability_digest"] == binding["capability_digest"]
            && graph_revision(&c["plan_revision"])
            && c["plan_revision"].as_u64() <= binding["plan_revision"].as_u64()
            && graph_hash(&c["plan_digest"])
            && (c["plan_revision"] != binding["plan_revision"]
                || c["plan_digest"] == binding["plan_digest"])
            && ["node_id", "attempt_id", "session_id", "capture_job_id"]
                .iter()
                .all(|key| graph_id(&c[*key]))
            && c["stop_receipt_sequence"].as_u64().is_some_and(|stop| {
                stop > 0
                    && stop < sequence
                    && c["capture_receipt_sequence"]
                        .as_u64()
                        .is_some_and(|capture| capture > stop && capture <= sequence)
            })
            && c["source"] == "baton_goal_evidence"
            && c["integrity"] == "verified"
            && c["task_acceptance"] == "not_established"
            && c["created_at"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
            && c["artifacts"].as_array().is_some_and(|artifacts| {
                artifacts.len() <= 64
                    && artifacts.iter().all(|r| {
                        graph_artifact_matches(r, &binding["workspace"])
                            && r["candidate_id"] == c["id"]
                            && r["producer_node_id"] == c["node_id"]
                            && r["producer_attempt_id"] == c["attempt_id"]
                    })
            })
            && c["consumed_inputs"].as_array().is_some_and(|inputs| {
                inputs.len() <= 64
                    && inputs.iter().all(|input| {
                        graph_id(&input["artifact_id"])
                            && graph_id(&input["contract_id"])
                            && graph_hash(&input["sha256"])
                            && (input["candidate"].is_null()
                                || graph_artifact_matches(
                                    &input["candidate"],
                                    &binding["workspace"],
                                ) && input["candidate"]["sha256"] == input["sha256"]
                                    && input["candidate"]["artifact_id"] == input["artifact_id"]
                                    && input["candidate"]["contract_id"] == input["contract_id"])
                    })
            })
            && !receipts[..index].iter().any(|old| old["id"] == c["id"])
    });
    valid
        && snapshot["candidate_refs"].as_array().is_some_and(|refs| {
            refs.iter().all(|reference| {
                receipts.iter().any(|c| {
                    c["id"] == reference["candidate_id"]
                        && c["artifacts"]
                            .as_array()
                            .is_some_and(|artifacts| artifacts.contains(reference))
                })
            })
        })
}
fn graph_node_snapshot_matches(
    snapshot: &Value,
    selection: &Value,
    expected_revision: u64,
) -> bool {
    let binding = &snapshot["run_binding"];
    let node = &snapshot["node"];
    let criterion = &snapshot["criterion"];
    let refs = snapshot["candidate_refs"].as_array();
    let checks = snapshot["validation_refs"].as_array();
    let inputs = snapshot["input_bindings"].as_array();
    exact_fields(
        selection,
        &[
            "run_id",
            "node_id",
            "expected_plan_revision",
            "expected_ledger_revision",
        ],
    ) && graph_id(&selection["run_id"])
        && graph_id(&selection["node_id"])
        && graph_revision(&selection["expected_plan_revision"])
        && graph_revision(&selection["expected_ledger_revision"])
        && snapshot["graph_contract_version"] == 1
        && snapshot["intent"] == *selection
        && expected_revision > 0
        && expected_revision <= 9_007_199_254_740_991
        && snapshot["expected_run_revision"].as_u64() == Some(expected_revision)
        && snapshot["expected_ledger_revision"] == selection["expected_ledger_revision"]
        && binding["run_id"] == selection["run_id"]
        && binding["plan_revision"] == selection["expected_plan_revision"]
        && [
            "scope_id",
            "task_id",
            "project_id",
            "root_grant_id",
            "input_revision",
            "workspace_id",
        ]
        .iter()
        .all(|key| graph_id(&binding[*key]))
        && ["plan_digest", "scope_digest", "capability_digest"]
            .iter()
            .all(|key| graph_hash(&binding[*key]))
        && graph_revision(&binding["spec_revision"])
        && snapshot["capability_digest"] == binding["capability_digest"]
        && graph_factory_origin_matches(binding, criterion)
        && graph_candidate_receipts_match(snapshot, binding, &selection["expected_ledger_revision"])
        && binding["workspace"]["canonical_root"]
            .as_str()
            .is_some_and(|root| root.starts_with('/') && root.len() <= 4096)
        && binding["workspace"]["device"].as_u64().is_some()
        && binding["workspace"]["inode"].as_u64().is_some()
        && binding["workspace"]["kind"]["kind"]
            .as_str()
            .is_some_and(|kind| ["directory", "git"].contains(&kind))
        && node["id"] == selection["node_id"]
        && node["kind"] == "owner_approval"
        && node["workspace_id"] == binding["workspace_id"]
        && node["executor"]["kind"] == "owner"
        && node["executor"]["rule_id"] == criterion["rule_id"]
        && graph_id(&criterion["rule_id"])
        && criterion["criterion_text"].as_str().is_some_and(|text| {
            !text.trim().is_empty()
                && text.len()
                    <= if binding.get("factory_origin").is_some() {
                        16_384
                    } else {
                        2048
                    }
        })
        && graph_hash(&criterion["criterion_digest"])
        && graph_ids(&criterion["artifact_ids"], true)
        && refs.is_some_and(|refs| {
            !refs.is_empty()
                && refs.len() <= 64
                && refs
                    .iter()
                    .all(|r| graph_artifact_matches(r, &binding["workspace"]))
                && criterion["artifact_ids"].as_array().is_some_and(|ids| {
                    ids.iter()
                        .all(|id| refs.iter().any(|reference| reference["artifact_id"] == *id))
                })
        })
        && checks.is_some_and(|checks| {
            checks.len() <= 64
                && checks.iter().all(|check| {
                    check["graph_contract_version"] == 1
                        && check["run_id"] == selection["run_id"]
                        && graph_id(&check["id"])
                        && graph_id(&check["node_id"])
                        && graph_id(&check["attempt_id"])
                        && graph_id(&check["rule_id"])
                        && graph_revision(&check["plan_revision"])
                        && graph_hash(&check["plan_digest"])
                        && graph_hash(&check["definition_digest"])
                        && graph_hash(&check["result_digest"])
                        && check["observation"].is_object()
                        && check["observation"]["goal_io"].is_object()
                        && check["observation"]["goal_io"]["state"]
                            .as_str()
                            .is_some_and(|state| !state.is_empty() && state.len() <= 128)
                        && check["candidate_refs"].as_array().is_some_and(|items| {
                            items.len() <= 64
                                && items
                                    .iter()
                                    .all(|item| graph_artifact_matches(item, &binding["workspace"]))
                        })
                        && check["source"] == "baton_goal_validator"
                        && match check["scope"].as_str() {
                            Some("artifact_integrity_only") => {
                                check["correctness"] == "not_established"
                            }
                            Some("data_contract_only") => {
                                check["correctness"] == "approved_schema_ranges_metadata_only"
                            }
                            Some("approved_deterministic_command_only") => {
                                check["correctness"] == "approved_fixed_command_observations_only"
                            }
                            _ => false,
                        }
                        && check["task_acceptance"] == "not_established"
                        && ["passed", "failed", "cancelled"]
                            .iter()
                            .any(|state| check["state"] == *state)
                        && ["worker_joined", "not_started"]
                            .iter()
                            .any(|state| check["io_completion"] == *state)
                        && [
                            "artifact_integrity_only",
                            "data_contract_only",
                            "approved_deterministic_command_only",
                        ]
                        .iter()
                        .any(|scope| check["scope"] == *scope)
                        && (check["state"] == "passed")
                            == check["passed"].as_bool().unwrap_or(false)
                        && check["passed"].is_boolean()
                        && check["stop_confirmed"].is_boolean()
                        && (check["passed"] != true
                            || check["stop_confirmed"] == true
                                && check["io_completion"] == "worker_joined")
                        && check["input_bindings"].is_array()
                })
        })
        && inputs.is_some_and(|inputs| {
            inputs.len() <= 64
                && inputs.iter().all(|input| {
                    graph_id(&input["artifact_id"])
                        && graph_id(&input["contract_id"])
                        && graph_hash(&input["sha256"])
                        && (input["candidate"].is_null()
                            || graph_artifact_matches(&input["candidate"], &binding["workspace"])
                                && input["candidate"]["sha256"] == input["sha256"]
                                && input["candidate"]["artifact_id"] == input["artifact_id"]
                                && input["candidate"]["contract_id"] == input["contract_id"])
                })
        })
}
fn bind_graph_owner_finish(
    response: Value,
    proposal_id: &Value,
    selection: &Value,
    run_revision: u64,
    decision: &str,
) -> Result<Value, String> {
    if let Some(error) = response.get("error") {
        if error.is_object()
            && error["code"].is_string()
            && error["message"].is_string()
            && error["retryable"].is_boolean()
            && error["side_effect_state"].is_string()
        {
            return Ok(response);
        }
    } else {
        let result = &response["result"];
        if result["graph_contract_version"] == 1
            && result["approval_id"] == *proposal_id
            && result["run_id"] == selection["run_id"]
            && result["node_id"] == selection["node_id"]
            && result["plan_revision"] == selection["expected_plan_revision"]
            && result["decision"] == decision
            && graph_id(&result["owner_decision_id"])
            && result["run_revision"].as_u64().is_some_and(|revision| {
                revision > run_revision && revision <= 9_007_199_254_740_991
            })
            && result["task_accepted"].is_boolean()
            && (decision != "rejected" || result["task_accepted"] == false)
        {
            return Ok(response);
        }
    }
    Ok(
        json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Owner finalization returned an unbound receipt; reconcile this exact original request before any further action","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
    )
}
/// Fixed Owner acceptance only; the renderer cannot select the private decision.
pub fn confirm_goal_node_and_finalize(
    response: Value,
    selection: &Value,
    expected_revision: u64,
    confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    if !graph_node_snapshot_matches(
        &response["result"]["snapshot"],
        selection,
        expected_revision,
    ) {
        return graph_refused("Owner node proposal does not match the exact current run, node, CAS, criterion and complete artifact/validation bindings");
    }
    let proposal_id = response["result"]["id"].clone();
    confirm_paged_graph_and_finalize(
        response,
        GraphApprovalKind::NodeAcceptance,
        GraphDecision::Approve,
        confirm_native,
        |frame| {
            bind_graph_owner_finish(
                finalize(frame)?,
                &proposal_id,
                selection,
                expected_revision,
                "accepted",
            )
        },
    )
}
/// Fixed explicit Owner rejection; review Cancel never reaches this route.
pub fn confirm_goal_node_rejection_and_decline(
    response: Value,
    selection: &Value,
    expected_revision: u64,
    confirm_native: impl FnMut(&str) -> bool,
    decline: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    if !graph_node_snapshot_matches(
        &response["result"]["snapshot"],
        selection,
        expected_revision,
    ) {
        return graph_refused("Owner rejection proposal does not match the exact current run, node, CAS, criterion and complete artifact/validation bindings");
    }
    let proposal_id = response["result"]["id"].clone();
    confirm_paged_graph_and_finalize(
        response,
        GraphApprovalKind::NodeAcceptance,
        GraphDecision::Reject,
        confirm_native,
        |frame| {
            bind_graph_owner_finish(
                decline(frame)?,
                &proposal_id,
                selection,
                expected_revision,
                "rejected",
            )
        },
    )
}

#[derive(Clone, Copy)]
enum GraphApprovalKind {
    Execution,
    NodeAcceptance,
}
impl GraphApprovalKind {
    fn kind(self) -> &'static str {
        match self {
            Self::Execution => "goal_graph_execution",
            Self::NodeAcceptance => "goal_node_acceptance",
        }
    }
    fn action(self) -> &'static str {
        match self {
            Self::Execution => "Review bounded execution of this exact Goal graph within the existing scope. Only same-scope safe plan revisions may advance. Authorizes the displayed pinned validator definitions to be reused for exact declared candidate subjects in the same workspace; review every definition_reuse and subject_rebinding field. Existing permissions and cumulative budgets never reset or expand. Candidate, integrity/schema checks and exit zero are not semantic Task acceptance. No OS filesystem/network sandbox, output quota, integration or release is granted. / 核对同范围内图执行、固定检查定义复用、同工作区产物对象绑定及累计共享限额；不扩大权限，不授予系统隔离、集成或发布。",
            Self::NodeAcceptance => "Review acceptance of this exact Owner node and its exact candidate artifacts, original attempt, plan/input revisions, validation references and criterion. Acceptance applies only to the complete snapshot below. A stopped process or successful structural check is not proof of semantic correctness. / 核对固定负责人节点、产物哈希/字节、尝试、输入/计划、验证引用与验收条件；不能用进程停止或结构检查代替语义判断。",
        }
    }
}
fn graph_refused(message: &str) -> Result<Value, String> {
    Ok(
        json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":message,"retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
    )
}
fn graph_declined() -> Result<Value, String> {
    Ok(
        json!({"request_id":null,"error":{"code":"PERMISSION_DENIED","message":"Native review was cancelled; no approval or Owner rejection receipt was created","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
    )
}
fn graph_server_error(response: &Value) -> Option<Result<Value, String>> {
    response.get("error").map(|error| {
        if error.is_object()
            && error["code"].is_string()
            && error["message"].is_string()
            && error["retryable"].is_boolean()
            && error["side_effect_state"].is_string()
        {
            Ok(response.clone())
        } else {
            graph_refused("Malformed server error before graph review; no approval was finalized")
        }
    })
}
#[derive(Clone, Copy)]
enum GraphDecision {
    Approve,
    Reject,
}
fn confirm_paged_graph_and_finalize(
    response: Value,
    kind: GraphApprovalKind,
    decision: GraphDecision,
    mut confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    if matches!(decision, GraphDecision::Reject)
        && !matches!(kind, GraphApprovalKind::NodeAcceptance)
    {
        return graph_refused("Only an exact Owner node can use the fixed rejection action");
    }
    let decision_name = match decision {
        GraphDecision::Approve => "APPROVE",
        GraphDecision::Reject => "REJECT",
    };
    let proposal = &response["result"];
    if serde_json::to_vec(&response)
        .map_or(true, |encoded| encoded.len() > GRAPH_REVIEW_SNAPSHOT_BYTES)
    {
        return graph_refused("Complete graph proposal exceeds the native envelope byte limit");
    }
    let Some(id) = proposal["id"].as_str().filter(|id| {
        !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._:-".contains(&c))
    }) else {
        return graph_refused("Invalid graph proposal reference; no review was opened");
    };
    let Some(revision) = proposal["revision"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= 9_007_199_254_740_991)
    else {
        return graph_refused("Invalid graph proposal revision; no review was opened");
    };
    if proposal["kind"] != kind.kind() {
        return graph_refused("Wrong graph approval kind; no review was opened");
    }
    let pages = match graph_review_pages(&proposal["snapshot"]) {
        Ok(pages) => pages,
        Err(error) => return graph_refused(&error),
    };
    let total = pages.iter().map(String::len).sum::<usize>();
    let mut offset = 0;
    for (index, page) in pages.iter().enumerate() {
        let end = offset + page.len();
        let message=format!("{}\n\nNative application review — {} / proposal {} / revision {}. Page {}/{}; exact JSON UTF-8 bytes {}..{} of {}. This is a CONTINUATION of complete compact JSON; no field is omitted. Read every page before final approval. OK reviews this page only and does not authorize execution or acceptance. Cancel stops review without an Owner decision receipt.\n\n完整原生审查分页：OK仅确认读完本页，全部页后仍需最终批准。取消不生成验收或拒绝凭据。\n\n{}",format_args!("{}\nRequested final decision: {}. / 最终请求决定：{}。",kind.action(),decision_name,decision_name),kind.kind(),id,revision,index+1,pages.len(),offset,end,total,page);
        if message.len() > 16_384 {
            return graph_refused("Native graph review page exceeds the display limit");
        }
        if !confirm_native(&message) {
            return graph_declined();
        }
        offset = end;
    }
    let final_message=format!("{}\n\nFINAL native decision {} — {} / proposal {} / revision {}. All {} complete JSON pages ({} UTF-8 bytes) were reviewed. OK records the stated decision only for this exact server proposal and revision; changed inputs, scope, artifacts, validation or plan must be proposed again. Cancel does not create an Owner rejection. Unknown effects require reconciliation, never automatic replay.\n\n最终原生决定：仅对已完整审阅的固定提议与版本记录显示的批准或拒绝，输入变化须重新提议。取消不产生负责人拒绝凭据。",kind.action(),decision_name,kind.kind(),id,revision,pages.len(),total);
    if !confirm_native(&final_message) {
        return graph_declined();
    }
    let (method, key) = match decision {
        GraphDecision::Approve => ("approvals.finalize", format!("proposal:{id}")),
        GraphDecision::Reject => ("approvals.decline", format!("proposal-decline:{id}")),
    };
    finalize(
        json!({"method":method,"params":{"proposal_id":id},"expected_revision":revision,"idempotency_key":key}),
    )
}

// Graph reviews have a separate bounded host-only review path. Existing kinds
// keep the original single-dialog 16KiB limit above.
const GRAPH_REVIEW_SNAPSHOT_BYTES: usize = 1_048_576;
const GRAPH_REVIEW_PAGE_BYTES: usize = 12_288;

fn graph_review_pages(snapshot: &Value) -> Result<Vec<String>, String> {
    if !snapshot.is_object() {
        return Err("Graph approval requires a complete object snapshot".into());
    }
    let complete = serde_json::to_string(snapshot).map_err(|error| error.to_string())?;
    if complete.len() > GRAPH_REVIEW_SNAPSHOT_BYTES {
        return Err("Graph approval exceeds the complete native review byte limit".into());
    }
    let mut pages = Vec::new();
    let mut start = 0;
    while start < complete.len() {
        let mut end = (start + GRAPH_REVIEW_PAGE_BYTES).min(complete.len());
        while !complete.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            return Err("Graph review could not preserve a UTF-8 boundary".into());
        }
        pages.push(complete[start..end].to_owned());
        start = end;
    }
    // A review is a lossless encoding of the entire server snapshot, not a
    // digest, field allowlist or renderer-provided projection.
    if pages.concat() != complete {
        return Err("Graph review could not preserve the complete snapshot".into());
    }
    Ok(pages)
}

// Factory authority is independent of Goal. This fixed route shares only the
// lossless bounded page splitter; it never upgrades an older approval kind.
fn factory_ids(value: &Value, nonempty: bool) -> bool {
    value.as_array().is_some_and(|ids| {
        (!nonempty || !ids.is_empty())
            && ids.len() <= 256
            && ids.iter().all(graph_id)
            && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id))
    })
}
fn factory_safe(value: &Value, min: u64, max: u64) -> bool {
    value
        .as_u64()
        .is_some_and(|n| n >= min && n <= max && n <= 9_007_199_254_740_991)
}
fn factory_budget(value: &Value) -> bool {
    exact_fields(
        value,
        &[
            "attempts",
            "parallel",
            "runtime_ms",
            "output_bytes",
            "children",
            "reworks",
            "tokens",
            "cost_microunits",
        ],
    ) && factory_safe(&value["attempts"], 1, 100000)
        && factory_safe(
            &value["parallel"],
            1,
            value["attempts"].as_u64().unwrap_or(0),
        )
        && factory_safe(&value["runtime_ms"], 1, 604800000)
        && factory_safe(&value["output_bytes"], 1, 9_007_199_254_740_991)
        && factory_safe(&value["children"], 0, 1000)
        && factory_safe(&value["reworks"], 0, 1000)
        && factory_safe(
            &value["reworks"],
            0,
            value["attempts"].as_u64().unwrap_or(0).saturating_sub(1),
        )
        && ["tokens", "cost_microunits"].iter().all(|key| {
            value[*key].is_null() || factory_safe(&value[*key], 0, 9_007_199_254_740_991)
        })
}
fn factory_artifacts(value: &Value) -> bool {
    value.as_array().is_some_and(|items| {
        items.len() <= 64
            && items.iter().enumerate().all(|(i, a)| {
                exact_fields(
                    a,
                    &[
                        "artifact_id",
                        "relative_path",
                        "max_bytes",
                        "expected_sha256",
                    ],
                ) && graph_id(&a["artifact_id"])
                    && a["relative_path"].as_str().is_some_and(|p| {
                        !p.is_empty()
                            && p.len() <= 4096
                            && !p.starts_with('/')
                            && !p.contains('\\')
                            && !(p.len() > 1
                                && p.as_bytes()[0].is_ascii_alphabetic()
                                && p.as_bytes()[1] == b':')
                            && !p.bytes().any(|c| c < 32 || c == 127)
                            && p.split('/')
                                .all(|part| !part.is_empty() && part != "." && part != "..")
                    })
                    && factory_safe(&a["max_bytes"], 1, 9_007_199_254_740_991)
                    && (a["expected_sha256"].is_null() || graph_hash(&a["expected_sha256"]))
                    && !items[..i].iter().any(|old| {
                        old["artifact_id"] == a["artifact_id"]
                            || old["relative_path"] == a["relative_path"]
                    })
            })
    })
}
// Optional planning fields are present only for a new explicit planning grant.
// None is omitted by the Core DTO, preserving old false-capability snapshots.
fn factory_policy_fields(value: &Value, fields: &[&str], optional: &[(&str, bool)]) -> bool {
    value.as_object().is_some_and(|object| {
        object.len() == fields.len() + optional.iter().filter(|(_, enabled)| *enabled).count()
            && fields.iter().all(|name| object.contains_key(*name))
            && optional
                .iter()
                .all(|(name, enabled)| object.contains_key(*name) == *enabled)
    })
}

fn factory_planning_reference(value: &Value) -> bool {
    exact_fields(value, &["kind", "policy_id", "revision"])
        && matches!(
            value["kind"].as_str(),
            Some("integrity" | "data" | "command")
        )
        && graph_id(&value["policy_id"])
        && graph_revision(&value["revision"])
}
fn factory_planning_policy(policy: &Value, selection: &Value) -> bool {
    if !exact_fields(
        policy,
        &[
            "max_nodes",
            "max_revisions",
            "max_plan_bytes",
            "outputs",
            "writable_prefixes",
            "owner_acceptance_criteria",
        ],
    ) || !factory_safe(&policy["max_nodes"], 1, 256)
        || !factory_safe(&policy["max_revisions"], 1, 256)
        || !factory_safe(&policy["max_plan_bytes"], 1, 262_144)
        || !policy["owner_acceptance_criteria"]
            .as_str()
            .is_some_and(|v| !v.trim().is_empty() && v.len() <= 16_384)
    {
        return false;
    }
    let (Some(outputs), Some(selected), Some(prefixes)) = (
        policy["outputs"].as_array(),
        selection["outputs"].as_array(),
        policy["writable_prefixes"].as_array(),
    ) else {
        return false;
    };
    outputs.len() == selected.len()
        && !outputs.is_empty()
        && outputs.len() <= 16
        && outputs.iter().enumerate().all(|(i, output)| {
            exact_fields(output, &["artifact", "validators"])
                && selected.contains(&output["artifact"])
                && !outputs[..i]
                    .iter()
                    .any(|old| old["artifact"] == output["artifact"])
                && output["validators"].as_array().is_some_and(|refs| {
                    refs.len() <= 16
                        && refs.iter().enumerate().all(|(j, reference)| {
                            factory_planning_reference(reference) && !refs[..j].contains(reference)
                        })
                })
        })
        && prefixes.len() <= 16
        && prefixes.iter().enumerate().all(|(i, prefix)| {
            prefix.is_string()
                && !prefixes[..i].contains(prefix)
                && selected.iter().any(|a| a["relative_path"] == *prefix)
        })
}
fn factory_planning_binding(binding: &Value, selection: &Value, bindings: &Value) -> bool {
    if !exact_fields(
        binding,
        &[
            "schema_version",
            "authority_kind",
            "policy",
            "owner_rule_id",
            "input_rule_id",
            "validator_definitions",
            "definition_digest",
            "goal_execution_authorized",
            "new_workspace_authorized",
        ],
    ) || !factory_safe(&binding["schema_version"], 1, 1)
        || binding["authority_kind"] != "factory_child_planning_only"
        || binding["policy"] != selection["child_planning_policy"]
        || binding["owner_rule_id"] != "factory-child-owner-review"
        || binding["input_rule_id"] != "factory-child-input-sha256"
        || !graph_hash(&binding["definition_digest"])
        || binding["goal_execution_authorized"] != false
        || binding["new_workspace_authorized"] != false
    {
        return false;
    }
    let Some(definitions) = binding["validator_definitions"].as_object() else {
        return false;
    };
    let Some(outputs) = selection["child_planning_policy"]["outputs"].as_array() else {
        return false;
    };
    let refs = outputs
        .iter()
        .filter_map(|o| o["validators"].as_array())
        .flatten()
        .collect::<Vec<_>>();
    // Digests are Core-resolved evidence, displayed without normalization. Core
    // validates/recomputes them and the complete original Native policy origin;
    // Native independently checks shape, references and exact final receipt.
    definitions.len() <= 256
        && definitions.iter().all(|(key, row)| {
            let reference = &row["reference"];
            let definition = &row["definition"];
            exact_fields(
                row,
                &[
                    "reference",
                    "rule_id",
                    "digest",
                    "definition",
                    "source_runs_started",
                    "source_run_states",
                ],
            ) && factory_planning_reference(reference)
                && refs.contains(&reference)
                && key
                    == &format!(
                        "{}:{}",
                        reference["kind"].as_str().unwrap_or(""),
                        reference["policy_id"].as_str().unwrap_or("")
                    )
                && row["rule_id"] == *key
                && graph_hash(&row["digest"])
                && definition.is_object()
                && definition["id"] == reference["policy_id"]
                && graph_revision(&definition["revision"])
                && definition["revision"] == reference["revision"]
                && definition["project_id"] == bindings["root_task"]["project_id"]
                && selection["workspace_ids"]
                    .as_array()
                    .is_some_and(|ids| ids.contains(&definition["workspace_id"]))
                && graph_id(&definition["approval_id"])
                && definition["revoked"] == false
                && definition["scope"]
                    == match reference["kind"].as_str() {
                        Some("integrity") => "artifact_integrity_only",
                        Some("data") => "data_contract_only",
                        _ => "approved_deterministic_command_only",
                    }
                && factory_safe(&row["source_runs_started"], 0, 0)
                && row["source_run_states"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
        })
        && refs.iter().all(|reference| {
            let key = format!(
                "{}:{}",
                reference["kind"].as_str().unwrap_or(""),
                reference["policy_id"].as_str().unwrap_or("")
            );
            definitions
                .get(&key)
                .is_some_and(|row| row["reference"] == **reference)
        })
}

fn factory_budget_narrower(value: &Value, ceiling: &Value) -> bool {
    factory_budget(value)
        && factory_budget(ceiling)
        && [
            "attempts",
            "parallel",
            "runtime_ms",
            "output_bytes",
            "children",
            "reworks",
        ]
        .iter()
        .all(|key| value[*key].as_u64() <= ceiling[*key].as_u64())
        && ["tokens", "cost_microunits"]
            .iter()
            .all(|key| value[*key].is_null() && ceiling[*key].is_null())
}
fn factory_execution_policy(policy: &Value) -> bool {
    exact_fields(
        policy,
        &[
            "max_nodes",
            "max_runs_per_task",
            "max_total_runs",
            "root_budget",
            "project_budget",
            "require_owner_acceptance",
        ],
    ) && factory_safe(&policy["max_nodes"], 1, 256)
        && factory_safe(&policy["max_runs_per_task"], 1, 1)
        && factory_safe(&policy["max_total_runs"], 1, 1000)
        && policy["require_owner_acceptance"] == true
        && factory_budget_narrower(&policy["root_budget"], &policy["project_budget"])
}
fn factory_execution_binding_shape(binding: &Value) -> bool {
    exact_fields(
        binding,
        &[
            "schema_version",
            "authority_kind",
            "policy",
            "planning_policy_digest",
            "root_grant_id",
            "root_grant_revision",
            "original_max_children",
            "original_max_depth",
            "graph_contract_version",
            "definition_digest",
            "new_workspace_authorized",
        ],
    ) && factory_safe(&binding["schema_version"], 1, 1)
        && binding["authority_kind"] == "factory_child_goal_execution_v1"
        && factory_execution_policy(&binding["policy"])
        && graph_hash(&binding["planning_policy_digest"])
        && graph_hash(&binding["definition_digest"])
        && graph_id(&binding["root_grant_id"])
        && graph_revision(&binding["root_grant_revision"])
        && factory_safe(&binding["original_max_children"], 0, u32::MAX as u64 - 1)
        && factory_safe(&binding["original_max_depth"], 0, u32::MAX as u64)
        && factory_safe(&binding["graph_contract_version"], 1, 1)
        && binding["new_workspace_authorized"] == false
        && binding["policy"]["max_nodes"]
            .as_u64()
            .is_some_and(|nodes| {
                nodes
                    <= binding["original_max_children"]
                        .as_u64()
                        .unwrap_or(0)
                        .saturating_add(1)
            })
        && binding["policy"]["root_budget"]["children"].as_u64()
            <= binding["original_max_children"].as_u64()
}
fn factory_execution_binding(binding: &Value, selection: &Value, bindings: &Value) -> bool {
    let grant = &bindings["approved_grant"];
    factory_execution_binding_shape(binding)
        && binding["policy"] == selection["child_goal_execution_policy"]
        && binding["planning_policy_digest"] == bindings["child_planning"]["definition_digest"]
        && binding["root_grant_id"] == grant["id"]
        && binding["root_grant_revision"] == grant["revision"]
        && binding["original_max_children"] == grant["scope"]["max_children"]
        && binding["original_max_depth"] == grant["scope"]["max_depth"]
        && [
            ("attempts", "max_attempts"),
            ("parallel", "max_concurrency"),
            ("runtime_ms", "max_duration_ms"),
        ]
        .iter()
        .all(|(p, g)| {
            binding["policy"]["root_budget"][*p]
                .as_u64()
                .is_some_and(|n| grant["scope"][*g].as_u64().is_some_and(|limit| n <= limit))
        })
}
fn factory_saved_ref(reference: &Value) -> bool {
    exact_fields(
        reference,
        &[
            "id",
            "scope_id",
            "run_id",
            "task_id",
            "revision",
            "plan_digest",
            "raw_sha256",
            "receipt_sequence",
        ],
    ) && ["id", "scope_id", "run_id", "task_id"]
        .iter()
        .all(|k| graph_id(&reference[*k]))
        && factory_safe(&reference["revision"], 1, 256)
        && graph_revision(&reference["receipt_sequence"])
        && graph_hash(&reference["plan_digest"])
        && graph_hash(&reference["raw_sha256"])
}
/// This is a server-derived provenance display, never a minted capability.
/// Core's private typed issuer authenticates origin before returning/proposing.
fn factory_origin_matches(
    origin: &Value,
    task: &Value,
    root_grant: &Value,
    revision: &Value,
    plan_digest: &Value,
) -> bool {
    if serde_json::from_value::<agentbaton_core::factory::FactoryChildGoalOriginView>(
        origin.clone(),
    )
    .is_err()
        || !exact_fields(
            origin,
            &[
                "factory_scope_id",
                "factory_scope_digest",
                "factory_run_id",
                "factory_root_task_id",
                "parent_task_id",
                "ancestors",
                "original_native_approval_id",
                "root_grant_id",
                "root_grant_revision",
                "initial_plan",
                "execution_binding",
            ],
        )
    {
        return false;
    }
    let initial = &origin["initial_plan"];
    let execution = &origin["execution_binding"];
    [
        "factory_scope_id",
        "factory_run_id",
        "factory_root_task_id",
        "root_grant_id",
        "original_native_approval_id",
    ]
    .iter()
    .all(|k| graph_id(&origin[*k]))
        && graph_hash(&origin["factory_scope_digest"])
        && origin["original_native_approval_id"] == origin["factory_scope_id"]
        && origin["root_grant_id"] == *root_grant
        && graph_revision(&origin["root_grant_revision"])
        && execution["root_grant_id"] == *root_grant
        && execution["root_grant_revision"] == origin["root_grant_revision"]
        && factory_execution_binding_shape(execution)
        && factory_saved_ref(initial)
        && initial["scope_id"] == origin["factory_scope_id"]
        && initial["run_id"] == origin["factory_run_id"]
        && initial["task_id"] == *task
        && graph_revision(revision)
        && revision.as_u64() >= initial["revision"].as_u64()
        && (*revision != initial["revision"] || *plan_digest == initial["plan_digest"])
        && factory_ids(&origin["ancestors"], true)
        && origin["ancestors"].as_array().is_some_and(|a| {
            a.len() <= 33
                && a.first() == Some(task)
                && a.last() == Some(&origin["factory_root_task_id"])
                && match a.get(1) {
                    Some(parent) => *parent == origin["parent_task_id"],
                    None => origin["parent_task_id"].is_null(),
                }
        })
}
fn graph_factory_origin_matches(binding: &Value, criterion: &Value) -> bool {
    match binding.get("factory_origin") {
        None => criterion["rule_id"] != "factory-child-owner-review",
        Some(origin) => {
            criterion["rule_id"] == "factory-child-owner-review"
                && factory_origin_matches(
                    origin,
                    &binding["task_id"],
                    &binding["root_grant_id"],
                    &binding["plan_revision"],
                    &binding["plan_digest"],
                )
                && binding["scope_digest"] == origin["execution_binding"]["planning_policy_digest"]
        }
    }
}

pub(crate) fn check_factory_child_goal_view(
    response: Value,
    scope_id: &str,
    task_id: &str,
    goal_run_id: Option<&str>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    let view = &response["result"];
    let summary = &view["summary"];
    let run = &view["details"]["run"];
    let origin = &view["origin"];
    let valid =
        serde_json::from_value::<agentbaton_core::factory::FactoryChildGoalView>(view.clone())
            .is_ok()
            && summary["authority_kind"] == "factory_child_goal_execution_v1"
            && summary["factory_scope_id"] == scope_id
            && summary["task_id"] == task_id
            && summary["factory_scope_id"] == origin["factory_scope_id"]
            && summary["factory_run_id"] == origin["factory_run_id"]
            && summary["factory_root_task_id"] == origin["factory_root_task_id"]
            && summary["parent_task_id"] == origin["parent_task_id"]
            && summary["execution_policy_digest"]
                == origin["execution_binding"]["definition_digest"]
            && summary["goal"]["run"] == *run
            && run["task_id"] == task_id
            && goal_run_id.is_none_or(|id| run["id"] == id)
            && view["details"]["graph_contract_version"] == 1
            && summary["goal"]["graph_contract_version"] == 1
            && summary["goal"]["ledger_revision"] == view["details"]["ledger_revision"]
            && summary["goal"]["task_accepted"] == view["details"]["task_accepted"]
            && factory_saved_ref(&summary["plan"])
            && summary["plan"]["scope_id"] == origin["factory_scope_id"]
            && summary["plan"]["run_id"] == origin["factory_run_id"]
            && summary["plan"]["task_id"] == task_id
            && summary["plan"]["revision"] == run["plan_revision"]
            && summary["plan"]["plan_digest"] == run["plan_digest"]
            && factory_origin_matches(
                origin,
                &run["task_id"],
                &run["root_grant_id"],
                &run["plan_revision"],
                &run["plan_digest"],
            );
    if !valid {
        return Ok(
            json!({"request_id":null,"error":{"code":"INVALID_CORE_RESPONSE","message":"Factory child Goal history requires its complete exact server origin, selected task/scope/run and saved reference; reconcile the original request","retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    Ok(response)
}

fn factory_selection_matches(value: &Value) -> bool {
    let planning = value["capabilities"]["child_planning"] == true;
    let execution = value["capabilities"]["child_goal_execution"] == true;
    factory_policy_fields(
        value,
        &[
            "root_task_id",
            "expected_task_revision",
            "grant_id",
            "expected_grant_revision",
            "connection_ids",
            "workspace_ids",
            "inputs",
            "outputs",
            "recipients",
            "max_depth",
            "max_children",
            "max_total_nodes",
            "root_budget",
            "project_budget",
            "ttl_ms",
            "capabilities",
        ],
        &[
            ("child_planning_policy", planning),
            ("child_goal_execution_policy", execution),
        ],
    ) && graph_id(&value["root_task_id"])
        && graph_id(&value["grant_id"])
        && graph_revision(&value["expected_task_revision"])
        && graph_revision(&value["expected_grant_revision"])
        && factory_ids(&value["connection_ids"], true)
        && factory_ids(&value["workspace_ids"], true)
        && factory_ids(&value["recipients"], false)
        && factory_artifacts(&value["inputs"])
        && factory_artifacts(&value["outputs"])
        && factory_safe(&value["max_depth"], 1, 32)
        && factory_safe(&value["max_children"], 1, 1000)
        && factory_safe(&value["max_total_nodes"], 2, 1000)
        && factory_budget(&value["root_budget"])
        && factory_budget(&value["project_budget"])
        && factory_safe(&value["ttl_ms"], 1, 3600000)
        && exact_fields(
            &value["capabilities"],
            &[
                "delegate_task",
                "resume_parent_as_new_attempt",
                "child_planning",
                "child_goal_execution",
                "create_workspace",
            ],
        )
        && value["capabilities"]["delegate_task"] == true
        && value["capabilities"]["resume_parent_as_new_attempt"] == true
        && value["connection_ids"]
            .as_array()
            .is_some_and(|v| v.len() <= 4)
        && value["workspace_ids"]
            .as_array()
            .is_some_and(|v| v.len() == 1)
        && value["recipients"]
            .as_array()
            .is_some_and(|v| v.len() <= 64)
        && ["inputs", "outputs"].iter().all(|k| {
            value[*k]
                .as_array()
                .is_some_and(|v| !v.is_empty() && v.len() <= 16)
        })
        && value["max_children"].as_u64() < value["max_total_nodes"].as_u64()
        && ["root_budget", "project_budget"].iter().all(|k| {
            (execution || value[*k]["reworks"] == 0)
                && value[*k]["tokens"].is_null()
                && value[*k]["cost_microunits"].is_null()
        })
        && [
            "attempts",
            "parallel",
            "runtime_ms",
            "output_bytes",
            "children",
            "reworks",
        ]
        .iter()
        .all(|k| value["root_budget"][*k].as_u64() <= value["project_budget"][*k].as_u64())
        && (if execution {
            planning
                && factory_execution_policy(&value["child_goal_execution_policy"])
                // Reworks are separate explicit consent in both complete
                // policies, never an upgrade of a false/planning-only scope.
                && ["root_budget", "project_budget"].iter().all(|k| {
                    value["child_goal_execution_policy"][*k]["reworks"]
                        == value[*k]["reworks"]
                })
                && value["root_budget"]["reworks"].as_u64().is_some_and(|n| {
                    value["child_planning_policy"]["max_revisions"]
                        .as_u64()
                        .is_some_and(|revisions| n < revisions)
                })
                && factory_budget_narrower(
                    &value["child_goal_execution_policy"]["root_budget"],
                    &value["root_budget"],
                )
                && factory_budget_narrower(
                    &value["child_goal_execution_policy"]["project_budget"],
                    &value["project_budget"],
                )
                && value["child_goal_execution_policy"]["max_nodes"].as_u64()
                    <= value["child_planning_policy"]["max_nodes"].as_u64()
                && value["child_goal_execution_policy"]["max_total_runs"].as_u64()
                    <= value["max_total_nodes"].as_u64()
        } else {
            value["capabilities"]["child_goal_execution"] == false
        })
        && value["capabilities"]["create_workspace"] == false
        && if planning {
            factory_planning_policy(&value["child_planning_policy"], value)
        } else {
            value["capabilities"]["child_planning"] == false
        }
}
fn factory_contract_matches(contract: &Value, requirements: &Value, workspaces: &Value) -> bool {
    exact_fields(contract,&["canonical_root","root_device","root_inode","requirement"])
    &&contract["canonical_root"].as_str().is_some_and(|p|!p.is_empty()&&p.len()<=4096)
    // These remain original serde u64, without the renderer safe-number cap.
    &&contract["root_device"].as_u64().is_some()&&contract["root_inode"].as_u64().is_some()
    &&requirements.as_array().is_some_and(|items|items.contains(&contract["requirement"]))
    &&workspaces.as_array().is_some_and(|items|items.iter().any(|w|w["root"]==contract["canonical_root"] && w["identity"]["device"]==contract["root_device"] && w["identity"]["inode"]==contract["root_inode"]))
}
fn factory_snapshot_matches(snapshot: &Value, selection: &Value) -> bool {
    let b = &snapshot["bindings"];
    let task = &b["root_task"];
    let project = &b["project"];
    let grant = &b["approved_grant"];
    if !exact_fields(
        snapshot,
        &["schema_version", "selection", "bindings", "contract_digest"],
    ) || snapshot["schema_version"] != 1
        || snapshot["selection"] != *selection
        || !factory_selection_matches(selection)
        || !graph_hash(&snapshot["contract_digest"])
        || !factory_policy_fields(
            b,
            &[
                "project",
                "root_task",
                "approved_grant",
                "connections",
                "workspaces",
                "inputs",
                "outputs",
                "companion",
                "guarantees",
                "start_contract",
            ],
            &[
                (
                    "child_planning",
                    selection["capabilities"]["child_planning"] == true,
                ),
                (
                    "child_goal_execution",
                    selection["capabilities"]["child_goal_execution"] == true,
                ),
            ],
        )
        || (selection["capabilities"]["child_planning"] == true
            && !factory_planning_binding(&b["child_planning"], selection, b))
        || (selection["capabilities"]["child_goal_execution"] == true
            && !factory_execution_binding(&b["child_goal_execution"], selection, b))
        || !exact_fields(
            project,
            &[
                "id",
                "name",
                "identity",
                "revision",
                "archived",
                "created_at",
                "updated_at",
            ],
        )
        || project["id"] != task["project_id"]
        || !graph_revision(&project["revision"])
        || project["archived"] != false
        || !project["name"]
            .as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 4096)
        || !project["created_at"].is_string()
        || !project["updated_at"].is_string()
        || !project["identity"]["canonical_root"]
            .as_str()
            .is_some_and(|s| s.starts_with('/') && !s.contains('\0'))
        || project["identity"]["device"].as_u64().is_none()
        || project["identity"]["inode"].as_u64().is_none()
        || task["id"] != selection["root_task_id"]
        || task["revision"] != selection["expected_task_revision"]
        || !graph_id(&task["project_id"])
        || !graph_revision(&task["spec_revision"])
        || !task["goal"]
            .as_str()
            .is_some_and(|v| !v.is_empty() && v.len() <= 16384)
        || !task["created_at"].is_string()
        || !task["updated_at"].is_string()
        || task["state"] != "draft"
        || !task["acceptance_ref"].is_null()
        || !task["acceptance_sequence"].is_null()
        || grant["id"] != selection["grant_id"]
        || grant["root_grant_id"] != grant["id"]
        || !grant["parent_id"].is_null()
        || grant["project_id"] != task["project_id"]
        || grant["revision"] != selection["expected_grant_revision"]
        || grant["revoked"] != false
    {
        return false;
    }
    if !factory_ids(&grant["scope"]["host_ids"], true)
        || !factory_ids(&grant["scope"]["recipients"], false)
        || !grant["scope"]["recipients"]
            .as_array()
            .is_some_and(|allowed| {
                selection["recipients"]
                    .as_array()
                    .is_some_and(|selected| selected.iter().all(|id| allowed.contains(id)))
            })
    {
        return false;
    }
    let root = &selection["root_budget"];
    if !grant["scope"]["max_attempts"]
        .as_u64()
        .is_some_and(|n| root["attempts"].as_u64().unwrap_or(u64::MAX) <= n)
        || !grant["scope"]["max_concurrency"]
            .as_u64()
            .is_some_and(|n| root["parallel"].as_u64().unwrap_or(u64::MAX) <= n)
        || !grant["scope"]["max_duration_ms"].as_u64().is_some_and(|n| {
            root["runtime_ms"].as_u64().unwrap_or(u64::MAX)
                <= n.saturating_mul(grant["scope"]["max_attempts"].as_u64().unwrap_or(0))
        })
        || root["children"].as_u64().unwrap_or(u64::MAX)
            >= selection["max_total_nodes"].as_u64().unwrap_or(0)
    {
        return false;
    }
    for (field, ids) in [
        ("connections", "connection_ids"),
        ("workspaces", "workspace_ids"),
    ] {
        let Some(rows) = b[field].as_array() else {
            return false;
        };
        let Some(selected) = selection[ids].as_array() else {
            return false;
        };
        if rows.len() != selected.len()
            || !rows.iter().enumerate().all(|(i, row)| {
                selected.contains(&row["id"])
                    && graph_revision(&row["revision"])
                    && !rows[..i].iter().any(|old| old["id"] == row["id"])
            })
            || !grant["scope"][ids]
                .as_array()
                .is_some_and(|allowed| selected.iter().all(|id| allowed.contains(id)))
        {
            return false;
        }
    }
    if !b["connections"].as_array().is_some_and(|rows| {
        rows.iter().all(|c| {
            graph_hash(&c["executable_sha256"])
                && c["id"].as_str().is_some_and(|id| {
                    let pin = &grant["connection_bindings"][id];
                    let fields = [
                        "protocol_route",
                        "revision",
                        "environment_id",
                        "identity_ref",
                        "host_id",
                        "config_revision",
                        "executable_sha256",
                        "capability_snapshot_id",
                    ];
                    exact_fields(pin, &fields)
                        && fields.iter().all(|field| pin[*field] == c[*field])
                })
                && grant["scope"]["host_ids"]
                    .as_array()
                    .is_some_and(|allowed| allowed.contains(&c["host_id"]))
                && [
                    "protocol_route",
                    "environment_id",
                    "identity_ref",
                    "host_id",
                    "config_revision",
                    "capability_snapshot_id",
                ]
                .iter()
                .all(|k| c[*k].as_str().is_some_and(|v| !v.is_empty()))
        })
    }) || !b["workspaces"].as_array().is_some_and(|rows| {
        rows.iter().all(|w| {
            w["project_id"] == task["project_id"]
                && w["id"].as_str().is_some_and(|id| {
                    let pin = &grant["workspace_bindings"][id];
                    pin.is_object()
                        && pin["canonical_root"] == w["root"]
                        && pin["device"].as_u64().is_some()
                        && pin["inode"].as_u64().is_some()
                        && pin["kind"].is_object()
                        && w["identity"] == *pin
                })
                && w["root"].as_str().is_some_and(|p| !p.is_empty())
                && w["state"] == "ready"
        })
    }) {
        return false;
    }
    for (field, input) in [("inputs", true), ("outputs", false)] {
        let Some(rows) = b[field].as_array() else {
            return false;
        };
        let Some(requirements) = selection[field].as_array() else {
            return false;
        };
        if rows.len() != requirements.len()
            || !rows.iter().enumerate().all(|(i, row)| {
                let c = if input { &row["contract"] } else { row };
                factory_contract_matches(c, &selection[field], &b["workspaces"])
                    && (!input
                        || (exact_fields(row, &["contract", "sha256", "bytes"])
                            && graph_hash(&row["sha256"])
                            && row["bytes"].as_u64().is_some_and(|n| {
                                n <= c["requirement"]["max_bytes"].as_u64().unwrap_or(0)
                            })
                            && (c["requirement"]["expected_sha256"].is_null()
                                || c["requirement"]["expected_sha256"] == row["sha256"])))
                    && !rows[..i].iter().any(|old| {
                        if input {
                            old["contract"]["requirement"]["artifact_id"]
                                == c["requirement"]["artifact_id"]
                        } else {
                            old["requirement"]["artifact_id"] == c["requirement"]["artifact_id"]
                        }
                    })
            })
        {
            return false;
        }
    }
    let companion = &b["companion"];
    let start = &b["start_contract"];
    exact_fields(
        companion,
        &[
            "executable",
            "executable_sha256",
            "argument_template",
            "credential_transport",
            "global_daemon_token_available",
        ],
    ) && companion["executable"]
        .as_str()
        .is_some_and(|p| p.starts_with('/') && !p.contains('\0'))
        && graph_hash(&companion["executable_sha256"])
        && companion["argument_template"] == json!(["factory-mcp", "${SESSION_HANDLE_FILE}"])
        && companion["credential_transport"] == "private_0600_file_reference"
        && companion["global_daemon_token_available"] == false
        && exact_fields(
            &b["guarantees"],
            &[
                "filesystem_sandbox",
                "network_sandbox",
                "account_isolation",
                "output_quota",
                "continuous_input_immutability",
                "complete_process_tree_containment",
            ],
        )
        && b["guarantees"]
            .as_object()
            .is_some_and(|v| v.values().all(|v| v == false))
        && exact_fields(
            start,
            &[
                "mode",
                "root_task_request_digest",
                "context_continuation",
                "implicit_start_on_approval",
                "new_workspace_authority",
            ],
        )
        && start["mode"] == "single_scope_single_run"
        && graph_hash(&start["root_task_request_digest"])
        && start["context_continuation"] == "new_attempt_explicit_handoff_only"
        && start["implicit_start_on_approval"] == false
        && start["new_workspace_authority"] == false
}
fn factory_refused(message: &str) -> Result<Value, String> {
    Ok(
        json!({"request_id":null,"error":{"code":"INVALID_APPROVAL_PROPOSAL","message":message,"retryable":false,"side_effect_state":"not_started","details_ref":null},"revision":0,"warnings":[]}),
    )
}
pub fn confirm_factory_and_finalize(
    response: Value,
    selection: &Value,
    mut confirm_native: impl FnMut(&str) -> bool,
    finalize: impl FnOnce(Value) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some(error) = graph_server_error(&response) {
        return error;
    }
    let proposal = response["result"].clone();
    if serde_json::to_vec(&response).map_or(true, |v| v.len() > GRAPH_REVIEW_SNAPSHOT_BYTES)
        || proposal["kind"] != "factory"
        || !graph_id(&proposal["id"])
        || !graph_revision(&proposal["revision"])
        || !proposal["id"].as_str().is_some_and(|id| id.len() <= 128)
        || !factory_snapshot_matches(&proposal["snapshot"], selection)
    {
        return factory_refused("Factory proposal does not match the exact independent task/grant/recipient/workspace/input/budget and companion boundaries");
    }
    let pages = match graph_review_pages(&proposal["snapshot"]) {
        Ok(pages) => pages,
        Err(_) => {
            return factory_refused("Complete Factory JSON exceeds the bounded Native review limit")
        }
    };
    let id = proposal["id"].as_str().unwrap();
    let revision = proposal["revision"].as_u64().unwrap();
    let total = pages.iter().map(String::len).sum::<usize>();
    let mut offset = 0;
    let action = if selection["capabilities"]["child_planning"] == true {
        "Review INDEPENDENT bounded Factory delegation AND versioned child PLAN STORAGE ONLY. Review every planning limit, output/validator definition, writable path and Owner acceptance criterion in the complete server snapshot. Approval does NOT start a run or execute a plan/validator. Child Goal execution, workspace creation, Task acceptance, new Grant authority, OS sandbox and native-context restoration are NOT granted. Parent continuation remains a NEW attempt. / 独立批准有界委派与子计划版本存储；完整核对规划限额、输出、检查定义、可写路径及负责人验收标准。批准不启动，不执行计划或检查，不授予子Goal执行、工作区创建、任务验收、新Grant权限或系统隔离；父任务仍以新尝试交接。"
    } else {
        "Review INDEPENDENT bounded Factory task-delegation authority. Existing Grant execution authority and Factory task-splitting limits are distinct and both displayed. Approval does NOT start a run. Parent continuation is a NEW attempt with explicit handoff, not restored native context. No child planning/Goal execution/workspace creation, OS sandbox, network/account isolation, output quota or process-tree containment is granted. / 独立审查有界委派；Grant执行权限与Factory任务拆分上限分别核对；批准不启动，父任务以新尝试交接，不恢复原生上下文。"
    };
    let action = if selection["capabilities"]["child_goal_execution"] == true {
        "Review INDEPENDENT explicit Factory CHILD GOAL EXECUTION within the ORIGINAL immutable Grant. Review the complete separate planning and execution policies, original Grant children/depth/attempt/duration limits, shared budgets, pinned outputs/validator definitions, lineage and input/identity/workspace bindings. Approval does NOT start a run, accept a candidate, enlarge the original Grant, create a workspace, or grant integration/release. Every Owner node still needs its own exact candidate/criterion decision. / 独立审查原Grant限额内的子Goal执行：完整核对规划与执行两策略、原子数/深度/尝试/期限、共享预算、输出与检查定义及输入身份工作区绑定；批准不启动、不验收产物、不扩大原Grant、不新建工作区，不授合入或发布；每个负责人节点仍须独立审查固定产物与验收条件。"
    } else {
        action
    };
    for (index, page) in pages.iter().enumerate() {
        let end = offset + page.len();
        let message=format!("{action}\n\nFactory proposal {id} / revision {revision}. Page {}/{}; complete JSON UTF-8 bytes {}..{} of {}. OK only reviews this page; final confirmation is still required. Cancel stops review without a rejection receipt.\n\n{page}",index+1,pages.len(),offset,end,total);
        if message.len() > 16384 {
            return factory_refused("Factory Native review page exceeds display limit");
        }
        if !confirm_native(&message) {
            return graph_declined();
        }
        offset = end;
    }
    if !confirm_native(&format!("{action}\n\nFINAL independent Factory approval — proposal {id} / revision {revision}. All {} complete JSON pages ({total} UTF-8 bytes) reviewed. OK records only this exact proposal. Changed inputs require a fresh proposal; unknown replies require reconciliation. Cancel records no rejection.",pages.len())){return graph_declined();}
    let result = finalize(
        json!({"method":"approvals.finalize","params":{"proposal_id":id},"expected_revision":revision,"idempotency_key":format!("proposal:{id}")}),
    )?;
    if let Some(error) = result.get("error") {
        if error.is_object()
            && error["code"].is_string()
            && error["message"].is_string()
            && error["retryable"].is_boolean()
            && error["side_effect_state"].is_string()
        {
            return Ok(result);
        }
        return Ok(
            json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Factory private finalization returned a malformed error; reconcile the exact original request","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
        );
    }
    let scope = &result["result"];
    if scope["id"] == proposal["id"]
        && scope["approval_id"] == proposal["id"]
        && scope["root_task_id"] == selection["root_task_id"]
        && scope["project_id"] == proposal["snapshot"]["bindings"]["root_task"]["project_id"]
        && scope["root_grant_id"] == selection["grant_id"]
        && scope["root_grant_revision"] == selection["expected_grant_revision"]
        && scope["selection"] == *selection
        && scope["bindings"] == proposal["snapshot"]["bindings"]
        && scope["contract_digest"] == proposal["snapshot"]["contract_digest"]
        && graph_revision(&scope["revision"])
        && scope["revoked"].is_boolean()
    {
        return Ok(result);
    }
    Ok(
        json!({"request_id":null,"error":{"code":"OUTCOME_UNKNOWN","message":"Factory finalization returned an unbound receipt; reconcile the exact original request before any action","retryable":false,"side_effect_state":"unknown","details_ref":null},"revision":0,"warnings":[]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn proposal(kind: &str) -> Value {
        json!({"result":{"id":"proposal-1","kind":kind,"revision":3,"snapshot":{"canonical_executable":"/exact/program","executable_sha256":"a".repeat(64),"arguments":["--value=one\nsecond-line"]}},"warnings":[]})
    }
    #[test]
    fn denial_never_invokes_finalize() {
        let called = Cell::new(false);
        let result = confirm_and_finalize(
            proposal("connection"),
            ApprovalKind::Connection,
            |message| {
                assert!(message.contains("/exact/program"));
                assert!(message.contains("one\\nsecond-line"));
                false
            },
            |_| {
                called.set(true);
                Ok(json!({}))
            },
        )
        .unwrap();
        assert!(!called.get());
        assert_eq!(result["error"]["code"], "PERMISSION_DENIED");
    }
    #[test]
    fn approval_sends_only_the_server_proposal_reference_and_revision() {
        confirm_and_finalize(proposal("grant"), ApprovalKind::Grant, |_| true, |command| {
            assert_eq!(command, json!({"method":"approvals.finalize","params":{"proposal_id":"proposal-1"},"expected_revision":3,"idempotency_key":"proposal:proposal-1"}));
            assert!(command["params"].get("approved").is_none());
            assert!(command["params"].get("binding").is_none());
            Ok(json!({"result":{}}))
        }).unwrap();
    }
    fn assert_preapproval_refused(value: Value, kind: ApprovalKind) {
        let response = confirm_and_finalize(
            value,
            kind,
            |_| panic!("invalid proposal must not show approval"),
            |_| panic!("invalid proposal must not finalize"),
        )
        .unwrap();
        assert_eq!(response["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        assert_eq!(response["error"]["side_effect_state"], "not_started");
        assert_eq!(response["error"]["retryable"], false);
    }
    #[test]
    fn all_preapproval_validation_failures_are_explicitly_not_started() {
        assert_preapproval_refused(json!({"warnings":[]}), ApprovalKind::Grant);
        assert_preapproval_refused(proposal("connection"), ApprovalKind::Grant);
        for (field, value) in [
            ("id", json!("")),
            ("id", json!("x".repeat(129))),
            ("revision", json!(0)),
            ("revision", json!(-1)),
            ("revision", json!(1.5)),
            ("snapshot", Value::Null),
            ("snapshot", json!("not-an-object")),
        ] {
            let mut invalid = proposal("grant");
            invalid["result"][field] = value;
            assert_preapproval_refused(invalid, ApprovalKind::Grant);
        }
        let mut large = proposal("grant");
        large["result"]["snapshot"]["arguments"] = json!("x".repeat(20_000));
        assert_preapproval_refused(large, ApprovalKind::Grant);
    }
    #[test]
    fn finalize_transport_failure_is_not_downgraded_to_not_started() {
        let called = Cell::new(false);
        let result = confirm_and_finalize(
            proposal("grant"),
            ApprovalKind::Grant,
            |_| true,
            |_| {
                called.set(true);
                Err("finalize response lost".into())
            },
        );
        assert!(called.get());
        assert_eq!(result.unwrap_err(), "finalize response lost");
        let server_error = json!({"error":{"code":"OUTCOME_UNKNOWN","message":"Outcome unknown","retryable":false,"side_effect_state":"unknown"}});
        let response = confirm_and_finalize(
            server_error.clone(),
            ApprovalKind::Grant,
            |_| panic!("server error must not confirm"),
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(response, server_error);
        let result = confirm_and_finalize(
            proposal("grant"),
            ApprovalKind::Grant,
            |_| true,
            |_| Ok(server_error.clone()),
        )
        .unwrap();
        assert_eq!(result, server_error);
    }
    #[test]
    fn renderer_has_no_native_dialog_filesystem_or_shell_plugin_permissions() {
        let capability: Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        assert!(capability["permissions"].as_array().unwrap().is_empty());
    }

    #[test]
    fn data_contract_confirmation_is_distinct_and_cannot_reuse_integrity_approval() {
        assert_eq!(
            ApprovalKind::DataValidation.proposal_method(),
            "data_validation_policies.propose"
        );
        assert_preapproval_refused(proposal("validation"), ApprovalKind::DataValidation);
        let approved = confirm_and_finalize(
            proposal("data_validation"),
            ApprovalKind::DataValidation,
            |message| {
                assert!(message.contains("owner-declared"));
                assert!(message.contains("No reproduction script is executed"));
                assert!(message.contains("algorithm correctness"));
                assert!(message.contains("/exact/program"));
                true
            },
            |command| {
                assert_eq!(command["method"], "approvals.finalize");
                assert_eq!(command["params"], json!({"proposal_id":"proposal-1"}));
                assert_eq!(command["expected_revision"], 3);
                Ok(json!({"result":{"approved_proposal":"proposal-1"}}))
            },
        )
        .unwrap();
        assert_eq!(approved["result"]["approved_proposal"], "proposal-1");
        let denied = confirm_and_finalize(
            proposal("data_validation"),
            ApprovalKind::DataValidation,
            |_| false,
            |_| panic!("declined data contract must not be finalized"),
        )
        .unwrap();
        assert_eq!(denied["error"]["side_effect_state"], "not_started");
    }
    #[test]
    fn command_confirmation_is_scoped_one_run_and_cannot_reuse_other_approval_kinds() {
        assert_eq!(
            ApprovalKind::CommandValidation.proposal_method(),
            "command_validation_policies.propose"
        );
        for kind in ["validation", "data_validation", "grant", "connection"] {
            assert_preapproval_refused(proposal(kind), ApprovalKind::CommandValidation);
        }
        confirm_and_finalize(
            proposal("command_validation"),
            ApprovalKind::CommandValidation,
            |message| {
                assert!(message.contains("ONE run"));
                assert!(message.contains("/exact/program"));
                assert!(message.contains("one\\nsecond-line"));
                assert!(message.contains("No OS filesystem/network sandbox"));
                true
            },
            |request| {
                assert_eq!(request["params"], json!({"proposal_id":"proposal-1"}));
                assert_eq!(request["expected_revision"], 3);
                Ok(json!({"result":{}}))
            },
        )
        .unwrap();
        let denied = confirm_and_finalize(
            proposal("command_validation"),
            ApprovalKind::CommandValidation,
            |_| false,
            |_| panic!("decline cannot execute/finalize"),
        )
        .unwrap();
        assert_eq!(denied["error"]["side_effect_state"], "not_started");
        let mut large = proposal("command_validation");
        large["result"]["snapshot"]["arguments"] = json!("x".repeat(20_000));
        assert_preapproval_refused(large, ApprovalKind::CommandValidation);
    }
    #[test]
    fn malformed_preapproval_errors_never_confirm_and_postfinalize_values_stay_unknown() {
        for error in [
            Value::Null,
            json!(false),
            json!("invalid"),
            json!({}),
            json!({"code":"X","message":"refused","retryable":"false","side_effect_state":"unknown"}),
        ] {
            let confirms = Cell::new(0);
            let finalizes = Cell::new(0);
            let mut malformed = proposal("grant");
            malformed["error"] = error;
            let response = confirm_and_finalize(
                malformed,
                ApprovalKind::Grant,
                |_| {
                    confirms.set(confirms.get() + 1);
                    true
                },
                |_| {
                    finalizes.set(finalizes.get() + 1);
                    Ok(json!({}))
                },
            )
            .unwrap();
            assert_eq!(response["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
            assert_eq!(response["error"]["side_effect_state"], "not_started");
            assert_eq!(confirms.get(), 0);
            assert_eq!(finalizes.get(), 0);
        }
        let malformed = json!({"error":null});
        let result = confirm_and_finalize(
            proposal("grant"),
            ApprovalKind::Grant,
            |_| true,
            |_| Ok(malformed.clone()),
        )
        .unwrap();
        assert_eq!(result, malformed);
    }
    #[test]
    fn goal_confirmation_is_separate_and_never_reuses_execution_or_validation_authority() {
        assert_eq!(ApprovalKind::Goal.proposal_method(), "goal_scopes.propose");
        for kind in [
            "grant",
            "validation",
            "data_validation",
            "command_validation",
            "connection",
        ] {
            assert_preapproval_refused(proposal(kind), ApprovalKind::Goal);
        }
        let mut exact = proposal("goal");
        exact["result"]["snapshot"] = json!({"resolved":{"grant_before":{"revision":7,"scope":{"max_children":0,"max_depth":0}},"grant_after":{"revision":8,"scope":{"max_children":3,"max_depth":1}},"project_consumed":2,"project_active":0,"root_consumed":1,"root_active":0},"owner_acceptance_criteria":"Review exact outputs"});
        confirm_and_finalize(
            exact.clone(),
            ApprovalKind::Goal,
            |message| {
                assert!(message.contains("grant_before"));
                assert!(message.contains("grant_after"));
                assert!(message.contains("project_consumed"));
                assert!(message.contains("root_active"));
                assert!(message.contains("never reset"));
                assert!(message.contains("no reservation, dispatch"));
                assert!(message.contains("NOT a passed receipt"));
                true
            },
            |request| {
                assert_eq!(request["method"], "approvals.finalize");
                assert_eq!(request["params"], json!({"proposal_id":"proposal-1"}));
                assert_eq!(request["expected_revision"], 3);
                Ok(json!({"result":{}}))
            },
        )
        .unwrap();
        let denied = confirm_and_finalize(
            exact,
            ApprovalKind::Goal,
            |_| false,
            |_| panic!("declined Goal cannot finalize"),
        )
        .unwrap();
        assert_eq!(denied["error"]["side_effect_state"], "not_started");
    }
    fn data_proposal() -> Value {
        let mut value = proposal("data_workspace");
        value["result"]["snapshot"] = json!({"intent":{"preview_id":"preview-1","preview_revision":2,"project_id":"project-1","project_revision":4,"managed_root":{"canonical_root":"/managed"},"destination":"/managed/data-1"},"project_name":"Explicit data files","scope":"explicit_selected_dataset_copy_only","snapshot":{"contract":{"source":{"canonical_root":"/registered/source"}},"dataset_revision":"d".repeat(64),"selection_digest":"c".repeat(64),"total_bytes":12,"atomic_directory_freeze":false,"source_observation_scope":"selected_files_before_after_only","files":[{"requirement":{"artifact_id":"input","relative_path":"data.txt"},"bytes":12,"sha256":"a".repeat(64)}]},"guarantees":{"filesystem_sandbox":false,"atomic_directory_freeze":false,"continuous_input_immutability":false,"credential_detection":"host_selection_required_not_dlp"}});
        value
    }
    #[test]
    fn data_workspace_confirmation_binds_exact_preview_and_separate_proposal_revision() {
        assert_eq!(
            ApprovalKind::DataWorkspace.proposal_method(),
            "data_workspaces.propose"
        );
        let confirms = Cell::new(0);
        let finalizes = Cell::new(0);
        confirm_data_workspace_and_finalize(data_proposal(),"preview-1",2,|message|{
            confirms.set(confirms.get()+1);assert!(message.contains("data.txt"));assert!(message.contains(&"a".repeat(64)));assert!(message.contains("/managed/data-1"));assert!(message.contains("NOT an atomic"));assert!(message.contains("DLP"));true
        },|command|{finalizes.set(finalizes.get()+1);assert_eq!(command,json!({"method":"approvals.finalize","params":{"proposal_id":"proposal-1"},"expected_revision":3,"idempotency_key":"proposal:proposal-1"}));Ok(json!({"result":{"state":"creating"}}))}).unwrap();
        assert_eq!(confirms.get(), 1);
        assert_eq!(finalizes.get(), 1);
    }
    #[test]
    fn malformed_data_copy_proposals_never_prompt_or_finalize() {
        let good = data_proposal();
        let mut cases = vec![json!({}), json!({"error":null})];
        for kind in [
            "data_validation",
            "validation",
            "grant",
            "goal",
            "command_validation",
            "connection",
        ] {
            let mut v = good.clone();
            v["result"]["kind"] = json!(kind);
            cases.push(v);
        }
        for (pointer, value) in [
            ("/result/snapshot/intent/preview_id", json!("foreign")),
            ("/result/snapshot/intent/preview_revision", json!(1)),
            ("/result/snapshot/snapshot/files", json!([])),
            (
                "/result/snapshot/snapshot/dataset_revision",
                json!("invalid"),
            ),
            (
                "/result/snapshot/guarantees/filesystem_sandbox",
                json!(true),
            ),
            ("/result/revision", json!(0)),
            ("/result/id", json!("")),
        ] {
            let mut v = good.clone();
            *v.pointer_mut(pointer).unwrap() = value;
            cases.push(v);
        }
        let mut large = good;
        large["result"]["snapshot"]["extra"] = json!("x".repeat(16384));
        cases.push(large);
        for value in cases {
            let response = confirm_data_workspace_and_finalize(
                value,
                "preview-1",
                2,
                |_| panic!("malformed must not prompt"),
                |_| panic!("malformed must not finalize"),
            )
            .unwrap();
            assert_eq!(response["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
            assert_eq!(response["error"]["side_effect_state"], "not_started");
        }
    }
    #[test]
    fn data_copy_decline_and_postfinalize_uncertainty_are_not_completion_receipts() {
        let denied = confirm_data_workspace_and_finalize(
            data_proposal(),
            "preview-1",
            2,
            |_| false,
            |_| panic!("decline must not finalize"),
        )
        .unwrap();
        assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
        assert_eq!(denied["error"]["side_effect_state"], "not_started");
        let called = Cell::new(0);
        let failed = confirm_data_workspace_and_finalize(
            data_proposal(),
            "preview-1",
            2,
            |_| true,
            |_| {
                called.set(called.get() + 1);
                Err("finalize response lost".into())
            },
        );
        assert_eq!(called.get(), 1);
        assert_eq!(failed.unwrap_err(), "finalize response lost");
        let post = json!({"error":null});
        assert_eq!(
            confirm_data_workspace_and_finalize(
                data_proposal(),
                "preview-1",
                2,
                |_| true,
                |_| Ok(post.clone())
            )
            .unwrap(),
            post
        );
    }
    // Same complete schema as the generated 64-file Core proposal (including
    // every source FD pin); synthetic paths/ids are never finalizer authority.
    fn sixty_four_file_proposal() -> Value {
        let mut proposal = data_proposal();
        let snapshot = &mut proposal["result"]["snapshot"];
        snapshot["intent"] = json!({"creation_id":"generated-copy","destination":"/managed/data-generated-copy","managed_root":{"canonical_root":"/managed","device":34,"inode":832765},"preview_id":"preview-1","preview_revision":2,"project_id":"project-1","project_revision":4,"workspace_id":"generated-workspace"});
        let requirements: Vec<Value> = (0..64).map(|i|json!({"artifact_id":format!("input-{i:02}"),"relative_path":format!("file-{i:02}.csv"),"max_bytes":16,"expected_sha256":null})).collect();
        let files: Vec<Value> = requirements.iter().enumerate().map(|(i,r)|json!({"requirement":r,"bytes":1,"destination_relative_path":format!("inputs/file-{i:02}.csv"),"sha256":"2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881","source_identity":{"bytes":1,"ctime":1793091116,"ctime_nsec":744701071,"device":34,"gid":1000,"inode":832793+i,"mode":33188,"mtime":1793091116,"mtime_nsec":744701071,"uid":1000}})).collect();
        snapshot["snapshot"] = json!({"atomic_directory_freeze":false,"contract":{"approval_reference":"preview-1","files":requirements,"format_version":1,"limits":{"max_file_bytes":16,"max_files":64,"max_total_bytes":1024},"source":{"canonical_root":"/registered/source","device":34,"inode":832748}},"dataset_revision":"d".repeat(64),"files":files,"selection_digest":"c".repeat(64),"source_observation_scope":"selected_files_before_after_only","total_bytes":64});
        proposal
    }
    fn assert_data_refused_without_native_calls(proposal: Value) {
        let result = confirm_data_workspace_and_finalize(
            proposal,
            "preview-1",
            2,
            |_| panic!("refused proposal must not prompt"),
            |_| panic!("refused proposal must not finalize"),
        )
        .unwrap();
        assert_eq!(result["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        assert_eq!(result["error"]["side_effect_state"], "not_started");
    }
    #[test]
    fn sixty_four_file_native_review_roundtrips_every_snapshot_field_and_fixed_finalize() {
        let proposal = sixty_four_file_proposal();
        let original = &proposal["result"]["snapshot"];
        assert!(serde_json::to_string_pretty(original).unwrap().len() > 16_384);
        let display = compact_data_workspace_snapshot(original).unwrap();
        assert!(display.len() <= 16_384);
        let parsed: Value = serde_json::from_str(&display).unwrap();
        assert_eq!(restore_data_file_table(&parsed).as_ref(), Some(original));
        assert_eq!(parsed["file_table_rows"].as_array().unwrap().len(), 64);
        let confirmed = Cell::new(0);
        confirm_data_workspace_and_finalize(proposal,"preview-1",2,|message|{
            confirmed.set(confirmed.get()+1);
            assert!(message.contains("source_identity.ctime_nsec"));
            assert!(message.contains("file-63.csv"));
            assert!(message.contains("No summary"));true
        },|request|{
            assert_eq!(request,json!({"method":"approvals.finalize","params":{"proposal_id":"proposal-1"},"expected_revision":3,"idempotency_key":"proposal:proposal-1"}));
            Ok(json!({"result":{}}))
        }).unwrap();
        assert_eq!(confirmed.get(), 1);
    }
    #[test]
    fn compact_table_preserves_unicode_escape_null_unique_hashes_and_unknown_metadata() {
        let mut proposal = sixty_four_file_proposal();
        let snapshot = &mut proposal["result"]["snapshot"];
        let r = json!({"artifact_id":"输入\\\"\n","relative_path":"目录/文件\\\"\n.csv","max_bytes":19,"expected_sha256":"b".repeat(64)});
        snapshot["snapshot"]["contract"]["files"][0] = r.clone();
        snapshot["snapshot"]["files"][0]["requirement"] = r;
        snapshot["snapshot"]["files"][0]["sha256"] = json!("e".repeat(64));
        snapshot["extra_owner_warning"] = json!({"unknown":null,"warning":"数据\\\"\n"});
        snapshot["snapshot"]["files"][63]["source_identity"]["uid"] = json!(u64::MAX);
        let rendered = compact_data_workspace_snapshot(snapshot).unwrap();
        assert!(rendered.contains("\\n"));
        let restored = restore_data_file_table(&serde_json::from_str(&rendered).unwrap()).unwrap();
        assert_eq!(restored, *snapshot);
    }
    #[test]
    fn conflicting_or_unknown_file_structure_and_oversize_metadata_never_prompt() {
        for pointer in [
            "/snapshot/files/0/requirement/max_bytes",
            "/snapshot/files/0/source_identity/new_field",
            "/snapshot/files/0/new_field",
            "/snapshot/contract/files/0/new_field",
        ] {
            let mut proposal = sixty_four_file_proposal();
            let full = format!("/result/snapshot{pointer}");
            if pointer.ends_with("new_field") {
                let (parent, key) = full.rsplit_once('/').unwrap();
                proposal
                    .pointer_mut(parent)
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .insert(key.into(), json!("must not be dropped"));
            } else {
                *proposal.pointer_mut(&full).unwrap() = json!(17);
            }
            assert_data_refused_without_native_calls(proposal);
        }
        let mut proposal = sixty_four_file_proposal();
        proposal["result"]["snapshot"]["unknown_future_permission"] = json!("x".repeat(16_384));
        assert_data_refused_without_native_calls(proposal);
        let mut proposal = sixty_four_file_proposal();
        proposal["result"]["snapshot"]["snapshot"]["contract"]["files"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert_data_refused_without_native_calls(proposal);
        let mut proposal = sixty_four_file_proposal();
        let file = proposal["result"]["snapshot"]["snapshot"]["files"][0].clone();
        proposal["result"]["snapshot"]["snapshot"]["files"]
            .as_array_mut()
            .unwrap()
            .push(file);
        assert_data_refused_without_native_calls(proposal);
    }
    #[test]
    fn data_compaction_is_kind_specific_and_small_display_stays_complete_pretty_json() {
        for kind in [
            ApprovalKind::Grant,
            ApprovalKind::Goal,
            ApprovalKind::CommandValidation,
            ApprovalKind::Validation,
            ApprovalKind::DataValidation,
            ApprovalKind::Connection,
        ] {
            let mut proposal = sixty_four_file_proposal();
            proposal["result"]["kind"] = json!(kind.kind());
            assert_preapproval_refused(proposal, kind);
        }
        let proposal = data_proposal();
        let pretty = serde_json::to_string_pretty(&proposal["result"]["snapshot"]).unwrap();
        confirm_data_workspace_and_finalize(
            proposal,
            "preview-1",
            2,
            |message| {
                assert!(message.contains(&pretty));
                assert!(!message.contains("file_table_rows"));
                false
            },
            |_| panic!("declined"),
        )
        .unwrap();
        let proposal = sixty_four_file_proposal();
        let result = confirm_data_workspace_and_finalize(
            proposal,
            "preview-1",
            2,
            |_| false,
            |_| panic!("declined"),
        )
        .unwrap();
        assert_eq!(result["error"]["code"], "PERMISSION_DENIED");
    }
    #[test]
    fn identical_expected_and_actual_hashes_remain_distinct_fields_and_finalize_errors_stay_unknown(
    ) {
        let mut proposal = sixty_four_file_proposal();
        let hash = proposal["result"]["snapshot"]["snapshot"]["files"][0]["sha256"].clone();
        proposal["result"]["snapshot"]["snapshot"]["files"][0]["requirement"]["expected_sha256"] =
            hash.clone();
        proposal["result"]["snapshot"]["snapshot"]["contract"]["files"][0]["expected_sha256"] =
            hash.clone();
        let snapshot = &proposal["result"]["snapshot"];
        let display: Value =
            serde_json::from_str(&compact_data_workspace_snapshot(snapshot).unwrap()).unwrap();
        assert_eq!(
            display["file_table_columns"][3],
            "requirement.expected_sha256"
        );
        assert_eq!(display["file_table_columns"][6], "sha256");
        assert_eq!(display["file_table_rows"][0][3], hash);
        assert_eq!(display["file_table_rows"][0][6], hash);
        assert_eq!(restore_data_file_table(&display).as_ref(), Some(snapshot));
        let called = Cell::new(false);
        let result = confirm_data_workspace_and_finalize(
            proposal,
            "preview-1",
            2,
            |_| true,
            |_| {
                called.set(true);
                Err("finalize response lost: outcome unknown".into())
            },
        );
        assert!(called.get());
        assert_eq!(
            result.unwrap_err(),
            "finalize response lost: outcome unknown"
        );
    }
    fn goal_execution_proposal() -> (Value, Value) {
        let selection =
            json!({"scope_id":"scope-1","expected_plan_revision":3,"expected_ledger_revision":7});
        let binding = json!({"connection_id":"connection-1","environment_id":"environment-1","identity_ref":"identity-1","host_id":"local","workspace_id":"workspace-1","config_revision":"config-1","input_revision":"input-1","capability_snapshot_id":"caps-1","policy_revision":"grant-1:2"});
        let goal = json!({"task_id":"task-1","root_task_id":"task-1","project_id":"project-1","spec_revision":1,"input_revision":"input-1"});
        let budget = json!({"attempts":4,"parallel":1,"runtime_ms":10000,"output_bytes":4096,"children":3,"reworks":1,"tokens":null,"cost_microunits":null});
        let scope = json!({"id":"scope-1","task_id":"task-1","project_id":"project-1","root_grant_id":"grant-1","root_grant_revision":2,"workspace_id":"workspace-1","input_revision":"input-1","revoked":false,"planning_only":true,"authority_revision":2,"scope_digest":"a".repeat(64),"program_sha256":"b".repeat(64),"binding":binding,"goal":goal,"root_budget":budget,"project_budget":budget});
        let root_grant = json!({"id":"grant-1","root_grant_id":"grant-1","parent_id":null,"project_id":"project-1","revision":2,"revoked":false,"scope":{"workspace_ids":["workspace-1"],"connection_ids":["connection-1"],"host_ids":["local"],"recipients":[],"network":{"mode":"inherited"},"max_attempts":4,"max_concurrency":1,"max_duration_ms":10000,"max_children":3,"max_depth":1}});
        let connection = json!({"id":"connection-1","environment_id":"environment-1","identity_ref":"identity-1","host_id":"local","config_revision":"config-1","capability_snapshot_id":"caps-1","executable_sha256":"b".repeat(64)});
        let plan = json!({"scope_id":"scope-1","proposal":{"schema_version":1,"plan_id":"plan-1","revision":3,"scope_revision":2,"goal":goal,"nodes":[{"id":"work","goal":"Read exact input and create a candidate"}]},"digest":"c".repeat(64),"dispatched":false});
        let snapshot = json!({"intent":selection,"scope":scope,"root_grant":root_grant,"existing_connection":connection,"plan":plan,"execution":"bounded_existing_workspace_only","new_workspace_authority":false,"allow_in_scope_plan_revisions":true,"enforcement":{"filesystem_sandbox":false,"network_sandbox":false,"output_quota":false},"warning":"Candidate only; unknown effects block replay"});
        (
            json!({"result":{"id":"execution-proposal","kind":"goal_execution","revision":4,"snapshot":snapshot},"warnings":[]}),
            selection,
        )
    }
    fn assert_goal_execution_refused(value: Value, selection: &Value) {
        let prompts = Cell::new(0);
        let finalizations = Cell::new(0);
        let response = confirm_goal_execution_and_finalize(
            value,
            selection,
            |_| {
                prompts.set(prompts.get() + 1);
                true
            },
            |_| {
                finalizations.set(finalizations.get() + 1);
                Ok(json!({}))
            },
        )
        .unwrap();
        assert_eq!(response["error"]["side_effect_state"], "not_started");
        assert_eq!((prompts.get(), finalizations.get()), (0, 0));
    }
    #[test]
    fn goal_execution_native_confirmation_binds_scope_plan_ledger_and_full_existing_permissions() {
        let (proposal, selection) = goal_execution_proposal();
        let snapshot = proposal["result"]["snapshot"].clone();
        let result=confirm_goal_execution_and_finalize(proposal,&selection,|message|{
            assert!(message.contains(&serde_json::to_string_pretty(&snapshot).unwrap()));
            assert!(message.contains("Reserved bounds are not measured usage"));
            assert!(message.contains("Native owner")||message.contains("native application"));
            assert!(message.contains("same scope"));true
        },|frame|{assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":"execution-proposal"},"expected_revision":4,"idempotency_key":"proposal:execution-proposal"}));Ok(json!({"result":{"state":"queued","task_accepted":false}}))}).unwrap();
        assert_eq!(result["result"]["task_accepted"], false);
    }
    #[test]
    fn goal_execution_rejects_wrong_intent_or_new_authority_before_any_native_prompt() {
        let (proposal, selection) = goal_execution_proposal();
        for path in [
            "scope",
            "plan",
            "ledger",
            "workspace",
            "sandbox",
            "quota",
            "revisions",
            "grant",
            "connection",
            "revoked",
            "kind",
            "empty",
        ] {
            let mut value = proposal.clone();
            match path {
                "scope" => value["result"]["snapshot"]["intent"]["scope_id"] = json!("foreign"),
                "plan" => value["result"]["snapshot"]["plan"]["proposal"]["revision"] = json!(99),
                "ledger" => {
                    value["result"]["snapshot"]["intent"]["expected_ledger_revision"] = json!(99)
                }
                "workspace" => value["result"]["snapshot"]["new_workspace_authority"] = json!(true),
                "sandbox" => {
                    value["result"]["snapshot"]["enforcement"]["network_sandbox"] = json!(true)
                }
                "quota" => value["result"]["snapshot"]["enforcement"]["output_quota"] = json!(true),
                "revisions" => value["result"]["snapshot"]
                    .as_object_mut()
                    .unwrap()
                    .remove("allow_in_scope_plan_revisions")
                    .map(|_| ())
                    .unwrap(),
                "grant" => value["result"]["snapshot"]["root_grant"]["revision"] = json!(1),
                "connection" => {
                    value["result"]["snapshot"]["existing_connection"]["identity_ref"] =
                        json!("another-account")
                }
                "revoked" => value["result"]["snapshot"]["scope"]["revoked"] = json!(true),
                "kind" => value["result"]["kind"] = json!("goal"),
                "empty" => value["result"]["snapshot"]["plan"]["proposal"]["nodes"] = json!([]),
                _ => unreachable!(),
            }
            assert_goal_execution_refused(value, &selection);
        }
        let mut unknown = selection.clone();
        unknown["authority"] = json!(true);
        assert_goal_execution_refused(proposal, &unknown);
    }
    #[test]
    fn goal_execution_decline_never_finalizes_and_postfinalize_uncertainty_is_preserved() {
        let (proposal, selection) = goal_execution_proposal();
        let response = confirm_goal_execution_and_finalize(
            proposal.clone(),
            &selection,
            |_| false,
            |_| panic!("decline finalized"),
        )
        .unwrap();
        assert_eq!(response["error"]["code"], "PERMISSION_DENIED");
        assert_eq!(response["error"]["side_effect_state"], "not_started");
        let failure = json!({"error":{"code":"OUTCOME_UNKNOWN","message":"reply lost","side_effect_state":"unknown"}});
        let response = confirm_goal_execution_and_finalize(
            proposal.clone(),
            &selection,
            |_| true,
            |_| Ok(failure.clone()),
        )
        .unwrap();
        assert_eq!(response, failure);
        assert_eq!(
            confirm_goal_execution_and_finalize(
                proposal,
                &selection,
                |_| true,
                |_| Err("unresolved after finalize".into())
            )
            .unwrap_err(),
            "unresolved after finalize"
        );
    }
    #[test]
    fn complete_goal_snapshot_can_use_lossless_compact_json_but_never_raise_the_limit() {
        let (mut proposal, selection) = goal_execution_proposal();
        proposal["result"]["snapshot"]["extra_review_metadata"] =
            json!(vec!["full original value"; 500]);
        let snapshot = proposal["result"]["snapshot"].clone();
        let compact = serde_json::to_string(&snapshot).unwrap();
        let pretty = serde_json::to_string_pretty(&snapshot).unwrap();
        assert!(pretty.len() > 16384);
        assert!(compact.len() <= 16384);
        confirm_goal_execution_and_finalize(
            proposal.clone(),
            &selection,
            |message| {
                assert!(message.contains(&compact));
                assert!(message.contains("complete compact JSON"));
                true
            },
            |_| Ok(json!({})),
        )
        .unwrap();
        proposal["result"]["snapshot"]["extra_review_metadata"] = json!("z".repeat(16385));
        assert_goal_execution_refused(proposal, &selection);
    }
    #[test]
    fn goal_execution_preapproval_core_errors_and_all_original_kind_boundaries_stay_separate() {
        let (_, selection) = goal_execution_proposal();
        let denied = json!({"error":{"code":"PERMISSION_DENIED","message":"scope expired","retryable":false,"side_effect_state":"not_started"}});
        assert_eq!(
            confirm_goal_execution_and_finalize(
                denied.clone(),
                &selection,
                |_| panic!("error prompted"),
                |_| panic!("error finalized")
            )
            .unwrap(),
            denied
        );
        for kind in [
            "connection",
            "grant",
            "validation",
            "data_validation",
            "command_validation",
            "goal",
            "data_workspace",
        ] {
            let (mut value, selection) = goal_execution_proposal();
            value["result"]["kind"] = json!(kind);
            assert_goal_execution_refused(value, &selection);
        }
    }
    fn graph_native_result_fixture(proposal: &Value) -> Value {
        let snapshot = &proposal["snapshot"];
        let scope = &snapshot["scope"];
        json!({"graph_contract_version":1,"run":{"id":proposal["id"],"scope_id":scope["id"],"project_id":scope["project_id"],"task_id":scope["task_id"],"root_grant_id":scope["root_grant_id"],"plan_revision":snapshot["intent"]["expected_plan_revision"],"plan_digest":snapshot["plan"]["digest"],"revision":1,"state":"queued","cancel_requested":false,"task_accepted":false,"created_at":"2026-10-28","updated_at":"2026-10-28"},"ledger_revision":snapshot["intent"]["expected_ledger_revision"].as_u64().unwrap()+2,"task_accepted":false})
    }
    #[test]
    fn actual_core12_generated_graph_proposal_is_reviewed_completely_with_original_private_reference(
    ) {
        // Actual authenticated Unix-frame Core12 propose fixture SHA256
        // 6074f58ca57c370ed789b92c8602c2dc5e37e5cf29963f83ee4e76297362f36a.
        // This callback probe is NOT Core finalization, worker dispatch or an
        // operating-system owner dialog.
        let original: Value = serde_json::from_str(include_str!(
            "../../src/goal-graph-actual-proposal-fixture.json"
        ))
        .unwrap();
        let selection = original["snapshot"]["intent"].clone();
        let snapshot = original["snapshot"].clone();
        let mut pages = Vec::new();
        let result=confirm_goal_graph_and_finalize(json!({"result":original}),&selection,|message|{assert!(message.len()<=16_384);if !message.contains("FINAL native decision"){pages.push(message.rsplit("\n\n").next().unwrap().to_owned());}true},|frame|{assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":original["id"]},"expected_revision":original["revision"],"idempotency_key":format!("proposal:{}",original["id"].as_str().unwrap())}));Ok(json!({"result":graph_native_result_fixture(&original)}))}).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&pages.concat()).unwrap(),
            snapshot
        );
        assert_eq!(result["result"]["run"]["id"], original["id"]);
        let declined = confirm_goal_graph_and_finalize(
            json!({"result":original}),
            &selection,
            |_| false,
            |_| panic!("decline finalized actual proposal"),
        )
        .unwrap();
        assert_eq!(declined["error"]["code"], "PERMISSION_DENIED");
    }
    #[test]
    fn actual_core_node_proposal_binds_real_capture_origin_and_complete_private_owner_decision() {
        // Actual Core Work/owned-stop/capture/propose fixture8fe6. This tests
        // Native callbacks only, not an OS dialog or actual Owner finalization.
        let proposal: Value = serde_json::from_str(include_str!(
            "../../src/goal-graph-actual-node-proposal-fixture.json"
        ))
        .unwrap();
        let selection = proposal["snapshot"]["intent"].clone();
        let revision = proposal["snapshot"]["expected_run_revision"]
            .as_u64()
            .unwrap();
        let expected = proposal["snapshot"].clone();
        let mut pages = Vec::new();
        let response=confirm_goal_node_and_finalize(json!({"result":proposal}),&selection,revision,|message|{assert!(message.len()<=16_384);if !message.contains("FINAL native decision"){pages.push(message.rsplit("\n\n").next().unwrap().to_owned());}true},|frame|{assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":proposal["id"]},"expected_revision":proposal["revision"],"idempotency_key":format!("proposal:{}",proposal["id"].as_str().unwrap())}));Ok(json!({"result":{"graph_contract_version":1,"approval_id":proposal["id"],"run_id":selection["run_id"],"node_id":selection["node_id"],"plan_revision":selection["expected_plan_revision"],"decision":"accepted","owner_decision_id":"callback-only-not-Core-receipt","run_revision":revision+1,"task_accepted":false}}))}).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&pages.concat()).unwrap(),
            expected
        );
        assert_eq!(response["result"]["approval_id"], proposal["id"]);
        let denied = confirm_goal_node_rejection_and_decline(
            json!({"result":proposal}),
            &selection,
            revision,
            |_| false,
            |_| panic!("Cancel wrote a rejection"),
        )
        .unwrap();
        assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
    }
    #[test]
    fn actual_integrity_validator_observation_roundtrips_every_native_review_byte() {
        // Actual Core packet, including nonempty validation_refs. Callbacks
        // exercise the host bridge only; no OS dialog or Core write runs here.
        let packet: Value = serde_json::from_str(include_str!(
            "../../src/goal-graph-actual-integrity-task-fixture.json"
        ))
        .unwrap();
        let proposal = &packet["owner_proposal"];
        let selection = proposal["snapshot"]["intent"].clone();
        let revision = proposal["snapshot"]["expected_run_revision"]
            .as_u64()
            .unwrap();
        let expected = proposal["snapshot"].clone();
        let validation = &expected["validation_refs"][0];
        assert!(!expected["validation_refs"].as_array().unwrap().is_empty());
        assert_eq!(validation["scope"], "artifact_integrity_only");
        assert_eq!(validation["correctness"], "not_established");
        assert_eq!(validation["task_acceptance"], "not_established");
        assert_eq!(validation["stop_confirmed"], true);
        assert_eq!(validation["io_completion"], "worker_joined");
        assert!(validation["observation"]["goal_io"].is_object());
        let mut pages = Vec::new();
        let writes = Cell::new(0);
        let result = confirm_goal_node_and_finalize(
            json!({"result":proposal}),
            &selection,
            revision,
            |message| {
                assert!(message.len() <= 16_384);
                if !message.contains("FINAL native decision") {
                    pages.push(message.rsplit("\n\n").next().unwrap().to_owned());
                }
                true
            },
            |frame| {
                writes.set(writes.get() + 1);
                assert_eq!(
                    frame,
                    json!({"method":"approvals.finalize","params":{"proposal_id":proposal["id"]},"expected_revision":proposal["revision"],"idempotency_key":format!("proposal:{}",proposal["id"].as_str().unwrap())})
                );
                // The preserved matching actual first decision is returned
                // by this callback; this callback is not a new Core run.
                Ok(json!({"result":packet["first_decision"]}))
            },
        )
        .unwrap();
        assert_eq!(writes.get(), 1);
        let reviewed: Value = serde_json::from_str(&pages.concat()).unwrap();
        assert_eq!(reviewed, expected);
        assert_eq!(
            reviewed["validation_refs"][0]["observation"],
            validation["observation"]
        );
        assert_eq!(result["result"]["approval_id"], proposal["id"]);
        assert_eq!(result["result"], packet["first_decision"]);
    }

    #[test]
    fn actual_integrity_native_cancel_on_each_page_and_final_never_finalizes_or_rejects() {
        let packet: Value = serde_json::from_str(include_str!(
            "../../src/goal-graph-actual-integrity-task-fixture.json"
        ))
        .unwrap();
        let proposal = &packet["owner_proposal"];
        let selection = &proposal["snapshot"]["intent"];
        let revision = proposal["snapshot"]["expected_run_revision"]
            .as_u64()
            .unwrap();
        let prompt_count = graph_review_pages(&proposal["snapshot"]).unwrap().len() + 1;
        for explicit_rejection in [false, true] {
            for cancel_at in 0..prompt_count {
                let prompts = Cell::new(0);
                let writes = Cell::new(0);
                let confirm = |_message: &str| {
                    let current = prompts.get();
                    prompts.set(current + 1);
                    current != cancel_at
                };
                let finalize = |_frame: Value| -> Result<Value, String> {
                    writes.set(writes.get() + 1);
                    panic!("Cancelled native review wrote a decision")
                };
                let result = if explicit_rejection {
                    confirm_goal_node_rejection_and_decline(
                        json!({"result":proposal}),
                        selection,
                        revision,
                        confirm,
                        finalize,
                    )
                } else {
                    confirm_goal_node_and_finalize(
                        json!({"result":proposal}),
                        selection,
                        revision,
                        confirm,
                        finalize,
                    )
                }
                .unwrap();
                assert_eq!(prompts.get(), cancel_at + 1);
                assert_eq!(writes.get(), 0);
                assert_eq!(result["error"]["code"], "PERMISSION_DENIED");
                assert_eq!(result["error"]["side_effect_state"], "not_started");
                assert!(result.get("result").is_none());
            }
        }
    }

    #[test]
    fn actual_integrity_missing_observation_or_unjoined_pass_never_opens_native_review() {
        let packet: Value = serde_json::from_str(include_str!(
            "../../src/goal-graph-actual-integrity-task-fixture.json"
        ))
        .unwrap();
        let original = &packet["owner_proposal"];
        let selection = &original["snapshot"]["intent"];
        let revision = original["snapshot"]["expected_run_revision"]
            .as_u64()
            .unwrap();
        for mode in [
            "missing",
            "null",
            "not_object",
            "missing_goal_io",
            "not_stopped",
            "not_joined",
        ] {
            let mut proposal = original.clone();
            let validation = &mut proposal["snapshot"]["validation_refs"][0];
            match mode {
                "missing" => {
                    validation.as_object_mut().unwrap().remove("observation");
                }
                "null" => validation["observation"] = Value::Null,
                "not_object" => validation["observation"] = json!("opaque-details-only"),
                "missing_goal_io" => {
                    validation["observation"]
                        .as_object_mut()
                        .unwrap()
                        .remove("goal_io");
                }
                "not_stopped" => validation["stop_confirmed"] = json!(false),
                "not_joined" => validation["io_completion"] = json!("not_started"),
                _ => unreachable!(),
            }
            let prompts = Cell::new(0);
            let writes = Cell::new(0);
            let result = confirm_goal_node_and_finalize(
                json!({"result":proposal}),
                selection,
                revision,
                |_| {
                    prompts.set(prompts.get() + 1);
                    true
                },
                |_| {
                    writes.set(writes.get() + 1);
                    panic!("Invalid receipt finalized")
                },
            )
            .unwrap();
            assert_eq!(prompts.get(), 0, "{mode}");
            assert_eq!(writes.get(), 0, "{mode}");
            assert_eq!(
                result["error"]["side_effect_state"], "not_started",
                "{mode}"
            );
        }
    }

    #[test]
    fn actual_data_and_command_native_review_preserves_complete_observations_and_private_receipts()
    {
        // Real Core packets are transported unchanged. Callback execution is
        // not a fresh Core finalization and is not an actual macOS dialog.
        for (raw, scope, correctness) in [
            (
                include_str!("../../src/goal-graph-actual-data-fixture.json"),
                "data_contract_only",
                "approved_schema_ranges_metadata_only",
            ),
            (
                include_str!("../../src/goal-graph-actual-command-fixture.json"),
                "approved_deterministic_command_only",
                "approved_fixed_command_observations_only",
            ),
        ] {
            let packet: Value = serde_json::from_str(raw).unwrap();
            let proposal = &packet["owner_proposal"];
            let expected = &proposal["snapshot"];
            let selection = &expected["intent"];
            let revision = expected["expected_run_revision"].as_u64().unwrap();
            let validation = &expected["validation_refs"][0];
            assert!(!expected["validation_refs"].as_array().unwrap().is_empty());
            assert_eq!(validation["scope"], scope);
            assert_eq!(validation["correctness"], correctness);
            assert_eq!(validation["task_acceptance"], "not_established");
            assert_eq!(validation["stop_confirmed"], true);
            assert_eq!(validation["io_completion"], "worker_joined");
            assert!(validation["observation"]["goal_io"].is_object());
            let mut pages = Vec::new();
            let writes = Cell::new(0);
            let result = confirm_goal_node_and_finalize(
                json!({"result":proposal}), selection, revision,
                |message| {
                    assert!(message.len() <= 16_384);
                    if !message.contains("FINAL native decision") {
                        pages.push(message.rsplit("\n\n").next().unwrap().to_owned());
                    }
                    true
                },
                |frame| {
                    writes.set(writes.get() + 1);
                    assert_eq!(
                        frame,
                        json!({"method":"approvals.finalize","params":{"proposal_id":proposal["id"]},"expected_revision":proposal["revision"],"idempotency_key":format!("proposal:{}",proposal["id"].as_str().unwrap())})
                    );
                    Ok(json!({"result":packet["first_decision"]}))
                },
            ).unwrap();
            assert_eq!(writes.get(), 1);
            let reviewed: Value = serde_json::from_str(&pages.concat()).unwrap();
            assert_eq!(&reviewed, expected);
            assert_eq!(
                reviewed["validation_refs"][0]["observation"],
                validation["observation"]
            );
            assert_eq!(result["result"], packet["first_decision"]);
            let denied = confirm_goal_node_rejection_and_decline(
                json!({"result":proposal}),
                selection,
                revision,
                |_| false,
                |_| panic!("Cancel wrote a private rejection"),
            )
            .unwrap();
            assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(denied["error"]["side_effect_state"], "not_started");
            assert!(denied.get("result").is_none());
        }
    }

    fn graph_native_proposal_fixture() -> (Value, Value) {
        let (mut response, selection) = goal_execution_proposal();
        response["result"]["kind"] = json!("goal_graph_execution");
        let snapshot = &mut response["result"]["snapshot"];
        snapshot["scope"]["outputs"] = json!({"artifact-1":"output:artifact-1"});
        snapshot["scope"]["rules"] = json!({"rule-1":"d".repeat(64)});
        snapshot["plan"]["state"] = json!("validated_proposal");
        snapshot["graph_contract_version"] = json!(1);
        snapshot["execution"] = json!("goal_graph_v1_existing_workspace");
        snapshot["definition_reuse"] = json!([{"rule_id":"rule-1","source":{"kind":"integrity","policy_id":"policy-1","revision":2},"definition_digest":"d".repeat(64),"definition":{"complete":"definition"},"allowed_actions":["artifact_integrity_only"],"artifact_ids":["artifact-1"],"goal_acceptance":false}]);
        snapshot["subject_rebinding"] = json!({"mode":"this_run_current_plan_owned_producer_only","project_id":"project-1","workspace_id":"workspace-1","root_grant_id":"grant-1","artifact_ids":["artifact-1"],"requires_current_scope_and_inputs":true,"requires_owned_stop_and_capture":true,"requires_current_definition_digest":true,"allows_legacy_candidate_backfill":false,"allows_old_policy_execution_reuse":false,"allows_new_workspace":false});
        snapshot["budgets"] = json!({"root":snapshot["scope"]["root_budget"],"project":snapshot["scope"]["project_budget"],"usage":{"root":{"attempts":1,"tokens":null},"project":{"attempts":1,"tokens":null}}});
        snapshot["io_limits"] = json!({"max_total_artifact_bytes":16_777_216,"max_artifact_refs":64,"worker_within_attempt_runtime_reservation":true,"cancel_requires_actual_join":true,"timeout_without_join_is_unknown":true});
        (response, selection)
    }
    #[test]
    fn graph_fixed_native_snapshot_checks_full_scope_and_new_authority_before_any_prompt() {
        let (proposal, selection) = graph_native_proposal_fixture();
        let expected = proposal["result"]["snapshot"].clone();
        let mut pages = Vec::new();
        let result=confirm_goal_graph_and_finalize(proposal.clone(),&selection,|message|{if !message.contains("FINAL native decision"){pages.push(message.rsplit("\n\n").next().unwrap().to_owned());}true},|command|{assert_eq!(command,json!({"method":"approvals.finalize","params":{"proposal_id":"execution-proposal"},"expected_revision":4,"idempotency_key":"proposal:execution-proposal"}));Ok(json!({"result":graph_native_result_fixture(&proposal["result"])}))}).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&pages.concat()).unwrap(),
            expected
        );
        assert_eq!(result["result"]["run"]["id"], proposal["result"]["id"]);
        for pointer in [
            "/intent/scope_id",
            "/scope/root_grant_revision",
            "/existing_connection/identity_ref",
            "/definition_reuse/0/goal_acceptance",
            "/definition_reuse/0/allowed_actions/0",
            "/subject_rebinding/allows_new_workspace",
            "/subject_rebinding/requires_owned_stop_and_capture",
            "/enforcement/output_quota",
            "/io_limits/max_artifact_refs",
            "/budgets/root/attempts",
        ] {
            let mut changed = proposal.clone();
            let target = changed["result"]["snapshot"].pointer_mut(pointer).unwrap();
            *target = match target {
                Value::Bool(value) => json!(!*value),
                Value::Number(_) => json!(999),
                _ => json!("foreign-authority"),
            };
            let refused = confirm_goal_graph_and_finalize(
                changed,
                &selection,
                |_| panic!("foreign graph authority prompted"),
                |_| panic!("foreign graph authority finalized"),
            )
            .unwrap();
            assert_eq!(refused["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
    }
    #[test]
    fn graph_postfinalize_wrong_run_id_is_unknown_instead_of_a_new_execution_receipt() {
        let (proposal, selection) = graph_native_proposal_fixture();
        let mut receipt = graph_native_result_fixture(&proposal["result"]);
        receipt["run"]["id"] = json!("another-run");
        let result = confirm_goal_graph_and_finalize(
            proposal,
            &selection,
            |_| true,
            |_| Ok(json!({"result":receipt})),
        )
        .unwrap();
        assert_eq!(result["error"]["code"], "OUTCOME_UNKNOWN");
        assert_eq!(result["error"]["side_effect_state"], "unknown");
        assert!(result.get("result").is_none());
    }
    fn graph_node_proposal_fixture() -> (Value, Value) {
        let selection = json!({"run_id":"run-1","node_id":"owner-1","expected_plan_revision":3,"expected_ledger_revision":17});
        let workspace = json!({"canonical_root":"/generated/workspace","device":1,"inode":2,"kind":{"kind":"directory"}});
        let reference = json!({"candidate_id":"candidate-1","artifact_id":"artifact-1","contract_id":"output:artifact-1","producer_node_id":"work-1","producer_attempt_id":"attempt-1","sha256":"a".repeat(64),"bytes":12,"relative_path":"outputs/report.txt","root":workspace,"file_pin":{"device":1,"inode":3,"bytes":12,"uid":1000,"gid":1000,"mode":33152,"mtime":1,"mtime_nsec":0,"ctime":1,"ctime_nsec":0},"writer_epoch":12});
        let snapshot = json!({"graph_contract_version":1,"intent":selection,"run_binding":{"run_id":"run-1","scope_id":"scope-1","task_id":"task-1","project_id":"project-1","root_grant_id":"grant-1","plan_revision":3,"plan_digest":"b".repeat(64),"scope_digest":"c".repeat(64),"spec_revision":1,"input_revision":"input-1","workspace_id":"workspace-1","workspace":workspace,"capability_digest":"d".repeat(64)},"node":{"id":"owner-1","kind":"owner_approval","goal":"Review exact output","workspace_id":"workspace-1","executor":{"kind":"owner","rule_id":"owner-rule"}},"criterion":{"rule_id":"owner-rule","criterion_text":"Compare the complete report with the approved requirement","criterion_digest":"e".repeat(64),"artifact_ids":["artifact-1"]},"candidate_refs":[reference],"validation_refs":[],"input_bindings":[],"capability_digest":"d".repeat(64),"expected_run_revision":9,"expected_ledger_revision":17});
        let mut snapshot = snapshot;
        snapshot["candidate_receipts"] = json!([{"id":"candidate-1","graph_contract_version":1,"run_id":"run-1","scope_id":"scope-1","plan_revision":3,"plan_digest":"b".repeat(64),"node_id":"work-1","attempt_id":"attempt-1","session_id":"session-1","task_id":"task-1","spec_revision":1,"input_revision":"input-1","workspace_id":"workspace-1","capability_digest":"d".repeat(64),"consumed_inputs":[],"artifacts":snapshot["candidate_refs"],"stop_receipt_sequence":11,"capture_job_id":"capture-1","capture_receipt_sequence":12,"created_at":"2026-10-28","source":"baton_goal_evidence","integrity":"verified","task_acceptance":"not_established"}]);
        (
            json!({"result":{"id":"owner-proposal","kind":"goal_node_acceptance","revision":2,"snapshot":snapshot}}),
            selection,
        )
    }
    #[test]
    fn owner_fixed_native_accept_and_reject_bind_exact_refs_and_separate_private_actions() {
        let (proposal, selection) = graph_node_proposal_fixture();
        confirm_goal_node_and_finalize(proposal.clone(),&selection,9,|message|{assert!(message.contains("APPROVE"));true},|frame|{assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":"owner-proposal"},"expected_revision":2,"idempotency_key":"proposal:owner-proposal"}));Ok(json!({"result":{"graph_contract_version":1,"approval_id":"owner-proposal","run_id":"run-1","node_id":"owner-1","plan_revision":3,"decision":"accepted","owner_decision_id":"decision-1","run_revision":10,"task_accepted":false}}))}).unwrap();
        confirm_goal_node_rejection_and_decline(proposal.clone(),&selection,9,|message|{assert!(message.contains("REJECT"));true},|frame|{assert_eq!(frame,json!({"method":"approvals.decline","params":{"proposal_id":"owner-proposal"},"expected_revision":2,"idempotency_key":"proposal-decline:owner-proposal"}));Ok(json!({"result":{"graph_contract_version":1,"approval_id":"owner-proposal","run_id":"run-1","node_id":"owner-1","plan_revision":3,"decision":"rejected","owner_decision_id":"decision-1","run_revision":10,"task_accepted":false}}))}).unwrap();
        let decline = confirm_goal_node_rejection_and_decline(
            proposal,
            &selection,
            9,
            |_| false,
            |_| panic!("Cancel created rejection"),
        )
        .unwrap();
        assert_eq!(decline["error"]["code"], "PERMISSION_DENIED");
    }
    #[test]
    fn owner_postfinalize_unbound_success_is_unknown_and_never_a_not_started_receipt() {
        let (proposal, selection) = graph_node_proposal_fixture();
        let result=confirm_goal_node_and_finalize(proposal,&selection,9,|_|true,|_|Ok(json!({"result":{"graph_contract_version":1,"approval_id":"another-proposal","run_id":"run-1","node_id":"owner-1","plan_revision":3,"decision":"accepted","owner_decision_id":"other-decision","run_revision":10,"task_accepted":true}}))).unwrap();
        assert_eq!(result["error"]["code"], "OUTCOME_UNKNOWN");
        assert_eq!(result["error"]["side_effect_state"], "unknown");
        assert!(result.get("result").is_none());
    }
    #[test]
    fn owner_foreign_snapshot_cas_input_artifact_and_scope_are_refused_without_prompt() {
        let (proposal, selection) = graph_node_proposal_fixture();
        for pointer in [
            "/intent/node_id",
            "/run_binding/run_id",
            "/run_binding/plan_revision",
            "/run_binding/workspace_id",
            "/capability_digest",
            "/expected_run_revision",
            "/expected_ledger_revision",
            "/criterion/rule_id",
            "/criterion/artifact_ids/0",
            "/candidate_refs/0/producer_attempt_id",
            "/candidate_refs/0/root/inode",
            "/candidate_refs/0/relative_path",
            "/candidate_refs/0/file_pin/bytes",
            "/candidate_refs/0/sha256",
            "/candidate_receipts/0/input_revision",
            "/candidate_receipts/0/plan_digest",
            "/candidate_receipts/0/stop_receipt_sequence",
            "/candidate_receipts/0/capture_receipt_sequence",
            "/candidate_receipts/0/artifacts/0/sha256",
            "/candidate_receipts/0/source",
        ] {
            let mut changed = proposal.clone();
            let value = changed["result"]["snapshot"].pointer_mut(pointer).unwrap();
            *value = if value.is_number() {
                json!(999)
            } else if pointer.ends_with("sha256") || pointer.ends_with("plan_digest") {
                json!("f".repeat(64))
            } else if pointer.ends_with("producer_attempt_id")
                || pointer.ends_with("input_revision")
            {
                json!("foreign-valid-reference")
            } else {
                json!("../foreign")
            };
            let result = confirm_goal_node_and_finalize(
                changed,
                &selection,
                9,
                |_| panic!("foreign Owner snapshot prompted"),
                |_| panic!("foreign Owner snapshot finalized"),
            )
            .unwrap();
            assert_eq!(result["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
    }
    fn factory_node_fixture() -> (Value, Value) {
        let (mut p, selection) = graph_node_proposal_fixture();
        let budget = json!({"attempts":1,"parallel":1,"runtime_ms":1000,"output_bytes":1024,"children":1,"reworks":0,"tokens":null,"cost_microunits":null});
        let policy = json!({"max_nodes":2,"max_runs_per_task":1,"max_total_runs":2,"root_budget":budget,"project_budget":budget,"require_owner_acceptance":true});
        let origin = json!({"factory_scope_id":"factory-scope","factory_scope_digest":"f".repeat(64),"factory_run_id":"factory-run","factory_root_task_id":"factory-root","parent_task_id":"factory-root","ancestors":["task-1","factory-root"],"original_native_approval_id":"factory-scope","root_grant_id":"grant-1","root_grant_revision":2,
          "initial_plan":{"id":"saved-plan","scope_id":"factory-scope","run_id":"factory-run","task_id":"task-1","revision":3,"plan_digest":"b".repeat(64),"raw_sha256":"a".repeat(64),"receipt_sequence":5},
          "execution_binding":{"schema_version":1,"authority_kind":"factory_child_goal_execution_v1","policy":policy,"planning_policy_digest":"c".repeat(64),"root_grant_id":"grant-1","root_grant_revision":2,"original_max_children":1,"original_max_depth":1,"graph_contract_version":1,"definition_digest":"e".repeat(64),"new_workspace_authorized":false}});
        p["result"]["snapshot"]["run_binding"]["factory_origin"] = origin;
        p["result"]["snapshot"]["criterion"]["rule_id"] = json!("factory-child-owner-review");
        p["result"]["snapshot"]["node"]["executor"]["rule_id"] =
            json!("factory-child-owner-review");
        (p, selection)
    }
    #[test]
    fn factory_owner_complete_origin_candidate_criterion_and_initial_ref_are_all_paged() {
        let (mut p, selection) = factory_node_fixture();
        p["result"]["snapshot"]["criterion"]["criterion_text"] = json!("完整条件😀".repeat(800));
        let expected = serde_json::to_string(&p["result"]["snapshot"]).unwrap();
        let mut pages = Vec::new();
        let calls = Cell::new(0);
        let result=confirm_goal_node_and_finalize(p,&selection,9,|message|{
            if !message.contains("FINAL native decision") {pages.push(message.rsplit("\n\n").next().unwrap().to_owned());}
            true
        },|frame|{calls.set(calls.get()+1);assert_eq!(frame["params"]["proposal_id"],"owner-proposal");Ok(json!({"result":{"graph_contract_version":1,"approval_id":"owner-proposal","run_id":"run-1","node_id":"owner-1","plan_revision":3,"decision":"accepted","owner_decision_id":"decision","run_revision":10,"task_accepted":false}}))}).unwrap();
        assert!(pages.len() > 1);
        assert_eq!(pages.concat(), expected);
        assert_eq!(calls.get(), 1);
        assert_eq!(result["result"]["task_accepted"], false);
    }
    #[test]
    fn factory_owner_missing_null_cross_scope_or_malformed_origin_never_prompts() {
        let (p, selection) = factory_node_fixture();
        for pointer in [
            "/factory_scope_id",
            "/original_native_approval_id",
            "/root_grant_id",
            "/root_grant_revision",
            "/initial_plan/scope_id",
            "/initial_plan/run_id",
            "/initial_plan/task_id",
            "/initial_plan/plan_digest",
            "/initial_plan/raw_sha256",
            "/initial_plan/receipt_sequence",
            "/execution_binding/root_grant_revision",
            "/execution_binding/authority_kind",
            "/execution_binding/planning_policy_digest",
            "/execution_binding/policy/max_runs_per_task",
            "/execution_binding/policy/require_owner_acceptance",
            "/execution_binding/new_workspace_authorized",
            "/ancestors/0",
            "/parent_task_id",
        ] {
            let mut bad = p.clone();
            *bad["result"]["snapshot"]["run_binding"]["factory_origin"]
                .pointer_mut(pointer)
                .unwrap() = json!("bad");
            let reply = confirm_goal_node_and_finalize(
                bad,
                &selection,
                9,
                |_| panic!("invalid origin prompted"),
                |_| panic!("invalid origin finalized"),
            )
            .unwrap();
            assert_eq!(
                reply["error"]["code"], "INVALID_APPROVAL_PROPOSAL",
                "{pointer}"
            );
        }
        for absent in [true, false] {
            let mut bad = p.clone();
            let b = &mut bad["result"]["snapshot"]["run_binding"];
            if absent {
                b.as_object_mut().unwrap().remove("factory_origin");
            } else {
                b["factory_origin"] = Value::Null;
            }
            assert!(!graph_node_snapshot_matches(
                &bad["result"]["snapshot"],
                &selection,
                9
            ));
        }
        let mut legacy = p;
        legacy["result"]["snapshot"]["criterion"]["rule_id"] = json!("goal-owner-review");
        legacy["result"]["snapshot"]["node"]["executor"]["rule_id"] = json!("goal-owner-review");
        assert!(!graph_node_snapshot_matches(
            &legacy["result"]["snapshot"],
            &selection,
            9
        ));
    }
    #[test]
    fn factory_owner_root_lineage_and_saved_initial_ref_stay_distinct_from_current_plan() {
        let (p, _) = factory_node_fixture();
        let b = &p["result"]["snapshot"]["run_binding"];
        let mut origin = b["factory_origin"].clone();
        assert!(factory_origin_matches(
            &origin,
            &b["task_id"],
            &b["root_grant_id"],
            &json!(4),
            &json!("9".repeat(64))
        ));
        origin["ancestors"] = json!(["task-1"]);
        origin["factory_root_task_id"] = json!("task-1");
        origin["parent_task_id"] = Value::Null;
        assert!(factory_origin_matches(
            &origin,
            &b["task_id"],
            &b["root_grant_id"],
            &b["plan_revision"],
            &b["plan_digest"]
        ));
        origin["ancestors"] = json!(["task-1", "task-1"]);
        assert!(!factory_origin_matches(
            &origin,
            &b["task_id"],
            &b["root_grant_id"],
            &b["plan_revision"],
            &b["plan_digest"]
        ));
    }
    #[test]
    fn factory_owner_cancel_every_page_and_final_is_zero_decision_for_approve_and_reject() {
        let (mut p, selection) = factory_node_fixture();
        p["result"]["snapshot"]["criterion"]["criterion_text"] = json!("中".repeat(4000));
        let count = graph_review_pages(&p["result"]["snapshot"]).unwrap().len();
        for decline in 0..=count {
            for reject in [true, false] {
                let seen = Cell::new(0);
                let confirm = |_: &str| {
                    let n = seen.get();
                    seen.set(n + 1);
                    n != decline
                };
                let reply = if reject {
                    confirm_goal_node_rejection_and_decline(
                        p.clone(),
                        &selection,
                        9,
                        confirm,
                        |_| panic!("cancel declined"),
                    )
                } else {
                    confirm_goal_node_and_finalize(p.clone(), &selection, 9, confirm, |_| {
                        panic!("cancel finalized")
                    })
                }
                .unwrap();
                assert_eq!(reply["error"]["code"], "PERMISSION_DENIED");
            }
        }
    }
    #[test]
    fn legacy_owner_origin_omission_preserves_bytes_but_explicit_null_does_not_upgrade() {
        let (p, selection) = graph_node_proposal_fixture();
        let original = serde_json::to_vec(&p).unwrap();
        assert!(graph_node_snapshot_matches(
            &p["result"]["snapshot"],
            &selection,
            9
        ));
        assert_eq!(serde_json::to_vec(&p).unwrap(), original);
        let mut bad = p;
        bad["result"]["snapshot"]["run_binding"]["factory_origin"] = Value::Null;
        assert!(!graph_node_snapshot_matches(
            &bad["result"]["snapshot"],
            &selection,
            9
        ));
    }
    fn factory_view_fixture() -> Value {
        let (p, _) = factory_node_fixture();
        let origin = &p["result"]["snapshot"]["run_binding"]["factory_origin"];
        let run = json!({"id":"run-1","scope_id":"derived-scope","project_id":"project-1","task_id":"task-1","root_grant_id":"grant-1","plan_revision":3,"plan_digest":"b".repeat(64),"revision":9,"state":"running","cancel_requested":false,"task_accepted":false,"created_at":"2026-10-29","updated_at":"2026-10-29"});
        json!({"result":{"summary":{"authority_kind":"factory_child_goal_execution_v1","factory_scope_id":"factory-scope","factory_run_id":"factory-run","factory_root_task_id":"factory-root","parent_task_id":"factory-root","task_id":"task-1","plan":origin["initial_plan"],"execution_policy_digest":"e".repeat(64),"goal":{"graph_contract_version":1,"run":run,"ledger_revision":17,"task_accepted":false}},"origin":origin,"details":{"graph_contract_version":1,"run":run,"nodes":[],"candidates":[],"validations":[],"owner_decisions":[],"ledger_revision":17,"task_accepted":false,"task_acceptance":null}},"revision":17,"warnings":[]})
    }
    #[test]
    fn factory_get_preserves_full_mandatory_server_origin_and_distinct_history_without_minting() {
        let response = factory_view_fixture();
        let expected = serde_json::to_vec(&response).unwrap();
        let returned =
            check_factory_child_goal_view(response, "factory-scope", "task-1", Some("run-1"))
                .unwrap();
        assert_eq!(serde_json::to_vec(&returned).unwrap(), expected);
        let unknown = json!({"error":{"code":"OUTCOME_UNKNOWN","message":"reconcile","retryable":false,"side_effect_state":"unknown"}});
        assert_eq!(
            check_factory_child_goal_view(unknown.clone(), "factory-scope", "task-1", None)
                .unwrap(),
            unknown
        );
    }
    #[test]
    fn factory_get_missing_foreign_scope_task_origin_or_authority_cannot_fall_back_to_legacy() {
        for pointer in [
            "/origin",
            "/origin/factory_scope_id",
            "/origin/initial_plan/task_id",
            "/origin/ancestors",
            "/summary/authority_kind",
            "/summary/factory_scope_id",
            "/summary/goal/run/id",
            "/details/run/plan_digest",
        ] {
            let mut response = factory_view_fixture();
            *response["result"].pointer_mut(pointer).unwrap() = Value::Null;
            let result =
                check_factory_child_goal_view(response, "factory-scope", "task-1", Some("run-1"))
                    .unwrap();
            assert_eq!(
                result["error"]["code"], "INVALID_CORE_RESPONSE",
                "{pointer}"
            );
        }
        let mut response = factory_view_fixture();
        response["result"].as_object_mut().unwrap().remove("origin");
        assert!(
            check_factory_child_goal_view(response, "factory-scope", "task-1", None)
                .unwrap()
                .get("error")
                .is_some()
        );
        assert!(
            check_factory_child_goal_view(factory_view_fixture(), "foreign", "task-1", None)
                .unwrap()
                .get("error")
                .is_some()
        );
        assert!(check_factory_child_goal_view(
            factory_view_fixture(),
            "factory-scope",
            "foreign",
            None
        )
        .unwrap()
        .get("error")
        .is_some());
    }
}

#[cfg(test)]
mod graph_review_tests {
    use super::*;
    use std::cell::Cell;
    fn graph_proposal(kind: GraphApprovalKind) -> Value {
        json!({"result":{"id":"graph-proposal","revision":7,"kind":kind.kind(),"snapshot":{"nested":{"retained":true},"text":"完整😀".repeat(5000)}}})
    }
    #[test]
    fn graph_private_finalize_only_after_every_page_and_final_confirmation() {
        for kind in [
            GraphApprovalKind::Execution,
            GraphApprovalKind::NodeAcceptance,
        ] {
            let response = graph_proposal(kind);
            let expected = response["result"]["snapshot"].clone();
            let mut payloads = Vec::new();
            let confirmations = Cell::new(0);
            let result=confirm_paged_graph_and_finalize(response,kind,GraphDecision::Approve,|message| {
                assert!(message.len()<=16_384);confirmations.set(confirmations.get()+1);
                if !message.contains("FINAL native decision") {payloads.push(message.rsplit("\n\n").next().unwrap().to_owned());}
                true
            },|command| {
                assert_eq!(command,json!({"method":"approvals.finalize","params":{"proposal_id":"graph-proposal"},"expected_revision":7,"idempotency_key":"proposal:graph-proposal"}));
                Ok(json!({"result":{"receipt":"exact"}}))
            }).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&payloads.concat()).unwrap(),
                expected
            );
            assert_eq!(confirmations.get(), payloads.len() + 1);
            assert_eq!(result["result"]["receipt"], "exact");
        }
    }
    #[test]
    fn graph_cancel_on_any_page_or_final_never_creates_a_decision_or_finalizes() {
        let response = graph_proposal(GraphApprovalKind::NodeAcceptance);
        let page_count = graph_review_pages(&response["result"]["snapshot"])
            .unwrap()
            .len();
        for decline in 0..=page_count {
            let prompted = Cell::new(0);
            let finalized = Cell::new(false);
            let result = confirm_paged_graph_and_finalize(
                response.clone(),
                GraphApprovalKind::NodeAcceptance,
                GraphDecision::Approve,
                |_| {
                    let current = prompted.get();
                    prompted.set(current + 1);
                    current != decline
                },
                |_| {
                    finalized.set(true);
                    Ok(json!({}))
                },
            )
            .unwrap();
            assert!(!finalized.get());
            assert_eq!(prompted.get(), decline + 1);
            assert_eq!(result["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(result["error"]["side_effect_state"], "not_started");
            assert!(result.get("result").is_none());
        }
    }
    #[test]
    fn graph_wrong_kind_bad_reference_and_oversize_fail_before_prompt() {
        let original = graph_proposal(GraphApprovalKind::Execution);
        for value in [
            json!(null),
            json!({"error":null,"result":original["result"]}),
            json!({"result":{"id":"foreign\nreference","revision":1,"kind":"goal_graph_execution","snapshot":{}}}),
            json!({"result":{"id":"valid","revision":1,"kind":"goal_execution","snapshot":{}}}),
            json!({"result":{"id":"valid","revision":1,"kind":"goal_graph_execution","snapshot":{"large":"a".repeat(GRAPH_REVIEW_SNAPSHOT_BYTES)}}}),
        ] {
            let result = confirm_paged_graph_and_finalize(
                value,
                GraphApprovalKind::Execution,
                GraphDecision::Approve,
                |_| panic!("invalid proposal prompted"),
                |_| panic!("invalid proposal finalized"),
            )
            .unwrap();
            assert_eq!(result["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
    }
    #[test]
    fn graph_postfinalize_unknown_or_transport_error_is_never_downgraded_or_retried() {
        let unknown = json!({"error":{"code":"OUTCOME_UNKNOWN","message":"reconcile","retryable":false,"side_effect_state":"unknown"}});
        assert_eq!(
            confirm_paged_graph_and_finalize(
                graph_proposal(GraphApprovalKind::Execution),
                GraphApprovalKind::Execution,
                GraphDecision::Approve,
                |_| true,
                |_| Ok(unknown.clone())
            )
            .unwrap(),
            unknown
        );
        assert_eq!(
            confirm_paged_graph_and_finalize(
                graph_proposal(GraphApprovalKind::Execution),
                GraphApprovalKind::Execution,
                GraphDecision::Approve,
                |_| true,
                |_| Err("transport lost after finalize".into())
            )
            .unwrap_err(),
            "transport lost after finalize"
        );
        assert_eq!(
            confirm_paged_graph_and_finalize(
                unknown.clone(),
                GraphApprovalKind::Execution,
                GraphDecision::Approve,
                |_| panic!("Core error prompted"),
                |_| panic!("Core error finalized")
            )
            .unwrap(),
            unknown
        );
    }

    #[test]
    fn explicit_owner_rejection_is_separate_from_cancel_and_graph_execution() {
        let rejected=confirm_paged_graph_and_finalize(graph_proposal(GraphApprovalKind::NodeAcceptance),GraphApprovalKind::NodeAcceptance,GraphDecision::Reject,|message| {assert!(message.contains("REJECT"));true},|command| {
            assert_eq!(command,json!({"method":"approvals.decline","params":{"proposal_id":"graph-proposal"},"expected_revision":7,"idempotency_key":"proposal-decline:graph-proposal"}));
            Ok(json!({"result":{"decision":"rejected"}}))
        }).unwrap();
        assert_eq!(rejected["result"]["decision"], "rejected");
        let invalid = confirm_paged_graph_and_finalize(
            graph_proposal(GraphApprovalKind::Execution),
            GraphApprovalKind::Execution,
            GraphDecision::Reject,
            |_| panic!("execution cannot reject"),
            |_| panic!("execution cannot decline"),
        )
        .unwrap();
        assert_eq!(invalid["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
    }
    #[test]
    fn graph_pages_preserve_complete_values_and_utf8_with_bounded_payloads() {
        let snapshot = json!({"untrusted_text":"审查😀\n\"".repeat(4000),"all_fields":{"null":null,"array":[true,false,1,{"field":"retained"}]},"unknown_future_field":{"not_omitted":"完整"}});
        let pages = graph_review_pages(&snapshot).unwrap();
        assert!(pages.len() > 1);
        assert!(pages
            .iter()
            .all(|page| page.len() <= GRAPH_REVIEW_PAGE_BYTES));
        assert_eq!(
            serde_json::from_str::<Value>(&pages.concat()).unwrap(),
            snapshot
        );
        assert_eq!(pages.concat(), serde_json::to_string(&snapshot).unwrap());
    }
    #[test]
    fn graph_pages_refuse_oversize_or_nonobject_without_truncation() {
        for snapshot in [
            json!(null),
            json!([]),
            json!("not object"),
            json!({"value":"a".repeat(GRAPH_REVIEW_SNAPSHOT_BYTES)}),
        ] {
            assert!(graph_review_pages(&snapshot).is_err());
        }
        let snapshot = json!({"value":"a".repeat(GRAPH_REVIEW_SNAPSHOT_BYTES-12)});
        assert_eq!(
            serde_json::to_string(&snapshot).unwrap().len(),
            GRAPH_REVIEW_SNAPSHOT_BYTES
        );
        assert_eq!(
            graph_review_pages(&snapshot).unwrap().concat(),
            serde_json::to_string(&snapshot).unwrap()
        );
    }
}

#[cfg(test)]
mod factory_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    fn fixture() -> (Value, Value) {
        let budget = json!({"attempts":3,"parallel":1,"runtime_ms":120000,"output_bytes":8388608,"children":1,"reworks":0,"tokens":null,"cost_microunits":null});
        let input = json!({"artifact_id":"input","relative_path":"input.txt","max_bytes":1024,"expected_sha256":null});
        let output = json!({"artifact_id":"output","relative_path":"report.txt","max_bytes":1024,"expected_sha256":null});
        let selection = json!({"root_task_id":"task","expected_task_revision":1,"grant_id":"grant","expected_grant_revision":2,"connection_ids":["connection"],"workspace_ids":["workspace"],"inputs":[input],"outputs":[output],"recipients":[],"max_depth":1,"max_children":1,"max_total_nodes":2,"root_budget":budget,"project_budget":budget,"ttl_ms":300000,"capabilities":{"delegate_task":true,"resume_parent_as_new_attempt":true,"child_planning":false,"child_goal_execution":false,"create_workspace":false}});
        let contract = |requirement: Value| json!({"canonical_root":"/managed/factory","root_device":1,"root_inode":9223372036854775809u64,"requirement":requirement});
        let bindings = json!({"project":{"id":"project","name":"Existing project","identity":{"canonical_root":"/managed/factory","device":1,"inode":9223372036854775809u64,"kind":{"kind":"directory"}},"revision":1,"archived":false,"created_at":"2026-10-28T00:00:00Z","updated_at":"2026-10-28T00:00:00Z"},"root_task":{"id":"task","project_id":"project","revision":1,"spec_revision":1,"goal":"Bounded local Factory","state":"draft","created_at":"2026-10-28T00:00:00Z","updated_at":"2026-10-28T00:00:00Z"},"approved_grant":{"id":"grant","root_grant_id":"grant","parent_id":null,"project_id":"project","revision":2,"revoked":false,"scope":{"connection_ids":["connection"],"workspace_ids":["workspace"],"host_ids":["local"],"recipients":[],"max_children":0,"max_depth":0,"max_attempts":8,"max_concurrency":2,"max_duration_ms":120000}},"connections":[{"id":"connection","revision":2,"executable_sha256":"a".repeat(64),"environment_id":"environment","identity_ref":"identity-unknown","host_id":"local","config_revision":"config","capability_snapshot_id":"capability"}],"workspaces":[{"id":"workspace","project_id":"project","revision":1,"root":"/managed/factory","state":"ready"}],"inputs":[{"contract":contract(input),"sha256":"b".repeat(64),"bytes":3}],"outputs":[contract(output)],"companion":{"executable":"/host/baton","executable_sha256":"c".repeat(64),"argument_template":["factory-mcp","${SESSION_HANDLE_FILE}"],"credential_transport":"private_0600_file_reference","global_daemon_token_available":false},"guarantees":{"filesystem_sandbox":false,"network_sandbox":false,"account_isolation":false,"output_quota":false,"continuous_input_immutability":false,"complete_process_tree_containment":false},"start_contract":{"mode":"single_scope_single_run","root_task_request_digest":"d".repeat(64),"context_continuation":"new_attempt_explicit_handoff_only","implicit_start_on_approval":false,"new_workspace_authority":false}});
        let mut bindings = bindings;
        let identity = json!({"canonical_root":"/managed/factory","device":1,"inode":9223372036854775809u64,"kind":{"kind":"directory"}});
        bindings["workspaces"][0]["identity"] = identity.clone();
        bindings["connections"][0]["protocol_route"] = json!("custom_acp");
        bindings["approved_grant"]["workspace_bindings"] = json!({"workspace":identity});
        bindings["approved_grant"]["connection_bindings"] = json!({"connection":{"protocol_route":"custom_acp","revision":2,"environment_id":"environment","identity_ref":"identity-unknown","host_id":"local","config_revision":"config","executable_sha256":"a".repeat(64),"capability_snapshot_id":"capability"}});
        (
            selection.clone(),
            json!({"result":{"id":"factory-proposal","kind":"factory","revision":3,"snapshot":{"schema_version":1,"selection":selection,"bindings":bindings,"contract_digest":"e".repeat(64)}},"revision":8,"warnings":[]}),
        )
    }
    fn scope_result(proposal: &Value) -> Value {
        let snapshot = &proposal["result"]["snapshot"];
        json!({"result":{"id":"factory-proposal","approval_id":"factory-proposal","project_id":"project","root_task_id":"task","root_grant_id":"grant","root_grant_revision":2,"revision":1,"revoked":false,"expires_at_ms":1793145600000i64,"selection":snapshot["selection"],"bindings":snapshot["bindings"],"contract_digest":snapshot["contract_digest"],"created_at":"2026-10-28T00:00:00Z"},"revision":9,"warnings":[]})
    }
    #[test]
    fn factory_full_u64_snapshot_pages_and_original_private_frame_are_preserved() {
        let (selection, proposal) = fixture();
        let result = scope_result(&proposal);
        let messages = RefCell::new(Vec::new());
        let calls = Cell::new(0);
        let returned=confirm_factory_and_finalize(proposal.clone(),&selection,|message|{messages.borrow_mut().push(message.to_owned());true},|frame|{calls.set(calls.get()+1);assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":"factory-proposal"},"expected_revision":3,"idempotency_key":"proposal:factory-proposal"}));Ok(result.clone())}).unwrap();
        assert_eq!(returned, result);
        assert_eq!(calls.get(), 1);
        assert!(messages.borrow().len() >= 2);
        assert!(messages
            .borrow()
            .iter()
            .any(|m| m.contains("9223372036854775809")));
        assert!(messages
            .borrow()
            .last()
            .unwrap()
            .contains("FINAL independent Factory"));
        assert_eq!(
            graph_review_pages(&proposal["result"]["snapshot"])
                .unwrap()
                .concat(),
            serde_json::to_string(&proposal["result"]["snapshot"]).unwrap()
        );
    }
    #[test]
    fn factory_cancel_each_page_or_final_is_zero_finalize_not_rejection() {
        let (selection, mut proposal) = fixture();
        proposal["result"]["snapshot"]["bindings"]["root_task"]["goal"] =
            json!("委派".repeat(2000));
        let pages = graph_review_pages(&proposal["result"]["snapshot"])
            .unwrap()
            .len();
        assert!(pages > 1);
        for decline in 0..=pages {
            let prompts = Cell::new(0);
            let calls = Cell::new(0);
            let value = confirm_factory_and_finalize(
                proposal.clone(),
                &selection,
                |_| {
                    let index = prompts.get();
                    prompts.set(index + 1);
                    index != decline
                },
                |_| {
                    calls.set(calls.get() + 1);
                    Ok(json!({}))
                },
            )
            .unwrap();
            assert_eq!(value["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(calls.get(), 0);
        }
    }
    #[test]
    fn factory_foreign_task_grant_unsupported_or_companion_authority_never_prompts() {
        let (selection, proposal) = fixture();
        let mut variants = Vec::new();
        for path in [
            "task",
            "grant",
            "workspace",
            "companion",
            "token",
            "start",
            "capability",
        ] {
            let mut p = proposal.clone();
            let b = &mut p["result"]["snapshot"]["bindings"];
            match path {
                "task" => b["root_task"]["id"] = json!("foreign"),
                "grant" => b["approved_grant"]["revision"] = json!(3),
                "workspace" => b["workspaces"][0]["id"] = json!("foreign"),
                "companion" => b["companion"]["argument_template"] = json!(["--different"]),
                "token" => b["companion"]["global_daemon_token_available"] = json!(true),
                "start" => b["start_contract"]["implicit_start_on_approval"] = json!(true),
                _ => {
                    p["result"]["snapshot"]["selection"]["capabilities"]["create_workspace"] =
                        json!(true)
                }
            };
            variants.push(p);
        }
        for p in variants {
            let prompts = Cell::new(0);
            let calls = Cell::new(0);
            let value = confirm_factory_and_finalize(
                p,
                &selection,
                |_| {
                    prompts.set(prompts.get() + 1);
                    true
                },
                |_| {
                    calls.set(calls.get() + 1);
                    Ok(json!({}))
                },
            )
            .unwrap();
            assert_eq!(value["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
            assert_eq!(prompts.get(), 0);
            assert_eq!(calls.get(), 0);
        }
    }
    #[test]
    fn factory_wrong_postfinalize_id_bindings_or_digest_retains_unknown() {
        let (selection, proposal) = fixture();
        for field in ["id", "approval_id", "contract_digest", "bindings"] {
            let mut result = scope_result(&proposal);
            result["result"][field] = json!("foreign");
            let value = confirm_factory_and_finalize(
                proposal.clone(),
                &selection,
                |_| true,
                |_| Ok(result),
            )
            .unwrap();
            assert_eq!(value["error"]["code"], "OUTCOME_UNKNOWN");
            assert_eq!(value["error"]["side_effect_state"], "unknown");
        }
        for malformed in [json!({"error":true}), json!({"error":{"code":"BROKEN"}})] {
            let value = confirm_factory_and_finalize(
                proposal.clone(),
                &selection,
                |_| true,
                |_| Ok(malformed),
            )
            .unwrap();
            assert_eq!(value["error"]["code"], "OUTCOME_UNKNOWN");
            assert_eq!(value["error"]["side_effect_state"], "unknown");
        }
        let value = confirm_factory_and_finalize(
            proposal.clone(),
            &selection,
            |_| true,
            |_| Err("transport reply lost".into()),
        );
        assert_eq!(value.unwrap_err(), "transport reply lost");
    }
    #[test]
    fn factory_kind_and_envelope_cap_are_independent_from_old_kinds() {
        let (selection, proposal) = fixture();
        let mut wrong = proposal.clone();
        wrong["result"]["kind"] = json!("goal_execution");
        let denied = confirm_factory_and_finalize(
            wrong,
            &selection,
            |_| panic!("wrong kind prompt"),
            |_| panic!("wrong kind finalize"),
        )
        .unwrap();
        assert_eq!(denied["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        let mut huge = proposal;
        huge["result"]["snapshot"]["bindings"]["root_task"]["goal"] = json!("a".repeat(1_048_576));
        let denied = confirm_factory_and_finalize(
            huge,
            &selection,
            |_| panic!("oversize prompt"),
            |_| panic!("oversize finalize"),
        )
        .unwrap();
        assert_eq!(denied["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
    }
    #[test]
    fn factory_root_unknown_or_running_is_not_an_initial_new_authority() {
        let (selection, proposal) = fixture();
        for state in ["running", "outcome_unknown", "accepted"] {
            let mut p = proposal.clone();
            p["result"]["snapshot"]["bindings"]["root_task"]["state"] = json!(state);
            let denied = confirm_factory_and_finalize(
                p,
                &selection,
                |_| panic!("unsafe root prompt"),
                |_| panic!("unsafe root finalize"),
            )
            .unwrap();
            assert_eq!(denied["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
    }
    fn planning_fixture() -> (Value, Value) {
        let (mut selection, mut proposal) = fixture();
        let policy = json!({"max_nodes":8,"max_revisions":4,"max_plan_bytes":262144,"outputs":[{"artifact":selection["outputs"][0],"validators":[]}],"writable_prefixes":["report.txt"],"owner_acceptance_criteria":"核对完整报告与计划；planning is not execution 🧭"});
        selection["capabilities"]["child_planning"] = json!(true);
        selection["child_planning_policy"] = policy.clone();
        proposal["result"]["snapshot"]["selection"] = selection.clone();
        proposal["result"]["snapshot"]["bindings"]["child_planning"] = json!({"schema_version":1,"authority_kind":"factory_child_planning_only","policy":policy,"owner_rule_id":"factory-child-owner-review","input_rule_id":"factory-child-input-sha256","validator_definitions":{},"definition_digest":"e".repeat(64),"goal_execution_authorized":false,"new_workspace_authorized":false});
        (selection, proposal)
    }
    #[test]
    fn planning_complete_policy_and_resolved_binding_are_reviewed_without_starting() {
        let (selection, proposal) = planning_fixture();
        let messages = RefCell::new(Vec::new());
        let calls = Cell::new(0);
        let result = scope_result(&proposal);
        let value = confirm_factory_and_finalize(
            proposal.clone(),
            &selection,
            |message| {
                messages.borrow_mut().push(message.to_owned());
                true
            },
            |frame| {
                calls.set(calls.get() + 1);
                assert_eq!(frame["method"], "approvals.finalize");
                assert_eq!(frame["expected_revision"], 3);
                Ok(result.clone())
            },
        )
        .unwrap();
        assert_eq!(value, result);
        assert_eq!(calls.get(), 1);
        assert!(messages
            .borrow()
            .iter()
            .all(|m| m.contains("PLAN STORAGE ONLY")));
        let original = serde_json::to_string(&proposal["result"]["snapshot"]).unwrap();
        assert_eq!(
            graph_review_pages(&proposal["result"]["snapshot"])
                .unwrap()
                .concat(),
            original
        );
        for field in [
            "max_nodes",
            "max_revisions",
            "max_plan_bytes",
            "outputs",
            "writable_prefixes",
            "owner_acceptance_criteria",
            "validator_definitions",
            "definition_digest",
            "goal_execution_authorized",
            "new_workspace_authorized",
        ] {
            assert!(original.contains(field));
        }
        assert!(original.contains("9223372036854775809"));
    }
    #[test]
    fn planning_missing_or_expanded_policy_and_execution_authority_never_prompt() {
        let (selection, proposal) = planning_fixture();
        for variant in [
            "missing-policy",
            "missing-binding",
            "policy-mismatch",
            "max-nodes",
            "max-revisions",
            "max-bytes",
            "boolean-limit",
            "float-limit",
            "foreign-output",
            "wider-path",
            "empty-criteria",
            "unknown-policy-field",
            "wrong-kind",
            "wrong-owner-rule",
            "wrong-input-rule",
            "goal-execution",
            "new-workspace",
            "capability-goal",
            "capability-workspace",
        ] {
            let mut s = selection.clone();
            let mut p = proposal.clone();
            match variant {
                "missing-policy" => {
                    s.as_object_mut().unwrap().remove("child_planning_policy");
                }
                "missing-binding" => {
                    p["result"]["snapshot"]["bindings"]
                        .as_object_mut()
                        .unwrap()
                        .remove("child_planning");
                }
                "policy-mismatch" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]["policy"]["max_nodes"] =
                        json!(7)
                }
                "max-nodes" => s["child_planning_policy"]["max_nodes"] = json!(257),
                "max-revisions" => s["child_planning_policy"]["max_revisions"] = json!(0),
                "max-bytes" => s["child_planning_policy"]["max_plan_bytes"] = json!(262145),
                "boolean-limit" => s["child_planning_policy"]["max_nodes"] = json!(true),
                "float-limit" => s["child_planning_policy"]["max_nodes"] = json!(8.0),
                "foreign-output" => {
                    s["child_planning_policy"]["outputs"][0]["artifact"]["artifact_id"] =
                        json!("foreign")
                }
                "wider-path" => {
                    s["child_planning_policy"]["writable_prefixes"] = json!(["../outside"])
                }
                "empty-criteria" => {
                    s["child_planning_policy"]["owner_acceptance_criteria"] = json!(" \n")
                }
                "unknown-policy-field" => s["child_planning_policy"]["execute"] = json!(true),
                "wrong-kind" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]["authority_kind"] =
                        json!("goal_execution")
                }
                "wrong-owner-rule" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]["owner_rule_id"] =
                        json!("foreign")
                }
                "wrong-input-rule" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]["input_rule_id"] =
                        json!("foreign")
                }
                "goal-execution" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]
                        ["goal_execution_authorized"] = json!(true)
                }
                "new-workspace" => {
                    p["result"]["snapshot"]["bindings"]["child_planning"]
                        ["new_workspace_authorized"] = json!(true)
                }
                "capability-goal" => s["capabilities"]["child_goal_execution"] = json!(true),
                _ => s["capabilities"]["create_workspace"] = json!(true),
            }
            p["result"]["snapshot"]["selection"] = s.clone();
            let denied = confirm_factory_and_finalize(
                p,
                &s,
                |_| panic!("invalid planning prompt {variant}"),
                |_| panic!("invalid planning finalize {variant}"),
            )
            .unwrap();
            assert_eq!(
                denied["error"]["code"], "INVALID_APPROVAL_PROPOSAL",
                "{variant}"
            );
        }
    }
    #[test]
    fn planning_false_legacy_scope_does_not_gain_policy_or_binding() {
        let (selection, proposal) = fixture();
        assert!(factory_snapshot_matches(
            &proposal["result"]["snapshot"],
            &selection
        ));
        let mut s = selection.clone();
        s["child_planning_policy"] = Value::Null;
        let mut p = proposal.clone();
        p["result"]["snapshot"]["selection"] = s.clone();
        assert!(!factory_snapshot_matches(&p["result"]["snapshot"], &s));
        let mut p = proposal.clone();
        p["result"]["snapshot"]["bindings"]["child_planning"] = Value::Null;
        assert!(!factory_snapshot_matches(
            &p["result"]["snapshot"],
            &selection
        ));
        let messages = RefCell::new(Vec::new());
        let result = scope_result(&proposal);
        confirm_factory_and_finalize(
            proposal,
            &selection,
            |message| {
                messages.borrow_mut().push(message.to_owned());
                true
            },
            |_| Ok(result),
        )
        .unwrap();
        assert!(messages
            .borrow()
            .iter()
            .all(|m| m.contains("No child planning/Goal execution/workspace creation")));
    }
    #[test]
    fn planning_cancel_every_complete_page_and_final_is_zero_finalize() {
        let (mut selection, mut proposal) = planning_fixture();
        selection["child_planning_policy"]["owner_acceptance_criteria"] =
            json!("中文🧭".repeat(1000));
        proposal["result"]["snapshot"]["selection"] = selection.clone();
        proposal["result"]["snapshot"]["bindings"]["child_planning"]["policy"] =
            selection["child_planning_policy"].clone();
        let pages = graph_review_pages(&proposal["result"]["snapshot"]).unwrap();
        assert!(pages.len() > 1);
        for decline in 0..=pages.len() {
            let prompts = Cell::new(0);
            let denied = confirm_factory_and_finalize(
                proposal.clone(),
                &selection,
                |message| {
                    assert!(message.len() <= 16384);
                    let i = prompts.get();
                    prompts.set(i + 1);
                    i != decline
                },
                |_| panic!("cancel must never finalize"),
            )
            .unwrap();
            assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(prompts.get(), decline + 1);
        }
    }
    #[test]
    fn planning_foreign_final_receipt_retains_unknown_and_never_replays() {
        let (selection, proposal) = planning_fixture();
        let mut result = scope_result(&proposal);
        result["result"]["bindings"]["child_planning"]["policy"]["max_nodes"] = json!(9);
        let count = Cell::new(0);
        let reply = confirm_factory_and_finalize(
            proposal,
            &selection,
            |_| true,
            |_| {
                count.set(count.get() + 1);
                Ok(result)
            },
        )
        .unwrap();
        assert_eq!(count.get(), 1);
        assert_eq!(reply["error"]["code"], "OUTCOME_UNKNOWN");
        assert_eq!(reply["error"]["side_effect_state"], "unknown");
    }
    #[test]
    fn planning_validator_references_are_complete_exact_and_not_run_receipts() {
        let (mut selection, mut proposal) = planning_fixture();
        let reference = json!({"kind":"integrity","policy_id":"integrity-policy","revision":1});
        selection["child_planning_policy"]["outputs"][0]["validators"] = json!([reference]);
        proposal["result"]["snapshot"]["selection"] = selection.clone();
        let binding = &mut proposal["result"]["snapshot"]["bindings"]["child_planning"];
        binding["policy"] = selection["child_planning_policy"].clone();
        binding["validator_definitions"] = json!({"integrity:integrity-policy":{"reference":reference,"rule_id":"integrity:integrity-policy","digest":"f".repeat(64),"definition":{"id":"integrity-policy","project_id":"project","workspace_id":"workspace","revision":1,"approval_id":"original-native-policy","revoked":false,"scope":"artifact_integrity_only","full_unknown_native_definition":"preserved and displayed"},"source_runs_started":0,"source_run_states":[]}});
        assert!(factory_snapshot_matches(
            &proposal["result"]["snapshot"],
            &selection
        ));
        for variant in [
            "missing",
            "extra",
            "reference",
            "project",
            "workspace",
            "revoked",
            "used",
            "state",
            "digest",
        ] {
            let mut p = proposal.clone();
            let definitions =
                &mut p["result"]["snapshot"]["bindings"]["child_planning"]["validator_definitions"];
            match variant {
                "missing" => *definitions = json!({}),
                "extra" => definitions["foreign"] = json!({}),
                "reference" => {
                    definitions["integrity:integrity-policy"]["reference"]["revision"] = json!(2)
                }
                "project" => {
                    definitions["integrity:integrity-policy"]["definition"]["project_id"] =
                        json!("foreign")
                }
                "workspace" => {
                    definitions["integrity:integrity-policy"]["definition"]["workspace_id"] =
                        json!("foreign")
                }
                "revoked" => {
                    definitions["integrity:integrity-policy"]["definition"]["revoked"] = json!(true)
                }
                "used" => {
                    definitions["integrity:integrity-policy"]["source_runs_started"] = json!(1)
                }
                "state" => {
                    definitions["integrity:integrity-policy"]["source_run_states"] =
                        json!(["passed"])
                }
                _ => definitions["integrity:integrity-policy"]["digest"] = json!("not-a-digest"),
            };
            assert!(
                !factory_snapshot_matches(&p["result"]["snapshot"], &selection),
                "{variant}"
            );
        }
    }
    fn execution_fixture() -> (Value, Value) {
        let (mut selection, mut p) = planning_fixture();
        selection["capabilities"]["child_goal_execution"] = json!(true);
        let budget = json!({"attempts":2,"parallel":1,"runtime_ms":1000,"output_bytes":1024,"children":1,"reworks":0,"tokens":null,"cost_microunits":null});
        let policy = json!({"max_nodes":2,"max_runs_per_task":1,"max_total_runs":2,"root_budget":budget,"project_budget":budget,"require_owner_acceptance":true});
        selection["child_goal_execution_policy"] = policy.clone();
        p["result"]["snapshot"]["selection"] = selection.clone();
        let b = &mut p["result"]["snapshot"]["bindings"];
        b["approved_grant"]["scope"]["max_children"] = json!(1);
        b["approved_grant"]["scope"]["max_depth"] = json!(1);
        b["child_goal_execution"] = json!({"schema_version":1,"authority_kind":"factory_child_goal_execution_v1","policy":policy,"planning_policy_digest":b["child_planning"]["definition_digest"],"root_grant_id":"grant","root_grant_revision":2,"original_max_children":1,"original_max_depth":1,"graph_contract_version":1,"definition_digest":"f".repeat(64),"new_workspace_authorized":false});
        (selection, p)
    }
    fn reworks_fixture() -> (Value, Value) {
        let (mut selection, mut proposal) = execution_fixture();
        for budget in ["root_budget", "project_budget"] {
            selection[budget]["reworks"] = json!(1);
            selection["child_goal_execution_policy"][budget]["reworks"] = json!(1);
        }
        sync_reworks_snapshot(&selection, &mut proposal);
        (selection, proposal)
    }
    fn sync_reworks_snapshot(selection: &Value, proposal: &mut Value) {
        proposal["result"]["snapshot"]["selection"] = selection.clone();
        proposal["result"]["snapshot"]["bindings"]["child_planning"]["policy"] =
            selection["child_planning_policy"].clone();
        proposal["result"]["snapshot"]["bindings"]["child_goal_execution"]["policy"] =
            selection["child_goal_execution_policy"].clone();
    }
    #[test]
    fn explicit_reworks_complete_layers_round_trip_without_changing_original_grant() {
        let (selection, proposal) = reworks_fixture();
        assert!(factory_snapshot_matches(
            &proposal["result"]["snapshot"],
            &selection
        ));
        let original_grant = proposal["result"]["snapshot"]["bindings"]["approved_grant"].clone();
        let expected = serde_json::to_string(&proposal["result"]["snapshot"]).unwrap();
        let mut parts = Vec::new();
        let result = confirm_factory_and_finalize(
            proposal.clone(),
            &selection,
            |message| {
                if !message.contains("FINAL independent") {
                    parts.push(message.rsplit("\n\n").next().unwrap().to_owned());
                }
                true
            },
            |frame| {
                assert_eq!(frame["method"], "approvals.finalize");
                Ok(scope_result(&proposal))
            },
        )
        .unwrap();
        assert_eq!(parts.concat(), expected);
        assert_eq!(
            result["result"]["bindings"]["approved_grant"],
            original_grant
        );
        assert_eq!(result["result"]["selection"]["root_budget"]["reworks"], 1);
        assert_eq!(
            result["result"]["bindings"]["child_goal_execution"]["policy"]["root_budget"]
                ["reworks"],
            1
        );
        assert_eq!(
            result["result"]["bindings"]["child_planning"]["goal_execution_authorized"],
            false
        );
    }
    #[test]
    fn reworks_layer_mismatch_attempt_or_planning_boundary_never_prompts() {
        let (selection, proposal) = reworks_fixture();
        for pointer in [
            "/root_budget/reworks",
            "/project_budget/reworks",
            "/child_goal_execution_policy/root_budget/reworks",
            "/child_goal_execution_policy/project_budget/reworks",
            "/child_goal_execution_policy/root_budget/attempts",
            "/child_goal_execution_policy/project_budget/attempts",
            "/child_planning_policy/max_revisions",
        ] {
            let mut bad = selection.clone();
            *bad.pointer_mut(pointer).unwrap() = if pointer.ends_with("reworks") {
                json!(0)
            } else {
                json!(1)
            };
            let mut p = proposal.clone();
            sync_reworks_snapshot(&bad, &mut p);
            let denied = confirm_factory_and_finalize(
                p,
                &bad,
                |_| panic!("invalid reworks prompted: {pointer}"),
                |_| panic!("invalid reworks finalized: {pointer}"),
            )
            .unwrap();
            assert_eq!(denied["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
        let mut bad = selection.clone();
        for budget in ["root_budget", "project_budget"] {
            bad[budget]["reworks"] = json!(2);
            bad["child_goal_execution_policy"][budget]["reworks"] = json!(2);
        }
        assert!(!factory_selection_matches(&bad)); // attempts2 permits at most1.
        bad["child_goal_execution_policy"]["root_budget"]["attempts"] = json!(3);
        bad["child_goal_execution_policy"]["project_budget"]["attempts"] = json!(3);
        bad["child_planning_policy"]["max_revisions"] = json!(2);
        assert!(!factory_selection_matches(&bad)); // revisions2 permits at most1.
        bad["child_planning_policy"]["max_revisions"] = json!(3);
        assert!(factory_selection_matches(&bad));
    }
    #[test]
    fn reworks_legacy_planning_only_and_missing_execution_binding_cannot_upgrade() {
        for planning in [false, true] {
            let (mut selection, mut proposal) = if planning {
                planning_fixture()
            } else {
                fixture()
            };
            for budget in ["root_budget", "project_budget"] {
                selection[budget]["reworks"] = json!(1);
            }
            proposal["result"]["snapshot"]["selection"] = selection.clone();
            assert!(!factory_snapshot_matches(
                &proposal["result"]["snapshot"],
                &selection
            ));
        }
        let (selection, proposal) = reworks_fixture();
        for omitted in [true, false] {
            let mut p = proposal.clone();
            if omitted {
                p["result"]["snapshot"]["bindings"]
                    .as_object_mut()
                    .unwrap()
                    .remove("child_goal_execution");
            } else {
                p["result"]["snapshot"]["bindings"]["child_goal_execution"] = Value::Null;
            }
            assert!(!factory_snapshot_matches(
                &p["result"]["snapshot"],
                &selection
            ));
        }
        let mut p = proposal;
        p["result"]["snapshot"]["bindings"]["child_goal_execution"]["policy"]["root_budget"]
            ["reworks"] = json!(0);
        assert!(!factory_snapshot_matches(
            &p["result"]["snapshot"],
            &selection
        ));
    }
    #[test]
    fn reworks_project_keeps_general_thousand_cap_and_types_are_exact() {
        let (mut selection, mut proposal) = reworks_fixture();
        selection["project_budget"]["attempts"] = json!(1001);
        selection["project_budget"]["reworks"] = json!(1000);
        selection["child_goal_execution_policy"]["project_budget"] =
            selection["project_budget"].clone();
        sync_reworks_snapshot(&selection, &mut proposal);
        assert!(factory_snapshot_matches(
            &proposal["result"]["snapshot"],
            &selection
        ));
        for bad in [
            json!(1001),
            json!(99999),
            json!(100000),
            json!(-1),
            json!(true),
            json!(1.0),
            json!("1"),
            Value::Null,
        ] {
            let mut s = selection.clone();
            // Isolate the general1000 cap from the independent attempts−1
            // bound:1001 must still fail even with100000 available attempts.
            s["project_budget"]["attempts"] = json!(100000);
            s["child_goal_execution_policy"]["project_budget"]["attempts"] = json!(100000);
            s["project_budget"]["reworks"] = bad.clone();
            s["child_goal_execution_policy"]["project_budget"]["reworks"] = bad;
            assert!(!factory_selection_matches(&s));
        }
        selection["project_budget"]["children"] = json!(1001);
        assert!(!factory_selection_matches(&selection));
    }
    #[test]
    fn reworks_cancel_at_each_full_review_page_or_final_never_finalizes() {
        let (selection, proposal) = reworks_fixture();
        let pages = graph_review_pages(&proposal["result"]["snapshot"]).unwrap();
        for decline in 0..=pages.len() {
            let prompts = Cell::new(0);
            let denied = confirm_factory_and_finalize(
                proposal.clone(),
                &selection,
                |_| {
                    let i = prompts.get();
                    prompts.set(i + 1);
                    i != decline
                },
                |_| panic!("reworks cancellation must never finalize"),
            )
            .unwrap();
            assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(prompts.get(), decline + 1);
        }
    }
    #[test]
    fn explicit_execution_policy_full_snapshot_keeps_original_grant_and_does_not_start() {
        let (selection, p) = execution_fixture();
        assert!(factory_snapshot_matches(
            &p["result"]["snapshot"],
            &selection
        ));
        let expected = serde_json::to_string(&p["result"]["snapshot"]).unwrap();
        let mut parts = Vec::new();
        let before = p["result"]["snapshot"]["bindings"]["approved_grant"].clone();
        let result = confirm_factory_and_finalize(
            p.clone(),
            &selection,
            |message| {
                assert!(message.contains("CHILD GOAL EXECUTION"));
                if !message.contains("FINAL independent") {
                    parts.push(message.rsplit("\n\n").next().unwrap().to_owned());
                }
                true
            },
            |frame| {
                assert_eq!(frame["method"], "approvals.finalize");
                Ok(scope_result(&p))
            },
        )
        .unwrap();
        assert_eq!(parts.concat(), expected);
        assert_eq!(result["result"]["bindings"]["approved_grant"], before);
        assert_eq!(
            result["result"]["bindings"]["child_planning"]["goal_execution_authorized"],
            false
        );
    }
    #[test]
    fn execution_missing_policy_old_none_or_expanded_grant_budget_never_prompts() {
        let (selection, p) = execution_fixture();
        for pointer in [
            "/schema_version",
            "/authority_kind",
            "/policy/max_nodes",
            "/policy/max_runs_per_task",
            "/policy/require_owner_acceptance",
            "/planning_policy_digest",
            "/root_grant_revision",
            "/original_max_children",
            "/original_max_depth",
            "/new_workspace_authorized",
        ] {
            let mut bad = p.clone();
            *bad["result"]["snapshot"]["bindings"]["child_goal_execution"]
                .pointer_mut(pointer)
                .unwrap() = json!("bad");
            let value = confirm_factory_and_finalize(
                bad,
                &selection,
                |_| panic!("bad execution prompted"),
                |_| panic!("bad execution finalized"),
            )
            .unwrap();
            assert_eq!(value["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        }
        for field in ["child_goal_execution_policy", "child_planning_policy"] {
            let mut bad = selection.clone();
            bad.as_object_mut().unwrap().remove(field);
            assert!(!factory_selection_matches(&bad));
            bad[field] = Value::Null;
            assert!(!factory_selection_matches(&bad));
        }
        for key in [
            "attempts",
            "parallel",
            "runtime_ms",
            "output_bytes",
            "children",
        ] {
            let mut bad = selection.clone();
            bad["child_goal_execution_policy"]["root_budget"][key] = json!(999999);
            assert!(!factory_selection_matches(&bad));
        }
        let mut bad = p;
        bad["result"]["snapshot"]["bindings"]["approved_grant"]["scope"]["max_children"] = json!(0);
        assert!(!factory_snapshot_matches(
            &bad["result"]["snapshot"],
            &selection
        ));
    }
    #[test]
    fn false_execution_legacy_selection_and_binding_remain_omitted_not_null() {
        for planning in [false, true] {
            let (selection, p) = if planning {
                planning_fixture()
            } else {
                fixture()
            };
            let raw = serde_json::to_vec(&p).unwrap();
            assert!(factory_snapshot_matches(
                &p["result"]["snapshot"],
                &selection
            ));
            assert_eq!(raw, serde_json::to_vec(&p).unwrap());
            let mut bad = selection.clone();
            bad["child_goal_execution_policy"] = Value::Null;
            assert!(!factory_selection_matches(&bad));
            let mut bad = p;
            bad["result"]["snapshot"]["bindings"]["child_goal_execution"] = Value::Null;
            assert!(!factory_snapshot_matches(
                &bad["result"]["snapshot"],
                &selection
            ));
        }
    }
}

#[cfg(test)]
mod factory_contract_regression_tests {
    use super::*;
    use std::cell::Cell;
    fn actual_bundle() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/factory-wire-bundle-0c6fbd065df4a49997acca4fc898a3f952721bfbc60b57229ca36571db0c0c64.json")).unwrap()
    }
    #[test]
    fn factory_actual_store_project_snapshot_and_scope_bind_every_original_value() {
        let wire = actual_bundle();
        let proposal = &wire["proposal"];
        let finalized = Cell::new(0);
        let result=confirm_factory_and_finalize(json!({"result":proposal}),&wire["selection"],|message|{
            assert!(message.contains(proposal["id"].as_str().unwrap()));true
        },|frame|{
            finalized.set(finalized.get()+1);
            assert_eq!(frame,json!({"method":"approvals.finalize","params":{"proposal_id":proposal["id"]},"expected_revision":proposal["revision"],"idempotency_key":format!("proposal:{}",proposal["id"].as_str().unwrap())}));
            Ok(json!({"result":wire["scope"]}))
        }).unwrap();
        assert_eq!(result["result"], wire["scope"]);
        assert_eq!(
            result["result"]["bindings"]["project"],
            proposal["snapshot"]["bindings"]["project"]
        );
        assert_eq!(finalized.get(), 1);
    }
    #[test]
    fn factory_native_rejects_missing_or_foreign_grant_hosts_recipients_and_project_before_prompt()
    {
        for kind in [
            "host",
            "missing-hosts",
            "recipient",
            "missing-recipients",
            "project",
            "missing-project",
        ] {
            let wire = actual_bundle();
            let mut proposal = wire["proposal"].clone();
            let mut selection = wire["selection"].clone();
            match kind {
                "host" => {
                    proposal["snapshot"]["bindings"]["connections"][0]["host_id"] = json!("outside")
                }
                "missing-hosts" => {
                    proposal["snapshot"]["bindings"]["approved_grant"]["scope"]
                        .as_object_mut()
                        .unwrap()
                        .remove("host_ids");
                }
                "recipient" => {
                    selection["recipients"] = json!(["outside"]);
                    proposal["snapshot"]["selection"] = selection.clone();
                }
                "missing-recipients" => {
                    proposal["snapshot"]["bindings"]["approved_grant"]["scope"]
                        .as_object_mut()
                        .unwrap()
                        .remove("recipients");
                }
                "project" => proposal["snapshot"]["bindings"]["project"]["id"] = json!("foreign"),
                "missing-project" => {
                    proposal["snapshot"]["bindings"]
                        .as_object_mut()
                        .unwrap()
                        .remove("project");
                }
                _ => unreachable!(),
            }
            let refused = confirm_factory_and_finalize(
                json!({"result":proposal}),
                &selection,
                |_| panic!("foreign authority must not prompt"),
                |_| panic!("foreign authority must not finalize"),
            )
            .unwrap();
            assert_eq!(
                refused["error"]["side_effect_state"], "not_started",
                "{kind}"
            );
            assert_eq!(
                refused["error"]["code"], "INVALID_APPROVAL_PROPOSAL",
                "{kind}"
            );
        }
    }
}

#[cfg(test)]
mod factory_grant_pin_tests {
    use super::*;
    fn actual_wire() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/factory-wire-bundle-0c6fbd065df4a49997acca4fc898a3f952721bfbc60b57229ca36571db0c0c64.json")).unwrap()
    }
    fn refuse(proposal: Value, selection: &Value) {
        let value = confirm_factory_and_finalize(
            json!({"result":proposal}),
            selection,
            |_| panic!("unbound Grant pin must not prompt"),
            |_| panic!("unbound Grant pin must not finalize"),
        )
        .unwrap();
        assert_eq!(value["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
        assert_eq!(value["error"]["side_effect_state"], "not_started");
    }
    #[test]
    fn factory_original_grant_connection_pin_is_required_for_all_eight_fields() {
        for field in [
            "protocol_route",
            "revision",
            "environment_id",
            "identity_ref",
            "host_id",
            "config_revision",
            "executable_sha256",
            "capability_snapshot_id",
            "missing-selected",
            "missing-map",
        ] {
            let wire = actual_wire();
            let mut proposal = wire["proposal"].clone();
            let b = &mut proposal["snapshot"]["bindings"];
            if field == "missing-selected" {
                let id = b["connections"][0]["id"].as_str().unwrap().to_owned();
                b["approved_grant"]["connection_bindings"]
                    .as_object_mut()
                    .unwrap()
                    .remove(&id);
            } else if field == "missing-map" {
                b["approved_grant"]
                    .as_object_mut()
                    .unwrap()
                    .remove("connection_bindings");
            } else {
                b["connections"][0][field] = match field {
                    "revision" => json!(2),
                    "executable_sha256" => json!("f".repeat(64)),
                    _ => json!("foreign-binding"),
                };
                if field == "host_id" {
                    b["approved_grant"]["scope"]["host_ids"]
                        .as_array_mut()
                        .unwrap()
                        .push(json!("foreign-binding"));
                }
            }
            refuse(proposal, &wire["selection"]);
        }
    }
    #[test]
    fn factory_workspace_and_contract_pins_use_exact_serde_u64_without_renderer_rounding() {
        let wire = actual_wire();
        let mut proposal = wire["proposal"].clone();
        let b = &mut proposal["snapshot"]["bindings"];
        let workspace_id = b["workspaces"][0]["id"].as_str().unwrap().to_owned();
        let exact = 9223372036854775809u64;
        b["workspaces"][0]["identity"]["inode"] = json!(exact);
        b["approved_grant"]["workspace_bindings"][&workspace_id]["inode"] = json!(exact);
        b["inputs"][0]["contract"]["root_inode"] = json!(exact);
        b["outputs"][0]["root_inode"] = json!(exact);
        assert!(factory_snapshot_matches(
            &proposal["snapshot"],
            &wire["selection"]
        ));
        for field in [
            "device",
            "inode",
            "kind",
            "missing-selected",
            "missing-map",
            "input-device",
            "input-inode",
            "output-device",
            "output-inode",
        ] {
            let mut changed = proposal.clone();
            let b = &mut changed["snapshot"]["bindings"];
            match field {
                "device" => b["workspaces"][0]["identity"]["device"] = json!(999u64),
                "inode" => b["workspaces"][0]["identity"]["inode"] = json!(exact + 1),
                "kind" => b["workspaces"][0]["identity"]["kind"] = json!({"kind":"directory"}),
                "missing-selected" => {
                    b["approved_grant"]["workspace_bindings"]
                        .as_object_mut()
                        .unwrap()
                        .remove(&workspace_id);
                }
                "missing-map" => {
                    b["approved_grant"]
                        .as_object_mut()
                        .unwrap()
                        .remove("workspace_bindings");
                }
                "input-device" => b["inputs"][0]["contract"]["root_device"] = json!(999u64),
                "input-inode" => b["inputs"][0]["contract"]["root_inode"] = json!(exact + 1),
                "output-device" => b["outputs"][0]["root_device"] = json!(999u64),
                "output-inode" => b["outputs"][0]["root_inode"] = json!(exact + 1),
                _ => unreachable!(),
            }
            refuse(changed, &wire["selection"]);
        }
    }
}

#[cfg(test)]
mod factory_protocol_pin_tests {
    use super::*;
    #[test]
    fn factory_protocol_pin_requires_a_nonempty_string_not_merely_equal_values() {
        for mode in ["missing", "null", "empty"] {
            let wire:Value=serde_json::from_str(include_str!("../tests/fixtures/factory-wire-bundle-0c6fbd065df4a49997acca4fc898a3f952721bfbc60b57229ca36571db0c0c64.json")).unwrap();
            let mut proposal = wire["proposal"].clone();
            let b = &mut proposal["snapshot"]["bindings"];
            let id = b["connections"][0]["id"].as_str().unwrap().to_owned();
            if mode == "missing" {
                b["connections"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("protocol_route");
                b["approved_grant"]["connection_bindings"][&id]
                    .as_object_mut()
                    .unwrap()
                    .remove("protocol_route");
            } else {
                let value = if mode == "null" {
                    Value::Null
                } else {
                    json!("")
                };
                b["connections"][0]["protocol_route"] = value.clone();
                b["approved_grant"]["connection_bindings"][&id]["protocol_route"] = value;
            }
            let refused = confirm_factory_and_finalize(
                json!({"result":proposal}),
                &wire["selection"],
                |_| panic!("untyped route must not prompt"),
                |_| panic!("untyped route must not finalize"),
            )
            .unwrap();
            assert_eq!(refused["error"]["code"], "INVALID_APPROVAL_PROPOSAL");
            assert_eq!(refused["error"]["side_effect_state"], "not_started");
        }
    }
}

#[cfg(test)]
mod connection_probe_tests {
    use super::*;
    use std::cell::Cell;
    fn fixture() -> (Value, Value, Value) {
        let evidence = json!({"source":"selected_executable_version_probe","executable_sha256":"a".repeat(64),"state":"timed_out","process_reaped":true});
        let connection = json!({"id":"connection","name":"Selected program","provider":"custom_acp","protocol_route":"custom_acp","executable":"/approved/program","arguments":["adapter-argument"],"executable_sha256":"a".repeat(64),"environment_id":"environment","identity_ref":"native","config_revision":"configuration","runtime_plan":null,"host_id":"local","approval_id":"original-registration","capability_snapshot_id":"capability","identity_status":"unknown","config_status":"managed","created_at":"fixed","revision":2,"probe_state":"failed","version_evidence":evidence});
        let selection = json!({"connection_id":"connection","expected_revision":2});
        let proposal = json!({"result":{"id":"probe-proposal","kind":"connection_probe","revision":1,"snapshot":{"intent":selection,"connection":connection,"connection_digest":"b".repeat(64),"scope":"version_probe_only","arguments":["--version"],"timeout_ms":3000,"stdout_limit_bytes":4096,"request_key":"request","identity_status":"unknown","warning":"Only the exact program version probe","previous_stop_proof":{"kind":"process_reaped","version_evidence":evidence}}}});
        let mut pending = connection;
        pending["revision"] = json!(3);
        pending["probe_state"] = json!("pending");
        let receipt = json!({"result":{"connection":pending,"probe_attempt":{"id":"attempt","connection_id":"connection","connection_revision":3,"proposal_id":"probe-proposal","request_key":"request","executable_sha256":"a".repeat(64),"config_revision":"configuration"}}});
        (selection, proposal, receipt)
    }
    #[test]
    fn probe_retry_requires_exact_native_stop_proof_and_fixed_action_before_prompt() {
        let (selection, original, _) = fixture();
        for variant in 0..8 {
            let mut p = original.clone();
            match variant {
                0 => p["result"]["snapshot"]["intent"]["connection_id"] = json!("other"),
                1 => p["result"]["snapshot"]["connection"]["revision"] = json!(3),
                2 => p["result"]["snapshot"]["arguments"] = json!(["--version", "--run"]),
                3 => p["result"]["snapshot"]["timeout_ms"] = json!(3001),
                4 => {
                    p["result"]["snapshot"]["previous_stop_proof"]["version_evidence"]
                        ["process_reaped"] = json!(false)
                }
                5 => {
                    p["result"]["snapshot"]["previous_stop_proof"] =
                        json!({"kind":"not_started","event_sequence":0})
                }
                6 => p["result"]["snapshot"]["connection"]["probe_state"] = json!("ready"),
                _ => p["result"]["snapshot"]["request_key"] = json!("other"),
            }
            let result = confirm_connection_probe_and_finalize(
                p,
                &selection,
                "request",
                |_| panic!("invalid proposal cannot prompt"),
                |_| panic!("invalid proposal cannot finalize"),
            )
            .unwrap();
            assert_eq!(
                result["error"]["code"], "INVALID_APPROVAL_PROPOSAL",
                "variant {variant}"
            );
        }
    }
    #[test]
    fn native_probe_denial_never_finalizes_or_schedules() {
        let (selection, p, _) = fixture();
        let result = confirm_connection_probe_and_finalize(
            p,
            &selection,
            "request",
            |message| {
                assert!(message.contains("--version"));
                assert!(message.contains("original-registration"));
                false
            },
            |_| panic!("declined confirmation cannot finalize"),
        )
        .unwrap();
        assert_eq!(result["error"]["side_effect_state"], "not_started");
    }
    #[test]
    fn probe_approval_only_finalizes_the_exact_server_reference_and_bound_receipt() {
        let (selection, p, receipt) = fixture();
        let expected = receipt.clone();
        let called = Cell::new(false);
        let result = confirm_connection_probe_and_finalize(p, &selection, "request", |_| true, |command| {called.set(true); assert_eq!(command,json!({"method":"approvals.finalize","params":{"proposal_id":"probe-proposal"},"expected_revision":1,"idempotency_key":"proposal:probe-proposal"})); Ok(receipt)}).unwrap();
        assert!(called.get());
        assert_eq!(result, expected);
    }
    #[test]
    fn a_changed_postcommit_probe_receipt_stays_unknown() {
        let (selection, mut p, mut receipt) = fixture();
        let interpreter = json!({"executable":"/approved/node","sha256":"b".repeat(64)});
        p["result"]["snapshot"]["connection"]["version_probe_interpreter"] = interpreter.clone();
        receipt["result"]["connection"]["version_probe_interpreter"] = interpreter;
        for variant in 0..5 {
            let mut r = receipt.clone();
            match variant {
                0 => r["result"]["probe_attempt"]["proposal_id"] = json!("other"),
                1 => r["result"]["connection"]["config_revision"] = json!("other"),
                2 => r["result"]["probe_attempt"]["connection_revision"] = json!(4),
                3 => r["result"]["probe_attempt"]["request_key"] = json!("other"),
                _ => r["result"]["connection"]["version_probe_interpreter"]["sha256"] =
                    json!("c".repeat(64)),
            }
            let result = confirm_connection_probe_and_finalize(
                p.clone(),
                &selection,
                "request",
                |_| true,
                |_| Ok(r),
            )
            .unwrap();
            assert_eq!(result["error"]["code"], "OUTCOME_UNKNOWN");
            assert_eq!(result["error"]["side_effect_state"], "unknown");
        }
    }
    #[test]
    fn native_retry_accepts_a_positive_not_started_reference_but_not_extra_selection_flags() {
        let (selection, mut p, receipt) = fixture();
        p["result"]["snapshot"]["previous_stop_proof"] =
            json!({"kind":"not_started","event_sequence":4});
        p["result"]["snapshot"]["connection"]["version_evidence"] = Value::Null;
        let result = confirm_connection_probe_and_finalize(
            p.clone(),
            &selection,
            "request",
            |_| true,
            |_| Ok(receipt),
        )
        .unwrap();
        assert!(result.get("error").is_none());
        let mut extra = selection;
        extra["approved"] = json!(true);
        assert_eq!(
            confirm_connection_probe_and_finalize(
                p,
                &extra,
                "request",
                |_| panic!("renderer flags cannot approve"),
                |_| panic!("no finalize")
            )
            .unwrap()["error"]["code"],
            "INVALID_APPROVAL_PROPOSAL"
        );
    }
}

#[cfg(test)]
mod managed_skill_tests {
    use super::*;
    use agentbaton_core::sessions::ProviderConnection;
    use std::cell::Cell;

    fn fixture() -> (Value, Value, Value) {
        let instruction = format!(
            "---\nname: writing\ndescription: Explain changes clearly.\n---\n{}",
            format!(
                "{}{}",
                "审阅资料🙂，不得扩大授权。\n".repeat(797),
                "x".repeat(31)
            )
        );
        let sha = "cb9624a837e3875c0b109370e8de424c1cc0ace3ca51be5d26a8f150c1d6403c";
        let plan = json!({"provider":"codex","codex":{"model":null,"sandbox":"workspace-write","approval_policy":"on-request"},"claude":{"enabled_project_mcp_names":[],"disabled_project_mcp_names":[]},"mcp_servers":[],"skills":[],"source_refs":[]});
        let base = json!({"id":"base","name":"Approved Codex","provider":"codex","protocol_route":"codex_app_server","executable":"/generated/codex","arguments":[],"executable_sha256":"a".repeat(64),"environment_id":"base-environment","identity_ref":"unknown:base","config_revision":"base-config","runtime_plan":plan,"host_id":"local","approval_id":"base-approval","probe_state":"ready","revision":2,"capability_snapshot_id":"base-capability","identity_status":"unknown","config_status":"baton_managed","created_at":"fixed","version_evidence":null});
        let typed: ProviderConnection = serde_json::from_value(base.clone()).unwrap();
        let base_digest = typed.runtime_plan.as_ref().unwrap().plan_digest().unwrap();
        let summary = json!({"directory_name":"writing","name":"writing","description":"Explain changes clearly.","sha256":sha,"instruction_bytes":instruction.len()});
        let base_profile = json!({"connection_id":"base","connection_revision":2,"config_revision":"base-config","runtime_plan_digest":base_digest,"sandbox_mode":"workspace-write","approval_policy":"on-request","managed_skill":null,"runtime_loaded":null,"runtime_used":null});
        let request = json!({"base_connection_id":"base","expected_base_revision":2,"new_name":"Codex writing","operation":"replace","skill_folder":"/selected/writing"});
        let selection = json!({"request":request,"expected_preview_digest":"b".repeat(64)});
        let preview = json!({"base":base_profile,"operation":"replace","new_name":"Codex writing","skill":summary,"instruction":instruction,"policy_unchanged":true,"source_folder":"/selected/writing","preview_digest":"b".repeat(64)});
        let provenance =
            json!({"source_ref":"baton-managed-codex-skill","revision":"1","sha256":sha});
        let mut derived = base.clone();
        derived["id"] = json!("derived");
        derived["name"] = json!("Codex writing");
        derived["environment_id"] = json!("derived-environment");
        derived["identity_ref"] = json!("unknown:derived");
        derived["approval_id"] = json!("skill-approval");
        derived["capability_snapshot_id"] = json!("derived-capability");
        derived["config_revision"] = json!("derived-config");
        derived["revision"] = json!(1);
        derived["probe_state"] = json!("pending");
        derived["runtime_plan"]["skills"] = json!([{"directory_name":"writing","instruction":instruction,"assets":[],"provenance":provenance}]);
        derived["runtime_plan"]["source_refs"] = json!([provenance]);
        let typed: ProviderConnection = serde_json::from_value(derived.clone()).unwrap();
        let after_digest = typed.runtime_plan.as_ref().unwrap().plan_digest().unwrap();
        let proposal = json!({"result":{"id":"skill-proposal","revision":1,"kind":"managed_skill","snapshot":{"intent":selection,"preview":preview,"base_connection":base,"base_connection_digest":"c".repeat(64),"after_plan_digest":after_digest,"source_binding":{"directory_name":"writing","name":"writing","description":"Explain changes clearly.","sha256":sha,"root_device":1,"root_inode":2,"file_device":1,"file_inode":3,"source_identity":"d".repeat(64)},"request_key":"request","scope":"new_managed_connection_version_probe_only","warning":"Instructions are not authority"}}});
        let receipt = json!({"result":{"connection":derived,"profile":{"connection_id":"derived","connection_revision":1,"config_revision":"derived-config","runtime_plan_digest":after_digest,"sandbox_mode":"workspace-write","approval_policy":"on-request","managed_skill":summary,"runtime_loaded":null,"runtime_used":null},"request_key":"request","preview_digest":"b".repeat(64),"base_connection_id":"base","base_connection_revision":2,"operation":"replace"}});
        (selection, proposal, receipt)
    }

    #[test]
    fn managed_skill_reviews_complete_large_utf8_and_finalizes_only_original_reference() {
        let (selection, proposal, receipt) = fixture();
        let pages = graph_review_pages(&proposal["result"]["snapshot"]).unwrap();
        assert!(pages.len() > 1);
        assert_eq!(
            pages.concat(),
            serde_json::to_string(&proposal["result"]["snapshot"]).unwrap()
        );
        let mut prompts = Vec::new();
        let finalized = Cell::new(false);
        let result = confirm_managed_skill_and_finalize(proposal, &selection, "request", |message| { prompts.push(message.to_owned()); true }, |command| {
            finalized.set(true);
            assert_eq!(command, json!({"method":"approvals.finalize","params":{"proposal_id":"skill-proposal"},"expected_revision":1,"idempotency_key":"proposal:skill-proposal"}));
            Ok(receipt.clone())
        }).unwrap();
        assert_eq!(result, receipt);
        assert!(finalized.get());
        assert_eq!(prompts.len(), pages.len() + 1);
        for (prompt, page) in prompts.iter().zip(&pages) {
            assert!(prompt.ends_with(page));
            assert!(prompt.len() < 16_384);
            assert!(prompt.contains("UNTRUSTED CONTENT"));
            assert!(prompt.contains("NOT automatically detected or redacted"));
        }
        assert!(prompts.last().unwrap().contains("FINAL Native"));
    }

    #[test]
    fn managed_skill_cancel_at_any_page_or_final_never_finalizes() {
        let (selection, proposal, _) = fixture();
        let count = graph_review_pages(&proposal["result"]["snapshot"])
            .unwrap()
            .len()
            + 1;
        for cancel in 0..count {
            let index = Cell::new(0);
            let result = confirm_managed_skill_and_finalize(
                proposal.clone(),
                &selection,
                "request",
                |_| {
                    let i = index.get();
                    index.set(i + 1);
                    i != cancel
                },
                |_| panic!("cancel must not finalize"),
            )
            .unwrap();
            assert_eq!(result["error"]["code"], "PERMISSION_DENIED");
            assert_eq!(result["error"]["side_effect_state"], "not_started");
            assert_eq!(index.get(), cancel + 1);
        }
    }

    #[test]
    fn managed_skill_rejects_changed_source_policy_or_scope_before_review() {
        let (selection, original, _) = fixture();
        for variant in 0..13 {
            let mut p = original.clone();
            let s = &mut p["result"]["snapshot"];
            match variant {
                0 => s["intent"]["request"]["expected_base_revision"] = json!(3),
                1 => s["preview"]["instruction"] = json!("changed"),
                2 => s["source_binding"]["sha256"] = json!("f".repeat(64)),
                3 => s["source_binding"]["source_identity"] = json!("not-a-hash"),
                4 => {
                    s["base_connection"]["runtime_plan"]["codex"]["model"] = json!("paid-override")
                }
                5 => s["preview"]["base"]["sandbox_mode"] = json!("read-only"),
                6 => s["preview"]["policy_unchanged"] = json!(false),
                7 => s["scope"] = json!("execute_task"),
                8 => s["request_key"] = json!("other"),
                9 => s["after_plan_digest"] = json!("e".repeat(64)),
                10 => s["preview"]["base"]["runtime_loaded"] = json!(true),
                11 => s["preview"]["source_folder"] = json!("/another/folder"),
                _ => s["unreviewed_permission"] = json!(true),
            }
            let result = confirm_managed_skill_and_finalize(
                p,
                &selection,
                "request",
                |_| panic!("invalid source cannot prompt"),
                |_| panic!("invalid source cannot finalize"),
            )
            .unwrap();
            assert_eq!(
                result["error"]["code"], "INVALID_APPROVAL_PROPOSAL",
                "variant {variant}"
            );
            assert_eq!(result["error"]["side_effect_state"], "not_started");
        }
    }

    #[test]
    fn managed_skill_unbound_postcommit_receipts_stay_unknown_and_generic_path_refuses() {
        let (selection, proposal, receipt) = fixture();
        for variant in 0..7 {
            let mut r = receipt.clone();
            match variant {
                0 => r["result"]["connection"]["id"] = json!("base"),
                1 => r["result"]["profile"]["runtime_used"] = json!(true),
                2 => r["result"]["connection"]["environment_id"] = json!("base-environment"),
                3 => {
                    r["result"]["connection"]["runtime_plan"]["codex"]["sandbox"] =
                        json!("read-only")
                }
                4 => r["result"]["request_key"] = json!("other"),
                5 => r["result"]["preview_digest"] = json!("e".repeat(64)),
                _ => r["result"]["profile"]["managed_skill"]["sha256"] = json!("e".repeat(64)),
            }
            let result = confirm_managed_skill_and_finalize(
                proposal.clone(),
                &selection,
                "request",
                |_| true,
                |_| Ok(r),
            )
            .unwrap();
            assert_eq!(
                result["error"]["code"], "OUTCOME_UNKNOWN",
                "variant {variant}"
            );
            assert_eq!(result["error"]["side_effect_state"], "unknown");
        }
        let refused = confirm_and_finalize(
            proposal,
            ApprovalKind::ManagedSkill,
            |_| panic!("cannot bypass full typed review"),
            |_| panic!("cannot bypass full typed review"),
        )
        .unwrap();
        assert_eq!(refused["error"]["side_effect_state"], "not_started");
    }

    #[test]
    fn managed_skill_remove_derives_empty_future_plan_without_revoking_old_content() {
        let (_, original, original_receipt) = fixture();
        let old = &original_receipt["result"];
        let mut base = old["connection"].clone();
        base["probe_state"] = json!("ready");
        base["revision"] = json!(2);
        let mut base_profile = old["profile"].clone();
        base_profile["connection_revision"] = json!(2);
        let selection = json!({"request":{"base_connection_id":"derived","expected_base_revision":2,"new_name":"Without Skill","operation":"remove","skill_folder":null},"expected_preview_digest":"f".repeat(64)});
        let empty = original["result"]["snapshot"]["base_connection"]["runtime_plan"].clone();
        let empty_digest =
            original["result"]["snapshot"]["preview"]["base"]["runtime_plan_digest"].clone();
        let preview = json!({"base":base_profile,"operation":"remove","new_name":"Without Skill","skill":null,"instruction":null,"policy_unchanged":true,"source_folder":null,"preview_digest":"f".repeat(64)});
        let mut p = original;
        p["result"]["snapshot"]["base_connection"] = base.clone();
        p["result"]["snapshot"]["intent"] = selection.clone();
        p["result"]["snapshot"]["preview"] = preview;
        p["result"]["snapshot"]["source_binding"] = Value::Null;
        p["result"]["snapshot"]["after_plan_digest"] = empty_digest.clone();
        let mut c = base;
        c["id"] = json!("removed");
        c["name"] = json!("Without Skill");
        c["environment_id"] = json!("removed-env");
        c["identity_ref"] = json!("unknown:removed");
        c["approval_id"] = json!("remove-approval");
        c["capability_snapshot_id"] = json!("removed-capability");
        c["config_revision"] = json!("empty-config");
        c["runtime_plan"] = empty;
        c["revision"] = json!(1);
        c["probe_state"] = json!("pending");
        let receipt = json!({"result":{"connection":c,"profile":{"connection_id":"removed","connection_revision":1,"config_revision":"empty-config","runtime_plan_digest":empty_digest,"sandbox_mode":"workspace-write","approval_policy":"on-request","managed_skill":null,"runtime_loaded":null,"runtime_used":null},"request_key":"request","preview_digest":"f".repeat(64),"base_connection_id":"derived","base_connection_revision":2,"operation":"remove"}});
        let mut messages = Vec::new();
        let result = confirm_managed_skill_and_finalize(
            p,
            &selection,
            "request",
            |message| {
                messages.push(message.to_owned());
                true
            },
            |_| Ok(receipt.clone()),
        )
        .unwrap();
        assert_eq!(result, receipt);
        assert!(messages.last().unwrap().contains("does not revoke content"));
    }
    #[test]
    fn managed_skill_large_version_retry_reviews_full_snapshot_and_preserves_old_limits() {
        let (_, _, original) = fixture();
        let mut before = original["result"]["connection"].clone();
        let evidence = json!({"source":"selected_executable_version_probe","executable_sha256":before["executable_sha256"],"state":"timed_out","process_reaped":true});
        before["revision"] = json!(2);
        before["probe_state"] = json!("failed");
        before["version_evidence"] = evidence.clone();
        let selection = json!({"connection_id":"derived","expected_revision":2});
        let proposal = json!({"result":{"id":"probe-proposal","kind":"connection_probe","revision":1,"snapshot":{"intent":selection,"connection":before,"connection_digest":"b".repeat(64),"scope":"version_probe_only","arguments":["--version"],"timeout_ms":3000,"stdout_limit_bytes":4096,"request_key":"request","identity_status":"unknown","warning":"Version only","previous_stop_proof":{"kind":"process_reaped","version_evidence":evidence}}}});
        let mut error_response = proposal.clone();
        error_response["error"] = json!({"code":"OUTCOME_UNKNOWN","message":"Original response was uncertain","retryable":false,"side_effect_state":"unknown","details_ref":null});
        let error_result = confirm_connection_probe_and_finalize(
            error_response.clone(),
            &selection,
            "request",
            |_| panic!("server errors must not prompt despite an otherwise valid marker result"),
            |_| panic!("server errors must not finalize"),
        )
        .unwrap();
        assert_eq!(error_result, error_response);
        let pages = graph_review_pages(&proposal["result"]["snapshot"]).unwrap();
        assert_eq!(
            before["runtime_plan"]["skills"][0]["instruction"]
                .as_str()
                .unwrap()
                .len(),
            32768
        );
        assert!(pages.len() > 2);
        assert_eq!(
            pages.concat(),
            serde_json::to_string(&proposal["result"]["snapshot"]).unwrap()
        );
        for cancel in 0..=pages.len() {
            let index = Cell::new(0);
            let refused = confirm_connection_probe_and_finalize(
                proposal.clone(),
                &selection,
                "request",
                |_| {
                    let i = index.get();
                    index.set(i + 1);
                    i != cancel
                },
                |_| panic!("any cancelled page/final must not finalize"),
            )
            .unwrap();
            assert_eq!(refused["error"]["side_effect_state"], "not_started");
            assert_eq!(index.get(), cancel + 1);
        }
        let mut pending = before.clone();
        pending["revision"] = json!(3);
        pending["probe_state"] = json!("pending");
        let receipt = json!({"result":{"connection":pending,"probe_attempt":{"id":"attempt","connection_id":"derived","connection_revision":3,"proposal_id":"probe-proposal","request_key":"request","executable_sha256":before["executable_sha256"],"config_revision":before["config_revision"]}}});
        let mut prompts = Vec::new();
        let result=confirm_connection_probe_and_finalize(proposal.clone(),&selection,"request",|message|{prompts.push(message.to_owned());true},|command|{assert_eq!(command,json!({"method":"approvals.finalize","params":{"proposal_id":"probe-proposal"},"expected_revision":1,"idempotency_key":"proposal:probe-proposal"}));Ok(receipt.clone())}).unwrap();
        assert_eq!(result, receipt);
        assert_eq!(prompts.len(), pages.len() + 1);
        for (prompt, page) in prompts.iter().zip(pages) {
            assert!(prompt.ends_with(&page));
            assert!(prompt.len() < 16384);
        }
        for variant in 0..3 {
            let mut p = proposal.clone();
            match variant {
                0 => {
                    p["result"]["snapshot"]["previous_stop_proof"]["version_evidence"]
                        ["process_reaped"] = json!(false)
                }
                1 => p["result"]["snapshot"]["request_key"] = json!("other"),
                _ => {
                    p["result"]["snapshot"]["connection"]["runtime_plan"]["skills"][0]
                        ["provenance"]["source_ref"] = json!("legacy")
                }
            }
            let result = confirm_connection_probe_and_finalize(
                p,
                &selection,
                "request",
                |_| panic!("invalid stop/key or oversized unmarked snapshot cannot prompt"),
                |_| panic!("cannot finalize"),
            )
            .unwrap();
            assert_eq!(result["error"]["side_effect_state"], "not_started");
        }
    }
}
