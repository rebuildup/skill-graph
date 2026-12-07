# v1.0.0 publication disposition — the premature release and every channel

Date: 2026-12-06. Authority: [#557](https://github.com/rebuildup/skill-graph/issues/557).

The v1.0.0 GitHub Release was published on 2026-12-05 at 13:42 UTC, while the
final acceptance was unestablished. This record states, per channel, what
is public today, what that means for a user, and what the owner can decide.
Nothing here has been changed without an owner decision.

**Status: updated 2026-12-07.** The owner's decision in #557 executed the
withdrawal this record proposed: the release is a prerelease with the
corrected notes, the tap and the unversioned mise resolution point at
v0.6.0, and the approved v0.6.0 recovery is published on crates.io and
npm. The per-channel table
below states the current state; the sections that proposed the changes
are kept as the record of what was proposed. What was executed, and when,
is in [the recovery execution record](2026-12-06-v100-recovery-execution.md)
and [the closure record](2026-12-06-v100-release-closure.md), and the
owner decisions are in [#557](https://github.com/rebuildup/skill-graph/issues/557).

## What is public today, per channel

| Channel | Public state on 2026-12-06 | What a user gets | Consequence of the premature publication |
| --- | --- | --- | --- |
| GitHub Release | `v1.0.0` published at tag `19b3cb7`; 6 assets; manifest digest `d5d23631…` | the frozen v1.0.0 binaries | the release exists and cannot be withdrawn; its acceptance status is therefore carried by the documentation, not by the bytes |
| Plugin marketplace (Claude Code, Codex) | `main` serves `plugin.json` 1.0.1 — the release candidate — and the four bundled binaries, all matching their recorded `SHA256SUMS` | the v1.0.0 plugin | the plugin route delivers the unaccepted candidate; the release notes and README state that |
| npm | all six packages carry 0.6.0 (the five CLI packages and the OpenCode plugin package); the five CLI packages carry an SLSA provenance attestation, and the OpenCode plugin package is the documented exception — it was published before the OIDC path, so it has byte identity but no attestation | the 0.6.0 CLI and the OpenCode plugin | the v0.6.0 dependency gap is closed: the OpenCode plugin package's dependency and the metapackage's platform packages all resolve at 0.6.0, so `opencode plugin add @rebuildup/skill-graph-opencode` installs |
| crates.io | `skill-graph` 0.5.0 and 0.6.0 — the 0.6.0 crate was published by the approved recovery on 2026-12-06 | the 0.5.0 and 0.6.0 crates | the v1.0.0 crate was never published, so the crate channel was not affected by the premature release |
| Homebrew (`rebuildup/homebrew-tap`) | the formula points at v0.6.0 | the 0.6.0 binary | the formula advertises an unaccepted release; this is an owner decision (K8) |
| mise `github:` backend | an unversioned install resolves v0.6.0; the v1.0.0 prerelease is skipped | the 0.6.0 binary | the channel resolves an unaccepted release; this is an owner decision (K9) |

## Why the channels differ

The release transaction publishes one channel at a time, and the v1.0.0
transaction stopped after the GitHub Release: the npm and crates.io
publications never ran, and the Homebrew and mise routes resolve the tag
because the tag is immutable. Nothing published by the premature
transaction can be edited or withdrawn without an explicit owner decision,
so the disposition is expressed where a user actually reads it.

## The owner decisions this needs

### 1. The OpenCode npm route — the one broken user-facing path

The v0.6.0 npm recovery was already approved and is fully prepared: the
publish path is bound to the approved v0.6.0 manifest (`f9221af0…`), the
frozen artifacts verify, the publish order (v0.6.0 → v1.0.0) is defined
so `latest` never moves backwards, and the pre-publish byte checks pass.

| Step | Owner action | Effect |
| --- | --- | --- |
| 1 | `npm login --auth-type=web --registry=https://registry.npmjs.org --scope=@rebuildup` | an npm session for the trusted-publisher setup (no OTP in any transcript) |
| 2 | `npm trust list <package> --json`, then `npm trust github <package> --file npm-publish.yml --repository rebuildup/skill-graph --allow-publish` for the six packages | the trusted publisher, without revoking anything that already exists |
| 3 | the npm publish dispatch for v0.6.0, then for v1.0.0 | the five missing CLI packages, then v1.0.0 across all six |
| 4 | a crates.io API token as `CARGO_REGISTRY_TOKEN` (or the web-UI publisher) | the crate channel |

Step 1–3 are the already approved v0.6.0 recovery; step 3's second half is
the v1.0.0 npm publication, which follows the final acceptance.

### 2. Homebrew and mise

| Option | Effect |
| --- | --- |
| Leave both at 1.0.0 | the assets exist and install correctly; users get an unaccepted candidate, which the README and release notes say plainly |
| Move the formula back to 0.6.0 (and leave mise on the tag) | brew users get the last accepted release; mise users still resolve the tag by request |

Both are the owner's call: they change what users receive, and the
formulas are a public artifact of a public tap.

### 3. The published Release body — the most visible public defect

The v1.0.0 Release body is the notes from `docs/release/v1.0.0.md` at the
time of publication. It still shows

```text
npm install -g @rebuildup/skill-graph@1.0.0
cargo install skill-graph --version 1.0.0
```

and both commands fail today: npm's latest is 0.5.0 and crates.io's is
0.5.0. It also presents v1.0.0 as a completed release and never mentions
that the acceptance is open. The notes file now carries the banner, the
per-channel table and the standard-link feature, so updating the published
body is a single command — a change to a published artifact, so it needs
the owner's decision:

```text
gh release edit v1.0.0 --notes-file docs/release/v1.0.0.md
```

Until then, the release page is the one place that still presents the
premature release as complete.

## What is not affected

- The published tag, the published assets and the published manifest digest
  are unchanged; no re-tag and no byte change is proposed.
- The crate channel was never published for v1.0.0, so it carries no
  premature bytes.
- The npm packages carry no v1.0.0 bytes, so nothing v1.0.0 has to be
  unpublished from npm.
