# 工作区预览迁移

基线为 origin/main `3a4da362bf3355effa2e1765dea2eb4c2c00552a`，目标分支为 main，任务分支为 collab/workspace-dock-preview。

已查阅 OWNER-001 和 OWNER-002。保留以两列任务卡片为默认的旧入口和业务操作，按本轮确认的 REA HTML 建立单独深色预览。产品状态来自现有 React 状态、Tauri 命令和本地 Core。

- 首轮接入工作区、能力、全局历史和配置。验证托管 Skill 派生连接、原生确认和能力事件；使用隔离 runtime 和本地生成的版本探测程序。
- 对照实际入口和状态记录后续迁移范围。完成类型检查、组件回归、构建与可用的真实 IPC/界面验收，核对快捷键和窄窗口。
- 本任务独占 App、入口及预览组件和样式，沿用现有 IPC。全局 STATUS 由 leader-control 持有，本目录用于向集成窗口交接状态。
