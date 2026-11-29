import { Button, Code, Disclosure, DisclosureLabel, Input, Select, SelectOption, Textarea, Title } from './ui';
import {useEffect,useRef,useState} from 'react';
import {DaemonError} from './api';
import {recoveryCenterApi,recoveryBindingKey,knownRecoveryTerminal,subscribeRecoveryTerminals,publishRecoveryTerminal,type RecoveryBinding,type RecoveryStatus} from './recovery-center-api';
import {recoveryCenterMessages} from './recovery-center-i18n';
import {sessionApi,type NamedConnection} from './session-api';
import type {Language} from './i18n';
import {sessionMessages} from './session-i18n';
import { managementMessages } from './management-i18n';
import {connectionMeetsFloor} from './connection-diagnostics-api';
import {managedMcpsApi,profileMatchesConnection,validMcpTools,type ManagedMcpCatalog,type ManagedMcpProfile,type ManagedMcpRequest,type ManagedMcpSelection,type ManagedMcpPreview,type ManagedMcpReceipt} from './managed-mcps-api';
import {managedMcpMessages} from './managed-mcps-i18n';
type Intent={selection:ManagedMcpSelection;preview:ManagedMcpPreview;base:NamedConnection;key:string;inFlight:boolean};
export function createManagedMcpUiState(){return {pending:null as Intent|null,receipt:null as ManagedMcpReceipt|null,recovered:null as RecoveryStatus|null,listeners:new Set<()=>void>(),floors:new Map<string,NamedConnection>()};}
function intentRecoveryBinding(intent:Intent):RecoveryBinding {return {kind:'managed_mcp',request_key:intent.key,preview_digest:intent.selection.expected_preview_digest,base_connection_id:intent.selection.request.base_connection_id,base_connection_revision:intent.selection.request.expected_base_revision,operation:intent.selection.request.operation};}
function applyRecovery(uiState:ReturnType<typeof createManagedMcpUiState>,status:RecoveryStatus){const captured=uiState.pending;if(!captured||status.state==='unresolved'||recoveryBindingKey(intentRecoveryBinding(captured))!==recoveryBindingKey(status.binding))return;uiState.recovered=status;uiState.pending=null;for(const listener of uiState.listeners)listener();}
const saved=createManagedMcpUiState();
subscribeRecoveryTerminals(status=>applyRecovery(saved,status));
type Props={language:Language;connected:boolean;editorOnly?:boolean;initialBaseId?:string;editorRevision?:string;onRegister?:(opener: HTMLButtonElement)=>void;onChanged?:()=>void;uiState?:ReturnType<typeof createManagedMcpUiState>};
export function ManagedMcps({language,connected,editorOnly=false,initialBaseId='',editorRevision='',onRegister,onChanged,uiState=saved}:Props){
 const t=managedMcpMessages[language],[connections,setConnections]=useState<NamedConnection[]>([]),[profiles,setProfiles]=useState<ManagedMcpProfile[]>([]),[unavailable,setUnavailable]=useState<ManagedMcpCatalog['unavailable']>([]),[baseId,setBaseId]=useState(initialBaseId),[name,setName]=useState(''),[operation,setOperation]=useState<'replace'|'remove'>('replace'),[serverName,setServerName]=useState(''),[executable,setExecutable]=useState(''),[toolsText,setToolsText]=useState(''),[preview,setPreview]=useState<{value:ManagedMcpPreview;request:ManagedMcpRequest;base:string;epoch:number;connection:NamedConnection}|null>(null),[ack,setAck]=useState(false),[loading,setLoading]=useState(false),[ready,setReady]=useState(false),[error,setError]=useState(''),[tick,setTick]=useState(0),[,render]=useState(0);
 const baseConnection=connections.find(c=>c.id===baseId),baseProfile=profiles.find(p=>p.connection_id===baseId),fingerprint=JSON.stringify([baseConnection,baseProfile,name,operation,serverName,executable,toolsText,connected]),current=useRef(fingerprint),epoch=useRef(0),listSequence=useRef(0),mounted=useRef(false),readLock=useRef(false),connectedRef=useRef(connected);if(current.current!==fingerprint){current.current=fingerprint;++epoch.current;}connectedRef.current=connected;
 const notify=()=>{for(const listener of uiState.listeners)listener();};
 useEffect(()=>{mounted.current=true;let observed=uiState.recovered;const listener=()=>{render(n=>n+1);if(observed!==uiState.recovered){observed=uiState.recovered;setPreview(null);setAck(false);setError('');setTick(n=>n+1);}};uiState.listeners.add(listener);const unsubscribe=uiState===saved?()=>{}:subscribeRecoveryTerminals(status=>applyRecovery(uiState,status));if(uiState.pending){const terminal=knownRecoveryTerminal(intentRecoveryBinding(uiState.pending));if(terminal)applyRecovery(uiState,terminal);}return()=>{mounted.current=false;++epoch.current;++listSequence.current;uiState.listeners.delete(listener);unsubscribe();};},[uiState]);
 useEffect(()=>{setPreview(null);setAck(false);readLock.current=false;setLoading(false);},[fingerprint]);
 useEffect(()=>{const sequence=++listSequence.current;let active=true;setReady(false);if(!connected)return()=>{active=false;};void Promise.all([sessionApi.connectionsList(),managedMcpsApi.list()]).then(([all,catalog])=>{const listed=catalog.profiles;if(!active||sequence!==listSequence.current)return;if(!Array.isArray(all)||!Array.isArray(listed)||new Set(all.map(c=>c.id)).size!==all.length||new Set(listed.map(p=>p.connection_id)).size!==listed.length)throw new Error();for(const c of all){const floor=uiState.floors.get(c.id);if(floor&&!connectionMeetsFloor(c,floor))throw new Error();}for(const p of listed){const c=all.find(c=>c.id===p.connection_id);if(!c||!profileMatchesConnection(p,c))throw new Error();}for(const c of all)uiState.floors.set(c.id,c);setConnections(all);setProfiles(listed);setUnavailable(catalog.unavailable);setReady(true);}).catch(()=>{if(active&&sequence===listSequence.current)setError(t.error);});return()=>{active=false;};},[connected,tick,editorRevision,uiState,t.error]);
 function edit(){++epoch.current;setPreview(null);setAck(false);setError('');readLock.current=false;setLoading(false);}
 const tools=toolsText.split('\n').map(v=>v.trim()).filter(Boolean);
 const serverValid=/^[a-z0-9_-]{1,64}$/.test(serverName)&&executable.startsWith('/')&&new TextEncoder().encode(executable).length<=4096&&!/[\x00-\x1f\x7f]/.test(executable)&&validMcpTools(tools);
 const eligible=connected&&ready&&!!baseConnection&&!!baseProfile&&baseConnection.probe_state==='ready'&&(operation==='replace'?serverValid:!!baseProfile.managed_mcp)&&!!name.trim()&&new TextEncoder().encode(name.trim()).length<=128&&!/[\x00-\x1f\x7f]/.test(name);
 async function prepare(){if(!eligible||readLock.current||uiState.pending||!baseConnection||!baseProfile)return;const stamp=++epoch.current,snapshot=fingerprint;const selection:ManagedMcpRequest={base_connection_id:baseConnection.id,expected_base_revision:baseConnection.revision,new_name:name.trim(),operation,server:operation==='replace'?{name:serverName,executable,enabled_tools:tools}:null};readLock.current=true;setLoading(true);setPreview(null);setAck(false);setError('');try{const value=await managedMcpsApi.preview(selection,baseProfile);if(mounted.current&&connectedRef.current&&stamp===epoch.current&&current.current===snapshot)setPreview({value,request:selection,connection:baseConnection,base:snapshot,epoch:stamp});}catch{if(mounted.current&&stamp===epoch.current)setError(t.error);}finally{if(stamp===epoch.current){readLock.current=false;if(mounted.current)setLoading(false);}}}
 function record(receipt:ManagedMcpReceipt,captured:Intent){if(uiState.pending!==captured)return;const floor=uiState.floors.get(receipt.connection.id);if(floor&&!connectionMeetsFloor(receipt.connection,floor))throw new Error('Regressed connection');uiState.floors.set(receipt.connection.id,receipt.connection);uiState.receipt=receipt;uiState.pending=null;notify();onChanged?.();}
 async function create(){if(!connectedRef.current||!ready||!preview||!ack||preview.base!==current.current||preview.epoch!==epoch.current||readLock.current||uiState.pending)return;const captured:Intent={selection:{request:structuredClone(preview.request),expected_preview_digest:preview.value.preview_digest},preview:structuredClone(preview.value),base:structuredClone(preview.connection),key:crypto.randomUUID(),inFlight:true};uiState.pending=captured;notify();setAck(false);setError('');try{const receipt=await managedMcpsApi.create(captured.selection,captured.preview,captured.base,captured.key);record(receipt,captured);}catch(e){if(e instanceof DaemonError&&e.code!=='OUTCOME_UNKNOWN'&&['none','not_started'].includes(e.sideEffectState))if(uiState.pending===captured)uiState.pending=null;if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();if(mounted.current){setPreview(null);setTick(n=>n+1);}}}
 async function reconcile(){const captured=uiState.pending;if(!connected||!captured||captured.inFlight||readLock.current)return;captured.inFlight=true;notify();readLock.current=true;setLoading(true);setError('');try{const receipt=await managedMcpsApi.find(captured.selection,captured.preview,captured.base,captured.key);if(receipt){record(receipt,captured);if(mounted.current)setTick(n=>n+1);}else{const status=await recoveryCenterApi.status(intentRecoveryBinding(captured));if(uiState.pending!==captured)return;if(status.state==='unresolved'){if(mounted.current)setError(t.notFound);}else{publishRecoveryTerminal(status);applyRecovery(uiState,status);if(mounted.current)setTick(n=>n+1);}}}catch{if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();readLock.current=false;if(mounted.current)setLoading(false);}}
 const editor=useRef<HTMLDetailsElement>(null);
 const copy = language === 'zh'
   ? { add: '添加 MCP', manage: '配置', configured: '已配置', details: '配置与生效证据', formHelp: '配置限制', empty: '暂无托管 MCP。', toolCount: (count: number) => `${count} 个已启用工具` }
   : { add: 'Add MCP', manage: 'Configure', configured: 'Configured', details: 'Configuration and runtime evidence', formHelp: 'Configuration limits', empty: 'No managed MCP configured.', toolCount: (count: number) => `${count} enabled tools` };
 const hasBase = ready && connected && profiles.some(profile => connections.some(connection => connection.id === profile.connection_id && connection.probe_state === 'ready'));
 const reviewed=preview?.base===fingerprint&&preview.epoch===epoch.current&&ready&&connected;const receipt=uiState.receipt;
 const installed = profiles.filter(profile => profile.managed_mcp);
 const status = sessionMessages[language];
 const fields = <>
    <label>{t.base}<Select value={baseId} disabled={!connected||!ready} onChange={selectedValue =>{edit();setBaseId(selectedValue);}}><SelectOption value="">{t.choose}</SelectOption>{profiles.map(p=>{const c=connections.find(c=>c.id===p.connection_id)!;return <SelectOption key={p.connection_id} value={p.connection_id} disabled={c.probe_state!=='ready'}>{c.name} · {c.probe_state}</SelectOption>;})}</Select></label><label>{t.name}<Input value={name} maxLength={128} onChange={e=>{edit();setName(e.target.value);}}/></label><label>{t.action}<Select value={operation} onChange={selectedValue =>{edit();setOperation(selectedValue as 'replace'|'remove');}}><SelectOption value="replace">{t.replace}</SelectOption><SelectOption value="remove" disabled={!baseProfile?.managed_mcp}>{t.remove}</SelectOption></Select></label>{operation==='replace'&&<><label>{t.serverName}<Input value={serverName} maxLength={64} onChange={e=>{edit();setServerName(e.target.value);}}/></label><label>{t.executable}<Input value={executable} maxLength={4096} onChange={e=>{edit();setExecutable(e.target.value);}}/></label><label>{t.tools}<Textarea value={toolsText} maxLength={1040} rows={5} onChange={e=>{edit();setToolsText(e.target.value);}}/></label></>}{operation==='remove'&&!baseProfile?.managed_mcp&&<p>{t.removeUnavailable}</p>}<Disclosure><DisclosureLabel>{copy.formHelp}</DisclosureLabel><p>{t.help}</p><p>{t.limits}</p>{!reviewed && <p>{t.secretHelp}</p>}</Disclosure><Button type="button" disabled={!eligible||loading||!!uiState.pending} onClick={()=>void prepare()}>{t.preview}</Button>
 {reviewed&&preview&&<><Title order={3}>{t.before}</Title><p>{preview.value.base.managed_mcp?.name??t.none}</p>{preview.value.base.managed_mcp&&<p>{preview.value.base.managed_mcp.executable} · {preview.value.base.managed_mcp.executable_sha256} · {preview.value.base.managed_mcp.enabled_tools.join(', ')}</p>}<Title order={3}>{t.after}</Title><p>{preview.value.server?.name??t.none}</p>{preview.value.server&&<><p>{t.executable}: {preview.value.server.executable}</p><p>{t.hash}: {preview.value.server.executable_sha256}</p><p>{t.tools}: {preview.value.server.enabled_tools.join(', ')}</p><p>{t.approval}: {preview.value.server.approval_mode}</p></>}<p>{t.policy}: {preview.value.base.sandbox_mode} / {preview.value.base.approval_policy}</p><p>{t.skill}: {String(preview.value.base.has_managed_skill)}</p><p>{t.unchanged}</p><p>{t.native}</p><p>{t.interactive}</p><p>{t.descendants}</p><p>{t.unproven}</p><label><Input type="checkbox" checked={ack} onChange={e=>setAck(e.target.checked)}/>{t.review}</label><Button type="button" disabled={!ack||!!uiState.pending||loading} onClick={()=>void create()}>{t.create}</Button></>}
 </>;
 return <section aria-label={t.title} className={editorOnly ? "management-editor-form" : undefined}>
  <div className="section-heading">{!editorOnly && <Title order={2}>{t.title}</Title>}<Button type="button" disabled={!connected} onClick={() => { edit(); setReady(false); setTick(n => n + 1); }}>{t.refresh}</Button></div>
  {error && <p role="alert">{error}</p>}
  {uiState.pending && <div role="status"><p>{t.unknown}</p><Button type="button" disabled={!connected || uiState.pending.inFlight || loading} onClick={() => void reconcile()}>{t.reconcile}</Button></div>}
  {uiState.recovered && <p role="status">{uiState.recovered.state === 'confirmed' ? recoveryCenterMessages[language].confirmed : recoveryCenterMessages[language].abandoned}{uiState.recovered.connection && <> · {uiState.recovered.connection.name}</>}</p>}
  {receipt && <div role="status"><strong>{t.created}</strong> · {receipt.connection.name}<p>{t.next}</p></div>}
  {!editorOnly && <>
  {ready && !profiles.length ? <p>{t.empty}</p> : ready && !installed.length ? <p>{copy.empty}</p> : null}
  <ul className="connection-list">{installed.map(profile => {
    const connection = connections.find(record => record.id === profile.connection_id);
    const item = profile.managed_mcp!;
    return <li key={profile.connection_id}>
      <div className="section-heading"><strong>{item.name}</strong><span className="task-state">{connection?.probe_state === 'pending' ? status.connecting : connection ? status[connection.probe_state] : status.unknown}</span></div>
      <p><span>{copy.toolCount(item.enabled_tools.length)} · {copy.configured}</span></p>
      <Button type="button" disabled={!ready || !connected || connection?.probe_state !== 'ready'} onClick={() => {
        edit(); setBaseId(profile.connection_id); setOperation('replace');
        if (editor.current) { editor.current.open = true; editor.current.querySelector('summary')?.focus(); }
      }}>{copy.manage}</Button>
      <Disclosure><DisclosureLabel>{copy.details}</DisclosureLabel>
        <p>{profile.config_revision} · {profile.sandbox_mode} / {profile.approval_policy}</p>
        <p><Code>{item.executable}</Code></p><p>{t.hash} · <Code>{item.executable_sha256}</Code></p><p>{t.approval} · {item.approval_mode}</p><ul>{item.enabled_tools.map(tool => <li key={tool}><Code>{tool}</Code></li>)}</ul><p>{t.skill} · {String(profile.has_managed_skill)}</p>
        <p>{t.loaded}</p><p>{t.unproven}</p>
      </Disclosure>
    </li>;
  })}</ul>
  {unavailable.map(item => <Disclosure key={item.connection_id}><DisclosureLabel>{item.name}: {t.unavailable}</DisclosureLabel><Code>{item.code}</Code></Disclosure>)}
  </>}
  {editorOnly ? <>
    {ready && !hasBase && <div className="management-prerequisite">
      <p className="hint">{managementMessages[language].waiting}</p>
      {onRegister && <Button type="button" onClick={event => onRegister(event.currentTarget)}>{managementMessages[language].registerBase}</Button>}
    </div>}
    <div className="management-fields" hidden={!hasBase}>{fields}</div>
  </> : <Disclosure ref={editor} className="secondary-section">
    <DisclosureLabel>{copy.add}</DisclosureLabel>
    {fields}
  </Disclosure>}
 </section>;
}
