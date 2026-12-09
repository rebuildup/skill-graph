#!/usr/bin/env python3
"""Pre-registered holdout A/B runner (docs/specs/versions/v1.0.0-holdout-ab.md).

Runs one experiment cell at a time: runtime x condition x arm x task.
Each session gets a fresh project copy, isolated state dirs, and its own
event log. Only the shipped adapter/plugin path is the intervention.
"""

from __future__ import annotations

import argparse
import json
import os
import re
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
PLUGIN_DIR = Path("/tmp/sg-v1-holdout-ab/plugin-opencode")
DEFAULT_BIN = REPO / "target" / "release" / "skill-graph"
DEFAULT_MODEL = "opencode-go/hy4-flash-free"
CODEX_MODEL = "gpt-6.2-sol"
CODEX_AUTH = Path.home() / ".codex" / "auth.json"
# Codex syncs ~90MB of curated plugins into every fresh CODEX_HOME.
# Share one cache across sessions via symlink (content is identical
# provider payload, not experiment state).
CODEX_PLUGINS_SHARED = Path("/tmp/sg-v1-holdout-ab/codex-plugins-shared")

# Provider capacity abort signature (spec §5 revision 2026-11-30): the
# transcript shows a quota/rate-limit failure AND the session produced
# no completed model work — an infrastructure abort, not a product
# trial. Sessions where the model worked before the provider failure
# stay `error` failures.
QUOTA_RE = re.compile(r"usage limit|rate limit|try again at|quota", re.I)


def model_worked(runtime: str, transcript_text: str) -> bool:
    """True when the transcript contains completed model work.

    codex: any `item.completed` whose item type is not `error`.
    opencode: any `tool_use` part record. Unknown runtimes answer True
    (conservative: classify as failure, never retry).
    """
    if runtime == "codex":
        for line in transcript_text.splitlines():
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                continue
            if rec.get("type") == "item.completed":
                item = rec.get("item") or {}
                if item.get("type") != "error":
                    return True
        return False
    if runtime == "opencode":
        return '"type":"tool_use"' in transcript_text
    return True


def classify_failure(runtime: str, sess: Path) -> str:
    transcript = sess / "transcript.jsonl"
    text = transcript.read_text(errors="replace") if transcript.exists() else ""
    if QUOTA_RE.search(text) and not model_worked(runtime, text):
        return "quota_abort"
    return "error"


# Statuses that end a task×arm cell: `ok` succeeded, `error` means the
# model ran and failed (spec §5: recorded failure, no retry). Infra
# classes (`infra_error`, `timeout`, `quota_abort`) get the single
# allowed retry.
FINAL_STATUSES = {"ok", "error"}


def preserve_attempt(sess: Path, attempt: int) -> None:
    """Move the failed attempt's artifacts aside before a retry so both
    attempts remain on disk (spec §5: 全試行を報告)."""
    for name in ("session.json", "transcript.jsonl", "stderr.log",
                 "events.jsonl", "adapter-enable.log"):
        src = sess / name
        if src.exists():
            src.rename(sess / f"{name}.a{attempt}")


def load_tasks(only: str | None) -> list[dict]:
    tasks = [json.loads(line) for line in TASKS.read_text().splitlines() if line.strip()]
    if only == "all":
        return tasks
    wanted = set(only.split(",")) if only else set()
    return [t for t in tasks if t["id"] in wanted] if wanted else tasks


OPENCODE_GLOBAL_CONFIG = Path.home() / ".config" / "opencode" / "opencode.json"
GLOBAL_CONFIG_BAK = OPENCODE_GLOBAL_CONFIG.with_suffix(".json.exp-bak")


