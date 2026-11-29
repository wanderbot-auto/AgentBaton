import { choosePickerOption, openPicker } from './test-picker';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, it, vi } from 'vitest';
import { Connections } from './Connections';
import { sessionApi, type NamedConnection } from './session-api';
import { DaemonError } from './api';
import { sessionMessages } from './session-i18n';
vi.mock('./session-api', () => ({ sessionApi: { connectionsList: vi.fn(), connectionsDiscover: vi.fn(), connectionsRegister: vi.fn() } }));
beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([]);
  vi.mocked(sessionApi.connectionsDiscover).mockResolvedValue([]);
});
async function selectedImport() {
  const user = userEvent.setup();
  render(<Connections language="en" connected />);
  await user.type(screen.getByLabelText('Connection name'), 'restricted');
  await user.type(screen.getByLabelText('Canonical executable path'), '/generated/adapter');
  await choosePickerOption(user, screen.getByLabelText('Protocol route'), 'claude_code');
  await choosePickerOption(user, screen.getByLabelText('Configuration source'), 'claude_restrictions');
  await user.type(screen.getByLabelText('Canonical Claude settings file'), '/selected/settings.json');
  return user;
}
it('offers only the supported explicit source and sends its file through native registration', async () => {
  vi.mocked(sessionApi.connectionsRegister).mockRejectedValue(new DaemonError('PERMISSION_DENIED', 'Cancelled', 'not_started'));
  const user = await selectedImport();
  expect(screen.getByText(/Only disabledMcpjsonServers is imported/)).toBeVisible();
  await user.click(screen.getByRole('button', { name: 'Register and run version probe' }));
  await waitFor(() => expect(sessionApi.connectionsRegister).toHaveBeenCalledWith('restricted', '/generated/adapter', [], expect.any(String), 'claude_code', '/selected/settings.json'));
  await choosePickerOption(user, screen.getByLabelText('Protocol route'), 'codex');
  expect(screen.queryByLabelText('Canonical Claude settings file')).not.toBeInTheDocument();
  openPicker(screen.getByLabelText('Configuration source')); expect(screen.queryByRole('option', { name: 'Import Claude MCP restrictions' })).not.toBeInTheDocument();
  expect(screen.getByLabelText('Configuration source')).toHaveAttribute('data-picker-value', 'default');
});
it('keeps the original import key after an uncertain commit followed by native cancellation', async () => {
  vi.mocked(sessionApi.connectionsRegister)
    .mockRejectedValueOnce(new DaemonError('OUTCOME_UNKNOWN', 'Unknown response', 'unknown'))
    .mockRejectedValueOnce(new DaemonError('PERMISSION_DENIED', 'Cancelled review', 'not_started'))
    .mockRejectedValueOnce(new DaemonError('OUTCOME_UNKNOWN', 'Still unknown', 'unknown'));
  const user = await selectedImport();
  const button = screen.getByRole('button', { name: 'Register and run version probe' });
  for (const text of ['Unknown response', 'Cancelled review', 'Still unknown']) {
    await user.click(button); await screen.findByText(new RegExp(text));
    expect(screen.getByRole('alert')).toHaveTextContent(sessionMessages.en.uncertain);
  }
  const calls = vi.mocked(sessionApi.connectionsRegister).mock.calls;
  expect(calls).toHaveLength(3); expect(calls[1]).toEqual(calls[0]); expect(calls[2]).toEqual(calls[0]);
});
it('renews review after definite source drift without a prior uncertain commit', async () => {
  vi.mocked(sessionApi.connectionsRegister)
    .mockRejectedValueOnce(new DaemonError('INPUT_CHANGED', 'Source changed', 'not_started'))
    .mockRejectedValueOnce(new DaemonError('PERMISSION_DENIED', 'Cancelled review', 'not_started'));
  const user = await selectedImport();
  const button = screen.getByRole('button', { name: 'Register and run version probe' });
  await user.click(button); await screen.findByText('Source changed');
  await user.click(button); await screen.findByText('Cancelled review');
  const calls = vi.mocked(sessionApi.connectionsRegister).mock.calls;
  expect(calls).toHaveLength(2); expect(calls[1][3]).not.toEqual(calls[0][3]); expect(calls[1][5]).toEqual(calls[0][5]);
});
it('does not send an empty selected source', async () => {
  const user = await selectedImport();
  await user.clear(screen.getByLabelText('Canonical Claude settings file'));
  expect(screen.getByRole('button', { name: 'Register and run version probe' })).toBeDisabled();
  expect(sessionApi.connectionsRegister).not.toHaveBeenCalled();
});

