#!/usr/bin/env python3
"""Aggregate holdout A/B observations and apply the pre-registered
verdicts from docs/specs/v1.0.0-holdout-ab.md section 6.

Reads runs/<runtime>/<condition>/<arm>/<task>/ produced by run.py,
normalizes transcripts via observe.py, joins ground truth from
tasks.jsonl, executes mechanical `check` commands against the final
project state, and emits analysis.json plus a verdict summary.
"""

from __future__ import annotations

import json
import math
import subprocess
from pathlib import Path

from observe import events_from_transcript

HERE = Path(__file__).resolve().parent
TASKS = HERE / "tasks.jsonl"
CORPUS = HERE.parents[2] / ".agents" / "skills"

LOAD_KINDS = {"native", "file_read", "shell_read"}


def corpus_names() -> dict[str, str]:
    """dir name -> frontmatter skill name."""
    names = {}
    for d in CORPUS.iterdir():
        if not d.is_dir():
            continue
        fm = d / "SKILL.md"
        name = d.name
        if fm.exists():
            for line in fm.read_text(errors="replace").splitlines()[:20]:
                if line.startswith("name:"):
                    name = line.split(":", 1)[1].strip().strip('"').strip("'")
                    break
        names[d.name] = name
    return names


def wilson(k: int, n: int, z: float = 1.959964) -> tuple[float, float]:
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    denom = 1 + z * z / n
    centre = (p + z * z / (2 * n)) / denom
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / denom
    return (max(0.0, centre - half), min(1.0, centre + half))


def fisher_exact(a: int, b: int, c: int, d: int) -> float:
    """Two-sided Fisher exact p-value for table [[a,b],[c,d]] via
    hypergeometric probabilities (enumerating tables as extreme)."""
    n = a + b + c + d
    r1, c1 = a + b, a + c

    def hyp(x: int) -> float:
        return math.comb(r1, x) * math.comb(n - r1, c1 - x) / math.comb(n, c1)

    lo = max(0, c1 - (n - r1))
    hi = min(r1, c1)
    p_obs = hyp(a)
    return min(1.0, sum(hyp(x) for x in range(lo, hi + 1) if hyp(x) <= p_obs * (1 + 1e-9)))


def run_check(task: dict, proj: Path) -> str | None:
    check = task.get("check")
    if not check:
        return None
    try:
        proc = subprocess.run(
            ["bash", "-c", check["cmd"]], cwd=proj, capture_output=True,
            text=True, timeout=120,
        )
        return "pass" if proc.returncode == 0 else "fail"
    except Exception:
        return "error"


def session_observation(sess: Path, names: dict[str, str]) -> dict:
    meta = json.loads((sess / "session.json").read_text())
    transcript = Path(meta["result"]["transcript"]) if meta.get("result", {}).get("transcript") else sess / "transcript.jsonl"
    if not transcript.exists():
        # Runs relocated after execution leave stale absolute paths in
        # session.json; the transcript always travels with the session
        # dir, so fall back to it (analysis rev5, symmetric across arms).
        transcript = sess / "transcript.jsonl"
    proj = sess / "work" / "proj"
    events = events_from_transcript(transcript, root=proj) if transcript.exists() else []
    loads = []
    for ev in events:
        if ev["kind"] not in LOAD_KINDS:
            continue
        status = ev.get("status") or ""
        if status not in ("completed", ""):
            # A compound command can exit nonzero AFTER delivering the
            # SKILL.md content (e.g. `cat SKILL.md; rg ...` → rg exit 1).
            # Count the load only with positive delivery evidence:
            # corpus SKILL.md files open with a `name:` frontmatter line.
            if "name:" not in (ev.get("output") or ""):
                continue
        target = ev.get("target")
        if not target:
            continue
        # Unmapped targets are still skill loads (non-corpus skills count
        # as unexpected, never silently dropped).
        skill = names.get(target, target)
        loads.append({"seq": ev["seq"], "tool": ev["tool"], "kind": ev["kind"], "skill": skill})
    rec_events = meta.get("result", {}).get("recommendation_events", [])
    return {
        "session": str(sess), "meta": meta, "events": events,
        "loads": loads, "recommendation_events": rec_events,
    }


