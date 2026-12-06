import {recoveryCenterApi,publishRecoveryTerminal,type RecoveryBinding} from './recovery-center-api';
import {act,fireEvent,render,screen,waitFor} from '@testing-library/react';
import {beforeEach,expect,it,vi} from 'vitest';
import {ManagedMcps,createManagedMcpUiState} from './ManagedMcps';
import {managedMcpsApi,type ManagedMcpPreview,type ManagedMcpReceipt} from './managed-mcps-api';
import {sessionApi} from './session-api';
import {managedMcpFixture} from './managed-mcps-test-fixtures';
import {managedMcpMessages} from './managed-mcps-i18n';
vi.mock('./recovery-center-api',async original=>({...await original<typeof import('./recovery-center-api')>(),recoveryCenterApi:{status:vi.fn()}}));
vi.mock('./session-api',()=>({sessionApi:{connectionsList:vi.fn()}}));
vi.mock('./managed-mcps-api',async original=>({...await original<typeof import('./managed-mcps-api')>(),managedMcpsApi:{list:vi.fn(),preview:vi.fn(),create:vi.fn(),find:vi.fn()}}));
const t=managedMcpMessages.en;beforeEach(()=>{vi.resetAllMocks();vi.mocked(recoveryCenterApi.status).mockImplementation(async binding=>({binding,state:'unresolved',connection:null}));});
function setup(){const f=managedMcpFixture();vi.mocked(sessionApi.connectionsList).mockResolvedValue([f.connection]);vi.mocked(managedMcpsApi.list).mockResolvedValue({profiles:[f.profile],unavailable:[]});vi.mocked(managedMcpsApi.preview).mockResolvedValue(f.preview);vi.mocked(managedMcpsApi.create).mockImplementation(async(_s,_p,_b,key)=>({...f.receipt,request_key:key}));vi.mocked(managedMcpsApi.find).mockResolvedValue(null);return {...f,props:{language:'en' as const,connected:true,uiState:createManagedMcpUiState()}};}
async function select(f:ReturnType<typeof setup>){fireEvent.click(screen.getByText('Add MCP',{selector:'summary'}));await screen.findByRole('option',{name:'Approved Codex MCP base · ready'});fireEvent.change(screen.getByLabelText(t.base),{target:{value:f.connection.id}});fireEvent.change(screen.getByLabelText(t.name),{target:{value:f.request.new_name}});fireEvent.change(screen.getByLabelText(t.serverName),{target:{value:f.request.server!.name}});fireEvent.change(screen.getByLabelText(t.executable),{target:{value:f.request.server!.executable}});fireEvent.change(screen.getByLabelText(t.tools),{target:{value:f.request.server!.enabled_tools.join('\n')}});}
async function preview(){fireEvent.click(screen.getByRole('button',{name:t.preview}));await screen.findByRole('button',{name:t.create});}
function confirm(){fireEvent.click(screen.getByLabelText(t.review));fireEvent.click(screen.getByRole('button',{name:t.create}));}
it('requires explicit review and Native creation while preserving Skill/policy and entered form',async()=>{const f=setup();render(<ManagedMcps {...f.props}/>);await select(f);expect(managedMcpsApi.preview).not.toHaveBeenCalled();await preview();expect(screen.getByText(t.interactive)).toBeVisible();expect(screen.getByText(t.descendants)).toBeVisible();expect(screen.getByText(t.unproven)).toBeVisible();expect(screen.getByRole('button',{name:t.create})).toBeDisabled();confirm();await screen.findByText(t.created);expect(managedMcpsApi.create).toHaveBeenCalledWith({request:f.request,expected_preview_digest:f.preview.preview_digest,diagnostic_policy:'automatic'},f.preview,f.connection,expect.any(String));expect(screen.getByLabelText(t.tools)).toHaveValue('search\ndescribe');});
it('blocks invalid, duplicate, too many and dotted placeholder tool names before preview',async()=>{const f=setup();render(<ManagedMcps {...f.props}/>);await select(f);for(const value of ['a\na','.',Array.from({length:17},(_,i)=>`t${i}`).join('\n'),'token:value']){fireEvent.change(screen.getByLabelText(t.tools),{target:{value}});expect(screen.getByRole('button',{name:t.preview})).toBeDisabled();}expect(managedMcpsApi.preview).not.toHaveBeenCalled();});
it('invalidates checked review on same-tick tool-list ABA edits',async()=>{const f=setup();render(<ManagedMcps {...f.props}/>);await select(f);await preview();fireEvent.click(screen.getByLabelText(t.review));const button=screen.getByRole('button',{name:t.create}),tools=screen.getByLabelText(t.tools);act(()=>{fireEvent.change(tools,{target:{value:'other'}});fireEvent.change(tools,{target:{value:'search\ndescribe'}});fireEvent.click(button);});expect(managedMcpsApi.create).not.toHaveBeenCalled();});
it('rejects late previews after disconnected ABA',async()=>{const f=setup();let resolve!:(p:ManagedMcpPreview)=>void;vi.mocked(managedMcpsApi.preview).mockImplementation(()=>new Promise(r=>resolve=r));const {rerender}=render(<ManagedMcps {...f.props}/>);await select(f);fireEvent.click(screen.getByRole('button',{name:t.preview}));rerender(<ManagedMcps {...f.props} connected={false}/>);rerender(<ManagedMcps {...f.props}/>);await act(async()=>resolve(f.preview));expect(screen.queryByRole('button',{name:t.create})).not.toBeInTheDocument();});
it('retains unknown original key across unmount and never treats null history as a new creation opportunity',async()=>{const f=setup();let reject!:(e:Error)=>void;vi.mocked(managedMcpsApi.create).mockImplementation(()=>new Promise((_,r)=>reject=r));const first=render(<ManagedMcps {...f.props}/>);await select(f);await preview();confirm();const intent=f.props.uiState.pending!;first.unmount();await act(async()=>reject(new Error('unknown')));render(<ManagedMcps {...f.props}/>);fireEvent.click(screen.getByRole('button',{name:t.reconcile}));await waitFor(()=>expect(managedMcpsApi.find).toHaveBeenCalledWith(intent.selection,intent.preview,intent.base,intent.key));expect(f.props.uiState.pending?.key).toBe(intent.key);expect(managedMcpsApi.create).toHaveBeenCalledTimes(1);});
it('prevents edited forms from starting overlapping finds, and old finds cannot clear newer pending intent',async()=>{const f=setup();vi.mocked(managedMcpsApi.create).mockRejectedValue(new Error('unknown'));let resolve!:(r:ManagedMcpReceipt|null)=>void;vi.mocked(managedMcpsApi.find).mockImplementation(()=>new Promise(r=>resolve=r));render(<ManagedMcps {...f.props}/>);await select(f);await preview();confirm();await screen.findByRole('alert');const intent=f.props.uiState.pending!;fireEvent.click(screen.getByRole('button',{name:t.reconcile}));fireEvent.change(screen.getByLabelText(t.name),{target:{value:'Changed draft'}});fireEvent.click(screen.getByRole('button',{name:t.reconcile}));expect(managedMcpsApi.find).toHaveBeenCalledTimes(1);const newer={...intent,key:'newer',inFlight:false};f.props.uiState.pending=newer;await act(async()=>resolve({...f.receipt,request_key:intent.key}));expect(f.props.uiState.pending).toBe(newer);expect(f.props.uiState.receipt).toBeNull();expect(screen.getByLabelText(t.name)).toHaveValue('Changed draft');});
it('removes MCP by deriving a new connection while retaining the base Skill',async()=>{const f=setup(),base={...f.derived,probe_state:'ready' as const,revision:2},profile={...f.result,connection_revision:2};vi.mocked(sessionApi.connectionsList).mockResolvedValue([base]);vi.mocked(managedMcpsApi.list).mockResolvedValue({profiles:[profile],unavailable:[]});vi.mocked(managedMcpsApi.preview).mockImplementation(async request=>({base:profile,operation:'remove',new_name:request.new_name,server:null,policy_unchanged:true,preview_digest:'f'.repeat(64)}));render(<ManagedMcps {...f.props}/>);fireEvent.click(screen.getByText('Add MCP',{selector:'summary'}));await screen.findByRole('option',{name:'Codex with search · ready'});fireEvent.change(screen.getByLabelText(t.base),{target:{value:base.id}});fireEvent.change(screen.getByLabelText(t.name),{target:{value:'Without MCP'}});fireEvent.change(screen.getByLabelText(t.action),{target:{value:'remove'}});expect(screen.queryByLabelText(t.tools)).not.toBeInTheDocument();await preview();confirm();await waitFor(()=>expect(managedMcpsApi.create).toHaveBeenCalledTimes(1));expect(vi.mocked(managedMcpsApi.create).mock.calls[0][0].request).toEqual({base_connection_id:base.id,expected_base_revision:2,new_name:'Without MCP',operation:'remove',server:null});expect(profile.has_managed_skill).toBe(true);expect(profile.managed_mcp).toEqual(f.preview.server);});

