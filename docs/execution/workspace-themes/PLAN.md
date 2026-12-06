# Workspace appearance plan

The base is workspace integration revision `f22ea08302b5d96def78c3966cfabf60f9387d69` on `origin/collab/single-workspace`.

- Keep One Half Dark as the default. Add 0x96f, Gruvbox Dark and Catppuccin Latte to Configuration → General → Appearance.
- Render native radio controls with task previews. Apply the selected palette at the document root so the workspace, sheets and contextual dialogs share it. Store the theme ID as a local UI preference and validate it on startup.
- Preserve the existing workspace routes, task I/O and native approval interfaces. Use color roles for the card, controls and semantic status indicators.
- Validate defaults, switching, persisted selection, invalid stored preferences and the existing desktop suite. The integration owner verifies visually with CDP and owns native acceptance and PR delivery.
