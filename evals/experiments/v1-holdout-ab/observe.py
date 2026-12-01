#!/usr/bin/env python3
"""Normalize a runtime transcript into candidate skill-load observations.

Implements the route-independent load definition fixed in
docs/specs/v1.0.0-holdout-ab.md section 4 for the OpenCode JSONL
transcript (`opencode run --format json`), the Codex exec JSONL
transcript (`codex exec --json`: `item.completed` records whose
`command_execution` items carry `/bin/bash -lc '<cmd>'`), and the
Claude Code stream-json transcript (`claude -p --output-format
stream-json`: `tool_use` blocks in assistant messages paired with
`tool_result` blocks in later user messages). Emits one JSON object per
candidate event; metric decisions live in analyze.py.

Revision 2 (2026-11-30, pre-analysis): shell commands are now scanned for
ALL SKILL.md references instead of only the first regex hit, brace
expansions (`{a,b}/SKILL.md`) are expanded, and `*`/`?` glob segments are
resolved against the session project when `root` is provided. Rationale:
revision 1 undercounted loads whenever an agent read several SKILL.md
files in one command (common: `cat a/SKILL.md b/SKILL.md`,
`cat skills/{a,b,c}/SKILL.md`), which could silently drop required-skill
attribution. The fix is observation completeness only — it applies
symmetrically to both arms and cannot favor either condition.

Revision 3 (2026-11-30, pre-analysis): events now carry a 400-byte
`output` snippet (codex `aggregated_output` / opencode tool `output`) so
the analyzer can verify content delivery for commands whose overall exit
status is failed/error — a compound command like `cat SKILL.md; rg ...`
exits nonzero on the LAST command while the SKILL.md content was still
delivered. Without this, real loads were dropped (5/47 observed).
Symmetric across arms.

Revision 4 (2026-11-30, pre-analysis): kind classification no longer
excludes commands that also contain discovery verbs. The rev1-3 rule
(`NONLOAD_VERBS` anywhere in the command → shell_nonload) misclassified
the dominant agent pattern `ls -a; rg --files; cat skills/x/SKILL.md`
(24/47 observed SKILL.md commands) as non-loads, silently dropping real
deliveries — biasing against whichever arm reads more. Now a command is
`shell_read` iff it contains a read verb; pure discovery commands
(`find/rg/ls ... SKILL.md` with no read verb) remain `shell_nonload`.
Target extraction still requires a literal `<dir>/SKILL.md` path, so
`grep SKILL.md`-style string searches produce no attributed load.
Symmetric across arms; judgment rules unchanged.

Revision 7 (2026-12-02, pre-analysis): added the Claude Code stream-json
shape. `tool_use` blocks are held pending until their `tool_result`
arrives so failed reads/commands keep the same status/output semantics
as the other runtimes; unmatched tool_use records are not emitted as
loads. Symmetric across arms.
"""

from __future__ import annotations

import glob
import json
import re
import sys
from pathlib import Path

SKILL_TOOL = {"skill"}
READ_TOOLS = {"read", "view"}
SHELL_TOOLS = {"bash", "shell", "exec"}
READ_VERBS = re.compile(
    r"(?:^|[;&|`\s'\"(])(cat|head|tail|sed|awk|less|more|bat|python3?|perl|ruby|node|bun|deno|jq|yq|xxd|od|nl)\b"
)
SKILL_MD = re.compile(r"([^/\s'\"]+)/SKILL\.md")
BRACE = re.compile(r"\{([^{}]+)\}")
GLOB_CHARS = re.compile(r"[*?[]")


def _expand_braces(pattern: str) -> list[str]:
    m = BRACE.search(pattern)
    if not m:
        return [pattern]
    out = []
    for alt in m.group(1).split(","):
        out.extend(_expand_braces(pattern[: m.start()] + alt + pattern[m.end():]))
    return out


def _skill_targets(cmd: str, root: Path | None) -> list[str]:
    """All skill dir names referenced as <dir>/SKILL.md in `cmd`.

    Returns dir names where resolvable; glob patterns resolve against
    `root` (the session project) when given, else yield the literal
    pattern text so the load still counts as an unattributed event.
    """
    targets: list[str] = []
    for m in SKILL_MD.finditer(cmd):
        # SKILL_MD captures only the LAST path segment before /SKILL.md;
        # walk back over path chars to get the full token for glob use.
        i = m.start()
        while i > 0 and cmd[i - 1] not in " \t\n\"'()<>|;&":
            i -= 1
        token = cmd[i : m.end()]
        token = token.lstrip("'\"")
        for expanded in _expand_braces(token):
            expanded = expanded.strip("'\"")
            if GLOB_CHARS.search(expanded):
                if root is not None:
                    hits = sorted(glob.glob(str(root / expanded)))
                    for h in hits:
                        name = Path(h).parent.name
                        if name and name not in targets:
                            targets.append(name)
                else:
                    lit = SKILL_MD.search(expanded)
                    t = lit.group(1) if lit else expanded
                    if t not in targets:
                        targets.append(t)
            else:
                lit = SKILL_MD.search(expanded)
                t = lit.group(1) if lit else expanded
                if t not in targets:
                    targets.append(t)
    return targets


