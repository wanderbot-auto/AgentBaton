# 首条迁移链路验收

本地实现 `31e71364de4201e195d981f3507b3aab08bf2df6` 基于 `3a4da362bf3355effa2e1765dea2eb4c2c00552a`。应用及测试源码树与本地验收所用暂存树相同。已复核独立审阅提出的问题，精确目标 Git 合并预演无冲突。

Apple Silicon 实测工作区从旧版设置启用。托管 Skill 对真实本地文件做预览，经 26 个实际 macOS 原生审阅页完成，生成一个新具名连接与一条 `connection.managed_skill_created` 事件。WebView 显示的事件 ID 与 Core 记录一致。两个进程调用均为生成程序的固定版本探测。Chromium 另测旧版入口、操作错误、历史筛选与重试、语言、快捷键，以及 390 px 联机和 320 px 断线。全量前端 116 个文件、1614 项通过。

归档第一轮通知弹窗隔离回归和浏览器新任务聚焦失败。当前提交保留了旧版挂载层级，并补齐了连接延迟后的焦点恢复。更早的测试驱动构建/证据采集失败也保留在本地。远程主机、真实 Provider 模型和登录服务写入暂未实测。

下一步的界面范围见 [盘点表](INVENTORY.md)。`leader-control` 持有全局 `docs/execution/STATUS.md` 的认领，本检查点供集成窗口更新总览。此处的本地验收不代替 PR CI 或合入。

## PR #41 集成复验

从 `fa874a5e` 接续。设置中的预览切换入口迁至「外观」，使用未修改的浏览器真实 IPC 断言验证焦点回绕。原始 CI 的末页取消用例需要在修复候选上重验。合入以精确候选上的 GitHub 必需检查和审查为准。[原始 CI](https://github.com/wanderbot-auto/AgentBaton/actions/runs/46281128088)
