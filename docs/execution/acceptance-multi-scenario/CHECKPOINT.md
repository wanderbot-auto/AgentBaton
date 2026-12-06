# 多场景验收检查点

主应用验收基线为 `3cbc18168125e5966f113550ac0d917bf1bf7acc`。验收脚本与报告单独提交，仅用于开发测试。以下各路径使用本机 Apple Silicon，编码、数据、审批恢复的场景由三个子代理分别设计。

| 检查 | 结果 |
| --- | --- |
| 共用验收实例 | 通过。用 baton 创建三个项目和六个任务，三个任务各产生一个受管会话轮次，重启后原 ID 仍可查。只读 SQLite 验证 schema 19、完整性、外键及唯一创建事件，并用 SQLite backup 导出可查副本。 |
| Chrome CDP | 通过。六个任务均实测从首页进入对话、产物、详情。实际构建显示配置、MCP 连接和历史。用生成的客户端标记驱动恢复页，daemon 返回重启前已确认的原连接，事件序号不变。 |
| 编码与数据专测 | 固定命令 5 项通过。数据工作区 8 项通过。真实 daemon 的数据合同用例覆盖受管副本、合规结果、超范围失败、原键历史回执及源漂移。专测使用各自的独立数据库。 |
| 发送与审批恢复 | 真实 Unix 连接发出请求后丢弃回复，重启后原键返回唯一轮次。确认与放弃两种连接恢复状态持续存在，被放弃的原键不能再次提交。另有 6 项 Core 创建恢复回归通过。 |
| Skill | 两个托管 Skill 配置事件通过。生成 Codex 协议对端从各自的私有运行时读取 SKILL.md 并根据指令产生预期文本，任务历史匹配。真实 Codex 模型的加载与语义使用仍未验证。 |
| MCP | 两个本地 stdio 服务器配置及会话中的工具枚举通过。Core 独立诊断单测验证真实初始化和分页列举。测试客户端直接调用两个工具，精确核对原文与 CSV 合计。产品的托管调用在审批回调处返回 -32601，尚未形成托管正向调用链。 |
| macOS 原生入口 | 真实 Tauri WebView 创建任务、展示详情与高级验证入口、关闭窗口后后台存活、重启后持久化恢复和取消通过。原生 harness 使用单独的私有数据库。 |
| 原生审批窗口 | 阻塞。真实 AppKit 附着窗口出现后，窗口截图被 macOS 锁屏阻止。首次和唤醒显示器后的尝试都保留失败证据，没有点击或扩大权限。需要解锁系统后复跑。 |

本地验收位于主工作树 `artifacts/acceptance-multi-scenario/verified-run/`。SQLite 副本、截图和原始运行日志留在忽略目录。脚本以 `scripts/collab.sh run` 和 `run --native` 管理任务运行目录和原生串行锁。全局 STATUS 由 `leader-control` 持有写入认领，此检查点供集成窗口更新。

## 复验入口

在此工作树准备锁定的 npm 依赖和生产前端，编译 `batond`、`baton`，并将两者放入 Tauri 的 aarch64 sidecar 位置。原生构建使用 `native-smoke,custom-protocol` 两个 feature。使用已安装 Playwright 的 Python 启动 [主验收脚本](run-acceptance.py)，传入这两个二进制、Chrome headless shell 和全新的输出目录。

- 编码命令与数据工作区：`apps/desktop/tests/command-validation-real-ipc.py` 与 `apps/desktop/tests/data-workspace-real-ipc.py`。
- 原生 WebView：`scripts/native-macos-smoke.sh`，也可通过 `scripts/native-run.py` 启动已构建的同一私有 harness。
- 原生授权：`scripts/native-owner-dialog-smoke.py --binary ... --daemon ... --output ...`，集成审批另加 `--kind integration --integration-cancel-at 0 --companion ...`。
- 直接 SQLite 持久化证明、能力清单、代码和测试证据 SHA 见 [EVIDENCE.json](EVIDENCE.json)。
