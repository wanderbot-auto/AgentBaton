import {managedMcpsApi} from './managed-mcps-api';
import {managedSkillsApi} from './managed-skills-api';
import {managedMcpFixture} from './managed-mcps-test-fixtures';
import {managedMcpMessages} from './managed-mcps-i18n';
import {act,fireEvent,render,screen,waitFor,within} from '@testing-library/react';
import {beforeEach,expect,it,vi} from 'vitest';
import {App} from './App';
import {api,clientRecoveryRequiredEvent} from './api';
import {sessionApi} from './session-api';
import {recoveryCenterApi} from './recovery-center-api';
import {recoveryMarker,recoveryOutcome} from './recovery-center-test-fixtures';
vi.mock('./api',async original=>({...await original<typeof import('./api')>(),api:{snapshot:vi.fn(),events:vi.fn(),projectsList:vi.fn()}}));
vi.mock('./session-api',()=>({sessionApi:{connectionsList:vi.fn(),sessionsList:vi.fn()}}));
vi.mock('./recovery-center-api',async original=>({...await original<typeof import('./recovery-center-api')>(),recoveryCenterApi:{list:vi.fn(),get:vi.fn(),abandon:vi.fn()}}));
vi.mock('./managed-mcps-api',async original=>({...await original<typeof import('./managed-mcps-api')>(),managedMcpsApi:{list:vi.fn(),preview:vi.fn(),create:vi.fn(),find:vi.fn()}}));
vi.mock('./managed-skills-api',async original=>({...await original<typeof import('./managed-skills-api')>(),managedSkillsApi:{list:vi.fn()}}));
beforeEach(()=>{vi.resetAllMocks();localStorage.clear();localStorage.setItem('agentbaton.language','en');vi.mocked(api.snapshot).mockResolvedValue({tasks:[],sequence:1,api_version:1,database_schema_version:19});vi.mocked(api.events).mockResolvedValue({events:[],next_cursor:1,sequence:1,gap:false});vi.mocked(api.projectsList).mockResolvedValue([]);vi.mocked(sessionApi.sessionsList).mockResolvedValue([]);vi.mocked(sessionApi.connectionsList).mockResolvedValue([]);});

