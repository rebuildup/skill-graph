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
# Agent Router route shared by the OpenCode and Claude Code cells.
# ModelScope International is the fixed free model for this revision
# (config/agents.toml providers.modelscope; live E2E 2026-11-18). Codex
# keeps its own model below.
DEFAULT_ROUTE = "modelscope"
DEFAULT_MODEL = "Qwen/Qwen3.8-27B"
CODEX_MODEL = "gpt-6.2-sol"
AGENT_BIN = Path(os.environ.get("AGENT_BIN", Path.home() / ".local" / "bin" / "agent"))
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
QUOTA_RE = re.compile(
    r"usage limit|rate limit|rate_limit|try again at|quota|too many requests|"
    r"insufficient_quota|insufficient credits|free usage limit|"
    r"provider\.free-limit|FreeUsageLimitError|free-models-per-day",
    re.I,
)

# claude-code emits provider failures as assistant text records
# ("API Error: ...", "Request rejected (429) ..."); those are not
# completed model work for the quota_abort classification.
API_ERROR_TEXT_RE = re.compile(
    r"API Error:|Request rejected \(|Rate limit exceeded|rate limit exceeded",
    re.I,
)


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
        for line in transcript_text.splitlines():
            if '"type":"step_finish"' in line or '"type":"tool_use"' in line \
                    or '"type":"text"' in line:
                return True
        return False
    if runtime == "claude-code":
        for line in transcript_text.splitlines():
            try:
                rec = json.loads(line)
            except json.JSONDecodeError:
                continue
            if rec.get("type") == "assistant":
                content = (rec.get("message") or {}).get("content") or []
                for block in content:
                    if not isinstance(block, dict):
                        continue
                    if block.get("type") == "tool_use":
                        return True
                    text = block.get("text")
                    if block.get("type") == "text" and isinstance(text, str) \
                            and text.strip() and not API_ERROR_TEXT_RE.search(text):
                        return True
            elif rec.get("type") == "result" and rec.get("subtype") == "success" \
                    and not rec.get("is_error"):
                return True
        return False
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
        if not src.exists():
            continue
        dst = sess / f"{name}.a{attempt}"
        n = attempt
        while dst.exists():
            n += 1
            dst = sess / f"{name}.a{n}"
        src.rename(dst)


def load_tasks(only: str | None) -> list[dict]:
    tasks = [json.loads(line) for line in TASKS.read_text().splitlines() if line.strip()]
    if only == "all":
        return tasks
    wanted = set(only.split(",")) if only else set()
    return [t for t in tasks if t["id"] in wanted] if wanted else tasks


OPENCODE_GLOBAL_CONFIG = Path.home() / ".config" / "opencode" / "opencode.json"
GLOBAL_CONFIG_BAK = OPENCODE_GLOBAL_CONFIG.with_suffix(".json.exp-bak")


def stage_project(dst: Path, condition: str, runtime: str = "opencode") -> None:
    """Fresh template copy + corpus placement for the condition.

    The project is git-initialized so agent git commands resolve to the
    disposable repo, never to the skill-graph checkout that contains the
    experiment runner. SUFFICIENT uses each runtime's native skill
    surface: OpenCode/Codex read `.agents/skills`; Claude Code reads
    `.claude/skills` (verified against `claude --help` setting sources and
    the adapter's project hook path)."""
    if dst.exists():
        shutil.rmtree(dst)
    shutil.copytree(TEMPLATE, dst, ignore=shutil.ignore_patterns(".pytest_cache", "__pycache__", ".git"))
    if condition == "miss":
        target = dst / "skills"
    elif runtime == "claude-code":
        target = dst / ".claude" / "skills"
    else:
        target = dst / ".agents" / "skills"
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
        if CODEX_AUTH.exists():
            shutil.copyfile(CODEX_AUTH, codex_home / "auth.json")
        plugins = codex_home / "plugins"
        if not plugins.exists() and not plugins.is_symlink():
            CODEX_PLUGINS_SHARED.mkdir(parents=True, exist_ok=True)
            plugins.symlink_to(CODEX_PLUGINS_SHARED, target_is_directory=True)
        env["CODEX_HOME"] = str(codex_home)
        # The shared free route credential is for the Agent Router cells
        # only; keep it out of the Codex/ChatGPT session environment.
        env.pop("OPENROUTER_API_KEY", None)
    if runtime == "claude-code":
        # Fresh user-scope config dir: `--setting-sources project` selects
        # project settings, but user skills/plugins live under the config
        # dir itself. Redirect it so host ~/.claude cannot leak in.
        claude_config = base / "home" / "claude_config"
        claude_config.mkdir(parents=True, exist_ok=True)
        env["CLAUDE_CONFIG_DIR"] = str(claude_config)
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


