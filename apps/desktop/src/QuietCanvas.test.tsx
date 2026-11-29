import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from './App';
import { api, request, acknowledgeTaskMessage, DaemonError, type JournalEvent, type Task } from './api';
import { sessionApi, type ManagedSession } from './session-api';
import { validationApi } from './validation-api';
import { dataValidationApi } from './data-validation-api';
vi.mock('./api', async original => ({ ...await original<typeof import('./api')>(), request: vi.fn(), acknowledgeTaskMessage: vi.fn(), api: { snapshot: vi.fn(), taskGet:vi.fn(), create: vi.fn(), cancel: vi.fn(), events: vi.fn(), projectsList: vi.fn(), workspacesList: vi.fn() } }));
vi.mock('./session-api', () => ({ sessionApi: { connectionsList: vi.fn(), sessionsList: vi.fn(), sessionsGet:vi.fn(), sessionsSend: vi.fn() } }));
vi.mock('./validation-api', async original => ({ ...await original<typeof import('./validation-api')>(), validationApi: { policiesList: vi.fn(), recordsList: vi.fn(), policiesApprove: vi.fn(), run: vi.fn(), revoke: vi.fn() } }));
vi.mock('./data-validation-api', async original => ({ ...await original<typeof import('./data-validation-api')>(), dataValidationApi: { policiesList: vi.fn(), recordsList: vi.fn(), approve: vi.fn(), run: vi.fn(), revoke: vi.fn() } }));
const date = '2026-10-26T00:00:00Z';
const draft: Task = { id: 'draft-id', project_id:'project', spec_revision:1, goal: 'A recorded local draft', state: 'draft', revision: 1, created_at: date, updated_at: date };
const running: Task = { ...draft, id: 'running-id', goal: 'A recorded running task', state: 'running' };
beforeEach(() => {
  vi.resetAllMocks(); localStorage.clear(); localStorage.setItem('agentbaton.language', 'en');
  vi.mocked(request).mockImplementation(async (command,args) => command === 'tasks_history' ? { task_id: args?.taskId, events: [], next_cursor: null } as never : undefined as never);
  vi.mocked(api.snapshot).mockResolvedValue({ tasks: [draft, running], sequence: 1, api_version:1,database_schema_version:17 });
  vi.mocked(api.projectsList).mockResolvedValue([]);
  vi.mocked(api.events).mockResolvedValue({ events: [], next_cursor: 1, sequence: 1, gap: false });
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([]);
  vi.mocked(sessionApi.sessionsList).mockResolvedValue([]);
  vi.mocked(validationApi.policiesList).mockResolvedValue([]);
  vi.mocked(validationApi.recordsList).mockResolvedValue([]);
  vi.mocked(dataValidationApi.policiesList).mockResolvedValue([]);
  vi.mocked(dataValidationApi.recordsList).mockResolvedValue([]);
});
describe('Quiet Canvas product UI with mocked transport', () => {
  it('shows Settings in the main area with normal navigation and restores the opener on return', async () => {
    const user = userEvent.setup(); render(<App />);
    await screen.findAllByTestId('task-card');
    const opener = screen.getByRole('button', { name: 'Settings' });
    await user.click(opener);
    const settings = screen.getByRole('region', { name: 'Settings' });
    const general = within(settings).getByRole('tab', { name: 'General' });
    expect(general).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('main')).toContainElement(settings);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByRole('navigation', { name: 'Main navigation' })).toBeVisible();
    expect(screen.queryByRole('region', { name: 'Start background work at next login' })).not.toBeInTheDocument();
    expect(within(settings).getByRole('heading', { name: 'Settings' })).toHaveFocus();
    await user.tab(); expect(general).toHaveFocus();
    await user.keyboard('{End}');
    const recovery = within(settings).getByRole('tab', { name: 'Recovery and diagnostics' });
    expect(recovery).toHaveFocus();
    expect(recovery).toHaveAttribute('aria-selected', 'true');
    const summary = within(settings).getByText('Connection evidence', { selector: 'summary' });
    expect(summary.closest('details')).not.toHaveAttribute('open');
    expect(within(settings).queryByRole('button', { name: 'Back' })).not.toBeInTheDocument();
    await user.click(within(settings).getByRole('tab', { name: 'Background and login' }));
    const background = within(settings).getByText('Service evidence', { selector: 'summary' });
    expect(background.closest('details')).not.toHaveAttribute('open');
    background.focus();
    expect(background).toHaveFocus();
    await user.click(background);
    expect(background.closest('details')).toHaveAttribute('open');
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: 'Settings' })).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it('renders unknown prototype-named states as data without interpreting inherited object properties', async () => {
    vi.mocked(api.snapshot).mockResolvedValue({ tasks: [{ ...draft, state: 'constructor' }], sequence: 0, api_version:1,database_schema_version:17 });
    render(<App />);
    expect(await screen.findByText('Unknown status')).toBeVisible();
    expect(screen.getAllByTestId('task-card')).toHaveLength(1);
  });

  it('filters actual records and opens a focused task instead of a permanent inspector', async () => {
    const user = userEvent.setup(); render(<App />);
    expect(await screen.findAllByTestId('task-card')).toHaveLength(2);
    expect(screen.queryByTestId('task-thread')).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Drafts' }));
    expect(screen.getAllByTestId('task-card')).toHaveLength(1);
    expect(screen.queryByRole('button', { name: `Open task: ${running.goal}` })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: `Open task: ${draft.goal}` }));
    expect(screen.getByTestId('task-thread')).toHaveAttribute('data-task-id', draft.id);
    expect(screen.queryByTestId('task-card')).not.toBeInTheDocument();
    expect(screen.queryByText('Raw observable events')).toBeNull();
    expect(screen.getByRole('button', { name: 'Configure execution' })).toBeVisible();
    expect(screen.queryByLabelText('Task message')).toBeNull();
    await user.click(screen.getByRole('tab', { name: 'Artifacts' }));
    expect(await screen.findByText('No artifact integrity records yet.')).toBeVisible();
    expect(screen.getByText('File integrity checks do not establish code correctness, task acceptance or integration authorization.')).not.toBeVisible();
    expect(validationApi.policiesList).toHaveBeenCalledWith(draft.id);
    expect(validationApi.recordsList).toHaveBeenCalledWith(draft.id);
    expect(validationApi.policiesApprove).not.toHaveBeenCalled();
    expect(validationApi.run).not.toHaveBeenCalled();
    await user.click(screen.getByText('Advanced validation'));
    const dataPanel = screen.getByTestId('data-contract-validation');
    expect(dataPanel.querySelector('details')).not.toHaveAttribute('open');
    expect(dataValidationApi.policiesList).toHaveBeenCalledWith(draft.id);
    expect(dataValidationApi.recordsList).toHaveBeenCalledWith(draft.id);
    expect(dataValidationApi.approve).not.toHaveBeenCalled(); expect(dataValidationApi.run).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Back to tasks' }));
    expect(screen.getAllByTestId('task-card')).toHaveLength(1);
  });
  it('opens search inline and restores the draft, search query, and focus after returning', async () => {
    const user = userEvent.setup(); render(<App />);
    await screen.findAllByTestId('task-card');
    const composer = screen.getByTestId('goal-input');
    fireEvent.change(composer, { target: { value: 'Unsent local draft' } });
    const opener = screen.getByRole('button', { name: 'Search' });
    await user.click(opener);
    const search = screen.getByRole('region', { name: 'Search tasks' });
    const input = within(search).getByRole('textbox', { name: 'Search tasks' });
    expect(input).toHaveFocus();
    expect(composer).not.toBeVisible();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await user.type(input, 'running');
    expect(within(search).getByRole('button', { name: /A recorded running task/ })).toBeVisible();
    const settings = screen.getByRole('button', { name: 'Settings' });
    await user.click(settings);
    expect(search).not.toBeVisible();
    await user.click(within(screen.getByRole('region', { name: 'Settings' })).getByRole('button', { name: 'Back' }));
    expect(search).toBeVisible();
    expect(input).toHaveValue('running');
    expect(settings).toHaveFocus();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: 'Search tasks' })).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
    expect(composer).toBeVisible();
    expect(composer).toHaveValue('Unsent local draft');
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true });
    expect(screen.getByRole('region', { name: 'Search tasks' })).toBeVisible();
    await user.click(screen.getByRole('button', { name: 'Tasks' }));
    expect(composer).toBeVisible();
    expect(composer).toHaveValue('Unsent local draft');
    await user.click(screen.getByRole('button', { name: /Open task: A recorded running task/ }));
    const title = screen.getByRole('heading', { name: 'A recorded running task' });
    fireEvent.keyDown(document, { key: 'k', ctrlKey: true });
    await user.type(screen.getByRole('textbox', { name: 'Search tasks' }), 'running{Enter}');
    expect(title).toHaveFocus();
  });
  it('previews only a chosen quick-context summary then creates a real draft without model replies', async () => {
    const user = userEvent.setup(); render(<App />);
    await screen.findAllByTestId('task-card');
    await user.click(screen.getByRole('button', { name: 'Quick chat' }));
    expect(screen.queryByRole('button', { name: 'Send message · Unavailable' })).toBeNull();
    await user.click(screen.getByText('Create task from notes'));
    await user.type(screen.getByLabelText('Draft context'), 'Selected context <script>unsafe()</script>');
    await user.click(screen.getByRole('button', { name: 'Turn into task' }));
    expect(screen.getByRole('region', { name: 'Create a task from this summary' })).toBeVisible();
    expect(api.create).not.toHaveBeenCalled();
    await user.clear(screen.getByLabelText('Selected summary'));
    await user.type(screen.getByLabelText('Selected summary'), 'Only this reviewed summary');
    vi.mocked(api.create).mockResolvedValue({ ...draft, goal: 'Only this reviewed summary' });
    await user.click(screen.getByRole('button', { name: 'Create task draft' }));
    await waitFor(() => expect(api.create).toHaveBeenCalledWith('Only this reviewed summary', expect.any(String)));
    expect(sessionApi.sessionsSend).not.toHaveBeenCalled();
    expect(document.querySelector('script')).toBeNull();
  });
  it('shows a reopened receipt once and requires acknowledgement before another send', async () => {
    const user = userEvent.setup();
    const session: ManagedSession = { id: 'session-ready', task_id: draft.id, project_id: 'project', workspace_id: 'workspace', connection_id: 'connection', grant_id: 'grant', state: 'ready', revision: 3, native_session_id: 'native', created_at: date, updated_at: date, last_error: null, turn_state: 'completed' };
    const receipt = { task_id: draft.id, session_id: session.id, request_key: 'saved-key', turn_id: 'original-turn', text: 'Already recorded message' };
    const snapshot = { tasks: [draft], sequence: 1, api_version: 1, database_schema_version: 19 };
    vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, task_message_recovery: { pending_sessions: [], recovered: [receipt] } });
    vi.mocked(sessionApi.sessionsList).mockResolvedValue([session]);
    vi.mocked(api.events).mockResolvedValue({ events: [{
      sequence: 1, event_id: 'event', aggregate_id: session.id, revision: 3,
      kind: 'session.message_queued', occurred_at: date, source: 'user_action',
      payload: { turn_id: receipt.turn_id, text: receipt.text },
    }], next_cursor: 1, sequence: 1, gap: false });
    vi.mocked(request).mockImplementation(async (command,args) => command === 'tasks_history' ? {
      task_id: args?.taskId, next_cursor: null,
      events: args?.after ? [] : [{sequence: 1, event_id: 'event', aggregate_id: session.id, revision: 3,
        kind: 'session.message_queued', occurred_at: date, source: 'user_action',
        payload: { turn_id: receipt.turn_id, text: receipt.text }}],
    } as never : undefined as never);
    vi.mocked(acknowledgeTaskMessage).mockImplementation(async () => {
      vi.mocked(api.snapshot).mockResolvedValue({ ...snapshot, task_message_recovery: { pending_sessions: [], recovered: [] } });
      return null;
    });

    render(<App />);
    await user.click(await screen.findByRole('button', { name: 'Task message receipt recovered' }));
    expect(await screen.findByRole('heading', { name: draft.goal })).toBeVisible();
    expect(screen.getAllByText(receipt.text)).toHaveLength(1);
    expect(screen.getByText('Mark the recovered receipt as seen before sending another message.')).toBeVisible();
    expect(screen.queryByText('Message outcome unknown. Reconcile the session before sending again.')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Task message')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Mark as seen' }));
    await waitFor(() => expect(screen.getByLabelText('Task message')).toBeEnabled());
    expect(acknowledgeTaskMessage).toHaveBeenCalledExactlyOnceWith(session.id, receipt.request_key);
    expect(screen.getAllByText(receipt.text)).toHaveLength(1);
    expect(sessionApi.sessionsSend).not.toHaveBeenCalled();
  });

  it('keeps an uncertain task-composer send blocked and preserves the exact user text', async () => {
    const session: ManagedSession = { id: 'session-ready', task_id: draft.id, project_id: 'project', workspace_id: 'workspace', connection_id: 'connection', grant_id: 'grant', state: 'ready', revision: 2, native_session_id: 'native', created_at: date, updated_at: date, last_error: null, turn_state: null };
    vi.mocked(sessionApi.sessionsList).mockResolvedValue([session]);
    vi.mocked(sessionApi.sessionsGet).mockResolvedValue(session);vi.mocked(api.taskGet).mockResolvedValue(draft);
    vi.mocked(sessionApi.sessionsSend).mockRejectedValue(new DaemonError('OUTCOME_UNKNOWN', 'Write outcome is unknown', 'unknown'));
    const user = userEvent.setup(); render(<App />);
    await user.click(await screen.findByRole('button', { name: `Open task: ${draft.goal}` }));
    await user.type(screen.getByLabelText('Task message'), 'Do not replay this text');
    await user.click(screen.getByRole('button', { name: 'Send message' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Write outcome is unknown');
    expect(screen.getByLabelText('Task message')).toHaveValue('Do not replay this text');
    expect(screen.getByLabelText('Task message')).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Send message' })).toBeDisabled();
    vi.mocked(sessionApi.sessionsList).mockResolvedValue([{ ...session, state: 'running', revision: 3 }]);
    await user.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(await screen.findByText('The last turn has no confirmed result. Check its recorded state before sending again.')).toBeVisible();
    expect(screen.getByLabelText('Task message')).toHaveValue('Do not replay this text');
    expect(screen.getByRole('button', { name: 'Send message' })).toBeDisabled();
    expect(sessionApi.sessionsSend).toHaveBeenCalledExactlyOnceWith(session, 'Do not replay this text', expect.any(String));
  });
});

describe('Task conversation live feedback', () => {
  const session: ManagedSession = { id: 'home-session', task_id: draft.id, project_id: 'project',
    workspace_id: 'workspace', connection_id: 'connection', grant_id: 'grant', state: 'ready',
    revision: 2, native_session_id: 'native', created_at: date, updated_at: date, last_error: null, turn_state: null };

  function bindSession() {
    vi.mocked(sessionApi.sessionsList).mockResolvedValue([session]);
    vi.mocked(sessionApi.sessionsGet).mockResolvedValue(session);
    vi.mocked(api.taskGet).mockResolvedValue(draft);
    vi.mocked(acknowledgeTaskMessage).mockResolvedValue(null);
  }

  it('submits once, displays a real reply, and never substitutes a full workspace refresh for a transcript update', async () => {
    bindSession();
    let finish!: (value: ManagedSession) => void;
    vi.mocked(sessionApi.sessionsSend).mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const text = draft.goal;
    const retained: JournalEvent[] = [];
    vi.mocked(request).mockImplementation(async (command, args) => command === 'tasks_history' ? {
      task_id: args?.taskId, events: args?.taskId === draft.id ? retained.filter(row => row.sequence > Number(args?.after ?? 0)) : [],
      next_cursor: null,
    } as never : undefined as never);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole('button', { name: `Open task: ${draft.goal}` }));
    const input = await screen.findByLabelText('Task message');
    await user.type(input, text);
    await user.keyboard('{Enter}{Enter}');
    expect(await screen.findByText('Submitting…')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Send message' })).toBeDisabled();
    await waitFor(() => expect(sessionApi.sessionsSend).toHaveBeenCalledExactlyOnceWith(session, text, expect.any(String)));
    expect(input).toHaveFocus();
    retained.push({ sequence: 2, event_id: 'queued', aggregate_id: session.id, revision: 3,
      kind: 'session.message_queued', occurred_at: date, source: 'user_action', payload: { turn_id: 'turn', text } });
    await waitFor(() => expect(vi.mocked(request).mock.calls.filter(([command]) => command === 'tasks_history').length).toBeGreaterThan(1), { timeout: 3000 });
    expect(screen.getAllByText(text, { selector: 'article p' })).toHaveLength(1);
    expect(screen.getByText('Submitting…')).toBeVisible();
    retained.push({ sequence: 3, event_id: 'first-progress', aggregate_id: session.id, revision: 4,
      kind: 'session.update', occurred_at: date, source: 'provider_runtime',
      payload: { update: { kind: { kind: 'agent_text', text: 'I found the missing total.' } } } });
    await act(async () => finish({ ...session, state: 'running', revision: 5 }));
    expect(await screen.findByText('I found the missing total.')).toBeVisible();
    expect(screen.getAllByText(text, { selector: 'article p' })).toHaveLength(1);
    expect(screen.queryByText('Submitting…')).toBeNull();
    expect(input).toHaveValue('');
    expect(input).toHaveFocus();
    expect(api.snapshot).toHaveBeenCalledTimes(1);
  });

  it('keeps the failed input with its original task across quick navigation and restores canvas and tab scroll', async () => {
    bindSession();
    let fail!: (error: Error) => void;
    vi.mocked(sessionApi.sessionsSend).mockImplementation(() => new Promise((_, reject) => { fail = reject; }));
    const user = userEvent.setup();
    const { container } = render(<App />);
    const opener = await screen.findByRole('button', { name: `Open task: ${draft.goal}` });
    const scroll = container.querySelector<HTMLElement>('.page-scroll')!;
    scroll.scrollTop = 240;
    await user.click(opener);
    expect(screen.getByRole('heading', { name: draft.goal })).toHaveFocus();
    await user.type(await screen.findByLabelText('Task message'), 'Keep my draft');
    await user.click(screen.getByRole('button', { name: 'Send message' }));
    await waitFor(() => expect(sessionApi.sessionsSend).toHaveBeenCalledTimes(1));
    scroll.scrollTop = 124;
    await user.click(screen.getByRole('tab', { name: 'Artifacts' }));
    expect(scroll.scrollTop).toBe(0);
    await user.click(screen.getByRole('tab', { name: 'Conversation' }));
    expect(scroll.scrollTop).toBe(124);
    await user.click(screen.getByRole('button', { name: 'Back to tasks' }));
    expect(scroll.scrollTop).toBe(240);
    expect(screen.getByRole('button', { name: `Open task: ${draft.goal}` })).toHaveFocus();
    await user.click(screen.getByRole('button', { name: `Open task: ${running.goal}` }));
    expect(screen.queryByText('Submitting…')).toBeNull();
    await act(async () => fail(new DaemonError('STALE_REVISION', 'The session changed', 'not_started')));
    expect(screen.queryByText('The session changed')).toBeNull();
    await user.click(screen.getByRole('button', { name: 'Back to tasks' }));
    await user.click(screen.getByRole('button', { name: `Open task: ${draft.goal}` }));
    expect(screen.getByLabelText('Task message')).toHaveValue('Keep my draft');
    expect(screen.getByRole('alert')).toHaveTextContent('The session changed');
    expect(sessionApi.sessionsSend).toHaveBeenCalledTimes(1);
  });

  it('retains the selected draft through disconnect and reconciles from a new snapshot before sending', async () => {
    bindSession();
    const connected = { tasks: [draft, running], sequence: 1, api_version: 1, database_schema_version: 19 };
    vi.mocked(api.snapshot).mockResolvedValueOnce(connected).mockRejectedValueOnce(new DaemonError('BACKGROUND_OFFLINE', 'Socket disconnected', 'none')).mockResolvedValue(connected);
    vi.mocked(api.events).mockImplementation(async cursor => {
      if (cursor === 1 && vi.mocked(api.snapshot).mock.calls.length === 1) {
        throw new DaemonError('PROVIDER_DISCONNECTED', 'Socket disconnected', 'none');
      }
      return { events: [], next_cursor: 1, sequence: 1, gap: false };
    });
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole('button', { name: `Open task: ${draft.goal}` }));
    await user.type(await screen.findByLabelText('Task message'), 'Preserved during disconnect');
    expect(await screen.findAllByText('Background disconnected', undefined, { timeout: 3500 })).not.toHaveLength(0);
    const input = screen.getByLabelText('Task message');
    expect(input).toHaveValue('Preserved during disconnect');
    expect(input).toBeDisabled();
    await user.click(screen.getByRole('button', { name: 'Retry connection' }));
    await waitFor(() => expect(screen.getByLabelText('Task message')).not.toHaveAttribute('readonly'));
    expect(screen.getByLabelText('Task message')).toHaveValue('Preserved during disconnect');
    expect(sessionApi.sessionsSend).not.toHaveBeenCalled();
  });

  it('reads a cursor delta and only refreshes the affected session projection', async () => {
    bindSession();
    const event: JournalEvent = { sequence: 2, event_id: 'progress', aggregate_id: session.id, revision: 3,
      kind: 'session.update', occurred_at: date, source: 'provider_runtime',
      payload: { update: { kind: { kind: 'agent_text', text: 'Verified result from the journal.' } } } };
    vi.mocked(api.snapshot).mockResolvedValue({ tasks: [{ ...draft, state: 'running' }, running], sequence: 1, api_version: 1, database_schema_version: 19 });
    vi.mocked(api.events).mockImplementation(async cursor => cursor === 1
      ? { events: [event], next_cursor: 2, sequence: 2, gap: false }
      : { events: cursor === 0 ? [{ ...event, sequence: 1, kind: 'task.created', event_id: 'created', aggregate_id: draft.id }] : [],
          next_cursor: Math.max(1, cursor), sequence: Math.max(1, cursor), gap: false });
    vi.mocked(sessionApi.sessionsGet).mockResolvedValue({ ...session, revision: 3 });
    render(<App />);
    await screen.findAllByTestId('task-card');
    expect(await screen.findByText('Verified result from the journal.', undefined, { timeout: 4000 })).toBeVisible();
    expect(sessionApi.sessionsGet).toHaveBeenCalledExactlyOnceWith(session.id);
    expect(api.taskGet).not.toHaveBeenCalled();
    expect(sessionApi.sessionsList).toHaveBeenCalledTimes(1);
    expect(api.snapshot).toHaveBeenCalledTimes(1);
  });
});
