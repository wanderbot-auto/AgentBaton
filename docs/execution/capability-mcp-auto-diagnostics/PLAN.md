# Automatic MCP diagnostic status

Start from 5355ece591f3f785cdfc8237c011ccfee4acd939 (PR #47).
Use the existing native MCP configuration confirmation to authorize background initialization and tool enumeration for the exact newly created local stdio connection. Store the authorization, source identity and schedule transactionally. Old approvals authorize provider version probes only. Replace and remove operations with the new policy retire the base diagnostic schedule. Task execution retains its separate grants.

The daemon owns at most one diagnostic, uses the exact approved entry file, and retains crash-safe admission and receipt settlement. The desktop reads connection-bound status and observations. Verify success, replacement or removal, source drift, bounded retries and restart against generated local processes and private SQLite.