def stage_project(dst: Path, condition: str) -> None:
    """Fresh template copy + corpus placement for the condition.

    The project is git-initialized so agent git commands resolve to the
    disposable repo, never to the skill-graph checkout that contains the
    experiment runner."""
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(TEMPLATE, dst, ignore=shutil.ignore_patterns(".pytest_cache", "__pycache__", ".git"))
    target = dst / "skills" if condition == "miss" else dst / ".agents" / "skills"
    target.parent.mkdir(parents=True, exist_ok=True)
    for skill in CORPUS.iterdir():
        if skill.is_dir():
            shutil.copytree(skill, target / skill.name)
    subprocess.run(["git", "init", "-q"], cwd=dst, check=True)
    subprocess.run(["git", "add", "-A"], cwd=dst, check=True)
    subprocess.run(
        ["git", "-c", "user.email=exp@local", "-c", "user.name=exp",
         "commit", "-qm", "template"], cwd=dst, check=True,
    )


def session_env(base: Path, runtime: str, arm: str, bin_path: Path,
                corpus_root: Path | None = None) -> dict[str, str]:
    """Per-session environment. Only the shipped-path vars differ by arm.

    OpenCode auth/provider state lives under the real data dir, so we
    isolate XDG_CONFIG_HOME (which carries the user's global opencode
    config incl. any skill-graph plugin) but keep HOME/XDG_DATA_HOME.
    SKILL_GRAPH_ROOTS pins discovery to the experiment corpus so host
    skills cannot leak into recommendations.
    """
    env = dict(os.environ)
    xdg_config = base / "home" / "xdg_config_home"
    xdg_config.mkdir(parents=True, exist_ok=True)
    env["XDG_CONFIG_HOME"] = str(xdg_config)
    if runtime == "codex":
        # Isolated CODEX_HOME: only auth.json is copied so ChatGPT login
        # works while user config.toml (MCP servers, model defaults,
        # project trust) cannot leak into either arm.
        codex_home = base / "home" / "codex_home"
        codex_home.mkdir(parents=True, exist_ok=True)
        # The copied auth.json holds the real ChatGPT login credentials.
        # The run tree lives under a shared temporary directory, so the
        # default umask would leave it readable by other local users:
        # restrict the directory and the file (#546).
        os.chmod(codex_home, 0o700)
        if CODEX_AUTH.exists():
            shutil.copyfile(CODEX_AUTH, codex_home / "auth.json")
            os.chmod(codex_home / "auth.json", 0o600)
        plugins = codex_home / "plugins"
        if not plugins.exists() and not plugins.is_symlink():
            CODEX_PLUGINS_SHARED.mkdir(parents=True, exist_ok=True)
            plugins.symlink_to(CODEX_PLUGINS_SHARED, target_is_directory=True)
        env["CODEX_HOME"] = str(codex_home)
    env["SKILL_GRAPH_EVENT_LOG"] = str(base / "events.jsonl")
    if arm == "treat":
        env["SKILL_GRAPH_BIN"] = str(bin_path)
        if corpus_root is not None:
            env["SKILL_GRAPH_ROOTS"] = str(corpus_root)
    else:
        for var in ("SKILL_GRAPH_BIN", "SKILL_GRAPH_ROOTS", "SKILL_GRAPH_INJECT_PATHS",
                    "SKILL_GRAPH_HOOK_NOSTATE", "SKILL_GRAPH_DEBUG"):
            env.pop(var, None)
    return env


def materialize_plugin() -> str:
    """opencode accepts plugin specs as DIRECTORIES, not single files
    ("configured plugin path must be a directory"). Materialize the
    shipped plugin source as <dir>/index.ts — identical content to the
    npm package payload verified by check-opencode-plugin-sync.sh."""
    PLUGIN_DIR.mkdir(parents=True, exist_ok=True)
    index = PLUGIN_DIR / "index.ts"
    if not index.exists() or index.read_bytes() != PLUGIN_SRC.read_bytes():
        shutil.copyfile(PLUGIN_SRC, index)
    return f"file://{PLUGIN_DIR}"


