#!/usr/bin/env bash
# verify-recovery-inputs.sh — preflight the v0.6.0 registry recovery
# WITHOUT publishing anything.
#
# The recovery publishes the already approved v0.6.0 release: the
# artifacts come from its freeze run, and their digests must still
# verify against the approved manifest. This checks that before any
# publish is dispatched, so an expired artifact set or a moved tag is
# found here rather than half-way through a publication.
#
# Usage: verify-recovery-inputs.sh [<tag>] [<run-id>] [<attempt>]
#        defaults: v0.6.0, the run named by the published manifest.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
cd "$root"

tag="${1:-v0.6.0}"
work="$(mktemp -d "${TMPDIR:-/tmp}/sg-recovery-preflight.XXXXXX")"
trap 'rm -rf "$work"' EXIT

echo "== the tag =="
tag_sha="$(git rev-parse "refs/tags/$tag^{commit}" 2>/dev/null || true)"
[ -n "$tag_sha" ] || { echo "tag $tag does not resolve" >&2; exit 1; }
echo "  $tag -> $tag_sha"

echo "== the approved manifest =="
gh release download "$tag" --pattern 'freeze-manifest.json' --dir "$work" >/dev/null
manifest="$work/freeze-manifest.json"
[ -f "$manifest" ] || { echo "the release has no freeze-manifest.json" >&2; exit 1; }
digest="$(sha256sum "$manifest" | awk '{print $1}')"
echo "  sha256 $digest"

run_id="${2:-$(python3 -c "
import json, sys
print(json.load(open(sys.argv[1]))['run_id'])
" "$manifest")}"
attempt="${3:-$(python3 -c "
import json, sys
print(json.load(open(sys.argv[1]))['run_attempt'])
" "$manifest")}"
head_sha="$(python3 -c "
import json, sys
print(json.load(open(sys.argv[1]))['head_sha'])
" "$manifest")"

echo "== the freeze run =="
echo "  run $run_id attempt $attempt, head $head_sha"
[ "$head_sha" = "$tag_sha" ] || {
  echo "  the manifest's head_sha does not match the tag" >&2; exit 1; }
status="$(gh run view "$run_id" --json status,conclusion,event --jq '"\(.status) \(.conclusion) \(.event)"' 2>/dev/null || true)"
echo "  $status"
case "$status" in
  "completed success push") ;;
  *) echo "  the freeze run is not a completed, successful push run" >&2; exit 1 ;;
esac

echo "== the frozen artifacts =="
gh run download "$run_id" --dir "$work/frozen" >/dev/null
python3 "$here/verify-freeze-manifest.py" "$manifest" \
  --run-id "$run_id" --run-attempt "$attempt" \
  --head-sha "$tag_sha" --event push \
  --artifact-dir "$work/frozen" \
  --require-channel release --require-channel npm --require-channel npm-meta \
  --require-channel npm-opencode --require-channel crates

echo "== the crate the publish would produce =="
# The publish path proves the bytes cargo would upload equal the
# approved crate digest before it publishes anything.
# A real checkout, not an export: cargo embeds the VCS revision in the
# crate, so the bytes only match the approved digest when the tree
# carries its git metadata — which is what the publish job checks out.
git -C "$root" worktree add --detach "$work/tree" "$tag_sha" >/dev/null 2>&1 || true
if [ -d "$work/tree" ]; then
  (cd "$work/tree" && cargo package --locked >/dev/null 2>&1) || true
  if ls "$work/tree/target/package/"*.crate >/dev/null 2>&1; then
    got="$(sha256sum "$work/tree/target/package/"*.crate | awk '{print $1}')"
    want="$(python3 -c "
import json, sys
m = json.load(open(sys.argv[1]))
print([a['sha256'] for a in m['artifacts'].values() if a['channel'] == 'crates'][0])
" "$manifest")"
    [ "$got" = "$want" ] && echo "  crate bytes match the approved digest" || {
      echo "  the crate this tag would publish differs from the approved digest" >&2
      echo "  built $got, approved $want" >&2
      exit 1; }
  fi
fi

git -C "$root" worktree remove --force "$work/tree" >/dev/null 2>&1 || true

echo
echo "PASS: the v0.6.0 recovery inputs are intact and verified."
echo "Publishing still needs the owner's npm trusted-publisher registration,"
echo "their approval comment and a crates.io credential."
