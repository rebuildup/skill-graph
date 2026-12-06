# v1.0.0 release closure record

Date: 2026-12-06. Authority: [#557](https://github.com/rebuildup/skill-graph/issues/557)
and the [final-release closure overlay](../specs/v1.0.0-goal.md#final-release-closure-overlay-557-2026-12-06-owner-decision).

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
a missing owner approval. An API it cannot enumerate is not "clean".
`scripts/test-release-closure-gate.sh` exercises fourteen paths against a
stubbed registry state — thirteen denials, each with its own reason, and
one allowed candidate. `release.yml` runs the gate before it creates the
release and takes the owner approval as an explicit dispatch input.

**The public documentation** — README.md, README.ja.md, both install
guides and the release notes now present one coherent final-product
view: what each route actually delivers, read back from the registries;
the v1.0.0 release identified as published but not finally accepted; the
measured figure framed as what it measured; the exact install, update and
removal routes; the supported runtime and OS; and the evidence limits.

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

**The publication state** —
[2026-12-06-v100-publication-disposition.md](2026-12-06-v100-publication-disposition.md)
states, per channel, what is public today, what a user gets, and what the
owner can decide.

## What was deliberately not done

- **No re-tag and no published byte change.** The published `v1.0.0` tag,
  its assets and its manifest digest are untouched.
- **No yank, no unpublish, no new release.** The published release stays
  published; its acceptance status is carried by the documentation, which
  is where a user reads it.
- **No additional promotion.** The npm and crates.io publications for
  v0.6.0 and v1.0.0 wait for the owner's decision; the gate denies them
  while the closure is open, and the owner actions are recorded with the
  exact steps in the disposition record.
- **No `main` merge.** It is an explicitly approved step, and it follows
  the closure, not the other way round.
- **No artificial measurement.** The G04 natural-use observation stays
  unmet and is not replaced by a fabricated or scheduled session; the
  2026-12-03 decision against artificial experiments and quota waits
  stands.
- **No later-version deferral.** Every finding in the inventory is
  resolved here, or is an explicitly stated external condition with a
  named trigger and a named owner action.

## What remains, and who holds it

| Item | Holder | Trigger | Evidence it produces |
| --- | --- | --- | --- |
| npm trusted publisher registration for the six packages | owner (npm login + `npm trust`) | the registration | the read-back configuration of each package |
| v0.6.0 npm recovery (five missing CLI packages) | the publish dispatch | after the registration | the registry versions and digests, and a working OpenCode npm install |
| v1.0.0 npm and crates.io publication | the publish dispatches | after the closure and the owner approval | registry bytes, provenance and the post-publication install checks |
| G04 natural-use observation | ordinary project use | natural `observe` events | the funnel distributions with their sample size |
| Homebrew formula and mise backend disposition | owner | the disposition record's decision | the version each channel serves |
| Published release body | owner | the disposition record's decision | the release body carrying the unaccepted status |

The closure gate denies on all of them, which is the point: the final
publication must not happen while any of them is outstanding.
