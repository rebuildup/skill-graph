#!/usr/bin/env python3
import argparse
import json
import os
import pathlib
import subprocess

EXP = pathlib.Path(os.environ.get('SG_AB_HOME', '/tmp/sg-exp-large'))
HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[2]
AUTONOMOUS = 'Work autonomously: do not ask clarifying questions; make reasonable assumptions and complete the task.'
INJECTION = 'skill-graph: skills relevant to this task — {items}. Read the matching SKILL.md before relying on it.'


def recommend(skill_graph, roots, prompt):
    env = dict(os.environ)
    if roots:
        env['SKILL_GRAPH_ROOTS'] = roots
    p = subprocess.run(
        [str(skill_graph), 'recommend', '--query-stdin', '--max', '3', '--format', 'json'],
        input=prompt, text=True, capture_output=True, env=env, timeout=60,
    )
    if p.returncode != 0:
        return []
    try:
        data = json.loads(p.stdout or '[]')
    except Exception:
        return []
    recs = []
    for r in data[:3]:
        s = r.get('skill') or {}
        recs.append({'name': s.get('name'), 'path': s.get('path'), 'digest': s.get('digest')})
    return recs


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--cases', default=str(HERE / 'cases.jsonl'))
    ap.add_argument('--skill-graph', default=str(REPO / 'target/release/skill-graph'))
    ap.add_argument('--roots', default=os.environ.get('SKILL_GRAPH_ROOTS', ''))
    ap.add_argument('--home', default=str(EXP))
    args = ap.parse_args()

    home = pathlib.Path(args.home)
    tasks = home / 'tasks'
    tasks.mkdir(parents=True, exist_ok=True)

    task_rows = []
    prompt_rows = []
    for line in pathlib.Path(args.cases).read_text().splitlines():
        if not line.strip():
            continue
        c = json.loads(line)
        query = c.get('query') or ''
        context = c.get('context') or ''
        prompt = query if not context else f'{query}\n\nContext: {context}'
        recs = recommend(args.skill_graph, args.roots, prompt)
        injection = ''
        if recs:
            items = ', '.join(f"{r['name']} ({r['path']})" for r in recs)
            injection = INJECTION.format(items=items)
        ctrl_prompt = AUTONOMOUS + '\n\n' + prompt
        treat_prompt = (injection + '\n\n' + ctrl_prompt) if injection else ctrl_prompt
        base = {
            'id': c['id'], 'prompt': prompt, 'query': query, 'context': context,
            'expected_required': c.get('expected_required') or [],
            'expected_optional': c.get('expected_optional') or [],
            'forbidden': c.get('forbidden') or [],
            'case_kind': c.get('case_kind'), 'timing': c.get('timing'),
            'skill_root': c.get('skill_root'),
        }
        task_rows.append(base)
        prompt_rows.append({**base, 'recommendations': recs, 'injection': injection,
                             'ctrl_prompt': ctrl_prompt, 'treat_prompt': treat_prompt})

    (tasks / 'tasks.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False) + '\n' for r in task_rows))
    (tasks / 'prompts.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False) + '\n' for r in prompt_rows))
    print(f'rewrote {len(prompt_rows)}')


if __name__ == '__main__':
    main()
