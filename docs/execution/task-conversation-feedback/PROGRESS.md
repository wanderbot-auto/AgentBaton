# Task conversation and canvas progress

- Started from the desktop launcher's documented local integration branch and read OWNER-002. Compared the running baseline renderer with the same private Core records used for the candidate.
- Cards foreground the recorded goal and Task state. Retained agent text is indexed by the authoritative Session → Task binding once per journal update. Card copy describes observed state and recent activity within the loaded journal window. Older transcript entries remain available through Task history.
- Typing subscribes in the composer. The transcript independently reads the existing task-scoped cursor and replaces submitting feedback with the observed message. Recovery still uses the original request key and durable receipt lookup. The renderer retains failed drafts by Task ID.
- Healthy auto-refresh uses the event cursor and reloads only affected projections. Audit view pagination remains explicit. Initial reads, scope changes, invalid cursors and failed observations use the authenticated snapshot/reconciliation path.
- Independent reviewer inspected the current code, including history cursor replacement, Session revision floors, Factory/attempt transitions, duplicate goal text, and draft recovery. Findings and the last history-shortcut edge were addressed. No production IPC command, capability, or Rust domain contract was added.
