# Progress

Trace confirmed that the runtime supervisor stores the exact snapshot binding after materialization and before any native Provider dispatch. The binding is recorded in both the session and the snapshot table. The existing Skill creation and owner review projection validates a fixed profile shape. A read-only observation can use the separate details route without affecting approval or replay.

The read endpoint projects recent session snapshots for the exact configured plan, checks agreement between persisted copies, and returns historical references without exposing the Skill's instruction text or native session identity. An approved MCP plan can carry the same Skill. Such connections are readable in the catalog and excluded from the Skill derivation controls.

The first focused renderer run passed 20/21. The new stale-response fixture attempted to change the configuration revision of the same named connection. The existing connection floor rejected that transition. The fixture now exercises a legitimate connection revision change, and the dedicated parser test separately verifies rejection of a changed configuration revision. The next focused run passed 21/21 and the desktop build succeeded.

Independent review identified a possible full session-table scan before the limit. The final query bounds the input to the most recent 256 rowids using the primary key and joins eligible snapshots by session ID. It decodes at most 16 matching records. The targeted test exercises the 255 versus 256 newer-session boundary.
