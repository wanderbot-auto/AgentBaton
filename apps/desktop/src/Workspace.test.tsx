import { act, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import { App } from './App';
import { api, type JournalEvent, type Task } from './api';
import { sessionApi } from './session-api';
import { managedSkillFixture } from './managed-skills-test-fixtures';

vi.mock('./api', async importOriginal => ({
  ...await importOriginal<typeof import('./api')>(),
  api: { snapshot: vi.fn(), events: vi.fn(), projectsList: vi.fn(), create: vi.fn() },
}));
vi.mock('./session-api', () => ({ sessionApi: { connectionsList: vi.fn(), sessionsList: vi.fn() } }));
vi.mock('./recovery-center-api', async importOriginal => ({
  ...await importOriginal<typeof import('./recovery-center-api')>(),
  recoveryCenterApi: { list: vi.fn(async () => []) },
}));

const task: Task = {
  id: 'workspace-task', goal: 'Review the working draft', state: 'draft', revision: 1,
  created_at: '2026-11-29T00:00:00Z', updated_at: '2026-11-29T00:00:00Z',
};
const { derived } = managedSkillFixture();
const skillEvent: JournalEvent = {
  event_id: 'skill-created', sequence: 1, kind: 'connection.managed_skill_created',
  aggregate_id: derived.id, revision: 1, occurred_at: task.created_at,
  payload: { preview_digest: 'fixture-digest' }, source: 'local_owner_confirmation',
};

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
  localStorage.setItem('agentbaton.language', 'en');
  vi.mocked(api.snapshot).mockResolvedValue({ tasks: [task], sequence: 1, api_version: 1, database_schema_version: 19 });
  vi.mocked(api.events).mockResolvedValue({ events: [], sequence: 1, next_cursor: 1, gap: false });
  vi.mocked(api.projectsList).mockResolvedValue([]);
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([derived]);
  vi.mocked(sessionApi.sessionsList).mockResolvedValue([]);
});

it('switches tools directly, restores focus and preserves the current task', async () => {
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole('button', { name: /Open task: Review the working draft/ }));
  const thread = screen.getByTestId('task-thread');
  const dock = within(screen.getByRole('navigation', { name: 'Workspace tools' }));
  const capabilities = dock.getByRole('button', { name: 'Capabilities' });
  await user.click(capabilities);
  expect(screen.getByRole('dialog', { name: 'Capabilities' })).toBeVisible();
  expect(thread.closest('.shell')).toHaveAttribute('inert');
  expect(screen.getByRole('button', { name: 'Close' })).toHaveFocus();
  const history = dock.getByRole('button', { name: 'History' });
  await user.click(history);
  expect(screen.getByRole('dialog', { name: 'History' })).toBeVisible();
  expect(capabilities).toHaveAttribute('aria-expanded', 'false');
  await user.keyboard('{Escape}');
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(history).toHaveFocus();
  expect(thread).toBeVisible();
  expect(thread.closest('.shell')).not.toHaveAttribute('inert');
  await user.click(history);
  await user.click(history);
  expect(screen.queryByRole('dialog')).toBeNull();
  await user.click(capabilities);
  fireEvent.click(document.querySelector('.workspace-scrim')!);
  expect(capabilities).toHaveFocus();
});

it('re-reads journal events on entry and shows the connection and the underlying event', async () => {
  const user = userEvent.setup();
  render(<App />);
  await screen.findByRole('button', { name: /Open task: Review/ });
  vi.mocked(api.events).mockResolvedValue({ events: [skillEvent], sequence: 1, next_cursor: 1, gap: false });
  await user.click(screen.getByRole('button', { name: 'History' }));
  const history = within(screen.getByRole('dialog', { name: 'History' }));
  const entry = await history.findByText('Managed Skill connection recorded');
  await user.click(history.getByRole('button', { name: 'Capabilities' }));
  expect(history.getByRole('button', { name: 'Capabilities' })).toHaveAttribute('aria-pressed', 'true');
  expect(history.getByText(derived.name)).toBeVisible();
  await user.click(entry);
  expect(history.getByText(skillEvent.kind)).toBeVisible();
  expect(history.getByText(/fixture-digest/)).toBeVisible();
});

