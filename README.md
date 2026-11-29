# skill-graph

**English** · [日本語](README.ja.md)

A runtime-agnostic CLI that finds the Agent Skills relevant to the task at
hand and delivers them into the agent's context. Works with Claude Code,
Codex, and OpenCode through opt-in adapters, and can surface skills that a
runtime's native discovery never reaches. It does not change the Agent
Skills specification.

## Measured effect: +233% observed skill loads/session

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/usage-effect-dark.svg">
    <img alt="+233% observed skill loads per session — 0.621 without vs 2.069 with skill-graph (Devin A/B, 58 tasks per arm, 116 sessions, simulated prompt-prefix, proxy metric)" src="assets/readme/usage-effect-light.svg" width="880">
  </picture>
</p>

In a real-runtime A/B experiment (Devin CLI, `swe-2-flash-medium`, same
model/tasks/corpus in both arms), top-3 recommendations injected as a
simulated prompt prefix raised observed `SKILL.md` loads from 0.621 to
2.069 per session — 36 vs 120 loads over 58 tasks per arm (116 sessions
total). Sessions with at least one load rose 32.8%→89.7%, and tasks
reaching at least one required skill rose 36.5%→94.2%
(McNemar p≈2.3e-10).

Read the conditions before quoting the number: the skillbank sat outside
the runtime's native skill surfaces, injection was a simulated
prompt-prefix (equivalent to the OpenCode `SKILL_GRAPH_INJECT_PATHS=1`
opt-in), and the metric is a route-independent proxy — read-like access
to an existing `SKILL.md`, not proof of successful use. This is **not**
the measured effect of the default adapter path; where a runtime already
surfaces every skill, the difference was not significant (OpenCode
plugin on/off, n=24/arm). Unnecessary loads also rose with injection —
the evidence records both sides. Method, denominators, raw observations,
and limits:
[large Devin A/B](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md) ·
[Devin pilot](docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md) ·
[OpenCode A/B](docs/evidence/2026-11-28-v050-usage-effect-ab.md) ·
[surface analysis](docs/evidence/2026-11-28-v050-skill-surface-analysis.md).

## The problem: installed skills stay unused

Installing Agent Skills does not make an agent use them. Unless something
helps the agent pick the skills that fit the current task, `SKILL.md`
files sit unread — and the larger the corpus, the harder the choice gets.
Agents then load irrelevant skills or miss the relevant ones.

skill-graph takes over that choice. When a prompt arrives, it recommends
the relevant skills and injects them into the agent's context via a hook
or plugin. The agent reads the recommended `SKILL.md` files for real and
can follow declared skill dependencies.

## How it works

```text
prompt → skill-graph recommend → additionalContext / system context
        → agent reads SKILL.md → skill_load event
        → declared dependencies recommended next
```

- **Fail-open**: a missing binary or internal error never blocks a
  session; a broken hook cannot disturb normal runtime behavior.
- **Private by default**: prompts are stored only as SHA-256 hashes.
  Conversation bodies, commands, and tool responses are never persisted.
- **No daemon, no cache, no index**: every call is fresh in-memory work —
  process p95 ≈ 17 ms end-to-end at 500 skills (synthetic corpus;
  [evidence](docs/evidence/2026-11-27-v050-readme-perf-eval.md)).
- **Recommendation quality**: on the offline eval set (60 cases,
  synthetic corpus), required recall@3 = 54/54, forbidden hits = 0, and
  all 6 negative cases abstained — a ranking metric, kept distinct from
  real-session outcomes.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="How a recommendation reaches the agent: prompt → hook → in-memory graph → top-3 skills injected as context; no daemon, database, index, or resident process" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## Quick start

Current published release: **v0.5.0**. Install via any of these channels
(all verified against the v0.5.0 release assets):

```bash
mise use -g github:rebuildup/skill-graph   # recommended; GitHub release binaries
npm install -g @rebuildup/skill-graph      # also: bun add -g / pnpm add -g
brew install rebuildup/tap/skill-graph     # Homebrew tap
cargo install skill-graph                  # crates.io source build
```

Supported platforms: Linux x86_64/ARM64 (glibc 2.39+, including WSL2) and
macOS 15+ (x86_64/ARM64). Windows works through WSL2; musl and native
Windows are out of scope. Details and minimum versions:
[docs/install.md](docs/install.md#対応プラットフォームと最低バージョン).

Enable the runtime you use — adapters are strictly opt-in:

```bash
skill-graph adapter enable claude-code    # or: codex / opencode
skill-graph adapter status claude-code    # confirm: enabled
skill-graph recommend "fix the failing test" --format json   # smoke check
```

`adapter enable` merges a hook/plugin entry into the runtime's own config
(Claude Code `settings.json`, Codex `hooks.json`, OpenCode `opencode.json`)
using absolute paths and is idempotent; `adapter disable` removes only
what it added.

Runtime-specific notes:

- **Codex**: after enabling, approve the new hook once via `/hooks` in the
  Codex TUI (trust is a user action).
- **OpenCode**: the plugin ships with the package. On runtimes without a
  native skill surface, opt in to path injection with
  `SKILL_GRAPH_INJECT_PATHS=1 opencode` so injected names carry resolved
  `SKILL.md` paths.

To remove: `skill-graph adapter disable <runtime>`, then uninstall via
your package manager. Full update/uninstall/migration paths:
[docs/install.md](docs/install.md#update--uninstall).

## Other interfaces

- **MCP server** — `skill-graph mcp` exposes `recommend` / `discover` /
  `resolve` as read-only stdio tools (ADR-0005). Client config examples
  for Claude Code, Codex, and OpenCode are in
  [docs/install.md](docs/install.md#mcp-server).
- **CLI** — `discover`, `search`, `recommend`, `deps`, `resolve`,
  `hook`, `detect`, `observe`, `adapter`, `bench`, `perf`; see the
  [CLI reference](docs/install.md#cli-リファレンス).
- **Observation** — `skill-graph observe <transcript> --summary` reports
  funnel metrics (delivery, conversion, unnecessary loads) per runtime
  from the append-only event log.

## Documents

- [docs/install.md](docs/install.md) — install, CLI reference, adapters,
  privacy boundaries, known limitations (Japanese)
- [docs/evidence/](docs/evidence/) — measured performance, recommendation
  quality, and real-usage effect records
- [docs/specs/](docs/specs/) — specifications and evaluation framework
- [docs/adr/](docs/adr/) — design decisions

Development: see [AGENTS.md](AGENTS.md) (working contract) and
`mise run check` (quality gate).
