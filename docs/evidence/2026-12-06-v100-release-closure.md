# v1.0.0 release closure record — the v1.0.1 release candidate

Date: 2026-12-06. Authority: [#557](https://github.com/rebuildup/skill-graph/issues/557)
and the [final-release closure overlay](../specs/versions/v1.0.0-goal.md#final-release-closure-overlay-557-2026-12-06-owner-decision).

What the closure work did, and what it deliberately did not do.

## What was done

**The inventory** — [2026-12-06-v100-closure-inventory.md](2026-12-06-v100-closure-inventory.md)
lists every open Issue, unresolved review thread, TODO/FIXME marker,
backlog entry, known defect, outstanding verification condition and
external dependency, with the resolution that closes it. The machine-
readable ledger is [`quality/release-findings.json`](../../quality/release-findings.json).

**The gate** — `scripts/release-closure-gate.sh` denies the promotion of a
final release on an open Issue, an unresolved substantive review thread, an
unresolved known finding, missing G-gate evidence, an unavailable API, a
candidate that does not match the approved manifest or the tag commit, and
a missing, forged, stale or wrong-subject owner approval. An API it
cannot enumerate is not "clean".

The follow-up review found five defects in the first version of the gate,
and all five are fixed:

| Defect | Fix |
| --- | --- |
| The approval was a free-text dispatch input, so any string passed | The approval is an owner-authored comment that binds the scope, the exact candidate, the exact manifest digest and the exact proof revision (`scripts/release-gate-approval.py`) |
| The review-thread inventory read only the first fifty recent pull requests and fifty threads each, ignored `pageInfo`, and dropped every outdated thread | `scripts/release-gate-inventory.py` enumerates every pull request state and every page of threads and Issues, fails closed on an incomplete or malformed enumeration, and keeps outdated threads |
| The findings ledger accepted an empty list and any non-empty proof string | `scripts/release-gate-evidence.py` requires a non-empty ledger with unique identifiers, an enumerated status, a proof that resolves to an existing file, and a binding to an ancestor of the candidate |
| The G-row parser accepted `PASS*` prefixes and ignored the reason, the proof and duplicate rows | The same validator requires exactly one row per gate, an enumerated status, a rationale for anything but PASS, and evidence links that resolve |
| Only `release.yml` called the gate, and it ran it from the immutable tag checkout, so a tag created before the gate existed could bypass it | All three promotion entry points run the gate, loaded from the current policy ref, and refuse a policy ref that is not a branch; the narrowly authorized v0.6.0 recovery has its own scope, which the owner's approval has to name |

`scripts/test-release-closure-gate.sh` exercises 56 paths against a
stubbed registry state, including the ones the review named, and proves the
actual workflow wiring rather than only the fixtures.

**The public documentation** — README.md, README.ja.md, both install
guides and the release notes now present one coherent final-product
view: what each route actually delivers, read back from the registries;
the published v1.0.0 release identified as not finally accepted and the
v1.0.1 candidate as the corrected build that carries these fixes; the
measured figure framed as what it measured; the exact install, update and
removal routes; the supported runtime and OS; and the evidence limits.

**The review inventory** — the complete enumeration over every pull
request state and every page of threads found 38 unresolved threads — 1 on
the earlier fifty-pull-request window and 37 on pull requests that window
never reached ([the inventory](2026-12-06-v100-closure-inventory.md)). Each was resolved with its verdict: eleven were live defects and
are fixed (the path resolution that could answer with a skill the input
never named, the MCP widening its own scope, the Read payload whose text
was nested one level too deep, the observation scan that swallowed a step
error, the CI base-guard that did not re-run on a base change, the bin
verdict that let a path decide it, the eval figure's green dot for a
case whose required skill was never ranked, the contracts table and its
injectivity claim, the adapter cleanup test that could delete the real
installation, the experiment harness that copied real credentials into a
shared temporary directory, and the promotion workflows that loaded the
gate from the immutable tag and whose auth-mode conditions never
evaluated as written). The rest were already addressed by later work and
are recorded with the contract that settles them. The enumeration now
reports zero unresolved and zero outdated threads across 314 pull
requests.

**The vendored-skill finding** — the governing rule for the merge-settings
reconcile is the request scope. The upstream library documents now agree
on it (the skill's merge-method paragraph, ADR-0018 §2 and its verification
list, the policy overview), and the vendored copy is re-synced from that
upstream commit rather than diverging from it.

**The independent review of the rewrite** — a fresh-context reviewer with
no knowledge of the work checked the five public documents against the
G06 acceptance criteria, reading the registries, the release and the
repository itself. It confirmed that every version and status claim
matched the registries, that the OpenCode dependency diagnosis was
correct, that the measured-effect prose kept the measurement apart from
the standard-link delivery, and that every link and anchor resolved. It
also reported five blocking and nine minor findings. All are fixed in the
follow-up commit:

| Finding | Fix |
| --- | --- |
| The published Release body gives two install commands that 404 and does not identify the release as unaccepted | The notes file now carries the banner and the per-channel table; updating the published body is the owner's decision in the disposition record |
| `codex plugin update` does not exist | The real route — `codex plugin marketplace upgrade` then `codex plugin add` — is now in all four route tables |
| The packaged OpenCode README presented a broken install with no caveat | It carries the caveat and the working alternative |
| The figure's conditions line was hardcoded and the data file's caveat was never rendered | The generator now renders the metric line, the note and the conditions from the data file, and the data file states the standard-link distinction |
| G06 was still recorded as PASS on the pre-rewrite rationale | The row now records the rewrite and the review, and the gate reads it |

The minor findings — a wrong word in a Japanese heading, two sentences
that implied the OpenCode dependency resolves, a missing warning next to
the OpenCode command, the missing plugin routes in the install guides, an
English/Japanese divergence, a missing Japanese counterpart of the
adapter-path non-claim, the omitted holdout A/B verdict, a performance
figure quoted from the v0.5.0-era document, and an over-strong
"install verified" — are fixed in the same commit.

**The independent review of the evidence** — a second fresh-context
reviewer, this time in a runtime outside this repository's session,
checked the closure evidence itself: the findings ledger, the proof index,
this record, the recovery execution record and the goal contract, and
reported every claim it could not verify. Twenty-one findings came back,
and the ones that held are fixed:

| Finding | Fix |
| --- | --- |
| The K11 condition's expected literal was split across a line wrap, so the gate would have denied it | The literal is now contiguous in the cited file |
| The closure record's thread count disagreed with the inventory it cites | Both now say 38 — 1 on the fifty-pull-request window and 37 beyond it |
| The suite's path count was stale | It now says the number the suite reports |
| The inventory, the disposition plan and the publication disposition still described the state before the corrective execution | Each carries a status note that says which record supersedes it |
| The crates.io line of the publication disposition was stale | It names the published v0.6.0 crate |
| The proof index and the ledger named different subjects without saying which was which | Both declare one closure subject, and the historical subjects are named where they belong |

The findings that did not hold were the reviewer's own misreadings — the
38-thread count is in the inventory, and the G rows cite the product
subject deliberately, because that row states which freeze verified which bytes: the earlier freeze stays the evidence of the earlier candidate, and the current head's freeze is the evidence of the current candidate.
The G rows now also name the current head's freeze, whose eval gate
re-verified the same thresholds.

**The gate's own counterexamples** — the follow-up review found four more
holes in the gate and the evidence checks, and they are closed:

| Hole | Fix |
| --- | --- |
| `check_proof_index` received the candidate and ignored it | The proof index declares the subject it describes; the gate requires that subject to belong to this line of work, and every gate row must cite evidence that resolves inside the candidate |
| `resolve_link` accepted any HTTP(S) link or a fragment as proof | A proof must be a repository-relative link that resolves in the candidate's tree |
| Ledger ancestry alone did not establish that a finding is still resolved here | Every finding states the literal its evidence carries, and that literal must be present in the cited file AS IT IS IN THE CANDIDATE; the ledger also lists the conditions it waits on, each tracked in #557, and an outstanding condition denies |
| The dispatch check only asked whether the ref began `refs/heads/` | `scripts/require-policy-ref.sh` resolves the ref against the repository: a tag, an unknown branch or an empty ref is refused, and the workflow runs it |

The evidence documents now carry the machine-readable subject the gate
reads, and the ledger separates the improvement findings — all resolved,
each with a verifiable result — from the outstanding conditions, which
live in #557.

**The artifact boundary** — `scripts/verify-artifact-delta.sh` compares
the published `v1.0.0` manifest with the candidate's: ten of the eleven
artifacts differ, so the published manifest cannot publish the corrected
product, and the candidate's bytes are the ones to promote. The version
decision that follows is in the disposition plan.

**The marketplace was serving pre-closure binaries.** The plugin-bin
workflow rebuilds the four bundled binaries on a release-branch push and
pushes them to a branch, but its `gh pr create` fails — Actions may not
open pull requests in this repository (#467) — so the refresh has to be
opened by hand, and it was not. The marketplace therefore served the
binaries from before the closure fixes while the candidate carried
different ones: a public channel out of step with the candidate. The
refresh was opened and merged, and the bundled binaries now equal the
candidate's frozen release binaries digest for digest (`abebab62…` for the
Linux x64 binary of the v1.0.1 candidate).

**The observation path is armed.** The product is installed in this
host's Claude Code runtime through the documented path (marketplace
`rebuildup/skill-graph`, plugin 1.0.0, enabled). Its hooks run on
`UserPromptSubmit` and `PostToolUse`, and the bundled binary the shim
resolves is the closure candidate's own build — digest for digest with the
candidate's frozen release binary. Ordinary sessions in this project now
record the events the G04 gate reads; nothing is manufactured to stand in
for them.

**The v0.6.0 recovery is preflighted, against an approved record.**
`scripts/verify-recovery-inputs.sh` checks, without publishing anything,
that the recovery's inputs are intact. Every value it compares against
comes from `quality/release-recovery.json`, which is under version
control: the tag resolves to the approved commit, the published manifest's
digest is the approved one, the manifest names the approved run, attempt
and head, the freeze run is still the completed successful push run the
approval names — a re-run raises its attempt, and the check refuses that —
all eleven frozen artifacts still verify, and the crate the publish would
produce matches the approved crate digest. The manifest is never its own
authority, so a manifest replaced together with its artifacts cannot
verify against itself. The check is fail-closed: a worktree that cannot be
created, a failing `cargo package` and a missing crate artifact are
failures, not reasons to skip the comparison. Its counter-examples are
exercised in `scripts/test-verify-recovery-inputs.sh`. It passes. The
publish itself still needs the owner's npm trusted-publisher registration,
their approval comment and a crates.io credential.

**The observation is armed in the runtimes that are normally running.**
The observation does not wait for this repository: the candidate is armed
in the runtimes this host actually uses. The OpenCode service — a
background service that has been running for days — carries the
candidate's own plugin file, and the service watches its plugin directory,
so it loads without a restart. The plugin resolves the candidate's binary:
the published v0.6.0 binary that the PATH would otherwise find does not
accept the candidate plugin's arguments, so the service runs with
`SKILL_GRAPH_BIN` naming the candidate's own build (`d3793413…`, the
candidate's frozen release binary). The Claude Code runtime's marketplace
plugin carries the same binary. Every session those runtimes hold records
the funnel the G04 gate reads.

Over the window in which the current candidate was armed, two sessions of
real review work — an independent re-check of the review findings, and an
independent release-readiness check — recorded 2 prompt submits, 4
recommendations all delivered (100%), 380 delivered reference edges with
none remaining, 2 skill loads of which 1 converted (25%), 0 unnecessary
loads, and a timeliness of 1708 ms (n=1). The sample is small and both
sessions were agent-driven rather than human-driven; the window grows
with ordinary use in the same armed runtimes. The observation also exposed
two defects, both fixed: the K11 literal was split across a line wrap, and
the OpenCode plugin drove whichever skill-graph was on the PATH, so a user
with an older CLI got a plugin that failed open in silence.

**The v0.6.0 recovery is complete.** The
[recovery execution record](2026-12-06-v100-recovery-execution.md) states
what happened: the crate is on crates.io and the five npm CLI packages
are on npm, every artifact byte-identical to the approved v0.6.0
manifest, every npm package carrying an SLSA provenance attestation, and
the published dependency graph resolving — so the OpenCode npm route
installs. Getting there took two more defects the real dispatch exposed:
npm's publish reports an error when the registry has not yet made the new
version visible, and the wait for that visibility was shorter than the
registry's. Getting there took eight defects that had
never been exercised by a real dispatch: the approval check's GraphQL
query, the gate's manifest path, the registry workflows' permissions and
token, the policy checkout's depth, the crate's packing tree, the
User-Agent crates.io asks for, and the npm token mode's provenance. Each
one is fixed, and each has a counter-example in the suite.

**The publication state** —
[2026-12-06-v100-publication-disposition.md](2026-12-06-v100-publication-disposition.md)
states, per channel, what is public today, what a user gets, and what the
owner can decide. The
[version and disposition plan](2026-12-06-v100-disposition-plan.md) adds
the verified consumer effects — what GitHub's *Latest*, Homebrew, mise,
npm, crates.io, the marketplace and `pc-setup` each resolve to today —
and the changes that would return the default recommendation to the last
actually usable verified distribution, with what each one costs.

## What was deliberately not done

- **No re-tag and no published byte change.** The published `v1.0.0` tag,
  its assets and its manifest digest are untouched.
- **No yank, no unpublish, no new release.** The published release stays
  published; its acceptance status is carried by the documentation, which
  is where a user reads it.
- **No additional promotion beyond the approved recovery.** The owner's
  approval for the v0.6.0 recovery names one subject — the approved v0.6.0
  tag, its manifest digest and the proof revision — and nothing else was
  promoted: the crate channel and the five npm CLI packages carry the
  approved v0.6.0 bytes. No
  v1.0.0 byte was published on any channel; the gate denies that
  promotion until the closure is accepted and the owner approves it.
- **No `main` merge.** It is an explicitly approved step, and it follows
  the closure, not the other way round.
- **No artificial measurement.** The G04 natural-use observation was not
  replaced by a fabricated or scheduled session; the
  2026-12-03 decision against artificial experiments and quota waits
  stands.
- **No later-version deferral.** Every finding in the inventory is
  resolved here, or is an explicitly stated external condition with a
  named trigger and a named owner action.

## What remains, and who holds it

| Item | Holder | Trigger | Evidence it produces |
| --- | --- | --- | --- |
| v1.0.1 npm, crates.io and GitHub Release publication | the publish dispatches | after the owner approval and the tag | registry bytes, provenance and the post-publication install checks |
| release → main integration | owner | the final-release approval | the two branches carrying the same tree |
| G04 natural-use observation | ordinary use in the runtimes that are armed | natural `observe` events | the funnel distributions with their sample size |
| Homebrew formula and mise backend disposition | owner | the disposition record's decision | the version each channel serves |
| Published release body | owner | the disposition record's decision | the release body carrying the unaccepted status |

The closure gate denies on all of them, which is the point: the final
publication must not happen while any of them is outstanding.
