# Task conversation and canvas

The exact base and local integration target are `24be069a8db875d385269b23fea744c8c2b5c419`, `collab/local-development`. Owner instruction OWNER-002 read on that base. WP10/WP11, AB-UX-004, AB-TSK-004, AB-COR-004.

- Preserve Quiet Canvas, existing Task and session identities, native authorization and compare-and-swap writes.
- Use retained task/session/journal observations for card previews. Move draft typing and retained transcript updates out of App.
- Read cursor deltas during live observation; use full snapshots on explicit refresh, reconciliation and changes to catalog membership. Keep task transcript scoped by Task ID and exclusive cursor.
- Verify TypeScript, existing test suite, new cursor and send races, and native UI against the actual daemon without paid Provider calls. Review and integrate locally against the exact target head.

The integration window extended the reserved scope to App.communication.test.tsx after checking active reservations. The prior full-poll test is being changed to assert that incremental reads stay serial and do not trigger healthy workspace snapshots.
