import { Button, Code, Disclosure, DisclosureLabel, Input } from './ui';
import {useEffect,useRef,useState} from 'react';
import {DaemonError} from './api';
import {type NamedConnection} from './session-api';
import type {Language} from './i18n';
import {connectionDiagnosticsApi,connectionMeetsFloor,sameConnection,attemptMeetsFloor,type ConnectionInspection,type ProbeReceipt} from './connection-diagnostics-api';
import {connectionDiagnosticMessages} from './connection-diagnostics-i18n';
type Pending={key:string;observed:NamedConnection;attemptId?:string;inFlight:boolean};
type Entry={pending?:Pending;receipt?:ProbeReceipt};
export function createDiagnosticUiState(){return {entries:new Map<string,Entry>(),listeners:new Set<()=>void>()};}
const saved=createDiagnosticUiState();
type Props={connection:NamedConnection;language:Language;connected:boolean;onRefresh:()=>void;uiState?:ReturnType<typeof createDiagnosticUiState>};
export function ConnectionDiagnostics(props:Props){return <Panel key={props.connection.id} {...props}/>;}
function Panel({connection,language,connected,onRefresh,uiState=saved}:Props){
 const t=connectionDiagnosticMessages[language],[inspection,setInspection]=useState<{value:ConnectionInspection;base:string}|null>(null),[ack,setAck]=useState(false),[loading,setLoading]=useState(false),[error,setError]=useState(''),[,render]=useState(0),[tick,setTick]=useState(0);
 const base=JSON.stringify([connection,connected]),current=useRef(base),epoch=useRef(0),mounted=useRef(false),readLock=useRef(false);if(current.current!==base){current.current=base;++epoch.current;}
 const entry=uiState.entries.get(connection.id)??{};if(!uiState.entries.has(connection.id))uiState.entries.set(connection.id,entry);
 const notify=()=>{for(const listener of uiState.listeners)listener();};
 useEffect(()=>{mounted.current=true;const listener=()=>render(n=>n+1);uiState.listeners.add(listener);return()=>{mounted.current=false;++epoch.current;uiState.listeners.delete(listener);};},[uiState]);
 useEffect(()=>{setInspection(null);setAck(false);setLoading(false);readLock.current=false;},[base]);
 function record(receipt:ProbeReceipt){if(!sameConnection(receipt.connection,connection))throw new Error('Foreign connection');const old=entry.receipt;if(old){if(!connectionMeetsFloor(receipt.connection,old.connection)){if(connectionMeetsFloor(old.connection,receipt.connection)&&old.probe_attempt.id===receipt.probe_attempt.id&&attemptMeetsFloor(old.probe_attempt,receipt.probe_attempt))return;throw new Error('Regressed connection');}if(old.probe_attempt.id===receipt.probe_attempt.id&&!attemptMeetsFloor(receipt.probe_attempt,old.probe_attempt))throw new Error('Regressed probe');}
  if(entry.pending&&receipt.probe_attempt.request_key!==entry.pending.key)throw new Error('Foreign request');entry.receipt=receipt;
  if(entry.pending){entry.pending.attemptId=receipt.probe_attempt.id;if(['succeeded','failed','not_started'].includes(receipt.probe_attempt.state)&&!entry.pending.inFlight)entry.pending=undefined;}notify();
 }
 const pending=entry.pending;
 useEffect(()=>{if(!connected||!pending?.attemptId||entry.receipt?.probe_attempt.state==='outcome_unknown')return;let active=true;const captured=pending;const id=captured.attemptId!;void connectionDiagnosticsApi.get(captured.observed,id).then(result=>{if(!active)return;record(result);onRefresh();}).catch(()=>{if(active)setError(t.error);});const timer=setTimeout(()=>setTick(n=>n+1),1500);return()=>{active=false;clearTimeout(timer);};},[connected,pending?.attemptId,tick]);
 async function inspect(){if(!connected||readLock.current)return;const stamp=++epoch.current,snapshot=base;readLock.current=true;setLoading(true);setAck(false);setInspection(null);setError('');try{
   if(entry.pending){const result=await connectionDiagnosticsApi.find(entry.pending.observed,entry.pending.key);if(!mounted.current||stamp!==epoch.current||current.current!==snapshot)return;if(result){record(result);onRefresh();}return;}
   const result=await connectionDiagnosticsApi.inspect(connection);if(!mounted.current||stamp!==epoch.current||current.current!==snapshot)return;setInspection({value:result,base:snapshot});
  }catch{if(mounted.current&&stamp===epoch.current)setError(t.error);}finally{if(stamp===epoch.current){readLock.current=false;if(mounted.current)setLoading(false);}}
 }
 async function retry(){if(!connected||!inspection||inspection.base!==current.current||!inspection.value.retry_eligible||!ack||readLock.current||entry.pending)return;const captured:Pending={key:crypto.randomUUID(),observed:structuredClone(connection),inFlight:true};entry.pending=captured;notify();setAck(false);setError('');try{const receipt=await connectionDiagnosticsApi.retry(captured.observed,captured.key);record(receipt);}catch(e){if(e instanceof DaemonError&&e.code!=='OUTCOME_UNKNOWN'&&['none','not_started'].includes(e.sideEffectState))entry.pending=undefined;if(mounted.current)setError(t.error);}finally{captured.inFlight=false;if(entry.receipt?.probe_attempt.request_key===captured.key&&['succeeded','failed','not_started'].includes(entry.receipt.probe_attempt.state))entry.pending=undefined;notify();if(mounted.current){setInspection(null);onRefresh();}}}
 const fresh=inspection?.base===base&&connected,receipt=entry.receipt&&sameConnection(entry.receipt.connection,connection)?entry.receipt:undefined;
 const copy = language === 'zh'
   ? { evidence: '检查证据', receipt: '重检回执', busy: '已有活动或待核对的执行。', noStop: '上次探测缺少停止凭据。', notExecutable: '当前文件不可执行。' }
   : { evidence: 'Inspection evidence', receipt: 'Retry receipt', busy: 'An execution is active or awaiting reconciliation.', noStop: 'The previous probe has no stop receipt.', notExecutable: 'The current file is not executable.' };
 const blockedReason = inspection?.value.retry_blocked_reason;
 const blocked = blockedReason === 'WORKSPACE_BUSY' ? copy.busy : blockedReason === 'OUTCOME_UNKNOWN' ? copy.noStop : !inspection?.value.executable_is_executable ? copy.notExecutable : t.blocked;
 return <Disclosure><DisclosureLabel>{t.title}</DisclosureLabel>
   <section aria-label={`${t.title}: ${connection.name}`}>
     <Button type="button" disabled={!connected || loading} onClick={() => void inspect()}>{pending ? t.reconcile : t.inspect}</Button>
     {error && <p role="alert">{error}</p>}
     {pending && <p role="status">{receipt && ['prepared', 'running'].includes(receipt.probe_attempt.state) ? t.pending : t.unknown}</p>}
     {fresh && inspection && <>
       <p>{t[inspection.value.executable_status]}</p>
       {inspection.value.executable_status === 'changed' && <p>{t.replacement}</p>}
       {!inspection.value.retry_eligible && <p>{blocked}</p>}
       {inspection.value.retry_eligible && <>
         <p>{t.retryHelp}</p>
         <label><Input type="checkbox" checked={ack} onChange={event => setAck(event.target.checked)} />{t.confirm}</label>
         <Button type="button" disabled={!ack || !!pending || loading} onClick={() => void retry()}>{t.retry}</Button>
       </>}
       <Disclosure><DisclosureLabel>{copy.evidence}</DisclosureLabel><dl>
         <dt>{t.basis}</dt><dd>{inspection.value.retry_basis ? t[inspection.value.retry_basis] : t.none}</dd>
         <dt>{t.approved}</dt><dd><Code>{inspection.value.approved_executable_sha256}</Code></dd>
         <dt>{t.current}</dt><dd><Code>{inspection.value.current_executable_sha256 ?? t.none}</Code></dd>
         <dt>{t.observed}</dt><dd>{new Date(inspection.value.observed_at_unix_ms).toISOString()}</dd>
         <dt>{t.executable}</dt><dd>{String(inspection.value.executable_is_executable)}</dd>
         {blockedReason && <><dt>{t.blocked}</dt><dd><Code>{blockedReason}</Code></dd></>}
       </dl><p>{t.help}</p><p>{t.noAuth}</p></Disclosure>
     </>}
     {receipt && <Disclosure><DisclosureLabel>{copy.receipt} · {t.state}: {receipt.probe_attempt.state}</DisclosureLabel>
       <p>{t.attempt} · <Code>{receipt.probe_attempt.id}</Code></p>
       <p>{t.reaped}: {String(receipt.probe_attempt.process_reaped)} · {t.notStarted}: {String(receipt.probe_attempt.not_started)}</p>
       {receipt.probe_attempt.version_evidence && <p>{t.historical}: {receipt.probe_attempt.version_evidence.version_line ?? receipt.probe_attempt.version_evidence.state}</p>}
     </Disclosure>}
   </section>
 </Disclosure>;
}
