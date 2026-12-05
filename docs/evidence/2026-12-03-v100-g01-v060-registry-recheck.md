# G01 follow-up: v0.6.0 registry state

Date: 2026-12-03. Read-only registry checks, cross-checked with the
owner-bound steps recorded on issue #398.

## Observed state

| Channel | Result |
| --- | --- |
| npm `@rebuildup/skill-graph@0.6.0` | registry HTTP 404 — version absent |
| npm `@rebuildup/skill-graph-linux-x64@0.6.0` | registry HTTP 404 — version absent |
| npm `@rebuildup/skill-graph-linux-arm64@0.6.0` | registry HTTP 404 — version absent |
| npm `@rebuildup/skill-graph-darwin-x64@0.6.0` | registry HTTP 404 — version absent |
| npm `@rebuildup/skill-graph-darwin-arm64@0.6.0` | registry HTTP 404 — version absent |
| npm `@rebuildup/skill-graph-opencode@0.6.0` | version present; integrity `sha512-DwLsZEb97Be8VQwdWI0CUErLUUrc5+9W6G1ptNurnsmKhBgKVFkMussqTl9laqCM1HUKYaWbQMEmst1UwFDzzQ==`; no registry `dist.attestations` field (the sole documented one-time provenance exception) |
| crates.io `skill-graph@0.6.0` | API HTTP 404 — version absent |

Commands: `GET https://registry.npmjs.org/<URL-encoded-package>/0.6.0` for each
package and `GET https://crates.io/api/v1/crates/skill-graph/0.6.0`. No publish
or credentialed request was sent. The `NPM_TOKEN` and
`CARGO_REGISTRIES_CRATES_IO_TOKEN` environment variables were absent in this
execution environment. GitHub secret-name enumeration returned HTTP 403 from
the GitHub integration, so repository secret state is not claimed here.

The previously verified GitHub Release, Homebrew, mise and installed marketplace
state remain in [`2026-11-30-v060-channel-verification.md`](2026-11-30-v060-channel-verification.md).
That evidence does not turn the missing five npm versions or crate into public
v0.6.0 artifacts.

## Status

G01 remains **BLOCKED (owner action)**. Issue #398's latest recorded procedure
requires registering npm Trusted Publishers for the five package names,
removing the legacy `NPM_TOKEN` secret, then dispatching `npm-publish.yml` for
the already-approved v0.6.0 tag and freeze manifest. The owner also needs a
crates.io credential to publish the approved v0.6.0 `.crate` and verify the
registry bytes. The exact previously approved inputs are tag `v0.6.0`, freeze
run `46262077529`, and the manifest digest recorded on #398. This follow-up
does not broaden that authorization and does not publish v1.0.0.
