export const managedMcpMessages={en:{descendants:'An MCP program can launch arbitrary child processes. Baton does not prove containment or cleanup of every descendant. Cancellation or confirmed Provider stop does not undo external writes or prove that all MCP descendants exited.',title:'Managed MCP',help:'Add, replace or remove one local stdio MCP server by deriving a separate Codex connection. Existing connections, grants and active sessions stay unchanged.',refresh:'Refresh MCP configurations',base:'Base MCP Codex connection',choose:'Choose a connection',name:'New MCP connection name',action:'MCP change for the new connection',replace:'Add or replace managed MCP',remove:'Remove managed MCP',serverName:'MCP server name',executable:'Canonical MCP executable',tools:'Enabled tool names (one per line)',limits:'Use one local canonical executable, with no arguments, environment variables or HTTP endpoint. Server names use lowercase letters, digits, _ or - (1–64). Select 1–16 unique tool names using letters, digits, _, . or - (1–64 each).',secretHelp:'Do not enter passwords, tokens, authentication material or credential-bearing endpoints. This flow does not scan or copy authentication directories, and is not a secret detector.',preview:'Preview MCP configuration',before:'Existing managed MCP',after:'New managed MCP',none:'No managed MCP',policy:'Retained Codex policy',skill:'Existing managed Skill retained',unchanged:'The base Skill and execution policy are retained. A new execution grant is still required; old grants and sessions are not migrated.',hash:'MCP executable SHA-256',approval:'Tool approval mode',native:'Creating the connection runs the original approved Codex program with --version. Starting a task or session with MCP requires a separate grant.',interactive:'Tool calls requiring native interactive approval are currently unsupported or denied. Prompt approval is never automatically bypassed.',review:'I reviewed this MCP program and tool list, understand the additional native code and tool access, and approve creating a separate connection for later explicitly authorized use.',create:'Confirm new MCP connection',unknown:'The original creation outcome is unresolved. Its exact request key is retained; checking history does not create another connection.',reconcile:'Check original MCP creation outcome',created:'New MCP connection recorded',next:'After the version probe, choose this new named connection in task execution settings and approve its grant before starting.',facts:'Managed MCP configuration records',unproven:'Configuration is not proof of MCP connection or use. The tool list and prompt mode are requested materialized settings, not verified native enforcement. Baton network-deny and recipient settings do not isolate a native MCP process; it may access files or the network with this account’s permissions.',loaded:'Task-session MCP connection: unknown · Actual tool use: unknown',state:'Historical Codex version probe',empty:'No eligible managed Codex App Server connections. Register and review one first.',error:'Could not verify this MCP operation. Refresh records and review the selection again.',stale:'The source or form changed. Preview and review again.',notFound:'No matching committed creation was found. The outcome remains unresolved; do not create it again.',removeUnavailable:'This connection has no managed MCP to remove.',unavailable:'Stored configuration cannot be safely derived. Register and review a new connection.'},zh:{descendants:'MCP 程序可以启动任意子进程。Baton 不证明所有后代进程均被收容或清理；取消或已确认 Provider 停止，不代表外部写入已撤销，也不代表全部 MCP 后代进程已退出。',title:'托管 MCP',help:'通过派生独立 Codex 连接，新增、替换或移除一个本地 stdio MCP 服务。旧连接、授权和活跃会话保持不变。',refresh:'刷新 MCP 配置',base:'基础 MCP Codex 连接',choose:'选择连接',name:'新 MCP 连接名称',action:'新连接的 MCP 变更',replace:'新增或替换托管 MCP',remove:'移除托管 MCP',serverName:'MCP 服务名称',executable:'规范 MCP 可执行文件路径',tools:'允许的工具名称（每行一个）',limits:'仅支持一个本地规范可执行文件，不接受参数、环境变量或 HTTP 地址。服务名称为 1–64 位小写字母、数字、_ 或 -；选择 1–16 个不重复工具名，每个为 1–64 位字母、数字、_、. 或 -。',secretHelp:'不要输入密码、令牌、认证资料或包含凭据的地址。本流程不扫描或复制认证目录，也不自动检测秘密。',preview:'预览 MCP 配置',before:'现有托管 MCP',after:'新托管 MCP',none:'无托管 MCP',policy:'保留的 Codex 策略',skill:'保留现有托管 Skill',unchanged:'保留基础连接的 Skill 和执行策略。仍须独立批准新授权，不迁移旧授权或会话。',hash:'MCP 可执行文件 SHA-256',approval:'工具审批模式',native:'新建连接时会以原已批准的 Codex 程序执行 --version。任务或会话使用 MCP 需要单独授权。',interactive:'需要原生交互批准的工具调用目前不支持或被拒绝，不会自动绕过 prompt 审批。',review:'我已审阅 MCP 程序和工具列表，理解新增原生代码及工具访问风险，确认创建独立连接供后续明确授权使用。',create:'确认新建 MCP 连接',unknown:'原创建结果尚未确认，精确请求键已保留；核对历史不会再创建连接。',reconcile:'核对原 MCP 创建结果',created:'已记录新 MCP 连接',next:'版本探测完成后，在任务执行设置中选择新连接，独立批准授权后再启动。',facts:'托管 MCP 配置记录',unproven:'配置不代表 MCP 已连接或使用。工具名单和 prompt 模式是请求物化的设置，不是原生实际执行约束的验证证据。Baton 的禁止网络及接收方设置不能隔离原生 MCP 进程；进程可能使用本账号权限访问文件或网络。',loaded:'任务会话中的 MCP 连接：未知 · 工具实际使用：未知',state:'历史 Codex 版本探测',empty:'暂无可用托管 Codex App Server 连接，请先注册并审阅。',error:'无法核实 MCP 操作，请刷新记录并重新审阅选择。',stale:'来源或表单已变化，请重新预览并审阅。',notFound:'未找到匹配的已提交创建记录，结果仍未确认，请勿重复创建。',removeUnavailable:'此连接没有可移除的托管 MCP。',unavailable:'无法安全派生此存储配置，请重新注册并审阅新连接。'}};

