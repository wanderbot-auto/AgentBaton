# MCP and Skill runtime evidence

Product base is f48a0e6a85e14b0784f9b1372b5c88510152ad0e on the settings-removal branch. Integrate the independently reserved MCP diagnostic, MCP session evidence, and Skill evidence worktrees into a review candidate.

- AB-CAP-006. Validate exact review and durable ownership of a local diagnostic. Treat a standalone tool inventory as diagnostic evidence.
- AB-CAP-004/007. Admit only metadata for provider events bound to the original managed connection, session and turn. Verify persistence and the desktop presentation.
- AB-CAP-001/003/007. Show Skill source identity and exact session materialization where available. Full text load and task use require their own independently sourced observations.

Use generated local fixtures against the real daemon and Apple Silicon desktop build. Keep CI and the customer database out of local fixture writes. Product Provider trials require separate authorization under AB-START-001.
