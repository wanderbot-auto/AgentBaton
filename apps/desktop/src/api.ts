import { parseTaskWorkspaceBindingView, parseTaskWithWorkspaceBinding, validateTaskGetId, validateTaskGitWorkspacePreparation, type TaskGitWorkspacePreparation, type TaskWorkspaceBinding } from './task-workspace-binding-wire';
import { parseCodeWorkspacePreparation, validateCodeWorkspacePreparationRequest, type CodeWorkspacePreparationRequest } from './workspace-preparation-wire';
import { invoke } from '@tauri-apps/api/core';

export interface Task {
  id: string;
  project_id?: string;
  goal: string;
  state: string;
  revision: number;
  readonly spec_revision?: number;
  readonly acceptance_ref?: string | null;
  readonly acceptance_sequence?: number | null;
  readonly code_workspace_binding?: TaskWorkspaceBinding | null;
  created_at: string;
  updated_at: string;
}
/** Trusted Core Task projection, independent of a graph status boolean. */
export function taskHasAcceptanceProjection(task:Task):boolean {
  return task.state==='accepted'&&typeof task.project_id==='string'&&task.project_id.length>0&&typeof task.acceptance_ref==='string'&&/^[A-Za-z0-9._:-]{1,256}$/.test(task.acceptance_ref)&&Number.isSafeInteger(task.acceptance_sequence)&&task.acceptance_sequence!>0&&Number.isSafeInteger(task.spec_revision)&&task.spec_revision!>0&&Number.isSafeInteger(task.revision)&&task.revision>0;
}
export const taskAllowsExecution=(task:Task)=>['draft','running'].includes(task.state)&&task.acceptance_ref==null&&task.acceptance_sequence==null;
export interface WorkspaceIdentity {
  canonical_root: string;
  // Opaque server identity only; never compare or roundtrip these u64 fields.
  device: number;
  inode: number;
  kind: { kind: 'directory' } | { kind: 'git'; common_dir: string; head: string; dirty: boolean };
}
export interface Project {
  id: string;
  name: string;
  identity: WorkspaceIdentity;
  revision: number;
  archived: boolean;
  created_at: string;
  updated_at: string;
}
export interface ManagedWorkspace {
  id: string;
  project_id: string;
  identity: WorkspaceIdentity | null;
  root: string;
  revision: number;
  base_revision: string;
  created_at: string;
  state: 'creating' | 'ready' | 'outcome_unknown';
}
export interface JournalEvent {
  sequence: number;
  event_id: string;
  aggregate_id: string;
  revision: number;
  kind: string;
  occurred_at: string;
  payload: unknown;
  source: string;
}
export interface TaskMessageReceipt {
  session_id: string;
  task_id: string;
  turn_id: string;
  request_key: string;
  text: string;
}
export type PendingTaskMessage = { session_id: string; request_key: string };
export type TaskMessageRecovery =
  | { pending_sessions: string[]; pending_requests?: PendingTaskMessage[]; recovered: TaskMessageReceipt[] }
  | { error: string };
export interface Snapshot {
  tasks: Task[];
  tasks_next_cursor?: string | null;
  sequence: number;
  api_version: number;
  database_schema_version: number;
  task_message_recovery?: TaskMessageRecovery;
}
export interface EventBatch { events: JournalEvent[]; next_cursor: number; sequence: number; gap: boolean; page_bytes?: number; byte_limited?: boolean }
interface Envelope<T> {
  result?: T;
  error?: { code: string; message: string; retryable: boolean; side_effect_state: string };
  warnings: string[];
}
export class DaemonError extends Error {
  constructor(public code: string, message: string, public sideEffectState: string, public readonly retryable?: boolean) {
    super(message);
  }
}
export const clientRecoveryRequiredEvent='agentbaton:client-recovery-required';
export async function request<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  let recoveryNotified=false;
  const notifyRecovery=()=>{if(typeof window!=='undefined'){window.dispatchEvent(new Event(clientRecoveryRequiredEvent));recoveryNotified=true;}};
  try {
    const envelope = await invoke<Envelope<T>>(command, args);
    if (envelope.error) {
      if(envelope.error.code==='CLIENT_RECOVERY_REQUIRED')notifyRecovery();
      throw new DaemonError(envelope.error.code, envelope.error.message, envelope.error.side_effect_state,
        typeof envelope.error.retryable === 'boolean' ? envelope.error.retryable : undefined);
    }
    if (envelope.result === undefined) throw new Error('Daemon returned no result');
    return envelope.result;
  } finally {
    if(!recoveryNotified&&(command==='managed_mcp_create'||command==='managed_skill_create'))notifyRecovery();
  }
}
export const acknowledgeTaskMessage = (sessionId: string, requestKey: string) =>
  request<null>('task_message_acknowledge', { sessionId, requestKey });

