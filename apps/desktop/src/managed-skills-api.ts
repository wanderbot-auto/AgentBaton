import {request} from './api';
import type {NamedConnection} from './session-api';
export interface ManagedSkillSummary {directory_name:string;name:string;description:string;sha256:string;instruction_bytes:number}
export interface ManagedSkillProfile {connection_id:string;connection_revision:number;config_revision:string;runtime_plan_digest:string;sandbox_mode:'read-only'|'workspace-write';approval_policy:'untrusted'|'on-request';managed_skill:ManagedSkillSummary|null;runtime_loaded:null;runtime_used:null;read_only_reason?:'combined_mcp_profile'}
export interface ManagedSkillMaterialization {
  session_id: string;
  attempt_id: string;
  session_created_at: string;
  snapshot_id: string;
  snapshot_digest: string;
  skill_sha256: string;
}
export interface ManagedSkillDetails {
  profile: ManagedSkillProfile;
  materialization: ManagedSkillMaterialization | null;
}
export interface ManagedSkillRequest {base_connection_id:string;expected_base_revision:number;new_name:string;operation:'replace'|'remove';skill_folder:string|null}
export interface ManagedSkillPreview {base:ManagedSkillProfile;operation:'replace'|'remove';new_name:string;skill:ManagedSkillSummary|null;instruction:string|null;policy_unchanged:true;source_folder:string|null;preview_digest:string}
export interface ManagedSkillSelection {request:ManagedSkillRequest;expected_preview_digest:string}
export interface ManagedSkillCatalog {profiles:ManagedSkillProfile[];unavailable:Array<{connection_id:string;name:string;code:string}>}
export interface ManagedSkillReceipt {connection:NamedConnection;profile:ManagedSkillProfile;request_key:string;preview_digest:string;base_connection_id:string;base_connection_revision:number;operation:'replace'|'remove'}
const bad=():never=>{throw new Error('Managed Skill response could not be verified');};
const hash=(v:unknown):v is string=>typeof v==='string'&&/^[a-f0-9]{64}$/.test(v);
const bytes=(s:string)=>new TextEncoder().encode(s).length;
const text=(v:unknown,max=4096):v is string=>typeof v==='string'&&bytes(v)<=max&&!v.includes('\0');
const integer=(v:unknown,min=0):v is number=>typeof v==='number'&&Number.isSafeInteger(v)&&v>=min;
function row(v:unknown,keys:string[]){if(!v||typeof v!=='object'||Array.isArray(v))return bad();const r=v as Record<string,unknown>;if(Object.keys(r).length!==keys.length||keys.some(k=>!Object.hasOwn(r,k)))return bad();return r;}
export function skillSame(a:unknown,b:unknown):boolean {if(a===b)return true;if(!a||!b||typeof a!=='object'||typeof b!=='object'||Array.isArray(a)!==Array.isArray(b))return false;const x=a as Record<string,unknown>,y=b as Record<string,unknown>;return Object.keys(x).length===Object.keys(y).length&&Object.keys(x).every(k=>Object.hasOwn(y,k)&&skillSame(x[k],y[k]));}
function summary(v:unknown):ManagedSkillSummary|null {if(v===null)return null;const s=row(v,['directory_name','name','description','sha256','instruction_bytes']);if(!text(s.directory_name,256)||!s.directory_name||s.directory_name==='.'||s.directory_name==='..'||/[\\/]/.test(s.directory_name)||!text(s.name,256)||!s.name.trim()||!text(s.description,4096)||!hash(s.sha256)||!integer(s.instruction_bytes,1)||s.instruction_bytes>32768)return bad();return s as unknown as ManagedSkillSummary;}
export function parseManagedSkillProfile(v:unknown):ManagedSkillProfile {const p=row(v,['connection_id','connection_revision','config_revision','runtime_plan_digest','sandbox_mode','approval_policy','managed_skill','runtime_loaded','runtime_used']);if(!text(p.connection_id,256)||!p.connection_id||!integer(p.connection_revision,1)||!text(p.config_revision,256)||!p.config_revision||!hash(p.runtime_plan_digest)||!['read-only','workspace-write'].includes(p.sandbox_mode as string)||!['untrusted','on-request'].includes(p.approval_policy as string)||p.runtime_loaded!==null||p.runtime_used!==null)return bad();return {...p,managed_skill:summary(p.managed_skill)} as unknown as ManagedSkillProfile;}
function object(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return bad();
  return value as Record<string, unknown>;
}
function parseReadableProfile(value: unknown): ManagedSkillProfile {
  const {read_only_reason, ...profile} = object(value);
  if (read_only_reason === undefined) return parseManagedSkillProfile(profile);
  if (read_only_reason !== 'combined_mcp_profile') return bad();
  return {...parseManagedSkillProfile(profile), read_only_reason};
}
const uuid = (value: unknown): value is string => typeof value === 'string'
  && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value);