it('shows only session-bound MCP observations in capability history', async () => {
  const user = userEvent.setup();
  const mcpEvent: JournalEvent = {
    ...skillEvent, event_id: 'tool-finished', sequence: 2, kind: 'session.mcp_tool_observed',
    aggregate_id: 'owned-session', source: 'provider_runtime',
    payload: {
      session_id: 'owned-session', connection_id: 'managed-connection', attempt_id: 'attempt',
      config_revision: 'approved-config', runtime_snapshot_id: 'observed-snapshot',
      turn_id: 'local-turn', native_turn_ref: 'a'.repeat(64), tool_call_ref: 'b'.repeat(64),
      server: 'notes', tool: 'read_note', state: 'completed',
    },
  };
  const forgedEvent: JournalEvent = {
    ...mcpEvent, event_id: 'untrusted-tool', sequence: 3, source: 'external_text',
    payload: { ...(mcpEvent.payload as object), arguments: 'untrusted-fixture-secret' },
  };
  const wrongSession: JournalEvent = {
    ...mcpEvent, event_id: 'wrong-session', sequence: 4, aggregate_id: 'other-session',
  };
  vi.mocked(api.events).mockResolvedValue({
    events: [mcpEvent, forgedEvent, wrongSession], sequence: 4, next_cursor: 4, gap: false,
  });
  render(<App />);
  await user.click(await screen.findByRole('button', { name: 'History' }));
  const history = within(screen.getByRole('dialog', { name: 'History' }));
  await user.click((await history.findAllByText('Recorded event'))[0]);
  expect(history.queryByText(/untrusted-fixture-secret/)).toBeNull();
  await user.click(history.getByRole('button', { name: 'Capabilities' }));
  const observation = await history.findByText('MCP tool completed');
  expect(history.queryByText('Recorded event')).toBeNull();
  expect(history.getByText('notes / read_note')).toBeVisible();
  await user.click(observation);
  expect(history.getByText(/observed-snapshot/)).toBeVisible();
  expect(history.getByText(/approved-config/)).toBeVisible();
});

it('exposes the history loading, failed-read and retry states in the panel', async () => {
  render(<App />);
  await screen.findByRole('button', { name: /Open task: Review/ });
  let reject!: (reason: Error) => void;
  vi.mocked(api.events).mockReturnValueOnce(new Promise((_, fail) => { reject = fail; }));
  fireEvent.click(screen.getByRole('button', { name: 'History' }));
  const history = within(screen.getByRole('dialog', { name: 'History' }));
  expect(history.getByText('Loading history…')).toBeVisible();
  expect(history.getByRole('button', { name: 'Refresh' })).toBeDisabled();
  reject(new Error('events read unavailable'));
  expect(await history.findByRole('alert')).toHaveTextContent('Could not load the latest history.');
  vi.mocked(api.events).mockResolvedValue({ events: [skillEvent], sequence: 1, next_cursor: 1, gap: false });
  fireEvent.click(history.getByRole('button', { name: 'Refresh' }));
  expect(await history.findByText('Managed Skill connection recorded')).toBeVisible();
  expect(history.queryByRole('alert')).toBeNull();
});

it('switches the document palette with keyboard and persists it across workspace mounts', async () => {
  const user = userEvent.setup();
  const app = render(<App />);
  await user.click(await screen.findByRole('button', { name: 'Configuration' }));
  const configuration = screen.getByRole('dialog', { name: 'Configuration' });
  expect(configuration.querySelectorAll('.workspace-settings > div')).toHaveLength(2);
  expect(within(configuration).getByLabelText('Language')).toBeVisible();
  expect(within(configuration).queryByRole('button', { name: 'Background' })).toBeNull();
  expect(within(configuration).queryByRole('button', { name: 'Recovery' })).toBeNull();
  expect(within(configuration).getByRole('button', { name: 'Hosts' })).toBeVisible();
  const appearance = within(screen.getByRole('radiogroup', { name: 'Appearance' }));
  const names = ['One Half Dark', '0x96f', 'Gruvbox Dark', 'Catppuccin Latte'];
  const choices = appearance.getAllByRole('radio');
  expect(choices).toHaveLength(names.length);
  for (const choice of choices) {
    const preview = choice.closest('label')?.querySelector('.workspace-theme-preview');
    expect(preview?.children).toHaveLength(1);
    expect(preview?.firstElementChild).toHaveClass('workspace-theme-preview-task');
  }
  expect(appearance.getByRole('radio', { name: names[0] })).toBeChecked();
  expect(document.documentElement).toHaveAttribute('data-workspace-theme', 'one-half-dark');

  for (const [id, name] of [
    ['0x96f', names[1]], ['gruvbox-dark', names[2]], ['catppuccin-latte', names[3]],
  ]) {
    const radio = appearance.getByRole('radio', { name });
    radio.focus();
    await user.keyboard(' ');
    expect(radio).toBeChecked();
    expect(document.documentElement).toHaveAttribute('data-workspace-theme', id);
    expect(localStorage.getItem('agentbaton.theme')).toBe(id);
  }

  await user.keyboard('{Escape}');
  await user.click(screen.getByRole('button', { name: 'Projects & workspaces' }));
  const projects = screen.getByRole('dialog', { name: 'Projects & workspaces' });
  expect(document.body).toContainElement(projects);
  expect(projects.closest('[data-workspace-theme]')).toBe(document.documentElement);
  expect(document.documentElement).toHaveAttribute('data-workspace-theme', 'catppuccin-latte');
  app.unmount();

  render(<App />);
  await user.click(await screen.findByRole('button', { name: 'Configuration' }));
  expect(screen.getByRole('radio', { name: 'Catppuccin Latte' })).toBeChecked();
});

