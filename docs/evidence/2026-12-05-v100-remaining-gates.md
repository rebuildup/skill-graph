# G01, G04 and G05 follow-up

The release head of `release-1-0-0` is the baseline. Its product subject
`ffc82b6974d31af2a03c1dbfff54372d3fc7e1de` is covered by the
[fixed Proof Index](v1.0.0-proof-index.md) and the [head-bound freeze
proof](2026-12-05-v100-freeze-run-47509444577.md), and the tree PR #546
proposes for `main` differs from it only by files under `docs/evidence/`.
Nothing below needs a code change: every item is an
external registration, a credential or an observation that only real use can
produce. Per the 2026-12-03 user decision, artificial holdout experiments and
quota recovery are not completion conditions and must not be restarted.

## G01 and G05 distribution recovery

The published v0.6.0 manifest matched the approved SHA-256
`f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28`.
It names freeze 46262077529 attempt 1, whose five artifacts are still retained.
The registry OpenCode tarball matched its manifest digest
`bdf30e7f4c9a4fe02b80706c7138a92d91d5ef20985cc7d11a94540d019df011`.
Its actual package metadata pins the CLI metapackage to 0.6.0. The metapackage
and the four native packages still return 404 for 0.6.0. The crates.io sparse
index has no skill-graph 0.6.0 entry. Repository secret inspection returned
403, and this executor has no Cargo publish credential.

The remaining owner actions for the already approved v0.6.0 release are the
five npm Trusted Publisher registrations and removal of the legacy
`NPM_TOKEN` if present, plus authenticated publication of the verified crate
as described in [#398](https://github.com/rebuildup/skill-graph/issues/398).
Once the owner settings are ready, the dispatch inputs are:

```text
gh workflow run npm-publish.yml --ref release-1-0-0 \
  -f tag=v0.6.0 \
  -f freeze_manifest_sha256=f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28
```

After a successful publish, verify the registry digests and required npm
provenance, then run the native OpenCode package lifecycle with the restored
dependency set. G05's candidate mise GitHub release installation depends on
the separately approved v1.0.0 publication.

## G04 observation

The real Codex development Marketplace is still pinned to the exact final
candidate. The candidate CLI could read the local event log. Its 10 events
all belonged to the existing install-verification session. The usable
natural-event count is zero, so effect rates and latency distributions cannot
be estimated. The prior local model request hit HTTP 403 and the prior
device aliases do not resolve from this executor. No natural-session
success can be inferred from the offline eval or install verification.

## Resumption conditions

Each item names the trigger, the exact step, and the evidence it must
produce. Work resumes only from the trigger, and it never rewrites the
frozen candidate.

| Item | Trigger | Step | Evidence to produce |
|---|---|---|---|
| G01 npm | The five npm Trusted Publisher registrations exist and the legacy `NPM_TOKEN` is removed | Run the dispatch above for `v0.6.0` | Registry digests for all six packages and the npm OIDC provenance for the five new ones |
| G01 crates | A Cargo publish credential is available | Publish the crate verified in [#398](https://github.com/rebuildup/skill-graph/issues/398) | The crates.io entry and its digest against the approved manifest |
| G05 registry lifecycle | G01 npm and G01 crates are both published | Run the native OpenCode package install, upgrade and rollback against the published set | Registry-to-registry upgrade and rollback on the real package set |
| G04 observation | Ordinary project use produces natural `observe` events | Aggregate the event log with `observe --summary` | Delivery, conversion, unnecessary, forbidden and timeliness distributions with their sample size |
| G09 | Explicit owner approval of the v1.0.0 tag, dispatch, publication and `main` merge | Tag, dispatch, publish, then merge `release-1-0-0` into `main` | Registry bytes and provenance for every channel, plus the merged `main` commit |

While G04 has fewer than one natural event, its status stays PARTIAL. It is
not re-run as a synthetic experiment, and no threshold is fixed in advance.