export function parseManagedSkillDetails(value: unknown, expected: ManagedSkillProfile): ManagedSkillDetails {
  const {runtime_materialization, ...fields} = object(value);
  const profile = parseReadableProfile(fields);
  if (!skillSame(profile, expected)) return bad();
  if (runtime_materialization === undefined) return {profile, materialization: null};

  const evidence = row(runtime_materialization, [
    'session_id', 'attempt_id', 'session_created_at', 'snapshot_id', 'snapshot_digest', 'skill_sha256',
  ]);
  if (!profile.managed_skill || !uuid(evidence.session_id) || !uuid(evidence.attempt_id)
    || !uuid(evidence.snapshot_id) || !hash(evidence.snapshot_digest)
    || evidence.skill_sha256 !== profile.managed_skill.sha256
    || typeof evidence.session_created_at !== 'string' || evidence.session_created_at.length > 35
    || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z$/.test(evidence.session_created_at)
    || !Number.isFinite(Date.parse(evidence.session_created_at))) return bad();
  return {profile, materialization: evidence as unknown as ManagedSkillMaterialization};
}
export function profileMatchesConnection(p:ManagedSkillProfile,c:NamedConnection){return c.provider==='codex'&&c.host_id==='local'&&p.connection_id===c.id&&p.connection_revision===c.revision&&p.config_revision===c.config_revision;}
export function parseManagedSkillPreview(v:unknown,selection:ManagedSkillRequest,base:ManagedSkillProfile):ManagedSkillPreview {const p=row(v,['base','operation','new_name','skill','instruction','policy_unchanged','source_folder','preview_digest']);const parsedBase=parseManagedSkillProfile(p.base),skill=summary(p.skill);if(!skillSame(parsedBase,base)||selection.base_connection_id!==base.connection_id||selection.expected_base_revision!==base.connection_revision||p.operation!==selection.operation||p.new_name!==selection.new_name||p.source_folder!==selection.skill_folder||p.policy_unchanged!==true||!hash(p.preview_digest))return bad();if(selection.operation==='replace'){if(!skill||!text(p.instruction,32768)||bytes(p.instruction)!==skill.instruction_bytes||!p.instruction.trim()||!text(p.source_folder,4096)||!p.source_folder)return bad();}else if(!base.managed_skill||skill!==null||p.instruction!==null||p.source_folder!==null)return bad();return {...p,base:parsedBase,skill} as unknown as ManagedSkillPreview;}
export function parseManagedSkillReceipt(v:unknown,selection:ManagedSkillSelection,preview:ManagedSkillPreview,baseConnection:NamedConnection,key:string):ManagedSkillReceipt {const r=row(v,['connection','profile','request_key','preview_digest','base_connection_id','base_connection_revision','operation']);const p=parseManagedSkillProfile(r.profile),c=r.connection as NamedConnection;
 if(r.request_key!==key||r.preview_digest!==selection.expected_preview_digest||r.preview_digest!==preview.preview_digest||r.base_connection_id!==selection.request.base_connection_id||r.base_connection_revision!==selection.request.expected_base_revision||r.operation!==selection.request.operation||!c||typeof c!=='object'||!text(c.id,256)||!c.id||c.id===baseConnection.id||c.name!==selection.request.new_name||!profileMatchesConnection(p,c)||!integer(c.revision,1)||c.executable!==baseConnection.executable||c.executable_sha256!==baseConnection.executable_sha256||c.protocol_route!==baseConnection.protocol_route||!skillSame(c.arguments,baseConnection.arguments)||!text(c.environment_id,256)||!c.environment_id||c.environment_id===baseConnection.environment_id||!text(c.identity_ref,256)||!c.identity_ref||c.identity_ref===baseConnection.identity_ref||!['pending','ready','failed'].includes(c.probe_state)||p.sandbox_mode!==preview.base.sandbox_mode||p.approval_policy!==preview.base.approval_policy||!skillSame(p.managed_skill,preview.skill))return bad();
 return {...r,connection:c,profile:p} as unknown as ManagedSkillReceipt;
}
export const managedSkillsApi={
 list:async():Promise<ManagedSkillCatalog>=>{const v=row(await request<unknown>('managed_skills_list'),['profiles','unavailable']);if(!Array.isArray(v.profiles)||!Array.isArray(v.unavailable)||v.profiles.length+v.unavailable.length>1000)return bad();const profiles=v.profiles.map(parseReadableProfile),unavailable=v.unavailable.map(value=>{const item=row(value,['connection_id','name','code']);if(!text(item.connection_id,256)||!item.connection_id||!text(item.name,256)||!['INPUT_CHANGED','CAPABILITY_UNSUPPORTED'].includes(item.code as string))return bad();return item as ManagedSkillCatalog['unavailable'][number];});const ids=[...profiles.map(p=>p.connection_id),...unavailable.map(p=>p.connection_id)];if(new Set(ids).size!==ids.length)return bad();return {profiles,unavailable};},
 preview:async(selection:ManagedSkillRequest,base:ManagedSkillProfile)=>parseManagedSkillPreview(await request<unknown>('managed_skill_preview',{request:selection}),selection,base),
 create:async(selection:ManagedSkillSelection,preview:ManagedSkillPreview,base:NamedConnection,key:string)=>parseManagedSkillReceipt(await request<unknown>('managed_skill_create',{selection,idempotencyKey:key}),selection,preview,base,key),
 find:async(selection:ManagedSkillSelection,preview:ManagedSkillPreview,base:NamedConnection,key:string)=>{const v=await request<unknown>('managed_skill_find',{request:{request_key:key}});return v===null?null:parseManagedSkillReceipt(v,selection,preview,base,key);},
 get:async(profile: ManagedSkillProfile): Promise<ManagedSkillDetails> => parseManagedSkillDetails(
    await request<unknown>('managed_skill_get', {request: {connection_id: profile.connection_id}}),
    profile,
  ),
};