it('fresh unresolved recovery permits only explicit same-entry re-cancellation while managed creation remains locked',async()=>{const f=managedMcpFixture(),t=managedMcpMessages.en;vi.mocked(recoveryCenterApi.list).mockResolvedValue([]);vi.mocked(sessionApi.connectionsList).mockResolvedValue([f.connection]);vi.mocked(managedMcpsApi.list).mockResolvedValue({profiles:[f.profile],unavailable:[]});vi.mocked(managedSkillsApi.list).mockResolvedValue({profiles:[],unavailable:[]});vi.mocked(managedMcpsApi.preview).mockResolvedValue(f.preview);vi.mocked(managedMcpsApi.create).mockRejectedValue(new Error('lost receipt'));render(<App/>);fireEvent.click(await screen.findByRole('button',{name:'Capabilities'}));fireEvent.click(screen.getByRole('button',{name:'MCP'}));const panel=within(screen.getByRole('region',{name:'Managed MCP'}));fireEvent.click(panel.getByRole('button',{name:'Add MCP'}));await panel.findByRole('option',{name:'Approved Codex MCP base · ready'});fireEvent.change(panel.getByLabelText(t.base),{target:{value:f.connection.id}});fireEvent.change(panel.getByLabelText(t.name),{target:{value:f.request.new_name}});fireEvent.change(panel.getByLabelText(t.serverName),{target:{value:f.request.server!.name}});fireEvent.change(panel.getByLabelText(t.executable),{target:{value:f.request.server!.executable}});fireEvent.change(panel.getByLabelText(t.tools),{target:{value:f.request.server!.enabled_tools.join('\n')}});fireEvent.click(panel.getByRole('button',{name:t.preview}));await panel.findByRole('button',{name:t.create});fireEvent.click(panel.getByLabelText(t.review));fireEvent.click(panel.getByRole('button',{name:t.create}));await panel.findByRole('alert');const call=vi.mocked(managedMcpsApi.create).mock.calls[0];const marker=recoveryMarker({request_key:call[3],preview_digest:call[0].expected_preview_digest,base_connection_id:call[0].request.base_connection_id,base_connection_revision:call[0].request.expected_base_revision,operation:call[0].request.operation});vi.mocked(recoveryCenterApi.list).mockResolvedValue([marker]);await act(async()=>window.dispatchEvent(new Event(clientRecoveryRequiredEvent)));await screen.findByRole('button',{name:'Cancel uncommitted creation…'});vi.mocked(recoveryCenterApi.abandon).mockRejectedValueOnce(new Error('cancel response lost')).mockResolvedValueOnce(recoveryOutcome('abandoned',marker));fireEvent.click(screen.getByRole('button',{name:'Cancel uncommitted creation…'}));await screen.findByText(/Cancellation outcome unknown/);vi.mocked(recoveryCenterApi.get).mockResolvedValue(recoveryOutcome('unresolved',marker));fireEvent.click(screen.getByRole('button',{name:'Check original result'}));await screen.findByText(/Result unresolved/);expect(recoveryCenterApi.abandon).toHaveBeenCalledTimes(1);expect(panel.getByRole('button',{name:t.preview})).toBeDisabled();expect(managedMcpsApi.create).toHaveBeenCalledTimes(1);vi.mocked(recoveryCenterApi.list).mockResolvedValue([]);fireEvent.click(screen.getByRole('button',{name:'Cancel uncommitted creation…'}));await screen.findByText('Original uncommitted creation cancelled',{selector:'h4'});expect(vi.mocked(recoveryCenterApi.abandon).mock.calls.map(([sent])=>sent)).toEqual([marker,marker]);await waitFor(()=>expect(panel.getByRole('button',{name:t.preview})).toBeEnabled());expect(panel.getByLabelText(t.name)).toHaveValue(f.request.new_name);expect(managedMcpsApi.create).toHaveBeenCalledTimes(1);expect(panel.queryByRole('button',{name:t.reconcile})).not.toBeInTheDocument();});

it('loads only the selected capability’s pending request, with no recovery or background tab', async () => {
  vi.mocked(recoveryCenterApi.list).mockImplementation(async kind =>
    kind === 'managed_skill' ? [recoveryMarker({kind})] : []);
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([]);
  vi.mocked(managedSkillsApi.list).mockResolvedValue({profiles:[],unavailable:[]});
  vi.mocked(managedMcpsApi.list).mockResolvedValue({profiles:[],unavailable:[]});
  render(<App/>);
  fireEvent.click(await screen.findByRole('button',{name:'Configuration'}));
  const settings = within(screen.getByRole('dialog',{name:'Configuration'}));
  expect(settings.queryByRole('button',{name:'Recovery'})).toBeNull();
  expect(settings.queryByRole('button',{name:'Background'})).toBeNull();
  expect(recoveryCenterApi.list).not.toHaveBeenCalled();
  fireEvent.click(settings.getByRole('button',{name:'Close'}));
  fireEvent.click(screen.getByRole('button',{name:'Capabilities'}));
  fireEvent.click(screen.getByRole('button',{name:'Skills'}));
  const skill = screen.getByRole('region',{name:'Managed Skills'});
  expect(await within(skill).findByRole('button',{name:'Check original result'})).toBeVisible();
  expect(recoveryCenterApi.list).toHaveBeenLastCalledWith('managed_skill');
  expect(recoveryCenterApi.get).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole('button',{name:'MCP'}));
  await waitFor(() => expect(recoveryCenterApi.list).toHaveBeenLastCalledWith('managed_mcp'));
  expect(screen.queryByRole('button',{name:'Check original result'})).toBeNull();
});
