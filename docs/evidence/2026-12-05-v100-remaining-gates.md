# G01, G04 and G05 follow-up

The [fixed Proof Index](https://github.com/rebuildup/skill-graph/blob/e075548ffdcd2739599648300e26cb17f67a1b6b/docs/evidence/v1.0.0-proof-index.md)
and candidate `ecd6c86aef3af01e58c4afc01d3da516d70b6a17` remain the baseline.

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
