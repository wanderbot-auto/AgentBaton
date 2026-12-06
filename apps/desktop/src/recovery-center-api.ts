import {request} from './api';
export interface RecoveryMarker {entry_id:string;kind:'managed_mcp'|'managed_skill';request_key:string;preview_digest:string;base_connection_id:string;base_connection_revision:number;operation:'replace'|'remove';created_at:string}
export interface RecoveryConnection {id:string;name:string;provider:string;protocol_route:string;config_revision:string;revision:number;probe_state:string;runtime_plan_digest:string}
export interface RecoveryOutcome {marker:RecoveryMarker;state:'unresolved'|'confirmed'|'abandoned';connection:RecoveryConnection|null}
const invalid=():never=>{throw new Error('Recovery response could not be verified');};
const uuid=(v:unknown):v is string=>typeof v==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(v);
const hash=(v:unknown):v is string=>typeof v==='string'&&/^[a-f0-9]{64}$/.test(v);
const text=(v:unknown,max:number):v is string=>typeof v==='string'&&v.length>0&&new TextEncoder().encode(v).length<=max&&!/[\x00-\x1f\x7f]/.test(v);
const positive=(v:unknown):v is number=>typeof v==='number'&&Number.isSafeInteger(v)&&v>0;
function closed(v:unknown,keys:string[]){if(!v||typeof v!=='object'||Array.isArray(v))return invalid();const row=v as Record<string,unknown>;if(Object.keys(row).length!==keys.length||keys.some(k=>!Object.hasOwn(row,k)))return invalid();return row;}
export function parseRecoveryMarker(v:unknown):RecoveryMarker {const r=closed(v,['entry_id','kind','request_key','preview_digest','base_connection_id','base_connection_revision','operation','created_at']);if(!uuid(r.entry_id)||!uuid(r.request_key)||!['managed_mcp','managed_skill'].includes(r.kind as string)||!hash(r.preview_digest)||!text(r.base_connection_id,128)||!positive(r.base_connection_revision)||!['replace','remove'].includes(r.operation as string)||typeof r.created_at!=='string'||!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(r.created_at)||(!Number.isFinite(Date.parse(r.created_at))||new Date(r.created_at).toISOString().replace('.000Z','Z')!==r.created_at))return invalid();return r as unknown as RecoveryMarker;}
export function recoveryMarkerKey(m:RecoveryMarker){return JSON.stringify([m.entry_id,m.kind,m.request_key,m.preview_digest,m.base_connection_id,m.base_connection_revision,m.operation,m.created_at]);}
export function parseRecoveryOutcome(v:unknown,expected:RecoveryMarker):RecoveryOutcome {const r=closed(v,['marker','state','connection']),marker=parseRecoveryMarker(r.marker);if(recoveryMarkerKey(marker)!==recoveryMarkerKey(expected)||!['unresolved','confirmed','abandoned'].includes(r.state as string))return invalid();if(r.state!=='confirmed'){if(r.connection!==null)return invalid();return {marker,state:r.state as 'unresolved'|'abandoned',connection:null};}const c=closed(r.connection,['id','name','provider','protocol_route','config_revision','revision','probe_state','runtime_plan_digest']);if(!text(c.id,128)||c.id===marker.base_connection_id||!text(c.name,128)||c.provider!=='codex'||!(marker.kind==='managed_skill'?['codex_app_server','codex_acp_adapter']:['codex_app_server']).includes(c.protocol_route as string)||!text(c.config_revision,256)||!positive(c.revision)||!['pending','ready','failed'].includes(c.probe_state as string)||!hash(c.runtime_plan_digest))return invalid();return {marker,state:'confirmed',connection:c as unknown as RecoveryConnection};}
export type RecoveryBinding=Pick<RecoveryMarker,'kind'|'request_key'|'preview_digest'|'base_connection_id'|'base_connection_revision'|'operation'>;
export interface RecoveryStatus {binding:RecoveryBinding;state:RecoveryOutcome['state'];connection:RecoveryConnection|null}
export function recoveryBinding(marker:RecoveryBinding):RecoveryBinding{return {kind:marker.kind,request_key:marker.request_key,preview_digest:marker.preview_digest,base_connection_id:marker.base_connection_id,base_connection_revision:marker.base_connection_revision,operation:marker.operation};}
export const recoveryBindingKey=(binding:RecoveryBinding)=>JSON.stringify(recoveryBinding(binding));
export function parseRecoveryStatus(value:unknown,expected:RecoveryBinding):RecoveryStatus {const row=closed(value,['binding','state','connection']);closed(row.binding,['kind','request_key','preview_digest','base_connection_id','base_connection_revision','operation']);if(recoveryBindingKey(row.binding as RecoveryBinding)!==recoveryBindingKey(expected))return invalid();const marker={...expected,entry_id:'00000000-0000-4000-8000-000000000000',created_at:'2026-01-01T00:00:00Z'};const parsed=parseRecoveryOutcome({marker,state:row.state,connection:row.connection},marker);return{binding:recoveryBinding(parsed.marker),state:parsed.state,connection:parsed.connection};}
const terminalListeners=new Set<(status:RecoveryStatus)=>void>(),terminals=new Map<string,RecoveryStatus>();
export function publishRecoveryTerminal(value:RecoveryStatus){const status=parseRecoveryStatus(value,value.binding);if(status.state==='unresolved')return;terminals.set(recoveryBindingKey(status.binding),status);for(const listener of terminalListeners)listener(status);}
export function subscribeRecoveryTerminals(listener:(status:RecoveryStatus)=>void){terminalListeners.add(listener);return()=>{terminalListeners.delete(listener);};}
export function knownRecoveryTerminal(binding:RecoveryBinding){return terminals.get(recoveryBindingKey(binding));}
export const recoveryCenterApi = {
  async list(kind: RecoveryMarker['kind']): Promise<RecoveryMarker[]> {
    const response = closed(await request<unknown>('managed_creation_pending', {kind}), ['entries']);
    if (!Array.isArray(response.entries) || response.entries.length > 1) return invalid();
    const entries = response.entries.map(parseRecoveryMarker);
    if (entries.some(marker => marker.kind !== kind)) return invalid();
    return entries;
  },
  async get(marker: RecoveryMarker) {
    return parseRecoveryOutcome(await request<unknown>('managed_creation_check', {kind: marker.kind, entryId: marker.entry_id}), marker);
  },
  async status(binding: RecoveryBinding) {
    return parseRecoveryStatus(await request<unknown>('managed_creation_status', {binding: recoveryBinding(binding)}), binding);
  },
  async abandon(marker: RecoveryMarker) {
    return parseRecoveryOutcome(await request<unknown>('managed_creation_cancel', {kind: marker.kind, entryId: marker.entry_id}), marker);
  }
};
