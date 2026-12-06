# Desktop development

This desktop client uses Tauri IPC and the authenticated local daemon. It has no browser HTTP service and does not substitute fixture data when the daemon is absent.

From the repository root, use `bash scripts/desktop-dev.sh start` for native development. The helper installs locked frontend dependencies when needed, builds debug daemon/CLI sidecars, starts an authenticated daemon, and launches Tauri with Vite hot reload. Use `dev` instead of `start` for foreground logs and Ctrl-C cleanup. See [all commands and performance options](../../docs/DEVELOPMENT.md#desktop-development-shortcuts).

The lower-level `npm run tauri -- dev` now prepares debug sidecars automatically before starting Vite. It uses the platform's normal runtime, while the helper uses a separate runtime for each checkout. Both daemon and desktop must use the same trusted `BATON_RUNTIME_DIR` when overriding it. Never expose that directory or its credential to the renderer. Frontend checks remain `npm run typecheck`, `npm test`, and `npm run build`.

For macOS packaging, prepare the target-suffixed daemon and CLI binaries under `src-tauri/binaries/`, then run `npm run tauri -- build --bundles app`. The app starts the bundled sibling daemon when its socket is absent. Closing the UI leaves the daemon running. This is an unsigned development build; formal signing, notarization and production release are separate gates. The configured deployment target is provisional until it is built and validated on Apple Silicon (ARM64). Intel is outside the current macOS maintenance scope.

Frontend tests mock Tauri responses and prove only UI behavior. Rust host tests, daemon IPC integration, native desktop behavior and real Provider integration are separate validation dimensions. Task drafts and managed sessions remain separate records; a prompt end-turn never marks a task accepted.

Project management uses the same authenticated daemon: import a user-entered source directory, inspect its recorded identity, archive its registry record, explicitly reassociate a moved source, or create a separate managed Git workspace. The daemon chooses all managed destinations and rechecks the expected source identity and HEAD. Importing a source does not run repository scripts or make it an approved execution environment. Archival keeps source files and existing history. Workspace states and missing lease evidence are displayed explicitly; an uncertain creation blocks another creation in the UI. Source metadata reflects import/reassociation observations and may be stale. Task drafts can bind to an active imported project; this binding does not dispatch them.

Capabilities now supports explicit registration of a selected custom ACP executable and a bounded version probe. The native Rust host first requests a server-resolved proposal, then requires a native OS dialog to approve its complete JSON-escaped snapshot. Neither approval finalization nor the dialog plugin is exposed to renderer permissions. Canceling the native dialog prevents finalization. The same native barrier applies to bounded project/workspace/connection execution grants; only server proposal IDs and revisions are finalized, and the server rechecks drift. The version digest identifies selected executable bytes, not a trusted account, loaded dependencies, effective native configuration or live Provider compatibility. Other protocol routes remain unsupported rather than silently falling back to ACP.

Open Quick chat in the task workspace, select an existing project task and ready isolated workspace, choose a registered connection, and authorize a bounded grant after reviewing the exact recipient and writable root. Create the managed session, then explicitly submit messages. Ready and running sessions are observed while selected; failed observations disable sending, and uncertain writes are not automatically replayed. Cancellation requests, confirmed stop, turn completion and task acceptance are separate. Native filesystem/network/account isolation is not claimed: the selected program can access resources available to the local user. No private credential directories or tokens are copied by this UI. Development tests use fixture transports only and never invoke vendor models.

## Task workspace

On Apple Silicon, open the desktop from the repository root:

```sh
bash scripts/desktop-dev.sh start
```

The workspace uses six task columns at desktop widths and scales down to two in narrow windows. Progress shows 0% for drafts and 100% when the Core records a verified acceptance. Other tasks show an unknown indicator until a numeric value can be established. Open **Projects & workspaces** to filter cards by project or task state. Select the first **New task** card or press **⌘N** to enter the task goal and choose a project. Save a draft or continue to the task’s workspace and execution authorization. The task dashboard displays task status and recorded progress.

Open **Configuration → General → Appearance** to preview and select One Half Dark, 0x96f, Gruvbox Dark or Catppuccin Latte. The selection applies immediately throughout the window and is saved locally.

To try the managed Skill workflow, open **Capabilities → Skills → Add Skill**, select an eligible managed Codex connection, and review a local Skill folder supported by the form. The original native confirmation creates a separate named connection. Open **History** and choose the **Capabilities** event filter to inspect the recorded creation. If you open history while an operation is still pending, use its refresh button after the operation finishes.

See the [Chrome CDP verification](../../docs/execution/ui-refinement/CHECKPOINT.md) for visual and interaction coverage and the [migration inventory](../../docs/execution/workspace-dock-preview/INVENTORY.md) for operation and state coverage.
