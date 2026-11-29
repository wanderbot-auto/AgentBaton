import { Button, Code, Disclosure, DisclosureLabel, Input, Title } from './ui';
import {useEffect,useRef,useState} from 'react';
import {DaemonError} from './api';
import type {Language} from './i18n';
import {backgroundInstanceId,backgroundServiceApi,type BackgroundStatus} from './background-service-api';
import {backgroundServiceMessages} from './background-service-i18n';
import { managementMessages } from './management-i18n';
export const backgroundInstanceStorageKey='agentbaton.background.last_instance';
export interface BackgroundUiState {hide:'idle'|'pending'|'unknown'}
const sharedUiState:BackgroundUiState={hide:'idle'};
export function BackgroundService({language,connected,embedded=false,uiState=sharedUiState}:{language:Language;connected:boolean;embedded?:boolean;uiState?:BackgroundUiState}){
 const t=backgroundServiceMessages[language],epoch=useRef(0),connection=useRef(connected),mounted=useRef(false),reading=useRef(false),floor=useRef<BackgroundStatus|null>(null);
 if(connection.current!==connected){connection.current=connected;epoch.current++;}
 const [observation,setObservation]=useState<{status:BackgroundStatus;at:string;relation:'same'|'changed'|'first';epoch:number}|null>(null),[busy,setBusy]=useState(false),[ack,setAck]=useState(false),[failed,setFailed]=useState(false),[storageFailed,setStorageFailed]=useState(false),[hidden,setHidden]=useState(false);
 const valid=connected&&observation?.epoch===epoch.current&&!failed;
 function accept(status:BackgroundStatus,stamp:number){if(!mounted.current||stamp!==epoch.current||!connection.current)return false;const prior=floor.current;if(prior?.instance_id===status.instance_id&&(prior.started_at!==status.started_at||status.sequence<prior.sequence))throw new Error('Regressed service observation');floor.current=status;let relation:'same'|'changed'|'first'='first';try{const previous=localStorage.getItem(backgroundInstanceStorageKey);if(backgroundInstanceId(previous))relation=previous===status.instance_id?'same':'changed';localStorage.setItem(backgroundInstanceStorageKey,status.instance_id);setStorageFailed(false);}catch{setStorageFailed(true);}setObservation({status,at:new Date().toISOString(),relation,epoch:stamp});setFailed(false);return true;}
 async function refresh(){if(reading.current||!connection.current)return;const stamp=epoch.current;reading.current=true;setBusy(true);setAck(false);try{accept(await backgroundServiceApi.status(),stamp);}catch{if(mounted.current&&stamp===epoch.current){setFailed(true);setObservation(null);}}finally{reading.current=false;if(mounted.current)setBusy(false);}}
 const lastAutomaticRead=useRef<number | undefined>(undefined);
 useEffect(()=>{mounted.current=true;if(!embedded)void refresh();return()=>{mounted.current=false;epoch.current++;};},[embedded]);
 useEffect(()=>{
   if(!embedded||!connected||busy||lastAutomaticRead.current===epoch.current)return;
   let live=true;
   queueMicrotask(()=>{
     if(!live||reading.current||!connection.current)return;
     lastAutomaticRead.current=epoch.current;
     void refresh();
   });
   return()=>{live=false;};
 },[embedded,connected,busy]);
 useEffect(()=>{setAck(false);},[connected]);
 async function hide(){if(!valid||!ack||reading.current||uiState.hide!=='idle'||!observation)return;const stamp=epoch.current,instance=observation.status.instance_id;reading.current=true;setBusy(true);setAck(false);let dispatched=false;try{const live=await backgroundServiceApi.status();if(!accept(live,stamp)||live.instance_id!==instance)return;if(!mounted.current||stamp!==epoch.current||!connection.current)return;uiState.hide='pending';dispatched=true;await backgroundServiceApi.hide(live);uiState.hide='idle';if(mounted.current&&stamp===epoch.current)setHidden(true);}catch(error){if(dispatched)uiState.hide=error instanceof DaemonError&&error.code!=='OUTCOME_UNKNOWN'&&['none','not_started'].includes(error.sideEffectState)?'idle':'unknown';if(mounted.current&&stamp===epoch.current){setFailed(true);if(!dispatched)setObservation(null);}}finally{reading.current=false;if(mounted.current)setBusy(false);}}
 const copy = language === 'zh'
   ? { evidence: '后台连接证据', hide: '保留后台并隐藏窗口', online: '后台已连接' }
   : { evidence: 'Background connection evidence', hide: 'Keep background service and hide window', online: 'Background connected' };
 return <section aria-label={t.title}>
   {!embedded && <Title order={3}>{t.title}</Title>}
   {(!embedded || observation?.relation === 'changed') &&
     <p role="status">{valid && observation ? observation.relation === 'changed' ? t.changed : copy.online : t.unknown}</p>}
   {valid && observation?.relation === 'changed' && <p>{t.recovery}</p>}
   {storageFailed && <p>{t.storage}</p>}
   {!embedded && <Button disabled={!connected || busy} onClick={() => void refresh()}>{busy ? t.busy : t.refresh}</Button>}
   <Disclosure className="secondary-section"><DisclosureLabel>{copy.hide}</DisclosureLabel>
     <p>{t.limits}</p>
     <label><Input type="checkbox" checked={ack} disabled={!valid || busy || uiState.hide !== 'idle'} onChange={event => setAck(event.target.checked)} />{t.review}</label>
     <Button disabled={!valid || !ack || busy || uiState.hide !== 'idle'} onClick={() => void hide()}>{t.hide}</Button>
   </Disclosure>
   {hidden && <p role="status">{t.hidden}</p>}
   {uiState.hide === 'unknown' && <p role="alert">{t.hideUnknown}</p>}
   {(embedded || (valid && observation)) && <Disclosure className="secondary-section"><DisclosureLabel>{embedded ? managementMessages[language].evidence : copy.evidence}</DisclosureLabel>
     {valid && observation ? <>
     <dl>
       <dt>{t.instance}</dt><dd><Code>{observation.status.instance_id}</Code></dd>
       <dt>{t.started}</dt><dd>{observation.status.started_at}</dd>
       <dt>{t.observed}</dt><dd>{observation.at}</dd>
       <dt>{t.workers}</dt><dd>{observation.status.owned_provider_workers ? t.yes : t.no}</dd>
     </dl>
     {observation.relation !== 'changed' && <p>{t[observation.relation]}</p>}
     <p>{t.workerHelp}</p>
     </> : <p>{t.unknown}</p>}
     {embedded && <Button disabled={!connected || busy} onClick={() => void refresh()}>{busy ? t.busy : t.refresh}</Button>}
   </Disclosure>}
 </section>;
}
