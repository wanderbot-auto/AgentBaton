import { invoke } from '@tauri-apps/api/core';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { api, DaemonError, resolveTaskMessage, type JournalEvent, type Snapshot, type Task } from './api';
import { sessionApi, type ManagedSession } from './session-api';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('./api', async importOriginal => {
  const original = await importOriginal<typeof import('./api')>();
  return {
    ...original,
    resolveTaskMessage: vi.fn(),
    api: {
      ...original.api,
      snapshot: vi.fn(), events: vi.fn(), projectsList: vi.fn(), tasksPage: vi.fn(), cancel: vi.fn(),
    },
  };
});
vi.mock('./session-api', async importOriginal => {
  const original = await importOriginal<typeof import('./session-api')>();
  return { ...original, sessionApi: { ...original.sessionApi, connectionsList: vi.fn(), sessionsList: vi.fn() } };
});

const time = '2026-11-29T08:00:00Z';
const task: Task = { id: 'fixture-task', project_id: 'project', goal: 'Task draft', state: 'running', revision: 2, created_at: time, updated_at: time };
const stopped: ManagedSession = {
  id: 'fixture-session', task_id: task.id, project_id: 'project', workspace_id: 'workspace',
  connection_id: 'connection', grant_id: 'grant', state: 'stopped', revision: 3,
  native_session_id: null, created_at: time, updated_at: time, last_error: null, turn_state: 'ended',
};

function snapshot(sequence = 0): Snapshot {
  return { tasks: [{ ...task }], sequence, api_version: 1, database_schema_version: 19 };
}

function event(sequence: number): JournalEvent {
  return {
    sequence, event_id: 'event-' + sequence, aggregate_id: 'other-task',
    revision: 1, kind: 'task.created', source: 'user_action', occurred_at: time, payload: { goal: 'Fixture' },
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.setItem('agentbaton.language', 'en');
  vi.mocked(api.snapshot).mockImplementation(async () => snapshot());
  vi.mocked(api.projectsList).mockResolvedValue([]);
  vi.mocked(api.events).mockResolvedValue({ events: [], next_cursor: 0, sequence: 0, gap: false });
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([]);
  vi.mocked(sessionApi.sessionsList).mockResolvedValue([]);
});
afterEach(() => vi.useRealTimers());

it('reconnects with read-only snapshots after the cursor read and first reconciliation fail', async () => {
  vi.useFakeTimers();
  await act(async () => { render(<App />); });
  expect(screen.getByText('Local daemon connected')).toBeVisible();
  vi.mocked(api.events).mockRejectedValueOnce(new Error('Transient cursor socket timeout'));
  vi.mocked(api.snapshot).mockRejectedValueOnce(new Error('Transient snapshot socket timeout'));
  await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
  expect(screen.getByText('Background disconnected')).toBeVisible();
  await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
  expect(screen.getByText('Local daemon connected')).toBeVisible();
  expect(vi.mocked(api.snapshot).mock.calls).toEqual([[false], [true], [true]]);
  expect(api.cancel).not.toHaveBeenCalled();
});

it('applies a fast session result without waiting for slow journal reads or overlapping automatic refreshes', async () => {
  vi.useFakeTimers();
  vi.mocked(sessionApi.sessionsList).mockResolvedValue([stopped]);
  vi.mocked(api.events).mockImplementation(async () => {
    await new Promise(resolve => setTimeout(resolve, 1900));
    return { events: [], next_cursor: 0, sequence: 0, gap: false };
  });
  await act(async () => { render(<App />); });
  fireEvent.click(screen.getByRole('button', { name: 'Open task: Task draft' }));
  await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
  fireEvent.click(screen.getByText('Raw observable events'));
  expect(screen.getByText(/Stopped \(confirmed\) · Turn ended/)).toBeVisible();
  expect(api.snapshot).toHaveBeenCalledTimes(1);
  await act(async () => { await vi.advanceTimersByTimeAsync(400); });
  await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
  expect(api.events).toHaveBeenCalledTimes(2);
  expect(api.snapshot).toHaveBeenCalledTimes(1);
  await act(async () => { await vi.advanceTimersByTimeAsync(1500); });
  expect(api.events).toHaveBeenCalledTimes(2); // The cursor read is still in flight.
});

