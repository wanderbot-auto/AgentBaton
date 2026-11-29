# 本地优先协作

开发期间用 `collab/local-development` 汇总已完成的任务。每项仍在独立任务 worktree 开发，保留路径认领、源码审阅和有针对性的本地验证。集成者核对目标提交、任务提交和冲突预演后，在本地分支合并，并记录验证结果。

从本集成 worktree 开下一项任务时，用 `bash scripts/collab.sh new <任务> refs/heads/collab/local-development <路径...>`。每项任务仍通过自己的 `scripts/collab.sh run` 使用隔离的运行目录。

开发阶段保留本地提交，集中处理集成问题。本地形成稳定版本后，记录固定的 stable 提交，集中提交托管 CI 验证。最终进入远端 `main` 时，继续遵循现有分支保护、必需检查和评审门槛。

已纳入的 IPC 整改是 PR #37 的集成起点。PR #37 保留完整提交历史，集成时以本地 `587492ce` 为第一父提交，保留任务作用域历史、恢复和审批，并接入 Mantine 控件及内联导航。保留各 PR 的历史检查和失败日志。