it('falls back to One Half Dark for an unrecognized stored theme', async () => {
  localStorage.setItem('agentbaton.theme', 'unsupported-theme');
  render(<App />);
  await userEvent.click(await screen.findByRole('button', { name: 'Configuration' }));
  expect(screen.getByRole('radio', { name: 'One Half Dark' })).toBeChecked();
  expect(document.documentElement).toHaveAttribute('data-workspace-theme', 'one-half-dark');
});

it('keeps task shortcuts and stores the real language setting', async () => {
  const user = userEvent.setup();
  render(<App />);
  await screen.findByRole('button', { name: /Open task: Review/ });
  await user.click(screen.getByRole('button', { name: 'History' }));
  await user.keyboard('{Control>}k{/Control}');
  expect(screen.queryByRole('dialog', { name: 'History' })).toBeNull();
  expect(screen.getByRole('dialog', { name: 'Search tasks' })).toBeVisible();
  await user.keyboard('{Escape}{Control>}n{/Control}');
  expect(screen.getByLabelText('Task goal')).toHaveFocus();
  await user.type(screen.getByLabelText('Task goal'), 'A draft to keep');
  await user.keyboard('{Escape}');
  const projects = screen.getByRole('button', { name: 'Projects & workspaces' });
  await user.click(projects);
  expect(screen.getByRole('dialog', { name: 'Projects & workspaces' })).toBeVisible();
  await user.keyboard('{Escape}');
  expect(projects).toHaveFocus();
  await user.click(screen.getByRole('button', { name: 'Configuration' }));
  await user.selectOptions(screen.getByLabelText('Language'), 'zh');
  expect(await screen.findByRole('dialog', { name: '配置' })).toBeVisible();
  expect(localStorage.getItem('agentbaton.language')).toBe('zh');
  await user.keyboard('{Escape}');
  await user.keyboard('{Control>}n{/Control}');
  expect(screen.getByRole('dialog', { name: '新建任务' }).querySelector('textarea')).toHaveValue('A draft to keep');
});


it('opens the focused creation guide while connecting and blocks writes until connected', async () => {
  const snapshot = { tasks: [task], sequence: 1, api_version: 1, database_schema_version: 19 };
  let connected!: () => void;
  vi.mocked(api.snapshot).mockReturnValueOnce(new Promise(resolve => { connected = () => resolve(snapshot); }));
  const user = userEvent.setup();
  render(<App />);
  await user.keyboard('{Control>}n{/Control}');
  const guide = within(screen.getByRole('dialog', { name: 'New task' }));
  expect(guide.getByLabelText('Task goal')).toHaveFocus();
  await user.type(guide.getByLabelText('Task goal'), 'Draft while connecting');
  expect(guide.getByRole('button', { name: 'Save draft' })).toBeDisabled();
  expect(api.create).not.toHaveBeenCalled();
  await act(async () => connected());
  expect(guide.getByRole('button', { name: 'Save draft' })).toBeEnabled();
  expect(api.create).not.toHaveBeenCalled();
});

it('shows observed state without inventing a running task percentage', async () => {
  const user = userEvent.setup();
  vi.mocked(api.snapshot).mockResolvedValue({
    tasks: [task, { ...task, id: 'active-task', goal: 'Check the ongoing task', state: 'running' }],
    sequence: 1, api_version: 1, database_schema_version: 19,
  });
  render(<App />);
  const draft = await screen.findByRole('button', { name: /Review the working draft/ });
  const newCard = screen.getByTestId('new-task-card');
  expect(draft.parentElement?.firstElementChild).toBe(newCard);
  expect(screen.queryByLabelText('Task goal')).toBeNull();
  expect(screen.queryByTestId('task-message-form')).toBeNull();
  await user.click(newCard);
  expect(screen.getByRole('dialog', { name: 'New task' })).toBeVisible();
  expect(api.create).not.toHaveBeenCalled();
  await user.keyboard('{Escape}');
  expect(newCard).toHaveFocus();
  const active = screen.getByRole('button', { name: /Check the ongoing task/ });
  expect(draft).toHaveAccessibleDescription('Draft · Completion progress 0%');
  expect(active).toHaveAccessibleDescription('Running · Completion progress Unknown');
  expect(within(draft).getByText('0%')).toBeVisible();
  expect(within(active).getByText('—')).toBeVisible();
  await user.click(draft);
  expect(screen.getByRole('heading', { name: task.goal })).toHaveFocus();
  expect(within(screen.getByRole('complementary', { name: 'Task overview' })).getByText('0%')).toBeVisible();
  await user.click(screen.getByRole('button', { name: 'Back to tasks' }));
  expect(screen.getByRole('button', { name: /Review the working draft/ })).toHaveFocus();
});

it('loads drafts added by another client when the task workspace regains focus', async () => {
  vi.mocked(api.snapshot).mockResolvedValue({ tasks: [], sequence: 0, api_version: 1, database_schema_version: 19 });
  render(<App />);
  await screen.findByText('Local daemon connected');
  vi.mocked(api.snapshot).mockResolvedValue({ tasks: [task], sequence: 1, api_version: 1, database_schema_version: 19 });
  fireEvent.focus(window);
  expect(await screen.findByRole('button', { name: 'Open task: ' + task.goal })).toBeVisible();
});