function bindingOf(intent:NonNullable<ReturnType<typeof setup>['props']['uiState']['pending']>):RecoveryBinding{return{kind:'managed_mcp',request_key:intent.key,preview_digest:intent.selection.expected_preview_digest,base_connection_id:intent.selection.request.base_connection_id,base_connection_revision:intent.selection.request.expected_base_revision,operation:intent.selection.request.operation};}
it('uses markerless terminal history after null legacy find, never inferring abandonment from null',async()=>{const f=setup();vi.mocked(managedMcpsApi.create).mockRejectedValue(new Error('unknown'));render(<ManagedMcps {...f.props}/>);await select(f);await preview();confirm();await screen.findByRole('alert');const captured=f.props.uiState.pending!;vi.mocked(recoveryCenterApi.status).mockImplementation(async binding=>({binding,state:'abandoned',connection:null}));fireEvent.click(screen.getByRole('button',{name:t.reconcile}));await screen.findByText('Original uncommitted creation cancelled');expect(recoveryCenterApi.status).toHaveBeenCalledWith(bindingOf(captured));expect(f.props.uiState.pending).toBeNull();expect(f.props.uiState.receipt).toBeNull();await waitFor(()=>expect(screen.getByRole('button',{name:t.preview})).toBeEnabled());expect(managedMcpsApi.create).toHaveBeenCalledTimes(1);});
it('releases only a verified terminal matching all original binding fields and retains entered draft',async()=>{const f=setup();vi.mocked(managedMcpsApi.create).mockRejectedValue(new Error('unknown'));render(<ManagedMcps {...f.props}/>);await select(f);await preview();confirm();await screen.findByRole('alert');const captured=f.props.uiState.pending!,binding=bindingOf(captured);for(const changed of [{request_key:'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa'},{preview_digest:'f'.repeat(64)},{base_connection_id:'another-source'},{base_connection_revision:binding.base_connection_revision+1},{operation:'remove' as const},{kind:binding.kind==='managed_mcp'?'managed_skill' as const:'managed_mcp' as const}]){act(()=>publishRecoveryTerminal({binding:{...binding,...changed},state:'abandoned',connection:null}));expect(f.props.uiState.pending).toBe(captured);}act(()=>publishRecoveryTerminal({binding,state:'abandoned',connection:null}));expect(f.props.uiState.pending).toBeNull();expect(f.props.uiState.receipt).toBeNull();await waitFor(()=>expect(screen.getByRole('button',{name:t.preview})).toBeEnabled());expect(screen.getByLabelText(t.name)).toHaveValue(f.request.new_name);});

