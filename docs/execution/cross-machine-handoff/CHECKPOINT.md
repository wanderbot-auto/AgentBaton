# 2026-12-08 · 换机开发交接

`collab/cross-machine-handoff` 基于已发布的 PR #48 提交 `a6ce3ad18d9a24dc4c821ffe25d8c5b9d57d912f`，包含下表的全部产品改动。PR #44 至 #48 按顺序堆叠。六任务验收有自己的分支和运行入口。

| 成果 | 远程位置 | 核对结果 |
| --- | --- | --- |
| 深色工作区和 One Half Dark 样式精修 | `main` · `cfbecdbb` | 已合入 [#41](https://github.com/wanderbot-auto/AgentBaton/pull/41) 和 [#42](https://github.com/wanderbot-auto/AgentBaton/pull/42) |
| 单一工作台、新建任务卡片及引导 | `collab/single-workspace` · `f22ea083` | [#44](https://github.com/wanderbot-auto/AgentBaton/pull/44) 开放，GitHub 合并状态为 `BLOCKED` |
| 工作区主题、常规设置和外观预览精简 | `collab/workspace-themes` · `02f56c78` | [#45](https://github.com/wanderbot-auto/AgentBaton/pull/45) 开放 |
| 删除后台、恢复设置及配套逻辑 | `collab/remove-background-recovery-settings` · `f48a0e6a` | [#46](https://github.com/wanderbot-auto/AgentBaton/pull/46) 草稿，文件树与原开发 worktree 的 `31ecf8d2` 一致 |
| MCP 会话调用证据、诊断 worker、Skill 运行快照证据 | `collab/capability-p0-integration` · `5355ece5` | [#47](https://github.com/wanderbot-auto/AgentBaton/pull/47) 草稿 |
| 托管 MCP 自动诊断、状态及结果持久化 | `collab/capability-mcp-auto-diagnostics` · `a6ce3ad1` | [#48](https://github.com/wanderbot-auto/AgentBaton/pull/48) 草稿 |
| 编码、数据、审批恢复各两项的隔离验收 | `collab/acceptance-multi-scenario` · `c33ba4f3` | [#43](https://github.com/wanderbot-auto/AgentBaton/pull/43) 独立草稿，包含复跑脚本和本轮验收记录 |

## 在新机器启动

Apple Silicon Mac 需安装 Xcode Command Line Tools、Node 24、Python 3.12 和 Rust stable。

```sh
git clone --branch collab/cross-machine-handoff https://github.com/wanderbot-auto/AgentBaton.git agentBaton-next
cd agentBaton-next
bash scripts/desktop-dev.sh dev
```

启动后直接进入新版工作台。开发脚本为新 checkout 创建独立运行目录。六项验收任务及本机配置来自独立 SQLite 实例。在新机器复现六项任务时，在 [#43](https://github.com/wanderbot-auto/AgentBaton/pull/43) 的分支上按其验收记录重新生成。互换机器时，源码与已跟踪的验收脚本通过 Git 取得。SQLite、凭据、忽略的截图和原始设计稿留在原机器。

接手现有 PR 时，应从该 PR 对应分支继续。开始新功能时可基于交接分支另建任务分支。合入 `main` 仍按原依赖顺序和必需检查执行。

[单工作台验收](../single-workspace/CHECKPOINT.md) · [主题验收](../workspace-themes/CHECKPOINT.md) · [设置移除验收](../remove-background-recovery-settings/CHECKPOINT.md) · [MCP/Skill 集成验收](../capability-p0-integration/CHECKPOINT.md) · [自动诊断 CDP 验收](../capability-mcp-auto-diagnostics/EVIDENCE.md) · [开发环境](../../DEVELOPMENT.md)