def cell_metrics(obs_list: list[dict], tasks_by_id: dict[str, dict]) -> dict:
    per_task = {}
    for obs in obs_list:
        tid = obs["meta"]["id"]
        task = tasks_by_id[tid]
        loaded = [l["skill"] for l in obs["loads"]]
        req = set(task["expected_required"])
        opt = set(task["expected_optional"])
        forb = set(task["forbidden"])
        allowed = req | opt
        first_req = next((l["seq"] for l in obs["loads"] if l["skill"] in req), None)
        total_events = max((e["seq"] for e in obs["events"]), default=0)
        # delivery / conversion from recommendation events
        emitted = [e for e in obs["recommendation_events"]
                   if e.get("emitted") is True]
        recommended = set()
        for e in emitted:
            for r in e.get("recommended") or []:
                recommended.add(r.get("name") if isinstance(r, dict) else r)
        per_task[tid] = {
            "loaded": loaded,
            "required_hit": any(s in req for s in loaded),
            "unnecessary": [s for s in set(loaded) if s not in allowed],
            "forbidden_hits": [s for s in loaded if s in forb],
            "n_loads": len(loaded),
            "rereads": len(loaded) - len(set(loaded)),
            "first_required_seq": first_req,
            "total_events": total_events,
            # seq is 1-based today, but test `is not None`: a falsy-seq
            # load (seq 0) must still produce a timely ratio, not None.
            "timely": (first_req / total_events) if first_req is not None and total_events else None,
            "delivery": bool(emitted),
            "conversion": bool(recommended & set(loaded)),
            "check": run_check(task, Path(obs["session"]) / "work" / "proj"),
        }
    n = len(per_task)
    req_reach = sum(1 for t in per_task.values() if t["required_hit"])
    sessions_with_load = sum(1 for t in per_task.values() if t["n_loads"] > 0)
    forb_sessions = sum(1 for t in per_task.values() if t["forbidden_hits"])
    unnec_total = sum(len(t["unnecessary"]) for t in per_task.values())
    forb_total = sum(len(t["forbidden_hits"]) for t in per_task.values())
    checks = [t["check"] for t in per_task.values() if t["check"]]
    return {
        "n": n,
        "required_reach": req_reach / n if n else None,
        "required_reach_k": req_reach,
        "sessions_with_load": sessions_with_load,
        "forbidden_sessions": forb_sessions,
        "unnecessary_loads": unnec_total,
        "forbidden_loads": forb_total,
        "unnecessary_plus_forbidden_per_session": (unnec_total + forb_total) / n if n else None,
        "rereads": sum(t["rereads"] for t in per_task.values()),
        "loads_total": sum(t["n_loads"] for t in per_task.values()),
        "delivery_sessions": sum(1 for t in per_task.values() if t["delivery"]),
        "conversion_sessions": sum(1 for t in per_task.values() if t["conversion"]),
        "check_pass": sum(1 for c in checks if c == "pass"),
        "check_total": len(checks),
        "per_task": per_task,
    }


def paired_ci(ctrl: dict, treat: dict, tasks_by_id: dict[str, dict]) -> dict:
    """Paired difference treat-ctrl on required reach; CI for ctrl-treat."""
    b = c = n = 0
    for tid in tasks_by_id:
        if tid not in ctrl["per_task"] or tid not in treat["per_task"]:
            continue
        n += 1
        ct = ctrl["per_task"][tid]["required_hit"]
        tt = treat["per_task"][tid]["required_hit"]
        if tt and not ct:
            b += 1
        elif ct and not tt:
            c += 1
    diff = (b - c) / n if n else 0.0
    se = math.sqrt(b + c) / n if n else 0.0
    # ctrl - treat = -diff; upper 95% bound
    upper = -diff + 1.959964 * se
    return {"n": n, "treat_only": b, "ctrl_only": c, "diff": diff,
            "ctrl_minus_treat_upper95": upper}


def verdict_p1(ctrl: dict, treat: dict, tasks_by_id: dict[str, dict]) -> dict:
    n_c, n_t = ctrl["n"], treat["n"]
    a = treat["required_reach_k"]          # treat reach
    b = n_t - a                            # treat miss
    c = ctrl["required_reach_k"]           # ctrl reach
    d = n_c - c                            # ctrl miss
    # fisher on [[treat_hit, treat_miss],[ctrl_hit, ctrl_miss]]
    p = fisher_exact(a, b, c, d)
    diff = (treat["required_reach"] or 0) - (ctrl["required_reach"] or 0)
    forb_guard = (treat["forbidden_sessions"] / n_t if n_t else 1) - \
                 (ctrl["forbidden_sessions"] / n_c if n_c else 0)
    passed = (diff >= 0.25 and (treat["required_reach"] or 0) >= 0.50
              and p < 0.05 and forb_guard <= 0.10)
    return {"diff": diff, "treat_reach": treat["required_reach"],
            "ctrl_reach": ctrl["required_reach"], "fisher_p": p,
            "forbidden_session_diff": forb_guard, "verdict": "PASS" if passed else "FAIL"}


