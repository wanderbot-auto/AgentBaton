import { act,fireEvent,render,screen,waitFor,within } from '@testing-library/react';
import { editField, openPicker } from './test-picker';
import userEvent from '@testing-library/user-event';
import { beforeEach,describe,expect,it,vi } from 'vitest';
import { TaskIntegration } from './TaskIntegration';
import { api,DaemonError } from './api';
import { goalApi } from './goal-api';
import { integrationApi } from './integration-api';
import { integrationFixture } from './integration-test-fixtures';
import type { IntegrationContextView,IntegrationPolicy,IntegrationRunView } from './integration-types';
vi.mock('./api',async original=>{const actual=await original<typeof import('./api')>();return {...actual,api:{...actual.api,snapshot:vi.fn(),taskGet:vi.fn()}};});
vi.mock('./goal-api',async original=>{const actual=await original<typeof import('./goal-api')>();return {...actual,goalApi:{...actual.goalApi,scopesList:vi.fn()}};});
vi.mock('./integration-api',()=>({integrationApi:{context:vi.fn(),targets:vi.fn(),policies:vi.fn(),list:vi.fn(),get:vi.fn(),approve:vi.fn(),revoke:vi.fn(),start:vi.fn(),cancel:vi.fn(),reconcile:vi.fn()}}));
type Fixture=ReturnType<typeof integrationFixture>;
function ready(f:Fixture){
 const context:IntegrationContextView={task_revision:f.task.revision,bindings:f.policy.bindings,available_validators:[],as_of_sequence:12,shared_usage:f.view.shared_usage,preview_only:true};
 const state={policies:[] as IntegrationPolicy[],views:[] as IntegrationRunView[]};
 vi.mocked(api.snapshot).mockImplementation(async()=>({tasks:[f.task],sequence:12,api_version:1,database_schema_version:19}));
 vi.mocked(api.taskGet).mockImplementation(async()=>f.task);vi.mocked(goalApi.scopesList).mockImplementation(async()=>[f.scope]);
 vi.mocked(integrationApi.context).mockImplementation(async()=>context);vi.mocked(integrationApi.targets).mockImplementation(async()=>[f.target]);
 vi.mocked(integrationApi.policies).mockImplementation(async()=>state.policies);vi.mocked(integrationApi.list).mockImplementation(async()=>state.views.map(v=>v.run));vi.mocked(integrationApi.get).mockImplementation(async id=>state.views.find(v=>v.run.id===id)!);
 vi.mocked(integrationApi.approve).mockImplementation(async selection=>{const policy={...f.policy,selection};state.policies=[policy];return policy;});
 return {context,state};
}
async function open(user:ReturnType<typeof userEvent.setup>){await user.click(screen.getByText('Local branch integration',{selector:'summary'}));await waitFor(()=>expect(screen.getByRole('button',{name:'Refresh integration records'})).toBeEnabled());}
async function openAdvanced(user:ReturnType<typeof userEvent.setup>,language:'en'|'zh'='en'){
  const summary=screen.getByText(language==='zh'?'高级集成选项':'Advanced integration settings',{selector:'summary'});
  if(!summary.parentElement?.hasAttribute('open'))await user.click(summary);
}
async function selectTarget(){await waitFor(()=>expect(screen.getByLabelText('Existing local target branch')).toBeEnabled());editField(screen.getByLabelText('Existing local target branch'),'refs/heads/integration-target');}
beforeEach(()=>vi.resetAllMocks());
describe('Task local integration, mocked component dimension only',()=>{
 it('stays folded and does not read or execute before opening',()=>{const f=integrationFixture();ready(f);const view=render(<TaskIntegration task={f.task} language="en" connected/>);expect(view.container.querySelector('details')).not.toHaveAttribute('open');expect(integrationApi.context).not.toHaveBeenCalled();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('uses the full authoritative context and Native boundary before task acceptance',async()=>{const f=integrationFixture();ready(f);const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await selectTarget();expect(screen.getByText('Task acceptance: Task acceptance pending')).toBeVisible();await openAdvanced(user);expect(screen.getByText(/Task acceptance does not confirm a branch update/)).toBeVisible();await user.click(screen.getByRole('button',{name:'Review branch permission in native dialog'}));await waitFor(()=>expect(integrationApi.approve).toHaveBeenCalledTimes(1));const [selection,key]=vi.mocked(integrationApi.approve).mock.calls[0];expect(selection).toMatchObject({task_id:f.task.id,expected_task_revision:2,goal_scope_id:f.scope.id,expected_target_head:f.target.head,stage_reservations:{preparation:{runtime_ms:5000},validators:[{validator:f.validator,reservation:{runtime_ms:5000,tokens:null,cost_microunits:null}}],cas:{runtime_ms:5000}}});expect(Object.keys(selection)).toHaveLength(12);expect(key).toEqual(expect.any(String));expect(integrationApi.start).not.toHaveBeenCalled();expect(screen.queryByRole('textbox',{name:/snapshot|JSON/i})).toBeNull();});
 it('keeps explicit shorter runtime inputs exact in the new Native approval request',async()=>{
  const f=integrationFixture();ready(f);const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await selectTarget();
  await openAdvanced(user);await user.click(screen.getByText('Stage reservation',{selector:'summary'}));
  const runtimes=screen.getAllByLabelText(/ · Runtime reservation \(milliseconds\)$/);
  expect(runtimes).toHaveLength(3);
  for(const input of runtimes){expect(input).toBeVisible();expect(input).toHaveValue(5000);fireEvent.change(input,{target:{value:'1000'}});expect(input).toHaveValue(1000);}
  expect(integrationApi.approve).not.toHaveBeenCalled();
  await user.click(screen.getByRole('button',{name:'Review branch permission in native dialog'}));
  await waitFor(()=>expect(integrationApi.approve).toHaveBeenCalledTimes(1));
  const selection=vi.mocked(integrationApi.approve).mock.calls[0][0];
  expect(selection.stage_reservations.preparation.runtime_ms).toBe(1000);
  expect(selection.stage_reservations.validators).toHaveLength(1);
  expect(selection.stage_reservations.validators[0]).toMatchObject({validator:f.validator,reservation:{runtime_ms:1000,tokens:null,cost_microunits:null}});
  expect(selection.stage_reservations.cas.runtime_ms).toBe(1000);
  expect(selection.ttl_ms).toBe(60000);expect(integrationApi.start).not.toHaveBeenCalled();
 });
 it('keeps an existing 1000ms policy unchanged when displaying and refreshing a new 5000ms draft',async()=>{
  const f=integrationFixture(),original=JSON.stringify(f.policy);const {state}=ready(f);state.policies=[f.policy];
  const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);
  expect(screen.getByRole('region',{name:`Branch permission ${f.policy.id}`})).toBeVisible();
  await openAdvanced(user);await user.click(screen.getByText('Stage reservation',{selector:'summary'}));
  const runtimes=screen.getAllByLabelText(/ · Runtime reservation \(milliseconds\)$/);expect(runtimes).toHaveLength(3);for(const input of runtimes)expect(input).toHaveValue(5000);
  const reads=vi.mocked(integrationApi.policies).mock.calls.length;
  await user.click(screen.getByRole('button',{name:'Refresh integration records'}));
  await waitFor(()=>expect(vi.mocked(integrationApi.policies).mock.calls.length).toBeGreaterThan(reads));
  await waitFor(()=>expect(screen.getByRole('button',{name:'Refresh integration records'})).toBeEnabled());
  expect(JSON.stringify(state.policies[0])).toBe(original);expect(JSON.stringify(f.policy)).toBe(original);
  expect(state.policies[0].selection.stage_reservations.preparation.runtime_ms).toBe(1000);
  expect(state.policies[0].selection.stage_reservations.validators[0].reservation.runtime_ms).toBe(1000);
  expect(state.policies[0].selection.stage_reservations.cas.runtime_ms).toBe(1000);
  expect(integrationApi.approve).not.toHaveBeenCalled();expect(integrationApi.start).not.toHaveBeenCalled();expect(integrationApi.revoke).not.toHaveBeenCalled();expect(integrationApi.cancel).not.toHaveBeenCalled();expect(integrationApi.reconcile).not.toHaveBeenCalled();
 });
 it.each([
  {language:'en' as const,failed:false,runtime:1025,output:0},
  {language:'en' as const,failed:true,runtime:966,output:26},
  {language:'zh' as const,failed:false,runtime:1025,output:0},
  {language:'zh' as const,failed:true,runtime:966,output:26},
 ])('distinguishes actual receipt/attempt usage from 5000ms reservations ($language, failed=$failed)',async({language,failed,runtime,output})=>{
  const f=integrationFixture();f.task={...f.task,state:'accepted',acceptance_ref:f.view.run.acceptance_ref,acceptance_sequence:8};
  const reserved={...f.reservation,runtime_ms:5000};
  const policy:IntegrationPolicy={...f.policy,selection:{...f.selection,stage_reservations:{preparation:{...reserved},validators:[{validator:f.validator,reservation:{...reserved}}],cas:{...reserved}}}};
  const receipt={attempt_id:'actual-validator',round:1,validator:f.validator,definition_digest:f.policy.bindings.validators[0].definition_digest,integration_commit:'c'.repeat(40),integration_tree:'d'.repeat(40),result_digest:'e'.repeat(64),passed:!failed,stop_confirmed:true,worker_joined:true,actual_runtime_ms:runtime,actual_output_bytes:output,details_ref:'actual-receipt',sequence:10};
  const validationError=failed?{code:'VALIDATION_FAILED',message:'Fixed generated correctness failure',retryable:false,side_effect_state:'confirmed',details_ref:null}:null;
  const attempts:IntegrationRunView['attempts']=[
   {attempt_id:'actual-preparation',round:1,kind:'preparation',validator:null,state:'finished',reservation:{...reserved},settled:true,actual_runtime_ms:101,actual_output_bytes:12,io_completion:'worker_joined',last_error:null,receipt_sequence:9},
   {attempt_id:receipt.attempt_id,round:1,kind:'validator',validator:f.validator,state:'finished',reservation:{...reserved},settled:true,actual_runtime_ms:runtime,actual_output_bytes:output,io_completion:'worker_joined',last_error:validationError,receipt_sequence:10},
  ];
  if(!failed)attempts.push({attempt_id:'actual-cas',round:1,kind:'cas',validator:null,state:'finished',reservation:{...reserved},settled:true,actual_runtime_ms:99,actual_output_bytes:80,io_completion:'worker_joined',last_error:null,receipt_sequence:11});
  const view:IntegrationRunView={...f.view,run:{...f.view.run,state:failed?'failed':'confirmed_local_ref',integration_commit:receipt.integration_commit,integration_tree:receipt.integration_tree,source_commit:'a'.repeat(40),source_tree:'b'.repeat(40),io_completion:'worker_joined',last_error:validationError,validation_receipts:[receipt]},attempts,fence:{...f.view.fence,state:'released'}};
  const original=JSON.stringify(policy),{state}=ready(f);state.policies=[policy];state.views=[view];
  const labels=language==='en'?{title:'Local branch integration',refresh:'Refresh integration records',reservation:'Stage reservation',formRuntime:'Runtime reservation (milliseconds)',formOutput:'Output reservation (bytes)',history:'Integration history',receipts:'Actual validation receipts',actualRuntime:'Actual runtime (milliseconds)',actualOutput:'Actual retained output (bytes)'}:{title:'本地分支集成',refresh:'刷新集成记录',reservation:'阶段预留',formRuntime:'运行时预留（毫秒）',formOutput:'输出预留（字节）',history:'集成历史',receipts:'实际验证回执',actualRuntime:'实际运行时长（毫秒）',actualOutput:'实际保留输出（字节）'};
  const user=userEvent.setup();render(<TaskIntegration task={f.task} language={language} connected/>);
  await user.click(screen.getByText(labels.title,{selector:'summary'}));await waitFor(()=>expect(screen.getByRole('button',{name:labels.refresh})).toBeEnabled());
  await openAdvanced(user,language);await user.click(screen.getByText(labels.reservation,{selector:'summary'}));
  const runtimeFields=screen.getAllByLabelText(name=>name.endsWith(labels.formRuntime)),outputFields=screen.getAllByLabelText(name=>name.endsWith(labels.formOutput));
  expect(runtimeFields).toHaveLength(3);for(const input of runtimeFields)expect(input).toHaveValue(5000);
  expect(outputFields).toHaveLength(3);for(const input of outputFields)expect(input).toHaveValue(1048576);
  await user.click(screen.getByText(labels.history,{selector:'summary'}));const history=screen.getByRole('region',{name:`${labels.history} ${view.run.id}`});await user.click(within(history).getByText(labels.receipts,{selector:'summary'}));
  const actualRuntime=within(history).getAllByText(labels.actualRuntime,{selector:'dt'}),actualOutput=within(history).getAllByText(labels.actualOutput,{selector:'dt'});
  expect(actualRuntime.map(label=>label.nextElementSibling?.textContent)).toEqual([String(runtime),...attempts.map(attempt=>String(attempt.actual_runtime_ms))]);
  expect(actualOutput.map(label=>label.nextElementSibling?.textContent)).toEqual([String(output),...attempts.map(attempt=>String(attempt.actual_output_bytes))]);
  expect(within(history).queryByText(labels.formRuntime,{selector:'dt'})).toBeNull();expect(within(history).queryByText(labels.formOutput,{selector:'dt'})).toBeNull();
  expect(view.attempts.every(attempt=>attempt.reservation.runtime_ms===5000)).toBe(true);expect(policy.selection.stage_reservations.validators[0].reservation.runtime_ms).toBe(5000);expect(JSON.stringify(state.policies[0])).toBe(original);
  expect(integrationApi.approve).not.toHaveBeenCalled();expect(integrationApi.start).not.toHaveBeenCalled();
 });
 it('shows each unknown actual usage dimension separately from folded approved limits',async()=>{const f=integrationFixture();for(const usage of [f.view.shared_usage.root,f.view.shared_usage.project]){usage.runtime_ms=null;usage.output_bytes=null;}ready(f);const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await user.click(screen.getByText('Shared budget',{selector:'summary'}));for(const kind of ['Root task','Project']){const region=screen.getByRole('region',{name:`Shared budget ${kind}`}),usage=within(region).getByLabelText(`Observed shared usage ${kind}`);for(const label of ['Runtime (milliseconds)','Output (bytes)','Tokens','Cost (microunits)'])expect(within(usage).getByText(label,{selector:'dt'}).nextElementSibling).toHaveTextContent('Unknown / not measured');expect(within(usage).getByText('Children',{selector:'dt'}).nextElementSibling).toHaveTextContent('0');expect(region.querySelector('details')).not.toHaveAttribute('open');}const budget=screen.getByText('Shared budget',{selector:'summary'}).closest('details')!;expect(within(budget).getByText(/Unknown token or cost usage remains unknown/,{selector:'p'})).toBeVisible();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it.each(['PERMISSION_DENIED','APPROVAL_DECLINED'])('preserves form and records Native refusal (%s)',async code=>{const f=integrationFixture();ready(f);vi.mocked(integrationApi.approve).mockRejectedValue(new DaemonError(code,'Owner refused exact permission','not_started'));const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await selectTarget();await user.click(screen.getByRole('button',{name:'Review branch permission in native dialog'}));expect(await screen.findByRole('alert')).toHaveTextContent('Owner refused exact permission');expect(screen.getByLabelText('Existing local target branch')).toHaveAttribute('data-picker-value',f.target.target_ref);expect(screen.queryByText('Confirmed local branch update')).toBeNull();expect(integrationApi.start).not.toHaveBeenCalled();});
 it('refuses checked-out targets and expired scope rather than changing the approved bound',async()=>{const f=integrationFixture();ready(f);f.target.checked_out=true;f.scope.expires_at_ms=1;const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);openPicker(screen.getByLabelText('Existing local target branch'));expect(screen.getByRole('option',{name:/Checked out/})).toHaveAttribute('aria-disabled','true');await user.keyboard('{Escape}');expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('does not read or grant permission while disconnected (Chinese)',async()=>{const f=integrationFixture();ready(f);const user=userEvent.setup();render(<TaskIntegration task={f.task} language="zh" connected={false}/>);await user.click(screen.getByText('本地分支集成',{selector:'summary'}));expect(await screen.findByRole('alert')).toHaveTextContent('请重新连接');expect(screen.getByRole('button',{name:'在原生对话框审阅分支授权'})).toBeDisabled();expect(integrationApi.context).not.toHaveBeenCalled();});
 it('retains exact selection and key across refresh, unmount and Task A→B→A; no automatic write replay',async()=>{const f=integrationFixture();ready(f);vi.mocked(integrationApi.approve).mockRejectedValueOnce(new Error('Response lost')).mockImplementation(async selection=>({...f.policy,selection}));const user=userEvent.setup();let view=render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await selectTarget();fireEvent.change(screen.getByLabelText('Maximum preparation rounds'),{target:{value:'2'}});await user.click(screen.getByRole('button',{name:'Review branch permission in native dialog'}));await screen.findByRole('alert');const original=vi.mocked(integrationApi.approve).mock.calls[0];view.unmount();const b=integrationFixture();ready(b);view=render(<TaskIntegration task={b.task} language="en" connected/>);await open(user);expect(integrationApi.approve).toHaveBeenCalledTimes(1);view.unmount();ready(f);vi.mocked(integrationApi.approve).mockImplementation(async selection=>({...f.policy,selection}));view=render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(screen.getByLabelText('Maximum preparation rounds')).toHaveValue(2);expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();expect(integrationApi.approve).toHaveBeenCalledTimes(1);await waitFor(()=>expect(screen.getByRole('button',{name:'Recover the original request'})).toBeEnabled());await user.click(screen.getByRole('button',{name:'Recover the original request'}));await waitFor(()=>expect(integrationApi.approve).toHaveBeenCalledTimes(2));expect(vi.mocked(integrationApi.approve).mock.calls[1]).toEqual(original);});
 it('does not claim TaskAccepted updated a branch; existing wake targets one policy and key',async()=>{const f=integrationFixture();f.task={...f.task,state:'accepted',acceptance_ref:f.view.run.acceptance_ref,acceptance_sequence:8};const {state}=ready(f);state.policies=[f.policy];vi.mocked(integrationApi.start).mockResolvedValue(f.view);const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(screen.getByText('Task acceptance: Task accepted')).toBeVisible();expect(screen.queryByText('Confirmed local branch update')).toBeNull();await user.click(screen.getByRole('button',{name:'Check accepted task for the same run'}));await waitFor(()=>expect(integrationApi.start).toHaveBeenCalledWith(f.policy.id,f.policy.revision,expect.any(String)));expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('shows actual unknown and cancellation intent, and uses exact run revision to cancel',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[f.policy];state.views=[{...f.view,run:{...f.view.run,state:'outcome_unknown',io_completion:'interrupted_no_join_receipt'}}];vi.mocked(integrationApi.cancel).mockResolvedValue({...state.views[0],run:{...state.views[0].run,state:'cancel_requested',cancel_requested:true,revision:2}});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(screen.getByText(/Outcome unknown/)).toBeVisible();await user.click(screen.getByText('Integration history',{selector:'summary'}));expect(screen.getByText('outcome_unknown')).toBeVisible();expect(screen.queryByText('Confirmed local branch update')).toBeNull();await user.click(screen.getByRole('button',{name:'Request integration cancellation'}));await waitFor(()=>expect(integrationApi.cancel).toHaveBeenCalledWith(f.view.run.id,1,expect.any(String)));expect(integrationApi.start).not.toHaveBeenCalled();});
 it('keeps current-head observation separate from historical authorship during real reconciliation',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[f.policy];state.views=[f.view];vi.mocked(integrationApi.reconcile).mockResolvedValue({integration:f.view,observed_target_head:'d'.repeat(40),observation_scope:'current_local_ref_only',historical_cas_confirmed:false});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await user.click(screen.getByRole('button',{name:'Reconcile existing integration'}));expect(await screen.findByText('Current branch observation is not historical proof.')).toBeVisible();expect(integrationApi.reconcile).toHaveBeenCalledWith(f.view.run.id,1,expect.any(String));expect(screen.queryByText('Confirmed local branch update')).toBeNull();});
 it('rejects foreign context, task spec drift and old schema without granting approval',async()=>{const f=integrationFixture();const {context}=ready(f);vi.mocked(integrationApi.context).mockResolvedValue({...context,bindings:{...context.bindings,task_id:'foreign'}});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(await screen.findByRole('alert')).toHaveTextContent('foreign');expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('discard late responses after switching tasks and never applies an old write result to another task',async()=>{const f=integrationFixture();ready(f);let resolve!:(value:IntegrationContextView)=>void;vi.mocked(integrationApi.context).mockImplementation(()=>new Promise(done=>{resolve=done;}));const user=userEvent.setup();const view=render(<TaskIntegration task={f.task} language="en" connected/>);await user.click(screen.getByText('Local branch integration',{selector:'summary'}));await waitFor(()=>expect(integrationApi.context).toHaveBeenCalled());const b=integrationFixture();ready(b);view.rerender(<TaskIntegration task={b.task} language="en" connected/>);await waitFor(()=>expect(screen.getByLabelText('Approved Goal scope')).toHaveAttribute('data-picker-value',b.scope.id));await act(async()=>resolve({task_revision:f.task.revision,bindings:f.policy.bindings,available_validators:[],as_of_sequence:12,shared_usage:f.view.shared_usage,preview_only:true}));expect(screen.getByLabelText('Approved Goal scope')).toHaveAttribute('data-picker-value',b.scope.id);expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('rejects policy/run revision regression on read and prevents further writes',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[{...f.policy,revision:2}];state.views=[{...f.view,run:{...f.view.run,revision:2}}];const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);state.views=[f.view];await user.click(screen.getByRole('button',{name:'Refresh integration records'}));expect(await screen.findByRole('alert')).toHaveTextContent('stale');expect(screen.getByRole('button',{name:'Request integration cancellation'})).toBeDisabled();expect(integrationApi.cancel).not.toHaveBeenCalled();});
 it('does not automatically approve even when the complete original definition is shown as text',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[{...f.policy,bindings:{...f.policy.bindings,validators:[{...f.policy.bindings.validators[0],definition_json:'<img src=x onerror=alert(1)>'}]}}];const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await user.click(screen.getByText('Permission and verification details',{selector:'summary'}));await user.click(screen.getByText(/command:command-policy · d/,{selector:'summary'}));expect(screen.getByText('<img src=x onerror=alert(1)>',{selector:'pre'})).toBeVisible();expect(document.querySelector('img,script,a[href]')).toBeNull();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('requires explicit optional correctness selection and preserves every required integrity rule',async()=>{const f=integrationFixture();const {context}=ready(f),definition=f.policy.bindings.validators[0],integrity={kind:'integrity' as const,policy_id:'integrity-policy',revision:1};context.bindings={...context.bindings,outputs:context.bindings.outputs.map(row=>({...row,validators:[integrity]})),validators:[{...definition,reference:integrity,rule_id:'integrity:integrity-policy'}]};context.available_validators=[definition];const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);await selectTarget();expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();await openAdvanced(user);await user.click(screen.getByText('Fresh candidate correctness checks',{selector:'summary'}));const checkbox=screen.getByRole('checkbox',{name:/Add check command:command-policy:1/});expect(checkbox).not.toBeChecked();await user.click(checkbox);await user.click(screen.getByRole('button',{name:'Review branch permission in native dialog'}));await waitFor(()=>expect(integrationApi.approve).toHaveBeenCalledTimes(1));expect(vi.mocked(integrationApi.approve).mock.calls[0][0].stage_reservations.validators.map(row=>row.validator)).toEqual([integrity,f.validator]);});
 it('keeps exact cancellation available while a new context/hash observation is still pending',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[f.policy];state.views=[{...f.view,run:{...f.view.run,state:'outcome_unknown'}}];vi.mocked(integrationApi.context).mockImplementation(()=>new Promise(()=>{}));vi.mocked(integrationApi.cancel).mockResolvedValue({...state.views[0],run:{...state.views[0].run,revision:2,state:'cancel_requested',cancel_requested:true}});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await user.click(screen.getByText('Local branch integration',{selector:'summary'}));await waitFor(()=>expect(screen.getByRole('button',{name:'Request integration cancellation'})).toBeEnabled());expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();await user.click(screen.getByRole('button',{name:'Request integration cancellation'}));await waitFor(()=>expect(integrationApi.cancel).toHaveBeenCalledExactlyOnceWith(f.view.run.id,1,expect.any(String)));expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('allows revoking an old same-task policy after spec advance without allowing its wake',async()=>{const f=integrationFixture();f.task={...f.task,spec_revision:2,revision:3};const {state}=ready(f);state.policies=[f.policy];vi.mocked(integrationApi.revoke).mockResolvedValue({...f.policy,revision:2,revoked:true});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(screen.getByRole('button',{name:'Check accepted task for the same run'})).toBeDisabled();expect(screen.getByRole('button',{name:'Revoke branch permission'})).toBeEnabled();await user.click(screen.getByRole('button',{name:'Revoke branch permission'}));await waitFor(()=>expect(integrationApi.revoke).toHaveBeenCalledExactlyOnceWith(f.policy.id,1,expect.any(String)));expect(integrationApi.start).not.toHaveBeenCalled();expect(integrationApi.approve).not.toHaveBeenCalled();});
 it('rejects get responses for another run even when task and policy match',async()=>{const f=integrationFixture();const {state}=ready(f);state.policies=[f.policy];state.views=[f.view];const wrongId='another-run-same-task-and-policy';vi.mocked(integrationApi.get).mockResolvedValue({...f.view,run:{...f.view.run,id:wrongId},fence:{...f.view.fence,integration_id:wrongId}});const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);expect(await screen.findByRole('alert')).toHaveTextContent('foreign');expect(integrationApi.get).toHaveBeenCalledWith(f.view.run.id);expect(screen.queryByRole('region',{name:`Integration history ${wrongId}`})).toBeNull();expect(screen.queryByRole('button',{name:'Request integration cancellation'})).toBeNull();expect(integrationApi.cancel).not.toHaveBeenCalled();expect(integrationApi.reconcile).not.toHaveBeenCalled();});
});

it.each([
 {database_schema_version:17},{database_schema_version:18},{database_schema_version:20},
 {database_schema_version:'19'},{database_schema_version:true},{api_version:2},{api_version:'1'},{api_version:true},
])('refuses version mismatch %j before offering integration writes',async versions=>{
 const f=integrationFixture();ready(f);
 // Delivery from an older or malformed bridge; bypass only the API parser to exercise the refresh guard.
 vi.mocked(api.snapshot).mockResolvedValue({
  tasks:[f.task],sequence:12,api_version:1,database_schema_version:19,...versions,
 } as Awaited<ReturnType<typeof api.snapshot>>);
 const user=userEvent.setup();render(<TaskIntegration task={f.task} language="en" connected/>);await open(user);
 expect(await screen.findByRole('alert')).toHaveTextContent('foreign');
 expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();
 expect(integrationApi.context).not.toHaveBeenCalled();
 expect(integrationApi.targets).not.toHaveBeenCalled();
 for(const write of [integrationApi.approve,integrationApi.start,integrationApi.revoke,integrationApi.cancel,integrationApi.reconcile]){
  expect(write).not.toHaveBeenCalled();
 }
});

it('disables previously available lifecycle actions when a refresh returns schema18',async()=>{
 const f=integrationFixture();
 const {state}=ready(f);
 state.policies=[f.policy];
 state.views=[f.view];
 const user=userEvent.setup();
 render(<TaskIntegration task={f.task} language="en" connected/>);
 await open(user);
 const revoke=screen.getByRole('button',{name:'Revoke branch permission'});
 const cancel=screen.getByRole('button',{name:'Request integration cancellation'});
 expect(revoke).toBeEnabled();
 expect(cancel).toBeEnabled();
 const contextReads=vi.mocked(integrationApi.context).mock.calls.length;

 vi.mocked(api.snapshot).mockResolvedValue({tasks:[f.task],sequence:13,api_version:1,database_schema_version:18});
 await user.click(screen.getByRole('button',{name:'Refresh integration records'}));
 expect(await screen.findByRole('alert')).toHaveTextContent('foreign');
 expect(revoke).toBeDisabled();
 expect(cancel).toBeDisabled();
 expect(screen.getByRole('button',{name:'Review branch permission in native dialog'})).toBeDisabled();
 expect(integrationApi.context).toHaveBeenCalledTimes(contextReads);
 for(const write of [integrationApi.approve,integrationApi.start,integrationApi.revoke,integrationApi.cancel,integrationApi.reconcile]){
  expect(write).not.toHaveBeenCalled();
 }
});