def _status(part: dict) -> str:
    state = part.get("state") or {}
    return str(state.get("status") or "")


def _input(part: dict) -> dict:
    state = part.get("state") or {}
    return state.get("input") or {}


def _claude_tool_result_text(block: dict) -> str:
    content = block.get("content")
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(
            str(p.get("text") or "")
            for p in content
            if isinstance(p, dict) and p.get("type") == "text"
        )
    return str(content or "")


def _output(part: dict) -> str:
    state = part.get("state") or {}
    return str(state.get("output") or "")[:400]


def _shell_event(seq: int, tool: str, cmd: str, status: str,
                 root: Path | None = None, output: str = "") -> list[dict]:
    if "SKILL.md" not in cmd:
        return []
    kind = "shell_read" if READ_VERBS.search(cmd) else "shell_nonload"
    out = []
    for i, target in enumerate(_skill_targets(cmd, root)):
        out.append({"seq": seq + i / 1000, "tool": tool, "kind": kind, "target": target,
                    "status": status, "command": cmd[:500], "output": output[:400]})
    if not out:
        out.append({"seq": seq, "tool": tool, "kind": kind, "target": None,
                    "status": status, "command": cmd[:500], "output": output[:400]})
    return out


def events_from_transcript(path: Path, root: Path | None = None) -> list[dict]:
    out = []
    seq = 0
    # claude-code stream-json emits tool_use inside assistant messages and
    # the matching tool_result inside later user messages. Keep the pending
    # tool_use by id so status/output reflect the actual result.
    claude_pending: dict[str, dict] = {}
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            rec = json.loads(line)
        except json.JSONDecodeError:
            continue
        rtype = rec.get("type")
        if rtype == "assistant":
            message = rec.get("message") or {}
            for block in message.get("content") or []:
                if not isinstance(block, dict) or block.get("type") != "tool_use":
                    continue
                seq += 1
                tool = str(block.get("name") or "")
                tool_l = tool.lower()
                inp = block.get("input") or {}
                if not isinstance(inp, dict):
                    inp = {}
                tid = str(block.get("id") or "")
                if tool_l == "skill":
                    name = inp.get("id") or inp.get("name") or inp.get("skill_name") or inp.get("skill")
                    claude_pending[tid] = {"seq": seq, "tool": tool, "kind": "native",
                                           "target": name, "status": "", "output": ""}
                elif tool_l in READ_TOOLS:
                    target = inp.get("path") or inp.get("file_path") or ""
                    if str(target).endswith("SKILL.md"):
                        m = SKILL_MD.search(str(target))
                        claude_pending[tid] = {"seq": seq, "tool": tool, "kind": "file_read",
                                               "target": m.group(1) if m else target,
                                               "status": "", "path": target, "output": ""}
                elif tool_l in SHELL_TOOLS:
                    claude_pending[tid] = {"seq": seq, "tool": tool, "kind": "shell",
                                           "command": str(inp.get("command") or inp.get("cmd") or ""),
                                           "status": "", "output": ""}
            continue
        if rtype == "user":
            message = rec.get("message") or {}
            for block in message.get("content") or []:
                if not isinstance(block, dict) or block.get("type") != "tool_result":
                    continue
                pend = claude_pending.pop(str(block.get("tool_use_id") or ""), None)
                if pend is None:
                    continue
                status = "failed" if block.get("is_error") else "completed"
                output = _claude_tool_result_text(block)
                if pend["kind"] == "shell":
                    out.extend(_shell_event(pend["seq"], pend["tool"], pend["command"],
                                            status, root=root, output=output))
                    continue
                ev = {"seq": pend["seq"], "tool": pend["tool"], "kind": pend["kind"],
                      "target": pend["target"], "status": status, "output": output[:400]}
                if pend.get("path"):
                    ev["path"] = pend["path"]
                out.append(ev)
            continue
        if rtype == "item.completed":
            # codex exec --json: command executions are the only
            # transcript-visible file/shell access channel.
            item = rec.get("item") or {}
            if item.get("type") != "command_execution":
                continue
            seq += 1
            out.extend(_shell_event(seq, "command_execution",
                                    str(item.get("command") or ""),
                                    str(item.get("status") or ""), root=root,
                                    output=str(item.get("aggregated_output") or "")))
            continue
        if rtype != "tool_use":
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
                out.append({"seq": seq, "tool": tool, "kind": "file_read", "target": m.group(1) if m else target, "status": status, "path": target, "output": _output(part)[:400]})
        elif tool in SHELL_TOOLS:
            out.extend(_shell_event(seq, tool,
                                    str(inp.get("command") or inp.get("cmd") or ""),
                                    status, root=root, output=_output(part)))
    return out


def main() -> int:
    transcript = Path(sys.argv[1])
    root = Path(sys.argv[2]) if len(sys.argv) > 2 else None
    print(json.dumps({"events": events_from_transcript(transcript, root=root)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
