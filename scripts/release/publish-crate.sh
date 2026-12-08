#!/usr/bin/env bash
# release/publish-crate.sh — publish the crates.io channel from the APPROVED
# freeze digest, proving registry content identity on every path.
#
# crates.io accepts exactly one upload per version and never allows
# re-publishing it, so the byte identity of the upload must be proven
# BEFORE the publish and the registry's own bytes AFTER it. The
# presence of a version is never treated as identity, and a re-pack is
# never substituted for the verified bytes.
#
# Usage: release/publish-crate.sh <approved-sha256> [version] [package-dir]
#   approved-sha256: crates-channel digest from the approved
#     freeze-manifest.json (REQUIRED — there is no re-pack fallback).
#   version: defaults to the package's version.
#   package-dir: the crate to publish (default: this repository). It lets
#     the publish path be exercised against a scratch crate without
#     touching the release tree.
#
# Auth: CARGO_REGISTRY_TOKEN. crates.io trusted publishing (OIDC)
# supplies a short-lived token for the CI job; a long-lived registry
# token works too.
#
# Phases:
#   A. PRE-PUBLISH identity — scripts/verify/crate-artifact.sh proves
#      the bytes `cargo publish` would upload equal the approved digest.
#   B. REGISTRY RECONCILIATION — an already-published version must be
#      proven byte-identical (skip path). Only an explicit not-found
#      permits the publish path; any other registry failure aborts,
#      because publishing on an unverified registry state is unsafe.
#   C. PUBLISH — `cargo publish --locked`.
#   D. POST-PUBLISH identity — scripts/verify/crates-published.sh
#      proves crates.io serves the approved bytes.
#
# Every step is a separate process or an explicit `|| exit`: nothing
# relies on errexit surviving a caller's `||`/`if` context.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
pkg="${3:-$root}"
[ -d "$pkg" ] || { echo "package directory not found: $pkg" >&2; exit 1; }
cd "$root"

want="${1:?usage: release/publish-crate.sh <approved-sha256> [version] [package-dir]}"
[[ "$want" =~ ^[0-9a-f]{64}$ ]] || { echo "bad sha256: $want" >&2; exit 1; }
vers="${2:-$(grep -m1 '^version' "$pkg/Cargo.toml" | sed -E 's/^version = "([^"]*)".*/\1/')}"
name="$(grep -m1 '^name' "$pkg/Cargo.toml" | sed -E 's/^name = "([^"]*)".*/\1/')"
[ -n "$name" ] && [ -n "$vers" ] || { echo "cannot resolve crate name/version" >&2; exit 1; }

api="${SKILL_GRAPH_CRATES_API:-https://crates.io/api/v1}"
# crates.io answers 403 to a request without a User-Agent, which the
# registry reconciliation would read as "unreachable" instead of
# "not published". The agent identifies the publisher.
agent="skill-graph publish check (https://github.com/rebuildup/skill-graph)"
cdn="${SKILL_GRAPH_CRATES_CDN:-https://static.crates.io/crates}"

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-crate-publish.XXXXXX")" || exit 1
trap 'rm -rf "$work"' EXIT

# ------------------------------------------------------------------
# Phase A: PRE-PUBLISH identity. The pack `cargo publish` would upload
# must equal the approved freeze digest BEFORE anything is sent —
# a post-publish mismatch cannot be fixed by re-publishing.
# ------------------------------------------------------------------
"$here/../verify/crate-artifact.sh" "$want" "$pkg" || {
  echo "crate bytes are not the approved artifact — refusing to publish" >&2
  exit 1
}

# ------------------------------------------------------------------
# Phase B: REGISTRY RECONCILIATION. The registry query fails for two
# different reasons that must not be conflated: the version genuinely
# does not exist (safe to publish) versus the registry being
# unreachable or erroring (publishing on an unverified registry state
# is unsafe). Only an explicit 404 permits the publish path.
# ------------------------------------------------------------------
api_url="$api/crates/$name/$vers"
status="$(curl -sS -A "$agent" -o /dev/null -w '%{http_code}' "$api_url" 2>"$work/curl.err")" || status="000"
case "$status" in
  200)
    echo "$name@$vers already published — verifying content identity"
    remote="$work/remote.crate"
    curl -fsSL -A "$agent" -o "$remote" "$cdn/$name/$name-$vers.crate" 2>"$work/curl.err" || {
      echo "cannot download the published $name@$vers to compare bytes" >&2
      cat "$work/curl.err" >&2
      exit 1
    }
    got="$(sha256sum "$remote" | awk '{print $1}')"
    if [ "$got" != "$want" ]; then
      echo "published $name@$vers differs from the approved artifact" >&2
      echo "  registry bytes   : $got" >&2
      echo "  approved digest  : $want" >&2
      echo "crates.io versions are immutable — refusing to publish" >&2
      exit 1
    fi
    echo "PASS: published $name@$vers equals the approved bytes ($got)"
    exit 0
    ;;
  404)
    echo "$name@$vers not published — publishing the approved bytes"
    ;;
  *)
    echo "registry query for $name@$vers returned '${status:-none}' — cannot" >&2
    echo "distinguish unpublished from unreachable; refusing to publish" >&2
    [ -s "$work/curl.err" ] && cat "$work/curl.err" >&2
    exit 1
    ;;
esac

# ------------------------------------------------------------------
# Phase C: PUBLISH the approved bytes.
# ------------------------------------------------------------------
(cd "$pkg" && cargo publish --locked) || {
  echo "cargo publish failed for $name@$vers" >&2
  exit 1
}

# ------------------------------------------------------------------
# Phase D: POST-PUBLISH identity — the registry must serve the
# approved bytes, not merely report the version as present.
# ------------------------------------------------------------------
"$here/../verify/crates-published.sh" "$want" "$vers" || {
  echo "crates.io does not serve the approved $name@$vers bytes" >&2
  exit 1
}
echo "PASS: crates.io serves the approved $name@$vers bytes"
