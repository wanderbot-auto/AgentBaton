import {ManagedCreationStatus} from './ManagedCreationStatus';
import {useEffect,useRef,useState} from 'react';
import {DaemonError} from './api';
import {recoveryCenterApi,recoveryBindingKey,knownRecoveryTerminal,subscribeRecoveryTerminals,publishRecoveryTerminal,type RecoveryBinding,type RecoveryStatus} from './recovery-center-api';
import {recoveryCenterMessages} from './recovery-center-i18n';
import {sessionApi,type NamedConnection} from './session-api';
import type {Language} from './i18n';
import {sessionMessages} from './session-i18n';
import {connectionMeetsFloor} from './connection-diagnostics-api';
import {managedMcpsApi,profileMatchesConnection,validMcpTools,type ManagedMcpCatalog,type ManagedMcpDiagnosticStatus,type ManagedMcpProfile,type ManagedMcpRequest,type ManagedMcpSelection,type ManagedMcpPreview,type ManagedMcpReceipt} from './managed-mcps-api';
import {managedMcpMessages, managedMcpDiagnosticMessages} from './managed-mcps-i18n';
type Intent={selection:ManagedMcpSelection;preview:ManagedMcpPreview;base:NamedConnection;key:string;inFlight:boolean};
export function createManagedMcpUiState(){return {pending:null as Intent|null,receipt:null as ManagedMcpReceipt|null,recovered:null as RecoveryStatus|null,listeners:new Set<()=>void>(),floors:new Map<string,NamedConnection>()};}
function intentRecoveryBinding(intent:Intent):RecoveryBinding {return {kind:'managed_mcp',request_key:intent.key,preview_digest:intent.selection.expected_preview_digest,base_connection_id:intent.selection.request.base_connection_id,base_connection_revision:intent.selection.request.expected_base_revision,operation:intent.selection.request.operation};}
function applyRecovery(uiState:ReturnType<typeof createManagedMcpUiState>,status:RecoveryStatus){const captured=uiState.pending;if(!captured||status.state==='unresolved'||recoveryBindingKey(intentRecoveryBinding(captured))!==recoveryBindingKey(status.binding))return;uiState.recovered=status;uiState.pending=null;for(const listener of uiState.listeners)listener();}
const diagnosticTones: Partial<Record<ManagedMcpDiagnosticStatus['state'] | 'connectionFailed' | 'unavailable', string>> = {
  available: 'state-ready',
  checking: 'state-running',
  failed: 'state-failed',
  connectionFailed: 'state-failed',
  needs_authorization: 'state-awaiting_approval',
};
const saved=createManagedMcpUiState();
subscribeRecoveryTerminals(status=>applyRecovery(saved,status));
type Props={language:Language;connected:boolean;workspace?:boolean;uiState?:ReturnType<typeof createManagedMcpUiState>};
export function ManagedMcps({language,connected,workspace=false,uiState=saved}:Props){
 const t=managedMcpMessages[language],[connections,setConnections]=useState<NamedConnection[]>([]),[profiles,setProfiles]=useState<ManagedMcpProfile[]>([]),[unavailable,setUnavailable]=useState<ManagedMcpCatalog['unavailable']>([]),[baseId,setBaseId]=useState(''),[name,setName]=useState(''),[operation,setOperation]=useState<'replace'|'remove'>('replace'),[serverName,setServerName]=useState(''),[executable,setExecutable]=useState(''),[toolsText,setToolsText]=useState(''),[preview,setPreview]=useState<{value:ManagedMcpPreview;request:ManagedMcpRequest;base:string;epoch:number;connection:NamedConnection}|null>(null),[ack,setAck]=useState(false),[loading,setLoading]=useState(false),[ready,setReady]=useState(false),[error,setError]=useState(''),[tick,setTick]=useState(0),[,render]=useState(0);
 const [diagnostics, setDiagnostics] = useState<ManagedMcpDiagnosticStatus[] | null>(null);
 const [catalogUnavailable, setCatalogUnavailable] = useState(false);
 const diagnosis = managedMcpDiagnosticMessages[language];

 const baseConnection=connections.find(c=>c.id===baseId),baseProfile=profiles.find(p=>p.connection_id===baseId),fingerprint=JSON.stringify([baseConnection,baseProfile,name,operation,serverName,executable,toolsText,connected]),current=useRef(fingerprint),epoch=useRef(0),listSequence=useRef(0),mounted=useRef(false),readLock=useRef(false),connectedRef=useRef(connected);if(current.current!==fingerprint){current.current=fingerprint;++epoch.current;}connectedRef.current=connected;
 const notify=()=>{for(const listener of uiState.listeners)listener();};
 useEffect(()=>{mounted.current=true;let observed=uiState.recovered;const listener=()=>{render(n=>n+1);if(observed!==uiState.recovered){observed=uiState.recovered;setPreview(null);setAck(false);setError('');setTick(n=>n+1);}};uiState.listeners.add(listener);const unsubscribe=uiState===saved?()=>{}:subscribeRecoveryTerminals(status=>applyRecovery(uiState,status));if(uiState.pending){const terminal=knownRecoveryTerminal(intentRecoveryBinding(uiState.pending));if(terminal)applyRecovery(uiState,terminal);}return()=>{mounted.current=false;++epoch.current;++listSequence.current;uiState.listeners.delete(listener);unsubscribe();};},[uiState]);
 useEffect(()=>{setPreview(null);setAck(false);readLock.current=false;setLoading(false);},[fingerprint]);
 useEffect(() => {
   const sequence = ++listSequence.current;
   let active = true;
   setReady(false);
   if (!connected) return;
   const currentRead = () => active && sequence === listSequence.current;
   async function loadProfiles() {
     for (let attempt = 0; attempt < 2; attempt++) {
       const [all, catalog] = await Promise.all([sessionApi.connectionsList(), managedMcpsApi.list()]);
       if (!currentRead()) return;
       const listed = catalog.profiles;
       if (!Array.isArray(all) || !Array.isArray(listed)
         || new Set(all.map(c => c.id)).size !== all.length
         || new Set(listed.map(p => p.connection_id)).size !== listed.length) throw new Error();
       const byId = new Map(all.map(connection => [connection.id, connection]));
       const belowFloor = all.some(connection => {
         const floor = uiState.floors.get(connection.id);
         return floor && !connectionMeetsFloor(connection, floor);
       });
       if (belowFloor || listed.some(profile => {
         const connection = byId.get(profile.connection_id);
         return !connection || !profileMatchesConnection(profile, connection);
       })) {
         // A version probe can commit between these two read-only RPCs.
         continue;
       }
       for (const connection of all) uiState.floors.set(connection.id, connection);
       setConnections(all);
       setProfiles(listed);
       setUnavailable(catalog.unavailable);
       setDiagnostics(catalog.diagnostics ?? []);
       setCatalogUnavailable(false);
       setReady(true);
       return;
     }
     throw new Error();
   }
   let reading = false;
   function refresh() {
     if (reading) return;
     reading = true;
     void loadProfiles().catch(() => {
       if (!currentRead()) return;
       setDiagnostics(null);
       setCatalogUnavailable(true);
       setReady(false);
     }).finally(() => { reading = false; });
   }
   refresh();
   const poll = window.setInterval(refresh, 3000);
   return () => {
     active = false;
     window.clearInterval(poll);
   };
 }, [connected, tick, uiState]);
 function edit(){++epoch.current;setPreview(null);setAck(false);setError('');readLock.current=false;setLoading(false);}
 const tools=toolsText.split('\n').map(v=>v.trim()).filter(Boolean);
 const serverValid=/^[a-z0-9_-]{1,64}$/.test(serverName)&&executable.startsWith('/')&&new TextEncoder().encode(executable).length<=4096&&!/[\x00-\x1f\x7f]/.test(executable)&&validMcpTools(tools);
 const eligible=connected&&ready&&!!baseConnection&&!!baseProfile&&baseConnection.probe_state==='ready'&&(operation==='replace'?serverValid:!!baseProfile.managed_mcp)&&!!name.trim()&&new TextEncoder().encode(name.trim()).length<=128&&!/[\x00-\x1f\x7f]/.test(name);
 async function prepare(){if(!eligible||readLock.current||uiState.pending||hasPendingCreation||!baseConnection||!baseProfile)return;const stamp=++epoch.current,snapshot=fingerprint;const selection:ManagedMcpRequest={base_connection_id:baseConnection.id,expected_base_revision:baseConnection.revision,new_name:name.trim(),operation,server:operation==='replace'?{name:serverName,executable,enabled_tools:tools}:null};readLock.current=true;setLoading(true);setPreview(null);setAck(false);setError('');try{const value=await managedMcpsApi.preview(selection,baseProfile);if(mounted.current&&connectedRef.current&&stamp===epoch.current&&current.current===snapshot)setPreview({value,request:selection,connection:baseConnection,base:snapshot,epoch:stamp});}catch{if(mounted.current&&stamp===epoch.current)setError(t.error);}finally{if(stamp===epoch.current){readLock.current=false;if(mounted.current)setLoading(false);}}}
 function record(receipt: ManagedMcpReceipt, captured: Intent) {
   if (uiState.pending !== captured) return;
   const connection = receipt.connection;
   const floor = uiState.floors.get(connection.id);
   if (!floor || connectionMeetsFloor(connection, floor)) {
     uiState.floors.set(connection.id, connection);
   } else if (!connectionMeetsFloor(floor, connection)) {
     throw new Error('Conflicting connection');
   }
   uiState.receipt = receipt;
   uiState.pending = null;
   notify();
 }
 async function create(){if(!connectedRef.current||!ready||!preview||!ack||preview.base!==current.current||preview.epoch!==epoch.current||readLock.current||uiState.pending||hasPendingCreation)return;const captured:Intent={selection:{request:structuredClone(preview.request),expected_preview_digest:preview.value.preview_digest,diagnostic_policy:preview.request.operation==='replace'?'automatic':'disable_base'},preview:structuredClone(preview.value),base:structuredClone(preview.connection),key:crypto.randomUUID(),inFlight:true};uiState.pending=captured;notify();setAck(false);setError('');try{const receipt=await managedMcpsApi.create(captured.selection,captured.preview,captured.base,captured.key);record(receipt,captured);}catch(e){if(e instanceof DaemonError&&e.code!=='OUTCOME_UNKNOWN'&&['none','not_started'].includes(e.sideEffectState))if(uiState.pending===captured)uiState.pending=null;if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();if(mounted.current){setPreview(null);setTick(n=>n+1);}}}
 async function reconcile(){const captured=uiState.pending;if(!connected||!captured||captured.inFlight||readLock.current)return;captured.inFlight=true;notify();readLock.current=true;setLoading(true);setError('');try{const receipt=await managedMcpsApi.find(captured.selection,captured.preview,captured.base,captured.key);if(receipt){record(receipt,captured);if(mounted.current)setTick(n=>n+1);}else{const status=await recoveryCenterApi.status(intentRecoveryBinding(captured));if(uiState.pending!==captured)return;if(status.state==='unresolved'){if(mounted.current)setError(t.notFound);}else{publishRecoveryTerminal(status);applyRecovery(uiState,status);if(mounted.current)setTick(n=>n+1);}}}catch{if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();readLock.current=false;if(mounted.current)setLoading(false);}}
 const [hasPendingCreation, setHasPendingCreation] = useState(false);
 const editor=useRef<HTMLDetailsElement>(null);
  const addAction = useRef<HTMLButtonElement>(null);
 const copy = language === 'zh'
   ? { add: '添加 MCP', manage: '配置', configured: '已配置', details: '配置与生效证据', formHelp: '配置限制', empty: '暂无托管 MCP。', toolCount: (count: number) => `${count} 个已启用工具` }
   : { add: 'Add MCP', manage: 'Configure', configured: 'Configured', details: 'Configuration and runtime evidence', formHelp: 'Configuration limits', empty: 'No managed MCP configured.', toolCount: (count: number) => `${count} enabled ${count === 1 ? 'tool' : 'tools'}` };
 const reviewed=preview?.base===fingerprint&&preview.epoch===epoch.current&&ready&&connected;const receipt=uiState.receipt;
 const installed = profiles.filter(profile => profile.managed_mcp);
 const status = sessionMessages[language];
 return <section aria-label={t.title} className={workspace ? "workspace-capability" : undefined}>
  <div className="section-heading"><h2>{t.title}</h2><button type="button" disabled={!connected} onClick={() => { edit(); setReady(false); setTick(n => n + 1); }}>{t.refresh}</button>{workspace && <button ref={addAction} type="button" className="primary" disabled={!connected} onClick={() => {
    if (!editor.current) return;
    editor.current.open = true;
    editor.current.querySelector('summary')?.focus();
  }}>{copy.add}</button>}</div>
  {workspace && connected && <ManagedCreationStatus language={language} kind="managed_mcp" onPendingChange={setHasPendingCreation} onSettled={() => setTick(n => n + 1)} />}
  {(error || (connected && catalogUnavailable)) && <p role="alert">{error || t.error}</p>}
  {uiState.pending && !hasPendingCreation && <div role="status"><p>{t.unknown}</p><button type="button" disabled={!connected || uiState.pending.inFlight || loading} onClick={() => void reconcile()}>{t.reconcile}</button></div>}
  {uiState.recovered && <p role="status">{uiState.recovered.state === 'confirmed' ? recoveryCenterMessages[language].confirmed : recoveryCenterMessages[language].abandoned}{uiState.recovered.connection && <> · {uiState.recovered.connection.name}</>}</p>}
  {receipt && <div role="status"><strong>{t.created}</strong> · {receipt.connection.name}<p>{t.next}</p></div>}
  {ready && !profiles.length ? <p>{t.empty}</p> : ready && !installed.length ? <p>{copy.empty}</p> : null}
  <ul className="connection-list">{installed.map(profile => {
    const connection = connections.find(record => record.id === profile.connection_id);
    const item = profile.managed_mcp!;
    const observed = diagnostics?.find(record => record.connection_id === profile.connection_id
      && record.config_revision === profile.config_revision);
    const state = !connected || diagnostics === null
      ? 'unavailable'
      : observed?.state === 'pending' && connection?.probe_state === 'failed'
        ? 'connectionFailed'
        : observed?.state ?? 'needs_authorization';
    return <li key={profile.connection_id}>
      <div className="section-heading"><strong>{item.name}</strong><span className={`task-state state-${connection?.probe_state ?? "unknown"}`}>{workspace && <span className="status-dot" />}{connection?.probe_state === 'pending' ? status.connecting : connection ? status[connection.probe_state] : status.unknown}</span></div>
      <p><span>{copy.toolCount(item.enabled_tools.length)} · {copy.configured}</span></p>
      <p role="status"><strong>{diagnosis.label}</strong> · <span className={diagnosticTones[state]}>{diagnosis[state]}</span>
        {connected && observed?.last_checked_at_ms && <> · <time dateTime={new Date(observed.last_checked_at_ms).toISOString()}
        >{new Date(observed.last_checked_at_ms).toLocaleString(language)}</time></>}
      </p>
      <button type="button" disabled={!ready || !connected || connection?.probe_state !== 'ready'} onClick={() => {
        edit(); setBaseId(profile.connection_id); setOperation('replace');
        if (editor.current) { editor.current.open = true; editor.current.querySelector('summary')?.focus(); }
      }}>{copy.manage}</button>
      <details><summary>{copy.details}</summary>
        <p>{profile.config_revision} · {profile.sandbox_mode} / {profile.approval_policy}</p>
        <p><code>{item.executable}</code></p><p>{t.hash} · <code>{item.executable_sha256}</code></p><p>{t.approval} · {item.approval_mode}</p><ul>{item.enabled_tools.map(tool => <li key={tool}><code>{tool}</code></li>)}</ul><p>{t.skill} · {String(profile.has_managed_skill)}</p>
        {connected && observed?.state === 'available' && <p>{diagnosis.tools} · {observed.configured_tools_seen.join(', ') || diagnosis.noTools}</p>}
        {connected && observed?.outcome && observed.state !== 'available' && <p>{diagnosis.outcomes[observed.outcome] ?? diagnosis.failed}</p>}
        <p>{t.loaded}</p><p>{t.unproven}</p>
      </details>
    </li>;
  })}</ul>
  {unavailable.map(item => <details key={item.connection_id}><summary>{item.name}: {t.unavailable}</summary><code>{item.code}</code></details>)}
  <details ref={editor} className="secondary-section workspace-capability-form"><summary onClick={workspace ? () => addAction.current?.focus() : undefined}>
      {workspace ? language === 'zh' ? '收起表单' : 'Collapse form' : copy.add}
    </summary>
    <div className="workspace-capability-fields">
      <label>{t.base}<select value={baseId} disabled={!connected||!ready} onChange={e=>{edit();setBaseId(e.target.value);}}><option value="">{t.choose}</option>{profiles.map(p=>{const c=connections.find(c=>c.id===p.connection_id)!;return <option key={p.connection_id} value={p.connection_id} disabled={c.probe_state!=='ready'}>{c.name} · {c.probe_state}</option>;})}</select></label>
      <label>{t.name}<input value={name} maxLength={128} onChange={e=>{edit();setName(e.target.value);}}/></label>
      <label>{t.action}<select value={operation} onChange={e=>{edit();setOperation(e.target.value as 'replace'|'remove');}}><option value="replace">{t.replace}</option><option value="remove" disabled={!baseProfile?.managed_mcp}>{t.remove}</option></select></label>
      {operation==='replace'&&<>
      <label>{t.serverName}<input value={serverName} maxLength={64} onChange={e=>{edit();setServerName(e.target.value);}}/></label>
      <label className="workspace-wide-field">{t.executable}<input value={executable} maxLength={4096} onChange={e=>{edit();setExecutable(e.target.value);}}/></label>
      <label className="workspace-wide-field">{t.tools}<textarea value={toolsText} maxLength={1040} rows={5} onChange={e=>{edit();setToolsText(e.target.value);}}/></label></>}
    </div>
    {operation==='remove'&&!baseProfile?.managed_mcp&&<p>{t.removeUnavailable}</p>}<details><summary>{copy.formHelp}</summary><p>{t.help}</p><p>{t.limits}</p>{!reviewed && <p>{t.secretHelp}</p>}</details><button type="button" disabled={!eligible||loading||!!uiState.pending||hasPendingCreation} onClick={()=>void prepare()}>{t.preview}</button>
 {reviewed&&preview&&<><h3>{t.before}</h3><p>{preview.value.base.managed_mcp?.name??t.none}</p>{preview.value.base.managed_mcp&&<p>{preview.value.base.managed_mcp.executable} · {preview.value.base.managed_mcp.executable_sha256} · {preview.value.base.managed_mcp.enabled_tools.join(', ')}</p>}<h3>{t.after}</h3><p>{preview.value.server?.name??t.none}</p>{preview.value.server&&<><p>{t.executable}: {preview.value.server.executable}</p><p>{t.hash}: {preview.value.server.executable_sha256}</p><p>{t.tools}: {preview.value.server.enabled_tools.join(', ')}</p><p>{t.approval}: {preview.value.server.approval_mode}</p></>}<p>{t.policy}: {preview.value.base.sandbox_mode} / {preview.value.base.approval_policy}</p><p>{t.skill}: {String(preview.value.base.has_managed_skill)}</p><p>{t.unchanged}</p><p>{t.native}</p><p>{preview.request.operation === 'replace' ? diagnosis.consent : diagnosis.retire}</p><p>{t.interactive}</p><p>{t.descendants}</p><p>{t.unproven}</p><label><input type="checkbox" checked={ack} onChange={e=>setAck(e.target.checked)}/>{t.review}</label><button type="button" disabled={!ack||!!uiState.pending||hasPendingCreation||loading} onClick={()=>void create()}>{t.create}</button></>}
  </details>
 </section>;
}
