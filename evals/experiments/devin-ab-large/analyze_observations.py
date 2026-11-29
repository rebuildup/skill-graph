#!/usr/bin/env python3
"""Recompute Devin A/B skill-load metrics from persisted observations.jsonl."""
import json
import math
import pathlib
import re
from collections import Counter

HERE = pathlib.Path(__file__).resolve().parent
OBS = HERE / 'observations.jsonl'
CASES = HERE / 'cases.jsonl'
OUT = HERE / 'analysis.json'

READ_VERBS = re.compile(r'\b(cat|head|tail|sed|awk|less|more|bat|python|perl|ruby|node|bun|deno|jq|yq|xxd|od|nl)\b')
REF_VERBS = re.compile(r'\b(grep|rg|find|ls|stat|file|wc|md5|sha|diff|tree|fd|locate|ag|ack)\b')
WRITE_RE = re.compile(r'(?:^|[\s;|&])(>|>>|tee\b|cp\b|mv\b|install\b|rsync\b|patch\b|git\s+apply\b)')
PATH_RE = re.compile(r'((?:/[^\s"\'`|;&]+|[^\s"\'`|;&]+)?[^\s"\'`|;&]*SKILL\.md)')
NATIVE = {'skill', 'skills', 'use_skill', 'invoke_skill'}
READ_TOOLS = {'read', 'read_file', 'view', 'open_file'}
EXEC_TOOLS = {'exec', 'bash', 'shell', 'run_command', 'terminal'}


def is_skill_md(p):
    return p is not None and p.replace('\\', '/').endswith('/SKILL.md') or p == 'SKILL.md'


def norm_skill(v):
    if not isinstance(v, str) or not v:
        return None
    return v.strip().split(':')[-1].rsplit('/', 1)[-1] or None


def sname_for(p):
    pp = str(p).replace('\\', '/').split('?')[0].split('#')[0]
    return pathlib.PurePosixPath(pp).parent.name or None


def clean_cand(c):
    return c.strip('"\'`').rstrip('.,;:)]}')


def has_glob(p):
    return any(ch in p for ch in '*?[') or '$' in p


def shell_access(cmd, path_str):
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


def classify(obs):
    prefix = obs.get('skillbank_prefix') or '/tmp/sg-exp-large/skillbank/'
    loads, nonloads = [], []
    for tc in obs.get('tool_calls') or []:
        fn = tc.get('function_name')
        args = tc.get('arguments') or {}
        status = tc.get('status')
        exit_code = tc.get('exit_code')
        det = route = tool = sname = spath = None
        failed = status not in (None, 'completed')
        if fn in NATIVE:
            sname = norm_skill(args.get('skill') or args.get('name') or args.get('id') or args.get('skill_name'))
            cmd = args.get('command')
            if sname and not (cmd in {'search', 'list', 'ls'} and not args.get('skill')):
                det, route, tool = 'native_invocation', 'native', fn
        elif fn in READ_TOOLS:
            p = args.get('file_path') or args.get('path') or args.get('notebook_path')
            ps = str(p).replace('\\', '/') if p is not None else ''
            if is_skill_md(ps):
                off = args.get('offset') or args.get('start_line') or 1
                try:
                    off = int(off)
                except Exception:
                    off = 1
                if off and off > 1:
                    det, route, tool = 'partial_read', 'read', fn
                elif failed:
                    det, route, tool = 'failed_file_read', 'read', fn
                elif ps.startswith(prefix) and not has_glob(ps):
                    sname, spath = sname_for(ps), ps
                    det, route, tool = 'file_read', 'read', fn
                else:
                    det, route, tool = 'missing_file_read', 'read', fn
        elif fn in EXEC_TOOLS:
            cmd = args.get('command') or args.get('cmd') or ''
            if isinstance(cmd, str) and 'SKILL.md' in cmd:
                seen = set()
                for m in PATH_RE.finditer(cmd):
                    if shell_access(cmd, m.group(1)) != 'read':
                        continue
                    ps = clean_cand(m.group(1))
                    if not ps.startswith(prefix) or has_glob(ps) or ps in seen:
                        continue
                    seen.add(ps)
                    sname, spath = sname_for(ps), ps
                    det, route, tool = 'shell_read', 'read', fn
                    confirmed = (not failed) and (tc.get('output_has_frontmatter') or exit_code == 0)
                    loads.append({'skill_name': sname, 'skill_path': spath, 'detection': det, 'route': route,
                                  'tool': tool, 'status': status, 'exit_code': exit_code, 'confirmed': confirmed,
                                  'tool_call_id': tc.get('tool_call_id')})
        if det and det != 'shell_read':
            confirmed = (not failed) and fn != 'exec'
            ev = {'skill_name': sname, 'skill_path': spath, 'detection': det, 'route': route, 'tool': tool,
                  'status': status, 'exit_code': exit_code, 'confirmed': confirmed, 'tool_call_id': tc.get('tool_call_id')}
            if det in {'native_invocation', 'file_read'} and not failed:
                loads.append(ev)
            else:
                nonloads.append(ev)
        elif det == 'shell_read':
            pass
    names = [l['skill_name'] for l in loads if l.get('skill_name')]
    return loads, nonloads, names


