import { Button, Code, Disclosure, DisclosureLabel, Title } from './ui';
import { useCallback,useEffect,useRef,useState } from 'react';
import { DaemonError,taskAllowsExecution,type Task } from './api';
import { goalApi,safeInteger,type GoalPlan,type GoalScope } from './goal-api';
import { GoalExecution,legacyGoalExecutionPending } from './GoalExecution';
import { goalExecutionApi,goalRunShape,goalRunNeedsReconciliation } from './goal-execution-api';
import { goalGraphApi as api,type GoalGraphSelection,type GoalGraphAdvance,type GoalNodeSelection } from './goal-graph-api';
import type { GraphRunSummary,GraphRunDetails,GraphOwnerDecisionResult } from './goal-graph-types';
import { graphSummaryShape,graphDetailsShape,graphSummaryMeetsFloor,graphReceiptFitsFloor,graphDetailsMeetFloor,graphViewConsistent,graphViewClosed,graphCanAdvanceView,graphCanReviewOwner,graphRunCanCancel,graphRunPolling,graphDecisionShape,type GraphEvidenceFloor } from './goal-graph-guards';
import { GoalGraphExecutionHistory } from './GoalGraphExecutionHistory';
import { goalGraphMessages } from './goal-graph-i18n';
import { graphGraphLabel } from './goal-graph-labels';
import type { Language } from './i18n';
import './goal-graph.css';
type Props={task:Task;scope:GoalScope;latest:GoalPlan|null;language:Language;connected:boolean;approvalAllowed:boolean;historyScopes?:GoalScope[];openRequest?:string;requestedRun?:string;requestedGraph?:boolean};
type Intent={mode:'graph';kind:'approve'|'advance'|'cancel'|'owner'|'reject';key:string;scopeId:string;rootGrantId:string;inputRevision:string;planRevision:number;planDigest:string;sourcePlanRevision?:number;sourcePlanDigest?:string;runId?:string;nodeId?:string;revision?:number;selection?:GoalGraphSelection;advance?:GoalGraphAdvance;node?:GoalNodeSelection;floors:[string,GraphEvidenceFloor][];ledger:number;uncertain:boolean;reconciled:boolean;receipt?:{runId:string;revision:number;decisionId?:string;approvalId?:string;decision?:'accepted'|'rejected'}};
const intents=new Map<string,Intent>();
const uncertain=(failure:unknown)=>!(failure instanceof DaemonError)||failure.code==='OUTCOME_UNKNOWN'||!['none','not_started'].includes(failure.sideEffectState);
export const goalPlanExecutionSupported=(plan:GoalPlan|null)=>!!plan&&!!plan.proposal&&Array.isArray(plan.proposal.nodes)&&plan.proposal.nodes.length>0&&plan.proposal.nodes.length<=256&&plan.proposal.nodes.every(node=>!!node&&['work','summary','validate','owner_approval'].includes(node.kind)&&Array.isArray(node.dependencies)&&node.dependencies.every(id=>typeof id==='string'));
export const goalPlanUsesGraph=(plan:GoalPlan|null)=>!!plan&&(!goalPlanExecutionSupported(plan)||plan.proposal.nodes.some(node=>['validate','owner_approval'].includes(node.kind)||node.dependencies.length>0));
const storedPlan=(plan:GoalPlan|null,task:Task,scope:GoalScope)=>taskAllowsExecution(task)&&goalPlanExecutionSupported(plan)&&!!plan&&plan.scope_id===scope.id&&plan.state==='validated_proposal'&&plan.dispatched===false&&/^[a-f0-9]{64}$/.test(plan.digest)&&plan.proposal.schema_version===1&&safeInteger(plan.proposal.revision,1)&&plan.proposal.expected_revision===plan.proposal.revision-1&&plan.proposal.scope_revision===scope.authority_revision&&plan.proposal.nodes.length>0&&plan.proposal.nodes.length<=256&&(['project_id','root_task_id','task_id','spec_revision','input_revision']as const).every(key=>plan.proposal.goal[key]===scope.goal[key])&&scope.task_id===task.id&&scope.project_id===task.project_id;
export function GoalGraphExecution(props:Props){
  const t=goalGraphMessages[props.language],[graph,setGraph]=useState(legacyGoalExecutionPending(props.task.id)?false:intents.has(props.task.id)||props.requestedGraph===true||goalPlanUsesGraph(props.latest)),[legacySafe,setLegacySafe]=useState(false),[held,setHeld]=useState(legacyGoalExecutionPending(props.task.id)||intents.has(props.task.id));
  useEffect(()=>{if(legacyGoalExecutionPending(props.task.id))setGraph(false);else if(intents.has(props.task.id)||props.requestedGraph===true||goalPlanUsesGraph(props.latest))setGraph(true);},[props.task.id,props.scope.id,props.latest,props.requestedGraph]);
  const choose=(next:boolean)=>{if(!legacyGoalExecutionPending(props.task.id)&&!intents.has(props.task.id)&&(!goalPlanUsesGraph(props.latest)||next))setGraph(next);};
  return <GoalExecution {...props} requestedRun={props.requestedGraph===false?props.requestedRun:undefined} onPendingChange={setHeld} approvalAllowed={props.approvalAllowed&&goalPlanExecutionSupported(props.latest)&&(graph||legacySafe)&&!intents.has(props.task.id)} panel={graph?expanded=><GraphPanel key={`${props.task.id}:${props.scope.id}`} {...props} approvalAllowed={props.approvalAllowed&&goalPlanExecutionSupported(props.latest)} expanded={expanded} onHeld={setHeld}/>:undefined} footer={()=><Disclosure data-testid="goal-execution-options"><DisclosureLabel>{t.advanced}</DisclosureLabel><p>{graph?t.graph:t.legacy}</p><LegacyModeGate {...props} enabled={!graph} onSafe={setLegacySafe}/><Button data-testid="goal-execution-switch" data-mode-target={graph?'legacy':'graph'} type="button" disabled={held||graph&&goalPlanUsesGraph(props.latest)} onClick={()=>choose(!graph)}>{graph?t.useLegacy:t.useGraph}</Button></Disclosure>}/>;
}
function LegacyModeGate({task,scope,historyScopes,language,connected,enabled,onSafe}:Props&{enabled:boolean;onSafe:(safe:boolean)=>void}){
  const [error,setError]=useState(''),[version,setVersion]=useState(0),t=goalGraphMessages[language],floor=useRef(new Map<string,GraphRunSummary>());
  useEffect(()=>{let current=true;onSafe(false);setError('');if(!enabled||!connected)return;void(async()=>{try{
    const rows=await api.list(task.id);if(!current)return;if(!Array.isArray(rows)||rows.length>256||rows.some(row=>!graphSummaryShape(row,task))||new Set(rows.map(row=>row.run.id)).size!==rows.length)throw new Error(t.scope);
    for(const [id,before]of floor.current){const row=rows.find(row=>row.run.id===id);if(!row||!graphSummaryMeetsFloor(row,before))throw new Error(t.scope);}
    for(const row of rows)floor.current.set(row.run.id,structuredClone({graph_contract_version:row.graph_contract_version,run:row.run,ledger_revision:row.ledger_revision,task_accepted:row.task_accepted}));
    if(rows.some(row=>!['cancelled','failed'].includes(row.run.state))){onSafe(false);return;}
    for(const row of rows){const binding=(historyScopes??[scope]).find(item=>item.id===row.run.scope_id&&item.task_id===task.id&&item.project_id===task.project_id);if(!binding)throw new Error(t.scope);const detail=await api.get(row.run.id);if(!current)return;if(!graphDetailsShape(detail,task,binding)||!graphSummaryMeetsFloor(detail,row)||!graphViewClosed(detail))throw new Error(t.scope);floor.current.set(row.run.id,structuredClone({graph_contract_version:detail.graph_contract_version,run:detail.run,ledger_revision:detail.ledger_revision,task_accepted:detail.task_accepted}));}
    if(current)onSafe(!intents.has(task.id));
  }catch(failure){if(current){onSafe(false);setError(failure instanceof Error?failure.message:t.error);}}})();return()=>{current=false;};},[task.id,scope.id,historyScopes,connected,enabled,onSafe,version,t.scope,t.error]);
  return enabled?<><Button type="button" disabled={!connected} onClick={()=>setVersion(value=>value+1)}>{t.refresh} · {t.graph}</Button>{error&&<p>{error}</p>}</>:null;
}
function GraphPanel({task,scope,latest,language,connected,approvalAllowed,expanded,onHeld,openRequest,requestedRun,requestedGraph}:Props&{expanded:boolean;onHeld:(blocked:boolean)=>void}){
  const t=goalGraphMessages[language],saved=intents.get(task.id);
  const [rows,setRows]=useState<GraphRunSummary[]>([]),[view,setView]=useState<GraphRunDetails|null>(null),[fresh,setFresh]=useState(false),[summaryFresh,setSummaryFresh]=useState(false),[busy,setBusy]=useState(false),[loading,setLoading]=useState(false),[error,setError]=useState(''),[pending,setPending]=useState(saved??null),[legacyBlocked,setLegacyBlocked]=useState(true),[tick,setTick]=useState(0),[paused,setPaused]=useState(false);
  const mounted=useRef(true),sequence=useRef(0),writing=useRef(false),floors=useRef(new Map<string,GraphEvidenceFloor>(saved?.floors??[])),ledger=useRef(saved?.ledger??0),selected=useRef(''),reads=useRef(0);
  const directRead=useRef<string | undefined>(undefined);
  const context=useRef({task,scope,latest,approvalAllowed});context.current={task,scope,latest,approvalAllowed};
  useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;++sequence.current;};},[]);
  useEffect(()=>{onHeld(busy||!!pending);return()=>onHeld(false);},[busy,pending,onHeld]);
  const refresh=useCallback(async(manual=true)=>{
    if(manual){reads.current=0;setPaused(false);}setFresh(false);setSummaryFresh(false);setError('');const current=++sequence.current;
    const saved=intents.get(task.id);if(saved){const hold={...saved,reconciled:false};intents.set(task.id,hold);setPending(hold);}
    if(!connected){setError(t.disconnected);return;}
    if(saved&&(saved.scopeId!==scope.id||saved.rootGrantId!==scope.root_grant_id||saved.inputRevision!==scope.input_revision)){setError(t.foreignPending);return;}
    setLoading(true);
    try{
      const [all,legacy]=await Promise.all([api.list(task.id),goalExecutionApi.list(task.id)]);
      if(!mounted.current||current!==sequence.current)return;
      if(!Array.isArray(all)||all.length>256||all.some(row=>!graphSummaryShape(row,context.current.task))||new Set(all.map(row=>row.run.id)).size!==all.length||!Array.isArray(legacy)||legacy.length>256||legacy.some(row=>!goalRunShape(row,context.current.task))||new Set(legacy.map(row=>row.id)).size!==legacy.length||legacy.some(row=>all.some(graph=>graph.run.id===row.id)))throw new Error(t.scope);
      for(const [id,floor]of floors.current){const row=all.find(item=>item.run.id===id);if(!row||!graphSummaryMeetsFloor(row,floor.summary))throw new Error(t.scope);}
      const scoped=all.filter(row=>row.run.scope_id===scope.id);if(scoped.some(row=>!graphSummaryShape(row,context.current.task,context.current.scope)||row.ledger_revision<ledger.current))throw new Error(t.scope);
      // A valid monotonic summary can authorize only a narrowing cancel, even
      // when artifact detail cannot be represented safely in the renderer.
      for(const row of all){const previous=floors.current.get(row.run.id);floors.current.set(row.run.id,{summary:structuredClone(row),details:previous?.details??null});ledger.current=Math.max(ledger.current,row.ledger_revision);}
      setRows(all);setSummaryFresh(true);
      const op=intents.get(task.id);
      const wanted = !op && openRequest && directRead.current !== openRequest && requestedGraph === true ? requestedRun : undefined;
      if (wanted && !scoped.some(row => row.run.id === wanted)) throw new Error(t.scope);
      const id=op?.receipt?.runId??op?.runId??wanted??(scoped.some(row=>row.run.id===selected.current)?selected.current:scoped[0]?.run.id);
      let detail:GraphRunDetails|null=null;
      if(id){detail=await api.get(id);if(!mounted.current||current!==sequence.current)return;const listed=scoped.find(row=>row.run.id===id);if(!listed||!graphDetailsShape(detail,context.current.task,context.current.scope)||detail.run.id!==id||!graphSummaryMeetsFloor(detail,listed)||detail.ledger_revision<ledger.current||floors.current.has(id)&&!graphDetailsMeetFloor(detail,floors.current.get(id)!))throw new Error(t.scope);}
      const currentRows=all.map(row=>row.run.id===detail?.run.id?detail:row);
      for(const row of currentRows){const prior=floors.current.get(row.run.id);floors.current.set(row.run.id,{summary:structuredClone(row),details:detail?.run.id===row.run.id?structuredClone(detail):prior?.details??null});ledger.current=Math.max(ledger.current,row.ledger_revision);}
      if (wanted) directRead.current=openRequest;
      selected.current=id??'';setRows(currentRows);setView(detail);setLegacyBlocked(legacy.some(goalRunNeedsReconciliation)||legacyGoalExecutionPending(task.id));setFresh(true);
      if(op){
        const supported=!detail||graphViewConsistent(detail);const receipt=op.receipt;
        const decision=receipt?.decisionId&&detail?.owner_decisions.find(d=>d.id===receipt.decisionId);
        const expectedDecision=op.kind==='owner'?'accepted':op.kind==='reject'?'rejected':undefined;
        const exactDecision=!receipt?.decisionId||!!decision&&!!expectedDecision&&receipt.decision===expectedDecision&&decision.run_id===op.runId&&decision.run_id===receipt.runId&&decision.node_id===op.nodeId&&decision.plan_revision===op.planRevision&&decision.plan_digest===op.planDigest&&decision.approval_id===receipt.approvalId&&decision.decision===expectedDecision&&decision.source===(expectedDecision==='accepted'?'local_owner_confirmation':'local_owner_rejection');
        const exact=receipt&&currentRows.some(row=>row.run.id===receipt.runId&&row.run.revision>=receipt.revision)&&exactDecision;
        if(exact&&supported){intents.delete(task.id);setPending(null);}
        else{const foreignDecision=!!decision&&!exactDecision;const reconciled={...op,uncertain:op.uncertain||foreignDecision,floors:[...floors.current],ledger:ledger.current,reconciled:supported};intents.set(task.id,reconciled);setPending(reconciled);if(foreignDecision)setError(t.scope);}
      }else setPending(null);
    }catch(failure){if(mounted.current&&current===sequence.current){setFresh(false);setView(null);setError(failure instanceof Error?failure.message:t.error);}}
    finally{if(mounted.current&&current===sequence.current){setLoading(false);setTick(value=>value+1);}}
  },[task.id,scope.id,scope.root_grant_id,scope.input_revision,connected,t.scope,t.disconnected,t.foreignPending,t.error,openRequest,requestedRun,requestedGraph]);
  useEffect(()=>{void refresh();},[refresh]);
  useEffect(()=>{if(!expanded||!connected||!fresh||loading||busy||pending||!rows.some(graphRunPolling))return;if(reads.current>=20){setPaused(true);return;}const timer=setTimeout(()=>{++reads.current;void refresh(false);},500);return()=>clearTimeout(timer);},[expanded,connected,fresh,loading,busy,pending,rows,tick,refresh]);
  const disabled=!connected||!fresh||loading||busy;
  const cancelDisabled=!connected||!summaryFresh||loading||busy;
  const canApprove=!disabled&&!pending&&!legacyBlocked&&!legacyGoalExecutionPending(task.id)&&approvalAllowed&&storedPlan(latest,task,scope)&&rows.every(row=>['cancelled','failed'].includes(row.run.state))&&(!view||graphViewClosed(view));
  const canAdvance=!disabled&&!pending&&!legacyBlocked&&approvalAllowed&&!!view&&graphCanAdvanceView(view)&&storedPlan(latest,task,scope)&&latest!.proposal.revision>view.run.plan_revision;
  const matchingPending=!!pending&&pending.mode==='graph'&&pending.scopeId===scope.id&&pending.rootGrantId===scope.root_grant_id&&pending.inputRevision===scope.input_revision&&(!pending.runId?latest?.proposal.revision===pending.planRevision&&latest.digest===pending.planDigest:view?.run.id===pending.runId&&(view.run.plan_revision===pending.planRevision&&view.run.plan_digest===pending.planDigest||pending.kind==='advance'&&view.run.plan_revision===pending.sourcePlanRevision&&view.run.plan_digest===pending.sourcePlanDigest)&&(pending.kind!=='advance'||latest?.proposal.revision===pending.planRevision&&latest.digest===pending.planDigest)&&(!pending.nodeId||view.nodes.some(node=>node.plan_revision===pending.planRevision&&node.node.id===pending.nodeId)));
  const canRecover=!disabled&&!!pending&&pending.uncertain&&pending.reconciled&&matchingPending&&!legacyGoalExecutionPending(task.id)&&(!view||graphViewConsistent(view));
  async function mutate(op:Intent){
    if(!intents.has(task.id)&&intents.size>=32){setError(t.pendingLimit);return;}
    const hold={...op,floors:[...floors.current],ledger:Math.max(ledger.current,op.ledger),reconciled:false};intents.set(task.id,hold);setPending(hold);setError('');++sequence.current;
    try{
      const result=op.kind==='approve'?await api.approve(op.selection!,op.key):op.kind==='advance'?await api.advancePlan(op.advance!,op.revision!,op.key):op.kind==='cancel'?await api.cancel(op.runId!,op.revision!,op.key):op.kind==='owner'?await api.approveNode(op.node!,op.revision!,op.key):await api.rejectNode(op.node!,op.revision!,op.key);
      let receipt:NonNullable<Intent['receipt']>;
      if(op.kind==='owner'||op.kind==='reject'){
        if(!graphDecisionShape(result,op.runId!,op.nodeId!,op.planRevision,op.revision!,op.kind==='owner'?'accepted':'rejected'))throw new Error(t.scope);
        const decision=result as GraphOwnerDecisionResult;receipt={runId:decision.run_id,revision:decision.run_revision,decisionId:decision.owner_decision_id,approvalId:decision.approval_id,decision:op.kind==='owner'?'accepted':'rejected'};
      }else{
        if(!graphSummaryShape(result,task,scope)||result.run.scope_id!==op.scopeId||result.run.root_grant_id!==op.rootGrantId||result.ledger_revision<ledger.current&&!op.uncertain||op.kind==='approve'&&(result.run.plan_revision!==op.planRevision||result.run.plan_digest!==op.planDigest)||op.kind!=='approve'&&(result.run.id!==op.runId||result.run.revision<=op.revision!)||op.kind==='cancel'&&!result.run.cancel_requested||op.kind==='advance'&&(result.run.plan_revision!==op.planRevision||result.run.plan_digest!==op.planDigest||result.run.cancel_requested))throw new Error(t.scope);
        receipt={runId:result.run.id,revision:result.run.revision};const floor=floors.current.get(result.run.id);if(floor&&!graphReceiptFitsFloor(result,floor.summary,op.uncertain))throw new Error(t.scope);ledger.current=Math.max(ledger.current,result.ledger_revision);if(!floor||graphSummaryMeetsFloor(result,floor.summary))floors.current.set(result.run.id,{summary:structuredClone(result),details:floor?.details??null});
      }
      if(intents.get(task.id)?.key!==op.key)return;const acknowledged={...hold,receipt,floors:[...floors.current],ledger:ledger.current};intents.set(task.id,acknowledged);if(mounted.current){setPending(acknowledged);await refresh();}
    }catch(failure){
      if(intents.get(task.id)?.key!==op.key)return;
      if(op.uncertain||uncertain(failure)){const unresolved={...hold,uncertain:true,reconciled:false};intents.set(task.id,unresolved);if(mounted.current){setPending(unresolved);setFresh(false);setError(t.pending);}}
      else{intents.delete(task.id);if(mounted.current){setPending(null);setError(`${failure instanceof DaemonError&&failure.code==='PERMISSION_DENIED'?t.denied:t.error} ${failure instanceof Error?failure.message:''}`);if(failure instanceof DaemonError&&['INPUT_CHANGED','STALE_REVISION'].includes(failure.code)){setFresh(false);setSummaryFresh(false);}}}
    }
  }
  async function write(action:()=>Promise<void>){if(writing.current)return;writing.current=true;setBusy(true);try{await action();}finally{writing.current=false;if(mounted.current)setBusy(false);}}
  const baseIntent=(kind:Intent['kind'],planRevision:number,planDigest:string):Intent=>({mode:'graph',kind,key:crypto.randomUUID(),scopeId:scope.id,rootGrantId:scope.root_grant_id,inputRevision:scope.input_revision,planRevision,planDigest,floors:[...floors.current],ledger:ledger.current,uncertain:false,reconciled:false});
  async function approve(){if(!canApprove||!latest||intents.has(task.id))return;await write(async()=>{
    const initial={revision:latest.proposal.revision,digest:latest.digest,scope:scope.id};
    try{const preview=await goalApi.preview(scope.id,initial.revision);const now=context.current;if(!mounted.current)return;if(!storedPlan(now.latest,now.task,now.scope)||now.scope.id!==initial.scope||now.latest?.proposal.revision!==initial.revision||now.latest.digest!==initial.digest||!now.approvalAllowed||preview.scope_id!==scope.id||preview.plan_id!==latest.proposal.plan_id||preview.plan_revision!==initial.revision||preview.read_only!==true||preview.reservation_made!==false||preview.dispatched!==false||!safeInteger(preview.journal_sequence,1)||preview.journal_sequence<ledger.current||preview.decision!==null&&(preview.decision.plan_digest!==initial.digest||preview.decision.expected_plan_revision!==initial.revision||preview.decision.expected_ledger_revision!==preview.journal_sequence))throw new Error(t.scope);ledger.current=preview.journal_sequence;await mutate({...baseIntent('approve',initial.revision,initial.digest),selection:{scope_id:scope.id,expected_plan_revision:initial.revision,expected_ledger_revision:preview.journal_sequence}});}catch(failure){if(mounted.current){setFresh(false);setError(failure instanceof Error?failure.message:t.error);}}
  });}
  async function currentAction(kind:'advance'|'owner'|'reject',nodeId?:string){if(disabled||pending||!view||!approvalAllowed||!taskAllowsExecution(task)||legacyBlocked||intents.has(task.id))return;if(kind==='advance'&&!canAdvance)return;const node=view.nodes.find(node=>node.node.id===nodeId&&node.plan_revision===view.run.plan_revision);if(kind!=='advance'&&(!node||!graphCanReviewOwner(view,node)))return;
    const original=view;await write(async()=>{try{const detail=await api.get(original.run.id);const now=context.current;if(!mounted.current)return;if(!graphDetailsShape(detail,now.task,now.scope)||!graphDetailsMeetFloor(detail,{summary:original,details:original})||!graphViewConsistent(detail)||!now.approvalAllowed||detail.ledger_revision<ledger.current)throw new Error(t.scope);ledger.current=detail.ledger_revision;
      if(kind==='advance'){if(!graphCanAdvanceView(detail)||!storedPlan(now.latest,now.task,now.scope)||now.latest!.proposal.revision<=detail.run.plan_revision)throw new Error(t.scope);const revision=now.latest!.proposal.revision;await mutate({...baseIntent(kind,revision,now.latest!.digest),runId:detail.run.id,revision:detail.run.revision,sourcePlanRevision:detail.run.plan_revision,sourcePlanDigest:detail.run.plan_digest,advance:{run_id:detail.run.id,expected_plan_revision:revision,expected_ledger_revision:detail.ledger_revision}});}
      else{const current=detail.nodes.find(item=>item.node.id===nodeId&&item.plan_revision===detail.run.plan_revision);if(!current||!graphCanReviewOwner(detail,current)||detail.run.plan_revision!==original.run.plan_revision||detail.run.plan_digest!==original.run.plan_digest)throw new Error(t.scope);await mutate({...baseIntent(kind,detail.run.plan_revision,detail.run.plan_digest),runId:detail.run.id,nodeId,revision:detail.run.revision,node:{run_id:detail.run.id,node_id:nodeId!,expected_plan_revision:detail.run.plan_revision,expected_ledger_revision:detail.ledger_revision}});}
    }catch(failure){if(mounted.current){setFresh(false);setError(failure instanceof Error?failure.message:t.error);}}});
  }
  async function cancel(row:GraphRunSummary){if(cancelDisabled||pending||!graphRunCanCancel(row)||intents.has(task.id))return;await write(()=>mutate({...baseIntent('cancel',row.run.plan_revision,row.run.plan_digest),runId:row.run.id,revision:row.run.revision}));}
  const scopedRuns = rows.filter(row => row.run.scope_id === scope.id);
  const currentRun = scopedRuns.find(row => row.run.id === selected.current) ?? scopedRuns[0];
  const approveButton = <Button data-testid="goal-graph-approve" type="button" className="primary" disabled={!canApprove} onClick={()=>void approve()}>{t.approve}</Button>;
  return <div data-testid="goal-graph-panel" data-task-id={task.id} data-scope-id={scope.id} aria-busy={busy||loading}>
    {error&&<p className="error" role={expanded?'alert':undefined}>{error}</p>}{pending&&<p role={expanded?'status':undefined}>{pending.uncertain?t.pending:t.acknowledged}</p>}{paused&&<p>{t.pollPaused}</p>}
    {view&&<><GoalGraphExecutionHistory view={view} language={language} task={task} scope={scope}/>{view.nodes.filter(node=>node.plan_revision===view.run.plan_revision&&node.node.kind==='owner_approval'&&node.state==='awaiting_owner').map(node=><div key={node.node.id} className="goal-graph-actions"><p>{node.node.goal}</p><Button data-testid="goal-graph-owner-approve" data-node-id={node.node.id} type="button" disabled={disabled||!!pending||!approvalAllowed||!taskAllowsExecution(task)||legacyBlocked||!graphCanReviewOwner(view,node)} onClick={()=>void currentAction('owner',node.node.id)}>{t.owner}</Button><Button data-testid="goal-graph-owner-reject" data-node-id={node.node.id} type="button" disabled={disabled||!!pending||!approvalAllowed||!taskAllowsExecution(task)||legacyBlocked||!graphCanReviewOwner(view,node)} onClick={()=>void currentAction('reject',node.node.id)}>{t.reject}</Button></div>)}</>}
    <div className="goal-graph-actions"><Button data-testid="goal-graph-refresh" type="button" disabled={!connected||busy||loading} onClick={()=>void refresh()}>{t.refresh}</Button>{(!scopedRuns.length || canApprove) && approveButton}{latest&&view&&latest.proposal.revision>view.run.plan_revision&&<Button data-testid="goal-graph-advance" type="button" disabled={!canAdvance} onClick={()=>void currentAction('advance')}>{t.advance}</Button>}{pending?.uncertain&&<Button data-testid="goal-graph-recover" type="button" disabled={!canRecover} onClick={()=>void write(()=>mutate(pending))}>{t.recover}</Button>}
      {currentRun && graphRunCanCancel(currentRun) && <Button data-testid="goal-graph-cancel" data-run-id={currentRun.run.id} type="button" disabled={cancelDisabled || !!pending} onClick={()=>void cancel(currentRun)}>{t.cancel}</Button>}
    </div>
    {!scopedRuns.length && !loading && <p>{t.empty}</p>}
    {scopedRuns.length > 0 && <Disclosure data-testid="goal-graph-runs"><DisclosureLabel>{language === 'zh' ? '执行记录' : 'Run records'}</DisclosureLabel>
      {!canApprove && approveButton}
      {scopedRuns.map(row=><Disclosure data-testid="goal-graph-run" data-run-id={row.run.id} key={row.run.id}><DisclosureLabel>{graphGraphLabel(row.run.state,language)}</DisclosureLabel><Code>{row.run.id}</Code><div className="goal-graph-actions"><Button data-testid="goal-graph-inspect" data-run-id={row.run.id} type="button" disabled={disabled||!!pending} onClick={()=>{selected.current=row.run.id;void refresh();}}>{t.inspect}</Button>{row.run.id !== currentRun?.run.id && graphRunCanCancel(row)&&<Button data-testid="goal-graph-cancel" data-run-id={row.run.id} type="button" disabled={cancelDisabled||!!pending} onClick={()=>void cancel(row)}>{t.cancel}</Button>}</div></Disclosure>)}
    </Disclosure>}
    <Disclosure><DisclosureLabel>{t.boundary}</DisclosureLabel><p>{t.boundaries}</p><p>{t.noAccept}</p><p>{t.cancelHint}</p></Disclosure><Disclosure><DisclosureLabel>{t.limits}</DisclosureLabel>{(['root_budget','project_budget']as const).map(key=><div key={key}><Title order={4}>{key==='root_budget'?t.rootBudget:t.projectBudget}</Title><dl className="goal-graph-facts">{Object.entries(scope[key]).map(([name,value])=><div key={name}><dt>{name}</dt><dd>{value===null?t.notMeasured:value}</dd></div>)}</dl></div>)}<p>{t.chargedHint}</p></Disclosure>
    <GoalExecution {...{task,scope,latest,language,connected}} approvalAllowed={false} title={t.legacy}/></div>;
}
