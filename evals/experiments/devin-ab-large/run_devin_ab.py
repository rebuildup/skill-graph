#!/usr/bin/env python3
import concurrent.futures
import json
import os
import pathlib
import shutil
import signal
import subprocess
import threading
import time

EXP = pathlib.Path(os.environ.get('SG_AB_HOME', '/tmp/sg-exp-large'))
TASKS = EXP / 'tasks/prompts.jsonl'
TEMPLATE = pathlib.Path(os.environ.get('SG_AB_TEMPLATE', EXP / 'proj-ctrl'))
OUT = EXP / 'out/devin'
WORK = EXP / 'work/devin'
MODEL = 'swe-2-flash-medium'
TIMEOUT = 300
WORKERS = 4

print_lock = threading.Lock()
results = []

def log(msg):
    with print_lock:
        print(msg, flush=True)

def run_one(t, arm):
    tid = t['id']
    wd = WORK / arm / tid
    outdir = OUT / arm
    outdir.mkdir(parents=True, exist_ok=True)
    export = outdir / f'{tid}.md'
    stdout_p = outdir / f'{tid}.stdout.txt'
    stderr_p = outdir / f'{tid}.stderr.txt'
    status_p = outdir / f'{tid}.status.json'

    if status_p.exists():
        try:
            st = json.loads(status_p.read_text())
        except Exception:
            st = None
        if st and st.get('export_exists') and not st.get('error'):
            with print_lock:
                results.append(st)
            log(f"{arm} {tid} resumed export=True")
            return st

    shutil.rmtree(wd, ignore_errors=True)
    wd.mkdir(parents=True, exist_ok=True)
    shutil.copytree(TEMPLATE, wd, dirs_exist_ok=True)
    prompt = t[f'{arm}_prompt']
    cmd = [
        'devin', '-p', prompt,
        '--export', str(export),
        '--model', MODEL,
        '--permission-mode', 'dangerous',
        '--respect-workspace-trust', 'false',
        '--process-model', 'in-process',
    ]
    start = time.time()
    rc = None
    err = None
    with open(stdout_p, 'w') as so, open(stderr_p, 'w') as se:
        p = subprocess.Popen(
            cmd, cwd=wd, stdin=subprocess.DEVNULL,
            stdout=so, stderr=se, start_new_session=True,
        )
        try:
            rc = p.wait(timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            err = 'timeout'
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            try:
                p.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
    elapsed = time.time() - start
    rec = {
        'id': tid, 'arm': arm, 'rc': rc, 'elapsed': round(elapsed, 3),
        'export': str(export), 'export_exists': export.exists(), 'error': err,
        'stdout': str(stdout_p), 'stderr': str(stderr_p),
        'expected_required': t.get('expected_required') or [],
        'expected_optional': t.get('expected_optional') or [],
        'forbidden': t.get('forbidden') or [],
        'recommendations': [s['name'] for s in (t.get('recommendations') or [])],
    }
    status_p.write_text(json.dumps(rec, ensure_ascii=False) + '\n')
    with print_lock:
        results.append(rec)
    log(f"{arm} {tid} rc={rc} elapsed={elapsed:.1f}s export={export.exists()} err={err}")
    return rec

def main():
    tasks = [json.loads(l) for l in open(TASKS)]
    jobs = [(t, arm) for t in tasks for arm in ('ctrl', 'treat')]
    log(f'start jobs={len(jobs)} workers={WORKERS} model={MODEL}')
    with concurrent.futures.ThreadPoolExecutor(max_workers=WORKERS) as ex:
        futs = [ex.submit(run_one, t, arm) for t, arm in jobs]
        for f in concurrent.futures.as_completed(futs):
            try:
                f.result()
            except Exception as e:
                log(f'job exception {e}')
    (OUT / 'run_results.jsonl').write_text(''.join(json.dumps(r, ensure_ascii=False)+'\n' for r in results))
    ok = sum(1 for r in results if r['export_exists'])
    log(f'done results={len(results)} exports={ok}')

if __name__ == '__main__':
    main()
