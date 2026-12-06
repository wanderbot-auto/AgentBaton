# Automatic MCP diagnostic checkpoint

The product branch is `collab/capability-mcp-auto-diagnostics`, stacked on `collab/capability-p0-integration` at `5355ece591f3f785cdfc8237c011ccfee4acd939` (PR #47). Product changes are in `64fa4ffc4a08723819b6fac2cc32df0d74a42160`. The exact-base merge-tree preview and independent read-only review passed after remediation. Evidence and CDP reproduction are recorded with this handoff.

The feature uses the currently managed local stdio route. Profiles created before this feature retain their earlier approval scope and need the updated configuration confirmation for background diagnostic authorization. Healthy checks dated less than 15 minutes before daemon startup are reused. A local result describes the diagnosis at the displayed time. Task and session use is recorded separately.

Integration order remains the parent PR sequence followed by this feature. Protected CI and merge belong to the integration window.
