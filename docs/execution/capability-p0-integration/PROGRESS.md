# Progress

- Three native subagents were started from the same reviewed source. Diagnostics owns local process and durable receipt handling. MCP session evidence owns the Provider event and session binding. Skill evidence owns the read-only profile and desktop evidence.
- The desktop history uses the existing event read for MCP observations. It displays the exact server/tool and recorded state, and shows approved binding references in the disclosure. An incompatible observation receives no MCP state label and its payload is omitted.
- The generated local peer exercise passed against the baseline daemon, including a real child-process tool call and a Skill file read in a private task workspace. The baseline emitted no MCP observation events. The integration check compares observed state and bindings through restart and Chrome CDP.
