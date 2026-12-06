# Automatic MCP diagnostic acceptance

Product source `64fa4ffc4a08723819b6fac2cc32df0d74a42160` was tested on Apple Silicon macOS 26.6.1. The task used an isolated runtime and a private SQLite database. The source base was `5355ece591f3f785cdfc8237c011ccfee4acd939`.

| Check | Result |
| --- | --- |
| `cargo build --locked --bin baton --bin batond` | Built the CLI and daemon. |
| `cargo test --locked -p agentbaton-core --lib managed_mcp -- --test-threads=1` | 22 passed. Verified real stdio diagnostics, live Unix IPC status, reaping, persisted status, shutdown recovery, bounded backoff, configuration retirement, executable drift and durable unknown outcomes. |
| `npm --prefix apps/desktop run build` | TypeScript and Vite passed. Vite reported a chunk-size advisory. |
| `npm --prefix apps/desktop test` | 1,586 passed in 111 files. |
| `cargo test --locked --manifest-path apps/desktop/src-tauri/Cargo.toml --features native-smoke,custom-protocol --lib -- --test-threads=1` | 171 passed with two existing ignored tests. Verified the exact native approval scope and final prompt in the Rust test seam. |
| `verify-cdp.py` against built UI and isolated daemon | Chromium 149.0.7827.55 via CDP. Created a managed MCP in the UI, observed automatic availability and authorized tools, verified receipt in SQLite, reopened after daemon restart with the same ID/time/tools, then removed the configuration and observed its disabled state. |

The browser fixture forwards test-owner approval to real daemon IPC. The native approval Rust tests independently exercise approval verification. Runtime and UI tests used generated local executables without Provider accounts. The peer observed `initialize`, `notifications/initialized` and `tools/list` once each. It returned an unapproved tool as a negative control. The UI and SQLite projection retained only the approved tool.

The first CDP attempt exposed a catalogue race while the connection version probe committed. The final paired-load regression, CDP run and restart passed. An earlier native run caught an outdated removal-dialog assertion. The final dialog states the scope for existing grants, and the updated test verifies that it is disclosed.

For a repeat run, set `AGENTBATON_CDP_CHROME` to a local Chromium executable and use a Python environment with Playwright. After building the debug daemon and desktop assets, run:

```sh
bash scripts/collab.sh run -- python docs/execution/capability-mcp-auto-diagnostics/verify-cdp.py artifacts/verification/auto-mcp-cdp
```

Final local outputs are in `artifacts/verification`. The acceptance folder `auto-mcp-cdp-accepted` contains `result.json`, daemon logs and screenshots before restart, after restart and after removal.
