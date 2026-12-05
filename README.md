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
model/tasks/corpus in both arms), top-3 semantic skill suggestions injected as a
simulated prompt prefix raised observed `SKILL.md` loads from 0.621 to
2.069 per session — 36 vs 120 loads over 58 tasks per arm (116 sessions
total). Sessions with at least one load rose 32.8%→89.7%, and tasks
reaching at least one required skill rose 36.5%→94.2%
(McNemar p≈2.3e-10).

Read the conditions before quoting the number: the test skill corpus
(the "skillbank") sat outside the runtime's native skill surfaces,
injection was a simulated prompt-prefix (equivalent to the OpenCode
injection carried resolved `SKILL.md` paths (now the default;
`SKILL_GRAPH_INJECT_PATHS=0` opts out)), and the metric is a
route-independent proxy — read-like access
to an existing `SKILL.md`, not proof of successful use. This is **not**
the measured effect of the default adapter path and does not measure #534's
direct-link completeness; where a runtime already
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
up to three optional semantic skill suggestions and delivers every direct
standard Markdown link from those selected sources as a separate reference
page. Agent-facing hooks and plugins automatically drain up to eight pages
within a 192 KiB full-context limit, including surrounding instructions and
continuation text; if a per-source page is incomplete, they show the exact
continuation or restart command and counts. OpenCode applies the same limit
across queued entries in one context assembly and defers whole entries with a
pending notice for the next assembly. CLI and MCP expose the same links
as paged APIs. When the agent reads a skill or ordinary Markdown document,
the same behavior applies to the content already returned by the runtime. It
does not fetch links or treat a reference as a skill load.

The standard-link contract is tracked in [issue #534](https://github.com/rebuildup/skill-graph/issues/534)
and was first integrated by [PR #535](https://github.com/rebuildup/skill-graph/pull/535).
The v1.0.0 candidate extends agent-facing delivery to drain bounded pages
automatically. The current release line is v0.6.0; this candidate has not been
published.

## How it works

```text
prompt → skill-graph recommend → optional skills + bounded direct links and continuation
        → agent reads a skill/document → skill_load/document_read event
        → that source's direct links are recommended through continuation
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
    <img alt="How recommendations reach the agent: prompt → hook → in-memory graph → optional top-3 skills plus every direct link from selected documents; no daemon, database, index, or resident process" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## Quick start

Install skill-graph as a **plugin** for the runtime you use — the
recommended path. Plugin packages ship with **v0.6.0**
(published):

**Claude Code**

```bash
claude plugin marketplace add rebuildup/skill-graph
claude plugin install skill-graph@rebuildup
```

**Codex**

```bash
codex plugin marketplace add rebuildup/skill-graph --sparse .agents/plugins --sparse plugins/skill-graph
codex plugin add skill-graph@rebuildup
```

**OpenCode**

```bash
opencode plugin add @rebuildup/skill-graph-opencode
```

(or add `"@rebuildup/skill-graph-opencode"` to `plugins[]` in
`opencode.json` / `opencode.jsonc`)

Plugin notes:

- Claude Code and Codex plugins bundle the platform binary
  automatically — no separate CLI install. The OpenCode plugin pulls
  `@rebuildup/skill-graph` (binary included) as an npm dependency.
- **Codex**: plugin updates re-review hook trust — approve the hook
  again via `/hooks` in the Codex TUI after updating.
- Supported platforms: Linux x86_64/ARM64 (glibc 2.39+, including WSL2)
  and macOS 15+ (x86_64/ARM64). Windows works through WSL2; musl and
  native Windows are out of scope for EVERY distribution channel
  (plugin binaries, npm/mise/brew packages alike) — run inside
  WSL2/Linux/macOS instead. Details:
  [English installation guide](docs/install.en.md#supported-platforms-and-minimum-versions)
  ([日本語](docs/install.md#対応プラットフォームと最低バージョン)).
- **OpenCode**: injected names already carry resolved `SKILL.md`
  paths by default; set `SKILL_GRAPH_INJECT_PATHS=0 opencode` to
  inject names only.

### Alternative: CLI + adapter

The CLI remains the way to get the MCP server, `observe` metrics, and
scripted use — the fallback where a CLI distribution exists
(musl and native Windows have none). Current
published release: **v0.6.0**:

```bash
mise use -g github:rebuildup/skill-graph   # recommended; GitHub release binaries
npm install -g @rebuildup/skill-graph      # also: bun add -g / pnpm add -g
brew install rebuildup/tap/skill-graph     # Homebrew tap
cargo install skill-graph                  # crates.io source build
```

Note: mise hides releases younger than its built-in 24h
`minimum_release_age` from `latest`/unversioned resolution and from
`ls-remote`/`latest` listings — pin `@<version>` for a just-published
release.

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
- **OpenCode**: `adapter enable opencode` materializes the same plugin
  source locally; the npm package is the plugin-first equivalent.

To remove a plugin, use the runtime's own plugin management
(`claude plugin`, `codex plugin`, or delete the entry from
`plugins[]` in `opencode.json` and restart OpenCode). For the CLI path:
`skill-graph adapter disable <runtime>`, then uninstall via your package
manager. Full update/uninstall/migration paths:
[docs/install.en.md](docs/install.en.md#update-and-uninstall).

## Other interfaces

- **MCP server** — `skill-graph mcp` exposes `recommend` / `references` / `discover` /
  `resolve` as read-only stdio tools (ADR-0005). Client config examples
  for Claude Code, Codex, and OpenCode are in
  [docs/install.en.md](docs/install.en.md#mcp-server).
- **CLI** — `discover`, `search`, `recommend`, `references`, `deps`, `related`,
  `resolve`, `hook`, `detect`, `observe`, `adapter`, `bench`, `perf`; see the
  [CLI reference](docs/install.en.md#cli-reference).
- **Observation** — `skill-graph observe <transcript> --summary` reports
  funnel metrics (delivery, conversion, unnecessary loads) per runtime
  from the append-only event log.

## Documents

- [docs/install.en.md](docs/install.en.md) — installation, CLI reference,
  adapters, privacy boundaries, and known limitations; [日本語](docs/install.md).
- [docs/evidence/](docs/evidence/) — measured performance, recommendation
  quality, and real-usage effect records
- [docs/specs/](docs/specs/) — specifications and evaluation framework
- [docs/adr/](docs/adr/) — design decisions

Development: see [AGENTS.md](AGENTS.md) (working contract) and
`mise run check` (quality gate).
