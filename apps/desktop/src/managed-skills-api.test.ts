import {beforeEach,expect,it,vi} from 'vitest';
import {request} from './api';
import {managedSkillsApi,parseManagedSkillPreview,parseManagedSkillReceipt,parseManagedSkillProfile} from './managed-skills-api';
import {managedSkillFixture, managedSkillMaterialization} from './managed-skills-test-fixtures';
vi.mock('./api',()=>({request:vi.fn()}));beforeEach(()=>vi.resetAllMocks());
it('binds complete instruction preview to exact base, action, name and source without asserting loading',()=>{const f=managedSkillFixture();expect(parseManagedSkillPreview(f.preview,f.request,f.profile)).toEqual(f.preview);for(const patch of [{new_name:'other'},{source_folder:'/other'},{base:{...f.profile,connection_revision:3}},{policy_unchanged:false},{instruction:f.preview.instruction+'x'},{extra:true}])expect(()=>parseManagedSkillPreview({...f.preview,...patch},f.request,f.profile)).toThrow();expect(()=>parseManagedSkillProfile({...f.profile,runtime_loaded:true})).toThrow();});
it('requires remove to omit Skill and content and have an existing managed Skill',()=>{const f=managedSkillFixture(),base={...f.profile,managed_skill:f.preview.skill},selection={...f.request,operation:'remove' as const,skill_folder:null},preview={...f.preview,base,operation:'remove' as const,skill:null,instruction:null,source_folder:null};expect(parseManagedSkillPreview(preview,selection,base).skill).toBeNull();expect(()=>parseManagedSkillPreview({...preview,instruction:'hidden'},selection,base)).toThrow();});
it('checks derived identities, preserved policy, exact operation/key and permits same-content config digest',()=>{const f=managedSkillFixture(),selection={request:f.request,expected_preview_digest:f.preview.preview_digest};expect(parseManagedSkillReceipt(f.receipt,selection,f.preview,f.connection,'fixed-key')).toEqual(f.receipt);for(const patch of [{request_key:'other'},{base_connection_revision:99},{profile:{...f.result,approval_policy:'on-request'}},{connection:{...f.derived,identity_ref:f.connection.identity_ref}},{connection:{...f.derived,id:f.connection.id}}])expect(()=>parseManagedSkillReceipt({...f.receipt,...patch},selection,f.preview,f.connection,'fixed-key')).toThrow();expect(parseManagedSkillReceipt({...f.receipt,connection:{...f.derived,config_revision:f.connection.config_revision},profile:{...f.result,config_revision:f.connection.config_revision}},selection,f.preview,f.connection,'fixed-key')).toBeDefined();});
it('preserves eligible profiles alongside explicitly unavailable legacy records',async()=>{const f=managedSkillFixture(),catalog={profiles:[f.profile],unavailable:[{connection_id:'legacy',name:'Legacy Codex',code:'INPUT_CHANGED'}]};vi.mocked(request).mockResolvedValue(catalog);expect(await managedSkillsApi.list()).toEqual(catalog);vi.mocked(request).mockResolvedValue({...catalog,unavailable:[{...catalog.unavailable[0],connection_id:f.connection.id}]});await expect(managedSkillsApi.list()).rejects.toThrow();});
it('uses only Native create and exact-key historical find, never converts null into a new create',async()=>{const f=managedSkillFixture(),selection={request:f.request,expected_preview_digest:f.preview.preview_digest};vi.mocked(request).mockResolvedValue(f.receipt);await managedSkillsApi.create(selection,f.preview,f.connection,'fixed-key');expect(request).toHaveBeenCalledWith('managed_skill_create',{selection,idempotencyKey:'fixed-key'});vi.mocked(request).mockResolvedValue(null);expect(await managedSkillsApi.find(selection,f.preview,f.connection,'fixed-key')).toBeNull();expect(request).toHaveBeenLastCalledWith('managed_skill_find',{request:{request_key:'fixed-key'}});});

it('reads recent materialization only for the exact configuration and Skill that prompted the lookup', async () => {
  const f = managedSkillFixture();
  const profile = {...f.result, read_only_reason: 'combined_mcp_profile' as const};
  const materialization = managedSkillMaterialization(f.preview.skill!.sha256);
  const response = {...profile, runtime_materialization: materialization};
  vi.mocked(request).mockResolvedValueOnce(profile).mockResolvedValueOnce(response);
  expect(await managedSkillsApi.get(profile)).toEqual({profile, materialization: null});
  expect(await managedSkillsApi.get(profile)).toEqual({profile, materialization});
  expect(request).toHaveBeenLastCalledWith('managed_skill_get', {request: {connection_id: profile.connection_id}});
  expect(() => parseManagedSkillProfile(profile)).toThrow();

  for (const changed of [
    {...response, read_only_reason: 'unverified_source'},
    {...response, connection_id: 'another-connection'},
    {...response, connection_revision: profile.connection_revision + 1},
    {...response, config_revision: 'superseded'},
    {...response, runtime_plan_digest: '1'.repeat(64)},
    {...response, runtime_loaded: true},
    {...response, runtime_used: true},
    {...response, runtime_materialization: {...materialization, skill_sha256: '4'.repeat(64)}},
    {...response, runtime_materialization: {...materialization, attempt_id: 'another-attempt'}},
    {...response, runtime_materialization: {...materialization, session_created_at: 'invalid'}},
    {...response, runtime_materialization: {...materialization, native_skill_text: 'unexpected'}},
  ]) {
    vi.mocked(request).mockResolvedValueOnce(changed);
    await expect(managedSkillsApi.get(profile)).rejects.toThrow();
  }
});
