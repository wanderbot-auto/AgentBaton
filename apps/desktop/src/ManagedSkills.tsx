import {ManagedCreationStatus} from './ManagedCreationStatus';
import {useEffect,useRef,useState} from 'react';
import {DaemonError} from './api';
import {recoveryCenterApi,recoveryBindingKey,knownRecoveryTerminal,subscribeRecoveryTerminals,publishRecoveryTerminal,type RecoveryBinding,type RecoveryStatus} from './recovery-center-api';
import {recoveryCenterMessages} from './recovery-center-i18n';
import {sessionApi,type NamedConnection} from './session-api';
import type {Language} from './i18n';
import {sessionMessages} from './session-i18n';
import {connectionMeetsFloor} from './connection-diagnostics-api';
import {managedSkillsApi,profileMatchesConnection,type ManagedSkillCatalog,type ManagedSkillMaterialization,type ManagedSkillProfile,type ManagedSkillRequest,type ManagedSkillSelection,type ManagedSkillPreview,type ManagedSkillReceipt} from './managed-skills-api';
import {managedSkillEvidenceMessages, managedSkillMessages} from './managed-skills-i18n';
type Intent={selection:ManagedSkillSelection;preview:ManagedSkillPreview;base:NamedConnection;key:string;inFlight:boolean};
export function createManagedSkillUiState(){return {pending:null as Intent|null,receipt:null as ManagedSkillReceipt|null,recovered:null as RecoveryStatus|null,listeners:new Set<()=>void>(),floors:new Map<string,NamedConnection>()};}
function intentRecoveryBinding(intent:Intent):RecoveryBinding {return {kind:'managed_skill',request_key:intent.key,preview_digest:intent.selection.expected_preview_digest,base_connection_id:intent.selection.request.base_connection_id,base_connection_revision:intent.selection.request.expected_base_revision,operation:intent.selection.request.operation};}
function applyRecovery(uiState:ReturnType<typeof createManagedSkillUiState>,status:RecoveryStatus){const captured=uiState.pending;if(!captured||status.state==='unresolved'||recoveryBindingKey(intentRecoveryBinding(captured))!==recoveryBindingKey(status.binding))return;uiState.recovered=status;uiState.pending=null;for(const listener of uiState.listeners)listener();}
const saved=createManagedSkillUiState();
subscribeRecoveryTerminals(status=>applyRecovery(saved,status));
type Props={language:Language;connected:boolean;workspace?:boolean;uiState?:ReturnType<typeof createManagedSkillUiState>};
type SnapshotState =
  | {phase: 'idle' | 'checking' | 'error'}
  | {phase: 'checked'; evidence: ManagedSkillMaterialization | null};

function SkillRuntimeEvidence({language, available, profile}: {
  language: Language;
  available: boolean;
  profile: ManagedSkillProfile;
}) {
  const t = managedSkillEvidenceMessages[language];
  const [state, setState] = useState<SnapshotState>({phase: 'idle'});
  const checking = state.phase === 'checking';

  async function checkSnapshots() {
    if (!available || checking) return;
    setState({phase: 'checking'});
    try {
      const details = await managedSkillsApi.get(profile);
      setState({phase: 'checked', evidence: details.materialization});
    } catch {
      setState({phase: 'error'});
    }
  }

  const evidence = state.phase === 'checked' ? state.evidence : null;
  return <>
    <button type="button" disabled={!available || checking} onClick={() => void checkSnapshots()}>{t.check}</button>
    {checking && <p role="status">{t.checking}</p>}
    {state.phase === 'error' && <p role="alert">{t.error}</p>}
    {state.phase === 'checked' && <p role="status">{evidence ? t.materialized : t.notObserved}</p>}
    {evidence && <dl>
      <div><dt>{t.session}</dt><dd><code>{evidence.session_id}</code></dd></div>
      <div><dt>{t.attempt}</dt><dd><code>{evidence.attempt_id}</code></dd></div>
      <div><dt>{t.created}</dt><dd><time dateTime={evidence.session_created_at}>{evidence.session_created_at}</time></dd></div>
      <div><dt>{t.snapshot}</dt><dd><code>{evidence.snapshot_id}</code></dd></div>
      <div><dt>{t.snapshotDigest}</dt><dd><code>{evidence.snapshot_digest}</code></dd></div>
    </dl>}
    <p>{t.nativeRead} · {t.actualUse}</p>
  </>;
}