def read_event_log(path: Path) -> list[dict]:
    """Tolerant events.jsonl parser.

    Concurrent hook processes can tear a line (observed: two JSON
    objects concatenated without a newline). raw_decode extracts every
    complete object; unparseable fragments are skipped — event telemetry
    must never invalidate an otherwise successful session.
    """
    if not path.exists():
        return []
    text = path.read_text(errors="replace")
    dec = json.JSONDecoder()
    out = []
    i = 0
    while i < len(text):
        while i < len(text) and text[i] not in "{[":
            i += 1
        if i >= len(text):
            break
        try:
            obj, end = dec.raw_decode(text, i)
            if isinstance(obj, dict):
                out.append(obj)
            i = end
        except json.JSONDecodeError:
            i += 1
    return out


def run_opencode(task: dict, work: Path, sess: Path, env: dict[str, str],
                 model: str, arm: str) -> dict:
    proj = work / "proj"
    if arm == "treat":
        (proj / "opencode.json").write_text(json.dumps(
            {"plugins": [materialize_plugin()]}, indent=2))
    started = time.time()
    proc = subprocess.run(
        ["opencode", "run", "--standalone", "--format", "json",
         task["prompt"], "--model", model],
        cwd=proj, env=env, capture_output=True, text=True, timeout=900,
        stdin=subprocess.DEVNULL,
    )
    elapsed = time.time() - started
    transcript = sess / "transcript.jsonl"
    transcript.write_text(proc.stdout)
    (sess / "stderr.log").write_text(proc.stderr)
    events = sess / "events.jsonl"
    rec_events = read_event_log(events)
    return {
        "exit_code": proc.returncode,
        "elapsed_s": round(elapsed, 2),
        "transcript": str(transcript),
        "recommendation_events": rec_events,
    }


