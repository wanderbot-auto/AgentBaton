# Progress

The exact upstream Codex schema at 970111f6cb62cc02fe36a82ea7d71b37a2889c97 was fetched and verified against the repository SHA-256 pin. It declares item start/completion notifications and the MCP item states inProgress, completed and failed. Core's existing event writer and owned worker contract provide a normal persistence path.

Projection now normalizes native lifecycle metadata, binds it to the tool identity and verified launch snapshot, and records it with the single durable pending Baton turn. The generated App Server matrix passed 24 cases. The Core integration test drives local stdio fixture calls and checks the reopened daemon's SQLite-backed events.