export function ManagedSkills({language,connected,workspace=false,uiState=saved}:Props){
 const t=managedSkillMessages[language],[connections,setConnections]=useState<NamedConnection[]>([]),[profiles,setProfiles]=useState<ManagedSkillProfile[]>([]),[unavailable,setUnavailable]=useState<ManagedSkillCatalog['unavailable']>([]),[baseId,setBaseId]=useState(''),[name,setName]=useState(''),[operation,setOperation]=useState<'replace'|'remove'>('replace'),[folder,setFolder]=useState(''),[preview,setPreview]=useState<{value:ManagedSkillPreview;request:ManagedSkillRequest;base:string;epoch:number;connection:NamedConnection}|null>(null),[ack,setAck]=useState(false),[loading,setLoading]=useState(false),[ready,setReady]=useState(false),[error,setError]=useState(''),[tick,setTick]=useState(0),[,render]=useState(0);
 const writableProfiles = profiles.filter(profile => !profile.read_only_reason);
 const baseConnection=connections.find(c=>c.id===baseId),baseProfile=writableProfiles.find(p=>p.connection_id===baseId),fingerprint=JSON.stringify([baseConnection,baseProfile,name,operation,folder,connected]),current=useRef(fingerprint),epoch=useRef(0),listSequence=useRef(0),mounted=useRef(false),readLock=useRef(false),connectedRef=useRef(connected);if(current.current!==fingerprint){current.current=fingerprint;++epoch.current;}connectedRef.current=connected;
 const notify=()=>{for(const listener of uiState.listeners)listener();};
 useEffect(()=>{mounted.current=true;let observed=uiState.recovered;const listener=()=>{render(n=>n+1);if(observed!==uiState.recovered){observed=uiState.recovered;setPreview(null);setAck(false);setError('');setTick(n=>n+1);}};uiState.listeners.add(listener);const unsubscribe=uiState===saved?()=>{}:subscribeRecoveryTerminals(status=>applyRecovery(uiState,status));if(uiState.pending){const terminal=knownRecoveryTerminal(intentRecoveryBinding(uiState.pending));if(terminal)applyRecovery(uiState,terminal);}return()=>{mounted.current=false;++epoch.current;++listSequence.current;uiState.listeners.delete(listener);unsubscribe();};},[uiState]);
 useEffect(()=>{setPreview(null);setAck(false);readLock.current=false;setLoading(false);},[fingerprint]);
 useEffect(()=>{const sequence=++listSequence.current;let active=true;setReady(false);if(!connected)return()=>{active=false;};void Promise.all([sessionApi.connectionsList(),managedSkillsApi.list()]).then(([all,catalog])=>{const listed=catalog.profiles;if(!active||sequence!==listSequence.current)return;if(!Array.isArray(all)||!Array.isArray(listed)||new Set(all.map(c=>c.id)).size!==all.length||new Set(listed.map(p=>p.connection_id)).size!==listed.length)throw new Error();for(const c of all){const floor=uiState.floors.get(c.id);if(floor&&!connectionMeetsFloor(c,floor))throw new Error();}for(const p of listed){const c=all.find(c=>c.id===p.connection_id);if(!c||!profileMatchesConnection(p,c))throw new Error();}for(const c of all)uiState.floors.set(c.id,c);setConnections(all);setProfiles(listed);setUnavailable(catalog.unavailable);setReady(true);}).catch(()=>{if(active&&sequence===listSequence.current)setError(t.error);});return()=>{active=false;};},[connected,tick,uiState,t.error]);
 function edit(){++epoch.current;setPreview(null);setAck(false);setError('');readLock.current=false;setLoading(false);}
 const eligible=connected&&ready&&!!baseConnection&&!!baseProfile&&baseConnection.probe_state==='ready'&&(operation==='replace'?!!folder.trim():!!baseProfile.managed_skill)&&!!name.trim();
 async function prepare(){if(!eligible||readLock.current||uiState.pending||hasPendingCreation||!baseConnection||!baseProfile)return;const stamp=++epoch.current,snapshot=fingerprint;const selection:ManagedSkillRequest={base_connection_id:baseConnection.id,expected_base_revision:baseConnection.revision,new_name:name.trim(),operation,skill_folder:operation==='replace'?folder:null};readLock.current=true;setLoading(true);setPreview(null);setAck(false);setError('');try{const value=await managedSkillsApi.preview(selection,baseProfile);if(mounted.current&&connectedRef.current&&stamp===epoch.current&&current.current===snapshot)setPreview({value,request:selection,connection:baseConnection,base:snapshot,epoch:stamp});}catch{if(mounted.current&&stamp===epoch.current)setError(t.error);}finally{if(stamp===epoch.current){readLock.current=false;if(mounted.current)setLoading(false);}}}
 function record(receipt:ManagedSkillReceipt,captured:Intent){if(uiState.pending!==captured)return;const floor=uiState.floors.get(receipt.connection.id);if(floor&&!connectionMeetsFloor(receipt.connection,floor))throw new Error('Regressed connection');uiState.floors.set(receipt.connection.id,receipt.connection);uiState.receipt=receipt;uiState.pending=null;notify();}
 async function create(){if(!connectedRef.current||!ready||!preview||!ack||preview.base!==current.current||preview.epoch!==epoch.current||readLock.current||uiState.pending||hasPendingCreation)return;const captured:Intent={selection:{request:structuredClone(preview.request),expected_preview_digest:preview.value.preview_digest},preview:structuredClone(preview.value),base:structuredClone(preview.connection),key:crypto.randomUUID(),inFlight:true};uiState.pending=captured;notify();setAck(false);setError('');try{const receipt=await managedSkillsApi.create(captured.selection,captured.preview,captured.base,captured.key);record(receipt,captured);}catch(e){if(e instanceof DaemonError&&e.code!=='OUTCOME_UNKNOWN'&&['none','not_started'].includes(e.sideEffectState))if(uiState.pending===captured)uiState.pending=null;if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();if(mounted.current){setPreview(null);setTick(n=>n+1);}}}
 async function reconcile(){const captured=uiState.pending;if(!connected||!captured||captured.inFlight||readLock.current)return;captured.inFlight=true;notify();readLock.current=true;setLoading(true);setError('');try{const receipt=await managedSkillsApi.find(captured.selection,captured.preview,captured.base,captured.key);if(receipt){record(receipt,captured);if(mounted.current)setTick(n=>n+1);}else{const status=await recoveryCenterApi.status(intentRecoveryBinding(captured));if(uiState.pending!==captured)return;if(status.state==='unresolved'){if(mounted.current)setError(t.notFound);}else{publishRecoveryTerminal(status);applyRecovery(uiState,status);if(mounted.current)setTick(n=>n+1);}}}catch{if(mounted.current)setError(t.error);}finally{captured.inFlight=false;notify();readLock.current=false;if(mounted.current)setLoading(false);}}
 const [hasPendingCreation, setHasPendingCreation] = useState(false);
 const editor=useRef<HTMLDetailsElement>(null);
  const addAction = useRef<HTMLButtonElement>(null);
 const copy = language === 'zh'
   ? { add: '添加 Skill', manage: '配置', configured: '已配置', details: '配置与生效证据', formHelp: '配置限制', empty: '暂无托管 Skill。' }
   : { add: 'Add Skill', manage: 'Configure', configured: 'Configured', details: 'Configuration and runtime evidence', formHelp: 'Configuration limits', empty: 'No managed Skill configured.' };
 const reviewed=preview?.base===fingerprint&&preview.epoch===epoch.current&&ready&&connected;const receipt=uiState.receipt;
 const installed = profiles.filter(profile => profile.managed_skill);
 const status = sessionMessages[language];
 const evidenceCopy = managedSkillEvidenceMessages[language];
 return <section aria-label={t.title} className={workspace ? "workspace-capability" : undefined}>
  <div className="section-heading"><h2>{t.title}</h2><button type="button" disabled={!connected} onClick={() => { edit(); setReady(false); setTick(n => n + 1); }}>{t.refresh}</button>{workspace && <button ref={addAction} type="button" className="primary" disabled={!connected} onClick={() => {
    if (!editor.current) return;
    editor.current.open = true;
    editor.current.querySelector('summary')?.focus();
  }}>{copy.add}</button>}</div>
  {workspace && connected && <ManagedCreationStatus language={language} kind="managed_skill" onPendingChange={setHasPendingCreation} onSettled={() => setTick(n => n + 1)} />}
  {error && <p role="alert">{error}</p>}
  {uiState.pending && !hasPendingCreation && <div role="status"><p>{t.unknown}</p><button type="button" disabled={!connected || uiState.pending.inFlight || loading} onClick={() => void reconcile()}>{t.reconcile}</button></div>}
  {uiState.recovered && <p role="status">{uiState.recovered.state === 'confirmed' ? recoveryCenterMessages[language].confirmed : recoveryCenterMessages[language].abandoned}{uiState.recovered.connection && <> · {uiState.recovered.connection.name}</>}</p>}
  {receipt && <div role="status"><strong>{t.created}</strong> · {receipt.connection.name}<p>{t.next}</p><p>{t.loaded}</p></div>}
  {ready && !profiles.length ? <p>{t.empty}</p> : ready && !installed.length ? <p>{copy.empty}</p> : null}
  <ul className="connection-list">{installed.map(profile => {
    const connection = connections.find(record => record.id === profile.connection_id);
    const item = profile.managed_skill!;
    return <li key={profile.connection_id}>
      <div className="section-heading"><strong>{item.name}</strong><span className={`task-state state-${connection?.probe_state ?? "unknown"}`}>{workspace && <span className="status-dot" />}{connection?.probe_state === 'pending' ? status.connecting : connection ? status[connection.probe_state] : status.unknown}</span></div>
      <p><span>{connection?.name} · {copy.configured}</span></p>
      {profile.read_only_reason ? <p>{evidenceCopy.readOnly}</p> : <button type="button" disabled={!ready || !connected || connection?.probe_state !== 'ready'} onClick={() => {
        edit(); setBaseId(profile.connection_id); setOperation('replace');
        if (editor.current) { editor.current.open = true; editor.current.querySelector('summary')?.focus(); }
      }}>{copy.manage}</button>}
      <details><summary>{copy.details}</summary>
        <p>{item.description}</p>
        <dl>
          <div><dt>{evidenceCopy.source}</dt><dd>{evidenceCopy.copy}</dd></div>
          <div><dt>{evidenceCopy.revision}</dt><dd><code>{profile.config_revision}</code></dd></div>
          <div><dt>{t.hash}</dt><dd><code>{item.sha256}</code></dd></div>
          <div><dt>{t.bytes}</dt><dd>{item.instruction_bytes}</dd></div>
          <div><dt>{t.policy}</dt><dd>{profile.sandbox_mode} / {profile.approval_policy}</dd></div>
        </dl>
        <SkillRuntimeEvidence
          key={JSON.stringify([profile.connection_revision, profile.config_revision, item.sha256, tick])}
          language={language} profile={profile} available={connected && ready}
        />
      </details>
    </li>;
  })}</ul>
  {unavailable.map(item => <details key={item.connection_id}><summary>{item.name}: {t.unavailable}</summary><code>{item.code}</code></details>)}
  <details ref={editor} className="secondary-section workspace-capability-form"><summary onClick={workspace ? () => addAction.current?.focus() : undefined}>
      {workspace ? language === 'zh' ? '收起表单' : 'Collapse form' : copy.add}
    </summary>
    <div className="workspace-capability-fields">
      <label>{t.base}<select value={baseId} disabled={!connected||!ready} onChange={e=>{edit();setBaseId(e.target.value);}}><option value="">{t.choose}</option>{writableProfiles.map(p=>{const c=connections.find(c=>c.id===p.connection_id)!;return <option key={p.connection_id} value={p.connection_id} disabled={c.probe_state!=='ready'}>{c.name} · {c.probe_state}</option>;})}</select></label>
      <label>{t.name}<input value={name} maxLength={128} onChange={e=>{edit();setName(e.target.value);}}/></label>
      <label>{t.action}<select value={operation} onChange={e=>{edit();setOperation(e.target.value as 'replace'|'remove');}}><option value="replace">{t.replace}</option><option value="remove" disabled={!baseProfile?.managed_skill}>{t.remove}</option></select></label>
      {operation==='replace'&&
      <label className="workspace-wide-field">{t.folder}<input value={folder} maxLength={4096} onChange={e=>{edit();setFolder(e.target.value);}}/></label>}
    </div>
    {operation==='remove'&&!baseProfile?.managed_skill&&<p>{t.removeUnavailable}</p>}<details><summary>{copy.formHelp}</summary><p>{t.help}</p><p>{t.limits}</p>{!reviewed && <p>{t.secretHelp}</p>}</details><button type="button" disabled={!eligible||loading||!!uiState.pending||hasPendingCreation} onClick={()=>void prepare()}>{t.preview}</button>
 {reviewed&&preview&&<><h3>{t.before}</h3><p>{preview.value.base.managed_skill?.name??t.none}</p>{preview.value.base.managed_skill&&<p>{preview.value.base.managed_skill.sha256}</p>}<h3>{t.after}</h3><p>{preview.value.skill?.name??t.none}</p>{preview.value.skill&&<><p>{preview.value.skill.description}</p><p>{t.source}: {preview.value.source_folder}</p><p>{t.hash}: {preview.value.skill.sha256} · {t.bytes}: {preview.value.skill.instruction_bytes}</p><label>{t.body}<textarea readOnly rows={12} value={preview.value.instruction??''}/></label></>}<p>{t.policy}: {preview.value.base.sandbox_mode} / {preview.value.base.approval_policy}</p><p>{t.unchanged}</p><p>{t.native}</p><p>{t.secretHelp}</p><label><input type="checkbox" checked={ack} onChange={e=>setAck(e.target.checked)}/>{t.review}</label><button type="button" disabled={!ack||!!uiState.pending||hasPendingCreation||loading} onClick={()=>void create()}>{t.create}</button></>}
  </details>
 </section>;
}
