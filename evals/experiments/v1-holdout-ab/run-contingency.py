#!/usr/bin/env python3
"""§8.3 contingency runner — identical to run.py except it loads
tasks-contingency-ab161-240.jsonl instead of tasks.jsonl.

Invoke ONLY when the pre-registered trigger fires: a runtime's rev4
P2 (sufficient) ni1 `ctrl_minus_treat_upper95` lands in [0.10, 0.15).
Then run both arms for that runtime's sufficient condition, e.g.:

  python3 run-contingency.py --runtime codex --condition sufficient \
      --arm ctrl --tasks all --out <runs-dir> --bin <frozen-bin> \
      --model gpt-6.2-sol

Sessions land in <out>/<runtime>/sufficient/<arm>/ab-161..240 — the
same layout analyze.py aggregates, so the cell becomes T=160 with no
analyzer change. sweep-rev4.py's unfinished-task scan reads
tasks.jsonl only, so it will not double-launch these tasks; coordinate
manually if other cells are still running (MAX_CELLS is sweep's own
launch limit and does not see this process).
"""
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import run  # noqa: E402

run.TASKS = HERE / "tasks-contingency-ab161-240.jsonl"

if __name__ == "__main__":
    sys.exit(run.main())
