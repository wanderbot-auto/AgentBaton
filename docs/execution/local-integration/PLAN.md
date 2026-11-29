# 本地优先协作

开发期间用 `collab/local-development` 汇总已完成的任务。每项仍在独立任务 worktree 开发，保留路径认领、源码审阅和有针对性的本地验证。集成者核对目标提交、任务提交和冲突预演后，在本地分支合并，并记录验证结果。

从本集成 worktree 开下一项任务时，用 `bash scripts/collab.sh new <任务> refs/heads/collab/local-development <路径...>`。每项任务仍通过自己的 `scripts/collab.sh run` 使用隔离的运行目录。

开发阶段保留本地提交，集中处理集成问题。本地形成稳定版本后，记录固定的 stable 提交，集中提交托管 CI 验证。最终进入远端 `main` 时，继续遵循现有分支保护、必需检查和评审门槛。

首个纳入本地基线的候选是 IPC 整改。保留原 PR 的检查和失败日志作为历史证据。PR #37 有独立认领和界面冲突，按其单独的集成安排处理。
