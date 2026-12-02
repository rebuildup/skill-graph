#!/usr/bin/env python3
"""Offline required-recall bench for corpus/product changes (#509).

Runs `skill-graph recommend` over every holdout task prompt against a
given skill corpus root and reports required-skill recall at the
injection cutoff (top-3, matching the hook's injected candidates) plus
deeper cutoffs for diagnosis. Deterministic, no agent sessions — the
cheap pre-screen before any holdout rev4 decision.

Usage:
  python3 bench_recall.py --bin target/release/skill-graph \
      --root /path/to/skills --label before
  python3 bench_recall.py --bin ... --root /tmp/corpus-kw --label after

Expected labels come from tasks.jsonl expected_required. A task counts
as a hit when ANY expected_required skill appears in the top-N (same
reach semantics as analyze.py required_hit).
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
TASKS = HERE / "tasks.jsonl"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", required=True)
    ap.add_argument("--root", required=True,
                    help="skill corpus root (dir containing skill dirs)")
    ap.add_argument("--max", type=int, default=64)
    ap.add_argument("--label", default="")
    ap.add_argument("--tasks", default="all",
                    help="all or comma-separated task ids")
    ap.add_argument("--tasks-file", default=str(TASKS),
                    help="tasks jsonl (default: tasks.jsonl next to this script)")
    args = ap.parse_args()

    tasks = [json.loads(l) for l in Path(args.tasks_file).read_text().splitlines() if l.strip()]
    if args.tasks != "all":
        wanted = set(args.tasks.split(","))
        tasks = [t for t in tasks if t["id"] in wanted]

    rows = []
    for t in tasks:
        req = set(t.get("expected_required") or [])
        if not req:
            continue
        proc = subprocess.run(
            [args.bin, "recommend", t["prompt"], "--format", "json",
             "--max", str(args.max), "--root", args.root],
            capture_output=True, text=True, timeout=120,
        )
        try:
            ranked = [x["skill"]["name"] for x in json.loads(proc.stdout)]
        except json.JSONDecodeError:
            ranked = []
        rows.append({
            "id": t["id"], "required": sorted(req), "ranked": ranked,
            "hit3": bool(req & set(ranked[:3])),
            "hit5": bool(req & set(ranked[:5])),
            "hit_all": bool(req & set(ranked)),
            "ranks": {sk: (ranked.index(sk) + 1 if sk in ranked else None)
                      for sk in req},
        })

    n = len(rows)
    h3 = sum(r["hit3"] for r in rows)
    h5 = sum(r["hit5"] for r in rows)
    hall = sum(r["hit_all"] for r in rows)
    out = {
        "label": args.label, "root": args.root, "bin": args.bin,
        "n": n, "required_recall_at3": h3 / n if n else None,
        "required_recall_at5": h5 / n if n else None,
        "required_recall_at_max": hall / n if n else None,
        "hits_at3": h3, "hits_at5": h5, "hits_at_max": hall,
        "per_task": rows,
    }
    print(json.dumps({k: v for k, v in out.items() if k != "per_task"}, indent=2))
    dst = HERE / f"bench-recall-{args.label or 'run'}.json"
    dst.write_text(json.dumps(out, indent=2))
    print(f"detail: {dst}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