def run_codex(task: dict, work: Path, sess: Path, env: dict[str, str],
              model: str, arm: str, bin_path: Path) -> dict:
    proj = work / "proj"
    if arm == "treat":
        # Shipped path: project-scope adapter hooks (.codex/hooks.json).
        proc = subprocess.run(
            [str(bin_path), "adapter", "enable", "codex", "--project",
             "--bin", str(bin_path)],
            cwd=proj, env=env, capture_output=True, text=True, check=True,
        )
        (sess / "adapter-enable.log").write_text(proc.stdout + proc.stderr)
    started = time.time()
    proc = subprocess.run(
        ["codex", "exec", "--json", "--skip-git-repo-check",
         "--trust", "--dangerously-bypass-hook-trust",
         "-m", model, "-s", "workspace-write", task["prompt"]],
        cwd=proj, env=env, capture_output=True, text=True, timeout=900,
        stdin=subprocess.DEVNULL,
    )
    elapsed = time.time() - started
    transcript = sess / "transcript.jsonl"
    transcript.write_text(proc.stdout)
    (sess / "stderr.log").write_text(proc.stderr)
    events = sess / "events.jsonl"
    rec_events = read_event_log(events)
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
        # Resume support: a session in a FINAL status is not re-run.
        # Infra classes (infra_error/timeout/quota_abort) get the single
        # spec-allowed retry; the failed attempt's artifacts are moved
        # aside with an .a<N> suffix so both attempts stay on disk.
        prior = sess / "session.json"
        attempt = 0
        if prior.exists():
            try:
                prev = json.loads(prior.read_text())
                prev_status = prev.get("status")
                attempt = int(prev.get("attempt", 1))
                if prev_status in FINAL_STATUSES or attempt >= 2:
                    if prev_status in FINAL_STATUSES:
                        print(f"[{runtime}/{condition}/{arm}] {task['id']}: skip (final {prev_status})", flush=True)
                    else:
                        print(f"[{runtime}/{condition}/{arm}] {task['id']}: skip (retry exhausted)", flush=True)
                    continue
            except Exception:
                pass
        sess.mkdir(parents=True, exist_ok=True)
        preserve_attempt(sess, attempt)
        work = sess / "work"
        stage_project(work / "proj", condition)
        corpus_root = (work / "proj" / "skills" if condition == "miss"
                       else work / "proj" / ".agents" / "skills")
        env = session_env(sess, runtime, arm, bin_path, corpus_root)
        eff_model = model if model != DEFAULT_MODEL or runtime != "codex" else CODEX_MODEL
        meta = {
            "id": task["id"], "runtime": runtime, "condition": condition,
            "arm": arm, "model": eff_model, "bin": str(bin_path),
            "attempt": attempt + 1,
            "started_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        }
        try:
            if runtime == "opencode":
                result = run_opencode(task, work, sess, env, model, arm)
            elif runtime == "codex":
                result = run_codex(task, work, sess, env, eff_model, arm, bin_path)
            else:
                raise NotImplementedError(f"runtime {runtime} not implemented")
            meta["result"] = result
            if result["exit_code"] == 0:
                meta["status"] = "ok"
            else:
                meta["status"] = classify_failure(runtime, sess)
        except subprocess.TimeoutExpired:
            meta["status"] = "timeout"
            meta["result"] = {"elapsed_s": 900}
        except Exception as exc:  # noqa: BLE001 - record and continue
            meta["status"] = "infra_error"
            meta["error"] = str(exc)
        (sess / "session.json").write_text(json.dumps(meta, indent=2))
        print(f"[{runtime}/{condition}/{arm}] {task['id']}: {meta['status']}", flush=True)


def neutralize_global_config() -> bool:
    """Move the user-global opencode config aside for the experiment.

    opencode always loads ~/.config/opencode/opencode.json (the path is
    derived from the OS user database, not $HOME/XDG), and on this host
    it contains the installed skill-graph plugin + MCP server. Both arms
    must run without it or ctrl is contaminated and treat gets a second
    plugin instance. Restored by restore_global_config().
    """
    if GLOBAL_CONFIG_BAK.exists():
        # A previous run was interrupted; restore before proceeding.
        OPENCODE_GLOBAL_CONFIG.write_bytes(GLOBAL_CONFIG_BAK.read_bytes())
        GLOBAL_CONFIG_BAK.unlink()
    if not OPENCODE_GLOBAL_CONFIG.exists():
        return False
    OPENCODE_GLOBAL_CONFIG.rename(GLOBAL_CONFIG_BAK)
    return True


def restore_global_config() -> None:
    if GLOBAL_CONFIG_BAK.exists():
        GLOBAL_CONFIG_BAK.rename(OPENCODE_GLOBAL_CONFIG)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--runtime", default="opencode", choices=["opencode", "codex", "claude-code"])
    ap.add_argument("--condition", required=True, choices=["miss", "sufficient"])
    ap.add_argument("--arm", required=True, choices=["ctrl", "treat"])
    ap.add_argument("--tasks", default="all", help="all or comma-separated ids")
    ap.add_argument("--out", type=Path,
                    default=Path("/tmp/sg-v1-holdout-ab/runs"),
                    help="session output dir; MUST be outside the repo so "
                         "project discovery cannot see the skill-graph tree")
    ap.add_argument("--bin", type=Path, default=DEFAULT_BIN)
    ap.add_argument("--model", default=DEFAULT_MODEL)
    ap.add_argument("--keep-global-config", action="store_true",
                    help="do not neutralize ~/.config/opencode/opencode.json "
                         "(only for smoke tests; invalidates ctrl purity)")
    args = ap.parse_args()
    moved = False
    if args.runtime == "opencode" and not args.keep_global_config:
        moved = neutralize_global_config()
    try:
        tasks = load_tasks(args.tasks)
        run_cell(args.runtime, args.condition, args.arm, tasks, args.out, args.bin, args.model)
    finally:
        if moved:
            restore_global_config()
    return 0


if __name__ == "__main__":
    sys.exit(main())
