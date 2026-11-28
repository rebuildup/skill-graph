#!/usr/bin/env python3
"""Reconstruct sanitized per-task observations for the Devin A/B from sessions.db.

The original /tmp/sg-exp-large exports were ephemeral. Devin persists session
tool calls in ~/.local/share/devin/cli/sessions.db; this script selects the
latest session per (arm, task) workdir and writes compact observations that are
enough to recompute the skill-load metrics without storing full transcripts.
"""
import collections
import hashlib
import json
import os
import pathlib
import re
import sqlite3
import sys

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE
DB = pathlib.Path(os.environ.get('DEVIN_CLI_DB', pathlib.Path.home() / '.local/share/devin/cli/sessions.db'))
WORKDIR_RE = re.compile(r'/tmp/sg-exp-large/work/devin/(ctrl|treat)/([^/]+)$')
AUTONOMOUS = 'Work autonomously:'
REC_RE = re.compile(r'([A-Za-z0-9][A-Za-z0-9_-]*) \(([^)]+)\)')
CANDIDATE_TOOLS = {'read', 'exec', 'bash', 'shell', 'run_command', 'terminal', 'skill', 'skills', 'use_skill', 'invoke_skill'}


def tool_name(j):
    return (j.get('_meta') or {}).get('cognition.ai/inferenceToolName') or j.get('kind')


def output_info(update):
    text = ''
    for cont in (update.get('content') or []):
        cc = cont.get('content') or {}
        if cc.get('type') == 'text':
            text += cc.get('text') or ''
    return {
        'output_bytes': len(text.encode('utf-8', 'replace')),
        'output_sha256': hashlib.sha256(text.encode('utf-8', 'replace')).hexdigest() if text else None,
        'output_has_frontmatter': ('---' in text[:200] and 'name:' in text[:500]),
    }


def parse_injection(prompt):
    injection = ''
    recommendations = []
    if prompt.startswith('skill-graph:'):
        head, sep, rest = prompt.partition(AUTONOMOUS)
        if sep:
            injection = head.strip()
            recommendations = [{'name': m.group(1), 'path': m.group(2)} for m in REC_RE.finditer(injection)]
    return injection, recommendations


def main():
    con = sqlite3.connect(f'file:{DB}?mode=ro', uri=True)
    sessions = con.execute(
        "select id, working_directory, model, created_at, last_activity_at from sessions "
        "where working_directory like '/tmp/sg-exp-large/work/devin/%' order by created_at"
    ).fetchall()
    by = collections.defaultdict(list)
    for sid, wd, model, ca, la in sessions:
        m = WORKDIR_RE.match(wd)
        if m:
            by[(m.group(1), m.group(2))].append({'id': sid, 'wd': wd, 'model': model, 'created_at': ca, 'last_activity_at': la})
    if not by:
        raise SystemExit('no experiment sessions found')

    selected = {}
    session_rows = []
    for key, vals in sorted(by.items()):
        vals.sort(key=lambda s: (s['created_at'], s['last_activity_at']))
        sel = vals[-1]
        selected[sel['id']] = (key, sel, vals)
        for s in vals:
            session_rows.append({'arm': key[0], 'task': key[1], 'session_id': s['id'], 'model': s['model'],
                                 'created_at': s['created_at'], 'last_activity_at': s['last_activity_at'],
                                 'selected': s['id'] == sel['id'], 'n_sessions': len(vals)})

    sids = list(selected)
    prompts = {}
    for sid in sids:
        row = con.execute(
            "select content from prompt_history where session_id=? and is_shell=0 order by timestamp limit 1", (sid,)
        ).fetchone()
        prompts[sid] = row[0] if row else ''

    tools = collections.defaultdict(list)
    q = 'select session_id, tool_call_id, tool_call_json, tool_call_update_json from tool_call_state where session_id in (%s)' % ','.join('?' * len(sids))
    for sid, tcid, tj, uj in con.execute(q, sids):
        try:
            j = json.loads(tj)
            u = json.loads(uj) if uj else {}
        except Exception:
            continue
        fn = tool_name(j) or 'unknown'
        args = j.get('rawInput') or {}
        blob = json.dumps({'title': j.get('title'), 'rawInput': args}, ensure_ascii=False)
        candidate = fn in CANDIDATE_TOOLS or 'SKILL.md' in blob
        item = {
            'tool_call_id': tcid,
            'function_name': fn,
            'arguments': args,
            'status': u.get('status'),
            'exit_code': ((u.get('_meta') or {}).get('terminal_exit') or {}).get('exit_code'),
        }
        if candidate:
            item.update(output_info(u))
            # Keep a small head only for SKILL.md candidate calls so the body
            # retrieval can be checked without persisting whole transcripts.
            if 'SKILL.md' in blob:
                head = ''
                for cont in (u.get('content') or []):
                    cc = cont.get('content') or {}
                    if cc.get('type') == 'text':
                        head += cc.get('text') or ''
                item['output_head'] = head[:500]
        tools[sid].append(item)

    observations = []
    prompt_rows = []
    for sid, ((arm, task), sel, vals) in sorted(selected.items(), key=lambda kv: (kv[1][0][0], kv[1][0][1])):
        prompt = prompts.get(sid, '')
        injection, recommendations = parse_injection(prompt)
        observations.append({
            'id': task, 'arm': arm, 'session_id': sid, 'model': sel['model'],
            'created_at': sel['created_at'], 'last_activity_at': sel['last_activity_at'],
            'workdir': sel['wd'], 'n_sessions': len(vals), 'skillbank_prefix': '/tmp/sg-exp-large/skillbank/',
            'prompt': prompt, 'injection': injection, 'recommendations': recommendations,
            'tool_calls': tools.get(sid, []),
        })
        prompt_rows.append({'id': task, 'arm': arm, 'session_id': sid, 'prompt': prompt,
                            'injection': injection, 'recommendations': recommendations})

    (OUT / 'observations.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False) + '\n' for r in observations))
    (OUT / 'prompts.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False) + '\n' for r in prompt_rows))
    (OUT / 'sessions.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False) + '\n' for r in session_rows))
    print(f'wrote {len(observations)} observations, {len(session_rows)} session rows')


if __name__ == '__main__':
    main()