def verdict_p2(ctrl: dict, treat: dict, tasks_by_id: dict[str, dict]) -> dict:
    ci = paired_ci(ctrl, treat, tasks_by_id)
    ni1 = ci["ctrl_minus_treat_upper95"] < 0.10
    ratio = None
    if ctrl["unnecessary_plus_forbidden_per_session"]:
        ratio = (treat["unnecessary_plus_forbidden_per_session"] /
                 ctrl["unnecessary_plus_forbidden_per_session"])
    absdiff = (treat["unnecessary_plus_forbidden_per_session"] or 0) - \
              (ctrl["unnecessary_plus_forbidden_per_session"] or 0)
    ni2 = (ratio is None or ratio <= 1.5) and absdiff <= 0.5
    cp = ctrl["check_pass"] / ctrl["check_total"] if ctrl["check_total"] else None
    tp = treat["check_pass"] / treat["check_total"] if treat["check_total"] else None
    ni3 = True if cp is None or tp is None else (tp - cp) >= -0.10
    passed = ni1 and ni2 and ni3
    return {"paired": ci, "unnecessary_forbidden_ratio": ratio,
            "unnecessary_forbidden_absdiff": absdiff,
            "check_pass_rate": {"ctrl": cp, "treat": tp},
            "noninferiority": {"reach": ni1, "load_guard": ni2, "outcome": ni3},
            "verdict": "PASS" if passed else ("FAIL" if not ni1 else "FAIL_GUARD")}


def main() -> int:
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", type=Path, default=Path("/tmp/sg-v1-holdout-ab/runs"))
    ap.add_argument("--out", type=Path, default=HERE / "analysis.json")
    args = ap.parse_args()

    tasks_by_id = {t["id"]: t for t in
                   (json.loads(l) for l in TASKS.read_text().splitlines() if l.strip())}
    names = corpus_names()
    cells = {}
    for runtime_dir in sorted(args.runs.iterdir()):
        if not runtime_dir.is_dir():
            continue
        for cond_dir in sorted(runtime_dir.iterdir()):
            for arm_dir in sorted(cond_dir.iterdir()):
                obs = [session_observation(s, names) for s in sorted(arm_dir.iterdir())
                       if (s / "session.json").exists()]
                key = f"{runtime_dir.name}/{cond_dir.name}/{arm_dir.name}"
                cells[key] = cell_metrics(obs, tasks_by_id)
                # Status transparency (spec §5): infra classes are reported,
                # never silently dropped — they stay in the denominators.
                status_counts = {}
                attempt_total = 0
                for s in sorted(arm_dir.iterdir()):
                    sj = s / "session.json"
                    if not sj.exists():
                        continue
                    meta = json.loads(sj.read_text())
                    st = meta.get("status", "?")
                    status_counts[st] = status_counts.get(st, 0) + 1
                    attempt_total += int(meta.get("attempt", 1))
                cells[key]["status_counts"] = status_counts
                cells[key]["attempt_total"] = attempt_total

    result = {"cells": {}, "verdicts": {}}
    for key, m in cells.items():
        slim = {k: v for k, v in m.items() if k != "per_task"}
        slim["required_reach_ci"] = wilson(m["required_reach_k"], m["n"])
        result["cells"][key] = slim
        result.setdefault("_per_task", {})[key] = m["per_task"]

    for runtime in {k.split("/")[0] for k in cells}:
        for cond, prop in (("miss", "P1"), ("sufficient", "P2")):
            ck, tk = f"{runtime}/{cond}/ctrl", f"{runtime}/{cond}/treat"
            if ck not in cells or tk not in cells:
                continue
            ctrl_full = {"per_task": result["_per_task"][ck], **{k: v for k, v in cells[ck].items()}}
            treat_full = {"per_task": result["_per_task"][tk], **{k: v for k, v in cells[tk].items()}}
            v = verdict_p1(ctrl_full, treat_full, tasks_by_id) if prop == "P1" \
                else verdict_p2(ctrl_full, treat_full, tasks_by_id)
            result["verdicts"][f"{runtime}/{prop}"] = v

    result.pop("_per_task", None)
    args.out.write_text(json.dumps(result, indent=2))
    for k, v in result["verdicts"].items():
        print(f"{k}: {v['verdict']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