def agent_cmd(harness: str, provider: str, model: str, harness_args: list[str]) -> list[str]:
    """Agent Router launch for the shared free route.

    `agent <harness> <provider> --model <id> -- <harness args>` keeps the
    route/model/credential contract in dotfiles config/agents.toml; the
    harness receives only the passthrough argv."""
    return [str(AGENT_BIN), harness, provider, "--model", model, "--", *harness_args]


def run_child(argv: list[str], proj: Path, sess: Path, env: dict[str, str],
              timeout: int = 900) -> dict:
    """Run the harness with stdout/stderr streamed straight to the
    session's transcript.jsonl / stderr.log.

    Streaming (instead of capture_output) keeps partial output on disk
    when run.py itself is SIGKILLed mid-session — the old buffered path
    lost the whole transcript and the attempt became unrecoverable
    evidence. Timeout semantics match subprocess.run: the child is
    killed and TimeoutExpired propagates."""
    transcript = sess / "transcript.jsonl"
    started = time.time()
    with transcript.open("w") as out, (sess / "stderr.log").open("w") as err:
        proc = subprocess.run(
            argv, cwd=proj, env=env, stdout=out, stderr=err,
            timeout=timeout, stdin=subprocess.DEVNULL,
        )
    return {"exit_code": proc.returncode,
            "elapsed_s": round(time.time() - started, 2),
            "transcript": str(transcript)}


def run_opencode(task: dict, work: Path, sess: Path, env: dict[str, str],
                 model: str, arm: str, route: str) -> dict:
    proj = work / "proj"
    if arm == "treat":
        (proj / "opencode.json").write_text(json.dumps(
            {"plugins": [materialize_plugin()]}, indent=2))
    result = run_child(
        agent_cmd("opencode", route, model,
                  ["run", "--standalone", "--format", "json", task["prompt"]]),
        proj, sess, env)
    events = sess / "events.jsonl"
    result["recommendation_events"] = read_event_log(events)
    return result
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
    result = run_child(
        ["codex", "exec", "--json", "--skip-git-repo-check",
         "--trust", "--dangerously-bypass-hook-trust",
         "-m", model, "-s", "workspace-write", task["prompt"]],
        proj, sess, env)
    events = sess / "events.jsonl"
    result["recommendation_events"] = read_event_log(events)
    return result


def run_claude_code(task: dict, work: Path, sess: Path, env: dict[str, str],
                    model: str, arm: str, bin_path: Path, route: str) -> dict:
    proj = work / "proj"
    if arm == "treat":
        # Shipped path: project-scope adapter hooks (.claude/settings.json).
        proc = subprocess.run(
            [str(bin_path), "adapter", "enable", "claude-code", "--project",
             "--bin", str(bin_path)],
            cwd=proj, env=env, capture_output=True, text=True, check=True,
        )
        (sess / "adapter-enable.log").write_text(proc.stdout + proc.stderr)
    result = run_child(
        agent_cmd("claude", route, model, [
            "-p", task["prompt"],
            "--output-format", "stream-json",
            "--verbose",
            "--dangerously-skip-permissions",
            # Project-only settings keep user-level hooks/skills/MCP out of
            # both arms; the treat arm's .claude/settings.json still loads.
            "--setting-sources", "project",
            "--no-session-persistence",
            "--include-hook-events",
        ]),
        proj, sess, env)
    events = sess / "events.jsonl"
    result["recommendation_events"] = read_event_log(events)
    return result


