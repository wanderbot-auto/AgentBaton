# 桌面验证分支检查点

本地验收从 `artifacts/collab-worktrees/local-development` 执行 `./scripts/desktop-dev.sh dev`。启动日志打印分支、起始提交和工作树。其他本地分支通过 `--branch` 选择，配套会话命令使用相同参数。

在 Apple Silicon 从另一工作树执行更新后的脚本，已确认选择 `collab/local-development`，编译并启动该工作树的原生二进制。其独立 daemon 返回了认证快照，Vite 返回 HTTP 200。本次实测会话已停止。根目录的既有会话未参与测试。

改动已集成到本地验证分支。保护分支 `main` 尚未接收此改动。
