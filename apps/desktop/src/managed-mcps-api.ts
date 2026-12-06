import {request} from './api';
import type {NamedConnection} from './session-api';
export interface ManagedMcpServer {name:string;executable:string;enabled_tools:string[]}
export interface ManagedMcpSummary extends ManagedMcpServer {executable_sha256:string;approval_mode:'prompt'}
export interface ManagedMcpProfile {connection_id:string;connection_revision:number;config_revision:string;runtime_plan_digest:string;sandbox_mode:'read-only'|'workspace-write';approval_policy:'untrusted'|'on-request';has_managed_skill:boolean;managed_mcp:ManagedMcpSummary|null;runtime_connected:null;runtime_used:null}
export interface ManagedMcpRequest {base_connection_id:string;expected_base_revision:number;new_name:string;operation:'replace'|'remove';server:ManagedMcpServer|null}
export interface ManagedMcpPreview {base:ManagedMcpProfile;operation:'replace'|'remove';new_name:string;server:ManagedMcpSummary|null;policy_unchanged:true;preview_digest:string}
export interface ManagedMcpSelection {request:ManagedMcpRequest;expected_preview_digest:string;diagnostic_policy?:'automatic'|'disable_base'}
const diagnosticStates = ['pending', 'checking', 'available', 'failed', 'needs_authorization', 'unsupported', 'disabled', 'outcome_unknown'] as const;
export type ManagedMcpDiagnosticState = typeof diagnosticStates[number];
export interface ManagedMcpDiagnosticStatus {
  connection_id: string;
  config_revision: string;
  state: ManagedMcpDiagnosticState;
  diagnostic_id: string | null;
  last_checked_at_ms: number | null;
  outcome: string | null;
  configured_tools_seen: string[];
}
export interface ManagedMcpCatalog {profiles:ManagedMcpProfile[];unavailable:Array<{connection_id:string;name:string;code:string}>;diagnostics?:ManagedMcpDiagnosticStatus[]}
export interface ManagedMcpReceipt {connection:NamedConnection;profile:ManagedMcpProfile;request_key:string;preview_digest:string;base_connection_id:string;base_connection_revision:number;operation:'replace'|'remove'}
const bad=():never=>{throw new Error('Managed MCP response could not be verified');};
const hash=(v:unknown):v is string=>typeof v==='string'&&/^[a-f0-9]{64}$/.test(v);
const bytes=(s:string)=>new TextEncoder().encode(s).length;
const text=(v:unknown,max=4096):v is string=>typeof v==='string'&&bytes(v)<=max&&!v.includes('\0');
const integer=(v:unknown,min=0):v is number=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=min;
function row(v:unknown,keys:string[]){if(!v||typeof v!=='object'||Array.isArray(v))return bad();const r=v as Record<string,unknown>;if(Object.keys(r).length!==keys.length||keys.some(k=>!Object.hasOwn(r,k)))return bad();return r;}
export function mcpSame(a:unknown,b:unknown):boolean {if(a===b)return true;if(!a||!b||typeof a!=='object'||typeof b!=='object'||Array.isArray(a)!==Array.isArray(b))return false;const x=a as Record<string,unknown>,y=b as Record<string,unknown>;return Object.keys(x).length===Object.keys(y).length&&Object.keys(x).every(k=>Object.hasOwn(y,k)&&mcpSame(x[k],y[k]));}
const toolName=(value:unknown):value is string=>typeof value==='string'&&value!=='.'&&value!=='..'&&/^[A-Za-z0-9_.-]{1,64}$/.test(value);
export function validMcpTools(value:unknown):value is string[]{return Array.isArray(value)&&value.length>=1&&value.length<=16&&value.every(toolName)&&new Set(value).size===value.length;}
function summary(v:unknown):ManagedMcpSummary|null {if(v===null)return null;const s=row(v,['name','executable','executable_sha256','enabled_tools','approval_mode']);if(typeof s.name!=='string'||!(/^[a-z0-9_-]{1,64}$/).test(s.name)||!text(s.executable,4096)||!s.executable.startsWith('/')||/[\x00-\x1f\x7f]/.test(s.executable)||!hash(s.executable_sha256)||!validMcpTools(s.enabled_tools)||s.approval_mode!=='prompt')return bad();return s as unknown as ManagedMcpSummary;}
export function parseManagedMcpProfile(v:unknown):ManagedMcpProfile {const p=row(v,['connection_id','connection_revision','config_revision','runtime_plan_digest','sandbox_mode','approval_policy','has_managed_skill','managed_mcp','runtime_connected','runtime_used']);if(!text(p.connection_id,256)||!p.connection_id||!integer(p.connection_revision,1)||!text(p.config_revision,256)||!p.config_revision||!hash(p.runtime_plan_digest)||!['read-only','workspace-write'].includes(p.sandbox_mode as string)||!['untrusted','on-request'].includes(p.approval_policy as string)||typeof p.has_managed_skill!=='boolean'||p.runtime_connected!==null||p.runtime_used!==null)return bad();return {...p,managed_mcp:summary(p.managed_mcp)} as unknown as ManagedMcpProfile;}
export function profileMatchesConnection(p:ManagedMcpProfile,c:NamedConnection){return c.provider==='codex'&&c.protocol_route==='codex_app_server'&&c.host_id==='local'&&p.connection_id===c.id&&p.connection_revision===c.revision&&p.config_revision===c.config_revision;}
export function parseManagedMcpPreview(v:unknown,selection:ManagedMcpRequest,base:ManagedMcpProfile):ManagedMcpPreview {const p=row(v,['base','operation','new_name','server','policy_unchanged','preview_digest']);const parsedBase=parseManagedMcpProfile(p.base),server=summary(p.server);if(!mcpSame(parsedBase,base)||selection.base_connection_id!==base.connection_id||selection.expected_base_revision!==base.connection_revision||p.operation!==selection.operation||p.new_name!==selection.new_name||p.policy_unchanged!==true||!hash(p.preview_digest))return bad();if(selection.operation==='replace'){if(!server||!selection.server||server.name!==selection.server.name||server.executable!==selection.server.executable||!validMcpTools(selection.server.enabled_tools)||!mcpSame(server.enabled_tools,[...selection.server.enabled_tools].sort()))return bad();}else if(!base.managed_mcp||server!==null||selection.server!==null)return bad();return {...p,base:parsedBase,server} as unknown as ManagedMcpPreview;}
export function parseManagedMcpReceipt(v:unknown,selection:ManagedMcpSelection,preview:ManagedMcpPreview,baseConnection:NamedConnection,key:string):ManagedMcpReceipt {const r=row(v,['connection','profile','request_key','preview_digest','base_connection_id','base_connection_revision','operation']);const p=parseManagedMcpProfile(r.profile),c=r.connection as NamedConnection;
 if(r.request_key!==key||r.preview_digest!==selection.expected_preview_digest||r.preview_digest!==preview.preview_digest||r.base_connection_id!==selection.request.base_connection_id||r.base_connection_revision!==selection.request.expected_base_revision||r.operation!==selection.request.operation||!c||typeof c!=='object'||!text(c.id,256)||!c.id||c.id===baseConnection.id||c.name!==selection.request.new_name||!profileMatchesConnection(p,c)||!integer(c.revision,1)||c.executable!==baseConnection.executable||c.executable_sha256!==baseConnection.executable_sha256||c.protocol_route!==baseConnection.protocol_route||!mcpSame(c.arguments,baseConnection.arguments)||!text(c.environment_id,256)||!c.environment_id||c.environment_id===baseConnection.environment_id||!text(c.identity_ref,256)||!c.identity_ref||c.identity_ref===baseConnection.identity_ref||!['pending','ready','failed'].includes(c.probe_state)||p.sandbox_mode!==preview.base.sandbox_mode||p.approval_policy!==preview.base.approval_policy||p.has_managed_skill!==preview.base.has_managed_skill||!mcpSame(p.managed_mcp,preview.server))return bad();
 return {...r,connection:c,profile:p} as unknown as ManagedMcpReceipt;
}
export const managedMcpsApi={
 list: async (): Promise<ManagedMcpCatalog> => {
   const raw = await request<unknown>('managed_mcps_list');
   const hasDiagnostics = !!raw && typeof raw === 'object' && Object.hasOwn(raw, 'diagnostics');
   const v = row(raw, hasDiagnostics ? ['profiles', 'unavailable', 'diagnostics'] : ['profiles', 'unavailable']);
   if (!Array.isArray(v.profiles) || !Array.isArray(v.unavailable) || v.profiles.length + v.unavailable.length > 1000) return bad();
   const profiles = v.profiles.map(parseManagedMcpProfile);
   const unavailable = v.unavailable.map(value => {
     const item = row(value, ['connection_id', 'name', 'code']);
     if (!text(item.connection_id, 256) || !item.connection_id || !text(item.name, 256)
       || !['INPUT_CHANGED', 'CAPABILITY_UNSUPPORTED'].includes(item.code as string)) return bad();
     return item as ManagedMcpCatalog['unavailable'][number];
   });
   const ids = [...profiles.map(p => p.connection_id), ...unavailable.map(p => p.connection_id)];
   if (new Set(ids).size !== ids.length) return bad();
   if (!hasDiagnostics) return {profiles, unavailable};
   if (!Array.isArray(v.diagnostics) || v.diagnostics.length > profiles.length) return bad();
   const byId = new Map(profiles.map(profile => [profile.connection_id, profile]));
   const diagnostics = v.diagnostics.map(value => {
     const item = row(value, ['connection_id', 'config_revision', 'state', 'diagnostic_id',
       'last_checked_at_ms', 'outcome', 'configured_tools_seen']);
     const profile = typeof item.connection_id === 'string' ? byId.get(item.connection_id) : undefined;
     const allowed = profile?.managed_mcp?.enabled_tools;
     const tools = item.configured_tools_seen;
     if (!profile || !allowed || profile.config_revision !== item.config_revision
       || !diagnosticStates.includes(item.state as ManagedMcpDiagnosticState)
       || (item.diagnostic_id !== null && (!text(item.diagnostic_id, 64) || !/^[a-f0-9-]{36}$/.test(item.diagnostic_id)))
       || (item.last_checked_at_ms !== null && (!integer(item.last_checked_at_ms, 1) || item.last_checked_at_ms > 8.64e15))
       || (item.outcome !== null && (!text(item.outcome, 64) || !/^[a-z_]+$/.test(item.outcome)))
       || !Array.isArray(tools) || !tools.every(tool => toolName(tool) && allowed.includes(tool))
       || new Set(tools).size !== tools.length || (item.state !== 'available' && tools.length > 0)
       || (item.state === 'available' && (item.outcome !== 'enumerated' || item.last_checked_at_ms === null || item.diagnostic_id === null))) return bad();
     return item as unknown as ManagedMcpDiagnosticStatus;
   });
   if (new Set(diagnostics.map(item => item.connection_id)).size !== diagnostics.length) return bad();
   return {profiles, unavailable, diagnostics};
 },
 preview:async(selection:ManagedMcpRequest,base:ManagedMcpProfile)=>parseManagedMcpPreview(await request<unknown>('managed_mcp_preview',{request:selection}),selection,base),
 create:async(selection:ManagedMcpSelection,preview:ManagedMcpPreview,base:NamedConnection,key:string)=>parseManagedMcpReceipt(await request<unknown>('managed_mcp_create',{selection,idempotencyKey:key}),selection,preview,base,key),
 find:async(selection:ManagedMcpSelection,preview:ManagedMcpPreview,base:NamedConnection,key:string)=>{const v=await request<unknown>('managed_mcp_find',{request:{request_key:key}});return v===null?null:parseManagedMcpReceipt(v,selection,preview,base,key);},
 get:async(connectionId:string)=>{const p=parseManagedMcpProfile(await request<unknown>('managed_mcp_get',{request:{connection_id:connectionId}}));if(p.connection_id!==connectionId)return bad();return p;},
};