export async function resolveTaskMessage(pending: PendingTaskMessage) {
  const result = await request<{ state: 'discarded' | 'committed' }>('task_message_resolve', {
    sessionId: pending.session_id, requestKey: pending.request_key,
  });
  if (result?.state !== 'discarded' && result?.state !== 'committed') throw new Error('Invalid message recovery result');
  return result.state;
}

function checkedTaskPage(tasks: Task[], sequence: number, next: string | null | undefined) {
  if (!Array.isArray(tasks) || !Number.isSafeInteger(sequence) || sequence < 0
    || tasks.some(task => typeof task?.id !== 'string' || !task.id)
    || new Set(tasks.map(task => task.id)).size !== tasks.length
    || (next != null && (typeof next !== 'string' || !next || tasks.at(-1)?.id !== next))) {
    throw new Error('Invalid task page projection');
  }
  if (tasks.some(task => task.state === 'accepted' && (!taskHasAcceptanceProjection(task) || task.acceptance_sequence! > sequence))) {
    throw new Error('Invalid accepted Task projection');
  }
}

export const api = {
  taskGet: async (taskId: string) => {
    const selected = validateTaskGetId(taskId);
    return parseTaskWithWorkspaceBinding(await request<unknown>('tasks_get', { taskId: selected }), selected);
  },
  workspacesPrepareTaskGit: async (selection: TaskGitWorkspacePreparation, idempotencyKey: string) => {
    const selected = validateTaskGitWorkspacePreparation(selection, idempotencyKey);
    return parseTaskWorkspaceBindingView(await request<unknown>('workspaces_prepare_task_git', { selection: selected, idempotencyKey }), selected, idempotencyKey);
  },
  snapshot: async (observeOnly = false) => {
    let value: Snapshot;
    try {
      value = await request<Snapshot>('system_snapshot');
    } catch (error) {
      if (observeOnly || !(error instanceof DaemonError) || error.code !== 'BACKGROUND_OFFLINE') throw error;
      value = await request<Snapshot>('system_connect');
    }
    if (value?.api_version !== 1 || value.database_schema_version !== 19) throw new Error('Unsupported database schema or snapshot contract');
    checkedTaskPage(value.tasks, value.sequence, value.tasks_next_cursor);
    return value;
  },
  tasksPage: async (before: string) => {
    const page = await request<{ tasks: Task[]; next_cursor: string | null; sequence: number }>('tasks_page', { before });
    checkedTaskPage(page.tasks, page.sequence, page.next_cursor);
    if (page.next_cursor === undefined || page.tasks.length > 100 || page.tasks.some(task => task.id === before)) {
      throw new Error('Invalid task page');
    }
    return page;
  },
  create: (goal: string, idempotencyKey: string, projectId?: string) => request<Task>('tasks_create', { goal, idempotencyKey, ...(projectId ? { projectId } : {}) }),
  cancel: (task: Task, idempotencyKey: string) => request<Task>('tasks_cancel', { taskId: task.id, expectedRevision: task.revision, idempotencyKey }),
  events: (cursor: number) => request<EventBatch>('events_subscribe', { cursor, limit: 100 }),
  projectsList: () => request<Project[]>('projects_list'),
  projectsImport: (path: string, name: string, idempotencyKey: string) => request<Project>('projects_import', { path, name, idempotencyKey }),
  projectsArchive: (project: Project, idempotencyKey: string) => request<Project>('projects_archive', { projectId: project.id, expectedRevision: project.revision, idempotencyKey }),
  projectsReassociate: (project: Project, path: string, idempotencyKey: string) => request<Project>('projects_reassociate', { projectId: project.id, path, expectedRevision: project.revision, idempotencyKey }),
  workspacesCreate: (project: Project, expectedHead: string, idempotencyKey: string) => request<ManagedWorkspace>('workspaces_create', { projectId: project.id, expectedHead, expectedRevision: project.revision, idempotencyKey }),
  workspacesList: (projectId: string) => request<ManagedWorkspace[]>('workspaces_list', { projectId }),
  workspacesResolve: async (selection: CodeWorkspacePreparationRequest) => {
    const checked = validateCodeWorkspacePreparationRequest(selection);
    return parseCodeWorkspacePreparation(await request<unknown>('workspaces_resolve', { selection: checked }), checked);
  },
};
