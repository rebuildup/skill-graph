# v1.0.0 closure inventory — every outstanding item and its resolution

Date: 2026-12-06. Authority: [#557](https://github.com/rebuildup/skill-graph/issues/557)
and the [final-release closure overlay](../specs/versions/v1.0.0-goal.md#final-release-closure-overlay-557-2026-12-06-owner-decision).

This is the AC1 inventory: every open repository Issue, unresolved review
thread, backlog/TODO/FIXME marker, known defect, actionable improvement,
outstanding verification condition and relevant external dependency, with
the resolution that closes it. Nothing here is deferred to a later
version; every entry is resolved here or is an explicitly stated external
condition with a named trigger.

**Status: a snapshot taken before the corrective execution.** The state
column of every entry records what was outstanding when the inventory was
taken; the resolutions were carried out afterwards, under the owner's
decision in #557. What was executed, and when, is in
[the recovery execution record](2026-12-06-v100-recovery-execution.md) and
[the closure record](2026-12-06-v100-release-closure.md); the
machine-readable state is [`quality/release-findings.json`](../../quality/release-findings.json).

## How the inventory was taken

| Source | Method | Result |
| --- | --- | --- |
| Open repository Issues | `gh issue list --state open` | 7: #557, #398, #367, #340, #337, #336, #207 |
| Unresolved review threads | GraphQL `reviewThreads` over EVERY pull request state and EVERY page of threads | 38 at the complete enumeration (1 on the 50-PR window), now 0 |
| TODO / FIXME / XXX / HACK in tracked files | `git grep -E` over sources, excluding `Cargo.lock`, `docs/evidence/`, `evals/experiments/` and the vendored skill trees | 0 (every raw hit was a `mktemp` template or vendored upstream prose) |
| Backlog | `docs/backlog.md` read in full | 0 open entries; O01 / I01 already carry substantiated verdicts |
| Known defects and improvements | the proof index G-table, the remaining-gates record, the publish-channel and publication records, and the open Issues' acceptance text | 12 entries below |
| Publication state | the registries, the GitHub Release, the tap and the mise backend, read back directly | 6 channels |

## Repository Issues

| Issue | Kind | Resolution | Proof |
| --- | --- | --- | --- |
| #557 | corrective gate for this contract | Tracked here; closed only when every AC below holds | this document, the gate's negative tests, the release PR |
| #207 | umbrella for the v1.0.0 goal | Closed against its pre-promotion acceptance; the final-publication transaction and the post-publication checks move to the release PR so no Issue can only close after publication | [release closure record](2026-12-06-v100-release-closure.md) |
| #336 | design-knowledge memo from the `res` usability evaluation | Closed with three substantiated verdicts: (1) the injection-surface concern is answered by the documented Progressive Disclosure contract plus the measured A/B effect; (2) the imperative-wording lever was **measured and rejected** — rev4 attributed 62% of a 4.7× unnecessary-load increase to it, and PR #524 adopted the conditional wording instead; (3) the concrete-pointer lever shipped as the resolved `SKILL.md` path in the injected label | #477's resolution comment, PR #524, `docs/specs/contracts.md` §本文アクセスと Progressive Disclosure |
| #367 | npm publish failing with EOTP | Closed against its pre-promotion acceptance: the publish path selects OIDC trusted publishing by default, with the token path only as an explicit fallback, and the setup route is the official `npm trust` CLI | PR #556, `docs/release/publish-procedure.md` §2.1 |
| #398 | v0.6.0 plugin-first pre-release | Closed against its pre-promotion acceptance: the GitHub Release, the marketplace, the runtime checks and the freeze evidence all hold. The v0.6.0 **registry** recovery stays a separately approved action and is not part of this closure | [registry recheck](2026-12-03-v100-g01-v060-registry-recheck.md), [publish channel evidence](2026-12-05-v100-publish-channels.md) |
| #340 | distribution, provenance and publication recovery | Closed against its pre-promotion acceptance — the procedure is settled. Its post-publication clause moves to the release PR, as #557's AC2 requires, and the v0.6.0 registry gap moves to #398 | [publish procedure](../release/publish-procedure.md), [disposition plan](2026-12-06-v100-disposition-plan.md) |
| #337 | comprehensive functional, real-use and update-path verification | Closed against its pre-promotion acceptance. The natural-use observation (G04) is **not** closed by this Issue: it is an explicitly tracked condition with a named trigger, and the post-publication registry lifecycle moves to the release PR | [remaining gates](2026-12-05-v100-remaining-gates.md), the gate's G-evidence check |

## Unresolved review threads

The complete enumeration found 38 (the earlier fifty-pull-request window
found 1). Each is resolved with its verdict in the review threads; the
live ones are fixed and recorded in
[the findings ledger](../../quality/release-findings.json). The
resolution summary is in
[the closure record](2026-12-06-v100-release-closure.md).

The thread that existed at the first inventory was: CodeRabbit's functional-correctness
nit on PR #491, against the vendored `.agents/skills/github-delivery/SKILL.md`
— the merge-method paragraph instructs an unconditional reconcile of the
repository's merge-method settings, while the protection paragraph scopes
its own reconcile to requests that include setting changes.

The finding is valid: an investigation-only request must not change
repository settings. The file is a **vendored mirror** of
`rebuildup/aude-skills`, pinned by `skills-lock.json` to the upstream
release, and it must not diverge locally or `bunx skills update` would
roll it back. The fix therefore belongs upstream and the vendored copy is
re-synced from the fixed upstream release.

| Resolution | Proof |
| --- | --- |
| The scope condition is added to the upstream `github-delivery` skill and released, and the vendored copy is re-synced from that release | the upstream commit and release, the lock's new ref/commit/hash, `scripts/skills-tree.py check`, and the resolved thread |

## Known defects, improvements and verification conditions

| # | Item | Kind | Resolution | Proof |
| --- | --- | --- | --- | --- |
| K1 | G01 — the npm and crates.io channels are not published for v0.6.0 or v1.0.0 | distribution | The publish paths exist, are bound to the approved manifests and fail closed on any digest mismatch; the registry publication itself is an explicitly approved owner action, not part of this closure | [publish channel evidence](2026-12-05-v100-publish-channels.md), `scripts/publish-crate.sh` and `scripts/test-publish-crate.sh` |
| K2 | G04 — no natural-use observation | verification condition | **Not closable by measurement.** Natural sessions in a real project must produce the events; the observation path is installed, the event log and `observe --summary` are the aggregation, and the condition is tracked with a named trigger rather than asserted complete | [remaining gates](2026-12-05-v100-remaining-gates.md), the G04 row of the proof index |
| K3 | G05 — the registry upgrade/rollback lifecycle is unproven | verification condition | The pre-promotion half is closed: four native targets pass install, upgrade from v0.5.0 and rollback, and the frozen artifact digests are verified. The registry half moves to the release PR as a post-publication check | the freeze runs, the upgrade/rollback results |
| K4 | The public documentation presents v1.0.0 as an unpublished candidate, describes v0.6.0 as current, and routes installs through artifacts that do not exist | documentation defect | The branch documents are rewritten and independently reviewed — PREPARED, not published. The published release body and the registry publications still present the old state, so this stays open until those surfaces change | [the rewritten docs](#the-public-documentation-rewrite), [disposition plan](2026-12-06-v100-disposition-plan.md) |
| K5 | The headline +233% figure is presented as the product's effect | documentation defect | Reframed as what it is: a controlled A/B measurement of **skill-recommendation injection** under stated conditions, on a proxy metric, explicitly not evidence of the standard-link product's effect | the README section, the figure's alt text and the data file's caveat |
| K6 | The release gate accepted a candidate with open Issues and unmet G conditions | process defect | A fail-closed gate now rejects an open Issue, an unresolved known finding, missing G evidence, an unavailable API, a mismatched candidate and a missing approval, with a negative test per counter-example | [the gate](#the-fail-closed-release-gate) |
| K7 | The v1.0.0 GitHub Release was published while GOAL_REACHED was unestablished | publication state | The tag, the manifest and the bytes are preserved unchanged, and the branch documents say the release is not finally accepted — but the published release itself is still marked stable and still carries its old body, so the public-facing state still reads as complete. The owner's disposition decision closes it | [the publication record](2026-12-05-v100-publication.md), [disposition plan](2026-12-06-v100-disposition-plan.md) |
| K8 | The Homebrew formula was moved to 1.0.0 while the release was not accepted | publication state | Presented to the owner with the per-channel impact and the two options; no change without owner approval | the owner decision recorded in the release PR |
| K9 | The mise `github:` backend resolves the 1.0.0 tag | publication state | Same as K8: the tag is immutable, so the channel resolves 1.0.0; the effect on what users receive is presented to the owner | the owner decision recorded in the release PR |
| K10 | The v0.6.0 registry distribution is incomplete: five npm CLI packages and the crate are unpublished, and the OpenCode npm plugin cannot be installed | distribution defect | The approved v0.6.0 recovery is prepared and separated from the final release: the publish path is bound to the approved v0.6.0 manifest, the order keeps the latest dist-tag from moving backwards, and the closure gate carries a separate scope for it. Executing it needs the owner's npm trusted-publisher registration and a crates.io credential | [disposition plan](2026-12-06-v100-disposition-plan.md), issue #398 |
| K11 | No natural-use observation exists for the current product | verification condition | Not closable by measurement: the observation comes from ordinary project use and an artificial session does not substitute for it. The 2026-12-03 decision against artificial experiments and quota waits stands | [remaining gates](2026-12-05-v100-remaining-gates.md) |
| K12 | `pc-setup` pins the skill-graph CLI at 0.6.0 | external dependency | Not a skill-graph defect: `pc-setup`'s own `update-train` workflow reconciles the machine-global lock, and `mise.global.toml` asks for `latest`, so the pin moves when that workflow runs. No skill-graph change is warranted | the pc-setup lock and its update-train workflow |

## Publication state per channel, read back from the registries

| Channel | Public state on 2026-12-06 | Bearing on the final acceptance |
| --- | --- | --- |
| GitHub Release | `v1.0.0` published at tag `19b3cb7`, 6 assets, manifest digest `d5d23631…` | Published but not finally accepted; immutable, so the acceptance status is expressed in the documentation, not in the bytes |
| Plugin marketplace | `main` serves plugin.json 1.0.0 with four bundled binaries matching their recorded `SHA256SUMS` | Real and current; the plugin route needs no registry publication |
| npm | the five CLI packages carry 0.0.0-stage and 0.5.0; `opencode` additionally 0.6.0 | The v0.6.0/1.0.0 registry publication is the separately approved action |
| crates.io | `skill-graph` 0.5.0 only | Same |
| Homebrew | `rebuildup/homebrew-tap` formula points at 1.0.0 | Needs the owner's decision (K8) |
| mise | `github:rebuildup/skill-graph@1.0.0` resolves the published tag and installs a working 1.0.0 binary | Needs the owner's decision (K9) |

## The fail-closed release gate

`scripts/release-closure-gate.sh` is the gate the release path must pass.
It denies — with a nonzero exit and a named reason — on each of:

1. an open repository Issue,
2. an unresolved substantive review thread,
3. a known finding recorded as unresolved in the findings file,
4. missing G-gate evidence in the proof index,
5. an unavailable API (it cannot enumerate, so it cannot conclude "clean"),
6. a candidate SHA that does not match the manifest's `head_sha` and the
   tag commit,
7. a missing owner approval.

`scripts/test-release-closure-gate.sh` proves each denial against a stub
API and a stub findings file, and proves that a clean candidate passes.
Both are part of `mise run check`.

## The public documentation rewrite

The rewrite is one coherent presentation across `README.md`,
`README.ja.md`, `docs/install.en.md`, `docs/install.md` and
`docs/release/v1.0.0.md`:

- the measured figure is presented as what it measured, with its
  conditions and its proxy nature on the same screen as the number,
- the standard-link behaviour is described as it behaves, with no
  measured-effect claim attached to it,
- every channel states the version a user actually receives today,
- the v1.0.0 release is identified as published but not finally
  accepted, instead of being presented as complete,
- the install, update and removal routes are given exactly, per runtime
  and per OS, and are validated against the actual candidate,
- the supported runtime/OS matrix and the evidence limits are stated.

The figures are generated from `assets/readme/data/`, so the alt text and
the figure content follow the prose instead of being edited by hand; the
freshness gate in `scripts/check-readme-assets.sh` keeps them in step.
