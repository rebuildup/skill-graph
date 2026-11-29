#!/usr/bin/env python3
import json
import os
import pathlib
import re
import sys
from collections import Counter, defaultdict

EXP = pathlib.Path(os.environ.get('SG_AB_HOME', '/tmp/sg-exp-large'))
OUT = EXP / 'out/devin'
TASKS = EXP / 'tasks/prompts.jsonl'
WORK = EXP / 'work/devin'
SKILLBANK = EXP / 'skillbank'

READ_VERBS = re.compile(r'\b(cat|head|tail|sed|awk|less|more|bat|python|perl|ruby|node|bun|deno|jq|yq|xxd|od|nl)\b')
REF_VERBS = re.compile(r'\b(grep|rg|find|ls|stat|file|wc|md5|sha|diff|tree|fd|locate|ag|ack)\b')
WRITE_RE = re.compile(r'(?:^|[\s;|&])(>|>>|tee\b|cp\b|mv\b|install\b|rsync\b|patch\b|git\s+apply\b)')
PATH_RE = re.compile(r'((?:/[^\s"\'`|;&]+|[^\s"\'`|;&]+)?[^\s"\'`|;&]*SKILL\.md)')
FRONT = re.compile(r'\A---\s*\n(?:.*\n)*?name:\s*["\']?([A-Za-z0-9][A-Za-z0-9_-]*)', re.M)

def is_skill_md(p):
    return p is not None and p.replace('\\','/').endswith('/SKILL.md') or (p == 'SKILL.md')

def resolve_path(p, workdir):
    p = p.strip().strip('"\'`').rstrip('.,;:)]}')
    if not p:
        return None
    path = pathlib.Path(p)
    if not path.is_absolute():
        path = workdir / path
    return path

def frontmatter_name(path):
    try:
        data = path.read_text(errors='replace')[:8192]
    except Exception:
        return None
    m = FRONT.search(data)
    return m.group(1) if m else None

def skill_name_for(path):
    try:
        if not path.is_file():
            return None
    except Exception:
        return None
    fm = frontmatter_name(path)
    if fm:
        return fm
    return path.parent.name or None

def args_dict(c):
    a = c.get('arguments')
    if isinstance(a, dict):
        return a
    if isinstance(a, str):
        try:
            return json.loads(a)
        except Exception:
            return {'command': a}
    return {}

def norm_skill(v):
    if not isinstance(v, str) or not v:
        return None
    v = v.strip()
    v = v.split(':')[-1]
    v = v.rsplit('/', 1)[-1]
    return v or None

def shell_access(cmd, path_str, workdir):
    # locate segment containing the path
    segs = re.split(r'[;|&\n]+', cmd)
    target = path_str.strip('"\'`')
    for seg in segs:
        if target in seg or target.rstrip('/') in seg:
            if WRITE_RE.search(seg):
                return 'write'
            if READ_VERBS.search(seg):
                return 'read'
            if REF_VERBS.search(seg):
                return 'reference'
            return 'unknown'
    return 'unknown'

