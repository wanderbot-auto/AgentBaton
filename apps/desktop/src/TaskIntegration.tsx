import { Button, Code, Disclosure, DisclosureLabel, Fieldset, Form, Input, Select, SelectOption } from './ui';
import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { api, DaemonError, taskHasAcceptanceProjection, type Task } from './api';
import { goalApi, safeInteger, type GoalScope } from './goal-api';
import type { Language } from './i18n';
import { integrationApi } from './integration-api';
import { integrationMessages } from './integration-i18n';
import { integrationContextValidators, integrationSelection, integrationSelectedValidators, integrationValidatorKey, newIntegrationForm, newIntegrationReservation, type IntegrationForm, type IntegrationReservationForm } from './integration-form';
import type { IntegrationContextView, IntegrationPolicy, IntegrationPolicySelection, IntegrationReconciliation, IntegrationRun, IntegrationRunView, IntegrationTarget } from './integration-types';
import { integrationPolicyFits, integrationRunFits } from './integration-wire';
import { IntegrationBudget, IntegrationPolicyDetails, IntegrationRunEvidence } from './IntegrationEvidence';

type Props={task:Task;language:Language;connected:boolean};
type Intent=({kind:'approve';selection:IntegrationPolicySelection}|{kind:'revoke'|'start';policyId:string;revision:number}|{kind:'cancel'|'reconcile';integrationId:string;revision:number})&{key:string;unknown:boolean;readBack:boolean};
type Memory={active:number;writing:boolean;pending:Intent|null;form:IntegrationForm;taskFloor:number;sequenceFloor:number;policies:Map<string,{revision:number;value:string}>;runs:Map<string,{revision:number;value:string}>;listeners:Set<()=>void>};
// Same renderer-process recovery across parent refreshes and Task A→B→A.
// No storage of private credentials, no durable/background writer or automatic replay.
const memories=new Map<string,Memory>();
const fingerprint=(t:Task)=>JSON.stringify([t.id,t.project_id,t.spec_revision,t.revision,t.state,t.acceptance_ref,t.acceptance_sequence,t.code_workspace_binding]);
const stable=(v:unknown):string=>JSON.stringify(v,(_k,item:unknown)=>item&&typeof item==='object'&&!Array.isArray(item)?Object.fromEntries(Object.entries(item as Record<string,unknown>).sort(([a],[b])=>a.localeCompare(b))):item);
const uncertain=(e:unknown)=>!(e instanceof DaemonError)||e.code==='OUTCOME_UNKNOWN'||!['none','not_started'].includes(e.sideEffectState);
const active=(r:IntegrationRun)=>['queued','capturing','preparing','validating','cas_prepared','cancel_requested'].includes(r.state);
async function pages<T>(read:(after?:string)=>Promise<T[]>,cursor:(row:T)=>string):Promise<T[]>{let all:T[]=[];let after:string|undefined;for(let page=0;page<10;page++){const rows=await read(after);if(rows.length>100)throw new Error('Integration page limit');all=all.concat(rows);if(rows.length<100)return all;const next=cursor(rows.at(-1)!);if(next===after)throw new Error('Integration page did not advance');after=next;}throw new Error('Integration history exceeds this bounded read; narrow the selection before writing');}
export function TaskIntegration(props:Props){
 const [open,setOpen]=useState(false),[started,setStarted]=useState(false);
 return <Disclosure className="goal-planning" data-testid="task-integration" onToggle={e=>{setOpen(e.currentTarget.open);if(e.currentTarget.open)setStarted(true);}}><DisclosureLabel>{integrationMessages[props.language].title}</DisclosureLabel>{started&&<IntegrationPanel key={props.task.id} {...props} open={open}/>}</Disclosure>;
}
function IntegrationPanel(props:Props&{open:boolean}){
 const t=integrationMessages[props.language];
 const [saved]=useState<Memory>(()=>{const prior=memories.get(props.task.id);if(prior)return prior;if(memories.size>=32){const disposable=[...memories].find(([,m])=>m.active===0&&!m.pending&&!m.writing);if(disposable)memories.delete(disposable[0]);}const value:Memory={active:0,writing:false,pending:null,form:newIntegrationForm(),taskFloor:0,sequenceFloor:0,policies:new Map(),runs:new Map(),listeners:new Set()};if(memories.size<32)memories.set(props.task.id,value);return value;});
 const capacity=memories.get(props.task.id)!==saved;
 const [form,setForm]=useState(saved.form),[pending,setPending]=useState(saved.pending),[task,setTask]=useState(props.task),[scopes,setScopes]=useState<GoalScope[]>([]),[targets,setTargets]=useState<IntegrationTarget[]>([]),[policies,setPolicies]=useState<IntegrationPolicy[]>([]),[views,setViews]=useState<IntegrationRunView[]>([]),[context,setContext]=useState<IntegrationContextView|null>(null),[observation,setObservation]=useState<IntegrationReconciliation|null>(null);
 const [fresh,setFresh]=useState(false),[lifecycleReady,setLifecycleReady]=useState(false),[readParent,setReadParent]=useState(''),[loading,setLoading]=useState(false),[busy,setBusy]=useState(saved.writing),[error,setError]=useState(''),[contextError,setContextError]=useState(''),[now,setNow]=useState(Date.now());
 const current=useRef(props),mounted=useRef(true),epoch=useRef(0);current.current=props;
 useEffect(()=>{mounted.current=true;++saved.active;const sync=()=>{setPending(saved.pending);setBusy(saved.writing);};saved.listeners.add(sync);sync();return()=>{mounted.current=false;--saved.active;saved.listeners.delete(sync);++epoch.current;};},[saved]);
 useEffect(()=>{const timer=setInterval(()=>setNow(Date.now()),1000);return()=>clearInterval(timer);},[]);
 function remember(op:Intent|null){saved.pending=op;for(const listener of saved.listeners)listener();}
 function change(next:IntegrationForm){saved.form=next;setForm(next);}
 const parentFingerprint=fingerprint(props.task);
 const refresh=useCallback(async()=>{
  const p=current.current,stamp=++epoch.current,parent=fingerprint(p.task);setFresh(false);setLifecycleReady(false);setContext(null);setObservation(null);setError('');setContextError('');
  if(saved.pending)remember({...saved.pending,readBack:false});
  if(!p.connected){setError(integrationMessages[p.language].disconnected);return;}
  setLoading(true);
  try{
   const [snapshot,readTask,scopeRows,policyRows,runRows]=await Promise.all([api.snapshot(),api.taskGet(p.task.id),goalApi.scopesList(p.task.id),pages(after=>integrationApi.policies(p.task.id,after),row=>row.id),pages(after=>integrationApi.list(p.task.id,after),row=>row.id)]);
   if(!mounted.current||stamp!==epoch.current||parent!==fingerprint(current.current.task))return;
   if(snapshot.database_schema_version!==19||snapshot.api_version!==1||!safeInteger(snapshot.sequence)||snapshot.sequence<saved.sequenceFloor||readTask.id!==p.task.id||readTask.project_id!==p.task.project_id||readTask.spec_revision!==p.task.spec_revision||readTask.revision<p.task.revision||readTask.revision<saved.taskFloor||!Array.isArray(scopeRows)||scopeRows.length>256||scopeRows.some(s=>s.task_id!==readTask.id||s.project_id!==readTask.project_id||s.goal?.task_id!==readTask.id||!safeInteger(s.revision,1)||!safeInteger(s.expires_at_ms,Number.MIN_SAFE_INTEGER))||new Set(scopeRows.map(s=>s.id)).size!==scopeRows.length||new Set(policyRows.map(s=>s.id)).size!==policyRows.length||new Set(runRows.map(s=>s.id)).size!==runRows.length)throw new Error(integrationMessages[p.language].invalid);
   const scopeId=saved.form.scopeId||scopeRows.find(s=>!s.revoked&&s.goal.spec_revision===readTask.spec_revision)?.id||'';
   let ctx:IntegrationContextView|null=null,ctxError='';
   const nextPolicies=new Map(saved.policies),nextRuns=new Map(saved.runs);
   for(const policy of policyRows){if(policy.selection.task_id!==readTask.id||policy.bindings.task_id!==readTask.id||policy.bindings.project_id!==readTask.project_id)throw new Error(integrationMessages[p.language].invalid);const floor=nextPolicies.get(policy.id),value=stable(policy);if(floor&&(policy.revision<floor.revision||policy.revision===floor.revision&&value!==floor.value))throw new Error(integrationMessages[p.language].invalid);nextPolicies.set(policy.id,{revision:policy.revision,value});}
   const runViews=await Promise.all(runRows.map(async run=>{const policy=policyRows.find(row=>row.id===run.policy_id);if(!policy||!integrationRunFits(run,policy,{...readTask,acceptance_ref:run.spec_revision===readTask.spec_revision?readTask.acceptance_ref:null}))throw new Error(integrationMessages[p.language].invalid);const value=await integrationApi.get(run.id);if(value.run.id!==run.id||!integrationRunFits(value.run,policy,{...readTask,acceptance_ref:run.spec_revision===readTask.spec_revision?readTask.acceptance_ref:null})||value.run.revision<run.revision)throw new Error(integrationMessages[p.language].invalid);const floor=nextRuns.get(run.id),text=stable(value.run);if(floor&&(value.run.revision<floor.revision||value.run.revision===floor.revision&&text!==floor.value))throw new Error(integrationMessages[p.language].invalid);nextRuns.set(run.id,{revision:value.run.revision,value:text});return value;}));
   if(!mounted.current||stamp!==epoch.current||parent!==fingerprint(current.current.task))return;
   // Lifecycle reads do not depend on a successful source/target hash witness.
   // Publish exact policy/run CAS records before the potentially expensive context read.
   saved.taskFloor=readTask.revision;saved.sequenceFloor=snapshot.sequence;saved.policies=nextPolicies;saved.runs=nextRuns;
   setTask(readTask);setScopes(scopeRows);setPolicies(policyRows);setViews(runViews);setReadParent(parent);setLifecycleReady(true);
   if(saved.pending)remember({...saved.pending,readBack:true});else setPending(null);
   if(scopeId)try{ctx=await integrationApi.context(readTask.id,scopeId);const s=scopeRows.find(row=>row.id===scopeId);if(!s||ctx.preview_only!==true||ctx.task_revision!==readTask.revision||ctx.bindings.task_id!==readTask.id||ctx.bindings.project_id!==readTask.project_id||ctx.bindings.spec_revision!==readTask.spec_revision||ctx.bindings.goal_scope_id!==s.id||ctx.bindings.goal_scope_digest!==s.scope_digest||ctx.bindings.goal_scope_expires_at_ms!==s.expires_at_ms||ctx.bindings.goal_scope_revision!==s.revision||ctx.bindings.workspace_id!==s.workspace_id||ctx.as_of_sequence<snapshot.sequence||ctx.as_of_sequence<saved.sequenceFloor)throw new Error(integrationMessages[p.language].invalid);}catch(failure){ctx=null;ctxError=failure instanceof Error?failure.message:integrationMessages[p.language].invalid;}
   const targetRows=await pages(after=>integrationApi.targets(p.task.id,after),row=>row.target_ref);
   if(new Set(targetRows.map(row=>row.target_ref)).size!==targetRows.length)throw new Error(integrationMessages[p.language].invalid);
   if(!mounted.current||stamp!==epoch.current||parent!==fingerprint(current.current.task))return;
   saved.sequenceFloor=Math.max(snapshot.sequence,ctx?.as_of_sequence??0);
   setTargets(targetRows);setContext(ctx);setContextError(ctxError);setFresh(true);
   if(saved.form.scopeId!==scopeId){const next={...saved.form,scopeId};saved.form=next;setForm(next);}
  }catch(failure){if(mounted.current&&stamp===epoch.current)setError(failure instanceof Error?failure.message:integrationMessages[p.language].error);}
  finally{if(mounted.current&&stamp===epoch.current)setLoading(false);}
 },[saved,props.connected,parentFingerprint,form.scopeId]);
 useEffect(()=>{void refresh();},[refresh]);
 const polling=views.some(view=>active(view.run));
 useEffect(()=>{if(!props.open||!props.connected||loading||busy||!fresh||!polling)return;const timer=setTimeout(()=>void refresh(),1500);return()=>clearTimeout(timer);},[props.open,props.connected,loading,busy,fresh,polling,views,refresh]);
 const narrowDisabled=capacity||!props.connected||busy||saved.writing||!lifecycleReady||readParent!==parentFingerprint;
 const disabled=narrowDisabled||loading||!fresh;
 const scope=scopes.find(s=>s.id===form.scopeId),target=targets.find(row=>row.target_ref===form.targetRef);
 const scopeCurrent=!!scope&&!scope.revoked&&scope.expires_at_ms>now&&scope.goal.spec_revision===task.spec_revision&&scope.binding.host_id==='local'&&!!context&&context.bindings.goal_scope_expires_at_ms>now&&context.bindings.grant_lineage.every(grant=>grant.expires_at_ms>now);
 let selectedRefsValid=false;
 if(context)try{selectedRefsValid=integrationSelectedValidators(form,context).some(ref=>ref.kind==='data'||ref.kind==='command');}catch{/* A disappeared/changed reference blocks a new approval, never substitutes one. */}
 const canApprove=!disabled&&!pending&&!!context&&scopeCurrent&&selectedRefsValid&&!!target&&!target.checked_out&&['draft','running','accepted'].includes(task.state);
 async function perform(op:Intent){
  const narrowing=op.kind==='cancel'||op.kind==='revoke'||op.kind==='reconcile'||op.unknown&&op.readBack;
  if(capacity||saved.writing||!current.current.connected||!(narrowing?lifecycleReady:fresh)||readParent!==fingerprint(current.current.task))return;
  saved.writing=true;remember({...op,unknown:false,readBack:false});setBusy(true);setFresh(false);setLifecycleReady(false);setLoading(false);setError('');++epoch.current;
  try{
   if(op.kind==='approve'){const policy=await integrationApi.approve(op.selection,op.key);if(!integrationPolicyFits(policy,{...task,spec_revision:op.selection.expected_spec_revision})||stable(policy.selection)!==stable(op.selection))throw new Error(t.invalid);}
   else if(op.kind==='revoke'){const policy=await integrationApi.revoke(op.policyId,op.revision,op.key);if(policy.id!==op.policyId||policy.revision<op.revision||!policy.revoked)throw new Error(t.invalid);}
   else if(op.kind==='start'){const view=await integrationApi.start(op.policyId,op.revision,op.key);if(view.run.policy_id!==op.policyId||view.run.task_id!==task.id)throw new Error(t.invalid);}
   else if(op.kind==='cancel'){const view=await integrationApi.cancel(op.integrationId,op.revision,op.key);if(view.run.id!==op.integrationId||view.run.task_id!==task.id||view.run.revision<op.revision)throw new Error(t.invalid);}
   else if(op.kind==='reconcile'){const result=await integrationApi.reconcile(op.integrationId,op.revision,op.key);if(result.integration.run.id!==op.integrationId||result.integration.run.task_id!==task.id||result.integration.run.revision<op.revision)throw new Error(t.invalid);if(mounted.current)setObservation(result);}
   if(saved.pending?.key===op.key)remember(null);
  }catch(failure){if(uncertain(failure)){remember({...op,unknown:true,readBack:false});if(mounted.current)setError(t.pending);}else{remember(null);if(mounted.current)setError(`${failure instanceof DaemonError&&failure.code==='PERMISSION_DENIED'?t.nativeDenied:t.error}: ${failure instanceof Error?failure.message:''}`);}}
  finally{saved.writing=false;for(const listener of saved.listeners)listener();}
 }
 const intent=(operation:Omit<Extract<Intent,{kind:'approve'}>,'key'|'unknown'|'readBack'>|Omit<Extract<Intent,{kind:'revoke'|'start'}>,'key'|'unknown'|'readBack'>|Omit<Extract<Intent,{kind:'cancel'|'reconcile'}>,'key'|'unknown'|'readBack'>):Intent=>({...operation,key:crypto.randomUUID(),unknown:false,readBack:false});
 function approve(event:FormEvent){event.preventDefault();if(!canApprove||!context||!target)return;try{void perform(intent({kind:'approve',selection:integrationSelection(form,context,target)}));}catch(failure){setError(failure instanceof Error?failure.message:t.invalid);}}
 const updateReservation=(key:'preparation'|'cas',value:IntegrationReservationForm)=>change({...form,[key]:value});
 const zh = props.language === 'zh';
 const advanced = zh ? '高级集成选项' : 'Advanced integration settings';
 const stateLabels: Record<IntegrationRun['state'], string> = zh ? {
   queued: '排队中', capturing: '采集变更', preparing: '准备合入', validating: '执行检查',
   cas_prepared: '等待更新分支', confirmed_local_ref: '已更新本地分支', blocked: '已阻塞', stale_target: '目标分支已推进',
   failed: '失败', cancel_requested: '已请求取消', cancelled: '已取消', outcome_unknown: '结果未知',
 } : {
   queued: 'Queued', capturing: 'Capturing changes', preparing: 'Preparing merge', validating: 'Running checks',
   cas_prepared: 'Branch update pending', confirmed_local_ref: 'Local branch updated', blocked: 'Blocked', stale_target: 'Target branch moved',
   failed: 'Failed', cancel_requested: 'Cancellation requested', cancelled: 'Cancelled', outcome_unknown: 'Outcome unknown',
 };
 return <section aria-label={t.title}><Button type="button" disabled={!props.connected||busy||loading||saved.writing} onClick={()=>void refresh()}>{t.refresh}</Button>{loading&&<p role="status">{t.refresh}</p>}{!fresh&&!loading&&!busy&&<p role="status">{t.fresh}</p>}{error&&<p role="alert">{error}</p>}{contextError&&<p role="alert">{contextError}</p>}{capacity&&<p role="alert">{t.capacity}</p>}{pending&&<section aria-label={t.original}><p>{t.pending}</p><Disclosure><DisclosureLabel>{t.details}</DisclosureLabel><Code>{pending.key}</Code></Disclosure><Button type="button" disabled={narrowDisabled||!pending.unknown||!pending.readBack} onClick={()=>void perform(pending)}>{t.recover}</Button></section>}
 {!views.length && <p>{t.task}: {taskHasAcceptanceProjection(task) ? t.acceptedTask : t.notAcceptedTask}</p>}
 {policies.map(policy=>{const fits=integrationPolicyFits(policy,task),sameIdentity=policy.selection.task_id===task.id&&policy.bindings.task_id===task.id&&policy.bindings.project_id===task.project_id,valid=fits&&!policy.revoked&&policy.expires_at_ms>now;return <section key={policy.id} aria-label={`${t.policy} ${policy.id}`}><p><Code>{policy.bindings.source.head.slice(0, 8)} → {policy.selection.target_ref.replace(/^refs\/heads\//, '')}</Code> · {policy.revoked ? (zh ? '已撤销' : 'Revoked') : policy.expires_at_ms<=now ? (zh ? '已过期' : 'Expired') : (zh ? '已授权' : 'Authorized')}</p>{valid&&!views.some(view=>view.run.policy_id===policy.id)&&<p><span className="integration-evidence-text">{t.waiting}</span></p>}<IntegrationPolicyDetails policy={policy} language={props.language}/><Button type="button" disabled={narrowDisabled||!!pending||!sameIdentity||policy.revoked} onClick={()=>void perform(intent({kind:'revoke',policyId:policy.id,revision:policy.revision}))}>{t.revoke}</Button><Button type="button" disabled={disabled||!!pending||!valid||!taskHasAcceptanceProjection(task)} onClick={()=>void perform(intent({kind:'start',policyId:policy.id,revision:policy.revision}))}>{t.wake}</Button></section>;})}
 {views.map(view=><section key={view.run.id}>
   <p><Code>{view.run.source_commit?.slice(0, 8) ?? '—'} → {view.run.target_ref.replace(/^refs\/heads\//, '')}</Code> · {stateLabels[view.run.state]}</p>
   {view.run.last_error && <p>{view.run.last_error.message}</p>}
   {view.run.validation_receipts.length > 0 && <p>{view.run.validation_receipts.filter(receipt => receipt.round === view.run.round && receipt.passed).length}/{view.run.validation_receipts.filter(receipt => receipt.round === view.run.round).length} {zh ? '项检查通过' : 'checks passed'}</p>}
   <Disclosure><DisclosureLabel>{t.runs}</DisclosureLabel><p>{t.readonly}</p><IntegrationRunEvidence view={view} language={props.language}/></Disclosure><IntegrationBudget bindings={policies.find(p=>p.id===view.run.policy_id)!.bindings} usage={view.shared_usage} language={props.language}/><Button type="button" disabled={narrowDisabled||!!pending||view.run.cancel_requested||['cancelled','confirmed_local_ref','failed'].includes(view.run.state)} onClick={()=>void perform(intent({kind:'cancel',integrationId:view.run.id,revision:view.run.revision}))}>{t.cancel}</Button><Button type="button" disabled={narrowDisabled||!!pending} onClick={()=>void perform(intent({kind:'reconcile',integrationId:view.run.id,revision:view.run.revision}))}>{t.reconcile}</Button></section>)}
 {context && target && <p><Code>{context.bindings.source.head.slice(0, 8)} → {target.target_ref.replace(/^refs\/heads\//, '')}</Code></p>}
 <Form onSubmit={approve}><Fieldset disabled={disabled||!!pending}><legend>{t.policy}</legend><label>{t.scope}<Select value={form.scopeId} onChange={selectedValue=>{setFresh(false);change({...form,scopeId:selectedValue,extraValidators:[]});}}><SelectOption value="">—</SelectOption>{scopes.map(s=><SelectOption key={s.id} value={s.id}>{s.id}{s.revoked?' · revoked':''}</SelectOption>)}</Select></label>{scope&&<p>{t.scopeExpiry}: {new Date(scope.expires_at_ms).toISOString()}</p>}<label>{t.target}<Select value={form.targetRef} onChange={selectedValue=>change({...form,targetRef:selectedValue})}><SelectOption value="">{t.choose}</SelectOption>{targets.map(row=><SelectOption key={row.target_ref} value={row.target_ref} disabled={row.checked_out}>{row.target_ref}{row.checked_out?` · ${t.checked}`:''}</SelectOption>)}</Select></label>{targets.length===0&&<p>{t.noTargets}</p>}<Disclosure><DisclosureLabel>{advanced}</DisclosureLabel>{target&&<p>{t.head}: <Code>{target.head}</Code></p>}<label>{t.rounds}<Input type="number" min="1" max="8" value={form.rounds} onChange={e=>change({...form,rounds:e.target.value})}/></label><label>{t.advance}<Select value={form.advance} onChange={selectedValue=>change({...form,advance:selectedValue as IntegrationForm['advance']})}><SelectOption value="block">{t.block}</SelectOption><SelectOption value="bounded_descendant_reprepare">{t.descendant}</SelectOption></Select></label><label>{t.ttl}<Input type="number" min="1" value={form.ttl} onChange={e=>change({...form,ttl:e.target.value})}/></label><p>{t.expiry}</p>{context&&<Disclosure><DisclosureLabel>{t.validators}</DisclosureLabel><p>{props.language==='zh'?'原范围的必需规则不能取消。可显式添加同一工作区已批准的正确性检查；原生对话框会独立审阅，原 Goal 范围不变。':'Required Goal rules cannot be removed. Explicitly add an already-approved correctness check for the same workspace; the native dialog reviews the independent integration permission without changing the Goal scope.'}</p><ul>{integrationContextValidators(context).map(ref=><li key={integrationValidatorKey(ref)}>{integrationValidatorKey(ref)} · {props.language==='zh'?'必需':'required'}</li>)}</ul>{context.available_validators.map(def=><label key={integrationValidatorKey(def.reference)}><Input type="checkbox" checked={form.extraValidators.includes(integrationValidatorKey(def.reference))} onChange={e=>{const key=integrationValidatorKey(def.reference);change({...form,extraValidators:e.target.checked?[...form.extraValidators,key]:form.extraValidators.filter(v=>v!==key)});}}/>{props.language==='zh'?'添加检查':'Add check'} {integrationValidatorKey(def.reference)}<span>{def.definition_digest}</span></label>)}</Disclosure>}<Disclosure><DisclosureLabel>{t.reservation}</DisclosureLabel><ReservationForm value={form.preparation} language={props.language} name={t.prep} onChange={value=>updateReservation('preparation',value)}/>{context&&[...integrationContextValidators(context),...context.available_validators.filter(def=>form.extraValidators.includes(integrationValidatorKey(def.reference))).map(def=>def.reference)].map(ref=><ReservationForm key={integrationValidatorKey(ref)} value={form.validators[integrationValidatorKey(ref)]??newIntegrationReservation()} language={props.language} name={`${t.validators} ${integrationValidatorKey(ref)}`} onChange={value=>change({...form,validators:{...form.validators,[integrationValidatorKey(ref)]:value}})}/>)}<ReservationForm value={form.cas} language={props.language} name={t.cas} onChange={value=>updateReservation('cas',value)}/><p>{t.quota}</p></Disclosure><p>{t.intro}</p><p>{t.separate}</p><p>{t.noReplay}</p><p>{t.full}</p></Disclosure><Button type="submit" className="primary" disabled={!canApprove}>{t.approve}</Button>{(!context||!selectedRefsValid)&&<p>{t.noScope}</p>}</Fieldset></Form>
 {context&&<IntegrationBudget bindings={context.bindings} usage={context.shared_usage} language={props.language}/>}
 {observation&&<section aria-label={t.targetObserved}><p>{t.targetObserved}: {observation.observed_target_head??t.unknown}</p><p>{observation.historical_cas_confirmed?t.historyProof:t.observedOnly}</p><p>{observation.observation_scope}</p></section>}
 </section>;
}
function ReservationForm({value,onChange,name,language}:{value:IntegrationReservationForm;onChange:(v:IntegrationReservationForm)=>void;name:string;language:Language}){const t=integrationMessages[language];return <Fieldset><legend>{name}</legend>{(['runtime','output','tokens','cost'] as const).map(key=><label key={key}>{name} · {t[key]}<Input type="number" min={key==='runtime'||key==='output'?1:0} value={value[key]} onChange={e=>onChange({...value,[key]:e.target.value})}/></label>)}</Fieldset>;}