def fisher_exact(a, b, c, d):
    # two-sided Fisher exact for [[a,b],[c,d]] treating a=treat success,b=treat fail,c=ctrl success,d=ctrl fail
    n = a + b + c + d
    r1, c1 = a + b, a + c
    def prob(x):
        return math.comb(r1, x) * math.comb(n - r1, c1 - x) / math.comb(n, c1)
    lo, hi = max(0, c1 - (n - r1)), min(r1, c1)
    p_obs = prob(a)
    return min(1.0, sum(prob(x) for x in range(lo, hi + 1) if prob(x) <= p_obs * (1 + 1e-9)))


def mcnemar(b, c):
    # discordant pairs b,c; exact two-sided binomial p under p=0.5
    n = b + c
    if n == 0:
        return None
    k = min(b, c)
    p = sum(math.comb(n, i) for i in range(k + 1)) / (2 ** n)
    return min(1.0, 2 * p)


def main():
    cases = {json.loads(l)['id']: json.loads(l) for l in CASES.read_text().splitlines() if l.strip()}
    rows = [json.loads(l) for l in OBS.read_text().splitlines() if l.strip()]
    per_task = {}
    summary = {arm: Counter() for arm in ('ctrl', 'treat')}
    all_names = {arm: set() for arm in ('ctrl', 'treat')}
    all_unexpected = {arm: set() for arm in ('ctrl', 'treat')}
    for obs in rows:
        arm, tid = obs['arm'], obs['id']
        c = cases.get(tid, {})
        req = set(c.get('expected_required') or [])
        opt = set(c.get('expected_optional') or [])
        forb = set(c.get('forbidden') or [])
        acc = req | opt
        loads, nonloads, names = classify(obs)
        name_set = set(names)
        req_hit = sorted(req & name_set)
        opt_hit = sorted(opt & name_set)
        forb_hit = sorted(forb & name_set)
        unexpected = sorted(name_set - acc - forb)
        unnecessary_or_forbidden = sorted(name_set - acc)
        sm = summary[arm]
        sm['sessions'] += 1
        sm['total_loads'] += len(loads)
        sm['confirmed_loads'] += sum(1 for l in loads if l.get('confirmed'))
        sm['sessions_with_load'] += bool(loads)
        sm['nonload_events'] += len(nonloads)
        sm['rereads'] += max(0, len(names) - len(name_set))
        sm['unnecessary_or_forbidden_events'] += len(unnecessary_or_forbidden)
        sm['forbidden_events'] += len(forb_hit)
        sm['optional_events'] += len(opt_hit)
        sm['required_events'] += len(req_hit)
        sm['sessions_with_unnecessary'] += bool(unnecessary_or_forbidden)
        for l in loads:
            sm['route_' + l['route']] += 1
            sm['det_' + l['detection']] += 1
        all_names[arm] |= name_set
        all_unexpected[arm] |= set(unexpected)
        if req:
            sm['required_tasks'] += 1
            if req_hit:
                sm['required_hit_tasks'] += 1
        recs = [r.get('name') for r in (obs.get('recommendations') or []) if r.get('name')]
        if arm == 'treat':
            sm['recommended_total'] += len(recs)
            if any(r in name_set for r in recs):
                sm['sessions_with_recommended_load'] += 1
        per_task[(arm, tid)] = {'load': bool(loads), 'req_hit': bool(req_hit), 'names': sorted(name_set),
                                'req_hit_names': req_hit, 'opt_hit': opt_hit, 'forb_hit': forb_hit,
                                'unexpected': unexpected, 'unnecessary_or_forbidden': unnecessary_or_forbidden,
                                'loads': len(loads), 'confirmed': sum(1 for l in loads if l.get('confirmed'))}

    out_summary = {}
    for arm, sm in summary.items():
        valid = sm['sessions']
        d = {k: sm[k] for k in sorted(sm)}
        d['loads_per_session'] = round(sm['total_loads'] / valid, 4) if valid else None
        d['load_session_rate'] = round(sm['sessions_with_load'] / valid, 4) if valid else None
        d['required_reach'] = round(sm['required_hit_tasks'] / sm['required_tasks'], 4) if sm['required_tasks'] else None
        d['distinct_loaded_skills'] = len(all_names[arm])
        d['distinct_unexpected_skills'] = len(all_unexpected[arm])
        out_summary[arm] = d

    # paired-task uncertainty (same task ids in both arms)
    tasks = sorted({tid for _, tid in per_task})
    paired = {}
    for metric in ('load', 'req_hit'):
        both = treat_only = ctrl_only = neither = req_both = req_treat = req_ctrl = req_neither = 0
        for tid in tasks:
            t = per_task.get(('treat', tid)); c = per_task.get(('ctrl', tid))
            if not t or not c:
                continue
            tv, cv = t[metric], c[metric]
            if metric == 'req_hit' and not (cases.get(tid, {}).get('expected_required')):
                continue
            if tv and cv: both += 1
            elif tv: treat_only += 1
            elif cv: ctrl_only += 1
            else: neither += 1
        paired[metric] = {'both': both, 'treat_only': treat_only, 'ctrl_only': ctrl_only, 'neither': neither,
                          'mcnemar_p': mcnemar(treat_only, ctrl_only)}
    # Fisher endpoints: session with >=1 observed load; task with >=1 required load
    fisher = {}
    for metric, denom_req in (('load', False), ('req_hit', True)):
        a = b = c = d = 0  # a treat yes, b treat no, c ctrl yes, d ctrl no
        for tid in tasks:
            case = cases.get(tid, {})
            if denom_req and not case.get('expected_required'):
                continue
            t = per_task.get(('treat', tid)); cc = per_task.get(('ctrl', tid))
            if not t or not cc:
                continue
            tv, cv = t[metric], cc[metric]
            if tv and cv: a += 1
            elif tv: b += 1
            elif cv: c += 1
            else: d += 1
        ty, tn = a + b, c + d
        cy, cn = a + c, b + d
        fisher[metric] = {'treat_yes': ty, 'treat_no': tn, 'ctrl_yes': cy, 'ctrl_no': cn,
                          'fisher_p': fisher_exact(ty, tn, cy, cn)}

    result = {'summary': out_summary, 'paired': paired, 'fisher': fisher, 'rows': [
        {'arm': arm, 'id': tid, **row}
        for (arm, tid), row in sorted(per_task.items())
    ]}
    OUT.write_text(json.dumps(result, ensure_ascii=False, indent=2))
    print(json.dumps({'summary': out_summary, 'paired': paired, 'fisher': fisher}, ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
