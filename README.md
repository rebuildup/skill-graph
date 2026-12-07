# skill-graph

**English** · [日本語](README.ja.md)

A runtime-agnostic CLI that finds the Agent Skills relevant to the task at
hand and delivers them into the agent's context. Works with Claude Code,
Codex, and OpenCode through opt-in adapters, and can surface skills that a
runtime's native discovery never reaches. It does not change the Agent
Skills specification.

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

## What was measured, and what was not

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/usage-effect-dark.svg">
    <img alt="A controlled A/B measured 0.621 observed skill loads per session without skill-graph against 2.069 with it — a proxy metric for skill-recommendation injection, under narrow experimental conditions, not a measurement of the direct-link delivery" src="assets/readme/usage-effect-light.svg" width="880">
  </picture>
</p>

A controlled A/B experiment on the Devin CLI (`swe-2-flash-medium`, same
model, tasks and corpus in both arms) measured the effect of injecting up to
three semantic skill suggestions as a prompt prefix. Observed `SKILL.md`
loads rose from 0.621 to 2.069 per session — 36 vs 120 loads over 58 tasks
per arm (116 sessions total). Sessions with at least one load rose
32.8%→89.7%, and tasks reaching at least one required skill rose
36.5%→94.2% (McNemar p≈2.3e-10).

**That experiment measured skill-recommendation injection.** It is not a
measurement of the direct-link delivery described above, and it is not the
measured effect of the default adapter path. Its conditions are narrow: the
test corpus sat outside the runtime's native skill surfaces, the injection
was a simulated prompt prefix, and the metric is a route-independent proxy —
read-like access to an existing `SKILL.md`, not proof of successful use.
Where a runtime already surfaces every skill, the difference was not
significant (OpenCode plugin on/off, n=24/arm). Unnecessary loads rose with
injection as well; the evidence records both sides. No natural-session
measurement of the current product exists yet, so nothing here should be
read as an effect claim for the shipped adapter paths.

Method, denominators, raw observations and limits:
[large Devin A/B](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md) ·
[Devin pilot](docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md) ·
[OpenCode A/B](docs/evidence/2026-11-28-v050-usage-effect-ab.md) ·
[surface analysis](docs/evidence/2026-11-28-v050-skill-surface-analysis.md).

The v1.0.0 candidate's own holdout A/B on the shipping adapter route did
**not** reach its verdict: the OpenCode arm was unmeasurable and the Codex
arm failed two of its checks
([holdout A/B](docs/evidence/2026-12-01-v100-holdout-ab-rev2.md)). That
experiment was an artificial session, so it is neither a natural-use
measurement nor a pass.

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
  CLI process p95 2.54–14.97 ms and warm recommendation p95 0.16–1.13 ms
  across 50–500 skills (synthetic corpus; process p95 measures process
  startup and command work, not a whole session;
  [evidence](docs/evidence/2026-12-05-v100-freeze-run-47509444577.md)).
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
recommended path. The plugin bundles the platform binary, so no separate
CLI install is needed.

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

The published npm plugin installs — the CLI package version it pins is in
the registry. You can also install the CLI and enable the
adapter instead:

```bash
npm install -g @rebuildup/skill-graph
skill-graph adapter enable opencode
```

Plugin notes:

- Claude Code and Codex plugins bundle the platform binary automatically.
  The OpenCode plugin pulls `@rebuildup/skill-graph` (binary included) as
  an npm dependency, and the version it pins is not published yet — see
  the channel table below.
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
scripted use — the fallback where a CLI distribution exists (musl and
native Windows have none):

```bash
mise use -g github:rebuildup/skill-graph@1.0.1   # GitHub release binaries
npm install -g @rebuildup/skill-graph               # also: bun add -g / pnpm add -g
brew install rebuildup/tap/skill-graph              # Homebrew tap
cargo install skill-graph                           # crates.io source build
```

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

Note: mise hides releases younger than its built-in 24h
`minimum_release_age` from `latest`/unversioned resolution and from
`ls-remote`/`latest` listings — pin `@<version>` for a just-published
release.

## What each route gives you today

The distribution channels are published independently, so they do not all
carry the same version yet. This table is the state read back from the
registries on 2026-12-07; the release candidate carries **v1.0.1** and
publishes with it (see the release status below):

| Route | Version you get | Note |
| --- | --- | --- |
| Claude Code plugin | 1.0.0 | marketplace, bundles the binary |
| Codex plugin | 1.0.0 | marketplace, bundles the binary; hook trust after each update |
| OpenCode adapter | follows the CLI | re-run `adapter enable opencode` after every CLI update: an update does not rewrite the materialised plugin |
| OpenCode plugin (npm) | 0.6.0 | installs: its `@rebuildup/skill-graph@0.6.0` dependency is published. The CLI + `adapter enable opencode` route works too |
| CLI via GitHub Release | 1.0.0 | a prerelease: published before its final acceptance, so it is not the *Latest* release — install it by tag |
| CLI via mise, unversioned | 0.6.0 | the prerelease is skipped; pin `@<version>` for a specific one |
| CLI via Homebrew | 0.6.0 | `rebuildup/homebrew-tap` formula — the tap follows the release separately |
| CLI via npm | 0.6.0 | metapackage plus the four platform packages |
| CLI via crates.io | 0.6.0 | `cargo install skill-graph` |

## Release status

The **v1.0.0** GitHub Release is published (`v1.0.0`, tag `19b3cb7`) as a
prerelease — it went out before its acceptance, so it is not the *Latest*
release and no channel recommends it as the current one: Homebrew, an
unversioned mise install, npm and crates.io all resolve v0.6.0. The
corrected build is under a version of its own, **v1.0.1**, which is the
release candidate and is not published yet. Use the table above for what
you actually receive today.

Nothing about that status changes the artifacts themselves: the published
tag and its bytes are fixed, and the candidate's release notes are in
[docs/release/v1.0.1.md](docs/release/v1.0.1.md). What each channel
resolves to today, and the changes that would return the default
recommendation to the last verified distribution, are in the
[disposition plan](docs/evidence/2026-12-06-v100-disposition-plan.md).

## Update and remove

Every channel updates by re-running its own install command, and removes
by its own uninstall:

| Route | Update | Remove |
| --- | --- | --- |
| Claude Code plugin | `claude plugin update skill-graph@rebuildup` | `claude plugin uninstall skill-graph@rebuildup` |
| Codex plugin | `codex plugin marketplace upgrade` then `codex plugin add skill-graph@rebuildup` | `codex plugin remove skill-graph@rebuildup` |
| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` | remove the entry from `plugins[]` in `opencode.json` and restart OpenCode |
| CLI + adapter | re-run the install command for your package manager | `skill-graph adapter disable <runtime>`, then uninstall through the package manager |

The hook and adapter configuration formats did not change between v0.6.0 and
v1.0.1, but a CLI update does not rewrite the plugin the OpenCode adapter
materialised: re-run `skill-graph adapter enable opencode` after every
update. `adapter status` confirms the current state.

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