it('shows automatic diagnostic status and the last approved tools as read-only evidence', async () => {
  const f = setup();
  const installed = {...f.derived, probe_state: 'ready' as const};
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([installed]);
  vi.mocked(managedMcpsApi.list).mockResolvedValue({
    profiles: [f.result],
    unavailable: [],
    diagnostics: [{
      connection_id: installed.id,
      config_revision: installed.config_revision,
      state: 'available',
      diagnostic_id: '12345678-1234-1234-1234-123456789abc',
      last_checked_at_ms: 1730000000000,
      outcome: 'enumerated',
      configured_tools_seen: ['search'],
    }],
  });
  const view = render(<ManagedMcps {...f.props}/>);
  await screen.findByText('Automatic diagnostic', {exact: true});
  expect(screen.getByRole('status')).toHaveTextContent('Automatic diagnostic · Available');
  expect(view.container.querySelector('time')).toHaveAttribute('datetime', '2024-10-27T03:33:20.000Z');
  fireEvent.click(screen.getByText('Configuration and runtime evidence'));
  expect(screen.getByText('Approved tools found in this check · search')).toBeVisible();
  expect(screen.queryByRole('button', {name: /diagnostic/i})).toBeNull();
  expect(managedMcpsApi.create).not.toHaveBeenCalled();
});

it('re-reads both records when a version probe commits between catalogue RPCs', async () => {
  const f = setup();
  const installed = {...f.derived, probe_state: 'ready' as const, revision: 2};
  vi.mocked(sessionApi.connectionsList)
    .mockResolvedValueOnce([f.derived])
    .mockResolvedValue([installed]);
  vi.mocked(managedMcpsApi.list).mockResolvedValue({
    profiles: [{...f.result, connection_revision: 2}],
    unavailable: [],
  });
  render(<ManagedMcps {...f.props}/>);
  const status = await screen.findByRole('status');
  expect(status).toHaveTextContent('Automatic diagnostic · Needs authorization');
  expect(sessionApi.connectionsList).toHaveBeenCalledTimes(2);
});

it('keeps a newer catalog revision when the original valid creation receipt arrives later', async () => {
  const f = setup();
  let complete!: (receipt: ManagedMcpReceipt) => void;
  vi.mocked(managedMcpsApi.create).mockImplementation(() => new Promise(resolve => { complete = resolve; }));
  render(<ManagedMcps {...f.props}/>);
  await select(f);
  await preview();
  confirm();
  const captured = f.props.uiState.pending!;
  const ready = {...f.derived, probe_state: 'ready' as const, revision: 2};
  vi.mocked(sessionApi.connectionsList).mockResolvedValue([f.connection, ready]);
  vi.mocked(managedMcpsApi.list).mockResolvedValue({
    profiles: [f.profile, {...f.result, connection_revision: 2}],
    unavailable: [],
  });
  fireEvent.click(screen.getByRole('button', {name: t.refresh}));
  await waitFor(() => expect(f.props.uiState.floors.get(ready.id)).toEqual(ready));
  await act(async () => complete({...f.receipt, request_key: captured.key}));
  expect(screen.getByText(t.created)).toBeInTheDocument();
  expect(f.props.uiState.pending).toBeNull();
  expect(f.props.uiState.floors.get(ready.id)).toEqual(ready);
});
