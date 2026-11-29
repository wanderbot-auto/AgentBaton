# Local integration checkpoint

- The exact base is `24be069a8db875d385269b23fea744c8c2b5c419`.
- The local target is `refs/heads/collab/local-development`. Owner requested local integration.
- The candidate is `collab/task-conversation-feedback`. Review the product diff and test evidence against this base before fast-forwarding the local target.
- Verification logs and browser captures are in this worktree's ignored `artifacts/native-checks/` directory. The native development-only harness invokes the built renderer on Apple Silicon with the production Tauri command dispatcher and an isolated local daemon/ACP fixture.
- Real vendor accounts, model calls and deployment are outside this verification. Global STATUS and main are managed through the separate leader-control reservation.
