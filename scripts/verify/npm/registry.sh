#!/usr/bin/env bash
# verify/npm-registry.sh — prove the artifact the npm registry serves
# for <name>@<version> is identical to the FIXED packed tarball this
# build produced. Runs AFTER `npm publish` and on the rerun-skip path,
# so "published" always means "verified identical", never merely
# "present".
#
# The expected artifact is the .tgz that release/publish-npm.sh packed and
# verified BEFORE publishing — never a re-pack of the source dir.
# Re-packing could diverge from what was verified (mtime-dependent
# tar metadata, files[] drift between pack and publish), reopening
# the verify-then-ship gap this script exists to close (#225 r6).
#
# This is a separate process with its own `set -euo pipefail`: callers
# may invoke it under `||`/`if` without disabling failure detection
# inside it — the bug class that let a failed diff pass as success in
# the previous inline-function form (#225 re-review).
#
# Usage: verify/npm-registry.sh <name> <version> <expected.tgz>
set -euo pipefail

name="${1:?usage: verify/npm-registry.sh <name> <version> <expected.tgz>}"
ver="${2:?usage: verify/npm-registry.sh <name> <version> <expected.tgz>}"
tgz="${3:?usage: verify/npm-registry.sh <name> <version> <expected.tgz>}"

here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/sg-regverify.XXXXXX")"
trap 'rm -rf "$work"' EXIT

[ -f "$tgz" ] || { echo "expected tarball not found: $tgz" >&2; exit 1; }

# The registry serves a just-published version minutes after the upload
# accepts it — npm itself says "may take a few minutes to become
# available" — and until then the version query answers 404. Waiting for
# the version to appear is not a weaker check: the byte identity below
# still has to hold. The window is ten minutes, which is what the
# registry has been observed to need.
attempts="${SG_NPM_REGISTRY_WAIT_ATTEMPTS:-60}"
interval="${SG_NPM_REGISTRY_WAIT_INTERVAL:-10}"
url=""
for _ in $(seq 1 "$attempts"); do
  url="$(npm view "$name@$ver" dist.tarball 2>/dev/null || printf '')"
  [ -n "$url" ] && break
  sleep "$interval"
done
[ -n "$url" ] || { echo "$name@$ver has no dist.tarball" >&2; exit 1; }
curl -fsSL "$url" -o "$work/published.tgz"

# Byte identity is the publish contract (#413): the registry must
# serve the exact .tgz bytes this build packed and verified — npm
# stores uploaded tarballs verbatim. A same-tree repack (gzip header
# or member-order drift) carries identical content yet different
# bytes and MUST be rejected; the tree/mode diff below is diagnostic,
# not proof. python3 hashlib keeps this portable (BSD hosts lack
# guaranteed sha256sum) and python3 is already a check-suite dep.
sha256() {
  python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1"
}
pub_sum="$(sha256 "$work/published.tgz")" || { echo "cannot hash published tarball" >&2; exit 1; }
loc_sum="$(sha256 "$tgz")" || { echo "cannot hash expected tarball" >&2; exit 1; }
if [ "$pub_sum" != "$loc_sum" ]; then
  echo "published tarball bytes differ from the verified artifact" >&2
  echo "  published sha256: $pub_sum" >&2
  echo "  expected  sha256: $loc_sum  ($tgz)" >&2
  # Diagnostic only: report whether the served content at least
  # matches the expected tree before rejecting on byte identity.
  "$here/tarballs.sh" "$work/published.tgz" "$tgz" || printf 'note: tarball tree diff unavailable\n' >&2
  exit 1
fi

"$here/tarballs.sh" "$work/published.tgz" "$tgz"
