# ADR-0003: Mid-work recommendation trigger via Skill-load observation

Status: accepted historical trigger; extended by #534; live-verified on Claude Code 2.1.329 (S02, 2026-11-25); skill candidate classes amended by ADR-0008
Date: 2026-11-25

## Context

ADR-0002 fixed `UserPromptSubmit` as the first intervention path. However the motivating failure — `system-quality` loaded while `code-naming` (its declared `requires-skills` dependency) is never reached — happens *inside* a session: the Skill tool loads a skill mid-turn and no new user prompt fires. `UserPromptSubmit` alone cannot cover skill-load-time or intra-turn task drift.

## Decision

Add a second, selective hook: `PostToolUse` with `matcher: "Skill|Read|Bash"` (Bash was added by #534 for ordinary Markdown reads; the hook prefilter accepts only parseable Markdown read results or `SKILL.md` signals before graph work). A skill load emits its bounded skill candidates and automatically drains direct-reference pages up to 8 pages within a 192 KiB bound on the complete injected context, including surrounding instructions and continuation text. OpenCode applies the same bound cumulatively across one context assembly and keeps whole entries that do not fit queued for the next assembly, with an explicit pending notice. Ordinary Markdown reads are classified from the actual returned text; the source is not opened again and destinations are never fetched. If a per-source delivery bound leaves references, the output reports total/delivered/remaining and either the exact deterministic cursor/continuation command or a restart command when the first page itself cannot fit. References remain separate from the top-3 semantic skill suggestions.

Explicitly not adopted:

- Hooks on `Edit`/`Write` or non-read operations remain excluded. Bash is now matched where the runtime requires it, with input filtering so non-Markdown commands do not trigger reference discovery; the former Claude Bash exclusion is superseded by #534.
- Score-based mid-work recommendation — the trigger payload carries no task text; declared references are the only high-precision signal available.
- The prior exclusion of standard Markdown links is superseded by #534. Direct links are complete reference recommendations, independent of readable skill resolution, evidence classes, semantic admission, and candidate caps. `requires` remains the only dependency class; ADR-0008's conditional and related skill candidates remain separate supplemental suggestions.

## Rationale

- The stated root problem is *declared* dependencies the agent cannot know it needs. `PostToolUse/Skill` fires exactly when a skill enters context, making it the minimal event that covers the gap.
- C04 (#35) made `requires` resolution and recommendation work on duplicated multi-root installs, which is the normal shape (`.claude/skills` + `.agents/skills`).
- Cost is bounded: one extra process spawn per skill load (~10–40 ms measured), silent output in the common no-dependency case, per-session dedup.

## Consequences

- Adapter now has two hook modes: `prompt` (UserPromptSubmit) and `skill-load` (PostToolUse/Skill). Both share dedup, fail-open, and no-output behavior.
- `SKILL_GRAPH_HOOK_NOSTATE=1` provides a no-save mode (no markers, no log).
- Live verification (S02, Kilo anonymous route, real model): `PostToolUse` fires for `Skill` with `tool_input.skill`; the t5 chain converted end-to-end — `quality-gate` load → dep `system-quality` recommended and loaded → `code-naming` recommended and correctly not loaded. This is the only verified mid-work trigger: it fires on skill loads, so intra-turn work changes that never load a skill have no coverage, and multi-turn changes are covered by `UserPromptSubmit` instead (t4 drift verified). Evidence: `docs/evidence/2026-11-25-s02-runtime-feasibility.md`.

> #534 scope note (2026-12-03): ordinary Markdown document reads are now a direct-reference trigger on supported read surfaces. This does not claim coverage for every runtime tool; see the current support matrix in [`standard-link-recommendation.md`](../specs/standard-link-recommendation.md) and [`install.md`](../install.md).
