import { request, type JournalEvent } from './api';
export type ProviderChoice = 'custom_acp' | 'codex' | 'qoder' | 'claude_code';

export interface LocalAgentCandidate {
  provider: Exclude<ProviderChoice, 'custom_acp'>;
  executable: string;
  status: 'detected' | 'adapter_required';
}

export interface NamedConnection {
  id: string;
  name: string;
  provider: string;
  protocol_route?: string;
  executable: string;
  arguments: string[];
  executable_sha256: string;
  environment_id: string;
  identity_ref: string;
  config_revision: string;
  host_id: string;
  approval_id: string;
  probe_state: 'pending' | 'ready' | 'failed';
  revision: number;
  capability_snapshot_id: string;
  identity_status: string;
  config_status: string;
  created_at: string;
  version_probe_interpreter?: { executable: string; sha256: string };
  version_evidence: null | {
    source: string;
    executable_sha256: string;
    observed_at_unix_ms: number;
    state: string;
    version_line: string | null;
    exit_code: number | null;
    stdout_bytes: number;
    stderr_bytes: number;
    process_reaped: boolean;
  };
}
export interface ManagedSession {
  id: string;
  task_id: string;
  project_id: string;
  workspace_id: string;
  connection_id: string;
  grant_id: string;
  state: 'starting' | 'ready' | 'running' | 'cancel_requested' | 'stopped' | 'outcome_unknown' | 'failed';
  revision: number;
  native_session_id: string | null;
  created_at: string;
  updated_at: string;
  last_error: string | null;
  turn_state: string | null;
}
export interface ExecutionGrant {
  id: string;
  project_id: string;
  root_grant_id: string;
  parent_id: string | null;
  depth: number;
  revision: number;
  approval_id: string;
  approved_at: string;
  expires_at_ms: number;
  revoked: boolean;
  scope: { workspace_ids: string[]; connection_ids: string[]; host_ids: string[]; max_attempts: number; max_concurrency: number; max_duration_ms: number; recipients: string[]; network: { mode: string }; max_depth: number; max_children: number };
  enforcement: { baton_mediated_scope: boolean; os_filesystem_sandbox: boolean; os_network_sandbox: boolean; native_identity_isolation: boolean };
}
export interface GrantRequest {
  project_id: string;
  workspace_id: string;
  connection_id: string;
  max_attempts: number;
  max_concurrency: number;
  max_duration_ms: number;
}
export interface TaskStartReceipt {
  task_id: string;
  session_id: string;
  attempt_id: string;
  task_revision: number;
  spec_revision: number;
}

export const sessionApi = {
  connectionsList: () => request<NamedConnection[]>('connections_list'),
  connectionsDiscover: () => request<LocalAgentCandidate[]>('connections_discover'),
  connectionsRegister: (name: string, executable: string, arguments_: string[], idempotencyKey: string, provider: ProviderChoice = 'custom_acp', configurationSource?: string) => request<NamedConnection>('connections_register', { name, executable, arguments: arguments_, provider, idempotencyKey, ...(configurationSource === undefined ? {} : { configurationSource }) }),
  grantsCreate: (scope: GrantRequest, idempotencyKey: string) => request<ExecutionGrant>('grants_create', { projectId: scope.project_id, workspaceId: scope.workspace_id, connectionId: scope.connection_id, maxAttempts: scope.max_attempts, maxConcurrency: scope.max_concurrency, maxDurationMs: scope.max_duration_ms, idempotencyKey }),
  grantsList: (projectId: string) => request<ExecutionGrant[]>('grants_list', { projectId }),
  grantsRevoke: (grant: ExecutionGrant, idempotencyKey: string) => request<ExecutionGrant>('grants_revoke', { grantId: grant.id, expectedRevision: grant.revision, idempotencyKey }),
  tasksStart: async (taskId: string, expectedRevision: number, workspaceId: string, connectionId: string, grantId: string) => {
    const receipt = await request<TaskStartReceipt>('tasks_start', { taskId, expectedRevision, workspaceId, connectionId, grantId });
    if (receipt?.task_id !== taskId || receipt.task_revision !== expectedRevision
      || typeof receipt.session_id !== 'string' || !receipt.session_id
      || typeof receipt.attempt_id !== 'string' || !receipt.attempt_id
      || !Number.isSafeInteger(receipt.spec_revision) || receipt.spec_revision < 1) {
      throw new Error('Invalid task start receipt');
    }
    return receipt;
  },
  sessionsHistory: async (session: Pick<ManagedSession, 'id' | 'task_id'>, before?: number) => {
    const value = await request<{ session_id: string; task_id: string; events: JournalEvent[]; next_cursor: number | null }>(
      'sessions_history', { taskId: session.task_id, sessionId: session.id, before },
    );
    if (value?.session_id !== session.id || value.task_id !== session.task_id || !Array.isArray(value.events) || value.events.length > 100
      || value.events.some((event, index) => event.aggregate_id !== session.id || !Number.isSafeInteger(event.sequence)
        || event.sequence <= (value.events[index - 1]?.sequence ?? 0) || (before !== undefined && event.sequence >= before))
      || (value.next_cursor !== null && (value.next_cursor !== value.events[0]?.sequence || !Number.isSafeInteger(value.next_cursor)))) {
      throw new Error('Invalid session history page');
    }
    return value;
  },
  sessionsCreate: (taskId: string, expectedRevision: number, workspaceId: string, connectionId: string, grantId: string, idempotencyKey: string) => request<ManagedSession>('sessions_create', { taskId, expectedRevision, workspaceId, connectionId, grantId, idempotencyKey }),
  sessionsList: () => request<ManagedSession[]>('sessions_list'),
  sessionsGet: (sessionId: string) => request<ManagedSession>('sessions_get', { sessionId }),
  sessionsSend: (session: ManagedSession, text: string, idempotencyKey: string) => request<ManagedSession>('sessions_send', { sessionId: session.id, expectedRevision: session.revision, text, idempotencyKey }),
  sessionsCancel: (session: ManagedSession, idempotencyKey: string) => request<ManagedSession>('sessions_cancel', { sessionId: session.id, expectedRevision: session.revision, idempotencyKey }),
};