it('selects only Codex top-level policy fields through the same native review and replay workflow', async () => {
  vi.mocked(sessionApi.connectionsRegister)
    .mockRejectedValueOnce(new DaemonError('OUTCOME_UNKNOWN', 'Unknown policy registration', 'unknown'))
    .mockRejectedValueOnce(new DaemonError('PERMISSION_DENIED', 'Cancelled policy review', 'not_started'));
  const user = userEvent.setup();
  render(<Connections language="en" connected />);
  await user.type(screen.getByLabelText('Connection name'), 'policy');
  await user.type(screen.getByLabelText('Canonical executable path'), '/generated/codex');
  await choosePickerOption(user, screen.getByLabelText('Protocol route'), 'codex');
  await choosePickerOption(user, screen.getByLabelText('Configuration source'), 'codex_policy');
  expect(screen.getByText(/all other settings are not imported/)).toBeVisible();
  await user.type(screen.getByLabelText('Canonical Codex TOML file'), '/selected/config.toml');
  const button = screen.getByRole('button', { name: 'Register and run version probe' });
  await user.click(button); await screen.findByText(/Unknown policy registration/);
  await user.click(button); await screen.findByText(/Cancelled policy review/);
  const calls = vi.mocked(sessionApi.connectionsRegister).mock.calls;
  expect(calls).toHaveLength(2); expect(calls[1]).toEqual(calls[0]);
  expect(calls[0]).toEqual(['policy', '/generated/codex', [], expect.any(String), 'codex', '/selected/config.toml']);
  expect(screen.getByRole('alert')).toHaveTextContent(sessionMessages.en.uncertain);
  await choosePickerOption(user, screen.getByLabelText('Protocol route'), 'custom_acp');
  expect(screen.queryByLabelText('Canonical Codex TOML file')).not.toBeInTheDocument();
  openPicker(screen.getByLabelText('Configuration source')); expect(screen.queryByRole('option', { name: 'Import Codex execution policy' })).not.toBeInTheDocument();
});

it('discovers supported agents without running one until selected and binds the native probe to that installation', async () => {
  const user = userEvent.setup();
  vi.mocked(sessionApi.connectionsDiscover).mockResolvedValue([
    { provider: 'codex', executable: '/generated/bin/codex', status: 'detected' },
    { provider: 'claude_code', executable: '/generated/bin/claude', status: 'adapter_required' },
    { provider: 'qoder', executable: '/generated/bin/qodercli', status: 'detected' },
  ]);
  const qoder: NamedConnection = {
    id: 'qoder-connection', provider: 'qoder', name: 'Qoder CLI', executable: '/generated/bin/qodercli',
    executable_sha256: 'a'.repeat(64), arguments: [], environment_id: 'env', identity_ref: 'unknown:qoder',
    config_revision: 'config', host_id: 'local', approval_id: 'reviewed', probe_state: 'ready',
    revision: 2, capability_snapshot_id: 'capability', identity_status: 'unknown',
    config_status: 'private_environment_not_sandbox', created_at: '2026-11-29T18:00:00Z',
    version_evidence: {
      source: 'selected_executable_version_probe', executable_sha256: 'a'.repeat(64),
      observed_at_unix_ms: 1, state: 'succeeded', version_line: 'qodercli 1.2.3',
      exit_code: 0, stdout_bytes: 13, stderr_bytes: 0, process_reaped: true,
    },
  };
  vi.mocked(sessionApi.connectionsRegister).mockResolvedValue(qoder);
  render(<Connections language="en" connected registrationOnly />);
  const discovery = within(screen.getByRole('region', { name: 'Local agents' }));
  const codexPath = await discovery.findByText('/generated/bin/codex');
  const manual = screen.getByText('Add manually').closest('details')!;
  expect(manual).not.toHaveAttribute('open');
  const pathToggle = within(codexPath.closest('details')!).getByText('Program path');
  expect(pathToggle.closest('details')).not.toHaveAttribute('open');
  await user.click(pathToggle);
  expect(pathToggle.closest('details')).toHaveAttribute('open');
  expect(discovery.getByText(/Install the Claude Agent ACP adapter/)).toBeVisible();
  const claude = discovery.getByText('/generated/bin/claude').closest('li')!;
  expect(within(claude).queryByRole('button', { name: /^Add and probe/ })).toBeNull();
  expect(sessionApi.connectionsRegister).not.toHaveBeenCalled();

  const row = discovery.getByText('/generated/bin/qodercli').closest('li')!;
  await user.click(within(row).getByRole('button', { name: /^Add and probe/ }));
  await discovery.findByText('qodercli 1.2.3');
  expect(sessionApi.connectionsRegister).toHaveBeenCalledExactlyOnceWith(
    'Qoder CLI', '/generated/bin/qodercli', [], expect.any(String), 'qoder',
  );
  expect(within(row).queryByRole('button', { name: /^Add and probe/ })).toBeNull();
});

it('keeps manual registration available during a failed scan and can retry discovery', async () => {
  const user = userEvent.setup();
  vi.mocked(sessionApi.connectionsDiscover)
    .mockRejectedValueOnce(new Error('Scan unavailable'))
    .mockResolvedValueOnce([{ provider: 'claude_code', executable: '/generated/claude-agent-acp', status: 'detected' }]);
  vi.mocked(sessionApi.connectionsRegister).mockRejectedValue(new DaemonError('PERMISSION_DENIED', 'Cancelled', 'not_started'));
  render(<Connections language="en" connected registrationOnly />);
  expect(await screen.findByText('Scan failed. Try again or add an agent manually.')).toBeVisible();
  expect(screen.getByLabelText('Canonical executable path')).toBeVisible();
  await user.click(screen.getByRole('button', { name: 'Scan again' }));
  const candidate = await screen.findByRole('button', { name: /^Add and probe/ });
  await user.click(candidate);
  expect(await screen.findByRole('alert')).toHaveTextContent('Cancelled');
  expect(sessionApi.connectionsRegister).toHaveBeenCalledExactlyOnceWith(
    'Claude Code', '/generated/claude-agent-acp', [], expect.any(String), 'claude_code',
  );
});
