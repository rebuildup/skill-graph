#!/usr/bin/env python3
"""Normalize a runtime transcript into candidate skill-load observations.

Implements the route-independent load definition fixed in
docs/specs/v1.0.0-holdout-ab.md section 4 for the OpenCode JSONL
transcript (`opencode run --format json`) and the Codex exec JSONL
transcript (`codex exec --json`: `item.completed` records whose
`command_execution` items carry `/bin/bash -lc '<cmd>'`). Emits one JSON
object per candidate event; metric decisions live in analyze.py.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

SKILL_TOOL = {"skill"}
READ_TOOLS = {"read", "view"}
SHELL_TOOLS = {"bash", "shell", "exec"}
READ_VERBS = re.compile(
    r"(?:^|[;&|`\s])(cat|head|tail|sed|awk|less|more|bat|python3?|perl|ruby|node|bun|deno|jq|yq|xxd|od|nl)\b"
)
NONLOAD_VERBS = re.compile(r"(?:^|[;&|`\s])(grep|rg|find|ls|stat|file|wc|md5|sha256sum|diff|tree|fd)\b")
SKILL_MD = re.compile(r"([^/\s'\"]+)/SKILL\.md")


def _status(part: dict) -> str:
    state = part.get("state") or {}
    return str(state.get("status") or "")


def _input(part: dict) -> dict:
    state = part.get("state") or {}
    return state.get("input") or {}


def _shell_event(seq: int, tool: str, cmd: str, status: str) -> dict | None:
    if "SKILL.md" not in cmd:
        return None
    kind = "shell_read" if READ_VERBS.search(cmd) and not NONLOAD_VERBS.search(cmd) else "shell_nonload"
    m = SKILL_MD.search(cmd)
    return {"seq": seq, "tool": tool, "kind": kind, "target": m.group(1) if m else None,
            "status": status, "command": cmd[:500]}


def events_from_transcript(path: Path) -> list[dict]:
    out = []
    seq = 0
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            rec = json.loads(line)
        except json.JSONDecodeError:
            continue
        if rec.get("type") == "item.completed":
            # codex exec --json: command executions are the only
            # transcript-visible file/shell access channel.
            item = rec.get("item") or {}
            if item.get("type") != "command_execution":
                continue
            seq += 1
            ev = _shell_event(seq, "command_execution",
                              str(item.get("command") or ""),
                              str(item.get("status") or ""))
            if ev:
                out.append(ev)
            continue
        if rec.get("type") != "tool_use":
            continue
        part = rec.get("part") or {}
        tool = str(part.get("tool") or "")
        inp = _input(part)
        status = _status(part)
        seq += 1
        if tool in SKILL_TOOL:
            name = inp.get("id") or inp.get("name") or inp.get("skill_name") or inp.get("skill")
            out.append({"seq": seq, "tool": tool, "kind": "native", "target": name, "status": status})
        elif tool in READ_TOOLS:
            target = inp.get("path") or inp.get("file_path") or ""
            if str(target).endswith("SKILL.md"):
                m = SKILL_MD.search(str(target))
                out.append({"seq": seq, "tool": tool, "kind": "file_read", "target": m.group(1) if m else target, "status": status, "path": target})
        elif tool in SHELL_TOOLS:
            ev = _shell_event(seq, tool, str(inp.get("command") or inp.get("cmd") or ""), status)
            if ev:
                out.append(ev)
    return out


def main() -> int:
    transcript = Path(sys.argv[1])
    print(json.dumps({"events": events_from_transcript(transcript)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
