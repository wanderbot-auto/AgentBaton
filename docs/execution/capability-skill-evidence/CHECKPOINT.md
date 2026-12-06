# Checkpoint

Product head: `7a723658255313bf024fec669d84586ecfe68d1e`. The initial implementation is `1d65255aaf5e5ef2a9fe328e5adb9f3d083e6c1c`.

The existing `managed_skills.get` command returns the configured profile and, when available, the latest matching materialization found in its bounded recent history. The query considers the most recent 256 session rows and decodes at most 16 matches. Each record names the exact Baton session, attempt, configuration and snapshot digest. A missing observation keeps the state unknown. A positive observation means Baton materialized and bound the snapshot before dispatch. Native full-text reading and actual use require authoritative Provider evidence.

An approved combined MCP and Skill connection exposes its Skill in the catalog in read-only mode. Native approval and creation inputs are unchanged. Tests use private SQLite, actual selected runtime directories, and a generated App Server peer. Real Provider authentication and run are unverified. Browsing snapshots from augmented task plans and project-wide Skill composition are pending.
