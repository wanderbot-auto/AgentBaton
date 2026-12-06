"""Credential-free peers used only by the isolated acceptance runner."""
import csv
from decimal import Decimal
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib


def send(message):
    print(json.dumps(message), flush=True)


def result(request, value):
    fields = {"jsonrpc": "2.0"} if "jsonrpc" in request else {}
    send({**fields, "id": request["id"], "result": value})


def serve_mcp(kind, source):
    tool = {"notes": "read_note", "ledger": "summarize_ledger"}[kind]
    source = Path(source)
    for line in sys.stdin:
        request = json.loads(line)
        method = request["method"]
        if method == "initialize":
            value = {"protocolVersion": request["params"]["protocolVersion"], "capabilities": {"tools": {}},
                     "serverInfo": {"name": kind, "version": "1"}}
        elif method == "notifications/initialized":
            continue
        elif method == "tools/list":
            value = {"tools": [{"name": tool, "description": "Read the generated acceptance fixture",
                              "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}}]}
        elif method == "tools/call" and request["params"] == {"name": tool, "arguments": {}}:
            if kind == "notes":
                contents = source.read_text().strip()
            else:
                with source.open(newline="") as stream:
                    amounts = [Decimal(row["amount"]) for row in csv.DictReader(stream)]
                contents = f"月度退款样本：{len(amounts)} 条，总金额 {sum(amounts):.2f} 元。"
            value = {"content": [{"type": "text", "text": contents}], "isError": False}
        else:
            send({"jsonrpc": "2.0", "id": request["id"], "error": {"code": -32601, "message": "fixture method refused"}})
            continue
        result(request, value)


def check_mcp(command):
    messages = [
        {"id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05",
         "capabilities": {}, "clientInfo": {"name": "acceptance", "version": "1"}}},
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
    ]
    completed = subprocess.run([command], input="".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in messages),
                               capture_output=True, text=True, timeout=8, check=True)
    replies = [json.loads(line) for line in completed.stdout.splitlines()]
    assert [r["id"] for r in replies] == [1, 2]
    return [tool["name"] for tool in replies[1]["result"]["tools"]]


def serve_codex():
    if sys.argv[1:] == ["--version"]:
        print("Generated acceptance Codex protocol peer 1.0")
        return
    assert sys.argv[1:] == ["app-server", "--listen", "stdio://"]
    codex_home = Path(os.environ["CODEX_HOME"])
    config = tomllib.loads((codex_home / "config.toml").read_text())
    assert config["sandbox_mode"] == "read-only" and config["approval_policy"] == "untrusted"
    assert "model" not in config
    turn_no = 0
    for line in sys.stdin:
        request = json.loads(line)
        method = request["method"]
        if method == "initialized":
            continue
        if method == "initialize":
            result(request, {"codexHome": str(codex_home), "platformFamily": "unix", "platformOs": "generated",
                             "userAgent": "isolated acceptance peer"})
        elif method == "thread/start":
            result(request, {"thread": {"id": "acceptance-thread"}, "cwd": os.getcwd(),
                             "approvalPolicy": "untrusted", "sandbox": {"type": "readOnly", "networkAccess": False}})
        elif method == "turn/start":
            turn_no += 1
            turn = f"acceptance-turn-{turn_no}"
            result(request, {"turn": {"id": turn, "items": [], "status": "inProgress"}})
            skills = sorted((Path(os.environ["HOME"]) / ".agents/skills").glob("*/SKILL.md"))
            assert len(skills) == 1
            skill = skills[0].read_text()
            # The peer actually consumes the instruction to produce its result.
            output = next(line.removeprefix("验收输出：") for line in skill.splitlines() if line.startswith("验收输出："))
            [(server_name, server)] = config["mcp_servers"].items()
            tools = check_mcp(server["command"])
            assert tools == server["enabled_tools"] and server["default_tools_approval_mode"] == "prompt"
            identity = {"threadId": "acceptance-thread", "turnId": turn}
            send({"id": "mcp-approval", "method": "item/mcpToolCall/requestApproval",
                  "params": {**identity, "itemId": "fixture-tool", "server": server_name, "tool": tools[0]}})
            approval = json.loads(sys.stdin.readline())
            assert approval["id"] == "mcp-approval" and approval["error"]["code"] == -32601
            observation = {"skill": skills[0].parent.name, "fixture_output": output, "server": server_name,
                           "tools": tools, "model_tool_approval": "unsupported_-32601", "turn": turn}
            Path(f"fixture-observation-{turn_no}.json").write_text(json.dumps(observation))
            send({"method": "item/agentMessage/delta", "params": {**identity, "itemId": "result", "delta": output}})
            send({"method": "turn/completed", "params": {"threadId": "acceptance-thread",
                  "turn": {"id": turn, "items": [], "status": "completed"}}})
        else:
            raise AssertionError(method)


if __name__ == "__main__":
    raise SystemExit("Use the fixed launchers created by run-acceptance.py")
