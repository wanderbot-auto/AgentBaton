# Managed Skill runtime evidence

Base: `f48a0e6a85e14b0784f9b1372b5c88510152ad0e`. Scope: AB-CAP-001, AB-CAP-003, AB-CAP-007. OWNER-001 and OWNER-002 acknowledged.

- Extend the existing read-only Skill details route with a bounded observation of a persisted Baton session snapshot. Require the exact connection, configuration revision, plan digest, session, attempt and immutable snapshot.
- Keep list and approval contract shapes intact. Render the configuration fingerprint separately from materialization evidence and native load/use status.
- Verify positive capture and rejection of mismatched or superseded records with an offline, generated protocol peer and closed renderer parsing. Run capability UI tests and a desktop build.
