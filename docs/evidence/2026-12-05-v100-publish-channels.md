# v1.0.0 — npm and crates.io publication readiness

Date: 2026-12-05. Subject: the `release-1-0-0` tree that adds the publish
paths. This records what blocked publication, what was measured, and what
is still owner-only.

## The npm publish was blocked by EOTP, not by a missing approval

The already approved v0.6.0 npm promotion was dispatched to prove the
state:

```text
gh workflow run npm-publish.yml --ref release-1-0-0 \
  -f tag=v0.6.0 \
  -f freeze_manifest_sha256=f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28
```

[Run 47520866138](https://github.com/rebuildup/skill-graph/actions/runs/47520866138):

- The published `freeze-manifest.json` matched the approved digest, the
  manifest named freeze run `46262077529` attempt 1, and that run was
  still promotable (`artifact-verify.yml`, event `push`, success,
  head SHA `28adcceb9bef3fa6c3be6f40d77574fd6a9b3255` = the `v0.6.0` tag
  commit, attempt unchanged).
- The frozen artifacts were downloaded and every digest matched.
- npm signed the provenance statement and published it to the
  transparency log (`logIndex=4272994248`).
- `npm publish` then failed with `EOTP` — "This operation requires a
  one-time password" — for `@rebuildup/skill-graph-linux-x64@0.6.0`.
  **No package was published.**

The cause is the workflow's own auth choice: it used `secrets.NPM_TOKEN`
whenever that secret existed, and this npm account requires an
interactively entered one-time password for publishes. A token cannot
satisfy that, so the token path cannot publish at all. The workflow's
comment already described OIDC trusted publishing as primary; the code
selected the token first.

Registry state after the failed run (read back from the registry):

| Package | Published versions |
| --- | --- |
| `@rebuildup/skill-graph` | 0.0.0-stage, 0.5.0 |
| `@rebuildup/skill-graph-linux-x64` | 0.0.0-stage, 0.5.0 |
| `@rebuildup/skill-graph-linux-arm64` | 0.0.0-stage, 0.5.0 |
| `@rebuildup/skill-graph-darwin-x64` | 0.0.0-stage, 0.5.0 |
| `@rebuildup/skill-graph-darwin-arm64` | 0.0.0-stage, 0.5.0 |
| `@rebuildup/skill-graph-opencode` | 0.0.0-stage, 0.5.0, **0.6.0** |

The `opencode` package is the reason the v0.6.0 release is broken for its
users: its 0.6.0 metadata pins `@rebuildup/skill-graph@0.6.0`, which does
not exist, so installing the plugin package cannot resolve the CLI.

crates.io: `skill-graph` has 0.5.0 only, `trustpub_only` is false, and the
sparse index has no 0.6.0 or 1.0.0 entry.

## What was added

- `npm-publish.yml` selects the authentication mode explicitly:
  `trusted-publishing` (OIDC) by default, `token` as an explicit
  fallback that refuses to run without the secret.
- `crates-publish.yml`: a dispatch-only workflow bound to the same
  approved manifest digest as the other publish paths. It verifies the
  frozen artifacts with `scripts/verify-freeze-manifest.py`, proves the
  crate bytes before the publish, exchanges the GitHub OIDC identity for a
  short-lived crates.io token, and proves the registry's bytes after it.
- `scripts/publish-crate.sh` — the crate publish decision path, mirroring
  `scripts/publish-npm.sh`: pre-publish byte identity, registry
  reconciliation that refuses to publish on an unreachable registry, the
  publish, and a post-publish byte-identity check.
- `scripts/register-npm-trusted-publisher.sh` — registers exactly one
  trusted publisher per approved package and reads each one back.
- `scripts/test-publish-crate.sh` and
  `scripts/test-npm-trusted-publisher.sh` exercise both decision paths
  against stub registries, and both are part of `mise run check`.

The crate's packaged paths (`src`, `contracts`, `Cargo.toml`, `LICENSE`,
`README`) are untouched by this work, so the crates-channel artifact
bytes do not change.

The pre-publish identity check was exercised against both releases: a
clean checkout of the `v0.6.0` tag packs to
`95089e99c6f0bf8cf0685e486802b120d7251fa431eeb0d9e7273059cba9bc38`,
which is the crates-channel digest of the approved v0.6.0 manifest, and a
clean checkout of the release head `59b3d2b` packs to
`978443469bf2c2b281d8c8a5ebd6115932e2f3560098c5c6ca53e07917287ba1`,
which is the crates-channel digest of the head-bound freeze. Both would
pass `scripts/publish-crate.sh`'s pre-publish check, so the crates
channel needs only a registry credential.

## Owner-only steps that remain

| Step | Why it is owner-only | Evidence it must produce |
| --- | --- | --- |
| npm trusted publisher for the six packages | npm's trust endpoints require a one-time password; the configuration is per package | The read-back configuration of each package |
| crates.io trusted publisher for `skill-graph` | crates.io has no configuration API — the publisher is registered in the web UI | crates.io accepting the workflow's OIDC identity |
| Approval for the v1.0.0 tag, dispatch, publication and `main` merge | The release approval boundary is unchanged | The published bytes and the merged `main` commit |

The npm trust endpoints accept the registration from one one-time
password for every package: `npm-trusted-publisher.yml` reads the OTP
from the `NPM_OTP` secret, registers only the packages the approved
manifest names, and verifies each configuration afterwards. The OTP is
deleted from the repository after the dispatch.

## A dispatch constraint worth recording

A workflow file must exist on the repository's default branch to be
dispatched. Dispatching `crates-publish.yml` from a branch that only
carries it fails with "workflow crates-publish.yml not found on the
default branch". The new publish workflows therefore become dispatchable
when the release branch is merged into `main`, which is the same
approval boundary the release itself needs.

## Registry facts this rests on

- npm trusted publishing: the registry's trust endpoints are
  `POST`/`GET`/`DELETE` on `https://registry.npmjs.org/-/package/<package>/trust`.
  They always require a one-time password, and they reject bypass-2FA
  granular tokens.
- crates.io trusted publishing: the token exchange is performed by
  `rust-lang/crates-io-auth-action`, and the publisher configuration is
  only settable in the crates.io web UI.
- npm requires CLI 11.5.1+ and Node 22.14+ for trusted publishing; the
  workflow already installs and asserts both.
