# 本地集成检查点

工作树为 `artifacts/collab-worktrees/local-development`，分支为 `collab/local-development`。IPC 整改已纳入本地开发基线。当前继续累积本地已验证的改动，稳定版待锁定。

PR #40 的现有记录独立保留。托管 macOS Core 曾有 5 项集成 IPC 测试等待 FIFO 就绪超时。此记录留给稳定版阶段对照。远端主线的现有入库规则继续适用。

PR #37 已按双亲合并纳入本地开发基线。第一父提交为 `587492ce1ec5ad4d346803279143e42d5a8a4398`，第二父提交为 `629bdedbf37c2ff4d09439506cc343d47bb68df6`。本地工作树可继续作为后续任务的基线。

本次在 Apple Silicon 上构建前端和 daemon，运行完整前端与基础设施测试，并用隔离的合成数据复验。覆盖 41 条审计清单、旧对话分页、空项目、断连、待验收、阻塞、失败证据及长标题和窄窗口。前后对照及日志在工作树内的 `artifacts/local-integration/pr37`。逐项修复、复验与阻塞记录见 [前端精简审计清单](../frontend-simplification/CHECKLIST.md)。
