# ADR-0008: Load-time related-skill recommendations

Status: accepted  
Date: 2026-12-01  
Amends: ADR-0003 — supersedes only its "Markdown-link/mention surfacing at load time" non-adoption bullet; the Bash-hook and pure score-based rejections stand.

## Context

ADR-0003 adopted declared `requires` dependency surfacing at skill-load time and explicitly rejected Markdown-link/mention surfacing and score-based mid-work recommendation, reasoning that the trigger payload carries no task text and that weak evidence should stay weak. The G04 holdout (#478/#480) showed the declared-only surface leaves a recommendation→load conversion gap: skills explicitly referenced by a loaded skill, and mentions that are relevant to the session's task signal, are never surfaced. Issue #480 requires distinguishing dependency / explicit-reference / conditional / related candidates without persisting prompt text, adding persistent state, or introducing a daemon.

## Decision

Keep ADR-0003's trigger unchanged (`PostToolUse` `Skill|Read` for the shell adapters; `detectLoad` load-grade detections for the OpenCode plugin). On each dedup-claimed load-grade skill, compute load-time recommendations in four evidence classes:

1. **dependency** — resolved `requires` links, via the existing `declared_dependencies` definition. Always surfaced and labeled as dependencies.
2. **reference** — resolved Markdown links to a readable skill. Explicit authored references; surfaced as references, never as dependencies.
3. **conditional** — mention-derived candidates. Surfaced only when the candidate is independently admitted by `recommend()` under the session task signal.
4. **related** — `recommend()` admissions under the same session task signal not already covered by the classes above, excluding the signal's own names (already surfaced by prompt mode). Optional; abstain when the signal is weak. Related candidates are capped at 2 per loaded skill — the weakest class must not crowd out evidence-backed classes within the shared cap.

The session task signal is the set of skill names already surfaced by prompt mode in this session (`.recommended` for the shell adapters; an equivalent bounded in-memory record for the plugin). It carries names only — prompt text, commands, and tool responses are never persisted or consulted. An empty signal (NOSTATE, unattributable session, or no prior prompt recommendations) still allows dependencies and references, because the loaded skill itself is the evidence; conditional and related candidates abstain.

Candidate rules are uniform across classes: the target must resolve to a readable skill (`parse_error` excluded), self-references are excluded, candidates dedup by name keeping the strongest class (dependency > reference > conditional > related), ordering is deterministic, and the per-loaded-skill injection set is capped (8, matching `MAX_LOAD_RECOMMENDS`; related additionally capped at 2). Existing budgets and fail-open behavior are unchanged.

Both runtimes share one resolver definition: the Rust hook calls it in-process, and the OpenCode plugin calls a new `skill-graph related` CLI that wraps the same function. `skill-graph deps` keeps its declared-requires-only semantics. Injection labels carry the resolved readable `SKILL.md` path by default; `SKILL_GRAPH_INJECT_PATHS=0` opts out on every recommendation path (prompt, deps, reference, related). Event `recommended[]` records exactly the injected name/digest set; "declares dependencies" wording applies only to dependency-class items.

## Consequences

- ADR-0003's mid-work trigger is extended, not replaced: the same dedup, fail-open, no-output, and per-payload budget contracts apply.
- `docs/specs/contracts.md` `.recommended` semantics extend: the names are also the session task signal that gates conditional/related load-time candidates; membership rules are unchanged.
- No new persistent state, cache, embedding, or daemon is introduced; the OpenCode plugin's session signal is bounded in-memory state with the same NOSTATE/anonymous bypass as its other dedup maps.