it('replaces a pinned stale journal cursor when the daemon snapshot has rewound', async () => {
  vi.mocked(api.snapshot).mockResolvedValue(snapshot(250));
  vi.mocked(api.events).mockImplementation(async cursor => ({
    events: Array.from({ length: 100 }, (_, index) => event(cursor + index + 1)),
    next_cursor: cursor + 100, sequence: 250, gap: false,
  }));
  render(<App />);
  await waitFor(() => expect(api.events).toHaveBeenCalledWith(150));
  fireEvent.click(screen.getByRole('button', { name: 'History' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Load earlier events' }));
  await waitFor(() => expect(api.events).toHaveBeenLastCalledWith(50));
  vi.mocked(api.snapshot).mockResolvedValue(snapshot(2));
  vi.mocked(api.events).mockImplementation(async cursor => {
    if (cursor > 2) throw new DaemonError('STALE_REVISION', 'Event cursor is ahead of this journal', 'not_started');
    return { events: [event(1), event(2)], next_cursor: 2, sequence: 2, gap: false };
  });
  fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
  await waitFor(() => expect(api.events).toHaveBeenLastCalledWith(0));
  expect(await screen.findByText(/Event history has a gap/)).toBeVisible();
});

it('shows earlier tasks while preserving the newest page on manual refresh', async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot(10), tasks_next_cursor: task.id });
  vi.mocked(api.tasksPage).mockResolvedValue({
    tasks: [{ ...task, id: 'old-task', goal: 'Older task' }], next_cursor: null, sequence: 10,
  });
  render(<App />);
  fireEvent.click(await screen.findByRole('button', { name: 'Load earlier tasks' }));
  await screen.findByRole('button', { name: 'Open task: Older task' });
  fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
  await waitFor(() => expect(api.snapshot).toHaveBeenCalledTimes(2));
  expect(await screen.findByRole('button', { name: 'Open task: Older task' })).toBeVisible();
  expect(api.tasksPage).toHaveBeenCalledWith(task.id);
});

it('uses the original cancellation intent when the first acknowledgement is lost', async () => {
  vi.mocked(api.cancel).mockRejectedValueOnce(new DaemonError('OUTCOME_UNKNOWN', 'Lost acknowledgement', 'unknown'));
  vi.mocked(api.cancel).mockResolvedValue({ ...task, state: 'cancel_requested' });
  render(<App />);
  fireEvent.click(await screen.findByRole('button', { name: 'Open task: Task draft' }));
  fireEvent.click(screen.getByRole('tab', { name: 'Details' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Request cancellation' }));
  await screen.findByText(/Lost acknowledgement/);
  fireEvent.click(screen.getByRole('button', { name: 'Request cancellation' }));
  await waitFor(() => expect(vi.mocked(api.cancel).mock.calls[1]).toEqual(vi.mocked(api.cancel).mock.calls[0]));
});

it('resolves an exact pending message only after the confirmation click', async () => {
  const pending = { session_id: stopped.id, request_key: 'fixture-original-key' };
  vi.mocked(sessionApi.sessionsList).mockResolvedValue([stopped]);
  vi.mocked(api.snapshot).mockResolvedValue({
    ...snapshot(), task_message_recovery: { pending_sessions: [stopped.id], pending_requests: [pending], recovered: [] },
  });
  vi.mocked(resolveTaskMessage).mockImplementation(async () => {
    vi.mocked(api.snapshot).mockResolvedValue({
      ...snapshot(), task_message_recovery: { pending_sessions: [], pending_requests: [], recovered: [] },
    });
    return 'discarded';
  });
  render(<App />);
  fireEvent.click(await screen.findByRole('button', { name: 'Open task: Task draft' }));
  fireEvent.click(await screen.findByRole('button', { name: 'Check or discard pending message' }));
  expect(resolveTaskMessage).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button', { name: 'Confirm check and discard' }));
  await waitFor(() => expect(resolveTaskMessage).toHaveBeenCalledWith(pending));
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Check or discard pending message' })).toBeNull());
});

it('validates a desktop task-start receipt against the exact selected task and revision', async () => {
  const receipt = { task_id: task.id, session_id: stopped.id, attempt_id: 'attempt', task_revision: task.revision, spec_revision: 1 };
  vi.mocked(invoke).mockResolvedValue({ result: receipt, warnings: [] });
  const start = () => sessionApi.tasksStart(task.id, task.revision, 'workspace', 'connection', 'grant');
  await expect(start()).resolves.toEqual(receipt);
  expect(invoke).toHaveBeenCalledWith('tasks_start', {
    taskId: task.id, expectedRevision: task.revision, workspaceId: 'workspace', connectionId: 'connection', grantId: 'grant',
  });
  vi.mocked(invoke).mockResolvedValue({ result: { ...receipt, task_revision: task.revision + 1 }, warnings: [] });
  await expect(start()).rejects.toThrow('Invalid task start receipt');
});


it('allows explicit connect to start a missing daemon but leaves a polling read offline', async () => {
  const fixture = { result: snapshot(), warnings: [] };
  const offline = { error: { code: 'BACKGROUND_OFFLINE', message: 'No socket', retryable: false, side_effect_state: 'not_started' }, warnings: [] };
  vi.mocked(invoke).mockResolvedValueOnce(offline).mockResolvedValueOnce(fixture).mockResolvedValueOnce(offline);
  const original = await vi.importActual<typeof import('./api')>('./api');
  await expect(original.api.snapshot()).resolves.toEqual(fixture.result);
  await expect(original.api.snapshot(true)).rejects.toMatchObject({ code: 'BACKGROUND_OFFLINE' });
  expect(vi.mocked(invoke).mock.calls.map(([command]) => command)).toEqual(['system_snapshot', 'system_connect', 'system_snapshot']);
});