const enOutcomes: Record<string, string> = {
  input_changed: 'The approved configuration or executable changed.',
  timed_out: 'The MCP handshake or tool list timed out.',
  protocol_failed: 'The program returned an invalid MCP response.',
  unsupported_protocol: 'The MCP protocol version is unsupported.',
  unsupported_executable: 'The executable cannot run as a private standalone copy.',
  tools_unsupported: 'This MCP server does not support tool enumeration.',
  startup_failed: 'The diagnostic process could not start.',
  process_failed: 'The diagnostic process exited with an error.',
  resource_limit: 'The diagnostic exceeded its output or resource limit.',
  io_failed: 'The diagnostic could not complete its I/O.',
  approval_expired: 'The diagnostic exceeded its launch window.',
  cancelled: 'The previous check was interrupted.',
};
const zhOutcomes: Record<string, string> = {
  input_changed: '已批准的配置或可执行文件发生变化。',
  timed_out: 'MCP 握手或工具枚举超时。',
  protocol_failed: '程序返回了无效的 MCP 响应。',
  unsupported_protocol: 'MCP 协议版本不受支持。',
  unsupported_executable: '程序无法从独立的私有副本运行。',
  tools_unsupported: '此 MCP 服务不支持工具枚举。',
  startup_failed: '诊断进程未能启动。',
  process_failed: '诊断进程异常退出。',
  resource_limit: '诊断超出了输出或资源限制。',
  io_failed: '诊断未能完成输入输出操作。',
  approval_expired: '诊断超过了启动时限。',
  cancelled: '上一次检测已中断。',
};
export const managedMcpDiagnosticMessages = {
  en: {
    label: 'Automatic diagnostic', pending: 'Waiting', connectionFailed: 'Connection failed', checking: 'Checking', available: 'Available',
    failed: 'Failed', needs_authorization: 'Needs authorization', unsupported: 'Unsupported',
    disabled: 'Disabled', outcome_unknown: 'Previous outcome unknown', unavailable: 'Status unavailable',
    tools: 'Approved tools found in this check', noTools: 'None',
    consent: 'Saving authorizes automatic handshake and tool enumeration for this exact local executable. Startup may perform local or network I/O. The previous configuration’s automatic checks stop.',
    retire: 'Saving stops automatic checks for the previous configuration.',
    outcomes: enOutcomes,
  },
  zh: {
    label: '自动诊断', pending: '待检测', connectionFailed: '连接失败', checking: '检测中', available: '可用',
    failed: '异常', needs_authorization: '需授权', unsupported: '不支持',
    disabled: '已停用', outcome_unknown: '上次检测结果未知', unavailable: '状态暂不可读',
    tools: '本次发现的已授权工具', noTools: '无',
    consent: '保存时一并授权对这个本机程序自动握手和枚举工具。程序启动可能进行本机或网络 I/O。旧配置的自动检测将停用。',
    retire: '保存后停用旧配置的自动检测。',
    outcomes: zhOutcomes,
  },
};