def analyze_export(path, arm, tid, expected, workdir, acceptable=None):
    loads = []
    nonloads = []
    invalid = None
    try:
        data = json.loads(pathlib.Path(path).read_text(errors='replace'))
    except Exception as e:
        return {'id': tid, 'arm': arm, 'valid': False, 'error': f'json:{e}', 'loads': [], 'nonloads': [], 'distinct': [], 'required_hit': [], 'unnecessary': [], 'rereads': 0}
    steps = data.get('steps') or []
    seq = 0
    for s in steps:
        if s.get('source') != 'agent':
            continue
        for c in (s.get('tool_calls') or []):
            fn = c.get('function_name') or ''
            args = args_dict(c)
            seq += 1
            det = route = tool = None
            spath = sname = None
            if fn in {'skill', 'skills', 'use_skill', 'invoke_skill'} or (fn == 'skill_graph_skill'):
                sname = norm_skill(args.get('skill') or args.get('name') or args.get('id') or args.get('skill_name'))
                if sname:
                    det, route, tool = 'native_invocation', 'native', fn
            elif fn in {'read', 'read_file', 'view', 'open_file'}:
                p = args.get('file_path') or args.get('path') or args.get('notebook_path')
                if is_skill_md(str(p)):
                    off = args.get('offset') or args.get('start_line') or 1
                    try:
                        off = int(off)
                    except Exception:
                        off = 1
                    rp = resolve_path(str(p), workdir)
                    if off and off > 1:
                        det, route, tool = 'partial_read', 'read', fn
                    elif rp is not None and rp.is_file():
                        sname = skill_name_for(rp) or rp.parent.name
                        det, route, tool = 'file_read', 'read', fn
                        spath = str(rp)
                    else:
                        det, route, tool = 'missing_file_read', 'read', fn
            elif fn in {'exec', 'bash', 'shell', 'run_command', 'terminal'}:
                cmd = args.get('command') or args.get('cmd') or ''
                if isinstance(cmd, str) and 'SKILL.md' in cmd:
                    for m in PATH_RE.finditer(cmd):
                        cand = m.group(1)
                        access = shell_access(cmd, cand, workdir)
                        if access != 'read':
                            continue
                        rp = resolve_path(cand, workdir)
                        if rp is None or not rp.is_file():
                            continue
                        sname = skill_name_for(rp) or rp.parent.name
                        det, route, tool = 'shell_read', 'read', fn
                        spath = str(rp)
                        break  # one shell call may touch several; count first only? see below
                    # count all read candidates, not just first
                    if det == 'shell_read':
                        loads.append({'seq': seq, 'skill_name': sname, 'skill_path': spath, 'detection': det, 'route': route, 'tool': tool})
                        # find additional candidates in same command
                        seen = {spath}
                        for m in PATH_RE.finditer(cmd):
                            cand = m.group(1)
                            if shell_access(cmd, cand, workdir) != 'read':
                                continue
                            rp = resolve_path(cand, workdir)
                            if rp is None or not rp.is_file():
                                continue
                            key = str(rp)
                            if key in seen:
                                continue
                            seen.add(key)
                            loads.append({'seq': seq, 'skill_name': skill_name_for(rp) or rp.parent.name, 'skill_path': key, 'detection': 'shell_read', 'route': 'read', 'tool': fn})
                        continue
            if det and det != 'shell_read':
                ev = {'seq': seq, 'skill_name': sname, 'skill_path': spath, 'detection': det, 'route': route, 'tool': tool}
                if det in {'native_invocation', 'file_read'}:
                    loads.append(ev)
                else:
                    nonloads.append(ev)
    names = [l['skill_name'] for l in loads if l.get('skill_name')]
    distinct = sorted(set(names))
    req = set(expected or [])
    acc = set(acceptable) if acceptable is not None else req
    required_hit = sorted(req & set(names))
    unnecessary = sorted(set(names) - acc)
    return {'id': tid, 'arm': arm, 'valid': True, 'loads': loads, 'nonloads': nonloads,
            'distinct': distinct, 'required_hit': required_hit, 'unnecessary': unnecessary,
            'rereads': max(0, len(names) - len(set(names)))}

def main():
    tasks = {json.loads(l)['id']: json.loads(l) for l in open(TASKS)}
    summary = {}
    rows = []
    for arm in ('ctrl', 'treat'):
        armdir = OUT / arm
        sessions = valid = 0
        total_loads = 0
        sessions_with_load = 0
        req_tasks = req_hit_tasks = 0
        unnec_events = 0
        rereads = 0
        nonload_events = 0
        route_counts = Counter()
        det_counts = Counter()
        rec_total = rec_hit_sessions = 0
        for tid, t in tasks.items():
            export = armdir / f'{tid}.md'
            wd = WORK / arm / tid
            exp_req = t.get('expected_required') or []
            exp_acc = exp_req + (t.get('expected_optional') or [])
            if not export.exists():
                rows.append({'id': tid, 'arm': arm, 'valid': False, 'error': 'missing_export'})
                continue
            sessions += 1
            a = analyze_export(export, arm, tid, exp_req, wd, acceptable=exp_acc)
            rows.append(a)
            if not a['valid']:
                continue
            valid += 1
            if exp_req:
                req_tasks += 1
            n = len(a['loads'])
            total_loads += n
            if n:
                sessions_with_load += 1
            if exp_req and a['required_hit']:
                req_hit_tasks += 1
            unnec_events += len(a['unnecessary'])
            rereads += a['rereads']
            nonload_events += len(a.get('nonloads') or [])
            for l in a['loads']:
                route_counts[l['route']] += 1
                det_counts[l['detection']] += 1
            if arm == 'treat':
                recs = [r['name'] for r in (t.get('recommendations') or [])]
                rec_total += len(recs)
                loaded = set(x['skill_name'] for x in a['loads'] if x.get('skill_name'))
                if any(r in loaded for r in recs):
                    rec_hit_sessions += 1
        summary[arm] = {
            'sessions': sessions, 'valid': valid, 'invalid_sessions': sessions - valid,
            'total_loads': total_loads,
            'loads_per_session': round(total_loads / valid, 4) if valid else None,
            'sessions_with_load': sessions_with_load,
            'load_session_rate': round(sessions_with_load / valid, 4) if valid else None,
            'required_tasks': req_tasks, 'required_hit_tasks': req_hit_tasks,
            'required_reach': round(req_hit_tasks / req_tasks, 4) if req_tasks else None,
            'unnecessary_load_events': unnec_events,
            'rereads': rereads,
            'nonload_events': nonload_events,
            'route_counts': dict(route_counts), 'detection_counts': dict(det_counts),
            'recommended_total': rec_total if arm == 'treat' else None,
            'sessions_with_recommended_load': rec_hit_sessions if arm == 'treat' else None,
        }
    out = {'summary': summary, 'rows': rows}
    (OUT / 'analysis.json').write_text(json.dumps(out, ensure_ascii=False, indent=2))
    print(json.dumps(summary, ensure_ascii=False, indent=2))

if __name__ == '__main__':
    main()
