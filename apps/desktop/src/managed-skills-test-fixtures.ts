import type {NamedConnection} from './session-api';
import type {ManagedSkillMaterialization,ManagedSkillProfile,ManagedSkillRequest,ManagedSkillPreview,ManagedSkillReceipt} from './managed-skills-api';
let serial=0;
export function managedSkillFixture(){const n=++serial;const connection:NamedConnection={id:`codex-base-${n}`,name:'Approved Codex',provider:'codex',protocol_route:'codex_app_server',executable:'/generated/codex',arguments:[],executable_sha256:'a'.repeat(64),environment_id:`base-env-${n}`,identity_ref:`base-identity-${n}`,config_revision:'base-config',host_id:'local',approval_id:'base-approval',probe_state:'ready',revision:2,capability_snapshot_id:'base-capability',identity_status:'unknown',config_status:'baton_managed',created_at:'date',version_evidence:null};const profile:ManagedSkillProfile={connection_id:connection.id,connection_revision:2,config_revision:connection.config_revision,runtime_plan_digest:'b'.repeat(64),sandbox_mode:'read-only',approval_policy:'untrusted',managed_skill:null,runtime_loaded:null,runtime_used:null};const instruction='---\nname: writing\ndescription: Explain changes clearly.\n---\nUse short sentences.\n';const skill={directory_name:'writing',name:'writing',description:'Explain changes clearly.',sha256:'c'.repeat(64),instruction_bytes:new TextEncoder().encode(instruction).length};const request:ManagedSkillRequest={base_connection_id:connection.id,expected_base_revision:2,new_name:'Codex with writing',operation:'replace',skill_folder:'/selected/writing'};const preview:ManagedSkillPreview={base:profile,operation:'replace',new_name:request.new_name,skill,instruction,policy_unchanged:true,source_folder:request.skill_folder,preview_digest:'d'.repeat(64)};const derived:NamedConnection={...connection,id:`derived-${n}`,name:request.new_name,revision:1,config_revision:'derived-config',environment_id:`derived-env-${n}`,identity_ref:`derived-identity-${n}`,approval_id:'skill-approval',probe_state:'pending',version_evidence:null};const result:ManagedSkillProfile={...profile,connection_id:derived.id,connection_revision:1,config_revision:derived.config_revision,runtime_plan_digest:'e'.repeat(64),managed_skill:skill};const receipt:ManagedSkillReceipt={connection:derived,profile:result,request_key:'fixed-key',preview_digest:preview.preview_digest,base_connection_id:connection.id,base_connection_revision:2,operation:'replace'};return {connection,profile,request,preview,derived,result,receipt};}

export function managedSkillMaterialization(sha256: string): ManagedSkillMaterialization {
  return {
    session_id: '11111111-1111-4111-8111-111111111111',
    attempt_id: '22222222-2222-4222-8222-222222222222',
    session_created_at: '2026-12-07T00:00:00.123456Z',
    snapshot_id: '33333333-3333-4333-8333-333333333333',
    snapshot_digest: 'f'.repeat(64),
    skill_sha256: sha256,
  };
}