def run_cell(runtime: str, condition: str, arm: str, tasks: list[dict],
             out: Path, bin_path: Path, model: str, route: str) -> None:
    for task in tasks:
        sess = out / runtime / condition / arm / task["id"]
        # Resume support: a session in a FINAL status is not re-run.
        # Infra classes (infra_error/timeout) get the single spec-allowed
        # retry; quota_abort gets bounded recovery retries (spec §5
        # 2026-12-01 revision) because it carries no product signal.
        # The failed attempt's artifacts are moved aside with an .a<N>
        # suffix so every attempt stays on disk.
        prior = sess / "session.json"
        attempt = 0
        if prior.exists():
            try:
                prev = json.loads(prior.read_text())
                prev_status = prev.get("status")
                attempt = int(prev.get("attempt", 1))
                max_attempts = 10 if prev_status == "quota_abort" else 2
                if prev_status in FINAL_STATUSES or attempt >= max_attempts:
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
        stage_project(work / "proj", condition, runtime)
        if condition == "miss":
            corpus_root = work / "proj" / "skills"
        elif runtime == "claude-code":
            corpus_root = work / "proj" / ".claude" / "skills"
        else:
            corpus_root = work / "proj" / ".agents" / "skills"
        env = session_env(sess, runtime, arm, bin_path, corpus_root)
        eff_model = model if model != DEFAULT_MODEL or runtime != "codex" else CODEX_MODEL
        meta = {
            "id": task["id"], "runtime": runtime, "condition": condition,
            "arm": arm, "model": eff_model, "bin": str(bin_path),
            "route": route if runtime in {"opencode", "claude-code"} else None,
            "attempt": attempt + 1,
            "started_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        }
        try:
            if runtime == "opencode":
                result = run_opencode(task, work, sess, env, eff_model, arm, route)
            elif runtime == "codex":
                result = run_codex(task, work, sess, env, eff_model, arm, bin_path)
            elif runtime == "claude-code":
                result = run_claude_code(task, work, sess, env, eff_model, arm, bin_path, route)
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
        tmp = sess / "session.json.tmp"
        tmp.write_text(json.dumps(meta, indent=2))
        tmp.replace(sess / "session.json")
        print(f"[{runtime}/{condition}/{arm}] {task['id']}: {meta['status']}", flush=True)


def neutralize_global_config() -> bool:
    """Move the user-global opencode config aside for the experiment.

    opencode always loads ~/.config/opencode/opencode.json (the path is
    derived from the OS user database, not $HOME/XDG), and on this host
    it contains the installed skill-graph plugin + MCP server. Both arms
    must run without it or ctrl is contaminated and treat gets a second
    plugin instance. Restored by restore_global_config().
    """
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
    ap.add_argument("--route", default=DEFAULT_ROUTE,
                    help="Agent Router provider key for opencode/claude-code cells")
    ap.add_argument("--keep-global-config", action="store_true",
                    help="do not neutralize ~/.config/opencode/opencode.json "
                         "(only for smoke tests; invalidates ctrl purity)")
    args = ap.parse_args()
    # A stale .exp-bak means a previous run died before its finally
    # block; restore the user's config before doing anything else,
    # regardless of which runtime this invocation will execute.
    restore_global_config()
    moved = False
    if args.runtime == "opencode" and not args.keep_global_config:
        moved = neutralize_global_config()
    try:
        tasks = load_tasks(args.tasks)
        run_cell(args.runtime, args.condition, args.arm, tasks, args.out, args.bin, args.model, args.route)
    finally:
        if moved:
            restore_global_config()
    return 0


if __name__ == "__main__":
    sys.exit(main())
