import {beforeEach,expect,it,vi} from 'vitest';
import {request} from './api';
import {managedMcpsApi,parseManagedMcpPreview,parseManagedMcpProfile,parseManagedMcpReceipt,validMcpTools} from './managed-mcps-api';
import {managedMcpFixture} from './managed-mcps-test-fixtures';
vi.mock('./api',()=>({request:vi.fn()}));beforeEach(()=>vi.resetAllMocks());
it('accepts canonical sorted summaries without changing original request tool order',()=>{const f=managedMcpFixture();expect(parseManagedMcpPreview(f.preview,f.request,f.profile)).toEqual(f.preview);expect(f.request.server?.enabled_tools).toEqual(['search','describe']);for(const patch of [{new_name:'other'},{base:{...f.profile,has_managed_skill:false}},{policy_unchanged:false},{server:{...f.preview.server,approval_mode:'never'}},{server:{...f.preview.server,executable:'/other'}},{server:{...f.preview.server,arguments:['--token']}},{extra:true}])expect(()=>parseManagedMcpPreview({...f.preview,...patch},f.request,f.profile)).toThrow();});
it('restricts tools, network/credential shapes and unknown runtime evidence',()=>{for(const tools of [[],['.'],['..'],['a','a'],['a:b'],['a b'],Array.from({length:17},(_,i)=>`t${i}`)])expect(validMcpTools(tools)).toBe(false);const f=managedMcpFixture();expect(()=>parseManagedMcpProfile({...f.profile,runtime_connected:true})).toThrow();expect(()=>parseManagedMcpProfile({...f.profile,managed_mcp:{...f.preview.server,env:{TOKEN:'no'}}})).toThrow();});
it('binds removal to existing MCP and preserves the base Skill and policy on receipts',()=>{const f=managedMcpFixture(),base={...f.profile,managed_mcp:f.preview.server},selection={...f.request,operation:'remove' as const,server:null},preview={...f.preview,base,operation:'remove' as const,server:null};expect(parseManagedMcpPreview(preview,selection,base).server).toBeNull();const request={request:f.request,expected_preview_digest:f.preview.preview_digest};expect(parseManagedMcpReceipt(f.receipt,request,f.preview,f.connection,'fixed-key')).toEqual(f.receipt);for(const patch of [{request_key:'other'},{profile:{...f.result,has_managed_skill:false}},{profile:{...f.result,approval_policy:'on-request'}},{connection:{...f.derived,environment_id:f.connection.environment_id}}])expect(()=>parseManagedMcpReceipt({...f.receipt,...patch},request,f.preview,f.connection,'fixed-key')).toThrow();});
it('does not make same-content derivation require a different logical configuration revision',()=>{const f=managedMcpFixture(),receipt={...f.receipt,connection:{...f.derived,config_revision:f.connection.config_revision},profile:{...f.result,config_revision:f.connection.config_revision}};expect(parseManagedMcpReceipt(receipt,{request:f.request,expected_preview_digest:f.preview.preview_digest},f.preview,f.connection,'fixed-key')).toEqual(receipt);});
it('uses Native creation and exact-key read-only reconciliation; null never creates again',async()=>{const f=managedMcpFixture(),selection={request:f.request,expected_preview_digest:f.preview.preview_digest};vi.mocked(request).mockResolvedValue(f.receipt);await managedMcpsApi.create(selection,f.preview,f.connection,'fixed-key');expect(request).toHaveBeenCalledWith('managed_mcp_create',{selection,idempotencyKey:'fixed-key'});vi.mocked(request).mockResolvedValue(null);expect(await managedMcpsApi.find(selection,f.preview,f.connection,'fixed-key')).toBeNull();expect(request).toHaveBeenLastCalledWith('managed_mcp_find',{request:{request_key:'fixed-key'}});});
it('keeps unsupported connections separate and rejects duplicate catalog identities',async()=>{const f=managedMcpFixture(),catalog={profiles:[f.profile],unavailable:[{connection_id:'old',name:'Old',code:'CAPABILITY_UNSUPPORTED'}]};vi.mocked(request).mockResolvedValue(catalog);expect(await managedMcpsApi.list()).toEqual(catalog);vi.mocked(request).mockResolvedValue({...catalog,profiles:[f.profile,f.profile]});await expect(managedMcpsApi.list()).rejects.toThrow();});

it('accepts only diagnostic observations bound to the listed configuration and its allowed tools', async () => {
  const f = managedMcpFixture();
  const diagnostic = {
    connection_id: f.result.connection_id,
    config_revision: f.result.config_revision,
    state: 'available',
    diagnostic_id: '12345678-1234-1234-1234-123456789abc',
    last_checked_at_ms: 1730000000000,
    outcome: 'enumerated',
    configured_tools_seen: [f.result.managed_mcp!.enabled_tools[0]],
  };
  const catalog = {profiles: [f.result], unavailable: [], diagnostics: [diagnostic]};
  vi.mocked(request).mockResolvedValue(catalog);
  await expect(managedMcpsApi.list()).resolves.toEqual(catalog);
  for (const change of [
    {config_revision: 'another-revision'},
    {configured_tools_seen: ['unapproved_tool']},
    {state: 'failed'},
    {outcome: 'timed_out'},
  ]) {
    vi.mocked(request).mockResolvedValue({...catalog, diagnostics: [{...diagnostic, ...change}]});
    await expect(managedMcpsApi.list()).rejects.toThrow('Managed MCP response could not be verified');
  }
});
