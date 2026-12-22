# ADR-0008: Load-time related-skill recommendations

Status: accepted for supplemental skill candidates; direct-reference eligibility superseded by #534
Date: 2026-12-01  
Amends: ADR-0003 — its historical reference-skill candidate class is replaced by #534's independent complete ReferencePage, and #534 adds filtered ordinary-Markdown read triggers. Score-based mid-work admission remains unadopted.

## Context

ADR-0003 adopted declared `requires` dependency surfacing at skill-load time and explicitly rejected Markdown-link/mention surfacing and score-based mid-work recommendation, reasoning that the trigger payload carries no task text and that weak evidence should stay weak. The G04 holdout (#478/#480) showed the declared-only surface leaves a recommendation→load conversion gap: skills explicitly referenced by a loaded skill, and mentions that are relevant to the session's task signal, are never surfaced. Issue #480 requires distinguishing dependency / explicit-reference / conditional / related candidates without persisting prompt text, adding persistent state, or introducing a daemon.

## Decision

Keep ADR-0003's trigger and its #534 extension (`PostToolUse` `Skill|Read|Bash` where the runtime supports those matchers; filtered result-based read classification for the shell adapters; `detectLoad` plus returned Markdown tool results for the OpenCode plugin). On each dedup-claimed load-grade skill, compute supplemental load-time skill candidates in three evidence classes:

1. **dependency** — resolved `requires` links, via the existing `declared_dependencies` definition. Always surfaced and labeled as dependencies.
2. **conditional** — mention-derived supplemental skill candidates. Surfaced only when the candidate is independently admitted by `recommend()` under the session task signal.
3. **related** — `recommend()` admissions under the same session task signal not already covered by the classes above, excluding the signal's own names (already surfaced by prompt mode). Optional; abstain when the signal is weak. Related candidates are capped at 2 per loaded skill — the weakest class must not crowd out evidence-backed classes within the shared cap.

The earlier `reference` skill-candidate class is historical. #534 replaces it with a separate, complete direct-reference page: every standard Markdown edge from a selected or loaded source is delivered with origin, locator, and availability, even when the target is not a readable skill. It does not consume the supplemental skill-candidate cap and is never labeled a dependency.

The session task signal is the set of skill names already surfaced by prompt mode in this session (`.recommended` for the shell adapters; an equivalent bounded in-memory record for the plugin). It carries names only — prompt text, commands, and tool responses are never persisted or consulted. An empty signal (NOSTATE, unattributable session, or no prior prompt recommendations) still allows dependencies and references, because the loaded skill itself is the evidence; conditional and related candidates abstain.

Supplemental candidate rules are uniform: the target must resolve to a readable skill (`parse_error` excluded), self-references are excluded, candidates dedup by name keeping the strongest supplemental class (dependency > conditional > related), ordering is deterministic, and the per-loaded-skill skill-candidate set is capped (8, matching `MAX_LOAD_RECOMMENDS`; related additionally capped at 2). Direct references use their own deterministic pagination and are not subject to this cap. Agent-facing hook/plugin delivery drains up to 8 pages within a 192 KiB bound on the complete injected context, including surrounding labels, instructions, and continuation text; any per-source remainder keeps the exact cursor and counts visible to the agent. OpenCode applies the same limit cumulatively across entries in one context assembly, defers intact entries to the next assembly, and reports the pending count. If an initial edge cannot fit even alone, the adapter reports an incomplete scan and shows a restart command. Existing fail-open behavior is unchanged.

Both runtimes share one resolver definition: the Rust hook calls it in-process, and the OpenCode plugin calls a new `skill-graph related` CLI that wraps the same function. `skill-graph deps` keeps its declared-requires-only semantics. Skill-candidate injection labels carry the resolved readable `SKILL.md` path by default; `SKILL_GRAPH_INJECT_PATHS=0` opts out of skill paths. Event `recommended[]` records exactly the injected skill name/digest set; direct references are represented by their own page/event. "declares dependencies" wording applies only to dependency-class items.

## Consequences

- ADR-0003's mid-work trigger is extended, not replaced: the same dedup, fail-open, no-output, and per-payload budget contracts apply. #534 adds ordinary Markdown read triggers and a separate bounded auto-drained reference delivery surface with an explicit continuation when limits are reached.
- `docs/specs/contracts.md` `.recommended` semantics extend: the names are also the session task signal that gates conditional/related load-time candidates; membership rules are unchanged.
- No new persistent state, cache, embedding, or daemon is introduced; the OpenCode plugin's session signal is bounded in-memory state with the same NOSTATE/anonymous bypass as its other dedup maps.
