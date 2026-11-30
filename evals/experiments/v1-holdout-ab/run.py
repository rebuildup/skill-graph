#!/usr/bin/env python3
"""Pre-registered holdout A/B runner (docs/specs/v1.0.0-holdout-ab.md).

Runs one experiment cell at a time: runtime x condition x arm x task.
Each session gets a fresh project copy, isolated state dirs, and its own
event log. Only the shipped adapter/plugin path is the intervention.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
TEMPLATE = HERE / "template-project"
TASKS = HERE / "tasks.jsonl"
CORPUS = REPO / ".agents" / "skills"
PLUGIN_SRC = REPO / "src" / "assets" / "opencode-plugin.ts"
DEFAULT_BIN = REPO / "target" / "release" / "skill-graph"
DEFAULT_MODEL = "opencode-go/hy4-flash-free"


def load_tasks(only: str | None) -> list[dict]:
    tasks = [json.loads(line) for line in TASKS.read_text().splitlines() if line.strip()]
    if only == "all":
        return tasks
    wanted = set(only.split(",")) if only else set()
    return [t for t in tasks if t["id"] in wanted] if wanted else tasks


def stage_project(dst: Path, condition: str) -> None:
    """Fresh template copy + corpus placement for the condition."""
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(TEMPLATE, dst, ignore=shutil.ignore_patterns(".pytest_cache", "__pycache__"))
    target = dst / ("skills" if condition == "miss" else ".agents" / "skills")
    target.parent.mkdir(parents=True, exist_ok=True)
    for skill in CORPUS.iterdir():
        if skill.is_dir():
            shutil.copytree(skill, target / skill.name)


def session_env(base: Path, runtime: str, arm: str, bin_path: Path) -> dict[str, str]:
    """Isolated per-session environment. Treat adds only shipped-path vars."""
    env = dict(os.environ)
    for var in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"):
        env[var] = str(base / "home" / var.lower())
    for d in ("config", "data", "state", "cache"):
        (base / "home" / f"xdg_{d}_home").mkdir(parents=True, exist_ok=True)
    (base / "home").mkdir(parents=True, exist_ok=True)
    env["SKILL_GRAPH_EVENT_LOG"] = str(base / "events.jsonl")
    if arm == "treat":
        env["SKILL_GRAPH_BIN"] = str(bin_path)
    else:
        for var in ("SKILL_GRAPH_BIN", "SKILL_GRAPH_ROOTS", "SKILL_GRAPH_INJECT_PATHS",
                    "SKILL_GRAPH_HOOK_NOSTATE", "SKILL_GRAPH_DEBUG"):
            env.pop(var, None)
    return env


def run_opencode(task: dict, work: Path, sess: Path, env: dict[str, str],
                 model: str, arm: str) -> dict:
    proj = work / "proj"
    if arm == "treat":
        (proj / "opencode.json").write_text(json.dumps(
            {"plugins": [f"file://{PLUGIN_SRC}"]}, indent=2))
    started = time.time()
    proc = subprocess.run(
        ["opencode", "run", "--format", "json", task["prompt"], "--model", model],
        cwd=proj, env=env, capture_output=True, text=True, timeout=900,
    )
    elapsed = time.time() - started
    transcript = sess / "transcript.jsonl"
    transcript.write_text(proc.stdout)
    (sess / "stderr.log").write_text(proc.stderr)
    events = sess / "events.jsonl"
    rec_events = []
    if events.exists():
        rec_events = [json.loads(l) for l in events.read_text().splitlines() if l.strip()]
    return {
        "exit_code": proc.returncode,
        "elapsed_s": round(elapsed, 2),
        "transcript": str(transcript),
        "recommendation_events": rec_events,
    }


def run_cell(runtime: str, condition: str, arm: str, tasks: list[dict],
             out: Path, bin_path: Path, model: str) -> None:
    for task in tasks:
        sess = out / runtime / condition / arm / task["id"]
        work = sess / "work"
        sess.mkdir(parents=True, exist_ok=True)
        stage_project(work / "proj", condition)
        env = session_env(sess, runtime, arm, bin_path)
        meta = {
            "id": task["id"], "runtime": runtime, "condition": condition,
            "arm": arm, "model": model, "bin": str(bin_path),
            "started_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        }
        try:
            if runtime == "opencode":
                result = run_opencode(task, work, sess, env, model, arm)
            else:
                raise NotImplementedError(f"runtime {runtime} not implemented")
            meta["result"] = result
            meta["status"] = "ok" if result["exit_code"] == 0 else "error"
        except subprocess.TimeoutExpired:
            meta["status"] = "timeout"
            meta["result"] = {"elapsed_s": 900}
        except Exception as exc:  # noqa: BLE001 - record and continue
            meta["status"] = "infra_error"
            meta["error"] = str(exc)
        (sess / "session.json").write_text(json.dumps(meta, indent=2))
        print(f"[{runtime}/{condition}/{arm}] {task['id']}: {meta['status']}", flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--runtime", default="opencode", choices=["opencode", "codex", "claude-code"])
    ap.add_argument("--condition", required=True, choices=["miss", "sufficient"])
    ap.add_argument("--arm", required=True, choices=["ctrl", "treat"])
    ap.add_argument("--tasks", default="all", help="all or comma-separated ids")
    ap.add_argument("--out", type=Path, default=HERE / "runs")
    ap.add_argument("--bin", type=Path, default=DEFAULT_BIN)
    ap.add_argument("--model", default=DEFAULT_MODEL)
    args = ap.parse_args()
    tasks = load_tasks(args.tasks)
    run_cell(args.runtime, args.condition, args.arm, tasks, args.out, args.bin, args.model)
    return 0


if __name__ == "__main__":
    sys.exit(main())
